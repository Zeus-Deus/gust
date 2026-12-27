//! The names themselves. Each folder is one small immutable block, so a
//! changed folder is read again alone, and a search works on a snapshot while
//! reading goes on.

use super::matching::{letters, Favour};
use super::places::Root;
use crate::lister::CancelToken;
use std::collections::{HashMap, VecDeque};
use std::ffi::OsStr;
use std::fs::Metadata;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Beyond this many names the index stops growing and says so.
pub const MAX_ITEMS: usize = 6_000_000;
pub(super) const WORKERS: usize = 4;
/// How often a search under way gets to see what has been read so far.
const PROGRESS: Duration = Duration::from_millis(150);

pub(super) const DIR: u8 = 1;
pub(super) const HIDDEN: u8 = 2;
/// Generated files (a build's output, installed packages): listed last.
pub(super) const CLUTTER: u8 = 4;
/// A link: to a folder, a file or nothing. Which is not asked while reading.
pub(super) const LINK: u8 = 8;
pub(super) const TOP: u32 = 0;

#[derive(Debug, Clone, Copy)]
pub(super) struct Item {
    /// The letters in the name, so most names are passed over unread.
    pub mask: u32,
    /// Two bytes: a FAT or NTFS name can take more than 255.
    pub len: u16,
    pub flags: u8,
}

/// Bytes an [`Item`] takes in a folder's block.
const PACKED: usize = 7;

/// What a folder looked like when it was read, as one number that is never
/// 0. One whose names change gets a new time.
fn stamp_of(md: &Metadata) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    (md.dev(), md.ino(), md.mtime(), md.mtime_nsec()).hash(&mut h);
    h.finish().max(1)
}

/// Changed so recently that a further change could carry the same time.
fn is_fresh(md: &Metadata) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    md.mtime() >= now - 1
}

/// Never through a link, except the root, which the user named.
fn metadata(path: &Path, top: bool) -> Option<Metadata> {
    let md = if top {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    };
    md.ok().filter(Metadata::is_dir)
}

/// One folder. There are hundreds of thousands, so it is kept small: its own
/// name is read out of its parent's names.
#[derive(Debug, Clone, Default)]
pub(super) struct Folder {
    pub parent: u32,
    at: u32,
    pub mask: u32,
    count: u32,
    len: u16,
    flags: u8,
    /// 0 until read, and while it has to be read again regardless.
    stamp: u64,
    /// `count` packed items, then all their names, one after another.
    block: Box<[u8]>,
    dirs: Box<[u32]>,
}

impl Folder {
    fn count(&self) -> usize {
        self.count as usize
    }
    pub fn items(&self) -> impl Iterator<Item = Item> + '_ {
        let packed = &self.block[..self.count() * PACKED];
        packed.as_chunks::<PACKED>().0.iter().map(|b| Item {
            mask: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            len: u16::from_le_bytes([b[4], b[5]]),
            flags: b[6],
        })
    }
    pub fn names(&self) -> &[u8] {
        &self.block[self.count() * PACKED..]
    }
}

/// The names of one [`Root`]. Folders are slots, so an id stays put while
/// others come and go.
#[derive(Debug, Clone)]
pub(super) struct Tree {
    pub root: Root,
    pub folders: Vec<Option<Arc<Folder>>>,
    free: Vec<u32>,
    /// Given up during this refresh. A worker may still hold such an id, and
    /// what it brings must find nobody there, so they wait for the next one.
    freed: Vec<u32>,
    items: usize,
}

/// One folder's names, just read.
#[derive(Default)]
struct Read {
    count: u32,
    items: Vec<u8>,
    names: Vec<u8>,
    /// Folders to look into, as ranges of `names`, with their letters.
    dirs: Vec<(std::ops::Range<usize>, u32)>,
    clutter: bool,
    stamp: u64,
}

fn is_clutter_name(name: &[u8]) -> bool {
    name == b"node_modules" || name == b"__pycache__"
}

