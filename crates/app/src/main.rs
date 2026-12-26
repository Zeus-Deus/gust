//! Gust — a fast, calm file manager for Omarchy.

pub mod bridge;
mod callback_metrics;
mod cli;
mod clipboard;
mod directory_cache;
mod everywhere;
mod fm1;
mod folder_jump;
mod folder_sizes;
mod lazy_pages;
mod name_index;
mod place_work;
mod portal;
mod preferences;
mod projection;
mod qa_state;
mod row_cache;
mod search_work;
mod sort_state;
mod thumbnails;
mod trash_work;
mod watch_service;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};
use std::ffi::{OsStr, OsString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Claim or release the "default file manager" association.
///
/// Deliberately a plain CLI path with no Qt involved: it must work over SSH
/// and from a package post-install hook, where there is no display.
fn run_default(mode: &str) -> i32 {
    use gust_core::defaults::*;

    // Never as root: writing another user's associations as root leaves
    // files they cannot fix.
    if is_root() {
        eprintln!("gust: refusing to change defaults as root.");
        eprintln!("gust: run this as the user whose defaults should change.");
        return 1;
    }

    let (Some(mime_path), Some(state)) = (mimeapps_path(), state_path()) else {
        eprintln!("gust: cannot find your config directory (is HOME set?)");
        return 1;
    };
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();

    match mode {
        "on" => {
            let done = match claim(&mime_path, &state, &desktops) {
                Ok(done) => done,
                Err(e) => {
                    eprintln!("gust: cannot update {}: {e}", mime_path.display());
                    return 1;
                }
            };
            for line in done.lines() {
                println!("{line}");
            }
            claim_show_in_folder();
            if !done.already {
                println!("run `gust --default off` to put it back");
            }
            0
        }
        "off" => {
            let done = match release(&mime_path, &state) {
                Ok(Some(done)) => done,
                Ok(None) => {
                    println!("gust was not set as the default; nothing to undo");
                    return 0;
                }
                Err(e) => {
                    eprintln!("gust: cannot update {}: {e}", mime_path.display());
                    return 1;
                }
            };
            if let Some(dir) = gust_core::filemanager1::user_service_dir() {
                let _ = gust_core::filemanager1::release_service(&dir);
            }
            for line in done.lines() {
                println!("{line}");
            }
            0
        }
        other => {
            eprintln!("gust: unknown option --default {other} (expected on or off)");
            1
        }
    }
}

/// Point the FileChooser portal at Gust in the user's portals.conf, or put
/// back what was there. The previous value is kept in Gust's state folder.
fn run_file_dialogs(mode: &str) -> i32 {
    use gust_core::portal_conf::*;
    let Some((user, system)) = paths() else {
        eprintln!("gust: cannot find your config directory (is HOME set?)");
        return 1;
    };
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/state"))
        })
        .map(|b| b.join("gust/file-dialogs.previous"));
    let existed = user.exists();
    let text = std::fs::read_to_string(&user).ok();
    let sys =
        std::fs::read_to_string(&system).unwrap_or_else(|_| "[preferred]\ndefault=gtk\n".into());
    match mode {
        "on" => {
            if text.as_deref().is_some_and(is_claimed) {
                // Still add the rule: this may be an upgrade from a version
                // that answered dialogs without floating them.
                let floated = sync_float_rule(true);
                println!("gust already answers Open/Save dialogs");
                return report_float_rule(floated);
            }
            let (next, previous) = claim(text.as_deref(), &sys);
            if let Some(st) = &state {
                let _ = std::fs::create_dir_all(st.parent().unwrap_or(st));
                // "created" marks a file Gust made, removed again on off.
                let rec = match (&previous, existed) {
                    (_, false) => "created".to_string(),
                    (Some(p), true) => format!("value={p}"),
                    (None, true) => "none".to_string(),
                };
                let _ = std::fs::write(st, rec);
            }
            if let Some(dir) = user.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = gust_core::omarchy_keys::write_atomic(&user, &next) {
                eprintln!("gust: cannot update {}: {e}", user.display());
                return 1;
            }
        }
        "off" => {
            let Some(text) = text else {
                let floated = sync_float_rule(false);
                println!("gust was not answering Open/Save dialogs; nothing to undo");
                return report_float_rule(floated);
            };
            let rec = state
                .as_ref()
                .and_then(|s| std::fs::read_to_string(s).ok())
                .unwrap_or_default();
            if rec == "created" && is_claimed(&text) && same_config(&release(&text, None), &sys) {
                let _ = std::fs::remove_file(&user);
            } else {
                let prev = rec.strip_prefix("value=");
                let next = release(&text, prev);
                if next != text {
                    if let Err(e) = gust_core::omarchy_keys::write_atomic(&user, &next) {
                        eprintln!("gust: cannot update {}: {e}", user.display());
                        return 1;
                    }
                }
            }
            if let Some(s) = &state {
                let _ = std::fs::remove_file(s);
            }
        }
        other => {
            eprintln!("gust: unknown option --file-dialogs {other} (expected on or off)");
            return 1;
        }
    }
    let floated = sync_float_rule(mode == "on");
    // The portal reads its config at start; restart it so the change is
    // live now. Harmless when it is not running under systemd.
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "try-restart", "xdg-desktop-portal.service"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if mode == "on" {
        println!("Open and Save dialogs in other apps now use gust");
    } else {
        println!("Open and Save dialogs are back to the previous chooser");
    }
    report_float_rule(floated)
}

