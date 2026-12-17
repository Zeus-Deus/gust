# Gust against Flea and Folio, 17 December 2026

[Desktop results and protocol](../bench/field/2026-12-17.md) · [Raw trials](../bench/field/2026-12-17.csv)

## Scope

Gust was compared with the public Linux x86-64 build of [Flea 0.5.1](https://github.com/thisisgm/flea/releases/tag/v0.5.1)
and the installed [Folio 0.8.7](https://github.com/omacom/folio/releases/tag/v0.8.7).
On this Omarchy 4.6.0.r9354.gb67e36d-1 machine, both the packaged Files app
and the actual directory MIME association point to Folio.

| GitHub snapshot at 18:01 UTC | Issues (open / closed) | PRs (open / merged / closed unmerged) | Versioned releases |
|---|---:|---:|---:|
| [thisisgm/flea](https://github.com/thisisgm/flea) | 34 / 277 | 11 / 204 / 185 | 28 |
| [omacom/folio](https://github.com/omacom/folio) | 97 / 37 | 143 / 234 / 72 | 24 |

The public GitHub REST issues endpoint with `state=all` includes PRs.
We paginated to exhaustion at 100 records per page, checked unique IDs,
split on `pull_request`, and counted merges using `merged_at`. Flea returned
711 records through #713 (#270 and #420 absent), Folio 583 through #583.
The releases endpoint returned an additional Flea update feed. We screened
titles, searched descriptions and release notes by subject and followed
relevant discussions into Gust's implementation. This is a risk-based review.
It does not establish that each PR diff, comment or hardware setup was tested.
Open proposals and closed reports are useful test ideas, not proof of shipped behavior.

## Where the products differ

| Area | Evidence and implications for Gust |
|---|---|
| Browsing | All three offer list, grid and columns. Flea 0.5.0 added optional resizable previews to List and Grid. Folio defaults to columns and shows file details automatically. Gust defaults to rows, offers a separate Quick Look and can split into two independently navigable panes. |
| Desktop | Folio ships with Omarchy and provides its own translated dialogs and integrations. Its 0.8.7 release changed D-Bus service packaging for coexistence with Nautilus. Gust's default association, shortcuts and portal are opt-in. The comparison left them unchanged. |
| Extensions | Flea 0.5.1 added Nix packaging and plugin-provided MIME icons. Folio 0.8.5 added a Transcode plugin. Gust has custom actions and system icon lookup. These do not cover the same extension APIs. |
| Media | [Flea #690](https://github.com/thisisgm/flea/issues/690) and [#697](https://github.com/thisisgm/flea/pull/697) concern invoking a photo decoder for videos and RAWs. Gust routes MP4 and MKV to video helpers by MIME. Real MP4 and MKV previews exposed a related defect. Missing initial fields caused three QML warnings per file, and diagnostics reported no preview even when a frame was visible. Supplying typed defaults and checking for a visual fixed both cases. Both were verified on the private desktop. Dedicated RAW and 3D coverage remains limited. |
| Remote files | Gust has SSH, GIO, rclone, device discovery and an agent transfer interface. [Flea #98](https://github.com/thisisgm/flea/issues/98) and #36 led us to check GIO's domain prompt and locale. Gust supplies the ordered fields and forces a fixed locale. Real MTP, unreliable networks and unmounts still need hardware tests. |
| Progress and recovery | [Folio #575](https://github.com/omacom/folio/issues/575) describes an error dismissal stopping a transfer and an interrupted copy leaving a partial destination. Gust separates alert dismissal from job cancellation, protects the Escape shortcut and publishes staged files. Its own late-collision problem is detailed below. |

## Fixes and checks

| Source | Gust behavior after the change |
|---|---|
| [Folio #341](https://github.com/omacom/folio/pull/341), #267 | Cross-filesystem moves preserve modification times on regular files, directories and symlinks where supported. A mount that refuses only the timestamp update can still accept the move. Copies retain their previous behavior. An I/O error prevents source removal. Tested across two distinct tmpfs mounts. |
| Cross-drive investigation, [Folio #575](https://github.com/omacom/folio/issues/575) | Reproduced a separate loss case. A destination created after Skip was checked could count as a successful copy and cause source removal. Moves now require a fresh destination and refuse a late collision. The test verifies both files' contents. |
| [Folio #293](https://github.com/omacom/folio/pull/293), [Flea #166](https://github.com/thisisgm/flea/pull/166) and [#245](https://github.com/thisisgm/flea/pull/245) | Broken and looping links occupy archive names. The no-replace rename helper now uses atomic publication. It refuses filesystems lacking this guarantee, including some network mounts. |
| [Flea #458](https://github.com/thisisgm/flea/issues/458), #368, #486, #545 and [Folio #442](https://github.com/omacom/folio/pull/442) | Size walks start at the row's parent and refuse mount crossings, including bind mounts. Skipped totals are incomplete. Metadata requests avoid final-component automounts and skip tag reads at detected boundaries. Tests use a real /proc boundary and inotify to verify that rows and children marked with a simulated automount attribute are never opened for reading. Intermediate symlinks and real sleeping shares are not fully qualified. |
| [Folio #565](https://github.com/omacom/folio/pull/565), #427 and #551 | Gust resolves the launch argument once before Qt starts. Creating a tab no longer re-probes the launch path. A stalled initial path falls back to Home with a notice. The initial bounded probe can still delay startup. |
| [Flea #89](https://github.com/thisisgm/flea/pull/89), #190 and [Folio #459](https://github.com/omacom/folio/pull/459) | Nested search results derive kind, MIME, thumbnail type and icon from the basename. Dots in a parent folder no longer count as extensions. Line and paragraph separators appear as visible escapes. OS bytes are unchanged. |
| [Folio #476](https://github.com/omacom/folio/issues/476), #479 and [Flea #573](https://github.com/thisisgm/flea/pull/573) | Fresh and replayed Find queries put an exact basename ahead of a shallower prefix. Matching folds ASCII case. The result cap still applies before ranking. |
| [Folio #555](https://github.com/omacom/folio/issues/555), #561 | Gust starts a new process for ShowItems. Reveal now looks up the raw name and visible row directly. Tests cover sorted, hidden and missing targets. File-only folders skip the folder suggestion scan. Empty size caches skip a redundant reconciliation pass. |
| [Flea #313](https://github.com/thisisgm/flea/issues/313) | Per-request `show_hidden` overrides the saved chooser default in either direction. A private D-Bus test opened real dialogs showing .draft.txt only when requested. Window-specific chooser variables are removed before launching another app. |
| [Folio #474](https://github.com/omacom/folio/issues/474), #477 | The path palette already blocked acceptance. A related case could return an earlier file while a name search was debouncing or a content query was unsubmitted. Chooser activation and acceptance wait for the current results. |
| [Flea #503](https://github.com/thisisgm/flea/issues/503), #527, #327 and [Folio #271](https://github.com/omacom/folio/pull/271), #547, #548 | Ctrl+L works from Save's filename field. Repeating it selects the location text. Empty space on the path bar opens the jump field. |
| [Flea #473](https://github.com/thisisgm/flea/issues/473), #528 | Ctrl+Shift+C copies the current result path during Search or Filter. Empty, stale and pending results are ignored. Ordinary text shortcuts stay in the editor. |
| [Folio #559](https://github.com/omacom/folio/issues/559), #564, #573 and [Flea #292](https://github.com/thisisgm/flea/issues/292) | A gutter starts drag selection even in full views. Holding near the edge scrolls while preserving the original anchor. Grid-internal gaps remain a separate request. |

## Follow-up verification

- Following [Folio #216](https://github.com/omacom/folio/pull/216), the permissions,
  device sharing, bulk rename, recents and keyboard help panels now load
  synchronously on first use and stay available for subsequent events. We
  opened, dismissed and reopened four of these on private Hyprland. The
  [sharing panel](screens/device-sharing-first-open.png) passed a separate
  Wayland journey with simulated devices, including pending work and recovery.
- Automatic rendering now uses Qt software on Wayland when the two render
  nodes are Intel i915 (boot display) and NVIDIA (secondary). Explicit choices
  still win. The [measured trade-off](../bench/field/2026-12-17.md) is lower
  startup time and memory at the cost of more CPU during sustained paging.
- A batch send used to drop its open device folder before starting file one.
  A test replacing the folder after file one saw file two land in the
  replacement. Each device send now checks the original directory before and
  after publishing. The engine verifies staged length and verifies identity
  again after publishing an agent transfer. When a GVfs backend replaces the
  staged inode, Gust checks the published content against a hash of the outgoing
  stream. A same-size replacement alone cannot prove delivery. Tests simulate
  a recreated object and length finalization on close. Unconfirmed delivery stops the
  batch and asks the caller to check the destination before retrying.
- Cross-filesystem moves verify the identities created at the destination
  and compare the complete source inventory before cleanup. Only those
  inventoried objects are eligible for removal. A late collision cannot be
  recorded as a successful job and subsequently adopted by Undo.

## Remaining high-value work

1. **File transfer reliability.** [Flea #537](https://github.com/thisisgm/flea/issues/537) and [Folio #403](https://github.com/omacom/folio/issues/403) describe MTP targets requiring whole-file GIO uploads. Test on a real write-once target before claiming support. Persistent cross-volume undo remains deliberately unavailable under the current identity contract.
2. **Startup and memory.** Flea remains ahead in first visible rows and PSS on this hardware. Measure a matching thumbnail workload before drawing any media comparison. File counts and window events alone cannot prove this.
3. **Everyday requests.** Per-folder `.hidden` rules ([Flea #491](https://github.com/thisisgm/flea/issues/491), Folio #426), optional preview panes, configurable columns, and translated accessibility and input workflows still merit work. These require explicit behavior and design decisions.
