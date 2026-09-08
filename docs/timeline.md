# The timeline — from here to a box the family moves into

> **Status: plan, ratified 2026-09-06.** Solo owner + agent waves, phases with
> hard gates, no calendar. Written against `docs/robustness_2026-09-06.md`
> (findings + §5 decisions, all nine ratified) and every design/record doc in
> `docs/`. This doc is the orchestration layer: it points at ledgers, it does
> not restate them. When a phase lands, flip its gate line to ✅ with the date
> and move on.

The one-sentence trajectory: **the mechanisms are built (chapters 1–3,
federation M0–M5, anchor M0a–M7); what remains is making them robust, honest,
visible, and quiet — in that order — then proving it on real hardware and
moving the family in.**

---

## 0. What "done" means

Ratified by the owner, 2026-09-06. Every gate below serves one of these:

1. **Robust as designed.** Every finding in `robustness_2026-09-06.md` is
   fixed red-first or explicitly named *ugly-but-fine*; the ten patterns are
   extinct in new code.
2. **The library moves in.** A day-one user ingests an entire photo/notes
   library through any door — `dacru ingest/watch`, the app, the Takeout
   importer — without babysitting it, and the safety screen is green after.
3. **Every slepau just works.** chunk, kurji, tavla, lanli, dacru, auth,
   vreji, progra: the day-to-day paths are seamless, no dead ends (a
   forgotten password has a road; deleted notes have a trash; history has a
   door). Rollback/history is carried into the UI *tastefully* where a
   day-to-day user would reach for it — chunk especially.
4. **Notifications arrive** — updates, shared chunks, conflicts, lanli
   questions — on Android, web, and desktop. Few by design (promise 16's
   budget).
5. **The voice is right.** Ceremonies and UI are terse and out of the way;
   the gear is the only ambient status (D6); words are the exception.
   `first_boot.rs` is the reference voice everywhere.
6. **Proven.** `promises.toml` all kept (or a deliberate deferral re-ratified
   at the end, never a silent absence); matrix floors A+B green; a webview
   lane exists; the camping-trip acceptance passes on real hardware.
7. **Clean house.** Docs match code, atlas fresh, no dead code, no stale
   status headers, ledgers emptied or re-dated.

**Explicitly after 1.0** (taste passes beyond *solid* also come after): see §4.

**Standing rule (owner, answer 5):** everything admin-only that isn't on a
day-to-day user's path stays terminal-only. Recovery kit, drills, release
staging/publish/rollback, spine surgery: CLI forever. The UI gets *status*
(vreji Verdict, the update strip) and *day-to-day* history/undo — nothing
bureaucratic.

---

## 1. Where we stand (2026-09-06)

- Built and recorded: plan chapters 1–3, federation M0–M5, anchor M0a–M7,
  auth roles, recovery/escrow/exit hatch, release lane incl. the gate wave,
  the kurji planner phases 1–6, app offline story, dacru M0–M2 + history.
- Promises: 8 kept, 8 covered-with-named-pendings, 1 (16, notifications)
  entirely open.
- The robustness review just landed — **review only, nothing fixed yet**
  beyond the ledger edits already sitting uncommitted in the working tree
  (the ⚑ pendings in `promises.toml`, D6/D7/D8 named in `chrome.md` /
  `offline.md` / `dacru.md`).
