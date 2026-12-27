# Testing Gust

A successful command is evidence only for its stated scope and selected source.
Release qualification requires no skipped or ignored cases in each required gate,
an installed artifact matching the recorded build, and native desktop/theme
acceptance. Historical source tests do not qualify a current installation.

## Source and Rust tests

```sh
python3 tests/test-release-runners.py
python3 tests/test-package-artifacts.py
python3 tests/test-source-archive.py
python3 tests/check-setup-packaging.py
python3 packaging/check-dependencies.py
./tests/run-tests.sh
./tests/run-tests.sh --app
./tests/run-tests.sh --workspace
./tests/run-tests.sh --required
```

The runner uses a fresh private directory under `target/test-runs/` for each
invocation, including concurrent invocations. `cargo.log` and `skips.tsv` are raw
private evidence; `summary.json` and stdout contain aggregate counts. Instrumented
runtime skips are subtracted from libtest's pass count. Required mode sets
`GUST_ALL_REQUIRED=1` and also rejects recorded skips, ignored tests, malformed
accounting and a command that exits zero without observed tests. A compilation
failure is a failure even if no test summary was printed. Filters still select
only their stated tests; filtered-out tests are not evidence of coverage.

Failure summaries additionally expose at most 16 Rust error codes and 16 crate
names already present in Cargo.lock, plus build-script/native-compiler/test-process
failure categories. Custom-build-command headers use the same locked-crate
allowlist; fixed Qt detection/tool, QML generation and cc-rs markers expose only
booleans. These are observed markers, not an inferred dependency diagnosis.
Hosted library observation explicitly sets `GUST_PUBLIC_TEST_IDS=1`. This adds
at most 64 failed integration-test identifiers, each matched exactly to a
top-level `#[test]` declaration in committed HEAD and an allowlisted Gust crate.
Only uniquely owned integration targets qualify. Dirty source, unknown targets,
nested/unit names and unavailable Git metadata cannot supply identifiers;
unreported failures remain counted as unclassified. Local runs keep identifiers
private by default. Identifier collection never changes the test result.
Diagnostic prose, paths, source excerpts and panic payloads
remain in the private log. Gate output preserves these bounded fields so a
hosted failure can be investigated without publishing raw evidence.

`--package-unit` explicitly selects `--lib` and filters the one manual disk
benchmark `recursive::tests::copy_1000_small_files`. Its exclusion is recorded in
the summary, rather than counted as a pass. Every other ignored test still fails
required mode. The benchmark needs a separately provisioned destination and its
own measurement/acceptance; enabling all ignored tests cannot qualify it.

The ledger can account only for tests using `gust_testkit::skip!`; crate owners
must instrument new fixture early returns. Individual fixture flags such as
`GUST_SSHFS_REQUIRED=1` and `GUST_PREVIEWS_REQUIRED=1` remain supported by their
owning crates. No fixture service or live clipboard is enabled implicitly.

The app test suite needs `dbus-daemon` for its display-free chooser lifecycle
tests. They use private buses to check that closing a request or disconnecting
its owner reaps that chooser while other callers remain active. A FIFO holds
one result read to check that the dispatcher still handles cancellation and
discards a late result after the same request path is reused.

Use minimal selectors and the shared `/tmp/gust-build.lock` for compilation in
this development environment. `tests/release-gates.py` acquires it nonblockingly
around Rust/model checks; `packaging/build-artifact.py` owns it for release builds.
Do not nest those commands inside another acquisition of the same lock. A busy
lease is SKIP/TEMPFAIL, not a test pass. Direct Cargo commands need an externally
coordinated build lease.
The owned command boundary retires surviving descendants before returning any
immediate-child status, including success, failure or direct child termination.
Synthetic builder/gate tests verify lease exclusion while those descendants are
live, retirement before status/receipt publication, and unrelated-process safety.

## Fast GitHub Actions checks