fn read(path: &Path, top: bool, closed: &[PathBuf]) -> Read {
    let mut out = Read::default();
    let Some(md) = metadata(path, top) else {
        return out;
    };
    // Taken before the names: a change meanwhile shows up next time.
    if !is_fresh(&md) {
        out.stamp = stamp_of(&md);
    }
    let Ok(rows) = std::fs::read_dir(path) else {
        return out; // not ours to read: nothing in it, until it changes
    };
    for row in rows.flatten() {
        let name = row.file_name();
        let bytes = name.as_bytes();
        let Ok(len) = u16::try_from(bytes.len()) else {
            continue;
        };
        let mask = letters(bytes);
        let mut flags = 0;
        if bytes.first() == Some(&b'.') {
            flags |= HIDDEN;
        }
        let start = out.names.len();
        out.names.extend_from_slice(bytes);
        let kind = row.file_type().ok();
        if kind.is_some_and(|t| t.is_symlink()) {
            flags |= LINK;
        }
        if kind.is_some_and(|t| t.is_dir()) {
            flags |= DIR;
            if closed.is_empty() || !closed.contains(&path.join(&name)) {
                out.dirs.push((start..out.names.len(), mask));
            }
        } else if bytes == b"CACHEDIR.TAG" || bytes == b"pyvenv.cfg" {
            out.clutter = true;
        }
        out.items.extend(mask.to_le_bytes());
        out.items.extend(len.to_le_bytes());
        out.items.push(flags);
        out.count += 1;
    }
    out
}

impl Tree {
    fn new(root: Root) -> Self {
        Self {
            root,
            folders: vec![Some(Arc::default())],
            free: Vec::new(),
            freed: Vec::new(),
            items: 0,
        }
    }

    /// No worker is about: ids given up earlier can be used again.
    fn recycle(&mut self) {
        self.free.append(&mut self.freed);
    }

    pub fn folder(&self, id: u32) -> Option<&Arc<Folder>> {
        self.folders.get(id as usize)?.as_ref()
    }

    /// A folder's own name. The root has none: it is `root.path`.
    pub fn name(&self, id: u32) -> &[u8] {
        let own = self.folder(id).filter(|_| id != TOP);
        own.and_then(|f| {
            let from = f.at as usize;
            let all = self.folder(f.parent)?.names();
            all.get(from..from + f.len as usize)
        })
        .unwrap_or_default()
    }

    pub fn path(&self, id: u32) -> PathBuf {
        let mut parts = Vec::new();
        let mut at = id;
        while at != TOP {
            let Some(f) = self.folder(at) else { break };
            parts.push(OsStr::from_bytes(self.name(at)));
            at = f.parent;
        }
        let mut path = self.root.path.clone();
        path.extend(parts.iter().rev());
        path
    }

    /// The folder at `path`, if this tree has it.
    fn locate(&self, path: &Path) -> Option<u32> {
        let mut at = TOP;
        for part in path.strip_prefix(&self.root.path).ok()? {
            let mut inside = self.folder(at)?.dirs.iter();
            at = *inside.find(|id| self.name(**id) == part.as_bytes())?;
        }
        Some(at)
    }

    /// Visit every folder, each one after the folder it is in.
    pub fn top_down(&self, mut visit: impl FnMut(u32, &Folder)) {
        let mut seen = vec![false; self.folders.len()];
        let mut chain = Vec::new();
        for id in 0..self.folders.len() as u32 {
            // Ids mostly grow downwards, but a slot used again may not.
            let mut at = id;
            while !seen[at as usize] {
                let Some(f) = self.folder(at) else { break };
                chain.push((at, f));
                if at == TOP {
                    break;
                }
                at = f.parent;
            }
            while let Some((at, f)) = chain.pop() {
                seen[at as usize] = true;
                visit(at, f);
            }
        }
    }

    fn is_hidden(&self, id: u32) -> bool {
        let mut at = id;
        while at != TOP {
            match self.folder(at) {
                Some(f) if f.flags & HIDDEN == 0 => at = f.parent,
                _ => return true,
            }
        }
        false
    }

    fn remove(&mut self, id: u32) {
        let mut doomed = vec![id];
        while let Some(id) = doomed.pop() {
            if let Some(f) = self.folders[id as usize].take() {
                self.items -= f.count();
                doomed.extend_from_slice(&f.dirs);
                self.freed.push(id);
            }
        }
    }

    /// Have a folder read again, whatever its time says.
    fn forget(&mut self, id: u32) {
        if let Some(f) = &mut self.folders[id as usize] {
            Arc::make_mut(f).stamp = 0;
        }
    }

