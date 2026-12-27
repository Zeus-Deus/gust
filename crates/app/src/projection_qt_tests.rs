//! Real CXX-Qt object, signal observers and QPersistentModelIndex on Qt 6.
use super::*;
use cxx_qt_lib::QCoreApplication;
use std::os::unix::ffi::OsStringExt;
use std::time::{Duration, Instant};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "gust-projection-qt-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        for i in 0..1000 {
            std::fs::write(root.join("a").join(format!("file{i:04}")), b"data").unwrap();
        }
        std::fs::write(root.join("b/only-b"), b"b").unwrap();
        Self(root)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn wait(
    app: &QCoreApplication,
    model: &qobject::DirModel,
    condition: impl Fn(&qobject::DirModel) -> bool,
) {
    let until = Instant::now() + Duration::from_secs(15);
    while !condition(model) {
        assert!(
            Instant::now() < until,
            "Qt model timed out: {}",
            model.state_json()
        );
        app.process_events();
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn request_delete_plan(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
) -> serde_json::Value {
    let received = std::sync::Arc::new(std::sync::Mutex::new(None));
    let output = received.clone();
    let _connection = model.pin_mut().on_delete_plan_ready(move |_, plan| {
        *output.lock().unwrap() = Some(serde_json::from_str(&plan.to_string()).unwrap());
    });
    assert_eq!(model.pin_mut().request_delete_plan().to_string(), "");
    wait(app, model, |_| received.lock().unwrap().is_some());
    let plan = received.lock().unwrap().take().unwrap();
    plan
}

fn smb_consent_survives_same_folder_reload_and_is_discarded_on_navigation(
    app: &QCoreApplication,
    fixture: &Fixture,
) {
    let origin = fixture.0.join("smb-consent-origin");
    let share = fixture.0.join("smb-consent-share");
    std::fs::create_dir(&origin).unwrap();
    std::fs::create_dir(&share).unwrap();
    let mut model = qobject::gust_test_new_model();
    model.pin_mut().navigate_path(origin.clone());
    wait(app, &model, |m| {
        m.settled && m.key == LocationKey::local(&origin)
    });

    let mount_path = share.clone();
    let (finish_mount, mount_ready) = std::sync::mpsc::channel();
    model
        .pin_mut()
        .place_op("share", String::new(), "Mounting".into(), move || {
            mount_ready.recv().unwrap();
            PlaceOutcome::ConfirmShare(mount_path)
        });
    let starting_generation = model.generation;
    model.pin_mut().reload();
    assert_ne!(model.generation, starting_generation);
    finish_mount.send(()).unwrap();
    wait(app, &model, |m| m.share_open_pending() && m.settled);

    let before_confirmation = model.generation;
    model.pin_mut().reload();
    assert_ne!(model.generation, before_confirmation);
    assert!(model.share_open_pending());
    model.pin_mut().share_finish(true);
    wait(app, &model, |m| {
        m.settled && m.key == LocationKey::local(&share)
    });
    assert!(!model.share_open_pending());

    let mount_path = share.clone();
    model
        .pin_mut()
        .place_op("share", String::new(), "Mounting".into(), move || {
            PlaceOutcome::ConfirmShare(mount_path)
        });
    wait(app, &model, |m| m.share_open_pending());
    model.pin_mut().navigate_path(origin.clone());
    assert!(!model.share_open_pending());
    model.pin_mut().share_finish(true);
    wait(app, &model, |m| {
        m.settled && m.key == LocationKey::local(&origin)
    });
    model.pin_mut().stop_watch();
}

#[test]
fn actual_qt_navigation_layout_persistent_mapping_metadata_and_hold() {
    let app = QCoreApplication::new();
    let app = app.as_ref().unwrap();
    let fixture = Fixture::new();
    let raw = std::ffi::OsString::from_vec(vec![b'r', 0xff, b'\n']);
    std::fs::create_dir(fixture.0.join("a").join(&raw)).unwrap();
    let mut model = qobject::gust_test_new_model();
    qobject::gust_test_attach_probe(model.pin_mut());
    model.pin_mut().navigate_path(fixture.0.join("a"));
    wait(app, &model, |m| m.settled && m.count == 1001);
    // Chooser Enter uses the same raw token boundary as ordinary navigation.
    assert_eq!(model.pin_mut().chooser_enter(0).to_string(), "folder");
    let raw_key = LocationKey::local(fixture.0.join("a").join(&raw));
    wait(app, &model, |m| m.settled && m.key == raw_key);
    assert_eq!(model.count, 0);
    model.pin_mut().navigate_path(fixture.0.join("a"));
    wait(app, &model, |m| m.settled && m.count == 1001);
    model
        .pin_mut()
        .apply_sort_to(&QString::from("name"), true, false);
    wait(app, &model, |m| !m.sort_pending && m.frame.sort.ascending);
    let before_sort = probe(&model);
    let old_path = model.path_of_row(200).unwrap();
    qobject::gust_test_remember_index(model.pin_mut(), 200);
    model.pin_mut().focus_row(200);
    model
        .pin_mut()
        .apply_sort_to(&QString::from("name"), false, false);
    wait(app, &model, |m| !m.sort_pending && !m.frame.sort.ascending);
    let probe: serde_json::Value =
        serde_json::from_str(&qobject::gust_test_probe_state(&model).to_string()).unwrap();
    assert_eq!(probe["ok"], true, "{probe}");
    assert_eq!(
        probe["layouts"].as_u64().unwrap(),
        before_sort["layouts"].as_u64().unwrap() + 1
    );
    assert_eq!(model.path_of_row(model.cursor), Some(old_path));
    assert_eq!(probe["persistent_row"], model.cursor);
    assert_eq!(model.published_row(200), -1);
    // The old row still names A while B is requested and held.
    model.pin_mut().hold_live_updates(true);
    model
        .chooser_token
        .store(7, std::sync::atomic::Ordering::SeqCst);
    model.pin_mut().navigate_path(fixture.0.join("b"));
    assert_ne!(
        model
            .chooser_token
            .load(std::sync::atomic::Ordering::SeqCst),
        7,
        "Save checks expire on requested navigation, before held publication"
    );
    assert!(!model.chooser_accept(&QString::default()).is_empty());
    assert_eq!(model.key, LocationKey::local(fixture.0.join("a")));
    assert!(model
        .path_of_row(0)
        .unwrap()
        .starts_with(fixture.0.join("a")));
    wait(app, &model, |m| m.runtime.slots()["completion"] == true);
    assert!(!model.settled);
    assert_eq!(model.key, LocationKey::local(fixture.0.join("a")));
    model.pin_mut().hold_live_updates(false);
    wait(app, &model, |m| m.settled && m.count == 1);
    assert_eq!(model.path_of_row(0), Some(fixture.0.join("b/only-b")));
    pending_selection_refuses_readonly_targets_and_recovers(app, &mut model, &fixture);
    let same_folder = model.location_token();
    assert_eq!(
        model
            .pin_mut()
            .copy_selection_to_token(&same_folder)
            .to_string(),
        "already there"
    );
    assert_eq!(
        model
            .pin_mut()
            .move_selection_to_token(&same_folder)
            .to_string(),
        "already there"
    );
    assert!(!model.job_running());
    let before_filter: serde_json::Value =
        serde_json::from_str(&qobject::gust_test_probe_state(&model).to_string()).unwrap();
    model.pin_mut().set_filter_text(&QString::from("only"));
    wait(app, &model, |m| {
        !m.filter_pending && m.shown_filter.to_string() == "only"
    });
    let after_filter: serde_json::Value =
        serde_json::from_str(&qobject::gust_test_probe_state(&model).to_string()).unwrap();
    assert_eq!(model.cursor, 0);
    assert!(after_filter["cursors"].as_u64().unwrap() > before_filter["cursors"].as_u64().unwrap());
    // A patch for the old listing/request cannot fill this same numerical row.
    let generation = model.frame.all.generation;
    let listing = model.frame.all.listing;
    let request = model.meta_request;
    model.pin_mut().apply_row_meta(
        generation,
        listing - 1,
        request,
        vec![(
            0,
            "only-b".into(),
            Some(gust_core::entry::Metadata {
                size: 987,
                ..Default::default()
            }),
        )],
        false,
    );
    assert_ne!(model.entry_at(0).unwrap().meta.map(|m| m.size), Some(987));
    // Raw directory activation survives invalid UTF-8 and display escaping.
    model.pin_mut().navigate_path(fixture.0.join("a"));
    wait(app, &model, |m| m.settled && m.count == 1001);
    let rawrow = model
        .frame
        .visible
        .iter()
        .position(|&i| model.frame.all[i].name == raw)
        .unwrap() as i32;
    assert_eq!(
        model.entry_token(rawrow).to_string(),
        LocationKey::local(fixture.0.join("a").join(&raw)).to_token()
    );
    assert_eq!(model.pin_mut().activate(rawrow).to_string(), "dir");
    wait(app, &model, |m| {
        m.settled && m.key.as_path() == Some(fixture.0.join("a").join(&raw).as_path())
    });
    assert_eq!(
        model.key.as_path(),
        Some(fixture.0.join("a").join(&raw).as_path())
    );
    let probe: serde_json::Value =
        serde_json::from_str(&qobject::gust_test_probe_state(&model).to_string()).unwrap();
    assert_eq!(probe["ok"], true, "{probe}");
    assert_eq!(probe["open"], false);
    assert!(probe["resets"].as_u64().unwrap() >= 4);
    // Distinct invalid byte names can have the same QString display. A
    // raw location transition still notifies session/history/view observers.
    let collision_a = fixture
        .0
        .join(std::ffi::OsString::from_vec(vec![b'b', 0xfe]));
    let collision_b = fixture
        .0
        .join(std::ffi::OsString::from_vec(vec![b'b', 0xff]));
    std::fs::create_dir(&collision_a).unwrap();
    std::fs::create_dir(&collision_b).unwrap();
    model.pin_mut().navigate_path(collision_a.clone());
    wait(app, &model, |m| {
        m.settled && m.key.as_path() == Some(collision_a.as_path())
    });
    let display = model.location.to_string();
    let before: serde_json::Value =
        serde_json::from_str(&qobject::gust_test_probe_state(&model).to_string()).unwrap();
    model
        .pin_mut()
        .navigate_token(&QString::from(&LocationKey::local(&collision_b).to_token()));
    assert_eq!(model.key.as_path(), Some(collision_a.as_path()));
    wait(app, &model, |m| {
        m.settled && m.key.as_path() == Some(collision_b.as_path())
    });
    assert_eq!(display, model.location.to_string());
    let after: serde_json::Value =
        serde_json::from_str(&qobject::gust_test_probe_state(&model).to_string()).unwrap();
    assert_eq!(
        after["locations"].as_u64().unwrap(),
        before["locations"].as_u64().unwrap() + 1
    );
    assert_eq!(after["ok"], true);
    assert_eq!(model.entry_token(-1).to_string(), "");
    for bad in [
        "/tmp/plain-text",
        "local:00",
        "local:72656c6174697665",
        "sftp:2f746d70",
    ] {
        assert!(model
            .pin_mut()
            .copy_selection_to_token(&QString::from(bad))
            .to_string()
            .contains("Invalid destination token"));
        assert!(model
            .pin_mut()
            .move_selection_to_token(&QString::from(bad))
            .to_string()
            .contains("Invalid destination token"));
        assert!(model
            .drag_preview_into_token(&QString::from(bad), 1)
            .to_string()
            .contains("Invalid destination token"));
        assert!(model
            .pin_mut()
            .drag_drop_into_token(&QString::from(bad), 1)
            .to_string()
            .contains("Invalid destination token"));
    }
    typed_destination_tokens_match_actual_navigation(app, &mut model, &fixture);
    permission_refresh_focus_stays_in_its_folder(app, &mut model, &fixture);
    newer_focus_survives_held_relist(app, &mut model, &fixture);
    a_folder_made_in_a_dialog_becomes_its_choice(app, &mut model, &fixture);
    asked_for_hidden_entry_takes_the_cursor(app, &mut model, &fixture);
    equal_viewport_filter_measures_new_folders(app, &mut model, &fixture);
    publication_attribution_reenters_qt(app, &fixture);
    marks_do_not_reset_or_layout(app, &mut model, &fixture);
    search_rows_and_return_target_belong_to_their_query(app, &mut model, &fixture);
    failed_search_releases_the_pane_without_exposing_old_rows(app, &mut model, &fixture);
    search_output_uses_latest_presentation_and_rejects_replacement(app, &mut model, &fixture);
    search_survives_automatic_origin_relist_and_job_completion(app, &mut model, &fixture);
    bounded_cache_renewal_and_cancelled_publications(app, &mut model, &fixture);
    folder_size_job_and_undo_use_fresh_backing(app, &mut model, &fixture);
    model.pin_mut().stop_watch();
    drop(model);
    app.process_events();
    quick_look_facts_are_async_and_ignore_superseded_reads(app, &fixture);
    smb_consent_survives_same_folder_reload_and_is_discarded_on_navigation(app, &fixture);
    empty_file_worker_remains_responsive(app, &fixture);
    conflict_metadata_worker_remains_responsive(app, &fixture);
}

struct IoGate {
    entered: std::sync::mpsc::Receiver<()>,
    release: std::sync::mpsc::Sender<()>,
}

fn block_io() -> (Box<dyn FnOnce() + Send>, IoGate) {
    let (enter, entered) = std::sync::mpsc::channel();
    let (release, resume) = std::sync::mpsc::channel();
    let hook = Box::new(move || {
        enter.send(()).unwrap();
        resume.recv_timeout(Duration::from_secs(8)).unwrap();
    });
    (hook, IoGate { entered, release })
}

fn empty_file_worker_remains_responsive(app: &QCoreApplication, fixture: &Fixture) {
    let origin = fixture.0.join("create-worker");
    let other = fixture.0.join("b");
    std::fs::create_dir(&origin).unwrap();
    let mut model = qobject::gust_test_new_model();
    model.pin_mut().navigate_path(origin.clone());
    wait(app, &model, |m| {
        m.settled && m.key == LocationKey::local(&origin)
    });
    let replies = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let output = replies.clone();
    let _finished = model
        .pin_mut()
        .on_new_file_finished(move |_, ticket, error| {
            output.lock().unwrap().push((ticket, error.to_string()));
        });

    let (hook, gate) = block_io();
    model.pin_mut().rust_mut().new_file_before_io = Some(hook);
    let timer = Instant::now();
    assert!(model
        .pin_mut()
        .new_file(&QString::from("blank.txt"), 1)
        .is_empty());
    assert!(
        timer.elapsed() < Duration::from_secs(1),
        "creation blocked Qt"
    );
    gate.entered.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(!origin.join("blank.txt").exists());
    app.process_events();
    assert!(replies.lock().unwrap().is_empty());
    gate.release.send(()).unwrap();
    wait(app, &model, |m| {
        m.entry_at(m.cursor).is_some_and(|e| e.name == "blank.txt")
            && replies.lock().unwrap().len() == 1
    });
    assert_eq!(std::fs::read(origin.join("blank.txt")).unwrap(), b"");
    assert_eq!(replies.lock().unwrap()[0], (1, String::new()));

    let (hook, gate) = block_io();
    model.pin_mut().rust_mut().new_file_before_io = Some(hook);
    assert!(model
        .pin_mut()
        .new_file(&QString::from("old-folder.txt"), 2)
        .is_empty());
    gate.entered.recv_timeout(Duration::from_secs(3)).unwrap();
    let token = model.new_file_work.as_ref().unwrap().1.clone();
    model.pin_mut().navigate_path(other.clone());
    wait(app, &model, |m| {
        m.settled && m.key == LocationKey::local(&other)
    });
    assert!(token.is_cancelled());
    gate.release.send(()).unwrap();
    wait(app, &model, |_| origin.join("old-folder.txt").exists());
    assert!(!other.join("old-folder.txt").exists());
    // A fresh completion gives Qt a chance to drain the earlier worker reply.
    assert!(model
        .pin_mut()
        .new_file(&QString::from("fresh.txt"), 3)
        .is_empty());
    wait(app, &model, |_| {
        replies
            .lock()
            .unwrap()
            .iter()
            .any(|(ticket, _)| *ticket == 3)
    });
    assert_eq!(
        *replies.lock().unwrap(),
        [(1, String::new()), (3, String::new())]
    );
    model.pin_mut().stop_watch();
}

fn conflict_metadata_worker_remains_responsive(app: &QCoreApplication, fixture: &Fixture) {
    let incoming = fixture.0.join("incoming-worker");
    let dest = fixture.0.join("dest-worker");
    std::fs::create_dir(&incoming).unwrap();
    std::fs::create_dir(&dest).unwrap();
    let source = incoming.join("same.txt");
    let existing = dest.join("same.txt");
    std::fs::write(&source, b"incoming").unwrap();
    std::fs::write(&existing, b"old").unwrap();
    let request = || gust_ops::jobs::Request::Copy {
        sources: vec![source.clone()],
        dest_dir: dest.clone(),
    };
    let mut model = qobject::gust_test_new_model();
    model.pin_mut().navigate_path(dest.clone());
    wait(app, &model, |m| {
        m.settled && m.key == LocationKey::local(&dest)
    });
    let (hook, gate) = block_io();
    model.pin_mut().rust_mut().conflict_before_io = Some(hook);
    let timer = Instant::now();
    assert_eq!(
        model.pin_mut().begin_transfer(request(), false).to_string(),
        NEEDS_ANSWERS
    );
    assert_eq!(model.conflict_json().to_string(), NEEDS_ANSWERS);
    assert!(
        timer.elapsed() < Duration::from_secs(1),
        "conflict metadata blocked Qt"
    );
    gate.entered.recv_timeout(Duration::from_secs(3)).unwrap();
    app.process_events();
    assert_eq!(model.conflict_json().to_string(), NEEDS_ANSWERS);
    gate.release.send(()).unwrap();
    wait(app, &model, |m| {
        m.conflict_json().to_string().starts_with('{')
    });
    let display: serde_json::Value =
        serde_json::from_str(&model.conflict_json().to_string()).unwrap();
    assert_eq!(display["name"], "same.txt");
    assert_eq!(display["existingSize"], "3 B");
    assert_eq!(display["incomingSize"], "8 B");
    model.pin_mut().conflict_cancel();

    let (hook, gate) = block_io();
    model.pin_mut().rust_mut().conflict_before_io = Some(hook);
    assert_eq!(
        model.pin_mut().begin_transfer(request(), false).to_string(),
        NEEDS_ANSWERS
    );
    gate.entered.recv_timeout(Duration::from_secs(3)).unwrap();
    let token = model.pending.as_ref().unwrap().display_cancel.clone();
    let other = fixture.0.join("b");
    model.pin_mut().navigate_path(other.clone());
    wait(app, &model, |m| {
        m.settled && m.key == LocationKey::local(&other)
    });
    assert!(token.is_cancelled());
    gate.release.send(()).unwrap();
    app.process_events();
    assert!(model.conflict_json().is_empty());
    assert_eq!(std::fs::read(existing).unwrap(), b"old");
    model.pin_mut().stop_watch();
}

fn quick_look_facts_are_async_and_ignore_superseded_reads(
    app: &QCoreApplication,
    fixture: &Fixture,
) {
    let dir = fixture.0.join("quick-look-facts");
    std::fs::create_dir(&dir).unwrap();
    let first = dir.join("first.txt");
    std::fs::write(&first, "old first file\n").unwrap();
    std::fs::write(dir.join("second.txt"), "second file\n").unwrap();
    let mut model = qobject::gust_test_new_model();
    model.pin_mut().navigate_path(dir);
    wait(app, &model, |m| m.settled && m.count == 2);
    assert_eq!(model.path_of_row(0).as_ref(), Some(&first));

    let facts = |model: &qobject::DirModel| {
        serde_json::from_str::<serde_json::Value>(&model.peek_facts.to_string()).unwrap_or_default()
    };
    let seed: serde_json::Value = serde_json::from_str(&model.peek_row(0).to_string()).unwrap();
    assert_eq!(seed["name"], "first.txt");
    assert_eq!(seed["loading"], true);
    assert_eq!(seed["facts"], serde_json::json!([]));
    assert_eq!(seed["noPreview"], "");
    assert!(seed.get("lines").is_none());

    let ui_thread = std::thread::current().id();
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    model.pin_mut().preview_track(0);
    let stale = model
        .pin_mut()
        .start_peek_facts(move |path, contents, show_program| {
            assert_ne!(
                std::thread::current().id(),
                ui_thread,
                "Quick Look read ran on the GUI thread"
            );
            let json = qobject::DirModel::peek_json(path, contents, show_program);
            started_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            json
        })
        .unwrap();
    started_rx.recv_timeout(Duration::from_secs(10)).unwrap();

    // We can select another row and receive its facts while the first
    // worker is still held. Returning to the first path requires new facts.
    model.pin_mut().preview_track(1);
    model.pin_mut().request_peek_facts();
    wait(app, &model, |m| facts(m)["lines"][0] == "second file");
    assert_eq!(facts(&model)["kindWords"], "Plain text");

    std::fs::write(&first, "fresh first file\n").unwrap();
    model.pin_mut().preview_track(0);
    model.pin_mut().request_peek_facts();
    wait(app, &model, |m| facts(m)["lines"][0] == "fresh first file");
    release_tx.send(()).unwrap();
    stale.join().unwrap();
    app.process_events();
    assert_eq!(facts(&model)["lines"][0], "fresh first file");
    model.pin_mut().preview_track(-1);
    model.pin_mut().stop_watch();
}

// Keep one QCoreApplication for the real QObject tests in this process.
fn pending_selection_refuses_readonly_targets_and_recovers(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    const REFUSAL: &str = "Selection is still being applied; wait and try again.";
    let path = fixture.0.join("b/only-b");
    let destination = QString::from(fixture.0.join("a").to_string_lossy().as_ref());
    let destination_token = QString::from(&LocationKey::local(fixture.0.join("a")).to_token());
    model.pin_mut().drag_begin(0);
    assert_eq!(model.drag_count(), 1);
    let before_mime = model.drag_mime_json().to_string();
    let mime: serde_json::Value = serde_json::from_str(&before_mime).unwrap();
    assert!(!mime["uris"].as_str().unwrap().is_empty());
    assert!(!mime["gnome"].as_str().unwrap().is_empty());
    assert_eq!(mime["text"], path.to_string_lossy().as_ref());
    let before_preview = model.drag_preview_into(&destination, 1).to_string();
    assert_ne!(before_preview, REFUSAL);
    assert_eq!(
        model
            .drag_preview_into_token(&destination_token, 1)
            .to_string(),
        before_preview
    );
    assert_eq!(model.custom_targets().len(), 1);
    let before_custom: serde_json::Value =
        serde_json::from_str(&model.custom_actions_json().to_string()).unwrap();
    assert!(before_custom["actions"].is_array());
    assert!(before_custom["problems"].is_array());
    let enumerations = CUSTOM_ACTION_ENUMERATIONS.load(std::sync::atomic::Ordering::Relaxed);

    model.pin_mut().sel_only(0);
    assert!(model.selection_pending);
    assert!(!model.chooser_accept(&QString::default()).is_empty());
    // Even an invalid row must refuse before constructing its target/plan.
    assert_eq!(model.drag_preview(i32::MAX, 1).to_string(), REFUSAL);
    assert_eq!(
        model.drag_preview_into(&destination, 1).to_string(),
        REFUSAL
    );
    assert_eq!(
        model
            .drag_preview_into_token(&destination_token, 1)
            .to_string(),
        REFUSAL
    );
    assert_eq!(
        model.pin_mut().drag_drop_on_row(i32::MAX, 1).to_string(),
        REFUSAL
    );
    assert!(!model.job_running());
    assert_eq!(model.pin_mut().clip_copy(0).to_string(), REFUSAL);
    assert!(model.target_paths().is_empty());
    let pending_mime: serde_json::Value =
        serde_json::from_str(&model.drag_mime_json().to_string()).unwrap();
    for key in ["uris", "text", "gnome"] {
        assert_eq!(pending_mime[key], "", "pending drag exported {key}");
    }
    assert_eq!(pending_mime["refusal"], REFUSAL);
    assert!(model.custom_targets().is_empty());
    let pending_custom: serde_json::Value =
        serde_json::from_str(&model.custom_actions_json().to_string()).unwrap();
    assert_eq!(pending_custom["actions"], serde_json::json!([]));
    assert_eq!(pending_custom["problems"], serde_json::json!([REFUSAL]));
    assert_eq!(
        CUSTOM_ACTION_ENUMERATIONS.load(std::sync::atomic::Ordering::Relaxed),
        enumerations,
        "pending custom request entered action loading"
    );

    wait(app, model, |m| !m.selection_pending);
    assert_eq!(model.target_paths(), vec![path.clone()]);
    assert_eq!(model.drag_mime_json().to_string(), before_mime);
    assert_eq!(
        model.drag_preview_into(&destination, 1).to_string(),
        before_preview
    );
    assert_eq!(
        model
            .drag_preview_into_token(&destination_token, 1)
            .to_string(),
        before_preview
    );
    let targets = model.custom_targets();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].path, path);
    assert!(!targets[0].is_dir);
    let recovered_custom: serde_json::Value =
        serde_json::from_str(&model.custom_actions_json().to_string()).unwrap();
    assert!(recovered_custom["actions"].is_array());
    assert!(recovered_custom["problems"].is_array());
    assert_eq!(
        CUSTOM_ACTION_ENUMERATIONS.load(std::sync::atomic::Ordering::Relaxed),
        enumerations + 1
    );
    model.pin_mut().drag_end();
    assert!(!model.drag_hold);
}

