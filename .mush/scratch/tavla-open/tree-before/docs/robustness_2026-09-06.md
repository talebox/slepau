# Robustness 2026-09-06 — the findings and the decisions

> **Status: review 2026-09-06; Phases 0–4 and §6's suite repairs landed
> 2026-09-07**; swept 2026-09-26 at `c79826f0`, the LANLI rows' retired code
> and `conn/`'s split corrected in a second pass.

The review's index: every finding id the code cites, its ruling and pin, then
§5's decisions; the map, the patterns' instances, §4's tables, the per-finding
prose and the subsystem verdicts are git history. Ids are stable and cited from
code — `CHUNK-1/2/4` from `slepau/chunk/src/db/graph.rs`, `TAVLA-1/2` from
`slepau/talebox/tests/it/tavla_blind.rs`.

**The ten patterns (fix the class, not the instance):** P1 unreadable → absent →
fails open; P2 transient read as final (the 4xx taxonomy); P3 check-then-act
across an await/lock gap — re-validate in the critical section; P4 two processes
where one was assumed — `flock` + unique temp names; P5 `unwrap()` under a shared
lock → a poison cascade; P6 the ack outruns durability; P7 no deadline on the
wire; P8 unbounded buffering; P9 a proxy asserted, not the promise; P10 prose
outruns code.

## pool/

- **POOL-1** [DATA · high] — a read error no longer mints: only `NotFound` is
  `None`, `open_at` refuses to mint over any blob or head on disk, escrow's
  overwrite guard errors on an unreadable file — `6a820e49`;
  `tests.rs::an_unreadable_key_is_never_minted_over`.
- **POOL-2** [DEATH · high] — GC tolerates a carrier head it cannot resolve
  (skips, warns, counts `GcResult::unresolvable`), owner heads stay strict,
  `take_head` refuses `Junk` — `273608fe`;
  `tests_release.rs::a_junk_carrier_head_never_freezes_gc`.
- **POOL-3** [DATA · med-high] — `store::DirLock` (exclusive `rustix` flock)
  around head writes, `<name>.<pid>-<n>.part` temps, an unparseable
  `high.json` rebuilt from the newest believable head — `4a880460`;
  `pools_over_one_folder_never_both_accept_the_same_seq`.
- **POOL-4** [DEATH · med] — one journaled flip (`<binary>.flip.json`) that
  `Updater::heal()` re-enters from any point; an unreadable journal is an
  error, not "nothing in progress" — `392acfd8`; `release.rs`'s
  `POOL_FLIP_CRASH_AFTER` boots.
- **POOL-5** [DATA · med] — the first unbelievable owner head gates every
  deletion in its dataset (`GcSkipped::UnbelievableHead`); `enrolled.json`
  stops retroactive unbelief — `7794fd13`;
  `a_flipped_byte_in_a_mid_history_head_freezes_the_sweep`.
- **POOL-6** [SEC/DEATH · low-med] — `tree::walk` skips symlinks, fifos,
  sockets and devices by `symlink_metadata` — `7794fd13`;
  `tests_exit.rs::a_folder_walk_follows_neither_a_cycle_nor_an_escape`.
- **POOL-7** [DEBT · low] — `Boots::read` is fallible (fresh only on
  `NotFound`), every updater entry takes a `DirLock`, the heal ledger folds
  under the pool lock — `7794fd13`;
  `two_updaters_over_one_folder_never_both_flip`.
- **POOL-8** [DATA · low] — the dedup-touch and `delete_if_abandoned` take a
  `blobs/` lock of their own, never queued behind a head write — `7794fd13`;
  `a_touch_between_the_sweeps_look_and_its_delete_keeps_the_blob`.
- **Don't re-litigate:** the 5 provably unreachable `expect`s, poisoned-lock
  handling that fails safe, `now_secs`'s expect, `draw`'s `-inf` corner.

## client/

- **CLIENT-1** [DATA · high] — `Log::push_op`'s already-present branch
  replaces the whole entry (resource and base too): the op id is the write's
  identity — `f594b00f`;
  `journal/tests.rs::a_note_the_owner_never_heard_of_is_re_homed_in_the_log_it_drains_from`.
- **CLIENT-8** [DATA · med] — `Journal::drain` acks `covers[1..]` of every
  `FastForward`/`ConflictCopy` step as `Dropped` — the content landed under
  the head's op — `d4b73fcc`;
  `a_runs_drafts_leave_the_queue_when_its_head_drains`.