    /// Put a folder's names in place. Folders inside it that are still there
    /// keep all that is known below them; the new ones are returned.
    fn apply(&mut self, id: u32, read: Read) -> Vec<u32> {
        let Some(old) = self.folder(id).cloned() else {
            return Vec::new(); // gone meanwhile, with a folder above it
        };
        let mut known: HashMap<Vec<u8>, u32> = old
            .dirs
            .iter()
            .map(|d| (self.name(*d).to_vec(), *d))
            .collect();
        let mut dirs = Vec::with_capacity(read.dirs.len());
        let mut new = Vec::new();
        for (range, mask) in read.dirs {
            let at = range.start as u32;
            let name = &read.names[range];
            if let Some(d) = known.remove(name) {
                let kept = self.folders[d as usize].as_mut();
                if let Some(f) = kept.filter(|f| f.at != at) {
                    Arc::make_mut(f).at = at;
                }
                dirs.push(d);
                continue;
            }
            let mut flags = 0;
            if name.first() == Some(&b'.') {
                flags |= HIDDEN;
            }
            if is_clutter_name(name) {
                flags |= CLUTTER;
            }
            let child = Some(Arc::new(Folder {
                parent: id,
                at,
                len: name.len() as u16,
                mask,
                flags,
                ..Folder::default()
            }));
            let d = if let Some(d) = self.free.pop() {
                self.folders[d as usize] = child;
                d
            } else {
                self.folders.push(child);
                (self.folders.len() - 1) as u32
            };
            dirs.push(d);
            new.push(d);
        }
        for d in known.into_values() {
            self.remove(d);
        }
        let mut flags = old.flags & HIDDEN;
        if read.clutter || is_clutter_name(self.name(id)) {
            flags |= CLUTTER;
        }
        self.items = self.items - old.count() + read.count as usize;
        let mut block = read.items;
        block.extend_from_slice(&read.names);
        self.folders[id as usize] = Some(Arc::new(Folder {
            count: read.count,
            stamp: read.stamp,
            block: block.into(),
            dirs: dirs.into(),
            flags,
            ..old.place()
        }));
        new
    }
}

impl Folder {
    /// Where it is, without what is in it.
    fn place(&self) -> Self {
        Self {
            parent: self.parent,
            at: self.at,
            len: self.len,
            mask: self.mask,
            ..Self::default()
        }
    }
}

/// What a folder means for everything below it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Above {
    pub depth: u8,
    pub hidden: bool,
    pub clutter: bool,
    pub favoured: bool,
}

/// A tree, and what each of its folders passes on.
type Seen = (Arc<Tree>, Arc<Vec<Above>>);

fn see(tree: Tree, favour: &Favour) -> Seen {
    let pins: Vec<u32> = favour
        .folders
        .iter()
        .filter_map(|p| tree.locate(p))
        .collect();
    let mut all = vec![Above::default(); tree.folders.len()];
    tree.top_down(|id, f| {
        let mut here = all[f.parent as usize];
        here.depth = here.depth.saturating_add(u8::from(id != TOP));
        here.hidden |= f.flags & HIDDEN != 0;
        here.clutter |= f.flags & CLUTTER != 0;
        here.favoured |= pins.contains(&id);
        all[id as usize] = here;
    });
    (Arc::new(tree), Arc::new(all))
}

/// What a search looks at: all names known at one moment.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub(super) trees: Vec<Seen>,
    /// Recently used files, by tree and folder.
    pub(super) recent: HashMap<(u32, u32), Vec<Vec<u8>>>,
    /// More names are still being read.
    pub reading: bool,
    /// [`MAX_ITEMS`] was reached; some names are missing.
    pub limited: bool,
}

impl Snapshot {
    pub fn items(&self) -> usize {
        self.trees.iter().map(|(t, _)| t.items).sum()
    }
    pub fn folders(&self) -> usize {
        let live = |(t, _): &Seen| t.folders.len() - t.free.len() - t.freed.len();
        self.trees.iter().map(live).sum()
    }
    /// The searched places, in order; [`super::Hit::root`] indexes this.
    pub fn roots(&self) -> impl Iterator<Item = &Root> {
        self.trees.iter().map(|(t, _)| &t.root)
    }
}

struct Queue {
    jobs: VecDeque<(u32, PathBuf)>,
    active: usize,
}