`.github/workflows/ci.yml` runs on pull requests, pushes to `master`, and
manual dispatch. Its `Check` job runs formatting, `just lint`, the library
test runner, and a debug build of the complete Rust/Qt application on Ubuntu
26.04 with Qt 6.10, which supports the Qt Quick features Gust already uses.
Dependencies are locked to `Cargo.lock` for compilation and tests.

One job shares build outputs between lint, tests and the app build. Cargo
downloads and compiled dependencies are cached across runs; debug symbols
and incremental compilation are disabled to reduce cache size. Downloaded
Ubuntu packages are cached too, and installation uses the HTTPS Ubuntu
mirror after the default Azure mirror took over ten minutes in a hosted run.
The package cache is saved immediately after installation, even if later
checks fail; changes to the workflow invalidate it. New commits
cancel outdated runs for the same PR or branch. Branch pushes outside
`master` do not duplicate the PR run, and there is no platform matrix or
release build in this fast check. The job has a 15-minute timeout, including
cold builds; a cached run should be measured before assigning a time budget.

Changes limited to Markdown and `docs/screens/` skip setup and compilation
while still completing `Check`, so it can be required by branch protection.
If the two-commit checkout cannot resolve the comparison base (for example,
a multi-commit push to `master`), checks run conservatively. Manual dispatch
always runs the full check. Packaging files under `docs/release/` still
trigger checks.

Hosted CI has no Omarchy compositor or live remote fixtures. Missing fixture
cases remain explicit skips in the test log and workflow summary, rather
than being counted as passes. A green `Check` covers only the fast checks;
real-desktop QA, the theme matrix, benchmarks, and the fixture-required
release tests remain separate gates before landing or releasing. Run
`just test-required` with the fixtures and desktop session available, plus
`just qa-release`, `just theme-matrix`, and `just bench` against the candidate.

## Gate orchestration

```sh
python3 tests/release-gates.py --gate static --required --output /tmp/gust-static-fresh
python3 tests/release-gates.py --gate app --required --output /tmp/gust-app-fresh
python3 tests/release-gates.py --gate models --output /tmp/gust-models-fresh
```

Output must be fresh and outside the checkout. Every gate is named PASS, FAIL or
SKIP. `--required` makes every non-PASS fatal. Without it, skips remain explicit
and are never a release qualification. `--gate` can be repeated. With no selector,
all implemented gate scopes are requested, including unavailable native gates.
Benchmark and hardware/provider acceptance remain separate coordinated work;
this runner never turns their historical evidence into a current pass.

`library-unit` selects that package unit scope; `libraries` includes integration/doc tests.
`app` runs the app Rust tests and requires Qt >= 6.11.2 build tools. An explicit
`QMAKE` is authoritative; a missing/old selection cannot fall back to system Qt.
`model-seams` runs the
portable ConnectPanel and phone-worker source-extraction harnesses. `models` also
requests tab, pane and insertion harnesses; their existing KVM/UID-1000 admission
is preserved. These seams substitute external model I/O/CXX transport and do not
establish real native job, portal, focus or clipboard behavior. App-local tests
remain owned by the app lane.

`python3 tests/file-icon.py` checks the shipped icon component's software
rendering with deterministic theme tokens: clipping, visibility, opacity,
delegate reuse, theme changes and icon sizes. `QT_SCALE_FACTOR` selects display
scaling; CI runs 1, 1.5 and 2 with the selected Qt SDK's `qmltestrunner`
(`--runner`). These pixel checks do not substitute for native desktop QA.

`python3 tests/tile-layout.py` checks the Grid's arithmetic at several widths and
folder sizes: tiles never overlap, every tile is found where it is placed, nothing
in view is missed, the arrow keys reach both ends and a band takes exactly what it
touches. It needs neither the application module nor a display.

## Contained fixtures and native acceptance

`python3 tests/view-navigation.py` loads the shipped Rows/Grid/Columns QML against
a recording Qt list model and a deterministic theme service. It bounds shared
cursor-property reads per step and checks current-item paint through far jumps
and delegate reuse. Run again with `QT_SCALE_FACTOR=2`; `--observe` records an
older revision without enforcing the new dependency bound. It requires PySide6;
CI uses an isolated, pinned Qt Python environment. These component tests do not
establish filesystem, CXX transport or real desktop input behavior.

