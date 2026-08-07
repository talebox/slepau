# Talebox consolidation plan

Three jobs, in order: close the six red tests, make the suite fast enough
that everyone runs it, and restructure what the plan's implementation grew
into. `docs/talebox_plan.md` said what the system should do; this document
says how the code gets there with the least code — and how it stops
regrowing.

Where we are, measured (2026-08-07, debug profile, `--test-threads=4`):

| | |
|---|---|
| Red tests | **6**, exactly the six each pinning a real gap (below) — everything else green |
| `talebox` unit tests | 122 in **1.6 s** |
| `talebox` integration suite | 13 binaries, ~72 tests, **~5.5 min** serialized by cargo |
| `slepau/talebox/src` | 11,872 LOC (2,353 of it in-tree tests) |
| `tests/node/mod.rs` harness | 848 LOC, compiled into ~8 of the 13 test binaries |
| Biggest files | `fed.rs` 2,168 · `doc.rs` 1,981 · `web.rs` 1,619 · `auth/fed.rs` 933 |

---

## Part 1 — Close the six red tests

Each red test pins a place where the implementation stops short of the
plan. None needs new machinery — every fix is a caller for something that
already exists. Ordered smallest-first so the suite goes green in visible
steps.

### 1.1 `Ceremony::with_wire` gets its production caller (1 test)

**Pins:** `promises.rs::the_handover_the_plan_documents_has_a_caller_outside_its_own_tests`

The seam is one line wide. `auth/src/serve.rs:70` builds
`Ceremony::open()` and its own doc comment (L65–69) describes the handover
that never happens. Meanwhile `talebox/src/serve.rs` installs
`common::node::Plane` **before** any service builds (L187), and
`common::node::wire()` (node.rs L535) returns the plane's `WireHandle` — or
`Default` when there is no plane, which is byte-for-byte what
`Ceremony::none`/`open` already construct.

**Fix** — `auth/src/serve.rs:70`:

```rust
let ceremony = Arc::new(Ceremony::open().with_wire(common::node::wire()));
```

- In the one binary: the plane is installed first, so the ceremony holds
  the very handle `fed::spawn`'s transport drains. `Ceremony::wired()`
  turns true, `Approved.delivered` turns true, a signed doc reaches the
  peers on the click that signs it, and flips stop demanding `--dead` for
  live peers.
- In the standalone `auth` binary: no plane, default handle, `wired() ==
  false` — today's behaviour, unchanged, which is correct for a box with
  no peers.

~1 LOC. Do this first; it also un-deadens the `delivered`/`keys` branches
that Part 3 would otherwise have to treat as dead code.

### 1.2 Revocation reaches live sockets (3 tests)

**Pins:** `revocation.rs::{revoking_a_member_drops_the_socket_they_are_holding, revoking_one_member_leaves_everybody_elses_socket_alone, changing_a_password_ends_the_sessions_that_used_the_old_one}`

Today the watermark (`auth/src/revoke.rs`) is only read by
`validate::authenticate` — i.e. at the *next HTTP request*. A live
websocket is authenticated once at upgrade and never again; the machinery
to close it (`ResourceMessage::close_for_users`, socket.rs L37–47, filtered
in `handle_resource` L218) exists with **zero callers on the revoke path**.
And a password change (`db/modify.rs::mod_user`, L130–132) calls
`reset_pass` without touching the watermark at all — the old cookie keeps
reading.

Two mechanisms, both cheap, and they cover different deployments:

**(a) The honesty bound — watermark check on the ping tick.** The socket
loop already wakes every 20 s to ping (`common/src/socket.rs` L366). Add an
optional validity closure to `SocketOpts`:

```rust
pub struct SocketOpts {
	pub brotli: bool,
	pub conf: Option<&'static Conf>,
	/// Checked on every ping tick; `false` closes the connection.
	pub valid: Option<Box<dyn Fn() -> bool + Send + Sync>>,
}
```

