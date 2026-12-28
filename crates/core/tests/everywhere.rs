//! Search everywhere against real folders: what is found, in which order,
//! and that the names stay true while files change underneath.

use gust_core::everywhere::{Favour, Index, Keep, Query, Root};
use gust_core::CancelToken;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

struct Home {
    dir: tempfile::TempDir,
    index: Index,
}

impl Home {
    fn new(files: &[&str]) -> Self {
        let home = Self {
            dir: tempfile::tempdir().unwrap(),
            index: Index::default(),
        };
        for f in files {
            home.add(f);
        }
        home
    }
    fn at(&self, p: &str) -> PathBuf {
        self.dir.path().join(p)
    }
    fn add(&self, p: &str) {
        let path = self.at(p);
        if p.ends_with('/') {
            fs::create_dir_all(path).unwrap();
        } else {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"").unwrap();
        }
    }
    fn root(&self) -> Root {
        Root {
            path: self.dir.path().into(),
            label: String::new(),
            trust_times: true,
            closed: Vec::new(),
        }
    }
    fn read(&self) {
        self.read_as(self.root(), false);
    }
    fn read_as(&self, root: Root, hidden: bool) {
        self.refresh(&[root], hidden, &Favour::default());
    }
    fn refresh(&self, roots: &[Root], hidden: bool, favour: &Favour) {
        self.index
            .refresh(roots, hidden, favour, &CancelToken::new(), |_| {});
    }
    fn find_as(&self, typed: &str, hidden: bool) -> Vec<String> {
        let found = self
            .index
            .snapshot()
            .search(&Query::new(typed), hidden, 100, &CancelToken::new())
            .unwrap();
        assert_eq!(found.total, found.hits.len());
        let own = |p: &Path| p.strip_prefix(self.dir.path()).unwrap().to_path_buf();
        found
            .hits
            .iter()
            .map(|h| own(&h.path).to_string_lossy().into_owned())
            .collect()
    }
    fn find(&self, typed: &str) -> Vec<String> {
        self.find_as(typed, false)
    }
    /// Make every folder look long unchanged, so times are relied on.
    fn age(&self) {
        fn walk(dir: &Path) {
            for e in fs::read_dir(dir).unwrap().flatten() {
                if e.file_type().unwrap().is_dir() {
                    walk(&e.path());
                }
            }
            let then = SystemTime::now() - Duration::from_secs(3600);
            fs::File::open(dir).unwrap().set_modified(then).unwrap();
        }
        walk(self.dir.path());
    }
}

#[test]
fn typing_mistakes_still_find_the_file() {
    let home = Home::new(&[
        "Documents/Invoice March.pdf",
        "Documents/budget-2027.xlsx",
        "Pictures/Screenshot 12.png",
        "Work/QuarterlyPresentation.odp",
        "Work/other.txt",
    ]);
    home.read();
    for typed in [
        "invoice", "invocie", "invioce", "invoce", "invoicee", "envoice", "INVOICE",
    ] {
        assert_eq!(home.find(typed), ["Documents/Invoice March.pdf"], "{typed}");
    }
    assert_eq!(home.find("bugdet"), ["Documents/budget-2027.xlsx"]);
    assert_eq!(home.find("screnshot"), ["Pictures/Screenshot 12.png"]);
    assert_eq!(
        home.find("presentatoin"),
        ["Work/QuarterlyPresentation.odp"]
    );
    assert_eq!(
        home.find("prezentatoin"),
        ["Work/QuarterlyPresentation.odp"],
        "two slips"
    );
    assert!(home.find("zebra").is_empty());
    assert!(
        home.find("xl9").is_empty() && home.find("pfd").is_empty(),
        "short words are exact"
    );
}

