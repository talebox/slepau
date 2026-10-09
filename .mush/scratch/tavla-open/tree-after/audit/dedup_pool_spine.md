# Dedup audit — `pool/` × `common::spine` × the slepau skeletons

> **Read-only**, at `1b092d4b` (my own worktree). No build, no test, no server was run and no
> tracked file was touched; the only write is this file. Every `path:line` below I read myself;
> three parallel readers swept the per-service skeletons, the `config/` tables and the
> non-spine `common/` modules, and I re-read a sample of every class they reported.
>
> **Out of scope by instruction:** the savefile lane (a sibling is deleting
> `common/src/cache.rs`, `common::init::backup::{backup_service, seal, Spool}`, `save_db`,
> `Cache`, `CACHE_PATH`) and every path/env-name duplication (the home-relative redesign).
> Anything in `common/src/init/backup.rs` below is reported *because it stays*.

Legend for "identicalness": **(a)** byte-identical bodies differing in one name ·
**(b)** same shape, different field names/types · **(c)** looks alike, different job.
Verdicts: `unify` · `delete` · `leave` · `look closer`.
"Expensive" always means: changes a wire format, a file format, or a signed byte.

## The ranking

| # | finding | verdict | lines | expensive? |
|---|---|---|---|---|
| 1 | `sign_facts` spelled six times; the shared helper exists and is unused by them | `unify` | −50 | no |
| 2 | Five `Fold::op_id` overrides restate the trait's own default | `delete` | −25 | signed (values unchanged) |
| 3 | ~14 atomic writers; three of them promise durability and skip the fsync | `unify`/`delete` | −60 | no |
| 4 | `config::RESERVED` names 3 of the core's 5 config keys — the CLI can unset bookkeeping | `unify` | ±2 | no (file format at risk if abused) |
| 5 | The write-through stamp loop, 6–7 copies | `unify` | −60 | signed (counters) |
| 6 | The pocket's two register readers read keys no writer writes — dead comparisons, live bug | `unify` | −10 | no |
| 7 | Two `newest_node` folds, one in seconds and one in nanoseconds | `unify` | −45 | file format (series rows) |
| 8 | `Pool::snapshot_with` is test-only and its doc names a caller that doesn't call it | `delete` | −15 | no |
| 9 | `common::spine::{tally, notes}` ship but only tests use them; `toy` is `cfg(test)` | `delete`/`leave` | −480 shipped | no |
| 10 | `common::init:={init, init_at, pool_head, refuse_torn}` — the twin ladder, dead | `delete` (in flight) | −90 | no |
| 11 | Table facts stated twice: `carried()` / `routes.toml` `node` / `NODE_FEATURES`; `SERVICE_DEFAULTS.stem` | `unify` | ~15 | file format (dataset names) |
| 12 | The serve/backplane skeleton: layer stack ×9, `socket_opts` ×4, `spawn_backup` ×8, `export_json` ×7 | `unify` | −260 | no |
| 13 | Dead public items across `common/`, `pool/`, one slepau file | `delete` | −200 | no |
| 14 | Doc sentences that contradict the source | `unify` | ~10 lines of prose | no |

---

## 1. `sign_facts` is spelled six times, and its shared home says it isn't — `unify`

The helper exists and is documented as the one every service uses:

- `common/src/spine/boot.rs:162-168`
- doc, `common/src/spine/boot.rs:153-157`: *"the one loading half every spine service's boot
  runs, spelled here so the services do not each spell it."*

Two services do import it (`slepau/kurji/src/db/spine.rs:39` → calls at `:1055`, `:1705`;
`slepau/lanli/src/db/spine.rs:39` → `:663`, `:698`). Six spell it themselves:

**(a)** byte-identical to `boot.rs:162` but for the concrete `&Spine` alias:

| copy | lines |
|---|---|
| `slepau/chunk/src/db/spine.rs` | 619-626 |
| `slepau/progra/src/db/spine.rs` | 272-279 |
| `slepau/zarci/src/store/spine.rs` | 420-427 |

```
fn sign_facts(spine: &Spine) {
	let path = Path::new(pool::K_NODE.as_str());
	match FactKey::load(path) {
		Ok(key) => spine.sign_facts_with(key),
		Err(pool::PoolError::NotFound(_)) => {},
		Err(e) => panic!("Couldn't load the node key at {path:?}: {e}"),
	}
}
```

**(b)** same body plus the box's name, and a `path` parameter for testability:
`slepau/samn/src/db/spine.rs:407-418` (`-> Option<String>`) ·
`slepau/tavla/src/conversation/spine.rs:1482-1492` (`_at(spine, path) -> Option<String>`) ·
`slepau/vreji/src/db/mod.rs:68-78` (`_at`, discards the name).

**(c)** `slepau/auth/src/db/spine.rs:1480-1482` is deliberately *not* this: it stays keyless
(`if let Ok(key) = …`) rather than panicking — its own comment says so. Leave it.