and in the ping arm: `if opts.valid.as_ref().is_some_and(|f| !f()) { break; }`.
Each service that authenticates its socket supplies the closure; chunk's
`websocket_handler` already holds `UserClaims` with `user` and `iat`
(carried precisely for the watermark — `auth/src/lib.rs` L132):

```rust
valid: Some(Box::new({
	let (user, iat) = (user.user.clone(), user.iat.clone());
	move || auth::revoke::accepts(&user, &iat)
})),
```

`revoke::accepts` stats the file at most once a second, so this costs
nothing. It works in **every** deployment — one binary, nginx-fronted
separate processes, anything that shares `REVOKED_PATH` — and bounds a
live socket's life after revoke at ~21 s, inside the tests' 30 s window
and inside promise 17's own wording ("bounded and visible, never
pretend-instant"). ~15 LOC in common, ~6 per socket-bearing service.

**(b) The wire's word — instant close through the plane.** In the one
binary, auth can name the user and every carried service's fanout is
reachable: `Plane::resources` (node.rs L255) already maps
service → `ResourceSender`. Add to `common/src/node.rs`:

```rust
/// Closes every carried service's sockets held by these users. A no-op
/// without a plane — the ping-tick watermark check is the bound there.
pub fn close_sessions(users: HashSet<String>) {
	if let Some(plane) = Plane::current() {
		for tx in plane.resources.read().unwrap().values() {
			tx.send(ResourceMessage {
				close_for_users: Some(users.clone()),
				..Default::default()
			}).ok();
		}
	}
}
```

and call it from `DBAuth::revoke` beside the existing
`revoke::publish(...)` (db/mod.rs L187). ~15 LOC. This is the sentence
"live sockets drop on the wire's word" with code behind it; (a) remains
the honest floor for the split deployment.

**(c) Password change is a revocation.** In `mod_user`'s pass branch
(db/modify.rs L130) and in the self-service reset path, after
`reset_pass` succeeds:

```rust
user.revoke(get_secs());
// then, once, after the write lock drops:
crate::revoke::publish(self.revocations());
common::node::close_sessions([user_name].into());
```

`User::revoke` (user/src.rs L95) already clears sessions and sets the
watermark; the gap was purely that nobody called it on a password change.
~6 LOC.

Scoping comes free: (a) checks each connection's own claims, (b) names
users explicitly — so `revoking_one_member_leaves_everybody_elses_socket_alone`
passes by construction, not by care.

### 1.3 Decline is a signal, not a silence (1 test)

**Pins:** `join_ceremony.rs::a_declined_join_stops_the_joiner_instead_of_polling_forever`

`DELETE /fed/joins/{id}` (auth/src/ends/fed.rs L233) removes the join and
tells no one. The joiner's poll loop (`talebox/src/first_boot.rs`
`poll_for_doc`, L360–429) reads `GET /fed/doc`'s 404 as "not yet" —
correct, and therefore "no" and "not yet" are the same event.

**Fix — the joiner polls its own booking.** The joiner already knows its
join id: it *is* the invite id it posted (`JoinRequest.id`). Three moves:

1. **A public status door.** `GET /fed/joins/{id}` in
   `ends::fed::public_routes()` — public for the same reason `/fed/join`
   is (the asker has no account), answering only *existence*, never the
   record: `200 {"pending": true}` while the join is booked, `404` once it
   isn't. Nothing secret leaks: the id was minted onto a link that already
   travelled by text message, and the secret burned at redemption.
   Register the path in `tests/dialed.toml` so both ends stay agreed.
2. **Carry the id.** Add `id` to `JoinPending` (first_boot.rs) so a
   resumed poll can still ask.
3. **The loop distinguishes.** In `poll_for_doc`, when `/fed/doc` doesn't
   enroll us, also poll `/fed/joins/{id}`. Booking present → keep waiting.
   Booking **gone** → check `/fed/doc` one final time (approval signs the
   doc *before* deleting the join — ends/fed.rs L220–221 — so this order
   is race-free): enrolled → done; not enrolled → **declined**, print it
   by name ("the admin declined this join") and exit non-zero.