fn probe(model: &qobject::DirModel) -> serde_json::Value {
    serde_json::from_str(&qobject::gust_test_probe_state(model).to_string()).unwrap()
}
fn marks_do_not_reset_or_layout(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    model.pin_mut().navigate_path(fixture.0.join("a"));
    wait(app, model, |m| {
        m.settled && m.count == 1001 && !m.sort_pending
    });
    let before = probe(model);
    let publications = model.callbacks.publications.json();
    let request = model.request_revision;
    assert!(!model.pin_mut().clip_copy(1).to_string().contains("nothing"));
    wait(app, model, |m| {
        m.frame.marks_revision == m.runtime.marks_revision() && m.frame.marked == 1
    });
    assert_eq!(model.request_revision, request);
    // An auxiliary change queued behind a selection event must not consume it.
    model.pin_mut().sel_only(3);
    model.pin_mut().clear_clip();
    wait(app, model, |m| {
        !m.selection_pending && m.frame.marks_revision == m.runtime.marks_revision()
    });
    assert_eq!(model.frame.marked, 0);
    assert_eq!(model.selection.len(), 1);
    assert_eq!(model.target_paths(), vec![model.path_of_row(3).unwrap()]);
    let after = probe(model);
    for key in ["resets", "layouts"] {
        assert_eq!(after[key], before[key]);
        assert_eq!(model.callbacks.publications.json()[key], publications[key]);
    }
    assert!(
        model.callbacks.publications.json()["marks"]
            .as_u64()
            .unwrap()
            >= 2
    );
    wait(app, model, |m| m.runtime.slots()["retiring"] == false);
    model.pin_mut().band_begin(false);
    assert!(model.band_active);
    let revision = model.selection_revision;
    model.pin_mut().band_update(0, 1, 0, 0, 1);
    for _ in 0..350 {
        model.pin_mut().band_update(1, 0, 0, 0, 1);
    }
    assert_eq!(
        model.selection_revision,
        revision + 1,
        "identical normalized rectangles admitted duplicate intent"
    );
    for end in 2..=320 {
        model.pin_mut().band_update(0, end, 0, 0, 1);
    }
    assert!(model.runtime.slots()["selection_intents"].as_u64().unwrap() <= 2);
    wait(app, model, |m| !m.selection_pending);
    assert_eq!(model.selection.len(), 321);
    for row in 0..model.count {
        assert_eq!(
            model.selection.contains(&model.entry_at(row).unwrap().name),
            row <= 320
        );
    }
}
#[derive(Default)]
struct SearchGate {
    entered: std::sync::atomic::AtomicBool,
    open: std::sync::Mutex<bool>,
    ready: std::sync::Condvar,
}
impl SearchGate {
    fn block(&self) {
        self.entered
            .store(true, std::sync::atomic::Ordering::Release);
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.ready.wait(open).unwrap();
        }
    }
    fn release(&self) {
        *self.open.lock().unwrap() = true;
        self.ready.notify_all();
    }
}
fn search_rows_and_return_target_belong_to_their_query(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let root = fixture.0.join("search-facts");
    let raw = std::ffi::OsString::from_vec(b"match-\xff.txt".to_vec());
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("sub").join(&raw), b"inside").unwrap();
    std::fs::write(root.join("return-here"), b"different").unwrap();
    std::os::unix::fs::symlink(&root, root.join("match-link")).unwrap();
    model.pin_mut().navigate_path(root.clone());
    wait(app, model, |m| {
        m.settled && m.key == LocationKey::local(&root)
    });
    let row = (0..model.count)
        .find(|&r| model.entry_at(r).unwrap().name == "return-here")
        .unwrap();
    model.pin_mut().focus_row(row);
    let gate = std::sync::Arc::new(SearchGate::default());
    let blocked = gate.clone();
    model
        .runtime
        .set_search_hook(Some(std::sync::Arc::new(move || blocked.block())));
    model.pin_mut().find_start(QString::from("match"));
    wait(app, model, |_| {
        gate.entered.load(std::sync::atomic::Ordering::Acquire)
    });
    assert!(model.find_pending && !model.find_content);
    // The walker is done. Publishing must not read the new object at this path.
    std::fs::rename(root.join("sub"), root.join("saved")).unwrap();
    std::fs::create_dir_all(root.join("sub").join(&raw)).unwrap();
    gate.release();
    model.runtime.set_search_hook(None);
    wait(app, model, |m| m.frame.all.ranked && !m.find_pending);
    assert_eq!(model.count, 2);
    let link = model.entry_at(0).unwrap();
    assert_eq!(link.kind, EntryKind::Symlink);
    assert_eq!(link.meta.unwrap().link_ok, None);
    let file = model.entry_at(1).unwrap();
    assert_eq!(file.name, Path::new("sub").join(&raw).as_os_str());
    assert_eq!(file.kind, EntryKind::File);
    assert_eq!(file.meta.unwrap().size, 6);
    model.pin_mut().find_clear();
    wait(app, model, |m| m.settled && !m.frame.all.ranked);
    assert_eq!(model.entry_at(model.cursor).unwrap().name, "return-here");
    model.pin_mut().grep_start(QString::from("inside"));
    wait(app, model, |m| m.finding && !m.find_pending);
    assert!(model.find_content);
    assert_eq!(model.count, 1);
    model.pin_mut().find_clear();
    wait(app, model, |m| m.settled && !m.frame.all.ranked);
    assert_eq!(model.entry_at(model.cursor).unwrap().name, "return-here");

    let nested = root.join("saved/.drafts");
    std::fs::create_dir(&nested).unwrap();
    std::fs::write(nested.join("private.txt"), b"winter").unwrap();
    std::fs::write(root.join(".private.txt"), b"winter").unwrap();
    if model.show_hidden {
        model.pin_mut().toggle_hidden();
    }
    for content in [false, true] {
        if content {
            model.pin_mut().grep_start(QString::from("winter"));
        } else {
            model.pin_mut().find_start(QString::from("private"));
        }
        wait(app, model, |m| m.finding && !m.find_pending);
        assert_eq!(model.count, 0);
        model.pin_mut().toggle_hidden();
        wait(app, model, |m| !m.find_pending && !m.filter_pending);
        assert_eq!(model.count, 2);
        assert_eq!(model.find_content, content);
        model.pin_mut().set_filter_text(&QString::from("saved"));
        wait(app, model, |m| !m.filter_pending);
        assert_eq!(model.count, 1);
        model.pin_mut().toggle_hidden();
        wait(app, model, |m| !m.find_pending && !m.filter_pending);
        assert_eq!(model.count, 0);
        assert_eq!(model.filter.to_string(), "saved");
        model.pin_mut().set_filter_text(&QString::default());
        model.pin_mut().find_clear();
        wait(app, model, |m| {
            m.settled && !m.frame.all.ranked && !m.filter_pending
        });
        assert_eq!(model.entry_at(model.cursor).unwrap().name, "return-here");
    }

    std::fs::create_dir_all(root.join("a/b/c/d/e/f/g/h")).unwrap();
    model.pin_mut().find_start(QString::from("return-here"));
    wait(app, model, |m| m.finding && !m.find_pending);
    assert_eq!(model.count, 1);
    assert_eq!(model.find_notice.to_string(), "Deeper folders were skipped");
    assert!(model
        .status
        .to_string()
        .ends_with(" · Deeper folders were skipped"));
    for (filter, count) in [("here", 1), ("absent", 0)] {
        model.pin_mut().set_filter_text(&QString::from(filter));
        wait(app, model, |m| !m.filter_pending);
        assert_eq!(model.count, count);
        assert_eq!(
            model.status.to_string(),
            format!("{count} of 1 · Deeper folders were skipped")
        );
    }
    model.pin_mut().find_start(QString::from("missing"));
    wait(app, model, |m| m.finding && !m.find_pending);
    assert_eq!(model.count, 0);
    assert!(model.find_notice.to_string().contains("Deeper"));
    assert_eq!(model.status.to_string(), "Search incomplete");
    model.pin_mut().reload_all();
    wait(app, model, |m| m.settled && !m.frame.all.ranked);
    assert!(!model.finding && !model.find_pending && model.find_notice.is_empty());
    assert!(model.find_origin.is_none() && model.find_return.is_none());
}