The adjacent boot preamble is copy 8 more times — `Spine::open` → per-service panic message →
`sign_facts` → `initialized()` gate: `slepau/progra/src/db/spine.rs:283-304` ≡
`slepau/chunk/src/db/spine.rs:630-651` is **byte-identical**, including the
`set_aside_savefile` branch; `zarci/src/store/spine.rs:431-452`, `lanli/src/db/spine.rs:654-672`,
`auth/src/db/spine.rs:1468-1493`, `kurji/src/db/spine.rs:1045`, `samn/src/db/spine.rs:443-474`,
`tavla/src/conversation/spine.rs:1496-1512` are the same shape with a different panic sentence
**(b)**. Only the *ladder* after `initialized()` is genuinely per-service — leave that half.

**Verdict `unify`:** the shared body survives in `common::spine::boot`, with one named variant
(`sign_facts_named<S>(spine) -> Option<String>`, tavla's `open_signed` signature is the natural
one) and one `_at(spine, path)` behind it. The open+panic+sign preamble becomes
`Spine::open_signed(path, SERVICE)`-shaped, returning what each service needs.
**Size/risk:** ≈ −50 lines, no format, no signed byte. This one also *fixes* a false doc.

## 2. Five `Fold::op_id` overrides restate the trait default — `delete`

`common/src/spine/facts.rs:330`:

```
fn op_id(op: &Self::Op) -> String {
	blake3::hash(&serde_json::to_vec(op).expect("a folded op is JSON")).to_hex().to_string()
}
```

Five schemas override it with that body and only a different `expect` string **(a)**:
`slepau/auth/src/db/spine.rs:577-581` · `slepau/tavla/src/conversation/spine.rs:393-397` ·
`slepau/zarci/src/store/fold.rs:41-45` · `slepau/samn/src/db/spine.rs:287-291` ·
`slepau/vreji/src/db/spine.rs:107-111`. `slepau/progra/src/db/fold.rs:34-38` restates it once more
as a free function (and the impl calls it at `:41`) because `land()` needs the name too —
`PrograSchema::op_id(&op)` serves that. `lanli` and `kurji` already take the default.
`slepau/chunk/src/db/fold.rs:53-59` is **the one real override** (author-minted ids,
`format!("set:{op_id}")`) — leave it.

**Verdict `delete`** the five overrides plus progra's free fn; the trait's default survives.
**Size/risk:** −25 lines. The *values* are unchanged, so nothing signed moves — but fact identity
is compared across replicas, so a near-copy that drifts is the silent kind of bug. This is
deletion of an opportunity for one.

## 3. Atomic writers: two deliberate survivors, and a dozen copies, three of which lie — `unify`/`delete`

Two implementations are deliberately different and **stay** (each says so):