No new DB state, no tombstone, ~10 LOC in auth + ~25 in first_boot. (The
`410 Gone` tombstone variant buys a cleaner status code at the price of a
declined-set in `DBAuth` that needs pruning; the double-check above gets
the same honesty for free. If the set ever exists for other reasons,
upgrade the endpoint then.)

### 1.4 `GET /export` — the exit hatch as a personal right (1 test)

**Pins:** `exit_readable.rs::any_user_can_download_their_own_data_and_only_their_own`

The export ceremony exists (`talebox export --out` → `pool::exit`,
covered green by the other two tests in the file) but only as a CLI an
admin runs on the box. Promise 9's self-service half has no door: the test
`GET`s `/export` on **chunk's** port with a member cookie and gets 404.

**Fix — chunk grows the door; the pattern is per-service.**
`DB::get_chunks(user)` (chunk/src/db/def.rs L137) is already the exact
scope the promise names — it returns nothing for `public` and only the
caller's readable set. The handler is a serializer over it:

```rust
// chunk/src/ends.rs
pub async fn export(db, user_claims) -> Result<impl IntoResponse, DbError> {
	if user_claims.user == "public" { return Err(DbError::AuthError); }
	// [{ id, created, modified, value }] — the note as the words the
	// family typed, the same readability bar exit_readable.rs holds the
	// CLI export to.
	Ok(Json(db.read().unwrap().get_chunks(&user_claims.user) …views…))
}
```

mounted as `.route("/export", get(ends::export))` inside the
authenticated router. ~30 LOC including the view mapping. Media gets the
same door in a follow-up (a JSON manifest + the originals the user may
read); the front door can later aggregate the per-service exports into one
"Download my data" zip — but the promise, and the test, are satisfied at
the service door, which is also where the read-scope authority lives.
Log it through vreji (`chunk_export`), because an exit hatch nobody can
audit is its own kind of leak.

### Order and validation

1. §1.1 (one line) → `promises.rs` green.
2. §1.2 (a)+(c), then (b) → `revocation.rs` green. `cargo test -p common
   socket`, `-p auth`, then the revocation suite.
3. §1.3 → `join_ceremony.rs` green.
4. §1.4 → `exit_readable.rs` green.
5. Whole gate: `cargo check` workspace, `cargo fmt --check`,
   `cargo test -p talebox --no-fail-fast`, and `nginx check` (no route
   table changes expected — `/auth/*` and `/chunk/*` are proxied
   wholesale — but §1.3 touches `dialed.toml` and the audit must agree).

Update `docs/promises.toml` as each promise's `pending` becomes `covers`.

---

## Part 2 — Test infrastructure worth running

### What the 5.5 minutes are actually spent on

Measured per binary (debug, 4 threads):

| binary | tests | time | dominated by |
|---|---|---|---|
| unit (`src/*/tests.rs`) | 122 | 1.6 s | — (this is the model) |
| `join_ceremony` | 10 | **158 s** | 2 boxes/test, pty, 5 s poll cadence, argon2 ceremonies |
| `recovery` | 4 | 62 s | full boots + escrow argon2 at hostile settings |
| `revocation` | 6 | 34 s | full boots + argon2 logins + real 20–30 s socket windows |
| `exit_readable` | 3 | 27 s | boot, write, SIGTERM seal, CLI export |
| `first_boot` | 4 | 21 s | ceremonies |
| `doc` | 10 | 19 s | CLI runs against real pools |
| everything else | ~35 | < 5 s total | in-process or config audits |

Four independent taxes, and they multiply:

1. **cargo serializes test binaries.** Thirteen binaries run one after
   another; the sum is the wall time. The suites are I/O-bound process
   orchestration — they parallelize almost perfectly if allowed to.
2. **Thirteen links.** Each integration binary links the whole `talebox`
   dependency tree with `debug = true` (~400 MB apiece). Eight of them
   also each recompile the 848-line `tests/node` harness.