fn report_float_rule(result: Result<(), String>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("gust: {e}");
            1
        }
    }
}

/// Add or remove the rule that floats chooser windows, in the file Omarchy
/// loads after its defaults. No such file means this is not Omarchy: the
/// dialog then simply tiles, and nothing is written.
fn sync_float_rule(on: bool) -> Result<(), String> {
    use gust_core::portal_conf::{add_rule, has_rule, remove_rule, windows_path};
    let Some(path) = windows_path().filter(|p| p.exists()) else {
        return Ok(());
    };
    let shown = path.display();
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {shown}: {e}"))?;
    if has_rule(&remove_rule(&text)) {
        return Err(format!(
            "the gust block in {shown} has lost its end marker; remove it by hand"
        ));
    }
    let next = if on {
        add_rule(&text)
    } else {
        remove_rule(&text)
    };
    if next == text {
        return Ok(());
    }
    gust_core::omarchy_keys::write_atomic(&path, &next)
        .map_err(|e| format!("cannot update {shown}: {e}"))?;
    // Hyprland picks up the change on reload; harmless if not running.
    let _ = std::process::Command::new("hyprctl")
        .arg("reload")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    Ok(())
}

/// Add or remove Gust's marked block in `~/.config/hypr/bindings.lua`, the
/// file Omarchy loads after its defaults for exactly this purpose, then ask
/// Hyprland to reload. Nothing else in the file is touched.
fn run_bind_keys(mode: &str) -> i32 {
    use gust_core::omarchy_keys::*;
    let Some(path) = bindings_path() else {
        eprintln!("gust: cannot find your config directory (is HOME set?)");
        return 1;
    };
    if !path.exists() {
        eprintln!("gust: {} does not exist — is this Omarchy?", path.display());
        return 1;
    }
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("gust: cannot read {}", path.display());
        return 1;
    };
    let next = match mode {
        "on" => {
            let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned());
            add_block(&text, exe.as_deref().unwrap_or("gust"))
        }
        "off" => remove_block(&text),
        other => {
            eprintln!("gust: unknown option --bind-keys {other} (expected on or off)");
            return 1;
        }
    };
    if next != text {
        if let Err(e) = write_atomic(&path, &next) {
            eprintln!("gust: cannot update {}: {e}", path.display());
            return 1;
        }
    }
    // Hyprland picks up the change on reload; harmless if not running.
    let _ = std::process::Command::new("hyprctl")
        .arg("reload")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if mode == "on" {
        println!("Super+Shift+F now opens gust (Super+Alt+Shift+F: in the terminal's folder)");
    } else {
        println!("Super+Shift+F is back to Omarchy's default");
    }
    0
}