fn failed_search_releases_the_pane_without_exposing_old_rows(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let root = fixture.0.join("b");
    model.pin_mut().navigate_path(root.clone());
    wait(app, model, |m| {
        m.settled && m.key == LocationKey::local(&root)
    });
    model.pin_mut().find_start(QString::from("only"));
    wait(app, model, |m| m.finding && !m.find_pending);
    assert_eq!(model.count, 1);
    model.runtime.set_search_hook(Some(std::sync::Arc::new(|| {
        panic!("controlled search failure")
    })));
    model.pin_mut().grep_start(QString::from("b"));
    assert!(model.find_pending && model.find_notice.is_empty());
    wait(app, model, |m| !m.find_pending);
    model.runtime.set_search_hook(None);
    assert!(model.finding && model.find_content && model.frame.all.ranked);
    assert_eq!(model.count, 0);
    assert!(model.entry_at(0).is_none());
    assert_eq!(model.find_notice.to_string(), "Search failed");
    assert_eq!(model.empty_reason, model.find_notice);

    model.pin_mut().set_filter_text(&QString::from("only"));
    wait(app, model, |m| !m.filter_pending);
    model.pin_mut().find_retry();
    assert!(model.find_pending);
    let revision = model.runtime.slots()["search_revision"].clone();
    model.pin_mut().find_retry();
    assert_eq!(model.runtime.slots()["search_revision"], revision);
    wait(app, model, |m| !m.find_pending);
    assert!(model.find_notice.is_empty() && model.empty_reason.is_empty());
    assert!(model.find_content);
    assert_eq!(model.find_needle.to_string(), "b");
    assert_eq!(model.shown_filter.to_string(), "only");
    assert_eq!(model.entry_at(0).unwrap().name, "only-b");
    model.pin_mut().find_retry();
    assert!(!model.find_pending);
    model.pin_mut().set_filter_text(&QString::default());
    model.pin_mut().find_clear();
    wait(app, model, |m| m.settled && !m.frame.all.ranked);
    assert_eq!(model.entry_at(model.cursor).unwrap().name, "only-b");
}