impl Queue {
    fn is_done(&self) -> bool {
        self.active == 0 && self.jobs.is_empty()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every name, kept between searches.
pub struct Index {
    /// Held for the length of one refresh; a second waits its turn.
    trees: Mutex<Vec<Tree>>,
    shown: Mutex<Arc<Snapshot>>,
}

/// Nothing is known, so no search over it is complete.
fn unread() -> Arc<Snapshot> {
    Arc::new(Snapshot {
        reading: true,
        ..Snapshot::default()
    })
}

impl Default for Index {
    fn default() -> Self {
        Self {
            trees: Mutex::default(),
            shown: Mutex::new(unread()),
        }
    }
}

impl Index {
    pub fn snapshot(&self) -> Arc<Snapshot> {
        lock(&self.shown).clone()
    }

    /// Let go of every name. The next refresh reads them again.
    pub fn clear(&self) {
        lock(&self.trees).clear();
        *lock(&self.shown) = unread();
    }

    /// Bring the names up to date: look at every folder's time, and read the
    /// new and changed ones. `progress` is called as names come in, and once
    /// at the end. Cancelled, it keeps what it has; the next call goes on.
    ///
    /// Folders inside hidden ones are read only when `hidden` is set.
    pub fn refresh(
        &self,
        roots: &[Root],
        hidden: bool,
        favour: &Favour,
        cancel: &CancelToken,
        mut progress: impl FnMut(&Arc<Snapshot>),
    ) {
        let mut trees = lock(&self.trees);
        let mut before = std::mem::take(&mut *trees);
        for root in roots {
            let at = before.iter().position(|t| t.root.path == root.path);
            let mut tree = at.map_or_else(|| Tree::new(root.clone()), |i| before.swap_remove(i));
            // A place mounted or unmounted leaves its parent's time alone.
            let (was, now) = (&tree.root.closed, &root.closed);
            let gone = was.iter().filter(|p| !now.contains(p));
            let come = now.iter().filter(|p| !was.contains(p));
            let moved: Vec<_> = gone
                .chain(come)
                .filter_map(|p| tree.locate(p.parent()?))
                .collect();
            for id in moved {
                tree.forget(id);
            }
            tree.root = root.clone();
            tree.recycle();
            trees.push(tree);
        }
        drop(before);
        let limited = AtomicBool::new(false);
        let mut shown: Vec<Seen> = trees.iter().map(|t| see(t.clone(), favour)).collect();
        for i in 0..trees.len() {
            if cancel.is_cancelled() {
                break;
            }
            let others = trees.iter().map(|t| t.items).sum::<usize>() - trees[i].items;
            let room = MAX_ITEMS.saturating_sub(others);
            let tree = std::mem::replace(&mut trees[i], Tree::new(roots[i].clone()));
            let tree = Mutex::new(tree);
            let was = shown[i].0.clone();
            catch_up(&tree, &was, hidden, room, &limited, cancel, |now| {
                shown[i] = see(now, favour);
                let limited = limited.load(Ordering::Relaxed);
                progress(&self.show(&shown, favour, true, limited));
            });
            trees[i] = tree.into_inner().unwrap_or_else(|e| e.into_inner());
            shown[i] = see(trees[i].clone(), favour);
        }
        let limited = limited.load(Ordering::Relaxed);
        progress(&self.show(&shown, favour, cancel.is_cancelled(), limited));
    }

    fn show(&self, trees: &[Seen], favour: &Favour, reading: bool, limited: bool) -> Arc<Snapshot> {
        let mut recent = HashMap::<_, Vec<Vec<u8>>>::new();
        for file in &favour.recent {
            let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
                continue;
            };
            for (t, (tree, _)) in trees.iter().enumerate() {
                if let Some(id) = tree.locate(dir) {
                    let names = recent.entry((t as u32, id)).or_default();
                    names.push(name.as_bytes().to_vec());
                }
            }
        }
        let now = Arc::new(Snapshot {
            trees: trees.to_vec(),
            recent,
            reading,
            limited,
        });
        *lock(&self.shown) = now.clone();
        now
    }
}

/// The folders whose names may have changed since `was`, nearest first.
fn changed(was: &Tree, hidden: bool, cancel: &CancelToken) -> VecDeque<(u32, PathBuf)> {
    let root = &was.root;
    let next = AtomicUsize::new(0);
    let all = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..WORKERS {
            s.spawn(|| {
                let mut found = Vec::new();
                while !cancel.is_cancelled() {
                    let from = next.fetch_add(256, Ordering::Relaxed);
                    if from >= was.folders.len() {
                        break;
                    }
                    for id in from as u32..(from + 256).min(was.folders.len()) as u32 {
                        let Some(f) = was.folder(id) else { continue };
                        if !hidden && was.is_hidden(id) {
                            continue;
                        }
                        let path = was.path(id);
                        // A server is mounted here since: do not touch it. Its
                        // parent is read again, which lets go of all this.
                        if root.closed.iter().any(|c| path.starts_with(c)) {
                            continue;
                        }
                        let same = root.trust_times
                            && f.stamp != 0
                            && metadata(&path, id == TOP).map(|m| stamp_of(&m)) == Some(f.stamp);
                        if !same {
                            found.push((id, path));
                        }
                    }
                }
                lock(&all).append(&mut found);
            });
        }
    });
    let mut all = all.into_inner().unwrap_or_else(|e| e.into_inner());
    // What is sought is rarely deep.
    all.sort_by_cached_key(|(id, path)| (path.components().count(), *id));
    all.into()
}

