//! CXX-Qt bridge: Rust owns the data, QML owns the pixels.
//!
//! Lifetime rules (DESIGN.md §9, plan §9):
//! - the model is created on the GUI thread
//! - worker results are queued back with `CxxQtThread`, and a failed queue
//!   after destruction is HANDLED, never unwrapped
//! - every result carries a generation; stale results are dropped

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qvector.h");
        type QVector_i32 = cxx_qt_lib::QVector<i32>;

        // The base class must be declared through CXX before `#[base = ...]`
        // can name it.
        include!("gust_list_model.h");
        type GustListModel;
        fn gust_list_time(seconds: i64) -> QString;
    }

    unsafe extern "C++" {
        include!("gust_model_probe.h");
        fn gust_test_new_model() -> UniquePtr<DirModel>;
        fn gust_test_attach_probe(model: Pin<&mut DirModel>);
        fn gust_test_remember_index(model: Pin<&mut DirModel>, row: i32);
        fn gust_test_probe_state(model: &DirModel) -> QString;
        fn gust_test_publication_reads(
            model: Pin<&mut DirModel>,
            name: i32,
            display: i32,
            other: i32,
        );
    }

    unsafe extern "RustQt" {
        /// The directory model backing every view.
        // 0.10 requires a bare identifier here, not a string literal.
        #[qobject]
        #[qml_element]
        #[base = GustListModel]
        #[qproperty(QString, location)]
        #[qproperty(QString, location_display)]
        #[qproperty(QString, tab_disclosure_path)]
        /// Fixed personal Home root, independent of the folder being browsed.
        #[qproperty(QString, home_path)]
        #[qproperty(i32, count)]
        /// Folders before the first file, or -1 when folders and files mix;
        /// and whether every file is a picture (Grid's layout, §6.29).
        #[qproperty(i32, lead_dirs)]
        #[qproperty(bool, all_pictures)]
        #[qproperty(bool, settled)]
        #[qproperty(bool, show_hidden)]
        #[qproperty(QString, status)]
        #[qproperty(QString, sort_field)]
        #[qproperty(bool, sort_ascending)]
        #[qproperty(QString, filter)]
        #[qproperty(bool, sort_pending)]
        #[qproperty(bool, filter_pending)]
        #[qproperty(bool, selection_pending)]
        #[qproperty(QString, shown_filter)]
        #[qproperty(i32, cursor)]
        /// Live selection summary, e.g. "3 selected · 2.3 GB". A property
        /// rather than a call so QML BINDS to it and cannot show a stale
        /// count after a selection change some handler forgot to announce.
        #[qproperty(QString, selection_text)]
        /// A persistent capability notice ("previews need bubblewrap").
        /// Separate from status, which describes the last action and is
        /// rewritten by every listing.
        #[qproperty(QString, notice)]
        /// Why the list has no rows when it is not simply an empty folder
        /// ("This folder no longer exists", "Permission denied"), or "".
        /// The views show it instead of "This folder is empty", which would
        /// be a lie about a folder Gust could not read.
        #[qproperty(QString, empty_reason)]
        #[qproperty(QString, empty_scope)]
        /// Columns view side panes, as JSON: the parent folder's entries
        /// (current one marked) and a peek at the item under the cursor.
        /// Filled on a worker after request_columns().
        #[qproperty(QString, columns_side)]
        /// The picture for the Columns preview pane, as JSON
        /// {"token":..,"image":..,"video":..}, or "" (DESIGN §6.9.1).
        #[qproperty(QString, columns_visual)]
        /// Thumbnails for the folder Browse previews, as they are rendered:
        /// JSON {token: the folder's, urls: {entry token: file URL}}.
        #[qproperty(QString, columns_thumbs)]
        /// The search box's rows, as JSON (`everywhere::results`), and the
        /// thumbnails that follow them: {token: file URL}.
        #[qproperty(QString, everywhere)]
        #[qproperty(QString, everywhere_thumbs)]
        #[qproperty(QString, template_items)]
        #[qproperty(QString, peek_visual)]
        /// Facts for the tracked Quick Look file, filled on a worker.
        #[qproperty(QString, peek_facts)]
        #[qproperty(QString, delete_total)]
        #[qproperty(bool, trash_busy)]
        /// True while a scoped find is running or its results are shown.
        #[qproperty(bool, finding)]
        #[qproperty(QString, find_needle, cxx_name = "findNeedle")]
        #[qproperty(bool, find_pending)]
        #[qproperty(bool, find_content)]
        #[qproperty(QString, find_notice)]
        /// True while a mount, connect, eject or disconnect is running on a
        /// worker. The window stays responsive; this only drives a spinner.
        #[qproperty(bool, place_busy)]
        /// Bumped whenever details (size, date, mode) arrive for rows that
        /// scrolled into view, so anything showing the cursor row's details
        /// (status line, Properties, the QA probe) can refresh.
        #[qproperty(i32, meta_rev)]
        /// SHA-256 of the file Quick Look shows: "" before asking,
        /// "…" while reading, the hex digest, or why not.
        #[qproperty(QString, peek_hash)]
        /// Bumped when folder-jump candidates have been gathered.
        #[qproperty(i32, jump_rev)]
        /// Tab completion result: "<request>\n<completed text>", or "" .
        #[qproperty(QString, jump_completion)]
        /// Every place Gust could connect to, as JSON, built on a worker by
        /// request_places(): SSH config hosts, Tailscale devices and rclone
        /// remotes, each with whether it is connected. Reading these opens
        /// no connection to any of them (DESIGN §6.4.1).
        #[qproperty(QString, places_json)]
        #[qproperty(QString, sharing_json)]
        #[qproperty(bool, sharing_busy)]
        #[qproperty(bool, sharing_checking)]
        /// State of the process-owned preference worker. Revision strings
        /// retain full u64 precision across the QML boundary.
        #[qproperty(bool, preferences_ready)]
        #[qproperty(bool, preferences_pending)]
        #[qproperty(QString, preferences_error)]
        #[qproperty(QString, preferences_revision)]
        #[qproperty(QString, preferences_saved_revision)]
        type DirModel = super::DirModelRust;

        /// Subscribe once after construction. Also done on first listing.
        #[qinvokable]
        fn preferences_subscribe(self: Pin<&mut DirModel>);
        /// Observe external edits/integration status without GUI I/O.
        #[qinvokable]
        fn preferences_refresh(self: Pin<&mut DirModel>) -> QString;
        /// Return the admitted target revision; completion is asynchronous.
        #[qinvokable]
        fn preferences_flush(self: Pin<&mut DirModel>) -> QString;
        /// Compare revision strings in Rust, without QML number precision loss.
        #[qinvokable]
        fn preferences_is_saved(self: &DirModel, revision: &QString) -> bool;
        /// All cached settings/views/sorts/session and acknowledgement changes.
        #[qsignal]
        fn preferences_changed(self: Pin<&mut DirModel>);

        #[qsignal]
        fn sharing_done(
            self: Pin<&mut DirModel>,
            action: QString,
            success: bool,
            message: QString,
            path: QString,
        );
        #[qinvokable]
        fn request_sharing(self: Pin<&mut DirModel>);
        /// Capture native selection paths before opening the receiver picker.
        #[qinvokable]
        fn prepare_device_send(self: Pin<&mut DirModel>, row: i32) -> QString;
        #[qinvokable]
        fn device_folder(self: &DirModel, row: i32) -> QString;
        #[qinvokable]
        fn device_share(self: Pin<&mut DirModel>, action: QString, value: QString) -> QString;
        #[qinvokable]
        fn cancel_device_share(self: Pin<&mut DirModel>);

        /// A place operation finished on its worker. `message` is "" on
        /// success, "ASK:<question>" when the user must decide, or a
        /// sentence saying what went wrong.
        #[qsignal]
        fn place_done(self: Pin<&mut DirModel>, op: QString, name: QString, message: QString);

        /// GVfs mounted a shared SMB folder. The account in use is unknown.
        #[qsignal]
        fn share_open_requested(self: Pin<&mut DirModel>, name: QString);

        /// A requested application or terminal launch finished on a worker.
        #[qsignal]
        fn launch_done(self: Pin<&mut DirModel>, success: bool, message: QString);

        /// A worker finished file-clipboard admission for this exact model.
        #[qsignal]
        fn paste_ready(self: Pin<&mut DirModel>, message: QString, allow_image: bool);
        #[qinvokable]
        fn clipboard_busy(self: &DirModel) -> bool;
        #[qinvokable]
        fn cancel_clip_paste(self: Pin<&mut DirModel>);

        /// A removable device came, went, or had its media or mount change.
        /// The UI asks `devices_json` again.
        #[qsignal]
        fn devices_changed(self: Pin<&mut DirModel>);
        /// Start following device changes (udev's /dev/disk links). Called
        /// once by the window; the watch lives as long as the model.
        #[qinvokable]
        fn watch_devices(self: Pin<&mut DirModel>);

        #[qinvokable]
        fn navigate(self: Pin<&mut DirModel>, path: &QString);
        #[qinvokable]
        fn navigate_up(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn columns_enter(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn go_back(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn go_forward(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn can_go_back(self: &DirModel) -> bool;
        #[qinvokable]
        fn can_go_forward(self: &DirModel) -> bool;
        #[qinvokable]
        fn reload(self: Pin<&mut DirModel>);
        /// Ctrl+R: reload and re-measure folder sizes.
        #[qinvokable]
        fn reload_all(self: Pin<&mut DirModel>);
        /// While true, changes made by other programs wait instead of moving
        /// rows. QML holds this while a rename prompt, menu or dialog refers
        /// to a row by its index; releasing it applies anything that waited.
        #[qinvokable]
        fn hold_live_updates(self: Pin<&mut DirModel>, hold: bool);
        /// The view shows rows `first .. first + count`. Details (size,
        /// date, mode) are read for those rows on a worker if they are not
        /// known yet: a listing reads only the first screenful up front.
        #[qinvokable]
        fn want_rows(self: Pin<&mut DirModel>, first: i32, count: i32);
        /// Whether this folder updates by itself (false for network mounts,
        /// where Ctrl+R is the only way to see changes made elsewhere).
        #[qinvokable]
        fn is_live(self: &DirModel) -> bool;
        /// Measure what a delete would remove (the targets, folders
        /// counted recursively) on a worker; the answer arrives in
        /// `delete_total` as a sentence, e.g. "2 folders, 1,204 files, 3.2 GB".
        #[qinvokable]
        fn request_delete_total(self: Pin<&mut DirModel>);
        /// Recent files from the desktop's list, as JSON (name, folder,
        /// path, when, exists). Local files only.
        #[qinvokable]
        fn recent_list(self: &DirModel) -> QString;
        /// Open a file by path with its default app, under the same rules
        /// as activating a row (executables never launch). "" or why not.
        #[qinvokable]
        fn open_path(self: &DirModel, path: &QString) -> QString;
        /// Go to a file's folder with the cursor on it.
        #[qinvokable]
        fn reveal(self: Pin<&mut DirModel>, path: &QString);
        #[qinvokable]
        fn request_trash_list(self: Pin<&mut DirModel>) -> QString;
        #[qinvokable]
        fn request_empty_trash(self: Pin<&mut DirModel>) -> QString;
        #[qinvokable]
        fn cancel_empty_trash(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn confirm_empty_trash(self: Pin<&mut DirModel>) -> QString;
        #[qsignal]
        fn empty_trash_ready(self: Pin<&mut DirModel>, summary: QString);
        #[qsignal]
        fn empty_trash_progress(self: Pin<&mut DirModel>, progress: QString);
        #[qsignal]
        fn empty_trash_done(self: Pin<&mut DirModel>, message: QString, error: QString);
        #[qsignal]
        fn trash_list_ready(self: Pin<&mut DirModel>, items: QString, message: QString);
        #[qinvokable]
        fn trash_restore(self: Pin<&mut DirModel>, token: &QString) -> QString;
        #[qsignal]
        fn trash_restore_done(self: Pin<&mut DirModel>, label: QString, message: QString);
        /// Search everywhere: bring all names up to date on a worker and
        /// offer something to start from (DESIGN §6.31).
        #[qinvokable]
        fn everywhere_open(self: Pin<&mut DirModel>);
        /// Search for `text`; `everywhere` follows. Replaces a search still
        /// under way.
        #[qinvokable]
        fn everywhere_query(self: Pin<&mut DirModel>, text: &QString);
        /// The box closed: stop reading and searching. Names are kept.
        #[qinvokable]
        fn everywhere_close(self: Pin<&mut DirModel>);
        /// Not searched for a while: give the memory back.
        #[qinvokable]
        fn everywhere_forget(self: &DirModel);
        /// Open a row, or show it in its folder. Answers with
        /// `everywhere_done`: empty when it went, else why not. In a dialog
        /// nothing is opened: `show` chooses the row where it can be chosen
        /// (then `chooser_chosen` follows), and goes to it otherwise.
        #[qinvokable]
        fn everywhere_go(self: Pin<&mut DirModel>, token: &QString, show: bool);
        #[qsignal]
        fn everywhere_done(self: Pin<&mut DirModel>, error: QString);
        /// Browse: fill `columns_side` with what the cursor row is, on a
        /// worker: a folder's first entries, or a file's facts and text.
        #[qinvokable]
        fn request_columns(self: Pin<&mut DirModel>);
        /// Settings as JSON, plus whether Gust is the default file manager.
        #[qinvokable]
        fn settings_json(self: &DirModel) -> QString;
        /// Change one setting and save. Returns "" or why it failed.
        #[qinvokable]
        fn settings_set(self: &DirModel, key: &QString, value: &QString) -> QString;
        #[qinvokable]
        fn apply_folders_first(self: Pin<&mut DirModel>, on: bool);
        /// Make Gust the default file manager, or give it back, through the
        /// same tested path as the command line.
        #[qinvokable]
        fn set_default_file_manager(self: &DirModel, on: bool) -> QString;
        /// Chooser mode when another app's Open/Save dialog started this
        /// window: "", "open", "open-many", "open-folder", "save" or
        /// "save-many".
        #[qinvokable]
        fn chooser_mode(self: &DirModel) -> QString;
        /// The dialog's title and, for Save, the suggested name.
        #[qinvokable]
        fn chooser_title(self: &DirModel) -> QString;
        #[qinvokable]
        fn chooser_name(self: &DirModel) -> QString;
        /// The app's words for the primary button, or "".
        #[qinvokable]
        fn chooser_accept_label(self: &DirModel) -> QString;
        /// How many names a Save of several files will place.
        #[qinvokable]
        fn chooser_file_count(self: &DirModel) -> i32;
        /// The file type list as a JSON array of names, and which is active.
        #[qinvokable]
        fn chooser_filter_names(self: &DirModel) -> QString;
        #[qinvokable]
        fn chooser_filter_index(self: &DirModel) -> i32;
        /// Return or a double-click on a row: "folder" (now opening; a link
        /// that stopped being a folder shows why, and nothing is ever
        /// launched), "file", or "pending" while a link's target is unread.
        #[qinvokable]
        fn chooser_enter(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// The row's exact name for the Save field, or "" when that field
        /// could not hold it unchanged.
        #[qinvokable]
        fn chooser_file_name(self: &DirModel, row: i32) -> QString;
        /// Nobody wants the running chooser_check any more.
        #[qinvokable]
        fn chooser_forget(self: &DirModel);
        /// Show only what filter `index` allows; folders always stay.
        #[qinvokable]
        fn chooser_set_filter(self: Pin<&mut DirModel>, index: i32);
        /// What accepting now would return, as JSON, so the button can say
        /// so: {"kind":"here"|"folder"|"file"|"files"|"none","name":..,"count":..}.
        #[qinvokable]
        fn chooser_target(self: &DirModel) -> QString;
        /// Stat the Save targets on a worker. The answer is chooser_checked.
        #[qinvokable]
        fn chooser_check(self: Pin<&mut DirModel>, save_name: &QString) -> i32;
        /// `status` is JSON: {"state":"clear"}, {"state":"replaces","names":[..]},
        /// {"state":"folder","path":..} or {"state":"error","message":..}.
        #[qsignal]
        fn chooser_checked(self: Pin<&mut DirModel>, token: i32, status: QString);
        /// Hand the choice back and let the window close. Open sends the
        /// selection (or the cursor row); a folder dialog sends the selected
        /// folder or the one on screen; Save sends folder + name and must
        /// already have passed chooser_check.
        /// Returns "" or why it cannot be accepted.
        #[qinvokable]
        fn chooser_accept(self: &DirModel, save_name: &QString) -> QString;
        /// The answer was written from the search box: close the window.
        #[qsignal]
        fn chooser_chosen(self: Pin<&mut DirModel>);
        /// A folder made in a dialog is now the one accepting returns, or
        /// (false) the user went elsewhere before it got there.
        #[qsignal]
        fn folder_made(self: Pin<&mut DirModel>, chosen: bool);
        /// Make Super+Shift+F open Gust (Omarchy), or give it back.
        #[qinvokable]
        fn set_omarchy_keys(self: &DirModel, on: bool) -> QString;
        /// Answer other apps' Open/Save dialogs, or give them back.
        #[qinvokable]
        fn set_file_dialogs(self: &DirModel, on: bool) -> QString;
        /// Publish GTK bookmark rows, followed by worker-checked availability.
        #[qinvokable]
        fn request_bookmarks(self: Pin<&mut DirModel>, revision: u32);
        #[qsignal]
        fn bookmarks_ready(self: Pin<&mut DirModel>, revision: u32, rows: QString);
        #[qinvokable]
        fn bookmark_connect(self: Pin<&mut DirModel>, uri: QString, label: QString) -> QString;
        #[qinvokable]
        fn cancel_bookmark_connect(self: &DirModel);
        /// Pin a folder. Returns "" or why it could not be saved.
        #[qinvokable]
        fn bookmark_add(self: &DirModel, path: &QString) -> QString;
        /// Unpin a folder. Returns "" or why it could not be saved.
        #[qinvokable]
        fn bookmark_remove(self: &DirModel, path: &QString) -> QString;
        /// Operations a crash interrupted, as JSON `[{id, text, dest}]`.
        /// Read once at start-up.
        #[qinvokable]
        fn interrupted_jobs(self: &DirModel) -> QString;
        /// Why the launch argument could not be opened as given
        /// ("Could not find …"), or "". Read once at start-up.
        #[qinvokable]
        fn startup_notice(self: &DirModel) -> QString;
        /// The user has seen the interrupted-operations notice.
        #[qinvokable]
        fn acknowledge_interrupted(self: &DirModel);
        #[qinvokable]
        fn toggle_hidden(self: Pin<&mut DirModel>);
        #[qsignal]
        fn thumbnail_pass_finished(self: Pin<&mut DirModel>);

        /// QML reports whether the current view displays thumbnails.
        #[qinvokable]
        fn request_thumbnails(self: Pin<&mut DirModel>, enabled: bool);
        /// Record an EXPLICIT view choice for the current location.
        #[qinvokable]
        fn remember_view(self: Pin<&mut DirModel>, view: &QString);
        /// The view to use here: a remembered choice, else a suggestion,
        /// else an empty string meaning "caller decides".
        #[qinvokable]
        fn view_for_here(self: &DirModel) -> QString;
        #[qinvokable]
        fn set_sort(self: Pin<&mut DirModel>, field: &QString);
        /// Set the sort exactly (the toolbar's sort menu), rather than
        /// flipping direction when the field is already active.
        #[qinvokable]
        fn set_sort_to(self: Pin<&mut DirModel>, field: &QString, ascending: bool);
        /// The icon key and emblems of a row (QA probe; views use roles).
        #[qinvokable]
        fn entry_icon_key(self: &DirModel, row: i32) -> QString;
        #[qinvokable]
        fn entry_emblems(self: &DirModel, row: i32) -> QString;
        #[qinvokable]
        fn set_filter_text(self: Pin<&mut DirModel>, text: &QString);
        /// Type-ahead: SELECT a row, never start a search (Nautilus #1157).
        #[qinvokable]
        fn type_ahead(self: Pin<&mut DirModel>, prefix: &QString) -> i32;
        #[qinvokable]
        fn move_cursor(self: Pin<&mut DirModel>, delta: i32);
        #[qinvokable]
        fn focus_row(self: Pin<&mut DirModel>, row: i32);
        /// Open a row: returns "dir" (navigated), "file", or "blocked:<why>".
        #[qinvokable]
        fn activate(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// Open a terminal in the current folder.
        #[qinvokable]
        fn open_terminal(self: &DirModel) -> QString;
        /// Launch `rclone config` in a terminal. Gust never asks for a cloud
        /// credential itself and never sees one.
        #[qinvokable]
        fn cloud_setup(self: Pin<&mut DirModel>);
        /// Install an allowlisted capability on a worker through polkit.
        /// No device is connected, trusted or browsed by installation.
        #[qinvokable]
        fn install_support(self: Pin<&mut DirModel>, key: QString) -> QString;

        #[qinvokable]
        fn breadcrumbs(self: &DirModel) -> QStringList;
        #[qinvokable]
        fn entry_name(self: &DirModel, row: i32) -> QString;
        #[qinvokable]
        fn entry_path(self: &DirModel, row: i32) -> QString;
        #[qinvokable]
        fn entry_token(self: &DirModel, row: i32) -> QString;
        #[qinvokable]
        fn is_dir(self: &DirModel, row: i32) -> bool;
        /// Prepare the exact current targets for the Delete confirmation.
        #[qinvokable]
        fn request_delete_plan(self: Pin<&mut DirModel>) -> QString;
        #[qsignal]
        fn delete_plan_ready(self: Pin<&mut DirModel>, plan: QString);
        #[qinvokable]
        fn cancel_delete_plan(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn confirm_delete_plan(self: Pin<&mut DirModel>) -> QString;
        #[qsignal]
        fn delete_done(self: Pin<&mut DirModel>, permanent: bool, error: QString);
        /// Machine-readable state for the QA harness. Asserting on this is
        /// exact, unlike OCR of a screenshot.
        #[qinvokable]
        fn state_json(self: &DirModel) -> QString;
        #[qinvokable]
        fn undo_last(self: Pin<&mut DirModel>) -> QString;
        #[qsignal]
        fn trash_undo_done(self: Pin<&mut DirModel>, error: QString);
        /// Description of what undo would do, or "" when nothing is undoable.
        #[qinvokable]
        fn undo_label(self: &DirModel) -> QString;

        // --- clipboard and operations -----------------------------------
        /// Mark the row for copying. Returns a status line for the UI.
        #[qinvokable]
        fn clip_copy(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// Mark the row for moving (cut).
        #[qinvokable]
        fn clip_cut(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// Is there something Paste could use — Gust's own clipboard or files
        /// another application offered?
        #[qinvokable]
        fn can_paste(self: &DirModel) -> bool;
        /// Put the absolute path(s) of the selection — or of the folder when
        /// `row` is negative — on the desktop clipboard as text.
        #[qinvokable]
        fn copy_path(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// Paste into the current folder. Starts a background job and returns
        /// "" on success, or a reason why it could not start.
        #[qinvokable]
        fn clip_paste(self: Pin<&mut DirModel>) -> QString;
        /// Paste into the folder at `row` ("Paste into folder").
        #[qinvokable]
        fn clip_paste_into(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// What would a drop of the current selection onto `row` do?
        /// Returns the sentence to show the user, or "" for a no-op.
        /// Remember what a drag is carrying, at the moment it starts.
        /// Remote places the user's SSH config mentions, as JSON.
        /// Reading a config is NOT connecting: this opens no socket.
        #[qinvokable]
        fn remote_suggestions(self: &DirModel) -> QString;
        /// Connect a remote place and browse it. The first moment any
        /// network traffic happens, and always a deliberate action.
        #[qinvokable]
        fn remote_connect(self: Pin<&mut DirModel>, alias: QString) -> QString;
        /// Disconnect a remote place.
        #[qinvokable]
        fn remote_disconnect(self: Pin<&mut DirModel>, alias: QString) -> QString;
        /// Rebuild places_json on a worker.
        #[qinvokable]
        fn request_places(self: Pin<&mut DirModel>);
        /// Connect a Tailscale device as `user` over SSH and browse it. A
        /// host key not on record comes back as "ASKKEY:{json}" through
        /// place_done; calling again with `trust` records it and connects.
        #[qinvokable]
        fn tailnet_connect(
            self: Pin<&mut DirModel>,
            name: QString,
            target: QString,
            user: QString,
            trust: bool,
        ) -> QString;
        #[qinvokable]
        fn tailnet_disconnect(self: Pin<&mut DirModel>, name: QString) -> QString;
        /// Cloud remotes the INSTALLED rclone has configured, as JSON.
        /// Reading a config is not connecting: this opens no socket.
        #[qinvokable]
        fn cloud_suggestions(self: &DirModel) -> QString;
        /// Removable devices the kernel reports, as JSON. A local read:
        /// no daemon, no network, and Gust never auto-mounts (DESIGN §6.13).
        #[qinvokable]
        fn devices_json(self: &DirModel) -> QString;
        /// Read the device list again on a worker; devices_changed fires
        /// when it is ready. The UI thread never runs lsblk.
        #[qinvokable]
        fn request_devices(self: Pin<&mut DirModel>);
        /// Open a phone or camera (DESIGN §6.13.1): mount it through GVfs on
        /// a worker, answering its Trust/unlock question until the person has
        /// done it on the phone, then browse it. `apps` opens an iPhone's
        /// shared app files instead of its photos.
        #[qinvokable]
        fn phone_open(self: Pin<&mut DirModel>, id: QString, apps: bool) -> QString;
        /// Stop waiting for a phone (Cancel while it asks for Trust).
        #[qinvokable]
        fn phone_cancel(self: Pin<&mut DirModel>, id: QString);
        /// Eject a phone. Never forced; refused while a transfer runs.
        #[qinvokable]
        fn phone_eject(self: Pin<&mut DirModel>, id: QString) -> QString;
        /// Compress the selection into a .tar.zst in this folder.
        /// Runs through the job machinery, so it is cancellable (DESIGN §6.15).
        #[qinvokable]
        fn compress_selection(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// Extract the archive on `row` into this folder. Every entry is
        /// vetted before a byte is written; refusals are reported.
        #[qinvokable]
        fn extract_row(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// Is the row something Gust would offer to extract?
        #[qinvokable]
        fn row_is_archive(self: &DirModel, row: i32) -> bool;
        #[qinvokable]
        fn share_server(self: &DirModel, address: QString) -> QString;
        #[qinvokable]
        fn share_browse(
            self: Pin<&mut DirModel>,
            server: QString,
            user: QString,
            password: QString,
        );
        #[qsignal]
        fn share_list_ready(
            self: Pin<&mut DirModel>,
            server: QString,
            choices: QString,
            auth: bool,
            error: QString,
        );
        #[qinvokable]
        fn cancel_connect_work(self: &DirModel);
        #[qsignal]
        fn ssh_check_required(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn open_ssh_check(self: &DirModel);
        /// Mount a network share. The password is handed to GIO on stdin and
        /// is never stored, logged or placed in argv (DESIGN §6.14).
        #[qinvokable]
        fn share_mount(
            self: Pin<&mut DirModel>,
            address: QString,
            user: QString,
            domain: QString,
            password: QString,
        ) -> QString;
        #[qinvokable]
        fn share_open_pending(self: &DirModel) -> bool;
        /// Consume the pending SMB decision for this tab.
        #[qinvokable]
        fn share_finish(self: Pin<&mut DirModel>, open: bool);
        /// Check an address before asking for a password, so a typo is
        /// caught without the user typing a secret first.
        #[qinvokable]
        fn share_check(self: &DirModel, address: QString) -> QString;
        /// Mount a device and browse it. A visible, deliberate action.
        #[qinvokable]
        fn device_mount(self: Pin<&mut DirModel>, path: QString, revision: u32) -> QString;
        /// Unmount a device. Refuses while a transfer is running.
        #[qinvokable]
        fn device_unmount(self: Pin<&mut DirModel>, path: QString, revision: u32) -> QString;
        /// Unlock an encrypted drive with its passphrase, then mount and
        /// browse it. The passphrase goes to udisks on a pipe: never argv,
        /// env, a file or a log, and it is not kept (DESIGN §6.13.2).
        #[qinvokable]
        fn device_prepare_unlock(self: Pin<&mut DirModel>, path: QString, revision: u32) -> bool;
        #[qinvokable]
        fn device_unlock(self: Pin<&mut DirModel>, path: QString, passphrase: QString) -> QString;
        /// Mount a configured cloud remote and browse it.
        #[qinvokable]
        fn cloud_connect(self: Pin<&mut DirModel>, name: QString) -> QString;
        /// Unmount a cloud remote. Refuses while uploads are outstanding
        /// unless `force`; never lazy-unmounts a dirty mount.
        #[qinvokable]
        fn cloud_disconnect(self: Pin<&mut DirModel>, name: QString, force: bool) -> QString;
        /// A sentence about outstanding uploads on the current location, or
        /// "" when there is nothing to say. Never claims "uploaded".
        #[qinvokable]
        fn cloud_pending_notice(self: &DirModel) -> QString;
        /// Is a named file confirmed present on the backend at this size?
        /// The ONLY thing that may be shown as "uploaded".
        #[qinvokable]
        fn cloud_confirm_uploaded(self: &DirModel, name: QString) -> bool;
        /// Start a scoped, cancellable filename search.
        #[qinvokable]
        fn find_start(self: Pin<&mut DirModel>, needle: QString);
        /// Repeat the failed search without discarding its secondary filter.
        #[qinvokable]
        fn find_retry(self: Pin<&mut DirModel>);
        /// Leave the results and go back to the folder being browsed.
        #[qinvokable]
        fn find_clear(self: Pin<&mut DirModel>);
        /// Start a scoped content search (DESIGN §6.10).
        #[qinvokable]
        fn grep_start(self: Pin<&mut DirModel>, needle: QString);
        /// The row's cached name and kind while Quick Look reads its facts.
        #[qinvokable]
        fn peek_row(self: &DirModel, row: i32) -> QString;
        /// Read the tracked file's facts off the GUI thread (DESIGN §6.9).
        #[qinvokable]
        fn request_peek_facts(self: Pin<&mut DirModel>);
        /// Adjacent previewable file in the visible order, without filesystem I/O.
        #[qinvokable]
        fn preview_neighbor(self: &DirModel, row: i32, delta: i32) -> i32;
        /// Hash a row's file on a worker; the answer lands in peek_hash.
        /// A second call (or hash_cancel) stops the first.
        #[qinvokable]
        fn hash_row(self: Pin<&mut DirModel>, row: i32);
        #[qinvokable]
        fn hash_cancel(self: Pin<&mut DirModel>);
        /// Make a link to the cursor row (or the one selected item) in this
        /// folder, named "name (link)". Ctrl+Z removes it if it is still
        /// that link. "" or why not.
        /// Gather folder-jump candidates (bookmarks, zoxide, recent) on a
        /// worker; jump_rev bumps when they are ready.
        #[qinvokable]
        fn jump_prepare(self: Pin<&mut DirModel>);
        /// The best folders for a query, as JSON [{path, shown, source}].
        /// Pure ranking over the gathered list: no filesystem access.
        #[qinvokable]
        fn jump_query(self: &DirModel, query: &QString, limit: i32) -> QString;
        /// Tab-complete a typed path on a worker; the answer lands in
        /// jump_completion as "<typed>\n<completed>".
        #[qinvokable]
        fn jump_complete(self: Pin<&mut DirModel>, typed: &QString);
        #[qinvokable]
        fn jump_stop(self: Pin<&mut DirModel>);
        /// The user's custom actions that fit the current targets, as JSON
        /// {"actions":[{id,name}], "problems":[...]}. Reads the user's own
        /// config folder only.
        #[qinvokable]
        fn custom_actions_json(self: &DirModel) -> QString;
        /// Run a custom action on the targets. argv only, never a shell.
        /// "" or why not.
        #[qinvokable]
        fn run_custom_action(self: Pin<&mut DirModel>, id: &QString) -> QString;
        /// Capture the Run prompt from cached metadata. JSON {token,name,state}
        /// or {error}; the model retains the byte-exact target, never QML.
        #[qinvokable]
        fn run_prepare(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// Consume the original prompt's target, checking it on the worker.
        #[qinvokable]
        fn run_confirm(self: Pin<&mut DirModel>, token: i32, allow: bool) -> QString;
        #[qinvokable]
        fn run_discard(self: Pin<&mut DirModel>, token: i32);
        /// The row as a program: "run" (Run… can start it), "allow" (a
        /// program not allowed to run yet) or "" (content; it opens).
        #[qinvokable]
        fn program_state(self: &DirModel, row: i32) -> QString;
        /// Quick Look opened on `row` (or closed, -1): remember that file
        /// byte-exact, so the preview's actions follow it, not the row.
        #[qinvokable]
        fn preview_track(self: Pin<&mut DirModel>, row: i32);
        /// The tracked file's row now, or -1 if it is no longer listed.
        #[qinvokable]
        fn preview_row(self: &DirModel) -> i32;
        /// Allow (u+x) or stop (a-x) the tracked file running as a program,
        /// never the selection. Only a regular file directly in this folder.
        /// Ctrl+Z puts the mode back. "" or why not.
        #[qinvokable]
        fn set_runnable(self: Pin<&mut DirModel>, on: bool) -> QString;
        #[qinvokable]
        fn make_link(self: Pin<&mut DirModel>) -> QString;
        /// Read the targets' permissions on a worker for the permissions
        /// card (DESIGN §6.26). "" when started, else why not; the facts
        /// arrive as `permissions_ready`.
        #[qinvokable]
        fn permissions_load(self: Pin<&mut DirModel>) -> QString;
        /// Give `add` and take away `remove` (rwx bits only) on exactly the
        /// items read for `token`, on a worker. "" when started, else why
        /// not; `permissions_done` reports. Ctrl+Z puts them back.
        #[qinvokable]
        fn permissions_apply(
            self: Pin<&mut DirModel>,
            token: i32,
            add: i32,
            remove: i32,
        ) -> QString;
        /// The facts for the permissions card, as JSON (DESIGN §6.26).
        #[qsignal]
        fn permissions_ready(self: Pin<&mut DirModel>, token: i32, json: QString);
        /// A permissions change finished: `error` is why nothing changed
        /// (else ""); otherwise `message` says what changed and how to undo
        /// it, and `partial` is true when some items were refused.
        #[qsignal]
        fn permissions_done(
            self: Pin<&mut DirModel>,
            token: i32,
            error: QString,
            message: QString,
            partial: bool,
        );
        /// Change owner and/or group of the targets ("bob", ":media",
        /// "bob:media"). Ctrl+Z puts every owner back where unchanged since.
        #[qinvokable]
        fn set_owner(self: Pin<&mut DirModel>, spec: &QString) -> QString;
        /// Colour tags on the selection (else the cursor row): "1"–"7"
        /// toggles that colour, "clear" removes every colour. One Ctrl+Z
        /// puts every file's tags back (DESIGN §6.25).
        #[qinvokable]
        fn set_tags(self: Pin<&mut DirModel>, op: &QString) -> QString;
        /// The colour keys on a row ("red,blue"), for qa and the views.
        #[qinvokable]
        fn entry_tags(self: &DirModel, row: i32) -> QString;
        /// The cursor row's owner, "alice : alice".
        #[qinvokable]
        fn owner_text(self: &DirModel) -> QString;
        /// The name of what an action will act on: the one selected item,
        /// or the cursor row when nothing is selected. Dialogs name this,
        /// never the cursor row behind a selection.
        #[qinvokable]
        fn target_name(self: &DirModel) -> QString;
        /// Paste an image from the clipboard as a new file here. Runs on a
        /// worker; the result arrives as place_done("paste-image", ...).
        #[qinvokable]
        fn paste_image(self: Pin<&mut DirModel>) -> QString;
        /// "Link here": a symbolic link to each dragged item, in the drop
        /// target. Ctrl+Z removes exactly those links.
        #[qinvokable]
        fn drop_link_on_row(self: Pin<&mut DirModel>, row: i32) -> QString;
        #[qinvokable]
        fn drop_link_preview(self: &DirModel, row: i32) -> QString;
        #[qinvokable]
        fn pause_job(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn resume_job(self: Pin<&mut DirModel>);
        /// Is this the administrator window?
        #[qinvokable]
        fn is_admin(self: &DirModel) -> bool;
        /// Open the cursor folder (or this one) in an administrator window,
        /// through pkexec. "" when the request was made, else why not.
        #[qinvokable]
        fn open_as_admin(self: &DirModel) -> QString;
        /// The tabs to reopen at start, as JSON, or "" when there are none
        /// (restoring is off, or Gust was asked for a folder).
        #[qinvokable]
        fn session_json(self: &DirModel) -> QString;
        /// Remember the open tabs: one "token view" line per tab.
        #[qinvokable]
        fn session_save(self: Pin<&mut DirModel>, lines: &QString, active: i32) -> QString;
        /// This folder as a location token (hex bytes, any name survives).
        #[qinvokable]
        fn location_token(self: &DirModel) -> QString;
        #[qinvokable]
        fn navigate_token(self: Pin<&mut DirModel>, token: &QString);
        #[qinvokable]
        fn columns_navigate(self: Pin<&mut DirModel>, token: &QString, revision: &QString) -> bool;
        /// The same for a file shown in the preview: open the folder it is
        /// in, with the cursor on it.
        #[qinvokable]
        fn columns_reveal(self: Pin<&mut DirModel>, token: &QString, revision: &QString) -> bool;
        #[qinvokable]
        fn published_row(self: &DirModel, old: i32) -> i32;
        #[qsignal]
        fn rows_replaced(self: Pin<&mut DirModel>, keep: i32);
        /// Open a restored tab's folder as its starting point (no history).
        #[qinvokable]
        fn start_at_token(self: Pin<&mut DirModel>, token: &QString);
        /// Byte-exact display path for an unopened tab. Decoding does no I/O.
        #[qinvokable]
        fn tab_path_for_token(self: &DirModel, token: &QString) -> QString;
        /// A typed path as a location token (for tabs not yet opened).
        #[qinvokable]
        fn token_for(self: &DirModel, path: &QString) -> QString;
        /// Quick Look's visual: render a large preview for the row on a
        /// worker (sandboxed helpers only) and publish it in `peek_visual`
        /// as JSON — an image path, or an archive's entry list.
        #[qinvokable]
        fn request_peek_visual(self: Pin<&mut DirModel>, row: i32);
        /// Quick Look on a PDF: render page `page` (1-based) in the
        /// sandbox and publish it in `peek_visual` like the first page.
        #[qinvokable]
        fn request_peek_page(self: Pin<&mut DirModel>, row: i32, page: i32);
        /// Quick Look on audio: start playing the row (decoded in the
        /// sandbox, played through the desktop's PCM player).
        #[qinvokable]
        fn audio_play(self: Pin<&mut DirModel>, row: i32);
        /// Pause or resume; at the end, play again from the start.
        #[qinvokable]
        fn audio_toggle(self: Pin<&mut DirModel>);
        /// Jump to `secs` from the start.
        #[qinvokable]
        fn audio_seek(self: Pin<&mut DirModel>, secs: f64);
        /// Stop and forget the sound (Quick Look closed).
        #[qinvokable]
        fn audio_stop(self: Pin<&mut DirModel>);
        /// The player as JSON {state,pos,duration,title,artist,album,why},
        /// or "" when nothing is loaded. Quick Look polls it.
        #[qinvokable]
        fn audio_status(self: &DirModel) -> QString;
        #[qinvokable]
        fn drag_begin(self: Pin<&mut DirModel>, row: i32);
        /// How many items the in-flight drag carries (the drag preview).
        #[qinvokable]
        fn drag_count(self: &DirModel) -> i32;
        #[qinvokable]
        fn drop_preview(self: &DirModel, row: i32, as_move: bool) -> QString;
        /// A drag released by hand: `mode` 0 = the default for where it
        /// lands (Move on the same drive, Copy onto another), 1 = Copy
        /// (Ctrl held), 2 = Move (Shift held). DESIGN §6.1.
        #[qinvokable]
        fn drag_preview(self: &DirModel, row: i32, mode: i32) -> QString;
        #[qinvokable]
        fn drag_drop_on_row(self: Pin<&mut DirModel>, row: i32, mode: i32) -> QString;
        /// The same, onto an absolute folder outside this view: a sidebar
        /// place, a path-bar crumb, or a folder in the other pane.
        #[qinvokable]
        fn drag_preview_into(self: &DirModel, dest: &QString, mode: i32) -> QString;
        #[qinvokable]
        fn drag_drop_into(self: Pin<&mut DirModel>, dest: &QString, mode: i32) -> QString;
        #[qinvokable]
        fn drag_preview_into_token(self: &DirModel, dest: &QString, mode: i32) -> QString;
        #[qinvokable]
        fn drag_drop_into_token(self: Pin<&mut DirModel>, dest: &QString, mode: i32) -> QString;
        /// Perform a drop of the current selection onto `row`. Returns ""
        /// on success, or the reason it was refused.
        #[qinvokable]
        fn drop_on_row(self: Pin<&mut DirModel>, row: i32, as_move: bool) -> QString;
        /// Copy the selection into an absolute destination folder (the other
        /// pane). Returns "" on success or a reason it was refused.
        #[qinvokable]
        fn copy_selection_to(self: Pin<&mut DirModel>, dest: &QString) -> QString;
        /// Move the selection into an absolute destination folder.
        #[qinvokable]
        fn move_selection_to(self: Pin<&mut DirModel>, dest: &QString) -> QString;
        #[qinvokable]
        fn copy_selection_to_token(self: Pin<&mut DirModel>, dest: &QString) -> QString;
        #[qinvokable]
        fn move_selection_to_token(self: Pin<&mut DirModel>, dest: &QString) -> QString;
        /// What the in-flight drag carries, as text/uri-list, for handing
        /// to another application when the drag leaves the window.
        #[qinvokable]
        fn drag_uri_list(self: &DirModel) -> QString;
        /// Accept a drop of URIs from another application onto `row`.
        #[qinvokable]
        fn drop_uris(self: Pin<&mut DirModel>, row: i32, uris: &QString, as_move: bool) -> QString;
        /// Everything a drag hands to other applications, as JSON
        /// {uris, text, gnome}: built here so no name is decoded in JS.
        #[qinvokable]
        fn drag_mime_json(self: &DirModel) -> QString;
        /// A drag from another window or application entered this one:
        /// read the mount table once for planning (DESIGN §6.1).
        #[qinvokable]
        fn drop_enter(self: Pin<&mut DirModel>);
        /// What dropping `uris` onto `row` (or into the absolute folder
        /// `dest`, when not empty) would do. `gust` is true for a drag from
        /// another Gust window, which follows D60 (Move on one drive, Copy
        /// across); any other application's drag copies. `mode` 1 = Copy,
        /// 2 = Move, 0 = that default.
        #[qinvokable]
        fn uri_preview(
            self: &DirModel,
            row: i32,
            dest: &QString,
            uris: &QString,
            mode: i32,
            gust: bool,
        ) -> QString;
        /// Perform that drop through the transfer engine.
        #[qinvokable]
        fn uri_drop(
            self: Pin<&mut DirModel>,
            row: i32,
            dest: &QString,
            uris: &QString,
            mode: i32,
            gust: bool,
        ) -> QString;
        /// Forget what the last drag carried.
        #[qinvokable]
        fn drag_end(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn clip_summary(self: &DirModel) -> QString;
        #[qinvokable]
        fn clip_clear(self: Pin<&mut DirModel>);

        /// Rename the row. Returns "" on success or a readable reason.
        #[qinvokable]
        fn rename_row(self: Pin<&mut DirModel>, row: i32, new_name: &QString) -> QString;
        /// Create a folder in the current location. In a folder or Save
        /// dialog it also becomes the choice; `folder_made` says when.
        #[qinvokable]
        fn new_folder(self: Pin<&mut DirModel>, name: &QString) -> QString;
        /// Duplicate the row beside itself, e.g. `notes (copy).txt`.
        #[qinvokable]
        fn duplicate_row(self: Pin<&mut DirModel>, row: i32) -> QString;
        /// Open this location in a NEW Gust window (a separate process, so
        /// Hyprland sees an independent client). Returns "" on success or
        /// the reason it was refused (DESIGN §6.20).
        #[qinvokable]
        fn detach_here(self: &DirModel, view: &QString) -> QString;
        /// After detach_here: "wait" while the new window is starting,
        /// "ready" once it is on screen (the tab may close now), or a
        /// reason it failed (the tab stays).
        #[qinvokable]
        fn poll_detach(self: &DirModel) -> QString;
        /// For a window started by a detach: the view it should show, and
        /// the ready signal back to the window it came from.
        #[qinvokable]
        fn handoff_view(self: &DirModel) -> QString;
        #[qinvokable]
        fn signal_ready(self: &DirModel);
        /// Open every selected file with its default handler. One launch
        /// when the handler takes a list, one per file when it does not
        /// (DESIGN §6.18). Returns "" when there is nothing multi-file to
        /// do, so the caller falls back to ordinary activation.
        #[qinvokable]
        fn activate_selection(self: Pin<&mut DirModel>) -> QString;
        /// Applications that can open the row, as JSON. Read from the
        /// desktop database, never from a localized command's output
        /// (DESIGN §6.17).
        #[qinvokable]
        fn open_with_list(self: &DirModel, row: i32) -> QString;
        /// Open the row with a specific desktop entry id.
        #[qinvokable]
        fn open_with_id(self: &DirModel, row: i32, id: &QString) -> QString;
        /// Preview a bulk rename over the selection, as JSON. Touches
        /// nothing: the user sees every old → new before anything happens
        /// (DESIGN §6.16).
        #[qinvokable]
        fn bulk_preview(self: &DirModel, row: i32, pattern: &QString) -> QString;
        /// Run a bulk rename the user has already seen. All or nothing.
        #[qinvokable]
        fn bulk_apply(self: Pin<&mut DirModel>, row: i32, pattern: &QString) -> QString;
        /// The rename card's starting text: the selected names, one per
        /// line, in screen order. "" when a name holds a line break (the
        /// card cannot show it as one line; F2 renames it alone).
        #[qinvokable]
        fn bulk_names(self: &DirModel, row: i32) -> QString;
        /// Check an edited list (one new name per line, same order) as
        /// JSON: ok, summary, changing, and each line's problem or null.
        /// Touches nothing.
        #[qinvokable]
        fn bulk_check(self: &DirModel, row: i32, names: &QString) -> QString;
        /// Rename each file to its line of `names`. All or nothing, one
        /// Ctrl+Z puts every name back.
        #[qinvokable]
        fn bulk_apply_names(self: Pin<&mut DirModel>, row: i32, names: &QString) -> QString;

        /// The current clash as JSON, "?conflict" while reading it, or "".
        #[qinvokable]
        fn conflict_json(self: &DirModel) -> QString;
        #[qsignal]
        fn conflict_display_changed(self: Pin<&mut DirModel>);
        /// Answer the current clash: "replace", "keep-both" or "skip", for
        /// this item or (`all`) every clash still unanswered. Returns
        /// "?conflict" while more questions remain, "" once the job has
        /// started, or a reason it could not.
        #[qinvokable]
        fn conflict_answer(self: Pin<&mut DirModel>, choice: &QString, all: bool) -> QString;
        /// Drop the held transfer. Nothing was written.
        #[qinvokable]
        fn conflict_cancel(self: Pin<&mut DirModel>);

        /// Poll the running job; refreshes the listing when it finishes.
        /// Returns a JSON snapshot, or "" when no job is running.
        #[qinvokable]
        fn poll_job(self: Pin<&mut DirModel>) -> QString;
        #[qinvokable]
        fn cancel_job(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn job_stop_shortcut(self: Pin<&mut DirModel>, arm: bool) -> QString;
        #[qinvokable]
        fn job_running(self: &DirModel) -> bool;
        /// Cancel was asked for and the worker has not stopped yet. It may be
        /// waiting on a slow drive or a remote call that has not returned.
        #[qinvokable]
        fn job_stopping(self: &DirModel) -> bool;
        /// Compress or extract work this tab started that is still running.
        #[qinvokable]
        fn archive_running(self: &DirModel) -> bool;
        /// A permissions change this tab applied whose outcome has not been
        /// handled yet. It cannot be stopped part-way (DESIGN §6.26).
        #[qinvokable]
        fn permissions_running(self: &DirModel) -> bool;
        /// What this tab is still doing inside a connected place (`kind` is
        /// "ssh", "tailnet" or "cloud"): "transfer", "stopping", "archive",
        /// "permissions", or "" for nothing. In memory only; never touches
        /// the place.
        #[qinvokable]
        fn work_on_place(self: &DirModel, kind: QString, name: QString) -> QString;

        // --- selection ---------------------------------------------------
        /// Toggle the row in the selection (Space, Ctrl+click).
        #[qinvokable]
        fn sel_toggle(self: Pin<&mut DirModel>, row: i32);
        /// Select exactly this row, dropping everything else (plain click).
        #[qinvokable]
        fn sel_only(self: Pin<&mut DirModel>, row: i32);
        /// Extend the selection from the anchor to this row (Shift).
        #[qinvokable]
        fn sel_range_to(self: Pin<&mut DirModel>, row: i32);
        /// Select every VISIBLE entry (Ctrl+A) — never what the filter hides.
        #[qinvokable]
        fn sel_all(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn sel_clear(self: Pin<&mut DirModel>);
        /// Invert the selection over the rows shown (never what the filter
        /// hides).
        #[qinvokable]
        fn sel_invert(self: Pin<&mut DirModel>);
        /// Start a rubber band. `additive` (Ctrl held) keeps the current
        /// selection as the base; otherwise the band starts from nothing.
        #[qinvokable]
        fn band_begin(self: Pin<&mut DirModel>, additive: bool);
        /// The band covers rows r1..=r2 and columns c1..=c2 of a layout with
        /// `cols` items per row (1 for Rows). Index = row * cols + col.
        #[qinvokable]
        fn band_update(self: Pin<&mut DirModel>, r1: i32, r2: i32, c1: i32, c2: i32, cols: i32);
        /// The same for tiles of different sizes: the covered rows as
        /// inclusive [from, to, from, to, …] pairs.
        #[qinvokable]
        fn band_rows(self: Pin<&mut DirModel>, ranges: &QVector_i32);
        /// What a key press means under a preset ("standard", "vim", "mac",
        /// "windows"): an action name, "tab-N", or "" when the window's own
        /// handler decides. One table drives this and the `?` key map.
        #[qinvokable]
        fn key_action(self: &DirModel, preset: &QString, key: i32, mods: i32) -> QString;
        /// The `?` key map for a preset, as JSON rows {group, keys, does}.
        #[qinvokable]
        fn keymap_json(self: &DirModel, preset: &QString) -> QString;
        /// Start creating an empty file here. "" on admission, or why not.
        #[qinvokable]
        fn new_file(self: Pin<&mut DirModel>, name: &QString, ticket: i32) -> QString;
        #[qsignal]
        fn new_file_finished(self: Pin<&mut DirModel>, ticket: i32, error: QString);
        #[qsignal]
        fn new_file_cancelled(self: Pin<&mut DirModel>, ticket: i32);
        #[qinvokable]
        fn refresh_templates(self: Pin<&mut DirModel>);
        #[qinvokable]
        fn create_from_template(
            self: Pin<&mut DirModel>,
            token: &QString,
            destination: &QString,
            name: &QString,
        ) -> QString;
        #[qsignal]
        fn template_created(self: Pin<&mut DirModel>, name: QString, error: QString);
        /// The removable drive this folder is on, as its device path, or ""
        /// (Ctrl+E ejects it).
        #[qinvokable]
        fn device_here(self: &DirModel) -> QString;
        #[qinvokable]
        fn sel_contains(self: &DirModel, row: i32) -> bool;
        #[qinvokable]
        fn sel_count(self: &DirModel) -> i32;
        /// Several chosen entries at a glance, as JSON: the first few, how
        /// many of each kind, and the colours all of them have.
        #[qinvokable]
        fn selection_summary(self: &DirModel) -> QString;
        /// Status-line summary, e.g. "3 selected · 2.3 GB".
        #[qinvokable]
        fn sel_summary(self: &DirModel) -> QString;
    }

    unsafe extern "RustQt" {
        /// # Safety
        /// Inherited beginResetModel. Caller must ensure `end_reset_model`
        /// follows on every path.
        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut DirModel>);
        /// # Safety
        /// Inherited endResetModel; only valid after `begin_reset_model`.
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut DirModel>);

        /// # Safety
        /// GUI thread only; paired around a pure row permutation.
        #[inherit]
        #[cxx_name = "beginSortLayout"]
        unsafe fn begin_sort_layout(self: Pin<&mut DirModel>);
        /// # Safety
        /// Mapping belongs to the frame installed after beginSortLayout.
        #[inherit]
        #[cxx_name = "endSortLayout"]
        unsafe fn end_sort_layout(self: Pin<&mut DirModel>, rows: &[i32]);

        /// Index of a row, for targeted row updates.
        /// # Safety
        /// Qt-owned; must be called on the GUI thread.
        #[inherit]
        unsafe fn index(
            self: &DirModel,
            row: i32,
            column: i32,
            parent: &QModelIndex,
        ) -> QModelIndex;

        /// # Safety
        /// Inherited beginInsertRows; `end_insert_rows` must follow.
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(
            self: Pin<&mut DirModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        /// # Safety
        /// Inherited endInsertRows; only valid after `begin_insert_rows`.
        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut DirModel>);
        /// # Safety
        /// Inherited beginRemoveRows; `end_remove_rows` must follow.
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        unsafe fn begin_remove_rows(
            self: Pin<&mut DirModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        /// # Safety
        /// Inherited endRemoveRows; only valid after `begin_remove_rows`.
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        unsafe fn end_remove_rows(self: Pin<&mut DirModel>);

        /// Repaint a row span without resetting the model (which would lose
        /// the scroll position and every delegate).
        /// # Safety
        /// Qt-owned; must be called on the GUI thread.
        #[inherit]
        #[cxx_name = "dataChanged"]
        unsafe fn data_changed(
            self: Pin<&mut DirModel>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QVector_i32,
        );
    }

    // QAbstractListModel overrides.
    unsafe extern "RustQt" {
        #[qinvokable]
        #[cxx_override]
        fn data(self: &DirModel, index: &QModelIndex, role: i32) -> QVariant;
        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &DirModel, parent: &QModelIndex) -> i32;
        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &DirModel) -> QHash_i32_QByteArray;
    }

    unsafe extern "RustQt" {
        /// QA-only state writer. Writes nothing unless the harness sets the
        /// environment variable naming a destination file, so a normal run has
        /// no extra behaviour at all.
        #[qobject]
        #[qml_element]
        type QaWriter = super::QaWriterRust;

        #[qinvokable]
        fn env_path(self: &QaWriter, var: &QString) -> QString;
        #[qinvokable]
        fn write(self: &QaWriter, path: &QString, contents: &QString) -> bool;
    }

    unsafe extern "RustQt" {
        /// Theme tokens exposed to QML. QML contains no literals.
        #[qobject]
        #[qml_element]
        #[qproperty(QString, name)]
        #[qproperty(bool, is_light)]
        /// Bumped whenever the token values change. QML bindings read it so
        /// they re-evaluate: `color()` is a call, which QML cannot track.
        #[qproperty(i32, revision)]
        /// Bumped when the file-type data (MIME database, special folders)
        /// has been (re)loaded, so bindings that ask for a look re-evaluate.
        #[qproperty(i32, icons_rev)]
        type ThemeTokens = super::ThemeTokensRust;

        /// Follow Omarchy theme switches from now on (live reload).
        #[qinvokable]
        fn watch_theme(self: Pin<&mut ThemeTokens>);

        #[qinvokable]
        fn color(self: &ThemeTokens, key: &QString) -> QString;
        #[qinvokable]
        fn metric(self: &ThemeTokens, key: &QString) -> f64;
        #[qinvokable]
        fn reload(self: Pin<&mut ThemeTokens>);
        #[qinvokable]
        fn load_theme_dir(self: Pin<&mut ThemeTokens>, dir: &QString, name: &QString);
        /// How an entry is drawn, for its `iconKey` role:
        /// `shape\tfamily\tlabel\tglyph` (DESIGN §6.21). A lookup in memory:
        /// the MIME database was read on a worker.
        #[qinvokable]
        fn icon_look(self: &ThemeTokens, key: &QString) -> QString;
    }

    // Lets a worker thread queue work back onto the GUI thread.
    impl cxx_qt::Threading for DirModel {}
    impl cxx_qt::Threading for ThemeTokens {}
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QString, QStringList, QVariant};
use gust_core::entry::{Entry, EntryKind, SortField};
use gust_core::lister::{stat_entry, CancelToken};
use gust_core::location::LocationKey;

use gust_core::theme::Tokens;
use std::path::{Path, PathBuf};

#[path = "projection_bridge.rs"]
mod projection_bridge;

// Role ids exposed to QML.
const ROLE_NAME: i32 = 0x0100;
const ROLE_KIND: i32 = 0x0101;
const ROLE_SIZE: i32 = 0x0102;
const ROLE_MODIFIED: i32 = 0x0103;
const ROLE_IS_DIR: i32 = 0x0104;
const ROLE_IS_HIDDEN: i32 = 0x0105;
const ROLE_IS_SYMLINK: i32 = 0x0106;
const ROLE_LINK_OK: i32 = 0x0107;
const ROLE_PATH: i32 = 0x0108;
const ROLE_SELECTED: i32 = 0x0109;
const ROLE_THUMB: i32 = 0x010A;
const ROLE_TYPE_TEXT: i32 = 0x010B;
const ROLE_CLIP: i32 = 0x010C;
const ROLE_ICON_KEY: i32 = 0x010D;
const ROLE_EMBLEMS: i32 = 0x010E;
const ROLE_TAGS: i32 = 0x010F;
const ROLE_ITEMS: i32 = 0x0110;
const ROLE_COVER: i32 = 0x0111;

struct HistoryVisit {
    key: LocationKey,
    cursor: Option<std::ffi::OsString>,
}

pub struct DirModelRust {
    empty_reason: QString,
    empty_scope: QString,
    columns_side: QString,
    columns_visual: QString,
    columns_thumbs: QString,
    everywhere: QString,
    everywhere_thumbs: QString,
    /// What is typed in the search box.
    everywhere_text: String,
    /// Rows for an empty box.
    everywhere_start: crate::everywhere::Shown,
    everywhere_paths: std::collections::HashMap<String, PathBuf>,
    /// The reading of names, and the search now under way.
    everywhere_read: CancelToken,
    everywhere_search: CancelToken,
    everywhere_busy: bool,
    /// More names came in during that search.
    everywhere_again: bool,
    columns_visual_cancel: CancelToken,
    columns_gen: u64,
    template_items: QString,
    template_paths: Vec<PathBuf>,
    template_revision: u64,
    templates_loading: bool,
    template_creating: bool,
    template_cancel: CancelToken,
    peek_visual: QString,
    peek_gen: u64,
    connect_cancel: CancelToken,
    ssh_check_url: Option<String>,
    peek_visual_cancel: CancelToken,
    peek_facts: QString,
    peek_facts_ticket: CancelToken,
    /// The file Quick Look shows, byte-exact. Rows move under an open
    /// preview (a chmod reloads the folder); this does not.
    preview_target: Option<std::path::PathBuf>,
    run_token: i32,
    pending_run: Option<(gust_core::open::RunTarget, String)>,
    /// The sound Quick Look is playing, if any. Dropping it stops it.
    peek_player: Option<gust_thumbs::audio::Player>,
    delete_total: QString,
    delete_gen: u64,
    delete_request_gen: u64,
    delete_request: Option<crate::trash_work::DeleteRequest>,
    trash_busy: bool,
    empty_trash_cancel: gust_core::lister::CancelToken,
    empty_trash_plan: Option<gust_ops::trash::EmptyTrashPlan>,
    bookmark_connect_cancel: gust_core::lister::CancelToken,
    trash_paths: Vec<PathBuf>,
    trash_list_gen: u64,
    trash_rows: Vec<crate::trash_work::ListedTrash>,
    location: QString,
    location_display: QString,
    tab_disclosure_path: QString,
    home_path: QString,
    count: i32,
    lead_dirs: i32,
    all_pictures: bool,
    settled: bool,
    show_hidden: bool,
    status: QString,
    selection_text: QString,
    notice: QString,
    sort_field: QString,
    sort_ascending: bool,
    folders_first: bool,
    local_sort: crate::sort_state::SortState,
    filter: QString,
    cursor: i32,

    key: LocationKey,
    /// Everything listed, before hidden/filter narrowing.
    frame: std::sync::Arc<crate::projection::Frame>,
    runtime: crate::projection::Runtime,
    requested_key: LocationKey,
    navigation_epoch: u64,
    request_revision: u64,
    sort_request_revision: u64,
    selection_revision: u64,
    projection_subscribed: bool,
    sort_pending: bool,
    filter_pending: bool,
    selection_pending: bool,
    shown_filter: QString,
    publishing_mapping: bool,
    callbacks: std::sync::Arc<crate::callback_metrics::Callbacks>,
    marked_count: usize,
    meta_request: u64,
    columns_revision: String,
    columns_cursor: Option<std::ffi::OsString>,
    columns_tokens: std::collections::HashSet<String>,
    generation: u64,
    back: Vec<HistoryVisit>,
    forward: Vec<HistoryVisit>,
    /// Buffers type-ahead keystrokes so "Pro" searches for "Pro".
    type_ahead: gust_core::search::TypeAhead,
    /// Exact receipts and labels from the last successful Trash batch.
    last_trashed_batch: crate::trash_work::UndoBatch,
    /// Every (from, to) of the last bulk rename, so one Ctrl+Z puts them
    /// all back — one user action, one undo entry (DESIGN §6.16).
    last_bulk_rename: Vec<(std::path::PathBuf, std::path::PathBuf)>,
    /// The newest link Gust made, for Ctrl+Z.
    last_link: Option<gust_ops::attrs::LinkMade>,
    /// The newest permissions change, for Ctrl+Z.
    last_modes: Vec<gust_ops::attrs::ModeChanged>,
    /// The permissions card's latest read: its token, and the exact items
    /// an Apply for that token changes (DESIGN §6.26).
    perms_token: i32,
    perms_paths: Vec<PathBuf>,
    /// An applied change until its outcome, undo and report are handled.
    /// Same shape as archive work: no cancel, released on drop.
    perms_work: crate::place_work::ArchiveWork,
    /// Undo for links dropped, owners changed, images pasted.
    last_extra: UndoExtra,
    /// What Ctrl+C / Ctrl+X marked, as paths, so rows can show it.
    clip_set: std::sync::Arc<std::collections::HashSet<PathBuf>>,
    /// What Ctrl+C / Ctrl+X marked, waiting for a paste.
    clipboard: Option<(Vec<std::path::PathBuf>, ClipMode)>,
    clipboard_read: crate::clipboard::ReadGate,
    /// The job currently running, if any. Only one at a time in M2.
    job: Option<gust_ops::jobs::JobHandle>,
    /// Compress and extract work still running on its worker.
    archive_work: crate::place_work::ArchiveWork,
    /// A copy/move waiting for the user to answer its name clashes.
    pending: Option<PendingTransfer>,
    new_file_work: Option<(i32, CancelToken)>,
    #[cfg(test)]
    new_file_before_io: Option<Box<dyn FnOnce() + Send>>,
    #[cfg(test)]
    conflict_before_io: Option<Box<dyn FnOnce() + Send>>,
    /// Speed of the running job, sampled on each poll.
    job_rate: gust_ops::rate::RateMeter,
    job_clock: Option<std::time::Instant>,
    /// Cancels the listing worker when the user navigates away.
    load_cancel: CancelToken,
    /// Live updates for the folder on screen. Replaced on every navigation,
    /// dropped (thread stopped) when the folder is left.
    watch_owner: crate::watch_service::Handle,
    watch_enabled: bool,
    watch_subscribed: bool,
    /// Watches on udev's /dev/disk folders, so a stick plugged in or
    /// pulled out shows up without a restart.
    device_watches: Vec<gust_core::watch::DirWatch>,
    unlock_device: Option<gust_core::devices::DeviceObservation>,
    device_action_cancel: gust_core::lister::CancelToken,
    /// Which folder `watch` is on, so a same-folder reload keeps it.
    watch_key: Option<PathBuf>,
    /// Increments per watch, so a late change from a replaced watch is
    /// ignored.
    watch_gen: u64,
    /// Rows are referred to by index while a prompt/menu is up.
    live_hold: bool,
    drag_hold: bool,
    /// After a rename or new folder, the cursor goes to this name once it
    /// appears in the listing.
    focus_name: Option<std::ffi::OsString>,
    /// A folder just made in a folder or Save dialog, until it is the choice.
    made_folder: Option<LocationKey>,
    /// Why the window is not showing what the launch argument named, or
    /// None. Decided once at startup and read once by the window.
    startup_notice: Option<String>,
    focus_revision: u64,
    /// A change arrived during the hold; apply it when the hold ends.
    live_dirty: bool,
    /// A live relist is running; another change waits for it.
    live_busy: bool,
    /// Newest chooser_check; an older answer is ignored, and its worker
    /// stops at the next target.
    chooser_token: std::sync::Arc<std::sync::atomic::AtomicI32>,
    /// Checks still running. Each may be stuck on a stalled mount, and a
    /// stat cannot be interrupted, so their number is capped.
    chooser_checks: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Cancels the thumbnail pass when the location changes.
    thumb_cancel: CancelToken,
    /// Repeated viewport reports must not restart an identical in-flight pass.
    thumb_work: crate::thumbnails::Work,
    /// name -> total size of that sub-folder, filled in the background.

    /// Cancels the folder-size pass when the location changes.
    size_cancel: CancelToken,
    size_work: crate::thumbnails::Work,
    /// What each folder on screen holds, by name.
    faces: std::collections::HashMap<std::ffi::OsString, FolderFace>,
    faces_dir: Option<PathBuf>,
    face_cancel: CancelToken,
    face_work: crate::thumbnails::Work,
    /// What the in-flight drag carries, captured when it started.
    drag_payload: Vec<PathBuf>,
    /// The mount table as it was when the drag started: decides whether a
    /// plain drop moves (same drive) or copies (another one).
    drag_mounts: Vec<PathBuf>,
    /// True while a find is running or its results are shown.
    finding: bool,
    find_needle: QString,
    find_notice: QString,
    find_content: bool,
    find_pending: bool,
    place_busy: bool,
    /// A mounted SMB folder awaiting consent in this tab.
    pending_share_open: Option<PathBuf>,
    peek_hash: QString,
    /// What was selected when the current rubber band started.
    band_base: Option<std::sync::Arc<crate::projection::BandBase>>,
    band_active: bool,
    band_rectangle: Option<Vec<crate::projection::BandRect>>,
    jump_rev: i32,
    jump_completion: QString,
    places_json: QString,
    sharing_json: QString,
    sharing_busy: bool,
    sharing_checking: bool,
    sharing_work: SharingWork,
    /// Coalesce periodic and explicit refreshes; never publish overlapping snapshots.
    places_refreshing: bool,
    places_again: bool,
    jump_cands: Vec<gust_core::jump::Candidate>,
    jump_context: crate::folder_jump::Context,
    jump_request: u64,
    jump_cancel: CancelToken,
    /// Cancels a running hash (Quick Look closed, another file asked).
    hash_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Cancels a running find. Escape, a new find, or navigating away.
    find_cancel: CancelToken,
    /// The folder the user was browsing before the find. Results are a
    /// VIEW, not a navigation: leaving them returns here.
    find_origin: Option<LocationKey>,
    /// The row the cursor was on when the search started.
    find_return: Option<std::ffi::OsString>,
    /// True while a view that displays thumbnails (Grid) is active. Set by
    /// QML, which owns the view mode.
    thumbs_wanted: bool,
    preferences_ready: bool,
    preferences_pending: bool,
    preferences_error: QString,
    preferences_revision: QString,
    preferences_saved_revision: QString,
    preferences_subscription: Option<crate::preferences::Subscription>,
    /// Selected entry NAMES (DESIGN.md §4.1) — never row indices.

    /// The last completed copy/move, kept so Ctrl+Z can ask for its inverse.
    /// Cleared once undone, or superseded by the next job.
    last_job: Option<gust_ops::journal::Job>,
    /// A worker is reading details for rows that scrolled into view.
    meta_busy: bool,
    meta_cancel: CancelToken,
    meta_rev: i32,
    /// The newest request that arrived while it was busy (first, count).
    meta_again: Option<(i32, i32)>,
    /// The rows the view last reported as on screen (first, count).
    view_rows: (i32, i32),
}

impl std::ops::Deref for DirModelRust {
    type Target = crate::projection::Frame;
    fn deref(&self) -> &Self::Target {
        &self.frame
    }
}
impl Drop for DirModelRust {
    fn drop(&mut self) {
        if let Some((_, cancel)) = &self.new_file_work {
            cancel.cancel();
        }
        if let Some(pending) = &self.pending {
            pending.display_cancel.cancel();
        }
        self.peek_visual_cancel.cancel();
        self.columns_visual_cancel.cancel();
        self.everywhere_read.cancel();
        self.everywhere_search.cancel();
        self.peek_facts_ticket.cancel();
        self.connect_cancel.cancel();
        self.bookmark_connect_cancel.cancel();
        self.empty_trash_cancel.cancel();
        self.device_action_cancel.cancel();
        self.template_cancel.cancel();
        // Runtime retains the displayed owner until this GUI reference leaves.
        let empty = crate::projection::Frame::empty(self.key.clone());
        let old = std::mem::replace(&mut self.frame, empty);
        drop(old);
        self.runtime
            .close_with_aux((self.band_base.take(), std::mem::take(&mut self.clip_set)));
    }
}

/// A copy or move held back until every name clash has an answer.
struct PendingTransfer {
    req: gust_ops::jobs::Request,
    clashes: Vec<gust_ops::jobs::Clash>,
    answers: std::collections::HashMap<PathBuf, gust_ops::journal::ConflictPolicy>,
    display: QString,
    display_cancel: CancelToken,
    /// The paste came from a cut: the clipboard is consumed only when the
    /// job really starts, so a cancelled dialog leaves it pasteable.
    consumes_cut: bool,
}

#[derive(Default)]
struct SharingWork {
    cancel: CancelToken,
    prepared: Vec<PathBuf>,
    active_paths: Vec<PathBuf>,
}

impl Drop for SharingWork {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// What a transfer funnel returns when it must ask first. QML opens the
/// conflict dialog on it; anything else non-empty is a refusal to show.
const NEEDS_ANSWERS: &str = "?conflict";

/// What a place operation's worker found.
enum PlaceOutcome {
    /// Browse this folder (unless the user moved on), then report success.
    Open {
        path: std::path::PathBuf,
        status: String,
    },
    /// Offer to open an SMB mount once the user accepts the shared account.
    ConfirmShare(PathBuf),
    /// Report success with a status line.
    Done(String),
    /// Browse this folder, and tell the user something they must not miss
    /// (files that were set aside to make the connection possible).
    OpenNotice {
        path: std::path::PathBuf,
        status: String,
        notice: String,
    },
    /// Report a failure the user must read.
    Failed(String),
    /// Continue on the GUI thread (e.g. leave a mount, then unmount it).
    Then(Box<dyn FnOnce(Pin<&mut qobject::DirModel>) + Send>),
}

/// A worker panic is an unknown outcome, not permission to retry its effects.
fn run_place_work<F>(work: F) -> std::thread::Result<PlaceOutcome>
where
    F: FnOnce() -> PlaceOutcome,
{
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
}

/// Is this the administrator window (root, started through pkexec)? Set
/// only by main.rs after it checked it is really running as root.
pub fn admin_session() -> bool {
    std::env::var_os("GUST_ADMIN").is_some_and(|v| v == "1")
}

/// What the administrator window refuses, in one sentence.
const ADMIN_REFUSAL: &str = "Administrator window: files are never opened or run here";

/// Undo for the actions added in v1 (each newest action owns Ctrl+Z).
#[derive(Debug, Clone, Default)]
pub enum UndoExtra {
    #[default]
    None,
    Links(Vec<gust_ops::attrs::LinkMade>),
    Owners(Vec<gust_ops::attrs::OwnerChanged>),
    Created(gust_ops::create::Created),
    Renamed(gust_ops::attrs::RenameMade),
    Tags(Vec<gust_ops::tags::TagChanged>),
}

/// Whether a clipboard entry will be copied or moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipMode {
    Copy,
    Cut,
}

/// Text destinations must have the same identity before and after navigation.
/// This is lexical preparation only; resolving symlinks would require I/O and
/// would change the meaning of parent components.
fn typed_navigation_path(typed: &str) -> PathBuf {
    let path = match std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        Some(home) if typed == "~" || typed.starts_with("~/") => {
            gust_core::jump::expand(typed, Path::new(&home))
        }
        _ => PathBuf::from(typed),
    };
    path.components().collect()
}

/// Resolve the command line before Qt starts. Creating another tab must not
/// probe the launch directory again (it may now be a disconnected share).
pub(crate) fn startup() -> &'static crate::cli::Startup {
    static START: std::sync::OnceLock<crate::cli::Startup> = std::sync::OnceLock::new();
    START.get_or_init(resolve_launch)
}

/// Where Gust should open, decided once at startup.
///
/// A file manager must honour `gust /some/path` — that is how a desktop
/// "Open containing folder" action invokes it — and `gust /some/file`, which
/// is how a launcher hands it a file: the folder opens with the cursor on
/// that file. An argument that cannot be honoured opens the nearest folder
/// that exists (or `$HOME`) with one line saying so, rather than nothing.
fn resolve_launch() -> crate::cli::Startup {
    use crate::cli::Startup;
    let home = || {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"))
    };

    // The administrator window was handed its folder by its parent, which
    // already checked it (main.rs, prepare_admin_session).
    if let Some(d) = std::env::var_os("GUST_ADMIN_FOLDER") {
        if admin_session() {
            return Startup::folder(PathBuf::from(d));
        }
    }

    // First ordinary argument wins; options end at `--`.
    let path = match crate::cli::startup_argument(std::env::args_os().skip(1)) {
        None => return Startup::folder(home()),
        Some(Err(arg)) => return crate::cli::unusable_startup(&arg, &home()),
        Some(Ok(path)) => path,
    };

    // Resolve relative to the working directory the user launched from.
    let abs = if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| home())
            .join(path)
    };

    // A stat on a stalled network mount blocks in the kernel, and this runs
    // before the window exists: Gust would never paint at all. Ask a
    // killable child first when the path is the kind that can stall
    // (plan §3 rule 3, DESIGN §6.12).
    {
        use gust_core::stall::{probe_if_risky, Reachability, DEFAULT_PROBE_MS};
        if let stalled @ Reachability::Stalled { .. } =
            probe_if_risky(&abs, std::time::Duration::from_millis(DEFAULT_PROBE_MS))
        {
            // Start at home rather than not starting. The place is reported
            // once there is a window to report it in.
            return Startup {
                notice: Some(stalled.message(&gust_core::stall::place_name_for(&abs))),
                ..Startup::folder(home())
            };
        }
    }

    crate::cli::resolve_startup(&abs, &home())
}

impl DirModelRust {
    /// The entry the cursor was asked to land on is a hidden one: show
    /// hidden files in this window, or the list filters it out before the
    /// cursor can find it (`gust ~/project/.env`, or another app's "Show in
    /// folder" on a dotfile). This window only; the saved preference is not
    /// touched.
    fn reveal_focus(&mut self) {
        if self
            .focus_name
            .as_deref()
            .is_some_and(crate::cli::is_hidden_name)
        {
            self.show_hidden = true;
        }
    }
}

// A caller can explicitly request either state. Keep this local to its
// dialog, including when saved preferences arrive after the initial listing.
fn chooser_show_hidden() -> Option<bool> {
    std::env::var("GUST_CHOOSER")
        .ok()
        .filter(|s| !s.is_empty())?;
    std::env::var("GUST_CHOOSER_SHOW_HIDDEN").ok()?.parse().ok()
}

impl Default for DirModelRust {
    fn default() -> Self {
        let start = startup().clone();
        let home = start.folder;
        let mut model = Self::fresh(home.clone());
        // `gust /some/file`: the cursor goes on that file. A "Show in
        // folder" request (GUST_SELECT) names its own and keeps priority.
        if model.focus_name.is_none() {
            model.focus_name = start.focus;
        }
        model.reveal_focus();
        model.startup_notice = start.notice;
        // A window started by a tab detach picks up where the tab was:
        // history, selection, cursor, hidden files, view. Taken once (the
        // file is deleted), and only if it names this same folder.
        if let Some(h) = std::env::var_os("GUST_HANDOFF")
            .inspect(|_| std::env::remove_var("GUST_HANDOFF"))
            .and_then(|p| gust_core::handoff::Handoff::take(std::path::Path::new(&p)))
            .filter(|h| h.location == home)
        {
            model.back = h
                .back
                .iter()
                .map(|path| HistoryVisit {
                    key: LocationKey::local(path),
                    cursor: None,
                })
                .collect();
            model.show_hidden = h.show_hidden;
            if model.focus_name.is_none() {
                model.focus_name = h.cursor_name.clone();
            }
            model.runtime.seed_selection(h.selected);
            if let Ok(mut v) = HANDOFF_VIEW.lock() {
                *v = h.view.clone();
            }
        }
        model
    }
}

impl DirModelRust {
    fn request_location(&mut self, key: LocationKey) {
        if key != self.requested_key {
            self.navigation_epoch = self.navigation_epoch.wrapping_add(1);
            self.pending_share_open = None;
            self.focus_name = None;
            self.requested_key = key;
        }
    }

    fn fresh(home: PathBuf) -> Self {
        let frame = crate::projection::Frame::empty(LocationKey::local(&home));
        let runtime = crate::projection::Runtime::new(frame.clone());
        DirModelRust {
            location: QString::from(&home.to_string_lossy().to_string()),
            location_display: QString::from(&home.to_string_lossy().to_string()),
            tab_disclosure_path: QString::from(&frame.all.key.tab_path()),
            home_path: QString::from(&std::env::var("HOME").unwrap_or_default()),
            count: 0,
            lead_dirs: 0,
            all_pictures: false,
            settled: false,
            show_hidden: chooser_show_hidden().unwrap_or(false),
            status: QString::from("starting"),
            selection_text: QString::from(""),
            notice: QString::from(""),
            empty_reason: QString::from(""),
            empty_scope: QString::default(),
            columns_side: QString::from(""),
            columns_visual: QString::from(""),
            columns_thumbs: QString::from(""),
            everywhere: QString::default(),
            everywhere_thumbs: QString::default(),
            everywhere_text: String::new(),
            everywhere_start: Default::default(),
            everywhere_paths: Default::default(),
            everywhere_read: CancelToken::new(),
            everywhere_search: CancelToken::new(),
            everywhere_busy: false,
            everywhere_again: false,
            columns_visual_cancel: CancelToken::new(),
            columns_gen: 0,
            template_items: QString::from("[]"),
            template_paths: Vec::new(),
            template_revision: 0,
            templates_loading: false,
            template_creating: false,
            template_cancel: CancelToken::new(),
            peek_visual: QString::from(""),
            peek_gen: 0,
            connect_cancel: CancelToken::new(),
            ssh_check_url: None,
            peek_visual_cancel: CancelToken::new(),
            peek_facts: QString::default(),
            peek_facts_ticket: CancelToken::new(),
            preview_target: None,
            run_token: 0,
            pending_run: None,
            peek_player: None,
            delete_total: QString::from(""),
            delete_gen: 0,
            delete_request_gen: 0,
            delete_request: None,
            trash_busy: false,
            empty_trash_cancel: Default::default(),
            empty_trash_plan: None,
            bookmark_connect_cancel: Default::default(),
            trash_paths: Vec::new(),
            trash_list_gen: 0,
            trash_rows: Vec::new(),
            sort_field: QString::from("name"),
            sort_ascending: true,
            folders_first: true,
            local_sort: Default::default(),
            filter: QString::from(""),
            cursor: 0,
            key: LocationKey::local(&home),
            frame,
            runtime,
            requested_key: LocationKey::local(&home),
            navigation_epoch: 0,
            request_revision: 0,
            sort_request_revision: 0,
            selection_revision: 0,
            projection_subscribed: false,
            sort_pending: false,
            filter_pending: false,
            selection_pending: false,
            shown_filter: QString::default(),
            publishing_mapping: false,
            callbacks: std::sync::Arc::new(crate::callback_metrics::Callbacks::from_environment()),
            marked_count: 0,
            meta_request: 0,
            columns_revision: String::new(),
            columns_cursor: None,
            columns_tokens: std::collections::HashSet::new(),
            generation: 0,
            back: Vec::new(),
            forward: Vec::new(),
            type_ahead: gust_core::search::TypeAhead::default(),
            last_trashed_batch: Vec::new(),
            last_bulk_rename: Vec::new(),
            last_link: None,
            last_modes: Vec::new(),
            perms_token: 0,
            perms_paths: Vec::new(),
            perms_work: Default::default(),
            last_extra: UndoExtra::None,
            clip_set: Default::default(),
            clipboard: None,
            clipboard_read: Default::default(),
            pending: None,
            new_file_work: None,
            #[cfg(test)]
            new_file_before_io: None,
            #[cfg(test)]
            conflict_before_io: None,
            job_rate: gust_ops::rate::RateMeter::new(),
            job_clock: None,
            job: None,
            archive_work: Default::default(),
            load_cancel: CancelToken::new(),
            watch_owner: crate::watch_service::Handle::new(),
            watch_enabled: false,
            watch_subscribed: false,
            device_watches: Vec::new(),
            unlock_device: None,
            device_action_cancel: Default::default(),
            watch_key: None,
            watch_gen: 0,
            live_hold: false,
            drag_hold: false,
            // "Show in folder" from another app: the file to put the cursor
            // on once the first listing is in. Read once; never inherited by
            // windows this one opens.
            focus_revision: 1,
            focus_name: std::env::var_os("GUST_SELECT")
                .filter(|v| !v.is_empty())
                .inspect(|_| std::env::remove_var("GUST_SELECT")),
            made_folder: None,
            startup_notice: None,
            live_dirty: false,
            live_busy: false,
            chooser_token: Default::default(),
            chooser_checks: Default::default(),
            thumb_cancel: CancelToken::new(),
            thumb_work: crate::thumbnails::Work::default(),

            size_cancel: CancelToken::new(),
            size_work: crate::thumbnails::Work::default(),
            faces: Default::default(),
            faces_dir: None,
            face_cancel: CancelToken::new(),
            face_work: crate::thumbnails::Work::default(),
            drag_payload: Vec::new(),
            drag_mounts: Vec::new(),
            finding: false,
            find_needle: QString::from(""),
            find_notice: QString::default(),
            find_content: false,
            find_pending: false,
            place_busy: false,
            pending_share_open: None,
            peek_hash: QString::default(),
            band_base: None,
            band_active: false,
            band_rectangle: None,
            jump_rev: 0,
            jump_completion: QString::default(),
            places_json: QString::from("{}"),
            sharing_json: QString::from("{}"),
            sharing_busy: false,
            sharing_checking: false,
            sharing_work: SharingWork::default(),
            places_refreshing: false,
            places_again: false,
            jump_cands: Vec::new(),
            jump_context: crate::folder_jump::Context::default(),
            jump_request: 0,
            jump_cancel: CancelToken::new(),
            hash_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            find_cancel: CancelToken::new(),
            find_origin: None,
            find_return: None,
            thumbs_wanted: false,
            preferences_ready: false,
            preferences_pending: false,
            preferences_error: QString::default(),
            preferences_revision: QString::from("0"),
            preferences_saved_revision: QString::from("0"),
            preferences_subscription: None,

            last_job: None,
            meta_busy: false,
            meta_cancel: CancelToken::new(),
            meta_rev: 0,
            meta_again: None,
            view_rows: (0, 0),
        }
    }

    fn sort_spec(&self) -> gust_core::entry::SortSpec {
        let field = match self.sort_field.to_string().as_str() {
            "size" => SortField::Size,
            "modified" => SortField::Modified,
            "kind" => SortField::Kind,
            _ => SortField::Name,
        };
        gust_core::entry::SortSpec {
            field,
            ascending: self.sort_ascending,
            dirs_first: self.folders_first,
        }
    }

    fn face_of(&self, e: &Entry) -> Option<&FolderFace> {
        if e.kind != EntryKind::Dir
            || self.finding
            || self.faces_dir.as_deref() != self.key.as_path()
        {
            return None;
        }
        self.faces.get(&e.name)
    }

    fn entry_at(&self, row: i32) -> Option<&Entry> {
        let idx = *self.visible.get(usize::try_from(row).ok()?)?;
        self.all.get(idx)
    }

    /// What an entry looks like, as a key `icon_look` resolves.
    fn icon_key_of(&self, e: &Entry) -> String {
        let full = self
            .key
            .as_path()
            .map(|d| d.join(&e.name))
            .unwrap_or_default();
        gust_core::icons::key_for(&e.name, e.kind, e.meta.as_ref(), &full)
    }

    /// Where a Save would land, from the name field and the folder on
    /// screen. Pure: nothing here touches the disk.
    fn chooser_save_targets(&self, save_name: &str) -> Result<Vec<PathBuf>, String> {
        let dir = self
            .key
            .as_path()
            .map(|p| p.to_path_buf())
            .ok_or_else(|| "choose a folder on this computer".to_string())?;
        if std::env::var("GUST_CHOOSER").as_deref() == Ok("save-many") {
            return Ok(chooser_files().iter().map(|f| dir.join(f)).collect());
        }
        if save_name.contains('/') {
            return Err("a file name cannot contain /".to_string());
        }
        let bare = std::path::Path::new(save_name)
            .file_name()
            .ok_or_else(|| "type a file name".to_string())?;
        Ok(vec![dir.join(bare)])
    }

    /// Local filesystem path of a visible row, if it has one.
    fn path_of_row(&self, row: i32) -> Option<std::path::PathBuf> {
        let name = self.entry_at(row).map(|e| e.name.clone())?;
        self.key.join(&name).as_path().map(|p| p.to_path_buf())
    }
}

/// Names for mounted places Gust knows better than their mount path does:
/// an opened phone is "Alex's iPhone", not `afc:host=<udid>`.
fn place_labels() -> &'static std::sync::Mutex<Vec<(std::path::PathBuf, String)>> {
    static S: std::sync::OnceLock<std::sync::Mutex<Vec<(std::path::PathBuf, String)>>> =
        std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// The place a path is in and its name: a phone Gust opened first, then the
/// general rule (Gust's own mounts, GVfs shares, drives).
fn place_of(path: &std::path::Path) -> Option<(std::path::PathBuf, String)> {
    let named = place_labels().lock().ok().and_then(|g| {
        g.iter()
            .filter(|(root, _)| path.starts_with(root))
            .max_by_key(|(root, _)| root.as_os_str().len())
            .cloned()
    });
    named.or_else(|| gust_core::location::place_root(path))
}

/// Where each plugged-in phone stands, by its id (DESIGN §6.13.1).
fn phone_states(
) -> &'static std::sync::Mutex<std::collections::HashMap<String, gust_remote::phones::PhoneState>> {
    static S: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, gust_remote::phones::PhoneState>>,
    > = std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// Phones the user stopped waiting for.
fn phone_cancels() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static S: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// The device list, shared by every tab's model (one machine, one list).
/// Overwrite a secret's bytes before they are freed. Volatile writes, so
/// the compiler cannot decide the stores are dead and drop them.
fn wipe(bytes: &mut Vec<u8>) {
    for b in bytes.iter_mut() {
        // SAFETY: `b` is a valid, aligned &mut u8 for the whole loop body.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    bytes.clear();
}

#[derive(Default)]
struct SidebarDevices {
    json: String,
    revision: u32,
    observed: Vec<gust_core::devices::DeviceObservation>,
}

fn devices_cache() -> &'static std::sync::Mutex<SidebarDevices> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<SidebarDevices>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        std::sync::Mutex::new(SidebarDevices {
            json: "[]".into(),
            ..Default::default()
        })
    })
}

/// How full a mounted drive is: {total, free}, in bytes. For a worker: a
/// drive that is failing can take a while to say.
fn space_of(mount: &Path) -> Option<serde_json::Value> {
    let s = rustix::fs::statvfs(mount).ok()?;
    let (total, free) = (s.f_blocks * s.f_frsize, s.f_bavail * s.f_frsize);
    (total > 0).then(|| {
        serde_json::json!({
            "total": total, "free": free, "used": 1.0 - free as f64 / total as f64,
            "text": format!("{} free of {}", human_size(free), human_size(total)),
        })
    })
}

/// "1 item", "12 items".
fn count_items<N: std::fmt::Display + PartialEq + From<u8>>(n: N) -> String {
    if n == N::from(1) {
        "1 item".to_string()
    } else {
        format!("{n} items")
    }
}

/// Label for a clipboard or command target: one name, or a count.
fn clip_label(paths: &[std::path::PathBuf]) -> String {
    match paths.len() {
        0 => "nothing".to_string(),
        1 => display_file_name(&paths[0]),
        n => count_items(n),
    }
}

/// The folder the permissions card names: the folder being shown when every
/// item is in it, another single shared folder by its path, else "".
fn shared_parent_label(
    read: &gust_ops::attrs::ModeTargets,
    here: Option<&std::path::Path>,
    here_shown: &str,
) -> String {
    let mut parents = read.targets.iter().map(|t| t.path.parent());
    let Some(Some(first)) = parents.next() else {
        return String::new();
    };
    if !parents.all(|p| p == Some(first)) {
        return String::new();
    }
    if here == Some(first) {
        return here_shown.to_string();
    }
    gust_core::location::escape_for_display(first.as_os_str())
}

/// The permissions card's facts (DESIGN §6.26). Pure: the caller has done
/// every read. Names come only from the user databases given; an id they do
/// not list is reported without a name rather than given one.
fn permissions_json(
    token: i32,
    read: &gust_ops::attrs::ModeTargets,
    place: &str,
    (euid, groups): (u32, Vec<u32>),
    passwd: &str,
    group: &str,
) -> serde_json::Value {
    use gust_core::properties::lookup_name;
    let t = &read.targets;
    if t.is_empty() {
        let error = if !read.missing.is_empty() {
            read.missing.join("; ")
        } else if read.links > 0 {
            "A link has no permissions of its own. Change the item it points to instead".to_string()
        } else {
            "Nothing to change here".to_string()
        };
        return serde_json::json!({"ok": false, "token": token, "error": error});
    }
    let same = |f: fn(&gust_ops::attrs::ModeTarget) -> u32| t.iter().all(|x| f(x) == f(&t[0]));
    let owner_same = same(|x| x.uid);
    let group_same = same(|x| x.gid);
    let bits: Vec<usize> = (0..9)
        .map(|i| t.iter().filter(|x| x.mode & (0o400 >> i) != 0).count())
        .collect();
    let name = (t.len() == 1 && read.links == 0 && read.missing.is_empty()).then(|| {
        gust_core::location::escape_for_display(t[0].path.file_name().unwrap_or_default())
    });
    serde_json::json!({
        "ok": true,
        "token": token,
        "total": t.len(),
        "files": t.iter().filter(|x| !x.is_dir).count(),
        "dirs": t.iter().filter(|x| x.is_dir).count(),
        "links": read.links,
        "missing": read.missing,
        "name": name,
        "place": place,
        "owner": {
            "same": owner_same,
            "name": if owner_same { lookup_name(passwd, t[0].uid) } else { None },
            "you": t.iter().all(|x| x.uid == euid),
        },
        "group": {
            "same": group_same,
            "name": if group_same { lookup_name(group, t[0].gid) } else { None },
            "member": group_same && groups.contains(&t[0].gid),
        },
        "owned": t.iter().filter(|x| x.changeable_by(euid)).count(),
        "special": t.iter().filter(|x| x.mode & 0o7000 != 0).count(),
        "bits": bits,
    })
}

/// Name shown to the user for a path. Never panics on non-UTF-8.
fn display_file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else if v >= 10.0 {
        format!("{v:.0} {}", UNITS[u])
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// What one folder shows on its tile, true while its own modification time
/// is `mtime`: that changes whenever an entry is added or removed.
#[derive(Clone)]
struct FolderFace {
    mtime: i64,
    children: gust_core::dirsize::Children,
    /// The cover's picture, once it is ready.
    url: String,
}

// A refused or unreadable walk is cached to avoid repeated probes. Keep
// it distinct from a measured empty folder and a useful partial count.
fn has_folder_total(size: &gust_core::dirsize::Sized) -> bool {
    size.complete || size.files != 0 || size.bytes != 0
}

fn folder_size_text(size: Option<gust_core::dirsize::Sized>) -> String {
    match size.filter(has_folder_total) {
        Some(d) if d.complete => human_size(d.bytes),
        Some(d) => format!("≥ {}", human_size(d.bytes)),
        None => String::new(),
    }
}

#[cfg(test)]
mod folder_size_tests {
    use super::folder_size_text;
    use gust_core::dirsize::Sized;

    #[test]
    fn unknown_empty_and_partial_totals_are_distinct() {
        let empty = Sized {
            complete: true,
            ..Sized::default()
        };
        let partial = Sized {
            files: 1,
            bytes: 4096,
            complete: false,
        };
        assert_eq!(folder_size_text(None), "");
        assert_eq!(folder_size_text(Some(Sized::default())), "");
        assert_eq!(folder_size_text(Some(empty)), "0 B");
        assert_eq!(folder_size_text(Some(partial)), "≥ 4.0 KB");
    }
}

fn user_templates(cancel: &CancelToken) -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    else {
        return Vec::new();
    };
    let dir = std::env::var_os("XDG_TEMPLATES_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| home.join(".config"));
            let contents = std::fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
            gust_core::icons::parse_user_dirs(&contents, &home).remove("TEMPLATES")
        })
        .unwrap_or_else(|| home.join("Templates"));
    // xdg-user-dirs represents a disabled directory as HOME itself.
    if dir.components().eq(home.components())
        || cancel.is_cancelled()
        || !gust_core::stall::probe_if_risky(&dir, std::time::Duration::from_secs(2))
            .is_responsive()
    {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for entry in entries {
        if cancel.checkpoint() {
            return Vec::new();
        }
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if path
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_file() && meta.len() <= gust_ops::create::TEMPLATE_MAX_BYTES)
        {
            paths.push(path);
        }
    }
    paths.sort_by(|a, b| {
        gust_core::entry::natural_cmp(
            a.file_name().unwrap_or_default(),
            b.file_name().unwrap_or_default(),
        )
    });
    paths
}

/// Open through the desktop. An opener can start and still fail to open the
/// file; that answer arrives on a worker and reaches the window as
/// `place_done("open", …)`, so nothing here waits for it.
fn open_reporting(
    thread: Option<cxx_qt::CxxQtThread<qobject::DirModel>>,
    path: &Path,
    mode: Option<u32>,
) -> Result<String, gust_core::open::OpenRefusal> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    gust_core::open::open_with_desktop_reporting(path, mode, move |refusal| {
        let Some(thread) = thread else {
            return;
        };
        let reason = open_refusal_reason(refusal);
        let message = format!(
            "Could not open \"{name}\": {reason}. Right-click → Open with… to choose an app."
        );
        let _ = thread.queue(move |model| {
            model.place_done(
                QString::from("open"),
                QString::from(&name),
                QString::from(&message),
            );
        });
    })
}

/// Show media in the viewer, from a worker: finding it and handing over the
/// playlist must not stall the window. Without the viewer, each of `asked`
/// goes to its desktop application instead.
fn open_media(
    thread: cxx_qt::CxxQtThread<qobject::DirModel>,
    playlist: gust_core::open::media::Playlist,
    asked: Vec<(PathBuf, Option<u32>)>,
) -> Result<(), String> {
    std::thread::Builder::new()
        .name("gust-media".into())
        .spawn(move || {
            let result = if let Some(player) = gust_core::open::which("mpv") {
                playlist
                    .launch(&player)
                    .and_then(|mut child| {
                        let status = child.wait()?;
                        if status.success() {
                            Ok(())
                        } else {
                            Err(std::io::Error::other(format!(
                                "the media viewer exited with {status}"
                            )))
                        }
                    })
                    .map_err(|error| error.to_string())
            } else {
                asked.iter().try_for_each(|(path, mode)| {
                    open_reporting(Some(thread.clone()), path, *mode)
                        .map(|_| ())
                        .map_err(|error| error.to_string())
                })
            };
            if let Err(error) = result {
                let _ = thread.queue(move |mut model| {
                    model
                        .as_mut()
                        .set_status(QString::from(&format!("Could not open media: {error}")));
                });
            }
        })
        .map(|_| ())
        .map_err(|error| format!("could not open media: {error}"))
}

/// Open one file named outside a listing: media in the viewer, anything else
/// in its desktop application.
fn open_file(
    thread: Option<cxx_qt::CxxQtThread<qobject::DirModel>>,
    path: &Path,
    mode: Option<u32>,
) -> Result<(), String> {
    let path_buf = path.to_path_buf();
    let playlist = gust_core::open::media::Playlist::from_paths(std::slice::from_ref(&path_buf));
    match (thread, playlist) {
        (Some(thread), Some(playlist)) => open_media(thread, playlist, vec![(path_buf, mode)]),
        (thread, _) => open_reporting(thread, path, mode)
            .map(|_| ())
            .map_err(|error| error.to_string()),
    }
}

fn open_refusal_reason(refusal: gust_core::open::OpenRefusal) -> String {
    match refusal {
        gust_core::open::OpenRefusal::Failed(reason) => reason,
        other => other.to_string(),
    }
}

/// Entries Browse shows of the folder under the cursor. A glance: the rest is
/// one click away.
const PREVIEW_ENTRIES: usize = 60;

impl qobject::DirModel {
    /// The Qt thread handle, or None before the object is fully constructed.
    fn qt_thread_handle(&self) -> Option<cxx_qt::CxxQtThread<qobject::DirModel>> {
        Some(<qobject::DirModel as cxx_qt::Threading>::qt_thread(self))
    }

    /// Run a place operation (mount, connect, eject, disconnect) on a worker.
    ///
    /// These call sshfs, gio, udisksctl, rclone and fusermount3, each of
    /// which can take many seconds against a slow or dead server. Blocking
    /// the GUI thread for that long froze the whole window (the m41 audit);
    /// here the call returns at once and `place_done` reports the outcome.
    /// A result that navigates is dropped if the user has already gone
    /// somewhere else in the meantime.
    fn place_op<F>(mut self: Pin<&mut Self>, op: &'static str, name: String, busy: String, work: F)
    where
        F: FnOnce() -> PlaceOutcome + Send + 'static,
    {
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        if self.as_ref().place_busy {
            self.as_mut().place_done(
                QString::from(op),
                QString::from(&name),
                QString::from("Another connection is still in progress."),
            );
            return;
        }
        self.as_mut().set_place_busy(true);
        self.as_mut().set_status(QString::from(&busy));
        let gen = self.as_ref().generation;
        let navigation_epoch = self.as_ref().navigation_epoch;
        let spawned = std::thread::Builder::new()
            .name(format!("gust-{op}"))
            .spawn(move || {
                let outcome = match run_place_work(work) {
                    Ok(outcome) => outcome,
                    Err(_) => {
                        let message =
                            "The connection stopped unexpectedly; its outcome is unknown. Check again before retrying."
                                .to_string();
                        if op == "phone-open" {
                            Self::set_phone_state(
                                &name,
                                gust_remote::phones::PhoneState::Failed(message.clone()),
                            );
                        }
                        PlaceOutcome::Failed(message)
                    }
                };
                let _ = thread.queue(move |mut model| {
                    model.as_mut().set_place_busy(false);
                    let (opq, nameq) = (QString::from(op), QString::from(&name));
                    if matches!(op, "remote-connect" | "tailnet-connect") {
                        model.as_mut().rust_mut().ssh_check_url = None;
                    }
                    match outcome {
                        PlaceOutcome::Open { path, status } => {
                            if model.as_ref().generation == gen {
                                model
                                    .as_mut()
                                    .navigate(&QString::from(path.to_string_lossy().as_ref()));
                            }
                            if !status.is_empty() {
                                model.as_mut().set_status(QString::from(&status));
                            }
                            model.as_mut().place_done(opq, nameq, QString::default());
                        }
                        PlaceOutcome::ConfirmShare(path) => {
                            model.as_mut().set_status(QString::default());
                            if model.as_ref().navigation_epoch == navigation_epoch {
                                model.as_mut().rust_mut().pending_share_open = Some(path);
                                model.as_mut().share_open_requested(nameq);
                            } else {
                                model.as_mut().place_done(opq, nameq, QString::default());
                            }
                        }
                        PlaceOutcome::Done(status) => {
                            model.as_mut().set_status(QString::from(&status));
                            model.as_mut().place_done(opq, nameq, QString::default());
                        }
                        PlaceOutcome::OpenNotice {
                            path,
                            status,
                            notice,
                        } => {
                            if model.as_ref().generation == gen {
                                model
                                    .as_mut()
                                    .navigate(&QString::from(path.to_string_lossy().as_ref()));
                            }
                            model.as_mut().set_status(QString::from(&status));
                            model
                                .as_mut()
                                .place_done(opq, nameq.clone(), QString::default());
                            model.as_mut().place_done(
                                QString::from("recovered"),
                                nameq,
                                QString::from(&notice),
                            );
                        }
                        PlaceOutcome::Failed(msg) => {
                            model.as_mut().set_status(QString::from(""));
                            model.as_mut().place_done(opq, nameq, QString::from(&msg));
                        }
                        PlaceOutcome::Then(next) => next(model),
                    }
                });
            });
        if spawned.is_err() {
            self.as_mut().set_place_busy(false);
            self.as_mut().place_done(
                QString::from(op),
                QString::from(""),
                QString::from("Could not start a worker thread."),
            );
        }
    }

    /// Leave `mount` for the home folder if this pane is inside it, so an
    /// unmount never pulls a filesystem out from under the open listing.
    fn leave_if_inside(mut self: Pin<&mut Self>, mount: &std::path::Path) {
        let here = std::path::PathBuf::from(self.as_ref().location.to_string());
        if here.starts_with(mount) {
            if let Some(home) = std::env::var_os("HOME") {
                let q = QString::from(std::path::PathBuf::from(home).to_string_lossy().as_ref());
                self.as_mut().navigate(&q);
            }
        }
    }

    /// Start loading the current location on a WORKER thread.
    ///
    /// The UI thread never touches the filesystem (DESIGN.md §9). Names
    /// arrive first so the window paints immediately, then metadata fills
    /// the columns. Every result is tagged with a generation, so a late
    /// answer for a directory the user already left is dropped.
    fn load_current(self: Pin<&mut Self>) {
        self.load_current_cached(true, 0);
    }

    fn load_current_cached(mut self: Pin<&mut Self>, reuse: bool, keep: i32) {
        // Automatic refreshes defer while search owns this folder. Explicit
        // navigation and Refresh retire both its worker and its return target.
        if self.as_ref().finding {
            self.as_mut().stop_search();
        }
        if self.as_ref().key != self.as_ref().requested_key {
            let work = self.as_mut().rust_mut().new_file_work.take();
            if let Some((ticket, cancel)) = work {
                cancel.cancel();
                self.as_mut().new_file_cancelled(ticket);
            }
            if self.as_ref().pending.is_some() {
                self.as_mut().conflict_cancel();
                self.as_mut().conflict_display_changed();
            }
        }
        // Requested navigation precedes displayed-location publication. Retire
        // its Save check now, before a late answer can hold up the new rows.
        let checked = self
            .as_ref()
            .chooser_token
            .load(std::sync::atomic::Ordering::SeqCst);
        if checked != 0 {
            self.as_ref().chooser_forget();
            let status = serde_json::json!({
                "state": "error", "message": "The folder changed. Check the name and save again."
            });
            self.as_mut()
                .chooser_checked(checked, QString::from(&status.to_string()));
        }
        self.as_mut().preferences_subscribe();
        self.as_mut().projection_subscribe();
        let key = self.as_ref().requested_key.clone();
        let preferences = crate::preferences::process().snapshot();
        let mut spec = self
            .as_mut()
            .rust_mut()
            .local_sort
            .for_reload(&key, &preferences.sorts);
        spec.dirs_first = preferences.settings.folders_first;
        self.as_mut().rust_mut().folders_first = spec.dirs_first;
        let field = gust_core::sorts::sort_text(spec.field, true)
            .trim_end_matches("-asc")
            .to_string();
        self.as_mut().set_sort_field(QString::from(&field));
        self.as_mut().set_sort_ascending(spec.ascending);
        let generation = self.as_ref().generation.wrapping_add(1);
        {
            let mut r = self.as_mut().rust_mut();
            r.generation = generation;
            r.load_cancel.cancel();
            r.load_cancel = CancelToken::new();
            r.meta_cancel.cancel();
            r.meta_again = None;
            r.thumb_cancel.cancel();
            r.thumb_work.invalidate();
            r.jump_cancel.cancel();
        }
        if self.as_ref().watch_key.as_deref() != key.as_path() {
            self.as_mut().stop_watch();
        }
        self.as_mut().set_settled(false);
        self.as_mut().set_status(QString::from("reading…"));
        self.as_mut().queue_projection(keep);
        let r = self.as_ref();
        r.runtime.load(crate::projection::Load {
            key,
            generation,
            sort: spec,
            reuse,
            live: false,
            thumbnail_names: Vec::new(),
            thumbnail_size: gust_thumbs::ThumbSize::Normal,
        });
    }

    /// Produce thumbnails for the current folder on a WORKER thread.
    ///
    /// Runs after the listing has settled, so it never competes with the
    /// work that makes the window usable. Each thumbnail is rendered by a
    /// sandboxed helper (gust-thumbs) and published one at a time, so tiles
    /// fill in progressively instead of arriving in one late batch.
    ///
    /// Leaving the folder cancels the pass: a directory of 500 photos must
    /// not keep a helper running after the user has moved on.
    fn start_thumbnails(mut self: Pin<&mut Self>) {
        // The administrator window never feeds file contents to helpers.
        if admin_session() {
            return;
        }
        if !self.as_ref().thumbs_wanted || !self.as_ref().settled {
            return;
        }
        let key = self.as_ref().key.clone();
        let gen = self.as_ref().frame.all.generation;
        let listing = self.as_ref().frame.all.listing;
        let Some(dir) = key.as_path().map(|p| p.to_path_buf()) else {
            return;
        };

        let (first, count) = self.as_ref().view_rows;
        let window = gust_core::dirsize::rows_in_view(first, count, self.as_ref().visible.len());
        let pass = (listing, window.start, window.end);
        match self.as_mut().rust_mut().thumb_work.request(pass) {
            crate::thumbnails::Admission::Unchanged => return,
            crate::thumbnails::Admission::Pending => {
                self.as_mut().rust_mut().thumb_cancel.cancel();
                return;
            }
            crate::thumbnails::Admission::Start => {}
        }

        // Only the viewport and its prefetch margin, with on-screen rows
        // first. A late photo must not wait for the first 400 files.
        let (want, unknown) = {
            let r = self.as_ref();
            let first = (first.max(0) as usize).clamp(window.start, window.end);
            let mut want = Vec::new();
            let mut unknown = Vec::new();
            for entry in r.visible[first..window.end]
                .iter()
                .chain(r.visible[window.start..first].iter())
                .filter_map(|i| r.all.get(*i))
            {
                if let Some(mime) = crate::thumbnails::mime(entry) {
                    want.push((entry.name.clone(), mime));
                } else if entry.kind == gust_core::EntryKind::File
                    && Self::unknown_preview_name(&entry.name)
                {
                    unknown.push(entry.name.clone());
                }
            }
            (want, unknown)
        };
        self.as_mut().rust_mut().thumb_cancel.cancel();
        if want.is_empty() && unknown.is_empty() {
            self.as_mut().rust_mut().thumb_work.finish();
            self.as_mut().thumbnail_pass_finished();
            return;
        }

        let cancel = CancelToken::new();
        self.as_mut().rust_mut().thumb_cancel = cancel.clone();
        let size = self.as_ref().frame.shape.thumbnail_size();

        let Some(thread) = self.as_ref().qt_thread_handle() else {
            self.as_mut().rust_mut().thumb_work.finish();
            self.as_mut().rust_mut().thumb_work.invalidate();
            return;
        };

        let spawned = std::thread::Builder::new()
            .name("gust-thumbs".into())
            .spawn(move || {
                if !gust_thumbs::sandbox::sandbox_available() {
                    let _ = thread.queue(move |mut model| {
                        if model.as_ref().generation == gen {
                            model.as_mut().set_notice(QString::from(
                                "Previews need bubblewrap — install bwrap to enable them",
                            ));
                        }
                    });
                }
                let publish = |batch| {
                    let publish_cancel = cancel.clone();
                    let _ = thread.queue(move |model| {
                        Self::publish_thumbnails(model, gen, listing, &publish_cancel, batch);
                    });
                };
                crate::thumbnails::run(&dir, want, size, &cancel, &publish);
                let mut detected = Vec::new();
                for name in unknown {
                    if cancel.is_cancelled() {
                        break;
                    }
                    match Self::preview_mime(&dir.join(&name), &name, &cancel) {
                        Some(mime) if gust_thumbs::render::can_thumbnail(mime) => {
                            detected.push((name, mime))
                        }
                        _ => publish(vec![(name, String::new())]),
                    }
                }
                if !detected.is_empty() {
                    crate::thumbnails::run(&dir, detected, size, &cancel, &publish);
                }
                let _ = thread.queue(move |mut model| {
                    if model.as_mut().rust_mut().thumb_work.finish() {
                        model.as_mut().start_thumbnails();
                    } else {
                        model.as_mut().thumbnail_pass_finished();
                    }
                });
            });
        if spawned.is_err() {
            self.as_mut().rust_mut().thumb_work.finish();
            self.as_mut().rust_mut().thumb_work.invalidate();
        }
    }

    /// A JSON string literal. An alias is arbitrary text from a user's
    /// config file: quoting it by hand would break on the first backslash.
    fn json_str(v: &str) -> String {
        let mut out = String::with_capacity(v.len() + 2);
        out.push('"');
        for c in v.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }

    /// Remote places the user's SSH config mentions.
    ///
    /// Reading a config file is not connecting. `ssh -G` is never used
    /// because it EXECUTES `Match exec` blocks; this is a literal parse
    /// (docs/DESIGN.md §6.4).
    fn remote_suggestions(&self) -> QString {
        let Some(cfg) = gust_remote::ssh_config::user_config_path() else {
            return QString::from("[]");
        };
        let hosts = gust_remote::ssh_config::parse_ssh_config(&cfg);
        let mut out = String::from("[");
        for (i, h) in hosts.iter().take(50).enumerate() {
            if i > 0 {
                out.push(',');
            }
            let mp = gust_remote::mount::mount_point_for(&h.alias);
            let mounted = mp
                .as_ref()
                .map(|p| gust_remote::mount::is_mounted(p))
                .unwrap_or(false);
            // Mounted is not the same as working: a server that went away
            // leaves the mount in the table, answering every read with an
            // I/O error. Only a mounted place is asked, by a killable child
            // with a short limit, so this never hangs the window.
            let lost = mounted
                && mp.as_ref().is_some_and(|p| {
                    !gust_core::stall::probe(p, std::time::Duration::from_millis(500))
                        .is_responsive()
                });
            // Escaped: an alias is arbitrary text from a user's config.
            out.push_str(&format!(
                r#"{{"alias":{},"host":{},"proxy":{},"connected":{},"lost":{}}}"#,
                Self::json_str(&h.alias),
                Self::json_str(h.hostname.as_deref().unwrap_or(&h.alias)),
                h.has_proxy,
                mounted,
                lost
            ));
        }
        out.push(']');
        QString::from(out)
    }

    // --- cloud remotes (DESIGN §6.8) -------------------------------------

    /// The outcome of a connection that worked, naming any files that had
    /// to be set aside from the mount point first.
    fn opened(
        path: std::path::PathBuf,
        status: String,
        place: &str,
        recovered: Option<std::path::PathBuf>,
    ) -> PlaceOutcome {
        match recovered {
            None => PlaceOutcome::Open { path, status },
            Some(dir) => PlaceOutcome::OpenNotice {
                path,
                status,
                notice: format!(
                    "Files were left in {place}'s folder from an earlier connection. \
                     Nothing was deleted: they are in {}",
                    dir.display()
                ),
            },
        }
    }

    /// Where a cloud remote is mounted. Under the runtime dir, never in the
    /// user's home, and separate from SSH places so the two cannot collide.
    fn cloud_mount_point(name: &str) -> Option<std::path::PathBuf> {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("TMPDIR").map(std::path::PathBuf::from))
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
        let safe: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe = safe.trim_matches('.').to_string();
        if safe.is_empty() {
            return None;
        }
        Some(base.join("gust").join("cloud").join(safe))
    }

    /// The RC address of the mount Gust started for this remote. Loopback
    /// only: the RC is a privileged control surface (plan §9).
    fn cloud_rc_addr(name: &str) -> String {
        // A Unix socket in the user's runtime dir: only this user can open
        // it, so the RC needs no password and no port is exposed to other
        // users or to web pages that can reach loopback.
        match Self::cloud_rc_socket(name) {
            Some(p) => gust_remote::cloud::rc_bind_arg(&p),
            None => String::from("unix:///nonexistent"),
        }
    }

    fn cloud_rc_socket(name: &str) -> Option<std::path::PathBuf> {
        let mp = Self::cloud_mount_point(name)?;
        let leaf = mp.file_name()?.to_string_lossy().into_owned();
        let runtime = mp.parent()?.parent()?.parent()?.to_path_buf();
        Some(gust_remote::cloud::rc_socket_path(&runtime, &leaf))
    }

    /// Per-object upload state for every cloud mount in THIS process.
    ///
    /// Process-wide, not per-model: one mount is shared by every tab and
    /// pane, so a file written in one tab must still block a disconnect
    /// triggered from another. rclone's VFS queue describes rclone's own
    /// work; this records what Gust promised the user about each object, and
    /// only a confirmed revision clears it (DESIGN §6.8, remote rule 1).
    fn cloud_tracker() -> &'static std::sync::Mutex<gust_remote::upload::UploadTracker> {
        use std::sync::{Mutex, OnceLock};
        static T: OnceLock<Mutex<gust_remote::upload::UploadTracker>> = OnceLock::new();
        T.get_or_init(|| Mutex::new(gust_remote::upload::UploadTracker::new()))
    }

    /// Record every file a finished job wrote INSIDE a cloud mount as dirty.
    ///
    /// Landing in the VFS cache is not an upload. Until the backend confirms
    /// the revision these files are work that exists only on this computer,
    /// and a disconnect that discards them is data loss.
    fn track_cloud_writes(record: &gust_ops::journal::Job) {
        let mounts: Vec<std::path::PathBuf> = match gust_remote::cloud::list_remotes(None) {
            Ok(rs) => rs
                .into_iter()
                .filter_map(|r| Self::cloud_mount_point(&r.name))
                .collect(),
            Err(_) => return,
        };
        if mounts.is_empty() {
            return;
        }
        let Ok(mut t) = Self::cloud_tracker().lock() else {
            return;
        };
        for e in &record.entries {
            if !e.done {
                continue;
            }
            let Some(dest) = &e.destination else { continue };
            if mounts.iter().any(|mp| dest.starts_with(mp)) {
                t.set(dest, gust_remote::upload::UploadState::Cached, None);
            }
        }
    }

    // --- detaching a tab (DESIGN §6.20) ----------------------------------

    /// The durable journal every real operation records into.
    ///
    /// Without this the record is an in-memory `Arc<Mutex<Job>>` that dies
    /// with the process, so a crash mid-copy leaves staging debris that can
    /// never be attributed to an operation and nothing for a restart to
    /// recover (DESIGN.md §5, §7). Tests pass `None` to stay off disk.
    fn production_journal() -> Option<gust_ops::journal::Journal> {
        // A QA run points HOME/XDG_STATE_HOME at a fixture, so this follows
        // the same isolation as every other piece of state.
        Some(gust_ops::journal::Journal::new(
            gust_ops::journal::Journal::default_path(),
        ))
    }

    fn startup_notice(&self) -> QString {
        QString::from(self.startup_notice.as_deref().unwrap_or_default())
    }

    /// Operations a crash interrupted, as JSON for the start-up notice.
    fn interrupted_jobs(&self) -> QString {
        let Some(j) = Self::production_journal() else {
            return QString::from("[]");
        };
        let items: Vec<String> = j
            .interrupted()
            .into_iter()
            .map(|i| {
                let dest = i
                    .dest_dir
                    .as_ref()
                    .filter(|d| d.is_dir())
                    .map(|d| d.to_string_lossy().into_owned())
                    .unwrap_or_default();
                format!(
                    "{{\"id\":{},\"text\":{},\"dest\":{}}}",
                    Self::json_str(&i.id),
                    Self::json_str(&i.sentence()),
                    Self::json_str(&dest)
                )
            })
            .collect();
        QString::from(&format!("[{}]", items.join(",")))
    }

    fn request_peek_visual(self: Pin<&mut Self>, row: i32) {
        self.peek_visual_for(row, 1);
    }

    fn request_peek_page(self: Pin<&mut Self>, row: i32, page: i32) {
        self.peek_visual_for(row, u32::try_from(page).unwrap_or(1).max(1));
    }

    /// Build Quick Look's visual for a row on a worker (DESIGN §6.9.1):
    /// an image or PDF page rendered in the sandbox, an archive listing,
    /// rendered Markdown, or `{"audio":true}` for something to play.
    fn peek_visual_for(mut self: Pin<&mut Self>, row: i32, page: u32) {
        if admin_session() {
            return;
        }
        let gen = self.as_ref().peek_gen.wrapping_add(1);
        let cancel = CancelToken::new();
        {
            let mut model = self.as_mut().rust_mut();
            model.peek_gen = gen;
            model.peek_visual_cancel.cancel();
            model.peek_visual_cancel = cancel.clone();
        }
        // A page turn keeps the old page up until the new one is ready.
        if page == 1 {
            self.as_mut().set_peek_visual(QString::default());
        }
        let Some(path) = self.as_ref().path_of_row(row) else {
            return;
        };
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let name = path.file_name().map(|n| n.to_owned()).unwrap_or_default();
        std::thread::Builder::new()
            .name("gust-peek".into())
            .spawn(move || {
                // Nothing is fetched from a place that can stall.
                if gust_core::stall::needs_probe(&path) {
                    return;
                }
                let Some(json) = Self::visual_json(&path, &name, page, &cancel) else {
                    return;
                };
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().peek_gen == gen && !cancel.is_cancelled() {
                        model.as_mut().set_peek_visual(QString::from(&json));
                    }
                });
            })
            .ok();
    }

    /// Will `visual_json` have something for this name? Name-only, so Quick
    /// Look can size itself before the worker answers.
    fn expects_visual(name: &std::ffi::OsStr) -> bool {
        use gust_core::mime::{category_for_name, Category};
        let lower = name.to_string_lossy().to_lowercase();
        matches!(category_for_name(name), Category::Pdf | Category::Audio)
            || lower.ends_with(".md")
            || lower.ends_with(".markdown")
            || gust_core::mime::thumbnail_mime(name).is_some()
            || gust_ops::archive::io::looks_like_archive(&lower)
    }

    fn unknown_preview_name(name: &std::ffi::OsStr) -> bool {
        gust_core::mime::category_for_name(name) == gust_core::mime::Category::Other
            && !Self::expects_visual(name)
    }

    fn preview_mime(
        path: &Path,
        name: &std::ffi::OsStr,
        cancel: &CancelToken,
    ) -> Option<&'static str> {
        gust_core::mime::thumbnail_mime(name).or_else(|| {
            Self::unknown_preview_name(name)
                .then(|| gust_core::mime::sniff_preview(path, cancel))
                .flatten()
        })
    }

    /// The visual for one file, as JSON. Runs on a worker.
    fn visual_json(
        path: &Path,
        name: &std::ffi::OsStr,
        page: u32,
        cancel: &CancelToken,
    ) -> Option<String> {
        use gust_core::mime::{category_for_name, Category};
        let lower = name.to_string_lossy().to_lowercase();
        let cat = category_for_name(name);
        let mime = Self::preview_mime(path, name, cancel);
        if cat == Category::Pdf || mime == Some("application/pdf") {
            let pages = gust_thumbs::render::pdf_pages(path).unwrap_or(1);
            let page = page.min(pages);
            return Some(match gust_thumbs::render::pdf_page(path, page, 1024) {
                Ok(img) => format!(
                    "{{\"image\":{},\"page\":{page},\"pages\":{pages}}}",
                    Self::json_str(&img.to_string_lossy())
                ),
                Err(e) => format!("{{\"why\":{}}}", Self::json_str(&e.to_string())),
            });
        }
        if cat == Category::Audio {
            return Some(match gust_thumbs::audio::available() {
                Ok(()) => "{\"audio\":true}".into(),
                Err(why) => format!("{{\"audio\":false,\"why\":{}}}", Self::json_str(why)),
            });
        }
        if lower.ends_with(".md") || lower.ends_with(".markdown") {
            use std::io::Read;
            let f = std::fs::File::open(path).ok()?;
            let mut buf = Vec::new();
            f.take(256 * 1024).read_to_end(&mut buf).ok()?;
            if buf.contains(&0) {
                return None; // not text after all: the plain peek says so
            }
            let (html, truncated) = gust_core::markdown::to_styled(&String::from_utf8_lossy(&buf));
            return Some(format!(
                "{{\"markdown\":{},\"truncated\":{}}}",
                Self::json_str(&html),
                truncated || buf.len() >= 256 * 1024
            ));
        }
        if mime == Some("text/plain") {
            let (lines, truncated) = gust_core::peek::peek_text_with_cancel(path, cancel)?;
            return Some(serde_json::json!({"lines": lines, "truncated": truncated}).to_string());
        }
        if let Some(mime) = mime {
            let video = mime.starts_with("video/");
            return Some(
                match gust_thumbs::render::thumbnail(
                    path,
                    mime,
                    // Big enough for the panel on a 1440p screen; small
                    // images keep their own size (never enlarged).
                    gust_thumbs::cache::ThumbSize::XxLarge,
                ) {
                    Ok(img) => format!(
                        "{{\"image\":{},\"video\":{video}}}",
                        Self::json_str(&img.to_string_lossy())
                    ),
                    Err(e) => format!(
                        "{{\"why\":{},\"video\":{video}}}",
                        Self::json_str(&e.to_string())
                    ),
                },
            );
        }
        if gust_ops::archive::io::looks_like_archive(&name.to_string_lossy()) {
            return Some(match gust_ops::archive::io::list(path) {
                Ok(entries) => {
                    let total = entries.len();
                    let shown: Vec<String> = entries
                        .iter()
                        .take(200)
                        .map(|e| Self::json_str(&gust_core::peek::sanitise_line(e.name.as_bytes())))
                        .collect();
                    format!("{{\"archive\":[{}],\"total\":{}}}", shown.join(","), total)
                }
                Err(e) => format!("{{\"why\":{}}}", Self::json_str(&e.message())),
            });
        }
        None
    }

    fn audio_play(mut self: Pin<&mut Self>, row: i32) {
        self.as_mut().rust_mut().peek_player = None;
        if admin_session() {
            return;
        }
        let Some(path) = self.as_ref().path_of_row(row) else {
            return;
        };
        if gust_core::stall::needs_probe(&path) {
            return;
        }
        self.as_mut().rust_mut().peek_player = Some(gust_thumbs::audio::Player::start(&path));
    }

    fn audio_toggle(self: Pin<&mut Self>) {
        if let Some(p) = self.as_ref().peek_player.as_ref() {
            p.toggle();
        }
    }

    fn audio_seek(self: Pin<&mut Self>, secs: f64) {
        if let Some(p) = self.as_ref().peek_player.as_ref() {
            if secs.is_finite() {
                p.seek(secs);
            }
        }
    }

    fn audio_stop(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().peek_player = None;
    }

    fn audio_status(&self) -> QString {
        let Some(p) = self.peek_player.as_ref() else {
            return QString::default();
        };
        let st = p.status();
        QString::from(&format!(
            r#"{{"state":"{}","pos":{:.2},"duration":{},"title":{},"artist":{},"album":{},"why":{}}}"#,
            st.state.as_str(),
            st.pos,
            st.duration
                .map(|d| format!("{d:.2}"))
                .unwrap_or_else(|| "null".into()),
            Self::json_str(&st.title),
            Self::json_str(&st.artist),
            Self::json_str(&st.album),
            Self::json_str(&st.why),
        ))
    }

    fn request_delete_total(mut self: Pin<&mut Self>) {
        let gen = self.as_ref().delete_gen.wrapping_add(1);
        self.as_mut().rust_mut().delete_gen = gen;
        self.as_mut().set_delete_total(QString::default());
        let targets = self.as_ref().target_paths();
        if targets.is_empty() {
            return;
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        std::thread::Builder::new()
            .name("gust-delete-total".into())
            .spawn(move || {
                // Never walk a network place just to phrase a dialog.
                if targets.iter().any(|p| gust_core::stall::needs_probe(p)) {
                    return;
                }
                let cancel = CancelToken::new();
                let (mut folders, mut files, mut bytes, mut complete) = (0u64, 0u64, 0u64, true);
                for p in &targets {
                    let Ok(md) = std::fs::symlink_metadata(p) else {
                        continue;
                    };
                    if md.is_dir() {
                        folders += 1;
                        let s = gust_core::dirsize::dir_size(
                            p,
                            &cancel,
                            gust_core::dirsize::SizeLimits {
                                max_entries: 500_000,
                            },
                        );
                        files += s.files;
                        bytes += s.bytes;
                        complete &= s.complete;
                    } else {
                        files += 1;
                        bytes += md.len();
                    }
                }
                let text = delete_total_sentence(folders, files, bytes, complete);
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().delete_gen == gen {
                        model.as_mut().set_delete_total(QString::from(&text));
                    }
                });
            })
            .ok();
    }

    fn recent_list(&self) -> QString {
        let offset = gust_core::properties::local_offset_seconds();
        let items: Vec<String> = gust_core::recent::load(300)
            .into_iter()
            .map(|r| {
                // Stored in UTC; shown in local time like every other date.
                let when = parse_iso_utc(&r.when)
                    .map(|t| gust_core::properties::full_time(t, offset))
                    .unwrap_or_else(|| r.when.replace('T', " "));
                // Never stat a network mount here; assume present.
                let exists = gust_core::stall::needs_probe(&r.path) || r.path.exists();
                format!(
                    "{{\"name\":{},\"folder\":{},\"path\":{},\"when\":{},\"exists\":{}}}",
                    Self::json_str(
                        &r.path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ),
                    Self::json_str(
                        &r.path
                            .parent()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    ),
                    Self::json_str(&r.path.to_string_lossy()),
                    Self::json_str(&when),
                    exists
                )
            })
            .collect();
        QString::from(&format!("[{}]", items.join(",")))
    }

    fn open_path(&self, path: &QString) -> QString {
        let p = PathBuf::from(path.to_string());
        let Ok(md) = std::fs::symlink_metadata(&p) else {
            return QString::from("That file is no longer there.");
        };
        use std::os::unix::fs::PermissionsExt;
        let mode = Some(md.permissions().mode());
        let name = p.file_name().map(|n| n.to_owned()).unwrap_or_default();
        if gust_core::mime::needs_trusted_launch(&name, mode) {
            return QString::from("Programs are not started from here.");
        }
        match open_file(self.qt_thread_handle(), &p, mode) {
            Ok(()) => QString::default(),
            Err(e) => QString::from(&e),
        }
    }

    fn reveal(mut self: Pin<&mut Self>, path: &QString) {
        let p = PathBuf::from(path.to_string());
        let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else {
            return;
        };
        // Already showing that folder: navigate is a no-op there, so put
        // the cursor on the file with a relist instead.
        if gust_core::location::same_place(&self.as_ref().key, dir) {
            self.as_mut().relist_focusing(name.to_owned());
            return;
        }
        self.navigate_path_focusing(dir.to_path_buf(), Some(name.to_owned()));
    }

    fn request_trash_list(mut self: Pin<&mut Self>) -> QString {
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("Could not open Trash just now.");
        };
        let generation = self.as_ref().trash_list_gen.wrapping_add(1);
        self.as_mut().rust_mut().trash_list_gen = generation;
        self.as_mut().rust_mut().trash_rows.clear();
        let started = std::thread::Builder::new()
            .name("gust-list-trash".into())
            .spawn(move || {
                let (rows, message) = crate::trash_work::list();
                let json: Vec<_> = rows
                    .iter()
                    .enumerate()
                    .map(|(index, row)| row.json(format!("{generation}:{index}")))
                    .collect();
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().trash_list_gen == generation {
                        model.as_mut().rust_mut().trash_rows = rows;
                        model.as_mut().trash_list_ready(
                            QString::from(&serde_json::Value::Array(json).to_string()),
                            QString::from(&message),
                        );
                    }
                });
            });
        if started.is_err() {
            return QString::from("Could not open Trash just now.");
        }
        QString::default()
    }

    fn unchecked_trash_items(count: usize) -> String {
        match count {
            0 => String::new(),
            1 => " 1 item could not be checked and was kept.".into(),
            _ => format!(" {count} items could not be checked and were kept."),
        }
    }

    fn empty_trash_success_message(outcome: gust_ops::trash::EmptyTrashOutcome) -> String {
        format!(
            "Emptied {}.{}",
            count_items(outcome.items_completed),
            Self::unchecked_trash_items(outcome.unchecked_items)
        )
    }

    fn request_empty_trash(mut self: Pin<&mut Self>) -> QString {
        use gust_ops::trash::{existing_locations, prepare_empty, TrashDir};
        if self.as_ref().trash_busy || self.as_ref().job.is_some() {
            return QString::from("Another file operation is still running.");
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("Could not prepare Empty Trash.");
        };
        let cancel = gust_core::lister::CancelToken::new();
        self.as_mut().rust_mut().empty_trash_cancel = cancel.clone();
        let started = std::thread::Builder::new().name("gust-prepare-empty-trash".into()).spawn(move || {
            let result = existing_locations(TrashDir::home().as_ref()).map_err(|e| e.to_string()).and_then(|locations| {
                let paths = locations.iter().map(|location| location.trash.root().to_path_buf()).collect::<Vec<_>>();
                let plan = prepare_empty(&locations, &cancel).map_err(|e| e.to_string())?;
                Ok((plan, paths))
            });
            let _ = thread.queue(move |mut model| {
                if cancel.is_cancelled() {
                    model.as_mut().end_trash_work();
                    model.as_mut().empty_trash_done(QString::default(), QString::default());
                    return;
                }
                match result {
                    Ok((plan, paths)) => {
                        let summary = plan.summary();
                        if summary.items == 0 {
                            model.as_mut().end_trash_work();
                            let message = format!("There are no items ready to empty.{}", Self::unchecked_trash_items(summary.unchecked_items));
                            model.as_mut().empty_trash_done(QString::from(&message), QString::default());
                            return;
                        }
                        model.as_mut().rust_mut().trash_paths = paths;
                        model.as_mut().rust_mut().empty_trash_plan = Some(plan);
                        let json = serde_json::json!({"items": summary.items, "uncheckedItems": summary.unchecked_items});
                        model.as_mut().empty_trash_ready(QString::from(&json.to_string()));
                    }
                    Err(error) => {
                        model.as_mut().end_trash_work();
                        model.as_mut().empty_trash_done(QString::default(), QString::from(&error));
                    }
                }
            });
        });
        if started.is_err() {
            return QString::from("Could not prepare Empty Trash.");
        }
        self.as_mut().begin_trash_work(Vec::new());
        QString::default()
    }

    fn cancel_empty_trash(mut self: Pin<&mut Self>) {
        self.as_ref().empty_trash_cancel.cancel();
        if self.as_mut().rust_mut().empty_trash_plan.take().is_some() {
            self.as_mut().end_trash_work();
            self.as_mut()
                .empty_trash_done(QString::default(), QString::default());
        }
    }

    fn confirm_empty_trash(mut self: Pin<&mut Self>) -> QString {
        use gust_ops::{
            history::History,
            journal::{Job, JobKind, JobState},
            trash::{EmptyTrashFailure, EmptyTrashPhase},
        };
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            self.as_mut().cancel_empty_trash();
            return QString::from("Could not start Empty Trash.");
        };
        let Some(plan) = self.as_mut().rust_mut().empty_trash_plan.take() else {
            return QString::from("The Empty Trash confirmation expired.");
        };
        let cancel = self.as_ref().empty_trash_cancel.clone();
        let paths = self.as_ref().trash_paths.clone();
        let started = std::thread::Builder::new()
            .name("gust-empty-trash".into())
            .spawn(move || {
                let result = (|| {
                    if cancel.is_cancelled() {
                        return Ok(String::from("Empty Trash cancelled."));
                    }
                    let journal =
                        Self::production_journal().ok_or("Trash history is unavailable.")?;
                    let mut history = History::open(journal.path().with_file_name("history.json"))
                        .map_err(|e| e.to_string())?;
                    let id = format!(
                        "empty-trash-{}-{}",
                        std::process::id(),
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_nanos()
                    );
                    let mut marker = Job::new(id, JobKind::DeletePermanent);
                    marker.planned = paths;
                    marker.state = JobState::Running;
                    journal.record(&marker).map_err(|e| e.to_string())?;

                    let mut sent = None;
                    let result =
                        plan.confirm_irreversible()
                            .execute(&mut history, &cancel, |progress| {
                                let now = std::time::Instant::now();
                                if progress.phase == EmptyTrashPhase::Finished
                                    || sent.is_none_or(|last| {
                                        now.duration_since(last)
                                            >= std::time::Duration::from_millis(100)
                                    })
                                {
                                    sent = Some(now);
                                    let _ = thread.queue(move |mut model| {
                                        let text = format!(
                                            "{} of {} items · {} of {} files and folders",
                                            progress.outcome.items_completed,
                                            progress.total_items,
                                            progress.outcome.removed.total(),
                                            progress.total_data_entries
                                        );
                                        model.as_mut().empty_trash_progress(QString::from(&text));
                                    });
                                }
                            });
                    marker.state = match &result {
                        Ok(_) => JobState::Confirmed,
                        Err(error) if error.reason == EmptyTrashFailure::Cancelled => {
                            JobState::Cancelled
                        }
                        Err(_) => JobState::Failed,
                    };
                    let record_error = journal.record(&marker).err();
                    match result {
                        Ok(outcome) if record_error.is_none() => {
                            Ok(Self::empty_trash_success_message(outcome))
                        }
                        Ok(outcome) => Err(format!(
                            "Emptied {}, but could not save the final history record.",
                            count_items(outcome.items_completed)
                        )),
                        Err(error) => Err(format!(
                            "{error}{}",
                            Self::unchecked_trash_items(error.outcome.unchecked_items)
                        )),
                    }
                })();
                let _ = thread.queue(move |mut model| {
                    model.as_mut().end_trash_work();
                    let (message, error) = match result {
                        Ok(message) => (message, String::new()),
                        Err(error) => (String::new(), error),
                    };
                    model
                        .as_mut()
                        .empty_trash_done(QString::from(&message), QString::from(&error));
                });
            });
        if started.is_err() {
            self.as_mut().end_trash_work();
            return QString::from("Could not start Empty Trash.");
        }
        QString::default()
    }

    fn trash_restore(mut self: Pin<&mut Self>, token: &QString) -> QString {
        if self.as_ref().trash_busy {
            return QString::from("A Trash operation is still running.");
        }
        let token = token.to_string();
        let listed = token.split_once(':').and_then(|(generation, index)| {
            if generation.parse::<u64>().ok()? != self.as_ref().trash_list_gen {
                return None;
            }
            self.as_ref()
                .trash_rows
                .get(index.parse::<usize>().ok()?)
                .cloned()
        });
        let (Some(listed), Some(thread)) = (listed, self.as_ref().qt_thread_handle()) else {
            return QString::from("The Trash item is unavailable; reopen Trash and try again.");
        };
        let paths = vec![
            listed.entry.original.clone(),
            listed.location.trash.root().to_path_buf(),
        ];
        let started = std::thread::Builder::new()
            .name("gust-restore-trash".into())
            .spawn(move || {
                let label = crate::trash_work::label(&listed.entry.original);
                let message = match listed
                    .location
                    .restore_listed(&listed.entry, &CancelToken::new())
                {
                    Ok(()) => String::new(),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        "Something with that name is there now; nothing was overwritten.".into()
                    }
                    Err(error) => error.to_string(),
                };
                let _ = thread.queue(move |mut model| {
                    model.as_mut().end_trash_work();
                    if message.is_empty() {
                        model.as_mut().reload();
                    }
                    model
                        .as_mut()
                        .trash_restore_done(QString::from(&label), QString::from(&message));
                });
            });
        if started.is_err() {
            return QString::from("Could not restore the Trash item just now.");
        }
        self.as_mut().begin_trash_work(paths);
        QString::default()
    }

    fn everywhere_open(mut self: Pin<&mut Self>) {
        self.as_mut().everywhere_close();
        let cancel = CancelToken::new();
        {
            let mut r = self.as_mut().rust_mut();
            r.everywhere_read = cancel.clone();
            r.everywhere_text.clear();
            r.everywhere_start = Default::default();
            r.everywhere_paths.clear();
        }
        self.as_mut().set_everywhere(QString::default());
        self.as_mut().set_everywhere_thumbs(QString::default());
        let hidden = self.as_ref().frame.hidden;
        let (Some(thread), Some(home)) = (
            self.as_ref().qt_thread_handle(),
            std::env::var_os("HOME").map(PathBuf::from),
        ) else {
            return;
        };
        let work = move || {
            let roots = gust_core::everywhere::places::current(&home);
            let favour = crate::everywhere::favour();
            let start = crate::everywhere::suggestions(&favour, &roots, &chooser_keep());
            let nowhere = roots.is_empty();
            let open = cancel.clone();
            let _ = thread.queue(move |mut model| {
                if open.is_cancelled() {
                    return;
                }
                model.as_mut().rust_mut().everywhere_start = start;
                if nowhere {
                    let why = QString::from(&model.as_ref().everywhere_start.json);
                    model.as_mut().set_everywhere(why);
                } else if model.as_ref().everywhere_text.is_empty() {
                    model.everywhere_run(true);
                }
            });
            // Search again as the names grow by half, not at every report: the
            // two compete for the same disk and processor.
            let mut next = 0;
            crate::everywhere::INDEX.refresh(&roots, hidden, &favour, &cancel, |names| {
                if names.reading && names.items() < next {
                    return;
                }
                next = names.items() * 3 / 2;
                let open = cancel.clone();
                let _ = thread.queue(move |model| {
                    if !open.is_cancelled() {
                        model.everywhere_run(false);
                    }
                });
            });
        };
        std::thread::Builder::new()
            .name("gust-names".into())
            .spawn(work)
            .ok();
    }

    fn everywhere_query(mut self: Pin<&mut Self>, text: &QString) {
        self.as_mut().rust_mut().everywhere_text = text.to_string().trim().to_owned();
        self.everywhere_run(true);
    }

    /// Search again: for a new text at once, for new names only when the
    /// search under way is done, so that one always finishes.
    fn everywhere_run(mut self: Pin<&mut Self>, new_text: bool) {
        if self.as_ref().everywhere_busy && !new_text {
            self.as_mut().rust_mut().everywhere_again = true;
            return;
        }
        let text = self.as_ref().everywhere_text.clone();
        let hidden = self.as_ref().frame.hidden;
        let cancel = CancelToken::new();
        let start = text
            .is_empty()
            .then(|| self.as_ref().everywhere_start.clone());
        if start.is_some() && !new_text {
            return; // names do not change what an empty box offers
        }
        {
            let mut r = self.as_mut().rust_mut();
            r.everywhere_search.cancel();
            r.everywhere_search = cancel.clone();
            r.everywhere_busy = true;
            r.everywhere_again = false;
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let work = move || {
            let shown = match start {
                Some(shown) => shown,
                None => {
                    let names = crate::everywhere::INDEX.snapshot();
                    let query = gust_core::everywhere::Query::new(&text).keeping(chooser_keep());
                    let rows = crate::everywhere::ROWS;
                    let Some(found) = names.search(&query, hidden, rows, &cancel) else {
                        return;
                    };
                    crate::everywhere::results(&text, &found, &names)
                }
            };
            let (json, paths) = (shown.json, shown.paths);
            let current = cancel.clone();
            let _ = thread.queue(move |mut model| {
                if current.is_cancelled() {
                    return;
                }
                let again = {
                    let mut r = model.as_mut().rust_mut();
                    r.everywhere_busy = false;
                    r.everywhere_paths = paths;
                    std::mem::take(&mut r.everywhere_again)
                };
                model.as_mut().set_everywhere(QString::from(&json));
                if again {
                    model.everywhere_run(false);
                }
            });
            // Pictures once typing pauses, from the sandboxed renderer. The
            // paths are absolute, so the folder they are joined to is moot.
            std::thread::sleep(std::time::Duration::from_millis(150));
            let mut urls = serde_json::Map::new();
            let size = gust_thumbs::ThumbSize::Normal;
            crate::thumbnails::run(Path::new("/"), shown.pictures, size, &cancel, |batch| {
                for (path, url) in batch.into_iter().filter(|(_, url)| !url.is_empty()) {
                    urls.insert(LocationKey::local(Path::new(&path)).to_token(), url.into());
                }
                let json = serde_json::Value::Object(urls.clone()).to_string();
                let current = cancel.clone();
                let _ = thread.queue(move |mut model| {
                    if !current.is_cancelled() {
                        model.as_mut().set_everywhere_thumbs(QString::from(&json));
                    }
                });
            });
        };
        std::thread::Builder::new()
            .name("gust-everywhere".into())
            .spawn(work)
            .ok();
    }

    fn everywhere_close(mut self: Pin<&mut Self>) {
        let mut r = self.as_mut().rust_mut();
        r.everywhere_read.cancel();
        r.everywhere_search.cancel();
        r.everywhere_busy = false;
        r.everywhere_again = false;
    }

    fn everywhere_forget(&self) {
        // Waits for a reading that is just stopping, so not on this thread.
        std::thread::Builder::new()
            .name("gust-forget".into())
            .spawn(crate::everywhere::forget)
            .ok();
    }

    fn everywhere_go(self: Pin<&mut Self>, token: &QString, show: bool) {
        let path = self
            .as_ref()
            .everywhere_paths
            .get(&token.to_string())
            .cloned();
        let (Some(path), Some(thread)) = (path, self.as_ref().qt_thread_handle()) else {
            self.everywhere_done(QString::from("That result changed; choose it again."));
            return;
        };
        let mode = std::env::var("GUST_CHOOSER").unwrap_or_default();
        let box_open = self.as_ref().everywhere_read.clone();
        let work = move || {
            use std::os::unix::fs::PermissionsExt;
            let name = path.file_name().unwrap_or(path.as_os_str()).to_owned();
            let label = gust_core::location::escape_for_display(&name);
            // The names may be a moment old: look before going anywhere.
            let error = match path.symlink_metadata() {
                Err(_) => format!("\"{label}\" is no longer there."),
                Ok(_) if !mode.is_empty() => {
                    let step = crate::everywhere::dialog_step(&mode, path.is_dir(), show);
                    let _ = thread.queue(move |model| {
                        // Closing the box, or the dialog, takes it back.
                        if !box_open.is_cancelled() {
                            model.dialog_go(path, step);
                        }
                    });
                    return;
                }
                Ok(_) if show || path.is_dir() => {
                    let _ = thread.queue(move |mut model| {
                        if !show {
                            model.as_mut().navigate_path(path);
                        } else if let Some(dir) = path.parent() {
                            model.as_mut().show_in_folder(dir.to_path_buf(), name);
                        }
                        model.everywhere_done(QString::default());
                    });
                    return;
                }
                Ok(_) if admin_session() => ADMIN_REFUSAL.to_string(),
                Ok(_) => {
                    // A link's own mode says nothing: ask about its target.
                    let mode = path.metadata().ok().map(|m| m.permissions().mode());
                    if gust_core::mime::needs_trusted_launch(&name, mode) {
                        "Programs are not started from search. Show it in its folder instead."
                            .to_string()
                    } else {
                        open_file(Some(thread.clone()), &path, mode)
                            .err()
                            .unwrap_or_default()
                    }
                }
            };
            let _ = thread.queue(move |model| model.everywhere_done(QString::from(&error)));
        };
        std::thread::Builder::new()
            .name("gust-everywhere-go".into())
            .spawn(work)
            .ok();
    }

    /// A row of the search box, in a dialog.
    fn dialog_go(mut self: Pin<&mut Self>, path: PathBuf, step: crate::everywhere::DialogStep) {
        use crate::everywhere::DialogStep;
        let mut error = QString::default();
        match (step, path.parent().map(Path::to_path_buf), path.file_name()) {
            (DialogStep::Answer, ..) => {
                error = self.as_ref().chooser_answer(&[path]);
                if error.is_empty() {
                    self.as_mut().chooser_chosen();
                }
            }
            (DialogStep::Show, Some(dir), Some(name)) => {
                self.as_mut().show_in_folder(dir, name.to_owned());
            }
            _ => self.as_mut().navigate_path(path),
        }
        self.everywhere_done(error);
    }

    fn show_in_folder(mut self: Pin<&mut Self>, dir: PathBuf, name: std::ffi::OsString) {
        if gust_core::location::same_place(&self.as_ref().key, &dir) {
            self.as_mut().relist_focusing(name);
        } else {
            self.as_mut().navigate_path_focusing(dir, Some(name));
        }
    }

    fn request_columns(mut self: Pin<&mut Self>) {
        let Some(here) = self.as_ref().key.as_path().map(Path::to_path_buf) else {
            return;
        };
        let gen = self.as_ref().columns_gen.wrapping_add(1);
        let visual_cancel = CancelToken::new();
        {
            let mut model = self.as_mut().rust_mut();
            model.columns_gen = gen;
            model.columns_visual_cancel.cancel();
            model.columns_visual_cancel = visual_cancel.clone();
        }
        let display_revision = self.as_ref().frame.display_revision;
        let listing = self.as_ref().frame.all.listing;
        let hidden = self.as_ref().frame.hidden;
        let cursor = self
            .as_ref()
            .entry_at(self.as_ref().cursor)
            .map(|e| (e.name.clone(), e.kind == EntryKind::Dir));
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let work = move || {
            let token = |path: &Path| LocationKey::local(path).to_token();
            let shown = |name: &std::ffi::OsStr| gust_core::location::escape_for_display(name);
            let mut tokens = std::collections::HashSet::new();
            // What to render for a previewed folder once its names are shown.
            let mut wanted = Vec::new();
            let mut folders: Vec<std::ffi::OsString> = Vec::new();
            let mut size = gust_thumbs::ThumbSize::Normal;
            let path = cursor.as_ref().map(|(name, _)| here.join(name));
            let mut peek = match (&cursor, &path) {
                (Some((_, true)), Some(path)) => {
                    let listed = gust_core::columns::list_names_bounded(
                        path,
                        PREVIEW_ENTRIES,
                        hidden,
                        std::time::Duration::from_secs(2),
                    );
                    let files = listed.names.iter().filter(|(_, is_dir)| !is_dir);
                    let mimes: Vec<_> = files
                        .map(|(name, _)| (name.clone(), gust_core::mime::thumbnail_mime(name)))
                        .collect();
                    let pictures =
                        crate::projection::Shape::is_mosaic(mimes.iter().map(|(_, mime)| *mime));
                    size = crate::projection::Shape::size_for(pictures);
                    let names: Vec<_> = listed
                        .names
                        .iter()
                        .map(|(name, is_dir)| {
                            let child = token(&path.join(name));
                            tokens.insert(child.clone());
                            serde_json::json!({"n": shown(name), "d": is_dir, "token": child})
                        })
                        .collect();
                    let dirs = listed.names.len() - mimes.len();
                    folders = listed
                        .names
                        .iter()
                        .filter(|(_, is_dir)| *is_dir)
                        .map(|(name, _)| name.clone())
                        .collect();
                    wanted = mimes
                        .into_iter()
                        .filter_map(|(name, mime)| Some((name, mime?)))
                        .collect();
                    serde_json::json!({
                        "kind": "dir", "names": names, "more": listed.more, "dirs": dirs,
                        "pictures": pictures, "error": listed.error.unwrap_or_default(),
                    })
                }
                (Some(_), Some(path)) if gust_core::stall::needs_probe(path) => serde_json::json!({
                    "kind": "file", "kindWords": "", "sizeText": "", "lines": [],
                    "noPreview": "Previews are off on network places",
                }),
                (Some(_), Some(path)) => {
                    let peek = gust_core::peek::peek(path);
                    let modified = path
                        .symlink_metadata()
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_secs());
                    serde_json::json!({
                        "kind": "file", "kindWords": peek.kind_words,
                        "sizeText": human_size(peek.size), "mode": peek.mode_line,
                        "modified": modified,
                        "lines": peek.text.into_iter().take(40).collect::<Vec<_>>(),
                        "noPreview": peek.no_preview_reason.unwrap_or_default(),
                    })
                }
                _ => serde_json::Value::Null,
            };
            let peek_token = path.as_deref().map(token).unwrap_or_default();
            if let (Some((name, _)), Some(path)) = (&cursor, &path) {
                peek["name"] = serde_json::json!(shown(name));
                peek["path"] = serde_json::json!(shown(path.as_os_str()));
                peek["token"] = serde_json::json!(peek_token);
                tokens.insert(peek_token.clone());
            }
            let is_dir = cursor.as_ref().is_some_and(|(_, is_dir)| *is_dir);
            let revision = format!("{listing}:{display_revision}:{gen}");
            let json = serde_json::json!({"peek": peek, "revision": revision}).to_string();
            let _ = thread.queue(move |mut model| {
                let same_cursor = model
                    .as_ref()
                    .entry_at(model.as_ref().cursor)
                    .map(|e| &e.name)
                    == cursor.as_ref().map(|(name, _)| name);
                if model.as_ref().columns_gen == gen
                    && model.as_ref().frame.display_revision == display_revision
                    && same_cursor
                {
                    {
                        let mut r = model.as_mut().rust_mut();
                        r.columns_revision = revision;
                        r.columns_cursor = cursor.map(|(name, _)| name);
                        r.columns_tokens = tokens;
                    }
                    model.as_mut().set_columns_side(QString::from(&json));
                }
            });
            // The names and facts above are already on screen; pictures may
            // take a render, so they follow on their own. Only this worker's
            // sandboxed PNGs are ever decoded by the window.
            let Some(path) = path else { return };
            if !is_dir {
                let Some(visual) = Self::columns_visual_json(&path, &visual_cancel) else {
                    return;
                };
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().columns_gen == gen && !visual_cancel.is_cancelled() {
                        model.as_mut().set_columns_visual(QString::from(&visual));
                    }
                });
                return;
            }
            if (wanted.is_empty() && folders.is_empty())
                || admin_session()
                || gust_core::stall::needs_probe(&path)
            {
                return;
            }
            // Waits out a held arrow key, as the single picture does.
            std::thread::sleep(std::time::Duration::from_millis(80));
            // How much each folder in it holds, and a photo for those of
            // pictures, as on the tiles of the grid.
            let mut items = serde_json::Map::new();
            for name in folders {
                let Some(held) = gust_core::dirsize::children(&path.join(&name), &visual_cancel)
                else {
                    continue;
                };
                let n = held.shown + if hidden { held.hidden } else { 0 };
                items.insert(token(&path.join(&name)), count_items(n).into());
                if let Some(cover) = held.cover {
                    if let Some(mime) = gust_core::mime::thumbnail_mime(&cover) {
                        wanted.push((Path::new(&name).join(cover).into_os_string(), mime));
                    }
                }
            }
            let publish = |urls: &serde_json::Map<String, serde_json::Value>| {
                let json = serde_json::json!({"token": peek_token, "urls": urls, "items": items})
                    .to_string();
                let cancel = visual_cancel.clone();
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().columns_gen == gen && !cancel.is_cancelled() {
                        model.as_mut().set_columns_thumbs(QString::from(&json));
                    }
                });
            };
            let mut urls = serde_json::Map::new();
            if !items.is_empty() {
                publish(&urls);
            }
            crate::thumbnails::run(&path, wanted, size, &visual_cancel, |batch| {
                for (name, url) in batch.into_iter().filter(|(_, url)| !url.is_empty()) {
                    // A cover belongs to the folder it is in.
                    let of = match Path::new(&name).parent() {
                        Some(folder) if !folder.as_os_str().is_empty() => path.join(folder),
                        _ => path.join(&name),
                    };
                    urls.insert(token(&of), url.into());
                }
                publish(&urls);
            });
        };
        std::thread::Builder::new()
            .name("gust-columns".into())
            .spawn(work)
            .ok();
    }

    /// The Columns preview picture for one file, or None when it has none.
    /// Waits out a held arrow key first, so passing over a folder of photos
    /// does not start a sandboxed render for each one.
    fn columns_visual_json(path: &Path, cancel: &CancelToken) -> Option<String> {
        let name = path.file_name()?;
        let mime = gust_core::mime::thumbnail_mime(name);
        let pdf = gust_core::mime::category_for_name(name) == gust_core::mime::Category::Pdf;
        if admin_session() || (mime.is_none() && !pdf) || gust_core::stall::needs_probe(path) {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
        if cancel.is_cancelled() {
            return None;
        }
        let mut value: serde_json::Value = if pdf {
            // Only the first page is shown, so the page count, a sandboxed
            // process of its own, is not asked for.
            let page = gust_thumbs::render::pdf_page(path, 1, 1024).ok()?;
            serde_json::json!({"image": page.to_string_lossy()})
        } else {
            serde_json::from_str(&Self::visual_json(path, name, 1, cancel)?).ok()?
        };
        value["token"] = serde_json::json!(LocationKey::local(path).to_token());
        Some(value.to_string())
    }
    fn columns_navigate(mut self: Pin<&mut Self>, token: &QString, revision: &QString) -> bool {
        let Some(path) = self.as_mut().columns_admit(token, revision) else {
            return false;
        };
        self.as_mut().navigate_path(path);
        true
    }

    fn columns_reveal(mut self: Pin<&mut Self>, token: &QString, revision: &QString) -> bool {
        let Some(path) = self.as_mut().columns_admit(token, revision) else {
            return false;
        };
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
            return false;
        };
        self.as_mut()
            .navigate_path_focusing(dir.to_path_buf(), Some(name.to_owned()));
        true
    }

    /// The path a preview entry stands for, if the preview it was drawn from
    /// is still the one for this folder and cursor row.
    fn columns_admit(
        mut self: Pin<&mut Self>,
        token: &QString,
        revision: &QString,
    ) -> Option<PathBuf> {
        if self.as_mut().refuse_pending_selection() {
            return None;
        }
        let same_cursor = self
            .as_ref()
            .entry_at(self.as_ref().cursor)
            .map(|e| &e.name)
            == self.as_ref().columns_cursor.as_ref();
        let expected = format!(
            "{}:{}:{}",
            self.as_ref().frame.all.listing,
            self.as_ref().frame.display_revision,
            self.as_ref().columns_gen
        );
        let token = token.to_string();
        if revision.to_string() != expected
            || revision.to_string() != self.as_ref().columns_revision
            || !same_cursor
            || !self.as_ref().columns_tokens.contains(&token)
        {
            self.as_mut().set_status(QString::from(
                "That preview changed; choose the item again.",
            ));
            self.as_mut().request_columns();
            return None;
        }
        gust_core::location::PathToken::parse(&token).map(|path| path.as_path().to_path_buf())
    }

    fn preferences_subscribe(mut self: Pin<&mut Self>) {
        if self.as_ref().preferences_subscription.is_some() {
            return;
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        // At most one queued notification per live model. The queued closure
        // reads the latest owner state, so delayed delivery cannot regress it.
        let queued = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let callback = std::sync::Arc::new(move || {
            use std::sync::atomic::Ordering;
            if queued.swap(true, Ordering::AcqRel) {
                return true;
            }
            let flag = queued.clone();
            if thread
                .queue(move |mut model| {
                    flag.store(false, Ordering::Release);
                    model.as_mut().publish_preferences();
                })
                .is_err()
            {
                queued.store(false, Ordering::Release);
                return false;
            }
            true
        });
        match crate::preferences::process().subscribe(callback) {
            Ok(subscription) => {
                self.as_mut().rust_mut().preferences_subscription = Some(subscription)
            }
            Err(_) => {
                self.as_mut().publish_preferences();
                return;
            }
        }
        self.as_mut().publish_preferences();
    }

    fn publish_preferences(mut self: Pin<&mut Self>) {
        let snapshot = crate::preferences::process().snapshot();
        self.as_mut().set_preferences_pending(snapshot.pending);
        self.as_mut()
            .set_preferences_error(QString::from(&snapshot.error));
        self.as_mut()
            .set_preferences_revision(QString::from(&snapshot.revision.to_string()));
        self.as_mut()
            .set_preferences_saved_revision(QString::from(&snapshot.saved_revision.to_string()));
        self.as_mut().set_preferences_ready(snapshot.ready);
        // Stage 1 publishes preferences only. Another pane may hold row indices
        // for a menu, confirmation or drag; it must not reorder on this signal.
        // Explicit navigation/reload consumes the latest remembered sort.
        self.as_mut().preferences_changed();
    }

    fn preferences_refresh(mut self: Pin<&mut Self>) -> QString {
        self.as_mut().preferences_subscribe();
        match crate::preferences::process().refresh() {
            Ok(target) => QString::from(&target.to_string()),
            Err(error) => {
                self.as_mut().set_status(QString::from(&error));
                QString::default()
            }
        }
    }

    fn preferences_flush(mut self: Pin<&mut Self>) -> QString {
        self.as_mut().preferences_subscribe();
        QString::from(&crate::preferences::process().flush().to_string())
    }

    fn preferences_is_saved(&self, revision: &QString) -> bool {
        let Ok(target) = revision.to_string().parse::<u64>() else {
            return false;
        };
        let snapshot = crate::preferences::process().snapshot();
        snapshot.ready && snapshot.saved_revision >= target
    }

    fn settings_json(&self) -> QString {
        let snapshot = crate::preferences::process().snapshot();
        let st = &snapshot.settings;
        let integration = &snapshot.integration;
        let now = if std::env::var("QT_QUICK_BACKEND").as_deref() == Ok("software") {
            "software"
        } else {
            "gpu"
        };
        QString::from(&serde_json::json!({
            "key_preset": st.key_preset_name(),
            "show_hidden": chooser_show_hidden().unwrap_or(st.show_hidden),
            "folders_first": st.folders_first,
            "sidebar": st.sidebar, "sidebar_width": st.sidebar_width, "view": st.view.as_str(), "browse": st.browse, "browse_width": st.browse_width, "density": st.density_name(),
            "renderer": st.renderer_name(), "restore_tabs": st.restore_tabs,
            "spacing": st.density.spacing(), "is_default": integration.is_default,
            "omarchy_keys": integration.omarchy_keys, "file_dialogs": integration.file_dialogs,
            "is_omarchy": integration.is_omarchy, "renderer_now": now,
            "ready": snapshot.ready, "pending": snapshot.pending, "error": snapshot.error,
            "admission_error": snapshot.admission_error,
            "completed_attempt": snapshot.completed_attempt.to_string(),
            "integration_refresh": snapshot.integration_refresh.to_string(),
            "revision": snapshot.revision.to_string(), "saved_revision": snapshot.saved_revision.to_string(),
            "saved": snapshot.ready && !snapshot.pending && snapshot.error.is_empty(),
        }).to_string())
    }

    /// Returns admission errors only. Persistence errors/acks are asynchronous
    /// via preferences_changed and settings_json/preferences_* properties.
    fn settings_set(&self, key: &QString, value: &QString) -> QString {
        if admin_session() {
            return QString::from("Settings belong to your normal Gust window.");
        }
        match crate::preferences::process().admit(crate::preferences::Mutation::Setting(
            key.to_string(),
            value.to_string(),
        )) {
            Ok(_) => QString::default(),
            Err(error) => QString::from(&error),
        }
    }

    fn apply_folders_first(mut self: Pin<&mut Self>, on: bool) {
        if self.as_ref().folders_first != on {
            self.as_mut().rust_mut().folders_first = on;
            self.queue_projection(2);
        }
    }

    fn set_default_file_manager(&self, on: bool) -> QString {
        let Ok(exe) = std::env::current_exe() else {
            return QString::from("cannot find the gust program");
        };
        match std::process::Command::new(exe)
            .arg("--default")
            .arg(if on { "on" } else { "off" })
            .stdin(std::process::Stdio::null())
            .output()
        {
            Ok(o) if o.status.success() => {
                let _ = crate::preferences::process().refresh();
                QString::default()
            }
            Ok(o) => QString::from(String::from_utf8_lossy(&o.stderr).trim()),
            Err(e) => QString::from(&e.to_string()),
        }
    }

    fn chooser_mode(&self) -> QString {
        QString::from(&std::env::var("GUST_CHOOSER").unwrap_or_default())
    }

    fn chooser_title(&self) -> QString {
        QString::from(&std::env::var("GUST_CHOOSER_TITLE").unwrap_or_default())
    }

    fn chooser_name(&self) -> QString {
        QString::from(&std::env::var("GUST_CHOOSER_NAME").unwrap_or_default())
    }

    fn chooser_accept_label(&self) -> QString {
        QString::from(&std::env::var("GUST_CHOOSER_ACCEPT").unwrap_or_default())
    }

    fn chooser_file_count(&self) -> i32 {
        chooser_files().len() as i32
    }

    fn chooser_enter(mut self: Pin<&mut Self>, row: i32) -> QString {
        let Some((name, folder)) = self
            .as_ref()
            .entry_at(row)
            .map(|e| (e.name.clone(), chooser_folder_state(e)))
        else {
            return QString::default();
        };
        match folder {
            None => {
                self.as_mut().want_rows(row, 1);
                QString::from("pending")
            }
            Some(false) => QString::from("file"),
            Some(true) => {
                let target = self.as_ref().key.join(&name);
                self.navigate_token(&QString::from(&target.to_token()));
                QString::from("folder")
            }
        }
    }

    fn chooser_file_name(&self, row: i32) -> QString {
        let name = self
            .entry_at(row)
            .and_then(|e| e.name.to_str())
            .filter(|n| !n.contains('/') && !n.chars().any(char::is_control));
        QString::from(name.unwrap_or(""))
    }

    fn chooser_forget(&self) {
        next_chooser_token(&self.chooser_token);
    }

    fn chooser_filter_names(&self) -> QString {
        let names: Vec<&str> = chooser_filters()
            .items
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        QString::from(&serde_json::to_string(&names).unwrap_or_default())
    }

    fn chooser_filter_index(&self) -> i32 {
        chooser_filter_slot().load(std::sync::atomic::Ordering::SeqCst) as i32
    }

    fn chooser_set_filter(mut self: Pin<&mut Self>, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        if index >= chooser_filters().items.len() {
            return;
        }
        chooser_filter_slot().store(index, std::sync::atomic::Ordering::SeqCst);
        self.as_mut().queue_projection(1);
    }

    /// Resolve only selected names against the displayed frame, as target_paths
    /// does; refreshing a chooser label must not scan the whole listing.
    fn chooser_selected_entries(&self) -> Vec<&Entry> {
        let mut selected: Vec<_> = self
            .selection
            .names_vec()
            .into_iter()
            .filter_map(|name| {
                let index = *self.all.name_index.get(&name)?;
                let row = *self.frame.row_of.get(index)?;
                (row >= 0).then(|| (row, &self.all[index]))
            })
            .collect();
        selected.sort_unstable_by_key(|(row, _)| *row);
        selected.into_iter().map(|(_, entry)| entry).collect()
    }

    /// The folders `open-folder` is choosing. In a listing the highlighted
    /// row is not a choice: the cursor starts there by itself. In search
    /// results it is, because the words typed put it there, and the folder
    /// that was searched is not on screen to be meant.
    fn chooser_folders<'a>(&'a self, selected: &[&'a Entry]) -> Vec<&'a Entry> {
        let marked = self
            .entry_at(self.cursor)
            .filter(|_| self.finding && selected.is_empty());
        let folder = |e: &&Entry| chooser_folder_state(e) == Some(true);
        let all = selected.iter().copied().chain(marked);
        all.filter(folder).collect()
    }

    fn chooser_target(&self) -> QString {
        let selected = self.chooser_selected_entries();
        let mode = std::env::var("GUST_CHOOSER").unwrap_or_default();
        let row_counts = mode != "open-folder" || self.finding;
        let fallback = self
            .entry_at(self.cursor)
            .filter(|_| selected.is_empty() && row_counts);
        let considered: Vec<&Entry> = selected.iter().copied().chain(fallback).collect();
        let is_folder = |e: &&&Entry| chooser_folder_state(e) == Some(true);
        let target = if considered.iter().any(|e| chooser_folder_state(e).is_none()) {
            serde_json::json!({ "kind": "none", "name": "", "count": 0 })
        } else if mode == "open-folder" {
            let folders: Vec<_> = self.chooser_folders(&selected);
            match folders.as_slice() {
                [one] => serde_json::json!({
                    "kind": "folder",
                    "name": one.name.to_string_lossy(),
                    "count": 1,
                }),
                _ if self.finding => {
                    serde_json::json!({ "kind": "none", "name": "", "count": 0 })
                }
                _ => serde_json::json!({ "kind": "here", "name": "", "count": 0 }),
            }
        } else {
            let mut files: Vec<_> = considered.iter().filter(|e| !is_folder(e)).collect();
            if mode != "open-many" {
                files.truncate(1);
            }
            match files.as_slice() {
                [] => serde_json::json!({ "kind": "none", "name": "", "count": 0 }),
                [one] => serde_json::json!({
                    "kind": "file",
                    "name": one.name.to_string_lossy(),
                    "count": 1,
                }),
                many => serde_json::json!({ "kind": "files", "name": "", "count": many.len() }),
            }
        };
        QString::from(&target.to_string())
    }

    fn chooser_check(self: Pin<&mut Self>, save_name: &QString) -> i32 {
        use std::sync::atomic::Ordering;
        const MAX_CHECKS: usize = 4;
        let latest = self.as_ref().chooser_token.clone();
        let running = self.as_ref().chooser_checks.clone();
        let token = next_chooser_token(&latest);
        let refuse = |model: Pin<&mut Self>, message: &str| {
            let status = serde_json::json!({ "state": "error", "message": message });
            model.chooser_checked(token, QString::from(&status.to_string()));
            token
        };
        let targets = match self.as_ref().chooser_save_targets(&save_name.to_string()) {
            Ok(targets) => targets,
            Err(message) => return refuse(self, &message),
        };
        if running.load(Ordering::SeqCst) >= MAX_CHECKS {
            return refuse(self, "this folder is not answering");
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return token;
        };
        let many = std::env::var("GUST_CHOOSER").as_deref() == Ok("save-many");
        running.fetch_add(1, Ordering::SeqCst);
        let counted = running.clone();
        let spawned = std::thread::Builder::new()
            .name("gust-chooser-check".into())
            .spawn(move || {
                use gust_core::chooser::{check_targets, SaveCheck};
                let check = check_targets(&targets, || latest.load(Ordering::SeqCst) == token);
                counted.fetch_sub(1, Ordering::SeqCst);
                let status = match check {
                    SaveCheck::Clear => serde_json::json!({ "state": "clear" }),
                    SaveCheck::Replaces(names) => {
                        serde_json::json!({ "state": "replaces", "names": names })
                    }
                    // Only a typed name means "open that folder". Saving
                    // several files cannot use a folder's name, and `navigate`
                    // takes text, so a path that is not text cannot be opened.
                    SaveCheck::Folder(path) => match path.to_str() {
                        Some(folder) if !many => {
                            serde_json::json!({ "state": "folder", "path": folder })
                        }
                        _ => serde_json::json!({
                            "state": "error",
                            "message": format!(
                                "a folder named {} is already here",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ),
                        }),
                    },
                    SaveCheck::Failed(message) => {
                        serde_json::json!({ "state": "error", "message": message })
                    }
                };
                let status = status.to_string();
                let _ = thread.queue(move |mut model| {
                    let newest = model.as_ref().chooser_token.load(Ordering::SeqCst);
                    if newest == token {
                        model
                            .as_mut()
                            .chooser_checked(token, QString::from(&status));
                    }
                });
            });
        if spawned.is_err() {
            running.fetch_sub(1, Ordering::SeqCst);
            return refuse(self, "could not check the name");
        }
        token
    }

    fn chooser_accept(&self, save_name: &QString) -> QString {
        if self.selection_pending || self.filter_pending || self.find_pending {
            return QString::from("The file list is still being applied; wait and try again.");
        }
        let mode = std::env::var("GUST_CHOOSER").unwrap_or_default();
        let here = self.key.as_path().map(|p| p.to_path_buf());
        let picked: Vec<PathBuf> = match mode.as_str() {
            "save" | "save-many" => match self.chooser_save_targets(&save_name.to_string()) {
                Ok(targets) => targets,
                Err(message) => return QString::from(&message),
            },
            "open-folder" => {
                let selected = self.chooser_selected_entries();
                let marked = self
                    .entry_at(self.cursor)
                    .filter(|_| self.finding && selected.is_empty());
                let mut considered = selected.iter().copied().chain(marked);
                if considered.any(|e| chooser_folder_state(e).is_none()) {
                    return QString::from("still reading that link; try again");
                }
                let here = here.filter(|_| !self.finding);
                let folders: Vec<PathBuf> = self
                    .chooser_folders(&selected)
                    .iter()
                    .filter_map(|e| self.key.join(&e.name).as_path().map(|p| p.to_path_buf()))
                    .collect();
                match gust_core::chooser::folder_answer(&folders, here) {
                    Some(p) => vec![p],
                    None => return QString::from("choose a folder"),
                }
            }
            _ => {
                let selected = self.chooser_selected_entries();
                let fallback = self.entry_at(self.cursor).filter(|_| selected.is_empty());
                let considered: Vec<_> = selected.into_iter().chain(fallback).collect();
                if considered.iter().any(|e| chooser_folder_state(e).is_none()) {
                    return QString::from("still reading that link; try again");
                }
                let mut v: Vec<_> = considered
                    .into_iter()
                    .filter(|e| chooser_folder_state(e) == Some(false))
                    .filter_map(|e| self.key.join(&e.name).as_path().map(|p| p.to_path_buf()))
                    .collect();
                if mode != "open-many" {
                    v.truncate(1);
                }
                if v.is_empty() {
                    return QString::from("choose a file (folders open with Enter)");
                }
                v
            }
        };
        self.chooser_answer(&picked)
    }

    /// Write the answer for the app. "" or why it could not be written.
    fn chooser_answer(&self, picked: &[PathBuf]) -> QString {
        let Some(out) = std::env::var_os("GUST_CHOOSER_RESULT").map(PathBuf::from) else {
            return QString::from("not choosing for another app");
        };
        let filter = (!chooser_filters().items.is_empty())
            .then(|| chooser_filter_slot().load(std::sync::atomic::Ordering::SeqCst));
        match gust_core::chooser::write_answer(&out, picked, filter) {
            Ok(()) => QString::default(),
            Err(e) => QString::from(&e.to_string()),
        }
    }

    fn set_file_dialogs(&self, on: bool) -> QString {
        let Ok(exe) = std::env::current_exe() else {
            return QString::from("cannot find the gust program");
        };
        match std::process::Command::new(exe)
            .arg("--file-dialogs")
            .arg(if on { "on" } else { "off" })
            .stdin(std::process::Stdio::null())
            .output()
        {
            Ok(o) if o.status.success() => {
                let _ = crate::preferences::process().refresh();
                QString::default()
            }
            Ok(o) => QString::from(String::from_utf8_lossy(&o.stderr).trim()),
            Err(e) => QString::from(&e.to_string()),
        }
    }

    fn set_omarchy_keys(&self, on: bool) -> QString {
        let Ok(exe) = std::env::current_exe() else {
            return QString::from("cannot find the gust program");
        };
        match std::process::Command::new(exe)
            .arg("--bind-keys")
            .arg(if on { "on" } else { "off" })
            .stdin(std::process::Stdio::null())
            .output()
        {
            Ok(o) if o.status.success() => {
                let _ = crate::preferences::process().refresh();
                QString::default()
            }
            Ok(o) => QString::from(String::from_utf8_lossy(&o.stderr).trim()),
            Err(e) => QString::from(&e.to_string()),
        }
    }

    fn request_bookmarks(self: Pin<&mut Self>, revision: u32) {
        use gust_core::{bookmarks, mount_table};
        use std::io::Read;

        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("gust-bookmarks".into())
            .spawn(move || {
                let mut rows = Vec::new();
                let mut local = Vec::new();
                for bookmark in bookmarks::default_path()
                    .map(|p| bookmarks::load(&p))
                    .unwrap_or_default()
                {
                    if let Some((uri, label)) = bookmark.remote() {
                        let (scheme, address) = uri.split_once(':').expect("validated bookmark scheme");
                        let authority = address.trim_start_matches("//")
                            .split(['/', '?', '#']).next().unwrap_or("");
                        let host = authority.rsplit('@').next().unwrap_or("");
                        let name = label.unwrap_or(if host.is_empty() { scheme } else { host });
                        // A password-bearing URI stays in the GTK file only.
                        let safe_uri = (!uri.chars().any(char::is_control)
                            && !authority.split_once('@')
                                .is_some_and(|(user, _)| user.contains(':') || user.contains('%'))
                            && !address.contains(['?', '#'])).then_some(uri);
                        rows.push(serde_json::json!({
                            "label": name, "path": "", "scheme": scheme.to_ascii_lowercase(), "uri": safe_uri,
                        }));
                    } else if bookmark.uri.is_none() {
                        local.push((rows.len(), bookmark.path.clone()));
                        rows.push(serde_json::json!({
                            "label": bookmark.display(), "path": bookmark.path.to_string_lossy(), "exists": null,
                        }));
                    }
                }
                let initial = serde_json::Value::Array(rows.clone()).to_string();
                let _ = thread.queue(move |mut model| {
                    model.as_mut().bookmarks_ready(revision, QString::from(&initial));
                });
                if local.is_empty() {
                    return;
                }
                let mut bytes = Vec::new();
                let mounts = std::fs::File::open("/proc/self/mountinfo").ok()
                    .and_then(|file| file.take(mount_table::MAX_MOUNTINFO_BYTES as u64 + 1)
                        .read_to_end(&mut bytes).ok())
                    .and_then(|_| mount_table::MountInfo::parse(&bytes).ok());
                if let Some(mounts) = mounts {
                    for (index, path) in local {
                        rows[index]["exists"] = serde_json::json!(bookmarks::directory_available(&path, &mounts));
                    }
                }
                let rows = serde_json::Value::Array(rows).to_string();
                let _ = thread.queue(move |mut model| {
                    model.as_mut().bookmarks_ready(revision, QString::from(&rows));
                });
            });
    }

    fn bookmark_connect(mut self: Pin<&mut Self>, uri: QString, label: QString) -> QString {
        use gust_remote::{helper::CallContext, mount, tailscale};

        let uri = uri.to_string();
        let Some((scheme, target)) = uri.split_once("://") else {
            return QString::from("This SSH bookmark has an invalid address.");
        };
        let invalid = || QString::from("This SSH bookmark has an invalid address.");
        if !matches!(scheme.to_ascii_lowercase().as_str(), "sftp" | "ssh")
            || target.contains(['?', '#'])
            || target.chars().any(char::is_control)
        {
            return invalid();
        }
        let authority = target.split('/').next().unwrap_or("");
        let path = target.strip_prefix(authority).unwrap_or("");
        let (user, server) = match authority.split_once('@') {
            Some((user, server)) if tailscale::safe_user(user) => (Some(user.to_string()), server),
            Some(_) => return invalid(),
            None => (None, authority),
        };
        let (host, port) = if let Some(ipv6) = server.strip_prefix('[') {
            let Some((address, rest)) = ipv6.split_once(']') else {
                return invalid();
            };
            if address.parse::<std::net::Ipv6Addr>().is_err() {
                return invalid();
            }
            (
                format!("[{address}]"),
                if rest.is_empty() {
                    None
                } else {
                    let Some(port) = rest.strip_prefix(':') else {
                        return invalid();
                    };
                    Some(port)
                },
            )
        } else {
            let (host, port) = server
                .split_once(':')
                .map_or((server, None), |(h, p)| (h, Some(p)));
            if !tailscale::safe_target(host) {
                return invalid();
            }
            (host.to_string(), port)
        };
        let port = match port {
            Some(port) => match port.parse::<u16>() {
                Ok(port) if port != 0 => Some(port),
                _ => return invalid(),
            },
            None => None,
        };
        let path = if path.is_empty() {
            None
        } else {
            let Some(decoded) = gust_core::clipboard::uri_to_path(&format!("file://{path}")) else {
                return invalid();
            };
            let Some(decoded) = decoded
                .to_str()
                .filter(|p| !p.chars().any(char::is_control))
            else {
                return invalid();
            };
            Some(decoded.to_string())
        };
        let mut hash = gust_core::hash::Sha256::new();
        hash.update(uri.as_bytes());
        let alias = format!("bookmark-{}", gust_core::hash::hex(&hash.finish()));
        let mut spec = mount::RemoteSpec::new(&alias, host);
        spec.user = user;
        spec.port = port;
        spec.remote_path = path;
        let Some(mount_point) = mount::mount_point_for(&alias) else {
            return invalid();
        };
        let label = label.to_string();
        if self.as_ref().place_busy {
            return QString::from("Another connection is still in progress.");
        }
        let cancel = gust_core::lister::CancelToken::new();
        self.as_mut().rust_mut().bookmark_connect_cancel = cancel.clone();
        self.place_op(
            "bookmark-connect",
            label.clone(),
            format!("Connecting to {label}…"),
            move || {
                let context = CallContext {
                    cancel: &cancel,
                    timeout: std::time::Duration::from_secs(20),
                };
                match mount::mount_recovering_with_context(&spec, &mount_point, &context) {
                    Ok(recovered) if !cancel.is_cancelled() => Self::opened(
                        mount_point,
                        format!("Connected to {label}"),
                        &label,
                        recovered,
                    ),
                    Ok(_) => PlaceOutcome::Failed(
                        "Connection cancelled. Check whether the place is mounted before retrying."
                            .into(),
                    ),
                    Err(error) => PlaceOutcome::Failed(error.message()),
                }
            },
        );
        QString::default()
    }

    fn cancel_bookmark_connect(&self) {
        self.bookmark_connect_cancel.cancel();
    }

    fn bookmark_add(&self, path: &QString) -> QString {
        self.bookmark_edit(path, true)
    }

    fn bookmark_remove(&self, path: &QString) -> QString {
        self.bookmark_edit(path, false)
    }

    fn bookmark_edit(&self, path: &QString, add: bool) -> QString {
        let Some(file) = gust_core::bookmarks::default_path() else {
            return QString::from("no home folder to keep bookmarks in");
        };
        let mut list = gust_core::bookmarks::load(&file);
        let p = PathBuf::from(path.to_string());
        if add {
            gust_core::bookmarks::add(&mut list, p);
        } else {
            gust_core::bookmarks::remove(&mut list, &p);
        }
        match gust_core::bookmarks::save(&file, &list) {
            Ok(()) => QString::default(),
            Err(e) => QString::from(&format!("could not save bookmarks: {e}")),
        }
    }

    fn acknowledge_interrupted(&self) {
        let Some(j) = Self::production_journal() else {
            return;
        };
        for i in j.interrupted() {
            let _ = j.acknowledge(&i.id);
        }
    }

    /// Park a detached child and reap any that have already exited.
    ///
    /// A detached window is a separate process on purpose (§6.20), so it is
    /// never waited on — but an exited child still needs reaping or it stays
    /// a zombie for the life of the parent. `try_wait` never blocks, so this
    /// is safe to call from the GUI thread.
    fn reap_detached(new_child: Option<std::process::Child>) {
        use std::sync::{Mutex, OnceLock};
        static DETACHED: OnceLock<Mutex<Vec<std::process::Child>>> = OnceLock::new();
        let list = DETACHED.get_or_init(|| Mutex::new(Vec::new()));
        let Ok(mut g) = list.lock() else {
            return;
        };
        if let Some(c) = new_child {
            g.push(c);
        }
        g.retain_mut(|c| !matches!(c.try_wait(), Ok(Some(_))));
    }

    /// Open this location in a new Gust window.
    ///
    /// A separate PROCESS, not another Window in this one. The plan asks for
    /// "a normal window that Hyprland can tile", and a second window inside
    /// one process shares that process's fate — one stuck mount would freeze
    /// both, which is the opposite of what §6.12 guarantees.
    fn detach_here(&self, view: &QString) -> QString {
        // A running job belongs to the process that started it. Handing this
        // location to a new process would leave the transfer running here
        // with nothing on screen to represent it.
        if self.job.is_some() {
            return QString::from(
                "A transfer is running in this tab. Wait for it, or cancel it first.",
            );
        }

        let Some(dir) = self.key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from("This place cannot be opened in a new window.");
        };
        // The location must still be there: detaching into a folder that has
        // gone away opens a window showing home, which is not what was asked.
        //
        // This runs on the GUI thread, so it must never be an unbounded
        // `is_dir()`: on a stalled remote mount that call sits in
        // uninterruptible sleep and the whole window freezes instead of
        // refusing the drag (DESIGN §6.12). Anything that can stall is
        // checked in a supervised child with a deadline.
        if gust_core::stall::needs_probe(&dir) {
            match gust_core::stall::probe_if_risky(&dir, std::time::Duration::from_secs(4)) {
                r if !r.is_responsive() => {
                    return QString::from(r.message(&gust_core::stall::place_name_for(&dir)));
                }
                _ => {}
            }
        } else if !dir.is_dir() {
            // Local filesystems cannot stall, so this is safe here.
            return QString::from("That folder is no longer there.");
        }

        let Ok(exe) = std::env::current_exe() else {
            return QString::from("Gust could not find its own program to start.");
        };

        // The child must NOT inherit this process's QA state path: two
        // processes writing one state file makes every later assertion read
        // whichever wrote last, which silently invalidates a QA run.
        let mut cmd = std::process::Command::new(&exe);
        cmd.arg(&dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        match std::env::var_os("GUST_QA_STATE") {
            Some(path) => {
                // Give the detached window its own sibling file so a test can
                // still observe it, without overwriting ours.
                let mut p = std::path::PathBuf::from(path);
                let stem = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "state".to_string());
                p.set_file_name(format!("{stem}-detached-{}.json", std::process::id()));
                cmd.env("GUST_QA_STATE", p);
            }
            None => {
                cmd.env_remove("GUST_QA_STATE");
            }
        }

        // What the tab carries: history, selection, cursor and view, not
        // just the location (a detach used to open a bare folder).
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("gust");
        let _ = std::fs::create_dir_all(&runtime);
        let tag = format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let handoff_path = runtime.join(format!("handoff-{tag}"));
        let ready_path = runtime.join(format!("ready-{tag}"));
        let visible = self.visible_entries();
        let handoff = gust_core::handoff::Handoff {
            location: dir.clone(),
            view: view.to_string(),
            cursor_name: self.entry_at(self.cursor).map(|e| e.name.clone()),
            selected: self
                .selection
                .resolve(&visible)
                .iter()
                .map(|e| e.name.clone())
                .collect(),
            back: self
                .back
                .iter()
                .filter_map(|visit| visit.key.as_path().map(Path::to_path_buf))
                .collect(),
            show_hidden: self.show_hidden,
        };
        // The new window decides its renderer and logging from the user's
        // own environment, not from what this window chose for itself.
        gust_core::childenv::for_gust_window(&mut cmd);
        if handoff.write(&handoff_path).is_ok() {
            cmd.env("GUST_HANDOFF", &handoff_path);
        }
        cmd.env("GUST_READY_FILE", &ready_path);

        match cmd.spawn() {
            // Not waited on: the new window is independent. The tab stays
            // until the new window says it is on screen (poll_detach), so a
            // child that dies at startup never takes the tab with it.
            Ok(child) => {
                if let Ok(mut g) = DETACH_PENDING.lock() {
                    // A previous detach still pending is simply let go.
                    if let Some((c, _)) = g.take() {
                        Self::reap_detached(Some(c));
                    }
                    *g = Some((
                        child,
                        gust_core::handoff::ReadyWait::new(
                            ready_path,
                            std::time::Duration::from_secs(20),
                        ),
                    ));
                }
                QString::default()
            }
            Err(e) => {
                let _ = std::fs::remove_file(&handoff_path);
                QString::from(format!("Could not open a new window: {e}"))
            }
        }
    }

    fn poll_detach(&self) -> QString {
        let Ok(mut g) = DETACH_PENDING.lock() else {
            return QString::from("ready");
        };
        let Some((child, wait)) = g.as_mut() else {
            return QString::from("ready");
        };
        match wait.poll(child) {
            Ok(false) => QString::from("wait"),
            Ok(true) => {
                if let Some((c, _)) = g.take() {
                    Self::reap_detached(Some(c));
                }
                QString::from("ready")
            }
            Err(why) => {
                if let Some((c, _)) = g.take() {
                    Self::reap_detached(Some(c));
                }
                QString::from(&why)
            }
        }
    }

    fn handoff_view(&self) -> QString {
        QString::from(&HANDOFF_VIEW.lock().map(|v| v.clone()).unwrap_or_default())
    }

    fn signal_ready(&self) {
        if let Some(p) = std::env::var_os("GUST_READY_FILE") {
            let _ = std::fs::write(&p, b"ok");
            std::env::remove_var("GUST_READY_FILE");
        }
    }

    // --- opening several files (DESIGN §6.18) ----------------------------

    fn launch_on_worker(
        &self,
        launch: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) -> Result<(), String> {
        let thread = <Self as cxx_qt::Threading>::qt_thread(self);
        std::thread::Builder::new()
            .name("gust-launch".into())
            .spawn(move || {
                let result = launch();
                let success = result.is_ok();
                let message = result.unwrap_or_else(|error| error);
                let _ = thread.queue(move |model| {
                    model.launch_done(success, QString::from(message));
                });
            })
            .map(|_| ())
            .map_err(|e| format!("Could not start the launch worker: {e}"))
    }

    /// Open the whole selection with its default handler.
    ///
    /// Returns "" when this is not a multi-file situation, so the caller
    /// falls back to ordinary single-row activation rather than this
    /// silently doing nothing.
    fn activate_selection(mut self: Pin<&mut Self>) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if admin_session() {
            return QString::from(ADMIN_REFUSAL);
        }
        let paths = self.as_ref().target_paths();
        if paths.len() < 2 {
            return QString::default();
        }
        if paths.len() > gust_core::open::with::MAX_OPEN_AT_ONCE {
            return QString::from(format!(
                "{} files is more than Gust will open at once — select up to {}.",
                paths.len(),
                gust_core::open::with::MAX_OPEN_AT_ONCE
            ));
        }

        // A folder in the selection makes this a navigation question rather
        // than an open, and an executable is refused exactly as it is for a
        // single file (§4). Either way, fall back to the cursor row.
        let mut asked = Vec::with_capacity(paths.len());
        for p in &paths {
            let Ok(meta) = std::fs::symlink_metadata(p) else {
                return QString::default();
            };
            let mut target_mode = None;
            if meta.is_dir() {
                return QString::default();
            }
            if let Ok(m) = std::fs::metadata(p) {
                use std::os::unix::fs::PermissionsExt;
                let mode = m.permissions().mode();
                if gust_core::mime::needs_trusted_launch(
                    p.file_name().unwrap_or_default(),
                    Some(mode),
                ) {
                    return QString::default();
                }
                target_mode = Some(mode);
            }
            asked.push((p.clone(), target_mode));
        }

        // Photos, clips and songs share one viewer, whatever mix they are.
        if let (Some(playlist), Some(thread)) = (
            gust_core::open::media::Playlist::from_paths(&paths),
            self.as_ref().qt_thread_handle(),
        ) {
            return QString::from(match open_media(thread, playlist, asked) {
                Ok(()) => format!("OK:Opened {} files", paths.len()),
                Err(error) => error,
            });
        }

        // Every file must be the same kind, or "the default handler" means
        // nothing: opening a PDF and a video together is two applications.
        let Some(first) = paths.first() else {
            return QString::default();
        };
        let Some(mime) = Self::mime_of(first) else {
            return QString::default();
        };
        for p in paths.iter().skip(1) {
            if Self::mime_of(p).as_deref() != Some(mime.as_str()) {
                // Mixed kinds: open them one at a time with their own
                // defaults, which is what the user would get by pressing
                // Enter on each.
                return self.open_mixed_selection(&paths);
            }
        }

        let handlers = gust_core::open::with::handlers_for(&mime);
        let Some(handler) = handlers.into_iter().next() else {
            return QString::default();
        };
        match self.launch_on_worker(move || {
            let outcome = gust_core::open::with::launch_many(&handler, &paths);
            match outcome {
                gust_core::open::with::MultiOpen::Refused(reason) => Err(reason),
                _ => Ok(outcome.message()),
            }
        }) {
            Ok(()) => QString::from("pending"),
            Err(e) => QString::from(e),
        }
    }

    fn open_mixed_selection(mut self: Pin<&mut Self>, paths: &[PathBuf]) -> QString {
        use std::os::unix::fs::PermissionsExt;
        let total = paths.len();
        let mut refusals = Vec::new();
        for path in paths {
            let mode = std::fs::metadata(path).ok().map(|m| m.permissions().mode());
            if let Err(error) = open_reporting(self.as_ref().qt_thread_handle(), path, mode) {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                refusals.push((name, open_refusal_reason(error)));
            }
        }

        if let Some((_, first_reason)) = refusals.first() {
            let sent = total - refusals.len();
            if sent == 0 && refusals.iter().all(|(_, reason)| reason == first_reason) {
                return QString::from(format!("Could not open {total} files: {first_reason}"));
            }
            let details = refusals
                .into_iter()
                .map(|(name, reason)| format!("{name}: {reason}"))
                .collect::<Vec<_>>()
                .join(" · ");
            return QString::from(format!("Sent {sent} of {total} files. {details}"));
        }
        let msg = format!("Sent {total} files to the desktop opener");
        self.as_mut().set_status(QString::from(&msg));
        QString::from(format!("OK:{msg}"))
    }

    // --- open with (DESIGN §6.17) ----------------------------------------

    /// The MIME type of a path, from the shared MIME database.
    ///
    /// `xdg-mime query filetype` prints a bare type with no prose, so there
    /// is nothing localized to scrape. Bounded, because it reads the file's
    /// magic bytes and the file may be on a remote.
    fn mime_of(path: &std::path::Path) -> Option<String> {
        let out = std::process::Command::new("xdg-mime")
            .arg("query")
            .arg("filetype")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let t = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if t.is_empty() || !t.contains('/') {
            None
        } else {
            Some(t)
        }
    }

    fn open_with_list(&self, row: i32) -> QString {
        let Some(path) = self.path_of_row(row) else {
            return QString::from("[]");
        };
        let Some(mime) = Self::mime_of(&path) else {
            return QString::from("[]");
        };
        let found = gust_core::open::with::handlers_for(&mime);

        let mut out = String::from("[");
        for (i, h) in found.iter().take(20).enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                r#"{{"id":{},"name":{},"default":{},"terminal":{}}}"#,
                Self::json_str(&h.id),
                Self::json_str(&h.name),
                h.is_default,
                h.terminal
            ));
        }
        out.push(']');
        QString::from(out)
    }

    fn open_with_id(&self, row: i32, id: &QString) -> QString {
        if self.selection_pending {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if admin_session() {
            return QString::from(ADMIN_REFUSAL);
        }
        let Some(path) = self.path_of_row(row) else {
            return QString::from("That item is no longer there.");
        };
        let wanted = id.to_string();
        let launch = self.launch_on_worker(move || {
            let mime = Self::mime_of(&path).ok_or("Unknown file type.")?;
            // Only a handler registered for this file type may be launched.
            let handler = gust_core::open::with::handlers_for(&mime)
                .into_iter()
                .find(|h| h.id == wanted)
                .ok_or("That application is no longer available.")?;
            gust_core::open::with::launch(&handler, &path)
                .map(|name| format!("Opened with {name}"))
                .map_err(|e| e.to_string())
        });
        QString::from(launch.err().unwrap_or_default())
    }

    // --- archives (DESIGN §6.15) -----------------------------------------

    fn row_is_archive(&self, row: i32) -> bool {
        self.path_of_row(row)
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .map(|n| gust_ops::archive::io::looks_like_archive(&n))
            .unwrap_or(false)
    }

    /// Compress the selection into a .tar.zst beside it.
    ///
    /// Written to a staging name and renamed on success, exactly as a copy
    /// is: an interrupted compress must not leave a half-written archive
    /// that looks finished.
    fn compress_selection(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if !gust_ops::archive::io::tool_available() {
            return QString::from(gust_ops::archive::io::ArchiveError::NoTool.message());
        }
        if self.as_ref().job.is_some() {
            return QString::from("another operation is still running");
        }
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from("This place cannot be compressed from.");
        };

        self.as_mut().set_cursor_if_no_selection(row);
        let targets = self.as_ref().target_paths();
        if targets.is_empty() {
            return QString::from("nothing selected");
        }
        let names: Vec<String> = targets
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .collect();
        if names.is_empty() {
            return QString::from("nothing selected");
        }

        // Named after the single item, or the folder when there are several.
        let stem = if names.len() == 1 {
            names[0].clone()
        } else {
            dir.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "archive".into())
        };
        let final_path = gust_ops::archive::io::unique_name(&dir, &format!("{stem}.tar.zst"));
        let staging = dir.join(format!(".gust-compress-{}.tar.zst", std::process::id()));

        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::default();
        };
        let gen = self.as_ref().generation;
        let args = gust_ops::archive::io::compress_args(&dir, &staging, &names);
        let claim = self.as_ref().archive_work.claim(vec![dir.clone()]);

        std::thread::Builder::new()
            .name("gust-compress".into())
            .spawn(move || {
                let _claim = claim;
                let out = std::process::Command::new("bsdtar")
                    .args(&args)
                    .stdin(std::process::Stdio::null())
                    .output();
                let message = match out {
                    Ok(o) if o.status.success() => match std::fs::rename(&staging, &final_path) {
                        Ok(()) => format!(
                            "Compressed to {}",
                            final_path
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default()
                        ),
                        Err(e) => {
                            let _ = std::fs::remove_file(&staging);
                            format!("Could not finish the archive: {e}")
                        }
                    },
                    Ok(o) => {
                        // A failed compress leaves nothing behind.
                        let _ = std::fs::remove_file(&staging);
                        format!(
                            "Could not compress: {}",
                            String::from_utf8_lossy(&o.stderr)
                                .lines()
                                .next_back()
                                .unwrap_or("bsdtar did not say why")
                                .trim()
                        )
                    }
                    Err(e) => {
                        let _ = std::fs::remove_file(&staging);
                        format!("Could not compress: {e}")
                    }
                };
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().generation == gen {
                        model.as_mut().set_status(QString::from(&message));
                        model.as_mut().reload();
                    }
                });
            })
            .ok();

        self.as_mut().set_status(QString::from("Compressing…"));
        QString::default()
    }

    /// Extract the archive on `row` into the current folder.
    fn extract_row(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if !gust_ops::archive::io::tool_available() {
            return QString::from(gust_ops::archive::io::ArchiveError::NoTool.message());
        }
        let Some(archive) = self.as_ref().path_of_row(row) else {
            return QString::from("That item is no longer there.");
        };
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from("This place cannot be extracted into.");
        };

        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::default();
        };
        let gen = self.as_ref().generation;
        let claim = self
            .as_ref()
            .archive_work
            .claim(vec![archive.clone(), dir.clone()]);

        std::thread::Builder::new()
            .name("gust-extract".into())
            .spawn(move || {
                let _claim = claim;
                let policy = gust_ops::archive::ExtractPolicy::default();
                let (message, refusals) =
                    match gust_ops::archive::io::extract(&archive, &dir, &policy) {
                        Ok(done) => {
                            let refused = if done.refused.is_empty() {
                                String::new()
                            } else {
                                // Named, not counted: "something was refused"
                                // leaves the user hunting for what.
                                format!("Refused unsafe entries: {}", done.refused.join(", "))
                            };
                            (done.summary(), refused)
                        }
                        Err(e) => (e.message(), String::new()),
                    };
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().generation != gen {
                        return;
                    }
                    model.as_mut().set_status(QString::from(&message));
                    if !refusals.is_empty() {
                        model.as_mut().set_notice(QString::from(&refusals));
                    }
                    model.as_mut().reload();
                });
            })
            .ok();

        self.as_mut().set_status(QString::from("Extracting…"));
        QString::default()
    }

    // --- network shares (DESIGN §6.14) -----------------------------------

    fn begin_connect_work(mut self: Pin<&mut Self>) -> CancelToken {
        let cancel = CancelToken::new();
        if self.as_ref().place_busy {
            cancel.cancel();
        } else {
            self.as_mut().rust_mut().connect_cancel = cancel.clone();
        }
        cancel
    }

    fn cancel_connect_work(&self) {
        self.connect_cancel.cancel();
    }

    fn share_server(&self, address: QString) -> QString {
        let server = gust_remote::shares::browse_server(&address.to_string());
        QString::from(server.as_deref().unwrap_or_default())
    }

    fn share_browse(mut self: Pin<&mut Self>, server: QString, user: QString, password: QString) {
        use gust_remote::shares::{list_shares, ShareError};
        let cancel = self.as_mut().begin_connect_work();
        let server = server.to_string();
        let user = user.to_string();
        let password = password.to_string();
        self.place_op(
            "share-browse",
            server.clone(),
            format!("Listing shares on {server}…"),
            move || {
                let ctx = gust_remote::helper::CallContext {
                    cancel: &cancel,
                    timeout: std::time::Duration::from_secs(20),
                };
                let guest = user.is_empty();
                let credentials = (!guest).then_some((user.as_str(), "", password));
                let result = list_shares(&server, credentials, &ctx);
                drop(user);
                PlaceOutcome::Then(Box::new(move |mut model| {
                    let server = QString::from(&server);
                    if cancel.is_cancelled() {
                        model.as_mut().set_status(QString::default());
                        model.as_mut().place_done(
                            QString::from("share-browse"),
                            server,
                            QString::default(),
                        );
                        return;
                    }
                    let (choices, auth, error) = match result {
                        Ok(choices) => (
                            serde_json::to_string(&choices).unwrap_or_default(),
                            false,
                            String::new(),
                        ),
                        Err(ShareError::AuthFailed) if guest => {
                            (String::new(), true, String::new())
                        }
                        Err(error) => (String::new(), false, error.message()),
                    };
                    model.as_mut().set_status(QString::default());
                    model.as_mut().share_list_ready(
                        server,
                        QString::from(&choices),
                        auth,
                        QString::from(&error),
                    );
                }))
            },
        );
    }

    /// Validate an address without asking for a secret.
    ///
    /// Returns "" when it parses, or a sentence about what is wrong. A typo
    /// should be caught before the user types a password, not after.
    fn share_check(&self, address: QString) -> QString {
        use gust_remote::shares::parse_address;
        let text = address.to_string();
        match parse_address(&text, Self::share_kind_for(&text)) {
            Ok(_) => QString::default(),
            Err(e) => QString::from(e.message()),
        }
    }

    /// Does this address ask for NFS or SMB?
    ///
    /// Only an explicit `nfs://` means NFS. Guessing from anything else
    /// would send a password to a protocol that has no use for one.
    fn share_kind_for(text: &str) -> gust_remote::shares::ShareKind {
        if text.trim_start().to_lowercase().starts_with("nfs://") {
            gust_remote::shares::ShareKind::Nfs
        } else {
            gust_remote::shares::ShareKind::Smb
        }
    }

    /// Mount a share. SMB browsing waits for a separate user decision.
    ///
    /// The password arrives here, goes straight into GIO's stdin, and is
    /// dropped. It is never stored, never logged, never put in argv, and
    /// never written to Gust's places file — which records the server and
    /// share only.
    fn share_mount(
        self: Pin<&mut Self>,
        address: QString,
        user: QString,
        domain: QString,
        password: QString,
    ) -> QString {
        use gust_remote::shares::{mount, parse_address, ShareKind};

        let text = address.to_string();
        let mut share = match parse_address(&text, Self::share_kind_for(&text)) {
            Ok(s) => s,
            Err(e) => return QString::from(e.message()),
        };
        let u = user.to_string();
        if !u.trim().is_empty() {
            share.user = Some(u);
        }
        let d = domain.to_string();
        if !d.trim().is_empty() {
            share.domain = Some(d);
        }

        let runtime =
            std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".to_string());
        // Moved into the worker and dropped there; never stored.
        let secret = password.to_string();
        let label = format!("{}/{}", share.server, share.share);
        self.place_op(
            "share",
            label.clone(),
            format!("Connecting to {label}…"),
            move || {
                // Bounded: a server that never answers fails after the deadline.
                match mount(
                    &share,
                    secret,
                    &runtime,
                    std::time::Duration::from_secs(25),
                    None,
                ) {
                    Ok(mp) if share.kind == ShareKind::Smb => PlaceOutcome::ConfirmShare(mp),
                    Ok(mp) => PlaceOutcome::Open {
                        path: mp,
                        status: format!("Connected to {label}"),
                    },
                    Err(e) => PlaceOutcome::Failed(e.message()),
                }
            },
        );
        QString::default()
    }

    fn share_open_pending(&self) -> bool {
        self.pending_share_open.is_some()
    }

    fn share_finish(mut self: Pin<&mut Self>, open: bool) {
        let pending = self.as_mut().rust_mut().pending_share_open.take();
        if let Some(path) = pending.filter(|_| open) {
            self.navigate_path(path);
        }
    }

    // --- removable devices (DESIGN §6.13) --------------------------------

    fn watch_devices(mut self: Pin<&mut Self>) {
        if !self.as_ref().device_watches.is_empty() {
            return;
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let mut watches = Vec::new();
        // by-diskseq changes on every add, remove and media change;
        // by-label and by-uuid change when a filesystem appears or goes
        // (a formatted stick). /dev itself is avoided: every terminal
        // opened there would wake Gust. Mounts are reported by the place
        // operations that make them.
        for dir in gust_core::devices::DEVICE_WATCH_DIRS {
            let thread = thread.clone();
            if let Ok(w) = gust_core::watch::DirWatch::start(std::path::Path::new(dir), move |_| {
                let _ = thread.queue(|model| model.request_devices());
            }) {
                watches.push(w);
            }
        }
        // Phones have no block device: a USB device node appearing or going
        // under /dev/bus/usb/<bus>/ is what says one was plugged in.
        let usb = gust_remote::phones::watch_dir();
        let mut buses: Vec<std::path::PathBuf> = std::fs::read_dir(&usb)
            .map(|rd| rd.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        buses.push(usb);
        for dir in buses {
            let thread = thread.clone();
            if let Ok(w) = gust_core::watch::DirWatch::start(&dir, move |_| {
                let _ = thread.queue(|model| model.request_devices());
            }) {
                watches.push(w);
            }
        }
        self.as_mut().rust_mut().device_watches = watches;
    }

    /// The last device list a worker built ("[]" until the first one).
    fn devices_json(&self) -> QString {
        QString::from(
            &devices_cache()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .json,
        )
    }

    fn request_devices(self: Pin<&mut Self>) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(1);

        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let revision = NEXT.fetch_add(1, Ordering::Relaxed);
        let _ = std::thread::Builder::new()
            .name("gust-devices".into())
            .spawn(move || {
                let observed =
                    gust_core::devices::observe_sidebar(&Default::default()).unwrap_or_default();
                let json = Self::build_devices_json(&observed, revision);
                if let Ok(mut cache) = devices_cache().lock() {
                    if revision > cache.revision {
                        *cache = SidebarDevices {
                            json,
                            revision,
                            observed,
                        };
                    }
                }
                let _ = thread.queue(|model| model.devices_changed());
            });
    }

    /// The caller is a worker; support checks never run in a click handler.
    fn build_devices_json(
        found: &[gust_core::devices::DeviceObservation],
        revision: u32,
    ) -> String {
        use gust_core::devices::{udisks_available, DeviceEvidence};
        let can_act = udisks_available();
        let mut out = String::from("[");
        for (i, row) in found
            .iter()
            .filter(|row| !row.device().is_empty_drive())
            .take(30)
            .enumerate()
        {
            if i > 0 {
                out.push(',');
            }
            let d = row.device();
            out.push_str(&serde_json::json!({
                "name": d.name, "path": d.path, "label": d.display(), "state": d.state_text(),
                "mountPoint": d.mount_point.as_ref().map(|p| p.to_string_lossy()).unwrap_or_default(),
                "mounted": d.is_mounted(), "empty": d.is_empty_drive(),
                "canAct": can_act && matches!(row.evidence(), DeviceEvidence::Available(_)),
                "encrypted": d.encrypted, "locked": d.is_locked(), "revision": revision,
                "space": d.mount_point.as_deref().and_then(space_of),
            }).to_string());
        }
        // Phones and cameras (no block device; read from sysfs and udev).
        let phones = gust_remote::phones::scan();
        let names = if phones.is_empty() {
            Vec::new()
        } else {
            gust_remote::phones::friendly_names()
        };
        let states = phone_states();
        let mut st = states.lock().unwrap_or_else(|e| e.into_inner());
        // A phone that was unplugged stops being waited for.
        st.retain(|id, _| phones.iter().any(|p| &p.id() == id));
        for p in phones.iter().take(10) {
            use gust_remote::phones::{backend_installed, PhoneState};
            let id = p.id();
            // A missing backend is the first thing to fix, whatever happened
            // before; an open phone is open regardless.
            let state = match st.get(&id).cloned() {
                Some(s @ PhoneState::Open(_)) => s,
                _ if !backend_installed(p.kind) => PhoneState::NeedsPackage(p.kind.package()),
                Some(PhoneState::NeedsPackage(_)) | None => PhoneState::Ready,
                Some(s) => s,
            };
            let mount = match &state {
                PhoneState::Open(m) => m.to_string_lossy().to_string(),
                _ => String::new(),
            };
            if out.len() > 1 {
                out.push(',');
            }
            out.push_str(&format!(
                r#"{{"name":{},"path":{},"label":{},"state":{},"stateKey":{},"mountPoint":{},"mounted":{},"empty":false,"canAct":true,"phone":{},"apps":{}}}"#,
                Self::json_str(&id),
                Self::json_str(&id),
                Self::json_str(&gust_remote::phones::display_name(p, &names)),
                Self::json_str(&state.words(p.kind)),
                Self::json_str(state.key()),
                Self::json_str(&mount),
                !mount.is_empty(),
                Self::json_str(p.kind.as_str()),
                p.apps_uri.is_some(),
            ));
        }
        out.push(']');
        out
    }

    fn set_phone_state(id: &str, state: gust_remote::phones::PhoneState) {
        if let Ok(mut g) = phone_states().lock() {
            g.insert(id.to_string(), state);
        }
    }

    fn phone_open(self: Pin<&mut Self>, id: QString, apps: bool) -> QString {
        use gust_remote::phones::{mount, scan, PhoneState};
        if self.as_ref().place_busy {
            return QString::from("Another connection is still in progress.");
        }
        let id = id.to_string();
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::default();
        };
        if let Ok(mut c) = phone_cancels().lock() {
            c.remove(&id);
        }
        let refresh = thread.clone();
        self.place_op(
            "phone-open",
            id.clone(),
            "Opening the phone…".into(),
            move || {
                // It must still be plugged in, and it is looked up again here so
                // a stale or crafted id cannot reach gio.
                let Some(mut phone) = scan().into_iter().find(|p| p.id() == id) else {
                    Self::set_phone_state(&id, PhoneState::Ready);
                    return PlaceOutcome::Failed("That phone is no longer plugged in.".into());
                };
                if apps {
                    match phone.apps_uri.clone() {
                        Some(u) => phone.uri = u,
                        None => {
                            return PlaceOutcome::Failed("This device has no app files.".into())
                        }
                    }
                }
                Self::set_phone_state(&id, PhoneState::Opening);
                let _ = refresh.queue(|model| model.request_devices());
                let cancel_id = id.clone();
                let cancelled = move || {
                    phone_cancels()
                        .lock()
                        .map(|c| c.contains(&cancel_id))
                        .unwrap_or(false)
                };
                let wait_id = id.clone();
                let mut progress = move |s: PhoneState| {
                    Self::set_phone_state(&wait_id, s);
                    let _ = thread.queue(|model| model.request_devices());
                };
                match mount(
                    &phone,
                    std::time::Duration::from_secs(120),
                    &mut progress,
                    &cancelled,
                ) {
                    Ok(path) => {
                        Self::set_phone_state(&id, PhoneState::Open(path.clone()));
                        let name = gust_remote::phones::display_name(
                            &phone,
                            &gust_remote::phones::friendly_names(),
                        );
                        let label = if apps {
                            format!("{name} · app files")
                        } else {
                            name
                        };
                        if let Ok(mut g) = place_labels().lock() {
                            g.retain(|(r, _)| r != &path);
                            g.push((path.clone(), label));
                        }
                        PlaceOutcome::Open {
                            path,
                            status: "Opened the phone".into(),
                        }
                    }
                    Err(PhoneState::Ready) => {
                        Self::set_phone_state(&id, PhoneState::Ready);
                        PlaceOutcome::Done("Stopped waiting for the phone".into())
                    }
                    Err(state) => {
                        let words = state.words(phone.kind);
                        Self::set_phone_state(&id, state);
                        PlaceOutcome::Failed(words)
                    }
                }
            },
        );
        QString::default()
    }

    fn phone_cancel(self: Pin<&mut Self>, id: QString) {
        if let Ok(mut c) = phone_cancels().lock() {
            c.insert(id.to_string());
        }
        let _ = self;
    }

    fn phone_eject(self: Pin<&mut Self>, id: QString) -> QString {
        use gust_remote::phones::{local_path, scan, unmount, uris, PhoneState};
        let id = id.to_string();
        // Never pull a phone out from under a running copy.
        if self.as_ref().job.is_some() {
            return QString::from("A transfer is still running: eject when it has finished.");
        }
        self.place_op("phone-eject", id.clone(), "Ejecting…".into(), move || {
            let Some(phone) = scan().into_iter().find(|p| p.id() == id) else {
                Self::set_phone_state(&id, PhoneState::Ready);
                return PlaceOutcome::Done("Safe to unplug".into());
            };
            // Every folder it is open at (photos, app files), asked here on
            // the worker because gio can take a moment to answer.
            let open: Vec<std::path::PathBuf> =
                uris(&phone).iter().filter_map(|u| local_path(u)).collect();
            // Back on the GUI thread: leave the phone if the window is on it,
            // then unmount on a worker again.
            PlaceOutcome::Then(Box::new(move |mut model| {
                for m in &open {
                    model.as_mut().leave_if_inside(m);
                }
                model.place_op("phone-eject", id.clone(), "Ejecting…".into(), move || {
                    let mut failed = None;
                    for u in uris(&phone) {
                        if local_path(&u).is_none() {
                            continue;
                        }
                        let mut one = phone.clone();
                        one.uri = u;
                        if let Err(w) = unmount(&one) {
                            failed.get_or_insert(w);
                        }
                    }
                    if let Ok(mut g) = place_labels().lock() {
                        g.retain(|(r, _)| !open.iter().any(|m| m == r));
                    }
                    match failed {
                        None => {
                            Self::set_phone_state(&id, PhoneState::Ready);
                            PlaceOutcome::Done("Safe to unplug".into())
                        }
                        Some(w) => PlaceOutcome::Failed(w),
                    }
                });
            }))
        });
        QString::default()
    }

    fn device_selection(
        path: &str,
        revision: u32,
    ) -> Option<gust_core::devices::DeviceObservation> {
        let cache = devices_cache().lock().ok()?;
        if revision != 0 && cache.revision != revision {
            return None;
        }
        cache
            .observed
            .iter()
            .find(|row| row.device().path == path)
            .cloned()
    }

    fn device_prepare_unlock(mut self: Pin<&mut Self>, path: QString, revision: u32) -> bool {
        let path = path.to_string();
        if revision == 0 {
            return self
                .as_ref()
                .unlock_device
                .as_ref()
                .is_some_and(|row| row.device().path == path);
        }
        let selection =
            Self::device_selection(&path, revision).filter(|row| row.device().is_locked());
        let present = selection.is_some();
        self.as_mut().rust_mut().unlock_device = selection;
        present
    }

    fn device_mount(mut self: Pin<&mut Self>, path: QString, revision: u32) -> QString {
        let dev = path.to_string();
        let Some(expected) = Self::device_selection(&dev, revision) else {
            return QString::from("The device list changed. Choose the drive again.");
        };
        if self.as_ref().place_busy {
            return QString::from("Another connection is still in progress.");
        }
        let cancel = gust_core::lister::CancelToken::new();
        self.as_mut().rust_mut().device_action_cancel = cancel.clone();
        self.place_op("device-mount", dev, "Opening drive…".into(), move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            Self::mount_and_open(&expected, &cancel, deadline)
        });
        QString::default()
    }

    fn fresh_device(
        expected: &gust_core::devices::DeviceObservation,
        cancel: &gust_core::lister::CancelToken,
    ) -> Result<gust_core::devices::DeviceObservation, PlaceOutcome> {
        use gust_core::devices::{observe_sidebar, revalidate_device, DeviceRevalidation};
        if let Some(rows) = observe_sidebar(cancel) {
            if let DeviceRevalidation::Same(fresh) = revalidate_device(expected, &rows) {
                return Ok(fresh);
            }
        }
        Err(PlaceOutcome::Failed(
            "The drive changed or its identity could not be verified. Choose it again.".into(),
        ))
    }

    fn mount_and_open(
        expected: &gust_core::devices::DeviceObservation,
        cancel: &gust_core::lister::CancelToken,
        deadline: std::time::Instant,
    ) -> PlaceOutcome {
        use gust_remote::{block, helper::CallContext};
        let found = match Self::fresh_device(expected, cancel) {
            Ok(found) => found,
            Err(error) => return error,
        };
        let device = found.device();
        if let Some(path) = &device.mount_point {
            return PlaceOutcome::Open {
                path: path.clone(),
                status: String::new(),
            };
        }
        if device.is_locked() {
            return PlaceOutcome::Failed("Encrypted — click it to unlock".into());
        }
        let context = CallContext {
            cancel,
            timeout: deadline.saturating_duration_since(std::time::Instant::now()),
        };
        let mounted = if found.is_internal() {
            gust_core::devices::mount_internal(device.mount_target(), cancel, deadline)
                .map_err(|error| error.message())
        } else {
            block::mount(device.mount_target(), &context).map_err(|error| error.to_string())
        };
        let path = match mounted {
            Ok(path) => path,
            Err(error) => return PlaceOutcome::Failed(error),
        };
        if Self::fresh_device(&found, cancel)
            .is_ok_and(|fresh| fresh.device().mount_point.as_ref() == Some(&path))
        {
            PlaceOutcome::Open {
                path,
                status: "Drive mounted".into(),
            }
        } else {
            PlaceOutcome::Failed(
                "The drive was mounted, but its folder could not be verified. Choose it again."
                    .into(),
            )
        }
    }

    fn device_unlock(mut self: Pin<&mut Self>, path: QString, passphrase: QString) -> QString {
        use gust_core::devices::{
            bind_cleartext_after_unlock, observe_sidebar, DeviceRevalidation,
        };
        use gust_remote::{
            block,
            helper::{CallContext, ErrorCode},
        };
        let dev = path.to_string();
        let Some(mut expected) = self
            .as_mut()
            .rust_mut()
            .unlock_device
            .take()
            .filter(|row| row.device().path == dev)
        else {
            return QString::from(
                "The unlock selection is no longer current. Choose the drive again.",
            );
        };
        if self.as_ref().place_busy {
            return QString::from("Another connection is still in progress.");
        }
        let mut secret = passphrase.to_string().into_bytes();
        if secret.is_empty() {
            return QString::from("Type the drive's passphrase to unlock it.");
        }
        let cancel = gust_core::lister::CancelToken::new();
        self.as_mut().rust_mut().device_action_cancel = cancel.clone();
        self.place_op("device-unlock", dev.clone(), "Unlocking…".into(), move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
            expected = match Self::fresh_device(&expected, &cancel) {
                Ok(found) => found,
                Err(error) => { wipe(&mut secret); return error; }
            };
            let context = CallContext { cancel: &cancel, timeout: deadline.saturating_duration_since(std::time::Instant::now()) };
            let unlocked = if expected.is_internal() {
                gust_core::devices::unlock_internal(&expected.device().path, &secret, &cancel, deadline)
                    .map_err(|error| error.message())
            } else {
                block::unlock(&expected.device().path, &secret, &context).map_err(|error| {
                    if error.error.code == ErrorCode::Authentication {
                        "That passphrase did not unlock the drive.".into()
                    } else {
                        error.to_string()
                    }
                })
            };
            wipe(&mut secret);
            let cleartext = match unlocked {
                Ok(cleartext) => cleartext,
                Err(error) if error.starts_with("That passphrase") => {
                    return PlaceOutcome::Then(Box::new(move |mut model| {
                        model.as_mut().rust_mut().unlock_device = Some(expected);
                        model.as_mut().place_done(
                            QString::from("device-unlock"), QString::from(&dev), QString::from(&error),
                        );
                    }));
                }
                Err(error) => return PlaceOutcome::Failed(error),
            };
            let bound = observe_sidebar(&cancel).and_then(|rows| {
                match bind_cleartext_after_unlock(&expected, &rows, &cleartext) {
                    DeviceRevalidation::Same(bound) => Some(bound),
                    _ => None,
                }
            });
            match bound {
                Some(bound) => Self::mount_and_open(&bound, &cancel, deadline),
                None => PlaceOutcome::Failed("The drive was unlocked, but its contents could not be verified. Choose it again.".into()),
            }
        });
        QString::default()
    }

    fn device_unmount(mut self: Pin<&mut Self>, path: QString, revision: u32) -> QString {
        use gust_remote::{block, helper::CallContext};
        let dev = path.to_string();
        let Some(expected) = Self::device_selection(&dev, revision) else {
            return QString::from("The device list changed. Choose the drive again.");
        };
        if self.as_ref().job.is_some() || self.as_ref().trash_busy || self.as_ref().place_busy {
            return QString::from("Another operation is still running.");
        }
        let cancel = gust_core::lister::CancelToken::new();
        self.as_mut().rust_mut().device_action_cancel = cancel.clone();
        self.place_op(
            "device-eject",
            dev.clone(),
            "Ejecting…".into(),
            move || {
                let found = match Self::fresh_device(&expected, &cancel) {
                    Ok(found) => found,
                    Err(error) => return error,
                };
                PlaceOutcome::Then(Box::new(move |mut model| {
                    if model.as_ref().job.is_some() || model.as_ref().trash_busy {
                        model.as_mut().place_done(
                            QString::from("device-eject"),
                            QString::from(&dev),
                            QString::from("Another operation is still running."),
                        );
                        return;
                    }
                    if let Some(mp) = &found.device().mount_point {
                        model.as_mut().leave_if_inside(mp);
                    }
                    model.place_op("device-eject", dev, "Ejecting…".into(), move || {
                        let fresh = match Self::fresh_device(&found, &cancel) {
                            Ok(fresh) => fresh,
                            Err(error) => return error,
                        };
                        let deadline =
                            std::time::Instant::now() + std::time::Duration::from_secs(30);
                        let context = || CallContext {
                            cancel: &cancel,
                            timeout: deadline.saturating_duration_since(std::time::Instant::now()),
                        };
                        let d = fresh.device();
                        if d.mount_point.is_some() {
                            if let Err(error) = block::unmount(d.mount_target(), &context()) {
                                return PlaceOutcome::Failed(error.to_string());
                            }
                        }
                        if d.encrypted && !d.is_locked() {
                            let after = match Self::fresh_device(&fresh, &cancel) {
                                Ok(after) => after,
                                Err(error) => return error,
                            };
                            if let Err(error) = block::lock(&after.device().path, &context()) {
                                return PlaceOutcome::Failed(error.to_string());
                            }
                        }
                        PlaceOutcome::Done("Drive ejected".into())
                    });
                }))
            },
        );
        QString::default()
    }

    fn cloud_suggestions(&self) -> QString {
        let remotes = match gust_remote::cloud::list_remotes(None) {
            Ok(r) => r,
            // Cloud storage is optional, so a missing or locked rclone is not
            // an error to shout about — but it must still SAY SO. Returning
            // an empty list made "rclone is not installed" look exactly like
            // "you have no cloud storage", which is how a user ends up
            // wondering why a documented feature does nothing (plan §8).
            Err(e) => {
                return QString::from(format!(
                    r#"[{{"unavailable":true,"why":{}}}]"#,
                    Self::json_str(&e.message())
                ))
            }
        };
        let mut out = String::from("[");
        for (i, r) in remotes.iter().take(50).enumerate() {
            if i > 0 {
                out.push(',');
            }
            let connected = Self::cloud_mount_point(&r.name)
                .map(|p| gust_remote::mount::is_mounted(&p))
                .unwrap_or(false);
            out.push_str(&format!(
                r#"{{"name":{},"backend":{},"connected":{}}}"#,
                Self::json_str(&r.name),
                Self::json_str(&r.backend),
                connected
            ));
        }
        out.push(']');
        QString::from(out)
    }

    fn cloud_connect(mut self: Pin<&mut Self>, name: QString) -> QString {
        let name = name.to_string();
        let Some(mp) = Self::cloud_mount_point(&name) else {
            return QString::from("That name cannot be used for a place.");
        };
        let rc_bind = Self::cloud_rc_addr(&name);
        let sock = Self::cloud_rc_socket(&name);
        let label = name.clone();
        self.as_mut().place_op("cloud-connect", name.clone(), format!("Connecting to {name}…"), move || {
            // The same worker call checks both helper and remote availability.
            match gust_remote::cloud::list_remotes(None) {
                Ok(remotes) if remotes.iter().any(|r| r.name == name) => {}
                Ok(_) => {
                    return PlaceOutcome::Failed(
                        gust_remote::cloud::CloudError::NoSuchRemote(name).message(),
                    )
                }
                Err(e) => return PlaceOutcome::Failed(e.message()),
            }
            if gust_remote::mount::is_mounted(&mp) {
                return PlaceOutcome::Open { path: mp, status: String::new() };
            }
            // Never mount over files left in the folder: they are set aside
            // first, and the user is told where.
            let recovered = match gust_remote::mount::prepare_mount_point(&mp, &name) {
                Ok(r) => r,
                Err(e) => return PlaceOutcome::Failed(e.message()),
            };
            if let Some(sock) = &sock {
                if let Some(dir) = sock.parent() {
                    use std::os::unix::fs::DirBuilderExt;
                    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
                }
                // A socket left by a crashed mount would make rclone refuse
                // to bind. It is ours by path and never user data.
                let _ = std::fs::remove_file(sock);
            }
            let cache = mp.parent().map(|p| p.join(".cache")).unwrap_or_default();
            let _ = std::fs::create_dir_all(&cache);

            // --vfs-cache-mode writes is what makes "cached" and "uploaded"
            // different moments; Gust reports the difference rather than
            // hiding it. No credential is passed here — rclone reads its
            // own config.
            let ctx = gust_remote::helper::CallContext {
                cancel: &gust_core::lister::CancelToken::new(),
                timeout: std::time::Duration::from_secs(15),
            };
            let deadline = std::time::Instant::now() + ctx.timeout;
            let spawned = gust_remote::mount::mount_command("rclone", &ctx)
                .arg("mount")
                .arg(format!("{name}:"))
                .arg(&mp)
                .arg("--vfs-cache-mode")
                .arg("writes")
                .arg("--cache-dir")
                .arg(&cache)
                .arg("--rc")
                .arg("--rc-addr")
                .arg(&rc_bind)
                // Safe ONLY because the address is a socket in a 0700
                // runtime directory; never with a TCP address.
                .arg("--rc-no-auth")
                // NOT --daemon: its readiness handshake reports "daemon
                // exited with error code 1" over a mount that came up
                // perfectly. The mount point itself is the only trustworthy
                // signal.
                .env("RCLONE_ASK_PASSWORD", "false")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
            let mut child = match spawned {
                Ok(c) => c,
                Err(e) => {
                    let _ = std::fs::remove_dir(&mp);
                    return PlaceOutcome::Failed(format!("Could not start rclone: {e}"));
                }
            };
            // A mount appears asynchronously. Check the kernel's mount table
            // frequently during startup, and report a child exit right away.
            loop {
                if gust_remote::mount::is_mounted(&mp) {
                    // Reap the child from a detached thread so it never
                    // becomes a zombie when it eventually exits.
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                    return Self::opened(mp, format!("Connected to {label}"), &label, recovered);
                }
                if let Ok(Some(status)) = child.try_wait() {
                    let _ = std::fs::remove_dir(&mp);
                    return PlaceOutcome::Failed(format!(
                        "Could not connect to {name}: rclone stopped ({status}). Check it with: rclone lsd {name}:"
                    ));
                }
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    break;
                }
                std::thread::sleep(remaining.min(std::time::Duration::from_millis(20)));
            }
            // Still nothing: leave nothing running behind.
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir(&mp);
            PlaceOutcome::Failed(format!("{name} did not finish connecting."))
        });
        QString::default()
    }

    fn cloud_disconnect(self: Pin<&mut Self>, name: QString, force: bool) -> QString {
        let name = name.to_string();
        let Some(mp) = Self::cloud_mount_point(&name) else {
            return QString::from("That name cannot be used for a place.");
        };
        let rc = Self::cloud_rc_addr(&name);
        let label = name.clone();
        self.place_op(
            "cloud-disconnect",
            name.clone(),
            format!("Disconnecting {name}…"),
            move || {
                if !gust_remote::mount::is_mounted(&mp) {
                    return PlaceOutcome::Failed(format!("{name} is not connected."));
                }
                // Never lazy-unmount a dirty mount (plan §9). Ask first, and say
                // how much work is outstanding.
                //
                // A query that did not answer is NOT an empty queue: unknown
                // state is refused, not assumed safe (gust_remote::disconnect).
                if !force {
                    let report = match gust_remote::cloud::vfs_pending(
                        &rc,
                        std::time::Duration::from_secs(3),
                    ) {
                        Ok(p) => gust_remote::disconnect::PendingReport::Known {
                            queued: p.queued,
                            in_progress: p.in_progress,
                            errored: p.errored,
                        },
                        Err(e) => gust_remote::disconnect::PendingReport::Unknown(e.message()),
                    };
                    let guard = Self::cloud_tracker().lock();
                    let tracker = guard.as_ref().ok().map(|g| &**g);
                    match gust_remote::disconnect::verdict_for(
                        &name,
                        &report,
                        tracker,
                        Some(&mp),
                        false,
                    ) {
                        gust_remote::disconnect::DisconnectVerdict::Safe => {}
                        // Answerable: the user may choose to go ahead.
                        gust_remote::disconnect::DisconnectVerdict::Ask(msg) => {
                            return PlaceOutcome::Failed(format!("ASK:{msg}"));
                        }
                        // Not a yes/no question: offering a button that can only
                        // lose data is worse than refusing (DESIGN §6.8).
                        gust_remote::disconnect::DisconnectVerdict::Refuse(msg) => {
                            return PlaceOutcome::Failed(msg);
                        }
                    }
                }
                PlaceOutcome::Then(Box::new(move |mut model| {
                    // If the user is inside the mount, leave before pulling it.
                    model.as_mut().leave_if_inside(&mp);
                    model.place_op(
                        "cloud-disconnect",
                        label.clone(),
                        format!("Disconnecting {label}…"),
                        move || {
                            // Navigating away is not instant: the listing worker can
                            // still hold the directory open for a moment, and
                            // fusermount3 then reports "busy" for a mount nobody is
                            // really using.
                            let mut last = String::new();
                            for attempt in 0..8 {
                                if attempt > 0 {
                                    std::thread::sleep(std::time::Duration::from_millis(400));
                                }
                                match std::process::Command::new("fusermount3")
                                    .arg("-u")
                                    .arg(&mp)
                                    .output()
                                {
                                    Ok(o) if o.status.success() => {
                                        // Only a directory Gust created, under the runtime dir.
                                        let _ = std::fs::remove_dir(&mp);
                                        return PlaceOutcome::Done(format!("Disconnected {label}"));
                                    }
                                    Ok(o) => {
                                        last = String::from_utf8_lossy(&o.stderr).trim().to_string()
                                    }
                                    Err(e) => last = e.to_string(),
                                }
                            }
                            // Never lazy-unmount to paper over this (plan §9).
                            PlaceOutcome::Failed(format!(
                        "Could not disconnect {label}: {last}. Close what uses it and try again."
                    ))
                        },
                    );
                }))
            },
        );
        QString::default()
    }

    fn cloud_pending_notice(&self) -> QString {
        // Which cloud mount, if any, is this location inside?
        let Some(name) = self.cloud_remote_here() else {
            return QString::default();
        };
        let rc = Self::cloud_rc_addr(&name);
        let Ok(p) = gust_remote::cloud::vfs_pending(&rc, std::time::Duration::from_secs(2)) else {
            return QString::default();
        };
        if p.errored > 0 {
            return QString::from(format!(
                "{} file{} failed to upload and {} still only on this computer.",
                p.errored,
                if p.errored == 1 { "" } else { "s" },
                if p.errored == 1 { "is" } else { "are" }
            ));
        }
        if p.has_pending() {
            let n = p.queued + p.in_progress;
            return QString::from(format!(
                "{n} file{} not uploaded yet.",
                if n == 1 { "" } else { "s" }
            ));
        }
        // Deliberately says nothing here. An empty queue is not a receipt,
        // so it must never be turned into "everything is uploaded".
        QString::default()
    }

    fn cloud_confirm_uploaded(&self, name: QString) -> bool {
        let file = name.to_string();
        let Some(remote) = self.cloud_remote_here() else {
            return false;
        };
        let Some(mp) = Self::cloud_mount_point(&remote) else {
            return false;
        };
        let here = std::path::PathBuf::from(self.location.to_string());
        let local = here.join(&file);
        let Ok(size) = std::fs::metadata(&local).map(|m| m.len()) else {
            return false;
        };
        let Ok(rel) = gust_remote::cloud::relative_to_mount(&mp, &here) else {
            return false;
        };
        let subdir = rel.to_string_lossy().to_string();
        match gust_remote::cloud::backend_listing(&remote, &subdir, None) {
            Ok(entries) => {
                let ok = gust_remote::cloud::confirmed_on_backend(&entries, &file, size);
                if ok {
                    // The backend has this object at this size: the file is
                    // no longer work that exists only on this computer, so it
                    // must stop blocking a disconnect.
                    if let Ok(mut t) = Self::cloud_tracker().lock() {
                        t.set(&local, gust_remote::upload::UploadState::Confirmed, None);
                    }
                }
                ok
            }
            Err(_) => false,
        }
    }

    /// The cloud remote whose mount contains the current location, if any.
    fn cloud_remote_here(&self) -> Option<String> {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("TMPDIR").map(std::path::PathBuf::from))
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
            .join("gust")
            .join("cloud");
        let here = std::path::PathBuf::from(self.location.to_string());
        let rest = here.strip_prefix(&base).ok()?;
        rest.components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
    }

    fn open_ssh_check(&self) {
        if self.connect_cancel.is_cancelled() {
            return;
        }
        let Some(url) = self.ssh_check_url.clone() else {
            return;
        };
        let Some(thread) = self.qt_thread_handle() else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("gust-open-login".into())
            .spawn(move || {
                if crate::portal::open_uri(&url).is_err() {
                    let _ = thread.queue(move |mut model| {
                        if model.as_ref().ssh_check_url.as_deref() == Some(&url) {
                            model.as_mut().set_status(QString::from(
                                "The desktop could not open the login page.",
                            ));
                        }
                    });
                }
            });
    }

    fn mount_from_connect(
        spec: &gust_remote::mount::RemoteSpec,
        path: &Path,
        cancel: &CancelToken,
        confirm: &mut dyn FnMut(&str),
    ) -> PlaceOutcome {
        use gust_remote::mount::{mount_with_confirmation, MountError};
        let ctx = gust_remote::helper::CallContext {
            cancel,
            timeout: std::time::Duration::from_secs(20),
        };
        match mount_with_confirmation(spec, path, &ctx, confirm) {
            Ok(rec) => Self::opened(
                path.to_owned(),
                format!("Connected to {}", spec.alias),
                &spec.alias,
                rec,
            ),
            Err(MountError::Other(_)) => PlaceOutcome::Failed("The SSH connection failed.".into()),
            Err(e) => PlaceOutcome::Failed(e.message()),
        }
    }

    fn ssh_confirmation(&self, cancel: CancelToken) -> impl FnMut(&str) + Send + 'static {
        let thread = self.qt_thread_handle();
        move |url| {
            let Some(thread) = &thread else { return };
            let url = url.to_owned();
            let cancel = cancel.clone();
            let _ = thread.queue(move |mut model| {
                if !cancel.is_cancelled() {
                    model.as_mut().rust_mut().ssh_check_url = Some(url);
                    model.as_mut().ssh_check_required();
                }
            });
        }
    }

    /// Connect a remote place, then browse it.
    ///
    /// Returns "" on success or a sentence explaining what went wrong.
    fn remote_connect(mut self: Pin<&mut Self>, alias: QString) -> QString {
        let alias = alias.to_string();
        let Some(cfg) = gust_remote::ssh_config::user_config_path() else {
            return QString::from("No SSH configuration found.");
        };
        let Some(mp) = gust_remote::mount::mount_point_for(&alias) else {
            return QString::from("That name cannot be used for a place.");
        };
        let cancel = self.as_mut().begin_connect_work();
        let mut confirm = self.as_ref().ssh_confirmation(cancel.clone());
        self.place_op(
            "remote-connect",
            alias.clone(),
            format!("Connecting to {alias}…"),
            move || {
                let hosts = gust_remote::ssh_config::parse_ssh_config(&cfg);
                let Some(h) = hosts.iter().find(|h| h.alias == alias) else {
                    return PlaceOutcome::Failed(format!("No saved computer called \"{alias}\"."));
                };
                if gust_remote::mount::is_mounted(&mp) {
                    return PlaceOutcome::Open {
                        path: mp,
                        status: String::new(),
                    };
                }
                let mut spec = gust_remote::mount::RemoteSpec::new(
                    &alias,
                    h.hostname.clone().unwrap_or_else(|| alias.clone()),
                );
                spec.user = h.user.clone();
                spec.port = h.port;
                spec.config_file = Some(cfg);
                // The alias names a whole Host block: identity, known_hosts,
                // port, proxy. Use it verbatim, or all of that is dropped.
                spec.use_alias_as_target = true;
                // Where the place opens. Without an explicit folder a connection
                // lands in the login directory, which is that account's home.
                spec.remote_path = h.remote_path.clone();
                Self::mount_from_connect(&spec, &mp, &cancel, &mut confirm)
            },
        );
        QString::default()
    }

    fn remote_disconnect(mut self: Pin<&mut Self>, alias: QString) -> QString {
        let alias = alias.to_string();
        let Some(mp) = gust_remote::mount::mount_point_for(&alias) else {
            return QString::from("That name cannot be used for a place.");
        };
        // Leaving the folder first: unmounting what is on screen is how a
        // listing worker ends up reading a filesystem that just vanished.
        self.as_mut().leave_if_inside(&mp);
        self.place_op(
            "remote-disconnect",
            alias.clone(),
            format!("Disconnecting {alias}…"),
            move || match gust_remote::mount::unmount(&mp) {
                Ok(()) => PlaceOutcome::Done(format!("Disconnected from {alias}")),
                Err(e) => PlaceOutcome::Failed(e.message()),
            },
        );
        QString::default()
    }

    // --- every connectable place (DESIGN §6.4.1) --------------------------

    fn request_sharing(mut self: Pin<&mut Self>) {
        if self.sharing_checking || self.sharing_busy {
            return;
        }
        let Some(thread) = self.qt_thread_handle() else {
            return;
        };
        let home = PathBuf::from(self.home_path.to_string());
        self.as_mut().set_sharing_checking(true);
        let spawned = std::thread::Builder::new().name("gust-sharing-state".into()).spawn(move || {
            let snapshot = std::panic::catch_unwind(|| {
                let cancel = CancelToken::new();
                let snapshot = gust_remote::sharing::snapshot(&home, &gust_remote::helper::CallContext {
                    cancel: &cancel, timeout: gust_remote::sharing::discovery_timeout(),
                });
                serde_json::to_string(&snapshot).unwrap_or_default()
            }).unwrap_or_else(|_| r#"{"send_error":"Sharing could not be checked. Check again.","drive_error":"Sharing could not be checked. Check again."}"#.into());
            let _ = thread.queue(move |mut model| {
                model.as_mut().set_sharing_json(QString::from(&snapshot));
                model.as_mut().set_sharing_checking(false);
            });
        });
        if spawned.is_err() {
            self.as_mut().set_sharing_checking(false);
            self.as_mut().set_sharing_json(QString::from(r#"{"send_error":"Could not start checking sharing. Check again.","drive_error":"Could not start checking sharing. Check again."}"#));
        }
    }

    fn prepare_device_send(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if self.sharing_busy {
            return QString::default();
        }
        self.as_mut().set_cursor_if_no_selection(row);
        let paths = self.target_paths();
        let description = if paths.len() == 1 {
            gust_core::location::escape_for_display(paths[0].file_name().unwrap_or_default())
        } else {
            format!("{} selected items", paths.len())
        };
        self.as_mut().rust_mut().sharing_work.prepared = paths;
        QString::from(&description)
    }

    fn device_folder(&self, row: i32) -> QString {
        let path = if row < 0 {
            self.key.as_path().map(Path::to_path_buf)
        } else {
            self.path_of_row(row)
        };
        let descriptor = path.as_ref().and_then(|p| gust_core::location::PathToken::from_path(p)).map(|p|
            serde_json::json!({"path": gust_core::location::escape_for_display(p.as_path().as_os_str()), "token": p.to_token()}))
            .unwrap_or_else(|| serde_json::json!({"path": "This location cannot be shared", "token": ""}));
        QString::from(&descriptor.to_string())
    }

    fn cancel_device_share(self: Pin<&mut Self>) {
        self.sharing_work.cancel.cancel();
    }

    fn device_share(mut self: Pin<&mut Self>, action: QString, value: QString) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if self.sharing_busy || self.sharing_checking {
            return QString::from("Wait for the current sharing action to finish.");
        }
        let action = action.to_string();
        if !matches!(
            action.as_str(),
            "send" | "receive" | "publish" | "unpublish"
        ) {
            return QString::from("That sharing action is unsupported.");
        }
        let Some(thread) = self.qt_thread_handle() else {
            return QString::from("Sharing is not ready.");
        };
        let home = PathBuf::from(self.home_path.to_string());
        let paths = self.sharing_work.prepared.clone();
        if action == "send" && paths.is_empty() {
            return QString::from("Select local files to send first.");
        }
        let value = value.to_string();
        let folder = if action == "publish" || action == "unpublish" {
            let Some(token) = gust_core::location::PathToken::parse(&value) else {
                return QString::from("That folder identity is invalid. Choose the folder again.");
            };
            if token.as_path().to_str().is_none() {
                return QString::from("Taildrive needs a UTF-8 folder path");
            }
            Some(token.as_path().to_path_buf())
        } else {
            None
        };
        let cancel = CancelToken::new();
        self.as_mut().rust_mut().sharing_work.cancel = cancel.clone();
        self.as_mut().rust_mut().sharing_work.active_paths = if action == "send" {
            paths.clone()
        } else if action == "publish" {
            folder.iter().cloned().collect()
        } else {
            Vec::new()
        };
        self.as_mut().set_sharing_busy(true);
        let spawned = std::thread::Builder::new().name("gust-device-sharing".into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<(String, PathBuf), String> {
                use gust_remote::{helper::CallContext, sharing};
                let ctx = CallContext { cancel: &cancel, timeout: std::time::Duration::from_secs(30 * 60) };
                match action.as_str() {
                    "send" => {
                        sharing::eligible_target(&value, &CallContext { cancel: &cancel, timeout: std::time::Duration::from_secs(5) }).map_err(|e| e.message)?;
                        match gust_remote::send::taildrop(&value, &paths, &ctx) {
                            Ok(receipt) => Ok((format!("{} file(s) sent. Open Tailscale on the device to save them.", receipt.accepted_files), PathBuf::new())),
                            Err(failure) => Err(format!("{} {} file(s) were already accepted. {}", failure.error.message,
                                failure.accepted_files, if failure.delivery_uncertain { "Others may also have arrived." } else { "Your originals stay here." })),
                        }
                    }
                    "receive" => {
                        let received = sharing::receive(&home, &ctx).map_err(|e| e.message)?;
                        Ok((if received.files == 0 { "No files waiting. On the device: Share → Tailscale → this computer.".into() }
                            else { format!("{} file(s) received in Gust Inbox.", received.files) }, received.path))
                    }
                    "publish" => {
                        let path = folder.as_ref().ok_or("No folder was selected.")?;
                        sharing::publish(&home, path, &CallContext { cancel: &cancel, timeout: std::time::Duration::from_secs(15) }).map_err(|e| e.message)?;
                        Ok(("Devices can open this folder now.".into(), path.clone()))
                    }
                    "unpublish" => {
                        let path = folder.as_ref().and_then(|p| p.to_str()).ok_or("No folder was selected.")?;
                        sharing::unpublish(path, &CallContext { cancel: &cancel, timeout: std::time::Duration::from_secs(15) }).map_err(|e| e.message)?;
                        Ok(("Devices can no longer open this folder.".into(), PathBuf::new()))
                    }
                    _ => unreachable!(),
                }
            })).unwrap_or_else(|_| Err("Sharing stopped unexpectedly. Some files may have arrived.".into()));
            let _ = thread.queue(move |mut model| {
                model.as_mut().rust_mut().sharing_work.active_paths.clear();
                model.as_mut().set_sharing_busy(false);
                let (success, message, path) = match result {
                    Ok((message, path)) => (true, message, path),
                    Err(message) => (false, message, PathBuf::new()),
                };
                model.as_mut().sharing_done(QString::from(&action), success, QString::from(&message), QString::from(path.to_string_lossy().as_ref()));
                model.as_mut().request_sharing();
            });
        });
        if spawned.is_err() {
            self.as_mut().rust_mut().sharing_work.active_paths.clear();
            self.as_mut().set_sharing_busy(false);
            return QString::from("Could not start sharing.");
        }
        QString::default()
    }

    fn request_places(mut self: Pin<&mut Self>) {
        if self.as_ref().places_refreshing {
            self.as_mut().rust_mut().places_again = true;
            return;
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        self.as_mut().rust_mut().places_refreshing = true;
        let spawned = std::thread::Builder::new()
            .name("gust-places".into())
            .spawn(move || {
                let json = Self::places_snapshot();
                let _ = thread.queue(move |mut model| {
                    model.as_mut().rust_mut().places_refreshing = false;
                    let again = std::mem::take(&mut model.as_mut().rust_mut().places_again);
                    model.as_mut().set_places_json(QString::from(&json));
                    if again {
                        model.as_mut().request_places();
                    }
                });
            });
        if spawned.is_err() {
            self.as_mut().rust_mut().places_refreshing = false;
            self.as_mut().rust_mut().places_again = false;
        }
    }

    /// SSH hosts, Tailscale devices and cloud remotes, with their state.
    /// Runs on a worker. Every source here is local: a config file, the
    /// local tailscaled socket, rclone's config. No device is contacted
    /// except mounted places, each probed by a killable child.
    fn places_snapshot() -> String {
        use gust_remote::{computers, mount, ssh_config, tailscale};
        use std::sync::{Mutex, OnceLock};
        static PEERS: OnceLock<Mutex<tailscale::PeerCache>> = OnceLock::new();
        static KEYS: OnceLock<Mutex<computers::TrustedKeyCache>> = OnceLock::new();
        let current = tailscale::peers(std::time::Duration::from_secs(3));
        let snapshot = PEERS
            .get_or_init(|| Mutex::new(tailscale::PeerCache::default()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .update(current);
        let local_user = std::env::var("USER").unwrap_or_default();
        let local_user = if tailscale::safe_user(&local_user) {
            local_user
        } else {
            String::new()
        };
        let hosts = ssh_config::user_config_path()
            .map(|p| ssh_config::parse_ssh_config(&p))
            .unwrap_or_default();
        let mut routes = Vec::new();
        for h in hosts.iter().take(50) {
            let explicit: Vec<_> = h
                .hostname
                .as_ref()
                .filter(|host| tailscale::safe_target(host))
                .map(|host| computers::HostEndpoint {
                    host: host.clone(),
                    port: h.port.unwrap_or(22),
                })
                .into_iter()
                .collect();
            // Saved aliases are executed with -F, exactly as before this feature;
            // their system-wide config is not part of that existing execution path.
            let certain = h.identity_certain && !h.has_proxy;
            let policy = computers::route_policy(
                &explicit,
                &snapshot.peers,
                snapshot.available,
                certain,
                h.has_proxy,
            );
            routes.push(computers::IdentifiedRoute {
                route: computers::ComputerRoute {
                    kind: computers::RouteKind::Ssh,
                    name: h.alias.clone(),
                    target: h.alias.clone(),
                    detail: h.hostname.clone().unwrap_or_else(|| h.alias.clone()),
                    user: h.user.clone(),
                    path: mount::mount_point_for(&h.alias)
                        .map(|p| p.to_string_lossy().into_owned()),
                    port: h.port,
                    remote_path: h.remote_path.clone(),
                    connected: false,
                    lost: false,
                    online: policy.online,
                    available: true,
                    requires_tailnet: policy.requires_tailnet,
                    endpoint_ids: policy.endpoint_ids,
                },
                endpoints: if certain { explicit } else { Vec::new() },
                trusted_host_keys: Vec::new(),
            });
        }
        let users = tailscale::users_path();
        let mobile: Vec<_> = snapshot
            .peers
            .iter()
            .filter(|p| gust_remote::sharing::is_apple_mobile(&p.os))
            .map(|p| {
                serde_json::json!({"name": p.name, "target": p.target, "os": p.os,
                "online": p.online, "available": snapshot.available})
            })
            .collect();
        for peer in snapshot.peers.iter().take(200) {
            if gust_remote::sharing::is_apple_mobile(&peer.os) {
                continue;
            }
            let user = users
                .as_ref()
                .and_then(|p| tailscale::remembered_user(p, &peer.name))
                .unwrap_or_else(|| local_user.clone());
            let endpoints: Vec<_> = std::iter::once(peer.target.clone())
                .chain(peer.ips.clone())
                .chain(peer.dns_name.clone())
                .map(|host| computers::HostEndpoint { host, port: 22 })
                .collect();
            let policy = computers::route_policy(
                &endpoints,
                &snapshot.peers,
                snapshot.available,
                true,
                false,
            );
            routes.push(computers::IdentifiedRoute {
                route: computers::ComputerRoute {
                    kind: computers::RouteKind::Tailscale,
                    name: peer.name.clone(),
                    target: peer.target.clone(),
                    detail: peer.target.clone(),
                    user: Some(user),
                    path: tailscale::mount_point(&peer.name)
                        .map(|p| p.to_string_lossy().into_owned()),
                    port: None,
                    remote_path: None,
                    connected: false,
                    lost: false,
                    online: peer.online,
                    available: snapshot.available,
                    requires_tailnet: true,
                    endpoint_ids: policy.endpoint_ids,
                },
                endpoints,
                trusted_host_keys: Vec::new(),
            });
        }
        // Gather all local identity evidence BEFORE probing mounts. Cached results
        // remain stable when a dead filesystem consumes its separate probe budget.
        if let Some(kh) = tailscale::known_hosts_path() {
            let endpoints: Vec<_> = routes
                .iter()
                .flat_map(|r| r.endpoints.iter().cloned())
                .collect();
            let found = KEYS
                .get_or_init(|| Mutex::new(computers::TrustedKeyCache::default()))
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .lookup_batch(&kh, &endpoints, std::time::Duration::from_millis(750));
            let mut found = found.into_iter();
            for route in &mut routes {
                for _ in &route.endpoints {
                    for key in found.next().and_then(Result::ok).unwrap_or_default() {
                        if !route.trusted_host_keys.contains(&key) {
                            route.trusted_host_keys.push(key);
                        }
                    }
                }
            }
        }
        for input in &mut routes {
            let r = &mut input.route;
            if let Some(path) = r.path.as_ref().map(std::path::Path::new) {
                r.connected = mount::is_mounted(path);
                r.lost = r.connected
                    && ((r.kind == computers::RouteKind::Tailscale && !snapshot.available)
                        || !gust_core::stall::probe(path, std::time::Duration::from_millis(500))
                            .is_responsive());
                if r.connected && !r.lost {
                    r.online = true;
                }
            }
        }
        let ssh: Vec<_> = routes
            .iter()
            .filter(|r| r.route.kind == computers::RouteKind::Ssh)
            .map(|r| r.route.clone())
            .collect();
        let tail: Vec<_> = routes
            .iter()
            .filter(|r| r.route.kind == computers::RouteKind::Tailscale)
            .map(|r| {
                let mut value = serde_json::to_value(&r.route).unwrap_or_default();
                value["os"] = serde_json::json!(snapshot
                    .peers
                    .iter()
                    .find(|p| p.name == r.route.name)
                    .map(|p| p.os.as_str())
                    .unwrap_or(""));
                value
            })
            .collect();
        let (mut cloud, mut cloud_error) = (Vec::new(), String::new());
        match gust_remote::cloud::list_remotes(None) {
            Ok(remotes) => {
                for remote in remotes.iter().take(50) {
                    let path = Self::cloud_mount_point(&remote.name);
                    let connected = path.as_ref().is_some_and(|p| mount::is_mounted(p));
                    cloud.push(
                        serde_json::json!({"name": remote.name, "detail": remote.backend,
                    "connected": connected, "lost": false,
                    "path": path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()}),
                    );
                }
            }
            Err(error) => cloud_error = error.message(),
        }
        serde_json::json!({"computers": computers::group_computers(routes), "ssh": ssh, "tailnet": tail, "mobile": mobile,
            "tailnetError": snapshot.error, "cloud": cloud, "cloudError": cloud_error,
            "sshfs": mount::Backend::Sshfs.available(), "setup": gust_remote::setup::snapshot(),
            "localUser": local_user}).to_string()
    }

    /// Host keys shown to the user, by target: a "Trust and connect"
    /// records exactly these, never a fresh scan that could differ from
    /// what was on screen.
    fn pending_host_keys(
    ) -> &'static std::sync::Mutex<std::collections::HashMap<String, Vec<String>>> {
        use std::sync::{Mutex, OnceLock};
        static K: OnceLock<Mutex<std::collections::HashMap<String, Vec<String>>>> = OnceLock::new();
        K.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
    }

    fn tailnet_connect(
        mut self: Pin<&mut Self>,
        name: QString,
        target: QString,
        user: QString,
        trust: bool,
    ) -> QString {
        use gust_remote::{mount, tailscale};
        let (name, target, user) = (
            name.to_string(),
            target.to_string(),
            user.to_string().trim().to_string(),
        );
        let Some(mp) = tailscale::mount_point(&name) else {
            return QString::from("That name cannot be used for a place.");
        };
        if !tailscale::safe_target(&target) {
            return QString::from("That is not a usable address.");
        }
        if !tailscale::safe_user(&user) {
            return QString::from("That is not a usable login name.");
        }
        let Some(kh) = tailscale::known_hosts_path() else {
            return QString::from("No home folder to keep host keys in.");
        };
        let cancel = self.as_mut().begin_connect_work();
        let mut confirm = self.as_ref().ssh_confirmation(cancel.clone());
        self.place_op(
            "tailnet-connect",
            name.clone(),
            format!("Connecting to {name}…"),
            move || {
                if mount::is_mounted(&mp) {
                    return PlaceOutcome::Open { path: mp, status: String::new() };
                }
                if !mount::Backend::Sshfs.available() {
                    return PlaceOutcome::Failed(mount::MountError::ToolMissing("sshfs").message());
                }
                // A device whose SSH key is not on record: show its
                // fingerprint and let the user decide. Never trust silently,
                // never turn checking off.
                if !tailscale::host_known(&kh, &target) {
                    if trust {
                        let lines = Self::pending_host_keys()
                            .lock()
                            .ok()
                            .and_then(|mut m| m.remove(&target));
                        let Some(lines) = lines else {
                            return PlaceOutcome::Failed("Connect again to see the device's key.".into());
                        };
                        if let Err(e) = tailscale::trust_host_keys(&kh, &lines) {
                            return PlaceOutcome::Failed(format!("Could not record the key: {e}"));
                        }
                    } else {
                        return match tailscale::scan_host_keys(&target) {
                            Ok(keys) => {
                                if let Ok(mut m) = Self::pending_host_keys().lock() {
                                    m.insert(target.clone(), keys.lines);
                                }
                                let fps: Vec<String> =
                                    keys.fingerprints.iter().map(|f| Self::json_str(f)).collect();
                                PlaceOutcome::Failed(format!(
                                    r#"ASKKEY:{{"name":{},"target":{},"user":{},"fingerprints":[{}]}}"#,
                                    Self::json_str(&name),
                                    Self::json_str(&target),
                                    Self::json_str(&user),
                                    fps.join(",")
                                ))
                            }
                            Err(why) => PlaceOutcome::Failed(why),
                        };
                    }
                }
                if let Some(u) = tailscale::users_path() {
                    let _ = tailscale::remember_user(&u, &name, &user);
                }
                let mut spec = mount::RemoteSpec::new(&name, target.clone());
                spec.user = Some(user.clone());
                // The same file the key was checked against and recorded in.
                spec.known_hosts = Some(kh);
                Self::mount_from_connect(&spec, &mp, &cancel, &mut confirm)
            },
        );
        QString::default()
    }

    fn tailnet_disconnect(mut self: Pin<&mut Self>, name: QString) -> QString {
        let name = name.to_string();
        let Some(mp) = gust_remote::tailscale::mount_point(&name) else {
            return QString::from("That name cannot be used for a place.");
        };
        self.as_mut().leave_if_inside(&mp);
        self.place_op(
            "tailnet-disconnect",
            name.clone(),
            format!("Disconnecting {name}…"),
            move || match gust_remote::mount::unmount(&mp) {
                Ok(()) => PlaceOutcome::Done(format!("Disconnected from {name}")),
                Err(e) => PlaceOutcome::Failed(e.message()),
            },
        );
        QString::default()
    }

    fn find_start(self: Pin<&mut Self>, needle: QString) {
        self.start_search(needle, false);
    }

    fn grep_start(self: Pin<&mut Self>, needle: QString) {
        self.start_search(needle, true);
    }

    fn find_retry(self: Pin<&mut Self>) {
        let model = self.as_ref();
        if model.finding
            && !model.find_pending
            && !model.empty_reason.is_empty()
            && model
                .frame
                .all
                .search
                .is_some_and(|id| model.runtime.search_current(id))
        {
            let needle = model.find_needle.to_string();
            self.run_search(needle);
        }
    }

    /// The two searches share an origin, a return cursor and a cancellation
    /// boundary. Editing a query must never replace that cursor with a hit.
    fn start_search(mut self: Pin<&mut Self>, needle: QString, content: bool) {
        let needle = needle.to_string();
        if needle.trim().is_empty() {
            self.as_mut().find_clear();
            return;
        }
        if self.as_ref().key != self.as_ref().requested_key || !self.as_ref().settled {
            self.as_mut().set_status(QString::from(
                "This folder is still loading. Wait and search again.",
            ));
            return;
        }
        if self.as_ref().find_origin.is_none() {
            let key = self.as_ref().key.clone();
            let here = self
                .as_ref()
                .entry_at(self.as_ref().cursor)
                .map(|e| e.name.clone());
            self.as_mut().rust_mut().find_origin = Some(key);
            self.as_mut().rust_mut().find_return = here;
        }
        self.as_mut().set_find_content(content);
        self.as_mut().set_find_needle(QString::from(&needle));
        self.as_mut().set_finding(true);
        if !self.as_ref().filter.is_empty() {
            self.as_mut().set_filter(QString::default());
            self.as_mut().queue_projection(0);
        }
        self.run_search(needle);
    }

    fn run_search(mut self: Pin<&mut Self>, needle: String) {
        let content = self.as_ref().find_content;
        let mut scope = gust_core::search::SearchScope::recursive(self.as_ref().key.clone(), 8);
        scope.include_hidden = self.as_ref().show_hidden;
        self.as_mut().set_find_notice(QString::default());
        self.as_mut().set_find_pending(true);
        self.as_mut().set_status(QString::from("Searching…"));

        let cancel = CancelToken::new();
        self.as_mut().rust_mut().find_cancel = cancel.clone();
        let producer = self.as_ref().runtime.producer();
        let search = self
            .as_ref()
            .runtime
            .begin_search(self.as_ref().generation, cancel.clone());
        let worker = std::thread::Builder::new()
            .name(if content { "gust-grep" } else { "gust-find" }.into())
            .spawn(move || {
                let key = scope.root.clone();
                let published = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let (rows, notice) =
                        crate::search_work::collect(scope, needle, content, &cancel);
                    producer.find(rows, key.clone(), notice, search, &cancel)
                }));
                if !matches!(published, Ok(true)) && !cancel.is_cancelled() {
                    producer.search_failed(key, search, &cancel);
                }
            });
        if worker.is_err() {
            self.as_mut().find_clear();
            self.as_mut()
                .set_notice(QString::from("Could not start search. Try again."));
        }
    }

    fn hash_cancel(mut self: Pin<&mut Self>) {
        self.as_ref()
            .hash_cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.as_mut().set_peek_hash(QString::default());
    }

    fn hash_row(mut self: Pin<&mut Self>, row: i32) {
        self.as_mut().hash_cancel();
        let Some(path) = self.as_ref().path_of_row(row) else {
            return;
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.as_mut().rust_mut().hash_cancel = cancel.clone();
        self.as_mut().set_peek_hash(QString::from("…"));
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        std::thread::Builder::new()
            .name("gust-hash".into())
            .spawn(move || {
                let r = gust_core::hash::sha256_file(&path, &cancel);
                let text = match r {
                    Ok(Some(h)) => h,
                    Ok(None) => return,
                    Err(e) => format!("no hash: {e}"),
                };
                let _ = thread.queue(move |mut model| {
                    if !cancel.load(std::sync::atomic::Ordering::Relaxed) {
                        model.as_mut().set_peek_hash(QString::from(&text));
                    }
                });
            })
            .ok();
    }

    fn preview_neighbor(&self, row: i32, delta: i32) -> i32 {
        use gust_core::mime::{category_for_name, needs_trusted_launch, Category};
        let Some(current) = self.entry_at(row) else {
            return row;
        };
        if delta == 0 {
            return row;
        }
        let is_media = |entry: &Entry| {
            matches!(
                category_for_name(&entry.name),
                Category::Image | Category::Audio | Category::Video
            )
        };
        let media_only = is_media(current);
        let mut next = row + delta.signum();
        while let Some(entry) = self.entry_at(next) {
            if entry.kind == EntryKind::File
                && (!media_only || is_media(entry))
                && !needs_trusted_launch(&entry.name, entry.meta.map(|meta| meta.mode))
            {
                return next;
            }
            next += delta.signum();
        }
        row
    }

    fn peek_row(&self, row: i32) -> QString {
        let Some(entry) = self.entry_at(row).filter(|_| self.key.as_path().is_some()) else {
            return QString::from(r#"{"ok":false}"#);
        };
        let kind = if entry.kind == gust_core::EntryKind::Dir {
            "Folder"
        } else {
            "File"
        };
        QString::from(
            serde_json::json!({
                "ok": true,
                "loading": true,
                // QML evaluates bindings even on invisible preview controls.
                "facts": [],
                "noPreview": "",
                "name": gust_core::location::escape_for_display(&entry.name),
                "kind": kind,
                "visualExpected": Self::expects_visual(&entry.name),
            })
            .to_string(),
        )
    }

    fn request_peek_facts(self: Pin<&mut Self>) {
        let _ = self.start_peek_facts(Self::peek_json);
    }

    fn start_peek_facts(
        mut self: Pin<&mut Self>,
        read: impl FnOnce(&Path, Option<gust_core::dirsize::Sized>, bool) -> String + Send + 'static,
    ) -> Option<std::thread::JoinHandle<()>> {
        // Each read owns a ticket. Starting another read or switching files
        // invalidates it even if the old filesystem call is still blocked.
        let ticket = CancelToken::new();
        std::mem::replace(
            &mut self.as_mut().rust_mut().peek_facts_ticket,
            ticket.clone(),
        )
        .cancel();
        let path = self.as_ref().preview_target.clone()?;
        let key = self.as_ref().key.clone();
        let program_available = self.as_ref().preview_path().is_some();
        let contents = path.file_name().and_then(|name| self.dir_sizes.get(name));
        let thread = self.qt_thread_handle()?;
        self.as_mut().set_peek_facts(QString::default());
        std::thread::Builder::new()
            .name("gust-peek-facts".into())
            .spawn(move || {
                if ticket.is_cancelled() {
                    return;
                }
                let json = read(&path, contents, program_available);
                let _ = thread.queue(move |mut model| {
                    if !ticket.is_cancelled()
                        && model.as_ref().key == key
                        && model.as_ref().preview_target.as_ref() == Some(&path)
                    {
                        model.as_mut().set_peek_facts(QString::from(json));
                    }
                });
            })
            .inspect_err(|_| {
                self.as_mut()
                    .set_peek_facts(QString::from(r#"{"ok":false}"#))
            })
            .ok()
    }

    fn preview_track(mut self: Pin<&mut Self>, row: i32) {
        let target = self.as_ref().path_of_row(row);
        let mut model = self.as_mut().rust_mut();
        if target != model.preview_target {
            model.peek_visual_cancel.cancel();
            model.peek_facts_ticket.cancel();
        }
        model.preview_target = target;
    }

    /// The tracked file, if it is still directly in the folder shown.
    fn preview_path(&self) -> Option<PathBuf> {
        let target = self.preview_target.as_ref()?;
        let folder = self.key.as_path()?;
        (target.parent() == Some(folder)).then(|| target.clone())
    }

    fn preview_row(&self) -> i32 {
        let Some(name) = self
            .preview_path()
            .and_then(|p| p.file_name().map(|n| n.to_owned()))
        else {
            return -1;
        };
        self.visible_entries()
            .iter()
            .position(|e| e.name.as_os_str() == name.as_os_str())
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(-1)
    }

    fn peek_json(
        path: &Path,
        contents: Option<gust_core::dirsize::Sized>,
        program_available: bool,
    ) -> String {
        let p = gust_core::peek::peek(path);
        let mut lines = String::from("[");
        for (i, l) in p.text.iter().enumerate() {
            if i > 0 {
                lines.push(',');
            }
            lines.push_str(&Self::json_str(l).to_string());
        }
        lines.push(']');
        // Properties: facts about the item, from lstat only.
        let mut facts: Vec<String> = gust_core::properties::describe(path)
            .into_iter()
            .map(|f| format!("[{},{}]", Self::json_str(f.label), Self::json_str(&f.value)))
            .collect();
        // A folder's size is its contents', once measured in the background.
        if let Some(d) = contents.filter(has_folder_total) {
            let n = if d.files == 1 {
                "1 file".to_string()
            } else {
                format!("{} files", d.files)
            };
            let v = if d.complete {
                format!("{} ({n})", human_size(d.bytes))
            } else {
                format!(
                    "at least {} ({n}; some could not be read)",
                    human_size(d.bytes)
                )
            };
            facts.insert(0, format!("[\"Contents\",{}]", Self::json_str(&v)));
        }
        let program = if program_available {
            Self::program_state_at(path).to_string()
        } else {
            String::new()
        };
        format!(
            r#"{{"ok":true,"facts":[{}],"name":{},"kind":{},"kindWords":{},"size":{},"sizeText":{},"mode":{},"lines":{},"truncated":{},"noPreview":{},"visualExpected":{},"program":{}}}"#,
            facts.join(","),
            Self::json_str(&p.name),
            Self::json_str(p.kind.label()),
            Self::json_str(&p.kind_words),
            p.size,
            Self::json_str(&human_size(p.size)),
            Self::json_str(&p.mode_line),
            lines,
            p.truncated,
            Self::json_str(p.no_preview_reason.as_deref().unwrap_or("")),
            path.file_name().is_some_and(Self::expects_visual),
            Self::json_str(&program),
        )
    }

    fn stop_search(mut self: Pin<&mut Self>) {
        self.as_ref().find_cancel.cancel();
        self.as_mut().rust_mut().find_origin = None;
        self.as_mut().rust_mut().find_return = None;
        self.as_mut().set_finding(false);
        self.as_mut().set_find_pending(false);
        self.as_mut().set_find_needle(QString::default());
        self.as_mut().set_find_content(false);
        self.as_mut().set_find_notice(QString::default());
    }

    /// Results are a view over the origin. Reload it to include deferred
    /// filesystem changes and restore the row that was current before Find.
    fn find_clear(mut self: Pin<&mut Self>) {
        if !self.as_ref().finding {
            return;
        }
        let focus = self.as_mut().rust_mut().find_return.take();
        if let Some(name) = focus {
            self.as_mut().focus_on_name(name);
        }
        self.as_mut().stop_search();
        self.as_mut().reload_current(0);
    }

    /// Record an explicit view choice and persist it.
    ///
    /// Only ever called for a choice the user actually made. A suggestion
    /// must not reach this, or it would harden into a stored decision.
    fn remember_view(mut self: Pin<&mut Self>, view: &QString) {
        let Some(mode) = gust_core::views::ViewMode::parse(&view.to_string()) else {
            return;
        };
        let key = self.as_ref().key.clone();
        if admin_session() || chooser_session() {
            return;
        }
        if crate::preferences::process()
            .admit(crate::preferences::Mutation::View(key, mode))
            .is_err()
        {
            self.as_mut().publish_preferences();
        }
    }

    /// What view should this location use?
    ///
    /// A remembered explicit choice always wins. Otherwise a suggestion, if
    /// this is a location we recognise. An empty string means Gust has no
    /// opinion and the caller keeps whatever it is showing.
    fn view_for_here(&self) -> QString {
        let snapshot = crate::preferences::process().snapshot();
        if let Some(v) = snapshot.views.get(&self.key) {
            return QString::from(v.as_str());
        }
        if self
            .key
            .as_path()
            .is_some_and(|path| snapshot.integration.pictures.as_deref() == Some(path))
        {
            return QString::from("grid");
        }
        QString::default()
    }

    /// QML owns whether this view displays thumbnails. A finishing helper
    /// remains counted after cancellation, so scrolling cannot multiply it.
    fn request_thumbnails(mut self: Pin<&mut Self>, enabled: bool) {
        self.as_mut().rust_mut().thumbs_wanted = enabled;
        if enabled {
            self.as_mut().start_thumbnails();
        } else {
            self.as_mut().rust_mut().thumb_cancel.cancel();
            self.as_mut().rust_mut().thumb_work.stop();
        }
    }

    /// Hand one finished thumbnail to the model, on the GUI thread.
    ///
    /// Tagged with the generation it was requested for, so a thumbnail that
    /// finishes after the user has navigated away is dropped rather than
    /// painted over the new folder's tiles.
    /// Measure every sub-folder on screen on ONE worker, smallest work
    /// first by position, publishing each row as it finishes.
    ///
    /// Local folders only: a network mount's size means walking the whole
    /// remote tree, and a stalled one would hold the worker forever. Already
    /// measured folders are kept across live refreshes, so a file appearing
    /// here does not re-walk every sibling.
    fn start_dir_sizes(mut self: Pin<&mut Self>) {
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return;
        };
        if self.as_ref().finding || self.as_ref().frame.all.risky {
            return;
        }
        let (first, count) = self.as_ref().view_rows;
        let range = gust_core::dirsize::rows_in_view(first, count, self.as_ref().visible.len());
        let pass = (self.as_ref().all.listing, range.start, range.end);
        match self.as_mut().rust_mut().size_work.request(pass) {
            crate::thumbnails::Admission::Unchanged => return,
            crate::thumbnails::Admission::Pending => {
                self.as_ref().size_cancel.cancel();
                return;
            }
            crate::thumbnails::Admission::Start => {}
        }
        let want: Vec<std::ffi::OsString> = {
            let r = self.as_ref();
            let (first, count) = r.view_rows;
            let range = gust_core::dirsize::rows_in_view(first, count, r.visible.len());
            r.visible[range]
                .iter()
                .filter_map(|i| r.all.get(*i))
                .filter(|e| e.kind == EntryKind::Dir && !r.dir_sizes.contains_key(&e.name))
                .map(|e| e.name.clone())
                .collect()
        };
        if want.is_empty() {
            self.as_mut().rust_mut().size_work.finish();
            return;
        }
        self.as_mut().rust_mut().size_cancel.cancel();
        let cancel = CancelToken::new();
        self.as_mut().rust_mut().size_cancel = cancel.clone();
        let gen = self.as_ref().frame.all.generation;
        let listing = self.as_ref().frame.all.listing;
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let spawned = std::thread::Builder::new()
            .name("gust-sizes".into())
            .spawn(move || {
                for name in want {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let s = gust_core::dirsize::dir_size(
                        &dir.join(&name),
                        &cancel,
                        gust_core::dirsize::SizeLimits::default(),
                    );
                    if cancel.is_cancelled() {
                        break;
                    }
                    let publish_cancel = cancel.clone();
                    let _ = thread.queue(move |model| {
                        Self::publish_dir_size(model, gen, listing, &publish_cancel, name, s);
                    });
                }
                let _ = thread.queue(|mut model| {
                    if model.as_mut().rust_mut().size_work.finish() {
                        model.as_mut().start_dir_sizes();
                    }
                });
            });
        if spawned.is_err() {
            self.as_mut().rust_mut().size_work.finish();
            self.as_mut().rust_mut().size_work.invalidate();
        }
    }

    /// Count what the folders on screen hold, and find a cover for those of
    /// pictures, on one worker. A folder is counted again only when its own
    /// modification time moved. Counts come first, all of them; covers after.
    fn start_faces(mut self: Pin<&mut Self>) {
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return;
        };
        if self.as_ref().finding || self.as_ref().frame.all.risky {
            return;
        }
        if self.as_ref().faces_dir.as_deref() != Some(&dir) {
            let mut r = self.as_mut().rust_mut();
            r.face_cancel.cancel();
            r.face_work.invalidate();
            r.faces.clear();
            r.faces_dir = Some(dir.clone());
        }
        let covers = self.as_ref().thumbs_wanted && !admin_session();
        let want: Vec<(std::ffi::OsString, i64, Option<std::ffi::OsString>)> = {
            let r = self.as_ref();
            let (first, count) = r.view_rows;
            r.visible[gust_core::dirsize::rows_in_view(first, count, r.visible.len())]
                .iter()
                .filter_map(|i| r.all.get(*i))
                .filter(|e| e.kind == EntryKind::Dir)
                .filter_map(|e| Some((e, e.meta?.mtime)))
                .filter_map(|(e, mtime)| match r.faces.get(&e.name) {
                    Some(f) if f.mtime == mtime => (covers && f.url.is_empty())
                        .then(|| f.children.cover.clone())
                        .flatten()
                        .map(|cover| (e.name.clone(), mtime, Some(cover))),
                    _ => Some((e.name.clone(), mtime, None)),
                })
                .collect()
        };
        if want.is_empty() {
            return;
        }
        // The pass is what it is asked to read, not which rows are shown:
        // details arrive after the first report of the same rows.
        let pass = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (&dir, &want, covers).hash(&mut h);
            (h.finish(), 0, 0)
        };
        match self.as_mut().rust_mut().face_work.request(pass) {
            crate::thumbnails::Admission::Unchanged => return,
            crate::thumbnails::Admission::Pending => {
                self.as_ref().face_cancel.cancel();
                return;
            }
            crate::thumbnails::Admission::Start => {}
        }
        let cancel = CancelToken::new();
        self.as_mut().rust_mut().face_cancel = cancel.clone();
        let size = self.as_ref().frame.shape.thumbnail_size();
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            self.as_mut().rust_mut().face_work.finish();
            self.as_mut().rust_mut().face_work.invalidate();
            return;
        };
        let spawned = std::thread::Builder::new()
            .name("gust-faces".into())
            .spawn(move || {
                let mut found = Vec::new();
                let mut pictures = Vec::new();
                for (name, mtime, known) in want {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let cover = match known {
                        Some(cover) => Some(cover),
                        None => {
                            let Some(children) =
                                gust_core::dirsize::children(&dir.join(&name), &cancel)
                            else {
                                continue;
                            };
                            let cover = children.cover.clone();
                            found.push((name.clone(), mtime, children));
                            cover
                        }
                    };
                    if let Some(cover) = cover.filter(|_| covers) {
                        if let Some(mime) = gust_core::mime::thumbnail_mime(&cover) {
                            pictures.push((Path::new(&name).join(cover).into_os_string(), mime));
                        }
                    }
                }
                let counted = dir.clone();
                let stop = cancel.clone();
                let _ = thread.queue(move |mut model| {
                    if stop.is_cancelled() || model.as_ref().faces_dir.as_ref() != Some(&counted) {
                        return;
                    }
                    let mut changed = Vec::new();
                    for (name, mtime, children) in found {
                        // Keep the old cover up until the new one is ready.
                        let old = model.as_mut().rust_mut().faces.remove(&name);
                        let url = old
                            .filter(|f| {
                                children.cover.is_some() && f.children.cover == children.cover
                            })
                            .map(|f| f.url)
                            .unwrap_or_default();
                        let face = FolderFace {
                            mtime,
                            children,
                            url,
                        };
                        model.as_mut().rust_mut().faces.insert(name.clone(), face);
                        changed.push(name);
                    }
                    model.as_mut().faces_changed(&changed);
                });
                crate::thumbnails::run(&dir, pictures, size, &cancel, |batch| {
                    let (dir, stop) = (dir.clone(), cancel.clone());
                    let _ = thread.queue(move |mut model| {
                        if stop.is_cancelled() || model.as_ref().faces_dir.as_ref() != Some(&dir) {
                            return;
                        }
                        let mut changed = Vec::new();
                        for (path, url) in batch.into_iter().filter(|(_, url)| !url.is_empty()) {
                            let Some(name) =
                                Path::new(&path).parent().map(|p| p.as_os_str().to_owned())
                            else {
                                continue;
                            };
                            if let Some(face) = model.as_mut().rust_mut().faces.get_mut(&name) {
                                face.url = url;
                                changed.push(name);
                            }
                        }
                        model.as_mut().faces_changed(&changed);
                    });
                });
                let _ = thread.queue(|mut model| {
                    if model.as_mut().rust_mut().face_work.finish() {
                        model.as_mut().start_faces();
                    }
                });
            });
        if spawned.is_err() {
            self.as_mut().rust_mut().face_work.finish();
            self.as_mut().rust_mut().face_work.invalidate();
        }
    }

    fn faces_changed(mut self: Pin<&mut Self>, names: &[std::ffi::OsString]) {
        let mut roles = cxx_qt_lib::QVector::<i32>::default();
        roles.append(ROLE_ITEMS);
        roles.append(ROLE_COVER);
        for name in names {
            let Some(row) = self
                .as_ref()
                .all
                .name_index
                .get(name)
                .and_then(|&i| self.as_ref().frame.row_of.get(i).copied())
                .filter(|row| *row >= 0)
            else {
                continue;
            };
            unsafe {
                let at = self
                    .as_ref()
                    .index(row, 0, &cxx_qt_lib::QModelIndex::default());
                self.as_mut().data_changed(&at, &at, &roles);
            }
        }
    }

    fn publish_dir_size(
        mut self: Pin<&mut Self>,
        gen: u64,
        listing: u64,
        request: &CancelToken,
        name: std::ffi::OsString,
        size: gust_core::dirsize::Sized,
    ) {
        if request.is_cancelled()
            || self.as_ref().generation != gen
            || self.as_ref().frame.all.generation != gen
            || self.as_ref().frame.all.listing != listing
        {
            return;
        }
        let result = self.as_ref().dir_sizes.insert(name.clone(), size);
        if result != crate::row_cache::InsertResult::Changed {
            return;
        }
        let Some(row) = self
            .as_ref()
            .all
            .name_index
            .get(&name)
            .and_then(|&i| self.as_ref().frame.row_of.get(i).copied())
            .filter(|row| *row >= 0)
        else {
            return;
        };
        let mut roles = cxx_qt_lib::QVector::<i32>::default();
        roles.append(ROLE_SIZE);
        unsafe {
            let idx = self
                .as_ref()
                .index(row, 0, &cxx_qt_lib::QModelIndex::default());
            self.as_mut().data_changed(&idx, &idx, &roles);
        }
    }

    /// Gust's own transfer refresh must not carry an old aggregate past
    /// the new directory metadata. Keep unrelated siblings cached.
    fn invalidate_job_dir_sizes(mut self: Pin<&mut Self>, job: &gust_ops::journal::Job) {
        let Some(here) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return;
        };
        let mut r = self.as_mut().rust_mut();
        if crate::folder_sizes::invalidate_cached_job(&r.dir_sizes, &here, job) {
            r.size_cancel.cancel();
            r.size_work.invalidate();
        }
    }

    fn publish_thumbnails(
        mut self: Pin<&mut Self>,
        gen: u64,
        listing: u64,
        request: &CancelToken,
        batch: Vec<(std::ffi::OsString, String)>,
    ) {
        if request.is_cancelled()
            || self.as_ref().generation != gen
            || self.as_ref().frame.all.generation != gen
            || self.as_ref().frame.all.listing != listing
        {
            return;
        }
        let mut changed = std::collections::HashSet::new();
        let mut refresh = false;
        for (name, url) in batch {
            let r = self.as_mut().rust_mut();
            if url.is_empty() {
                if r.thumbs.remove(&name).is_some() {
                    changed.insert(name);
                }
            } else {
                match r.thumbs.insert(name.clone(), url) {
                    crate::row_cache::InsertResult::Changed => {
                        changed.insert(name);
                    }
                    crate::row_cache::InsertResult::Exhausted => {
                        refresh = true;
                        changed.insert(name);
                    }
                    _ => {}
                }
            }
        }
        if changed.is_empty() {
            return;
        }
        let rows: Vec<_> = changed
            .iter()
            .filter_map(|name| {
                self.as_ref()
                    .all
                    .name_index
                    .get(name)
                    .and_then(|&i| self.as_ref().frame.row_of.get(i).copied())
            })
            .filter(|row| *row >= 0)
            .collect();
        let mut roles = cxx_qt_lib::QVector::<i32>::default();
        roles.append(ROLE_THUMB);
        for row in rows {
            unsafe {
                let idx = self
                    .as_ref()
                    .index(row, 0, &cxx_qt_lib::QModelIndex::default());
                self.as_mut().data_changed(&idx, &idx, &roles);
            }
        }
        if refresh {
            self.as_mut().start_live_relist();
        }
    }

    fn publish_empty_reason(mut self: Pin<&mut Self>, complete: &gust_core::entry::Completeness) {
        let reason = match complete {
            gust_core::entry::Completeness::Failed { error } if self.as_ref().frame.all.ranked => {
                error.clone()
            }
            gust_core::entry::Completeness::Failed { error } => empty_reason_for(error),
            _ => String::new(),
        };
        self.as_mut().set_empty_reason(QString::from(&reason));
    }

    fn ensure_watch(mut self: Pin<&mut Self>) {
        if self.as_ref().finding || self.as_ref().frame.all.risky {
            self.as_mut().stop_watch();
            return;
        }
        let Some(dir) = self.as_ref().key.as_path().map(Path::to_path_buf) else {
            return;
        };
        if self.as_ref().watch_key.as_deref() == Some(&dir) {
            return;
        }
        if !self.as_ref().watch_subscribed {
            let Some(thread) = self.as_ref().qt_thread_handle() else {
                return;
            };
            let ready_thread = thread.clone();
            self.as_ref().watch_owner.subscribe(
                std::sync::Arc::new(move |generation, change| {
                    let _ = thread.queue(move |model| Self::live_change(model, generation, change));
                }),
                std::sync::Arc::new(move |generation, active| {
                    let _ = ready_thread.queue(move |mut model| {
                        if model.as_ref().watch_gen == generation {
                            model.as_mut().rust_mut().watch_enabled = active;
                        }
                    });
                }),
            );
            self.as_mut().rust_mut().watch_subscribed = true;
        }
        let mut r = self.as_mut().rust_mut();
        r.watch_gen = r.watch_gen.wrapping_add(1);
        r.watch_key = Some(dir.clone());
        r.watch_enabled = false;
        r.watch_owner.replace(Some(dir), r.watch_gen);
    }
    fn stop_watch(mut self: Pin<&mut Self>) {
        let defer = self.as_ref().defer_origin_relist();
        let mut r = self.as_mut().rust_mut();
        r.watch_gen = r.watch_gen.wrapping_add(1);
        r.watch_key = None;
        r.watch_enabled = false;
        if !defer {
            r.live_dirty = false;
        }
        r.watch_owner.replace(None, r.watch_gen);
    }

    /// A change reported by the watch. GUI thread.
    fn live_change(mut self: Pin<&mut Self>, wgen: u64, change: gust_core::watch::Change) {
        if wgen != self.as_ref().watch_gen {
            return;
        }
        match change {
            gust_core::watch::Change::Gone => {
                // Stay put: jumping somewhere else would lose the user's
                // place (tabs, history). The relist fails, which empties the
                // list — nothing that no longer exists can be acted on — and
                // the list says why instead of "This folder is empty".
                self.as_mut().stop_watch();
                self.as_mut().start_live_relist();
            }
            gust_core::watch::Change::Contents => {
                if self.as_ref().live_hold || self.as_ref().live_busy {
                    self.as_mut().rust_mut().live_dirty = true;
                } else {
                    self.as_mut().start_live_relist();
                }
            }
        }
    }

    /// Automatic refresh must not replace a current search with origin rows.
    /// Explicit navigation/reload_all and find_clear still enter normal load
    /// supersession. Deferred refresh/focus uses the existing bounded intent.
    fn defer_origin_relist(&self) -> bool {
        self.finding
            && self.key == self.requested_key
            && self.find_origin.as_ref() == Some(&self.requested_key)
            && self.runtime.has_current_search(self.generation)
    }

    /// Large live changes use the same coherent reset/anchor protocol as filtering.
    fn start_live_relist(mut self: Pin<&mut Self>) {
        if self.as_ref().defer_origin_relist()
            || self.as_ref().live_busy
            || self.as_ref().live_hold
            || self.as_ref().selection_pending
        {
            self.as_mut().rust_mut().live_dirty = true;
            return;
        }
        if self.as_ref().requested_key != self.as_ref().key {
            return;
        }
        self.as_mut().projection_subscribe();
        self.as_mut().queue_projection(2);
        let r = self.as_ref();
        r.runtime.load(crate::projection::Load {
            key: r.key.clone(),
            generation: r.generation,
            sort: r.sort_spec(),
            reuse: false,
            live: true,
            thumbnail_size: r.frame.shape.thumbnail_size(),
            thumbnail_names: r
                .frame
                .visible
                .iter()
                .skip(r.view_rows.0.max(0) as usize)
                .take(r.view_rows.1.clamp(60, 256) as usize)
                .filter_map(|&i| {
                    crate::thumbnails::mime(&r.frame.all[i]).map(|_| r.frame.all[i].name.clone())
                })
                .collect(),
        });
        let mut r = self.as_mut().rust_mut();
        r.live_busy = true;
        r.live_dirty = false;
    }

    /// After Gust itself changed this folder: merge the change in place and
    /// put the cursor on `name`. A full reload here reset the view, so the
    /// list jumped and the cursor stayed at the old row NUMBER — on
    /// whichever file had moved into it.
    fn relist_focusing(mut self: Pin<&mut Self>, name: std::ffi::OsString) {
        if self.as_ref().defer_origin_relist() {
            let mut state = self.as_mut().rust_mut();
            state.find_return = Some(name);
            state.live_dirty = true;
            return;
        }
        self.as_mut().focus_on_name(name);
        if self.as_ref().live_busy {
            self.as_mut().rust_mut().live_dirty = true;
        } else {
            self.as_mut().start_live_relist();
        }
    }

    fn want_rows(mut self: Pin<&mut Self>, first: i32, count: i32) {
        let first = first.max(0);
        let count = count.clamp(0, 512);
        if self.as_ref().view_rows != (first, count) {
            self.as_mut().rust_mut().meta_cancel.cancel();
            self.as_mut().rust_mut().meta_again = None;
        }
        self.as_mut().rust_mut().view_rows = (first, count);
        // Until publication, all/visible may still describe the previous
        // folder. Never read those names against the new location.
        if !self.as_ref().settled {
            return;
        }
        self.as_mut().start_faces();
        self.as_mut().start_dir_sizes();
        self.as_mut().start_thumbnails();
        let n = self.as_ref().visible.len();
        if n == 0 || count <= 0 {
            return;
        }
        let first = (first.max(0) as usize).min(n - 1);
        let count = (count as usize).min(512);
        // Half a screen of margin each way, so a normal scroll finds the
        // next rows already read.
        let lo = first.saturating_sub(count / 2);
        let hi = (first + count + count / 2).min(n);
        let missing: Vec<(usize, std::ffi::OsString, EntryKind)> = {
            let r = self.as_ref();
            // The cursor's row too: Enter, Properties and the status line
            // act on it even when the view has not caught up yet.
            let cursor_row = usize::try_from(r.cursor).ok().filter(|c| *c < n);
            r.visible[lo..hi]
                .iter()
                .chain(cursor_row.and_then(|c| r.visible.get(c)))
                .filter_map(|&i| {
                    r.all
                        .get(i)
                        .filter(|e| e.meta.is_none())
                        .map(|e| (i, e.name.clone(), e.kind))
                })
                .collect()
        };
        if missing.is_empty() {
            return;
        }
        if self.as_ref().meta_busy {
            // One reader at a time; the newest request wins.
            self.as_mut().rust_mut().meta_again = Some((first as i32, count as i32));
            return;
        }
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return;
        };
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let gen = self.as_ref().frame.all.generation;
        let listing = self.as_ref().frame.all.listing;
        let request = self.as_ref().meta_request.wrapping_add(1);
        self.as_mut().rust_mut().meta_request = request;
        let cancel = CancelToken::new();
        self.as_mut().rust_mut().meta_cancel = cancel.clone();
        self.as_mut().rust_mut().meta_busy = true;
        let spawned = std::thread::Builder::new()
            .name("gust-meta".into())
            .spawn(move || {
                let mut got = Vec::with_capacity(missing.len());
                let mut last_patch = std::time::Instant::now();
                for (i, name, kind) in missing {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let meta = stat_entry(&dir, &name, kind);
                    got.push((i, name, meta));
                    if got.len() >= 16
                        || last_patch.elapsed() >= std::time::Duration::from_millis(100)
                    {
                        let patch = std::mem::take(&mut got);
                        let _ = thread.queue(move |model| {
                            Self::apply_row_meta(model, gen, listing, request, patch, false)
                        });
                        last_patch = std::time::Instant::now();
                    }
                }
                let _ = thread.queue(move |model| {
                    Self::apply_row_meta(model, gen, listing, request, got, true)
                });
            });
        if spawned.is_err() {
            self.as_mut().rust_mut().meta_busy = false;
        }
    }

    /// Install details read for rows that scrolled into view. GUI thread.
    fn apply_row_meta(
        mut self: Pin<&mut Self>,
        gen: u64,
        listing: u64,
        request: u64,

        got: Vec<(
            usize,
            std::ffi::OsString,
            Option<gust_core::entry::Metadata>,
        )>,
        finished: bool,
    ) {
        let metrics = self.as_ref().callbacks.clone();
        let _timer = metrics.merge.timer();
        if request != self.as_ref().meta_request {
            return;
        }
        if finished {
            self.as_mut().rust_mut().meta_busy = false;
        }
        let mut changed = Vec::with_capacity(got.len());
        if gen == self.as_ref().frame.all.generation && listing == self.as_ref().frame.all.listing {
            for (index, name, meta) in got {
                if self.as_ref().frame.all.patch(index, &name, meta) {
                    if let Some(&row) = self.as_ref().frame.row_of.get(index) {
                        if row >= 0 {
                            changed.push(row);
                        }
                    }
                }
            }
        } else {
            if finished {
                if let Some((first, count)) = self.as_mut().rust_mut().meta_again.take() {
                    self.as_mut().want_rows(first, count);
                }
            }
            return;
        }
        let root = cxx_qt_lib::QModelIndex::default();
        let roles = cxx_qt_lib::QVector::<i32>::default();
        for row in changed {
            unsafe {
                let at = self.as_ref().index(row, 0, &root);
                self.as_mut().data_changed(&at, &at, &roles);
            }
        }
        let rev = self.as_ref().meta_rev.wrapping_add(1);
        self.as_mut().set_meta_rev(rev);
        if finished {
            if let Some((f, c)) = self.as_mut().rust_mut().meta_again.take() {
                self.as_mut().want_rows(f, c);
            }
        }
    }

    fn hold_live_updates(mut self: Pin<&mut Self>, hold: bool) {
        self.as_mut().rust_mut().live_hold = hold;
        if !hold {
            self.as_mut().drain_projection();
        }
        if !hold && self.as_ref().live_dirty && !self.as_ref().live_busy {
            self.as_mut().start_live_relist();
        }
    }

    fn is_live(&self) -> bool {
        self.watch_enabled
    }

    /// Ask rclone, on a worker, whether this cloud location has uploads
    /// outstanding, and publish the answer as a notice.
    ///
    /// Never on the UI thread: this shells out to rclone, which talks to a
    /// socket. A stuck remote must not freeze the window (DESIGN §9).
    fn start_cloud_notice(mut self: Pin<&mut Self>) {
        let Some(remote) = self.as_ref().cloud_remote_here() else {
            // Leaving a cloud location clears a notice that no longer
            // applies; a stale "not uploaded yet" is worse than silence.
            if self.as_ref().notice.to_string().contains("upload") {
                self.as_mut().set_notice(QString::default());
            }
            return;
        };
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let rc = Self::cloud_rc_addr(&remote);
        std::thread::spawn(move || {
            let text = match gust_remote::cloud::vfs_pending(&rc, std::time::Duration::from_secs(3))
            {
                Ok(p) if p.errored > 0 => format!(
                    "{} file{} failed to upload and {} still only on this computer",
                    p.errored,
                    if p.errored == 1 { "" } else { "s" },
                    if p.errored == 1 { "is" } else { "are" }
                ),
                Ok(p) if p.has_pending() => {
                    let n = p.queued + p.in_progress;
                    format!("{n} file{} not uploaded yet", if n == 1 { "" } else { "s" })
                }
                // An empty queue is NOT a receipt, so it says nothing at all
                // rather than "everything is uploaded" (DESIGN §6.8).
                Ok(_) => String::new(),
                Err(_) => String::new(),
            };
            let _ = thread.queue(move |mut model| {
                let had = model.as_ref().notice.to_string();
                // Only ever replace an upload notice or an empty one, so
                // this cannot stamp on the bubblewrap capability notice.
                if text.is_empty() {
                    if had.contains("upload") {
                        model.as_mut().set_notice(QString::default());
                    }
                } else {
                    model.as_mut().set_notice(QString::from(&text));
                }
            });
        });
    }

    fn history_visit(&self) -> HistoryVisit {
        let cursor = if self.key == self.requested_key && !self.finding {
            self.entry_at(self.cursor).map(|entry| entry.name.clone())
        } else {
            None
        };
        HistoryVisit {
            key: self.requested_key.clone(),
            cursor,
        }
    }

    fn load_history_visit(mut self: Pin<&mut Self>, visit: HistoryVisit) {
        {
            let mut state = self.as_mut().rust_mut();
            state.request_location(visit.key);
            state.type_ahead.clear();
        }
        if let Some(name) = visit.cursor {
            self.as_mut().focus_on_name(name);
        }
        self.load_current();
    }

    fn navigate(mut self: Pin<&mut Self>, path: &QString) {
        self.as_mut()
            .navigate_path(typed_navigation_path(&path.to_string()));
    }
    fn navigate_path(self: Pin<&mut Self>, p: PathBuf) {
        self.navigate_path_focusing(p, None);
    }

    fn navigate_path_focusing(
        mut self: Pin<&mut Self>,
        p: PathBuf,
        focus: Option<std::ffi::OsString>,
    ) {
        if self.as_mut().refuse_pending_selection() {
            return;
        }
        let p: PathBuf = p.components().collect();
        if self.as_ref().generation > 0
            && !self.as_ref().finding
            && self.as_ref().empty_reason.is_empty()
            && gust_core::location::same_place(&self.as_ref().requested_key, &p)
        {
            return;
        }
        let old = self.as_ref().history_visit();
        {
            let mut r = self.as_mut().rust_mut();
            r.back.push(old);
            r.forward.clear();
            r.request_location(LocationKey::local(&p));
            r.type_ahead.clear();
        }
        self.as_mut().set_filter(QString::default());
        if let Some(name) = focus {
            self.as_mut().focus_on_name(name);
        }
        self.load_current();
    }
    fn navigate_up(mut self: Pin<&mut Self>) {
        if self.as_mut().refuse_pending_selection() {
            return;
        }
        let Some(parent) = self.as_ref().requested_key.parent() else {
            return;
        };
        let old = self.as_ref().history_visit();
        let child = Path::new(old.key.location())
            .file_name()
            .map(std::ffi::OsStr::to_owned);
        {
            let mut r = self.as_mut().rust_mut();
            r.back.push(old);
            r.forward.clear();
        }
        self.load_history_visit(HistoryVisit {
            key: parent,
            cursor: child,
        });
    }

    fn columns_enter(self: Pin<&mut Self>) {
        let model = self.as_ref();
        if model.key != model.requested_key || model.finding {
            return;
        }
        let Some(entry) = model
            .entry_at(model.cursor)
            .filter(|e| e.kind == EntryKind::Dir)
        else {
            return;
        };
        let target = model.key.join(&entry.name);
        if let Some(path) = target.as_path() {
            self.navigate_path(path.to_path_buf());
        }
    }
    fn go_back(mut self: Pin<&mut Self>) {
        if self.as_mut().refuse_pending_selection() {
            return;
        }
        let Some(prev) = self.as_mut().rust_mut().back.pop() else {
            return;
        };
        let cur = self.as_ref().history_visit();
        self.as_mut().rust_mut().forward.push(cur);
        self.load_history_visit(prev);
    }
    fn go_forward(mut self: Pin<&mut Self>) {
        if self.as_mut().refuse_pending_selection() {
            return;
        }
        let Some(next) = self.as_mut().rust_mut().forward.pop() else {
            return;
        };
        let cur = self.as_ref().history_visit();
        self.as_mut().rust_mut().back.push(cur);
        self.load_history_visit(next);
    }

    fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Read the folder again, usually after an operation in it. The user's
    /// place is kept: the cursor stays on its file (or moves to the next one
    /// left, when that file is gone) and the view does not jump to the top.
    fn reload(self: Pin<&mut Self>) {
        let keep = if self.as_ref().key == self.as_ref().requested_key {
            2
        } else {
            0
        };
        self.reload_current(keep);
    }

    fn reload_current(mut self: Pin<&mut Self>, keep: i32) {
        if self.as_ref().defer_origin_relist() {
            self.as_mut().rust_mut().live_dirty = true;
            return;
        }
        self.load_current_cached(false, keep);
    }

    /// Ctrl+R: the user asked for fresh facts, so folders are re-measured
    /// too. (Internal reloads after an operation keep the sizes of folders
    /// the operation did not touch; the watch invalidates the ones it did.)
    fn reload_all(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().size_cancel.cancel();
        self.as_mut().rust_mut().dir_sizes.clear();
        self.as_mut().rust_mut().faces_dir = None;
        let keep = if self.as_ref().key == self.as_ref().requested_key {
            2
        } else {
            0
        };
        self.load_current_cached(false, keep);
    }

    fn toggle_hidden(mut self: Pin<&mut Self>) {
        let hidden = !self.as_ref().show_hidden;
        self.as_mut().set_show_hidden(hidden);
        self.as_mut().queue_projection(1);
        // A projection alone cannot recover a pruned subtree or identify
        // hidden ancestors in a relative name such as docs/.drafts/plan.
        if self.as_ref().finding {
            let needle = self.as_ref().find_needle.to_string();
            self.run_search(needle);
        }
    }

    fn set_sort(self: Pin<&mut Self>, field: &QString) {
        // Clicking the active column flips direction.
        let asc = if self.as_ref().sort_field.to_string() == field.to_string() {
            !self.as_ref().sort_ascending
        } else {
            true
        };
        self.set_sort_to(field, asc);
    }

    fn set_sort_to(self: Pin<&mut Self>, field: &QString, ascending: bool) {
        self.apply_sort_to(field, ascending, true);
    }

    fn apply_sort_to(mut self: Pin<&mut Self>, field: &QString, ascending: bool, remember: bool) {
        let metrics = self.as_ref().callbacks.clone();
        let _timer = metrics.sort.timer();
        let f = field.to_string();
        if !matches!(f.as_str(), "name" | "kind" | "size" | "modified") {
            return;
        }
        if self.as_ref().sort_field.to_string() != f {
            self.as_mut().set_sort_field(QString::from(&f));
        }
        if self.as_ref().sort_ascending != ascending {
            self.as_mut().set_sort_ascending(ascending);
        }
        let revision = self.as_ref().sort_request_revision.wrapping_add(1);
        self.as_mut().rust_mut().sort_request_revision = revision;
        let spec = self.as_ref().sort_spec();
        // Runtime intent survives even when policy suppresses persistence or
        // admission refuses it; the metadata reload must use that same choice.
        let key = self.as_ref().requested_key.clone();
        let admission = if remember && !admin_session() && !chooser_session() {
            Some(
                crate::preferences::process().admit(crate::preferences::Mutation::Sort(
                    key.clone(),
                    spec.field,
                    spec.ascending,
                )),
            )
        } else {
            None
        };
        self.as_mut().rust_mut().local_sort.requested(
            &key,
            spec,
            admission.as_ref().is_some_and(Result::is_ok),
        );
        if admission.is_some_and(|result| result.is_err()) {
            self.as_mut().publish_preferences();
        }
        // Sorting by size or date requires details, and an unfinished listing
        // must restart with the requested ordering before it can settle.
        if !self.as_ref().finding
            && (!self.as_ref().settled
                || (matches!(spec.field, SortField::Size | SortField::Modified)
                    && !self.as_ref().all.sort_metadata_ready))
        {
            self.as_mut().load_current();
            return;
        }
        self.queue_projection(1);
    }

    fn set_filter_text(mut self: Pin<&mut Self>, text: &QString) {
        if &self.as_ref().filter == text {
            return;
        }
        let metrics = self.as_ref().callbacks.clone();
        let _timer = metrics.filter.timer();
        self.as_mut().set_filter(text.clone());
        self.queue_projection(0);
    }

    fn type_ahead(mut self: Pin<&mut Self>, prefix: &QString) -> i32 {
        let typed = prefix.to_string();
        let mut ch_iter = typed.chars();
        let (Some(ch), None) = (ch_iter.next(), ch_iter.next()) else {
            // A multi-character string is treated as an explicit prefix and
            // does not go through the keystroke buffer.
            return self.type_ahead_prefix(&typed, false);
        };

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        // Buffer keystrokes: typing "Pro" searches for "Pro", not for "o".
        let (search, cycle) = self.as_mut().rust_mut().type_ahead.push(ch, now);
        self.type_ahead_prefix(&search, cycle)
    }

    /// Shared implementation: select the row matching `prefix`.
    fn type_ahead_prefix(mut self: Pin<&mut Self>, prefix: &str, cycle: bool) -> i32 {
        let query = prefix.as_bytes();
        let len = self.as_ref().visible.len();
        let start = if cycle {
            (self.as_ref().cursor.max(0) as usize + 1) % len.max(1)
        } else {
            0
        };
        for offset in 0..len {
            let row = (start + offset) % len;
            let entry = &self.as_ref().all[self.as_ref().visible[row]];
            use std::os::unix::ffi::OsStrExt;
            if entry
                .name
                .as_bytes()
                .get(..query.len())
                .is_some_and(|bytes| bytes.eq_ignore_ascii_case(query))
            {
                self.as_mut().set_cursor(row as i32);
                return row as i32;
            }
        }
        -1
    }

    fn move_cursor(mut self: Pin<&mut Self>, delta: i32) {
        let n = self.as_ref().visible.len() as i32;
        if n == 0 {
            return;
        }
        let next = (self.as_ref().cursor + delta).clamp(0, n - 1);
        self.as_mut().set_cursor(next);
    }

    fn focus_row(mut self: Pin<&mut Self>, row: i32) {
        let n = self.as_ref().visible.len() as i32;
        let clamped = if n == 0 { 0 } else { row.clamp(0, n - 1) };
        self.as_mut().set_cursor(clamped);
    }

    fn activate(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        // Copy out everything needed before borrowing `self` mutably.
        let Some((name, kind, mode)) = self
            .as_ref()
            .entry_at(row)
            .map(|e| (e.name.clone(), e.kind, e.meta.map(|m| m.mode)))
        else {
            return QString::from("blocked:no such row");
        };
        let target = self.as_ref().key.join(&name);

        if kind == EntryKind::Dir {
            if let Some(path) = target.as_path() {
                self.as_mut().navigate_path(path.to_path_buf());
            }
            return QString::from("dir");
        }
        // A symlink to a directory still navigates, but only after resolving.
        if kind == EntryKind::Symlink {
            if let Some(p) = target.as_path() {
                if p.is_dir() {
                    if let Some(path) = target.as_path() {
                        self.as_mut().navigate_path(path.to_path_buf());
                    }
                    return QString::from("dir");
                }
            }
        }
        if admin_session() {
            return QString::from(&format!("blocked:{ADMIN_REFUSAL}"));
        }
        // A row whose details were not read yet has an unknown mode, and an
        // unknown mode could hide an executable bit. Never guess: read it.
        if kind == EntryKind::File && mode.is_none() {
            self.as_mut().want_rows(row, 1);
            return QString::from("blocked:reading this file's details — press Enter again");
        }
        // Executables never launch from a plain activation: the window asks
        // first, naming the file, with Cancel focused.
        if gust_core::mime::needs_trusted_launch(&name, mode) {
            return QString::from("program");
        }

        let Some(path) = target.as_path() else {
            return QString::from("blocked:this location is not a local file");
        };
        // One media window needs the neighbours, in this pane's displayed
        // order. Build from cached rows; process lookup and playlist I/O
        // happen on a worker so opening media cannot stall the UI.
        if let Some(playlist) = self.as_ref().key.as_path().and_then(|directory| {
            gust_core::open::media::Playlist::from_entries(
                directory,
                self.as_ref().visible_entries(),
                &name,
            )
        }) {
            let Some(thread) = self.as_ref().qt_thread_handle() else {
                return QString::from("blocked:the media viewer is not ready");
            };
            return match open_media(thread, playlist, vec![(path.to_path_buf(), mode)]) {
                Ok(()) => QString::from("file"),
                Err(error) => QString::from(&format!("blocked:{error}")),
            };
        }
        // Non-media keeps its desktop handler; explicit Open with… also
        // remains available when a different media application is wanted.
        match open_reporting(self.as_ref().qt_thread_handle(), path, mode) {
            Ok(_opener) => QString::from("file"),
            Err(e) => QString::from(&format!("blocked:{e}")),
        }
    }

    fn install_support(self: Pin<&mut Self>, key: QString) -> QString {
        if self.as_ref().place_busy {
            return QString::from("Another connection or setup is still in progress.");
        }
        let key = key.to_string();
        self.place_op(
            "setup-install",
            key.clone(),
            "Installing connection support…".into(),
            move || match gust_remote::setup::install(&key) {
                Ok(()) => PlaceOutcome::Done("Connection support is ready".into()),
                Err(message) => PlaceOutcome::Failed(message),
            },
        );
        QString::default()
    }

    /// Launch rclone's own configuration tool. Every provider's setup
    /// differs and Drive's OAuth is not a template for Proton or Filen
    /// (plan §3), so Gust delegates rather than reimplementing any of it.
    fn cloud_setup(self: Pin<&mut Self>) {
        self.place_op(
            "cloud-setup",
            String::new(),
            "Opening a terminal…".into(),
            || {
                if !gust_remote::cloud::rclone_available() {
                    return PlaceOutcome::Failed(
                        gust_remote::cloud::CloudError::NotInstalled.message(),
                    );
                }
                let (bin, args) = gust_remote::cloud::config_command();
                match gust_core::open::run_in_terminal(bin, &args) {
                    Ok(_) => PlaceOutcome::Done("Opened a terminal for cloud setup".into()),
                    Err(_) => PlaceOutcome::Failed(
                        "No terminal found. Run rclone config yourself, then :cloud again.".into(),
                    ),
                }
            },
        );
    }

    /// Open a terminal in the current folder.
    fn open_terminal(&self) -> QString {
        if self.selection_pending {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if admin_session() {
            return QString::from(ADMIN_REFUSAL);
        }
        let Some(dir) = self.key.as_path() else {
            return QString::from("this location is not a local folder");
        };
        let dir = dir.to_owned();
        let launch = self.launch_on_worker(move || {
            gust_core::open::open_terminal_here(&dir)
                .map(|term| format!("Opened {term}"))
                .map_err(|e| e.to_string())
        });
        QString::from(launch.err().unwrap_or_default())
    }

    fn breadcrumbs(&self) -> QStringList {
        let mut list = QStringList::default();
        let Some(path) = self.key.as_path() else {
            return list;
        };
        // Each crumb is "path\tlabel". The bar starts at "Home" inside the
        // home folder and at the place inside a mounted one ("nas / Shared"),
        // not at "/ home / sam / …" or "/ run / user / 1000 / …".
        let home = PathBuf::from(self.home_path.to_string());
        for (folder, label) in gust_core::location::crumbs(path, &home, place_of(path)) {
            list.append(QString::from(&format!(
                "{}\t{label}",
                folder.to_string_lossy()
            )));
        }
        list
    }

    fn entry_icon_key(&self, row: i32) -> QString {
        let k = self.entry_at(row).map(|e| self.icon_key_of(e));
        QString::from(&k.unwrap_or_default())
    }

    fn entry_tags(&self, row: i32) -> QString {
        let v = self
            .entry_at(row)
            .map(|e| gust_core::tags::keys_of(e.meta.map(|m| m.tags).unwrap_or(0)).join(","));
        QString::from(&v.unwrap_or_default())
    }

    fn entry_emblems(&self, row: i32) -> QString {
        let v = self
            .entry_at(row)
            .map(|e| gust_core::icons::emblems_for(e.kind, e.meta.as_ref()).join(","));
        QString::from(&v.unwrap_or_default())
    }

    fn entry_name(&self, row: i32) -> QString {
        match self.entry_at(row) {
            Some(e) => QString::from(&e.display_name()),
            None => QString::default(),
        }
    }

    fn entry_path(&self, row: i32) -> QString {
        match self.entry_at(row) {
            Some(e) => QString::from(&self.key.join(&e.name).display_path()),
            None => QString::default(),
        }
    }

    fn entry_token(&self, row: i32) -> QString {
        self.path_of_row(row)
            .as_deref()
            .and_then(gust_core::location::PathToken::from_path)
            .map(|token| QString::from(&token.to_token()))
            .unwrap_or_default()
    }

    fn is_dir(&self, row: i32) -> bool {
        self.entry_at(row)
            .map(|e| e.kind == EntryKind::Dir)
            .unwrap_or(false)
    }

    fn request_delete_plan(mut self: Pin<&mut Self>) -> QString {
        if self.as_ref().trash_busy {
            return QString::from("A Trash or Delete operation is still running.");
        }
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let (Some(folder), Some(thread)) = (
            self.as_ref().key.as_path().map(Path::to_path_buf),
            self.as_ref().qt_thread_handle(),
        ) else {
            return QString::from("This place cannot be deleted from.");
        };
        let paths = self.as_ref().target_paths();
        if paths.is_empty() {
            return QString::from("Nothing is selected.");
        }
        self.as_mut().cancel_delete_plan();
        let serial = self.as_ref().delete_request_gen;
        let generation = self.as_ref().generation;
        let started = std::thread::Builder::new()
            .name("gust-plan-delete".into())
            .spawn(move || {
                use gust_ops::trash::{self, DeletePlan, DeleteRoute, TrashDir};
                let plan = trash::plan_delete(&paths, &folder, TrashDir::home().as_ref());
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().delete_request_gen != serial {
                        return;
                    }
                    let plan = if model.as_ref().generation != generation
                        || model.as_ref().target_paths() != paths
                    {
                        DeletePlan::Refused("The selection changed; try Delete again.".into())
                    } else {
                        plan
                    };
                    let (route, label, reason) = match &plan {
                        DeletePlan::Trash(_) => ("trash", DeleteRoute::Trash.label(), ""),
                        DeletePlan::Permanent(_) => {
                            ("permanent", DeleteRoute::Permanent.label(), "")
                        }
                        DeletePlan::Refused(why) => ("refused", "", why.as_str()),
                    };
                    let payload = serde_json::json!({"route":route,"label":label,"reason":reason,
                    "count":paths.len(),"target":crate::trash_work::label(&paths[0])});
                    if route != "refused" {
                        model.as_mut().rust_mut().delete_request =
                            Some(crate::trash_work::DeleteRequest {
                                folder,
                                paths,
                                plan,
                            });
                    }
                    model
                        .as_mut()
                        .delete_plan_ready(QString::from(&payload.to_string()));
                });
            });
        if started.is_err() {
            return QString::from("Could not plan Delete just now.");
        }
        QString::default()
    }

    fn cancel_delete_plan(mut self: Pin<&mut Self>) {
        let mut model = self.as_mut().rust_mut();
        model.delete_request_gen = model.delete_request_gen.wrapping_add(1);
        model.delete_request = None;
    }

    fn confirm_delete_plan(mut self: Pin<&mut Self>) -> QString {
        use gust_ops::trash::DeletePlan;
        if self.as_ref().trash_busy {
            return QString::from("A Trash or Delete operation is still running.");
        }
        let Some(request) = self.as_mut().rust_mut().delete_request.take() else {
            return QString::from("There is no Delete confirmation to apply.");
        };
        if self.as_ref().key.as_path() != Some(request.folder.as_path())
            || self.as_ref().requested_key != self.as_ref().key
            || self.as_ref().target_paths() != request.paths
        {
            return QString::from("The selection changed; try Delete again.");
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("Could not start Delete just now.");
        };
        let permanent = matches!(request.plan, DeletePlan::Permanent(_));
        let paths = request.paths.clone();
        let generation = self.as_ref().generation;
        let started = std::thread::Builder::new()
            .name("gust-delete".into())
            .spawn(move || {
                let (receipts, result) = crate::trash_work::execute(request);
                let _ = thread.queue(move |mut model| {
                    if !receipts.is_empty() {
                        let mut state = model.as_mut().rust_mut();
                        state.last_trashed_batch = receipts;
                        state.last_job = None;
                        state.last_link = None;
                        state.last_modes.clear();
                        state.last_bulk_rename.clear();
                        state.last_extra = UndoExtra::None;
                    }
                    if model.as_ref().generation == generation {
                        model
                            .as_mut()
                            .submit_selection(crate::projection::Gesture::Clear);
                        model.as_mut().reload();
                        if let Ok(status) = &result {
                            if !status.is_empty() {
                                model.as_mut().set_status(QString::from(status));
                            }
                        }
                    }
                    model.as_mut().end_trash_work();
                    model
                        .as_mut()
                        .delete_done(permanent, QString::from(&result.err().unwrap_or_default()));
                });
            });
        if started.is_err() {
            return QString::from("Could not start Delete just now.");
        }
        self.as_mut().begin_trash_work(paths);
        QString::default()
    }

    fn begin_trash_work(mut self: Pin<&mut Self>, paths: Vec<PathBuf>) {
        self.as_mut().rust_mut().trash_paths = paths;
        self.as_mut().set_trash_busy(true);
    }

    fn end_trash_work(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().trash_paths.clear();
        self.as_mut().set_trash_busy(false);
    }

    /// Exact state for QA assertions — no OCR guesswork.
    fn state_json(&self) -> QString {
        let names: Vec<_> = self
            .visible
            .iter()
            .take(40)
            .map(|&i| self.all[i].display_name())
            .collect();
        let visible_thumbnails: serde_json::Map<String, serde_json::Value> = self
            .visible
            .iter()
            .take(40)
            .filter_map(|&i| {
                let entry = &self.all[i];
                self.thumbs
                    .get(&entry.name)
                    .map(|url| (entry.display_name(), serde_json::Value::String(url.clone())))
            })
            .collect();
        QString::from(&serde_json::json!({"thumbs":self.thumbs.len(),"visible_thumbnails":visible_thumbnails,"location":self.location.to_string(),"count":self.count,"cursor":self.cursor,
            "full_thumbnail_pass_complete":self.thumb_work.completed((self.frame.all.listing, 0, self.visible.len())),
            "cursor_name":self.entry_at(self.cursor).map(Entry::display_name).unwrap_or_default(),"filter":self.filter.to_string(),
            "show_hidden":self.show_hidden,"sort_field":self.sort_field.to_string(),"sort_ascending":self.sort_ascending,
            "settled":self.settled,"status":self.status.to_string(),"meta_known":self.all.meta_known.load(std::sync::atomic::Ordering::Relaxed),
            "cursor_meta":self.entry_at(self.cursor).is_some_and(|entry|entry.meta.is_some()),"marked":self.marked_count,"sized":self.dir_sizes.len(),
            "generation":self.generation,"visible":names,"projection":self.projection_json()}).to_string())
    }

    fn undo_last(mut self: Pin<&mut Self>) -> QString {
        if self.as_ref().trash_busy {
            return QString::from("A Trash or Delete operation is still running.");
        }
        let extra = std::mem::take(&mut self.as_mut().rust_mut().last_extra);
        match extra {
            UndoExtra::None => {}
            UndoExtra::Renamed(made) => {
                if let Err(why) = gust_ops::attrs::undo_rename(&made) {
                    self.as_mut().rust_mut().last_extra = UndoExtra::Renamed(made);
                    return QString::from(&why);
                }
                if self.as_ref().key.as_path() == made.original.parent() {
                    if let Some(name) = made.original.file_name() {
                        self.as_mut().relist_focusing(name.to_os_string());
                    }
                } else {
                    self.as_mut().reload();
                }
                self.as_mut()
                    .set_status(QString::from("Restored the original name"));
                return QString::default();
            }
            UndoExtra::Tags(ch) => {
                let (back, refused) = gust_ops::tags::undo_tags(&ch);
                self.as_mut().reload();
                if refused.is_empty() {
                    self.as_mut().set_status(QString::from(&format!(
                        "Tags put back on {back} item{}",
                        if back == 1 { "" } else { "s" }
                    )));
                    return QString::default();
                }
                return QString::from(&format!(
                    "Put back {back}; {} left as they are: {}",
                    refused.len(),
                    refused.join("; ")
                ));
            }
            UndoExtra::Links(made) => {
                let mut refused = Vec::new();
                for m in &made {
                    if let Err(e) = gust_ops::attrs::undo_link(m) {
                        refused.push(e);
                    }
                }
                self.as_mut().reload();
                if refused.is_empty() {
                    self.as_mut().set_status(QString::from(&format!(
                        "Removed {} link{}",
                        made.len(),
                        if made.len() == 1 { "" } else { "s" }
                    )));
                    return QString::default();
                }
                return QString::from(&refused.join("; "));
            }
            UndoExtra::Owners(ch) => {
                let (back, refused) = gust_ops::attrs::undo_owners(&ch);
                self.as_mut().reload();
                let msg = if refused.is_empty() {
                    format!(
                        "Owner put back on {back} item{}",
                        if back == 1 { "" } else { "s" }
                    )
                } else {
                    format!(
                        "Put back {back}; {} left as they are: {}",
                        refused.len(),
                        refused.join("; ")
                    )
                };
                self.as_mut().set_status(QString::from(&msg));
                return QString::default();
            }
            UndoExtra::Created(c) => {
                let r = gust_ops::create::undo_create(&c);
                self.as_mut().reload();
                return match r {
                    Ok(()) => {
                        self.as_mut()
                            .set_status(QString::from("Removed the pasted image"));
                        QString::default()
                    }
                    Err(e) => QString::from(&e),
                };
            }
        }
        if let Some(made) = self.as_ref().last_link.clone() {
            self.as_mut().rust_mut().last_link = None;
            let r = gust_ops::attrs::undo_link(&made);
            self.as_mut().reload();
            return match r {
                Ok(()) => {
                    self.as_mut()
                        .set_status(QString::from("Removed the link it made"));
                    QString::default()
                }
                Err(e) => QString::from(&e),
            };
        }
        let modes = std::mem::take(&mut self.as_mut().rust_mut().last_modes);
        if !modes.is_empty() {
            let (back, refused) = gust_ops::attrs::undo_modes(&modes);
            self.as_mut().reload_after_mode_change();
            let msg = if refused.is_empty() {
                format!(
                    "Permissions put back on {back} item{}",
                    if back == 1 { "" } else { "s" }
                )
            } else {
                format!(
                    "Put back {back}; {} left as they are: {}",
                    refused.len(),
                    refused.join("; ")
                )
            };
            self.as_mut().set_status(QString::from(&msg));
            return QString::default();
        }
        // A bulk rename is one user action, so one Ctrl+Z puts every name
        // back — not forty separate undos (DESIGN §6.16).
        let renames = self.as_ref().last_bulk_rename.clone();
        if !renames.is_empty() {
            let mut back = 0usize;
            let mut refusals: Vec<String> = Vec::new();
            // Reverse order, and through the same two-phase trick, so a
            // swap undoes as cleanly as it was done.
            let dir = self
                .as_ref()
                .key
                .as_path()
                .map(|p| p.to_path_buf())
                .unwrap_or_default();
            let plan = gust_ops::bulk::RenamePlan {
                renames: renames
                    .iter()
                    .rev()
                    .map(|(from, to)| gust_ops::bulk::PlannedRename {
                        from: to.clone(),
                        to: from.clone(),
                        old_name: to
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        new_name: from
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        unchanged: false,
                    })
                    .collect(),
                problems: Vec::new(),
                ..Default::default()
            };
            let outcome = gust_ops::bulk::execute(&dir, &plan);
            back += outcome.done.len();
            refusals.extend(outcome.failed);

            self.as_mut().rust_mut().last_bulk_rename.clear();
            self.as_mut().reload();
            let msg = if refusals.is_empty() {
                format!("Put {back} name{} back", if back == 1 { "" } else { "s" })
            } else {
                format!("Put {back} back; {} could not be undone", refusals.len())
            };
            self.as_mut().set_status(QString::from(&msg));
            return QString::default();
        }

        // A completed copy/move is more recent than any trash batch it
        // followed, so it is undone first.
        if let Some(job) = self.as_ref().last_job.clone() {
            return self.undo_job(&job);
        }

        let batch = self.as_ref().last_trashed_batch.clone();
        let Some((first, _)) = batch.first() else {
            return QString::from("nothing to undo");
        };
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("Could not start Undo just now.");
        };
        let first = first.clone();
        let originals: Vec<PathBuf> = batch
            .iter()
            .map(|(receipt, _)| receipt.item.original.clone())
            .collect();
        let paths = batch
            .iter()
            .flat_map(|(receipt, _)| {
                [
                    receipt.item.original.clone(),
                    receipt.location.trash.root().to_path_buf(),
                ]
            })
            .collect();
        let started = std::thread::Builder::new()
            .name("gust-undo-trash".into())
            .spawn(move || {
                let (keep, message) = crate::trash_work::undo(batch);
                let back = originals.into_iter().find(|path| {
                    !keep
                        .iter()
                        .any(|(receipt, _)| receipt.item.original == *path)
                });
                let _ = thread.queue(move |mut model| {
                    if model
                        .as_ref()
                        .last_trashed_batch
                        .first()
                        .is_some_and(|(receipt, _)| std::sync::Arc::ptr_eq(receipt, &first))
                    {
                        model.as_mut().rust_mut().last_trashed_batch = keep;
                    }
                    // The cursor goes to the item that came back, if it
                    // came back to the folder on screen.
                    match back {
                        Some(path) if model.as_ref().key.as_path() == path.parent() => {
                            let name = path.file_name().unwrap_or_default().to_os_string();
                            model.as_mut().relist_focusing(name);
                        }
                        _ => model.as_mut().reload(),
                    }
                    model.as_mut().end_trash_work();
                    model.as_mut().trash_undo_done(QString::from(&message));
                });
            });
        if started.is_err() {
            return QString::from("Could not start Undo just now.");
        }
        self.as_mut().begin_trash_work(paths);
        QString::default()
    }

    /// Reverse a completed copy/move, re-verifying before anything is removed.
    fn undo_job(mut self: Pin<&mut Self>, job: &gust_ops::journal::Job) -> QString {
        let plan = gust_ops::undo::plan_undo(job);
        if let gust_ops::undo::UndoPlan::Refused(reason) = &plan {
            // The record stays: the user may still undo it once whatever
            // changed is dealt with. Refusing is not forgetting.
            return QString::from(&format!("{reason}"));
        }

        let outcome = gust_ops::undo::apply_undo(&plan);
        self.as_mut().invalidate_job_dir_sizes(job);
        let verb = match job.kind {
            gust_ops::journal::JobKind::Move => "move",
            _ => "copy",
        };
        // Only forget the job once it is fully undone; a partial undo stays
        // available so the rest can be retried.
        if outcome.is_complete() {
            self.as_mut().rust_mut().last_job = None;
        }
        self.as_mut().reload();

        if outcome.is_complete() {
            QString::default()
        } else if outcome.steps_done > 0 {
            QString::from(&format!(
                "Undid part of the {verb} ({}/{}) — {}",
                outcome.steps_done,
                outcome.steps_total,
                outcome.problems.join("; ")
            ))
        } else {
            QString::from(&format!(
                "Could not undo the {verb}: {}",
                outcome.problems.join("; ")
            ))
        }
    }

    fn undo_label(&self) -> QString {
        match &self.last_extra {
            UndoExtra::None => {}
            UndoExtra::Links(_) => return QString::from("Undo: remove the links"),
            UndoExtra::Owners(_) => return QString::from("Undo: put owners back"),
            UndoExtra::Created(_) => return QString::from("Undo: remove the pasted image"),
            UndoExtra::Renamed(_) => return QString::from("Undo: restore the original name"),
            UndoExtra::Tags(_) => return QString::from("Undo: put the tags back"),
        }
        if self.last_link.is_some() {
            return QString::from("Undo: remove the link");
        }
        if !self.last_modes.is_empty() {
            return QString::from("Undo: put permissions back");
        }
        let n = self.last_bulk_rename.len();
        if n > 0 {
            return QString::from(&format!(
                "Undo: put {n} name{} back",
                if n == 1 { "" } else { "s" }
            ));
        }
        if let Some(job) = &self.last_job {
            let n = job.entries.iter().filter(|e| e.done).count();
            let noun = if n == 1 { "item" } else { "items" };
            return QString::from(&match job.kind {
                gust_ops::journal::JobKind::Move => format!("Undo: move {n} {noun} back"),
                _ => format!("Undo: remove the {n} copied {noun}"),
            });
        }
        match self.last_trashed_batch.len() {
            0 => QString::default(),
            1 => QString::from(&format!("Undo: restore {}", self.last_trashed_batch[0].1)),
            n => QString::from(&format!("Undo: restore {n} items")),
        }
    }

    // --- clipboard ------------------------------------------------------

    fn clip_copy(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        self.as_mut().set_cursor_if_no_selection(row);
        let paths = self.as_ref().target_paths();
        if paths.is_empty() {
            return QString::from("nothing to copy");
        }
        let label = clip_label(&paths);
        // Also offer it to the rest of the desktop, so a copy here can be
        // pasted in another file manager (DESIGN §6.19). A failure here
        // does not lose the copy: the internal clipboard still works.
        let shared = gust_core::clipboard::offer_with(
            gust_core::clipboard::ClipVerb::Copy,
            &paths,
            &clip_holder(),
        )
        .is_ok();
        if !shared && std::env::var_os("WAYLAND_DISPLAY").is_some() {
            self.as_mut().clear_clip();
            return QString::from("Could not copy to the clipboard. Try again.");
        }
        self.as_mut().set_clip(paths, ClipMode::Copy);
        if shared {
            QString::from(&format!("Copied {label}"))
        } else {
            QString::from(&format!("Copied {label} (Gust only)"))
        }
    }

    fn can_paste(&self) -> bool {
        self.clipboard.is_some()
            || gust_core::clipboard::offers_files()
            || gust_core::clipboard::offers_image()
    }

    fn copy_path(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let paths = if row < 0 {
            self.key
                .as_path()
                .map(|p| vec![p.to_path_buf()])
                .unwrap_or_default()
        } else {
            self.as_mut().set_cursor_if_no_selection(row);
            self.as_ref().target_paths()
        };
        if paths.is_empty() {
            return QString::from("Nothing to copy the path of");
        }
        let text = gust_core::clipboard::paths_as_text(&paths);
        // Text replaces a file offer too, including reads in other tabs.
        self.as_mut().clear_clip();
        match gust_core::clipboard::offer_text(&text) {
            Ok(()) if paths.len() == 1 => QString::from(&format!("Copied path {text}")),
            Ok(()) => QString::from(&format!("Copied {} paths", paths.len())),
            Err(e) => QString::from(&format!("Could not copy the path: {e}")),
        }
    }

    fn clip_cut(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        self.as_mut().set_cursor_if_no_selection(row);
        let paths = self.as_ref().target_paths();
        if paths.is_empty() {
            return QString::from("nothing to cut");
        }
        let label = clip_label(&paths);
        let shared = gust_core::clipboard::offer_with(
            gust_core::clipboard::ClipVerb::Cut,
            &paths,
            &clip_holder(),
        )
        .is_ok();
        if !shared && std::env::var_os("WAYLAND_DISPLAY").is_some() {
            self.as_mut().clear_clip();
            return QString::from("Could not cut to the clipboard. Try again.");
        }
        self.as_mut().set_clip(paths, ClipMode::Cut);
        if shared {
            QString::from(&format!("Cut {label}"))
        } else {
            QString::from(&format!("Cut {label} (Gust only)"))
        }
    }

    /// A command invoked on a row acts on that row only when nothing is
    /// selected; an explicit selection always wins.
    fn set_cursor_if_no_selection(mut self: Pin<&mut Self>, row: i32) {
        if self.as_ref().selection.is_empty() {
            self.as_mut().set_cursor(row);
        }
    }

    fn clip_summary(&self) -> QString {
        match &self.clipboard {
            Some((paths, mode)) => QString::from(&format!(
                "{} {}",
                match mode {
                    ClipMode::Copy => "Copy",
                    ClipMode::Cut => "Move",
                },
                clip_label(paths)
            )),
            None => QString::default(),
        }
    }

    fn clip_clear(mut self: Pin<&mut Self>) {
        self.as_mut().clear_clip();
    }

    fn clip_paste(self: Pin<&mut Self>) -> QString {
        self.paste_into(None)
    }

    fn clip_paste_into(self: Pin<&mut Self>, row: i32) -> QString {
        let dir = match self.entry_at(row) {
            Some(e) if e.kind == EntryKind::Dir => {
                self.key.join(&e.name).as_path().map(|p| p.to_path_buf())
            }
            _ => None,
        };
        match dir {
            Some(d) => self.paste_into(Some(d)),
            None => QString::from("that is not a folder"),
        }
    }

    /// Paste into `into`, or into the folder on screen when `None`.
    fn paste_into(mut self: Pin<&mut Self>, into: Option<PathBuf>) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if self.as_ref().job.is_some() || self.as_ref().clipboard_read.busy() {
            return QString::from("another operation is still running");
        }
        let allow_image = into.is_none();
        let Some(dest) = into.or_else(|| self.as_ref().key.as_path().map(|p| p.to_path_buf()))
        else {
            return QString::from("cannot paste here");
        };
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("cannot paste here");
        };
        let origin = self.as_ref().key.clone();
        let own = self.as_ref().clipboard.clone();
        let has_desktop = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let ticket = self.as_mut().rust_mut().clipboard_read.start();
        // Qt can own and serve a newer text copy. Waiting for wl-paste on
        // Qt's own thread prevents that response and deadlocks this window.
        let spawned = std::thread::Builder::new()
            .name("gust-paste-files".into())
            .spawn(move || {
                let system = if has_desktop {
                    gust_core::clipboard::read()
                } else {
                    None
                }
                .map(|c| {
                    let mode = match c.verb {
                        gust_core::clipboard::ClipVerb::Cut => ClipMode::Cut,
                        gust_core::clipboard::ClipVerb::Copy => ClipMode::Copy,
                    };
                    (c.paths, mode)
                });
                let chosen = crate::clipboard::choose(own, system, has_desktop);
                let _ = thread.queue(move |mut model| {
                    if !model.as_mut().rust_mut().clipboard_read.finish(ticket) {
                        return;
                    }
                    if model.as_ref().key != origin || model.as_ref().job.is_some() {
                        model.paste_ready(
                            QString::from("Paste cancelled because the destination changed."),
                            false,
                        );
                        return;
                    }
                    if model.as_ref().clipboard != chosen {
                        // Observing the desktop is not a new clipboard write.
                        model.as_mut().forget_clip();
                    }
                    let result = model.as_mut().apply_clip_paste(chosen, dest);
                    model.paste_ready(result, allow_image);
                });
            });
        if spawned.is_err() {
            self.as_mut().rust_mut().clipboard_read.cancel();
            return QString::from("Could not read the clipboard. Try again.");
        }
        QString::from("?clipboard")
    }

    fn clipboard_busy(&self) -> bool {
        self.clipboard_read.busy()
    }

    fn cancel_clip_paste(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().clipboard_read.cancel();
    }

    fn apply_clip_paste(
        mut self: Pin<&mut Self>,
        chosen: Option<(Vec<PathBuf>, ClipMode)>,
        dest: PathBuf,
    ) -> QString {
        let Some((srcs, mode)) = chosen else {
            return QString::from("nothing to paste");
        };
        // Drop anything that vanished since it was copied.
        // (A file on a network place is not stat'ed here, on the UI thread:
        // begin_transfer probes those folders with a killable child first.)
        let sources: Vec<PathBuf> = srcs
            .into_iter()
            .filter(|p| gust_core::stall::needs_probe(p) || p.exists())
            .collect();
        if sources.is_empty() {
            self.as_mut().forget_clip();
            return QString::from("the copied items no longer exist");
        }
        // Pasting a folder into itself would build an infinite tree.
        if sources.iter().any(|s| dest.starts_with(s)) {
            return QString::from("cannot paste a folder into itself");
        }

        let req = match mode {
            ClipMode::Copy => gust_ops::jobs::Request::Copy {
                sources,
                dest_dir: dest,
            },
            ClipMode::Cut => gust_ops::jobs::Request::Move {
                sources,
                dest_dir: dest,
            },
        };
        // A cut is consumed by its paste; a copy stays available.
        self.begin_transfer(req, mode == ClipMode::Cut)
    }

    /// The one door every copy and move goes through (paste, drop, send to
    /// the other pane). Name clashes are found BEFORE anything is written;
    /// if there are any, the transfer waits for the user's answers.
    fn begin_transfer(
        mut self: Pin<&mut Self>,
        req: gust_ops::jobs::Request,
        consumes_cut: bool,
    ) -> QString {
        self.as_mut().rust_mut().clipboard_read.cancel();
        if self.as_ref().job.is_some() || self.as_ref().pending.is_some() {
            return QString::from("another operation is still running");
        }
        // Finding name clashes stats every source and destination. On a
        // network place that can block for minutes when the server stops
        // answering, so a killable child probes each such folder first and a
        // silent one is refused in words instead of freezing the window.
        if let Some(why) = Self::stalled_among(&req) {
            return QString::from(&why);
        }
        let clashes = gust_ops::jobs::conflicts(&req);
        let pending = PendingTransfer {
            req,
            clashes,
            answers: std::collections::HashMap::new(),
            display: QString::default(),
            display_cancel: CancelToken::new(),
            consumes_cut,
        };
        if pending.clashes.is_empty() {
            return self.launch(pending);
        }
        self.show_transfer_conflict(pending)
    }

    /// The first folder of a transfer that sits on a network place and does
    /// not answer, as a sentence; None when all of them answer (or none can
    /// stall). Local folders are never probed.
    fn stalled_among(req: &gust_ops::jobs::Request) -> Option<String> {
        use gust_core::stall::{needs_probe, place_name_for, probe, Reachability};
        let mut dirs: Vec<PathBuf> = req
            .sources()
            .iter()
            .filter_map(|p| p.parent().map(|q| q.to_path_buf()))
            .collect();
        if let Some(d) = req.dest_dir() {
            dirs.push(d.to_path_buf());
        }
        dirs.sort();
        dirs.dedup();
        for d in dirs.into_iter().filter(|d| needs_probe(d)).take(4) {
            let r = probe(&d, std::time::Duration::from_millis(2500));
            if let Reachability::Stalled { .. } = r {
                return Some(r.message(&place_name_for(&d)));
            }
        }
        None
    }

    fn launch(mut self: Pin<&mut Self>, p: PendingTransfer) -> QString {
        self.as_mut().rust_mut().clipboard_read.cancel();
        let id = gust_ops::journal::new_job_id("job");
        // An item with no answer runs under Ask: if its name was taken after
        // the check, the job stops instead of overwriting.
        let handle = gust_ops::jobs::start_resolved(
            id,
            p.req,
            p.answers,
            Self::production_journal(),
            gust_ops::trash::TrashDir::home(),
        );
        let mut r = self.as_mut().rust_mut();
        r.job = Some(handle);
        r.job_rate = gust_ops::rate::RateMeter::new();
        r.job_clock = None;
        // A new operation supersedes the previous undo.
        r.last_job = None;
        r.last_trashed_batch.clear();
        r.last_extra = UndoExtra::None;
        let cut = p.consumes_cut;
        drop(r);
        if cut {
            self.as_mut().clear_clip();
        }
        QString::default()
    }

    fn conflict_json(&self) -> QString {
        self.pending
            .as_ref()
            .map(|pending| pending.display.clone())
            .unwrap_or_default()
    }

    fn show_transfer_conflict(mut self: Pin<&mut Self>, mut pending: PendingTransfer) -> QString {
        let Some((index, clash)) = pending
            .clashes
            .iter()
            .enumerate()
            .find(|(_, clash)| !pending.answers.contains_key(&clash.source))
        else {
            return QString::default();
        };
        let clash = clash.clone();
        let count = pending.clashes.len();
        let verb = if matches!(pending.req, gust_ops::jobs::Request::Move { .. }) {
            "move"
        } else {
            "copy"
        };
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("nothing is waiting for an answer");
        };
        self.as_mut().conflict_cancel();
        let cancel = CancelToken::new();
        pending.display_cancel = cancel.clone();
        pending.display = QString::from(NEEDS_ANSWERS);
        let epoch = self.as_ref().navigation_epoch;
        #[cfg(test)]
        let before_io = self.as_mut().rust_mut().conflict_before_io.take();
        let spawned = std::thread::Builder::new()
            .name("gust-transfer-conflict".into())
            .spawn(move || {
                if cancel.is_cancelled() {
                    return;
                }
                #[cfg(test)]
                if let Some(before_io) = before_io {
                    before_io();
                }
                let display = Self::read_conflict_display(&clash, index, count, verb);
                let _ = thread.queue(move |mut model| {
                    if cancel.is_cancelled() || model.as_ref().navigation_epoch != epoch {
                        return;
                    }
                    if let Some(pending) = model.as_mut().rust_mut().pending.as_mut() {
                        pending.display = QString::from(&display);
                    }
                    model.conflict_display_changed();
                });
            });
        if spawned.is_err() {
            return QString::from("nothing is waiting for an answer");
        }
        self.as_mut().rust_mut().pending = Some(pending);
        QString::from(NEEDS_ANSWERS)
    }

    fn read_conflict_display(
        c: &gust_ops::jobs::Clash,
        index: usize,
        count: usize,
        verb: &str,
    ) -> String {
        use std::os::unix::fs::MetadataExt;
        let facts = |path: &std::path::Path| match path.symlink_metadata() {
            Ok(m) if m.is_dir() => (
                true,
                "folder".to_string(),
                qobject::gust_list_time(m.mtime()).to_string(),
            ),
            Ok(m) => (
                false,
                human_size(m.len()),
                qobject::gust_list_time(m.mtime()).to_string(),
            ),
            Err(_) => (false, "gone".to_string(), String::new()),
        };
        let (old_dir, old_size, old_time) = facts(&c.existing);
        let (_, new_size, new_time) = facts(&c.source);
        let can_replace = gust_ops::trash::TrashDir::home()
            .map(|t| {
                gust_ops::trash::trash_capability(&c.existing, &t) == gust_core::location::Cap::Yes
            })
            .unwrap_or(false);
        // Offered only for a real folder landing on a real folder.
        let can_merge = gust_ops::merge::can_merge(&c.source, &c.existing);
        format!(
            concat!(
                "{{\"index\":{},\"count\":{},\"name\":{},\"isDir\":{},",
                "\"existingSize\":{},\"existingTime\":{},\"incomingSize\":{},\"incomingTime\":{},",
                "\"canReplace\":{},\"canMerge\":{},\"verb\":\"{}\",\"into\":{}}}"
            ),
            index,
            count,
            Self::json_str(
                &c.existing
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ),
            old_dir,
            Self::json_str(&old_size),
            Self::json_str(&old_time),
            Self::json_str(&new_size),
            Self::json_str(&new_time),
            can_replace,
            can_merge,
            verb,
            Self::json_str(
                &c.existing
                    .parent()
                    .map(|d| d.display().to_string())
                    .unwrap_or_default()
            ),
        )
    }

    fn conflict_answer(mut self: Pin<&mut Self>, choice: &QString, all: bool) -> QString {
        use gust_ops::journal::ConflictPolicy;
        let policy = match choice.to_string().as_str() {
            "replace" => ConflictPolicy::Replace,
            "keep-both" => ConflictPolicy::KeepBoth,
            "skip" => ConflictPolicy::Skip,
            "merge" => ConflictPolicy::Merge,
            other => return QString::from(&format!("unknown answer {other:?}")),
        };
        if self.as_ref().job.is_some() {
            self.conflict_cancel();
            return QString::from("another operation is still running");
        }
        if self.as_ref().conflict_json().to_string() == NEEDS_ANSWERS {
            return QString::from(NEEDS_ANSWERS);
        }
        let Some(mut p) = self.as_mut().rust_mut().pending.take() else {
            return QString::from("nothing is waiting for an answer");
        };
        p.display_cancel.cancel();
        let open: Vec<PathBuf> = p
            .clashes
            .iter()
            .filter(|c| !p.answers.contains_key(&c.source))
            .map(|c| c.source.clone())
            .collect();
        for src in open.into_iter().take(if all { usize::MAX } else { 1 }) {
            p.answers.insert(src, policy);
        }
        if p.clashes.iter().all(|c| p.answers.contains_key(&c.source)) {
            return self.launch(p);
        }
        self.show_transfer_conflict(p)
    }

    fn conflict_cancel(mut self: Pin<&mut Self>) {
        if let Some(pending) = self.as_mut().rust_mut().pending.take() {
            pending.display_cancel.cancel();
        }
    }

    // --- drag and drop ---------------------------------------------------

    /// Remember what this drag carries, at the moment it starts.
    ///
    /// Resolving the sources later would read whatever is under the pointer
    /// — which by then is the DROP TARGET, so every drop refused itself as
    /// "cannot be dropped into itself".
    fn drag_begin(mut self: Pin<&mut Self>, row: i32) {
        if self.as_mut().refuse_pending_selection() {
            return;
        }
        self.as_mut().rust_mut().drag_hold = true;
        let dragged = self.as_ref().path_of_row(row);
        // The selection travels ONLY if the row being dragged is part of it.
        // Dragging an unselected row carries that row, not a stale selection
        // from an earlier click — which would move something the user never
        // touched, and (when the stale item was the drop target) refuse the
        // drop as "cannot be dropped into itself".
        let sel = self.as_ref().target_paths();
        let sources = match &dragged {
            Some(d) if sel.iter().any(|s| s == d) => sel,
            Some(d) => vec![d.clone()],
            None => Vec::new(),
        };
        self.as_mut().rust_mut().drag_payload = sources;
        // /proc answers from the kernel's tables: no file is touched here.
        let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        self.as_mut().rust_mut().drag_mounts = gust_core::drop::mount_points(&mounts);
    }

    fn drag_count(&self) -> i32 {
        i32::try_from(self.drag_payload.len()).unwrap_or(i32::MAX)
    }

    fn drag_uri_list(&self) -> QString {
        QString::from(&gust_core::clipboard::uri_list_payload(&self.drag_payload))
    }

    /// What the in-flight drag is carrying.
    fn drag_sources(&self, _row: i32) -> Vec<PathBuf> {
        self.drag_payload.clone()
    }

    /// Where a drop onto `row` lands, and whether that is a directory.
    fn drop_target(&self, row: i32) -> Option<(PathBuf, bool)> {
        if row < 0 {
            // Empty space in the view: the folder being shown.
            return self.key.as_path().map(|p| (p.to_path_buf(), true));
        }
        let idx = *self.visible.get(row as usize)?;
        let e = self.all.get(idx)?;
        let path = self.key.join(&e.name).as_path()?.to_path_buf();
        Some((path, e.kind == EntryKind::Dir))
    }

    fn plan_for(&self, row: i32, as_move: bool) -> gust_core::drop::DropPlan {
        use gust_core::drop::DropAction;
        let action = if as_move {
            DropAction::Move
        } else {
            DropAction::Copy
        };
        self.plan_drag(row, None, Some(action))
    }

    /// Plan a drop of the in-flight drag onto `row` of this view, or onto
    /// the absolute folder `dest`. `forced` is None for "whatever suits
    /// where it lands": Move within one drive, Copy across drives.
    fn plan_drag(
        &self,
        row: i32,
        dest: Option<PathBuf>,
        forced: Option<gust_core::drop::DropAction>,
    ) -> gust_core::drop::DropPlan {
        use gust_core::drop::{default_action, plan_drop, DropPlan};
        if self.selection_pending {
            return DropPlan::Refused(
                "Selection is still being applied; wait and try again.".into(),
            );
        }
        let (target, is_dir) = match dest {
            Some(d) => (d, true),
            None => match self.drop_target(row) {
                Some(t) => t,
                None => return DropPlan::Refused("cannot drop here".into()),
            },
        };
        let sources = self.drag_sources(row);
        let folder = if is_dir {
            target.clone()
        } else {
            target.parent().map(|p| p.to_path_buf()).unwrap_or_default()
        };
        let action = forced.unwrap_or_else(|| default_action(&self.drag_mounts, &sources, &folder));
        plan_drop(&sources, &target, is_dir, action)
    }

    fn drag_mode(mode: i32) -> Option<gust_core::drop::DropAction> {
        match mode {
            1 => Some(gust_core::drop::DropAction::Copy),
            2 => Some(gust_core::drop::DropAction::Move),
            _ => None,
        }
    }

    fn describe_plan(plan: gust_core::drop::DropPlan) -> QString {
        use gust_core::drop::DropPlan;
        match plan {
            DropPlan::Perform { description, .. } => QString::from(&description),
            DropPlan::Refused(why) => QString::from(&why),
            DropPlan::Nothing => QString::default(),
        }
    }

    fn drag_preview(&self, row: i32, mode: i32) -> QString {
        Self::describe_plan(self.plan_drag(row, None, Self::drag_mode(mode)))
    }

    fn drag_preview_into(&self, dest: &QString, mode: i32) -> QString {
        let d = PathBuf::from(dest.to_string());
        Self::describe_plan(self.plan_drag(-1, Some(d), Self::drag_mode(mode)))
    }

    fn drag_drop_on_row(self: Pin<&mut Self>, row: i32, mode: i32) -> QString {
        let plan = self.as_ref().plan_drag(row, None, Self::drag_mode(mode));
        self.perform_drop(plan)
    }

    fn drag_drop_into(self: Pin<&mut Self>, dest: &QString, mode: i32) -> QString {
        // No is_dir() here: the UI thread never touches the filesystem. A
        // folder that has gone away fails in the job, which says so.
        let d = PathBuf::from(dest.to_string());
        let plan = self.as_ref().plan_drag(-1, Some(d), Self::drag_mode(mode));
        self.perform_drop(plan)
    }

    fn drag_preview_into_token(&self, dest: &QString, mode: i32) -> QString {
        if self.selection_pending {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let Some(token) = gust_core::location::PathToken::parse(&dest.to_string()) else {
            return QString::from("Invalid destination token; choose the folder again.");
        };
        Self::describe_plan(self.plan_drag(
            -1,
            Some(token.as_path().to_path_buf()),
            Self::drag_mode(mode),
        ))
    }
    fn drag_drop_into_token(self: Pin<&mut Self>, dest: &QString, mode: i32) -> QString {
        let Some(token) = gust_core::location::PathToken::parse(&dest.to_string()) else {
            return QString::from("Invalid destination token; choose the folder again.");
        };
        let plan = self.as_ref().plan_drag(
            -1,
            Some(token.as_path().to_path_buf()),
            Self::drag_mode(mode),
        );
        self.perform_drop(plan)
    }

    /// Describe the drop without doing it, so the user is told the
    /// operation and the destination BEFORE releasing the button.
    fn drop_preview(&self, row: i32, as_move: bool) -> QString {
        use gust_core::drop::DropPlan;
        match self.plan_for(row, as_move) {
            DropPlan::Perform { description, .. } => QString::from(&description),
            DropPlan::Refused(why) => QString::from(&why),
            DropPlan::Nothing => QString::default(),
        }
    }

    fn drop_on_row(self: Pin<&mut Self>, row: i32, as_move: bool) -> QString {
        let plan = self.as_ref().plan_for(row, as_move);
        self.perform_drop(plan)
    }

    /// Run a planned drop through the transfer engine (journal, undo).
    fn perform_drop(mut self: Pin<&mut Self>, plan: gust_core::drop::DropPlan) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        use gust_core::drop::{DropAction, DropPlan};
        if self.as_ref().job.is_some() {
            return QString::from("another operation is still running");
        }
        let (action, sources, destination) = match plan {
            DropPlan::Perform {
                action,
                sources,
                destination,
                ..
            } => (action, sources, destination),
            DropPlan::Refused(why) => return QString::from(&why),
            DropPlan::Nothing => return QString::default(),
        };

        // Exactly the same engine, journal and undo as a paste. A drop is
        // never a shortcut around the safe path.
        let req = match action {
            DropAction::Copy => gust_ops::jobs::Request::Copy {
                sources,
                dest_dir: destination,
            },
            DropAction::Move => gust_ops::jobs::Request::Move {
                sources,
                dest_dir: destination,
            },
            // Links never go through the transfer engine (drop_link_on_row).
            DropAction::Link => return QString::from("Link here makes links, not copies"),
        };
        self.begin_transfer(req, false)
    }

    /// The shared half of "send this selection over there". The destination
    /// comes from the other pane, so it is a real folder the user is looking
    /// at — but it is still checked, because a pane can be showing a place
    /// that has gone away underneath it.
    fn send_selection_to(self: Pin<&mut Self>, dest: &QString, as_move: bool) -> QString {
        self.send_selection_path(PathBuf::from(dest.to_string()), as_move)
    }
    fn send_selection_path(mut self: Pin<&mut Self>, dest_dir: PathBuf, as_move: bool) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if self.as_ref().job.is_some() {
            return QString::from("another operation is still running");
        }
        let sources = self.as_ref().target_paths();
        if sources.is_empty() {
            return QString::from("nothing selected");
        }
        if !dest_dir.is_dir() {
            return QString::from("that folder is no longer there");
        }
        // Refuse a no-op and refuse copying a folder into itself; the same
        // questions a drop asks, asked the same way (DESIGN §6.1).
        for src in &sources {
            if src == &dest_dir {
                return QString::from("that is the destination");
            }
            if let Some(parent) = src.parent() {
                if parent == dest_dir.as_path() {
                    return QString::from("already there");
                }
            }
            if dest_dir.starts_with(src) {
                return QString::from("a folder cannot be copied into itself");
            }
        }

        let req = if as_move {
            gust_ops::jobs::Request::Move { sources, dest_dir }
        } else {
            gust_ops::jobs::Request::Copy { sources, dest_dir }
        };
        self.begin_transfer(req, false)
    }

    fn copy_selection_to(self: Pin<&mut Self>, dest: &QString) -> QString {
        self.send_selection_to(dest, false)
    }

    fn move_selection_to(self: Pin<&mut Self>, dest: &QString) -> QString {
        self.send_selection_to(dest, true)
    }

    fn copy_selection_to_token(self: Pin<&mut Self>, dest: &QString) -> QString {
        let Some(token) = gust_core::location::PathToken::parse(&dest.to_string()) else {
            return QString::from("Invalid destination token; choose the folder again.");
        };
        self.send_selection_path(token.as_path().to_path_buf(), false)
    }
    fn move_selection_to_token(self: Pin<&mut Self>, dest: &QString) -> QString {
        let Some(token) = gust_core::location::PathToken::parse(&dest.to_string()) else {
            return QString::from("Invalid destination token; choose the folder again.");
        };
        self.send_selection_path(token.as_path().to_path_buf(), true)
    }

    fn drag_mime_json(&self) -> QString {
        use gust_core::clipboard::{gnome_payload, uri_list_payload, ClipVerb};
        if self.selection_pending {
            return QString::from(
                &serde_json::json!({
                    "uris": "", "text": "", "gnome": "",
                    "refusal": "Selection is still being applied; wait and try again."
                })
                .to_string(),
            );
        }
        let p = &self.drag_payload;
        let text = p
            .iter()
            .map(|x| x.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        QString::from(&format!(
            r#"{{"uris":{},"text":{},"gnome":{}}}"#,
            Self::json_str(&uri_list_payload(p)),
            Self::json_str(&text),
            Self::json_str(&gnome_payload(ClipVerb::Copy, p)),
        ))
    }

    fn drop_enter(mut self: Pin<&mut Self>) {
        // /proc answers from the kernel's tables: no file is touched here.
        let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        self.as_mut().rust_mut().drag_mounts = gust_core::drop::mount_points(&mounts);
    }

    fn drag_end(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().drag_hold = false;
        self.as_mut().drain_projection();
        self.as_mut().rust_mut().drag_payload.clear();
    }

    fn uri_plan(
        &self,
        row: i32,
        dest: &QString,
        uris: &QString,
        mode: i32,
        gust: bool,
    ) -> gust_core::drop::DropPlan {
        use gust_core::drop::{
            default_action, paths_from_uri_list, plan_drop, DropAction, DropPlan,
        };
        let sources = paths_from_uri_list(&uris.to_string());
        if sources.is_empty() {
            return DropPlan::Nothing;
        }
        let dest = dest.to_string();
        let (target, is_dir) = if !dest.is_empty() {
            (PathBuf::from(dest), true)
        } else {
            match self.drop_target(row) {
                Some(t) => t,
                None => return DropPlan::Refused("cannot drop here".into()),
            }
        };
        let folder = if is_dir {
            target.clone()
        } else {
            target.parent().map(|p| p.to_path_buf()).unwrap_or_default()
        };
        let action = match Self::drag_mode(mode) {
            Some(a) => a,
            // Another Gust window: the same rule as a drop inside one.
            None if gust => default_action(&self.drag_mounts, &sources, &folder),
            // Another application cannot say what it meant: copy.
            None => DropAction::Copy,
        };
        plan_drop(&sources, &target, is_dir, action)
    }

    fn uri_preview(
        &self,
        row: i32,
        dest: &QString,
        uris: &QString,
        mode: i32,
        gust: bool,
    ) -> QString {
        Self::describe_plan(self.uri_plan(row, dest, uris, mode, gust))
    }

    fn uri_drop(
        self: Pin<&mut Self>,
        row: i32,
        dest: &QString,
        uris: &QString,
        mode: i32,
        gust: bool,
    ) -> QString {
        let plan = self.as_ref().uri_plan(row, dest, uris, mode, gust);
        if matches!(plan, gust_core::drop::DropPlan::Nothing) {
            return QString::default();
        }
        self.perform_drop(plan)
    }

    fn drop_uris(mut self: Pin<&mut Self>, row: i32, uris: &QString, as_move: bool) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        use gust_core::drop::{paths_from_uri_list, plan_drop, DropAction, DropPlan};
        if self.as_ref().job.is_some() {
            return QString::from("another operation is still running");
        }
        // Only URIs we can resolve to real local paths. Dragged text from
        // another application is not a file operation.
        let sources = paths_from_uri_list(&uris.to_string());
        if sources.is_empty() {
            return QString::from("nothing droppable there");
        }
        let Some((target, is_dir)) = self.as_ref().drop_target(row) else {
            return QString::from("cannot drop here");
        };
        let action = if as_move {
            DropAction::Move
        } else {
            DropAction::Copy
        };
        match plan_drop(&sources, &target, is_dir, action) {
            DropPlan::Perform {
                action,
                sources,
                destination,
                ..
            } => {
                let req = match action {
                    DropAction::Copy => gust_ops::jobs::Request::Copy {
                        sources,
                        dest_dir: destination,
                    },
                    DropAction::Move => gust_ops::jobs::Request::Move {
                        sources,
                        dest_dir: destination,
                    },
                    DropAction::Link => return QString::from("Link here makes links, not copies"),
                };
                self.begin_transfer(req, false)
            }
            DropPlan::Refused(why) => QString::from(&why),
            DropPlan::Nothing => QString::default(),
        }
    }

    // --- direct operations ----------------------------------------------

    fn rename_row(mut self: Pin<&mut Self>, row: i32, new_name: &QString) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if self.as_ref().job.is_some() {
            return QString::from("another operation is still running");
        }
        let Some(path) = self.as_ref().path_of_row(row) else {
            return QString::from("no such row");
        };
        let name = std::ffi::OsString::from(new_name.to_string());
        if path.file_name() == Some(name.as_os_str()) {
            return QString::default();
        }
        match gust_ops::attrs::rename_recorded(&path, &name) {
            Ok(made) => {
                {
                    let mut state = self.as_mut().rust_mut();
                    state.last_job = None;
                    state.last_trashed_batch.clear();
                    state.last_bulk_rename.clear();
                    state.last_link = None;
                    state.last_modes.clear();
                    state.last_extra = UndoExtra::Renamed(made);
                }
                self.as_mut().relist_focusing(name);
                QString::default()
            }
            Err(gust_ops::engine::OpError::Conflict(_)) => {
                QString::from("a file with that name already exists")
            }
            Err(e) => QString::from(&format!("{e}")),
        }
    }

    /// The files a bulk rename would act on, in the order shown on screen.
    ///
    /// `target_paths` already resolves the selection against the VISIBLE
    /// entries, so the order is the user's current sort — numbering that
    /// matches nothing on screen would be useless. Selection stores names,
    /// not indices, which is why this cannot be done by index arithmetic.
    fn bulk_targets(&self, row: i32) -> Vec<std::path::PathBuf> {
        if self.selection.is_empty() {
            return self.path_of_row(row).into_iter().collect();
        }
        self.target_paths()
    }

    fn bulk_preview(&self, row: i32, pattern: &QString) -> QString {
        let Some(dir) = self.key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from(r#"{"ok":false,"summary":"Not a folder"}"#);
        };
        let files = self.bulk_targets(row);
        let plan = gust_ops::bulk::plan(&dir, &files, &pattern.to_string());

        let mut rows = String::from("[");
        for (i, r) in plan.renames.iter().take(200).enumerate() {
            if i > 0 {
                rows.push(',');
            }
            rows.push_str(&format!(
                r#"{{"from":{},"to":{},"unchanged":{}}}"#,
                Self::json_str(&r.old_name),
                Self::json_str(&r.new_name),
                r.unchanged
            ));
        }
        rows.push(']');

        let mut problems = String::from("[");
        for (i, p) in plan.problems.iter().take(50).enumerate() {
            if i > 0 {
                problems.push(',');
            }
            problems.push_str(&Self::json_str(&p.message()).to_string());
        }
        problems.push(']');

        QString::from(format!(
            r#"{{"ok":{},"summary":{},"changing":{},"rows":{},"problems":{}}}"#,
            plan.is_safe(),
            Self::json_str(&plan.summary()),
            plan.changing(),
            rows,
            problems
        ))
    }

    fn bulk_apply(mut self: Pin<&mut Self>, row: i32, pattern: &QString) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from("This place cannot be renamed in.");
        };
        let files = self.as_ref().bulk_targets(row);
        let plan = gust_ops::bulk::plan(&dir, &files, &pattern.to_string());
        self.bulk_execute(dir, plan)
    }

    fn bulk_names(&self, row: i32) -> QString {
        let names: Vec<String> = self
            .bulk_targets(row)
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        if names.iter().any(|n| n.contains('\n') || n.contains('\r')) {
            return QString::default();
        }
        QString::from(names.join("\n"))
    }

    /// The card's text as one name per line. A trailing newline (an editor
    /// adds one) is not an extra empty name.
    fn split_names(text: &str) -> Vec<String> {
        let t = text.strip_suffix('\n').unwrap_or(text);
        t.split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect()
    }

    fn bulk_check(&self, row: i32, names: &QString) -> QString {
        let Some(dir) = self.key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from(
                r#"{"ok":false,"summary":"Not a folder","changing":0,"lines":[]}"#,
            );
        };
        let files = self.bulk_targets(row);
        let plan = gust_ops::bulk::plan_names(&dir, &files, &Self::split_names(&names.to_string()));
        let lines: Vec<String> = plan
            .line_problems
            .iter()
            .map(|l| match l {
                Some(m) => Self::json_str(m),
                None => "null".into(),
            })
            .collect();
        QString::from(format!(
            r#"{{"ok":{},"summary":{},"changing":{},"lines":[{}]}}"#,
            plan.is_safe(),
            Self::json_str(&plan.summary()),
            plan.changing(),
            lines.join(",")
        ))
    }

    fn bulk_apply_names(mut self: Pin<&mut Self>, row: i32, names: &QString) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from("This place cannot be renamed in.");
        };
        let files = self.as_ref().bulk_targets(row);
        let plan = gust_ops::bulk::plan_names(&dir, &files, &Self::split_names(&names.to_string()));
        self.bulk_execute(dir, plan)
    }

    /// Run a bulk rename plan and record its one-step Undo.
    fn bulk_execute(
        mut self: Pin<&mut Self>,
        dir: std::path::PathBuf,
        plan: gust_ops::bulk::RenamePlan,
    ) -> QString {
        // The plan is rebuilt by the caller rather than carried from the
        // preview: the folder may have changed while the card was open, and
        // renaming against a stale plan is how a bystander gets overwritten.
        if !plan.is_safe() {
            return QString::from(plan.summary());
        }

        let outcome = gust_ops::bulk::execute(&dir, &plan);

        // One journal entry, not forty: one Ctrl+Z undoes one user action.
        if !outcome.done.is_empty() {
            self.as_mut().rust_mut().last_bulk_rename = outcome.done.clone();
            self.as_mut().rust_mut().last_link = None;
            self.as_mut().rust_mut().last_modes.clear();
            self.as_mut().rust_mut().last_extra = UndoExtra::None;
        }
        self.as_mut()
            .submit_selection(crate::projection::Gesture::Clear);
        self.as_mut().reload();

        let msg = outcome.summary();
        self.as_mut().set_status(QString::from(&msg));
        if outcome.failed.is_empty() {
            QString::default()
        } else {
            QString::from(outcome.failed.join(", "))
        }
    }

    fn new_folder(self: Pin<&mut Self>, name: &QString) -> QString {
        let mode = std::env::var("GUST_CHOOSER").unwrap_or_default();
        self.make_folder(name, &mode)
    }

    /// `dialog` is the chooser mode, or "" in an ordinary window.
    pub(super) fn make_folder(mut self: Pin<&mut Self>, name: &QString, dialog: &str) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from("cannot create a folder here");
        };
        let raw = std::ffi::OsString::from(name.to_string());
        if let Err(e) = gust_ops::recursive::validate_name(&raw) {
            return QString::from(&format!("{e}"));
        }
        let target = dir.join(&raw);
        if target.exists() {
            return QString::from("a file with that name already exists");
        }
        match std::fs::create_dir(&target) {
            Ok(()) => {
                let chooses = dialog == "open-folder" || dialog.starts_with("save");
                if chooses {
                    self.as_mut().rust_mut().made_folder = Some(LocationKey::local(&target));
                }
                // A Save goes into the folder on screen, so go there. So does
                // a folder that this list would not show.
                let r = self.as_ref();
                let listed = !r.finding
                    && r.filter.is_empty()
                    && (r.show_hidden || !crate::cli::is_hidden_name(&raw));
                if chooses && (dialog != "open-folder" || !listed) {
                    self.as_mut().navigate_path(target);
                } else {
                    self.as_mut().relist_focusing(raw);
                }
                QString::default()
            }
            Err(e) => QString::from(&gust_ops::engine::plain_io_message(&e)),
        }
    }

    /// After every publication: has the folder just made in a dialog become
    /// its choice? Selects it once the list has it.
    pub(super) fn settle_made_folder(mut self: Pin<&mut Self>) {
        let r = self.as_ref();
        let Some(made) = r.made_folder.clone() else {
            return;
        };
        let inside = r.requested_key == made;
        let chosen = if inside {
            if r.key != made || !r.settled {
                return;
            }
            true
        } else {
            let name = made.as_path().and_then(Path::file_name);
            let name = name.map(std::ffi::OsStr::to_owned).unwrap_or_default();
            let beside = r.requested_key == r.key && r.key.join(&name) == made;
            if beside && (r.focus_name.as_ref() == Some(&name) || r.selection_pending) {
                return;
            }
            if beside && r.selection.names_vec() == [name.clone()] {
                true
            } else if beside && r.entry_at(r.cursor).is_some_and(|e| e.name == name) {
                let row = r.cursor;
                self.as_mut().sel_only(row);
                if self.as_ref().selection_pending {
                    return;
                }
                false
            } else {
                false
            }
        };
        self.as_mut().rust_mut().made_folder = None;
        self.folder_made(chosen);
    }

    fn duplicate_row(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if self.as_ref().job.is_some() {
            return QString::from("another operation is still running");
        }
        let Some(src) = self.as_ref().path_of_row(row) else {
            return QString::from("no such row");
        };
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from("cannot duplicate here");
        };
        let Some(base) = src.file_name().map(|n| n.to_os_string()) else {
            return QString::from("no file name");
        };
        // Resolve a free "(copy)" name through the parent's descriptor.
        let Ok((parent, _)) = gust_ops::anchor::resolve_parent(&dir.join("probe")) else {
            return QString::from("cannot read this folder");
        };
        let Ok(new_name) = gust_ops::recursive::unique_copy_name(&parent, &base) else {
            return QString::from("cannot find a free name");
        };
        let dest_path = dir.join(&new_name);

        // CopyAs lands the copy directly under its "(copy)" name — no
        // temporary name, so a crash cannot leave a half-named duplicate.
        let id = gust_ops::journal::new_job_id("dup");
        self.as_mut().rust_mut().clipboard_read.cancel();
        let handle = gust_ops::jobs::start_journalled(
            id,
            gust_ops::jobs::Request::CopyAs {
                source: src,
                dest_path,
            },
            gust_ops::journal::ConflictPolicy::Ask,
            Self::production_journal(),
        );
        self.as_mut().rust_mut().job = Some(handle);
        QString::default()
    }

    // --- job lifecycle ---------------------------------------------------

    fn job_running(&self) -> bool {
        self.job.is_some()
    }

    fn job_stopping(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| j.cancel_requested() && !j.is_finished())
    }

    fn archive_running(&self) -> bool {
        self.archive_work.is_running()
    }

    fn permissions_running(&self) -> bool {
        self.perms_work.is_running()
    }

    fn work_on_place(&self, kind: QString, name: QString) -> QString {
        let name = name.to_string();
        // Each of these is a path computed from the runtime directory; none
        // of them looks at the mount itself.
        let mount = match kind.to_string().as_str() {
            "ssh" => gust_remote::mount::mount_point_for(&name),
            "tailnet" => gust_remote::tailscale::mount_point(&name),
            "cloud" => Self::cloud_mount_point(&name),
            _ => None,
        };
        let Some(mount) = mount else {
            return QString::default();
        };
        if self.sharing_busy && crate::place_work::touches(&self.sharing_work.active_paths, &mount)
        {
            return QString::from(if self.sharing_work.cancel.is_cancelled() {
                "stopping"
            } else {
                "transfer"
            });
        }
        if let Some(job) = self.job.as_ref() {
            if crate::place_work::touches(&crate::place_work::job_paths(job), &mount) {
                return QString::from(if self.job_stopping() {
                    "stopping"
                } else {
                    "transfer"
                });
            }
        }
        if crate::place_work::touches(&self.trash_paths, &mount) {
            return QString::from("trash");
        }
        if self.archive_work.touches(&mount) {
            return QString::from("archive");
        }
        if self.perms_work.touches(&mount) {
            return QString::from("permissions");
        }
        QString::default()
    }

    // --- selection --------------------------------------------------------

    /// The entries the user can currently see, in display order.
    fn visible_entries(&self) -> Vec<&Entry> {
        self.visible
            .iter()
            .filter_map(|i| self.all.get(*i))
            .collect()
    }

    /// Publish the selection summary and repaint the selected flags.
    ///
    /// Every selection mutation funnels through here, so the displayed count
    /// cannot drift from the real one — three separate handlers forgot to
    /// announce a change before this was centralised.
    fn refresh_selection_flags(mut self: Pin<&mut Self>) {
        let summary = self.as_ref().sel_summary();
        self.as_mut().set_selection_text(summary);

        let n = self.as_ref().visible.len() as i32;
        if n == 0 {
            return;
        }
        let root = cxx_qt_lib::QModelIndex::default();
        // Safety: all four calls run on the GUI thread, inside an invokable.
        unsafe {
            let top = self.as_ref().index(0, 0, &root);
            let bottom = self.as_ref().index(n - 1, 0, &root);
            let mut roles = cxx_qt_lib::QVector::<i32>::default();
            roles.append(ROLE_SELECTED);
            self.as_mut().data_changed(&top, &bottom, &roles);
        }
    }

    fn sel_toggle(mut self: Pin<&mut Self>, row: i32) {
        let Some(name) = self.as_ref().entry_at(row).map(|e| e.name.clone()) else {
            return;
        };
        self.as_mut().set_cursor(row);
        self.submit_selection(crate::projection::Gesture::Toggle(name));
    }
    fn sel_only(mut self: Pin<&mut Self>, row: i32) {
        let Some(name) = self.as_ref().entry_at(row).map(|e| e.name.clone()) else {
            return;
        };
        self.as_mut().set_cursor(row);
        self.submit_selection(crate::projection::Gesture::Only(name));
    }
    fn sel_range_to(mut self: Pin<&mut Self>, row: i32) {
        let from = self.as_ref().cursor.max(0) as usize;
        let to = (row.max(0) as usize).min(self.as_ref().visible.len().saturating_sub(1));
        self.as_mut().set_cursor(to as i32);
        self.submit_selection(crate::projection::Gesture::Range { from, to });
    }
    fn sel_all(self: Pin<&mut Self>) {
        self.submit_selection(crate::projection::Gesture::All);
    }
    fn sel_clear(self: Pin<&mut Self>) {
        self.submit_selection(crate::projection::Gesture::Clear);
    }
    fn sel_invert(self: Pin<&mut Self>) {
        self.submit_selection(crate::projection::Gesture::Invert);
    }
    fn band_begin(mut self: Pin<&mut Self>, additive: bool) {
        self.as_mut().rust_mut().band_active = false;
        if self.as_mut().refuse_pending_selection() {
            return;
        }
        let old = self.as_mut().rust_mut().band_base.take();
        if let Err(old) = self.as_ref().runtime.retire_selection(old) {
            self.as_mut().rust_mut().band_base = old;
            self.as_mut().set_status(QString::from(
                "Selection cleanup is busy; start the rectangle again once it finishes.",
            ));
            return;
        }
        let base = Some(std::sync::Arc::new(crate::projection::BandBase {
            selection: additive.then(|| self.as_ref().frame.selection.clone()),
        }));
        let mut state = self.as_mut().rust_mut();
        state.band_base = base;
        state.band_active = true;
        state.band_rectangle = None;
    }
    fn band_update(self: Pin<&mut Self>, r1: i32, r2: i32, c1: i32, c2: i32, cols: i32) {
        let cols = cols.max(1) as usize;
        self.submit_band(vec![crate::projection::BandRect {
            lo: r1.min(r2).max(0) as usize,
            hi: r1.max(r2).max(0) as usize,
            left: c1.min(c2).clamp(0, cols as i32 - 1) as usize,
            right: c1.max(c2).clamp(0, cols as i32 - 1) as usize,
            cols,
        }]);
    }

    fn band_rows(self: Pin<&mut Self>, ranges: &cxx_qt_lib::QVector<i32>) {
        let ends: Vec<_> = ranges.iter().map(|&row| row.max(0) as usize).collect();
        let rectangles = ends
            .chunks_exact(2)
            .map(|pair| crate::projection::BandRect {
                lo: 0,
                hi: 0,
                left: pair[0].min(pair[1]),
                right: pair[0].max(pair[1]),
                cols: 1,
            })
            .collect();
        self.submit_band(rectangles);
    }

    fn submit_band(mut self: Pin<&mut Self>, rectangles: Vec<crate::projection::BandRect>) {
        if !self.as_ref().band_active {
            return;
        }
        let covered = rectangles.iter().try_fold(0usize, |total, r| {
            total.checked_add((r.hi - r.lo + 1).checked_mul(r.right - r.left + 1)?)
        });
        if rectangles.iter().any(|r| r.cols > 4096) || covered.is_none_or(|n| n > 4096) {
            self.as_mut().set_status(QString::from(
                "Selection rectangle is too large; narrow it and try again.",
            ));
            return;
        }
        if self.as_ref().band_rectangle.as_ref() == Some(&rectangles) {
            return;
        }
        let Some(base) = self.as_ref().band_base.clone() else {
            return;
        };
        let all = self.as_ref().frame.all.clone();
        let visible = self.as_ref().frame.visible.clone();
        if self
            .as_mut()
            .submit_selection(crate::projection::Gesture::Band {
                base,
                all,
                visible,
                rectangles: rectangles.clone(),
            })
        {
            self.as_mut().rust_mut().band_rectangle = Some(rectangles);
        }
    }

    fn key_action(&self, preset: &QString, key: i32, mods: i32) -> QString {
        use gust_core::keymap::{action_for, Preset};
        let p = Preset::parse(&preset.to_string()).unwrap_or(Preset::Standard);
        QString::from(&action_for(p, key as u32, mods as u32).unwrap_or_default())
    }

    fn keymap_json(&self, preset: &QString) -> QString {
        use gust_core::keymap::{keymap_json, Preset};
        let p = Preset::parse(&preset.to_string()).unwrap_or(Preset::Standard);
        QString::from(&keymap_json(p))
    }

    fn new_file(mut self: Pin<&mut Self>, name: &QString, ticket: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let model = self.as_ref();
        let Some(dir) = model
            .key
            .as_path()
            .filter(|_| model.key == model.requested_key)
            .map(Path::to_path_buf)
        else {
            return QString::from("cannot create a file here");
        };
        let raw = std::ffi::OsString::from(name.to_string());
        if let Err(e) = gust_ops::recursive::validate_name(&raw) {
            return QString::from(&format!("{e}"));
        }
        if self.as_ref().new_file_work.is_some() {
            return QString::from("another operation is still running");
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("cannot create a file here");
        };
        let cancel = CancelToken::new();
        let worker_cancel = cancel.clone();
        let epoch = self.as_ref().navigation_epoch;
        #[cfg(test)]
        let before_io = self.as_mut().rust_mut().new_file_before_io.take();
        let spawned = std::thread::Builder::new()
            .name("gust-create-file".into())
            .spawn(move || {
                if worker_cancel.is_cancelled() {
                    return;
                }
                #[cfg(test)]
                if let Some(before_io) = before_io {
                    before_io();
                }
                let result = gust_ops::create::new_empty_file(&dir, &raw);
                let _ = thread.queue(move |mut model| {
                    if worker_cancel.is_cancelled() || model.as_ref().navigation_epoch != epoch {
                        return;
                    }
                    model.as_mut().rust_mut().new_file_work = None;
                    if result.is_ok() {
                        model.as_mut().relist_focusing(raw);
                    }
                    model.new_file_finished(
                        ticket,
                        QString::from(&result.err().unwrap_or_default()),
                    );
                });
            });
        if spawned.is_err() {
            return QString::from("cannot create a file here");
        }
        self.as_mut().rust_mut().new_file_work = Some((ticket, cancel));
        QString::default()
    }

    fn refresh_templates(mut self: Pin<&mut Self>) {
        if admin_session() || chooser_session() || self.as_ref().templates_loading {
            return;
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        let cancel = self.as_ref().template_cancel.clone();
        let revision = self.as_ref().template_revision.wrapping_add(1);
        self.as_mut().rust_mut().templates_loading = true;
        let started = std::thread::Builder::new()
            .name("gust-list-templates".into())
            .spawn(move || {
                let paths = user_templates(&cancel);
                let rows: Vec<_> = paths
                    .iter()
                    .enumerate()
                    .filter_map(|(index, path)| {
                        let name = path.file_name()?;
                        Some(serde_json::json!({
                            "label": gust_core::location::escape_for_display(name),
                            "token": format!("{revision}:{index}"),
                        }))
                    })
                    .collect();
                let json = serde_json::Value::Array(rows).to_string();
                let _ = thread.queue(move |mut model| {
                    if cancel.is_cancelled() {
                        return;
                    }
                    model.as_mut().rust_mut().templates_loading = false;
                    if paths == model.as_ref().template_paths {
                        return;
                    }
                    {
                        let mut state = model.as_mut().rust_mut();
                        state.template_revision = revision;
                        state.template_paths = paths;
                    }
                    model.as_mut().set_template_items(QString::from(&json));
                });
            });
        if started.is_err() {
            self.as_mut().rust_mut().templates_loading = false;
        }
    }

    fn create_from_template(
        mut self: Pin<&mut Self>,
        token: &QString,
        destination: &QString,
        name: &QString,
    ) -> QString {
        let model = self.as_ref();
        if admin_session() || chooser_session() || model.finding {
            return QString::from("Templates are unavailable here.");
        }
        if model.template_creating {
            return QString::from("A new file is already being created.");
        }
        let key = model.key.clone();
        let destination = LocationKey::from_token(&destination.to_string());
        let Some(dir) = key
            .as_path()
            .filter(|_| destination.as_ref() == Some(&key) && key == model.requested_key)
            .map(Path::to_path_buf)
        else {
            return QString::from("The destination changed. Choose the template again.");
        };
        let token = token.to_string();
        let Some(template) = token
            .split_once(':')
            .and_then(|(revision, index)| {
                Some((revision.parse::<u64>().ok()?, index.parse::<usize>().ok()?))
            })
            .filter(|(revision, _)| *revision == model.template_revision)
            .and_then(|(_, index)| model.template_paths.get(index))
            .cloned()
        else {
            return QString::from("The templates changed. Choose the template again.");
        };
        let raw = std::ffi::OsString::from(name.to_string());
        if let Err(error) = gust_ops::recursive::validate_name(&raw) {
            return QString::from(&error.to_string());
        }
        let Some(thread) = model.qt_thread_handle() else {
            return QString::from("Could not start creating the file.");
        };
        let cancel = model.template_cancel.clone();
        let navigation_epoch = model.navigation_epoch;
        let started = std::thread::Builder::new()
            .name("gust-create-from-template".into())
            .spawn(move || {
                let timeout = std::time::Duration::from_secs(2);
                let ready = std::iter::once(dir.as_path())
                    .chain(template.parent())
                    .all(|path| {
                        !cancel.is_cancelled()
                            && gust_core::stall::probe_if_risky(path, timeout).is_responsive()
                    });
                if cancel.is_cancelled() {
                    return;
                }
                let result = if ready {
                    gust_ops::create::new_from_template(&dir, &raw, &template)
                } else {
                    Err("The template or its destination is unavailable.".to_string())
                };
                let _ = thread.queue(move |mut model| {
                    model.as_mut().rust_mut().template_creating = false;
                    let shown = gust_core::location::escape_for_display(&raw);
                    if result.is_ok()
                        && model.as_ref().key == key
                        && model.as_ref().requested_key == key
                        && model.as_ref().navigation_epoch == navigation_epoch
                    {
                        model.as_mut().relist_focusing(raw);
                    }
                    model.as_mut().template_created(
                        QString::from(&shown),
                        QString::from(&result.err().unwrap_or_default()),
                    );
                });
            });
        if started.is_err() {
            return QString::from("Could not start creating the file.");
        }
        self.as_mut().rust_mut().template_creating = true;
        QString::default()
    }

    fn device_here(&self) -> QString {
        let Some(here) = self.key.as_path() else {
            return QString::default();
        };
        let cache = devices_cache().lock().unwrap_or_else(|e| e.into_inner());
        let device = cache
            .observed
            .iter()
            .map(|row| row.device())
            .filter_map(|d| {
                d.mount_point
                    .as_ref()
                    .filter(|mount| here.starts_with(mount))
                    .map(|mount| (d, mount))
            })
            .max_by_key(|(_, mount)| mount.components().count());
        QString::from(device.map_or("", |(d, _)| d.path.as_str()))
    }

    fn sel_contains(&self, row: i32) -> bool {
        self.entry_at(row)
            .map(|e| self.selection.contains(&e.name))
            .unwrap_or(false)
    }

    fn selection_summary(&self) -> QString {
        let mut chosen: Vec<&Entry> = self
            .selection
            .names()
            // This runs as the page is drawn; past this many, a sample.
            .take(20_000)
            .filter_map(|name| self.all.name_index.get(name).and_then(|&i| self.all.get(i)))
            .collect();
        let place = |e: &Entry| {
            self.all
                .name_index
                .get(&e.name)
                .and_then(|&i| self.frame.row_of.get(i).copied())
                .unwrap_or(i32::MAX)
        };
        let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
        let mut tags = u8::MAX;
        for e in &chosen {
            *kinds.entry(gust_core::peek::listed_kind(e)).or_default() += 1;
            tags &= e.meta.map_or(0, |m| m.tags);
        }
        let mut kinds: Vec<_> = kinds.into_iter().collect();
        kinds.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        kinds.truncate(8);
        if chosen.len() > 6 {
            chosen.select_nth_unstable_by_key(5, |e| place(e));
            chosen.truncate(6);
        }
        chosen.sort_by_key(|e| place(e));
        let first: Vec<_> = chosen
            .iter()
            .map(|e| {
                serde_json::json!({
                    "look": self.icon_key_of(e), "d": e.kind == EntryKind::Dir,
                    "thumb": self.thumbs.get(&e.name).map(String::as_str).unwrap_or(""),
                })
            })
            .collect();
        let tags = if self.selection.is_empty() { 0 } else { tags };
        QString::from(
            &serde_json::json!({
                "first": first, "kinds": kinds, "tags": gust_core::tags::keys_of(tags).join(","),
            })
            .to_string(),
        )
    }

    fn sel_count(&self) -> i32 {
        self.selection.len() as i32
    }

    fn sel_summary(&self) -> QString {
        QString::from(&self.frame.summary)
    }

    /// Prepare folder suggestions for this location without probing remotes.
    fn jump_prepare(mut self: Pin<&mut Self>) {
        self.as_ref().jump_cancel.cancel();
        let Some(current) = self.as_ref().key.as_path().map(PathBuf::from) else {
            return;
        };
        let gen = self.as_ref().generation;
        let places = self.as_ref().places_json.to_string();
        self.as_mut().rust_mut().jump_request += 1;
        let request = self.as_ref().jump_request;
        self.as_mut().rust_mut().jump_cands.clear();
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        std::thread::Builder::new()
            .name("gust-jump".into())
            .spawn(move || {
                let context = crate::folder_jump::Context::load(&current, &places);
                let bookmarks: Vec<PathBuf> = gust_core::bookmarks::default_path()
                    .map(|f| gust_core::bookmarks::load(&f))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|b| b.uri.is_none())
                    .map(|b| b.path)
                    .collect();
                let mut cands = gust_core::jump::gather_with(&bookmarks, &|p| context.admit(p));
                context.augment(&mut cands);
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().generation != gen || model.as_ref().jump_request != request {
                        return;
                    }
                    model.as_mut().rust_mut().jump_cands = cands;
                    model.as_mut().rust_mut().jump_context = context;
                    let r = model.as_ref().jump_rev + 1;
                    model.as_mut().set_jump_rev(r);
                });
            })
            .ok();
    }

    fn jump_query(&self, query: &QString, limit: i32) -> QString {
        let q = query.to_string();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        QString::from(self.jump_context.query(
            &q,
            &self.jump_cands,
            limit.max(0) as usize,
            home.as_deref(),
        ))
    }

    fn jump_stop(self: Pin<&mut Self>) {
        self.as_ref().jump_cancel.cancel();
    }

    fn jump_complete(mut self: Pin<&mut Self>, typed: &QString) {
        self.as_ref().jump_cancel.cancel();
        let cancel = CancelToken::new();
        self.as_mut().rust_mut().jump_cancel = cancel.clone();
        let typed = typed.to_string();
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return;
        };
        std::thread::Builder::new()
            .name("gust-complete".into())
            .spawn(move || {
                let home = std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_default();
                let Some(dir) = gust_core::jump::completion_dir(&typed, &home) else {
                    return;
                };
                // Tab explicitly asks for this path. Probe on the worker so
                // connected folders complete too, without blocking the UI.
                if cancel.is_cancelled()
                    || !gust_core::stall::probe_if_risky(&dir, std::time::Duration::from_secs(4))
                        .is_responsive()
                {
                    return;
                }
                let kids: Vec<String> = std::fs::read_dir(&dir)
                    .map(|rd| {
                        rd.take_while(|_| !cancel.is_cancelled())
                            .flatten()
                            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                            .map(|e| e.file_name().to_string_lossy().into_owned())
                            .take(5000)
                            .collect()
                    })
                    .unwrap_or_default();
                let done = gust_core::jump::complete(&typed, &kids).unwrap_or_default();
                let _ = thread.queue(move |mut model| {
                    if cancel.is_cancelled() {
                        return;
                    }
                    model
                        .as_mut()
                        .set_jump_completion(QString::from(&format!("{typed}\n{done}")));
                });
            })
            .ok();
    }

    fn custom_targets(&self) -> Vec<gust_core::actions::Target> {
        if self.selection_pending {
            return Vec::new();
        }
        // The palette asks this on every keystroke. Use the listing's kinds;
        // statting the cursor here would freeze typing on a lost connection.
        let target = |entry: &Entry| {
            let path = self.key.join(&entry.name).as_path()?.to_path_buf();
            Some(gust_core::actions::Target {
                path,
                is_dir: entry.kind == EntryKind::Dir,
            })
        };
        if self.selection.is_empty() {
            return self
                .entry_at(self.cursor)
                .and_then(target)
                .into_iter()
                .collect();
        }
        self.visible_entries()
            .into_iter()
            .filter(|entry| self.selection.contains(&entry.name))
            .filter_map(target)
            .collect()
    }

    fn custom_actions_json(&self) -> QString {
        if self.selection_pending {
            return QString::from(
                &serde_json::json!({
                    "actions": [],
                    "problems": ["Selection is still being applied; wait and try again."]
                })
                .to_string(),
            );
        }
        #[cfg(test)]
        CUSTOM_ACTION_ENUMERATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(dir) = gust_core::actions::actions_dir() else {
            return QString::from(r#"{"actions":[],"problems":[]}"#);
        };
        let (acts, problems) = gust_core::actions::load(&dir);
        let targets = self.custom_targets();
        let rows: Vec<String> = acts
            .iter()
            .filter(|a| a.applies_to(&targets))
            .map(|a| {
                format!(
                    "{{\"id\":{},\"name\":{}}}",
                    Self::json_str(&a.id),
                    Self::json_str(&a.name)
                )
            })
            .collect();
        let probs: Vec<String> = problems
            .iter()
            .map(|p| Self::json_str(p).to_string())
            .collect();
        QString::from(&format!(
            "{{\"actions\":[{}],\"problems\":[{}]}}",
            rows.join(","),
            probs.join(",")
        ))
    }

    fn run_custom_action(mut self: Pin<&mut Self>, id: &QString) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if admin_session() {
            return QString::from(ADMIN_REFUSAL);
        }
        let Some(dir) = gust_core::actions::actions_dir() else {
            return QString::from("no actions folder");
        };
        let id = id.to_string();
        let (acts, _) = gust_core::actions::load(&dir);
        let Some(act) = acts.into_iter().find(|a| a.id == id) else {
            return QString::from("that action no longer exists");
        };
        let targets = self.as_ref().custom_targets();
        if !act.applies_to(&targets) {
            return QString::from(&format!("{} does not apply to this selection", act.name));
        }
        let runs = act.argvs(&targets);
        if runs.len() > gust_core::open::with::MAX_OPEN_AT_ONCE {
            return QString::from(&format!(
                "{} would run {} times; select at most {}",
                act.name,
                runs.len(),
                gust_core::open::with::MAX_OPEN_AT_ONCE
            ));
        }
        if gust_core::open::which(&runs[0][0]).is_none() {
            return QString::from(&format!("{} is not installed", runs[0][0]));
        }
        let cwd = self.as_ref().key.as_path().map(|p| p.to_path_buf());
        let mut started = 0usize;
        for argv in &runs {
            let mut cmd = std::process::Command::new(&argv[0]);
            gust_core::childenv::for_user_app(&mut cmd)
                .args(&argv[1..])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            if let Some(d) = &cwd {
                cmd.current_dir(d);
            }
            match cmd.spawn() {
                Ok(mut child) => {
                    started += 1;
                    // Reap it: a finished action must not linger as a zombie.
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                }
                Err(e) => return QString::from(&format!("{}: {e}", act.name)),
            }
        }
        self.as_mut().set_status(QString::from(&format!(
            "Ran {} on {} item{}",
            act.name,
            targets.len(),
            if targets.len() == 1 { "" } else { "s" }
        )));
        let _ = started;
        QString::default()
    }

    fn run_prepare(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        self.as_mut().rust_mut().pending_run = None;
        let captured = (|| {
            let model = self.as_ref();
            let entry = model.entry_at(row).ok_or("nothing to run here")?;
            let md = entry.meta.ok_or("file details are still loading")?;
            let path = self
                .as_ref()
                .path_of_row(row)
                .ok_or("nothing to run here")?;
            let state =
                match gust_core::open::program_state(&path, md.mode, entry.kind == EntryKind::File)
                {
                    gust_core::open::ProgramState::Runnable => "run",
                    gust_core::open::ProgramState::NeedsPermission => "allow",
                    gust_core::open::ProgramState::NotAProgram => {
                        return Err("this file opens in an application — use Open instead of Run")
                    }
                };
            Ok((
                gust_core::open::RunTarget::from_snapshot(path, md),
                entry.display_name(),
                state,
            ))
        })();
        let (target, name, state) = match captured {
            Ok(value) => value,
            Err(error) => return QString::from(&serde_json::json!({"error": error}).to_string()),
        };
        let token = self.as_ref().run_token.checked_add(1).unwrap_or(1);
        let reply = serde_json::json!({"token": token, "name": name, "state": state});
        let mut r = self.as_mut().rust_mut();
        r.run_token = token;
        r.pending_run = Some((target, name));
        QString::from(&reply.to_string())
    }

    fn run_discard(mut self: Pin<&mut Self>, token: i32) {
        if token == self.as_ref().run_token {
            self.as_mut().rust_mut().pending_run = None;
        }
    }

    fn run_confirm(mut self: Pin<&mut Self>, token: i32, allow: bool) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if admin_session() {
            return QString::from(ADMIN_REFUSAL);
        }
        if token != self.as_ref().run_token {
            return QString::from("choose Run again");
        }
        let Some((target, name)) = self.as_mut().rust_mut().pending_run.take() else {
            return QString::from("choose Run again");
        };
        let spec = allow.then(|| {
            gust_ops::attrs::ModeSpec::change(0o100, 0).expect("a fixed, valid mode spec")
        });
        self.start_mode_change(0, vec![target.path.clone()], spec, Some((target, name)))
    }

    fn program_state(&self, row: i32) -> QString {
        match self.path_of_row(row) {
            Some(path) => Self::program_state_at(&path),
            None => QString::default(),
        }
    }

    fn program_state_at(path: &std::path::Path) -> QString {
        use gust_core::open::ProgramState;
        use std::os::unix::fs::MetadataExt;
        let Ok(md) = path.symlink_metadata() else {
            return QString::default();
        };
        QString::from(
            match gust_core::open::program_state(path, md.mode(), md.is_file()) {
                ProgramState::Runnable => "run",
                ProgramState::NeedsPermission => "allow",
                ProgramState::NotAProgram => "",
            },
        )
    }

    fn set_runnable(mut self: Pin<&mut Self>, on: bool) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        // The model retains the original OS bytes across reloads and row shifts.
        let Some(path) = self.as_ref().preview_path() else {
            return QString::from("that file is no longer shown here");
        };
        let spec = gust_ops::attrs::ModeSpec::change(
            if on { 0o100 } else { 0 },
            if on { 0 } else { 0o111 },
        )
        .expect("a fixed, valid mode spec");
        self.start_mode_change(0, vec![path], Some(spec), None)
    }

    /// Start a checked Run argv, detached, and say so in the status line.
    fn spawn_run(mut self: Pin<&mut Self>, argv: Vec<std::ffi::OsString>, name: &str) -> QString {
        if gust_core::open::which("xdg-terminal-exec").is_none() {
            return QString::from("no terminal launcher (xdg-terminal-exec) is installed");
        }
        match gust_core::childenv::for_user_app(&mut std::process::Command::new(&argv[0]))
            .args(&argv[1..])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                self.as_mut()
                    .set_status(QString::from(&format!("Running {name}")));
                QString::default()
            }
            Err(e) => QString::from(&format!("could not start the terminal: {e}")),
        }
    }

    fn set_clip(mut self: Pin<&mut Self>, paths: Vec<PathBuf>, mode: ClipMode) {
        {
            let mut r = self.as_mut().rust_mut();
            r.clipboard_read.clipboard_changed();
            r.clip_set = std::sync::Arc::new(paths.iter().cloned().collect());
            r.marked_count = paths.len();
            r.clipboard = Some((paths, mode));
        }
        self.as_mut().refresh_clip_marks();
        self.as_ref().runtime.marks(self.as_ref().clip_set.clone());
    }

    fn clear_clip(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().clipboard_read.clipboard_changed();
        self.forget_clip();
    }

    fn forget_clip(mut self: Pin<&mut Self>) {
        {
            let mut r = self.as_mut().rust_mut();
            r.clipboard_read.cancel();
            r.clipboard = None;
            r.clip_set = std::sync::Arc::default();
            r.marked_count = 0;
        }
        self.as_mut().refresh_clip_marks();
        self.as_ref().runtime.marks(self.as_ref().clip_set.clone());
    }

    /// Repaint the copied/cut mark on every row (only that role).
    fn refresh_clip_marks(mut self: Pin<&mut Self>) {
        let n = self.as_ref().visible.len() as i32;
        if n == 0 {
            return;
        }
        let root = cxx_qt_lib::QModelIndex::default();
        let mut roles = cxx_qt_lib::QVector::<i32>::default();
        roles.append(ROLE_CLIP);
        // Safety: GUI thread.
        unsafe {
            let top = self.as_ref().index(0, 0, &root);
            let bottom = self.as_ref().index(n - 1, 0, &root);
            self.as_mut().data_changed(&top, &bottom, &roles);
        }
    }

    fn set_tags(mut self: Pin<&mut Self>, op: &QString) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        use gust_ops::tags::TagOp;
        let op = match op.to_string().as_str() {
            "clear" => TagOp::Clear,
            n => match n.parse::<usize>() {
                Ok(i) if (1..=7).contains(&i) => TagOp::Toggle(i),
                _ => return QString::from("unknown tag"),
            },
        };
        let targets = self.as_ref().target_paths();
        if targets.is_empty() {
            return QString::from("Nothing to tag here");
        }
        // Local xattr calls, one per file: bounded by the selection. A
        // network folder is refused rather than risk a stalled UI thread.
        if let Some(dir) = self.as_ref().key.as_path() {
            if gust_core::stall::needs_probe(dir) {
                return QString::from("Tags can only be set on this computer's own drives.");
            }
        }
        let out = gust_ops::tags::set_tags(&targets, op);
        let n = out.changed.len();
        if n > 0 {
            let mut r = self.as_mut().rust_mut();
            r.last_extra = UndoExtra::Tags(out.changed.clone());
            r.last_modes.clear();
            r.last_link = None;
            r.last_job = None;
            r.last_bulk_rename.clear();
            r.last_trashed_batch.clear();
        }
        self.as_mut().reload();
        if n == 0 {
            if !out.failed.is_empty() {
                return QString::from(&out.failed.join("; "));
            }
            self.as_mut().set_status(QString::from("Nothing changed"));
            return QString::default();
        }
        let what = match op {
            TagOp::Clear => "Colours removed from".to_string(),
            TagOp::Toggle(i) => {
                let name = gust_core::tags::NAMES[i - 1];
                if out.changed.iter().any(|c| {
                    gust_core::tags::mask_of(
                        &c.after
                            .as_deref()
                            .map(gust_core::tags::parse)
                            .unwrap_or_default(),
                    ) & (1 << (i - 1))
                        != 0
                }) {
                    format!("{name} added to")
                } else {
                    format!("{name} removed from")
                }
            }
        };
        let mut msg = format!("{what} {n} item{}", if n == 1 { "" } else { "s" });
        if !out.failed.is_empty() {
            msg.push_str(&format!(" · not tagged: {}", out.failed.join("; ")));
        }
        self.as_mut().set_status(QString::from(&msg));
        QString::default()
    }

    fn set_owner(mut self: Pin<&mut Self>, spec: &QString) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let spec = match gust_ops::attrs::OwnerSpec::parse(&spec.to_string()) {
            Ok(s) => s,
            Err(e) => return QString::from(&e),
        };
        let targets = self.as_ref().target_paths();
        if targets.is_empty() {
            return QString::from("nothing to change");
        }
        let out = gust_ops::attrs::set_owners(&targets, spec);
        let n = out.changed.len();
        if n > 0 {
            let mut r = self.as_mut().rust_mut();
            r.last_extra = UndoExtra::Owners(out.changed);
            r.last_modes.clear();
            r.last_link = None;
            r.last_job = None;
            r.last_bulk_rename.clear();
            r.last_trashed_batch.clear();
        }
        self.as_mut().reload();
        if n == 0 {
            if !out.failed.is_empty() {
                return QString::from(&out.failed.join("; "));
            }
            self.as_mut()
                .set_status(QString::from("They already had that owner"));
            return QString::default();
        }
        let mut msg = format!("Owner changed on {n} item{}", if n == 1 { "" } else { "s" });
        if out.unchanged > 0 {
            msg.push_str(&format!(", {} already had it", out.unchanged));
        }
        if !out.failed.is_empty() {
            msg.push_str(&format!(
                "; {} not changed: {}",
                out.failed.len(),
                out.failed.join("; ")
            ));
        }
        msg.push_str("  ·  Ctrl+Z puts them back");
        self.as_mut().set_status(QString::from(&msg));
        QString::default()
    }

    fn target_name(&self) -> QString {
        self.target_paths()
            .into_iter()
            .next()
            .map(|p| QString::from(&display_file_name(&p)))
            .unwrap_or_default()
    }

    fn owner_text(&self) -> QString {
        use std::os::unix::fs::MetadataExt;
        let Some(p) = self.target_paths().into_iter().next() else {
            return QString::default();
        };
        let Ok(md) = p.symlink_metadata() else {
            return QString::default();
        };
        let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
        let group = std::fs::read_to_string("/etc/group").unwrap_or_default();
        QString::from(&gust_core::properties::owner_names(
            md.uid(),
            md.gid(),
            &passwd,
            &group,
        ))
    }

    fn paste_image(mut self: Pin<&mut Self>) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from("cannot paste here");
        };
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("cannot paste here");
        };
        self.as_mut().rust_mut().clipboard_read.cancel();
        std::thread::Builder::new()
            .name("gust-paste-image".into())
            .spawn(move || {
                use gust_core::clipboard::{read_image, ClipImage};
                let r = match read_image(gust_ops::create::PASTE_MAX_BYTES) {
                    ClipImage::None => Err("nothing to paste".to_string()),
                    ClipImage::Refused(w) => Err(w),
                    ClipImage::Image { bytes, ext } => {
                        let stamp = gust_core::properties::full_time(
                            gust_ops::journal::now_unix(),
                            gust_core::properties::local_offset_seconds(),
                        )
                        .replace(':', ".");
                        let name = gust_ops::create::pasted_image_name(&dir, &stamp, ext);
                        gust_ops::create::create_from_bytes(&dir, &name, &bytes)
                    }
                };
                let _ = thread.queue(move |model| Self::paste_image_done(model, r));
            })
            .ok();
        QString::default()
    }

    fn paste_image_done(mut self: Pin<&mut Self>, r: Result<gust_ops::create::Created, String>) {
        let op = QString::from("paste-image");
        match r {
            Ok(c) => {
                let name = c
                    .path
                    .file_name()
                    .map(|n| n.to_os_string())
                    .unwrap_or_default();
                let here = c.path.parent().map(|p| p.to_path_buf());
                let msg = format!("Saved {}  ·  Ctrl+Z removes it", name.to_string_lossy());
                {
                    let mut r = self.as_mut().rust_mut();
                    r.last_extra = UndoExtra::Created(c);
                    r.last_modes.clear();
                    r.last_link = None;
                    r.last_job = None;
                    r.last_bulk_rename.clear();
                    r.last_trashed_batch.clear();
                }
                if here.as_deref() == self.as_ref().key.as_path() {
                    self.as_mut().relist_focusing(name);
                }
                self.as_mut()
                    .place_done(op, QString::from(&msg), QString::default());
            }
            Err(e) => self
                .as_mut()
                .place_done(op, QString::default(), QString::from(&e)),
        }
    }

    fn drop_link_preview(&self, row: i32) -> QString {
        use gust_core::drop::{plan_drop, DropAction, DropPlan};
        let Some((target, is_dir)) = self.drop_target(row) else {
            return QString::default();
        };
        match plan_drop(&self.drag_sources(row), &target, is_dir, DropAction::Link) {
            DropPlan::Perform { description, .. } => QString::from(&description),
            DropPlan::Refused(why) => QString::from(&why),
            DropPlan::Nothing => QString::default(),
        }
    }

    fn drop_link_on_row(mut self: Pin<&mut Self>, row: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        use gust_core::drop::{plan_drop, DropAction, DropPlan};
        let Some((target, is_dir)) = self.as_ref().drop_target(row) else {
            return QString::from("cannot drop here");
        };
        let (sources, dest) = match plan_drop(
            &self.as_ref().drag_sources(row),
            &target,
            is_dir,
            DropAction::Link,
        ) {
            DropPlan::Perform {
                sources,
                destination,
                ..
            } => (sources, destination),
            DropPlan::Refused(why) => return QString::from(&why),
            DropPlan::Nothing => return QString::default(),
        };
        let mut made = Vec::new();
        let mut failed = Vec::new();
        for src in &sources {
            // The link keeps the item's own name when it is free there.
            let own = src
                .file_name()
                .map(|n| n.to_os_string())
                .unwrap_or_default();
            let name = if !own.is_empty() && dest.join(&own).symlink_metadata().is_err() {
                own
            } else {
                gust_ops::attrs::link_name_for(&dest, src)
            };
            match gust_ops::attrs::create_link(src, &dest, &name) {
                Ok(m) => made.push(m),
                Err(e) => failed.push(format!("{}: {e}", name.to_string_lossy())),
            }
        }
        let n = made.len();
        if n > 0 {
            let mut r = self.as_mut().rust_mut();
            r.last_extra = UndoExtra::Links(made);
            r.last_modes.clear();
            r.last_link = None;
            r.last_job = None;
            r.last_bulk_rename.clear();
            r.last_trashed_batch.clear();
        }
        self.as_mut().reload();
        if n == 0 {
            return QString::from(&failed.join("; "));
        }
        let mut msg = format!(
            "Linked {n} item{} in {}  ·  Ctrl+Z removes {}",
            if n == 1 { "" } else { "s" },
            dest.file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_else(|| "/".into()),
            if n == 1 { "it" } else { "them" }
        );
        if !failed.is_empty() {
            msg.push_str(&format!("; not linked: {}", failed.join("; ")));
        }
        self.as_mut().set_status(QString::from(&msg));
        QString::default()
    }

    fn pause_job(self: Pin<&mut Self>) {
        if let Some(job) = self.job.as_ref() {
            job.pause();
        }
    }

    fn resume_job(self: Pin<&mut Self>) {
        if let Some(job) = self.job.as_ref() {
            job.resume();
        }
    }

    fn is_admin(&self) -> bool {
        admin_session()
    }

    fn open_as_admin(&self) -> QString {
        if self.selection_pending {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if admin_session() {
            return QString::from("This already is the administrator window.");
        }
        let Some(pkexec) = gust_core::open::which("pkexec") else {
            return QString::from(
                "Opening as administrator needs polkit (pkexec), which is not installed.",
            );
        };
        // The folder on screen: what the user is looking at is what opens.
        let folder = self.key.as_path().map(|p| p.to_path_buf());
        let Some(folder) = folder else {
            return QString::from("Only a local folder can be opened as administrator.");
        };
        // The root side refuses a folder that is gone; say so here instead
        // of asking for a password that leads nowhere.
        if !folder.is_dir() {
            return QString::from("This folder no longer exists.");
        }
        let Ok(exe) = std::env::current_exe() else {
            return QString::from("Gust could not find its own program file.");
        };
        let socket = match (
            std::env::var_os("WAYLAND_DISPLAY"),
            std::env::var_os("XDG_RUNTIME_DIR"),
        ) {
            (Some(w), _) if PathBuf::from(&w).is_absolute() => PathBuf::from(w),
            (Some(w), Some(rt)) => PathBuf::from(rt).join(w),
            _ => return QString::from("Opening as administrator needs a Wayland session."),
        };
        let theme = gust_core::theme::default_state_dir().unwrap_or_default();
        // Its own probe file, never a sibling name the main window stages to.
        let qa = std::env::var("GUST_QA_STATE")
            .map(|p| match p.strip_suffix(".json") {
                Some(b) => format!("{b}-admin.json"),
                None => format!("{p}-admin"),
            })
            .unwrap_or_else(|_| "-".into());
        let child = std::process::Command::new(pkexec)
            .arg(exe)
            .arg("--admin")
            .arg(&socket)
            .arg(&theme)
            .arg(&qa)
            .arg(&folder)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        match child {
            Ok(mut c) => {
                // Reaped on its own thread: polkit's prompt can wait for the
                // user as long as it likes without the window waiting too.
                std::thread::spawn(move || {
                    let _ = c.wait();
                });
                QString::default()
            }
            Err(e) => QString::from(&format!("Could not ask for administrator rights: {e}")),
        }
    }

    fn session_json(&self) -> QString {
        if admin_session()
            || std::env::var_os("GUST_CHOOSER").is_some_and(|v| !v.is_empty())
            || crate::cli::names_a_place(std::env::args_os().skip(1))
        {
            return QString::default();
        }
        let snapshot = crate::preferences::process().snapshot();
        if !snapshot.ready || !snapshot.settings.restore_tabs {
            return QString::default();
        }
        let s = snapshot.session;
        if s.tabs.is_empty() {
            return QString::default();
        }
        let tabs: Vec<String> = s
            .tabs
            .iter()
            .map(|t| {
                let name = t
                    .key
                    .as_path()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "/".into());
                format!(
                    "{{\"token\":{},\"view\":{},\"name\":{}}}",
                    Self::json_str(&t.key.to_token()),
                    Self::json_str(&t.view),
                    Self::json_str(&name)
                )
            })
            .collect();
        QString::from(&format!(
            "{{\"active\":{},\"tabs\":[{}]}}",
            s.active,
            tabs.join(",")
        ))
    }

    /// Closing guards must check this admission result before flushing.
    fn session_save(mut self: Pin<&mut Self>, lines: &QString, active: i32) -> QString {
        if admin_session() || chooser_session() {
            return QString::default();
        }
        let snapshot = crate::preferences::process().snapshot();
        // Let the owner record an early-load refusal coherently as well.
        if snapshot.ready && !snapshot.settings.restore_tabs {
            return QString::default();
        }
        let parts: Vec<(String, String)> = lines
            .to_string()
            .lines()
            .filter_map(|line| {
                line.split_once(' ')
                    .map(|(token, view)| (token.to_string(), view.to_string()))
            })
            .collect();
        let session = gust_core::session::Session::from_parts(&parts, active.max(0) as usize);
        // Serialized with restore-tabs settings, bounded and coalesced.
        match crate::preferences::process().admit(crate::preferences::Mutation::Session(session)) {
            Ok(_) => QString::default(),
            Err(error) => {
                self.as_mut().publish_preferences();
                QString::from(&error)
            }
        }
    }

    fn tab_path_for_token(&self, token: &QString) -> QString {
        LocationKey::from_token(&token.to_string())
            .map(|key| QString::from(&key.tab_path()))
            .unwrap_or_default()
    }

    fn token_for(&self, path: &QString) -> QString {
        QString::from(&LocationKey::local(typed_navigation_path(&path.to_string())).to_token())
    }

    fn start_at_token(mut self: Pin<&mut Self>, token: &QString) {
        self.as_mut().navigate_token(token);
        // A restored tab starts here; Back must not lead to Home.
        self.as_mut().rust_mut().back.clear();
    }

    fn location_token(&self) -> QString {
        QString::from(&self.key.to_token())
    }

    fn navigate_token(mut self: Pin<&mut Self>, token: &QString) {
        if let Some(path) = LocationKey::from_token(&token.to_string())
            .and_then(|key| key.as_path().map(Path::to_path_buf))
        {
            self.as_mut().navigate_path(path);
        }
    }

    fn make_link(mut self: Pin<&mut Self>) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let targets = self.as_ref().target_paths();
        let [target] = targets.as_slice() else {
            return QString::from("choose one item to link to");
        };
        let Some(dir) = self.as_ref().key.as_path().map(|p| p.to_path_buf()) else {
            return QString::from("cannot make a link here");
        };
        let name = gust_ops::attrs::link_name_for(&dir, target);
        match gust_ops::attrs::create_link(target, &dir, &name) {
            Ok(made) => {
                {
                    let mut r = self.as_mut().rust_mut();
                    r.last_link = Some(made);
                    r.last_modes.clear();
                    r.last_extra = UndoExtra::None;
                    r.last_job = None;
                    r.last_bulk_rename.clear();
                    r.last_trashed_batch.clear();
                }
                self.as_mut().relist_focusing(name.clone());
                self.as_mut().set_status(QString::from(&format!(
                    "Made a link: {}  ·  Ctrl+Z removes it",
                    name.to_string_lossy()
                )));
                QString::default()
            }
            Err(e) => QString::from(&e),
        }
    }

    fn reload_after_mode_change(self: Pin<&mut Self>) {
        if self.requested_key == self.key {
            // Follow the current row for this refresh. A later navigation
            // submits its own cursor policy with the new load generation.
            self.reload_current(1);
        }
    }

    /// Record a permissions outcome for Ctrl+Z and say what happened in the
    /// status line. "" unless nothing changed because every item failed.
    fn finish_mode_change(mut self: Pin<&mut Self>, out: gust_ops::attrs::ModeOutcome) -> QString {
        let n = out.changed.len();
        if n > 0 {
            let mut r = self.as_mut().rust_mut();
            r.last_modes = out.changed;
            r.last_extra = UndoExtra::None;
            r.last_link = None;
            r.last_job = None;
            r.last_bulk_rename.clear();
            r.last_trashed_batch.clear();
        }
        self.as_mut().reload_after_mode_change();
        if !out.failed.is_empty() && n == 0 {
            return QString::from(&out.failed.join("; "));
        }
        let mut msg = format!(
            "Permissions changed on {n} item{}",
            if n == 1 { "" } else { "s" }
        );
        if out.unchanged > 0 {
            msg.push_str(&format!(", {} already had them", out.unchanged));
        }
        if !out.failed.is_empty() {
            msg.push_str(&format!(
                "; {} not changed: {}",
                out.failed.len(),
                out.failed.join("; ")
            ));
        }
        if n > 0 {
            msg.push_str("  ·  Ctrl+Z puts them back");
        }
        self.as_mut().set_status(QString::from(&msg));
        QString::default()
    }

    fn permissions_load(mut self: Pin<&mut Self>) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        let paths = self.as_ref().target_paths();
        if paths.is_empty() {
            return QString::from("Nothing to change here");
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("Permissions cannot be read here");
        };
        let token = {
            let mut r = self.as_mut().rust_mut();
            r.perms_token = r.perms_token.wrapping_add(1).max(1);
            r.perms_paths.clear();
            r.perms_token
        };
        let here = self.as_ref().key.as_path().map(|p| p.to_path_buf());
        let here_shown = self.as_ref().location_display().to_string();
        let spawned = std::thread::Builder::new()
            .name("gust-perms".into())
            .spawn(move || {
                let read = gust_ops::attrs::read_modes(&paths);
                let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
                let group = std::fs::read_to_string("/etc/group").unwrap_or_default();
                let viewer = gust_ops::attrs::viewer_ids();
                let place = shared_parent_label(&read, here.as_deref(), &here_shown);
                let json = permissions_json(token, &read, &place, viewer, &passwd, &group);
                let kept: Vec<PathBuf> = read.targets.into_iter().map(|t| t.path).collect();
                let _ = thread.queue(move |mut model| {
                    if model.as_ref().perms_token != token {
                        return;
                    }
                    model.as_mut().rust_mut().perms_paths = kept;
                    model
                        .as_mut()
                        .permissions_ready(token, QString::from(&json.to_string()));
                });
            });
        if spawned.is_err() {
            return QString::from("Permissions could not be read just now");
        }
        QString::default()
    }

    fn permissions_apply(mut self: Pin<&mut Self>, token: i32, add: i32, remove: i32) -> QString {
        if self.as_mut().refuse_pending_selection() {
            return QString::from("Selection is still being applied; wait and try again.");
        }
        if self.as_ref().permissions_running() {
            return QString::from("Still applying the last change");
        }
        if token == 0 || token != self.as_ref().perms_token || self.as_ref().perms_paths.is_empty()
        {
            return QString::from("These permissions are out of date. Open Permissions again");
        }
        // A negative mask becomes a huge one here and is refused with it.
        let spec = match gust_ops::attrs::ModeSpec::change(add as u32, remove as u32) {
            Ok(s) => s,
            Err(e) => return QString::from(&e),
        };
        let paths = self.as_ref().perms_paths.clone();
        self.start_mode_change(token, paths, Some(spec), None)
    }

    /// Editor and program controls share one worker and lifecycle claim. Token
    /// zero belongs to program controls; editor loads always use positive tokens.
    fn start_mode_change(
        self: Pin<&mut Self>,
        token: i32,
        paths: Vec<PathBuf>,
        spec: Option<gust_ops::attrs::ModeSpec>,
        run_after: Option<(gust_core::open::RunTarget, String)>,
    ) -> QString {
        if self.as_ref().permissions_running() {
            return QString::from("Still applying the last change");
        }
        let Some(thread) = self.as_ref().qt_thread_handle() else {
            return QString::from("Permissions cannot be changed here");
        };
        // Retain the claim through GUI-side undo, launch and completion handling.
        let claim = self.as_ref().perms_work.claim(paths.clone());
        let spawned = std::thread::Builder::new()
            .name("gust-perms".into())
            .spawn(move || {
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    use std::os::unix::fs::MetadataExt;
                    if token == 0 {
                        let path = paths.first().ok_or("nothing to change")?;
                        let md = path.symlink_metadata().map_err(|_| "that file is gone")?;
                        if !md.is_file() {
                            return Err("only an ordinary file can run".to_string());
                        }
                        if run_after.is_some()
                            && gust_core::open::program_state(path, md.mode(), md.is_file())
                                == gust_core::open::ProgramState::NotAProgram
                        {
                            return Err(
                                "this file opens in an application — use Open instead of Run"
                                    .to_string(),
                            );
                        }
                    }
                    if let Some((target, _)) = &run_after {
                        target.metadata()?;
                    }
                    let out = spec.map(|spec| gust_ops::attrs::set_modes(&paths, spec));
                    // The listing can reload while the prompt or worker waits.
                    // Only the captured byte path + identity authorize this run.
                    let run = run_after
                        .filter(|_| out.as_ref().is_none_or(|out| out.failed.is_empty()))
                        .map(|(target, name)| (target.argv(), name));
                    Ok((out, run))
                }));
                let _ = thread.queue(move |mut model| {
                    let (err, message, partial) = match out {
                        Ok(Ok((out, run))) => {
                            let partial = out.as_ref().is_some_and(|out| !out.failed.is_empty());
                            let mut err = out
                                .map(|out| model.as_mut().finish_mode_change(out))
                                .unwrap_or_default();
                            // Publish the undo before launching the program.
                            if err.is_empty() {
                                if let Some((argv, name)) = run {
                                    err = match argv {
                                        Ok(argv) => model.as_mut().spawn_run(argv, &name),
                                        Err(error) => QString::from(&error),
                                    };
                                }
                            }
                            let message = if err.is_empty() {
                                model.as_ref().status().clone()
                            } else {
                                QString::default()
                            };
                            (err, message, partial)
                        }
                        Ok(Err(error)) => (QString::from(&error), QString::default(), false),
                        Err(_) => (
                            QString::from(
                                "The permissions change stopped unexpectedly. Some items may \
                                 already have changed and Ctrl+Z cannot put them back; check \
                                 them before trying again.",
                            ),
                            QString::default(),
                            true,
                        ),
                    };
                    model
                        .as_mut()
                        .permissions_done(token, err, message, partial);
                    drop(claim);
                });
            });
        if spawned.is_err() {
            return QString::from("Permissions could not be changed just now");
        }
        QString::default()
    }

    fn target_paths(&self) -> Vec<PathBuf> {
        let _timer = self.callbacks.targets.timer();
        if self.selection_pending {
            return Vec::new();
        }
        if self.selection.is_empty() {
            return self.path_of_row(self.cursor).into_iter().collect();
        }
        let mut targets: Vec<_> = self
            .selection
            .names_vec()
            .into_iter()
            .filter_map(|name| {
                let index = *self.all.name_index.get(&name)?;
                let row = *self.frame.row_of.get(index)?;
                if row < 0 {
                    return None;
                }
                let path = self.key.join(&name).as_path()?.to_path_buf();
                Some((row, path))
            })
            .collect();
        targets.sort_unstable_by_key(|(row, _)| *row);
        targets.into_iter().map(|(_, path)| path).collect()
    }

    fn cancel_job(self: Pin<&mut Self>) {
        self.sharing_work.cancel.cancel();
        if let Some(job) = self.job.as_ref() {
            job.cancel();
        }
    }

    fn job_stop_shortcut(mut self: Pin<&mut Self>, arm: bool) -> QString {
        use gust_ops::journal::{JobKind, JobState};
        let mut model = self.as_mut().rust_mut();
        let Some(job) = model.job.as_mut() else {
            return QString::default();
        };
        if !arm {
            job.confirm_stop_shortcut(None);
            return QString::default();
        }
        let snap = job.snapshot();
        if job.cancel_requested() || !matches!(snap.state, JobState::Planned | JobState::Running) {
            return QString::default();
        }
        if job.confirm_stop_shortcut(Some(std::time::Instant::now())) {
            return QString::from("stop");
        }
        QString::from(if snap.kind == JobKind::Move {
            "move"
        } else {
            "copy"
        })
    }

    fn poll_job(mut self: Pin<&mut Self>) -> QString {
        let Some(snap) = self.as_ref().job.as_ref().map(|j| j.snapshot()) else {
            return QString::default();
        };

        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let stopping = snap.state == gust_ops::journal::JobState::Running
            && self
                .as_ref()
                .job
                .as_ref()
                .is_some_and(|j| j.cancel_requested());
        let paused = self.as_ref().job.as_ref().is_some_and(|j| j.is_paused());
        // Speed and time left, from the bytes seen on successive polls.
        let (speed, eta) = {
            let mut r = self.as_mut().rust_mut();
            let start = *r.job_clock.get_or_insert_with(std::time::Instant::now);
            r.job_rate
                .observe(start.elapsed().as_secs_f64(), snap.bytes_done);
            let running = snap.state == gust_ops::journal::JobState::Running
                && !stopping
                && !paused
                && !snap.writing_to_disk;
            let speed = r
                .job_rate
                .bytes_per_sec()
                .filter(|_| running && snap.bytes_done < snap.bytes_total)
                .map(gust_ops::rate::format_rate)
                .unwrap_or_default();
            let eta = r
                .job_rate
                .eta_secs(snap.bytes_total.saturating_sub(snap.bytes_done))
                .filter(|_| running && !snap.item_progress && snap.bytes_done < snap.bytes_total)
                .map(gust_ops::rate::format_eta)
                .unwrap_or_default();
            (speed, eta)
        };
        let json = format!(
            concat!(
                "{{\"id\":\"{}\",\"state\":\"{:?}\",\"done\":{},\"total\":{},",
                "\"bytes_done\":{},\"bytes_total\":{},\"message\":\"{}\",\"refused\":{},",
                "\"bytes_text\":\"{}\",\"speed\":\"{}\",\"eta\":\"{}\",\"stopping\":{},\"paused\":{},",
                "\"writing_to_disk\":{},\"item_progress\":{}}}"
            ),
            esc(&snap.id),
            snap.state,
            snap.entries_done,
            snap.entries_total,
            snap.bytes_done,
            snap.bytes_total,
            esc(&snap.message),
            snap.refused.len(),
            if snap.bytes_total > 0 {
                format!(
                    "{} of {}",
                    human_size(snap.bytes_done),
                    human_size(snap.bytes_total)
                )
            } else {
                String::new()
            },
            speed,
            eta,
            stopping,
            paused,
            snap.writing_to_disk,
            snap.item_progress,
        );

        if snap.is_finished() || snap.state == gust_ops::journal::JobState::Conflict {
            // Keep the record of a CLEANLY finished job so Ctrl+Z can ask for
            // its inverse. A cancelled or failed job is not offered an undo:
            // half an operation has no well-defined opposite.
            let record = self.as_ref().job.as_ref().map(|j| j.record());
            // Anything this job wrote inside a cloud mount is in the local
            // VFS cache, NOT uploaded. Record it before the handle is
            // dropped, so a later disconnect cannot discard it silently.
            if let Some(rec) = record.as_ref() {
                Self::track_cloud_writes(rec);
                self.as_mut().invalidate_job_dir_sizes(rec);
            }
            {
                let mut r = self.as_mut().rust_mut();
                r.job = None;
                r.job_rate = gust_ops::rate::RateMeter::new();
                r.job_clock = None;
                r.last_job = match record {
                    Some(rec) if rec.offers_undo() => Some(rec),
                    _ => None,
                };
                if r.last_job.is_some() {
                    r.last_link = None;
                    r.last_modes.clear();
                    r.last_extra = UndoExtra::None;
                }
            }
            self.as_mut().reload();
        }
        QString::from(&json)
    }

    fn data(&self, index: &cxx_qt_lib::QModelIndex, role: i32) -> QVariant {
        // Count both Qt DisplayRole and the name role as name-binding reads.
        let _timer = self.callbacks.data_timer(role == 0 || role == ROLE_NAME);
        let Some(e) = self.entry_at(index.row()) else {
            return QVariant::default();
        };
        match role {
            ROLE_NAME => QVariant::from(&QString::from(&e.display_name())),
            ROLE_KIND => QVariant::from(&QString::from(e.kind.as_str())),
            ROLE_TYPE_TEXT => QVariant::from(&QString::from(&gust_core::peek::listed_kind(e))),
            ROLE_SIZE => {
                let s = match e.meta {
                    Some(m) if e.kind != EntryKind::Dir => human_size(m.size),
                    // A folder shows its contents' total once measured; "≥"
                    // when something inside could not be read or counted.
                    Some(_) => folder_size_text(self.dir_sizes.get(&e.name)),
                    None => "…".into(),
                };
                QVariant::from(&QString::from(&s))
            }
            ROLE_MODIFIED => {
                let s = e
                    .meta
                    .map_or_else(|| QString::from("…"), |m| qobject::gust_list_time(m.mtime));
                QVariant::from(&s)
            }
            ROLE_IS_DIR => QVariant::from(&(e.kind == EntryKind::Dir)),
            ROLE_IS_HIDDEN => QVariant::from(&e.is_hidden()),
            ROLE_IS_SYMLINK => QVariant::from(&(e.kind == EntryKind::Symlink)),
            ROLE_LINK_OK => QVariant::from(&e.meta.and_then(|m| m.link_ok).unwrap_or(true)),
            ROLE_PATH => QVariant::from(&QString::from(&self.key.join(&e.name).display_path())),
            ROLE_SELECTED => QVariant::from(&self.selection.contains(&e.name)),
            // "copy" / "cut" when Ctrl+C / Ctrl+X marked this row (Flea #169).
            ROLE_CLIP => {
                let marked = !self.clip_set.is_empty()
                    && self
                        .key
                        .as_path()
                        .is_some_and(|d| self.clip_set.contains(&d.join(&e.name)));
                let s = match (&self.clipboard, marked) {
                    (Some((_, ClipMode::Cut)), true) => "cut",
                    (Some((_, ClipMode::Copy)), true) => "copy",
                    _ => "",
                };
                QVariant::from(&QString::from(s))
            }
            // What the entry looks like, for the icon theme to resolve
            // (DESIGN §6.21). Pure: name, kind and details already read.
            ROLE_ICON_KEY => QVariant::from(&QString::from(&self.icon_key_of(e))),
            ROLE_EMBLEMS => QVariant::from(&QString::from(
                &gust_core::icons::emblems_for(e.kind, e.meta.as_ref()).join(","),
            )),
            ROLE_TAGS => QVariant::from(&QString::from(
                &gust_core::tags::keys_of(e.meta.map(|m| m.tags).unwrap_or(0)).join(","),
            )),
            // A folder's tile: how much is in it, and a photo in a folder
            // of pictures. Both read by a worker, never here.
            ROLE_ITEMS => {
                let s = self.face_of(e).map_or_else(String::new, |f| {
                    count_items(
                        f.children.shown
                            + if self.show_hidden {
                                f.children.hidden
                            } else {
                                0
                            },
                    )
                });
                QVariant::from(&QString::from(&s))
            }
            ROLE_COVER => {
                let url = self.face_of(e).map_or("", |f| f.url.as_str());
                QVariant::from(&QString::from(url))
            }
            ROLE_THUMB => {
                // The complete versioned URL was validated on a worker.
                // This role performs no I/O.
                let url = self
                    .thumbs
                    .get(&e.name)
                    .map(QString::from)
                    .unwrap_or_default();
                QVariant::from(&url)
            }
            _ => QVariant::default(),
        }
    }

    fn row_count(&self, _parent: &cxx_qt_lib::QModelIndex) -> i32 {
        self.visible.len() as i32
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut h = QHash::<QHashPair_i32_QByteArray>::default();
        h.insert(ROLE_NAME, QByteArray::from("name"));
        h.insert(ROLE_KIND, QByteArray::from("kind"));
        h.insert(ROLE_SIZE, QByteArray::from("sizeText"));
        h.insert(ROLE_MODIFIED, QByteArray::from("modifiedText"));
        h.insert(ROLE_IS_DIR, QByteArray::from("isDir"));
        h.insert(ROLE_IS_HIDDEN, QByteArray::from("isHidden"));
        h.insert(ROLE_IS_SYMLINK, QByteArray::from("isSymlink"));
        h.insert(ROLE_LINK_OK, QByteArray::from("linkOk"));
        h.insert(ROLE_PATH, QByteArray::from("fullPath"));
        h.insert(ROLE_SELECTED, QByteArray::from("isSelected"));
        h.insert(ROLE_THUMB, QByteArray::from("thumbUrl"));
        h.insert(ROLE_TYPE_TEXT, QByteArray::from("typeText"));
        h.insert(ROLE_CLIP, QByteArray::from("clipMark"));
        h.insert(ROLE_ICON_KEY, QByteArray::from("iconKey"));
        h.insert(ROLE_EMBLEMS, QByteArray::from("emblems"));
        h.insert(ROLE_TAGS, QByteArray::from("tagKeys"));
        h.insert(ROLE_ITEMS, QByteArray::from("itemsText"));
        h.insert(ROLE_COVER, QByteArray::from("coverUrl"));
        h
    }
}

// The real Qt test observes whether pending requests enter action loading.
#[cfg(test)]
static CUSTOM_ACTION_ENUMERATIONS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// QA-only state writer (see the bridge declaration).
#[derive(Default)]
pub struct QaWriterRust;

impl qobject::QaWriter {
    /// Read an environment variable, returning "" when unset.
    fn env_path(&self, var: &QString) -> QString {
        match std::env::var(var.to_string()) {
            Ok(v) => QString::from(&v),
            Err(_) => QString::default(),
        }
    }

    /// Admit the latest bounded diagnostic receipt. `true` means queued;
    /// filesystem publication and atomic replacement happen on its worker.
    fn write(&self, path: &QString, contents: &QString) -> bool {
        if contents.len() > 2 * 1024 * 1024 {
            return false;
        }
        crate::qa_state::process().admit(PathBuf::from(path.to_string()), contents.to_string())
    }
}

pub struct ThemeTokensRust {
    name: QString,
    is_light: bool,
    revision: i32,
    icons_rev: i32,
    /// File families and special folders, read on a worker.
    icons: gust_core::icons::Looks,
    /// Newest icon load asked for; an older one finishing later is dropped.
    icons_gen: u64,
    tokens: Tokens,
    /// Watches on the Omarchy state folders; dropped with the object.
    watches: Vec<gust_core::watch::DirWatch>,
}

impl Default for ThemeTokensRust {
    fn default() -> Self {
        let t = gust_core::theme::load_current();
        ThemeTokensRust {
            name: QString::from(&t.name),
            is_light: t.is_light(),
            revision: 0,
            icons_rev: 0,
            icons: gust_core::icons::Looks::default(),
            icons_gen: 0,
            tokens: t,
            watches: Vec::new(),
        }
    }
}

impl qobject::ThemeTokens {
    fn color(&self, key: &QString) -> QString {
        QString::from(self.tokens.color(&key.to_string()))
    }

    fn metric(&self, key: &QString) -> f64 {
        self.tokens.metric(&key.to_string())
    }

    fn reload(mut self: Pin<&mut Self>) {
        let t = gust_core::theme::load_current();
        self.as_mut().install(t);
        // Icons are drawn in theme colours, so a theme switch needs no
        // reload here: the colour bindings follow `revision`.
    }

    fn icon_look(&self, key: &QString) -> QString {
        QString::from(&self.icons.look(&key.to_string()).wire())
    }

    /// Read the MIME database and user folders on a worker, then publish
    /// them on the GUI thread (DESIGN §6.21).
    fn load_icons(mut self: Pin<&mut Self>) {
        let gen = self.as_ref().icons_gen + 1;
        self.as_mut().rust_mut().icons_gen = gen;
        let thread = <qobject::ThemeTokens as cxx_qt::Threading>::qt_thread(&self.as_ref());
        std::thread::Builder::new()
            .name("gust-icons".into())
            .spawn(move || {
                let set = gust_core::icons::Looks::load_current();
                let _ = thread.queue(move |mut tokens| {
                    if tokens.as_ref().icons_gen != gen {
                        return;
                    }
                    tokens.as_mut().rust_mut().icons = set;
                    let rev = tokens.as_ref().icons_rev.wrapping_add(1);
                    tokens.as_mut().set_icons_rev(rev);
                });
            })
            .ok();
    }

    fn load_theme_dir(self: Pin<&mut Self>, dir: &QString, name: &QString) {
        let t = gust_core::theme::load_from_theme_dir(
            std::path::Path::new(&dir.to_string()),
            &name.to_string(),
        );
        self.install(t);
    }

    /// Adopt a token set. Only a real change repaints: the state folder also
    /// holds unrelated files (clipboard history, notifications) whose writes
    /// wake the watch.
    fn install(mut self: Pin<&mut Self>, t: Tokens) {
        if t == self.as_ref().tokens {
            return;
        }
        let name = QString::from(&t.name);
        let light = t.is_light();
        self.as_mut().rust_mut().tokens = t;
        self.as_mut().set_name(name);
        self.as_mut().set_is_light(light);
        let rev = self.as_ref().revision.wrapping_add(1);
        self.as_mut().set_revision(rev);
    }

    fn watch_theme(mut self: Pin<&mut Self>) {
        // File looks are wanted whether or not there is an Omarchy theme.
        if self.as_ref().icons_gen == 0 {
            self.as_mut().load_icons();
        }
        let Some(state) = gust_core::theme::default_state_dir() else {
            return;
        };
        let thread = <qobject::ThemeTokens as cxx_qt::Threading>::qt_thread(&self.as_ref());
        let mut watches = Vec::new();
        for dir in gust_core::theme::theme_watch_dirs(&state) {
            let thread = thread.clone();
            let state = state.clone();
            let w = gust_core::watch::DirWatch::start(&dir, move |change| {
                let state = state.clone();
                let _ = thread.queue(move |mut tokens| match change {
                    // Mid-switch there is no theme at all: wait for the move
                    // that completes it rather than flash the fallback.
                    gust_core::watch::Change::Contents => {
                        if gust_core::theme::theme_ready(&state) {
                            tokens.as_mut().reload();
                        }
                    }
                    // A watched folder was replaced: watch the new one.
                    gust_core::watch::Change::Gone => tokens.as_mut().watch_theme(),
                });
            });
            if let Ok(w) = w {
                watches.push(w);
            }
        }
        self.as_mut().rust_mut().watches = watches;
    }
}

/// The dialog's file type list. A chooser is one window, so this is per
/// process, and read from the environment once.
fn chooser_filters() -> &'static gust_core::chooser::Filters {
    static FILTERS: std::sync::OnceLock<gust_core::chooser::Filters> = std::sync::OnceLock::new();
    FILTERS.get_or_init(|| {
        std::env::var("GUST_CHOOSER_FILTERS")
            .map(|text| gust_core::chooser::Filters::from_json(&text))
            .unwrap_or_default()
    })
}

fn chooser_filter_slot() -> &'static std::sync::atomic::AtomicUsize {
    static SLOT: std::sync::OnceLock<std::sync::atomic::AtomicUsize> = std::sync::OnceLock::new();
    SLOT.get_or_init(|| std::sync::atomic::AtomicUsize::new(chooser_filters().current))
}

/// The active filter's globs; empty shows everything.
fn chooser_globs() -> &'static [String] {
    chooser_filters()
        .items
        .get(chooser_filter_slot().load(std::sync::atomic::Ordering::SeqCst))
        .map(|f| f.globs.as_slice())
        .unwrap_or(&[])
}

/// `SaveFiles`: the names the app wants placed in the chosen folder.
fn chooser_files() -> &'static [std::ffi::OsString] {
    static FILES: std::sync::OnceLock<Vec<std::ffi::OsString>> = std::sync::OnceLock::new();
    FILES.get_or_init(|| {
        // Read once, from the private runtime folder the service wrote it to.
        std::env::var_os("GUST_CHOOSER_FILES")
            .map(|path| gust_core::chooser::read_names(std::path::Path::new(&path)))
            .unwrap_or_default()
    })
}

/// Is this row a folder? None for a link whose target is not read yet: that
/// is not an answer, and treating it as one picks the wrong thing.
fn chooser_folder_state(e: &Entry) -> Option<bool> {
    match e.kind {
        EntryKind::Dir => Some(true),
        EntryKind::Symlink => e.meta.as_ref().map(|m| m.link_dir),
        _ => Some(false),
    }
}

/// What a search may offer this window: everything, or in a dialog only what
/// can lead to its answer.
fn chooser_keep() -> gust_core::everywhere::Keep {
    use gust_core::everywhere::Keep;
    match std::env::var("GUST_CHOOSER").unwrap_or_default().as_str() {
        "" => Keep::All,
        "open" | "open-many" => Keep::Matching(chooser_globs().to_vec()),
        _ => Keep::Folders,
    }
}

/// The next chooser_check token. Always positive: the window keeps 0 and -1
/// for "none" and "the call has not returned yet".
fn next_chooser_token(latest: &std::sync::atomic::AtomicI32) -> i32 {
    use std::sync::atomic::Ordering;
    loop {
        let token = latest.load(Ordering::SeqCst);
        let next = if token >= i32::MAX - 1 { 1 } else { token + 1 };
        let swapped = latest.compare_exchange(token, next, Ordering::SeqCst, Ordering::SeqCst);
        if swapped.is_ok() {
            return next;
        }
    }
}

fn chooser_session() -> bool {
    std::env::var_os("GUST_CHOOSER").is_some_and(|value| !value.is_empty())
}

/// Plain words for a folder that could not be listed. `error` is the
/// io::Error text, e.g. "Permission denied (os error 13)".
fn empty_reason_for(error: &str) -> String {
    let e = error.split(" (os error").next().unwrap_or(error);
    match e {
        "No such file or directory" => "This folder no longer exists".into(),
        "Permission denied" => "You don't have permission to open this folder".into(),
        _ => format!("Can't open this folder: {e}"),
    }
}

#[cfg(test)]
mod empty_reason_tests {
    use super::empty_reason_for;

    #[test]
    fn a_folder_that_could_not_be_read_never_claims_to_be_empty() {
        assert_eq!(
            empty_reason_for("No such file or directory (os error 2)"),
            "This folder no longer exists"
        );
        assert_eq!(
            empty_reason_for("Permission denied (os error 13)"),
            "You don't have permission to open this folder"
        );
        assert_eq!(
            empty_reason_for("Input/output error (os error 5)"),
            "Can't open this folder: Input/output error"
        );
    }
}

/// The copy is held by a `gust --clip-serve` helper so it outlives the
/// window; in-process only if this executable cannot be found.
fn clip_holder() -> gust_core::clipboard::Holder {
    match std::env::current_exe() {
        Ok(exe) => gust_core::clipboard::Holder::Helper(exe),
        Err(_) => gust_core::clipboard::Holder::InProcess,
    }
}

/// The detached child waiting to report that its window is up.
static DETACH_PENDING: std::sync::Mutex<
    Option<(std::process::Child, gust_core::handoff::ReadyWait)>,
> = std::sync::Mutex::new(None);

/// The view a detached window should start in (from its handoff).
static HANDOFF_VIEW: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// `YYYY-MM-DDThh:mm:ss` (UTC) to Unix seconds.
fn parse_iso_utc(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d, hh, mm, ss) = (
        n(0..4)?,
        n(5..7)?,
        n(8..10)?,
        n(11..13)?,
        n(14..16)?,
        n(17..19)?,
    );
    // days_from_civil (H. Hinnant)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

#[cfg(test)]
mod iso_tests {
    #[test]
    fn iso_round_trips_through_full_time() {
        let t = super::parse_iso_utc("2021-03-04T05:06:07").unwrap();
        assert_eq!(gust_core::properties::full_time(t, 0), "2021-03-04 05:06");
        assert_eq!(super::parse_iso_utc("1970-01-01T00:00:00"), Some(0));
        assert_eq!(super::parse_iso_utc("junk"), None);
    }
}

/// "1 folder with 1,204 files · 3.2 GB" — what a delete really removes.
fn delete_total_sentence(folders: u64, files: u64, bytes: u64, complete: bool) -> String {
    fn grouped(n: u64) -> String {
        let s = n.to_string();
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(c);
        }
        out
    }
    let plural = |n: u64, one: &str, many: &str| {
        if n == 1 {
            one.to_string()
        } else {
            format!("{} {many}", grouped(n))
        }
    };
    let at_least = if complete { "" } else { "at least " };
    let files_s = if files == 1 {
        "1 file".to_string()
    } else {
        format!("{} files", grouped(files))
    };
    let head = match folders {
        0 => format!("{at_least}{files_s}"),
        f => format!(
            "{} with {at_least}{files_s}",
            plural(f, "1 folder", "folders")
        ),
    };
    format!("{head} · {}", human_size(bytes))
}

#[cfg(test)]
mod empty_trash_message_tests {
    use super::qobject::DirModel;
    use gust_ops::trash::EmptyTrashOutcome;

    #[test]
    fn success_reports_completed_and_unchecked_items_only() {
        let outcome = EmptyTrashOutcome {
            items_completed: 3,
            retained_entries: 1,
            information_retained: 3,
            ..Default::default()
        };
        assert_eq!(
            DirModel::empty_trash_success_message(outcome),
            "Emptied 3 items."
        );
        assert_eq!(
            DirModel::empty_trash_success_message(EmptyTrashOutcome {
                items_completed: 1,
                unchecked_items: 1,
                ..outcome
            }),
            "Emptied 1 item. 1 item could not be checked and was kept."
        );
        assert_eq!(
            DirModel::empty_trash_success_message(EmptyTrashOutcome {
                unchecked_items: 2,
                ..outcome
            }),
            "Emptied 3 items. 2 items could not be checked and were kept."
        );
    }
}

#[cfg(test)]
mod delete_total_tests {
    use super::delete_total_sentence as s;
    #[test]
    fn says_what_is_really_inside() {
        assert_eq!(
            s(1, 1204, 3_435_973_837, true),
            "1 folder with 1,204 files · 3.2 GB"
        );
        assert_eq!(s(0, 1, 10, true), "1 file · 10 B");
        assert_eq!(s(2, 0, 0, true), "2 folders with 0 files · 0 B");
        assert_eq!(
            s(1, 500_000, 1024, false),
            "1 folder with at least 500,000 files · 1.0 KB"
        );
    }
}

#[cfg(test)]
mod permissions_json_tests {
    use super::{permissions_json, shared_parent_label};
    use gust_ops::attrs::{ModeTarget, ModeTargets};
    use std::path::{Path, PathBuf};

    const PASSWD: &str = "root:x:0:0::/root:/bin/sh\nalice:x:1000:1000::/home/alice:/bin/sh\n";
    const GROUP: &str = "root:x:0:\nalice:x:1000:\n";

    fn target(path: &str, is_dir: bool, mode: u32, uid: u32, gid: u32) -> ModeTarget {
        ModeTarget {
            path: PathBuf::from(path),
            is_dir,
            mode,
            uid,
            gid,
        }
    }

    #[test]
    fn mixed_bits_are_counted_not_flattened() {
        let read = ModeTargets {
            targets: vec![
                target("/d/a.sh", false, 0o4755, 1000, 1000),
                target("/d/b.txt", false, 0o640, 1000, 1000),
                target("/d/sub", true, 0o1750, 1000, 1000),
            ],
            links: 1,
            missing: vec![],
        };
        let j = permissions_json(7, &read, "~/d", (1000, vec![1000]), PASSWD, GROUP);
        assert_eq!(j["ok"], true);
        assert_eq!(j["token"], 7);
        assert_eq!(j["bits"], serde_json::json!([3, 3, 2, 3, 0, 2, 1, 0, 1]));
        assert_eq!(
            (j["files"].as_u64(), j["dirs"].as_u64()),
            (Some(2), Some(1))
        );
        assert_eq!(j["links"], 1);
        assert_eq!(j["special"], 2);
        assert_eq!(
            j["name"],
            serde_json::Value::Null,
            "several items have no single name"
        );
        assert_eq!(j["owner"]["name"], "alice");
        assert_eq!(j["owner"]["you"], true);
        assert_eq!(j["group"]["member"], true);
        assert_eq!(j["owned"], 3);
    }

    #[test]
    fn an_unlisted_owner_is_not_given_a_name() {
        let read = ModeTargets {
            targets: vec![target("/d/f", false, 0o644, 4242, 4343)],
            ..Default::default()
        };
        let j = permissions_json(1, &read, "", (1000, vec![1000]), PASSWD, GROUP);
        assert_eq!(j["name"], "f");
        assert_eq!(j["owner"]["name"], serde_json::Value::Null);
        assert_eq!(j["owner"]["you"], false);
        assert_eq!(j["group"]["name"], serde_json::Value::Null);
        assert_eq!(j["group"]["member"], false);
        assert_eq!(j["owned"], 0, "only the owner or root may change it");
    }

    #[test]
    fn different_owners_are_not_summarised_as_one() {
        let read = ModeTargets {
            targets: vec![
                target("/d/a", false, 0o644, 1000, 1000),
                target("/e/b", false, 0o644, 0, 0),
            ],
            ..Default::default()
        };
        let j = permissions_json(1, &read, "", (1000, vec![1000]), PASSWD, GROUP);
        assert_eq!(j["owner"]["same"], false);
        assert_eq!(j["owner"]["name"], serde_json::Value::Null);
        assert_eq!(j["owned"], 1);
        assert_eq!(
            shared_parent_label(&read, Some(Path::new("/d")), "Docs"),
            ""
        );
    }

    #[test]
    fn nothing_changeable_is_an_error_not_a_default() {
        let links = ModeTargets {
            links: 2,
            ..Default::default()
        };
        let j = permissions_json(1, &links, "", (1000, vec![]), PASSWD, GROUP);
        assert_eq!(j["ok"], false);
        assert!(j["error"].as_str().unwrap().contains("link"));
        let gone = ModeTargets {
            missing: vec!["x: no longer there".into()],
            ..Default::default()
        };
        let j = permissions_json(1, &gone, "", (1000, vec![]), PASSWD, GROUP);
        assert_eq!(j["error"], "x: no longer there");
        assert!(j.get("bits").is_none());
    }

    #[test]
    fn the_shown_folder_is_named_as_shown() {
        let read = ModeTargets {
            targets: vec![target("/m/nas/a", false, 0o644, 1000, 1000)],
            ..Default::default()
        };
        assert_eq!(
            shared_parent_label(&read, Some(Path::new("/m/nas")), "nas"),
            "nas"
        );
        assert_eq!(
            shared_parent_label(&read, Some(Path::new("/x")), "x"),
            "/m/nas"
        );
    }
}

#[cfg(test)]
#[path = "projection_qt_tests.rs"]
mod projection_qt_tests;