#[test]
fn words_match_in_any_order_and_in_the_folders_above() {
    let home = Home::new(&[
        "Pictures/Norway/IMG_2026_001.jpg",
        "Pictures/Norway/notes.txt",
        "Pictures/Sweden/IMG_2026_002.jpg",
        "2026 norway plan.md",
        "norway-2026.pdf",
    ]);
    home.read();
    let both = home.find("norway 2026");
    assert_eq!(
        both,
        [
            "norway-2026.pdf",
            "2026 norway plan.md",
            "Pictures/Norway/IMG_2026_001.jpg"
        ]
    );
    let mut turned = home.find("2026 norway");
    turned.sort();
    let mut same = both.clone();
    same.sort();
    assert_eq!(turned, same);
    assert_eq!(
        home.find("norwya 2026").last(),
        both.last(),
        "a slip in the folder's name"
    );
    assert_eq!(home.find("norway/notes"), ["Pictures/Norway/notes.txt"]);
    // A folder's own name does not drag in everything inside it.
    assert_eq!(
        home.find("norway"),
        ["Pictures/Norway", "norway-2026.pdf", "2026 norway plan.md"]
    );
}

#[test]
fn better_matches_come_first_and_generated_files_last() {
    let home = Home::new(&[
        "app/node_modules/report/",
        "app/node_modules/report/report.js",
        "app/target/CACHEDIR.TAG",
        "app/target/report.o",
        "a/annual-report.pdf",
        "a/misreported.txt",
        "a/b/c/report-old.pdf",
        "report.pdf",
        "SalesReport.pdf",
        "a/raport.txt",
    ]);
    home.read();
    assert_eq!(
        home.find("report"),
        [
            "report.pdf",
            "a/b/c/report-old.pdf",
            "SalesReport.pdf",
            "a/annual-report.pdf",
            "a/misreported.txt",
            "app/node_modules/report",
            "app/target/report.o",
            "app/node_modules/report/report.js",
        ],
        "enough real matches: nothing that merely resembles the word"
    );
}

#[test]
fn a_series_stays_in_order() {
    let home = Home::new(&["p/photo-2.jpg", "p/photo-10.jpg", "p/photo-1.webp"]);
    home.read();
    assert_eq!(
        home.find("photo"),
        ["p/photo-1.webp", "p/photo-2.jpg", "p/photo-10.jpg"]
    );
}

#[test]
fn as_typed_always_comes_before_nearly() {
    let home = Home::new(&["x/invoke.sh", "x/invoice.pdf", "invoide"]);
    home.read();
    assert_eq!(home.find("invoice"), ["x/invoice.pdf", "invoide"]);
}

#[test]
fn recent_files_and_pinned_folders_break_ties() {
    let home = Home::new(&["a/plan.txt", "b/plan.txt", "c/plan.txt", "d/plan.txt"]);
    home.read();
    assert_eq!(home.find("plan")[0], "a/plan.txt");
    let favour = Favour {
        recent: vec![home.at("d/plan.txt"), home.at("gone/plan.txt")],
        folders: vec![home.at("c")],
    };
    home.refresh(&[home.root()], false, &favour);
    assert_eq!(
        home.find("plan"),
        ["d/plan.txt", "c/plan.txt", "a/plan.txt", "b/plan.txt"]
    );
}

#[test]
fn accents_other_scripts_and_odd_bytes() {
    let home = Home::new(&["Ångström.txt", "cafe\u{301}.md", "отчёт.pdf", "請求書.pdf"]);
    let odd = std::ffi::OsStr::from_bytes(b"report\xff\n.txt");
    fs::write(home.dir.path().join(odd), b"").unwrap();
    home.read();
    assert_eq!(home.find("angstrom"), ["Ångström.txt"]);
    assert_eq!(home.find("ångström"), ["Ångström.txt"]);
    assert_eq!(home.find("café"), ["cafe\u{301}.md"]);
    assert_eq!(home.find("отчет"), ["отчёт.pdf"]);
    assert_eq!(
        home.find("очтет"),
        ["отчёт.pdf"],
        "slips count letters, not bytes"
    );
    assert_eq!(home.find("請求"), ["請求書.pdf"]);
    let found = home
        .index
        .snapshot()
        .search(&Query::new("report"), false, 9, &CancelToken::new())
        .unwrap();
    assert_eq!(
        found.hits[0].name, odd,
        "the exact bytes, so it can be opened"
    );
    assert!(found.hits[0].path.exists());
}