/// One tree's share of a refresh. `was` is the tree as it stands.
fn catch_up(
    tree: &Mutex<Tree>,
    was: &Tree,
    hidden: bool,
    room: usize,
    limited: &AtomicBool,
    cancel: &CancelToken,
    mut publish: impl FnMut(Tree),
) {
    let queue = Mutex::new(Queue {
        jobs: changed(was, hidden, cancel),
        active: 0,
    });
    let (more, done) = (Condvar::new(), Condvar::new());
    let read_one = |id: u32, path: &Path| -> Vec<(u32, PathBuf)> {
        let names = read(path, id == TOP, &was.root.closed);
        let mut t = lock(tree);
        if t.items + names.count as usize > room {
            limited.store(true, Ordering::Relaxed);
            return Vec::new();
        }
        let new = t.apply(id, names);
        new.into_iter()
            .filter(|d| hidden || t.folder(*d).is_some_and(|f| f.flags & HIDDEN == 0))
            .map(|d| (d, path.join(OsStr::from_bytes(t.name(d)))))
            .collect()
    };
    std::thread::scope(|s| {
        for _ in 0..WORKERS {
            s.spawn(|| {
                let mut q = lock(&queue);
                loop {
                    if cancel.is_cancelled() {
                        q.jobs.clear();
                    }
                    if let Some((id, path)) = q.jobs.pop_front() {
                        q.active += 1;
                        drop(q);
                        let new = read_one(id, &path);
                        q = lock(&queue);
                        q.active -= 1;
                        if !new.is_empty() {
                            q.jobs.extend(new);
                            more.notify_all();
                        }
                    } else if q.active == 0 {
                        more.notify_all();
                        done.notify_all();
                        return;
                    } else {
                        q = more.wait(q).unwrap_or_else(|e| e.into_inner());
                    }
                }
            });
        }
        let mut q = lock(&queue);
        while !q.is_done() {
            let waited = done.wait_timeout(q, PROGRESS);
            let (guard, time) = waited.unwrap_or_else(|e| e.into_inner());
            q = guard;
            if time.timed_out() && !q.is_done() {
                drop(q);
                let now = lock(tree).clone();
                publish(now);
                q = lock(&queue);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two workers can hold the old folder and the one above it at once. The
    /// answer for the old one, now that it is gone, comes last.
    #[test]
    fn a_late_answer_for_a_removed_folder_does_not_empty_a_new_one() {
        let home = tempfile::tempdir().unwrap();
        let (old, new) = (home.path().join("old"), home.path().join("new"));
        std::fs::create_dir_all(old.join("sub")).unwrap();
        std::fs::write(old.join("sub/kept.txt"), b"").unwrap();
        let mut tree = Tree::new(Root {
            path: home.path().into(),
            label: String::new(),
            trust_times: true,
            closed: Vec::new(),
        });
        let look = |tree: &mut Tree, id, path: &Path| tree.apply(id, read(path, id == TOP, &[]));
        let was = look(&mut tree, TOP, home.path())[0];
        let was_sub = look(&mut tree, was, &old)[0];
        look(&mut tree, was_sub, &old.join("sub"));

        std::fs::rename(&old, &new).unwrap();
        let now = look(&mut tree, TOP, home.path())[0];
        let sub = look(&mut tree, now, &new)[0];
        look(&mut tree, sub, &new.join("sub"));
        for (id, path) in [(was, old.clone()), (was_sub, old.join("sub"))] {
            assert!(look(&mut tree, id, &path).is_empty());
        }
        assert_eq!(tree.folder(sub).unwrap().names(), b"kept.txt");
        assert_eq!(tree.path(sub), new.join("sub"));

        // The numbers are free again once nobody can be holding them.
        tree.recycle();
        std::fs::create_dir(home.path().join("third")).unwrap();
        let third = look(&mut tree, TOP, home.path())[0];
        assert!([was, was_sub].contains(&third));
    }
}
