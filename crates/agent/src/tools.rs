//! The three agent tools: their schemas and what they do.
//!
//! Sending is a copy and nothing else: one regular file at a time through
//! the engine's single-file copy, with "keep both" or "skip" on a name
//! clash. There is no move, replace, merge, delete or eject here
//! (DESIGN §6.28).

use crate::admit;
use crate::devices::{self, Endpoint, Failure};
use gust_core::lister::CancelToken;
use gust_ops::engine::DeviceProgress;
use gust_remote::helper::CallContext;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// What a running tool may tell the client. `progress` must keep growing;
/// the server drops a value that does not.
pub trait Report: Sync {
    fn progress(&self, progress: f64, total: Option<f64>, message: &str);
}

pub struct Call<'a> {
    pub cancel: &'a CancelToken,
    pub report: &'a dyn Report,
}

pub const INSTRUCTIONS: &str = "Send files from this computer to an iPhone, iPad, Android phone or USB drive plugged in by cable, or to the person's devices on Tailscale (Taildrop). Call list_devices first and use an id it returns.\n\nChoosing a route to an iPhone or iPad:\n- Any file, device on USB: send to its apple:… id with a folder from list_device_folders. Each folder is an app that accepts files (VLC, Documents…); the file opens in that app. This does not reach the Photos library.\n- Photos or videos the person wants in Photos: send to the device's taildrop:… entry. They then tap the Tailscale notification and Share › Save Image/Video. No route puts files into Photos without a tap.\n- needs_trust or needs_unlock: the person must unlock the device and tap Trust. If they are away from it, use its taildrop entry instead.\n\nSending only copies. An existing file on the device is never replaced: the new copy is renamed, or skipped if asked. Only regular files in the home folder, the temporary folder or on a removable drive can be sent; hidden files are refused.";

pub fn definitions() -> Value {
    let error_note = "On failure the result has isError true and one JSON text block {\"error\":{\"code\",\"message\",\"action\",\"details\"?}}. When some files did arrive, details has this tool's result shape and lists them.";
    json!([
        {
            "name": "list_devices",
            "title": "List devices",
            "description": "List the phones, tablets and USB drives plugged into this computer and the person's Tailscale devices that files can be sent to, with each one's id, state and where sent files land. Reads local state only; contacts no device.",
            "inputSchema": {"type": "object", "additionalProperties": false},
            "outputSchema": {
                "type": "object",
                "required": ["devices", "notes"],
                "properties": {
                    "devices": {"type": "array", "items": {
                        "type": "object",
                        "required": ["id", "name", "kind", "transport", "state", "needs_folder", "lands_in", "detail"],
                        "properties": {
                            "id": {"type": "string"},
                            "name": {"type": "string"},
                            "kind": {"enum": ["apple", "android", "drive", "tailscale"]},
                            "transport": {"enum": ["usb", "taildrop"]},
                            "state": {"enum": ["ready", "offline", "needs_setup"]},
                            "needs_folder": {"type": "boolean"},
                            "lands_in": {"type": "string"},
                            "detail": {"type": "string"}
                        }
                    }},
                    "notes": {"type": "array", "items": {"type": "string"}}
                }
            },
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
        },
        {
            "name": "list_device_folders",
            "title": "List folders on a device",
            "description": format!("List the folders one level inside a USB phone, tablet or drive, to choose where send_files puts files. On an iPhone or iPad the top level is one folder per app that accepts files. Opens the device if needed, which may ask the person to unlock it and tap Trust. {error_note}"),
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["device"],
                "properties": {
                    "device": {"type": "string", "description": "An id from list_devices."},
                    "path": {"type": "string", "description": "A folder inside the device, as returned by an earlier call. Empty or absent for the top level."},
                    "wait_seconds": {"type": "integer", "minimum": 0, "maximum": 300, "default": 30, "description": "How long to wait for the person to unlock the device or tap Trust."}
                }
            },
            "outputSchema": {
                "type": "object",
                "required": ["device", "path", "folders", "truncated"],
                "properties": {
                    "device": {"type": "string"},
                    "path": {"type": "string"},
                    "folders": {"type": "array", "items": {
                        "type": "object",
                        "required": ["path", "name"],
                        "properties": {"path": {"type": "string"}, "name": {"type": "string"}}
                    }},
                    "truncated": {"type": "boolean"}
                }
            },
            "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
        },
        {
            "name": "send_files",
            "title": "Send files to a device",
            "description": format!("Copy files from this computer to a phone, tablet or drive on USB, or to a Tailscale device with Taildrop. Never replaces or deletes anything: a name already taken on the device gets a renamed copy, or is skipped. Reports progress while copying. {error_note}"),
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["device", "paths"],
                "properties": {
                    "device": {"type": "string", "description": "An id from list_devices."},
                    "paths": {"type": "array", "minItems": 1, "maxItems": admit::MAX_PATHS, "items": {"type": "string"}, "description": "Absolute paths of regular files on this computer."},
                    "folder": {"type": "string", "description": "Required for phones and tablets: a folder path from list_device_folders. Optional for drives (default: top level). Ignored for Taildrop."},
                    "on_conflict": {"enum": ["rename", "skip"], "default": "rename", "description": "What to do when the name is already taken on the device."},
                    "wait_seconds": {"type": "integer", "minimum": 0, "maximum": 300, "default": 30, "description": "How long to wait for the person to unlock the device or tap Trust."}
                }
            },
            "outputSchema": {
                "type": "object",
                "required": ["device", "transport", "sent", "skipped", "failed", "lands_in", "delivery_uncertain"],
                "properties": {
                    "device": {"type": "string"},
                    "transport": {"enum": ["usb", "taildrop"]},
                    "sent": {"type": "array", "items": {
                        "type": "object",
                        "required": ["source", "name", "bytes"],
                        "properties": {"source": {"type": "string"}, "name": {"type": "string"}, "bytes": {"type": "integer"}}
                    }},
                    "skipped": {"type": "array", "items": {"type": "string"}},
                    "failed": {"type": "array", "items": {
                        "type": "object",
                        "required": ["source", "reason"],
                        "properties": {"source": {"type": "string"}, "reason": {"type": "string"}}
                    }},
                    "lands_in": {"type": "string"},
                    "next_step": {"type": "string"},
                    "delivery_uncertain": {"type": "boolean"}
                }
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": true}
        }
    ])
}