```sh
flock -w 120 /tmp/gust-qa.lock python3 tests/qa-lists-and-columns.py \
  --binary target/release/gust --output /tmp/gust-list-journeys-fresh
```

This runner starts a private labwc desktop with synthetic files. Pass
`--case search_fast_enter` or `--case filter_fast_enter` to check two rapid
Return presses against a large folder. Both cases check the resulting path
and reject opening a row from the unfiltered list. The full run also
covers empty-folder actions, clearing filters, search recovery, viewport-sized
page selection, and list and column navigation. Use a fresh output directory.

For a visual check at 640 pixels wide, compare the [original list](screens/browsing/narrow-before.png)
with the [updated list](screens/browsing/narrow-after.png). The long PDF name
and its two tags should end before the size column. After Enter, the
[search results](screens/browsing/search-results.png) should keep the query
visible. A [folder containing only hidden files](screens/browsing/hidden-files.png)
should offer to reveal them.

```sh
python3 tests/qa-optimization.py --binary target/release/gust \
  --projection-handoff all --output /tmp/gust-handoff-fresh
```

The handoff test pastes a filter and right-clicks an original row after
the toolbar moves. It requires the replacement rows to arrive while the
menu is open, verifies the exact clipboard target, and checks both files
through a two-file rename and Undo. If the machine completes the metadata
pass before the click lands, use a larger fixture such as `--entries 350000`.

```sh
python3 tests/qa-source-cancel.py --binary /path/to/release/gust --output /tmp/gust-source-cancel-fresh
```

This native journey needs unprivileged FUSE, its development headers, labwc,
wlr-randr, grim, wtype and dbus-daemon. It starts its own compositor, bus, HOME
and synthetic filesystem; it never drives the user's desktop or uses accounts.
Output must be fresh and outside the checkout. It checks cursor navigation in
all three views, repeated copy/move cancellation while source reads remain held,
the process-wide reader bound and saturation refusal, partial staging cleanup,
recovery, byte equality and identity-checked undo. Screenshots and raw receipts
remain in that private output. Missing prerequisites return SKIP (77), and a busy
QA lease returns TEMPFAIL (75). Neither is a pass. Blocked source metadata or
destination I/O still has no cancellation deadline.

`tests/make-fixture.sh` accepts only a fresh/empty owned directory below `/tmp`.
It refuses existing data, traversal and symlink ancestry instead of deleting a
caller-selected tree. Regression tests verify that refused destinations and
symlink targets retain sentinel data. This guard is not a claim that every
legacy desktop/remote fixture script has the same containment.

The native gate consumes the UI-owned `ui-flea-journeys.sh` contract. Until that
local script is available, the gate is SKIP. It may be selected from an unpushed
UI integration checkout using `--native-runner`; that does not authorize
publishing the UI code. The runner owns `/tmp/gust-qa.lock` and closes the
descriptor for children. The current local UI contract creates a private
headless labwc compositor and uses its absolute Wayland socket, with synthetic
HOME/XDG roots. It stops only its own Gust/compositor PIDs; input cannot reach
the host desktop.
Callers must not acquire the QA lease again.

```sh
GUST_DEDICATED_QA=1 python3 tests/release-gates.py --gate native --required \
  --installed-root /tmp/gust-package-fresh/root \
  --native-runner /path/to/local-ui-checkout/tests/ui-flea-journeys.sh \
  --output /tmp/gust-native-fresh
```