fn search_output_uses_latest_presentation_and_rejects_replacement(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let search_root = fixture.0.join("search");
    std::fs::create_dir(&search_root).unwrap();
    for i in 0..10 {
        std::fs::write(search_root.join(format!("hit{i:02}")), b"data").unwrap();
    }
    for grep in [false, true] {
        model.pin_mut().navigate_path(search_root.clone());
        if model.finding {
            model.pin_mut().find_clear();
        }
        model.pin_mut().set_filter_text(&QString::default());
        wait(app, model, |m| {
            m.settled && !m.filter_pending && !m.sort_pending && !m.frame.all.ranked
        });
        let gate = std::sync::Arc::new(SearchGate::default());
        let blocked = gate.clone();
        model
            .runtime
            .set_search_hook(Some(std::sync::Arc::new(move || blocked.block())));
        if grep {
            model.pin_mut().grep_start(QString::from("data"));
        } else {
            model.pin_mut().find_start(QString::from("hit"));
        }
        wait(app, model, |_| {
            gate.entered.load(std::sync::atomic::Ordering::Acquire)
        });
        model
            .pin_mut()
            .apply_sort_to(&QString::from("size"), false, false);
        model.pin_mut().set_filter_text(&QString::from("hit00"));
        model.pin_mut().set_show_hidden(true);
        model.pin_mut().queue_projection(2);
        model
            .pin_mut()
            .set_clip(vec![search_root.join("hit00")], ClipMode::Copy);
        let latest = model.request_revision;
        gate.release();
        wait(app, model, |m| {
            m.frame.all.ranked && m.frame.request == latest && !m.filter_pending && !m.sort_pending
        });
        assert!(model.finding);
        assert_eq!(model.count, 1);
        assert!(model.selection.is_empty());
        assert_eq!(model.frame.marked, 1);
        assert!(
            model
                .runtime
                .metrics()
                .search_metadata_entries
                .load(std::sync::atomic::Ordering::Relaxed)
                >= 10
        );
        model.runtime.set_search_hook(None);
        // A new search supersedes a blocked output from the same directory.
        let gate = std::sync::Arc::new(SearchGate::default());
        let blocked = gate.clone();
        model
            .runtime
            .set_search_hook(Some(std::sync::Arc::new(move || blocked.block())));
        if grep {
            model.pin_mut().grep_start(QString::from("data"));
        } else {
            model.pin_mut().find_start(QString::from("hit"));
        }
        wait(app, model, |_| {
            gate.entered.load(std::sync::atomic::Ordering::Acquire)
        });
        model.runtime.set_search_hook(None);
        if grep {
            model.pin_mut().grep_start(QString::from("absent"));
        } else {
            model.pin_mut().find_start(QString::from("absent"));
        }
        gate.release();
        wait(app, model, |m| {
            m.frame.all.ranked && m.count == 0 && !m.filter_pending
        });
        let gate = std::sync::Arc::new(SearchGate::default());
        let blocked = gate.clone();
        model
            .runtime
            .set_search_hook(Some(std::sync::Arc::new(move || blocked.block())));
        if grep {
            model.pin_mut().grep_start(QString::from("data"));
        } else {
            model.pin_mut().find_start(QString::from("hit"));
        }
        wait(app, model, |_| {
            gate.entered.load(std::sync::atomic::Ordering::Acquire)
        });
        model.pin_mut().navigate_path(fixture.0.join("b"));
        gate.release();
        model.runtime.set_search_hook(None);
        wait(app, model, |m| {
            m.settled && m.key.as_path() == Some(fixture.0.join("b").as_path())
        });
        assert!(!model.frame.all.ranked);
        assert!(!model.finding && !model.find_pending && model.find_needle.is_empty());
        assert!(model.find_origin.is_none() && model.find_return.is_none());
        assert_eq!(model.count, 1);
    }
}

fn search_survives_automatic_origin_relist_and_job_completion(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    for grep in [false, true] {
        let root = fixture
            .0
            .join(if grep { "relist-grep" } else { "relist-find" });
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("hit00"), b"needle").unwrap();
        std::fs::write(root.join("other"), b"other").unwrap();
        let source = fixture.0.join(if grep {
            "copy-source-grep"
        } else {
            "copy-source-find"
        });
        std::fs::create_dir(&source).unwrap();
        std::fs::write(source.join("new-result.txt"), b"job payload").unwrap();
        if model.finding {
            model.pin_mut().find_clear();
            wait(app, model, |m| m.settled && !m.finding);
        }
        model.pin_mut().navigate_path(root.clone());
        model.pin_mut().set_filter_text(&QString::default());
        wait(app, model, |m| {
            m.settled
                && !m.filter_pending
                && !m.sort_pending
                && m.key.as_path() == Some(root.as_path())
        });
        // Real engine copy, isolated in-memory journal; completion is polled
        // through the production bridge while the search result is gated.
        model.pin_mut().rust_mut().job = Some(gust_ops::jobs::start(
            "qt-search-relist",
            gust_ops::jobs::Request::Copy {
                sources: vec![source.join("new-result.txt")],
                dest_dir: root.clone(),
            },
            gust_ops::journal::ConflictPolicy::Ask,
        ));
        let gate = std::sync::Arc::new(SearchGate::default());
        let blocked = gate.clone();
        model
            .runtime
            .set_search_hook(Some(std::sync::Arc::new(move || blocked.block())));
        if grep {
            model.pin_mut().grep_start(QString::from("needle"));
        } else {
            model.pin_mut().find_start(QString::from("hit"));
        }
        wait(app, model, |_| {
            gate.entered.load(std::sync::atomic::Ordering::Acquire)
        });
        let load = model.runtime.slots()["load_revision"].clone();
        let generation = model.generation;
        model.pin_mut().relist_focusing("new-result.txt".into());
        model.pin_mut().start_live_relist();
        assert_eq!(model.runtime.slots()["load_revision"], load);
        assert!(model.runtime.has_current_search(generation));
        assert!(!model.find_cancel.is_cancelled());
        assert_eq!(
            model.find_return.as_deref(),
            Some(std::ffi::OsStr::new("new-result.txt"))
        );
        wait(app, model, |m| m.job.as_ref().unwrap().is_finished());
        let completed: serde_json::Value =
            serde_json::from_str(&model.pin_mut().poll_job().to_string()).unwrap();
        assert_eq!(completed["state"], "Confirmed");
        assert!(!model.undo_label().to_string().is_empty());
        assert_eq!(
            std::fs::read(root.join("new-result.txt")).unwrap(),
            b"job payload"
        );
        assert_eq!(model.runtime.slots()["load_revision"], load);
        assert!(model.runtime.has_current_search(generation));
        assert!(model.live_dirty);
        gate.release();
        model.runtime.set_search_hook(None);
        wait(app, model, |m| {
            m.frame.all.ranked && m.count == 1 && !m.filter_pending && !m.sort_pending
        });
        assert!(model.finding);
        assert_eq!(model.entry_at(0).unwrap().name, "hit00");
        let listing = model.frame.all.listing;
        let token = CancelToken::new();
        for version in 1..=3 {
            qobject::DirModel::publish_thumbnails(
                model.pin_mut(),
                generation,
                listing,
                &token,
                vec![(
                    "hit00".into(),
                    format!("file:///search-cache-{version}.png"),
                )],
            );
        }
        assert!(model.thumbs.get(std::ffi::OsStr::new("hit00")).is_none());
        assert!(model.runtime.has_current_search(generation));
        assert!(model.live_dirty);
        assert_eq!(model.runtime.slots()["load_revision"], load);
        assert_eq!(
            model.find_return.as_deref(),
            Some(std::ffi::OsStr::new("new-result.txt"))
        );
        model.pin_mut().find_clear();
        wait(app, model, |m| {
            m.settled && !m.frame.all.ranked && m.count == 3 && !m.sort_pending
        });
        assert!(!model.runtime.has_current_search(model.generation));
        assert_eq!(model.entry_at(model.cursor).unwrap().name, "new-result.txt");
        assert!(!model.live_dirty);
    }
}