- **CLIENT-2** [DEATH · med] — the drain is a sliding window, `DRAIN_WINDOW =
  32` unanswered writes, one send freed per reply — `a3e7450a`;
  `conn::tests::a_reunion_of_a_few_hundred_notes_drains_through_a_narrow_wire`.
- **CLIENT-3** [DEBT · med-low] — the cap is applied during replay through the
  live log's `trim_tail`; nothing changes on disk — `6fde1547`;
  `the_tail_stays_bounded_across_a_reopen_and_what_was_let_go_never_goes_again`.
- **CLIENT-4** [LIE · low] — the renewal's reply channel lives in `run`, above
  the reconnect loop, and `Renewal::awaiting()` stops a live renewal reading
  as signed out — `cb022f2c`;
  `a_renewal_answered_after_its_session_died_is_the_next_sessions`.
- **CLIENT-5** [DEBT · low] — pins persist in a `pins` sidecar beside the
  fanout (tmp+rename, removed when empty) — `36aee921`;
  `blobs::tests::a_pin_outlives_a_restart`.
- **CLIENT-6** [DATA · low] — `write_restricted_with` (create_new, `0o600`,
  `sync_all`, rename, dir fsync); a failed fill removes its tmp and leaves the
  old file whole — `a75ef851`;
  `secret.rs::a_write_that_dies_halfway_leaves_the_old_key_whole`.
- **CLIENT-7** [DEBT · info] — the redrain window named at both sites and on
  `AWAITING_MAX` (the ring is per user, not per device); fixed in chunk: a
  content-identical stale base lands as itself — `e6eb5ece`, `fb319bc6`;
  matrix cell `redrain_past_the_ring`.
- **Don't re-litigate:** infallible-serialization `expect`s, `Cache`'s
  whole-file rewrite, `Pocket::save` skipping fsync; the journal core
  (append+`sync_data`, atomic compaction, torn-line replay, disk-before-UI
  ack) is solid — don't touch it while fixing CLIENT-1.

## dacru/

- **DACRU-1** [DATA · high] — the taxonomy is a pure `classify(status, text)`
  in `client/src/canon.rs`; 401/408/429 join the 5xx carve-out exactly as
  `Posted::from_http` does — `58cf1338`;
  `canon.rs::a_transient_4xx_keeps_the_op_queued`.
- **DACRU-2** [DEATH · high] — D9: FUSE ops answer from local projection
  state; the syncer's runtime owns the wire; reads wait `PATIENCE` then answer
  `EAGAIN`; writes journal and nudge; Ctrl-C retries the unmount — `971d52c0`
  and the D9 batch; `every_op_returns_when_the_node_stalls`.
- **DACRU-3** [DATA · high] — `dacru/src/outbox.rs`: the FUSE thread appends
  the `Action` to a journal before answering (a closed channel is `EIO`, never
  `.ok()`), and journal/outbox/key open before the mount — `49f6e3ec`;
  `a_dead_syncer_cant_black_hole_a_save`.
- **DACRU-4** [DEATH · med-high] — dirty bytes metered in `ensure_room`, notes
  capped at `MAX_NOTE` = 16 MiB, tree buffers bounded under `HOLD` = 1 GiB,
  every `offset + len` checked (`EFBIG`/`ENOSPC`) — `0687949c`.
- **DACRU-5** [DATA · med] — one compound `Op::Link { rewrite: bool }`
  (serde-default) draining bytes → rm → link; not link-first, because kurji's
  `tree/link` answers 409 on an existing name — `975172b6`;
  `a_rewrite_drains_as_one_op_bytes_first`.