The private lab needs labwc, grim, wtype, wl-paste, python3 and wlr-randr; the
UI-owned runner admits these prerequisites. It does not require a host Wayland
or Hyprland session. Pointer journeys additionally need `GUST_UI_VPTR`; missing
pointer support leaves those journeys SKIP. Every HOME/XDG base and fixture
belongs inside the runner's output; the
Omarchy token source is read-only. The binary must match the current source build
receipt before input starts. Native runner exits 75 (busy) and 77 (unavailable)
are SKIP. Its `results.tsv` must account for journeys; mixed PASS/SKIP is still
SKIP even if the script exits zero. The QML warning ledger must be a regular,
empty `qml-warnings.txt`; a missing ledger or collected runtime error fails
acceptance. Raw paths, logs and images never reach public
CI summaries.

The `themes` gate additionally needs `--themes-dir`, ImageMagick and the same
installed root/UI runner. It enumerates the supplied theme set, copies each to
private state, invokes the input-free `launch` journey, checks the exact journey
receipt and requires that theme's background in the window-region capture.
Missing color files count as skips. A successful subset is not the complete
installed matrix. It never switches the global theme. The matrix wrapper does
not hold a lease while the UI runner acquires it.
Labwc acceptance does not qualify Hyprland blur, transparency or window rules;
those require separate coordinated acceptance on the intended compositor.

Legacy `tests/qa.sh`, `tests/qa-one.sh`, `tests/theme-matrix.sh`, accessibility and
benchmark drivers have wider desktop/process/fixture side effects, including
some global process termination. Do not use them on a shared/human desktop or
as the native release gate. Their old evidence does not qualify a new artifact.
No native/theme or benchmark acceptance is run automatically on public hosted CI.

The two legacy desktop QA runners allocate a private workspace under `/tmp`
for each run. By default it holds the fixture home and auxiliary test trees.
Set `GUST_FIXTURE` to use a new or empty directory under `/tmp` as the fixture
home. The runner leaves that directory in place and allocates the auxiliary
trees in its own workspace. The cross-filesystem deletion test uses a fresh
directory on `/dev/shm` when available.

Cleanup after a passing run is best-effort. It requires private user and mount
namespaces, verifies the workspace identity, and checks for mounts before
removal. If cleanup cannot proceed safely, the runner logs the retained path.
Failed and interrupted runs retain their workspace. Set `GUST_KEEP_FIXTURE=1`
to retain it after success as well. Screenshots and results go to the separate
output directory.

In section 10n, a supervised Gust instance pastes 2,000 nonempty files.
An 8 MiB Linux file-size limit interrupts a write to the ninth file. The
runner records the child's fatal signal and staged byte count in
`10n-interruption.log`, checks for premature publication via inotify,
compares every published file with its source, and reopens the folder to
verify that Gust sweeps the staging file.

### Remote mounts across a desktop restart

```sh
python3 tests/qa-mount-restart.py --binary target/debug/gust
```

This private labwc test needs a running systemd user manager, unprivileged FUSE,
SSHFS, OpenSSH’s sftp-server, rclone, grim and the Wayland pointer build tools.
It connects SSHFS to a local read-only SFTP server and rclone to a separate
fixture directory. After stopping the window service, it reads both original
mounts, including a file newly created on the SFTP server. It reopens Gust and
disconnects both from the Connect panel. A subsequent rclone connection checks
the direct launch when the fixture cannot reach its user manager.
Pass `--systemd-run /path/to/client` to exercise another client version against
the same manager. Screenshots and logs are in the temporary directory printed
at startup.

### Focused remote listing state journey

```sh
python3 tests/qa-remote-state.py --binary target/debug/gust --output /tmp/gust-remote-state-fresh
```

This native Rust/CXX/QML journey requires a C compiler, FUSE 3 development
headers, unprivileged `/dev/fuse`, Pillow and the private labwc tools described
above. Its private FUSE fixture identifies as SSHFS and opens no network socket.
It injects a permission refusal, retries the identical path after recovery,
and holds tag metadata until the initial Grid delegates exist. Pixel checks
verify that the existing tagged delegate gains its dot without navigation,
scrolling or a sort change. The same fixture then lists 8,192 files to
exercise a probe larger than a pipe buffer. Finally it holds a directory
read while the user leaves, verifying that the worker is released before
the probe deadline and a different folder on the same mount can open while
the first read is still held. HOME/XDG, D-Bus, compositor, mount and screenshots are private.
Cleanup stops only owned PIDs and the owned mount. Prerequisites are exit 77 and
a busy QA lease is exit 75. This qualifies focused remote UI state, not a live
SSH server, provider account or full release.

