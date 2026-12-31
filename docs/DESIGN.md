# GUST — shared design contract

This file is the agreement between crates. Change it before changing a shared type.

Status legend used throughout the repo: `proven` (test + artifact), `partial`,
`untested`. Nothing is marked proven without a test that runs in `just test` or
an artifact under `artifacts/`.

## 1. Identity

```
LocationKey  = provider_id + ":" + opaque_location_bytes
```

- `provider_id` — `local`, `sftp`, `gio`, `rclone`. Stable across restarts.
- Location bytes are **OS bytes**, not `String`. Non-UTF-8 names survive a
  round trip unchanged. Display escapes control/bidi chars; the filesystem
  bytes are never rewritten for display.
- A row index, a translated label and a temporary mount path are never identity.

The current `EntryId(pub u64)` is a hash of the entry's raw name bytes within
a listing. It is neither `(dev, ino)` nor proof of identity across replacements.
Generation-tagged metadata/thumbnail results must also match the expected row;
the background projection contract below adds listing/request revisions and
exact byte-name checks. Operations validate filesystem identity separately.

### 1.1 Byte tokens at the UI boundary

`location::PathToken` validates the existing `local:<hex OS bytes>` encoding
as an absolute, NUL-free local path. `ChildNameToken` encodes one nonempty
child component as `name:<hex OS bytes>` and rejects `/`, NUL, `.` and `..`.
Both expose fallible parsing, byte-preserving resolution and an ASCII token.
They perform no filesystem I/O. They identify a path, not authority to operate
on an unchanged inode; operation admission still checks identity separately.
The bridge publishes tokens alongside escaped labels and activates by token.
Labels can collide (newline versus literal `<U+000A>`, or invalid UTF-8 versus
replacement characters), so reverse lookup by display text is forbidden.
Existing `LocationKey` serialization remains compatible.

## 2. Capabilities

```rust
pub enum Cap { Yes, No, Unknown }

pub struct Capabilities {
    pub read: Cap, pub write: Cap,
    pub atomic_rename: Cap,      // rename(2) semantics, not "a rename button exists"
    pub trash: Cap,              // recoverable trash, not delete
    pub unix_permissions: Cap,
    pub server_side_copy: Cap,
    pub hardlinks: Cap, pub symlinks: Cap,
    pub case_sensitive: Cap,
    pub max_name_len: Option<usize>,
}
```

`Unknown` is distinct from `No`. The UI disables an action for `No`, and for
`Unknown` it attempts and reports honestly. Capabilities come from probing the
connected account, never from the provider's marketing name.

## Review correction boundaries

Folder-size admission is invalidated whenever displayed row membership/order
changes, even if the backing and numeric viewport bounds are unchanged. Existing
cancellation, generation and listing fences still apply.

Focus intents have a GUI-owned revision carried by projection requests and row
frames. Publication consumes only the matching revision; newer focus remains
pending for the dirty follow-up relist. Selection/mark frames cannot consume it.

Preferences refresh returns a decimal request token. Only a worker integration
probe started after that request can acknowledge its token in the cached
snapshot; preference admission and older worker completions cannot release an
integration control's busy guard. Errors remain observable separately.

Split-created tabs track the intended raw destination token before publication.
Absolute text destinations from places use the model's existing `token_for()`
conversion. `token_for()` and text navigation share the same filesystem-free
preparation: existing `~` expansion and `Path::components()` normalization.
Trailing/repeated separators and interior `.` components therefore cannot
change the intended identity; `..` is preserved, without canonicalization.
Tracking never waits for a location-change signal: initial loading
may complete at the model's unchanged startup location. Deferred row menus are
cancelled when another modal overlay opens, including Settings.

## 2.1 Interactive preferences and matching

The preferences service owns one process-local state for settings, remembered
sorts, remembered views and the tab session. Loads, reconciliation, serialization, staging,
file sync and publication run on a worker. GUI handlers validate and enqueue
mutations and read coherent in-memory snapshots; they never perform a disk
read-modify-write. Pending updates have monotonically ordered revisions and
compatible pending writes may coalesce without losing an admitted mutation.
Acknowledgement distinguishes an accepted UI change from a saved revision.
Failures remain visible, and shutdown requests a bounded asynchronous flush.
A failed document read retains its last successfully loaded state and all
accepted optimistic mutations; it never resets live choices to defaults. Fresh
successful reads, including an intentional deletion, can replace that state.
Session replacement is idempotent: canonical headers cannot accumulate, and
known duplicate Gust headers are normalized before bounded session parsing.
Canonical active/tab records precede preserved unknown content, so saving a
readable session cannot move its records beyond the parser's bounded prefix.
Unknown keys retain their relative order; file-size and path checks still apply.
The same prefix rule applies to bounded sort/view documents: retained recognized
records must remain readable by their unchanged core parsers. Reconciliation
checks serialized logical state before publication; it must refuse a save
rather than acknowledge bytes that cannot represent the admitted choices.
Operation journals are not preference writes and do not use this coalescing.

External file changes must be reconciled on the worker before publication:
preserve unrelated fields where the pending mutations can be replayed safely,
otherwise report a conflict. Atomic staged-file sync and rename retain their
existing guarantees; a renamed preference is not evidence that a parent
directory was synced. No helper may weaken path/symlink checks while moving
these operations off the GUI thread. Admin/chooser restrictions still apply.

The QML boundary exposes readiness, pending/error state and a revision change
notification. Accepted changes can update the visible controls immediately;
the UI must not call them saved until the matching worker acknowledgement.
An external/reconciled update refreshes cached preference controls across
participating models; it never re-sorts listings on a notification. An explicit
transient sort remains effective for its location even when persistence is
suppressed or admission is rejected. Navigation/reload policy must distinguish
that local choice from the remembered sort without silently replacing it.

Settings stores a default-on `folders_first` boolean. It controls grouping
for every sort field. An explicit toggle reprojects open listings through
the usual publication holds, and navigation and reload read the saved
grouping. Per-folder sort records still contain only field and direction.

Session changes remain dirty across initial preference loading and an expired
debounce. Once ready, current user tabs are admitted rather than restoring an
old session over them. The first user close captures the final session even if
its timer has already fired; a preferences-triggered close does not endlessly
re-admit an identical session. A later session change during flush extends the
wait or requires an explicit unsaved-close decision. Window closure keeps the
event loop responsive and exposes timeout/failure rather than silently dropping
unadmitted session changes.

Ordinary directory filtering preserves the existing listing order. It prepares
the query once and returns matching entry indices, without relevance-sorting
and then sorting back by index. Ranked Find retains its separate scoring
semantics. Selection reconciliation uses byte names and preserves selected,
pinned and anchor semantics; it can skip work only when all are untouched.
Neither a row index nor the current name-hash EntryId grants file-operation
authority. Asynchronous ordering/publication requires the revision and
displayed-target contract before it is enabled.

## 2.2 Background listing projection contract

This contract is the prerequisite for enabling asynchronous sort, ordinary
filter and live-diff preparation. A displayed projection binds its location
key, location generation, immutable backing-list revision and visible ordering.
Requested navigation/sort/query state is separate from that projection. Until a
replacement publishes, activation, clipboard/drag targets, selection gestures
and operation preparation resolve exact raw names against the displayed key
and rows. Operation admission still verifies filesystem identity independently.
The existing name-hash `EntryId` is not a replacement/version identity.

Every worker result carries location generation, listing revision, query/sort
request revision and selection revision. Publication validates every component,
not just generation. Metadata patches also carry a request identity, backing
index and exact byte name; reordering never reinterprets an old index. A stale
live plan must be prepared again against the actual displayed projection.

Each pane has one running CPU projection, one replaceable latest intent and
one completion slot. Supersession requests cooperative cancellation throughout
matching, key preparation, bounded sort runs/merges, diff preparation and large
selection clone/prune. Record cancellation observation and newest-request start
latency; bounded queues alone do not prove responsive supersession. Independent
panes receive fair admission, and CPU projection capacity is separate from
potentially blocked filesystem work.
Every admitted load has its own supersession identity, including repeated loads
of the same location generation. A candidate or completion from an earlier load
must retire through the existing bounded envelope before replacement I/O can
wait for its slot. Generation equality alone cannot keep that older load alive.
Find/grep use a separate search identity. Presentation-only sort, filter
or clipboard-mark requests do not discard current search output. A still-current
search result is projected with the latest presentation request; a replaced
search or navigation rejects its output explicitly.
Automatic same-origin live/job relists wait while an active search owns that
origin. They record deferred freshness work rather than silently canceling the
search while leaving Find active. The same deferral applies to origin refreshes
after operations on Find/grep hits, including trash, rename and Undo. Hit rows
can therefore show their pre-operation names until the search is cleared;
operation success is not a claim that those rows are fresh. Further actions
still resolve the displayed raw target and use the existing operation admission
and version checks; a missing target is refused. A displayed search row is not
proof of an unchanged inode. Clearing Find/grep reloads the origin and applies
the latest deferred focus name. Explicit Refresh and navigation still supersede
the search. Incrementally refreshing operated search hits remains later work.

Published row storage is immutable while shared. No GUI `Arc::make_mut`,
directory-sized clone, name-map rebuild or final large deallocation may hide
inside publication. Metadata may use a bounded deferred-patch barrier or an
explicit sidecar; a worker releases shared inputs before completion so deferred
patches and queued selection intents can proceed under sustained input.
Selection changes retain exact displayed targets and event order. Results based
on an older selection revision cannot replace newer user intent. A summary
prepared on a worker must not trigger an immediate equivalent GUI rescan.

Qt structural signals bracket their corresponding GUI-thread mutations. Sort
permutations require correct persistent-index remapping if layout notifications
are used. Membership changes use measured bounded row ranges or a coherent
reset, preserving byte-name cursor/viewport anchors. `dataChanged` does not
substitute for structural changes. Every row-moving publication respects the
existing live-update hold. A reset is preferable to unbounded GUI diff work.

Keep backing-store revisions bounded: the displayed revision, one admitted
candidate and one retiring predecessor. Rejected results and displaced rows,
indices and selection storage retire off the GUI thread. Pending navigation
retains only the latest lightweight intent when a revision slot is unavailable.
Tests must cover stale/out-of-order completions, selection edits during work,
metadata across reorder/relist, held publications, navigation with old rows,
notification consistency and retirement/admission bounds before enabling this
path. This section defines required behavior, not an implementation claim.

### 2.2.1 Stage 2 implementation boundary

This is the contract for the next implementation; its presence is not evidence
that workers or the following UI protocol are enabled or qualified.

- Core supplies one comparator shared by entry and index sorting, cancellable
  index sorting/filtering, and cancellable selection clone/reconciliation.
  Ordinary filtering walks the requested full permutation; ranked Find keeps
  its existing semantics. Cancellation checkpoints cover bounded sort runs and
  merges, matching, map preparation and selection work, not just entry/exit.

  The core boundary is `projection::Cancellation::checkpoint() -> bool`
  (`true` means cancelled), implemented by `CancelToken` and checkpoint
  closures. `sort_indices`, `filter_indices` and `map_visible_rows` return
  checked index vectors or `ProjectionError` (cancelled, invalid index or too
  many Qt-addressable rows). `Selection::clone_retain_visible` prepares a
  pruned copy without a full noncancellable clone; `visible_summary` returns
  selected count, known byte total and missing-metadata count. App owns the
  presentation text and revision validation. `entry::compare_entries` is the
  comparator shared with existing entry sorting.
  Name ordering may prepare fixed-size normalized comparison prefixes once per
  backing row, with the shared full comparator resolving every equal, truncated
  or deliberately saturated prefix. This never clones Entry/name ownership.
  Stable backing-index ties, bounded runs and checkpointed merges remain intact.
  The proposed 16-byte-prefix record uses 24 B including its index; two buffers
  permit 48 B/row transient scratch (48 MB at 1M), released before output conversion
  exceeds that peak. Retention requires exact differential/spec/cancellation and
  measured allocator-peak checks; ordered input retains the no-prefix fast path.
  Prefix admission may inspect at most 64 evenly spaced keys on the stack and
  retain the existing comparator path when at most two distinct prefixes appear.
  This bounded, cancellable check changes only algorithm choice, never ordering;
  collision-heavy names still require exact differential and paired timing checks.

  `list_names_unordered` and `fill_metadata_unordered` are worker-input
  companions to the existing lister APIs, with the same arguments. They perform
  listing/metadata collection without the legacy final sort, so cancellation
  and CPU admission are not bypassed inside an I/O helper. Their output is raw
  input, never a sorted publication; the app prepares and validates its order
  before setting the displayed settled state. Existing `list_names` and
  `fill_metadata` remain sorted compatibility wrappers with unchanged behavior.

  Selection companion APIs accept a vacant `SelectionScratch` immediately
  before the cancellation argument. This opaque movable scratch owns at most
  two name sets and one anchor, exposes vacancy including retained capacity,
  and refuses occupied reuse with `ProjectionError::ScratchOccupied`. Failed
  preparation leaves `self` unchanged and partial storage in caller-owned
  scratch. A successful gesture moves replaced old storage into scratch;
  successful clone/prune returns the selection and leaves scratch vacant.
  App must pre-admit and move scratch into its bounded retirement envelope.
  Compatibility wrappers may drop local scratch and are not the app worker's
  responsive path. No core cleanup thread or queue is implied.
- App owns immutable shared backing entries and index permutations. A backing
  index plus its listing revision is a listing-local row key, not filesystem
  identity. Metadata must not obtain uniqueness by cloning a shared listing.
  Use a bounded patch barrier or an explicit sidecar, with exact byte-name,
  request and revision validation. Release/apply barriers must prevent metadata
  or selection starvation during sustained replacement requests.
  Metadata and cache sidecars may use fixed-size lazily initialized pages with
  stable references, bounded page construction and off-thread final retirement.
  Dense, sparse and cache-heavy cases must be measured before retaining a storage
  change. A name index may store backing indices with randomized hashes and exact
  borrowed raw-name equality; a hash value alone is never identity.
  A cache key may retain at most two stable write-once values in separate lazy
  pages, permitting one renewal after invalidation without invalidating borrowed
  references or destroying old storage on the GUI thread. Duplicate values and
  cold misses do not consume renewal capacity. Exhaustion invalidates stale
  display data and requests a fresh backing through existing bounded admission;
  an active search defers that refresh. Callback cancellation/request identity
  must reject stale same-backing publications before either cache cell is used.
  Page construction remains bounded to 64 cells, including any GUI first touch;
  final page/value destruction belongs to the backing's retirement owner.
  Selection-only and clipboard-mark publications reuse immutable row maps.
  Auxiliary marks have their own coherent publication validation and cannot
  masquerade as an applied selection event or force a structural model reset.
  Visible thumbnail reuse across relists requires fresh worker validation against
  the existing full source-version stamp, never just listing Metadata equality.
  A bounded cache-only viewport preflight may prepare valid URLs before publication;
  filesystem checks stay on I/O workers and never on CPU projection or GUI paths.
- Displayed location and rows are kept together, independently of requested
  navigation. Every row-derived path, activation, operation, clipboard/drag and
  thumbnail request uses that displayed pair. A selection gesture resolves its
  shown targets immediately. If applying it must wait for shared inputs to be
  released, bounded pending intent is visible and preserves event order;
  target-changing actions refuse explicitly until that intent is applied.
  Capacity refusal is visible; toggles cannot silently coalesce away.
  Drag preview, MIME export and custom-action enumeration also refuse stale
  targets while selection is pending. QML must not start a drag ghost or an
  outward platform drag after Rust refuses admission.
  A context-menu gesture that admits selection may retain one menu intent bound
  to that model and exact displayed target until the selection barrier completes.
  It must not refuse its own selection update or open for another row/model.
  Only equivalent pending rectangle replacements from the same band gesture may
  coalesce; toggles and other ordered gestures remain distinct. An unchanged
  rectangle admits nothing. Rectangle geometry holds row-moving publication
  until release. Closing a right-drag menu releases the drag owner after a chosen
  action has consumed its payload, including cancel and dismissal paths.
- CPU admission is process-wide and fair across panes, independently of I/O
  workers. Per-pane running, latest-pending and completion slots are bounded.
  Mount/risk classification also runs off the GUI thread or uses an in-memory
  worker-owned topology snapshot; reading `/proc` in a GUI scheduler is still
  filesystem work. Known risky calls retain their permits if blocked, and do
  not consume the reserved fresh-local navigation capacity.
  Replacement/rejected rows, maps and large selection sets retire off the GUI
  thread; a final `Arc` drop on that thread is not acceptable retirement.
  Cancelled algorithm scratch and replaced transactional selection sets also
  have an explicit caller-owned retirement handoff: observing cancellation
  quickly is insufficient if returning the error destroys a large name set on
  the CPU worker. The same bounded retirement admission covers this scratch;
  core algorithms do not spawn cleanup threads or hide an unbounded queue.
- The live hold covers all row-dependent overlays, including bulk rename, and
  active drags. All row-moving publication checks the hold, including sort and
  filter completion. The hold stays continuous through action target capture,
  even when an overlay closes before dispatch or hands off to another overlay.
  A bulk rename's checked line-to-name association cannot change before apply.
  Stage 2 deliberately uses coherent resets for every membership replacement,
  including small live edits, with prepared anchors and validated viewport caches.
  Rust installation swaps prepared ownership without GUI row-diff loops; Qt's
  reset observers/delegates still have measured callback costs above 8 ms. A
  measured incremental small-edit policy and the callback budget remain deferred
  to a later stage; this reset policy does not claim bounded Qt wall-clock work.

The bridge and QML use this publication protocol:

| Surface | Contract |
| --- | --- |
| Existing `sort_field`, `sort_ascending`, `filter` | Requested values; stale completion never writes them back. |
| `sort_pending`, `filter_pending` | True until that requested projection is displayed, including a held result. |
| `shown_filter` | Query matching the displayed rows; empty-list text uses this value. |
| `selection_pending` | Accepted selection intent still awaiting application; target-changing operations refuse explicitly. |
| `rows_replaced(keep: i32)` | After reset or layout sort and cursor publication: 0 start, 1 follow cursor, 2 preserve the previous viewport anchor. |
| `published_row(old: i32) -> i32` | Read-only constant-time old-to-new row mapping, or -1; valid during `rows_replaced`. Mapping preparation belongs on the worker. |

QML captures only viewport geometry around `modelAboutToBeReset` or
`layoutAboutToBeChanged`, without calling model invokables from those handlers.
For keep=2 it uses the prepared
mapping to restore the cursor's pixel offset when visible, else the top visible
row's offset, else the normal cursor fallback. It clamps without animation and
does not change focus or IME state. Hidden views remain inert. A relist of the
folder already shown, after an operation or Ctrl+R, uses keep=2 (D96). When the
cursor's file is gone, the worker picks the next surviving row, else the last one
before it. Undoing a Trash focuses the first restored item. Rust announces
the cursor after reset even if its numerical value did not change.
The old cursor offset applies only when that row maps to the newly published
cursor. A deliberate new focus target uses keep=1; keep=2 prioritizes the
previous viewport and may leave a different chosen cursor off screen.

Sort permutations use Qt layout notifications with persistent-index remapping.
Qualify `VerticalSortHint` behavior on the selected Qt version; do not assume
its delegate/scroll behavior from memory. Structural signals bracket mutations
on the GUI thread. Reset fallback cannot substitute `dataChanged` for structure.
Browse previews navigate with byte tokens, never appended escaped labels, and
stale preview responses cannot act as targets for a different displayed row.
Internal new-tab/split navigation and cross-pane transfer/drop destinations use
the same rule. `entry_token(row)` and existing `location_token()` expose the
displayed raw target; `entry_path`/`location` remain presentation or explicit
user-text interfaces. Tab start paths may use the existing `token:` envelope.
Cross-pane destinations use explicit `copy_selection_to_token`,
`move_selection_to_token`, `drag_preview_into_token` and `drag_drop_into_token`
companions, which validate tokens then reuse the original operation admission,
confirmation and undo paths. Display strings are never decoded as authority.
A raw location change still announces location change when its display label
collides, so session/history/view observers cannot miss it.

Pending marks acknowledge accepted requests independently of status-strip
messages. They use theme tokens, expose Sorting/Filtering/selection progress to
accessibility, and do not rebind the active filter editor's IME text. Do not add
an inline-size threshold until measurement justifies one.

Record GUI callback durations (including installation/merge and `data()` work),
supersession/cancellation observation and newest-request start latency. Measurements
use the admitted intent's timestamp: marks have an independent admission time,
and each ordered selection event retains its own. Neither may substitute the
age of an unrelated row request or the time of a later queued event.
Reports must distinguish a callback, a Qt frame-swapped signal, a QA state receipt and
actual compositor presentation. The 8 ms callback flag at 100k remains an
investigation trigger, not an OS deadline or an achieved claim. Tests and native
measurement must precede enabling/claiming this contract complete.
Publication timing also separates structural installation, property/signal and
viewport notification, and follow-up admission phases, preserving the overall
callback measurement. Phase timings attribute work; they are not frame events.
Additive QA fields expose `publications` reset/layout/selection/marks counters,
`validated_thumbnail_count` captured before publication, cached `thumbs` count
and `visible_thumbnails` for at most the first 40 displayed rows. Phase histograms
are `publish_structural`, `publish_notify` and `publish_followup`; existing fields
remain compatible. These bounded diagnostics establish no presentation timestamp.
QA state publication uses one process worker and one latest pending document,
bounded to 2 MiB; its boolean return acknowledges admission, not disk publication.
Atomic receipt writes run off the GUI thread. One GUI timer coalesces snapshot
construction after the signals that request it, retaining only the latest state
and a bounded tag list. JSON construction and receipt observation still add
diagnostic overhead and do not measure production frames.

### 2.2.2 Stage 3 scalar-sort preparation

This stage targets only Size and Modified throughput in `sort_indices`; its
presence is a proposed implementation contract, not evidence of a measured gain.
The public API, immutable backing ownership, permutation output, scheduler,
publication/selection/operation protocol and Qt signals remain unchanged.
Name and Kind behavior remain separate, including Kind's natural extension
ordering before its full-name tie-break.

Size/Modified may prepare fixed-size scalar, bounded normalized-name-prefix and
backing-index records. Directory grouping remains independent of direction;
missing metadata compares as zero; Modified uses signed timestamp ordering.
Descending reverses the primary/name order without reversing directory grouping.
Prefix collisions, truncation and saturation defer to the shared exact comparator;
exact equality retains stable backing order. No Entry or name ownership is cloned,
and no sort key survives the request. Ordered input keeps its no-key fast path.
Admission may inspect at most 64 evenly spaced rows on the stack and use the
original index path when scalar cardinality is high, names differ near their
start, or longer prefixes mostly collide. This conservative heuristic selects
only the algorithm; it is never ordering authority and can miss profitable cases.
The selected compact backing index requires checked `u32` admission; larger
listings retain the original `usize` path without truncation.

Preparation, bounded runs, merges and output conversion retain cancellation
checkpoints. Cancellation returns no partial permutation and leaves the backing
unchanged. Flat scratch destruction, cancellation return and newest-request start
must be measured separately; checkpoint bounds are not wall-clock deadlines.
Retain a representation only with differential/spec/cancellation tests and a
measured transient sort-storage peak of at most 48 bytes per input row, including
conversion overlap. This permits up to 32 MB extra scratch at 1M versus the
previous non-Name index buffers, or 64 MB extra with both CPU workers active;
the parent selects that bounded tradeoff only for substantial measured gain.
It is not a whole-application memory-budget achievement.

Source-bound paired release comparisons must include retained Stage 2 and legacy,
low/high-cardinality and equal primaries, ordered/reversed input, long/colliding
names and raw-byte edge cases. Timings cover the whole API, including preparation
and conversion, with full-vector equality outside timing. The initial retention
gate is at least a twofold improvement over Stage 2 on its recorded low-cardinality
Size/Modified fixtures at 100k and 1M, without material regressions beyond paired
variation on the wider matrix. Record any remaining legacy gap. Native exact-
artifact sorting/supersession, target and resource checks follow core qualification;
core gains alone do not prove a useful-response or presented-frame goal.

### 2.2.3 Publication attribution diagnostics

Stage 4 retained this as an explicitly opt-in diagnostic after a negative
overhead experiment; causal Qt/QML selection is stopped and overhead is not
cleared. Before causal reuse, remove repeated QA-dump coupling and qualify
overhead again. The accepted scope and adverse receipts are in OPTIMIZATION.

This contract precedes the attribution experiment; it is not a measured gain or
a change to publication policy. Existing model, selection, hold, operation,
scheduler and retirement behavior remains unchanged. No new QML role, renderer
default, filesystem call or data-dependent queue is introduced.

An optional per-model recorder is enabled only with `GUST_QA_STATE` and
`GUST_QA_PUBLICATION_PROBE=1` at process/model construction. Tests may inject an
explicit local recorder. Disabled recording adds no per-row allocation, clock
read or atomic update beyond the existing metrics; an inexpensive disabled
branch and fixed pointer-sized model state are acceptable. Recorder storage is
allocated only when enabled, and never retains entries, raw names or paths.

Additive `callbacks.publication_events` exposes `enabled`, all-event reset/layout
counts and duration histograms, plus `worst_end` and `worst_total`, each holding
at most eight correlated records. Records carry a model-local sequence, reset
or layout kind, shown request/listing revisions, old/new row counts, cached view
bounds and keep policy, full callback and synchronous end duration, and completed
Rust `data()` time/call/name-role deltas within that end window. Per-record
durations and data sums use nanoseconds; existing histogram fields remain in
microseconds. Both DisplayRole and the name role must be defined consistently.
Name-role reads are a binding-work proxy, not a delegate-creation count.
An enabled recorder also exposes a process-local opaque recorder id, allocated
only at its construction, so snapshots from different tab models cannot merge
equal local sequence numbers. This diagnostic id grants no target authority.

Each record binds all its measurements to the same actual row-moving callback.
The full interval starts at callback entry and ends before final recorder
insertion, whose bounded overhead remains included in the existing publish
histogram. Data sums preserve sub-microsecond contributions before conversion;
they cover Rust bodies, excluding CXX conversion, Qt and other observer costs.
These are elapsed wall-clock intervals and may include descheduling; a large
fraction is a profiling clue, not proof of exclusive CPU cost or a cause.
Qt calls may reenter `data()` and diagnostics: no mutable borrow or lock guard
may span structural signals or other Qt calls. There is no per-call event log,
new worker, unbounded timeline or alteration to existing coalesced QA publication
and its 2 MiB document bound.

Deterministic storage/accounting and real-Qt reentrancy/signal tests precede
native use. Compare enabled/disabled recording on the same binary and declared
workloads, with repeated baseline controls and recorded host context. Revise or
stop if instrumentation materially changes callback tails/resources. Preserve
the unfavorable samples; independent histogram maxima are never added or assumed
to describe one event. Correlation and a Rust-data fraction select the next
experiment, not an automatic claim about delegates or frame cost.

This first experiment adds no frame probe. Callback, QA receipt, Qt client swap
and compositor presentation remain distinct. Any later swap correlation must
bind the publication sequence during Qt synchronization and account for skipped
or coalesced updates; the first swap after a callback may be an older in-flight
frame. Neither a swap nor these callback diagnostics prove correct pixels were
presented or meet the original response/frame targets.

Status: publication-recorder overhead was not cleared. Causal Qt/QML use is
stopped; ordinary checks keep the probe off. Reuse requires addressing QA-dump
coupling first. See `docs/OPTIMIZATION.md` for the retained adverse observations.

### 2.2.4 Directory-size cache experiment

Stage 5 may specialize only the directory-size cache. This contract precedes
implementation and measurement; it is not a memory or latency achievement.
Thumbnail caches keep §2.2.1's two stable borrowed values and exhaustion policy.
Metadata pages, exact raw-name indexing, immutable backing entries, projection
validation and retirement admission remain unchanged.

Directory-size reads return a copied `dirsize::Sized`, never a reference or a
lock guard. The API is first exercised over the existing storage, then a private
size-specific implementation may hold one synchronized current scalar per key.
Keep lazy 64-cell first touch and cancellation-owned partial construction. Cold
and unknown-name reads allocate nothing. Locks protect only scalar reads,
comparison and replacement; release them before formatting, Qt calls, callbacks,
cancellation checks or any other cache access. Shared old-cache worker reads and
GUI writes must remain safe. No caller-supplied closure runs under a lock.