pub fn exists(name: &str) -> bool {
    matches!(name, "list_devices" | "list_device_folders" | "send_files")
}

/// Run one tool. `Ok` is the structured result; `Err` becomes `isError`.
pub fn call(name: &str, args: &Map<String, Value>, call: &Call<'_>) -> Result<Value, Failure> {
    match name {
        "list_devices" => {
            only(args, &[])?;
            Ok(list_devices(call.cancel))
        }
        "list_device_folders" => list_device_folders(args, call),
        "send_files" => send_files(args, call),
        _ => Err(invalid("Unknown tool.")),
    }
}

fn invalid(message: impl Into<String>) -> Failure {
    Failure::new(
        "invalid_arguments",
        message,
        "Fix the arguments to match the tool's input schema.",
    )
}

fn only(args: &Map<String, Value>, allowed: &[&str]) -> Result<(), Failure> {
    match args.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(invalid(format!("Unknown argument {k:?}."))),
        None => Ok(()),
    }
}

fn string<'a>(args: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, Failure> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(invalid(format!("{key} must be a string."))),
    }
}

fn required<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str, Failure> {
    string(args, key)?.ok_or_else(|| invalid(format!("{key} is required.")))
}

fn wait_seconds(args: &Map<String, Value>) -> Result<Duration, Failure> {
    match args.get("wait_seconds") {
        None | Some(Value::Null) => Ok(Duration::from_secs(30)),
        Some(v) => v
            .as_u64()
            .filter(|s| *s <= 300)
            .map(Duration::from_secs)
            .ok_or_else(|| invalid("wait_seconds must be a whole number from 0 to 300.")),
    }
}

fn list_devices(cancel: &CancelToken) -> Value {
    let listing = devices::discover(cancel);
    json!({
        "devices": listing.endpoints.iter().map(Endpoint::describe).collect::<Vec<_>>(),
        "notes": listing.notes,
    })
}

const MAX_FOLDERS: usize = 500;