3. **Fixed cadences.** `poll_for_doc` sleeps 5 s between polls
   (first_boot.rs L428) and the joiner suites wait through it repeatedly;
   `CEREMONY` is 120 s, so a genuinely broken ceremony holds a slot for
   two minutes before it reads red.
4. **argon2 at production cost, everywhere.** Every process test runs
   `super_admin` + `login` (2–4 hashes); the escrow ceremony runs it at
   deliberately hostile settings. Correct in production; pure tax in a
   test that is about sockets or routing.

### The moves

**2.1 One integration binary.** Merge `tests/*.rs` into
`tests/it/main.rs` with one `mod` per current file (libtest names become
`it::revocation::…`; `docs/promises.toml` `covers` paths update once).
This is mechanical — the files already share `mod node; mod tmp;` — and
it converts 13 links into 1 and lets libtest parallelize *across* suites,
which cargo will never do for separate binaries. Expected: wall time drops
to roughly the slowest few tests overlapped, and incremental
compile-test loops stop paying twelve redundant links. Zero new
dependencies, which `docs/testing.md`'s philosophy asks for. (If
per-process isolation or retries are ever wanted, `cargo-nextest` layers
onto this unchanged — but it is an optimization on top, not the fix.)

**2.2 Cadence knobs, not sleeps.** `TALEBOX_JOIN_POLL_MS` (default 5000)
read where the 5 s sleep is; the harness sets 200. The joiner suites stop
paying 5 s per "not yet". With polls that fast, `CEREMONY` drops from
120 s to ~30 s — a hang reads red in half a minute instead of two. This
alone should cut `join_ceremony` from 158 s to well under a minute.

**2.3 An argon2 test knob.** `AUTH_ARGON2_LIGHT=1` (read once, lazy):
`User::hash`/`verify_login` and the escrow ceremony use `Argon2::default()`
unless the knob picks minimal parameters. Set only by the test harness
(`Spawn::start` env), never in any shipped config — and add one
`config_audit.rs` assertion that no `config/*.toml` sets it, so the knob
cannot quietly become a production setting. Saves seconds on every one of
the ~25 process tests; turns `recovery`'s minute into a few seconds.

**2.4 Red/green confidence rules,** written down in `docs/testing.md` and
already half-practised by the suite:

- **Positive controls stay.** `the_reader_can_tell_a_closed_socket_from_a_quiet_one`
  is the pattern: any suite whose assertions share one instrument keeps
  one test that proves the instrument can say *failed*.
- **No needle-in-the-log assertions on generic words.** The decline test
  already documents the trap ("refused" matched three unrelated lines).
  Prefer structured signals — exit codes, HTTP statuses, and for
  ceremonies a single greppable line the code owns
  (`first_boot: declined`), asserted verbatim.
- **Deadlines are polls, not sleeps** — `until(…)` and `wait_for_line`
  everywhere, which the harness already does; the rule is that no new
  test gets a bare `sleep`.

**2.5 The harness goes on a diet after Part 3.** Once `talebox` has a
`lib.rs` (§3.1), tests that don't need a *process* — everything currently
booting a box just to reach a router — move in-process, and
`tests/it/node/mod.rs` keeps only what genuinely needs pty/SIGTERM/re-exec:
`Spawn`, `Node`, the pty, and the HTTP helpers. Target ≤ 500 LOC.

> **Landed differently, and the difference is the finding.** The 500-LOC
> target assumed a pile of tests booting a box to reach a router; there
> wasn't one. `route_audit`, `config_audit` and `promises` were already
> in-process, and every suite that spawns a box does so for a pty, a
> SIGTERM seal, a socket's lifetime or an exit code — things `lib.rs`
> cannot make cheaper. So the diet was a *split* rather than a cut:
> `node/api.rs` (201) is the family vocabulary — `super_admin`, `login`,
> `new_member`, `write_note` — and `node/mod.rs` (721) is the process. And
> the three hand-rolled `Instant::now() + within` loops became one
> `node::poll`, which `until` and `wait_for_line` and the connect retry are
> now written in terms of.
>
> What `lib.rs` did buy is the thing that was missing rather than
> expensive: `tests/it/door.rs`, six tests that `oneshot` the real front
> door router and assert on *responses* — `/version`'s format numbers, the
> `301` to `/chunk/`, a deep SPA route reloading into its shell, and the
> brotli twin carrying `Content-Encoding` with the original's
> `Content-Type`. None of that was assertable before, at any price.

