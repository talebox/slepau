# vidni, re-audited — what the split did and did not fix

> **Dated audit — it read `35a524d9`, on 2026-11-24, and was committed at
> `b53986bb`.** Kept as the record it is: its findings were that tree's, the
> `file:line`s below are that tree's, and **nothing here is a rule**. The
> screen/cue/cast contract's one home is `docs/vidni.md` §7 — the row §7.1, an
> act and the fifteen verbs §7.2, authority §7.4, the idle §7.5, expiry §7.6, the
> drawn row §7.15 — and where a finding below is about that contract, §7 decides
> it, not this page. **Two findings are now wrong rather than dated** (the pose's
> "second home", F10 and §1's pose row) and are corrected in place with the code's
> word.

*Read-only audit of the room after the façade split: `web/common/stores/` (`screens.js`,
`screen.js`, `hand.js`, `lists.js`, `wire.js`, `pose.js`, `queue.js`, `bar.js`, `room.js`),
`web/apps/talebox/cue*.js`, `slepau/chunk/src/db/cue.rs` + `socket.rs`, against
`docs/vidni.md` §7. No source changed. Gates run: web **2917/2917**, `chunk --lib` **261**,
`rilti` **50**, `cargo test -p common` **364/378 with 14 red** (Q4). The web gate needs
`ensure_js_fixtures` first: a fresh worktree without `web/tests/fixtures/invite.json` is
`2911` tests and one failed file, which is a fixture, not a rule.*

---

## 1. Is each fact's owner single? (verdict, then evidence)

| fact | who writes it | who reads it | verdict |
|---|---|---|---|
| **the attachment** (which screen the hand is on) | `attached$` (`queue.js:265`): `hand.js:519` (attach), `hand.js:542` (detach), `queue.js:359` (`take` — the documented second writer) | `hand.js` (door, claim settle, route), `bar.js:117,181,194`, `queue.js`, `ScreenDoor.svelte` | **one truth, one mirror.** `attach$.attached` (`bar.js:83`) holds the same fact, written at `hand.js:509`, cleared on the truth's empty edge (`bar.js:115`), and every use is guarded by `mine` (`bar.js:194`). A mirror that must be kept in step is still a second cell; no unguarded reader was found. |
| **the claim's reading** | `claimed$` (`hand.js:194`), one writer: `open_claim`'s `publish` (`hand.js:764`), cleared at `:954` | `take_with_me` (`hand.js:599`), `Screens.svelte:154,158`, `Cast.svelte`, `room.js:671` | **one writer.** But it is one slot for *N* claims: each reader re-guards "is this claim the attached screen?" — `hand.js:600,603`, `Screens.svelte:154,158`, `bar.js:194` — three spellings of one guard. |
| **the roster** (screens that are up) | `rows$ = subscribeTo(CHUNK.stages)` (`hand.js:77-78`), re-judged in `screens$` (`hand.js:120-155`) | `screens$`, `cast_door_of`, `ScreenDoor.svelte`, `Screens.svelte` | **one writer, one window** (`fresh_rows` → `cue_age.js:130`). The cell is module-global and has no room in it (§3, harness). |
| **the row as drawn** | `answers`/`acts` written only in `hand.js` (`:92`, `:98`, `:385`, `:401`, `:730-747`), projected by `cue_read.js:486` (`drawn_row`), one comparison `outranks` (`:452`) | every surface that draws a screen; `flight_of` | **one fold, one comparison.** No `pressed_row`/`rows_with` survives; `answered`/`acts` are maps in `hand.js` (as §7.15 admits), not a second rule. |
| **the clock's sample and its body** | `bed.sampled_at`/`show.sampled_at` and the `body` guard: `screen.js:579-620` only (a hand writes `sampled_at: 0` as an intent in `present`, `cue_acts.js:256`; the box clears an anchor on a position-only patch, `cue.rs:687-688`, `:801-802`) | `session.js::bar_at/expected_at`, `cue.rs::Body`, the box's guard | **one writer.** The *identity* of the body is spelled five ways: `screen.js:449` (`bed_key`), `:461` (`body_of`), `:477` (`wire_body`), `:487` (`show_key`), `cue.rs:279` (`Body::plain`), plus `room.js:295,301` — the one fact in this table with more than one spelling on both ends (§2 item 1). |
| **freshness / `age_ms`** | the box: `Stage::json_at` (`cue.rs:1066-1077`), served at `socket.rs:663,687,716`; the page only carries it (`cue_age.js:74`) | `up`, `stale`, `fresh_rows`, `claim_up`, `age_said_of` | **freshness holds.** One formula, one served age, no reader clock. **Authority does not**: `holder_of` (`cue_read.js:151`) and `holders$`/`spoke`/`attach$.held_at` (`hand.js:330,751,756,790`; `bar.js:201`) subtract the page's `Date.now()` from the **box's** row stamp — exactly the subtraction §7.6 retired (§5, Q6). |
| **the pose** | `pose/{device}` — a hand's ask (`hand.js:390`, `cue_acts.js:304`); read only by the device (`screen.js:275,431`, `cue_read.js:831`) into `pose$` (`pose.js:119`) | `screen.js::open_row`, `pose.js` | ~~**two homes, one dead.** The stage row still carries a writable `pose` (`cue.rs:909,1031,1437`), `row_of` still parses it (`cue_read.js:124`), `cue.test.js:131` pins the parse, `room.js:399-402` is its only producer — **no client act writes it and nothing reads it**. §7.1/§7.4 (`vidni.md:1352,1426`) say the *device* writes its word onto the stage row; no device does. A second owner remains, empty and forgeable.~~ **Wrong at `ea89ee0d`:** the stage row carries **no** `pose` field (`slepau/chunk/src/db/cue.rs:37-39`), `pose/{device}` is the one home (`:1050-1055`), and the device does write it — `@stores/pose::say` (`pose.js:166-176`), refused unless `by` is the device the row addresses. One owner, one writer. |
| **the hand's in-flight act** | `acts` (`hand.js:92`): set `:385`, cleared `:745,:951`, catchable `:470`; `answered` (`:98`) written only `:401` | `flight_of`, `drawn_rows`, `pending_of` | **one map, one module.** "sending…" is derived (`pending_of`, `cue_age.js:160`), never remembered. |
| **the queue's place word** | `queue$.index` (`queue.js`), `remote$.index/place` (`hand.js:815-819`), one `session.js::place_of` (`queue.js:167` delegates) | `bar.js:285`, rilti's bar, the room's arrows | **one derivation for the bar.** The session *identity* (`kind:key`) is rebuilt outside it: `hand.js:815`, `session.js:71`, `Bar.svelte:284` (§2 item 9). |
| **the play fact** | one shape (`apps/rilti/report.js:34-67`), one reporter per half: `queue.js:298-303`, `screen.js:120-155,813-819`; the element's own body decides the claim (`claim_listen`, `screen.js:813`) | `POST /rilti/played`, the ranker | **one owner per listen**, but two doors (`fetchJson` at `queue.js:301` vs `screen.js:123` with `route_played`) and two chains. The box does not dedupe; the guard is client-side. |

**Verdict.** Eight of the ten facts have one writer and one rule now; the hand/device split is
real and the old module-global seam is gone. The exceptions: **the pose still has a second
home**, and **the attachment has a guarded mirror**; and **authority's expiry still subtracts
the page's clock from the box's** — the one place the campaign's own one-clock rule is broken.

---

## 2. What is still spelled twice (ranked by drift damage)

**Worst two marked ⚠.**

1. ⚠ **One body, five identities** — `screen.js:449` `bed_key` (`kind:source#index`), `:461`
   `body_of` (record id), `:477` `wire_body` (the box's four fields), `:487` `show_key`,
   `cue.rs:279` `Body::plain`, `room.js:295,301` `body_plain/show_plain`. Worse, they disagree
   on *same*: `moved_on` (`screen.js:703`) compares only `kind`+`source` (so a re-cast of the
   same album is reported to the ranker as `skip`, not `stop`), while the wire guard includes
   `index` and `record`. A drift here is exactly the end-of-track jump the guard exists to stop
   (`room_race.test.js`). **No test compares the client's spelling with `Body::plain`.**
2. ⚠ **The merge law, three times** — `cue.rs:658,775,1340` (`BedPatch::onto`,
   `ShowPatch::onto`, `Cues::apply`) ↔ `cue_acts.js:326` (`patched`, a drawing) ↔
   `room.js:331-414` (a whole fake box). The fake has already drifted: it counts `until` as
   *not* a choice (`room.js:393` vs `cue.rs:766-771`), it never checks `until < sampled_at`
   (`cue.rs:472-478`), and a refused act burns a fake clock tick (`room.js:327`). A room cell
   can therefore go green over a room the box refuses. No test parses `cue.rs` for the merge.
3. **`exclusive_of` vs inline `"video"`** — `stage.js:147` is the one rule; `screen.js` spells
   `show?.mode === "video"` eleven times (`:564,873,943,1011,1037,1090,1231,1243,1250,1256,1579`),
   `vidni.js:62`, `VidniStage.svelte:75`. A new exclusive kind draws full-bleed while
   `sync_element` keeps the bed playing under it.
4. **The hold's expiry, two clocks** — `cue_age.js:104-106` (`contested`) is fed the **box's**
   stamp from `cue_read.js:151`, `hand.js:330,751,756`, `bar.js:201`, and the **page's**
   `Date.now()` from `hand.js:760,889`, `bar.js:200`. A skewed browser loses or keeps a hold
   it never had; `held by` / *another hand took the screen* flap. The page's own clock
   (`mine_seen`) is right; the row's stamp is not.
5. **List kinds, four tables and one hole** — `session.js:36` `KINDS`, `session.js:40`
   `ITEM_KINDS`, `stage.js:117,120,127` (`BED_KINDS`/`IMAGE_KINDS`/`CHUNK_KINDS`),
   `lists.js:69-73` (`reel`/`playlist`/else album). The box closes `show.list.kind` to `reel`
   (`cue.rs:456-461`) but leaves `bed.kind` (`:353-377`) and `idle.kind` (`:195-200`) **any
   string** — so `{kind:"banana",source:"x"}` is held and served, and `lists.js` silently
   resolves it as an album. A drift is a room no reader can resolve.
6. **The page's own tick, twice** — `cue_age.js:54` `STAGE_LATE_MS = 1_000` is the grace that
   covers the claim's repaint, said in its doc to be `@stores/screens::CLOCK_TICK_MS`, which
   now lives at `hand.js:266` and is a separate literal. Grow the claim's tick and every
   healthy screen flaps `the screen isn't answering` before an echo. Not pinned.
7. **`room.js`'s copies** — `STAGE_BEAT_MS = 15_000` (`room.js:70`, vs `cue_age.js:46` and
   `cue.rs:89`), the literal `8` (`room.js:415`, vs `cue.rs:1252` `SAID_KEEP`), `listed_now`
   (`:279-289`, vs `cue.rs:1521-1536`), the body identity above. `cue_numbers.test.js` reads
   only `cue.js`, so none of these is watched.
8. **The number pull, twice and partial** — `cue_numbers.test.js:38-60` scrapes only
   `^pub const NAME: u64` out of `cue.rs` and only the `cue.js` barrel; `expiry.test.js:60-72`
   pins the same four windows again, in another file. Not covered: `SAID_KEEP: usize`, the
   word tables (expiry does those), every store-local copy in item 7, `GROUPS` (pinned by a JS
   literal at `cue.test.js:107` — a cell that cannot go red when the box renames a group; the
   box's own `Act` names six groups, `pose`/`error` at `cue.rs:909,916`, the page's four), and
   the 1.5 s seek stride (`screen.js:299,771,1162`).
9. **The session key `kind:key`** — built at `hand.js:815` for a screen's list, `session.js:71`
   for a queue's id, and again at `Bar.svelte:284` to compare the hand's own queue with the
   screen's list. Drift makes the bar believe the hand is not on the album it is on.
10. **`stop` / `release` / `clear`** — **still true at `ea89ee0d`, at new lines**:
    `cue_acts.js:249-251` folds `stop` and `release` into one act; `hand.js:636-638`
    detaches only on `"stop"`; the card's Release sends `release`
    (`ScreensPanel.svelte:568`), its Stop sends `stop` (`:603`), `screen.js:1611`
    sends `clear`, `:1624` sends `release`. `queue.js:337` still carries the design
    note *"D: replace this stop with release/home"*. Nothing binds the two case
    labels. **What the vocabulary now says**: `docs/vidni.md` §7.2's table is the
    closed fifteen, `release` and `stop` write byte-identical groups, and what
    differs is the hand's attachment.
11. **The reading's facts, written into two stores** — one `publish` writes `quiet`, `held_by`
    and `taken` into `claimed$` (`hand.js:764-777`) and into `attach$` (`hand.js:785-790`,
    `:893`). Different surfaces read different copies with different guards: `Screens.svelte:154`
    reads `claimed$.quiet`, `bar.js:195,200` reads `attach$.quiet`/`taken_at`. A page with two
    open claims can draw `bar` in the shell and `quiet` in rilti's bar; no cell compares the
    two folds.
12. **The state words** — `cue_said.js:70` `state_said` gives `nothing playing` for a screen
    holding nothing; the bar's fold (`cue_read.js:742`) gives `paused` for the same screen, and
    both are drawn on the same cast card (`strip.said`, `Cast.svelte:502`, beside
    `shown_said`). The campaign's "one sentence per state" is not true of the blank screen.
13. **Small, one line each** — "The box wouldn't take that." ×5 (`Cast.svelte:226,304,374,386,438`);
    the ±10 s film step at `hand.js:991,1041,1067`, `screen.js:1304,1460`, `cue_acts.js:287-291`
    vs `stage.js:93` `LEFT_MS`; `session.js:23-25` cites `db/cue.rs::SESSION_ITEMS_MAX`, which no
    longer exists.

---

## 3. Dead, unreachable, or outliving its room

**Old list, checked.**

- **F10 — `pose` writable on the wire, no reader: NO LONGER TRUE at `ea89ee0d`.**
  The stage row has no `pose` field to write (`db/cue.rs:37-39`); `pose/{device}`
  is the one home and the one writer is the device (`pose.js:166-176` → `say`),
  whose `by` the box refuses when it is not the row's own device
  (`db/cue.rs:1050-1055`, `socket.rs`'s `Pose` arm). §7.1/§7.4's device echo
  exists.
- **F11 — `retire`'s timer: GONE from the room.** No `retire` in `screen.js`/`hand.js`/`bar.js`/
  `queue.js`/`cue*.js`/`cue.rs`. The tree's one `retire` is `sound.js:661-673`, armed by
  `Shell.svelte:116` and `Home.svelte:187` and cancelled by `retire(0)`; it is a sound's own
  timer and is reachable.
- **F12 — `stop` vs `release`: STILL TRUE at `ea89ee0d`** (see §2 item 10, whose
  lines are corrected there): one act, two names, a third (`clear`) beside them,
  and only one of the two labels detaches.
- **`Cues::fresh`: STILL TRUE — test-only.** `cue.rs:1487`, callers only at `:2449,:2453,:2457`.
  The box never withholds a stale row on a read (`socket.rs:687,716` serve it whole); the page
  is the only judge (`cue_age.js:92`). That matches §7.6's prose ("the screen judges"), so this
  is a convenience API left unwired, not a lie.
- **`held_list` / `items_of` never invalidated: STILL TRUE.** `lists.js:50-57` caches each
  resolve for the page's life **and caches failures as `null`** (`read_list(...).catch(() => null)`);
  `hand.js:961-976` keeps one per device and only re-asks when the bed's `kind:source` changes,
  and its teardown (`:940-956`) deletes `rows_of`/`heard_of`/`acts` but not `held_lists`.
  A playlist edited on the box leaves the screen's titles, its `of`, and its next index stale;
  a read that failed while offline is `null` until reload.

**Harness limits, checked.**

- `room.js`'s fake **applies in place** for nested values: a write stores the caller's
  `idle`/`show.list` by reference (`room.js:344,380`), and one `structuredClone` per delivery is
  shared by every subscriber (`:436-439`), so a store that mutated a received row would corrupt
  the other half only in the fake. Reads are cloned (`:264,272`), so a reader cannot alias.
- `hand.js:78` `rows$` **outlives every room**: `wire.js:26-28` `back_with` replaces only the
  box, and `room.js:685` `close` only `back_with(null)`. The second `room()` in a file subscribes
  `screens$` to the first, dead box — written down as a workaround in `room_roster.test.js:19-20`
  ("one room, one file"), latent in `room_played.test.js` (7 rooms, nothing reads the picker).
- `screen.js`'s **module state outlives `release()`** (`:346-370` clears subscriptions and two
  timers only): `row:180`, `stage:189`, `want:185`, `booting:201`, `bed_drawn:214`,
  `show_drawn:215`, `idle_drawn:218`, `bed_now:221`, `show_list:222`, `generation:176`,
  `stage_error:166`, `last_echo:161`, `applied_pose:195`, `picture_el:236`. Worst: `stage_error`
  is written into every act (`:600`), so a stale `media` lands on the next room's first row, and
  a surviving `bed_drawn` makes the next room's identical bed "already drawn" (nothing plays).
  `room_played.test.js:48-53` is the written-down workaround ("each cell gets its own playlist").

**Newly found dead.**

- `show.until` is a wire field no client ever writes non-null: `cue_acts.js:156,218,256` send
  `null` only; the reel's hold is local (`stage.js:176` `hold_of`, `screen.js:998`). The box's
  `until` validation (`cue.rs:472-478`) and `present_row`'s `until` branch (`stage.js:304`) are
  unreachable from this build.
- `claimed$.corrections`/`drift`/`expect` are hardcoded `null` (`hand.js:774-776`) and read
  nowhere.
- Rust: `DB::listed` (`cue.rs:1287`) has no caller (`screens_up` is `socket.rs:660`'s);
  `Writ`/`Writes`/`Held.writes` (`cue.rs:1189-1214`) are written by seven `land` sites and read
  by nothing — the per-group author the doc promises is recorded and never published (the doc
  concedes only the row's `by` is served, so this is overhead, not a lie); `Act::to_json`
  (`:988`) is test-only.
- Barrel-only names: `clock_at` (`cue_read.js:134`), `state_said` (`cue_said.js:70`, matched only
  as source text by `cast.test.js`), `ROOM_POSES` (`cue_said.js:164`, read only inside
  `cue_read.js`); `pose.js`'s `KEY`, `DEVICE_KEY`, `WORDS`, `held`, `keep`, `fresh_device` are
  imported nowhere else; `screen.js::route_played` is used only by `room_played.test.js`.

---

## 4. `cargo test -p common`: the shared global, named

**The global is `TALEBOX_DATA`** — one process-wide environment string, read on **every** call
by `pool/src/home.rs::home()` ("read on every call, never cached").

- `common/src/test_env.rs:103` `own_home()` sets it once per process (`LOG: Once`, `:72`) to
  `home_dir()` (`.tmp/test_log/<exe>/<pid>-<start>`, `:61-70`) and empties it once.
- `common/src/gossip.rs:1092` — the cell `wants_name_the_missing_and_a_pocket_delivery_fills_them`
  — then re-sets it to its own `TmpDir::new("common_gossip", "pool")`, calls
  `crate::init::pool()` (a process-wide `OnceLock` reading the same env), and **never restores
  it**. `TmpDir::Drop` (`test_env.rs:234-245`) deletes that directory at the end of the test.
- Every later test in the same process that logs or opens the log (`sonnerie.rs::log_dir` →
  `home::local("vreji")` → `db()` at `sonnerie.rs:82`) now points into the deleted folder:
  `Os { code: 2, NotFound }`, or a fresh empty log that loses the row a cell just wrote. That is
  the 14: `vreji::*` (10), `init::backup::*` (2), `samn::*` (1), `sonnerie::*` (1).
- Proof: `cargo test -p common --lib -- --test-threads=1 --skip wants_name_the_missing` →
  **377 passed, 0 failed**. `--test-threads=1` alone does **not** help (the cell still leaks):
  14 fail. The documented runner, `cargo nextest run -p common`, is **379/379 green** — one
  process per test contains the mutation (`docs/testing.md:112-114`, and that doc already says
  "no shared process state").

**What the fix costs.** Zero code if the lane uses nextest (it already is the documented
runner). To make *plain* `cargo test -p common` green: either rewrite that one cell to open a
`pool::Pool` at a `TmpDir` directly and stop calling `set_var` (small, the honest fix — no other
test then depends on the env's order), or give it its own integration binary like
`common/tests/pool_backup.rs` (the doc's own precedent), which needs `gossip::wants` (`:732`,
private today) made reachable — a visibility change plus one file. Either way it is one test's
setup, not a crate-wide refactor.

---

## 5. Is the box's half still the truth? (`cue.rs` + `socket.rs` vs §7)

**Holds.**

- **Groups and stamps.** `Act` names `name, idle, bed, show, pose, error` (`cue.rs:872-918`);
  each lands as a whole value or a patch, and `Cues::land` (`:1312-1320`) stamps it with the
  box's `now` and its author, at `:1366,1370,1403,1410,1426,1438,1448`. The writer's `at` is
  **never compared**; it is only an act identity (`ActId`, `:1231-1250`, `SAID_KEEP = 8`,
  `:1252`). Arrival is the order; a redelivery is silent within that tail (the doc says eight,
  so the bound is honest).
- **Refusals.** Shape (`:924-948`), `at != 0`/blank `by`, an act naming no group (`:938-948`),
  `Idle::parse` (`:175-211`), patch seconds (`:710-724`, `:810-824`), the post-merge bed/show
  validations (`:353-377`, `:447-481`, applied at `:1393,1422`), the closed `pose`/`error`
  words (`:961-983`), `Pose::parse` (`:1104-1122`), `public` writes (`socket.rs:690,731`).
  A refusal leaves the row exactly as it stood (the work is on a clone, `cue.rs:1345`).
  **One bad group drops the whole act** — a bad `show` word also loses the bed sample beside it
  (admitted at `vidni.md:1362-1366`), which costs the screen its liveness, not just its picture.
- **`listed`.** `applied && (chose || before != self.listed(now))` (`cue.rs:1479`), with
  `chose` = `BedPatch::names_a_choice`/`ShowPatch::names_a_choice` and the roster's beat bucket
  the **device's own** `sampled_at / STAGE_BEAT_MS` (`:1399-1402`, `:1521-1536`). `room.js`
  models the same rule, and `room_roster.test.js` pins it.
- **`age_ms`.** `Stage::json_at` (`:1066-1077`) = the box's `now − row.at`, served on the
  roster (`socket.rs:663`), a read (`:687`) and a write's answer (`:716`), one `now` per
  request. It is an age of the **row**, not of each group: a `show` written an hour ago is
  still "the room" after any beat re-stamps the row. §7.6 is written at row level, so this
  matches the doc; it does mean the box's `Stage::stale`/`Cues::fresh` can never see a stale
  group.
- **The `body` guard.** `about_another` (`:731-747`, `:827-845`) compares the patch's body with
  the **standing** group and drops exactly `position, duration, playing, sampled_at`; the rest
  of the patch still lands, an all-clock patch is a complete no-op (`empty()`, `:749,:847`), and
  nothing stores the body (`:259-297` says so). That is what §7.1 describes.

**Does not hold / is client-only.**

- **The stage row's `pose`** (F10 above): **gone at `ea89ee0d`** — `Stage` has no
  `pose` field, so there is nothing to write and nothing to leave unread; the
  device's own row is the only home (`db/cue.rs:34-40`).
- **`error` is writable by a hand, and never expires.** `cue.rs:1446-1455` lands it from any
  act; only a device clears it, and there is no prune (contrast `pose`'s, `:1497-1512`).
  §7.6 says "the device, and only the device" writes it; the box does not enforce that, so a
  hand (or a stale/looping client) can pin `won't play` on every strip forever.
- **`by` is unauthenticated.** The socket merges `act.by` verbatim (`socket.rs:700-712` uses the
  user only as the ping's author). Any family member can sign as the device or another hand, so
  `held by` / *another hand took the screen* are forgeable. §7.4's "authority is the last act a
  hand wrote, told apart by `by`" is true as a rule and unverified as a fact.
- **The list vocabularies are not closed.** `bed.kind` and `idle.kind` accept any non-blank
  string (`:353-377`, `:195-200`) while §7.1/§7.5 write `album | playlist | reel`; the client's
  `lists.js` falls back to *album* for an unknown kind, so a held row can silently resolve the
  wrong catalogue. `show.list.kind` is correctly closed to `reel`.
- **The index is unbounded.** `{bed:{index:9999}}` is held and served; every reader resolves
  nothing, and the room draws `unknown`. "A list is not a ring" is enforced only by `act_of`
  and the bar.
- **A first write for a new device id creates and lists a row** (`!existed` → `applied`,
  `cue.rs:1465`), and rows live `STAGE_FRESH_MS + CUE_STALE_MS` (165 s) past their last act
  (`:1460-1463`). Any client can keep an absent screen in every picker; there is no pairing or
  ownership check. §7.4's "the picker still lists only what is up" means "what wrote recently".
- **The roster's beat bucket is not the device's alone.** Any patch naming `sampled_at > 0`
  moves `held.beat` (`:1399-1402`), so a hand's raw act can force every picker to re-list.
- **`until` is judged on the box's clock** (`:472-478`: `until < sampled_at|at`) although a hold
  is the device's own number (`stage.js:176`); a device-sent non-null `until` behind the box
  would refuse the whole act, liveness included. Nothing sends one today (it is dead, §3), so
  the trap is latent.
- **An unknown field is silently dropped, not refused.** `Act` and its patches carry no
  `deny_unknown_fields` (`cue.rs:872,509,575`), so `{bed:{postion:5}}` answers `200` with
  `applied:false`; the hand's strip then reports `LOST_SAID` (*the screen didn't take it*),
  which is true but names the wrong cause. A closed shape would say which field was wrong.
- **The `body` guard is compared pre-merge.** A patch that both changes the body and carries its clock
  (`{record:"B", body:{record:"B"}, position:0, playing:true}`) drops the clock fields, because
  the compare is against the *standing* group (`:1381-1392`). §7.2's "a patch that names every
  field is an ordinary patch" is not true of that shape; the shipped client never sends it.
- **Same-body samples are ordered by arrival alone.** The guard is identity only: an older
  sample of the body that stands still lands over a newer one (a beat sent before a hand's
  `seek` and delivered after it rewinds the second until the device's echo). §7.2's "arrival is
  the order" is the design; the consequence is a transient rewind.
- **Reads have no family gate** (`socket.rs:657-670,687,727` return before the `public` test):
  anyone who can reach the socket can read every screen's name, idle, position and error word.
  §7 does not discuss read access; worth a decision either way.

**Verdict.** The box is still the truth for **the merge, the stamps, the roster rule, `age_ms`
and the body guard** — §7.1–§7.2 are implemented, not merely described. It is *not* the truth
for the closed list vocabularies, for who may write `error`/`pose`, for `by`, or for the index;
those are client rules, and the box will hold whatever a buggy client sends.

---

## 6. What I would fix next (value per unit of work)

1. **Invalidate the list behind a bed — and never cache a failure.** `lists.js:56` stores
   `read_list(...).catch(() => null)` for the page's life and `hand.js:961-976` keeps a second
   copy; a playlist edited on the box leaves a screen skipping to the wrong index, and one
   offline resolve leaves the bed dead until reload. Fix: do not cache `null`, and drop the
   entry when a `load`/`present` names it again (plus a TTL if a long-lived screen must follow
   an edit). **Cell:** a room test that resolves a list, changes the owner's stub, re-casts
   (or re-asks) and asserts the new item ids reach `remote$.id`/`of`; today it reads the old
   ones. **Do this first** — it is normal use, not a hostile client, and it is the smallest.
2. **Make the hold's expiry an age, not a subtraction.** `cue_read.js:151` (and the three
   callers that stash `held.at`) must judge `AUTHORITY_MS` against `age_of(row, now)` — the
   same served age + `heard_at` rule §7.6 already uses — instead of `Date.now() − row.at`.
   **Cell:** `cue.test.js` a row `{at: 1, age_ms: 0, heard_at: now}` with `now − at` = ten
   minutes must be `live: true` (today it is false), and the mirror case; plus a room cell that
   shifts the page clock and keeps `held by` stable. This closes the one place the campaign's
   one-clock rule is still broken.
3. **Close the list-kind vocabulary at the box.** One `pub const LIST_KINDS: [&str; 3]`
   (`album | playlist | reel`) used by `Bed::validate`, `Idle::parse` and `Show::validate`,
   read by `expiry.test.js` the way it reads `POSE_WORDS`, and `lists.js::read_list` returning
   `null` for a kind it does not own instead of defaulting to an album. **Cell:** `cue.rs` a
   cell refusing `{bed:{kind:"banana",source:"x"}}` and `{idle:{kind:"banana",source:"x"}}`;
   `cue.test.js` asserting `lists.js` never resolves an unknown kind. This is the
   client-only-rule class, and it is ~20 lines.

**Not in the three, but the one that protects the rest:** the fake box is a second
implementation of the merge law, and it has already drifted (§2 item 2). The fix with the
right shape is a generated fixture: a `chunk` test writes ~10 `{act, row-before, now}` cases to
`web/tests/fixtures/cue_merge.json` (the `generate_js_fixtures` pattern), and one JS cell
replays them through `room.js::apply` comparing `{applied, listed, row}`. That is a day, not an
hour, which is why it is not in the three — but without it every room cell is a proof of the
fake, not of the box.

And outside the room: the 14 red cells of Q4 are one test's environment leak. One hour to move
that cell off `TALEBOX_DATA` (or into its own binary) makes `cargo test -p common` mean what it
says; the documented nextest lane is already green.