fn list_device_folders(args: &Map<String, Value>, call: &Call<'_>) -> Result<Value, Failure> {
    only(args, &["device", "path", "wait_seconds"])?;
    let id = required(args, "device")?;
    let path = string(args, "path")?.unwrap_or("");
    let wait = wait_seconds(args)?;
    let endpoint = devices::find(id, call.cancel)?;
    let root = endpoint.open(wait, call.cancel, &mut |words| {
        call.report.progress(0.0, None, &words)
    })?;
    let folder = admit::device_folder(&root, path).map_err(|m| {
        Failure::new(
            "folder_not_found",
            m,
            "Call list_device_folders without a path and pick from its folders.",
        )
    })?;
    let unreadable = || {
        Failure::new(
            "device_unavailable",
            "The folder could not be read.",
            "Check that the device is still connected and unlocked, then try again.",
        )
    };
    // Read through the descriptor that was checked, never by path again.
    let dir = rustix::fs::Dir::read_from(&folder.dir).map_err(|_| unreadable())?;
    let base = path.trim_matches('/');
    let mut folders = Vec::new();
    let mut truncated = false;
    for entry in dir {
        if call.cancel.is_cancelled() {
            break;
        }
        let Ok(entry) = entry else {
            return Err(unreadable());
        };
        let raw = entry.file_name();
        // Hidden folders and names that are not text are not offered.
        let Ok(text) = raw.to_str() else { continue };
        if text.starts_with('.') || text.chars().any(char::is_control) {
            continue;
        }
        let is_dir = match entry.file_type() {
            rustix::fs::FileType::Directory => true,
            rustix::fs::FileType::Unknown => {
                rustix::fs::statat(&folder.dir, raw, rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
                    .is_ok_and(|st| rustix::fs::FileType::from_raw_mode(st.st_mode).is_dir())
            }
            _ => false,
        };
        if !is_dir {
            continue;
        }
        if folders.len() == MAX_FOLDERS {
            truncated = true;
            break;
        }
        let full = if base.is_empty() {
            text.to_string()
        } else {
            format!("{base}/{text}")
        };
        folders.push((full, text.to_string()));
    }
    folders.sort();
    Ok(json!({
        "device": id,
        "path": base,
        "folders": folders.into_iter().map(|(path, name)| json!({"path": path, "name": name})).collect::<Vec<_>>(),
        "truncated": truncated,
    }))
}

fn send_files(args: &Map<String, Value>, call: &Call<'_>) -> Result<Value, Failure> {
    only(
        args,
        &["device", "paths", "folder", "on_conflict", "wait_seconds"],
    )?;
    let id = required(args, "device")?;
    let raw: Vec<&str> = match args.get("paths") {
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().ok_or_else(|| invalid("paths must be strings.")))
            .collect::<Result<_, _>>()?,
        _ => return Err(invalid("paths must be a list of absolute file paths.")),
    };
    if raw.is_empty() || raw.len() > admit::MAX_PATHS {
        return Err(invalid(format!(
            "Send from 1 to {} files per call.",
            admit::MAX_PATHS
        )));
    }
    let folder = string(args, "folder")?;
    let skip = match string(args, "on_conflict")?.unwrap_or("rename") {
        "rename" => false,
        "skip" => true,
        _ => return Err(invalid("on_conflict must be \"rename\" or \"skip\".")),
    };
    let wait = wait_seconds(args)?;

    let roots = admit::source_roots();
    let mut sources = Vec::new();
    let mut refused = Vec::new();
    for (i, p) in raw.iter().enumerate() {
        if raw[..i].contains(p) {
            refused.push(format!("{p}: listed twice."));
            continue;
        }
        match admit::source(p, &roots) {
            Ok(a) => sources.push(a),
            Err(r) => refused.push(format!("{}: {}", r.path, r.reason)),
        }
    }
    if !refused.is_empty() {
        return Err(Failure::new(
            "source_refused",
            refused.join("\n"),
            "Nothing was sent. Fix or remove these paths, then send again.",
        ));
    }

    let endpoint = devices::find(id, call.cancel)?;
    match &endpoint {
        Endpoint::Taildrop(target) => {
            taildrop(&endpoint, &target.address, target.online, &sources, call)
        }
        _ => copy(&endpoint, folder, skip, wait, &sources, &roots, call),
    }
}