#[test]
fn a_dialog_finds_only_what_it_can_use() {
    let home = Home::new(&[
        "Work/plan.pdf",
        "Work/plan.txt",
        "plans/old.txt",
        "Work/PLAN.PDF",
    ]);
    // Where it leads is not known here, so a dialog is offered it.
    std::os::unix::fs::symlink("plans", home.at("Work/planned")).unwrap();
    home.read();
    let find = |keep: Keep| {
        let query = Query::new("plan").keeping(keep);
        let names = home.index.snapshot();
        let found = names.search(&query, false, 9, &CancelToken::new()).unwrap();
        assert_eq!(found.total, found.hits.len(), "and counts only those");
        let mut names: Vec<_> = found.hits.into_iter().map(|h| h.name).collect();
        names.sort();
        names
    };
    assert_eq!(find(Keep::Folders), ["planned", "plans"]);
    let pdf = Keep::Matching(vec!["*.pdf".into()]);
    assert_eq!(find(pdf), ["PLAN.PDF", "plan.pdf", "planned", "plans"]);
    assert_eq!(find(Keep::Matching(Vec::new())), find(Keep::All));
    assert_eq!(find(Keep::All).len(), 5);
}

#[test]
fn hidden_files_only_when_they_are_shown() {
    let home = Home::new(&[".config/app/settings.toml", ".settings", "settings.txt"]);
    home.read();
    assert_eq!(home.find("settings"), ["settings.txt"]);
    let before = home.index.snapshot().items();
    home.read_as(home.root(), true);
    assert!(
        home.index.snapshot().items() > before,
        "now read, not before"
    );
    assert_eq!(home.find("settings"), ["settings.txt"], "still not shown");
    let all = home.find_as("settings", true);
    assert_eq!(all.len(), 3, "{all:?}");
}

#[test]
fn changes_are_picked_up_and_unchanged_folders_are_left_alone() {
    let home = Home::new(&[
        "a/one.txt",
        "a/deep/er/two.txt",
        "b/three.txt",
        "b/sub/four.txt",
    ]);
    home.age();
    home.read();
    let count = home.index.snapshot().folders();
    fs::remove_file(home.at("a/one.txt")).unwrap();
    home.add("a/deep/er/new/fresh.txt");
    fs::rename(home.at("b"), home.at("renamed")).unwrap();
    home.read();
    assert!(home.find("one").is_empty());
    assert_eq!(home.find("fresh"), ["a/deep/er/new/fresh.txt"]);
    assert_eq!(home.find("two"), ["a/deep/er/two.txt"]);
    assert_eq!(home.find("four"), ["renamed/sub/four.txt"]);
    assert_eq!(home.index.snapshot().folders(), count + 1);
    fs::remove_dir_all(home.at("renamed")).unwrap();
    home.read();
    assert!(home.find("four").is_empty() && home.find("three").is_empty());
    // Slots of removed folders are used again without mixing anything up.
    home.add("again/x/five.txt");
    home.read();
    assert_eq!(home.find("five"), ["again/x/five.txt"]);
    assert_eq!(home.find("two"), ["a/deep/er/two.txt"]);
}

#[test]
fn two_changes_within_one_tick_of_the_clock_are_both_seen() {
    let home = Home::new(&["a/first.txt"]);
    home.read();
    let then = fs::metadata(home.at("a")).unwrap().modified().unwrap();
    home.add("a/second.txt");
    fs::File::open(home.at("a"))
        .unwrap()
        .set_modified(then)
        .unwrap();
    home.read();
    assert_eq!(home.find("second"), ["a/second.txt"]);
}

#[test]
fn a_drive_without_reliable_times_is_read_again() {
    let home = Home::new(&["a/first.txt"]);
    home.age();
    let root = Root {
        trust_times: false,
        ..home.root()
    };
    home.read_as(root.clone(), false);
    home.add("a/second.txt");
    home.age(); // another system changed it and left the time alone
    home.read_as(root, false);
    assert_eq!(home.find("second"), ["a/second.txt"]);
}