#[test]
fn actual_qt_search_operations_defer_refresh_until_clear() {
    const TEST: &str =
        "bridge::projection_qt_tests::actual_qt_search_operations_defer_refresh_until_clear";
    const ROOT_ENV: &str = "GUST_QT_SEARCH_OPERATIONS_ROOT";
    if let Some(root) = std::env::var_os(ROOT_ENV) {
        let root = PathBuf::from(root);
        // The parent sets every path before this process starts. Never mutate
        // process-global XDG variables alongside parallel Rust tests.
        let trash = gust_ops::trash::TrashDir::at(root.join("data/Trash"));
        assert_eq!(gust_ops::trash::TrashDir::home(), Some(trash.clone()));
        let app = QCoreApplication::new();
        let app = app.as_ref().unwrap();
        for grep in [false, true] {
            for rename in [false, true] {
                search_operation_defers_refresh(app, &root, &trash, grep, rename);
            }
        }
        return;
    }

    use std::os::unix::fs::DirBuilderExt;
    let root = std::env::temp_dir().join(format!(
        "gust-search-operations-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    // Exclusive creation: cleanup can only remove a directory this test owns.
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let fixture = Fixture(root);
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", TEST, "--nocapture"])
        .env(ROOT_ENV, &fixture.0)
        .env("QT_QPA_PLATFORM", "offscreen");
    for (key, name) in [
        ("HOME", "home"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_STATE_HOME", "state"),
    ] {
        let path = fixture.0.join(name);
        std::fs::create_dir(&path).unwrap();
        command.env(key, path);
    }
    let output = command.output().unwrap();
    println!("{}", String::from_utf8_lossy(&output.stdout));
    assert!(
        output.status.success(),
        "isolated Qt search operation test failed: {}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

fn search_operation_defers_refresh(
    app: &QCoreApplication,
    sandbox: &Path,
    trash: &gust_ops::trash::TrashDir,
    grep: bool,
    rename: bool,
) {
    let case = format!(
        "{}-{}",
        if grep { "grep" } else { "find" },
        if rename { "rename" } else { "trash" }
    );
    let root = sandbox.join(&case);
    std::fs::create_dir(&root).unwrap();
    let raw = std::ffi::OsString::from_vec(b"hit-\xff\n.txt".to_vec());
    let original = root.join(&raw);
    let renamed = root.join("renamed.txt");
    let untouched = root.join("keep.txt");
    let bytes = b"needle: owned operation payload\n";
    std::fs::write(&original, bytes).unwrap();
    std::fs::write(&untouched, b"untouched bytes").unwrap();
    let identity = gust_ops::FileIdentity::of_path(&original).unwrap();
    let mut model = qobject::gust_test_new_model();
    qobject::gust_test_attach_probe(model.pin_mut());
    model.pin_mut().navigate_path(root.clone());
    wait(app, &model, |m| {
        m.settled && m.count == 2 && !m.sort_pending && !m.filter_pending
    });
    // Exercise operation-triggered refresh directly, independently of watch
    // timing. The production operation and Qt publication paths stay intact.
    model.pin_mut().stop_watch();
    if grep {
        model.pin_mut().grep_start(QString::from("needle"));
    } else {
        model.pin_mut().find_start(QString::from("hit"));
    }
    wait(app, &model, |m| {
        m.frame.all.ranked && m.count == 1 && !m.sort_pending && !m.filter_pending
    });
    let generation = model.generation;
    let slots = model.runtime.slots();
    let listing = model.frame.all.listing;
    let assert_deferred = |m: &qobject::DirModel| {
        assert!(m.finding && m.frame.all.ranked && m.live_dirty);
        assert!(!m.find_cancel.is_cancelled());
        assert!(m.runtime.has_current_search(generation));
        assert_eq!(m.generation, generation);
        assert_eq!(m.runtime.slots()["load_revision"], slots["load_revision"]);
        assert_eq!(
            m.runtime.slots()["search_revision"],
            slots["search_revision"]
        );
        assert_eq!(m.frame.all.listing, listing);
        assert_eq!(m.key, LocationKey::local(&root));
        assert_eq!(m.requested_key, m.key);
        assert_eq!(m.count, 1);
        // Labels escape these bytes; actions must keep resolving the old raw
        // target until clearing search publishes a fresh origin listing.
        assert_eq!(m.entry_at(0).unwrap().name, raw);
        assert_eq!(m.path_of_row(0), Some(original.clone()));
        assert_eq!(
            m.entry_token(0).to_string(),
            LocationKey::local(&original).to_token()
        );
        assert_eq!(std::fs::read(&untouched).unwrap(), b"untouched bytes");
        let signals = probe(m);
        assert_eq!(signals["ok"], true, "{signals}");
        assert_eq!(signals["open"], false);
    };
    let operate = |m: &mut cxx::UniquePtr<qobject::DirModel>| {
        if rename {
            m.pin_mut().rename_row(0, &QString::from("renamed.txt"))
        } else {
            let plan = request_delete_plan(app, m);
            assert_eq!(plan["route"], "trash", "{plan}");
            let result = m.pin_mut().confirm_delete_plan();
            wait(app, m, |m| !m.trash_busy);
            result
        }
        .to_string()
    };
    assert_eq!(operate(&mut model), "");
    wait(app, &model, |m| !m.selection_pending);
    assert_deferred(&model);
    assert!(!original.exists());
    let moved = if rename {
        assert_eq!(model.find_return.as_deref(), renamed.file_name());
        renamed.clone()
    } else {
        assert_eq!(model.last_trashed_batch.len(), 1);
        let item = &model.last_trashed_batch[0].0.item;
        assert_eq!(item.original, original);
        assert!(item.info_file.starts_with(&trash.info));
        trash.files.join(&item.trashed_name)
    };
    assert_owned_operation_file(&moved, identity, bytes);
    let undo = model.undo_label().to_string();
    assert!(!undo.is_empty());
    let refusal = if rename {
        model
            .pin_mut()
            .rename_row(0, &QString::from("must-not-exist.txt"))
            .to_string()
    } else {
        let plan = request_delete_plan(app, &mut model);
        assert_eq!(plan["route"], "refused", "{plan}");
        plan["reason"].as_str().unwrap().to_string()
    };
    if rename {
        assert_eq!(refusal, "That item is no longer there.");
    } else {
        assert!(
            refusal.contains("No such file or directory") && !refusal.contains("os error"),
            "missing target must be reported in words: {refusal}"
        );
        assert_eq!(model.last_trashed_batch.len(), 1);
    }
    wait(app, &model, |m| !m.selection_pending);
    assert_deferred(&model);
    assert!(!root.join("must-not-exist.txt").exists());
    assert_eq!(model.undo_label().to_string(), undo);
    assert_owned_operation_file(&moved, identity, bytes);

    // Undo during the same search also defers refresh and preserves identity.
    assert_eq!(model.pin_mut().undo_last().to_string(), "");
    wait(app, &model, |m| !m.trash_busy);
    assert_deferred(&model);
    assert_owned_operation_file(&original, identity, bytes);
    assert!(!moved.exists());
    if rename {
        assert_eq!(model.find_return.as_deref(), Some(raw.as_os_str()));
    }
    assert_eq!(model.undo_label().to_string(), "");

    // Operate once more so clear must replace the stale row with current
    // folder contents, including the latest deferred rename focus.
    assert_eq!(operate(&mut model), "");
    wait(app, &model, |m| !m.selection_pending);
    assert_deferred(&model);
    model.pin_mut().find_clear();
    wait(app, &model, |m| {
        m.settled
            && !m.finding
            && !m.frame.all.ranked
            && !m.sort_pending
            && !m.filter_pending
            && m.count == if rename { 2 } else { 1 }
    });
    assert_eq!(model.key, LocationKey::local(&root));
    assert_ne!(
        model.runtime.slots()["load_revision"],
        slots["load_revision"]
    );
    assert!(!model.runtime.has_current_search(model.generation));
    assert!(!model.live_dirty);
    assert!(!model.frame.all.iter().any(|entry| entry.name == raw));
    if rename {
        assert_eq!(model.path_of_row(model.cursor), Some(renamed.clone()));
        assert_owned_operation_file(&renamed, identity, bytes);
    }
    // Leave every operation undone; private Trash contains no payloads.
    assert_eq!(model.pin_mut().undo_last().to_string(), "");
    wait(app, &model, |m| {
        m.settled
            && !m.live_busy
            && m.count == 2
            && m.frame.all.iter().any(|entry| entry.name == raw)
    });
    assert_owned_operation_file(&original, identity, bytes);
    assert_eq!(std::fs::read(&untouched).unwrap(), b"untouched bytes");
    assert_eq!(model.undo_label().to_string(), "");
    if rename {
        assert_eq!(model.path_of_row(model.cursor), Some(original));
    } else {
        assert_eq!(std::fs::read_dir(&trash.files).unwrap().count(), 0);
    }
    let signals = probe(&model);
    assert_eq!(signals["ok"], true, "{signals}");
    assert_eq!(signals["open"], false);
    println!("{case}: raw target, unchanged search/load ticket, stale row/refusal, deferred Undo, clear/focus and restored identity/bytes passed");
    model.pin_mut().stop_watch();
    drop(model);
    app.process_events();
}

fn assert_owned_operation_file(path: &Path, identity: gust_ops::FileIdentity, bytes: &[u8]) {
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(gust_ops::FileIdentity::of_path(path).unwrap(), identity);
}

fn bounded_cache_renewal_and_cancelled_publications(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let root = fixture.0.join("cache-renewal");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("photo.png"), b"source").unwrap();
    model.pin_mut().request_thumbnails(false);
    model.pin_mut().navigate_path(root.clone());
    wait(app, model, |m| {
        m.settled && !m.sort_pending && m.count == 1 && m.key.as_path() == Some(root.as_path())
    });
    model.pin_mut().stop_watch();
    let gen = model.generation;
    let listing = model.frame.all.listing;
    let live = CancelToken::new();
    let name = std::ffi::OsString::from("photo.png");
    qobject::DirModel::publish_thumbnails(
        model.pin_mut(),
        gen,
        listing,
        &live,
        vec![(name.clone(), String::new())],
    );
    assert!(model.thumbs.is_empty());
    let primary = String::from("file:///validated-primary.png?gust=one");
    let renewal = String::from("file:///validated-renewal.png?gust=two");
    qobject::DirModel::publish_thumbnails(
        model.pin_mut(),
        gen,
        listing,
        &live,
        vec![(name.clone(), primary.clone())],
    );
    for _ in 0..300 {
        qobject::DirModel::publish_thumbnails(
            model.pin_mut(),
            gen,
            listing,
            &live,
            vec![(name.clone(), primary.clone())],
        );
    }
    let old_thumbs = model.thumbs.clone();
    let first = old_thumbs.get(&name).unwrap();
    let old_sizes = model.dir_sizes.clone();
    let sized = |bytes| gust_core::dirsize::Sized {
        bytes,
        files: 1,
        complete: true,
    };
    qobject::DirModel::publish_dir_size(
        model.pin_mut(),
        gen,
        listing,
        &live,
        name.clone(),
        sized(11),
    );
    let stale = CancelToken::new();
    let queued = stale.clone();
    let complete = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done = complete.clone();
    let n = name.clone();
    model
        .qt_thread_handle()
        .unwrap()
        .queue(move |mut model| {
            qobject::DirModel::publish_thumbnails(
                model.as_mut(),
                gen,
                listing,
                &queued,
                vec![(n.clone(), String::from("file:///stale.png"))],
            );
            qobject::DirModel::publish_dir_size(
                model.as_mut(),
                gen,
                listing,
                &queued,
                n,
                sized(99),
            );
            done.store(true, std::sync::atomic::Ordering::Release);
        })
        .unwrap();
    stale.cancel();
    wait(app, model, |_| {
        complete.load(std::sync::atomic::Ordering::Acquire)
    });
    assert_eq!(model.thumbs.get(&name), Some(&primary));
    assert_eq!(model.dir_sizes.get(&name).unwrap().bytes, 11);
    qobject::DirModel::publish_thumbnails(
        model.pin_mut(),
        gen,
        listing,
        &live,
        vec![(name.clone(), String::new())],
    );
    assert!(model.thumbs.get(&name).is_none());
    qobject::DirModel::publish_thumbnails(
        model.pin_mut(),
        gen,
        listing,
        &live,
        vec![(name.clone(), renewal.clone())],
    );
    for _ in 0..300 {
        qobject::DirModel::publish_thumbnails(
            model.pin_mut(),
            gen,
            listing,
            &live,
            vec![(name.clone(), renewal.clone())],
        );
    }
    old_sizes.remove(&name);
    qobject::DirModel::publish_dir_size(
        model.pin_mut(),
        gen,
        listing,
        &live,
        name.clone(),
        sized(22),
    );
    assert_eq!(model.frame.all.listing, listing);
    assert_eq!(model.thumbs.get(&name), Some(&renewal));
    assert_eq!(model.dir_sizes.get(&name).unwrap().bytes, 22);
    let second = old_thumbs.get(&name).unwrap();
    assert_eq!(first, &primary);
    // Synthetic callback publication proves scalar replacement, not production
    // reachability of same-backing size renewal after a filesystem mutation.
    let retained_copy = old_sizes.get(&name).unwrap();
    model.pin_mut().hold_live_updates(true);
    let dirty_before = model.live_dirty;
    for bytes in [33, 44, 55, 55, 66] {
        qobject::DirModel::publish_dir_size(
            model.pin_mut(),
            gen,
            listing,
            &live,
            name.clone(),
            sized(bytes),
        );
        assert_eq!(model.dir_sizes.get(&name), Some(sized(bytes)));
        assert_eq!(model.frame.all.listing, listing);
        assert_eq!(model.live_dirty, dirty_before);
    }
    assert_eq!(retained_copy, sized(22));
    // Both independent identity fences reject queued callbacks even with a
    // live token; the existing cancelled queued callback above covers token.
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let finished = done.clone();
    let n = name.clone();
    model
        .qt_thread_handle()
        .unwrap()
        .queue(move |mut model| {
            let token = CancelToken::new();
            for (g, l) in [
                (gen.wrapping_add(1), listing),
                (gen, listing.wrapping_add(1)),
            ] {
                qobject::DirModel::publish_dir_size(
                    model.as_mut(),
                    g,
                    l,
                    &token,
                    n.clone(),
                    sized(999),
                );
            }
            qobject::DirModel::publish_dir_size(
                model.as_mut(),
                gen,
                listing,
                &token,
                "unknown".into(),
                sized(999),
            );
            finished.store(true, std::sync::atomic::Ordering::Release);
        })
        .unwrap();
    wait(app, model, |_| {
        done.load(std::sync::atomic::Ordering::Acquire)
    });
    assert_eq!(model.dir_sizes.get(&name), Some(sized(66)));
    assert_eq!(model.dir_sizes.len(), 1);
    assert_eq!(model.live_dirty, dirty_before);
    qobject::DirModel::publish_thumbnails(
        model.pin_mut(),
        gen,
        listing,
        &live,
        vec![(name.clone(), String::from("file:///third.png?gust=three"))],
    );
    qobject::DirModel::publish_dir_size(
        model.pin_mut(),
        gen,
        listing,
        &live,
        name.clone(),
        sized(33),
    );
    assert!(model.thumbs.get(&name).is_none());
    assert_eq!(model.dir_sizes.get(&name), Some(sized(33)));
    assert!(std::sync::Arc::ptr_eq(&old_sizes, &model.dir_sizes));
    assert!(model.live_dirty);
    assert_eq!(model.frame.all.listing, listing);
    assert_eq!(first, &primary);
    assert_eq!(second, &renewal);
    model.pin_mut().hold_live_updates(false);
    wait(app, model, |m| {
        m.settled && m.frame.all.listing != listing && !m.live_busy
    });
    assert!(!std::sync::Arc::ptr_eq(&old_thumbs, &model.thumbs));
    assert!(!std::sync::Arc::ptr_eq(&old_sizes, &model.dir_sizes));
    let fresh_gen = model.generation;
    let fresh_listing = model.frame.all.listing;
    let third = String::from("file:///third.png?gust=three");
    qobject::DirModel::publish_thumbnails(
        model.pin_mut(),
        fresh_gen,
        fresh_listing,
        &live,
        vec![(name.clone(), third.clone())],
    );
    qobject::DirModel::publish_dir_size(
        model.pin_mut(),
        fresh_gen,
        fresh_listing,
        &live,
        name.clone(),
        sized(33),
    );
    assert_eq!(model.thumbs.get(&name), Some(&third));
    assert_eq!(model.dir_sizes.get(&name).unwrap().bytes, 33);
    qobject::DirModel::publish_thumbnails(
        model.pin_mut(),
        gen,
        listing,
        &live,
        vec![(name.clone(), String::from("file:///obsolete-listing.png"))],
    );
    qobject::DirModel::publish_dir_size(
        model.pin_mut(),
        gen,
        listing,
        &live,
        name.clone(),
        sized(99),
    );
    assert_eq!(model.thumbs.get(&name), Some(&third));
    assert_eq!(model.dir_sizes.get(&name).unwrap().bytes, 33);
    assert_eq!(first, &primary);
    assert_eq!(second, &renewal);
}
fn folder_size_job_and_undo_use_fresh_backing(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let root = fixture.0.join("size-job");
    std::fs::create_dir_all(root.join("Backups")).unwrap();
    std::fs::write(root.join("Backups/old.txt"), b"old").unwrap();
    let source = fixture.0.join("size-source");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("added.txt"), b"freshdata").unwrap();
    model.pin_mut().navigate_path(root.clone());
    wait(app, model, |m| {
        m.settled
            && m.key.as_path() == Some(root.as_path())
            && m.dir_sizes
                .get(std::ffi::OsStr::new("Backups"))
                .is_some_and(|s| s.bytes == 3)
    });
    model.pin_mut().stop_watch();
    let first = model.frame.all.listing;
    let old = model.dir_sizes.clone();
    model.pin_mut().rust_mut().job = Some(gust_ops::jobs::start(
        "qt-size-reload",
        gust_ops::jobs::Request::Copy {
            sources: vec![source.join("added.txt")],
            dest_dir: root.join("Backups"),
        },
        gust_ops::journal::ConflictPolicy::Ask,
    ));
    wait(app, model, |m| m.job.as_ref().unwrap().is_finished());
    let completed: serde_json::Value =
        serde_json::from_str(&model.pin_mut().poll_job().to_string()).unwrap();
    assert_eq!(completed["state"], "Confirmed");
    assert!(old.get(std::ffi::OsStr::new("Backups")).is_none());
    wait(app, model, |m| {
        m.settled
            && m.frame.all.listing != first
            && m.dir_sizes
                .get(std::ffi::OsStr::new("Backups"))
                .is_some_and(|s| s.bytes == 12)
    });
    assert!(!std::sync::Arc::ptr_eq(&old, &model.dir_sizes));
    assert_eq!(
        std::fs::read(root.join("Backups/added.txt")).unwrap(),
        b"freshdata"
    );
    let second = model.frame.all.listing;
    let copied = model.dir_sizes.clone();
    assert_eq!(model.pin_mut().undo_last().to_string(), "");
    assert!(copied.get(std::ffi::OsStr::new("Backups")).is_none());
    wait(app, model, |m| {
        m.settled
            && m.frame.all.listing != second
            && m.dir_sizes
                .get(std::ffi::OsStr::new("Backups"))
                .is_some_and(|s| s.bytes == 3)
    });
    assert!(!root.join("Backups/added.txt").exists());
    assert_eq!(std::fs::read(root.join("Backups/old.txt")).unwrap(), b"old");
    assert_eq!(
        std::fs::read(source.join("added.txt")).unwrap(),
        b"freshdata"
    );
}

// Runs under the existing test's one QCoreApplication, never another app on a
// parallel Rust test thread. Recorder injection does not mutate process env.
fn publication_attribution_reenters_qt(app: &QCoreApplication, fixture: &Fixture) {
    let mut recorder_ids = std::collections::HashSet::new();
    for enabled in [false, true, true] {
        let mut model = qobject::gust_test_new_model();
        model.pin_mut().rust_mut().callbacks = std::sync::Arc::new(
            crate::callback_metrics::Callbacks::with_publication_probe(enabled),
        );
        qobject::gust_test_attach_probe(model.pin_mut());
        // Every synchronous end observer performs nine calls, of which seven
        // are name-role reads (four name + three Qt DisplayRole).
        qobject::gust_test_publication_reads(model.pin_mut(), 4, 3, 2);
        model.pin_mut().navigate_path(fixture.0.join("a"));
        wait(app, &model, |m| {
            m.settled && m.count == 1001 && !m.sort_pending && !m.filter_pending
        });
        model.pin_mut().stop_watch();
        let before = probe(&model);
        let view_bounds = model.view_rows;
        model
            .pin_mut()
            .apply_sort_to(&QString::from("name"), false, false);
        wait(app, &model, |m| !m.sort_pending && !m.frame.sort.ascending);
        let after = probe(&model);
        assert_eq!(after["ok"], true, "{after}");
        assert_eq!(
            after["layouts"].as_u64().unwrap(),
            before["layouts"].as_u64().unwrap() + 1
        );
        let callbacks = model.callbacks.json();
        let events = &callbacks["publication_events"];
        let publications = model.callbacks.publications.json();
        let moving =
            publications["resets"].as_u64().unwrap() + publications["layouts"].as_u64().unwrap();
        assert_eq!(callbacks["data"]["count"], after["read_calls"]);
        assert_eq!(
            after["read_calls"].as_u64().unwrap(),
            after["read_rounds"].as_u64().unwrap() * 9
        );
        assert_eq!(after["read_rounds"], moving);
        assert_eq!(callbacks["publish_phases"]["end"]["count"], moving);
        assert_eq!(callbacks["publish_structural"]["count"], moving);
        assert_eq!(events["enabled"], enabled);
        assert_eq!(after["reentrant_enabled"], enabled);
        if enabled {
            let id = events["recorder_id"].as_u64().unwrap();
            assert!(id > 0 && recorder_ids.insert(id));
            assert_eq!(events["resets"]["count"], publications["resets"]);
            assert_eq!(events["layouts"]["count"], publications["layouts"]);
            // Diagnostics inside end_* sees only prior completed records. The
            // current correlated record is inserted after the callback work.
            assert_eq!(after["reentrant_events"].as_u64().unwrap() + 1, moving);
            for key in ["worst_end", "worst_total"] {
                let samples = events[key].as_array().unwrap();
                assert!(!samples.is_empty() && samples.len() <= 8);
                for sample in samples {
                    assert_eq!(sample["end_data_calls"], 9);
                    assert_eq!(sample["end_name_calls"], 7);
                    let data = sample["end_data_ns"].as_u64().unwrap();
                    let end = sample["end_ns"].as_u64().unwrap();
                    let total = sample["total_ns"].as_u64().unwrap();
                    assert!(data <= end && end <= total, "{sample}");
                    assert_eq!(sample["new_rows"], 1001);
                }
                let last = samples
                    .iter()
                    .find(|sample| sample["sequence"] == moving)
                    .unwrap();
                assert_eq!(last["kind"], "layout");
                assert_eq!(last["keep"], 2);
                assert_eq!(last["old_rows"], 1001);
                assert_eq!(last["shown_request_revision"], model.frame.request);
                assert_eq!(last["listing_revision"], model.frame.all.listing);
                assert_eq!(last["view_first"], view_bounds.0);
                assert_eq!(last["view_count"], view_bounds.1);
            }
        } else {
            assert!(model.callbacks.publication_events.is_none());
            assert_eq!(events["worst_end"], serde_json::json!([]));
            assert_eq!(events["worst_total"], serde_json::json!([]));
            assert_eq!(after["reentrant_events"], 0);
        }
        // A dry/held drain and selection-only publication have no end signal
        // and cannot fabricate a new correlated structural event.
        let prior_events = model.callbacks.json()["publication_events"].clone();
        model.pin_mut().hold_live_updates(true);
        model.pin_mut().drain_projection();
        assert_eq!(model.callbacks.json()["publication_events"], prior_events);
        model.pin_mut().hold_live_updates(false);
        model.pin_mut().focus_row(17);
        wait(app, &model, |m| !m.selection_pending);
        assert_eq!(model.callbacks.json()["publication_events"], prior_events);
        let marks_before = model.callbacks.publications.json()["marks"]
            .as_u64()
            .unwrap();
        assert!(!model.pin_mut().clip_copy(1).to_string().contains("nothing"));
        wait(app, &model, |m| {
            m.frame.marks_revision == m.runtime.marks_revision() && m.frame.marked == 1
        });
        model.pin_mut().clear_clip();
        wait(app, &model, |m| {
            m.frame.marks_revision == m.runtime.marks_revision() && m.frame.marked == 0
        });
        assert!(
            model.callbacks.publications.json()["marks"]
                .as_u64()
                .unwrap()
                >= marks_before + 2
        );
        assert_eq!(model.callbacks.json()["publication_events"], prior_events);
        println!("publication attribution enabled={enabled}: {}", callbacks);
        model.pin_mut().stop_watch();
        drop(model);
        app.process_events();
    }
}

fn permission_refresh_focus_stays_in_its_folder(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let origin = fixture.0.join("permission-origin");
    let destination = fixture.0.join("permission-destination");
    for folder in [&origin, &destination] {
        std::fs::create_dir(folder).unwrap();
        for name in ["a-first", "c-shared"] {
            std::fs::write(folder.join(name), b"").unwrap();
        }
    }
    std::fs::write(destination.join("b-revealed"), b"").unwrap();

    model.pin_mut().navigate_path(origin.clone());
    wait(app, model, |m| m.settled && m.count == 2);
    model.pin_mut().stop_watch();
    model.pin_mut().focus_row(1);
    assert_eq!(
        model.path_of_row(model.cursor),
        Some(origin.join("c-shared"))
    );
    std::fs::write(origin.join("b-inserted"), b"").unwrap();
    model.pin_mut().reload_after_mode_change();
    wait(app, model, |m| m.settled && m.count == 3);
    assert_eq!(
        model.path_of_row(model.cursor),
        Some(origin.join("c-shared"))
    );

    model.pin_mut().focus_on_name("b-inserted".into());
    model.pin_mut().reload_after_mode_change();
    wait(app, model, |m| m.settled);
    assert_eq!(
        model.path_of_row(model.cursor),
        Some(origin.join("b-inserted"))
    );

    for reveal in [false, true] {
        model.pin_mut().navigate_path(origin.clone());
        wait(app, model, |m| {
            m.settled && m.key == LocationKey::local(&origin)
        });
        model.pin_mut().focus_row(2);
        assert_eq!(
            model.path_of_row(model.cursor),
            Some(origin.join("c-shared"))
        );
        model.pin_mut().hold_live_updates(true);
        model.pin_mut().reload_after_mode_change();
        wait(app, model, |m| m.runtime.slots()["completion"] == true);

        let expected = if reveal {
            let file = destination.join("b-revealed");
            model
                .pin_mut()
                .reveal(&QString::from(file.to_str().unwrap()));
            file
        } else {
            model.pin_mut().navigate_path(destination.clone());
            destination.join("a-first")
        };
        model.pin_mut().hold_live_updates(false);
        wait(app, model, |m| {
            m.settled && m.key == LocationKey::local(&destination)
        });
        assert_eq!(model.path_of_row(model.cursor), Some(expected));
    }
}

/// `gust folder/.env` with hidden files off: the window shows hidden files
/// so the cursor can land on the file that was asked for.
fn asked_for_hidden_entry_takes_the_cursor(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let root = fixture.0.join("asked-hidden");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("visible.txt"), b"shown").unwrap();
    std::fs::write(root.join(".env"), b"hidden").unwrap();
    model.pin_mut().navigate_path(root.clone());
    wait(app, model, |m| m.settled && m.count == 1);
    assert!(!model.show_hidden, "hidden files start off");
    model.pin_mut().stop_watch();

    // What startup does with the resolved argument, then the first listing.
    let start = crate::cli::resolve_startup(&root.join(".env"), &fixture.0);
    assert_eq!(start.folder, root);
    {
        let mut state = model.pin_mut().rust_mut();
        state.focus_name = start.focus;
        state.reveal_focus();
    }
    model.pin_mut().start_live_relist();
    wait(app, model, |m| {
        !m.live_busy && m.count == 2 && m.focus_name.is_none()
    });
    assert_eq!(model.entry_name(model.cursor).to_string(), ".env");

    // An ordinary file asks for nothing to be revealed.
    {
        let mut state = model.pin_mut().rust_mut();
        state.show_hidden = false;
        state.focus_name = Some("visible.txt".into());
        state.reveal_focus();
    }
    assert!(!model.show_hidden);
    model.pin_mut().start_live_relist();
    wait(app, model, |m| {
        !m.live_busy && m.count == 1 && m.focus_name.is_none()
    });
    assert_eq!(model.entry_name(model.cursor).to_string(), "visible.txt");
    model.pin_mut().stop_watch();
}

fn newer_focus_survives_held_relist(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let root = fixture.0.join("focus-intents");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("original"), b"original").unwrap();
    model.pin_mut().navigate_path(root.clone());
    wait(app, model, |m| m.settled && m.count == 1);
    model.pin_mut().stop_watch();
    std::fs::create_dir(root.join("A")).unwrap();
    model.pin_mut().relist_focusing("A".into());
    let older_revision = model.focus_revision;
    model.pin_mut().hold_live_updates(true);
    // Hold the old completion at the actual publication boundary.
    wait(app, model, |m| m.runtime.slots()["completion"] == true);
    std::fs::create_dir(root.join("B")).unwrap();
    model.pin_mut().relist_focusing("B".into());
    assert!(model.focus_revision > older_revision);
    assert!(model.live_busy && model.live_dirty);
    assert_eq!(model.focus_name.as_deref(), Some(std::ffi::OsStr::new("B")));
    model.pin_mut().hold_live_updates(false);
    wait(app, model, |m| {
        !m.live_busy
            && !m.live_dirty
            && m.count == 3
            && m.focus_name.is_none()
            && m.path_of_row(m.cursor) == Some(root.join("B"))
    });
    assert_eq!(model.entry_name(model.cursor).to_string(), "B");
    model.pin_mut().stop_watch();
}

/// The parent used to be the answer: the new folder was only highlighted.
fn a_folder_made_in_a_dialog_becomes_its_choice(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let root = fixture.0.join("made-in-dialog");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(root.join("A")).unwrap();
    model.pin_mut().navigate_path(root.clone());
    wait(app, model, |m| m.settled && m.count == 1);
    model.pin_mut().stop_watch();
    let answers = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = answers.clone();
    let _guard = model
        .pin_mut()
        .on_folder_made(move |_, chosen| seen.lock().unwrap().push(chosen));
    let mut make = |model: &mut cxx::UniquePtr<qobject::DirModel>, name: &str, mode: &str| {
        let error = model.pin_mut().make_folder(&QString::from(name), mode);
        assert_eq!(error.to_string(), "");
    };
    // The name prompt holds the list while it fades out.
    model.pin_mut().hold_live_updates(true);
    make(model, "new", "open-folder");
    assert!(model.live_dirty);
    assert!(model.made_folder.is_some() && answers.lock().unwrap().is_empty());
    model.pin_mut().hold_live_updates(false);
    wait(app, model, |m| m.made_folder.is_none());
    assert_eq!(model.selection.names_vec(), ["new"]);
    assert!(!model.selection_pending);
    assert_eq!(*answers.lock().unwrap(), [true]);

    // An ordinary window, and a dialog for files, only highlight it.
    for mode in ["", "open"] {
        make(model, &format!("plain{mode}"), mode);
        assert!(model.made_folder.is_none());
        wait(app, model, |m| !m.live_busy && m.focus_name.is_none());
        assert_eq!(model.selection.names_vec(), ["new"], "{mode:?}");
    }

    // Leaving before it is listed: no answer from somewhere else.
    model.pin_mut().hold_live_updates(true);
    make(model, "left", "open-folder");
    model.pin_mut().navigate_path(root.join("A"));
    model.pin_mut().hold_live_updates(false);
    wait(app, model, |m| m.settled && m.made_folder.is_none());
    assert_eq!(model.key, LocationKey::local(root.join("A")));
    assert_eq!(*answers.lock().unwrap(), [true, false]);

    // A Save, and a folder this list does not show, are gone into.
    for (name, mode) in [
        ("out", "save"),
        ("many", "save-many"),
        (".dot", "open-folder"),
    ] {
        let inside = LocationKey::local(model.key.as_path().unwrap().join(name));
        make(model, name, mode);
        wait(app, model, |m| m.made_folder.is_none());
        assert_eq!(model.key, inside, "{mode}");
        assert!(model.settled);
    }
    assert_eq!(*answers.lock().unwrap(), [true, false, true, true, true]);
    model.pin_mut().stop_watch();
}

fn equal_viewport_filter_measures_new_folders(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let root = fixture.0.join("filtered-sizes");
    std::fs::create_dir(&root).unwrap();
    for group in ["alpha", "beta"] {
        for i in 0..100 {
            let dir = root.join(format!("{group}-{i:03}"));
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(
                dir.join("payload"),
                vec![0; if group == "alpha" { 13 } else { 29 }],
            )
            .unwrap();
        }
    }
    model.pin_mut().navigate_path(root.clone());
    wait(app, model, |m| m.settled && m.count == 200);
    model.pin_mut().stop_watch();
    model.pin_mut().set_filter_text(&QString::from("alpha"));
    model.pin_mut().want_rows(0, 2);
    wait(app, model, |m| {
        !m.filter_pending
            && m.count == 100
            && m.dir_sizes.get(std::ffi::OsStr::new("alpha-002")).is_some()
    });
    let backing = model.all.clone();
    let bounds = gust_core::dirsize::rows_in_view(0, 2, model.visible.len());
    assert!(model
        .dir_sizes
        .get(std::ffi::OsStr::new("beta-000"))
        .is_none());
    // Drain the completed pass, then repeat exactly the numeric bounds.
    wait(app, model, |m| !m.size_work.is_active());
    model.pin_mut().set_filter_text(&QString::from("beta"));
    wait(app, model, |m| {
        !m.filter_pending
            && m.count == 100
            && m.dir_sizes.get(std::ffi::OsStr::new("beta-002")).is_some()
    });
    assert!(std::sync::Arc::ptr_eq(&backing, &model.all));
    assert_eq!(
        gust_core::dirsize::rows_in_view(0, 2, model.visible.len()),
        bounds
    );
    for i in 0..3 {
        assert_eq!(
            model
                .dir_sizes
                .get(std::ffi::OsStr::new(&format!("beta-{i:03}")))
                .unwrap()
                .bytes,
            29
        );
    }
    model.pin_mut().set_filter_text(&QString::from(""));
    wait(app, model, |m| !m.filter_pending);
}

fn typed_destination_tokens_match_actual_navigation(
    app: &QCoreApplication,
    model: &mut cxx::UniquePtr<qobject::DirModel>,
    fixture: &Fixture,
) {
    let destination = fixture.0.join("Documents");
    std::fs::create_dir(&destination).unwrap();
    std::fs::write(destination.join("file"), b"synthetic destination").unwrap();
    let expected = LocationKey::local(&destination).to_token();
    let aliases = [
        format!("{}/Documents/", fixture.0.display()),
        format!("{}//Documents//", fixture.0.display()),
        format!("{}/./Documents/./", fixture.0.display()),
    ];
    // Parse the real GTK representation; its path retains the trailing slash.
    let bookmark_text = format!(
        "{}/ Documents\n",
        gust_core::clipboard::path_to_uri(&destination)
    );
    let bookmarks = gust_core::bookmarks::parse(&bookmark_text);
    assert_eq!(bookmarks.len(), 1);
    assert!(bookmarks[0]
        .path
        .as_os_str()
        .as_encoded_bytes()
        .ends_with(b"/"));
    for text in std::iter::once(bookmarks[0].path.to_string_lossy().into_owned()).chain(aliases) {
        let text = QString::from(&text);
        assert_eq!(model.token_for(&text).to_string(), expected);
        model.pin_mut().navigate(&text);
        assert_eq!(model.requested_key.to_token(), expected);
        wait(app, model, |m| {
            m.settled && m.location_token().to_string() == expected
        });
        assert_eq!(model.path_of_row(0), Some(destination.join("file")));
    }
    // Parent components retain their meaning even when a component is a symlink.
    let parent_text = format!("{}/link/../Documents/", fixture.0.display());
    assert_eq!(
        model.token_for(&QString::from(&parent_text)).to_string(),
        LocationKey::local(fixture.0.join("link/../Documents")).to_token()
    );
    if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        let expected_home: PathBuf = Path::new(&home).components().collect();
        assert_eq!(
            model.token_for(&QString::from("~/./")).to_string(),
            LocationKey::local(expected_home).to_token()
        );
    }
    model.pin_mut().stop_watch();
}