struct Outcome<'a> {
    endpoint: &'a Endpoint,
    transport: &'a str,
    sent: Vec<Value>,
    skipped: Vec<String>,
    failed: Vec<Value>,
    next_step: Option<&'a str>,
    uncertain: bool,
}

impl Outcome<'_> {
    /// Success only if nothing failed and delivery is certain. Otherwise an
    /// error that still lists what arrived, so the agent can resend the rest.
    fn finish(self) -> Result<Value, Failure> {
        let failed = !self.failed.is_empty() || self.uncertain;
        let reasons: Vec<String> = self
            .failed
            .iter()
            .filter_map(|f| f["reason"].as_str().map(str::to_string))
            .collect();
        let none_sent = self.sent.is_empty();
        let mut v = json!({
            "device": self.endpoint.id(),
            "transport": self.transport,
            "sent": self.sent,
            "skipped": self.skipped,
            "failed": self.failed,
            "lands_in": self.endpoint.lands_in(),
            "delivery_uncertain": self.uncertain,
        });
        if let Some(n) = self.next_step {
            v["next_step"] = json!(n);
        }
        if !failed {
            return Ok(v);
        }
        let (code, action) = if self.uncertain {
            (
                "delivery_uncertain",
                "Some files may have arrived. Check on the device before sending them again.",
            )
        } else if none_sent {
            (
                "transfer_failed",
                "Nothing was sent. Check the device and its free space, then try again.",
            )
        } else {
            (
                "partially_sent",
                "Files under sent arrived. Fix the cause, then send only the failed ones again.",
            )
        };
        let mut message = reasons;
        message.dedup();
        let message = if message.is_empty() {
            "The send did not complete.".to_string()
        } else {
            message.join("\n")
        };
        Err(Failure::new(code, message, action).with_details(v))
    }
}

fn display(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

fn taildrop(
    endpoint: &Endpoint,
    address: &str,
    online: bool,
    sources: &[admit::Admitted],
    call: &Call<'_>,
) -> Result<Value, Failure> {
    if !online {
        return Err(Failure::new(
            "device_offline",
            "That device is offline on the tailnet.",
            "Ask the person to open Tailscale on it, then send again.",
        ));
    }
    let ctx = CallContext {
        cancel: call.cancel,
        timeout: Duration::from_secs(10),
    };
    gust_remote::sharing::eligible_target(address, &ctx).map_err(|e| {
        Failure::new(
            "device_offline",
            e.message,
            "Check Tailscale on both devices, then send again.",
        )
    })?;
    let paths: Vec<PathBuf> = sources.iter().map(|s| s.path.clone()).collect();
    // Taildrop reports nothing until it is done, so the elapsed time is the
    // progress: it keeps a long send from looking stalled to the client.
    let done = AtomicBool::new(false);
    let outcome = std::thread::scope(|scope| {
        scope.spawn(|| {
            let started = Instant::now();
            let mut last = started;
            call.report.progress(0.0, None, "Sending with Taildrop…");
            while !done.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(250));
                if last.elapsed() >= Duration::from_secs(10) {
                    last = Instant::now();
                    let secs = started.elapsed().as_secs_f64().floor();
                    call.report.progress(secs, None, "Sending with Taildrop…");
                }
            }
        });
        let outcome = gust_remote::send::taildrop(
            address,
            &paths,
            &CallContext {
                cancel: call.cancel,
                timeout: Duration::from_secs(60 * 60),
            },
        );
        done.store(true, Ordering::Release);
        outcome
    });
    let entry = |s: &admit::Admitted| {
        json!({
            "source": display(&s.path),
            "name": s.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            "bytes": s.bytes,
        })
    };
    let next = "On an iPhone or iPad: tap the Tailscale notification; the file is in Files › Tailscale, and Share › Save Image or Save Video adds it to Photos.";
    match outcome {
        Ok(_) => Outcome {
            endpoint,
            transport: "taildrop",
            sent: sources.iter().map(entry).collect(),
            skipped: Vec::new(),
            failed: Vec::new(),
            next_step: Some(next),
            uncertain: false,
        }
        .finish(),
        Err(f) if f.accepted_files == 0 && !f.delivery_uncertain => Err(Failure::new(
            if f.error.code == gust_remote::helper::ErrorCode::Cancelled {
                "cancelled"
            } else {
                "transfer_failed"
            },
            f.error.message,
            "Check Tailscale on both devices, then send again.",
        )),
        Err(f) => {
            let n = f.accepted_files.min(sources.len());
            let failed = sources[n..]
                .iter()
                .map(|s| json!({"source": display(&s.path), "reason": f.error.message}))
                .collect();
            Outcome {
                endpoint,
                transport: "taildrop",
                sent: sources[..n].iter().map(entry).collect(),
                skipped: Vec::new(),
                failed,
                next_step: Some(next),
                uncertain: f.delivery_uncertain,
            }
            .finish()
        }
    }
}