- **DACRU-6** [DATA · med] — a "sent up to" mark (`ingest/<key>/sent.txt`, the
  manifest's blake3) written only after `send` answered — `12df38b2`;
  `watch.rs::a_send_that_failed_goes_again_on_the_next_quiet_pass`.
- **DACRU-7** [DATA · low-med] — D7: `write()`/`truncate()` growth is judged
  before the buffer moves, on the merged window (`stays_text`), answering
  `EINVAL` — `4caa3d4e`.
- **DACRU-8** [LIE · low] — the value ping applies through
  `World::apply_owner_value` under one lock hold, refuses a dirty note, sets
  `value_hash = fnv1a(value)` — `9fb26c79`;
  `a_value_ping_moves_the_base_the_next_save_rides`.
- **DACRU-9** [DEATH · low] — both rooms guard pagination: the empty page
  *and* the repeating same page — `5671e63a`.
- **Named residuals:** DACRU-8's flicker half stays deferred; `sync.rs` has no
  unit tests; a blob bigger than ~10 s of link needs a second `open` until
  `dacru pin`; `Waiting` stashes evict after 60 s; `send_blobs` treating a
  locally unreadable spool as the node's final refusal is still a silent-drop
  path.
- **Don't re-litigate:** `fs.rs`'s `lock().unwrap()`s (single-threaded
  dispatch), rename-over-existing answering `EPERM` (D8), parent cycles
  vanishing from `chunks/` but reachable via `.by-id/`.

## federation / wire / spine

- **FED-1** [DEBT · the big one] — D1: the wire carries `Wire::Key(SealedKey)`
  — the family key sealed to the joiner's node key, offered at approval iff
  the signed doc says member/root, retried on the beacon; the minted key is
  retired as `family.key.retired` — `084d8226`; the acceptance test asserts
  byte equality with the root's `family.k`.
- **FED-2** [SEC · high-blast] — fenced, not refused: a held doc that can't be
  read installs `Fed::closed` with no wire (`doc()` is `None`, every write
  refused); a box that never held one still boots solo — `80db06c0`;
  `fed_boot.rs::a_doc_that_cant_be_read_boots_the_box_fenced_not_solo`.
- **FED-3** [SEC · high-blast] — `push_to` takes the owner's name and refuses
  `peer.name != name`; a confirming beacon must carry `node == name` —
  `cc695e29`;
  `fed/tests/identity.rs::a_checkout_is_confirmed_only_by_the_owner_it_named`.
- **FED-4** [DATA · med] — (a) `checkout` POSTs the signed doc to the node's
  own gossip door (`Nudged::Took`, 15 s) and `reread_doc` closes moved
  sessions; (b) `Gossip::fence_owner` fences the old owner before the new
  accepts; (c) `PenWatch` joins the socket's three re-check points —
  `cc695e29`;
  `it/doc.rs::checkout_fences_the_node_running_here_before_it_returns`.
- **FED-5** [SEC · med] — `Node::heard` refuses a beacon whose `node` differs
  from the authenticated `from`; peers key by `from` — `cc695e29`;
  `a_beacon_in_another_nodes_name_is_not_that_nodes_heartbeat`.
- **FED-6** [DEATH · med] — `WRITE_SECS = 30` in three places (socket tune
  with keepalive and `TCP_USER_TIMEOUT`, the pump writer, `Link::send`), and
  `STALE_SECS = 40` lets a fresh claim replace a silent slot — `272fb75d`.
- **FED-7** [DEBT · low-now] — `SignedDoc::sign` ends with `fits_the_wire()`:
  over `WIRE_MAX_BYTES` is `Refused`, naming bytes and node count; realistic
  ceiling 17 nodes, pinned ≥ 12 — `80db06c0`.
- **FED-8** [DATA · low-now] — `spine_seal`'s version is read off the raw
  value before folding: a future format is `FromTheFuture`, torn bytes
  `Parse`, and an unfoldable held head refuses to boot instead of starting
  empty — `e9d3629b`.
- **FED-9** [DEBT · low] — `accept`/`sign` run under `Hold` (mutex then
  `DirLock` on `fed/`), `write_json` uses `part_of`, and `sign` reads the
  doc's own epoch as the base, refusing a stale one — `80db06c0`.
- **FED-10** [DEBT · low] — `revoked.json` is `{"counter","table"}` under a
  locked read-modify-write (`File::lock`), mtime-seeded from a bare table;
  hops are wired (`ResourceMessage.hops`) — `18acd3f4`.
- **FED-11** [DEBT · med] — addresses are real: `first_boot::my_addrs()` joins
  the doc at bootstrap (`TALEBOX_ADDR`, else the bound host), the joiner posts
  its own, `Ceremony::wired()` asks whether a road exists — `c7265359`.
- **Named residuals:** the ex-owner's fence window still journals nothing —
  walkthrough 4's replay tail stays degraded, printed by `test fed` as a
  pending leg (`docs/testing.md`'s two-node row); no vreji row for FED-2's
  closed refusals; auth's federation screen calls a closed box "on its own";
  zarci, on the spine but mounting no `Fence`, still takes writes on a fenced
  box; FED-6's app-level wedge is caught only by link replacement; FED-8 one
  layer down (`init::pool_head_bytes`); promise 17's cross-box leg (D5) rides
  FED-10's counter and stays `pending` until a two-box lane asserts it.

## auth + chunk + socket loop

- **CHUNK-1** [DEATH · critical] — D2: `Graph`/`DBChunk` are plain data under
  the DB guard, readers build lock-free views over an `Arc` clone, writers
  `Arc::make_mut`, `db::read`/`db::write` recover a poisoned guard, no
  `unwrap`/`expect` left in `db/{graph,dbchunk,def,view,mod}.rs` — `931ddd8e`;
  `db/tests_graph.rs::a_writer_relinking_under_a_listing_never_panics`.
- **CHUNK-2** [DEATH · critical] — nothing left to deadlock: there are no
  per-chunk locks; `modified` is `Graph::modified_dynamic`, one DFS over the
  snapshot — `931ddd8e`;
  `an_edit_climbing_against_a_view_descending_completes`.
- **CHUNK-4** [DEATH · high] — `Graph::put` id-walks upward and refuses a loop
  with a sentence; boot's `cut_cycles` cuts one link per loop with a `warn!`
  and a `chunk_cycle_cut` record — `931ddd8e`.
- **AUTH-1** [DEATH · high] — a shape table (`auth::claim_shape`) refuses at
  all three admin doors, `mint` drops a legacy bad claim, `authenticate`
  resolves revocation first, then shape, answering 401 with a sentence —
  `034cee5d`.
- **SOCK-1** [SEC · med-high] — a pinned `interval_at(now + PING_EVERY,
  PING_EVERY)` outside the loop, and on `Lagged` the credential is re-checked
  and the socket closed if revoked — `41fe492e`;
  `a_close_the_socket_lagged_past_still_closes_it`.
- **CHUNK-3** [DATA · med] — `DB::fast_forward(chunk, user, base)` checks and
  applies under one `&mut self`; `Ok(None)` falls into the ordinary conflict
  path — `a80b4cb5`.
- **CHUNK-5** [SEC · med] — D3: every `/page/{id}` answer (not-found too)
  carries `Content-Security-Policy: sandbox allow-scripts`; `/web/` sends
  `Access-Control-Allow-Origin *` because the module script and emoji font
  were CORS-blocked from the opaque origin — `eac08f9c`.
- **AUTH-2** [SEC · med-low] — boot folds (max per user) instead of replacing;
  `NotFound`, unreadable and unparsable each keep the table in force with one
  loud line — `74cf170c`.
- **CHUNK-6** [SEC · med] — **open**: the editor pane's `{@html}` preview
  (`Edit.svelte`, and the standalone `Preview.svelte` mounted by
  `preview.html`) renders a note's raw HTML on the app origin, cookie in
  reach; no decision taken (sanitizer, sandboxed iframe, or accept);
  `/page/{id}`'s sandbox and CSP (`CHUNK-5`) do not cover the app's own
  doors.
- **Don't re-litigate:** `chunks_put`'s delete-race unwrap and
  `verify_login`'s corrupt-hash expect kill a task, not the service; the rate
  limiter's keying; admin endpoints re-check the DB; the blacklist rejecting
  "maddie" is Scunthorpe.

## kurji/

- **MEDIA-1** [DATA · high] — `DB::add` re-checks `by_hash` under the write
  lock and joins the existing record as an owner; `by_hash` became `Tenancy {
  id, others }` — `02a958ab`;
  `a_second_record_for_known_bytes_joins_the_first`.
- **MEDIA-1b** [DATA · low-med] — the unlink moved under the guard
  (`DB::release_blob`); `blobs::land` keeps its temp so the door can `settle`
  it under the same write guard as its `add` — `32859459`.
- **MEDIA-2** [DEATH · med] — `conversion_service` takes a `oneshot` gate from
  maintenance; `clean_parts(since)`/`cache_sweep(db, since)` spare entries
  with mtime ≥ the sweep's start — `85cfb258`.
- **MEDIA-3** [DEATH · med] — raster weight is `clamp(⌈probe.pixels() /
  SLOT_PIXELS⌉, 1, cpus)` with `SLOT_PIXELS` = 16 MP; the 250 MP ceiling runs
  alone — `fea702fb`; `a_burst_of_big_rasters_stays_inside_the_decode_budget`.
- **MEDIA-4** [DEBT · low-med] — `def::orphan_sweep` counts orphans at once
  and removes only past `MEDIA_HISTORY_WINDOW_SECS`, with a `media_orphans`
  vreji row; `ingest::have` answers from the index — `32859459`.
- **MEDIA-5** [DEATH · low] — `DB::purge_tasks` takes queued work off with an
  answer (`410 Gone` for a deleted file, `503` for a vanished conversion) —
  `32859459`.
- **MEDIA-6** [DEATH · low] — `WEBP_MAX_DIMENSION = 16383` with `normalize`
  fitting every webp target; the serve path's rewind is `?` — `32859459`.
- **Don't re-litigate:** `tool.rs` (no zombie path), `.part`+rename atomicity,
  defensive planner parsing, optional ffprobe JSON, X-Accel URI building, lock
  ordering (`db` → `media`).

## vreji / tavla / lanli / progra / lasna

- **TAVLA-1** [SEC · high] — `auth_required` on both `/v1/{*rest}` spellings,
  `DefaultBodyLimit::max(BODY_MAX)` (2 MiB, 413) with `forward` reading
  through `Bytes::from_request`, and the two-tier governor — `8ddcc3c4`;
  `slepau/tavla/src/lifecycle.rs`.
- **TAVLA-2** [DEATH · high] — the registry record is the pen: `Drop for
  TurnState` finishes an unfinished turn, both spawn paths go through
  `spawn_driver` (`catch_unwind`), `stop_turn` signals then evicts after
  `STOP_GRACE` = 5 s, `Turns::reaper` reaps at `TURN_TTL` = 15 min —
  `c4a69a46`.
- **TAVLA-3** [DEATH · high] — `connect_timeout(10 s)` + `read_timeout(300 s)`
  (idle, not total), both `AppConfig` knobs, one plain `wire_sentence` —
  `b9ddd22b`.
- **TAVLA-4** [DATA · med-low] — `common::init::write_atomic` for every save,
  a parse check of the existing file first, `InvalidData` counts as a
  collision — `2e7c3f39`.
- **VREJI-1** [DEATH · med] — the handler runs `spawn_blocking` behind a
  one-entry cache (`SCREEN_TTL_SECS` = 30, errors never cached), bounds the
  seal ruler to `HISTORY_WINDOW_SECS` = 90 days plus the newest seal —
  `5f59e4ac`. Honest limit: sonnerie has no time index, so CPU is still one
  pass per key's history; a real CPU bound needs beacon retention.
- **VREJI-2** [DEBT · low-med] — `cached` wraps testable `cached_in(cache,
  key, now, compute)`: retain inside `CACHE_TTL_SECS` = 30 s, cap at
  `CACHE_MAX` = 64, oldest dropped — `bc8fc4cd`.
- **VREJI-3** [DEBT · low] — the writer runs each batch through
  `spawn_blocking`, surviving a `JoinError`; `record_json` returns
  `Option<Value>` via `get_checked` (an unknown column is one `error!`) —
  `a5f5614a`.
- **LANLI-1** [DEBT · low] — **retired (swept 2026-09-26):** the accept-flow
  TOCTOU died with the card machinery at lanli's seam 4; nothing carries the
  shape today. Keep the P3 fix shape if it recurs.
- **LANLI-2** [DEBT · low] — **retired (swept 2026-09-26):** the long `derive`
  under `LockedAtomic<DB>` is a `#[cfg(test)]` helper now and the sweep
  derives a page at a time under its own read guard. Keep the P5 shape for
  whatever lock is longest now.
- **PROGRA/LASNA** — nothing urgent: progra's 200 MB bodies are buffered in
  RAM behind login and refs live in memory between backups (a re-push heals);
  lasna's constant-time compares, capped handshakes and `Pending` drop-guard
  hold, and one 8 KiB `peek` fails a trickling client (fine behind nginx).

## web/

- **WEB-1** [LIE · high] — D6: `honesty_status` no longer mutes — a reported
  drop is a fact whoever passes `watching_socket`, which now only decides
  whether *silence* may be called "Home ✓"; the channel is hue, not jam —
  `1ec7ab2e`; canonical wording in `docs/ui/chrome.md` §"The gear is the
  status".
- **WEB-2** [DATA · med-high] — the queue holds `{id, text}`; `transmit()`
  arms the 15 s clock only when the bytes leave and drops any entry whose
  callback is gone — `e7dd9510`; `a write queued while disconnected is never
  reported failed and then sent`.
- **WEB-3** [DEATH · high] — `mount_island`'s flow moved to a svelte-free
  `stranded.js`; a failed import gets a plain-DOM island with a Reload button,
  and re-tapping the link retries — `a7aef78a`.
- **WEB-4** [LIE · med] — a close before open counts a refusal; two in a row
  call the injectable `probe` (a 401 or a `public` answer is signed out);
  `signed_out$` clears the reconnect timer and `wake()` is the click-free
  return — `e7dd9510`.
- **WEB-5** [LIE · med] — a per-subscription `request_on_reconnect: true`
  re-requests a `request_on: false` view on every reconnect, never the first
  open; wired on `chunks/<id>` — `e7dd9510`, `b50546df`.
- **WEB-6** [DATA · high] — the decision is a pure `pages/autosave.js`:
  transient is exactly the socket's own give-up sentences, and a true refusal
  reverts only after the typed text goes to the clipboard with a card saying
  so — `bab86546`.
- **WEB-7** [DEBT · low] — `web/lint_islands.js` refuses literal cross-island
  `<Link to>`/`navigate()`/`href` (runs in `build web` and `yarn test`), and
  the vendored `Link.svelte` refuses at dev time — `7e47d620`.
- **WEB-8** [LIE · low] — (c) fixed: a rejected `socket_send` answers through
  `_refuse` with the node's own `{id, type: "Err"}` shape; (a), (b), (d), (e)
  stand as named — `c600dbc0`.
- **Named residuals:** the `value/<anything>` diff-view re-request (beside
  CHUNK-5); WEB-8's flat 10 s first reconnect, unordered per-frame
  `arrayBuffer()` awaits, stale view-requests replaying after on-open, and the
  island-swap announce race; WEB-2's zombie can still duplicate one write
  while the socket is down; a *computed* `navigate(x)` into another island is
  caught by neither WEB-7 half.
- **Don't re-litigate:** the SocketDB lifecycle inversion (don't redesign it
  to fix WEB-2), the callback map not leaking, and no service workers / no
  web-side write queue — the journal is Rust-side by design.

## 5. Decisions — ratified by the owner, 2026-09-06; execute, don't re-litigate

- **D1 (FED-1): the family key travels — option (a), ONLY.** Sealed to the
  joiner's node key over the enrolled wire at approval time, gated on the tier
  the just-signed doc records (the doc is the authority, never UI state). No
  `keys_for` rewording, and the admin-carried artifact is rejected — an invite
  is minted before the joiner has any key, so it would carry the family key
  effectively plaintext through QR/chat.
- **D2 (CHUNK-1/2/4): structural.** Immutable graph snapshots under the DB
  guard, props computed lock-free, per-chunk locks deleted, cycles checked by
  id-walk. The minimal fix is rejected: a lock-ordering invariant held by
  discipline is the thing this codebase has already proven it can't hold.
- **D3 (CHUNK-5): sandbox, the cheap way.** `Content-Security-Policy: sandbox
  allow-scripts` (no `allow-same-origin`) — an opaque origin: raw HTML
  renders, scripts run without cookies or same-origin API reach. Private
  `/media` embeds in pages lose credentials; the upgrade is a cookie-less
  pages origin in `routes.toml`.
- **D4 (POOL-3): signed — `rustix`.** Already in `Cargo.lock` transitively, no
  `unsafe`, maintained; not `fs2` (dead since 2018).
- **D5 (promise 17): rides FED-10's monotonic counter** on the union gossip
  hop, never the promise-16 transport — a security floor never queues behind a
  feature; the peer refuses the reconnection. Stays `pending` until a two-box
  lane asserts it.
- **D6 (WEB-1): the gear is the status.** A gear is always on screen, the
  machine is the only status surface in every door (plain browser included),
  and the channel is hue, not jam; canonical in `docs/ui/chrome.md`.
- **D7 (DACRU-7): incremental growth validation, with a carry-over tail** (a
  multi-byte char may straddle two `write()`s); refuse only a sequence that
  can never resume into valid UTF-8 — breaking `cp` of a binary into `chunks/`
  is the feature working.
- **D8 (dacru rename): the anti-clobber stays.** `mv` onto an existing note
  keeps answering `EPERM`; the escape hatch is named in `docs/dacru.md`.
- **D9 (DACRU-2): the bigger rewrite — do it right.** FUSE ops answer from
  local state only; the syncer owns the wire. Multi-threaded fuser + bounded
  pool is rejected (freeze-risk into poison-risk); the `get_raw` deadline
  lands first, as its own commit.

**Open suite repairs:** P9's once-a-release `promises.toml` mutation spot-check
("delete the mechanism, watch the test fail") — promise 5 survived because
nobody ran one — and the blind-authored matrix cells still owed: the flip window
(FED-4), revocation on a chatty socket (SOCK-1), reunion with a deleted home
(CLIENT-1 end-to-end), a second process sealing beside the daemon (POOL-3).