#[test]
fn a_place_on_the_network_is_named_but_never_entered() {
    let home = Home::new(&["NAS/far.txt", "near.txt"]);
    home.age();
    let root = Root {
        closed: vec![home.at("NAS")],
        ..home.root()
    };
    home.read_as(root.clone(), false);
    assert_eq!(home.find("nas"), ["NAS"]);
    assert!(home.find("far").is_empty());
    // Unmounted, it is an ordinary folder; mounted again, it is let go.
    home.read();
    assert_eq!(home.find("far"), ["NAS/far.txt"]);
    home.read_as(root, false);
    assert!(home.find("far").is_empty());
    home.add("other/thing.txt");
    home.read_as(
        Root {
            closed: vec![home.at("NAS")],
            ..home.root()
        },
        false,
    );
    assert_eq!(home.find("thing"), ["other/thing.txt"]);
}

#[test]
fn links_are_listed_and_never_followed() {
    let home = Home::new(&["real/inside.txt"]);
    std::os::unix::fs::symlink(home.dir.path(), home.at("real/loop")).unwrap();
    std::os::unix::fs::symlink("nowhere", home.at("broken-link")).unwrap();
    home.read();
    assert_eq!(home.find("inside"), ["real/inside.txt"]);
    assert_eq!(home.find("loop"), ["real/loop"]);
    assert_eq!(home.find("broken"), ["broken-link"]);
}

#[test]
fn a_drive_that_is_gone_is_forgotten_and_home_ranks_first() {
    let home = Home::new(&["x/y/photo.jpg"]);
    let stick = Home::new(&["photo.jpg", "deep/photo.jpg"]);
    let both = [
        home.root(),
        Root {
            label: "Stick".into(),
            ..stick.root()
        },
    ];
    let find = |index: &Index| {
        let s = index.snapshot();
        let found = s
            .search(&Query::new("photo"), false, 9, &CancelToken::new())
            .unwrap();
        found.hits.iter().map(|h| h.root).collect::<Vec<_>>()
    };
    home.index.refresh(
        &both,
        false,
        &Favour::default(),
        &CancelToken::new(),
        |_| {},
    );
    assert_eq!(find(&home.index), [0, 1, 1]);
    home.index.refresh(
        &both[..1],
        false,
        &Favour::default(),
        &CancelToken::new(),
        |_| {},
    );
    assert_eq!(find(&home.index), [0]);
}

#[test]
fn cancelling_keeps_what_was_read_and_the_next_time_finishes() {
    let home = Home::new(&["a/one.txt", "b/two.txt"]);
    let stopped = CancelToken::new();
    stopped.cancel();
    home.index
        .refresh(&[home.root()], false, &Favour::default(), &stopped, |_| {});
    assert!(home.index.snapshot().reading, "it says it is not complete");
    assert!(home
        .index
        .snapshot()
        .search(&Query::new("one"), false, 9, &stopped)
        .is_none());
    let mut last = None;
    home.index.refresh(
        &[home.root()],
        false,
        &Favour::default(),
        &CancelToken::new(),
        |s| last = Some(s.reading),
    );
    assert_eq!(last, Some(false));
    assert_eq!(home.find("one"), ["a/one.txt"]);
}

#[test]
fn only_the_best_are_returned_but_all_are_counted() {
    let home = Home::new(&[]);
    for i in 0..400 {
        home.add(&format!("d{}/note-{i:03}.txt", i % 7));
    }
    home.add("z/note.txt");
    home.read();
    let found = home
        .index
        .snapshot()
        .search(&Query::new("note"), false, 10, &CancelToken::new())
        .unwrap();
    assert_eq!((found.total, found.hits.len()), (401, 10));
    assert_eq!(
        found.hits[0].name, "note.txt",
        "the exact one, wherever it was read"
    );
}