- The tavla sync rewrite **landed** (`d59edf29`..`c8217e20`); its remaining
  tail is performance (Phase 3, or Phase 0's rider while context is warm)
  and the TAVLA-1..4 absorption check.
- Three librarian findings sit RED in `docs/matrix.md` (LAN-R1..3, hunted
  against the *groups* design) — and `075f577e` landed the *shelves* design
  the same day, which may retire the promises two of those cells assert.
  Reconcile before fixing.
- The live deferral ledgers, per the 2026-08-26 triage retirement: pool
  `TO_FIX.md` (#2 re-seal CPU, #4 zeroization, #5 escrow AAD, #7 wontfix,
  #8 → wire), `app/TO_FIX.md` (device-only items + the checklist),
  `slepau/lasna/TO_FIX.md` (deploy-only items + the nginx sites drift).
  Their items are placed in phases below — the ledgers stay authoritative.
- Known-stale prose: `talebox_release.md` §"What is deliberately not built"
  (the gate wave landed), `talebox_plan.md` §Custody escrow note.

---

## 2. How to run it

- **Phases gate sequentially.** A phase's gate is green before the next
  phase's dependent work starts. Named overlaps only (each phase lists them).
- **Agent waves, disjoint write scopes.** Within a phase, items are
  independent unless noted — batch them into one parallel wave per the
  robustness doc's rule; the orchestrator synthesizes and commits per seam.
- **Red first, fix second, commit test+fix together** for every known
  finding. The blind rule (AGENTS.md) applies only to Phase 8's hunt cells.
- **Validation ladder per AGENTS.md**, cost-ordered; `test fed` / `test e2e` /
  `test app` only where a gate names them, once, with the reason stated.
- **End of every phase:** reconcile `promises.toml` (flip pendings the phase
  closed, add any it opened — a named absence, never a silent weakening),
  `atlas render` if routes/stores/links moved, and re-date any doc the phase
  made true or false.
- **Decisions are ratified** (`robustness_2026-09-06.md` §5, D1–D9). Execute,
  don't re-litigate.

---

## 3. The phases

### Phase 0 — land what's in flight (days)

Goal: a clean tree, an honest ledger, no red tests aging in the matrix.

| Item | What | Refs |
|---|---|---|
| Close the tavla landing | The rewrite is merged; what's left: run `tavla_sync.md`'s acceptance ritual, and verify TAVLA-1..4 are absorbed (auth+cap+limiter on the `/v1` passthrough, no leaked turn/pending can lock a conversation, lanli-grade client timeouts, tmp+rename saves) — anything not absorbed becomes a Phase 2 line | `docs/tavla_sync.md`, TAVLA-1..4 |
| Reconcile the librarian reds | LAN-R1..3 were hunted against the *groups* design; the *shelves* design (`075f577e`) landed after. Per cell: promise retired by the shelf doc → retire the cell with a note; promise stands → fix red-first (LAN-R2's doc-vs-code call included). The "named, not asserted" trio (`by-date/` mtime fallback, `LISTING_CAP` knob, budget-zero probe) gets the same triage | `docs/matrix.md` §librarian re-hunt, `docs/lanli.md` |
| Commit the ledger honesty | The ⚑ pendings (5 → FED-1, 12 → WEB-1, 17 → SOCK-1) and the D6/D7/D8 doc namings are already written in the working tree — review, run `promises.rs`, commit | robustness §4 Phase 0; uncommitted diff |
| Prose-vs-code comment fixes | The pure-comment P10 items: `fenced.rs` "no window" scoped per-process, `blobs.rs:16`, pool `TO_FIX.md` #8, `release.rs:1544` — unless the code fix lands in P1/P2 anyway | robustness P10 |
| Stale doc sections | `talebox_release.md` gate section (the wave landed), `talebox_plan.md` custody/escrow note | survey findings |
| Dedup residuals | `optics render` (favicons after samn's hue move); re-run `test app` once | `docs/dedup_2026-08-30.md` header |

**Gate:** ✅ 2026-09-06 — clean tree · `agent check` + `agent fmt` ·
`promises.rs` green · `test matrix` green · `test app` re-run green ·
`optics render` clean. Two riders on the tavla item: the by-hand ritual
(`tavla_sync.md`, two browser tabs, a real upstream) stays the owner's,
and the TAVLA-1..4 verify found only 2's streaming-disconnect half
absorbed — everything else moved into Phase 2's row, verbatim.

*Optional rider while tavla context is warm:* pull Phase 3's tavla
performance item forward. Owner's call; don't let it stall the gate.

---

### Phase 1 — stop losing data (≈1–2 weeks)

Goal: the `[DATA]` highs are dead. This is the cheapest insurance in the plan
and it protects the promise the product is named for. Execute robustness
**§4 Phase 1 verbatim** — the table there is the work order:

CLIENT-1 (Fresh re-home through the real `drain`), DACRU-1 (the five-line
4xx carve-out), DACRU-3 (journal before ack; journal opens before mount),
DACRU-5 (Link before Rm), MEDIA-1 (dedup under the write lock + refcounted
delete), POOL-1 (strict `read_key`, no mint over a non-empty store), POOL-3
(`rustix` flock — D4 signed — unique `.part.<pid>` names, `high.json`
recovery), CHUNK-3 (re-check base in the critical section), WEB-6 (never
revert the editor on transient failure), CLIENT-6 (tmp+rename for secrets).

Riders (XS, same theme, from `persistence.md` §Gotchas): `cache.json` gets
tmp+rename; `save_db` fsyncs before rename.

**Gate:** ✅ 2026-09-07 — `cargo test -p pool -p client -p kurji -p chunk`
(111 · 135 · 250 · 117) · dacru's suite (91) plus the `mount_*` its · `test
matrix` (10) · `agent fmt` + `agent check` clean · `promises.rs` green with the
new covers. Every row landed red-first, one commit per finding
(`f594b00f`..`49f6e3ec`; robustness §4's Phase 1 table carries the hashes,
§3's entries the tests). Two riders on the way: CLIENT-8 (a run's covered ops
never left the queue — a conflict copy per draft on reunion) found and fixed
in flight; MEDIA-1b (delete-vs-add ordering) found, named, parked for Phase 4.
DACRU-5 landed as one compound op (link-first was never viable: kurji answers
409 on an existing name). §6 item 3 landed inside CLIENT-1; §6 item 2 (the
junk-manifest release test) lands inside POOL-2's fix in Phase 2, where the
robustness doc's own table puts it.

---

### Phase 2 — stop dying (≈3–4 weeks; the heaviest phase)

Goal: no ordinary contention, hostile input, or slow peer can kill or wedge a
service, a mount, or the updater. Execute robustness **§4 Phase 2** with the
ratified shapes:

| Item | Ratified shape |
|---|---|
| CHUNK-1/2/4 | **D2 structural**: immutable graph snapshots under the DB guard, props computed lock-free, per-chunk locks deleted, cycles by id-walk. The biggest single item in the plan — give it its own agent wave and review pass |
| DACRU-2 (+3 interplay) | **D9 the bigger rewrite**: FUSE ops answer from local state only, the syncer owns the wire. The `get_raw` read deadline lands first as its own commit |
| AUTH-1 | typed claims at the edit door; `UserClaims::from` answers 401, never panics |
| SOCK-1 | pinned interval outside the loop; validity re-check on `Lagged` |
| POOL-2 | accept-time manifest validation + GC mark tolerance for carrier heads |
| POOL-4 | journaled, idempotent updater flip; heal at boot |
| DACRU-4/9 | metered dirty bytes, checked arithmetic (EFBIG/ENOSPC); pagination guard |
| MEDIA-2/3 | boot sweeps sequenced before the conversion service; pixel-priced decode weights |
| VREJI-1 | `spawn_blocking` + cache + bounded reads on `/safety` |
| FED-6 | keepalive + write deadline; a fresh authenticated dial replaces a wedged link |
| WEB-3 | catch the island import; "reload to continue" sentence |
| TAVLA-1..4 | ✅ 2026-09-07 (`8ddcc3c4` `c4a69a46` `b9ddd22b` `2e7c3f39`). Phase 0's verify (2026-09-06): the rewrite absorbed only 2's streaming-disconnect half (the driver runs in its own task). Still open — 1 whole: `/v1/{*rest}` reaches the upstream logged-out (`forward` never rejects `public`), bodies buffer at `usize::MAX`, no rate limiter; 2's tail: no `Drop` guard on `TurnState`, no TTL reaper, the non-streaming handler runs inline so a client disconnect leaks the turn (its `post_upstream` await has no cancel arm; spawned drivers uncaught on panic); 3 whole: the upstream chat client has no connect/idle timeouts — lanli's is the reference; 4 whole: `save_conversation` writes in place, and `get_or_create_conversation` reuses an `InvalidData` id so the next save overwrites the truncated transcript |

**Gate:** ✅ 2026-09-07 — per-crate tests (pool 119 · client 135 · dacru 105 ·
kurji 254 · chunk 126 · auth 97 · common 181 · vreji 48 · tavla 140 · lanli 85 ·
web 409) · `cargo test -p talebox` lib + it, 166, POOL-4's real-process
kill-injection included · `test matrix` (10) · `agent fmt` + `agent check`
clean · `promises.rs` green with promise 17's socket floor closed and the new
covers. Every row landed red-first (robustness §4's Phase 2 table carries the
hashes, §3's entries the tests and the deviations). The two structural items:
D2 chunk in `931ddd8e` with a separate review pass and its fixes
(`a85fcc8b`..`2ff20b18`); D9 dacru in `971d52c0`..`55281c3f`, the `get_raw`
deadline first as its own commit, and one flaky two-machine cell run down
afterwards (e9fb5f38). Named deviations, all recorded in §3: POOL-2 vets
carrier heads at the door but does not require manifest resolvability there
(gossip's "the missing manifest is the want"); TAVLA-1's door answers 403,
the repo's `auth_required`; TAVLA-3 took lanli's timeouts, not its probe and
backoff. Found on the way and parked: MEDIA-1b (Phase 4, with MEDIA-4), the
`close_all` gap beside FED-4, `delete_conversation`'s own 409.

---

### Phase 3 — stop lying, and show what already exists (≈1–2 weeks)

Goal: the UI tells the truth, and the finished backends users would reach for
get their pixels. One frontend wave, one review pass. This is the "last-mile"
phase.

**Honesty (robustness §4 Phase 3, with D6):** ✅ 2026-09-07 — every row
landed red-first (robustness §4's Phase 3 table carries the hashes, §3's
entries the tests and the deviations).

- ✅ `1ec7ab2e` WEB-1 per **D6**: the gear is the status — always on screen, every door,
  plain browser included; `honesty_status` stops muting on
  `watching_socket: false`; no badges, no pills, no per-island Status.
  Canonical wording: `docs/ui/chrome.md` §"The gear is the status". The
  channel is hue, not jam; signed-out is one bottom-left act, not a status.
- ✅ `e7dd9510` WEB-2 (queue↔timeout reconciliation — "queued, will send" is the honest
  grey-check), WEB-4 (401 discrimination — the probe, `signed_out$`), WEB-5
  (`request_on_reconnect` for `request_on:false` subs — wired on the editor's
  view, deliberately not on its diff: chunk answers a bare `value/diff` with
  the whole value; a refusal rides Phase 4 beside CHUNK-5), ✅ `c600dbc0`
  WEB-8c (forward bridge refusals — in `app/src/bridge.js`).
- ✅ `cb022f2c` CLIENT-4 (renewal survives reconnect), ✅ `36aee921` CLIENT-5 (pins persist).
- ✅ `12df38b2` DACRU-6 (watch send-watermark), ✅ `9fb26c79` DACRU-8 (value-ping hash).
- ✅ `74cf170c` AUTH-2 (merge-not-replace at boot), ✅ `bc8fc4cd` `a5f5614a` VREJI-2/3. (TAVLA-4 moved to
  Phase 2 — the rewrite didn't absorb it.)
- ✅ §6 item 4: `ever_opened` is used (it decides "is this open a reconnect").

**Last-mile surfaces (backends finished, zero pixels today):**

| Surface | What lands | Refs |
|---|---|---|
| ✅ `b50546df` **chunk trash + history** | The flagship of the owner's "carry rollback/history into the UI tastefully" rule: a trash view with restore (`/trash`), a history door on the editor (`/history/{id}`, the 32-step/30-day window), undo receipts following the lanli/kurji receipt-card pattern (`6da8dc63`). Landed as drawn: `/trash` watches `views/trash` with one Restore per row, the editor's toolbar grew one quiet icon that lands on the steps back (each opening to a folded diff of what that write changed, `Restore this`), a delete files a receipt (`Deleted "Grocery list"` — Undo, Got it) in Well, Graph and Conflicts; Tab indents, Test.svelte is gone | `slepau/chunk/src/serve.rs`; dacru already has the verbs |
| ✗ kurji's history seams | Same pattern only where it earns itself (deleted-media receipt with restore window if the backend allows; otherwise stop) — chunk first, kurji second, nobody else begs. **Stopped 2026-09-07, named refusal:** kurji has no restore window — a last-owner delete drops the row and unlinks the bytes at once (`DB::del`, `media_delete`), no tombstone, no grace; the only undo is `POST /tree/undo` over tree names, and `docs/anchor.md` names a record's own delete as the exception. A receipt with Undo would lie. Found on the way (Phase 4's kurji row): a tree undo after a last-owner delete re-links a name at nothing | owner answer 5 |
| ✅ `74080f6e` login's dead end | "Forgot?" path on `/login` pointing at the admin-minted reset link — the road existed end to end (People → Reset link → `/login/invite`'s new-password form); a quiet Forgot? now opens `/login/reset` with the one true sentence, and the old Reset tab folded into it | `docs/ui/plan.md` L293 |
| ✅ `fcf535d6` `reclaim` wiring | `users/{id}/reclaim` exists server-side; wire it into Users — the box lists no departed names, so the hand-over confirm lives where a departed name's refusal already lands (the New-user dialog), super only | atlas gap B6 |
| ✅ `1b2e8738` chrome search overlay | `docs/ui/plan.md` step 7 — the planned, unbuilt chrome piece. Landed: one overlay mounted by the shell, Ctrl-F anywhere, `Here` ↔ `Everything`, sources a lazy export beside `default` in each island's seam, every hit an `/x/{id}` link; chunk's own Search.svelte is gone. Two seams it exposed ride Phase 4: a local `/x/{id}` routes every id to chunk's page (kurji hits land wrong), and kurji's search asks a resource tail the server ignores rather than knows | `docs/ui/plan.md` |
| ✅ `Resolve.svelte` | step 8 — local-first (the 307-following phase waits for the doc layer). Landed: the id's shape says its kind (two quints chunk, four kurji), the registry's `inline` says who renders it, the view is a lazy `Inline` export beside `default` in the island's seam; `resolve_links` mounts it *inside* the existing anchor on chunk's rendered page, so the link's own words are the loading state and the fallback — never a hole; `InlineNote` over HTTP with a one-minute cache, `InlineMedia` on the pre-warmed tile key | `docs/ui/plan.md` |
| ✅ `6da2c775` **tavla performance** | Faster-than-4 Hz *feel*: letter-reveal animation over the throttle (or raise the cadence), and incremental markdown rendering so long answers — ``` code blocks especially — never crawl or jump the screen. Landed client-side only: `lib/reveal.js` reveals the tail between two states a few characters a frame, paced to the measured cadence, always a prefix of what the box sent (decoration, per `tavla_sync.md`); `lib/markdown.js` keys blocks by offset and re-lexes only the tail; `PING_EVERY` stays 250 ms; 21 tests | owner answer 3 |
| ✅ chores | `Edit.svelte:344` not-implemented action (it was Tab itself — now indents/outdents a selection, `b50546df`); remove/route `Test.svelte` (removed); the three `docs/ui/plan.md` L301 dedups — login?path= (already one helper, `login_href`), profile-photo upload out of chunk Settings (already in auth's Account), drawer/user-card (`c6f36dcf`: the standalone-door identity block lives once in the chrome's drawer); vreji dash reorder (already matches `docs/ui/vreji.md`); vreji countries: already dropped, no code remains | inventory C |

**Gate:** ✅ 2026-09-07 — `yarn test` 505 (`honesty.test.js` incl., 409 →
505) · per-crate tests (client 137, 170 with `--features conn` · dacru 109 ·
auth 102 · vreji 50 · common 185 · chunk 126 · tavla 140 · samn 15 · talebox
lib 211 + it 166) · `agent web` built · `agent check` + `agent fmt` clean ·
`atlas render` (11 apps, 18 route spaces, 79 links, 0 unmatched) · `test
matrix` (10) · `promises.rs` green with promise 12's browser pending closed
and the new covers (2, 11, 12, 17). One frontend wave (`12df38b2`..`1b2e8738`,
`e982ba2b`) and two review passes with their fixes as their own seams
(`36123aae`, `90e442ef`: a receipt whose Undo would have targeted the wrong
step, history panels keyed by a number that shifts, a stale 401 after a
reconnect, a write while signed out, the pins sidecar's fsync, a one-off
write's let-go). Named on the way, all for Phase 4: chunk's `value/<anything>`
and kurji's `paged/<anything>` tails are ignored rather than known; a local
`/x/{id}` routes every id to chunk's page; the revocation fold has no lock
across its RMW; kurji's tree undo after a last-owner delete. One rider stays
the owner's: the by-hand pass through every door (app, browser, dacru) with
the wire pulled — the gear says so, nothing lies, nothing typed is lost — no
lane here opens a browser.

---

### Phase 4 — the federation seams (≈2–3 weeks)

Goal: the promises that cross boxes hold, and the key actually travels.
Execute robustness **§4 Phase 4** with the ratified shapes:

- ✅ `084d8226` (merged `2a03060a`) **FED-1 per D1**: the family key travels sealed to the joiner's *node* key,
  over the enrolled wire, at approval time; delivery gated on the tier the
  just-signed doc records; the invite defaults to blind; the member approval
  says the consequence in ceremony voice. `keys_for` becomes honest by the
  key traveling. §6 item 1 (key-equality assertion) is the acceptance test.
  Two named shapes: a joiner is never on the wire at approval, so the beacon
  is the retry (a key fingerprint rides it; the pen re-offers until they
  agree); the minted key is retired beside the household's, not refused,
  since a box seals empty DBs before any key can land. Found on the way,
  FED-11: a product join records no addresses, so no wire forms until an
  operator signs one in — its own row below.
- ✅ FED-2 `80db06c0` (fail closed on an unverifiable doc — fenced, reads served:
  `DocSource` philosophy at boot), FED-3 `cc695e29` (the one-line named-owner check), FED-4 `cc695e29` (checkout nudges the
  daemon synchronously through its own gossip door; the flip fences the *named* old
  owner before it signs; the lagged `close_all` closes), FED-5 `cc695e29` (beacon identity = authenticated `from`), FED-7 `80db06c0` (fit-at-sign;
  seventeen realistic nodes is the ceiling), FED-8 `e9d3629b` (spine seal version fence; unparseable = refuse, never boot-empty —
  §6 item 5 rode it), FED-9 `80db06c0` (serialized sign/accept, plus a stale-base refusal the lock alone didn't give), FED-10 `18acd3f4` (monotonic
  watermark counter in the file body under a lock; `hops` kept and wired).
- ✅ `18acd3f4` **Promise 17 per D5**: the revocation watermark rides FED-10's counter on
  the union gossip hop (never beacons, never promise 16); its pending now says
  exactly what travels and what the two-box lane still has to assert.
- ✅ Walkthrough 4's replay tail: **kept degraded, re-ratified 2026-09-07** —
  FED-4's confirmed delivery shrinks the window it covers; the doc and
  `test fed`'s pending line say so.
- ✅ POOL-5/6/7/8 `7794fd13`, CLIENT-2/3/7 `a3e7450a` `6fde1547` `e6eb5ece` (the ring cell's
  edit half went red and chunk fixed it, `fb319bc6`), MEDIA-4/5/6 + 1b `32859459`, DACRU-7 per **D7** `4caa3d4e` (EINVAL with
  the carry-over tail, named in `docs/dacru.md`), D8 already named, CHUNK-5
  per **D3** `eac08f9c` (`CSP: sandbox allow-scripts`, tradeoff named in docs; the
  `/web/` block needed a CORS header the probe found; CHUNK-6 named: the
  member app's own `{@html}` of raw notes — a decision, not taken),
  WEB-7 `7e47d620` (the navigate() lint in `build web` + `yarn test`, and a dev-time `Link` refusal).
- ✅ `87f8ea80` `ab763d1a` Persistence residuals: auth `max_age`/default claims out of data
  (`talebox spine <service> config` is the knob; a box restored from a head
  comes back on code defaults); the retention sweep (vreji by knob, samn to
  five-minute means after a year).
- ✅ `b615222c` Found by Phase 3: a local `/x/{id}` asks each kind's face in turn
  and serves the first answer — kurji hits landed on chunk's page.
- ✅ `c7265359` `d1fa45a0` FED-11 (found by FED-1): the join records addresses
  so a wire forms without an operator's hand — the founder's door at epoch 1,
  the joiner's in its join, `wired()` = "can a wire form", the screen prints
  the road or says there is none; on the way, auth signs on the node's own
  `Fed` (a click enrolls at once, not at the next re-read), and both flip
  doors — the web flip and `doc checkout` — plan on the doc in force and
  refuse when raced instead of tiebreaking an enrollment away.

**Gate:** ✅ 2026-09-07 — `agent check` + `agent fmt` clean · `cargo test
--workspace` green (pool 129 · client 172 with `--features conn` · dacru 66+50 ·
kurji 267 · chunk 129 · auth 118 · common 220 · vreji 50 · samn 15 · tavla 140 ·
lanli 85 · talebox lib 232 + it 170) — one cell trailed its ping under
full-workspace load, kurji's delete-mid-conversion, and was fixed by ordering (`caa45cef`),
not by loosening · `yarn test` 520 incl. the new island lint · `agent web`
built · `test matrix` 12 (the ring cell green on both legs) · `atlas render`
unchanged · `promises.rs` green with promise 5 closed and 17 rewritten ·
`agent nginx` every flavor · **`test fed --m1` once, at the end, for the
federation batch** (the stated reason: FED-1..11 + promise 17 change the
wire): nine of nine M1 checks on the merged tree. FED-1 landed on its own
worktree branch (`084d8226`) and merged at `2a03060a` with two conflicts,
both "both sides added"; the rest one commit per finding or per file-bound
batch (`7e47d620`..`d1fa45a0`); two review passes with their fixes as their
own seams (`00595965`, and FED-11's follow-ups in `c7265359` `d1fa45a0`).
Named on the way and left for the owner: **CHUNK-6** (the member app's own
`{@html}` of a raw note — sanitizer, sandboxed pane, or accept), zarci mounts
no `Fence` on a fenced box, `init::pool_head_bytes` still reads a missing
blob as "no head", kurji's own settings still ride its `Data`. §6 item 6's
mutation spot-check discipline starts here: once per release, delete a
mechanism, watch its promise test fail.

*Named overlap:* Phase 5's Part 1 (the desktop tray — app-local, zero node
changes) may ride alongside this phase in a disjoint wave.

---

### Phase 5 — notifications (promise 16, whole stack) (≈2–3 weeks)

Goal: the six budgeted rows arrive on Android, web, and desktop; the join
ceremony stops polling in a print loop; safety amber finds an admin. Execute
`docs/notifications.md`'s two sequencing lists in order:

1. **Part 1, desktop stay-up**: tray, hide-on-close, `prevent_exit` — the
   core in `client::conn` is already the background worker.
2. **Part 2, the watcher**: one Rust-side `notify.rs`, the attention budget,
   the rows — update, shared chunks, conflicts — native delivery, webview
   uninvolved; `talebox://open`. lanli questions are *withdrawn*, not
   deferred: the shelf design refuses questions outright, so its pings stay
   unaddressed cache nudges and the pusher ignores them
   (`docs/notifications.md`, "The projection contract").
3. **The node half**: `push` on device enrollment, auth-published
   `keys/push.json`, `common/src/push.rs` (empty-body UnifiedPush POSTs —
   the carrier learns *when*, never *what*), the join booking pushes root
   admins at `post_join` (closes P16b, the print-loop shame), the vreji
   safety watcher + **the injectable clock** (closes P15b's "amber 3+ days";
   the same clock unblocks Phase 8's `clock_skew` cell and the drill cadence).
4. **Android**: the Kotlin UnifiedPush receiver — wake, fetch, speak. Code
   lands here; the on-device proof rides Phase 9's device pass.
5. lanli ping scoping; promises 15/16 rows flipped; `atlas render`.

**Gate:** ✅ 2026-09-07 — `promises.rs` green with 16's rows covered (the
promise had no `covers` at all before this phase; it has twenty-nine now) ·
`cargo test --workspace` green · `app check` (19 bridge + 60 Rust) ·
`test app` (lane 1) green · `test matrix` 12 · `atlas render` unchanged.

**Two legs the gate asks for are the owner's, and neither is claimed here.**
Desktop and web notifications demonstrated *by hand* cannot be done from a
terminal — what stands in for it is the budget asserted in fourteen unit
cells plus the headless lane's `notice` lines. And **Android is not
demonstrated on an emulator**: there is no NDK and no SDK in this loop, so
none of the Kotlin, the connector, the manifest or the JNI door has been
compiled, let alone run. The timeline already said the on-device proof rides
Phase 9's device pass; the checklist for it is on `app/TO_FIX.md`, and
promise 16's pending says the same in the ledger rather than only in a
report.

Landed: the pusher `9fec7411` (the privacy claim structural — no function in
the module has a parameter that could carry a body, pinned by a recording
endpoint that fails rather than passing vacuously), the desktop's stay-up and
attention budget `e3c63a13`, auth's enrollment field, `keys/push.json` and
the join wake `94986ca6`, vreji's watcher on a movable clock `2be0f9c6`, the
doorbell and the autostart entry `bab2c844`, and lanli's ping scoping pinned
`a69b1de9`.

Three corrections made on the way, each recorded where it belongs: a boot
verdict now earns *patience, not silence*, because treating it as pure
baseline swallowed the box that powers on already red — the one red nobody
would otherwise ever hear about; the notice path for a note is
`/app/chunk/edit/<id>`, since chunk's island router has no route for a bare
id and the bubble would have opened on a blank page; and off the desktop a
ping walks the mirror and says nothing, because the share that rings the
doorbell pings the socket in the same breath and would otherwise mark the
told-set, leaving the wake silent about exactly what it was woken for.

Found and left for the owner: the restore-drill row waits on a *record*, not
a clock — `pool::exit::drill` writes nothing to the log, so there is no last
drill to be a year old; a federated household can wake one endpoint twice
after both boxes reboot (two empty POSTs, each box's own window); and
endpoints ride the spine and sealed heads the way the password hash already
does, which is consistent but worth deciding deliberately.

---

### Phase 6 — the library moves in (≈1–2 weeks + drill time)

Goal: "a day-to-day user can ingest his entire library" is a demonstrated
fact, not a sentence. This is dacru's finish line plus the flagship importer.

| Item | What | Refs |
|---|---|---|
| ✅ dacru M3 — the media room `4bf367b5` | `media/` at the mount root, the counter's curated wing as files: placeholders with real sizes and dates, `open()` faulting in through the shared blob cache, `EBADF` for a read nobody opened (the crawler rule, made strict), `dacru pin`/`--off`, and births that spool and journal before the syscall answers. `client::counter` is the wire — kurji serves no HTTP listing, so the ask had to be a socket ask | `docs/dacru.md` §Milestones |
| ✅ dacru M4 — daemon polish `acb3a446` `5caf22d5` | The systemd user unit (`Type=notify`, so a mount is only started once the kernel has it; a flap that gives up rather than restart-loops; a lazy unmount at stop), `dacru daemon [dir]`/`--off` to install and enable it, and `dacru status` grown a mount line plus `--json` for the gear. The mount question goes to the kernel, not to a marker — which fixed `adopt` pointing a window at a dead path after a crash. **Left:** the app's gear actually reading it (three files, named in the report) | `docs/dacru.md` |
| ✅ **Google Takeout importer** `becc1069` | `dacru takeout <dir>` — a folder drop, not an ingest, so photos land in the gallery rather than the attic: albums ride `X-Path`, the sidecar's `photoTakenTime` rides the told rung, `Photos from <year>` buckets are not albums, `-edited` inherits. Both re-run cases asserted (same data dir → one have-check; forgotten data dir → no second record). Facts with nowhere to land are receipted, not invented | `promises.toml` P9 |
| ✅ Bulk-ingest hardening `2edd06c4` | Landed as `test drill` (`scripts/drill.nu`): a generated library (`--gb`, default ~300 MB / 2,100 files; 2.0 GB / 13,849 files verified) or a real one (`--from`) through `ingest`/`watch`/`takeout` on one box, then judged in eleven checks. Unpaced by construction, and it says so: kurji carries no per-IP limiter at all (`common::utils::rate_limit` is chunk's and auth's only), so the timeline's pacing clause only ever applied to the one login — the lane prints that, and asserts zero 429s | AGENTS gotchas; `docs/kurji_planner.md` |
| ✅ Verb self-awareness `f767706c` | The house rule (`docs/dacru.md` §Shape, decided 2026-09-07): `ingest`/`rehearse`/`watch` skip the live mount and the data dir — a token must never ride a manifest (today it would); `adopt` refuses a root containing mount/data/trash and shouts when receipted skips (git working trees) sit under a `hosts/`-pointed target. Red-first, per verb. **Done** — a wall is matched by device and inode, never by name, and the live mount comes from `/proc/self/mountinfo`, which forgets an unmount by itself. The shout ended up ungated: a `tree/`-pointed window loses the same bytes, so the doc followed the code | `docs/dacru.md` §Shape |
| Parked dacru calls | `mkdir` friendliness and the vreji room only if the drill makes them beg; macOS/Windows doors stay post-1.0 | `docs/dacru.md` §Open questions |
| kurji decode-source selection | Named optional refinement — take it only if the drill shows conversion waste | `docs/kurji_planner.md` §Status |
| pool re-seal CPU (#2) | The nonce→address index so an unchanged corpus skips sealing — zero protocol cost, *not* format-bound; take it when the drill shows the cadence re-sealing a multi-GB library that didn't change | `pool/TO_FIX.md` #2 |

**Gate:** ✅ 2026-09-07 — the drill itself (`test drill`, `scripts/drill.nu`):
one command stream ingests the library through every door dacru has, nothing
babysat, every file either carried or written down, a re-run moving no bytes
(zero calls to the blob door, measured at nginx's log), a `kill -9` mid-send
converging with nothing lost and nothing extra, the node's scrub clean and
the safety screen showing nothing but the one-household amber · P9 flipped ·
dacru suite (114 + 62) + `test matrix` 12.

Two of the gate's own words were wrong and are corrected above rather than
worked around. There is **no `pool scrub` subcommand** — the scrub is the
node's own scheduled pass (`common::init::backup::scrub`, knob
`POOL_SCRUB_EVERY_SECS`, recorded as `pool_scrub`). And **a one-box family
can never have a green safety screen**: the default policy wants `copies: 2`
across households, a solo box has one, so every seal writes a shortfall —
which `backup.rs` and `safety.rs` both call a *state, not an error*, in as
many words. The gate asked for a green that cannot exist, so the drill
asserts the strongest thing a pool of one can be: nothing red, and no amber
but that one. Any other row lit is a failure.

Left standing, all named rather than silently dropped: the app's gear
reading `dacru status --json` (three files, across the bridge and
`honesty.ts`); a `talebox` `it` cell driving `takeout::run` against a real
node, so `arrival.path` and the told rung stop being the scripted fake's
promises; and the multi-GB run against a genuine family library, which is
the owner's — the lane prints "generated" in its own output so a passing run
is never mistaken for one. The three optional riders (parked dacru calls,
kurji decode-source selection, pool re-seal CPU #2) were all conditional on
"if the drill shows it", and it did not: the drill never begged for `mkdir`,
conversion waste never surfaced, and a re-seal of an unchanged corpus was
not the cadence's cost at this scale.

---

### Phase 7 — placards and views (kurji) (≈2–4 weeks)

Goal: the render layer lands as `docs/kurji.md` settled it (2026-09-08) —
lanli writes placards, kurji hangs the exhibitions, the user's hands do all
the placing — and the system starts *feeling* smart instead of noisy.
Execute **`docs/kurji.md` §Seams 1–7 in their stated order** (the corpus
widens → views stand up → the fence → the mount contract's four doors →
the rename → profiles → watch discipline) interleaved with the **engine
half of `docs/lanli.md` §Seams that survives: 2–4 and 7–9**
(`describe_group` → `POST /correct` → the inbox dies → settle line →
near-dups `phash` → tavla tools). lanli seams 1, 5 and 6 (shelves, the
sorting table, the shelf verb matrix) are **superseded** by kurji's views
and fence — build none of them. Cross-service asks: kurji #3/#5/#7
(#4 withdrawn, #6 waits on faces), dacru #3–#4 re-aimed at `kurji/<view>/`
(#2's verbs become the fence), web #1–#2, tavla #1. **lanli seam 10
(people) waits on faces — post-1.0.**

**Gate:** ✅ 2026-09-08 — `tests/it/{lanli,mount_facets}.rs` re-aimed at
views (the `filing` suite retired with the inbox, and `mount_facets` now
drives a real view through the mount over a real network rather than a
fake wire) · the matrix librarian cells green · kurji seam 1's gate holds
under a whole-home ingest · the fresh blind hunt ran and the reshape did
**not** earn a clean one — `anchor_blind_views.rs`, 19 cells, **15 green,
4 red, all four real bugs**, fixed red-first the same day (`docs/matrix.md`
§The render layer, hunted fresh) · both docs' §Open questions re-triaged,
every one now a seam, a post-1.0 line or a named refusal, carry cadence
answered (the pool already chunks; four modes collapse to two knobs) ·
suites: kurji 318 · lanli 116 · tavla 146 · dacru 120+64 · talebox 232 lib
+ 185 it · web 535 + a real `agent web` build · `nginx check` all flavors ·
`test matrix` 12.

The hunt is the phase's real result. A view carrying any meaning filter
answered **nothing at all** whenever a librarian was actually reachable —
a blocking HTTP client inside an async handler, holding the DB lock — and
it read green everywhere because no shipped config had ever named a lanli,
so nothing had taken the path. Debug builds panic; release would have
blocked a runtime worker with the lock held. An author who had read the
source would have re-derived the source; a blind one asked the doc's
question instead and the door said nothing back. The other three: a
`label` told accepted and silently discarded (so the fence's own
"always invertible" was false, worst on a box with no model), the attic's
refusal answering 500-with-no-body instead of a sentence, and `GET /told`
never answering an author their own words.

**Seam 5 (the rename `media` → `kurji`) was deliberately NOT taken here** —
a named absence, not an oversight. `docs/kurji.md` gates it "after the shape
is proven under the old name", and the shape was proven at the API and
crate level but not yet behind a real nginx-fronted stack: it touches 328
files, 38 config lines, the routing table, a parcel target, the island
registry, every `MEDIA_*` env var and the counter wire, and the lanes that
would catch that fallout (`test e2e`, `test app`, a real mount) are
phase 8's, run once, with a reason. **Unblocked as phase 8's first item**
(K5, below), taken before the proving lanes ran so they prove the renamed
shape rather than proving one shape and shipping another.

*Named overlap:* Phase 8's lane scaffolding (fed.nu N-node, tcima per-link)
is disjoint from lanli/kurji and may start here.

---

### Phase 8 — proving lanes (≈2–3 weeks)

Goal: the promises are asserted where they actually live — across boxes, in a
real webview, under weather. This is where the remaining `promises.toml`
pendings die. The blind rule applies to every hunt cell: fresh agents, contract
docs + harness API only.

| Item | Closes | Refs |
|---|---|---|
| **K5 — the rename `media` → `kurji`** (first, before any lane runs): the crate, the web app and its parcel target, `config/kurji/`, the routing table, the `KURJI_*` env prefix, the docs. A **clean cut** at the door — `/kurji/*` only, no `/media/*` alias, because everything on a box updates together — and the opposite call underneath it: **data at rest does not rename**. `KURJI_DB_PATH` still reads `node/media.db.json`, because `pool_dataset` derives a box's dataset from that filename and moving it would orphan every sealed head (pinned by `tests/it/config_audit.rs`; the wiped-every-run stack/e2e/drill/fed homes genuinely do get a `kurji` dataset, since `stack.nu` derives `DB_PATH` from the service name) | `docs/kurji.md` seam 5 | `docs/kurji.md`, `docs/persistence.md` |
| App lanes 2–3: webview seam (`webview.test.js`) + pixels (Playwright, 3 viewports, `test pixels`) | P1 (the phone half), P11 (the install), P15a | `docs/app_testing.md` §Build order 5–7 |
| Three-box lane | P3 (K−1 kills a holder, then *opens the photo*) | `promises.toml` P3 |
| Blind-disk fixture | P4 (no plaintext on a blind holder's disk — walk the pool) | `promises.toml` P4 |
| Two-box revocation assert | P17 (the close lands across; the watermark traveled — Phase 4 built it) | `promises.toml` P17 |
| Matrix floor B | `half_open_recovery`, `ping_vs_proxy`, `media_firehose` (expected red — the cross-node view-ping gap), `rate_limited_drain` (likely red), then `crash_points`, `version_skew`, `fuse_driver` (dacru harness — new), `full_house` | `docs/matrix.md` §Build order 5–6 |
| Floor A stragglers | `staged_reunion`; `clock_skew` via the `test_clock` seam Phase 5 built | `docs/matrix.md` §Catalog A |
| Blind hunt cells from robustness §6.7 | the flip window (FED-4), revocation on a chatty socket (SOCK-1), reunion with a deleted home (CLIENT-1 end-to-end), a second process sealing beside the daemon (POOL-3) — the Phase 1/2 regression tests pinned the code; these hunt the *promises* | robustness §6.7 |
| Fed walkthrough legs 2 + 3 | the short-TTL session mint (auth change) and the staging leg under `TALEBOX_STAGE=1` — `test fed` stops printing pendings (leg 4 per Phase 4's ruling) | `talebox_federation.md` §pending legs |
| Media serving e2e | X-Accel handoff, `type=auto`+`Vary`, `202+Retry-After` — automated at last | `docs/testing.md` §Known gaps |
| Scripted weather checks | half-open recovery, ping-vs-proxy under `tcima` | `docs/net_testing.md` §Status |
| P13's counter | the ≤10-ceremony click counter — take it only if cheap; else re-ratify the pending | `promises.toml` P13 |

**Gate:** the full ladder green — unit → it → matrix → `test e2e` → `test fed`
→ `test app` — each expensive lane run once, reasons stated. `promises.toml`
pendings reduced to deliberate, re-ratified deferrals only.

---

### Phase 9 — the taste pass + the camping trip (≈1–2 weeks + hardware time)

Goal: quiet, terse, productive — then proven outdoors. Taste *on top of*
solid, as ratified: this phase polishes what exists; it adds nothing.

- **The voice audit.** Every user-facing string in every door against
  `first_boot.rs`'s register and AGENTS' rules: warm, casual, terse; status
  is one line; ceremonies keep their weight, everything else gets out of the
  way. Kill verbosity found in prompts, receipts, empty states, errors.
- **The noise audit.** Notification budget honored end-to-end; receipts
  dismissible and never naggy; the gear carries all ambient truth (D6 —
  nothing else blinks); lanli asks few questions and remembers dismissals
  (Phase 0's LAN-R3 fix, re-checked at the surface).
- **Clean house.** Dead code out, `TO_FIX.md` ledgers emptied or re-dated,
  every doc status header true, `atlas render`, `agent check --warnings`
  clean, the §6 mutation spot-check run once against this release.
- **The device pass (real hardware).** Android: the app device-test
  checklist (`app/TO_FIX.md`), ISS-3.3 video playback, the UnifiedPush
  receiver live on a phone. Desktop: tray + notifications on a clean
  install from the household pacman repo.
- **lasna in the wild.** Real-network validation (NAT, TLS keepalive/MTU,
  doc `addrs`); provision `LASNA_SECRET` in the real units and flip both
  ends to `LASNA_TLS=require`; resolve the repo↔device nginx sites drift
  (`gibos.conf`/`monolithic.conf` vs `config/nginx/sites/`) — the whole
  deploy-only remainder of `slepau/lasna/TO_FIX.md`.
- **The camping trip.** The 9-item real-hardware acceptance from
  `talebox_federation.md` §Acceptance, run as written — two households,
  a partition, a flip, a restore.
- **The drill, once, for real.** The yearly recovery drill executed on blank
  hardware from the kit + passphrase card (`talebox_recovery.md`) — before
  real data exists to be nervous about.

**Gate — the finish line:** every item in §0 checked · `promises.rs` green
with only re-ratified deferrals · camping trip passed · drill passed · then
**the family moves in.**

---

## 4. After 1.0 (named, so nothing sneaks back in)

- **faces** — all five seams (`docs/faces.md`), and lanli seam 10 (people).
- **sorcu** — M0–M5 (`docs/sorcu.md`), including M0's `Recount` in zarci.
- **Deeper taste passes** — the ones beyond *solid* (owner answer 2).
- macOS/Windows dacru doors (File Provider / Cloud Filter); iOS.
- **Whole-home adoption (`adopt ~`)** — declined 2026-09-07
  (`docs/dacru.md` §Open questions): `watch ~` + a mount at `~/tale` +
  adopted cold subtrees is the posture; if it ever returns it's
  FUSE-passthrough writeback with hot-set pinning — a second summit,
  not a phase.
- Triggered deferrals, unchanged: `parity:k+m` (≥3 households),
  per-household sealing keys, guest pools, passkeys, client↔client
  discovery, pacman PGP signing.
- The chunk guest island story (`docs/ui/auth.md`); semantic search in the
  front door; the tavla `pending/<id>` push escape hatch (only if the
  refetch tax hurts); journal tombstones (only if deletes ever travel
  signed through stages).
- Pool seal-format-bump batch: zeroization + derived subkeys (#4), escrow
  envelope AAD (#5) — format-affecting, so they wait for the next bump
  together (`pool/TO_FIX.md`; #7 is wontfix-documented, #2 moved to
  Phase 6, #8 rides Phase 4's FED-10/gossip work).

---

## 5. The shape of it

```
P0  land what's in flight          days
P1  stop losing data               1-2w
P2  stop dying                     3-4w   (D2 chunk + D9 dacru — the mass)
P3  honesty + last-mile UI         1-2w
P4  federation seams               2-3w   ┐
P5  notifications                  2-3w   ┘ P5 part 1 (tray) rides P4
P6  the library moves in           1-2w + drill
P7  placards + views (kurji)       2-4w   ┐
P8  proving lanes                  2-3w   ┘ P8 scaffolding rides P7
P9  taste + camping trip           1-2w + hardware
```

Call the whole trace a season and a half of focused solo-plus-agents work,
not a fortnight — the two structural rewrites (D2 chunk, D9 dacru) and the
three greenfield stacks (notifications, dacru M3/M4 + importer, kurji
views) are the mass; everything else is disciplined small work the ledgers
have already specified to the line number.