/// "Show in folder" from browsers and other apps goes over D-Bus, not
/// mimeapps.list. Being the default means answering that too: a per-user
/// activation file, which never touches another package's files and is
/// removed again by `--default off`.
fn claim_show_in_folder() {
    let (Some(dir), Ok(exe)) = (
        gust_core::filemanager1::user_service_dir(),
        std::env::current_exe(),
    ) else {
        return;
    };
    match gust_core::filemanager1::claim_service(&dir, &exe) {
        Ok(()) => println!("\"Show in folder\" from other apps now opens gust"),
        Err(e) => println!("left alone: {e}"),
    }
}

/// Check and apply the administrator window's arguments:
/// `--admin <wayland socket> <theme state dir> <qa state or -> <folder>`.
///
/// Nothing here is a secret (polkit already asked for the password). The
/// socket must belong to the user pkexec authenticated, so a root window
/// can only ever appear on that user's own desktop; the folder must be an
/// absolute, existing directory. The window gets a private runtime dir.
fn prepare_admin_session(a: &[OsString]) -> Result<(), String> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
    if !is_root() {
        return Err("this mode is only for pkexec".into());
    }
    let [socket, theme, qa, folder] = a else {
        return Err("expected: --admin SOCKET THEME QA FOLDER".into());
    };
    let uid: u32 = std::env::var("PKEXEC_UID")
        .ok()
        .and_then(|v| v.parse().ok())
        .ok_or("not started by pkexec")?;
    let sm = std::fs::symlink_metadata(socket).map_err(|_| "no display socket")?;
    if !std::path::Path::new(socket).is_absolute() || !sm.file_type().is_socket() || sm.uid() != uid
    {
        return Err("the display socket does not belong to the user who asked".into());
    }
    let dir = std::path::Path::new(folder);
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("the folder is not an absolute, existing folder".into());
    }
    let rt = std::env::temp_dir().join(format!("gust-admin-{}", std::process::id()));
    std::fs::create_dir_all(&rt).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&rt, std::fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())?;
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    std::env::set_var("WAYLAND_DISPLAY", socket);
    std::env::set_var("QT_QPA_PLATFORM", "wayland");
    if std::env::var_os("LANG").is_none() {
        std::env::set_var("LANG", "C.UTF-8");
    }
    if std::path::Path::new(theme).is_dir() {
        std::env::set_var("GUST_OMARCHY_STATE", theme);
    }
    if qa != "-" && std::path::Path::new(qa).starts_with("/tmp") {
        std::env::set_var("GUST_QA_STATE", qa);
    }
    std::env::set_var("GUST_ADMIN", "1");
    std::env::set_var("GUST_ADMIN_FOLDER", folder);
    Ok(())
}

fn is_root() -> bool {
    // Reading /proc/self/status avoids pulling in a C binding for one call.
    // Fails safe: if the UID cannot be determined we do NOT claim root, so a
    // legitimate user is never blocked from setting their own default.
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("Uid:"))
                .and_then(|v| v.split_whitespace().next().map(str::to_string))
        })
        .map(|uid| uid == "0")
        .unwrap_or(false)
}

/// The QML entry point, compiled into the binary's resources.
const MAIN_QML: &str = "qrc:/qt/qml/com/gust/app/ui/Main.qml";