### Focused personal-device sharing journey

```sh
python3 crates/app/tests/connection_regressions.py --source . --output /tmp/gust-connections-fresh
python3 tests/qa-device-sharing.py --binary target/debug/gust --output /tmp/gust-sharing-fresh
```

The sharing driver uses the same private headless-labwc model, a private session
bus, synthetic HOME/XDG roots, the QA lease and PID-owned cleanup. All Tailscale
calls answer from a fixture; it never publishes a real folder, retrieves the
person's actual inbox, changes network policy, or sends to a physical device.
It drives the actual Rust/CXX/QML application with Wayland keyboard events and
records screenshots, command calls, a runtime QML-error ledger, binary hash and
check receipt. It covers mobile discovery without SSH, keyboard Connect → device sheet,
focused Send-only and folder-only entry points, confirmation/cancel,
changed-share refusal, unsharing without file deletion, incoming-file retention,
partial failure, Show files, sending, cancellation and the close guard.
It also publishes and unshares a trailing-space folder beside its unspaced
neighbour, checking the JSON mapping, native token and quoted confirmation.
Missing native prerequisites are exit 77; a busy QA lease is exit 75. This is
focused debug-build integration evidence, not installed-artifact, live-provider or physical-iOS
qualification. Compile under the documented build lease before running it.

## Installed artifacts and dependencies

See [release preparation](release/README.md). `installed` requires
`--installed-root` and checks bytes, modes, ELF architecture, recorded build/source
identity and host dynamic-library resolution. `dependencies` additionally reads
the Arch package database and checks required helper executables. A non-Arch
host reports that dependency gate as SKIP. Presence checks do not prove service
state, codec functionality, user authorization, TLS/provider behavior or physical
device transfers.