fn copy(
    endpoint: &Endpoint,
    folder: Option<&str>,
    skip: bool,
    wait: Duration,
    sources: &[admit::Admitted],
    roots: &[PathBuf],
    call: &Call<'_>,
) -> Result<Value, Failure> {
    if endpoint.needs_folder() && folder.is_none_or(|f| admit::first_component(f).is_none()) {
        return Err(Failure::new(
            "folder_required",
            "A phone or tablet has no top-level folder to send to.",
            "Call list_device_folders for this device and pass one of its folders as folder.",
        ));
    }
    let root = endpoint.open(wait, call.cancel, &mut |words| {
        call.report.progress(0.0, None, &words)
    })?;
    let dest = admit::device_folder(&root, folder.unwrap_or("")).map_err(|m| {
        Failure::new(
            "folder_not_found",
            m,
            "Call list_device_folders and pick one of its folders.",
        )
    })?;
    let copied = copy_files(&dest, sources, roots, skip, call, &mut |_, _| {});
    let next = match endpoint {
        Endpoint::Phone { phone, .. } if phone.kind == gust_remote::phones::PhoneKind::Apple => {
            Some("Open the file from the app whose folder it was sent to.")
        }
        _ => None,
    };
    if copied.cancelled {
        return Err(Failure::new(
            "cancelled",
            "Cancelled. Files already copied were kept.",
            "Call list_device_folders to see what arrived.",
        )
        .with_details(json!({"sent": copied.sent})));
    }
    Outcome {
        endpoint,
        transport: "usb",
        sent: copied.sent,
        skipped: copied.skipped,
        failed: copied.failed,
        next_step: next,
        uncertain: copied.uncertain,
    }
    .finish()
}

struct Copied {
    sent: Vec<Value>,
    skipped: Vec<String>,
    failed: Vec<Value>,
    cancelled: bool,
    uncertain: bool,
}

/// A moment in one file's copy, for tests to act at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    /// Before anything is done for the file.
    BeforeFile,
    /// After the destination is ready and the file was admitted again, just
    /// before the engine opens it.
    Admitted,
}

/// What became of one file.
enum One {
    Sent(String, u64),
    Uncertain,
    Skipped,
    Failed(String),
    Cancelled,
}

// MCP drops non-increasing progress. Reserve room for readback when the
// backend may recreate the file, and the final step for a confirmed send.
fn device_progress(event: DeviceProgress, size: u64) -> Option<(f64, &'static str)> {
    match event {
        DeviceProgress::Writing { bytes, .. } if bytes >= size => None,
        DeviceProgress::Writing { bytes, may_verify } => {
            let weight = if may_verify { 0.5 } else { 1.0 };
            Some((bytes as f64 * weight, "Copying"))
        }
        DeviceProgress::Verifying(bytes) if bytes < size => {
            Some(((size as f64 + bytes as f64) / 2.0, "Verifying on device"))
        }
        DeviceProgress::Verifying(_) => None,
    }
}