For this scalar cache, duplicate values are unchanged; invalidation hides the
current value, and any later current value, including a third distinct value,
may replace it directly. There is no retained scalar history or renewal limit:
`Sized` is copied and owns no allocation or destructor. This exception does not
change thumbnail renewal semantics. Existing cancellation, generation, listing
and exact-name checks still precede publication. Search deferral, operation
admission, confirmation and Undo remain intact.

`clear()` remains constant-time logical disablement without walking populated
pages. Final pages/index destruction and cancelled construction stay with the
existing off-GUI retirement owner; no new queue, thread or ownership overlap is
introduced. Single-writer publication and concurrent copied reads are the cache
boundary. Metadata borrowing is unaffected by this size-cache exception.

Retention requires independent scalar-sequence/concurrency/stale-callback tests,
allocator and complete-copy controls, followed by exact-artifact native folder
invalidation/Copy/Undo and unchanged thumbnail recovery checks. Compare frozen
accepted Stage 4 and candidate sources with predeclared samples and budgets.
Requested component bytes, process PSS/USS, cleanup, callback and response timings
are separate measurements. Sparse, dense, renewal-heavy and cancellation cases
must retain all unfavorable results; finite soaks do not prove a plateau.

## 3. DirectorySnapshot

```rust
pub struct DirectorySnapshot {
    pub key: LocationKey,
    pub generation: u64,        // monotonic per pane; stale results discarded
    pub entries: Vec<Entry>,
    pub sort: SortSpec,
    pub complete: Completeness, // Partial{seen} | Complete | Failed{error}
}
```

Names and types arrive first. Size/mtime/mode and thumbnails are deferred and
arrive as generation-tagged patches. Provisional order is visibly distinct from
settled order (the header shows a sorting indicator until settled).

## 4. Pane / Tab

Cursor decoration in Rows, Grid and the active Columns list uses Qt's attached
`isCurrentItem` state. The view's `currentIndex` follows the model cursor once;
individual delegates must not bind to that shared cursor. This keeps a cursor
step from reevaluating every live row's fill, border and accessibility state.
Grid, whose tiles are not a GridView's (§6.29), compares its one `currentIndex`
in a single bool per live tile; only the two tiles it changes for repaint.

Each tab owns: location, view mode, sort, selection set, keyboard cursor,
scroll position and back/forward stack. **Selection set and keyboard cursor are
different states.** An explicit user view choice is stored per `LocationKey`
and always beats a default suggestion.

### 4.0 Persisted preferences

Stored at `$XDG_CONFIG_HOME/gust/views.toml` (falling back to
`~/.config/gust/views.toml`).

- The key is `LocationKey::to_token()` — hex-encoded OS bytes, so a folder
  whose name is not valid UTF-8 keeps its preference like any other. A
  preference file is never a place where a path becomes a `String`.
- **Only an explicit choice is recorded.** A suggested view (Grid for
  Pictures) is not written, or the suggestion would silently harden into a
  stored decision the user never made.
- The file is a *cache of preferences*, never a source of truth about the
  filesystem: an unreadable, truncated or hostile file must degrade to
  defaults, never refuse to start and never be a way to make Gust open
  something. Unknown keys and unknown view names are ignored.
- Bounded: at most 500 entries, oldest evicted first. A user who browses
  100k directories must not grow an unbounded config file.
- Written atomically (stage + rename) with owner-only permissions, so a
  crash cannot leave a half-written file and another user cannot read
  which directories were visited.

### 4.1 Selection

The selection is a set of entry **names**, not row indices. Rows renumber when
the sort changes, the filter narrows or a background job adds a file; names do
not. A name that leaves the listing leaves the selection.

- **Anchor** is the row a range extends from. Shift-movement extends from the
  anchor without moving it.
- Plain arrow movement moves the cursor and **keeps** the selection:
  `Space`, arrow, `Space` is the primary keyboard gesture for picking several
  files, and clearing on every arrow would make it impossible. A plain
  *click* does replace the selection — that is what a click means — and
  `Escape` clears it explicitly.
- `Space` toggles one entry and moves the anchor there. `Ctrl+click` toggles.
  `Shift+click` and shift-movement select the inclusive range anchor→cursor,
  replacing any previous range but preserving entries toggled with Ctrl.
- `Ctrl+A` selects everything currently visible — never entries hidden by the
  filter or by the hidden-files setting. What the user cannot see cannot be
  selected by a keystroke.
- Navigating to another location clears the selection. Returning does not
  restore it: a stale selection over a changed directory is dangerous.
- When the selection is empty, a command acts on the cursor row. This keeps
  every single-entry flow working unchanged.

An operation over a multi-entry selection resolves each name to a path **once**,
at the moment the command is issued, and operates on that list. It never
re-reads the selection mid-job.

## 5. Job

```
planned → running → committing → (remote-pending) → confirmed
                 ↘ cancelling → cancelled
                 ↘ conflict | failed | retrying
```

- Stable `JobId`. A failed id is never reused for a new unreviewed action.
- Per-entry results, written to the journal **before** the destructive commit.
- `remote-pending` means bytes left the machine but the backend has not
  confirmed the object. It is never displayed as "uploaded".

## 6. Operation safety (crates/ops)

- Copy into a private staging name, fsync per policy, then publish atomically
  without replacing an occupied destination. Restrictive permissions from
  creation — not chmod at the end.
- Recursive traversal is anchored to **held directory descriptors**
  (`openat`/`unlinkat` with `AT_` flags). A final-component `O_NOFOLLOW` is
  insufficient: an intermediate directory can be swapped mid-walk.
- Cross-device move = copy, verify, commit, then unlink **only** the source
  that was verified unchanged (dev+ino+mtime+size).
- A regular-file copy must receive exactly the size recorded from its held
  source descriptor, and that descriptor's identity/version must still match
  after reading. A zero-byte read alone is not proof of complete delivery:
  an interrupted SSHFS read can return early EOF while the source's size and
  identity remain unchanged. A short or changed read fails before publication,
  keeps the source, and cleans up or retains the staging claim for recovery.
  It must never confirm a copy or authorize a move's source removal.
- Special files (FIFO, socket, device, symlink) are classified and handled by
  explicit policy, never copied blindly.

### 6.1 Drag and drop

A drop is an ordinary copy or move through the same engine, journal and
undo as any other — never a shortcut around them.

- **A plain drop moves on the same drive and copies onto another** (D60),
  as in every mainstream file manager: dragging between folders is how
  people move files. "Same drive" is the mount each path sits on, read
  from `/proc/self/mounts` when the drag starts; an unknown mount copies.
  Ctrl held while dropping copies; Shift moves. A right-button drag asks
  (Copy, Move or Link here). A move by drop is journaled like any other,
  so Ctrl+Z puts it back.
- Folders outside the view take drops too: sidebar places, bookmarks,
  mounted drives and path-bar crumbs. Gust's own drag becomes a platform
  drag when it leaves the pane; targets recognise it by its source and
  plan it with the same rules. A drop from another application is still
  always a copy.
- The drop target and the operation are **named before it runs**: "Copy 3
  items to backups". A drop that does not say where things went is a data
  loss report waiting to happen.
- A drop onto the folder the items already live in is a no-op, not a
  self-copy producing "file (copy)" clutter.
- A drop onto a **file** targets its containing folder, never the file: an
  accidental drop must not be read as "replace this".
- Dropping a folder into itself or into its own descendant is refused with
  a reason, because it would recurse forever.
- **A held item is visible.** While a drag is in flight the item's icon and
  name (or "N items") and what releasing would do ("Move 1 item to inbox")
  ride under the pointer, the target is ringed, and the
  status line names the operation. Without the preview a drag looked like
  nothing was happening and read as "drag does not work".
- Text dropped from another application is not a file operation. Only URIs
  Gust can resolve to real paths are accepted.
- **Two Gust windows work together** (D62). A drag from another Gust
  window is planned by the same rule as one inside a window: Move on the
  same drive, Copy onto another, Ctrl copies, Shift moves; the target names
  the operation and rings the folder while it is held. Gust recognises its
  own drags by a private MIME type, which also names the files: Qt 6.12
  fetches a uri list through the desktop's documents portal and gets nothing
  where that is off, as on Omarchy. A drag from another application that
  arrives empty for that reason says so. Drags from other applications
  still copy. Each network share is its own drive, so a drop
  between two servers copies.
- **The clipboard is shared through the system clipboard.** Paste reads it
  first; Gust's own record of a cut is used only while the system clipboard
  still holds that same cut, so a newer copy made in another window or
  another app wins over an older cut.

## 6.2 Becoming the default file manager

`gust --default` registers Gust for `inode/directory`; `--default off`
restores what was there before. AGENTS.md promises this is reversible, so
the rollback is the part that must be right.

- **Record the previous value before changing anything.** Rollback restores
  exactly what was found, including "nothing was set", which is different
  from "set to some fallback".
- Only the keys Gust claims are touched. Every other association in
  `mimeapps.list` is preserved byte-for-byte, including comments and
  ordering — a user's file is not ours to rewrite.
