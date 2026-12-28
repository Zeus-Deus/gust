//! Finding names from what was typed: several words in any order, accents
//! and capitals ignored, and small typing mistakes forgiven.

use super::index::{Above, Folder, Snapshot, Tree, DIR, HIDDEN, LINK, TOP, WORKERS};
use crate::lister::CancelToken;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const MAX_WORDS: usize = 8;
/// With this many good matches, names that only resemble the words are noise.
const ENOUGH: usize = 5;

/// Bits 0-25 are letters, 26 any digit, 27 any other script.
const DIGIT: u32 = 1 << 26;
const OTHER: u32 = 1 << 27;
/// The name is not plain ASCII.
pub(super) const FOLDED: u32 = 1 << 31;

/// Lower case without accents: "Ångström" and "angstrom" are one name, as are
/// the composed and decomposed spellings of it that different systems write.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            '\0'..='\x7f' => out.push(c),
            '\u{300}'..='\u{36f}' => {}
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'ß' => out.push_str("ss"),
            'þ' => out.push_str("th"),
            // Vietnamese: a block of vowels with two marks each.
            '\u{1ea0}'..='\u{1eb7}' => out.push('a'),
            '\u{1eb8}'..='\u{1ec7}' => out.push('e'),
            '\u{1ec8}'..='\u{1ecb}' => out.push('i'),
            '\u{1ecc}'..='\u{1ee3}' => out.push('o'),
            '\u{1ee4}'..='\u{1ef1}' => out.push('u'),
            '\u{1ef2}'..='\u{1ef9}' => out.push('y'),
            _ => out.push(plain(c)),
        }
    }
    out
}

/// A letter without its accent.
fn plain(c: char) -> char {
    const LETTERS: &[(char, &str)] = &[
        ('a', "àáâãäåāăąǎǻ"),
        ('c', "çćĉċč"),
        ('d', "ďđð"),
        ('e', "èéêëēĕėęě"),
        ('g', "ĝğġģǧ"),
        ('h', "ĥħ"),
        ('i', "ìíîïĩīĭįıǐ"),
        ('j', "ĵ"),
        ('k', "ķǩ"),
        ('l', "ĺļľŀł"),
        ('n', "ñńņňŋ"),
        ('o', "òóôõöøōŏőơǒǿ"),
        ('r', "ŕŗř"),
        ('s', "śŝşšș"),
        ('t', "ţťŧț"),
        ('u', "ùúûüũūŭůűųưǔ"),
        ('w', "ŵ"),
        ('y', "ýÿŷ"),
        ('z', "źżž"),
        ('α', "ά"),
        ('ε', "έ"),
        ('η', "ή"),
        ('ι', "ίϊΐ"),
        ('ο', "ό"),
        ('υ', "ύϋΰ"),
        ('ω', "ώ"),
        ('σ', "ς"),
        ('е', "ё"),
    ];
    LETTERS
        .iter()
        .find(|(_, accented)| accented.contains(c))
        .map_or(c, |(base, _)| *base)
}

/// The mask of a name (or word): which letters occur in it, once folded.
pub(super) fn letters(name: &[u8]) -> u32 {
    let mut mask = 0;
    let mut add = |b: u8| match b.to_ascii_lowercase() {
        c @ b'a'..=b'z' => mask |= 1 << (c - b'a'),
        b'0'..=b'9' => mask |= DIGIT,
        0x80.. => mask |= OTHER,
        _ => {}
    };
    if name.is_ascii() {
        name.iter().for_each(|b| add(*b));
        return mask;
    }
    fold(&String::from_utf8_lossy(name)).bytes().for_each(add);
    mask | FOLDED
}

#[derive(Debug, Clone)]
struct Word {
    text: String,
    chars: Vec<char>,
    mask: u32,
    /// Typing mistakes forgiven. Short words resemble too much.
    slips: u8,
}

/// What a search may answer with. An Open or Save dialog cannot use it all.
/// Links always stay, as they do in a dialog's list: any may be a folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Keep {
    #[default]
    All,
    Folders,
    /// Folders, and files that one of these patterns allows.
    Matching(Vec<String>),
}

impl Keep {
    /// `leads_on`: a folder, or a link that may be one.
    pub fn shows(&self, name: &[u8], leads_on: bool) -> bool {
        leads_on
            || match self {
                Keep::All => true,
                Keep::Folders => false,
                Keep::Matching(globs) => crate::chooser::filter_shows(globs, name),
            }
    }
}