**Targets:** suite wall time **≤ 90 s** debug (from ~330 s), red visible
in ≤ 30 s for a hung ceremony, one link per test compile. Unit tests stay
under 2 s.

### Where it landed (2026-08-07, §2.1–2.4 done; §2.5 waits on Part 3)

73 tests, **21.6 s**, four consecutive green runs. Per suite, before →
after:

| suite | before | after |
|---|---|---|
| `join_ceremony` | 158 s | 12.2 s |
| `recovery` | 62 s | 3.4 s |
| `revocation` | 34 s | 20.7 s |
| `exit_readable` | 27 s | 0.6 s |
| `first_boot` | 21 s | 0.5 s |
| `doc` | 19 s | 0.2 s |
| **whole suite** | **~330 s** | **21.6 s** |
| `cargo test --workspace` | ~6 min | 52 s |

`revocation` is now the whole suite: its 20 s is a real token TTL being
waited out, which is the thing under test and not a tax. Everything else
overlaps inside it — which is exactly what §2.1 bought, and the shape to
keep: the suite should cost what its slowest *honest* deadline costs.

Two things the merge forced that weren't in the plan, both consequences of
one process rather than thirteen:

- **`config_audit` stopped setting env vars.** A child inherits its
  parent's environment, so pushing `config/talebox/dev.toml` into the test
  runner handed every box another thread was spawning a `.tmp/node` pool.
  `Conf::resolve_from(service, get)` resolves a config out of an explicit
  environment; `Conf::of` is it over the process's own.
- **`node::free_port` hands each number out once.** Bind-`:0`-and-release
  is fine at four concurrent boxes and collides at twenty; the loser's
  service dies and an unrelated assertion reads "connection refused".

---

## Part 3 — Restructuring: make it work elegantly

The plan was written promise-first and the implementation grew
module-by-module under it. All chapters now exist; the LOC boom is real
but it is not evenly distributed — and a large share of it is *load-bearing
prose* (35 % of `fed.rs` is doc comments, and they are good). The
restructure therefore targets **structure**, not commentary: fewer copies,
one convention, seams closed instead of documented.

### Principles (from AGENTS.md / style.md, applied)

1. **The repo already has a shape** — `main.rs` / `lib.rs` / `ends.rs` /
   `db.rs` / `validate.rs` — and `talebox` is the one crate that ignores
   it. Convergence is the cheapest elegance available.
2. **`common/` owns what two crates do.** Anything talebox and auth both
   hand-roll moves down, once.
3. **One implementation, one wording** — the codebase's own rule
   (`doc::run` mounted twice, `pool::cli` flattened). Apply it to the
   places that still have two.
4. **A seam that must not stay open gets a caller or a test, never a
   comment.** `promises.rs` now enforces this; Part 1 closes the ones it
   caught.

### The moves, priced

**3.1 `talebox` gets a `lib.rs`.** *The keystone; do it first.* `main.rs`
keeps only the clap surface and `mod` declarations move behind
`talebox::{serve, fed, web, first_boot, doc, blob, heal, update, release,
status}`. Cost: ~20 LOC of visibility changes. What it buys:

- Integration tests reach routers and functions **in-process** — the
  front door's proxy table, the export handler, the status merge — via
  `tower::ServiceExt::oneshot`, instead of booting five services to ask
  one question. This is where most of §2.5's harness shrink and a chunk
  of the wall-time win come from.