- `pool/src/store.rs:254` `persist` (+ `:300 write_atomic`), doc `:246-248` *"The one atomic-write
  implementation in the crate; blobs, heads, ledgers and keys all come through here."* Its part
  name is unique per writer (`:312 part_of`, `<name>.<pid>-<n>.part`, doc `:303-311`: *"Two
  processes over one pool are a supported workflow"*), and it takes a `mode`.
- `common/src/init/mod.rs:293` `write_atomic_with` (+ `:280`), doc `:271` *"**The one atomic write
  in the crate.** … what to reach for before copying a tmp-then-rename of your own."* — the only
  **streaming** one (a closure into a `BufWriter`), which is why the seal/checkpoint spool and
  `save_db` use it.

Then, in the same two crates and their neighbours, the copies:

**(a)/(b) no fsync at all, despite the claim:**
- `common/src/federation.rs:1437 write_json` — `part_of` → `fs::write` → `rename`, **no fsync**,
  under the doc `:1433-1435` *"the same as heads: these files are small, and a torn one is the
  difference between a fenced node and a confused one."* Heads go through `store::persist`,
  which fsyncs file **and** dir. This is the one **live gap** in the class.
- `common/src/gossip.rs:485 write_atomic` (private, ~10 lines) and `gossip.rs:251
  RevokedEdit::write_at` — same shape, no fsync; the second one writes `revoked.json`, the file
  every slepau on the box reads.
- `common/src/knobs.rs:539 write`;
- `slepau/auth/src/push.rs:34`, `auth/src/device.rs:160` and `:184` — three copies of one
  best-effort projection writer, byte-identical but for the path constant, and each doc points at
  the other two (*"tmp-then-rename like [`crate::device::publish`]"*, *"like `crate::revoke`
  publish"*) — a cross-reference instead of a helper.
- `slepau/talebox/src/directory.rs:771`, `slepau/talebox/src/fed/node.rs:1557`,
  `slepau/samn/src/db/schedule.rs:296` (fsyncs the file and not the dir; `docs/family_services.md:413`
  describes it accurately as "for the file", so this is a gap, not a doc lie).

**Outside the slepau core, and deliberately so — `leave`:** `client/src/family/store.rs:359/365`
plus five more in that crate (`blobs.rs:499`, `secret.rs:83`, `cache.rs:109`, `journal.rs:1540`)
and `app/src-tauri/src/core/tavla_mirror.rs:330`; `client/Cargo.toml:35-36` ("without reaching
  `common`") and the pool's own test-of-absence (`pool/src/tests.rs:2242
  the_pool_never_reaches_the_app`) keep both crates out of client and app, so the
  unification is *inside* client. `dacru/src/atomic.rs:56` is dacru's survivor and
`dacru/src/daemon.rs:504 write_under` is a clone whose own comment (`:502-503`) says *"Wave 2
folds this into one `dacru::atomic::write` call … once that module exists"* — the module exists:
`delete` the clone.

**Verdict:** `unify` the in-crate copies onto the survivor each crate already has; `leave` the
pool/init pair (different constraints, mutually cited) and the client/dacru pairs.
**Size/risk:** ≈ −60 lines in scope, no file/wire/signed byte change (an atomic write's payload
is the same bytes). The only observable change is added durability — which is the point, and the
reason `federation::write_json` is the one to do first: a torn `doc.json` is the difference
between a fenced node and a confused one, which is its own doc's sentence.

## 4. `config::RESERVED` names three of the core's five config keys — `unify`

- `common/src/spine/config.rs:17` — `pub const RESERVED: [&str; 3] = [K_INITIALIZED, K_NEXT_SEQ, K_CHECKPOINTS];`
- `common/src/spine/mod.rs:86-94` defines **five** keys (`K_INITIALIZED`, `K_NEXT_SEQ`,
  `K_CHECKPOINTS`, `K_BASE = "base"`, `K_MARKS_DROPPED = "oplog_marks_dropped"`), and the module
  doc `:25-26` says *"The core owns **two tables** … and **four of config's keys**: initialized,
  `oplog_next_seq`, checkpoints, and `oplog_marks_dropped`"* — three tables (`config`, `oplog`,
  `base`, `:76-84`) and five keys.
- The gate is real: `slepau/talebox/src/spine.rs:367` `if (unset || value.is_some()) &&
  config::is_reserved(&key)` is the CLI's refusal, so today
  `talebox spine <svc> config unset oplog_marks_dropped` (and `… config base …`) is accepted.
  Unsetting the dropped-marks row lets `Spine::marks` fall, which is exactly what the comment at
  `mod.rs:904-905` states: the dropped counts land in the same transaction "so [`Spine::marks`]
  rises monotonically across trims and no later head rewinds a mark this one already carried."

**Verdict `unify`:** the `K_*` consts are authoritative; `RESERVED` and the doc should say five
(or `RESERVED` should be derived from them so the two cannot drift again).
**Size/risk:** ±2 lines plus a doc fix. It changes what the CLI refuses — no file or wire format,
but the *file format's* invariants are what it protects. Cheap, and it is a foot-gun today.

## 5. The write-through stamp loop, six or seven times — `unify`

`Spine::next_counter(actor)` → `Stamped::new(counter, op)` → `spine.commit(rows, stamped, actor,
true)`, once per service **(a)/(b)**:
`slepau/zarci/src/store/mod.rs:135-143` ≡ `slepau/samn/src/db/mod.rs:148-156` (module the local
name) · `slepau/auth/src/db/spine.rs:1039-1047` · `slepau/lanli/src/db/spine.rs:577-585` ·
`slepau/progra/src/db/mod.rs:236-244` · `slepau/kurji/src/db/def.rs:3050-3058` (already factored
as `fn stamp`) · `slepau/tavla/src/conversation/spine.rs:1209`. `slepau/chunk/src/db/mod.rs:174-178`
is **(c)**: `type Op = Op`, chunk mints no counter.

**Verdict `unify`:** kurji's `stamp()` is the shape; a `Spine::stamp_and_commit(rows, ops, actor)`
(or a `Schema` hook for the counter source) answers all seven.
**Size/risk:** ≈ −60 lines. **This touches signed bytes:** the counter is part of the fact and
facts are signed, so a wrong refactor mints different counters and replicas disagree about
identity. Do it with the existing counter/marks tests as the guard, and don't touch
`next_counter` itself.

## 6. The pocket's two register readers read keys nobody writes — `unify` (live bug)

- `client/src/pocket.rs:152-157`:
  `doc_epoch(signed) = signed.get("doc")?.get("doc_epoch")?.as_u64()` and
  `watermark_secs(signed) = signed.get("secs")?.as_u64()`.
- The writers: `common/src/gossip.rs:656-659` puts `serde_json::to_value(SignedDoc)` in
  `Bundle.doc`, and `SignedDoc` is `{ doc: String /* TOML text */, root, sig }`
  (`common/src/federation.rs:875-878`); the watermark is `SignedWatermark { table, counter, node,
  sig }` (`common/src/gossip.rs:276-287`) — the field is `counter`, not `secs`.
- So `get("doc")` is a `Value::String` and `.get("doc_epoch")` is always `None`; both comparisons
  in `Pocket::absorb` (`client/src/pocket.rs:319-323`, `:339-349`) are `0 > 0` — false forever.
  The head readers next to them (`:119-126`) read `{"head":{"dataset","seq"}}` correctly against
  `SignedHead` (`pool/src/head.rs:487-494`), which is what makes the asymmetry a drift and not a
  different convention.
- The tests pin the fossil shape: `client/src/pocket.rs:586` `json!({"doc": {"doc_epoch": 3}})`,
  `:597`, `watermark: Some(json!({"secs": 100, …}))` — so they stay green while the real bundle
  never advances the pocket's doc or watermark.
- The correct reader is already in the owning crate: `client/src/record.rs:168 Record::epoch()`
  (and its own comment *"A body whose epoch can't be found is refused, never treated as epoch 0
  and quietly accepted"*).

**Verdict `unify`:** one reader per signed register, in the crate that owns the shape; the pocket
keeps none. **Size/risk:** ~10 lines, no format. Behaviour changes (pockets start carrying the doc
and watermark), so the fossil bundles in `pocket.rs`'s tests must move in the same change or the
bug stays hidden. This is outside the slepau core, but it is the same class as the rest of this
audit and it is the one item here that is a *bug* today.

## 7. Two `newest_node` folds, one in seconds and one in nanoseconds — `unify`

`common/src/vreji.rs:527 newest_node(key) -> Option<(u64,[u64;5])>` folds
`r.timestamp_nanos()`; `slepau/vreji/src/fed.rs:350 newest_node(db, key)` folds
`node_values` (`:312`), which divides by `1_000_000_000`. Both are live — common's from
`common/src/init/backup.rs:801`, fed's from `slepau/vreji/src/pulse.rs:282` and
`slepau/talebox/src/update.rs:426,428`; `slepau/vreji/src/safety.rs:242` is a pure delegation to
fed's. **(b)** same fold, different handle *and* different unit.

**Verdict `unify`:** `node_values` + the db-taking `newest_node` move into `common::vreji` (which
already owns the row schema), leaving a three-line opener for the `&str` caller; delete
`safety.rs:242`. **Size/risk:** ~45 lines, six call sites. No wire/signed byte, but the series
rows are the file format: returning the wrong unit shifts the seal ruler by 10⁹.

## 8. `Pool::snapshot_with` is test-only and its doc names the wrong caller — `delete`

- `pool/src/lib.rs:1151` doc: *"The one call `backup_service` makes."*
- `common/src/init/backup.rs:631` — that lane calls `pool.snapshot_reader_with(&name, plain,
  &budget, applied)`. So the claim is already false at `1b092d4b`, before the sibling's deletion.
- Every remaining caller of `snapshot_with` sits inside a `#[cfg(test)]` module:
  `common/src/spine/boot.rs:384,438,464` (tests from `:171`) ·
  `pool/src/tests.rs:798,1339` · `slepau/{progra,auth,lanli→no,zarci,kurji,chunk}` —
  `progra/src/db/spine.rs:500,524` (tests from `:364`), `auth/src/db/spine.rs:2955,2993`
  (from `:1674`), `zarci/src/store/spine.rs:730,756` (from `:522`),
  `kurji/src/db/spine.rs:3552,3576` (from `:1715`), `chunk/src/db/spine.rs:1164,1193`
  (from `:723`).
- The shipped siblings are live and different: `Pool::snapshot` (`lib.rs:1140`) from
  `pool/src/cli.rs:504`, `pool/src/escrow.rs:599`, `slepau/auth/src/knobs.rs:296`;
  `Pool::snapshot_reader` (`:1188`) from `pool/src/cli.rs:496`; `snapshot_reader_with` from the
  seal lane; `snapshot_at` (`pub(crate)`, `:1169`) from `pool/src/release.rs:1228`.

**Verdict `delete`** `snapshot_with` (its tests move to `snapshot_reader_with`, which the doc
itself says is byte-identical for the same plaintext and `Applied`), or at minimum fix the doc.
**Size/risk:** ~15 lines plus ~10 test call sites; no format. (A `pub` API disappears from a
workspace-internal crate.)

## 9. `common::spine::{tally, notes}` ship but only tests use them — `delete`/`leave`

- `common/src/spine/mod.rs:62-68` declares `pub mod notes; pub mod tally; #[cfg(test)] pub(crate)
  mod toy;` — three siblings, one gated.
- `tally` (190 lines) is used only from `#[cfg(test)]` code (`spine/seal.rs:837-1041`,
  `spine/facts.rs:828`) — it is `toy`'s peer and should be gated like it: `#[cfg(test)]
  pub(crate) mod tally;`.
- `notes` (293 lines) is used only from `slepau/talebox/src/fed/tests/matrix.rs:33,634-664` and
  `…/matrix/receiver.rs:37,95-301` — cross-crate *test* support, so it cannot be `cfg(test)`
  without a test-support feature. Its module doc (`notes.rs:1-19`) is an explicit design
  statement ("the engine spike's model fold … the smallest schema that *is* the rule"), so this is
  `leave` — but see §14 for the one sentence in it that is wrong.

**Verdict:** `delete`/gate `tally` (~190 lines of always-compiled surface); `leave` `notes` with
the doc fixed. No format risk.

## 10. `common::init`'s ladder — the twin of `spine::boot::ladder` — `delete` (in flight)

Confirmation, not a new claim: the two ladders are the same three rungs with the same refusal
sentences — `common/src/init/mod.rs:143-220` (`init_at`, `pool_head`, `refuse_torn`,
`refuse_the_future`) versus `common/src/spine/boot.rs:50-146` (`ladder_at_with_marks`,
`pool_head`, `refuse`), with `boot.rs:6-7` saying it outright (*"The one difference from
[`crate::init`]'s ladder is the pool half"*). `init::{init, init_at, pool_head, refuse_torn}` have
no shipped caller; `init::read_db` (`boot.rs:90`) and `init::pool_head_bytes` (`boot.rs:115`) stay
live, so `boot` survives. `init::pool_head_bytes`' doc (`:157-161`) will need one word changed once
its second caller is gone — it says *"the shared half of every recovery ladder"*.

**Verdict `delete`** the four dead items (the sibling is doing it), **`leave`** the rest.

## 11. Facts in two tables

- **`node = true` markers.** `config/routes.toml:46,52,60,73,100,115,126` `node = true` (7
  services) and `:81,95,122,128` `optional = true`; `slepau/talebox/src/serve.rs:73-130`
  `carried()` (5 always + 4 behind `cfg(feature=…)`); `scripts/build.nu:30 NODE_FEATURES =
  "lanli,progra,web-search"`. Today the three agree (always5 ∪ `NODE_FEATURES` = the seven
  `node = true` rows), and **nothing pins it** — `slepau/talebox/tests/it/config_audit.rs` never
  reads a `node` key. `scripts/stack.nu:255-275` is the only reader, and its own comment records
  the scar from the last drift: a lane that omits a carried service sets no socket, the binary
  falls back to the compiled-in `:4000`, and two boxes fight over the front door.
  **Verdict `unify`:** `carried()` + `NODE_FEATURES` are authoritative; assert the markers in
  `config_audit.rs` (ports are already generated-and-asserted, dedup 1.3; the marker was left
  behind). ~7 lines, no format.
- **`SERVICE_DEFAULTS.stem`** (`slepau/talebox/src/first_boot.rs:732-782`) states the pool dataset
  name per service; it is written out as `{SVC}_POOL_DATASET` at `:861-870` and stated a third
  time by hand in `config/talebox/{dev,prod}.toml`, while the runtime truth is
  `Conf.pool_dataset`. Name and `has_db` are pinned to `carried()`
  (`first_boot.rs:796-812`, `first_boot/tests.rs:174-199`); `stem` is pinned to nothing.
  **Verdict `unify`:** assert `stem == Schema::SERVICE` and the shipped `*_POOL_DATASET`.
  **Risk:** the dataset string is a *directory name in the pool* — editing the wrong copy orphans
  every head the box already holds (the exact hazard the `D4` comment at `first_boot.rs:846-857`
  describes).
- **Test-only copy:** `slepau/talebox/tests/it/config_audit.rs:37 const CARRIED: [&str; 5]`
  restates `serve::carried()`; the test already links the crate — `delete` the const.
- **`SERVICES`/`SEALS`** (`common/src/conf.rs:59-63` / `:85-87`): two universes with two jobs
  (env-prefix validation / ceremony picker) — `leave` the sets, but `:59`'s doc *"Every slepau
  there is"* is false (lasna is in the list and `serve.rs:16` says it is the tunnel daemon, "not a
  slepau"): one-word fix.

## 12. The serve/backplane skeleton

Counts are of copies I read; all `unify`, none expensive.

- **The error/concurrency layer block** (`.layer(ServiceBuilder::new().layer(HandleErrorLayer::new(
  |_| async { StatusCode::SERVICE_UNAVAILABLE })).concurrency_limit(100))`) appears **9 times**:
  `slepau/{auth:226-233, chunk:152-158, kurji:164-170, lanli:220-226, progra:146-151, samn:101-107,
  vreji:100-106, zarci:91-97}` plus `slepau/lasna/src/server.rs:58-64`. The 30 s `TimeoutLayer`
  rides with it in a subset. One helper returning `impl Layer`, the fence/`Extension` as an
  argument, saves ~90 lines; the only hazard is preserving layer order per service.
- **`spine_backup_service` spawn** — 8 copies, same three lines:
  `auth/src/serve.rs:342-348`, `chunk:302-308`, `kurji:394-400`, `lanli:98-104`, `progra:197-203`,
  `samn:147-153`, `tavla:117-123`, `zarci:144-150`. One `common::init::backup::spawn_backup(…)`
  saves ~40. (`vreji` has a spine and no lane, deliberately — `docs/family_services.md`.)
- **`socket_opts`** — 4 byte-identical bodies: `lanli/src/serve.rs:287-293`,
  `zarci/src/serve.rs:48-54`, `samn/src/serve.rs:51-57`, `kurji/src/serve.rs:776-782`; tavla
  overrides `conf: None` with a comment. `common/src/socket.rs:170` owns the struct but cannot
  call `auth::revoke::still_valid`, so the helper belongs in `auth`. ~28 lines.
- **One-line `common::spine` wrappers** — `export_json` ×7 (identical but for the schema type:
  `auth:1462`, `chunk:453`, `kurji:1039`, `lanli:464`, `progra:213`, `samn:387`, `zarci:332`),
  `reload` ×2 (`lanli:548-553` ≡ `chunk:604-609`), `adopt_facts` ×2 (`lanli:538-543` ≡
  `kurji:1644-1649`), `adopt()` ×3, `spine()` accessor ×4. A `Spine<S>` method or one
  `Schema`-driven fn answers them. ~50 lines, zero risk.
- **Test helpers copied across `socket.rs`** — `msg` ×6, `value_json` ×6, `test_db` ×2,
  byte-identical: move into `common::test_env`. ~30 lines, test-only.
- **`websocket_handler` boilerplate** ×6: samn `:24-40` ≡ zarci `:22-36` byte-identical; lanli and
  tavla differ in one variable name; chunk and kurji are genuinely different jobs (brotli,
  `ClientIp`, five extractors). `look closer`: the body already *is*
  `common::socket::upgrade_socket`; what is left is extractor plumbing, and `docs/ram.md:428`
  (W1) schedules the dispatch table for a different reason.

## 13. Dead public items

**`common/`:**
- `common/src/init/mod.rs:86,109,146,197` — `init`, `init_at`, `pool_head`, `refuse_torn`
  (see §10).
- `common/src/utils.rs:537 get_hash` (0 callers) · `:95 gen_64` and `:94 gen_proquint64` (only
  `gen_proquint32` survives) · `:514 log_env` (body entirely commented out, still called from
  `common/src/node.rs:283` and `slepau/lasna/src/main.rs:115`) · `:120-124 REGEX_TITLE/
  REGEX_ACCESS/REGEX_PROPERTY` (leftovers from the notci extraction; `notci/src/note.rs:73-74`
  compiles its own).
- `common/src/http.rs` — a 46-line module with one live line: `static_routes()` returns an empty
  `Router` (bodies commented at `:34-45`) and its only caller is
  `slepau/auth/src/serve.rs:222 .fallback_service(…)`. The tree already says it:
  `slepau/talebox/tests/it/config_audit.rs:432` *"`common::http::static_routes` is an empty
  router"*. Delete the module, `common/src/lib.rs:13`, and the fallback.
- `common/src/resource.rs:66,70` (`Mode::takes_value`/`answers_value` — `emit_ts` uses neither) ·
  `common/src/socket.rs:31`'s re-export line has no importer (chunk imports `common::resource`
  directly) · `common/src/stage.rs:127 Verdict::is_staged` (test-only callers).
- `slepau/vreji/src/fed.rs:206 log_fence` — zero callers, and it writes the same `fed_fence` row
  that `common/src/fenced.rs:215` writes. Delete the writer, keep one `FED_FENCE` const
  (`common/src/vreji.rs:580`); the key is an append-only log column, so it must stay
  byte-identical.
- `slepau/zarci/src/ends.rs` — **0 bytes**, and `slepau/zarci/src/lib.rs` does not declare it.

**`pool/`:** `Pool::snapshot_with` (§8). `pool/src/canon.rs` is *not* dead — see below.

## 14. Doc sentences that contradict the source

Each is a one-line fix; `docs/` is code here, and `scripts/gates/doc_cites.py` only checks that a
citation resolves, not that the sentence is true.

| doc | claim | source |
|---|---|---|
| `common/src/spine/boot.rs:153-157` | "the one loading half every spine service's boot runs, spelled here so the services do not each spell it" | six services spell it (§1) |
| `common/src/spine/mod.rs:25-26` | "two tables … four of config's keys" | three tables, five keys, `mod.rs:76-94` (§4) |
| `pool/src/lib.rs:1151` | "The one call `backup_service` makes" | `common/src/init/backup.rs:631` calls `snapshot_reader_with` (§8) |
| `common/src/spine/notes.rs:80-82` | the model's version is "Content-addressed like chunk's `value_hash`" | this is blake3 of the words; chunk's `value_hash` is `fnv1a` of the raw value — `slepau/chunk/src/db/view.rs:211`, cited as such at `common/src/node.rs:459` |
| `common/src/knobs.rs:537` | "**Auth is the only caller**" (of `knobs::write`) | `slepau/talebox/src/settings.rs:65,94` also call it — the deliberate stopped-box door, and `docs/auth_super.md:142` agrees; reword to "while the box serves" |
| `docs/persistence.md:98-99` | "**Checkpoint when** `ops_since_checkpoint > 10_000` OR `24 h …`" | the code is `CHECKPOINT_OPS.max(core_rows / CHECKPOINT_ROW_SHARE)` — `common/src/spine/seal.rs:373-374`; `docs/ram.md:113` has it right, `persistence.md` never mentions the row share |
| `client/src/union.rs:132` | cites `common::stage::StageJournal` | no such type (`common/src/stage.rs:76-90` names `client::journal::Journal`) |
| `slepau/talebox/src/lib.rs:22-38` | module table, 15 rows | `settings.rs` exists and is declared at `lib.rs:50` but has no row |
| `slepau/talebox/src/main.rs:30` | "serve: **auth, chunk, kurji and vreji** on their own ports" | `serve.rs:92-99` carries tavla always; this is user-facing `--help` |
| `docs/testing.md:63` | socket tests "✅ chunk, kurji, samn, zarci" | `slepau/lanli/src/socket.rs` and `slepau/tavla/src/socket.rs` both carry test modules |

---

## Worth doing — the three I would schedule

1. **One `sign_facts`/boot preamble (§1).** The helper exists, two services already use it, its
   doc is false, and six copies carry a panic message and a key-loading rule that must never
   diverge. ≈ −50 lines, no format, and it retires a live doc lie in the same commit.
2. **One atomic write per crate, and close the two that claim durability and don't (§3).**
   `common/src/federation.rs:1437` (`doc.json` — a torn one fences a node, per its own doc) and
   the two in `common/src/gossip.rs` (one of them `revoked.json`, read by every slepau) are the
   real payload here; `auth`'s three projectors, `samn`'s schedule and `talebox`'s two follow.
   ≈ −60 lines and the only *correctness* change in this report that is one call to make.
3. **The two identity tables (§2 + §4).** Five `op_id` overrides that restate the trait default
   and a `RESERVED` list naming three of five keys: both are "one fact stated twice", both are
   where a future drift would be silent (fact identity across replicas; a CLI that can unset the
   core's bookkeeping), and between them they are ~25 deleted lines and one doc fix.

Then, next: §6 (the pocket's dead comparisons — a bug, needs its fossil tests reshaped in the same
change) and §5 (the stamp loop — signed bytes, so it wants its own careful commit).

## Looked at, clean

- **`pool::seal` vs `common::spine::seal`** — not duplication, a layering: `pool/src/seal.rs:1`
  is the crypto/address layer (`SEAL_FORMAT`, `Address` = blake3 of the *sealed* bytes,
  `FamilyKey`), `common/src/spine/seal.rs:3-7` is the checkpoint+envelope lane, and the two format
  numbers guard two nested layers (`spine/seal.rs:166-170` says exactly that). Same for
  `Sealer`/`Budget` vs `Spine::checkpoint_at`: the `Sealer` drives the spine's checkpoint and owns
  only the policy, and `Sealer::set_floor`/`trim` are the spine's `marks`/`oplog_trim_marks`.
- **`pool/src/canon.rs`** — not a canonicaliser but a fixed fixture pinning the addresses
  (`:1`, `:22-24`, `:53-58` explain why it is not `#[cfg(test)]`). The "canon" word covering five
  different things — `pool::canon` (fixture), `slepau/talebox/src/canon.rs` (head → plaintext
  reassembly), `slepau/chunk/src/canon.rs` (the demote forecast, the other half of talebox's),
  `slepau/kurji/src/canon.rs` (tree write doors) and `dacru/src/canon.rs` (the mount's journal
  side) — is a naming collision over complementary halves, not duplication. The two signing
  canonicalisations (`federation::SignedDoc::signing_payload` over TOML text,
  `spine::facts::{FACT_DOMAIN, fact_payload}` over op JSON) are domain-separated by design; merging
  them would break signatures — `leave`.
- **Marks / tombstones / ack** — `pool::head::{Marks, HighWater, LiveMarks}` is *coverage* (an
  author→count map raised by `Marks::raise`), `Applied.ops` is the per-op ack
  (`head.rs:193`, mirrored by `client::journal::Record::Ack`), `Pen` (`head.rs:648`) is not a mark
  at all, and `client/src/family/source.rs` contains no marks or tombstones whatever — it is a
  record fetcher. Both acks ride signed head bytes, so any unification would be a `HEAD_FORMAT`
  change: `leave`. (`docs/replication.md:59-62` sitting "the seal *is* the ack" next to "per-author
  marks" is the one sentence that misleads a reader; not worth a commit on its own.)
- **"Verify the bytes"** — `pool::scrub::scrub` (`scrub.rs:62-76`) re-reads and re-hashes
  (`store.rs:151 if Address::of(&bytes) != *address`, reached via `store.get`); `pool/src/exit.rs:722`
  re-reads and re-hashes a restore; `client/src/blobs.rs:300` re-hashes incoming bytes. The
  prior audit's "`blobs::verify` is only a stat" names the wrong function: `common/src/blob.rs:243
  verify` is the Ed25519 `Authorization: Node` check (`:248-282`), and the stat-only sweep is
  `slepau/kurji/src/db/blobs.rs:525` (`:541 if !path(&b3).exists()`) — which `docs/kurji.md:797-802`
  documents honestly and by name ("The detector is a `stat`, not a hash — said here so nobody
  assumes a scrub"). Three different jobs, and the doc is right about all three.
- **The byte-identity pins** — `pool/src/canon.rs:40-50` says what it does and does not pin: the
  substrate underneath every service (a dependency bump moves the per-shape tests on both sides
  and they stay green), while the shapes are pinned where they live
  (`a_streamed_envelope_is_the_buffered_one`, kurji's
  `two_serializations_of_one_state_are_the_same_bytes`). `docs/best_practices.md:122`,
  `docs/ram.md:221` and `docs/ram.md:384` (`canon/tests.rs` exists, at
  `slepau/talebox/src/canon/tests.rs`) all hold.
- **`docs/persistence.md`'s status block, verified against source** — nine services carry a spine,
  eight run the lane (`grep spine_backup_service`: auth, chunk, kurji, lanli, progra, samn, tavla,
  zarci; vreji's is unregistered and `slepau/vreji/src/serve.rs` has no lane); the CLI arms are
  exactly `auth|chunk|kurji|zarci` + tavla (`slepau/talebox/src/spine.rs:100-118`); the retention
  sweep is one implementation run by samn and vreji (`slepau/{samn,vreji}/src/serve.rs` both build
  a `sonnerie::retention::Sweep` through `maintenance_service`). All true.
- **`AGENTS.md`'s "per-IP rate limits" gotcha** — true and already unified: one
  `common::utils::{rate_limit, governor}` (`utils.rs:288,307`, whose doc says it replaced ten
  hand-rebuilt chains), chunk `governor(2,5)` (`chunk/src/serve.rs:87`), auth `governor(2,5)` plus
  the burstier `governor(5,30)` tier (`auth/src/serve.rs:111-112`).
- **`common/src/note.rs:14`** is a genuine pure re-export (`pub use notci::note::*`); `dacru` and
  the client link `notci` directly, and no forked grammar is left. `common/src/proquint.rs`,
  `client_ip.rs`, `alloc.rs`, `error.rs`, `tls.rs`, `reach.rs`, `household.rs`, `fenced.rs`,
  `sonnerie.rs`(+`retention.rs`): single definitions, multi-crate consumers, no slepau mirror.
- **knobs** — one resolver, one default table (`config/knobs.toml`), `common/src/models.rs:226`
  reuses `knobs::resolve_from`; nothing reads the file directly except `scripts/dev.nu:71` (a
  script cannot link Rust). The only restatement is the output side (a `Value` for the wire vs a
  `String` for a terminal) — `leave`.
- **`common/src/{push,vreji,samn,wire,federation,models,node,socket,resource,stage}.rs`** — each
  type is defined once; `slepau/auth/src/push.rs` owns the writer of `common/src/push.rs`'s file
  (one path constant, one serializer); `client/src/record.rs` is a documented projection with a
  cross-crate pin (`common/src/federation/tests.rs:1313`); `resource.rs`'s one consumer
  (`slepau/chunk/src/socket.rs:107`) is a staged migration named in `docs/ram.md:536`.
- **`ends.rs` fleet, `chunk/src/socket.rs` (3847) and `kurji/src/socket.rs` (2639)** — genuinely
  service-specific protocol; no cross-service block ≥6 lines beyond three-line test helpers.
  `test_env.rs` is already unified (dedup 2.14-2.16); the tavla/lanli session fixture is a
  byte-identical pair but deliberately so (`lanli/src/test_env.rs:5-7`: auth's is `pub(crate)`).
- **The `client`/`app`/`dacru` copies** (the six tmp+rename writers, six `tmp_path`, `fnv1a` ×3,
  `MutexRecover` ×2, `client`'s `tls_config` restated at `slepau/talebox/src/blob.rs:820`,
  `Registration` ×3, tavla's own proquint table beside `common::proquint`) — all `leave` or
  client-internal, each blocked by a crate wall the tree states out loud (`client/Cargo.toml:35-36`,
  `client/src/lib.rs:98`). Tavla's proquint is the one worth a second look: conversation ids are
  filenames (`slepau/tavla/src/ends.rs:503`), so the two spellings must agree — `look closer`.

## Could not decide without running something

- §6's pocket bug is verified by reading the writers and the readers; I did not run the client's
  tests, so I cannot say from here whether some other path advances `state.doc` — the code says
  `absorb` is the only writer, and the fossil bundles at `pocket.rs:586,597` are consistent with
  the bug, not with a working path. It needs one `cargo test -p client pocket` to confirm.
- §5 (stamp loop) and §2 (`op_id`): both touch fact identity. The values should not move, but
  "should not" is exactly the claim a test should make, and this audit ran none.
- §12's layer-order question (timeout inside vs outside the concurrency limit): pinning it needs
  the services' own request tests.