`.github/workflows/checks.yml` runs required source/app/portable seam checks and
native x86_64/aarch64 release builds with staging checks. Portable seams run first
using Ubuntu's Qt 6.4.2. The app and artifact jobs then select public Qt 6.11.2
(`linux_gcc_64` / `linux_gcc_arm64`) using pinned aqtinstall 3.3.0 in private runner
storage, without an account or system Qt replacement. SDK installation uses
Python 3.14.0 on both native architectures: older Python can misclassify the
official ARM Qt tools 7z archive as ZIP, producing `BadZipFile`
([upstream report](https://github.com/miurahr/aqtinstall/issues/1042#issuecomment-5329253499)).
This selects only the hosted CI toolchain; the Arch package uses its distribution
Qt and does not run aqt. Installer failures retain
raw output/tracebacks privately and expose only an exit code, fixed exception
classes and prerequisite flags. SDK metadata dry runs do not prove archive
extraction or a usable installed SDK. The unquoted `public`
property in this source snapshot is rejected by Qt 6.4.2's QML parser; an isolated
quoted-key control compiles. The chosen qualification floor does not claim to
identify the earliest compatible Qt release. No UI source is changed by CI.
This snapshot also uses `Shape.preferredRendererType`, which the
[Qt documentation](https://doc.qt.io/qt-6/qml-qtquick-shapes-shape.html#preferredRendererType-prop)
dates to Qt 6.6; fixing the one grammar error would not establish Qt 6.4 support.
The artifact jobs fetch and
verify the recipe's declared source archive, build that extracted source, then
stage it with the reviewed recipe; a checkout alias cannot satisfy source-pin
qualification. Build receipts record Qt selection. Staging checks reject missing,
mixed or older Qt libraries and require resolution inside the selected SDK. This
proves only that SDK's staging environment; the Arch package gate separately
checks the declared versioned runtime dependencies.
Library observation reports unprovisioned fixture skips explicitly. Frozen
archive extraction tests require `libarchive-dev`/`pkg-config` to build the native
helper, `libarchive-tools` for bsdtar fixtures, and runtime libarchive,
`/usr/bin/bwrap`, `/usr/bin/prlimit` and the matching helper executable. Cargo's
integration-test build supplies the helper; CI selects that exact debug sibling.
`bubblewrap` and `util-linux` are explicit hosted prerequisites. A real
`--unshare-all` user/mount namespace probe is fatal on refusal or timeout; its raw
output stays private. Ubuntu's AppArmor denies unprivileged user namespaces
(Arch does not), so the ephemeral runner loads a profile granting `userns` to
`/usr/bin/bwrap` alone. That admits the real sandbox; CI never disables it, runs
untrusted bytes unsandboxed or treats a refusal as anything but a failure.
Artifact staging runs independently of library observation only after successful
SDK/app and sandbox admission, and never after cancellation. A failing library
or sandbox step keeps the job red even if a separate artifact check passes.
The frozen SMB availability test needs both successful `gio --help` and
`/usr/share/gvfs/mounts/smb.mount`. Hosted Ubuntu provisioning explicitly includes
`libglib2.0-bin` and `gvfs-backends` for those prerequisites; GLib development
headers alone are insufficient. This availability test does not start a fixture,
authenticate or mount a share, and its success cannot qualify a provider.
Full `--required` fixtures,
KVM-only models, desktop/theme, benchmark and hardware/provider qualification
remain separately required before release; hosted build success cannot certify
them. There are no screenshot, log or receipt uploads and no self-hosted jobs
that would expose private runner identities.

## Media navigation and zoom

Run the portable, display-free preview regression with Qt 6 installed:

```bash
python3 -B tests/preview-navigation-regressions.py --output "$TMPDIR/gust-preview-regression-new"
```

Use a new output directory; `--source` selects an independent source snapshot
and `--runner` selects the Qt SDK's `qmltestrunner`. The runner extracts exact
Quick Look methods/bindings and Main's preview key branch, `liveHold` binding
and notification handler into an offscreen QtTest fixture. It checks earlier
sibling insertion/removal, frozen browse order and release on close; loading,
failed and single-page PDFs retain arrows; multi-page turns clamp; non-PDF
browsing and another overlay's hold remain intact. HOME, XDG and TMPDIR are
private and no desktop/display/bus environment is inherited. Source, extracted
bindings, test bytes, logs, actual Qt exit and hashes are retained in the output.
DirModel, watcher and renderer are boundary doubles: this does not exercise
native relisting or PDF rendering. The already-queued `apply_live` hold guard
is separately checked **statically**, before row publication; native watcher,
queued-completion and renderer timing still need the desktop lane below.

Run the focused check in the desktop session after building:

```bash
python3 tests/media-navigation.py --binary target/debug/gust --output /tmp/gust-media-navigation-new
```

The output directory must be new. The check drives isolated Gust and mpv
windows with real keys, preserves existing windows, and saves screenshots.
It covers previous/next media, folder and program exclusion, end boundaries,
filters, audio seeking and stopping, PDF pages, Up/Down zoom in the viewer
and preview, and Quick Look in Rows, Grid and Columns. It needs mpv, wtype,
hyprctl, grim, ImageMagick, ffmpeg, Poppler and the sandbox/audio helpers
used by Quick Look.

### Local SSHFS and WebDAV peers

On Arch Linux, run `tests/namespace-peers.sh` with bubblewrap, FUSE 3,
sshfs, OpenSSH client tools, rclone and iproute2 installed. The driver builds
the three integration binaries under the build lease. Each runs in a fresh
unprivileged user, network, PID and mount namespace with its own loopback and
temporary storage. Only the guest can reach its SFTP or WebDAV server. Its
mount capability applies within that user namespace. The host needs
unprivileged user namespaces and a readable/writable `/dev/fuse`.
The independent SFTP backing directory and the WebDAV VFS cache exercise
different completion semantics. Neither fixture requires a provider account.