/// What was typed, taken apart once.
#[derive(Debug, Clone, Default)]
pub struct Query {
    words: Vec<Word>,
    keep: Keep,
}

impl Query {
    /// Words may be in any order; "/" separates them too.
    pub fn new(typed: &str) -> Self {
        let words = fold(typed)
            .split(|c: char| c.is_whitespace() || c == '/')
            .filter(|w| !w.is_empty())
            .take(MAX_WORDS)
            .map(|w| {
                let chars: Vec<char> = w.chars().collect();
                Word {
                    mask: letters(w.as_bytes()) & !FOLDED,
                    slips: match chars.len() {
                        0..=3 => 0,
                        4..=7 => 1,
                        8..=30 => 2,
                        _ => 0,
                    },
                    text: w.to_string(),
                    chars,
                }
            })
            .collect();
        Self {
            words,
            keep: Keep::All,
        }
    }

    /// Leave out, and do not count, what `keep` does not show.
    pub fn keeping(self, keep: Keep) -> Self {
        Self { keep, ..self }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

/// Places the user already goes to, which break ties.
#[derive(Debug, Clone, Default)]
pub struct Favour {
    /// Recently used files.
    pub recent: Vec<PathBuf>,
    /// Pinned folders, and all that is in them.
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: PathBuf,
    pub name: OsString,
    pub is_dir: bool,
    /// What it leads to has not been looked at.
    pub is_link: bool,
    /// Which place it is in ([`Snapshot::roots`]).
    pub root: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// The best ones, best first.
    pub hits: Vec<Hit>,
    /// How many names match in all.
    pub total: usize,
}

/// The fewest slips that turn `word` into some stretch of `text` (or, when
/// `anchored`, one that begins it), if at most `most`. A slip is a wrong, a
/// missing or an extra letter, or two neighbours swapped.
fn slips<T: Copy + PartialEq>(word: &[T], text: &[T], most: u8, anchored: bool) -> Option<u8> {
    const MAX: usize = 31;
    let n = word.len();
    if n >= MAX {
        return None;
    }
    let (mut two, mut one, mut row) = ([0u8; MAX], [0u8; MAX], [0u8; MAX]);
    for (i, cell) in one.iter_mut().enumerate().take(n + 1) {
        *cell = i as u8;
    }
    let mut best = one[n];
    let reach = if anchored {
        text.len().min(n + most as usize)
    } else {
        text.len()
    };
    for j in 0..reach {
        row[0] = if anchored { (j + 1) as u8 } else { 0 };
        for i in 1..=n {
            let mut v = (one[i - 1] + u8::from(word[i - 1] != text[j]))
                .min(one[i] + 1)
                .min(row[i - 1] + 1);
            if i > 1 && j > 0 && word[i - 1] == text[j - 1] && word[i - 2] == text[j] {
                v = v.min(two[i - 2] + 1);
            }
            row[i] = v;
        }
        best = best.min(row[n]);
        if best == 0 {
            break;
        }
        two = one;
        one = row;
    }
    (best <= most).then_some(best)
}

/// One name, made ready for comparing; the buffers are reused.
#[derive(Default)]
struct Name {
    text: Vec<u8>,
    chars: Vec<char>,
    /// Where words begin: after a separator, at a capital, at a number.
    starts: Vec<usize>,
    /// `starts` is this name's; `chars` too, which only a comparison beyond
    /// ASCII needs, so each says so itself.
    starts_ready: bool,
    chars_ready: bool,
}

impl Name {
    fn set(&mut self, raw: &[u8], folding: bool) {
        self.starts_ready = false;
        self.chars_ready = false;
        self.text.clear();
        if folding {
            self.text
                .extend(fold(&String::from_utf8_lossy(raw)).into_bytes());
        } else {
            self.text.extend(raw.iter().map(u8::to_ascii_lowercase));
        }
    }

    /// Whether a word begins at byte `i`. `raw` still has the capitals.
    fn begins(&self, raw: &[u8], i: usize) -> bool {
        let Some(before) = i.checked_sub(1).map(|b| self.text[b]) else {
            return true;
        };
        let here = self.text[i];
        if before < 0x80 && !before.is_ascii_alphanumeric() {
            return here >= 0x80 || here.is_ascii_alphanumeric();
        }
        here.is_ascii_digit() != before.is_ascii_digit() && here.is_ascii_alphanumeric()
            || raw.len() == self.text.len()
                && raw[i].is_ascii_uppercase()
                && raw[i - 1].is_ascii_lowercase()
    }

    /// How well `word` is in the name as typed: 0 is the whole name, 3 just
    /// somewhere inside.
    fn exact(&self, raw: &[u8], word: &Word) -> Option<u8> {
        let (text, w) = (&self.text[..], word.text.as_bytes());
        if text.starts_with(w) {
            let stem = text.iter().rposition(|b| *b == b'.').filter(|d| *d > 0);
            return Some(u8::from(w.len() != text.len() && Some(w.len()) != stem));
        }
        let mut found = None;
        for (i, part) in text.windows(w.len()).enumerate() {
            if part == w {
                if self.begins(raw, i) {
                    return Some(2);
                }
                found = Some(3);
            }
        }
        found
    }

    /// The same allowing slips: (how well, how many).
    fn near(&mut self, raw: &[u8], word: &Word) -> Option<(u8, u8)> {
        let ascii = self.text.is_ascii() && word.text.is_ascii();
        if !ascii && !self.chars_ready {
            self.chars.clear();
            let text = std::str::from_utf8(&self.text).unwrap_or_default();
            self.chars.extend(text.chars());
            self.chars_ready = true;
        }
        let any = if ascii {
            slips(word.text.as_bytes(), &self.text, word.slips, false)
        } else {
            slips(&word.chars, &self.chars, word.slips, false)
        }?;
        if !self.starts_ready {
            self.starts.clear();
            for i in 0..self.text.len() {
                if self.text[i] & 0xc0 != 0x80 && self.begins(raw, i) {
                    self.starts.push(i);
                }
            }
            self.starts_ready = true;
        }
        let at_word = self
            .starts
            .iter()
            .filter_map(|&i| {
                if ascii {
                    return slips(word.text.as_bytes(), &self.text[i..], word.slips, true);
                }
                let skipped = std::str::from_utf8(&self.text[..i]).ok()?.chars().count();
                slips(&word.chars, &self.chars[skipped..], word.slips, true)
            })
            .min();
        match at_word {
            Some(n) => Some((2, n)),
            // Inside a word, only a long one is more than chance.
            None => (word.chars.len() >= 6).then_some((4, any)),
        }
    }
}

/// The words found in a folder's own name or one above it: as typed, nearly.
type Words = (u8, u8);

/// Only of use with several words: with one, a folder's match says nothing
/// about its files.
fn words_above(tree: &Tree, query: &Query) -> Vec<Words> {
    let mut all = vec![(0, 0); tree.folders.len()];
    let mut name = Name::default();
    tree.top_down(|id, f| {
        let mut here: Words = all[f.parent as usize];
        let mut set = false;
        for (i, word) in query.words.iter().enumerate() {
            let bit = 1 << i;
            let missing = (word.mask & !f.mask).count_ones();
            if id == TOP || here.0 & bit != 0 || missing > u32::from(word.slips) {
                continue;
            }
            let raw = tree.name(id);
            if !std::mem::replace(&mut set, true) {
                name.set(raw, f.mask & FOLDED != 0);
            }
            if missing == 0 && name.exact(raw, word).is_some() {
                here.0 |= bit;
            } else if word.slips > 0 && name.near(raw, word).is_some() {
                here.1 |= bit;
            }
        }
        all[id as usize] = here;
    });
    all
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Candidate {
    /// Smaller is better. Everything that decides the order, most important
    /// first, packed so millions of names can be compared cheaply.
    key: u64,
    tree: u32,
    folder: u32,
    at: u32,
    len: u16,
    is_dir: bool,
    is_link: bool,
}

/// A folder about to be scanned, with what is known of it.
struct Place<'a> {
    tree: u32,
    id: u32,
    folder: &'a Folder,
    above: Above,
    words: Words,
    recent: Option<&'a Vec<Vec<u8>>>,
}

struct Pass<'a> {
    query: &'a Query,
    /// Only names that match as typed, or only those that do not.
    forgiving: bool,
    hidden: bool,
    keep: usize,
}

impl Pass<'_> {
    /// Scan one folder. Returns how many names match, and how many of those
    /// are not clutter.
    fn folder(&self, place: &Place, name: &mut Name, out: &mut Vec<Candidate>) -> (usize, usize) {
        let (mut total, mut tidy) = (0, 0);
        let mut start = 0usize;
        let names = place.folder.names();
        'items: for item in place.folder.items() {
            let from = start;
            start += item.len as usize;
            if !self.hidden && item.flags & HIDDEN != 0 {
                continue;
            }
            let raw = &names[from..start];
            let (mut quality, mut slipped) = (0u64, 0u64);
            let (mut set, mut own) = (false, false);
            for (i, word) in self.query.words.iter().enumerate() {
                let missing = (word.mask & !item.mask).count_ones();
                let slips = if self.forgiving { word.slips } else { 0 };
                if missing <= u32::from(slips) {
                    if !std::mem::replace(&mut set, true) {
                        name.set(raw, item.mask & FOLDED != 0);
                    }
                    if let Some(q) = (missing == 0).then(|| name.exact(raw, word)).flatten() {
                        quality += u64::from(q);
                        own = true;
                        continue;
                    }
                    if slips > 0 {
                        if let Some((q, n)) = name.near(raw, word) {
                            quality += u64::from(q);
                            slipped += u64::from(n);
                            own = true;
                            continue;
                        }
                    }
                }
                if place.words.0 & (1 << i) != 0 {
                    quality += 4;
                } else if self.forgiving && place.words.1 & (1 << i) != 0 {
                    quality += 4;
                    slipped += 1;
                } else {
                    continue 'items;
                }
            }
            // The other pass has the names without a slip.
            if !own || self.forgiving != (slipped > 0) {
                continue;
            }
            if !self.query.keep.shows(raw, item.flags & (DIR | LINK) != 0) {
                continue;
            }
            total += 1;
            tidy += usize::from(!place.above.clutter);
            let is_dir = item.flags & DIR != 0;
            let is_recent = place
                .recent
                .is_some_and(|names| names.iter().any(|n| n == raw));
            let mut key = slipped.min(7);
            for (value, bits) in [
                (u64::from(place.above.clutter), 1),
                (quality, 6),
                (u64::from(!is_recent), 1),
                (u64::from(!place.above.favoured), 1),
                (u64::from(place.tree), 4),
                (u64::from(place.above.depth), 6),
                (u64::from(!is_dir), 1),
                // Roughly: a letter more or less must not break up a series.
                (u64::from(item.len / 16), 6),
            ] {
                key = key << bits | value.min((1 << bits) - 1);
            }
            out.push(Candidate {
                key,
                tree: place.tree,
                folder: place.id,
                at: from as u32,
                len: item.len,
                is_dir,
                is_link: item.flags & LINK != 0,
            });
            if out.len() >= self.keep * 8 {
                self.trim(out);
            }
        }
        (total, tidy)
    }

    fn trim(&self, out: &mut Vec<Candidate>) {
        if out.len() > self.keep {
            out.select_nth_unstable(self.keep);
            out.truncate(self.keep);
        }
    }
}

