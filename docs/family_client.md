# The client and the app — a key, and any box

> **Status: F0 (the record a client can hold), F1 (the store and the
> boot ladder), F2 (the `conn` split), F3 (target-first dialing), F4
> (the renewal walk), F5 (the app boots key-first) and F6 (multi-family
> and the chrome) built 2026-09-11; F7 (the address road's last
> spellings) built 2026-09-12 (`598e282d`).** `test e2e` and `test app`
> are green on the merged tree; `test fed` still owes a full run at the
> cutover's deletion seam. It owns the row
> `docs/timeline.md` §5 gives it: the client core (`client/`) and the app
> (`app/`) — key-first boot, the record cache, dialing and failover,
> sessions, and what retires from `conn`. `docs/family.md` and
> `docs/replication.md` are the design of record; this doc is how their
> client half gets built. `docs/family_directory.md` owns `/f/<key>`'s
> inside — this doc names only the seams it consumes and the ordering
> between the two plans. `docs/best_practices.md` binds every wave below:
> one writer per file per wave, one spelling per seam, typed state passed
> not found, new behavior with its test in the same commit, a bug fix red
> first.

## The stance

**A client holds a key, never a server.** A family is a root public key
and one signed record; the record says which boxes to dial, and any box
answers. So the client stores exactly what `docs/family.md`'s "What a
client stores" says — root key, cached record, device key, session,
journal — plus two small things the design implies: a reach-card cache
(the boxes' own words about where they are) and the list of directories
to ask. No URL is ever the identity of anything.

Three readers share this: the Tauri app (with a screen), dacru (a mount,
a client forever), and `client_headless` (the test lanes). All three go
through `client::family`'s store and boot; only the app draws the key
entry.

## What `conn` was (verified 2026-09-11, before F2/F3)

F2 split the file and F3 replaced the shape below; this is the record of
what they replaced. `client/src/conn.rs` was 4,795 lines and said it
plainly: *"the one connection to the configured home node."*

- **One address, typed once.** `Config { node: String, stream, brotli,
  primary, pocket }` (`conn.rs:127`); `Config::address()`
  (`conn.rs:182`) splits `node` into `(tls, host, port)` and every
  helper — `connect`, `login`, `get_raw`, `post_raw`, `delete_json`,
  `NodeUploader` — calls it per request. Consumers of the field:
  `client/src/bin/headless.rs`, dacru's `session.rs`/`door.rs`/`send.rs`,
  the app's `core.rs` (`config`/`secondary_config`), and the matrix
  drivers `slepau/talebox/src/fed/tests/{conn_driver,conn_blind}.rs`.
- **One reconnect loop.** `run` (`conn.rs:466`) → `dial` (`conn.rs:603`)
  → `session` (`conn.rs:881`). One `BACKOFF_START`/`BACKOFF_MAX` pair
  (`conn.rs:62`); a dead address waits out the backoff, and the only way
  to another address is a human retyping it.
- **`session` is 536 lines and 11 parameters** — `best_practices.md` §5's
  named witness. Whoever touches it takes the split.
- **Renewal at "home".** `REFRESH_POST = "/auth/refresh"` (`conn.rs:116`)
  is asked of the same node (`refresh`, `conn.rs:1987`;
  `renew_saved`, `conn.rs:2033`); the token file is a plain `token`
  (`TOKEN_FILE`, `conn.rs:2023`).
- **The tests that will catch this**: `conn.rs`'s in-tree module
  (`conn.rs:2935`) and the conn driver — the real core against real
  in-process chunk doors under `test matrix`, whose cells are floor A's
  `roaming_journal` and `watcher_lag`'s socket half
  (`conn_driver.rs:381`, `:567`).

Two things that are *not* this: `client/src/hosts.rs` is the tree-read
client for the `hosts/` provenance trees — nothing to do with `home`,
and it stays (only its `Config`-typed wire signatures move).
`client::demote` stays with the one-writer mailbox (`docs/replication.md`
step 7; `docs/family_cutover.md` C4 item 3 and §8 item 6) —
`client/src/journal.rs`'s `plan`/`execute` are its callers — not here;
`conn` does not call it.

**The crate's walls, which shape the design.** `client` depends on
neither `common` nor `pool` — `pool/src/tests.rs::the_pool_never_reaches_the_app`
scans `client/Cargo.toml` and both app manifests and fails if that
changes. So `common::federation::{Doc, SignedDoc}` cannot be imported
from `client`, and `Doc` is tied to pool types (`Width`, `Retention`,
`Node`, `Address`). The answer is a **projection**, not a second record:
`client::record` parses only what a client dials with, and a test in
`common` pins it to `Doc` field for field. `common::error::Kind` is
likewise unreachable; the new client seams carry typed error enums
(`RecordError`, `SourceError`, `BootError`, `TargetError`) whose
`Display` is the sentence the app shows.

## What a client stores

One directory per family, named by the **root public key in hex** (the
canonical ID — a spoken name is only a display string and a 32-bit
fingerprint can collide, so it never names a directory). Device-wide
things stay above it. The layout is owned by `client::family::store` and
used by the core, the app and dacru alike:

```
<data>/device.key                    one per install (unchanged; client::secret::DeviceKey)
<data>/families.json                 index: [{root, name, last?}] — multi-family, display order
<data>/families/<hex root>/family.json   the cached record:
                                     {doc, sig, root, epoch, digest, fetched_at}
<data>/families/<hex root>/token     the session (client::secret::FileToken, owner-only)
<data>/families/<hex root>/journal   the queue (writes local first, unchanged)
<data>/families/<hex root>/          the rest of the family's leaves, unchanged in spelling:
                                     cache.json, reach.json, pocket/, spool/, deletes.json,
                                     media_blobs/, notices.json, kurji_cache.json, tavla_cache.json
```

The device key is deliberately above `families/` — one phone is one
device in every family it holds, and switching families never mints a
second identity. Everything else is per family: today's "journals are
per node, so nothing is lost by pointing somewhere else" becomes "per
family", and two families never read each other's queue, token or cache.
The leaves keep their spelling (`media_blobs`, `kurji_cache.json`); the
layout's parent moves. For the core the store is a type, not a convention:
`Store::open(data)` returns paths and openables, `Store::active()` and
`Store::switch(root)` read and write the index, and the handle is passed
to `conn::spawn_with` and to every verb. No global.

## Boot, key first

The client is given a **root public key** — typed hex, a QR, an invite
`{root, secret, at?}`, or a per-family build's embedded key — and never
an address. Boot is a ladder; each rung falls through honestly:

1. **Ask a source.** `RecordSource::record(root) -> Result<SignedRecord,
   SourceError>` is the one seam. Implementations: `Directory { bases }`
   (`GET <base>/f/<hex root>` — the directory plan's spelling), `File
   { path }` (a record handed around as a file; `fed/doc.json`'s own
   JSON), and `AtBase { base }` (the box that just answered). The
   default directory list is compiled in and overridable
   (`TALEBOX_DIRECTORY`), exactly as a DNS resolver is.
2. **Verify before believing.** Envelope `root` == asked key; ed25519
   over `talebox-doc-v1 ‖ len ‖ text` verifies under it; the body's own
   `root` == asked key (a body with no root is pre-`family.md` and
   refused by name, not migrated); `format` is not from the future; at
   least one non-blind box has a parseable `at`. Refusals name the
   clause.
3. **Fence the epoch.** Lower epoch than the cache → refused for
   rollback. Same epoch → a fork: the **lower digest wins**, on clients
   as on boxes (`fence_by_delivery`); equal digest is a no-op. Only a
   higher epoch or a winning fork replaces `family.json`.
4. **Fall back to the cache.** No source answered, or every answer
   refused: the cached record boots. No cache either: one sentence —
   "I have your key but nowhere to ask for it yet" — never a URL
   prompt.
5. **Dial, then repair.** The first session to open asks that box for
   `/f/<root>` through the same seam and adopts the answer under the
   rules above — `docs/family.md`'s "first contact delivers the current
   record", one call in `conn`'s connect prologue, never fatal to the
   session.

The invite short-circuits rungs 1–2 when it carries `at?`: that address
is an `AtBase` source for one fetch and the first dial target — how a
phone with no cache and no WAN joins a family whose door is on the tent
LAN. With no address anywhere and no directory, `family.md`'s Honesty
applies: someone must be dialable.

## The record cache, and rollback

`family.json` holds the signed bytes themselves (`doc`, `root`, `sig`)
plus `epoch`, `digest` (blake3 of the signing payload — the fork
tiebreak without a re-parse) and `fetched_at`. The signed bytes are kept
verbatim so the record can be exported, mailed or re-served later; the
client never re-signs and never edits a body.

| candidate vs cache | what the client does |
|---|---|
| higher epoch, verifies | adopt; rewrite `family.json`; the next dial uses its boxes |
| equal epoch, lower digest | adopt (the family's fork winner) |
| equal epoch, same digest | no-op |
| equal epoch, higher digest | ignore; the cache is already the winner |
| lower epoch | refuse, keep the cache, mark the source *behind* so boot asks elsewhere first |
| bad signature / wrong root / unknown format | refuse; it is not this family |

A forked record never wedges a client: it keeps the deterministic winner
and lets the next contact repair toward whatever the family signs. A
stale record never rolls anyone back: refusal is by epoch, stated, not
silent.

## Dialing and failover

The dial plan is a pure function of the record plus the reach cache:

- **Targets.** For each box in the record (BTreeMap order), skip blind
  and mobile boxes; each `at` entry in order becomes a
  `Target { tls, host, port, base }`. An `at`-less box is still offered
  the roads its cached card carries — the relay-only case W7 names, where
  every seed is vacuously spent. `last_good` — the target that
  answered most recently, kept in the family cell — is tried first, so
  the normal case is still one hop.
- **Reach cards.** A box's own signed card (the directory plan's
  `client/src/reach.rs`: `key`, `at`, `relay`, `secs`) is cached only for
  a key the record names, and consulted **only when every seed target for
  that box has failed** — addresses to dial, never URLs to fetch. A box
  with no seeds qualifies by definition, so its card (a relay, W7) is its
  road.
- **Failure memory.** Each target gets its own failure window, so one
  dead seed does not re-cost the ladder every cycle; when everything has
  failed, the loop falls back to today's overall backoff (10 s, ×1.3, cap
  60 s) and today's `Status::Offline` sentence. A session that dies
  mid-drain re-dials the next target — `run` already calls
  `journal.reset_sent()` before every dial, so a write acked by nobody is
  eligible again, and op-id dedupe stops a double landing.
- **HTTP obeys the same plan.** The one-shot helpers (login, delete,
  media, batch) try the current target first and step to the next on a
  *transport* failure only; an HTTP answer — 4xx, 5xx — never causes a
  hop. `Uploader::post` takes the `Target` the drain gave it.
- **Transport rules do not move.** TLS (webpki roots, one `tls_config`
  for the socket and the app's reqwest), signed entries, per-service
  `stream` paths, brotli-binary on chunk, the read/idle deadlines — all
  unchanged. Only *which base* a request goes to becomes a decision
  instead of a stored string.

## Sessions

The auth side already landed the shape (`slepau/auth/src/session.rs`): a
box signs sessions under `talebox-session-v1` with its own node key, the
token carries `iss = <box>`, and `resolve` looks that key up in the record
in force; `ends::mint` picks the per-box signer whenever a record exists.
Every service's `authenticate` runs through that one `resolve`, so
"verified at any box" is already a property of the tree — what the client
adds is the *any box*:

- **Login** runs against the current target (the first that answers);
  the `auth` cookie is stored under the family, not under a node.
- **Refresh** goes to the target that answered the session, and on a
  transport failure or a refusal tries the next dialable box. The
  `MintRequest` is device-signed and `host` is that target's host; a box
  that cannot mint (a family that named one writer for auth — the
  record's `write` exception) refuses by name and the client steps on.
- **The pocket path is untouched**: a fresh session can still arrive
  sealed to the device, and `Event::Token` still persists it.
- **What retires**: only the *session* branch of the shared key —
  `auth::session::resolve`'s `iss = talebox` path and `Signer::open`'s
  fallback, in the cutover's deletion wave — plus the client's test
  fixtures (`conn_driver.rs::token`, `conn_blind.rs::expired_token`),
  which become box-signed. `K_PUBLIC`/`K_SECRET` stay for the **service
  tokens** (`auth::service::mint`), which are not sessions and have no
  client half.

## The journal drains wherever

Writes are local first, unchanged. The client half of "drains to
whichever box answers":

- one journal per family, one `Store`, and `run` owns the loop: try the
  current target, drain in `DRAIN_WINDOW` batches, and on a lost wire
  reset the send marks and re-dial against the next target;
- op ids are the author's and travel with the entry, so a write that
  landed at A and is re-offered at B is the box's `duplicate` to answer,
  not a second note (`roaming_journal` proves this across two doors);
- the union exchange (pickup/offer/cargo/registers/blobs) runs on
  whichever session opened, exactly as today. The *node-to-node receiver*
  that makes a fact land at other boxes is `docs/family_cutover.md`'s
  wave; until it lands, the write that reached any door is durable there
  and the hop carries it onward.

## Multi-family

`families.json` lists what this install holds: root, spoken name, and
which one is active. "Add a family" is a key, never a server. Each
family's cell (record, target list, `last_good`) is opened by the store
and handed to a `conn` core; switching retires the old core (the app's
generation counter already does this for node switches) and starts the
new one against its own journal. The chrome shows the active family's
spoken name on the machine's status surface (`Shell.svelte`'s hue
channel, beside `safety`) — one status surface, no pills.

## The app (G5)

The Tauri shell boots key-first:

- **First run** accepts the root key (hex), an invite JSON or an invite
  link, each yielding `(root, secret?, at?)`. QR scanning is the same
  string through the platform scanner — a device-pass item, named as a
  gap, not faked on the desktop.
- **The shell's commands** become `family_get`/`family_set`/`families`/
  `family_switch` (`node_get`/`node_set` retire); `shell_state` reports
  the family's name and whether we hold a token. `http::forward` and
  `protocol.rs` carry to the current target; `is_node_path` and the
  route table do not change — the islands are served by any box at the
  same paths.
- **Offline promises bind unchanged** (`docs/offline.md`): mirror,
  pending creates, the delete queue, search fallback, the media LRU and
  the honesty state are per-family now, with one wording change there
  ("the node" → "the box that answered"; the conflict copy is the
  fold's, per `docs/replication.md`).
- **Proof**: `test app` (lane 1 of `docs/app_testing.md`) grows the
  key-first scenarios — boot from `TALEBOX_ROOT` plus a record file,
  no URL; sign in; offline create/read/delete; door dark and back; the
  journal drains and the badge clears. `app run --bundled`/
  `app stack --bundled` stays the manual proof for what a headless lane
  cannot see (asset protocol, storage origin, `pushState`), with a
  checklist in `docs/app_testing.md`; `app check` is the routine gate.
- **Web islands need almost nothing**: they fetch relative node paths,
  which the shell carries to the current box.
  `web/common/utils/origin.js` asks `family_get` and builds share links
  from `last_good`'s base (`/x/{id}` resolves anywhere); the account
  page's "Home is `<url>`" becomes the family's name and boxes. No
  nginx or `config/routes.toml` change is real here; `/f/` is the
  directory plan's row and no island calls it.

## What retires from `conn` — the list, with its replacement

Ordered so every deletion lands with the thing that replaces it. A
spelling dies in the wave named, not later.

| # | retires | replaced by | wave |
|---|---|---|---|
| 1 | `Config.node: String` and `Config::address()` | `Config.target: Target` + `Config.family: Arc<FamilyCell>` | F3 |
| 2 | "home node" in doc comments, logs and refusal sentences | "the box that answered", "the boxes in your family" | F3 |
| 3 | one global reconnect backoff | `Failover`'s per-target windows + the all-dead backoff | F3 |
| 4 | `Config` cloning a node into `NodeUploader` | `Uploader::post` takes the drain's `Target` | F3 |
| 5 | `REFRESH_POST` against "home" | refresh at the answering target, next target on failure | F4 |
| 6 | test tokens signed with `auth::validate::KP` | box-signed fixtures via `session::Signer` | F4 |
| 7 | `TALEBOX_NODE` in `client_headless`/e2e lanes | `TALEBOX_ROOT` + `TALEBOX_RECORD`; the one address left is `TALEBOX_AT`, the e2e Gate's test instrument | F3/F7 |
| 8 | dacru's `--node` and `node_url`; its family login wrote the legacy token leaf | `--family` + the family store; `door_url` (family first) and the session under `families/<hex root>/token`; the saved `node` file stays only for an install that chose no family (and the fake-node tests' fixture) | F3/F7 |
| 9 | the app's `node` file, `read_node`/`write_node`/`validate_node`, `NodeInfo`, `node_get`/`node_set` | `family.json`, `FamilyInfo`, family commands | F5 |
| 10 | `nodes/<node-slug>/` (a lossy slug: two URLs can collide) | `families/<hex root>/` | F5 |
| 11 | `TALEBOX_NODE` in `app run`/`stack`/`test app` | `TALEBOX_ROOT` (+ `TALEBOX_RECORD` for lanes) — swept, no spelling left in `scripts/` | F5/F7 |
| 12 | the bridge's `node_origin`/`origin.js`'s node origin | the family's `last_good` base; the export is now `box_origin` (F7) | F6/F7 |
| 13 | `docs/offline.md`'s per-node queue and owner wording | per-family layout; fold-derived conflict copy — restated | F5/F7 |
| 14 | the residue: unused `node` fields, stale doc lines, the old test helpers | deleted, never `#[allow]`ed | F7 |

Deliberately **not** retiring here: `stream` paths, `brotli`, pockets,
`Event`/`Status` (the widget's vocabulary), TLS, the signed entry
format, and `client::hosts` (a different `hosts`). The cutover wave owned
`foreign()`/307s/prefixes (deleted 2026-09-12) and `stage`/`demote` (kept
for the one-writer path, `docs/family_cutover.md` C4 item 3); blob 307s
stay (`G7`).

## The waves

Gates are `scripts/agent.nu`'s wrappers; each wave also ends on
`agent fmt` and `agent check --warnings` (a clean run ends `fmt OK` and
`check OK`).
One agent per wave; the write set is the whole of it; a file listed in
one wave is not edited by another wave at the same time.

| wave | shape | write set (one writer per file) | gate |
|---|---|---|---|
| F0 (built 2026-09-11) | serial, no behavior | `client/Cargo.toml`, `client/src/record.rs`, `client/src/record/tests.rs`, `client/src/lib.rs`, `common/src/federation/tests.rs` | `agent test client record::`, `agent test common federation::` |
| F1 (built 2026-09-11) | serial; waits on W1/W3 | `client/src/family/{mod,store,source,reach,tests}.rs`, `client/src/lib.rs` | `agent test client family::` |
| F2 (built 2026-09-11) | serial, only the §5 split | `client/src/conn.rs` → `client/src/conn/{mod,dial,session,pocket,http,renew,tests}.rs` | `agent test client` (existing cells, moved) |
| F3 (built 2026-09-11) | serial, the core cut | `client/src/conn/{mod,dial}.rs`, `client/src/family/mod.rs`, `client/src/bin/headless.rs`, `client/src/{batch,counter,media,hosts}.rs`, `dacru/src/{session,lib,main}.rs`, `slepau/talebox/src/fed/tests/{conn_driver,conn_blind}.rs`, `web/e2e/{core,kurji_offline,sync}.test.js` | `agent test client`, `agent test dacru`, `test matrix`, `test e2e` (its env changed) |
| F4 | serial | `client/src/conn/{mod,renew,session,tests}.rs`, `slepau/talebox/src/fed/tests/conn_driver.rs`, `docs/replication.md` (status note only) | `agent test client`, `agent test auth`, `test matrix`, `test fed --m1` |
| F5 (built 2026-09-11) | serial; waits on W5 | `app/src-tauri/src/core.rs` → `core/{mod,family,paths}.rs`, `app/src-tauri/src/{commands,lib,http,protocol}.rs`, `app/src-tauri/src/bin/headless.rs`, `app/src/{shell.js,bridge.js,bridge.test.js}`, `web/e2e/shell.test.js`, `scripts/{stack,test,app}.nu`, `app/readme.md`, `docs/offline.md`, `docs/app_testing.md` | `app check`, `test app` |
| F6 | serial | `app/src-tauri/src/{core/family.rs,commands.rs}`, `app/src/{bridge.js,bridge.test.js,shell.js}`, `web/common/utils/origin.js`, `web/apps/talebox/Shell.svelte`, `web/apps/auth/Account.svelte`, `docs/ui/chrome.md` | `app check`, web unit tests, `test app` if a scenario lands |
| F7 | with the cutover | `docs/promises.toml`, `slepau/talebox/tests/it/promises.rs`, `docs/offline.md`, `docs/family_client.md`, `app/readme.md`, `AGENTS.md`, `client/src/conn/mod.rs`, `client/src/bin/headless.rs`, `dacru/src/{session,lib,main}.rs`, app residue | workspace tests, `test fed`, `test e2e`, `test app`, `agent guards` |

**Ordering with `docs/family_directory.md`** (its table's rules,
restated so neither plan has to hold the other): its W3 (the reach-card
type in `client/src/reach.rs`) lands before F1's cache; its W1 unblocks
F1's `Directory` source; its W2 (listing) waits on F0's `family_name`;
its W4's carrier is exercised by F3's card cell; its W5 (the invite
blob) lands before F5's first-run parser. Its W1 also adds promise 18;
F7 reconciles the client-side covers.

**F0 — the record a client can hold.** `client::record` gets
`SignedRecord { doc, root, sig }` (the JSON `fed/doc.json` already
carries), `Record { format, epoch, root, boxes: BTreeMap<name, BoxView> }`,
`BoxView { key, at, root, blind, mobile }`, `verify(root)` (signature,
envelope-vs-asked key, body-vs-asked key, format), `digest()`,
`epoch()`, and `family_name(root) -> "losab_badub"` —
`blake3("talebox-family-name-v1" ‖ root)[..4]` as `Proquint<u32>`, the
bytes `family_directory.md` ratified; one producer, consumed by display
and the directory. Errors are a typed enum with person-sentences. The
`common` test builds a real `Doc`, signs it, and asserts the projection
agrees on every dialed field — the one pin that keeps a projection from
becoming a second spelling. No `Doc` change, no new dependency on `pool`.

**F1 — the store and the boot ladder.** `family::store` owns the layout
above and the index; `family::source` owns the `RecordSource` trait (the
wire implementations live in `conn/`, which owns TLS; the `File` one is
pure); `family::reach` owns the **cache** of the directory plan's
`SignedReach` cards (`client/src/reach.rs`, verified by its
`verify`/`check`; the client never signs one); `boot` walks the ladder
with an injected source and returns a typed outcome. Cells: no source →
cache; lower epoch refused (source marked behind); higher epoch adopted;
equal-epoch lower digest adopted, higher ignored; fingerprint mismatch
refused; a corrupt `family.json` heals by re-fetch, never by booting a
different family; a card is accepted only for a key the record names and
only when every seed failed. In-process, no globals, no sleeps.

**F2 — the split, only the split.** `conn.rs` becomes
`conn/{mod,dial,session,http,renew,tests}.rs`; `session`'s 11 parameters
become a `Session` struct's fields and its 536 lines break into
`probe`, `drain`, `pocket_exchange`, `uploads` — the named witness in
`best_practices.md` §5. No behavior change; the existing tests move and
stay green; public paths (`client::conn::*`) are re-exported from
`mod.rs` so F3's diff is semantics.

**F3 (built 2026-09-11) — target-first dialing.** `Config` becomes
`{ target: Target, stream, brotli, primary, pocket, family:
Option<Arc<FamilyCell>> }`; the `Option` is the compatibility road —
`Config::at`, an address → a one-target plan, burned down by F5 (the app)
and F7 (the residue). `conn/dial.rs` owns the dial plan, per-target
windows and the `Failover`; HTTP helpers walk the same plan (a transport
failure steps on, an HTTP answer never does), which left `batch`,
`counter`, `media` and `hosts`' public signatures unchanged. The connect
prologue calls the record repair through `RecordSource::AtBase` — every
box answers `/f/<its own root>` (the directory plan settled that), and
`GET /f/<key>/at` may fold in as a second repair road. dacru stops taking
URLs: `login --family <key|invite>` resolves and stores the family; every
verb reads it (its token and local leaves stay on the legacy paths until
F7). New matrix cells in `conn_driver.rs` — real doors, real listeners
(`docs/matrix.md`'s no-seam rule; the record fetches are served by a real
loopback HTTP stub, so what is proven is the shipped GET):
`a_key_alone_boots_against_the_second_box`,
`a_stale_record_is_refused_and_repaired_on_contact`,
`a_dead_seed_yields_to_the_boxes_own_reach_card`,
`a_journal_queued_at_one_box_drains_at_the_next`. In-tree cells pin the
dial-plan order, the per-target backoff, that an unparseable `at` is
skipped, not fatal, and that an HTTP 4xx never causes a hop. **The app
does not compile between F3 and F5** — the cut lands as F3–F5 together;
nothing ships or is advertised in between. (F3's write set as written
missed five compile-forced fixture sites — `client/src/conn/tests.rs`,
`dacru/src/{door,send}.rs`, `slepau/talebox/tests/it/{node/api,mount_world}.rs`
— and dacru's token leaf stays legacy until F7; both are noted so F7
sweeps them.)

**F4 — sessions (built 2026-09-11).** The client asks the answering box
for renewal and
falls through to the next on failure; `MintRequest.host` is the target's
host; fixtures mint box-signed tokens — which means the driver's two
doors need a record in force (`K_ROOT_PUB` + a `fed/doc.json`), so the
harness work is part of the cell. The driver gains
`a_session_minted_at_one_box_is_read_at_another` (a token minted at A
and offered to B — the client's half of `replication.md`'s "Sessions
work at any box"). A family that names a single auth writer gets a named
refusal and the client steps to that box; the wave asserts it does not
spin.

*As built:* `renew::refresh` walks the dial plan — the current target
first, one `refresh_at` per target (`conn/http.rs::post_raw_at`), a
transport failure or a non-200 stepping on, the last door's reason
surfaced when nobody answers; each request is built per target so
`host` is that box's host. Cells:
`a_fenced_renewal_steps_to_the_writer_without_spinning` and
`a_renewal_no_box_answers_ends_with_the_last_doors_reason` in
`client/src/conn/tests.rs` (behind the `conn` feature), and the driver
cell above. The driver's record reaches the doors **by bytes on disk**
(`root.pub` + `pool/fed/doc.json` laid down by `session_fed`, read
through the process plane) rather than by pointing `K_ROOT_PUB` at the
fixture — the disk reader's `lazy_static`s latch once per test binary and
other fed tests get there first.

**F5 (built 2026-09-11) — the app boots key-first.** `core.rs` (~1,900 lines, touched, so
§5 applies) splits into `core/mod.rs`, `core/family.rs` (store, boot,
current target, switch) and `core/paths.rs` (the `*_path` helpers).
`commands.rs`, `lib.rs`, `http.rs`, `protocol.rs` and `bin/headless.rs`
move to family commands and the current target; `shell.js`'s first run
takes a key or an invite (the directory plan's three-field blob);
`bridge.js`/`bridge.test.js` rename the commands. Lanes: `stack.nu`
returns the stack's root key (from `root.pub`), `test.nu` exports
`TALEBOX_ROOT`/`TALEBOX_RECORD`, `app.nu` stops setting `TALEBOX_NODE`.
`shell.test.js` grows the key-first scenarios. Same-commit docs:
`app/readme.md`, `docs/offline.md`, `docs/app_testing.md`.

*As built:* `stack up` mints the stack's family through `talebox doc init`
(a root key and an epoch-1 record naming the stack's door) and returns
`{root, record}` beside `{node, …}`; `family_set` parses the key or the
invite blob, walks the ladder (the invite's `at` first) on the blocking
pool, and hands the first dial to the invite's `at`; `FamilyInfo` carries
`root`, `name`, `at` and `signed_in`, and `family_get`/`family_set` replace
`node_get`/`node_set`. A per-family build bakes its key with
`TALEBOX_EMBED_ROOT=<hex>` (the plan names no spelling; the runtime
`TALEBOX_ROOT` could not be reused safely — lanes export it around builds).
Two notes for the next waves: `web/common/utils/
origin.js` still calls `node_get` (F6's row), and `shell_weather.test.js`
still spawns with `TALEBOX_NODE` — which the app no longer reads, so
`test app`'s weather suite needs its own decision (F6/F7's). *Settled:*
F6 moved `origin.js` onto the bridge's `family()`, and F7 deleted the dead
`TALEBOX_NODE` line — the weather shell boots key-first from the lane's
root and record, then `family_set` re-stands it on the shim's road.

**F6 — multi-family and the chrome.** The family list and switcher; the
spoken name on the machine's status surface; `origin.js` and the account
page's wording; islands keep working with no routing change. If a
scenario lands, `test app` covers switching and the isolation of two
families' queues; otherwise the unit tests plus `app check`.

*As built:* `Shell::families()` reads the store's index in display order
with the running root marked, and `family_switch(root)` is the same boot
ladder as `family_set` from the key alone (offline by the cached record);
the bridge (`app/src/bridge.js`, `web/common/stores/bridge.ts`) grows
`family()`/`families()`/`switch_family(root)`. The identity card
(`web/common/comps/Identity.svelte`) holds the list and switcher — a tap
switches and does a full page load to `/app`, so every island re-mounts
against the new family's journal, token and caches; a refusal is the
core's sentence and the card is never a dead end. The spoken name (from
`FamilyInfo.name`, never a config string) rides the one status surface:
home's frame word (`Gears`) and every island's parked-gear title/aria
(`Machine`). `origin.js` asks `bridge.family()` and caches the family's
`at`; Account says "Home is `<name>` · `<box>`" and "Change family". No
routing, `seam.js`, island or nginx change. Two-family queue isolation
stays an end-to-end gap (the app lane mints one family), and
`shell_weather.test.js`'s dead `TALEBOX_NODE` is F7's lane decision to
make. *F7 made it:* the line is gone; the lane's record names the direct
door and the invite's `at` moves it onto the shim before any scenario.

**F7 — the residue and the promises.** Every line in the retire table's
residue row; `promises.toml`'s promise 1 loses "home" and gains the
key-first cells, 11's install leg points at the `--bundled` checklist,
12's list gains the offline scenarios, and 18's client covers are
reconciled with the directory plan; `tests/it/promises.rs` is reconciled
in the same commit. The three expensive lanes run once here, with the
cutover's deletion wave.

*As built (2026-09-12):* `client_headless`'s address road is renamed
`TALEBOX_AT` and named for its one caller — `web/e2e/honesty.test.js`'s
Gate, the killable forwarder whose loopback port no record can name;
`core.test.js`, `kurji_offline.test.js`, `clients.mjs` and
`shell_weather.test.js` boot key-first, and their `TALEBOX_NODE`
spellings are gone. `origin.js`'s
`node_origin` became `box_origin`, and its one caller
(`InviteLink.svelte`) renamed with it. dacru: `--node` and `node_url`
are gone (`door_url`, family first), a `--family` login writes its
session under `families/<hex root>/token`, and `conn` grew
`keep_fresh_at` so that leaf renews in place; the saved `node` file
remains only for an install that chose no family (and the fake-node
tests' fixture). The lane comments and the three docs that described
`TALEBOX_NODE` as the road are restated, and promises 1/11/12/18 are
reconciled in `docs/promises.toml`.

## The camping trip, item by item

| §1 item | how it becomes provable |
|---|---|
| 1. key only | F1's ladder cells; F3's `a_key_alone_boots_against_the_second_box`; F5's `test app` boot-from-key scenario; the trip itself confirms on hardware |
| 2. any box answers, failover, stale record | F3's `a_journal_queued_at_one_box_drains_at_the_next` and `a_stale_record_is_refused_and_repaired_on_contact`; F4's session cell; `test fed --m1` at F4 |
| 4. the address moves | F1's card rules; F3's `a_dead_seed_yields_to_the_boxes_own_reach_card`; `test fed` at F7 |
| 8. no babysitting | F5's `test app` offline round trip (create, read, delete, drain); the honesty state's own tests |
| 10. the quiet check | F5/F6's status surface and wording; the voice audit in F7; every promise's cell on the trip's build |
| 3, 5, 6, 7, 9 | not this doc's waves: 3 and 9 are the cutover/union and the directory; 5–7 are pool/auth/custody |

## Contradictions found

- **"The client's `K_PUBLIC`/shared-secret path retires"** (timeline §2)
  is imprecise: no file under `client/` names `K_PUBLIC`. The shared-key
  session path lives in `auth::session::resolve` / `ends::mint`'s
  fallback; its only client-side trace is two test helpers.
  `K_PUBLIC`/`K_SECRET` also sign **service tokens**
  (`auth::service::mint`), which are not sessions and stay.
- ~~**`docs/offline.md` is per-node and owner-worded**~~ — restated (F7):
  the delete queue is per-family (`deletes.json` beside each family's
  journal) and a conflict copy folds from the losing op on every replica,
  never "made at the owner".
- **Camping item 1 says a phone "that has never met the family" boots
  with only a key and finds a box on a LAN with no WAN.** A key alone is
  undialable — `family.md`'s Honesty says "someone must be dialable".
  The roads are the invite's `at?`, a cached record, or a LAN directory;
  the literal reading needs a discovery mechanism (unbuilt, unowned) or
  a sentence change in `timeline.md`.
- **The conn driver's "no test seam" property** meets a record source
  that would be easiest to fake. F3 keeps it honest with a real loopback
  HTTP stub; a future cell injecting `RecordSource` would weaken the lane.
- **`--bundled` as proof** (G5) means a manual pass today:
  `docs/app_testing.md`'s lanes 2–3 are still plans, and `app check`/
  `test app` drive `app_headless`. The checklist names which facts each
  lane covers so the gap is written down.
- **`family.md`'s spoken name had no implementation** — no fingerprint
  function existed in the tree; F0 adds the one producer, and
  `family_directory.md` ratified its bytes
  (`blake3("talebox-family-name-v1" ‖ root)[..4]`).
- **`nodes/<slug>` is lossy** (non-alphanumerics collapse to `_`), so two
  URLs can share a directory today; the hex family directory removes the
  class, and no migration is attempted (clean-install rule).
- **`session`'s 536 lines / 11 parameters** are `best_practices.md` §5's
  witness; F2 is the touch that takes the split.

## Open questions

- **Default directories.** Who runs one, and its URL, belongs to
  `family_directory.md`; the client ships an overridable default list
  and never hard-codes trust in it.
- **Which box answered, in the UI?** `last_good` is kept for dialing;
  naming it in the chrome is a G8 taste call, not a promise.
- **dacru's family UX.** Its flags are `docs/dacru.md`'s, but it must
  stop taking URLs in F3; `--family <key|invite>` is the shape assumed.
- **Single-writer auth.** A family may set `write` on auth; then only
  that box renews. One line on the safety screen, or refused at record
  check? `family.md` keeps it legal; the plan reports the fall-through.