- The Tauri app and any future embedder get a supported crate boundary
  instead of shelling out.

**3.2 Split the two conglomerate modules along the seams their own docs
describe.** Not for line count — for the rule "one file, one concern",
which is what keeps the next feature from landing in the biggest file:

- `fed.rs` (2,168) → `fed/transport.rs` (dial/accept/reconnect/`Links`,
  the socket), `fed/node.rs` (`Node`, `heard`, dispatch, vreji records),
  `fed/gate.rs` (`wave_gate`), `fed/tests.rs` (already out). The module
  doc stays at `fed.rs` as the map it already is.
- `web.rs` (1,619) → `web/door.rs` (the build-time table: dist, pages,
  proxy) and `web/plane.rs` (the runtime doc layer: `/x/{id}`, blob 307s,
  foreign prefixes). The generated `routing.rs` already draws exactly this
  line; the code should sit on it.

Mechanical moves, ~0 net LOC, large drop in the cost of finding anything.

**3.3 Fold the join client into `fed`.** `first_boot.rs` hand-rolls the
joiner's HTTP life (`http_request`, `poll_for_doc`, `JoinPending`) next to
a pty-and-prompt ceremony. Move the client half to `fed/join.rs` — it
talks to `ends::fed`'s doors and belongs beside the transport that takes
over afterwards — and `first_boot.rs` keeps only the terminal ceremony
(the menu, the passphrase gate, the prompts). `first_boot.rs` drops from
830 to ~450; the joiner logic becomes unit-testable without a pty, which
retires several of the slowest harness paths outright.