/// The delete dialog plans from selected items, including those directly
/// inside a separate mount. The mount point itself remains protected.
#[test]
fn actual_qt_delete_dialog_matches_trash_for_mount_point_items() {
    const TEST: &str =
        "bridge::projection_qt_tests::actual_qt_delete_dialog_matches_trash_for_mount_point_items";
    const FILE_ENV: &str = "GUST_QT_DELETE_CAP_FILE";
    let dev = |p: &Path| {
        std::fs::metadata(p)
            .ok()
            .map(|m| std::os::unix::fs::MetadataExt::dev(&m))
    };
    if let Some(file) = std::env::var_os(FILE_ENV) {
        let file = PathBuf::from(file);
        let mount = file.parent().unwrap().to_path_buf();
        let above = mount.parent().unwrap().to_path_buf();
        // The parent points XDG_DATA_HOME at a missing directory beside the
        // mount point, so the home Trash is probed on the filesystem of the
        // mount's parent: a different one from the mount itself.
        let trash = gust_ops::trash::TrashDir::home().unwrap();
        assert_eq!(
            gust_ops::trash::trash_capability(&mount, &trash),
            gust_core::location::Cap::Yes,
            "the folder-based question this test guards against"
        );
        let app = QCoreApplication::new();
        let app = app.as_ref().unwrap();
        let mut model = qobject::gust_test_new_model();
        qobject::gust_test_attach_probe(model.pin_mut());
        model.pin_mut().navigate_path(mount.clone());
        wait(app, &model, |m| {
            m.settled && !m.sort_pending && !m.filter_pending && m.count > 0
        });
        let row = (0..model.count)
            .find(|&r| model.path_of_row(r).as_deref() == Some(file.as_path()))
            .expect("fixture file listed");
        model.pin_mut().set_cursor(row);
        let plan = request_delete_plan(app, &mut model);
        assert_eq!(plan["route"], "trash", "{plan}");
        assert_eq!(plan["label"], "Move to Trash");
        assert_eq!(plan["count"], 1);
        model.pin_mut().cancel_delete_plan();
        assert!(model
            .pin_mut()
            .confirm_delete_plan()
            .to_string()
            .contains("no Delete confirmation"));
        assert!(file.exists());

        model.pin_mut().navigate_path(file.with_extension("dir"));
        wait(app, &model, |m| {
            m.settled && !m.sort_pending && !m.filter_pending && m.count == 1
        });
        model.pin_mut().set_cursor(0);
        let plan = request_delete_plan(app, &mut model);
        assert_eq!(plan["route"], "trash", "{plan}");

        // The mount point itself, selected from its parent: Trash refuses
        // it, and a permanent delete would walk into the mounted filesystem.
        model.pin_mut().navigate_path(above);
        wait(app, &model, |m| {
            m.settled && !m.sort_pending && !m.filter_pending && m.count > 0
        });
        let row = (0..model.count)
            .find(|&r| model.path_of_row(r).as_deref() == Some(mount.as_path()))
            .expect("mount point listed in its parent");
        model.pin_mut().set_cursor(row);
        assert!(model
            .pin_mut()
            .confirm_delete_plan()
            .to_string()
            .contains("selection changed"));
        let refused = request_delete_plan(app, &mut model);
        assert_eq!(refused["route"], "refused", "{refused}");
        let reason = refused["reason"].as_str().unwrap();
        assert!(reason.contains("mounted filesystem"), "{reason}");
        assert!(model
            .pin_mut()
            .confirm_delete_plan()
            .to_string()
            .contains("no Delete confirmation"));
        assert!(file.exists());
        model.pin_mut().stop_watch();
        return;
    }

    struct RemoveFile(PathBuf);
    impl Drop for RemoveFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let name = format!(
        "gust-delete-cap-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    // A writable directory that is its own mount, on another filesystem than
    // its parent. /dev/shm is a tmpfs almost everywhere, including CI runners
    // whose /tmp is on the root filesystem. Exclusive creation: the test only
    // ever removes the file it made.
    let found = ["/dev/shm", "/tmp"]
        .into_iter()
        .map(Path::new)
        .find_map(|m| {
            let parent = m.parent()?;
            if dev(m).is_none() || dev(m) == dev(parent) {
                return None;
            }
            std::fs::File::options()
                .write(true)
                .create_new(true)
                .open(m.join(&name))
                .ok()?;
            Some(RemoveFile(m.join(&name)))
        });
    let Some(fixture) = found else {
        gust_testkit::skip!(
            "SEPARATE_MOUNT",
            "no writable directory is its own filesystem"
        );
    };
    let mount = fixture.0.parent().unwrap().to_path_buf();
    let nested = fixture.0.with_extension("dir");
    std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
        .create(&nested)
        .unwrap();
    let nested = Fixture(nested);
    std::fs::write(nested.0.join("item"), b"keep").unwrap();
    let missing_data = mount
        .parent()
        .unwrap()
        .join(format!("gust-no-such-data-{}", std::process::id()));
    assert!(!missing_data.exists());
    let sandbox = std::env::temp_dir().join(format!(
        "gust-delete-cap-env-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    // Exclusive creation: cleanup can only remove a directory this test owns.
    std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
        .create(&sandbox)
        .unwrap();
    let sandbox = Fixture(sandbox);
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", TEST, "--nocapture"])
        .env(FILE_ENV, &fixture.0)
        .env("QT_QPA_PLATFORM", "offscreen")
        // HOME is the mount so permanent::check refuses it (see above). The
        // XDG directories keep everything the app writes in the sandbox.
        .env("HOME", &mount)
        .env("XDG_DATA_HOME", &missing_data)
        .env("XDG_CONFIG_HOME", sandbox.0.join("config"))
        .env("XDG_CACHE_HOME", sandbox.0.join("cache"))
        .env("XDG_STATE_HOME", sandbox.0.join("state"));
    let output = command.output().unwrap();
    println!("{}", String::from_utf8_lossy(&output.stdout));
    assert!(
        output.status.success(),
        "isolated Qt delete dialog test failed: {}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(fixture.0.exists(), "deciding never touches the item");
    assert!(!missing_data.exists(), "deciding never creates a Trash");
}