impl Snapshot {
    /// The best `limit` names for `query`; None when cancelled.
    ///
    /// Names that hold the words as typed come first. Only when few do are
    /// names that merely resemble them added. Generated files come last.
    pub fn search(
        &self,
        query: &Query,
        hidden: bool,
        limit: usize,
        cancel: &CancelToken,
    ) -> Option<Found> {
        if query.is_empty() || limit == 0 {
            return Some(Found::default());
        }
        let several = query.words.len() > 1;
        let words: Vec<_> = self
            .trees
            .iter()
            .map(|(t, _)| several.then(|| words_above(t, query)))
            .collect();
        let run = |forgiving: bool| {
            let pass = Pass {
                query,
                forgiving,
                hidden,
                keep: limit,
            };
            let mut best = Vec::new();
            let (mut total, mut tidy) = (0, 0);
            for (t, (tree, above)) in self.trees.iter().enumerate() {
                let next = AtomicUsize::new(0);
                let all = Mutex::new((&mut best, &mut total, &mut tidy));
                std::thread::scope(|s| {
                    for _ in 0..WORKERS {
                        s.spawn(|| {
                            let (mut out, mut name) = (Vec::new(), Name::default());
                            let mut sums = (0, 0);
                            while !cancel.is_cancelled() {
                                let from = next.fetch_add(512, Ordering::Relaxed);
                                if from >= tree.folders.len() {
                                    break;
                                }
                                for id in from..(from + 512).min(tree.folders.len()) {
                                    let Some(f) = &tree.folders[id] else { continue };
                                    let up = above[id];
                                    if up.hidden && !hidden {
                                        continue;
                                    }
                                    let place = Place {
                                        tree: t as u32,
                                        id: id as u32,
                                        folder: f,
                                        above: up,
                                        words: words[t].as_ref().map_or((0, 0), |w| w[id]),
                                        recent: self.recent.get(&(t as u32, id as u32)),
                                    };
                                    let n = pass.folder(&place, &mut name, &mut out);
                                    sums = (sums.0 + n.0, sums.1 + n.1);
                                }
                            }
                            pass.trim(&mut out);
                            let mut all = all.lock().unwrap_or_else(|e| e.into_inner());
                            all.0.append(&mut out);
                            *all.1 += sums.0;
                            *all.2 += sums.1;
                        });
                    }
                });
            }
            (best, total, tidy)
        };
        let (mut best, mut total, tidy) = run(false);
        if tidy < ENOUGH && query.words.iter().any(|w| w.slips > 0) {
            let near = run(true);
            best.extend(near.0);
            total += near.1;
        }
        if cancel.is_cancelled() {
            return None;
        }
        best.sort_unstable();
        best.truncate(limit);
        let mut hits: Vec<_> = best
            .iter()
            .filter_map(|c| {
                let tree = &self.trees[c.tree as usize].0;
                let from = c.at as usize;
                let raw = &tree.folder(c.folder)?.names()[from..from + c.len as usize];
                let name = OsString::from_vec(raw.to_vec());
                let hit = Hit {
                    path: tree.path(c.folder).join(&name),
                    name,
                    is_dir: c.is_dir,
                    is_link: c.is_link,
                    root: c.tree as usize,
                };
                Some((c.key, hit))
            })
            .collect();
        // Equals read best in the order a folder would show them.
        hits.sort_by(|(a, x), (b, y)| {
            a.cmp(b)
                .then_with(|| crate::entry::natural_cmp(&x.name, &y.name))
                .then_with(|| crate::entry::natural_cmp(x.path.as_os_str(), y.path.as_os_str()))
        });
        let hits = hits.into_iter().map(|(_, hit)| hit).collect();
        Some(Found { hits, total })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_and_both_spellings_of_them_fold_away() {
        for (from, to) in [
            ("Ångström", "angstrom"),
            ("A\u{30a}ngstro\u{308}m", "angstrom"),
            ("ÉTÉ à Łódź", "ete a lodz"),
            ("Straße", "strasse"),
            ("Tiếng Việt", "tieng viet"),
            ("Ёлка", "елка"),
            ("日本", "日本"),
        ] {
            assert_eq!(fold(from), to);
        }
    }

    #[test]
    fn slips_are_counted_as_a_person_would() {
        let n = |w: &str, t: &str, anchored| slips(w.as_bytes(), t.as_bytes(), 2, anchored);
        assert_eq!(n("invoice", "my-invoice-3", false), Some(0));
        assert_eq!(n("invoice", "my-invoice-3", true), None);
        assert_eq!(n("invocie", "invoice", true), Some(1), "swapped");
        assert_eq!(n("invice", "invoice", true), Some(1), "missing");
        assert_eq!(n("invooice", "invoice", true), Some(1), "doubled");
        assert_eq!(n("envoice", "invoice", true), Some(1), "wrong");
        assert_eq!(n("banana", "invoice", false), None);
        assert_eq!(slips::<u8>(&[b'a'; 40], b"aaa", 2, false), None);
    }

    /// The buffers are reused from name to name, and an all-ASCII comparison
    /// fills only some of them. A second word in another alphabet once met
    /// the letters of the name before.
    #[test]
    fn each_name_is_compared_with_its_own_letters() {
        let query = Query::new("raport отчет");
        let [report, other] = &query.words[..] else {
            panic!("two words")
        };
        let mut name = Name::default();
        let mut near = |raw: &str, words: [&Word; 2]| {
            name.set(raw.as_bytes(), !raw.is_ascii());
            words.map(|w| name.near(raw.as_bytes(), w).is_some())
        };
        assert_eq!(near("report отчет.txt", [report, other]), [true, true]);
        // Shorter, then longer, than the name whose letters were left over.
        assert_eq!(near("report.pdf", [report, other]), [true, false]);
        assert_eq!(near("report отчет.txt", [other, report]), [true, true]);
        let long = "report-2024-final-summary.pdf";
        assert_eq!(near(long, [report, other]), [true, false]);
    }
}