**3.4 Retire what §1.1 makes dead.** With the wire handed over,
`Approved.delivered == false` stops being the *permanent* state: the admin
screens' "copy doc.json by hand" path demotes from primary flow to
fallback, and every place that words the workaround (`ends/fed`, the
screens, `docs/talebox_plan.md`'s custody chapter) simplifies. Small LOC,
big UX: the ceremony page's happy path becomes one click, which is what
the plan promised the family.

**3.5 One box-spawning harness.** Three things boot talebox nodes today:
`tests/it/node/mod.rs` (Rust), `scripts/fed.nu`'s two-node lane, and
`web/e2e`'s stack. They can't be one program — one is Rust, one drives
nginx doors, one drives a browser-shaped client — but they can stop
overlapping: the fed lane's ceremony checks are now strictly weaker than
`join_ceremony.rs` and should be deleted from `fed.nu` in favour of what
the lane alone can do (rendered nginx, `/x/{id}` at real doors, cross-node
blobs). Each harness keeps the assertions only it can make. Est. −200 LOC
of nu, and `test fed` stops re-proving what `cargo test` already did.

**3.6 Deduplicate downward into `common`.** Confirmed candidates:

- `until`/deadline-polling exists in the test harness, the joiner loop,
  and `fed`'s backoff in slightly different shapes — one
  `common::utils::poll(deadline, cadence, f)` serves all three.
- `close_sessions` (§1.2b) gives `common::node` the "broadcast to every
  carried fanout" primitive. `fed::Node::close_moved_sessions` (fed.rs
  L555) is the same loop with a different message (`close_all` on one
  dataset's resource); generalize the primitive to take the
  `ResourceMessage` and both callers shrink to one line each.
- The `Http::fetch` wrapper in `first_boot` is already common's; after
  §3.3 verify nothing else grew a private copy.

**3.7 What not to do.** Named so nobody spends elegance where none is
owed: don't strip the doc comments (they are the design record and the
style guide's voice); don't merge `auth::fed::Ceremony` into
`common::federation` (the split is authority — common owns the mechanism,
auth owns the key and the click — and it is correct); don't rewrite
`doc.rs`'s `Display`-report pattern (it is the "one wording" rule working);
don't carry `lasna` into the binary (its lifecycle is its own, as
`serve.rs`'s table already explains).

### Sequencing

```mermaid
graph TD
    A[Part 1: six fixes, test-pinned] --> B[2.1 one test binary]
    B --> C[2.2 cadence + 2.3 argon2 knobs]
    A --> D[3.1 lib.rs]
    D --> E[3.2 module splits]
    D --> F[2.5/3.3 harness diet + fed/join.rs]
    A --> G[3.4 retire dead 'copy by hand' paths]
    F --> H[3.5 one-harness ownership]
    E --> I[3.6 dedupe into common]
```

Part 1 first — it is small, each step is already pinned red→green, and
§1.1 unblocks §3.4. Part 2's binary merge lands before the restructure so
every later refactor is verified by a suite that takes 90 seconds instead
of six minutes. Part 3 rides on `lib.rs` and lands as separate,
individually-green commits.

### The gate, every step

1. `cargo check` (workspace) and `cargo fmt --check` clean.
2. `cargo test -p talebox --no-fail-fast` — green except tests *this*
   step is about to fix.
3. `docs/promises.toml` still agrees with the plan (`promises.rs` is the
   enforcement and stays the fastest test in the tree).
4. Routing or dialed-path changes: `nginx check` + `route_audit`/
   `config_audit` green.
5. Web changes: `yarn build` in `web/`.

### Where Part 3 landed (2026-08-07)

All of it, with two deliberate deviations named below. 124 unit tests in
1.0 s, 79 in the one integration binary in 21.7 s (73 before — the six new
ones are `door.rs`), `cargo test --workspace` green, `cargo fmt --check`
and `nginx check` clean.

| § | what happened |
|---|---|
| 3.1 | `src/lib.rs` — ten `pub mod`s and `VERSION`; `main.rs` is 143 lines of clap over it. `Cargo.toml` grew a `[lib]` and its comment now says why |
| 3.2 | `fed.rs` 2,168 → `fed.rs` (the map, 144) + `node` 934 + `transport` 915 + `gate` 259. `web.rs` 1,619 → `web.rs` (`route`, the seam, 404) + `door` 405 + `plane` 203 + `tests` 677 |
| 3.3 | `fed/join.rs` (408) is the joiner's client — `Invite`, `Pending`, the three doors, `wait_for_doc`'s decline rule. `first_boot.rs` 915 → 657 and is now the terminal: prompts, printing, three outcomes worded |
| 3.4 | `keys_for(tier, wired)` names a channel instead of a workaround; `Approved.delivered`'s doc says the wire is the normal case; the approve screen's happy path says the doc *went out on this click* |
| 3.5 | the two log-grep checks `fed::tests` now pins positively are gone from `test fed`; `docs/testing.md` gained the cost-ordered ownership table that stops them coming back |
| 3.6 | `Plane::broadcast` / `Plane::send_to` are the primitives; `close_sessions` and `close_moved_sessions` are callers of them |
| 2.5 | see the note in Part 2 — a split and a `poll`, plus the in-process door suite `lib.rs` was for |

Two things the plan asked for that the code didn't want:

- **`common::utils::poll` stayed out of `common`.** §3.6 called it three
  shapes of one thing. It isn't: `common::wire::Backoff` is a *jittered
  reconnect schedule* and already shared, the joiner's loop returns a
  three-way outcome per tick rather than a bool, and the remaining three
  copies were all inside the test harness. So the dedupe happened there,
  as `node::poll`, and nothing test-shaped moved into a shipped crate.
- **`fed.nu`'s join is setup, not an assertion.** §3.5 read it as a weaker
  copy of `join_ceremony.rs`; it is a different ceremony — the
  out-of-band doc edit, which is exactly what the lane exists to exercise
  and which nothing else does. What *was* strictly weaker were two log
  greps in `test fed`'s M1 block, and those are what got deleted. The
  −200 LOC of nu the plan estimated was −15; the rest of that file earns
  its keep.

## One-sentence version

Six one-seam fixes make the promises true, one merged test binary with
honest knobs makes proving it cost ninety seconds, and a `lib.rs` plus
four mechanical splits turn the plan's grown implementation into the
shape the rest of the repo already has.