- **Later edits win.** If the association was changed by something else
  after Gust claimed it, `--default off` leaves that newer choice alone
  rather than stamping an old value over it (§8: "uninstall/rollback
  preserves later edits").
- **Gust is never its own predecessor.** A key that already names Gust
  (set by `xdg-mime` or the desktop's chooser) is not claimed and not
  recorded, so `--default off` leaves it as found and says the default was
  not changed instead of announcing a restore.
- Written atomically, and never as root. A `mimeapps.list` that is a
  symbolic link (dotfile managers) is written through to its target, which
  keeps its mode; a new file is owner-only.
- `~/.config/<desktop>-mimeapps.list` for `$XDG_CURRENT_DESKTOP` is read
  before `mimeapps.list`. It is never edited; when it sends folders
  elsewhere, `--default on` names the file and says folders will still open
  with that app.
- The state file lives beside Gust's own config, not in the user's XDG
  defaults, so removing Gust cannot corrupt unrelated associations.

## 6.3 Scoped search (`:find`)

Search in a folder is an explicit, scoped, cancellable walk — never a silent
recursive crawl (plan §2, §4). Search everywhere (§6.31) is separate: it knows
names only, never the network, and starts only when its box is opened.

- **Scope is chosen, not assumed.** `:find NAME` searches the current folder
  and below (Ctrl+Shift+F). Everywhere is a separate verb, Ctrl+F.
- **Never crosses a device boundary**, so a search cannot wander into a
  network mount or another disk that was merely mounted underneath.
- Runs on a worker with a cancel token. Escape cancels it. Session callers
  can stream provisional hits. The pane publishes the final ranked rows
  together with their search status (§6.3.2).
- Bounded by depth and result count: a search that would take forever
  instead stops and says it was truncated.
- Remote locations are **opt-in per location** (§9): a search never crawls a
  remote place unless that place has been enabled for it.
- Searching does not change the folder being browsed. Leaving the results
  returns to where the user was.

### 6.3.1 Reusable filename/tag sessions

`search::SearchSession` is worker-owned. Construction and `set_query` do no
I/O. `advance(entry_budget, cancel, on_hit)` resumes a bounded walk and streams
hits; `snapshot()` returns its currently ranked hits and explicit state.
`SearchReport` carries query generation, visited/cached counts, exclusions,
bounded issue details and total issue count. Running, Complete, Partial
(I/O omissions), Cancelled, Limited (named bounds) and Failed are distinct.
Depth counts root children as level one; depth zero admits no entries. Hidden
directories are pruned unless requested. Symlinks are returned but never
descended. Device boundaries, depth and generated-tree pruning are counted
and disclosed. Generated-tree pruning is configurable. Known generated names
are pruned before attempting to open their contents; cache markers are checked
only after secure child admission and must have the standard signature.
Nonlocal providers are refused by this local walker. Network/FUSE local roots
require `SearchOptions::allow_remote` for
this explicit root after the caller's stall guard. Reaching the configured
depth is reported as Limited(Depth), with a pruned-directory count.

`SearchOptions` bounds visited entries, cached candidates/path bytes and
retained issues independently of matching results. Reaching a bound never
reports Complete. Query changes replay cached candidates and then resume the
same traversal, including after a result limit. Candidate/visit bounds need an
explicit new session with revised bounds. `refresh()` rechecks cached paths
and tags. Query-only errors reset on replay while traversal omissions remain.
`invalidate()` restarts after directory watch changes. No persistent
global index or implicit Home crawl is created. Each replay uses fresh no-follow
metadata/xattrs, so removed/replaced paths and external tag edits are not
treated as durable cached authority. (Search everywhere has its own index of
names, in memory only: §6.31.)

Enumeration, candidate metadata, tag reads and cache markers share descriptor
anchoring. A session retains its root descriptor and caches each candidate's
parent device/inode. Replay resolves parents beneath that root with kernel
no-symlink resolution, verifies the parent identity and rejects a changed root
or parent as an explicit issue. Candidate metadata and tags come from a held
object; cache markers are opened relative to the admitted child directory.
No candidate/cache-marker read follows a reconstructed user pathname. Device
restriction is enforced during resolution, before touching a crossed mount;
cross-device descent requires both scope widening and explicit remote admission.
Unsupported secure resolution fails explicitly. Stamps fence a read, not later
operation authority; filesystem changes after verification remain possible.

`SearchSession::project_hits(cancel)` returns `SearchProjection { report,
entries }` from row data captured during descriptor-anchored evaluation. It
performs no new filesystem calls. `SearchEntry` contains byte `path` and
`relative_path`, `EntryKind`, existing `entry::Metadata`, a `SearchSourceStamp`
(generation/device/inode/size/nanosecond mtime+ctime), and optional `tag_error`.
Consumers create rows from relative_path/kind/metadata; they never call
`symlink_metadata` or `fill_metadata` on search-hit paths. Symlink target state
remains unknown; retrieval does not probe a target. A zero tag mask with
`tag_error` means unavailable, and the projection report includes that issue.
Filename matching itself does not require successful tag decoration. Existing
`SearchHit { path, score }` and report APIs remain compatible. Captured stamps
are snapshots, not authorization for a later filesystem operation.

`SearchQuery::parse` accepts filename terms and conjunctive `tag:Red` or
`tag:"word tag"` terms; invalid/empty tag syntax is an error. Colour names
match ASCII case-insensitively; unknown word tags match exactly after trimming.
`tags::read_raw` remains compatible; retrieval errors are retained in reports,
not silently interpreted as untagged. Legacy `find_by_name` is a Vec-returning
adapter; new bridge code must consume the explicit report/session API.

### 6.3.2 Search in a pane

The desktop requests a single ranked result set. A worker finishes a bounded
filename session with `SearchSession::finish`, checking cancellation throughout
the walk and ranking once. It uses the captured relative names, kinds, tags
and metadata. The final pass applies the same candidate and path byte budgets
and counts, releasing each new candidate after evaluation. Callers that need
provisional hits and replay can still use `advance`.
Content search uses its own detailed report and retains its separate limits.
More → Search inside files opens the same editor in File contents mode.
Typing a partial phrase does not start a content scan. The user submits the
phrase with Search or Enter. The `:grep` command still works independently.

`finding` covers both an outstanding query and its displayed results.
`find_pending` lasts until publication of that search's rows. `find_content`
distinguishes content from name searches and `find_notice` carries a scope
limit, omission or failure with the matching rows. A failed worker publishes
an empty result for its own query so a previous query's rows never become
actionable under a new query. A superseded worker cannot publish a failure.
Only a failed search offers Try again. `find_retry` repeats that query in
the same mode, keeping any secondary filter and the original return cursor.
Content hits outside the origin are omitted and the remaining results are
marked incomplete. The status includes the reason for incomplete results
even when the user narrows them with a filter or the query bar is short.
The query stays visible when Enter moves focus to results. Clearing a search
restores the origin cursor. An explicit navigation or reload supersedes the
search, including its return target. A pending edit belongs to one tab and
folder only.
An empty result, a filtered list, an unreadable folder and a genuinely empty
folder have distinct messages in all three views.
For an otherwise unfiltered listing with no visible rows, `empty_scope`
identifies rows excluded by hidden-file visibility (`hidden`) or a chooser
file-type restriction (`file-type`). It is empty in other cases.
Filter totals count the items available with the current hidden-file setting.
A file-type chooser reports the matching count without a folder-wide total.
Both recursive searches follow the pane's hidden-file setting. Changing it
during search cancels and restarts the bounded walk with the same query,
secondary filter and return cursor. This includes hidden ancestors at any depth.
During a pending search the pane retains the previous layout for continuity.
Activation and selection actions cannot target its previous rows. Escape and
query editing remain available, and no action is replayed on the new results.
The same keyboard guard applies after leaving the local filter editor until
the requested text matches the displayed rows. Explicit pointer gestures on
visible rows still use the displayed targets and the overlay hold in §2.2.1.

## 6.4 Remote places

A remote place is a *suggestion* until the user connects it. Nothing in Gust
opens a connection on its own (plan §3).

- **Discovery never connects.** SSH aliases are read from the user's config
  as literal text; `ssh -G` is never run, because it executes
  `Match exec` blocks. A discovered host is a row in a list, not a mount.
- **Connect is always an explicit action**, and it is the first moment any
  network traffic happens.
- **Host identity is verified, never bypassed.** `StrictHostKeyChecking` is
  never disabled and `UserKnownHostsFile` is never pointed at `/dev/null`.
  A changed host key stops the connection and says so plainly.
- **No secret ever reaches argv, the environment, a log or a config file.**
  Keys are referenced by path; passwords go to the agent or the keyring.
- **A blocked mount must not block Gust.** Every remote call runs on a
  worker with a timeout, and a mount that stops responding degrades to an
  error in one place rather than freezing the window.
- **Capabilities are per-backend.** A place that cannot trash shows a
  separately labelled permanent-delete action; it never silently substitutes
  one for the other.
- Thumbnails and content search are **opt-in per remote place**, never
  automatic.

### 6.4.1 Connect: one list of every place

#### Apple devices and personal file sharing

Tailscale discovery is not evidence of an SSH file server. Peers whose OS is
`iOS`/`iPadOS` appear under **Phones and tablets**, outside computer/SSH route
grouping, with **Share…** instead of Connect. Explicit SSH-config routes remain
available. No device is contacted or folder published by discovery.

**Device sharing** is one window-owned sheet whose initiating model and selected
native paths are captured before a send. Every entry point opens the same
sheet, which names each direction from this computer's point of view:

| Row | Direction | Scope shown |
|---|---|---|
| **Send a copy** | this computer → one chosen device | the captured selection; originals stay |
| **Get files from your devices** | any device → `~/Gust Inbox` | computer-wide, explicit check only |
| **Let devices open a folder** | devices read/write a folder here | one folder, On/Off, Tailscale policy |

The Connect phone/tablet row titles the sheet with that device's real name and
puts it first among receivers, but receiving and folder access keep their
computer-wide wording: neither is restricted to that device. A file's
**Send a copy to a device…** opens only the Send row; a folder's **Let devices
open this folder…** opens only the folder row. The general sheet offers Send
only for an explicit selection and otherwise says how to select. Results and
progress appear in the row that started them; Stop and Done stay in the footer.
Copy never guesses iPhone versus iPad: it uses the device name or
"phone or tablet". Setup links and provider limitations live behind Help; the
folder-access boundary stays in the explicit confirmation. There is no sidebar
inbox or pending count, because Gust cannot know what is waiting without
claiming it. It offers Taildrop sends of regular
local files, explicit retrieval of the local Taildrop inbox, and a single
Taildrive share named `gust`. Eligible send targets come from the local CLI's
`file cp --targets`; discovery alone never grants eligibility. The existing
identity-checked `send::taildrop` owns sending and preserves partial acceptance
and delivery uncertainty. Cancellation never promises remote rollback.

Taildrop retrieval uses a fresh private batch directory under `~/Gust Inbox`,
a held directory descriptor and conflict-safe CLI handling; it never executes
or previews incoming files. Retrieval and publishing run on cancellable workers.
Sharing work participates in close/tab/disconnect guards until the worker
acknowledges completion, and a destroyed model cancels its work.

Taildrive publishes only the folder explicitly displayed and confirmed by the
person. Folder identities cross QML only as validated `PathToken`s; escaped
display labels are never converted back into operation paths. Taildrive's CLI
requires UTF-8 paths; unsupported byte/control names are refused explicitly.
The home directory itself, hidden directories, symlink ancestry and
network/FUSE sources are refused. Gust neither changes tailnet policy nor
claims that a share is restricted to the selected phone: existing Tailscale
grants control readers/writers. Confirmation states that boundary. The panel
links to official setup instructions, explains the alpha status, and guides
iOS Files → Browse → Tailscale → computer → gust. An existing `gust` share is
never overwritten with another path; stopping sharing rechecks the displayed
mapping and removes only that share, retaining all files. CLI list/mutation
is serialized across Gust processes by a private runtime-file lease, but is
not a service-atomic compare-and-swap with external administrators.
Share mappings are read losslessly from the local daemon's JSON endpoint using
`tailscale debug localapi GET /localapi/v0/drive/shares`. The alpha API is
version-sensitive: bounded schema validation fails closed, with no fallback to
the ambiguous padded `drive list` table. Trailing spaces remain part of native
folder identities, and confirmation quotes the path so its boundaries are visible.

Phone-to-desktop sending uses the existing iOS Share → Tailscale destination;
Files access uses the existing Tailscale File Provider. Neither exposes the
iPhone/iPad filesystem or Photos library to Gust. No iCloud credentials,
custom iOS app, automatic inbox draining or automatic synchronization is added.
Fixture/native desktop checks qualify the app flow, not a physical Apple device
or an individual account's Tailscale policy.

The sidebar's **Devices** heading carries a **+** (Connect…) button (also `:`
→ "Connect to a computer or cloud…"). It opens one panel listing:

- **Tailscale devices**, from `tailscale status --json`. That talks to the
  local tailscaled over its socket and contacts no device. Each row shows
  the device's short name, its MagicDNS name (or Tailscale address when
  MagicDNS is off), its OS and whether it is online. This computer is not
  listed. A stopped or logged-out Tailscale says so in words ("run
  tailscale up"), never as an empty list.
- **Computers** from `~/.ssh/config` (§6.4), **cloud storage** from rclone
  (§6.8), and "Add cloud storage" / "Add a shared folder".

Opening the panel connects nothing. A row's **Connect** is the first
traffic to that place; a connected row offers **Open** and **Disconnect**.

A Tailscale device connects over ordinary SSH (sshfs) with the user's own
keys, as a login the user names (remembered per device in
`$XDG_STATE_HOME/gust/tailnet-users`, 0600, bounded, junk ignored). It is
mounted at `$XDG_RUNTIME_DIR/gust/tailnet/<name>`, apart from SSH aliases.
Device names and targets from tailscaled are checked before use: a name
that could act as an ssh option or leave the mount directory is dropped.

**First connection to a device whose SSH key is not on record shows the
key's fingerprints and asks.** Tailscale has authenticated the device, but
the SSH key it serves is a separate thing; it is recorded in
`~/.ssh/known_hosts` (appended, never rewritten) only when the user
chooses "Trust and connect", and exactly the keys that were on screen are
recorded. Cancel records nothing and connects nothing. Checking is never
turned off; a key that later changes is refused as for any SSH host.

Connected places of every kind appear under Devices in the sidebar: click
to browse, drop files on them (§6.1, a copy across drives), right-click to
open in a new tab or disconnect. Closing the window leaves SSHFS and rclone
mounts available to other windows and to the next Gust process. When Gust runs
as a systemd user service, it checks that the session can create a separate
scope before starting the mount helper. If scopes are unavailable, Gust uses
the ordinary launch and the mount shares the service lifetime.
Grouping never hides an additional mounted-but-lost route: it remains a
separate sidebar recovery/disconnect target even after another route connects.

#### Computers and connection routes

The Connect panel lists a computer once, with its SSH-config and Tailscale
connections underneath. Both use SSH; Tailscale is a network route, not a
second file-transfer protocol. Discovery groups only matching explicit
endpoints or overlapping trusted SSH host keys, never matching display
names or DNS guesses. Unknown conditional, wildcard, proxy or host-key policy
settings keep an alias separate rather than guessing its effective endpoint.
Previously trusted host-key lookups are cached against the file's identity
and revision, outside the mount-probe budget. Shared host keys can also come
from cloned machines: a group is a presentation hint, not proof that accounts
or filesystems are interchangeable. Every address stays visible in its picker.
Grouping is presentation, not a grant of trust:
each route keeps its own account, folder, port, SSH configuration and
host-key checks. SSH aliases are still passed verbatim to OpenSSH.

A computer with several routes offers **Connections…**. Its route picker
shows the actual address and account, which route is connected or lost,
and whether Tailscale is unavailable. Selecting another route is an
explicit new connection; Gust never falls back silently outside a VPN,
works around an authentication/key failure, remounts a place underneath
open file handles, or replays an interrupted copy/move/delete. Two entries
pointing at the same Tailscale endpoint are not an independent fallback.

A lost connection with another known route offers **Choose connection**,
with Cancel as the default. The picker keeps the failed route visible and
explains that existing file operations are not retried. Discovery retains
the last local-daemon peer snapshot for the lifetime of the process when
Tailscale stops, marked unavailable, so disabling it does not erase the
connection choices. This is not a claim that a peer is reachable, nor a
persistent device inventory. No new device is contacted just by looking.

#### Connection feedback

Connection prerequisites and errors live in a prominent, wrapping notice inside
Connect, not only in the status line. Missing sshfs explains how to install it
and offers **Check again**; Gust never installs packages or runs privileged
commands automatically. Checking again refreshes discovery, never connects.
Each attempt retains its capability key so a newly discovered missing helper
can still expose Install support. A worker panic completes feedback with an
explicit unknown-outcome failure, never an app-wide permanent busy state;
it neither retries nor claims to have undone external effects.
An explicit attempt keeps the panel open with the named operation in progress,
blocks duplicate attempts, and retains failures until the next action. Only a
matching completion from the initiating model clears its progress. Successful
connections close the panel. Closing Connect cancels an active share-list
request. Other attempts keep running and their later failure cannot steal focus.
SSH, Tailscale, cloud setup and network shares use the same feedback surface
without retaining credentials.
A verified SSH connection may emit the Tailscale SSH check banner while
authentication is pending. The worker reports only the validated login URL and
allows up to 120 seconds for the user to confirm this attempt, with cancellation.
The initiating Connect panel opens the URL through the desktop portal on a click
and offers Retry after failure, using the same account and host-key checks.

**SSHFS regular-file publication:** SSHFS rejects no-replace rename flags.
For a completed staged regular file only, Gust instead uses `linkat` without
following the source symlink. SSHFS forwards this to the advertised OpenSSH
`hardlink@openssh.com` extension, whose operation is server-side `link(2)`:
creating an occupied file, directory or symlink name fails atomically. This is
publication of a completed copy, never an atomic-move substitute.

Before reading payload bytes, each upload probes the actual empty stage with
an operation-owned, claimed private alias and removes that alias. It never
probes the public final name or records a global/durable capability. A failed
probe refuses that attempt before transfer; an unavailable/ambiguous answer
remains unknown. The real link request still must succeed after the held-source
length/version checks and destination fsync. Only its confirmed success
confirms the copy; it does not prove server crash durability of the new name.
Failure to remove the staging alias after a successful link keeps the claim and does
not turn published data into a failed copy. A failed/ambiguous final link keeps
the stage and claim, reports that publication was not confirmed, and never
replays the request or removes the source. A complete destination may already
exist when the reply was lost; recovery never infers success from name/size.

SSHFS has no directory-fsync callback, and without the server fsync extension
file fsync only flushes pending writes. A client fsync result is therefore
not proof of server crash durability. Moves into SSHFS are refused before
transfer, with an explicit offer to copy instead; no source is removed based
on a link receipt alone. This includes the recursive move path.

This path supports regular files only. Source renames/moves, directory
publication and symlink publication retain no-replace rename requirements;
there is no ordinary-rename or check-then-rename fallback. Connecting
successfully does not imply upload support for every file type or backend.
Unknown mount types retain the existing copy rename path without asserted
support. Missing or empty mount evidence refuses move admission before
conflict preservation or merge effects. Safety classification matches the
held descriptor's bounded `/proc/self/fdinfo` mount ID to the bounded decoded
mountinfo inventory. A renamed/replaced lexical path cannot downgrade a held
SSHFS mount to local. Missing/detached/ambiguous mount evidence remains Unknown.
Claims take identity and network classification from the actual created/opened
object descriptor, not a re-resolved pathname. Lossless lexical paths remain
only as recovery locations; new claim records encode path bytes so
non-UTF-8 names and newlines cannot redirect ownership or inject fields.
Each operation gets a unique stage and exclusively creates its initial
claim. Stage and probe names exclude the requested final name before any
claim or filesystem effect, even when that name resembles private staging.
Versions 2 and 3 require every recognized field exactly once and canonical
hex path bytes. Confirmed local v3 records add the held file's stable filesystem
ID, birth time when available, and exact observed and planned final sizes.
Updates sync a separate private record before atomic local
replacement. Interrupted updates leave a complete prior or new record.
Pre-v2, unknown-version, malformed, duplicate/extra-field and truncated
records confer no sweep/prune authority and remain for inspection. This is
a conservative compatibility limit: old debris is retained, not migrated
by guessing its identity. A fresh explicit retry never reuses or releases
an earlier operation's unresolved claim.

For recursive copies between known local mounts, private claim records
can share durability barriers. Flush exclusive initial records before creating
the stages. Flush the separate confirmation records before replacing the initial
records, then sync the claim directory before writing payload. An interruption
before confirmation can leave an empty stage with an unconfirmed claim, which
confers no cleanup authority. Once payload can be written, the durable claim
identifies the exact stage and stays live through publication or cleanup.
Only a successful destination flush permits publication. Published names are
synced before completion or removal of a move's source, and their claims are
kept until that sync succeeds. One pending publication directory can use its
held descriptor for a final directory sync. Files on network,
FUSE or unknown destination mounts retain per-file flushing. A worker can
reuse verified destination mount evidence while the held mount IDs agree and
the mount inventory signals no change. Any mismatch refreshes that evidence.
Cancellation is checked between short writes, before metadata/fsync, and at
the final publication boundary. Once publication succeeds its receipt is
preserved even if cancellation arrives during the syscall or alias cleanup.
Checkpoints cannot interrupt an already blocked filesystem call.

Network staging claims are retained for inspection rather than automatically
swept: SSHFS inode numbers are synthetic and may change or be reused after
reconnection. Name, size, mtime, or even a matching synthetic inode cannot
prove ownership across that boundary. Recovery never removes the final name;
retained remote debris is distinct from proven local ownership cleanup.
On desktop startup a worker prunes abandoned records whose stage is proven
missing on a held local filesystem. For earlier-boot records without a stored
filesystem ID, the missing path must be on the filesystem holding the claim
store. This also covers earlier-boot initial records, which have no object
identity. Confirmed network claims and inaccessible or unverified locations
remain for inspection. When a folder is listed, an existing local stage from
an earlier boot requires the matching stable filesystem ID, inode, birth time
and an exact recorded size. Existing v2 stages and stages without sufficient
cross-boot evidence are retained.

Protocol basis: [OpenSSH hardlink extension](https://github.com/openssh/openssh-portable/blob/master/PROTOCOL)
and [SSHFS link/fsync implementation](https://github.com/libfuse/sshfs/blob/master/sshfs.c).
These establish runtime publication semantics, not a server-power-loss guarantee.

### 6.4.3 File-send services

`send::taildrop(target, paths, context)` and
`send::localsend(peer, paths, context)` return `Result<SendReceipt, SendFailure>`.
`SendReceipt { accepted_files }` counts receiver protocol acceptance.
`SendFailure { error, accepted_files, delivery_uncertain }` retains known partial
completion without claiming rollback. `LocalSendPeer { address: SocketAddr,
public_key_pin: String }` requires an explicitly trusted SHA-256 SPKI pin
(`sha256//BASE64`), distinct from LocalSend's certificate fingerprint. The pin
authenticates self-signed TLS; redirects and proxies are disabled.
They are explicit sends, never discovery side effects, moves, or source deletion.
Taildrop uses the installed local Tailscale CLI and reports policy/offline refusal.
LocalSend uses its v2 prepare/upload/cancel protocol over explicitly pinned TLS;
receiver approval is required. Session tokens travel in private helper stdin,
never argv/environment/logs/files. Inputs are bounded regular local files; source
identity changes refuse transfer. Cancellation best-effort cancels the receiver
session and reports possible partial delivery. A receipt means protocol acceptance,
not proof of receiver persistence or physical-device/provider qualification.

`send::inspect_localsend(address, context)` explicitly fetches an untrusted peer
certificate and returns `LocalSendIdentity { peer, certificate_fingerprint }`.
The app presents that fingerprint for comparison with the receiver; only an
explicit trust choice permits `localsend(identity.peer, ...)`. Inspection itself
never persists trust, sends file metadata, or accepts the inspected identity.
OpenSSL is used through bounded pipes for certificate/public-key parsing; an
ephemeral client certificate/key is generated for mutual TLS, retained only in a
sealed owner-only memfd and reused for every request in that send session. It is
never written to a disk/config file or passed as secret bytes in argv/env. Inherited TLS-keylog/debug
settings are removed from owned helpers so they cannot persist session secrets.
`send::localsend_with_pin(peer, paths, Option<String>, context)` supports a
receiver PIN through the same private request pipe; the default `localsend`
adapter supplies no PIN. A rejected PIN is an actionable authentication result,
never a request to change receiver settings or weaken TLS.

Send source admission refuses every FUSE subtype, including types absent from
the general remote-stall classifier, before opening or querying source metadata.
Cancelling LocalSend during prepare/receiver approval best-effort posts `cancel`
without a session ID using the same trusted peer and client identity. Cleanup
uses a fresh token and at most one second of the remaining overall budget;
it preserves the original cancellation and delivery uncertainty and never retries
file data. This is synthetic protocol coverage, not physical receiver qualification.

Send admission uses CORE's shared byte-preserving mount-table classification.
Kernel-escaped mount names (backslash, tab, newline and space) must select the
visible mount by mount-ID/parent topology before the source is opened; classification
must not canonicalize or query the source path. Synthetic mount-table-to-admission
regressions cover FUSE subtypes, NFS and CIFS under escaped mount names. Exercise
the shared parser and the pre-open policy together; a filesystem-name policy
alone does not establish correct admission.

`send::check_source_location(path) -> Result<(), RemoteError>` exposes the exact
absolute/path/filesystem predicate used first by `Source::open`. It reads only
the kernel mount table, with no candidate open, lstat, stat or canonicalization.
The APP worker calls it before shelf `OwnedPath`/`Target` or shown-selection
identity validation, then uses the existing send handlers. Source opening repeats this
same guard; identity checks remain required afterward. The check does not make
subsequent filesystem calls atomic with changes to the kernel mount table.

Send admission must refuse mount visibility that the shared classification cannot
establish. A stacked local/FUSE or network mount must not become eligible because
of table order, equal mount-path lengths, or a longer descendant entry hidden by
an ambiguous ancestor. Synthetic stacked-table tests exercise the same admission
guard without candidate I/O; callers must not substitute a first/last-row rule.
Production fixtures use `stall::fstype_from_mountinfo(path, bytes)`, matching
`fstype_for` without opening candidates. The conservative flat-table compatibility
seam remains covered separately. A uniquely resolved local mount over autofs stays
eligible; remote mounts and descendants hidden below them cannot borrow the type
of a covered local mount. An ambiguous subtree does not reject unrelated siblings.

The process's held filesystem root is also the starting point for absolute source
lookup. A mount stacked at `/` must not hide a remote root or its remote children
from source admission. CORE conservatively treats a starting-root same-point stack
as globally ambiguous for resolution and inventory; source admission refuses every
path in that snapshot. Ordinary non-root overmount behavior remains unchanged.

## 6.5 Permanent delete

The one operation with no undo. Reached only where Trash is genuinely
unavailable — a different filesystem, a remote place — and never as a
substitute Gust chooses on its own (plan §3 rule 2).

- The confirmation **says the word permanent**, explains why Trash cannot be
  used here, and focuses **Cancel**. Enter therefore cancels.
- The target must be a **direct child of the folder on screen**, so a stale
  row index or a crafted name cannot reach elsewhere.
- A **symlink is unlinked, never followed**, including symlinks found inside
  a folder being removed — deleting a shortcut must not delete what it
  points at.
- Refuses `/`, any top-level directory, `$HOME`, the folder itself, and any
  path that still contains `..`.
- `std::fs::remove_dir_all` is deliberately **not** used; the walk is
  explicit so symlink behaviour cannot change under us.
- A refusal is an **alert**, not a status line: the listing that follows
  rewrites status, which is how a failed delete once reported nothing.

## 6.6 Tabs

Each tab owns a location, history, selection, filter and view (plan §2).
Nothing is shared between tabs except the window itself.

- A tab is **one `DirModel` instance**. The model already holds location,
  history and selection, so a tab needs no new state type — only its own
  instance and its own remembered view mode.
- `dirModel` is a *property* resolving to the active tab's model, so every
  existing call site keeps working and there is one definition of "current".
- **A tab never does I/O until it is looked at.** Opening five tabs must not
  start five listings; a background tab lists when first activated.
- Hovering a tab reveals its full path before selection or close. The strip
  exposes the same path as the tab's accessible name. For a background or
  restored tab, the unopened target supplies the display text without I/O.
  Show ordinary absolute local paths verbatim. When a local path contains
  invalid UTF-8 or needs display escaping, show its byte-preserving file URI.
  Provider-qualified locations use their own provider and percent-encoded
  location bytes. Navigation continues to use the original key.
- Closing the last tab closes nothing — the window keeps one tab, because a
  file manager with no tab has nothing to show.
- **A running job belongs to the tab that started it.** Closing that tab
  asks first, exactly as closing the window does; the transfer is never
  silently abandoned.
- **A stop that was asked for is not a stop that happened.** After a confirmed
  tab or window close, Gust cancels the job and then waits, with no deadline,
  until the worker has stopped. The read or write in flight
  must return first, and on a remote place that is as long as the connection
  takes to answer. If the user asks to close the window again while it waits,
  Gust offers **Close without waiting** and says what that may leave behind.
  No close, stop or restart message promises that temporary files were
  removed: a remote place may keep them on purpose and cleanup can fail, so
  the user is told to check the destination before running anything again.
  Compress and extract work cannot be cancelled part-way, so it holds a close
  in the same way. A place cannot be disconnected while a transfer or archive
  work in any tab still uses it, including a transfer that is still stopping.
- Tab order is the order they were opened. A new tab opens beside the
  active one, not at the end, so "open in new tab" lands where the eye is.

### 6.6.1 QML implementation note

Tab state lives in two places that must agree: a `ListModel` (how many tabs,
their labels) and an `Instantiator` of `DirModel` objects (the actual state).
The ListModel is authoritative for *count* because `Instantiator.count` and
`Instantiator.objectAt()` do not notify — a binding over either evaluates once
and never updates. Anything the UI must track is a property binding on a
notifying property; derived values (a tab's label) are `readonly property`
bindings **on the model itself**, never computed in a change handler, because a
handler can run before the model has published its new value.

Tab activation refreshes the presented pane models after updating the active
tab, its owning pane, the pane's stored tab index and its remembered view.
An `activeTab` change handler runs synchronously and may still see the old
pane index. Its early refresh is not the final projection. Even activating
the same tab or switching between equal view modes must refresh that
projection before focus and action handling resume: the pointer's pane model
and the active model used by window actions must be the same object.
QA records the presented pane bindings separately from the desired selectors;
checking only `paneModel()` would hide a stale displayed model.

Opening a tab beside the active one inserts into the shared tab list. Every
per-pane stored index at or above that insertion point must shift with its
original tab before the final activation projection. An untouched pane keeps
the same model, location and remembered view; matching its displayed model
to an already-wrong selector is not proof of preservation. Regression coverage
uses actual Qt ListModel/Instantiator insertion and separately named native
Left/Right folders. This insertion rule does not certify delayed close target
identity, cancellation acknowledgement or job/model lifetime.

### 6.6.2 The lint rule

`tests/lint-qml.sh` now refuses a declarative binding written over a function
call. The rule exists because this mistake cost two long debugging sessions
and produced five different-looking symptoms, none of which mentioned
bindings: an empty list, a missing tab strip, a frozen label, a pane that
rendered nothing, and a job drawer that kept the colour of a state it had
left. None logged a warning.

The check skips signal handlers (`on<Capital>:`), object keys inside function
bodies, `Tokens.qml` (its source emits change notifications so those bindings
do re-evaluate), and a short allow-list of helpers the window refreshes
explicitly. When it fires, the fix is a plain property refreshed at the
points that change it, or a binding on something that notifies.

Adding the rule immediately found two live bugs in `JobDrawer.qml`: the
drawer's colour and its status word were both function calls, so a job that
failed or was cancelled still showed "Working" in the running colour.

## 6.7 Two panes

A pane is a column of the window that owns a set of tabs. There are at most
two, side by side, never arbitrary docking (plan §2). Exactly one pane is
*active*: it holds keyboard focus, its tab strip is the one being edited, and
every existing action — navigate, copy, rename, delete — applies to it and to
nothing else.

### What a pane owns

Each pane has its own tab list, its own active tab index and its own view
memory. Because a tab already owns location, history, selection, filter and
view (§6.6), a pane needs no per-pane state beyond "which tabs, which one is
showing". Splitting therefore moves tabs between two lists; it does not
introduce a second kind of state.

### The rules

1. **One pane is active.** Focus follows an explicit action (Tab, a click);
   it never moves because a job finished or a listing settled.
   Columns cursor clicks report that interaction even when the cursor stays
   on the same row; taking pane ownership does not change their selection
   policy. Parent and preview-column clicks claim their pane before navigation,
   including a parent-row click that deliberately navigates nowhere. Context
   and background-tab middle-clicks keep their separate existing routes.
2. **A second pane is opened deliberately** and closed the same way. Closing
   a pane moves its tabs into the surviving pane rather than discarding them
   — a pane is a layout, and closing a layout must not lose a location, still
   less a running job. One exception: when splitting a single-tab window
   created a tab only to fill the new pane, and the split closes with that
   tab untouched, that tab closes with it. Untouched means it never left
   the folder it opened at, never ran a transfer, and has nothing to undo,
   archive or share. Otherwise F3 on, F3 off would leave a tab the user
   never asked for.
3. **The single-pane window is unchanged.** With one pane there is no
   splitter, no pane border, and no hint that panes exist. Chrome that earns
   nothing is not shown.
4. **F5 copies and F6 moves to the *other* pane.** Both are ordinary
   operations through the same engine, journal and undo as any other copy or
   move (§6.1); neither bypasses a confirmation that a drop would show.
   With one pane there is no other side, so both refuse with a reason rather
   than silently doing nothing.
5. **The destination is named before the operation runs.** "Copy 3 items to
   Downloads" — never "copy to the other pane", which tells the user nothing
   about where their files went.
6. **A drop outcome carries its operation-owning model.** An internal drag
   across panes executes on the source model, even though the destination
   pane receives the event. Both successful starts and conflict/refusal
   answers must use that exact model; asking the receiver can lose a pending
   question or accidentally expose another transfer's question.
7. **Modifiers survive leaving the view.** Capture Ctrl/Shift's chosen mode
   on the drag proxy before starting the native drag. Other panes, sidebar
   destinations and breadcrumbs must use that mode for both preview and
   execution, not reset it to the unmodified default. Across processes the
   existing private MIME value carries the same choice.

### Snapping a folder into a pane

A folder can be put into a pane without a tab or a keyboard step:

- **Hold one folder to the right edge** of a single-pane window and release:
  it opens in a new right pane. A thin accent line on that edge appears as
  soon as one folder is held, so the target is discoverable. Over the edge
  band the drop is a split, never a move, so the folder stays where it is.
- **Hold a sidebar place or bookmark** over the left or right third of the
  pane area (the same thirds as §6.20). With one pane, the left third shows
  it in this pane and the right third opens a second pane. With two panes,
  each third shows it in that pane.
- **Right-click one folder → Open in new pane** (or **Open in other pane**
  when split) does the same without dragging.

The preview shown while held is the exact rectangle the pane takes after the
drop, with the same border width as the active pane, not an inset or an
animated approximation. A preview that differs from the result reads as a
different target. The content of the existing pane does not reflow during
the hover; shrinking a view under the pointer mid-drag would turn the drag
into an outward platform handoff.

### What is deliberately not in this version

Dragging a tab to a drop target to split, and dragging one outside to detach
into its own window, are described in the plan. They need Qt drag sessions
across window boundaries, which is a materially larger piece of work than the
split itself. The split is reachable from the palette and the keyboard; the
drag gestures are recorded as unbuilt rather than half-built.

## 6.8 Cloud remotes through rclone

rclone is the integration layer (plan §3). Gust does not implement any
provider: it reads the **installed** rclone's configured remotes and its
declared capabilities, and offers only what that rclone actually supports.
A provider Gust has never heard of works if rclone has it; a provider rclone
lacks does not appear.

### Reading the configuration is not connecting

`rclone listremotes` reads a local file. It opens no network socket, exactly
as SSH discovery does not (§6.4). Remotes appear as *suggestions*; the first
network traffic happens when the user connects, deliberately.

### Credentials

Gust never reads, writes, stores, echoes or logs a token, password or
client secret. It never passes one on a command line. Configuring a remote
is `rclone config`'s job — Gust launches it in a terminal and re-reads the
list afterwards. An obscured password in rclone's config is **not**
encryption (plan §9); if the config is encrypted, Gust asks rclone to unlock
it through rclone's own prompt and never handles the passphrase.

### "Cached" is not "uploaded"

The rule the plan calls non-negotiable. With `--vfs-cache-mode writes`, a
save returns as soon as the bytes are in the local cache; the upload happens
afterwards and can fail. A file manager that shows such a file as saved is
lying.

Gust therefore distinguishes three states per file and never conflates them:

| State | Meaning | Shown as |
|---|---|---|
| `Cached` | written locally, not yet on the backend | "not uploaded yet" |
| `Uploading` | transfer in flight | "uploading…" |
| `Uploaded` | the backend confirmed it | nothing (the normal case) |
| `Failed` | the upload failed | an alert, with the reason |

**An empty transfer queue does not mean uploaded.** rclone reports an empty
queue both when everything is uploaded and when nothing was ever queued.
Confirmation must come from the backend: the file is `Uploaded` only when a
fresh listing of the remote reports it with a matching size, and Gust asks
for that listing rather than assuming.

### Closing with unfinished uploads

Closing a window, disconnecting a place or unmounting with anything in
`Cached` or `Uploading` asks first and names the count. Gust never
lazy-unmounts a dirty mount and never kills a mount it did not create
(plan §9).

### What is deliberately not built

OAuth flows in Gust's own UI. The plan is explicit that Drive/Dropbox/
OneDrive OAuth is not a template for Proton or Filen, and a half-built OAuth
path that works for one provider is worse than sending the user to
`rclone config`, which handles every provider correctly.

## 6.8a Copy: few words

Gust should read sleek. A dialog is a title plus at most one short line; a
panel note is a phrase, not a sentence; key hints are `key action` pairs
(`Enter rename · Esc cancel`). No reassurance filler ("nothing happens
automatically"), no instructions the UI already shows. What stays is the one
fact a user could be hurt by not knowing, in its shortest form: an
irreversible delete says it CANNOT be undone; a stop is "asked", never
promised; work may leave temporary files or may already have been accepted;
sharing a folder says others on the network can change it. Tests pin those
facts, not the surrounding prose.

## 6.9 Quick Look

Space shows what a file *is* without running it (plan §4). It never launches
the file, never executes a preview script, and never decodes untrusted bytes
outside the sandbox that already guards thumbnails (§5).

### What it shows

Facts Gust can state without interpreting the file's contents:

- the name, and the kind in words ("PNG image", not "image/png")
- size and modified time in the same words the list uses
- the mode line, so a user can see it is a symlink or not writable
- pixel dimensions for an image, read from the sandboxed thumbnailer's
  output rather than by decoding here
- the first few lines for a text file, read as bytes and shown with
  unprintable characters replaced — never interpreted, never rendered
- which application would open it, from the same lookup Enter uses, stated
  as "Opens with imv" and NOT acted upon

For anything else it says what it is and stops. "No preview" is an honest
answer; a preview that required running the file is not. Such a file gets a
compact card sized to its facts, not an empty preview area: `peek_row`
reports `visualExpected` for known names so it can size the panel before the
worker answers. An unknown regular file can expand the panel after the worker
finds a preview. The lookup is preview-only. A worker pins the file without
following links, checks that it is regular and local, and examines at most 4 KiB
for a fixed image/PDF signature or UTF-8 text. The existing named-file preview
paths render a match. Grid applies the same fallback within the cancellable
viewport pass, after known-name thumbnails. Keys live in one hint line
(`h sha-256 · x allow · Enter run · Esc close`). The SHA-256 line appears only
once asked for.

### Rules

1. **Space is Quick Look, and selection toggling moves to Ctrl+Space.** The
   plan's mockups say `space quick look` in three separate places. Multi-
   select by keyboard keeps working through Ctrl+Space and Shift+arrows.
2. **The peek is bounded.** Text peeking reads at most 64 KiB and at most
   the first 40 lines, so a 4 GB log opens instantly.
3. **Nothing is decoded on the UI thread.** A peek is a worker read that
   publishes a snapshot, exactly as listing is.
4. **Escape closes it**, before the selection and before the filter, because
   it is the most recently opened thing (§4 Escape ladder).
5. **Left / Right browse neighbouring files without leaving Quick Look.**
   Media previews follow the visible media order from §6.18.1; other files
   follow visible regular files. Folders, links and programs are skipped,
   and either end stays put. `preview_neighbor(row, delta)` resolves the row
   from cached entries only, returning the current row at either end. The
   cursor follows the preview; switching files stops its audio and hash work.
   While Quick Look is open, `liveHold` holds watched-directory row changes
   for the lifetime of its stored row (including browsing, page and hash
   requests). A relist queued before the hold must also defer at `apply_live`,
   mark the model dirty and retry after the last overlay releases the hold.
   Up / Down zoom an image, PDF page or video frame without changing the
   file. Explicit zoom may enlarge the sandboxed preview beyond its native
   pixels and stays clipped to the preview area; opening another file resets
   it to fit. PDF Left / Right still turn pages; Page Up / Down also turn pages.
   PDFs own these keys while loading, after a render failure and at single-page
   or end boundaries: consume without browsing or requesting an unavailable
   page. Before page metadata arrives, identify the PDF from the peek's
   case-insensitive `.pdf` name suffix (preserved by display sanitisation),
   not a nonexistent MIME field or a translated kind label.
6. **A program's run permission is a switch here.** When the row is a
   program (`DirModel::program_state` is `run` or `allow`, see §6.17), Quick
   Look — which is also Properties (Alt+Enter) — shows an "Allow running"
   switch and a Run… button, without explanatory prose. The switch (or `x`) sets `u+x` on, or `a-x`
   off, for that one file, never the selection, through the same undo record
   as Permissions… (Ctrl+Z puts the mode back). It stays visible after being
   turned off, so it can be turned back on. The model tracks the file shown
   byte-exact (`preview_track`), never as display text and never by row: the
   reload after a chmod can move rows under the panel. `set_runnable`,
   `program_state_preview` and `peek_preview` act on that file; on any row
   reset the panel re-finds its row (`preview_row`) so `h`, pages and browsing
   follow the same file, and closes if it is gone. The bridge accepts only a
   regular file directly in the folder shown. Program switches use the same
   claimed permissions worker as the editor; their `permissions_done` token
   is 0 (editor tokens are positive). The panel refreshes facts after that
   completion, not when the worker starts. Quick Look closes when its
   model changes (another tab). Run… never starts anything
   itself: it closes the preview and opens the Run prompt.

### 6.9.1 Previews of everyday files

Quick Look shows each everyday kind of file the way a person expects, and
never decodes an untrusted byte in Gust's own process.

- **Images, PDFs, video frames** are rendered by the sandboxed helpers
  (§5, D56). A PDF shows every page: Left / Right or Page Up / Page Down
  turn it, and the page count comes from `pdfinfo` in the same sandbox.
  Pages are cached under `thumbnails/gust-pages/`, keyed by URI, mtime,
  page and size; an edited PDF drops its old pages.
- **Markdown** is rendered (`gust_core::markdown`) to Qt StyledText:
  headings, paragraphs, lists, task lists, quotes, code, bold, italic.
  Every character of the file is escaped first, so its own HTML is shown as
  text. Images are never loaded (a remote image is a tracking pixel) and
  links are not clickable. 256 KiB and 400 lines at most.
- **Audio plays** (`gust_thumbs::audio`). `ffmpeg` decodes the file inside
  the sandbox with no network, no home and no audio socket, and writes raw
  PCM (s16le, 48 kHz, stereo) to a pipe. Gust paces it into the desktop's
  own PCM player (`pw-play`, else `paplay`), which only ever sees samples.
  Gust owns the clock: pause stops the relay, a seek restarts the decoder
  at the new time; both take effect within the ~0.25 s already queued.
  `p` / `k` play and pause, Shift+Left / Right skip five seconds, the bar seeks
  by click or drag. Title, artist and album come from the file's tags via
  sandboxed `ffprobe`, sanitised. Closing Quick Look kills both processes.
- **Video** shows a frame and says "Enter plays it in your video player".
  Enter in Quick Look closes the preview and opens the file with its
  media viewer, with neighbouring media available (§6.18.1), as Enter does
  in the list.
- A file named like audio that is not audio says "Cannot play: …" and
  shows no controls.

Browse's preview shows the same sandboxed picture for an image, a PDF's
first page or a video frame (`columns_visual`, D97). Names and facts publish
first. The render starts after the cursor has rested for 80 ms, belongs to one
file token and is dropped when the cursor moves. Network places and the
administrator window show no picture.

### 6.9.2 Structured preview payloads (core)

`structured::parse(bytes, format, window, limits, cancel)` returns plain-data,
serializable text/table/tree payloads for Text, JSON, CSV, TSV and TOML.
`compare` returns a bounded line diff. Payloads are text, never HTML, active
links or commands. UTF-8 BOM is consumed; other BOM encodings are explicitly
unsupported, invalid UTF-8 and binary input are distinct states. CSV/TSV use
logical records (quoted delimiters/newlines and doubled quotes), not physical
line splits. Row windows retain absolute zero-based row/line offsets and the
total count of the bounded input; a truncated source never claims a complete
file count. Byte/row/column/cell/node/depth/diff-work bounds are disclosed by
name. Malformed structured input is Invalid, and an input cut at a byte bound
is never presented as a fully validated document. Cancellation clears payloads.
JSON node paths use escaped JSON pointers, separately from their display value.
Cell-byte limits apply to rendered text, including expanded tabs, replacement
characters and escaped display paths. Clipping preserves UTF-8 boundaries and
reports CellBytes when any rendered output is omitted. A shortened display path
never replaces the raw JSON pointer identity; oversized raw pointers remain
explicitly omitted as before.

`structured::read_source(path, max_bytes, cancel)` is worker-only: no-follow,
nonblocking open, regular files only, one extra byte to distinguish exact
limits, metadata before/after and current-path identity checks. It returns
`PreviewSource` with bytes, explicit truncation and nanosecond `FileStamp`
(device/inode/size/mtime/ctime); `PreviewSource::parse` carries the read limit
into the payload. Changed/replaced inputs are refused. These stamps are cache
and stale-preview fences, not operation/Undo authority. Remote callers still
need explicit opt-in and stall isolation; cancellation cannot interrupt a
blocked kernel syscall. Existing Quick Look APIs remain compatibility paths.

### 6.9.3 Bounded code roles (core)

`syntax::preview_source(&PreviewSource, &OsStr, PreviewWindow, &PreviewLimits,
&CancelToken)` returns additive `CodePreview { preview: Preview, syntax:
SyntaxAnnotations }`. The existing text payload and all display budgets remain
unchanged. Language selection uses only the supplied filename extension; no
path access, code execution, parser process or browser is involved.

`SyntaxAnnotations` serializes `language` as null or `rust`, `python`,
`javascript`, `typescript`, `qml`, `c`, `cpp`, `shell`, `go`, `java`; `state` as
`complete`, `unsupported`, `unavailable`, `limited`, `cancelled`; and `lines` as
arrays of spans. A span contains `start_utf16`, `len_utf16`, and `role`, where
role is `keyword`, `string`, `comment` or `number`. Offsets are zero-based UTF-16
code units into the exact sanitized display line returned in the same preview
and window. Neither boundary splits a surrogate pair. Spans are ordered and do
not overlap; uncovered text remains plain. No source strings, markup or colors
are included in annotations. APP adds `syntax` alongside its existing text
projection; UI maps roles to theme tokens without interpreting source as HTML.

Complete/limited annotation arrays align with `PreviewPayload::Text.lines`.
Unknown languages use unsupported/plain fallback; invalid/binary/unavailable
text has no annotations. A hard 16,384-span cap reports limited and leaves the
remaining text plain; it never discards plain preview text. Lexical state is
carried through skipped lines in the bounded source prefix, so paged comments
and strings retain their roles. Existing byte/row/cell truncation remains in
`preview.state`, separately from annotation completion. Cancellation clears
both the preview payload and all spans. These are lexical hints for common
code families, not grammar validation or executable/source identity.
C++ digit separators stay within numeric tokens so they cannot introduce
string state into following lines or windows; character literals remain strings.
Trailing decimal points remain numeric before an exponent or suffix, including
hexadecimal exponent forms; annotation does not validate literal semantics.

### 6.9.4 Rich preview backend contract

`gust_thumbs::preview` extends the existing sandbox helper contract, independently
of the viewport thumbnail worker/cache. All calls below run on workers. The app
owns cancellation and generation/entry identity checks before publishing results.
No original image, font, document or media stream goes to an in-process decoder.

- `capability(PreviewKind)` returns exact missing system tools. Installed tools
  are prerequisites, not proof that a particular codec or sandbox works.
- `inspect(path, kind, &CancelToken) -> Result<PreviewDocument, PreviewError>`
  holds a no-follow/nonblocking regular input descriptor, refuses inputs over
  512 MiB (16 GiB for streamed audio/video) and owns a private mode-0700 scratch
  directory. `info()` reports page
  count, bounded display metadata and dependency/format notes. A document holds
  its input descriptor until drop; changes to that object are refused.
- `PreviewDocument::page(page, px, cancel)` accepts 1-based pages (at most
  10,000) and 1..=2048 pixels. `RasterPage` contains bounded PNG bytes and
  header dimensions. A consumer can request successive visible pages for
  continuous scrolling; no whole-document rasterization or eager page queue.
- ImageMagick renders images and font specimens; RAW uses `dcraw_emu` half-size
  conversion followed by ImageMagick. Optional `exiftool` supplies an allowlist
  of camera/exposure/dimension tags, excluding GPS and serial numbers. Missing
  EXIF tooling is a note and does not prevent image rendering.
- Poppler supplies PDF page counts and pages. LibreOffice supplies bounded
  Office/HTML-to-PDF conversion in an isolated disposable profile with macro
  security set to its highest level, without network access, user configuration
  or adjacent files. HTML is
  static document rendering; scripts, navigation and external resources are
  not an interactive browser. Supported Office types depend on the installed
  import filters; focused fixtures cover RTF and DOCX, not every Office format.
  Font samples use fixed specimen text only.
- Helpers run under bwrap+prlimit or fail closed. Source paths preserve OS bytes.
  Parent-enforced wall/output limits and cancellation cover startup, pipe reads
  and rendering; helper groups are owned, killed and reaped. Output is opened
  no-follow/nonblocking, bounded and checked before returning. Errors distinguish
  cancellation, unavailable tools, invalid request, source change, limits,
  helper failure and rejected output. Raw helper stderr is never a UI/log payload.
  Rich helper scratch tmpfs is capped at 64 MiB; the output tree is monitored
  through held directory descriptors (128 MiB / 4096 entries / depth 12), in
  addition to per-file prlimit and parent read caps. Conversion PDF output is
  capped at 64 MiB. Rich rendering has a 20-second CPU / 30-second wall budget
  and 1 GiB address-space cap (3 GiB for LibreOffice startup); core dumps are
  disabled. Source descriptors are passed via child-only inherited owned
  clones, separate from stdin. Availability never implies every camera/codec works.
- Core owns long-text/JSON/CSV/TSV/TOML windows and compare parsers (§6.9.2). The app
  consumes those APIs alongside helper-backed documents, without duplicating
  parsers in the thumbnail crate.

These APIs are backend support, not evidence that UI widgets are integrated or
visually qualified. Actual interaction changes stay local pending user review.

Media control preserves `audio::Player` compatibility: `set_volume(0..=1)` and
`set_muted(bool)` affect bounded PCM samples before the desktop sink sees them;
`volume()`/`muted()` return requested state. Nonfinite seek/volume values are
ignored. Stop also cancels a pending sandbox probe/startup; owned child handles
replace shared numeric PIDs. `PreviewDocument::frame(seconds, px, cancel)`
provides bounded sandboxed video seek frames for an embedded preview. Playing
original video through Qt/libav in the app process remains prohibited.

`video::Player::start(path, px)` returns immediately and exposes `status`,
`set_paused`, `toggle`, `seek`, `set_volume`, `volume`, `set_muted`, `muted`,
and `stop`. Its status fields are `state` (the existing `audio::PlayState`),
`pos`, `duration`, `frame: Option<Arc<RasterPage>>`, `frame_id`, `volume`,
`muted`, `why`. A sandboxed ffmpeg emits 12-fps size-bounded PNGs; the worker
keeps one latest frame with a monotonic id. The app publishes a provider URL,
never an original-media URL, and uses the id to avoid re-decoding unchanged
frames. Optional sound uses the existing PCM player and the same held input
identity. Missing sound support leaves video available with a reason. Paused
seeks render one new frame; stopping cancels probing, decoder reads and audio.

Streaming audio/video helpers have no writable host output bind: their `/out`
is an empty read-only private tmpfs. Their owned streaming spawn path enforces
this independently of capture/output-tree monitoring. Both relays recheck the
held source revision periodically, while paused, and before each PCM write or
frame publication; a changed source stops playback and invalidates video output.
Only active audio playback supplies the video clock. Ended/failed audio releases
the video to monotonic timing, so unequal stream lengths still reach video end.
A successful empty decode after a seek near/beyond the end triggers bounded
look-behind retries (at most eight, with a shared 15-second deadline), retaining
the last recovered frame. Recovery uses the first video stream's endpoint,
relative to the input start, rather than a possibly much longer audio/container
duration. The final retry starts at zero if that stream hint is absent or
inaccurate; the same time/cancellation bounds still apply. The public duration
and requested position remain on the full media timeline. Paused seeks into an
audio-only tail retain the final video PNG and their requested position; seeks
at or beyond duration reach Ended, and a later seek can restart playback.
An empty decode at the start or malformed/incomplete PNG output remains an error.

## 6.10 Scoped content search (`:grep`)

`:find` matches names; `:grep` matches *contents* (plan §2, §4). Both are
explicitly scoped and cancellable, and neither ever starts on its own.

### Rules

1. **It starts where you are**, and broadening is an explicit act. There is
   no silent recursive crawl, and never one through a cloud mount: a
   location on a remote is skipped unless the user asked for that location
   specifically, because content search there means downloading everything.
2. **Binary files are skipped.** A file is treated as binary if its first
   8 KiB contain a NUL. Grepping a disk image finds nothing useful and costs
   everything.
3. **Bounded per file and overall.** At most 8 MiB searched per file, and the
   search stops at 500 matching files; the result says so rather than
   pretending it finished.
4. **Cancellable at any moment**, with the same token the name search uses,
   and Escape cancels it.
5. **Results are entries**, published into the same model as `:find`, so
   Rows, Grid and Columns all work unchanged and so do selection and
   operations on the results.
6. **Matches are counted, not concatenated.** The result list shows the file
   and how many lines matched; Gust does not build a giant text buffer.

### 6.10.1 Bounded content details (core)

`grep::grep_with_report(scope, needle, cancel, on_hit)` streams captured
`DetailedContentHit { hit: ContentHit, snippet: ContentSnippet }` and returns
`ContentSearchReport { hits, state, stats }`. Existing ContentHit path/count/
first_line fields and legacy entry points remain compatibility APIs. The new
report is required for truthful coverage. APP projects count, 1-based first
line and snippet directly from the captured hit, without reopening its path.

`ContentSnippet { text, truncated }` comes from the first matching line in the
same bounded read. Its text uses existing display sanitization and never
exceeds 256 rendered UTF-8 bytes, including expanded tabs/replacement chars.
Context near the first match is preferred for long lines; omitted context is
explicit. Raw paths remain typed byte identities, never snippet/display labels.

Valid UTF-8 in the searched prefix uses per-character simple lowercasing for
substring matching. Invalid UTF-8 retains ASCII-insensitive byte matching.
There is no normalization or full Unicode case folding: for example, sharp-s
is not expanded to `ss`. Query input is at most 4096 bytes; empty and excessive
queries return invalid_query with detail empty or too_long. Compiled matching
state is reused across lines/files and checks cancellation cooperatively.

Ceilings are 8 MiB searched per file, 64 MiB total source bytes, 100,000 visited
entries and 500 hit-files (or the smaller requested result limit). One extra
byte detects per-file truncation and counts toward the total source budget.
Bounds and omissions never imply a complete search. Serialized search state is partial,
limited (detail hits/entries/bytes), cancelled, or invalid_query (detail
empty/too_long). Stats retain entries/read_bytes/read_errors/entry_errors,
depth_pruned/device_pruned/hidden_pruned/symlink_pruned, binary_files,
ascii_fallback_files and file_byte_limits; scope_unverified is always true.
The original iterative absolute-path traversal is still unanchored: it always
reports partial unless a more specific terminal state applies. This work does
not establish safe recursive scope, filesystem admission or syscall deadlines.
Remote callers still need explicit admission and isolation. The pure bounded
buffer matcher can be used without traversal; its result discloses byte limits.

## 6.11 Accessibility

Every control carries an `Accessible.role` and an `Accessible.name` that says
what it does ("Up one folder", not "button3"), and the file list exposes its
rows as list items rather than anonymous shapes. `tests/a11y.sh` reads the
live AT-SPI tree — the same interface a screen reader uses — and asserts on
names and roles, because a declaration in QML is not proof that anything
reached the bus.

**Qt only joins the accessibility bus when asked.** It needs
`QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1`, which a screen-reader user's session
already sets. Gust does **not** set it itself: the project sets no global
`QT_*` variable on the user's session, and a file manager quietly enabling a
D-Bus bridge for everyone is not its decision to make. The test enables it
for its own run.

**Type.** Names, labels and buttons are set in Adwaita Sans (`fontFamily`);
file contents, hashes and icon glyphs keep the desktop's fixed-width font
(`monoFamily`). Omarchy's base size is meant for JetBrains Mono, so the
proportional face is set 7/6 larger, which gives lines of the same length:
14px for Omarchy's 12. On a screen under 1000px high, counted after the
desktop's own scale, it is 13/12 (13px). The window follows the screen it is on.
Without Adwaita Sans everything falls back to the fixed-width font at the
theme's own size.

**Lines.** Inside the window `line` separates surfaces and `outline` frames a
control, both from the foreground. The desktop's accent window border
(`border`) belongs to menus, dialogs and other popups.

**Sidebar.** Places, then Pinned (the GTK bookmarks), then Devices. Places
keep their order. Its edge drags to resize between 156px and 40% of the
window (times the spacing scale); the width is saved as `sidebar_width`, and
a double click on the edge returns to the default. In a window under four
default sidebar widths only the icons are shown, each named by a tip. F8 or
the toolbar button hides it for this window.

Font size and spacing come from theme metrics, so the window must work at
sizes nobody chose while developing. The suite starts, lists and navigates at
font 9, 12 and 18 with spacing 0.8, 1.0 and 1.3, and fails on any missing
token.

Rows reserves space for the icon, filename and its visible badges in each
pane. The header and delegates use the same measured column widths. When
space runs out, Kind, Modified and Size can collapse in that order. Sorting
remains available from the toolbar or the folder menu.
Grid reserves two measured lines for filenames. Long names in each view
can be read in full by resting the pointer on them. A narrow Browse
gives space to the current folder before the preview.
The path bar keeps the current folder and as many whole parent names as
fit. An ellipsis replaces earlier folders. Omitted folders accept no clicks
or drops. If needed, the current folder's own label elides in the middle.

### 6.11.1 An overlay that fades is still "visible"

`visible: opacity > 0` with an animated opacity means a dialog stays visible
for the whole fade-out. `focusList()` refuses to move focus while an overlay
is up, so a prompt that announced its own closure immediately left the window
with no keyboard focus at all: after cancelling a rename, every subsequent
key went nowhere. A closing overlay announces itself only once it is really
gone.

## 6.12 A stalled mount must not stall Gust

Plan §3 rule 3, and the only one of the four that cannot be satisfied by
being careful in Rust.

**A cancellation token cannot interrupt a stuck syscall.** A `readdir` or a
`stat` on a FUSE mount whose server has stopped answering blocks in
uninterruptible sleep: the thread cannot be woken, `SIGTERM` is ignored, and
`timeout(1)` cannot end it either. This was measured rather than assumed — a
listing of an sshfs mount with a SIGSTOPped sshd took **280 seconds** to
return, and only returned when the server was resumed.

So Gust does not perform the call that might hang. A short-lived child does,
and Gust kills it if it does not answer within four seconds. Killing a
process is the only thing that reliably ends a stuck FUSE wait, and even that
only takes effect when the wait finally ends — what matters is that *Gust* is
not the one waiting.

### Where the probe sits

The reachability check runs before startup resolution and on the listing
worker for navigation. A typed destination never waits for a probe on the
GUI thread.

| Place | Why it must be bounded |
|---|---|
| `startup()` | Runs before the window exists. Unbounded, Gust never paints at all. |
| the listing worker | A hung share would block the next remote request in the same pane. |

**Only paths that can actually stall are probed.** The filesystem type comes
from `/proc/self/mountinfo`, which the kernel answers from its own tables and
which therefore cannot itself hang. A path on ext4/btrfs/xfs/tmpfs spawns no
child and pays nothing.

`stall::fstype_for` reads bounded mountinfo bytes and delegates to the pure
`stall::fstype_from_mountinfo(path, table_bytes)` API. No flat-table fallback,
candidate open, stat or canonicalization is used. `MountInfo::parse` accepts at
most 4 MiB / 65,536 records; explicit Limit/Invalid/Ambiguous/NoMount errors never
publish a truncated inventory. `MountRecord` exposes id, parent_id, device,
raw mount_point, fs_type and an optional filesystem-relative root path. The
kernel reports `nsfs` object roots as `<namespace>:[<inode>]`. Such records
have no root path and still participate in the mount topology. Mount points
must always be absolute, and other non-path root fields are invalid.
`resolve` returns the visible record and
`visible_mounts` supplies the read-only inventory. Parent IDs select a unique
same-path non-root overmount leaf, including autofs covered by a local mount. A
stack at the starting `/` is globally Ambiguous for both resolution and
inventory: absolute lookup begins at the process's held filesystem root, not
necessarily at that stack's leaf. Mountinfo alone cannot authorize selecting a
local root cover and discarding the held root's remote children. Nested
records attached to a covered ancestor are hidden, even when the covering
ancestor path has no duplicate record. Unresolved sibling stacks fence only
their subtree for resolution; an inventory containing such a region returns
Ambiguous. No first/last row ordering determines visibility. These semantics
follow proc_pid_mountinfo(5). The compatibility `fstype_from_mounts` signature
remains, but flat tables return None for duplicate matching points or differing
matching ancestor filesystem types: they cannot establish visibility. An
unknown production lookup requires a probe rather than authorizing direct I/O.

Shared `mount_table::decode_field(&[u8]) -> OsString`
handles the kernel's space, tab, newline and backslash octal escapes exactly
once, retaining raw non-UTF-8 bytes and literal escape-looking name segments.
Core drop handling uses the same decoder and byte field separators. Filesystem
admission policy remains with each caller; lookup does not probe a candidate.

### What the user sees

For a typed path the window stays at the requested location with Back and
Try again available. A missing folder and a permission refusal use the same
messages as a local listing. A timeout names the place, says how long Gust
waited and explains that the rest of the application still works.

> `studio stopped responding after 4 seconds. Browsing is still available
> everywhere else; reconnect to try again.`

At startup the fallback is home rather than a window that never appears.

The child runs `ls -AU --` with the path as a separate argument and no shell.
Only the exit status and failure reason matter. Skip sorting and discard
standard output so a large healthy directory cannot block on a full pipe.
The listing worker passes its cancellation token to the probe. Superseding
the request or reaching the deadline kills the helper and reaps it in the
background. A cancelled request publishes no error and never starts a listing.

## 6.13 Devices: USB sticks, discs and phones

Plan §3's "USB and phones" row. Gust discovers volumes and offers Mount and
Eject as **visible actions**; it never mounts anything on its own.

### Discovery is a local read

The device list comes from `lsblk --json`, which reads the kernel's own view
and cannot hang on a network. Gust does not talk to UDisks to *enumerate* —
only to mount and unmount, which are the operations that need privilege and
a user's intent. Listing devices therefore works on a machine with no UDisks
daemon at all; the actions are simply unavailable, and say so.

`devices::parse_lsblk_checked(&str) -> Result<Vec<RawBlock>, LsblkParseError>`
is the shared pure discovery parser. Errors are `InvalidJson`, `InvalidShape`
or `Limit`, with fixed diagnostic text that never includes the input. The
envelope requires a `blockdevices` array; every row and child requires nonempty
string `name`, `path` and `type`. Optional `size` is a string (default empty),
`rm`/`hotplug` are booleans (default false), and `fstype`/`label`/`mountpoint`/
`pkname` are absent, null or strings. Empty optional strings retain legacy
absence semantics; all other decoded strings are preserved exactly, including
braces, quotes, backslashes, Unicode, tabs and newlines. Unknown fields are
ignored. Children must be absent or an array of valid rows. Invalid children
or fields fail the entire inventory, never a partial successful list.
Envelope and row boundaries accept JSON objects only, including every child;
positional array encodings are invalid. Decoded duplicate recognized keys fail.

Preorder flattening preserves explicit parent names; filtering and encrypted
child joins remain in `offerable_devices`. Bounds are 4 MiB JSON, 65,536 rows
and 32 row levels; exceeding a bound returns `Limit`, never omitted rows.
`parse_lsblk` remains a compatibility adapter that loses errors; fallible
discovery callers use the checked API and propagate refusal before any changing
action. Parsing performs no candidate I/O, location normalization or admission.

### 6.13.3 Kernel instance evidence (R6-2; separate increment)

This additive CORE/REMOTE/APP contract was agreed before implementation.
Existing `Device`, `RawBlock`, checked/legacy parsers and
`list_devices` remain compatible. A display row or a repeated path is not
evidence that the same kernel device is still present.

The exact additive public interface in `devices` is:

```rust
pub struct DeviceNumber { pub major: u32, pub minor: u32 }
pub enum DeviceEvidenceOrigin { LsblkKernelSysfsV1 }
pub enum DeviceEvidenceUnavailable {
    MissingSourceInstance, MissingCleartextInstance, AmbiguousInstance,
    AmbiguousRelationship, UnsupportedOrigin, UnverifiedLocator,
}
pub enum DeviceEvidence {
    Available(DeviceBinding),
    Unavailable(DeviceEvidenceUnavailable),
}
pub enum DeviceRevalidation {
    Same(DeviceObservation), Changed, Unavailable(DeviceEvidenceUnavailable),
}
pub fn parse_lsblk_evidence_checked(
    json: &str, origin: Option<DeviceEvidenceOrigin>,
) -> Result<Vec<DeviceObservation>, LsblkParseError>;
pub fn revalidate_device(
    expected: &DeviceObservation, current: &[DeviceObservation],
) -> DeviceRevalidation;
pub fn bind_cleartext_after_unlock(
    expected: &DeviceObservation, current: &[DeviceObservation], returned_locator: &str,
) -> DeviceRevalidation;
```

`DeviceObservation`, `DeviceBinding`, `KernelBlockInstance` and
`CleartextBinding` have private fields, are `Debug + Clone + PartialEq + Eq`,
and expose only these read accessors:

| Type | Accessor | Result |
|---|---|---|
| DeviceObservation | `device(&self)` | `&Device` |
| DeviceObservation | `evidence(&self)` | `&DeviceEvidence` |
| DeviceBinding | `source(&self)` | `KernelBlockInstance` |
| DeviceBinding | `cleartext(&self)` | `Option<CleartextBinding>` |
| DeviceBinding | `origin(&self)` | `DeviceEvidenceOrigin` |
| KernelBlockInstance | `number(&self)` | `DeviceNumber` |
| KernelBlockInstance | `disk_sequence(&self)` | `std::num::NonZeroU64` |
| CleartextBinding | `instance(&self)` | `KernelBlockInstance` |
| CleartextBinding | `parent(&self)` | `KernelBlockInstance` |

The small value types and reason/origin enums are also `Copy`; kernel instances
and device numbers implement `Hash`. These are worker values, without GUI JSON
deserialization or public binding constructors. APP retains observations behind
opaque epoch IDs instead of rebuilding them from display fields. The parser
shares the checked map-only decoder and 4 MiB / 65,536 rows / 32 row-level bounds,
validates the entire report before filtering, then returns offerable device rows.
Missing evidence preserves a display row with typed `Unavailable`.

The origin is `LsblkKernelSysfsV1`, supplied by the trusted capture caller,
never asserted by a JSON field. REMOTE captures strict UTF-8 with its existing
owned, bounded helper and the same cancellation token/remaining deadline:

```text
lsblk --json --tree --all --properties-by udev,none --output
NAME,KNAME,PATH,PKNAME,SIZE,RM,HOTPLUG,TYPE,FSTYPE,LABEL,MOUNTPOINT,MAJ:MIN,DISK-SEQ
```

The column list is one argument. This profile reads kernel/sysfs relationships
and uses udev-only filesystem properties, without falling back to block probing.
Unsupported flags/columns, failed capture or malformed output never fall back
to legacy discovery. The profile is grounded in [util-linux's source](https://github.com/util-linux/util-linux/blob/v2.41/misc-utils/lsblk.c)
and [property-method contract](https://github.com/util-linux/util-linux/blob/v2.41/misc-utils/lsblk.8.adoc).
The [kernel diskseq ABI](https://www.kernel.org/doc/html/next/admin-guide/abi-stable.html)
provides the sequence value; it is not a filesystem-content identity.

Under `LsblkKernelSysfsV1`, `type: "part"` is always unavailable as a source:
`Unavailable(MissingSourceInstance)`, including a positive reported sequence.
The display row and its parsed strings remain. util-linux can inherit the
containing disk's `diskseq` when a partition lacks that attribute; Linux may
remove/recreate the partition without replacing or incrementing that gendisk.
Equal major/minor plus inherited sequence therefore cannot establish partition
lifetime continuity between captures. This is a pre-capture replacement gap,
not a contents-identity or post-check atomicity claim. See the versioned
[provider fallback](https://github.com/util-linux/util-linux/blob/v2.41/lib/sysfs.c)
and [partition lifecycle](https://github.com/torvalds/linux/blob/v6.18/block/partitions/core.c).
No path, label, UUID, size, extent, stat, parent sequence or successful unlock
substitutes for the unavailable continuity proof. A future supported partition
mechanism needs its own justified contract; this origin grants none. Genuine
whole-instance observations retain their existing sequence comparison and crypt
edge rules. Missing child-instance proof remains `MissingCleartextInstance`.

Available source evidence requires nonempty `kname`, canonical decimal
`maj:min`, and a positive JSON unsigned-integer `disk-seq` from that profile.
Missing/null/zero evidence is unavailable, never inferred from path, label,
size, UUID or a neighboring row. Wrong field types or malformed numbers are
`InvalidShape`. This includes a parser-reported numeric representation overflow
in a known field (for example `disk-seq: 1e400` or numeric `kname: 1e400`), even
though serde_json categorizes that range failure as syntax. Other reported JSON
grammar/EOF failures remain `InvalidJson`; recursion/size bounds remain `Limit`.
Classification follows the first reported failure, so a rejected known value
may precede a later independent grammar fault. Unknown values are still skipped
without numeric representation. No inheritance of absent sequence values is
invented by CORE.
Duplicate/conflicting instance or kernel-name observations make affected
bindings unavailable; unrelated unambiguous devices may remain usable.
Unavailable reasons are the enum above; diagnostics are fixed and contain no
captured values. `None` origin means `UnsupportedOrigin`, never `Available`.
Optional evidence keys still have exact types and duplicate-key refusal, including
on unofferable rows. Legacy checked parsing continues to ignore those extra keys.
The shared streaming map decoder grammar-skips genuinely unknown values using
`IgnoredAny`, including out-of-range numeric grammar and nested metadata;
legacy mode also treats the three kernel metadata keys as unknown. Evidence
mode validates those keys' exact types and rejects decoded-key duplicates.
There is no intermediate Value/Content map that buffers unknown values, no
second JSON parser, and no weakening of object-only row/child boundaries,
known-field duplicate/type refusal, exact strings, whole-report or byte/row/depth
bounds. Invalid JSON grammar is still refused while skipping unknown values.

Cleartext evidence requires exactly one captured `crypt` child, complete source
and child instances, the explicit tree edge, and child `pkname` equal to the
unique source `kname` in the same capture. Multiple candidates, missing evidence
or conflicting parentage is unavailable. Names locate the observed edge;
instance numbers/sequences provide its identity. `None` means no cleartext was
observed in that complete supported capture, not a service-atomic absence proof.

Pure `revalidate_device(expected, current_inventory)` returns
`Same(fresh_observation)`, `Changed` or `Unavailable(reason)`. It finds the
expected source by captured device number, refuses duplicate matches, then compares
the positive sequence and the complete source/cleartext binding;
it never admits a row by path/display equality. A positive differing instance
or changed encrypted classification is `Changed`; missing/ambiguous proof is
`Unavailable`. An unofferable or absent source is unavailable, without a path
fallback. Changing any binding refuses
the pending request. Actions/navigation use the fresh observation only.

The intentional unlock transition is separate: `bind_cleartext_after_unlock` has
the caller precondition of an actually successful accepted unlock of this own
retained selection. It accepts only an available, encrypted, no-cleartext expected
observation; an already-bound or unencrypted selection is `Changed`. It binds a
newly observed cleartext child only when the retained source still matches, the relationship above is verified,
and the returned cleartext locator exactly selects that captured child. That
locator alone never supplies identity. Only exact equality with the child PATH
from this capture is established; an alias, empty or differing returned locator
is `Unavailable(UnverifiedLocator)`. No canonicalization, stat or synthesized
`/dev/<kname>` alias is used. A missing new child is unavailable. `Same` returns
the fresh observation with the new binding and locators. The new binding must
itself be freshly revalidated before mount/navigation. No generic changed-target adoption exists.

APP checks opaque selection/prompt epochs and reacquires fresh evidence after
every GUI leave wait and immediately before each changing service request or
navigation. After mount, APP also requires the fresh captured mount locator to
exactly agree with the accepted service-returned locator before browsing; an
unestablished alias refuses. REMOTE brackets capture/parse with remaining-budget
checks and
keeps the same token/deadline across the chain. Missing evidence disables the
changing action; it does not hide a display row. No APP filesystem reads, second
decoder, same-path stat substitute, automatic compensation or rollback is added.
These are bounded observations, not atomic unplug-to-service immunity; a
successful comparison does not freeze kernel topology or filesystem contents.

### What counts as a device worth showing

The sidebar offers removable volumes and eligible internal data partitions.
Its worker capture extends the checked lsblk profile with all mountpoints,
partition type and filesystem/partition identifiers. The sidebar excludes
system mounts, fstab-managed volumes, root-disk partitions, system storage
ancestors and filesystem peers, ESP, swap and volume-manager members. Internal
admission requires complete evidence. Empty drives are hidden. The standalone
removable-device projection remains available to other callers.

Sidebar partition actions also require a sysfs partition-directory identity
alongside the reported major/minor and disk sequence. The disk sequence alone
cannot identify a recreated partition. Workers retain the selected identity
through mount/unlock, take fresh eligibility and instance observations before
changing requests and navigation, and bind the newly unlocked cleartext instance
before mounting it. The sidebar accepts an exact cleartext PATH or a DEVNAME
obtained from the bound sysfs device for the cleartext row. Other callers keep
the exact-PATH rule. The sidebar permits UDisks to request system authorization
for selected internal data volumes, while removable-volume requests still use
the noninteractive service path. These observations cannot make a UDisks call
atomic.

### Mount and eject are the user's decision

Gust never auto-mounts. A device is a row with a visible action, exactly as a
remote place is. Eject refuses while a transfer is running and says which
one — pulling a filesystem out from under a copy is how people lose data,
and a file manager that allows it has not done its job.

### 6.13.2 Encrypted drives

A LUKS drive is one sidebar row that says "locked". Clicking it asks for the
passphrase in the masked prompt; Gust hands it to `udisksctl unlock
--key-file /dev/stdin` on a pipe, wipes its copy, and mounts and opens what
was unlocked. The passphrase is never in argv, the environment, a file or a
log, and the prompt's field is cleared when it closes. A wrong passphrase
reopens the prompt with the reason; nothing else changes.

The unlocked volume (a `crypt` child in lsblk) is never a row of its own:
it is the same drive, and the row's state follows it (unlocked, connected).
Eject unmounts the volume and then locks the drive, so it is safe to unplug
and asks again next time. Unlocking needs polkit's active-session rule (the
default); without it the message says the account is not allowed.

### 6.13.1 Phones and cameras

An iPhone, iPad or Android phone is not a block device, so `lsblk` never
lists it. Gust reads what the kernel and udev already wrote — sysfs
attributes and the udev database entry for the USB device
(`/run/udev/data/c189:<minor>`) — and contacts nothing to find it. A watch
on `/dev/bus/usb/<bus>/` says when something was plugged in or pulled.

| Kind | Recognised by | Opened through |
|---|---|---|
| iPhone, iPad, iPod touch | Apple vendor id and `USBMUX_SUPPORTED=1` (or an iOS model name) | `gio mount afc://<udid>/`; app files at `afc://<udid>:3/` |
| Android in File transfer mode | `ID_MTP_DEVICE=1` | `gio mount mtp://<ID_SERIAL>/` |
| Camera, or a phone set to PTP | `ID_GPHOTO2` | `gio mount gphoto2://<ID_SERIAL>/` |

- The row is named by the device itself ("Alex's iPhone") from
  `gio mount -li`, which reads the volume monitors' state and does not talk
  to the phone; the USB model name is the fallback. The path bar and title
  use the same name, never the `afc:host=<udid>` folder.
- A serial goes into a URI only if it is plain hex (Apple) or letters,
  digits and `_ - .` (MTP); anything else is not listed.
- **Nothing is mounted until the user clicks.** Then the phone is reached
  only through GVfs, the layer Nautilus uses, so one program owns the USB
  device. GVfs asks "Try again / Cancel" on gio's stdin while an iPhone is
  untrusted or locked; Gust answers Try again every three seconds and says
  in the row what the person has to do ("Unlock your iPhone and tap
  Trust"). A second click stops waiting and answers Cancel. "Don't Trust"
  is told plainly, with how to be asked again.
- Opening is published only by an admitted worker after the requested device
  interface is validated. Busy refusals, unsupported app-files requests and
  worker-start failures leave the previous phone state intact; a worker panic
  becomes an explicit failed/unknown state rather than an orphaned Opening.
- The supported Arch package installs the SSH, cloud, SMB/NFS and USB-device
  helpers as dependencies, including `gvfs-afc`/`usbmuxd` for Apple devices,
  `gvfs-mtp` for Android and `gvfs-gphoto2` for cameras. These are part of
  the file manager experience, not optional terminal homework.
- Source builds and older installations show missing capabilities prominently
  in Connect. A phone with missing support opens this setup surface instead
  of attempting a mount. **Install support** names the packages first and
  invokes only an allowlisted capability through the system's polkit prompt;
  Gust never runs as root, collects an administrator password or builds a
  shell command from a device name/address. Installations are serialized
  across tabs and results are tied to their initiating model. Failure/cancel
  stays visible and Check again is discovery-only. Unsupported systems get
  explicit package-manager guidance instead of a nonworking install button.
- Installation never connects a device, repeats an interrupted operation or
  accepts Trust. On success capabilities are refreshed and the person chooses
  Connect/Open again. An already attached Apple device may need reconnecting
  so the newly installed udev rule starts usbmuxd. Unlock/Trust remains a
  decision on the device. Only iOS-exposed media and app file-sharing areas
  are accessible; this is not unrestricted access to every app or iCloud.
- Physical-device qualification must respect its authorization boundary:
  USB detection, pairing validation and a service handshake without directory
  listing do not establish photo browsing or file-transfer qualification.
- Eject leaves every folder of the phone the window is in, unmounts photos
  and app files, and is never forced; it refuses while a transfer runs.
- GVfs's AFC and MTP backends cannot store permission bits, so `chmod`
  through `fuse.gvfsd-fuse` answers "not supported". A copy onto such a
  mount records no mode and still publishes; on every other filesystem, and
  for every other error, a failed `chmod` still fails the copy before
  publication. This is read from the GVfs source; no physical-device copy
  has confirmed it yet.

**Proven with stand-ins, not with a phone.** `just qa` §37 replaces sysfs,
the udev database and `gio` with a fake tree and a script that speaks gio's
own question protocol; everything from detection to eject is Gust's real
code. Browsing and transfers on physical devices remain unqualified. Separately,
USB detection, pairing validation, a trusted session and an AFC service handshake
were verified on one physical iPhone without directory listings, file metadata
queries, file reads/writes or opening photos. That connection-only check does
not establish transfer support on every Apple model.

**Physical USB storage remains unqualified.** The VM used for
qualification has no USB device: its only removable block device is an empty
virtual optical drive, which is exactly one of the cases above but not the
common one. The discovery logic is unit-tested against captured `lsblk`
output from real machines, and the empty-drive case is verified live. Mount
and eject against a physical stick remain **unproven**.

## 6.14 Network shares (SMB/NFS through GIO)

Plan §3's "NAS/shared folder" row. Gust mounts a share through GVfs and then
browses it like any other folder, because that is exactly what it becomes:
GVfs exposes it under `$XDG_RUNTIME_DIR/gvfs` as `fuse.gvfsd-fuse`, which the
stall guard (§6.12) already treats as a filesystem that can stop answering.

### The address is asked for, never guessed

The plan is explicit that discovery "can be unavailable or incomplete", so
Gust asks for the server and share rather than pretending to find them. A
typed address is the primary path. A typed SMB server without a share opens a
cancellable GIO browse request for that server. It first allows automatic/guest
login and can ask for credentials if needed. The picker sends a selected share
through the ordinary mount path. The browse request ends without saving a
server or retaining a password.

### Credentials are handed to GIO, not parsed out of it

The rule that shapes this code: **do not scrape localized command prompts.**
`gio mount` prints "Enter user and password for share…" in the system
language, and a version of Gust that matched on that string would break for
every user who does not run in English.

GIO reads credentials from stdin in a **fixed order** — user, then domain,
then password — when it has no interactive terminal. That order is a
protocol, not a prompt, and it is language-independent. Gust writes the three
values in that order and reads nothing back except the exit status and the
resulting mount point.

The password is written to the child's stdin pipe and nowhere else. It never
appears in argv (where `ps` would show it), never in an environment variable,
never in a log line, and never in Gust's places file — which stores the
server and share only. Re-connecting asks again, or the user's keyring
answers; Gust does not become a second place their password lives.

For SMB, a blank username selects automatic login and skips Gust's password
prompt. GVfs may use the session's Kerberos, cached, or keyring credentials.
If GVfs prompts for authentication, `gio mount --anonymous` requests guest
access. The username prompt describes that order before the user connects.
Entering a username continues to send credentials through stdin. Submitting
the username by keyboard requires a fresh press, so holding Enter at the
address step cannot select automatic login on the next step.

A headless Gust helper asks GIO's mount tracker for the original SMB URI's
local path. GVfs owns the mapping, including case-folded server and share names
and the requested subdirectory. The lookup does not stat the remote folder.
If the share is already mounted, Gust shows its resolved root and lets the
user explicitly open it or disconnect before retrying. The directory name
identifies the share but carries no login identity.

After GIO accepts a new SMB mount, Gust checks directory readiness in a
bounded helper using the remainder of the connection deadline. During a
quick reconnect or a slow server response, the FUSE folder can take longer
to become usable.

GVfs can coalesce simultaneous requests from different desktop apps for
the same SMB mount. Its success response establishes that the folder is
mounted, while the login identity is unknown. Gust asks before opening the
folder, with Cancel focused. Cancel leaves the desktop's shared mount
available to other apps. Gust keeps the decision pending behind another
dialog and offers it once that dialog closes, while the originating tab
and Connect intent are still current. Same-folder refreshes preserve the
decision. Navigation to a different location or closing the originating
tab discards it. NFS opens directly because it has no account login step.

### NFS asks for nothing

NFS authorises by **address**, not by account: an export lists the clients
allowed to mount it. So the flow skips the username and password steps
entirely rather than collecting credentials it will never send. Only an
explicit `nfs://` selects it; nothing is inferred from an address that might
be either.

GVfs names an NFS mount `nfs:host=H,prefix=<percent-encoded export path>` —
**measured from a live mount, not guessed**. An earlier version of this code
predicted `export=<share>` and a unit test enshrined that guess; the live
test is what caught it.

### What is deliberately not built

LAN discovery via Avahi.

## 6.15 Archives

Mockup C offers "Compress to .tar.zst", and §4 asks for archive listing
under Quick Look. The extraction *policy* has existed in `gust-ops` since
early on with eleven tests behind it; what was missing was anything that
called it.

### Complete execution and bounded preview

`archive::io::list_preview(path, cancel)` returns `ArchivePreview { entries,
truncated }`, with at most 2000 display entries. Compatibility `list(path)`
returns only those entries. Neither result is extraction authority.
`enumerate(path, policy, cancel)` returns byte-preserving `ArchiveMember`
headers, reading every member or failing explicitly at a
policy/resource limit. Extraction itself validates the complete member stream
and reaches a successful end-of-archive before publication; no member is lost
because its index exceeded the preview limit.

Untrusted parsing runs only in `gust-archive-helper`, a separate native helper
linked to libarchive, under bwrap + prlimit. Missing prerequisites or sandbox
failure make archives unavailable; there is no unsandboxed fallback. The
helper sees one held input descriptor mounted read-only, no network/home and
no writable destination. It emits bounded structured headers and data chunks;
the parent approves each member and writes only approved bytes. Human-readable
listings are never filesystem authority. Header count, path/depth, aggregate
metadata and actual expanded-byte limits are enforced during the stream, with
a wall deadline and cancellation that kills the helper. Malformed, duplicate,
ambiguous or incomplete streams fail without publication. Special files,
privileged modes, traversal and escaping links are refused and reported.
Regular files stay 0600 while streaming. Before syncing/publication, their
held descriptor receives the member's nonprivileged rwx bits filtered by the
process umask (read from procfs without changing the process-global umask;
private fallback 0077). Executable bits survive for regular files/hardlinks.

Staging is created exclusively, mode 0700, relative to a held destination
handle. Its owner retains device/inode; cleanup refuses a replaced staging
root and never infers ownership from a filename/PID. Publication traverses
held directory handles with no symlink following and uses atomic no-replace
rename. Occupied files keep both names. Any I/O failure or cancellation after
publication starts reports the precise partial receipt, never success with
missing entries. Receipts retain created paths/identities for recovery.

### Tracked archive workers

`archive::jobs::start(id, ArchiveRequest)` returns an `ArchiveHandle` with
`snapshot`, `cancel`, `is_finished` and worker-only `wait`. `ArchiveProgress`
holds `id`, `phase`, `entries_seen`, `files_done`, `bytes_done`, optional
`bytes_total`, and an optional terminal `Result<ArchiveResult, ArchiveError>`.
Phases are Planned, Reading, Extracting, Creating, Publishing, Confirmed,
Cancelled and Failed. A result carries the ordinary journal `record` plus an
optional extraction receipt. App callers must count admitted archive handles
as active jobs for tab/window close and cancellation acknowledgement. Existing
synchronous APIs stay available for worker callers; library support alone is
not an assertion that frontend bindings are complete.

`ArchiveRequest::Extract` carries archive/destination/policy/password;
`Create` carries directory, byte-preserving names, destination, format and
password. Creation supports TarZstd, Zip and SevenZip through the sandbox helper. ZIP
password creation uses AES-256; password creation for the other formats is
explicitly unsupported by the current writer. Sources are enumerated through
held no-follow descriptors, bounded to 200,000 entries/32 MiB metadata/16 GiB
input, and revalidated before publication. Captured mtime/nanoseconds travel
with each member; TAR preserves nanoseconds, ZIP Unix seconds, and 7z 100 ns
precision. Missing times are not invented. Cancellation/deadline is checked
after the durable intent and publication callback, immediately before rename.
Regular files must supply exactly their admitted size and unchanged identity; links are stored, never followed.
The parent streams bounded frames; the helper sees no source path or writable
location except an exclusively owned output file and a private 256 MiB
tmpfs spool (required by the 7z writer). Spool exhaustion fails closed.
A completed writer is closed, its complete inventory checked, and the output fsynced before one
journaled atomic no-replace publication. Cancellation never deletes sources.
The ordinary result record has JobKind::Compress and the created file identity;
extracted is None. A partial publication error retains its precise receipt.
Passwords are moved into a
redacted secret type and transported only on helper stdin, never argv, env,
logs or files. Unsupported encryption modes fail explicitly. Multipart
archives are outside this contract.

### Archive writer date admission

Creation validates every admitted member timestamp before creating staging or
starting the writer/payload stream. `ArchiveError::UnsupportedTimestamp` carries
the selected format, relative byte-path and exact source seconds/nanoseconds.
No source date is clamped or discarded. Current supported ranges are inclusive:
TAR+Zstd seconds `i64::MIN+1..=i64::MAX`, normalized nanoseconds; ZIP seconds
`0..=2147483647`, normalized source nanoseconds with whole-second output; 7z
seconds `0..=1833029933770`, with nanoseconds at the final second limited to
`955161599` (100 ns output precision). The ZIP range is deliberately conservative
across signed/unsigned 32-bit timestamp readers. TAR's minimum integer and
negative 7z dates are excluded because the native path cannot preserve them.
The helper applies the same bounds before each native header. Complete output
timestamp comparison remains mandatory, including nanosecond precision.

Creation defines filename encoding per format: full PAX uses binary headers
to retain Unix byte names and link targets; ZIP retains its original byte names
and sets UTF-8 flags from the filename alone (opaque names stay unflagged).
Symlink target bytes are content and never determine ZIP's filename flag;
7z requires UTF-8 names and link targets for its UTF-16 representation. Invalid
7z encodings return `UnsupportedEncoding { format, member }` before staging or
payload. The codec's private process initializes its character locale before
native conversion; parent locale and parse-warning refusal remain unchanged.

### An owned new extraction folder

`ArchiveRequest::ExtractIntoNew` carries the same fields as Extract, but its
absolute destination must not exist and its parent must already exist. The
worker builds and validates the whole folder in private staging under that
parent, then durably records a root publication intent and publishes it with
one atomic no-replace rename. Password/decode failures leave the requested
folder absent. `ArchiveError::DestinationExists` never reuses another folder.
The success/partial receipt includes the root and every created descendant;
APP performs no mkdir before job admission or during polling.

### Durable archive admission and password outcomes

`archive::jobs::start_journalled(id, request, Journal)` preserves the existing
`start` signature and runs all journal I/O on its worker. It durably records
Planned before staging, an entry intent before each directory creation or
no-replace publication, committed identity receipts after each effect, and a
terminal state including any partial receipt. Compact append-only entry
updates avoid rewriting an ever-growing full job for every member. Journal
load folds these updates into their admitted job; an interrupted intent is
reported for inspection, never automatically replayed or deleted. Journal
paths preserve OS bytes while accepting legacy string-encoded paths.

`ArchiveError::PasswordRequired` and `IncorrectPassword` are typed helper
outcomes. App code must branch on these variants, never parse helper prose.
A missing password is detected from libarchive's encrypted-entry metadata;
a supplied password that fails the library's passphrase verification is
reported separately from corruption/unsupported-format errors. Passwords
remain confined to stdin and private decoder memory.

## 6.16 Bulk rename

Mockup C gives it a key of its own (`R`). It is the most dangerous ordinary
operation in a file manager: one mistake renames forty files at once, and
unlike a copy there is nothing left to compare against.

So the whole design is: **decide everything, show it, then do it.**

### A pattern, not a script

The user types a pattern with placeholders:

| Token | Becomes |
|---|---|
| `{n}` | a counter, from 1, zero-padded to the width of the largest number |
| `{name}` | the original name without its extension |
| `{ext}` | the original extension, without the dot |

`holiday-{n}.{ext}` over three JPEGs gives `holiday-1.jpg`, `holiday-2.jpg`,
`holiday-3.jpg`. Anything that is not a token is a literal, including braces
that do not form one — a file genuinely called `{n}` is possible and is left
alone.

There is no regular expression and no shell. A pattern language small enough
to explain in one table is a pattern language nobody can be surprised by.

### The preview is the feature

Nothing is renamed until the user has seen the full list of
`old name → new name`, **including the failures**. The plan is built before
a single file is touched, and the plan reports:

- every rename that would collide with an existing file
- every rename that would collide with *another rename in the same batch*
- every name the filesystem would reject (empty, `/`, NUL, `.`, `..`)
- every file whose name would not change at all

If any entry is refused, **nothing is renamed**. A partial bulk rename is
the worst outcome: the user cannot tell which half happened, and running it
again does something different. All or nothing.

### Ordering is the user's, not the disk's

Files are numbered in the order the user is looking at them — the current
sort — not in whatever order the filesystem returned. Numbering by inode
order would produce a sequence that matches nothing on screen.

### Undo

Bulk rename goes through the same journal as everything else, so Ctrl+Z puts
every name back. The undo entry records each old and new path; it is one
entry, not forty, because one Ctrl+Z should undo one user action.

### Two-phase execution

`a.txt → b.txt` and `b.txt → a.txt` in one batch is a legitimate swap, and
renaming them in sequence destroys one of them. Every rename therefore goes
to a unique temporary name first, then to its final name. A crash between
phases leaves recoverable temporary names rather than a lost file.

## 6.17 Open with…

Mockup B puts `o open with…` next to `enter open`. Enter uses the default
handler (or the neighbouring-media viewer, §6.18.1); this is for the other
times.

### Content is not a program because a mount supplies executable bits

Phone and non-Unix mounts can report ordinary files as executable (AFC
reports iPhone photographs as `0700`). Recognized media, documents and
archives open with the desktop handler regardless of those permission bits.
They are not offered as programs by Run. Known script/launcher/program
extensions still require deliberate Run, even without executable bits;
unknown files with executable bits do too, as do `.js`/`.ts` sources that
carry an executable bit (shebang scripts). Activation, recent files,
multi-file opening and Run share this classification, using only the name
and already available mode, without reading file contents on the UI thread.

### Activating a program asks; it does not refuse in the status line

Enter or a double-click on a program never runs it and never opens it in an
editor. `activate` returns `program` and the window opens the Run prompt,
which names the file and has Cancel focused, so Enter Enter still runs
nothing. `gust_core::open::program_state(path, mode, is_regular)` decides
which prompt:

Copy stays to a title and one line ("Only run programs you trust.").

- `Runnable` (Run would accept it): "Run <name>?" → Run.
- `NeedsPermission`: a regular file at an absolute path, with no x bit,
  that already looks like a program by name (`.AppImage`, `.sh`, `.run`…).
  Browsers save downloads without the x bit, so this is the usual state of
  a new AppImage. "Allow <name> to run?" → "Allow and run", which sets
  `u+x` on that path (undoable, Ctrl+Z) and then runs it. This runs on the same
  claimed permissions worker as the editor. The worker checks Run after the
  change; the GUI records the undo before launching and reporting token 0.
  A failed permission change never launches the program.
- `NotAProgram`: content keeps opening in its application. An extensionless
  file without the bit is indistinguishable from data and is never offered
  the permission.

The Run prompt captures its **originating model** and a single-use model token
at opening, never a row to resolve on acceptance. `run_prepare(row)` captures
the byte-exact path, escaped name and listing identity (dev, inode, size and
mtime) from cached metadata, and returns `{token, name, state}` or `{error}`.
`run_confirm(token, allow)` consumes that target on the original model. A
permission completion may reload/reorder the listing while the prompt is open;
this cannot redirect either chmod or launch. Missing metadata requires a fresh
listing, not a guessed target. Cancel discards the token.

Both Run variants use the claimed worker, which checks the captured identity
and regular-file kind before changing permissions or preparing launch argv,
and again after a permission change. Missing files and changed identity
stamps are refused; a concurrent chmod of the same file is allowed (mode/ctime are not
identity). These are snapshot checks, not an atomic executable-descriptor
launch guarantee. Paths and terminal arguments retain OS bytes, including the
working directory; display labels never become operation paths. No filesystem
check for prompt preparation or acceptance runs on the UI thread.

### The list comes from the desktop database, not from a command's output

`gio mime` prints "Default application for ..." in the system language, and
§3's rule about not scraping localized prompts applies just as much here.
The handler list is read from the freedesktop database directly:

1. `mimeinfo.cache` in each application directory maps a MIME type to the
   desktop entries that registered for it — a machine-readable index with
   no prose in it.
2. `mimeapps.list` carries the user's own additions and removals, which
   take precedence over the system cache. The default is the first installed,
   not-removed id under `[Default Applications]` in the mime-apps spec's
   lookup order: `<desktop>-mimeapps.list` then `mimeapps.list` in
   `$XDG_CONFIG_HOME`, `$XDG_CONFIG_DIRS`, then the `applications`
   directories. `[Added Associations]` never names a default. A removal
   drops the application for that type, default or not, when the
   association comes from the removing list's own directory or a lower one;
   an association from a higher directory (a list's explicit addition, or a
   desktop entry installed there) survives it.
3. Each candidate's `.desktop` file supplies the name to show and the
   command to run.

An entry with `NoDisplay=true` or `Hidden=true` is still a valid handler and
is still offered: those flags mean "do not show me in the applications menu",
not "never open a file with me". `imv` is `NoDisplay=true` on this system and
is exactly what a person wants for an image.

### Launching

The `Exec` line is parsed, not handed to a shell. Field codes are expanded
per the freedesktop spec — `%f`/`%F` become the path, `%u`/`%U` its
percent-encoded file URI, `%%` a percent sign, and `%i`/`%c`/`%k` and the
deprecated codes are dropped — and every remaining word becomes one argv
entry; a double-quoted argument (with `\"`, `` \` ``, `\$`, `\\` escapes) is
one word. A file called `; rm -rf ~` is one argument and nothing else, and
paths stay raw OS bytes, so a name that is not UTF-8 still opens.

`Terminal=true` entries are launched through a terminal, because an editor
with no terminal simply vanishes. That holds for a multi-file launch too, and
the terminal is the desktop's own (`xdg-terminal-exec`) before `$TERMINAL` or
a guess at an installed one. For terminal apps, cloud setup and opening a
terminal in a folder, a worker first checks `--print-id`, then the older
`--test` mode, against a private registry whose only entry runs `/bin/false`.
Older launchers can dispatch that entry when they ignore an option. Gust
uses the first mode that prints the expected entry ID or command to look
up the user's configured terminal. If neither mode is supported or the
configured lookup fails, Gust tries the next candidate. Once a terminal starts,
Gust reaps it without retrying the command.

### What it will not do

It will not run an arbitrary command the user types. That is a shell prompt
wearing a file manager's clothes, and Gust already refuses to execute a file
to find out what it is (§4). The list is applications the system says can
open this type, plus nothing.

## 6.18 Opening several files at once

§9's Interop list asks for "multi-file open", and it is not the same thing as
opening one file several times.

Select five photographs, press Enter, and the right outcome is **one image
viewer showing five images** — you can move between them. Five separate
viewers, each holding one photograph, is five windows to close and no way to
flip through them.

Starting a desktop opener only submits the request. The file list and Recent
leave success unannounced. If the opener reports a launch failure, the window
names the file, gives the reported reason and points to Open with…. An empty
Open with menu cannot establish why the desktop failed to open the file.
For selected documents of different types, Gust submits each file separately.
If a submission fails, the warning gives the reason and accounts for how many
requests reached an opener. A later launch failure still names its file.

### One launch, many arguments

The handler's `Exec` line says which it can take:

| Field code | Meaning | Gust does |
|---|---|---|
| `%F` or `%U` | accepts a list | one launch, every path appended |
| `%f` or `%u` | one file per invocation | one launch **per file** |
| neither | unknown | one launch per file, conservatively |

The distinction is in the freedesktop spec and is exactly the information
needed. `imv %F` takes them all; `xournalpp-wrapper %f` does not, and
launching it once with five arguments would open the first and silently drop
the rest — which is worse than five windows, because the files look opened.

### The bounds

At most 50 files in one activation. Past that the question is no longer
"open these" but "did you mean to", and a hundred viewer windows is a
denial of service the user performed on themselves. The refusal says the
number and suggests opening fewer.

Everything in the selection must be openable: a folder among the selected
files makes the whole action a navigation question rather than an open, so
Enter on a mixed selection opens only the cursor row, as it always did.

Executables are refused exactly as they are for a single file (§4). Nothing
about selecting several files makes running one of them safer.

### 6.18.1 Browsing neighbouring media

Activating a regular image, audio or video file opens one `mpv` window with
the visible media rows in their current display order, starting at the
activated row. The playlist is a snapshot: filtering and hidden-file settings
apply, and folders, programs and other documents are skipped. Left / Right
select the previous / next file and stop at either end; Up / Down zoom in /
out, Shift+Left / Right seek five seconds, Space pauses, Escape closes.
Images stay up until the user navigates; completed audio/video stays open too.
Finishing a clip does not pause playback of the next file.

The model builds this snapshot from names and cached entry kinds only.
On a worker, Gust streams a file-URI M3U playlist to mpv's stdin, avoiding
argv size limits and preserving raw names, including newlines. Keyboard
bindings apply to this player process only. A media file opened from search or
Recent, and a selection of nothing but media, use the same viewer with just
those files. Non-media, a selection that includes any, and explicit Open with…
retain their desktop handlers. If mpv is absent, the files asked for open with
their desktop handlers. Launch errors return to the
owning model; no system file associations are changed.

The viewer floats over the tiled windows, centred, as large as the first file
between 40% and 80% of the screen, and keeps that frame while browsing. Its app
id is `gust-media`; each launch makes sure the running Hyprland has a float rule
for it (`hyprctl eval`), so no configuration file is touched. Elsewhere it opens
as any other window.

The viewer draws with OpenGL and falls back to Vulkan (`--gpu-api`). mpv's own
first choice is Vulkan, which on NVIDIA cards can fail to allocate the small
part of card memory the CPU reaches directly when other programs have filled
it. mpv does not treat that as a failure: the window opens and stays empty.
With OpenGL, HDR video is expected to appear in SDR colours; a user who wants
Vulkan back sets `gpu-context=waylandvk` in mpv.conf (`gpu-api` has no effect
here, because Gust's option wins).

Every program started for the user — an application, an opener, the media
player, a terminal, a custom action, Run — is built through
`gust_core::childenv::for_user_app(&mut Command)`. Gust sets variables for
its own window before Qt starts (`QT_QUICK_BACKEND=software`,
`QT_FORCE_STDERR_LOGGING`, `QT_ASSUME_STDERR_HAS_CONSOLE`) only through
`childenv::set_for_gust`, which records the user's value; `for_user_app`
restores that value or removes the variable, and drops the window-only
instructions (`GUST_SELECT`, `GUST_HANDOFF`, `GUST_READY_FILE`,
`GUST_CHOOSER*`, `GUST_ADMIN*`). Nothing else is touched, and Gust's own
helpers and re-execs do not use it.

## 6.19 The clipboard other applications can see

§9's Interop list asks for "current clipboard offers", and §10 records that
native Qt/GTK clipboard exchange was qualified during the plan's own
prototyping. Gust's clipboard was internal: Ctrl+C then paste into another
file manager did nothing, and a copy made elsewhere could not be pasted into
Gust. That is not a clipboard, it is a variable.

### What goes on the clipboard

Three representations of the same copy, because different desktops read
different ones:

| Target | Content | Read by |
|---|---|---|
| `x-special/gnome-copied-files` | `copy\nfile:///a\nfile:///b` | Nautilus, Nemo, Thunar, most GTK |
| `text/uri-list` | `file:///a\r\nfile:///b` | Qt/KDE, browsers, drag targets |
| `text/plain` | the paths, one per line | terminals, editors, anything |

The first line of the GNOME format is the verb — `copy` or `cut` — which is
how a cut survives the trip to another application. A paste target that
reads only `text/uri-list` gets a copy, because there is nowhere in that
format to say otherwise, and silently moving somebody's files because the
format could not express "cut" would be the worst possible default.

### Reading what others put there

Ctrl+V looks for the same three, in that order. A file manager's cut is
honoured as a move; a browser's `text/uri-list` is a copy; plain text is
tried as paths and ignored if they do not exist. Nothing is executed and no
URI scheme other than `file://` is accepted — a `http://` URI on the
clipboard is not something to paste into a folder.

File Paste reads the desktop on a worker, never while blocking Qt's event
loop: Qt may itself own and serve a newer text offer. Each file-clipboard
read has a shared two-second subprocess budget and a 512 KiB payload cap.
Missing, empty, non-file or failed reads in a Wayland session grant no
authority to revive a remembered Copy or Cut. Internal-only Paste is allowed
only when there is no Wayland session; failed sharing in an active session
must not promise an internal fallback. A new Copy/Cut, clipboard clear,
navigation, cancellation or another admitted transfer fences out delayed
clipboard results. Completion is delivered to the originating model, not
whichever tab happens to be active, and normal Copy/Move/conflict/Undo still
uses the existing transfer funnel. File Paste and Paste-into-folder keep
their existing image-fallback distinction.

Within one process, clipboard replacement is a shared generation across
every tab/model, captured before starting a read and checked again before
admission. Copy, Cut, Copy path and clearing an offer invalidate older reads,
even in another model. This generation does not claim to version clipboard
writers in other processes. Every transfer launch, including Duplicate's
direct launch, retires its model's pending read; Escape still targets an
already running job rather than an older read.

A window presents one conflict owner at a time. A delayed completion from
another model waits its turn rather than replacing that owner's question or
answer/cancel route. The apply-to-all choice starts unchecked for each new
transfer. Advancing the queue occurs only after the previous dialog has
fully closed, and vanished/cancelled owners cannot be answered.

### Why a helper process

Qt's clipboard is owned by the GUI thread and a Wayland clipboard offer must
outlive the moment it is made. `wl-copy` already does exactly this, holds
the offer for as long as it is needed, and is what the rest of the desktop
uses. Gust shells out to it with the data on **stdin**, never in argv: a
file list can be long and a file name can contain anything.

Without a Wayland session, the internal clipboard works within Gust and the
status line names that limited scope. In a Wayland session, a sharing failure
is reported as a failure rather than retaining a cut that could outlive a
newer desktop offer.

## 6.20 Dragging a tab

The plan asks for two gestures: drag a tab to a left or right drop target to
split, and drag one outside the window to detach it into a normal window
Hyprland can tile.

### Splitting

Dragging a tab over the left or right third of the pane area shows a drop
target and, on release, moves that tab into that pane — opening the second
pane if there is only one. It sets `tabList`'s `pane` field for the DRAGGED
tab directly. It deliberately does not call `splitPane()`: that moves the
*active* tab, which is right for `:split` and wrong here — the drop already
names the tab to move, and going through `splitPane()` first sent two tabs to
the right and left the left pane empty.

Dropping a tab into the pane it already belongs to does nothing, and says
nothing, because nothing happened.

### Detaching

Dragging a tab outside the window opens **a new Gust process** at that tab's
location with everything the tab had — back history, selection, cursor,
hidden-files state and view — passed in a private one-use handoff file. The
tab here closes only when the new window reports it is on screen; if the new
process dies or does not appear within 20 s, the tab stays and the reason is
shown.

A new process, not a new `Window` in this one, for a reason the plan states
directly: the detached window must be "a normal window that Hyprland can
tile". A second Qt window inside one process shares that process's fate —
one crash takes both, one stuck mount freezes both — and Gust's whole
remote design is built on the opposite assumption (§6.12). Two processes
also means the window manager sees two independent clients, which is what
tiling expects.

**A tab with a running job does not detach.** The job belongs to the process
that started it; handing its location to a new process would leave the
transfer running in the old one with nothing on screen to represent it. The
drag is refused with the reason, exactly as closing such a tab is (§6.6).

The last tab does not detach either: detaching it would close the window it
came from, which is a window-close gesture wearing a tab-drag costume.

### What the gesture must not do

A drag that starts on a tab and ends somewhere meaningless — the header, the
sidebar, off the bottom — puts the tab back. A file manager that loses a tab
because a drag ended in the wrong place is a file manager people stop
dragging tabs in.

The threshold is the same as the file-list drag: a few pixels of movement
before anything is considered a drag at all, so a slightly imprecise click
is still a click.

## 6.21 File icons and emblems

Gust draws its own file icons in the theme's colours instead of loading an
icon theme (D51, D99), so they follow every theme and need no icon pack.

- **Folders** are solid: a back with a tab, sheets of paper and a front. In
  Grid the papers rise a little while the folder is pointed at or chosen
  (`FileIcon.open`). Desktop, Documents, Downloads, Music, Videos, Templates
  and Public (from `user-dirs.dirs`) have a palette colour of their own;
  every other folder is the accent. A colour never comes from a folder's
  name, so renaming a folder cannot change it. The front carries a symbol: a
  special folder's own, one for a well-known name anywhere (`named_folder`:
  Projects, Games, Recipes, Travel…), else a plain folder.
- **A folder of pictures** (at least half of its files) shows its first one
  by name where the paper would be, as a sandboxed thumbnail. `start_faces`
  counts the folders on screen and finds that picture on a worker
  (`dirsize::children`, one level, never across a mount or a share).
- **Files** are a shaded page with a folded corner in the family's colour and
  the family's symbol. PDFs and spreadsheets have their own symbol and
  colour. A family with no symbol prints the extension (`BLEND`) instead.
- Symbols come from Gust's own icon font (§6.32), never from a desktop font.
- **Families** (`icons::family_of`): code `ok`, data `cyan`, plain text
  and documents `blue`, images and video `magenta`, audio
  `orange`, archives `warn`, programs `danger`, fonts and anything
  else `dark_foreground`. A MIME type's family comes from shared-mime-info's
  own generic icon, its media type and a short fix list (`FAMILY_FIXES`), so
  new types sort themselves with no per-extension list to keep.
- **The label** (`icons::label_for`) is the last extension, lowercase ASCII
  letters and digits, five characters at most; `.tar.*` says `tar`,
  `.AppImage` says `app`.
- **Drawn with QtQuick.Shapes** (`ui/FileIcon.qml`): a few filled polygons and
  a glyph, no image files. Every colour is a token, so a theme switch restyles icons
  with the window and the 22-theme screenshot matrix covers them.
  Icons must respect ancestor clipping, visibility and opacity when views
  scroll or reuse delegates. Qt Quick's software Shape render nodes can paint
  outside an empty clip, including after the view is hidden; layering those
  nodes also loses content at HiDPI. On that backend only, the same polygons
  are drawn into an icon-sized Canvas image, with labels kept as ordinary
  Text items. This uses normal image clipping and opacity without depending
  on software Shape or layer projection behavior. The GPU backend keeps its
  direct Shape rendering; renderer selection and preferences are unchanged.
- **The UI thread never reads files.** `gust_core::icons::Looks` (the MIME
  database: `globs2` and `generic-icons` from every `mime` data dir, plus
  `user-dirs.dirs`) is built on a worker (`gust-icons`). `key_for(name, kind,
  meta, path)` is pure and runs in `data()`; `Looks::look(key)` is a lookup in
  memory. Before the worker finishes, files are labelled pages without a
  family colour; `icons_rev` then re-resolves the bindings.
- **What decides the look**: `d:<path>` folder, `f[x][z]:<name>` file (MIME by
  the longest glob suffix; executable with no type → program), `broken`,
  `special`. A link to a folder looks like a folder; the link is an emblem.
  Nothing is sniffed and nothing is executed.
- **Emblems** (`icons::emblems_for`), square badges on the icon's corner in
  Grid and bare glyphs after the name in Rows: `unreadable` / `readonly`
  from the mode bits against the process's uid and groups (no `access()` per
  row), `mount` for a mount point (`statx` `STATX_ATTR_MOUNT_ROOT` with
  `AT_NO_AUTOMOUNT`, so listing never triggers an autofs mount, and bind
  mounts count), `link` or `broken-link` for a symlink.
- Thumbnails still replace the icon in Grid when a sandboxed one exists.
- QA reads the looks through the `icons` field of the state dump
  (`look` = `shape\tfamily\tlabel\tglyph`), qa §31.

## 6.22 Wheel and keyboard ownership

- **Paging.** Page Up and Page Down use the active viewport's whole visible
  rows, with one row of overlap where possible. Grid moves by whole lines of
  tiles. Shift extends the selection using the same destination.
- **Wheel.** Every scrolling list uses `WheelScroll`: three theme rows per
  notch, independent of viewport height, including fractional high-resolution
  wheel deltas. Angle-based movement accumulates into a short eased transition
  (two thirds of `animFast`), preserving distance during a free spin. Reversing
  discards the pending movement in the old direction. External scrolling,
  dragging, or layout changes stop the transition so navigation owns its
  position. Touchpad/continuous gesture pixel deltas use GTK's 2.5 surface-unit
  conversion, matching the scrolling containers used by Omarchy's Nautilus.
  Hyprland applies the user's scroll factor before delivery; Gust does not
  read, invert, or override that setting. Gesture movement stays immediate,
  including momentum events. Frames rounded to zero pixels never fall back
  to angular wheel movement, and begin/end frames stop pending wheel travel.
  Horizontal-only gestures do not move the vertical list. The conversion follows
  GTK's `MAGIC_SCROLL_FACTOR` in `gtk/gtkscrolledwindow.c` and its Wayland surface
  events (`gdk/wayland/gdkseat-wayland.c`), as of GTK 4.24.1;
  mouse wheels use angular rotation even when Wayland also supplies pixels
  and Qt labels the device as a touchpad. Gesture phases distinguish the two.
  Modified wheels are left alone. No additional wheel inertia or acceleration
  is added.
- **Keyboard.** One item, `listFocus` in Main.qml, owns the file-list keys.
  Views set `keyNavigationEnabled: false` and nothing in a view calls
  `forceActiveFocus()` on itself; a click on a row or on empty space reports
  `selectionTouched`, and the window refocuses `listFocus`. The rubber band
  used to focus its view, which left the arrow keys dead after a click on
  empty space in Grid until something else moved focus.
- **Sort button.** The toolbar shows the active order ("Name ▲") and opens a
  menu: Name, Kind, Size, Date modified, then Ascending / Descending.
  `set_sort_to(field, ascending)` sets it exactly; the Rows headers keep
  `set_sort(field)`, which flips direction on the active column. Both are
  remembered per folder (D31).

## 6.23 Personal places

### Folder suggestions in `:` and Ctrl+L

Folder lookup ranks the active computer/connection before other places, then
uses the existing fuzzy name/source ranking within each group. Rows identify
their computer or connection; remote display paths are relative to its mount.
The navigation payload remains the actual path, never the displayed label.
Candidates include bookmarks, recent/zoxide folders, connected mount roots and
a bounded process-local cache of folders already listed. Opening the palette
does not connect, stat a remote candidate or recursively crawl any connection.
Local candidate validation stays on a worker; `jump::gather_with` accepts the
caller's admission predicate so mounted remote candidates need no stat.
Results from a previous folder or superseded preparation are discarded. Tab
on a suggestion enters its actual path; explicit completion on a remote path
uses a worker-side responsiveness probe. No folder cache is written to disk.

### Home destinations

Home and its sidebar destinations come from the process's configured `HOME`,
not from the folder passed on the command line or a remote mount path. The
model publishes that fixed root as `home_path`; populating the sidebar reads
only this property and performs no filesystem work. Navigating, switching
panes or opening another tab must not redefine a person's Home.

The existing Documents/Downloads/Pictures/Videos/Music defaults remain children
of that root. Reading customized XDG user directories is separate work; do not
claim it is implemented. If HOME is absent, do not invent places from the
current folder. A nested HOME fixture and a real sidebar click are required
regressions, since a two-component `/tmp/fixture` masks the former path guess.

## 6.24 Merging folders

Pasting or dropping a folder onto a folder of the same name offers **Merge**
beside Skip, Replace and Keep both, but only when both are real directories
(never a symlink to one, which would merge into wherever it points).

Merge never overwrites anything, so it needs no second question:

- An entry missing at the destination is copied (or moved) in, whole.
- A folder present on both sides is entered and merged the same way.
- A file whose bytes are identical on both sides (a symlink: identical
  target) is left as it is: "already there".
- Anything else with a taken name lands beside it under a free
  "name (copy)" name, which is checked against the names this merge is
  about to create too, so two of its own items never collide.

The whole plan is made before a byte is written, and each placed item goes
through the ordinary copy/move engine (staging, claims, no-clobber
publication). A move removes source folders only once they are empty; an
"already there" file stays in the source, and the summary says so.

One Undo takes back the whole merge. Each placed item is a journal entry, so
Undo removes exactly what the merge created (after the usual identity
check) or moves each item back; the destination's own files are never
touched. For a move, the source folders it emptied and removed are listed
in `removed_empty_dirs` and recreated, shallowest first, before anything is
moved back.

## 6.25 Colour tags

Seven colours (Red, Orange, Yellow, Green, Blue, Purple, Gray), stored in the
`user.xdg.tags` extended attribute as a comma-separated list — the same place
Dolphin and Flea keep them, so a file tagged in one shows in the others. A
name Gust does not know (a Dolphin word tag) is kept, in its place, whenever
Gust writes the list back.

- Alt+1…7 toggles a colour on the selection (else the cursor row); over a
  mixed selection it turns the colour on for all, then off for all. Alt+0
  removes the colours. The row menu has Tag… with the same choices, and the
  palette has one line per colour.
- Reading is one `lgetxattr` per row in the metadata pass, on a worker,
  never following a link. Rows show small dots after the name; the grid
  shows them on the tile's corner. Colours come from the Omarchy theme.
- Setting is refused on a network folder (it would block the UI thread on a
  stalled server). Links cannot carry user attributes on Linux and say so.
- One Ctrl+Z puts every file's exact previous value back (absent included),
  only on the same object (dev + inode) whose tags were not changed since.
- A copy carries its tags (on the staged file, before it has its name),
  same disk or another; a destination that cannot hold them still gets the
  bytes and says nothing.

## 6.26 Permissions editor

Permissions… opens a native card, not a typed mode. Three audience rows
(owner, group, other users) by three columns: Read / Edit / Run for files,
List files / Add or remove / Access for folders, Read / Change / Run / Access
for files and folders together. No octal or symbolic text is shown or
accepted.

Bridge contract (APP over `gust_ops::attrs`):

- `permissions_load() -> QString` captures `target_paths()` in memory,
  starts a `gust-perms` worker and returns "" or why not. The worker reads
  each target with `attrs::read_modes` (no-follow `lstat`; links and vanished
  names are counted, never followed), plus `/etc/passwd`, `/etc/group`, the
  effective uid and the process's groups. It emits
  `permissions_ready(token, json)`; a newer load supersedes an older one.
- The JSON is facts only. When nothing can be changed it is
  `{ok: false, token, error}`. Otherwise `ok: true`, `token`, `total`
  (targets read), `files`, `dirs`, `links` (left out), `missing` (left out,
  with why), `name` (single target only, else null), `place` (the shared
  folder as shown, else ""), `owner {same, name, you}`,
  `group {same, name, member}`, `owned` (targets the viewer may change),
  `special` (targets with setuid/setgid/sticky) and `bits`: nine counts of
  targets that have each rwx bit, owner-read first.
- Names come only from the user databases. A uid or gid they do not list is
  `name: null`, never invented: the owner row then reads "Owner · An account
  not named on this computer" and the group row "A group not named on this
  computer". Owners or groups that differ across the targets read "Each
  item's own owner" / "Each item's own group"; the viewer's own items read
  "You", with the account name when it is listed.
- `permissions_apply(token, add, remove) -> QString` applies
  `ModeSpec::Change { add, remove }` to exactly the paths captured for that
  token, on a worker; "" when started, else why not (out of date, already
  applying, bad masks). Only bits the user explicitly changed are in the
  masks, so each file keeps every bit nobody touched (a mixed bit stays
  mixed) and its special bits. Masks outside 0o777 or overlapping refuse.
  The result arrives as `permissions_done(token, error, message, partial)`:
  `error` is why nothing changed (every target refused), else ""; `message`
  is the status-line sentence ("Permissions changed on N items … · Ctrl+Z
  puts them back"); `partial` is true when some targets were refused. It
  uses the existing `set_modes` outcome, `last_modes` undo (dev+inode+mtime
  and mode checks) and Ctrl+Z wording. A worker panic reports an `error`
  saying some items may already have changed without an undo.
- `permissions_running() -> bool` is true from an accepted apply until its
  outcome, `last_modes` undo and `permissions_done` have all been handled on
  the GUI thread; a failed worker start releases the claim. `set_modes` has no
  cancel, so closing the window or the tab that started it waits, like
  archive work ("Close when finished"); only the existing explicit "Close
  without waiting" may quit sooner, and it says permissions may be left
  part-way with no undo. `work_on_place` answers `"permissions"` while the
  change touches that place, and disconnect is refused until it finishes.

Card behaviour: a mixed bit shows a partial checkbox and cycles mixed → on
→ off → mixed. Apply changes is disabled until something differs; Escape and
Cancel close without writing. A folder change applies to that folder only,
never its contents. Links are left out and said to be; targets owned by
someone else are listed as ones the system will refuse; a load failure or
an all-refused apply stays in the card as text, recoverable by Cancel. On
success the card closes and the hint strip shows `message` ahead of the
selection count it is about, until the selection, the message or the
folder changes; a partial result is an alert. In a small or zoomed window
the choices scroll and their columns narrow and wrap; Cancel and Apply
stay pinned below them, and the focused box is scrolled into view.

## 6.27 Other apps' Open and Save dialogs

`gust --portal` answers `org.freedesktop.impl.portal.FileChooser`. Every call
starts one window in chooser mode and waits for it on its own thread. A chooser
is a dialog: it floats, it is sized like one, and it answers exactly what it
was asked.

### What the window receives

| Variable | Meaning |
|---|---|
| `GUST_CHOOSER` | `open`, `open-many`, `open-folder`, `save`, `save-many` |
| `GUST_CHOOSER_TITLE` | the app's title |
| `GUST_CHOOSER_SHOW_HIDDEN` | optional boolean `show_hidden` request, encoded as `true` or `false`. Overrides the saved initial visibility for this chooser only. |
| `GUST_CHOOSER_ACCEPT` | the app's button label, mnemonics removed; unset when it sent none |
| `GUST_CHOOSER_NAME` | suggested name (`save`) |
| `GUST_CHOOSER_FILES` | path of a private file of NUL-separated names, raw bytes (`save-many`) |
| `GUST_CHOOSER_FILTERS` | JSON `{"current":n,"filters":[{"name":..,"globs":[..]}]}`; unset when there are none |
| `GUST_CHOOSER_RESULT` | private result file: NUL-separated absolute paths, then `filter:<n>` when there are filters |

The service expands MIME rules to globs through `shared-mime-info`'s `globs2`
before it starts the window, so the window never reads files to filter rows.
It matches the preferred filter by its full original name and rule list. If
the retained entries have no exact match, the preferred filter gets its own
slot within the same limits.

The window writes and syncs a private sibling file, then renames it to the
result path. Every record ends in NUL. A complete answer contains one or more
absolute paths and, when filters were offered, one final valid filter index.
Malformed answers return code 2 with no results. A committed answer survives
a later window error. A normal exit without a result file returns code 1.

### The rules

- **The highlighted row never decides.** The cursor is where the keyboard is,
  not a choice. `open-folder` returns the one selected folder, otherwise the
  folder on screen. A plain click selects in `open-folder`, because a click
  is a choice and a cursor is not. The primary button always names what it
  will return. Search results are the exception: the words typed put the
  cursor there, so the highlighted folder is the answer, and with no folder
  highlighted there is none. The folder that was searched is never returned.
- **A folder made here is the choice.** `open-folder` selects it; `save` and
  `save-many` open it, as does `open-folder` when the list would not show it
  (hidden, filtered, or search results on screen). `folder_made` reports it.
  Ctrl+Return before that waits for it, and is dropped if the user goes
  elsewhere first. New folder is a button in these three modes.
- **Search everywhere works here** (§6.31), limited to folders, or for `open`
  to folders and files the current filter shows. Enter goes to a result; a
  file is shown in its folder, never opened. Ctrl+Return or the row's button
  answers with it when it is what the dialog asked for, and otherwise goes
  there. A result that was not on screen when the key was pressed is not an
  answer: the user presses again. While names are still being read, the
  highlight stays on its row even when better ones arrive above it, and goes
  away if that row does. Links are
  offered in every dialog and looked at when chosen, on the worker.
- **Replacing a file is asked about.** `save` and `save-many` check their
  targets on a worker (`chooser_check`, the UI thread never stats), and any
  existing target opens a confirmation with Cancel as the focused default. A
  name that is an existing folder opens that folder; nothing is returned.
- **Nothing is written here.** The app writes the file after Gust answers, so
  there is no undo journal entry; the confirmation is the safety.
- **The app learns the file type.** The answer's `current_filter` is the filter
  showing at accept, exactly as the app sent it, so an export picks its format.
- **Only the newest question gets an answer.** A check that returns after
  another overlay took over answers nothing, and the user presses Save again.
- **Filters hide files, never folders.** Links stay in a listing, because a
  link may be a folder; search results match by file name. Matching ignores
  ASCII case.
  The filter set is per process, because a chooser is one window. Selected globs
  travel with each background projection request and displayed frame (§2.2), including
  Find results. Changing file type queues a new projection; acceptance waits
  for its publication and pending selection, so a hidden file cannot become
  the answer or be returned with a different filter. Reconciliation and matching
  stay on the cancellable CPU worker. A new load invalidates outstanding Save
  checks before the displayed location changes.
- **Ctrl+Return accepts in every mode.** Return keeps its usual meaning.
- **The app can cancel.** `Request.Close` on the call's handle ends that window
  and answers code 2, and only the bus name that made the call may send it. A
  handle already in use by the same sender answers code 2 with no window.
  Disconnecting cancels only that sender's requests. The service reaps closed
  windows and discards late results even if a caller reuses the handle.
  MIME expansion, names-file preparation and the single read of paths and filter
  run on workers so another request can still be closed during filesystem I/O.
- **A window that cannot start is not a cancel.** A failed spawn, or an exit
  with an error and nothing picked, answers code 2, not 1.
- **An app's request is bounded.** Globs, filters and labels have limits, and
  the filter list is cut down rather than failing to fit one environment string.
- **Names stay bytes.** `SaveFiles` names reach the answer byte for byte. A
  name that cannot be used, or two that land on one target, refuse the call,
  because the answer must match the names one to one.
- **Links to folders are folders**, from the listing's `link_dir`. Until a
  link's target is read nothing is decided about it. Entering a row only ever
  navigates: a link that stopped being a folder shows why, and nothing launches.
- **The Save field holds exact names.** A name it cannot hold unchanged is not
  offered, and the name being checked does not change during the check.
- **A stalled mount cannot pile up workers.** A check stops at its next target
  once it is stale or forgotten, and at most four run; beyond that the dialog
  says so.

### The dialog

A chooser is 875x600 unless a compositor rule sizes it, and reads as a dialog,
not a file manager with a bar added:

- `ChooserBar` on top: Cancel, the app's title, and the primary button. Cancel
  never moves, and a long name elides inside the button.
- `ChooserFooter` under the list, only when there is something to hold: the
  Save name, how many files a `save-many` places, the file type.
- The strip at the bottom lists the dialog's keys, not the file manager's.
- Tabs, panes, Settings, Recent, Trash and anything that launches a file are
  gone, from menus and shortcuts as well as from sight. A dialog never starts
  a program, and never saves the session of the window it is not.
- Ctrl+Return is a window shortcut. Under an overlay it is used up and does
  nothing, because a focused button would otherwise take it as Return; the
  rename card alone keeps it, for its own apply.

A Save's answer is bound to the name and folder that were checked: leaving the
folder drops the check, and a name field is read-only while one is out.

### Floating

A chooser window's Wayland app id is `gust-chooser`, never `gust`, so a rule can
tell a dialog from a file manager window. `gust --file-dialogs on` adds one
marked block to `~/.config/hypr/windows.lua`, which puts that id in Omarchy's
own `floating-window` treatment and pins it so it can stack above a pinned
caller. Enabling updates an unmodified older rule in place. `off` removes
the marked block, including any newline the new block inserted solely to
separate itself from the preceding text. Without the configuration file the
dialog tiles like any other window.

### Deliberately not built

- `choices` (app-defined extra controls).
- `parent_window`: Qt has no public way to use an xdg-foreign handle, so a
  chooser is centred by the rule, not attached to its app.

## 6.28 Agent tools (`gust --mcp`)

`gust --mcp` is a headless Model Context Protocol server on stdin/stdout,
handled before any Qt object exists (crate `gust-agent`). It serves revision
2026-07-28 statelessly (each request carries its version and client
capabilities in `_meta`; `server/discover` answers first) and the
`initialize` handshake of 2025-11-25 and 2025-06-18 for older clients.
stdout carries protocol messages only; the server exits when stdin closes.
Install: `claude mcp add --scope user gust -- gust --mcp`.

Three tools: `list_devices`, `list_device_folders`, `send_files`. A device is
one way to reach one thing: a phone on USB (`apple:<udid>`,
`android:<serial>`), a removable drive (`drive:<kernel name>`), or a Taildrop
receiver (`taildrop:<address>`). Ids are matched against a fresh local scan
and never turned into an address or URI. The same iPad on USB and on the
tailnet is two devices; Gust does not guess that they are one. Cameras are
not offered: they do not receive files.

- **Listing contacts nothing.** It reads sysfs, the udev database, `gio
  mount -li`, `lsblk` and the Tailscale daemon's target list. A call that
  names a device is the explicit action §6.4 and §6.13.1 require: only then
  is it mounted or sent to. Waiting for Trust or unlock is bounded by the
  call's `wait_seconds` and reported once as progress, in §6.13.1's words.
- **Sending is a copy and nothing else.** One regular file at a time goes
  through the engine's `copy_admitted_file` (staged, published without
  replacement, never recursive). A taken name gets
  Gust's "(copy)" name, or is skipped; the engine itself runs with Ask, so
  a name taken later is a conflict, never a replacement or a fake copy.
  FAT names and the 4 GB limit follow `gust_ops::fat`. There is no move, replace,
  merge, delete or eject, and no argument that could ask for one.
- **A failure is an error.** Any failed or uncertain file makes the call
  `isError`; its `details` still list what arrived, so nothing is sent twice
  blindly. Taildrop cannot tell whether a refused file partly arrived and
  says `delivery_uncertain`.
- **Sources** are at most 64 regular files, in the home folder, a removable
  drive mounted for this user, or the temporary folder; never a hidden path
  component, never through a symbolic link, never on a FUSE or network
  mount (§6.4.3 admission). One refused source refuses the whole call before
  any device is touched. For each file, everything that touches the
  device (the folder, the name clash) comes first; then the file is
  admitted again as the same dev+inode; then the engine requires its own
  first look at the name to be that dev+inode, opens it without following
  links, refuses anything but a regular file and checks that what it opened
  is what it saw. The bytes copied are those of the admitted file, whatever
  happens to the name meanwhile. This is a
  guardrail against a prompt-injected request, not a boundary: the agent
  already has a shell.
- **Folders** on a device are relative, beneath the open device, resolved
  without following links, and must already exist. A listing reads the
  descriptor that was checked, never the path again. Phones need one: an
  iPhone or iPad accepts files only in an app's shared folder (`afc://…:3/`).
- **No secret crosses the protocol.** A locked encrypted drive is refused
  with "unlock it in Gust"; an unlocked one is mounted through its unlocked
  contents (`Device::mount_target`), never the container.
- **Every call has a cancel token**, set by `notifications/cancelled` or by
  stdin closing. One thread writes stdout and drops a cancelled call's
  messages before writing them (one already being written was already
  sent), so a client that stops reading stdout never stops the server from
  reading stdin or seeing it close; progress is dropped, not queued, past a
  small backlog. At most 8 MiB of answers may wait: a client that keeps
  asking without reading ends the session rather than growing it or losing
  an answer it is owed. A call stays cancellable until its answer is written or
  dropped, even when that answer is waiting behind a full stdout. One send
  runs at a time, four calls at most; a call stops counting once it is
  cancelled or its work is done. A
  worker blocked in the kernel on a stalled phone cannot be interrupted
  (§6.4.3) and stays blocked, but it holds no slot and will never write.
- **Results say where the file is and what the person must still do.**
  Nothing sent from a computer enters the iOS Photos library by itself: USB
  reaches one app's shared folder, and Taildrop reaches Files › Tailscale
  after a tap on the notification, from where Share › Save adds it to Photos.

**USB transfer progress.** The copy engine reports writing and device
verification as separate phases. For a GVfs send the agent reserves half
of each file's progress for possible readback, announces verification
before the first read and advances to the file boundary only on confirmation.
MCP progress remains strictly increasing across files. The final result
alone determines which files arrived.

**USB transfer confirmation.** Retain the admitted device folder descriptor
throughout a send. Each file must still target the same directory by device
and inode, including after publication. `copy_admitted_file` verifies the
published regular file and length before reporting bytes. For agent sends
through GVfs, a write stream can finalize its length on close. A rename can
also create a different object. If final identity changes, require a stable
regular file of the expected length and a cancellable SHA-256 readback
matching the bytes copied. This exception never applies to moves or Undo.
An ambiguous error identified by `gust_ops::engine::delivery_uncertain`, or a
lost destination after publication, sets `delivery_uncertain` and asks the
caller to check the device before retrying. Never adopt a replacement folder
mid-batch. The original source is always retained.

**Known limit: publication on MTP may not be atomic.** The engine stages
and renames, but gvfsd-fuse turns a rename into `g_file_move`, which on an
MTP device without MoveObject falls back to copy-then-delete. A disconnect
then can leave a partial file under its final name. This affects every
Gust copy to an Android phone. Checking a published length cannot prove
durability after disconnect or repair a partial file left by the device.

Proven with stand-ins over real pipes (`crates/agent/tests/mcp.rs`: a fake
sysfs/udev tree, a `gio` that speaks the Trust protocol, `lsblk` and
`tailscale` scripts). Transfers to a physical phone remain unqualified.

## 6.29 Grid layout

A folder holding both kinds shows **Folders**, then **Files**, each under a
heading with its count: folders as large drawings with their name and how many
items they hold, files as smaller tiles with a two-line name. Every section has
its heading. *Folders, then a list* (`mixed`) draws the files as lines instead. A folder whose files are all pictures (three or more) shows them as
a **mosaic**: blocks of ten filling five columns by three lines, one large and
two wide, side by side where the window is wide enough. The last few have
patterns of their own, so no hole is left. A picture's name shows while it is
pointed at, chosen or under the cursor.

- **The model says what the rows are.** `lead_dirs` is the number of folders
  before the first file, or -1 when they mix (folders-first off, a reversed
  folder sort, search results); then Grid is one plain run of tiles in the
  model's order. `all_pictures` asks for the mosaic. Both are read off the
  finished order on the projection worker (`projection::Shape`), by name.
- **Row order never changes.** Tiles go left to right, top to bottom, in the
  model's order, so selection ranges, type-ahead and the cursor mean the same
  as in Rows.
- **`ui/TileLayout.qml` is the only place that knows where a tile is.** It is
  arithmetic over the counts and the width: `rect`, `indexAt`, `range`,
  `step`, `page` and `rangesIn` cost the same for any row of any folder.
- **Tiles are recycled only once the rows are in** (`grid.recycle`). While a
  model arrives, a ListView may make a tile for one row and hand it to another
  in the same call, and Qt leaves its bindings on the first row: the right name
  over another file's picture.
- **Delegates come from a ListView one pixel per row**, moved over the rows in
  view and two lines either side; each draws its tile on the scrolling
  surface. GridView cannot mix cell sizes. The Flickable offers the parts of
  GridView that the anchor, rubber band and tests use.
- **Up, Down and paging** go to the closest tile on the next line, across a
  heading (`IconGridView.neighbour`). Left and Right follow the row order.
- **A band** over tiles of different sizes sends the rows it touches as
  ranges (`band_rows`); a plain grid still sends one rectangle.
- **Picture folders use `x-large` (512px) thumbnails**, since a tile can be
  400px wide; every other tile uses `normal`. The live preflight validates
  the same size the view will ask for.
- **Grid is how a folder opens** unless it has a remembered view; Settings →
  "Folders open as" (`view`) changes that. Open and Save dialogs start in
  the list (`rows`). `GUST_QA_VIEW` overrides it for the desktop suite, which starts in
  Rows.

## 6.30 Browse

**Browse** (F4, or its button) puts the folder you are in into a narrow column
and shows, beside it, what the entry under the cursor holds. It replaces the
Columns view and keeps its name in code (`viewMode === "columns"`,
`ColumnsView.qml`, `columns_side`).

- **It is a switch, not a view.** Only F4, its button and "View: Browse" change
  it. A remembered folder view, another tab, another window or choosing Rows or
  Grid never open or close it. It is saved (`browse`) and read once as a window
  opens; Open and Save dialogs neither inherit nor change it.
- **Rows and Grid still apply while it is on**: they are how a previewed folder
  is drawn, and what comes back when it closes.
- **It needs the whole window.** Two panes put it away and one brings it back;
  turning it on while split says so instead of closing a pane.
- **The column names where you are**, with its count; the other side is headed
  *Preview*, so the two are not confused. Several chosen entries show the
  selection's summary, since no single entry stands for them. Its edge drags
  between 70% of the default and 45% of the width (`browse_width`); a double
  click on the edge resets it.
- **A previewed folder** shows its first 60 entries with the Grid's layout
  (§6.29), including the mosaic, or as rows. One click opens a folder, or shows
  a file in its folder with the cursor on it (`columns_reveal`); nothing is
  launched. A **file** shows its picture or first lines, and its facts.
- **Everything comes from a bounded worker read** for one cursor row. Names and
  facts publish first (`columns_side`); thumbnails follow (`columns_thumbs`)
  after the cursor has rested for 80 ms, through the same sandboxed renderer,
  tagged with the folder's token and dropped when the cursor moves. Network
  places and the administrator window get none.
- → enters the folder under the cursor and ← goes to the parent; a folder's
  arrow in the column does the same as →.

## 6.31 Search everywhere

**Ctrl+F** opens one box over the window (`SearchPanel.qml`) that finds files
and folders by name, as you type, wherever they are. `core::everywhere` does
the work; the UI thread neither reads nor matches.

**Where.** Home, local disks mounted inside it, and the mounted drives the
sidebar shows (`places`). Never a network or cloud mount: filesystems are
allowed by name, an unknown one is left out, and an `autofs` point is entered
only when /etc/fstab says it is a local disk. Such places are named in results
but not entered. A Home that is itself remote is not read; the box says so.
The administrator window keeps searching only the folder it shows. Open and
Save dialogs offer only what they can use (§6.27).

**When.** Nothing is read until the box opens. The first time reads every name,
nearest folders first, and results appear while it goes on. After that, opening
the box looks at each folder's time and reads only those that changed; a
FAT or NTFS drive, whose folder times are not dependable, is read in full.
Closing the box stops the reading; the next opening goes on from there. Names
live in memory only, are never written to disk, and are let go five minutes
after the box was last closed. At most 6,000,000 names are kept, and the box
says when that is reached.

**Matching** (`matching`). Words in any order; each must be in the name or in
the name of a folder above it, at least one in the name itself. Capitals and
accents do not matter. A slip is a wrong, missing, extra or swapped letter: one
is forgiven in words of 4 to 7 letters, two in longer ones, none in shorter.
Names that only nearly match are added when fewer than five others (outside
generated folders) match as typed.

**Order**, most important first: as typed before nearly; generated folders
(`node_modules`, `__pycache__`, anything holding CACHEDIR.TAG or pyvenv.cfg)
last; whole name, start of the name, start of a word, inside a word, only in a
folder above; recently used files; pinned folders and what is in them; Home
before drives; nearer the top; folders before files; much shorter names. 100 rows
are shown, all matches are counted. Hidden names follow the pane's setting.

**Rows** carry their raw path token, and only a row on screen can be opened
(`everywhere_go`). Enter opens, Ctrl+Enter shows it in its folder; programs are
never started. Enter before the answer to the last letter waits for it. Ctrl+F
again hands the words to the search of this folder. An empty box offers recent
files and pinned folders. Thumbnails follow once typing pauses, from the same
sandboxed renderer as everywhere else.

## 6.32 The window

The interface follows one drawing, chosen by the user from ten and called
*Canopy* (D106). This section is what that drawing fixes; a new part of the
window is built from the same pieces.

- **One unit.** The drawing is made at 15px text. `Tokens.px(n)` is `n` of its
  pixels at the theme's text size and spacing and the user's zoom and density,
  and every length in QML is written that way. Type sizes are `fontTiny` (12)
  to `fontDisplay` (27) in the same scale. A low window uses the drawing's
  second, lower set of heights (`Tokens.lowWindow`).
- **One set of surfaces**, all mixed from the theme: `line` separates, `hover`
  is under the pointer and fills a field, `pick` is what is chosen, `hot` is
  the accent for thin marks, `aside` is the side that shows, `scrim` lies
  behind a dialog. Boxes are not drawn around things.
- **Frame.** The sidebar takes the full height. Beside it, from the top: tabs
  (two or more), the path with the buttons, a filter or search line, the files,
  the selection bar, a running job.
- **Sidebar.** Places, Pinned and Devices never move or hide. Drives show how
  full they are; reading that happens with the device list, on its worker. Its
  button and F8 switch between names and icons only. In a window narrower than
  the drawing's step it shows icons, and the button opens the names over the
  files.
- **Nothing is marked in a folder just opened** (`win.quiet`). The cursor is on
  the first row all the same: the first arrow key shows it, and so does the
  first key that would act on it, without acting. Clicking empty space, or
  Escape with nothing else to undo, returns to that. Going up marks the folder
  you came from. Open and Save dialogs and Browse always mark a row.
- **The selection bar** appears under the files when something is chosen: how
  many, how large, and the actions people use most. Everything is also in the
  menus and has its key.
- **News is a toast** over the files (`Toast.qml`), which leaves by itself; a
  problem stays until the next action. A folder's count stands by its heading.
  `HintStrip` still ranks the messages, and is drawn only in Open and Save
  dialogs, whose keys differ.
- **Menus** have an icon per action, colour tags in one row, and the rare
  actions under *More*. The view menu holds the layouts and the order.
- **Dialogs stand in a `Sheet`**: a title, a way out, a line, the content. In
  a window too low for its margins it takes less (`Sheet.pad`), and content
  scrolls while the buttons stay.
- **Icons** are drawn as paths in `ui/icons/icons.json` and built into
  `gust-icons.ttf` and `ui/Icons.qml` by `ui/icons/make.py`. They ship inside
  the binary, so no desktop font is needed. Run the script after changing the
  JSON and commit all three.

## 7. Undo journal

An undo entry records, per affected path: the expected identity
(`dev, ino, mtime, size`) **for every descendant it will touch**, plus the
restore location or preserved overwritten bytes.

Root inode+mtime is **not** a subtree fingerprint. If any descendant changed,
a new file appeared, or a remote backend cannot conditionally validate the
inverse → **preserve the work and ask**. Never recursively delete a current
tree to satisfy an undo.

Irreversible deletion never displays an Undo affordance.

A single F2 rename has a one-step inverse in its owning model. Record the
original and renamed byte paths, the renamed object's identity, and the
parent directory's device/inode. Undo verifies the held parent and target,
then restores the original name with an atomic no-replace rename and checks
the identity the kernel actually moved. A replacement in the stat/rename
window is refused; restoring its previous name also uses no-replace. If new
work occupies that name, retain both current names and explain the refusal.
NOREPLACE makes destination occupancy atomic, not source identity validation;
read-back and non-clobber recovery do not exclude every possible concurrent
writer after verification. No hidden staging or deletion is used. It never
replaces a newly occupied name, follows a symlink, or deletes folder contents.
A refusal keeps the offer available for retry; a no-op rename does not replace
the previous offer. Filesystems without safe no-replace renames refuse rather
than falling back to a check-then-overwrite. This in-memory offer is not a
claim of cross-window or restart-persistent Undo.

## 7.1 Concurrent publication and clipboard admission

The final publication of staged Copy bytes is an atomic no-replace operation
on the held destination directory. An earlier absence check is not consent
to overwrite an object that appears later. Explicit Replace authorizes the
specific existing object preserved by the transaction, not another writer's
subsequent replacement; after preservation, final publication is still
no-replace. Ask, Skip and Keep Both must not become unconditional rename at
commit. If the filesystem cannot provide a safe atomic primitive, refuse
with an actionable result instead of check-then-overwrite. Apply this same
boundary to symlink publication, same-filesystem Move and inverse MoveBack;
each refusal preserves both the source and the newly occupied destination.
Unsupported-filesystem behavior and source identity admission remain separate
contracts and must not be claimed proven by destination no-clobber alone.

Paste admission treats a readable current system clipboard as authoritative
for both exact OS-byte paths and Copy/Cut verb. Equal paths with a newer Copy
must not inherit an old internal Cut. A valid non-file system offer is distinct
from an unavailable clipboard and cannot silently revive a stale file Move.
Fallback, native owner lifetime and shared cut consumption are separately
qualified; tests retain ordinary Cut, same-path Copy, different-path Copy and
newer plain-text controls.

The launch contract consumes OS-byte argv before any display conversion. Local
file URIs are decoded through the existing byte-safe URI codec; plain OS paths
are not lossy-normalized. Invalid or unsupported URI input is refused or falls
back with a truthful result, never passed as a literal `file://` path. A
non-UTF-8 plain path must not panic before the GUI starts.

Context menus fit the actual client viewport at the supported minimum size.
Overflow scrolls and reveals the keyboard-focused action; no destructive action
can remain selected outside the visible menu without being brought into view.
Closing the menu restores its prior list focus without executing an action.
Mouse and keyboard reachability need real-window tests independently of QML
geometry assertions.

Folder totals are cached display metadata, never ownership or recovery
authority. Transfer completion and Undo invalidate totals for the visible
ancestors of their recorded destination paths; Move also invalidates its
source ancestors. A mutation of the open root invalidates its child totals.
Unrelated sibling caches remain valid, and a Copy does not invalidate its
unchanged source. Path matching preserves OS bytes and components, with no
filesystem I/O on the GUI thread. Re-measurement uses the existing local,
bounded, cancellable viewport worker; no new remote tree walk is admitted.

These are acceptance contracts for the reliability work, not declarations that
the previous qualified beta already meets them. Durable claim batching must
retain before-create provenance and exact identity-bound recovery; volatile
state is never a performance substitute.

A copy refuses when its own destination mount changes, not when another one
does. Plugging in a drive or starting a container changes the kernel mount
table for everyone, so evidence about the held mount is looked up again until
the table holds still for one read. A table that never settles still refuses.

## 8. Trash vs delete

Separate commands, separate wording, separate confirmations. Where trash is
unsupported the action stays unsupported; a permanent delete is offered only
as a distinctly labelled, confirmed action with Cancel focused by default.
Trash eligibility is decided from the exact items the action will receive.
A worker plans a rename-compatible Trash for each item, preferring home
Trash on its own mount and otherwise selecting the item's volume Trash. The
confirmation binds the byte paths and the source identities for the admitted
Trash batch. If a batch has both trashable items and items without a safe
Trash, it refuses. Permanent remains available only where the legacy item
and folder checks also allowed it and no item has an eligible Trash. Before
offering Trash, the shared read-only location check
validates the existing root, `files`, and `info` directories and checks write
and search access at the existing parent of each missing directory. Items
offered Trash must have symlink-free source parents with write and search
access for the effective credentials. Sticky source directories also require
ownership of the directory or item, or the effective capability to override
that restriction. The item ownership check does not follow symlinks.

Delete refuses mount points and paths containing or within the home Trash
or a volume's `.Trash`/`.Trash-$uid`. The checks use both path spellings
when a parent is a symlink. Before offering Permanent, the same bounded
mountinfo snapshot must show that no selected tree contains a nested mount.
For bind-mounted views, the kernel device and filesystem-relative mount root
also identify paths that contain or are inside Trash. An ambiguous mount
inventory refuses permanent deletion. The model repeats these checks before
invoking the existing permanent-delete operation. The dialog's title, button
and accepted action come from one decision. On acceptance a Trash plan checks
the bound identities before moving data and only attempts Trash. The model
keeps the successful receipts from the last batch for Ctrl+Z, including after
a partial failure. The Trash panel lists available local volume and home
locations and uses byte-preserving, model-owned row identities for Restore.

## 9. Threading

The UI thread never touches the filesystem. Workers own cancellation tokens.
Model mutations are short, bounded, generation-tagged and queued onto the GUI
thread. Queueing after QObject destruction returns `Err` and is handled — no
`unwrap`, no panic. `is_destroyed()` followed by queue is **not** atomic and is
not used as a lifetime guarantee.

### 9.1 Performance boundaries

Directory sorting must preserve byte-safe identity and the existing order while
avoiding repeated display conversion or allocation inside comparisons. Deferred
metadata remains cancellable and limited to the requested rows.
Monotonic name listings avoid expanded sort keys; reverse fast paths must be
strict so equal rows retain their existing order.
Inactive directory views do not instantiate row delegates. Returning to a view
reattaches its model and follows the current cursor; closed static panels defer
their repeated controls until opened.
Expanded natural-sort keys have a bounded scratch-memory budget; unusually
large or digit-heavy listings fall back to the existing comparator.

Local name listings may reuse a process-local LRU on a worker after validating
the directory's device/inode and nanosecond mtime/ctime before and after the
lookup. It retains at most 16 locations and 8 MiB, including names and row
storage. Only complete, stable listings enter it; metadata is never retained.
Each location packs the original name bytes into one buffer with an end offset
and kind per row. Packing and reconstruction are cancellable and run outside
the shared cache lock. An unfiltered view may share its immutable sorted order
when all rows are visible. A frame's existing reverse row table maps old rows
directly on the same backing. Across listings the worker resolves each old
name in the new exact-byte index first, without a second temporary hash table.
Remote/FUSE paths bypass it. Explicit Refresh bypasses and replaces cached
names. Cached rows are display data, never operation authority; visible metadata
and thumbnail source versions are read afresh. No background process or persistent
directory-content index is introduced.

Thumbnail work is bounded and cancellable, including a running helper. Repeated requests
reuse valid cached results; cache admission still checks source freshness and
validates helper output under the existing sandbox rules. Optimizations must
not decode untrusted source contents on the UI thread or bypass the sandbox.
Grid requests cover the viewport and its prefetch margin, with on-screen rows
first, rather than a fixed prefix of the directory. Navigation and live changes
cancel the previous pass; queued results also check cancellation before publish.
An unchanged viewport does not restart its pass. Live changes revalidate all
requested source versions on a worker while retaining unchanged displayed URLs.
Local cache hits are published before any missing thumbnail is generated.
Typed remote navigation clears the old rows and delegates reachability and
directory validation to the listing worker, without a duplicate GUI-thread
probe. A failed request remains an explicit location/error with Back available;
cancelled or superseded probes cannot overwrite the new location's feedback.
Remote/FUSE name and kind listings settle without the initial 256-row metadata
or thumbnail-cache scan; their visible rows request details and previews
independently. Metadata patches stream in bounded batches, and scrolling or
navigation cancels obsolete metadata work before admitting the newest viewport.
Remote thumbnail passes check and render small batches in viewport order, so
the first image does not wait for source-version checks for the entire margin.
Every cache hit still validates its source version; no stale listing or image
becomes authority for file operations. Size/date sorts still require metadata
for the full listing before settling. Each pass
has at most two render workers; a process-wide admission gate permits at most
two grid-thumbnail helpers across all models. Cancellation kills/reaps only the
request's owned helper group before releasing admission. Each model admits only
one active pass. New requests retain the newest pending viewport
and resume when that worker exits. Changes to visible ordering or membership
invalidate the remembered pass even when row bounds stay the same.
QML explicitly disables thumbnail requests outside Grid; the finishing worker
remains counted until it exits, and no replacement pass starts in that view.
Pane refresh synchronizes thumbnail requests for every tab model with the
visible panes and their views. Restoring or activating a Grid tab enables its
previews even when the view mode does not change; hidden tabs stop requesting
work, while a Grid in the other visible pane remains enabled.
Only a visible view reports viewport rows, and becoming visible reports its
current bounds again. Every previewable row in those bounds is eligible; a
fixed prefix limit must not strand tiles on large or zoomed-out viewports.
Grid image URLs address immutable source-version-specific PNGs under the
thumbnail cache's `gust-grid` directory, separate from the replaceable freedesktop
cache path. Publication never replaces an immutable file. Promoting an existing
freedesktop entry reads and checks its tags and bytes through the same held
descriptor, so a concurrent rename cannot bind one version's URL to another's
pixels. Qt may reuse unchanged decoded pixels; replacements publish a different
URL. Immutable copies consume additional disposable cache space. Failed
revalidation, removed entries and entries that cease to be previewable (including
same-name file-to-directory replacements) remove their old previews.
Initial cache hits are attached before the listing is installed, so revisiting
a folder need not repaint placeholders before rediscovering its cached images.
The grid bounds decoded PNGs to the normal thumbnail's 128-pixel box. Aspect
ratio is preserved by the displayed item's geometry, not a decoder fit mode
that can enlarge a small PNG to cover the requested decode box. Zoom and
display scale change painting without enlarging the cached source pixels.

Cached thumbnails carry `Gust::SourceVersion` alongside `Thumb::MTime`: device,
inode, length, nanosecond mtime and ctime identify the rendered source version.
Cache metadata reads are bounded and use a held regular-file descriptor without
following symlinks. A source changed during rendering is refused. Legacy cache
entries without this version tag regenerate once inside the sandbox. This
metadata is display-cache freshness evidence, never operation or trust authority.

Independent local discovery sources may run concurrently on workers. Discovery
never connects to a remote device; explicit connection, cancellation, host trust,
and truthful failure reporting retain their existing contracts. No performance
cache may turn stale connection or trust evidence into authority.

Performance claims compare release builds on identical fixtures and state,
record repeated measurements, and distinguish local fixture results from live
network latency. A subsystem improvement is not a claim of uniform whole-app
speedup.

## 10. Theme tokens

Read `~/.local/state/omarchy/current/theme/colors.toml` and `shell.toml`
through Gust's own adapter (no imports from Omarchy's private shell tree).
Watch the *parent* of `current` so an atomic symlink replacement is observed.
Missing/malformed tokens fall back cleanly to a built-in palette. No colour,
font, radius or spacing literal in QML.

Small text, including sizes, dates and hints, has the same 4.5:1 minimum
contrast target as primary text on the list, sidebar, menu and bar surfaces.
The adapter lifts dim ink only as far toward the theme foreground as needed.

## 11. Sandbox

Untrusted bytes (thumbnail decoding, archive listing) run under
`bwrap` + `prlimit` with no network, a read-only bind of the single input file
and a private output directory — or the feature is unavailable. Parent
validates helper output through a held descriptor: regular file, size bound,
expected format, no symlink/FIFO.

With `/usr` bound read-only, both archive and thumbnail sandboxes map `/lib`
to `usr/lib` and `/lib64` to `usr/lib64`. Preserve the host's `lib64` alias:
Arch and Ubuntu place the ELF interpreter differently, and redirecting both
aliases to `usr/lib` prevents sandboxed executables from starting on Ubuntu.

Video frame helpers have a 1 GiB address-space budget: FFmpeg's decoder and
scaler threads reserve stacks that can exceed the default 512 MiB even for
ordinary 1080p clips. This limits virtual address space, not resident memory.
The CPU, wall-clock, process-count and output-size limits still apply.

### 6.4.2 Owned remote helper calls

Noninteractive helper stdin borrows the caller's bytes for the duration of the
owned call instead of copying them into an internal queue. The caller retains
responsibility for the source buffer's lifetime and any required wiping. Existing
interactive response queues and cancellation/descendant ownership remain unchanged.

Remote service calls run on workers. `helper::CallContext { cancel: &CancelToken,
timeout: Duration }` gives each call one overall budget. `RemoteError` carries a
typed code and an actionable message; cancellation never claims rollback or
authorizes replay. Existing connection APIs remain bounded compatibility adapters.
Owned subprocesses share eight admission slots, nonblocking capped stdin/stdout/
stderr, readiness-based waits and process-group cleanup. A single reaper retains
a slot until even a kernel-stuck child is reaped; no reader join can outlive the
call deadline. Only owned children are signalled and mounts are never lazily
detached on cancellation. SSH aliases remain verbatim during diagnostic probes.
Malformed or missing rclone upload counters are unknown and block disconnect;
backend receipts require a complete parsed response, never an empty failed parse.

Owned helpers remove inherited TLS keylog settings. Reaper-start failure retains
bounded ownership, and subsequent admissions also reap completed children.

Successful SSHFS daemon startup explicitly hands off the accepted filesystem and
its SSH transport; normal helper retirement must not signal those descendants.
Only a successful starter exit with drained pipes permits this handoff. Failed,
cancelled or timed-out startup retains bounded process-group cleanup. Ordinary
one-shot helpers still terminate leftover descendants even after a successful exit.
Host-key scans offer keys for trust only when every key has a fingerprint. Any
fingerprint helper failure, cancellation or shared-budget exhaustion rejects the
whole scan; no undisplayed key may remain in a successful trust offer.

### 6.4.3 Transfer cancellation and ownership

`JobHandle::cancel_requested()` acknowledges only the in-memory request. A job
remains nonterminal while planning, transfer, durability work or staging cleanup
is still running. A cancelled recursive plan ends as `JobState::Cancelled`, not
`Failed`, after the worker returns from planning and records that outcome.
Callers retain the worker handle and any transfer/history ownership until they
consume its actual completion; requesting cancellation grants no recovery or
disconnect authority. Existing staging claims remain live through cleanup.

`JobProgress::writing_to_disk` and the job poll JSON field of the same name
report destination durability work independently of the journal state. Transfer
bytes measure writes and resume once the worker transfers more data. The job card
shows the flush phase without progress fill, speed or ETA. A stop request takes
precedence, and the worker's actual outcome clears the phase.

Regular copies read risky or unknown source mounts through a bounded source-only
worker. Cancellation polls the pending read every 25 ms; the transfer worker can
then discard its destination staging file while the source read remains held.
At most four source workers may exist process-wide, including cancelled reads
that have not returned. A saturated pool or failed spawn refuses the copy before
creating destination staging; it never falls back to a blocking source read.
Each worker holds one duplicated source descriptor and one 128 KiB buffer, never
a destination descriptor, path or mutation authority. Its slot remains occupied
through source close. Successful EOF readers retire before the next file starts;
cancelled blocked reads are never joined. Known local sources keep direct reads.
A transfer may reuse up to four local filesystem classifications, keyed by the verified
source device ID. Each entry pins that filesystem with a duplicated descriptor,
so its device ID cannot be recycled for a new remote filesystem. This is only a
read-isolation decision, never publication, cleanup or Undo authority.
The descriptors are released on eviction or at the end of that transfer;
remote and unknown classifications are never cached as local.

Cancellation checkpoints still cannot interrupt a blocked source open/metadata,
destination write, fsync, close or unlink. An outage can therefore delay cleanup
and process reaping until the transport returns or the filesystem reports failure.
Helper deadlines do not impose transfer syscall or reaping deadlines. Neither
force-unmount nor a synthetic terminal state is a cancellation mechanism.

### Owned block-device helpers

`remote::block::{mount,unlock,unmount,lock}` run only on a worker, using the
existing bounded, cancellable owned helper runtime and `helper::CallContext`.
They retain CORE's device argument builders and unlock parser. Mount returns a
`PathBuf` preserving accepted UTF-8 bytes; unlock returns the cleartext device
string. Neither checks candidate metadata, creates a mount directory, probes a device, or performs
automatic compensation. APP retains kernel-discovery/selection checks and passes
one cancellation token plus the remaining overall budget across unlock and mount.

`BlockFailure { error: RemoteError, effect: BlockEffect }` distinguishes proven
`NotStarted`, post-launch `Unknown`, and `Accepted` when the helper reports success
but its location cannot be decoded safely. Cancellation or timeout after launch
does not roll back a request already accepted by the device service. Callers must
check current device state before retrying an uncertain operation. Raw helper
diagnostics are not returned or logged. Secret bytes are borrowed only for stdin;
the caller retains and wipes its buffer. Existing input/output and helper-admission
bounds apply. Device-service CLI output uses English messages with an explicit
UTF-8 locale and GLib charset overrides. Non-UTF-8 mount locations are unsupported
by this text adapter and fail with `Protocol`/`Accepted`, rather than returning a
converted or guessed path. Malformed replies never trigger
path guesses or filesystem checks. Tests use private executable stand-ins, never
the real device service, mounts or credentials.

`block::list_devices(&CallContext) -> Result<Vec<gust_core::devices::Device>, BlockFailure>`
is the worker-only bounded discovery adapter. It runs `lsblk` with CORE's existing
column selection, requires UTF-8 JSON, and delegates device parsing/filtering to
`devices::{parse_lsblk_checked,offerable_devices}`. Helper errors,
invalid replies, cancellation and exhausted parsing budget are failures, never an
empty-success fallback. A valid empty inventory remains successful. Discovery
errors carry `NotStarted`: no device-changing request was made, even if the
read-only discovery helper ran. Its diagnostics remain static and sanitized.
APP passes the same token and remaining overall budget through discovery and
subsequent mount/unlock/eject operations; a failed refresh must prevent them.
A successful inventory requires JSON-correct decoding of every device object and
its children through CORE's shared fallible parser. Braces and escapes inside
labels or mount points are data. Invalid rows or children fail the entire refresh;
validation followed by the legacy string scanner is insufficient for fresh state.
All `LsblkParseError::{InvalidJson,InvalidShape,Limit}` failures map to static
`Protocol`/`NotStarted`. CORE owns the 4 MiB/65536-row/32-level limits and decoded
row/child shape policy; this adapter adds no second parser or lossy fallback.
Positional array envelopes, rows and children are malformed inventory, including
otherwise offerable or cleartext rows; they fail with `Protocol`/`NotStarted`.

#### Kernel-instance capture adapter

The worker-only adapter in `remote::block` is:

```rust
pub fn observe_devices(
    ctx: &CallContext<'_>,
) -> Result<Vec<gust_core::devices::DeviceObservation>, BlockFailure>;
```

It preserves `list_devices` and every existing action API. Display rows from the
old list are not an evidence fallback. The adapter runs exactly this read-only
capture through the owned helper runtime, with the entire column list as one
argument and no `--bytes`:

```text
lsblk --json --tree --all --properties-by udev,none --output
NAME,KNAME,PATH,PKNAME,SIZE,RM,HOTPLUG,TYPE,FSTYPE,LABEL,MOUNTPOINT,MAJ:MIN,DISK-SEQ
```

Strict UTF-8 output goes to CORE's shared
`parse_lsblk_evidence_checked(&str, Option<DeviceEvidenceOrigin>)`, with
`Some(DeviceEvidenceOrigin::LsblkKernelSysfsV1)` supplied by this exact trusted
capture path, never a payload field. CORE owns decoding, bounds, private typed
instance/binding fields and `Available`/`Unavailable` reasons. Unsupported
profiles or failed captures refuse with a static `BlockFailure`/`NotStarted`;
malformed inventories use `Protocol`/`NotStarted`, never an empty-success or
weaker-discovery fallback. Missing evidence remains typed unavailable.
Under this origin, partition rows remain `Unavailable(MissingSourceInstance)`
even with a positive captured sequence, which can describe the containing disk.
Nonzero capture status refuses as `Unsupported` with a static explanation of
the required util-linux support/permissions; raw diagnostics are not exposed.

The adapter checks the same cancellation token and remaining overall budget
before/after capture and after bounded parsing. APP retains the original opaque
shown-selection/prompt epoch and calls CORE's pure `revalidate_device` after a
GUI leave wait and immediately before each changing request and navigation.
`Same` supplies fresh locators only after source and expected cleartext instance
and relationship match. Paths, labels, UUIDs and size cannot replace evidence.

Only APP's own successful `block::unlock` receipt permits the separate
`bind_cleartext_after_unlock` transition. It requires the same retained source,
one proven child relationship and exact captured child PATH matching the service
locator; unknown aliases are `UnverifiedLocator`, without stat, canonicalization
or invented aliases. The new binding is revalidated before mount/navigation.
APP wipes its borrowed secret immediately after unlock on every outcome. After
mount, fresh inventory must also agree with the accepted returned mount locator
before browsing. Existing `Unknown`/`Accepted` wording and absence of automatic
compensation remain. These observations do not freeze hotplug, service state or
filesystem contents, or promise atomicity between validation and an action.

## 7.2 Worker-owned job observers

Cloneable `jobs::JobObserver` and `archive::jobs::ArchiveObserver` retain only
memory snapshots and cancellation tokens. Observers never join or cancel on
drop. The original handle remains worker-owned; its existing APIs stay intact.
Job observers also expose pause/resume/is_paused/cancel_requested/record for
existing progress controls. APP can hold a history admission lock and job
handle on a worker until the terminal receipt, while GUI code polls an
observer. Cancellation is acknowledged only by a terminal worker snapshot.

## 7.3 Persistent typed recovery

`history::History::open(path)` opens a private, byte-preserving durable store
under an exclusive nonblocking lock. Open/drop around each serialized worker
command, including admission through receipt; another Gust process can acquire
the store between commands. A GUI poll must never open it. `entries()` returns
loaded HistoryEntry { id, label, kind, status, created_unix }. Typed receipt
methods record confirmed jobs, created files, RenameMade, links, modes, owners
and tags. Rename receipts retain a complete inventory from before mutation;
recording must not adopt later descendants as operation-owned work.

`undo/redo(cancel)` returns a typed entry or refusal; `undo_many/redo_many`
returns completed entries and the first refusal without consuming its cursor.
Created objects move intact into private same-volume vaults; redo returns the
same objects, never rereads changed originals. New actions retire redo offers
but never implicitly delete preserved vault bytes. Every inverse uses held
parents, full descendant identities, no-follow traversal and no-replace moves.
An unreadable, changed, newly occupied, unsupported or cancelled inverse
preserves work. Overlapping rename batches and cross-volume inverses refuse
until a safe explicit protocol is available; legacy recovery remains available.

Durable intent precedes inverse effects. Restart with a pending intent fences
history behind an Interrupted entry; no automatic replay or guessed cleanup.
Irreversible/untracked mutations admit an explicit barrier. Unknown historical
jobs are not silently imported. Parent directory mtime changes from validated
tracked inverses may refresh older ancestor receipts only after exact inventory,
all inode identities and every non-directory identity still match. Untracked
new work prevents this refresh and blocks the older inverse.

Admission keeps the original receipt's root identity as authority; a later
inventory only verifies it. Inventories are compared by relative byte-path
keys, including root-last extraction receipts. Directory attribute entries
retain complete lineage before refreshing directory revisions after tracked
child inverses. Attribute aliases for one inode and identical transition are
coalesced; disagreeing transitions refuse before inverse effects.

An inverse source-name race is checked against the held destination parent.
A mismatching moved object is restored with identity checks and no-replace;
an occupied recovery name yields `HistoryError::Partial { from, at, cause }`
and preserves both objects and the durable pending fence. This does not
exclude every concurrent writer after verification. Owned unreadable modes
use metadata-only descriptors and descriptor-relative metadata syscalls,
without temporarily granting read access; their metadata is synced through
the held filesystem. Unsupported kernel operations refuse explicitly.


### Owned new-folder and link receipts

`create::new_folder_recorded(dir,name)` returns FolderCreated with the created
root's held identity while it is empty, after syncing the directory and parent.
`History::record_folders(label, receipts)` admits only those exact still-empty
objects; later children are new work, never adopted as created descendants.
Forward link creation resolves its parent without following symlinks and
returns the existing LinkMade identity/target receipt. Bulk path-pair outcomes
remain an explicit history barrier until pre-mutation receipts are available.

Creation receipts originate before public-name readback. Regular files retain
the descriptor returned by exclusive creation through write/sync and receipt
capture. Folder/link creation captures identity in an exclusive mode-0700
private namespace, then publishes with no-replace and checks the public entry
against that original identity. A replacement or new child at readback refuses
the receipt and preserves later work. Cleanup never recursively removes a
folder produced by this path. This bounds the demonstrated public-name race;
it does not promise exclusion of all concurrent same-user writers inside the
private namespace or after final verification.

A failed regular-file write or sync retains the public entry and reports its
path as partial/current work; it never unlinks that mutable name. Fresh paired
stats cannot distinguish Gust's failed bytes from a later same-inode edit.
No successful creation receipt is returned for that uncertain result.

Nested permission batches reconcile directory lineage only from the batch's
recorded mode transitions and each verified applied inode. Preflight derives
the expected current modes from Applied/Undone status, including older stored
lineage, then retains complete inventory, identity and revision checks. Each
successful mode step updates matching inode modes in the same batch's lineage;
no current directory snapshot is adopted as new authority.

A confirmed job with any completed pre-existing destination root requires an
explicit barrier rather than a partial inverse that silently omits that root.
Ownership inverse policy matches the forward guard: privileged regular files
refuse during admission/preflight, before pending or effects; owned setgid
directories remain eligible with exact identity, group and lineage checks.

If a mode inverse explicitly restores readable/searchable permissions on an
unreadable directory with recorded lineage, preflight checks its exact root
and attribute but defers traversal. Durable pending intent precedes the actual
requested mode change, then complete inventory validation is mandatory before
completion. On validation failure, restore the prior mode only while root
identity/revision and the just-written mode still match; report Partial and
retain the pending fence. Other traversal errors remain refusals. No permission
change is performed solely to admit a forward history receipt.

### Job worker startup failure

Existing jobs::start/start_with/start_resolved/start_journalled signatures stay
compatible. If the inner OS thread cannot be created, the returned handle and
its observers are immediately terminal Failed, with a matching Failed memory
record and typed `start_error()->Option<JobStartError>`. This case proves the
worker closure never ran; no mutation or journal publication is fabricated.
There is no producer to wait for, so wait returns that failure immediately.
A successfully created worker retains its real join/cleanup ownership and no
start error; cancellation/timeouts never stand in for its terminal completion.
APP may use the typed failure as no-effect evidence while holding/reconciling
its own forward marker. No filesystem I/O is added to GUI observer polling.

## 7.4 Same-volume Trash and restoration receipts

Read-only `trash::locations(home)` discovers existing validated home and volume
Trash directories, including both safe shared-sticky `.Trash/uid` and private
`.Trash-uid` locations. `select_location(path,home)` chooses without creating
anything. Only admitted `TrashLocation::trash_path(path,cancel)` creates owned
private storage. Home Trash remains preferred on its filesystem; cross-volume
copy/delete and permanent-delete fallbacks are never substituted. Layout and
relative volume restore paths follow the freedesktop Trash specification.

Native Trash information records retain the mode and the descriptor's Linux
`statfs` filesystem ID alongside the existing inode, size and nanosecond mtime.
A change in the anonymous device number alone is admitted when the slot and
Trash directory are still on the same rename domain and both agree with this
persisted filesystem ID. Older records lack both fields. Their compatibility
exception is limited to anonymous Btrfs device numbers and requires matching
current slot/Trash filesystem IDs and device numbers, plus all recorded
non-device fields. A legacy record cannot attest historical mode or filesystem
identity. Once admitted, the receipt uses the current exact identities for all
restore, deletion and in-process undo checks.

`TrashLocation { trash, topdir }` provides list, trash_path, receipt_named and
restore. TrashReceipt retains the byte slot, location, exact data/info
identities and full subtree; APP holds it behind an opaque ID. QML does not
supply a restore destination. The exclusive private .trashinfo record is
synced before the no-replace move; data and parent directories are synced
before success. Info records bind original bytes to the admitted root identity.
Restoration verifies both records and data, uses no-follow parents and atomic
no-replace, then moves the exact info record into an exclusive private recovery vault
after data is durable. No public-name info unlink is performed.
Changed records, replaced slots, unreadable descendants, new work and occupied
restore paths refuse with both data and receipt preserved. A crash or late I/O
error retains enough durable information for inspection; no guessed deletion
or automatic replay occurs. Legacy free APIs remain compatible.

The backend lists existing locations without mkdir and bounds mount/list/info
metadata. Unsupported atomic no-replace support stays a refusal. Discovery and
all Trash I/O run on workers; stalled filesystem syscalls have no asserted
cancellation deadline. Permanent deletion retains its separate confirmation.


Trash receipts expose display projections but privately bind the canonical
location, byte slot, original path, data/info identities, parent directory
identities and complete inventory. Mutated projections refuse. Volume paths
are relative to their bound mount root; home paths are absolute. Bounded proc
mount parsing uses CORE's shared byte decoder; automatic discovery skips
network/FUSE/unknown types before touching candidates. Explicit selection also
refuses these types, with no remote probe or permanent-delete fallback.

`TrashLocation::restore` retains the original information inode in a private
recovery vault. Worker-only `TrashReceipt::restore_history_supported(cancel)`
preflights known missing parents without effects. Its RestoredReceipt exposes
`history_supported()`; recreation
of missing original parents remains compatible but requires a caller barrier,
as those parent creations have no inverse receipt. A durable private intent
precedes parent creation/data movement and remains for inspection. I/O errors
once intent or metadata has been published carry downcastable `TrashPartial`
locations; callers never infer no effect from generic Err. Pending artifacts
are never automatically replayed or recursively removed. Trash listing and Empty Trash preparation may retire a proven-complete restore vault after verifying the current original and both absent Trash names. A held receipt locks its vault, and typed History durably marks the vault before recording a step that needs the retained Info inode.

`History::record_trash(label, receipts)` and `record_restored(label, receipts)`
admit only exact receipt inventories, information bytes and private bindings.
Trash Undo restores data before retaining info; Redo restores info before data.
Restoration Undo restores info before data; Redo restores data before retaining
info. Every internal step uses existing durable pending intent and no-replace
identity checks. Info inodes survive Undo/Redo, and new descendants, replaced
parents, records or occupied names refuse. APP still owns forward markers and
capacity/barrier reservation before effects and holds History through admission.


`TrashReceipt::inventory_len()` and `retained_bytes()` are memory-only cache
accounting. The charge includes all owned path/slot capacities, info capacity
and a conservative per-tree-node allowance; it is not an allocator/RSS reading.
APP bounds the aggregate cache and reports limits instead of retaining an
unbounded set of individually bounded receipts.


Trash path admission and discovery consume CORE MountInfo::resolve and
visible_mounts from one bounded kernel mountinfo snapshot. The shared parent-ID
projection handles stacked mounts and covered descendants; no flat/first/last
fallback or independent Trash topology parser remains. A malformed, limited
or ambiguous inventory refuses explicitly. Unrelated path resolution may
remain available outside an ambiguous subtree. Discovery establishes visible
local roots before any candidate access and separately checks the shared,
private, files and info paths before opening them. Snapshot checks do not
promise atomic exclusion of concurrent mount changes or syscall deadlines.
Namespace mounts still block deletion of the mount point or permanent
deletion of a containing tree. Only records with filesystem-relative root
paths can supply Trash aliases or authorize a permanent deletion on that mount.

Trash selection compares the visible mount ID and the no-follow device of the
source. On Btrfs a nested subvolume can change the device within a single mount.
The descriptor walk stops the search at the visible mount and verifies Btrfs
subvolume roots at device transitions. Home Trash remains preferred when it is
rename-compatible. Otherwise the candidates are rooted at the source's nested
subvolume or the visible mount point. Delete protects the subvolume root and its
Trash directories. Trash inventory and permanent deletion cannot descend into
a different subvolume. An unsupported home mount is skipped before home I/O.
Candidates with a separately mounted root or child refuse before information
publication.

Mountinfo does not list nested subvolumes. Discovery enumerates their bounded
kernel root references from visible Btrfs directory descriptors. The kernel's
unprivileged lookup returns accessible paths relative to each held directory,
including a bind mount of an ordinary directory. Gust confirms each result is
still a visible Btrfs subvolume in that mount before checking its Trash layout.
Discovery uses neither a recursive directory scan nor a saved path registry.
Paths remain byte-exact, including when a subvolume is renamed.
Only ordinary writable nested subvolumes supply implicit Trash locations.
Snapshot-derived and received roots may carry a copied Trash, so discovery and
automatic selection skip their implicit Trash rather than adopting those copies.

Existing owned legacy Trash directories with read/search access for others but
no group/other write access remain discoverable without chmod. Listing reports
a typed actionable repair-required error. Explicit worker-only
`TrashLocation::repair_legacy_permissions(cancel)` captures no-follow held
root/files/info descriptors and identities before tightening those same owned
directories to 0700. It creates no directories, changes no data/Info bytes and
never recursively repairs or cleans. Replaced, writable-by-others, foreign-owned
or symlinked layouts refuse; errors after a permission effect carry partial
location evidence. Checked compatibility listing preserves errors; the original
Vec-only projection remains a lossy compatibility API and is not authoritative.

Legacy permission repair has no generic inverse receipt. APP retains its forward
marker and commits an explicit history barrier before invoking the repair; it
never fabricates a creation or attribute receipt from a post-effect snapshot.

Undo vault placement excludes each retained entry's effective current root,
including a Trash folder restored by an Undone entry. Empty vaults remain
retained outside those roots; completing a child Redo never deletes a vault
or relaxes the ancestor's complete inventory.

Restore retains an initially existing target parent through its mutation and
checks that the public parent path still names it before moving data. A parent
renamed or replaced after initial admission refuses with retained intent,
including receipts acquired while that parent was absent. Only the initially
missing-parent branch may create parents; its terminal receipt always requires
the existing caller history barrier.

Validated directory lineage and native Trash information remain coherent via
private, bounded revision certificates. A typed Trash history record binds the
canonical data/info directories, exact Info identity/bytes and its data step.
Before returning refreshed data to Trash, durable inverse pending precedes an
exclusive certificate containing that already-admitted complete inventory.
The original Info inode and bytes are never rewritten. Native listing and
receipt acquisition accept an otherwise stale root revision only when this
certificate, exact Info and the complete current inventory all match, including
every descendant revision and mode. Untracked edits do not gain authority.
Certificates use no-replace publication and remain retained; collisions,
unreadable records and metadata limits refuse, with pending/evidence preserved.

## 7.5 Cancellable permanent deletion

The existing permanent-delete API remains compatible. Additive
`permanent::delete_permanently_with_cancel(folder,target,cancel)` returns
confirmed Removed counts or DeleteError with typed refusal/cancellation,
partial counts and retained locations. `delete_permanently_with_progress`
also accepts the confirmation packet's optional RecordedIdentity and a worker
callback receiving phase/total/removed counts; APP supplies that identity.
The existing explicit irreversible confirmation and durable pre-effect history
barrier remain mandatory. These calls never create an Undo receipt.

A complete bounded, same-volume, no-follow inventory precedes effects. An
exclusive private staging directory holds a synced intent before a no-replace
claim of the admitted root. Pre/post inventories refuse changed sources; a
wrong claimed object is returned only while unchanged and the original name
is free. Deletion walks held descriptors inside that private namespace and
checks cancellation before each unlink. New work and traversal/resource/I/O
errors refuse instead of being silently counted as success. Only actual
successful unlinks increment progress. Partial data and intent remain retained
for inspection on cancellation/error; no uncertain public-name cleanup or
automatic replay occurs. Unsupported no-replace is a refusal, and blocking
filesystem calls still have no cancellation deadline. Retained metadata does
not imply recoverability of bytes already permanently removed.
Descriptor-relative statx mount IDs are required throughout admission and
walking; crossing a mount (including same-device bind mounts) or unavailable
mount-ID support refuses. This is traversal containment, not filesystem-type
classification or an atomic-no-replace capability probe.

Final deletion transfers each admitted entry with no-replace into a newly
created exclusive private cell before unlinking it. Replacing the old final
name through a retained source-parent descriptor does not replace that cell
entry. The moved entry
must still match its admitted identity (or the held directory after Gust's own
child removals); a wrong claim is retained and refuses, never unlinked. Cell
intent is synced before the claim, and resource admission budgets all cell
metadata before effects. Cells and intents remain retained, including on
successful completion; they are not recursively cleaned or replayed.

Before further effects and terminal success, deletion rechecks the staging
binding and every held root/ancestor binding. Persistent namespace relocation
stops the walk before another removal. Retained paths are explicitly last-known
uncertain location hints (`DeleteError::locations_uncertain`), not guarantees
that a renamed private tree remains at that string. These checks do not claim atomic exclusion of every concurrent
same-user mutation inside a newly created private namespace.

## 7.6 Confirmed Empty Trash

The Trash panel and sidebar menu use the same confirmation and worker. The
window holds an opaque plan owner, reports progress and provides cancellation
while retaining the worker through its terminal acknowledgement. The
irreversible job retains the journal record and the worker owns the History
lock. Private UI tests admit only their synthetic Trash inventory.


`trash::prepare_empty(locations, cancel)` runs on a worker over the complete
explicit location scope from checked mount discovery, never visible/cache rows.
It returns an opaque plan with memory-only summary/cache accounting. Aggregate
metadata is bounded at 32 MiB and 200,000 entries; limits refuse the whole plan,
never return a confirmed prefix. Duplicate or overlapping locations refuse.
Every files/info entry is enumerated; eligible pairs retain complete original
receipts and no-follow same-mount inventories. Unpaired entries and any root
containing reserved Gust recovery names are retained and counted, not swept.
An individually unverifiable pair stays at its public names and is counted
separately as an unchecked item. It gives no deletion authority. Cancellation,
inventory limits and mount or scope uncertainty still refuse preparation.
Original restore-parent paths are not opened just to permanently discard Trash
data.

The caller retains the plan behind an opaque ID and obtains an explicit
irreversible confirmation of its item/descendant counts and retained evidence.
`plan.confirm_irreversible()` consumes that exact plan into execution authority.
`confirmed.execute(history, cancel, progress)` revalidates the complete plan,
persists a history barrier before staging, then publishes private durable
intents before claiming each exact Info/data pair with no-replace. APP retains
its forward marker and owns the History lock and worker through completion.
No confirmation is inferred from paths, a stale model, or a timeout.

Data deletion consumes the already-confirmed complete inventory, using the
corrected permanent worker's private final-entry claims and ancestry guards.
It never resnapshots new contents into deletion authority. Exact Info inodes and
intents remain in private recovery storage; no evidence or history vault is
recursively removed. Progress counts real data removals and fully completed
items, excluding metadata retention. Cancellation/error may retain claims even
with zero removed counts; locations are last-known uncertain hints. New or
changed work refuses; final success describes only the confirmed eligible scope
and explicitly reports retained entries. Retained entries count untouched
root-level recovery objects and files/info directory entries; a protected pair
counts twice. Outcome information_retained counts exact claimed Info records,
including incomplete items. Recovery metadata deliberately remains after success.
No Undo, automatic replay/cleanup, blocking-filesystem deadline, or real-user
Trash exercise is implied.

Empty Trash uses mount-aware inventories for receipt admission, confirmation
revalidation and both sides of every Info/data claim. The expected descriptor
mount ID is checked before opening each child directory, then the opened
handle is checked again before enumeration. A descendant mount or unavailable
mount identity refuses before traversing its contents, including a same-device
bind mount or one introduced after confirmation. The unchecked restoration
inventory is not a preflight for this operation. Native information and lineage
certificates retain exact binding/bytes; mount-aware acquisition also guards
those metadata reads. Checks remain bounded revalidation, not atomic exclusion
of mount changes or a deadline for kernel calls.

The deletion worker also receives a fallible owned outer-authority checkpoint.
It verifies the admitted Trash, run and pair bindings before further destructive
effects and terminal completion. Keeping the inner pair or stage intact under
replacement outer directories cannot preserve authority. A persistent outer
binding loss stops the worker with exact partial counts, retained Info/intents
and uncertain location hints; progress callbacks cannot stand in for this check.

## 12. Release qualification and shared test runners

Release evidence distinguishes source checks, model seams, native desktop
acceptance and an installed package. None substitutes for another. Historical
desktop evidence is not qualification of a new binary, architecture or provider.

- Each shared test invocation owns a private log and skip ledger. The summary
  records whether tests actually ran, Cargo's exit status, runtime skips and
  ignored tests. Required mode fails on skips, ignored tests or no observed
  tests, even when a child command returns zero. App Rust tests use the same
  accounting as library tests; Qt model scripts remain separately named seams.
  Package unit scope explicitly filters the manual recursive-copy benchmark and
  records that exclusion; it never enables ignored tests or counts a benchmark
  as passed. Other ignored/skipped cases still fail required mode. Cancellation
  stops the owned child process group before releasing its build lease.
  The artifact builder uses that same boundary, including deferred cancellation
  during process startup and descendants outliving their immediate parent.
  Cancellation stays deferred throughout cleanup; an unestablished retirement
  retains the lease rather than returning a timeout and releasing ownership.
  Every immediate-child exit also establishes group retirement before returning
  its status, including zero/nonzero exits and direct termination of that child.
  A surviving descendant cannot outlive the caller's lease on a normal return.
  Public failure details are bounded Rust error codes, locked crate identifiers,
  counts and fixed categories; diagnostic prose/paths remain private. Hosted
  library diagnostics may explicitly opt into at most 64 failed integration-test
  identifiers matched exactly to committed public declarations and an owned-crate
  allowlist. Unknown names/targets remain unreported and counted as unclassified.
  Archive fixtures require bsdtar, bwrap and prlimit plus real user/mount namespace
  admission. Refusal is fatal and there is no unsandboxed fallback. Hosted
  Ubuntu runners grant `userns` to `/usr/bin/bwrap` alone (Arch has no such
  AppArmor restriction); that admits the sandbox, never bypasses it.
  Independent artifact staging requires successful SDK/app and sandbox
  admission, and cannot turn a failed library gate into a pass.
  The frozen SMB availability fixture requires a successful `gio --help` and
  the installed SMB backend descriptor; their presence does not qualify a mount.
- Native and theme gates require an explicitly dedicated disposable desktop,
  their actual tools and the installed binary. They must not start on an
  ordinary shared desktop. The desktop runner owns `/tmp/gust-qa.lock`; callers
  must not wrap it in a second acquisition. A missing prerequisite is SKIP,
  never PASS, and makes a required qualification fail.
  The current UI runner creates a private headless labwc session; the wrapper
  must not require or drive the host Hyprland session. A missing/nonempty QML
  warning ledger fails acceptance. Labwc does not qualify Hyprland visual rules.
- Package validation checks the staged/installed files, executable formats,
  dynamic library resolution and dependency metadata. A source recipe or a
  successful development-tree launch does not qualify an installed artifact.
  The supported qualification floor is Qt 6.11.2. Native CI selects that exact
  SDK for each architecture after the system-Qt portable seams. Build receipts
  record the selected Qt version; staging rejects older/mixed Qt libraries and
  requires the selected SDK's library root when testing an SDK build. This is
  SDK staging evidence, separate from installed Arch dependency qualification.
  The ops archive helper is a separate runtime executable, linked with
  libarchive, built with `cargo build -p gust-ops --bin gust-archive-helper`;
  installations using that contract must include it beside Gust in `/usr/bin`.
- Source recipes identify a full revision, fetchable URL and verified SHA-256.
  Artifact CI builds the verified extracted archive, then stages with the
  reviewed recipe; a checkout alias cannot qualify that source pin. Build
  provenance validates the canonical app-to-QML symlink and selected contents.
  Preparing a recipe does not publish a release or package. Both advertised
  Linux architectures need native compilation; desktop/provider qualification
  is recorded separately for each architecture rather than inferred.
- Raw logs, source receipts, screenshots and theme captures stay private and
  outside Git/public CI artifacts. Public checks expose sanitized counts and
  prerequisite categories only, never home paths, filenames or host identities.

Ownership: release owns shared orchestration/packaging, app owns app-local test
scripts and native model contracts, UI owns its feature-specific desktop checks.
New runtime helpers/dependencies must be handed to release before qualification.