fn main() {
    // `--default [on|off]` is a CLI action, not a window: handle it before
    // any Qt object exists so it works over SSH and in a package hook.
    // Folder arguments are OS bytes, not necessarily Unicode. Checking a
    // CLI flag must not panic before byte-preserving folder admission.
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args
        .first()
        .is_some_and(|arg| arg == gust_remote::shares::SMB_PATH_HELPER_ARG)
    {
        let status = match args.as_slice() {
            [_, uri] => gust_remote::shares::serve_smb_local_path(uri),
            _ => 1,
        };
        std::process::exit(status);
    }
    // After `--` everything is a path, even one spelled like an option.
    let flags = cli::flags(&args);
    if let Some(pos) = flags.iter().position(|a| a == "--default") {
        let mode = match flags.get(pos + 1) {
            None => "on",
            Some(value) => match value.to_str() {
                Some(mode) => mode,
                None => {
                    eprintln!("gust: --default expects on or off");
                    std::process::exit(1);
                }
            },
        };
        std::process::exit(run_default(mode));
    }
    // Other apps' Open/Save dialogs through Gust (opt-in, reversible).
    if let Some(pos) = flags.iter().position(|a| a == "--file-dialogs") {
        let mode = match flags.get(pos + 1) {
            None => "on",
            Some(value) => match value.to_str() {
                Some(mode) => mode,
                None => {
                    eprintln!("gust: --file-dialogs expects on or off");
                    std::process::exit(1);
                }
            },
        };
        std::process::exit(run_file_dialogs(mode));
    }
    // Omarchy: make Super+Shift+F open Gust (opt-in, reversible).
    if let Some(pos) = flags.iter().position(|a| a == "--bind-keys") {
        let mode = match flags.get(pos + 1) {
            None => "on",
            Some(value) => match value.to_str() {
                Some(mode) => mode,
                None => {
                    eprintln!("gust: --bind-keys expects on or off");
                    std::process::exit(1);
                }
            },
        };
        std::process::exit(run_bind_keys(mode));
    }
    // D-Bus activated by xdg-desktop-portal: other apps' Open/Save dialogs.
    if args.first().map(OsString::as_os_str) == Some(OsStr::new("--portal")) {
        std::process::exit(portal::run());
    }
    // D-Bus activated: answer "Show in folder" from other apps.
    if args.first().map(OsString::as_os_str) == Some(OsStr::new("--dbus-service")) {
        std::process::exit(fm1::run());
    }
    // Agent tools over stdio (Model Context Protocol): headless, no Qt.
    if args.first().map(OsString::as_os_str) == Some(OsStr::new("--mcp")) {
        std::process::exit(gust_agent::run());
    }
    // Internal: the administrator window, started by `pkexec` from "Open as
    // administrator". Only ever root, and only with a display socket owned
    // by the user who authenticated (pkexec sets PKEXEC_UID).
    if args.first().map(OsString::as_os_str) == Some(OsStr::new("--admin")) {
        if let Err(why) = prepare_admin_session(&args[1..]) {
            eprintln!("gust: not opening an administrator window: {why}");
            std::process::exit(1);
        }
    }
    // Internal: hold a clipboard offer after the window that made it.
    if args.first().map(OsString::as_os_str) == Some(OsStr::new("--clip-serve")) {
        std::process::exit(gust_core::clipboard::serve_from_stdin());
    }
    if flags.iter().any(|a| a == "--help" || a == "-h") {
        println!("gust [PATH]              open a folder, or a file in its folder");
        println!("gust -- PATH             the same, for a path that starts with a dash");
        println!("gust --default [on|off]  set or restore the default file manager");
        println!("gust --bind-keys [on|off] make Super+Shift+F open gust (Omarchy)");
        println!("gust --file-dialogs [on|off] answer other apps' Open/Save dialogs");
        println!("gust --mcp  serve device transfers to AI agents (MCP over stdio)");
        std::process::exit(0);
    }

    // Qt suppresses qDebug/qWarning output when stderr is not a terminal,
    // which hides QML errors from any automated run. Gust always wants them:
    // a silent QML failure is how a broken build looks healthy. Set only if
    // the user has not expressed their own preference, and through
    // `set_for_gust` so the applications Gust opens do not inherit it.
    if std::env::var_os("QT_FORCE_STDERR_LOGGING").is_none() {
        gust_core::childenv::set_for_gust("QT_FORCE_STDERR_LOGGING", "1");
    }
    if std::env::var_os("QT_ASSUME_STDERR_HAS_CONSOLE").is_none() {
        gust_core::childenv::set_for_gust("QT_ASSUME_STDERR_HAS_CONSOLE", "1");
    }

    // No GPU (a VM, a server, a machine whose driver is missing): Qt would
    // emulate OpenGL on the CPU through llvmpipe, which measured 2.5x the
    // memory and 1.5x the first-window time of Qt's own raster renderer.
    // Decided from sysfs before Qt starts; only THIS process is affected
    // (`set_for_gust`: an application opened from Gust gets the user's own
    // value back, so it is not forced into software rendering too),
    // and a user's own QT_QUICK_BACKEND / GUST_RENDERER always wins (plan §9:
    // nothing global, nothing about the compositor).
    // The Settings choice applies unless the user already chose in the
    // environment (GUST_RENDERER / QT_QUICK_BACKEND always win).
    let env_decides = matches!(
        std::env::var("GUST_RENDERER")
            .ok()
            .as_deref()
            .map(str::trim),
        Some("software" | "gpu" | "hardware")
    ) || ["QT_QUICK_BACKEND", "QSG_RHI_BACKEND"]
        .iter()
        .any(|key| std::env::var(key).is_ok_and(|value| !value.trim().is_empty()));
    let setting = preferences::process().renderer_before_qt();
    let software = match setting {
        _ if env_decides => {
            gust_core::renderer::choose_for_this_machine()
                == gust_core::renderer::Renderer::Software
        }
        gust_core::settings::RendererChoice::Software => true,
        gust_core::settings::RendererChoice::Gpu => false,
        gust_core::settings::RendererChoice::Auto => {
            gust_core::renderer::choose_for_this_machine()
                == gust_core::renderer::Renderer::Software
        }
    };
    if software {
        gust_core::childenv::set_for_gust("QT_QUICK_BACKEND", "software");
    }
    bridge::startup();
    let mut app = QGuiApplication::new();
    // A dialog has its own Wayland app id, so a window rule can float it
    // without touching Gust's ordinary windows (DESIGN §6.27).
    if std::env::var_os("GUST_CHOOSER").is_some_and(|mode| !mode.is_empty()) {
        QGuiApplication::set_desktop_file_name(&QString::from("gust-chooser"));
    }
    let mut engine = QQmlApplicationEngine::new();

    // A failed QML load must be LOUD and must exit non-zero. Silently running
    // an event loop with no window is the worst failure mode: the process
    // looks healthy while the user sees nothing. `objectCreationFailed` is
    // Qt's own signal for this, so we do not have to guess.
    //
    // Atomics rather than Cell: the connection closures must be Send.
    let failed = Arc::new(AtomicBool::new(false));
    let created = Arc::new(AtomicBool::new(false));

    let _fail_guard = {
        let failed = failed.clone();
        engine.as_mut().map(|e| {
            e.on_object_creation_failed(move |_engine, url| {
                eprintln!("gust: QML creation FAILED for {}", url.to_string());
                failed.store(true, Ordering::SeqCst);
            })
        })
    };

    let _created_guard = {
        let created = created.clone();
        engine.as_mut().map(|e| unsafe {
            e.on_object_created(move |_engine, obj, url| {
                if obj.is_null() {
                    eprintln!("gust: QML root object is null for {}", url.to_string());
                } else {
                    created.store(true, Ordering::SeqCst);
                }
            })
        })
    };

    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from(&QString::from(MAIN_QML)));
    }

    if failed.load(Ordering::SeqCst) || !created.load(Ordering::SeqCst) {
        eprintln!("gust: failed to load {MAIN_QML} — no root object was created.");
        eprintln!("gust: check the QML errors above, or whether the resource");
        eprintln!("gust: path matches the alias built into the qrc.");
        std::process::exit(2);
    }

    if let Some(app) = app.as_mut() {
        // A missing destination may never be listed again. Prune its old
        // records independently of the first window and the GUI thread.
        let _ = std::thread::Builder::new()
            .name("gust-prune-staging".into())
            .spawn(gust_ops::engine::prune_dead_claims);
        app.exec();
    }
    if !preferences::process().shutdown(std::time::Duration::from_millis(500)) {
        eprintln!("gust: preferences exit flush did not finish; pending changes may be unsaved");
    }
}