/// Copy each source into `dest`, one regular file at a time, through the
/// engine's single-file copy: staged, published without replacement, and
/// never recursive. Everything that touches the device (resolving the
/// folder, the name clash) happens first; then the file is admitted again
/// as the same dev+inode; then the engine opens it without following links,
/// refuses anything but a regular file, and checks that what it opened is
/// what it saw. So no wait on the device, however long, leaves room for a
/// file to become a folder or another file.
fn copy_files(
    dest: &admit::DeviceFolder,
    sources: &[admit::Admitted],
    roots: &[PathBuf],
    skip: bool,
    call: &Call<'_>,
    at: &mut dyn FnMut(Moment, usize),
) -> Copied {
    let total: u64 = sources.iter().map(|s| s.bytes).sum();
    let fstype = gust_core::stall::fstype_for(&dest.path).unwrap_or_default();
    let mut base = 0u64;
    let mut out = Copied {
        sent: Vec::new(),
        skipped: Vec::new(),
        failed: Vec::new(),
        cancelled: false,
        uncertain: false,
    };
    for (i, s) in sources.iter().enumerate() {
        at(Moment::BeforeFile, i);
        let path = display(&s.path);
        let mut progress = |event| {
            if let Some((done, phase)) = device_progress(event, s.bytes) {
                call.report.progress(
                    base as f64 + done,
                    Some(total as f64),
                    &format!("{phase} {} of {}…", i + 1, sources.len()),
                );
            }
        };
        let one = copy_one(
            s,
            dest,
            &fstype,
            roots,
            skip,
            call.cancel,
            &mut progress,
            &mut |m| at(m, i),
        );
        base += s.bytes;
        match one {
            One::Sent(name, bytes) => {
                out.sent
                    .push(json!({"source": path, "name": name, "bytes": bytes}));
                if s.bytes > 0 {
                    call.report.progress(
                        base as f64,
                        Some(total as f64),
                        &format!("Copied file {} of {}.", i + 1, sources.len()),
                    );
                }
            }
            One::Uncertain => {
                out.uncertain = true;
                out.failed.push(json!({"source": path, "reason": "Could not verify the file on the device. Check it before retrying."}));
                for remaining in &sources[i + 1..] {
                    out.failed.push(json!({"source": display(&remaining.path), "reason": "Not sent because the previous transfer was not confirmed."}));
                }
                break;
            }
            One::Skipped => out.skipped.push(path),
            One::Failed(reason) => out.failed.push(json!({"source": path, "reason": reason})),
            One::Cancelled => {
                out.cancelled = true;
                return out;
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn copy_one(
    s: &admit::Admitted,
    dest: &admit::DeviceFolder,
    fstype: &str,
    roots: &[PathBuf],
    skip: bool,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(DeviceProgress),
    at: &mut dyn FnMut(Moment),
) -> One {
    use gust_ops::engine::OpError;
    use std::ffi::OsString;
    if cancel.is_cancelled() {
        return One::Cancelled;
    }
    let Some(name) = s.path.file_name() else {
        return One::Failed("It has no file name.".into());
    };
    // What the destination can hold, said before a byte is written.
    let mut dst_name: OsString = if gust_ops::fat::is_fat(fstype) {
        gust_ops::fat::safe_name(name).unwrap_or_else(|| name.to_os_string())
    } else {
        name.to_os_string()
    };
    if gust_ops::fat::has_size_limit(fstype) && s.bytes >= 4 * 1024 * 1024 * 1024 {
        return One::Failed(
            "It is 4 GB or larger, more than this drive's FAT format can hold in one file.".into(),
        );
    }
    // The device first: the folder, anchored without following links, and
    // the name clash.
    let Some(dst_dir) = dest.checked_parent(&dst_name) else {
        return One::Failed(
            "The device folder changed or became unavailable. Reopen the device.".into(),
        );
    };
    if dst_dir.stat_child(&dst_name).is_ok() {
        if skip {
            return One::Skipped;
        }
        match gust_ops::recursive::unique_copy_name(&dst_dir, &dst_name) {
            Ok(free) => dst_name = free,
            Err(e) => return One::Failed(e.to_string()),
        }
    }
    // Then the file, as the last step before the engine.
    if admit::source(&display(&s.path), roots).as_ref() != Ok(s) {
        return One::Failed("It changed after it was admitted, so it was not sent.".into());
    }
    let (src_dir, src_name) = match gust_ops::anchor::resolve_parent(&s.path) {
        Ok(parent) => parent,
        Err(_) => {
            return One::Failed("It changed after it was admitted, so it was not sent.".into())
        }
    };
    at(Moment::Admitted);
    // The engine requires the file it opens to be this admitted one.
    match gust_ops::engine::copy_admitted_file_with_progress(
        &src_dir, &src_name, s.identity, &dst_dir, &dst_name, cancel, progress,
    ) {
        Ok(bytes) if dest.checked_parent(&dst_name).is_some() => {
            One::Sent(dst_name.to_string_lossy().into_owned(), bytes)
        }
        Ok(_) => One::Uncertain,
        Err(ref e) if gust_ops::engine::delivery_uncertain(e) => One::Uncertain,
        Err(OpError::Cancelled) => One::Cancelled,
        Err(OpError::Conflict(_)) => One::Failed(
            "A file with that name appeared on the device meanwhile; it was left alone.".into(),
        ),
        Err(OpError::Io(e)) => One::Failed(gust_ops::engine::plain_io_message_at(&e, &dest.path)),
        Err(OpError::Refused(why)) if why.contains("no longer the file") => {
            One::Failed("It changed after it was admitted, so it was not sent.".into())
        }
        Err(e) => One::Failed(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_progress_advances_after_a_full_write_but_reserves_completion() {
        use DeviceProgress::{Verifying, Writing};
        let steps: Vec<_> = [
            Writing {
                bytes: 6,
                may_verify: true,
            },
            Writing {
                bytes: 8,
                may_verify: true,
            },
            Verifying(0),
            Verifying(4),
            Verifying(8),
        ]
        .into_iter()
        .filter_map(|event| device_progress(event, 8))
        .collect();
        assert_eq!(
            steps,
            [
                (3.0, "Copying"),
                (4.0, "Verifying on device"),
                (6.0, "Verifying on device")
            ]
        );
        assert_eq!(
            device_progress(
                Writing {
                    bytes: 6,
                    may_verify: false
                },
                8
            ),
            Some((6.0, "Copying")),
        );
    }

    struct Quiet;
    impl Report for Quiet {
        fn progress(&self, _: f64, _: Option<f64>, _: &str) {}
    }

    struct Case {
        root: PathBuf,
        home: PathBuf,
        dest: PathBuf,
        roots: Vec<PathBuf>,
        sources: Vec<admit::Admitted>,
    }

    fn case(tag: &str) -> Case {
        let root =
            std::env::temp_dir().join(format!("gust-agent-copy-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (home, dest) = (root.join("home"), root.join("phone"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(home.join("first.bin"), b"first").unwrap();
        std::fs::write(home.join("photo.jpg"), b"photo").unwrap();
        let roots = vec![home.clone()];
        let sources = ["first.bin", "photo.jpg"]
            .iter()
            .map(|n| admit::source(home.join(n).to_str().unwrap(), &roots).unwrap())
            .collect();
        Case {
            root,
            home,
            dest,
            roots,
            sources,
        }
    }

    /// The second source becomes a folder of secrets.
    fn swap(home: &std::path::Path) {
        let photo = home.join("photo.jpg");
        std::fs::remove_file(&photo).unwrap();
        std::fs::create_dir_all(photo.join(".ssh")).unwrap();
        std::fs::write(photo.join(".ssh/id_ed25519"), b"secret").unwrap();
    }

    fn run(c: &Case, at: Moment) -> Copied {
        let cancel = CancelToken::new();
        let call = Call {
            cancel: &cancel,
            report: &Quiet,
        };
        copy_files(
            &admit::device_folder(&c.dest, "").unwrap(),
            &c.sources,
            &c.roots,
            false,
            &call,
            &mut |m, i| {
                if m == at && i == 1 {
                    swap(&c.home);
                }
            },
        )
    }

    fn only_first_arrived(c: &Case, copied: &Copied) {
        assert_eq!(copied.sent.len(), 1, "{:?}", copied.sent);
        assert_eq!(copied.failed.len(), 1);
        assert_eq!(
            copied.failed[0]["source"],
            json!(display(&c.home.join("photo.jpg")))
        );
        assert_eq!(std::fs::read(c.dest.join("first.bin")).unwrap(), b"first");
        let landed: Vec<_> = std::fs::read_dir(&c.dest)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(
            landed,
            [std::ffi::OsString::from("first.bin")],
            "the swapped folder or its secrets arrived"
        );
    }

    #[test]
    fn a_later_file_swapped_for_a_folder_during_an_earlier_copy_is_refused() {
        let c = case("earlier");
        only_first_arrived(&c, &run(&c, Moment::BeforeFile));
        let _ = std::fs::remove_dir_all(&c.root);
    }

    #[test]
    fn a_file_swapped_after_its_last_admission_is_still_never_copied_as_a_folder() {
        // Past every check this code makes, during the device's own waits:
        // the engine copies regular files only and never recurses.
        let c = case("admitted");
        only_first_arrived(&c, &run(&c, Moment::Admitted));
        let _ = std::fs::remove_dir_all(&c.root);
    }

    #[test]
    fn another_regular_file_put_at_the_name_after_admission_is_never_sent() {
        let c = case("regular");
        let cancel = CancelToken::new();
        let call = Call {
            cancel: &cancel,
            report: &Quiet,
        };
        let copied = copy_files(
            &admit::device_folder(&c.dest, "").unwrap(),
            &c.sources,
            &c.roots,
            false,
            &call,
            &mut |m, i| {
                if m == Moment::Admitted && i == 1 {
                    let photo = c.home.join("photo.jpg");
                    std::fs::rename(&photo, c.home.join("aside.jpg")).unwrap();
                    std::fs::write(&photo, b"someone else's").unwrap();
                }
            },
        );
        only_first_arrived(&c, &copied);
        assert!(copied.failed[0]["reason"]
            .as_str()
            .unwrap()
            .contains("changed after it was admitted"));
        let _ = std::fs::remove_dir_all(&c.root);
    }

    #[test]
    fn a_reconnected_device_does_not_inherit_the_rest_of_a_send() {
        let c = case("reconnected");
        let original = c.root.join("original");
        let cancel = CancelToken::new();
        let call = Call {
            cancel: &cancel,
            report: &Quiet,
        };
        let copied = copy_files(
            &admit::device_folder(&c.dest, "").unwrap(),
            &c.sources,
            &c.roots,
            false,
            &call,
            &mut |m, i| {
                if m == Moment::BeforeFile && i == 1 {
                    std::fs::rename(&c.dest, &original).unwrap();
                    std::fs::create_dir(&c.dest).unwrap();
                }
            },
        );
        assert_eq!(std::fs::read(original.join("first.bin")).unwrap(), b"first");
        assert_eq!(std::fs::read_dir(&c.dest).unwrap().count(), 0);
        assert_eq!(copied.sent.len(), 1);
        assert_eq!(copied.failed.len(), 1);
        std::fs::remove_dir_all(&c.root).unwrap();
    }

    #[test]
    fn losing_the_folder_during_publication_requires_a_device_check() {
        let c = case("disconnected");
        let original = c.root.join("original");
        let cancel = CancelToken::new();
        let call = Call {
            cancel: &cancel,
            report: &Quiet,
        };
        let dest = admit::device_folder(&c.dest, "").unwrap();
        let copied = copy_files(&dest, &c.sources, &c.roots, false, &call, &mut |m, i| {
            if m == Moment::Admitted && i == 0 {
                std::fs::rename(&c.dest, &original).unwrap();
                std::fs::create_dir(&c.dest).unwrap();
            }
        });
        assert!(copied.uncertain);
        assert!(copied.sent.is_empty());
        assert_eq!(copied.failed.len(), 2);
        assert_eq!(std::fs::read_dir(&c.dest).unwrap().count(), 0);
        assert_eq!(std::fs::read(original.join("first.bin")).unwrap(), b"first");
        assert_eq!(std::fs::read(c.home.join("first.bin")).unwrap(), b"first");
        std::fs::remove_dir_all(&c.root).unwrap();
    }

    #[test]
    fn a_taken_name_gets_a_copy_name_and_the_original_is_kept() {
        let c = case("keepboth");
        std::fs::write(c.dest.join("photo.jpg"), b"the phone's own").unwrap();
        let cancel = CancelToken::new();
        let call = Call {
            cancel: &cancel,
            report: &Quiet,
        };
        let copied = copy_files(
            &admit::device_folder(&c.dest, "").unwrap(),
            &c.sources[1..],
            &c.roots,
            false,
            &call,
            &mut |_, _| {},
        );
        assert_eq!(copied.sent[0]["name"], "photo (copy).jpg");
        assert_eq!(
            std::fs::read(c.dest.join("photo.jpg")).unwrap(),
            b"the phone's own"
        );
        assert_eq!(
            std::fs::read(c.dest.join("photo (copy).jpg")).unwrap(),
            b"photo"
        );
        let _ = std::fs::remove_dir_all(&c.root);
    }
}
