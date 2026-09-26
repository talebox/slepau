# The client and the app — a key, and any box

> **Status: built — F0–F7 landed 2026-09-11/12 (F7 `598e282d`; swept
> 2026-09-26 at `c79826f0`). This is the record of the client core and the app: the
> store, the boot ladder, the record cache, dialing and failover,
> sessions, and the app's key-first shell.** `test e2e` and `test app`
> are green on the merged tree — and so is the full `test fed` run, green
> 2026-09-22 (62 checks; `docs/testing.md`'s two-node row). What is owed
> in this lane is the *install* proof — G5's `--bundled` webview lane
> (`docs/app_testing.md`; `docs/timeline.md` §2). `docs/family.md` and
> `docs/replication.md` are the design of record; `docs/family_directory.md`
> owns `/f/<key>`'s inside — this doc names only the seams it consumes.
> `docs/best_practices.md` binds every change: one writer per file, one
> spelling per seam, typed state passed not found, new behavior with its
> test in the same commit, a bug fix red first.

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

## The crate's walls, which shape the design

`client` depends on neither `common` nor `pool` — `pool/src/tests.rs::the_pool_never_reaches_the_app`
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
second identity. Everything else is per family: the old "journals are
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
   (`GET <base>/f/<hex root>` — the spelling `docs/family_directory.md`
   settles), `File { path }` (a record handed around as a file;
   `fed/doc.json`'s own JSON), and `AtBase { base }` (the box that just
   answered). The default directory list is compiled in and overridable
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
  the roads its cached card carries — the relay-only case
  `docs/family_directory.md` names, where
  every seed is vacuously spent. `last_good` — the target that
  answered most recently, kept in the family cell — is tried first, so
  the normal case is still one hop.
- **Reach cards.** A box's own signed card (its shape is
  `docs/family_directory.md`'s; `client/src/reach.rs`: `key`, `at`,
  `relay`, `secs`) is cached only for
  a key the record names, and consulted **only when every seed target for
  that box has failed** — addresses to dial, never URLs to fetch. A box
  with no seeds qualifies by definition, so its card (a relay) is its
  road.
- **Failure memory.** Each target gets its own failure window, so one
  dead seed does not re-cost the ladder every cycle; when everything has
  failed, the loop falls back to the overall backoff (10 s, ×1.3, cap
  60 s) and its `Status::Offline` sentence. A session that dies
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
  instead of a stored string. The driver cells prove the plan against
  real in-process doors: `a_key_alone_boots_against_the_second_box`,
  `a_stale_record_is_refused_and_repaired_on_contact`,
  `a_dead_seed_yields_to_the_boxes_own_reach_card`,
  `a_journal_queued_at_one_box_drains_at_the_next`
  (`slepau/talebox/src/fed/tests/conn_driver.rs`).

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
- **What retired**: the *session* branch of the shared key —
  `auth::session::resolve`'s `iss = talebox` path and `Signer::open`'s
  fallback — and the client's test fixtures (`conn_driver.rs::token`,
  `conn_blind.rs::expired_token`), which are box-signed now.
  `K_PUBLIC`/`K_SECRET` stay for the **service tokens**
  (`auth::service::mint`), which are not sessions and have no client
  half.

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
  that makes a fact land at other boxes is built (`docs/replication.md`,
  "Facts and union"): the write that reached any door is durable there,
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
- **The shell's commands** are `family_get`/`family_set`/`families`/
  `family_switch` (`node_get`/`node_set` retired); `shell_state` reports
  the family's name and whether we hold a token. `http::forward` and
  `protocol.rs` carry to the current target; `is_node_path` and the
  route table do not change — the islands are served by any box at the
  same paths.
- **Offline promises bind unchanged** (`docs/offline.md`): mirror,
  pending creates, the delete queue, search fallback, the media LRU and
  the honesty state are per-family now, with one wording change there
  ("the node" → "the box that answered"; the conflict copy is the
  fold's, per `docs/replication.md`).
- **Proof**: `test app` (lane 1 of `docs/app_testing.md`) covers the
  key-first scenarios — boot from `TALEBOX_ROOT` plus a record file,
  no URL; sign in; offline create/read/delete; door dark and back; the
  journal drains and the badge clears. `app run --bundled`/
  `app stack --bundled` stays the manual proof for what a headless lane
  cannot see (asset protocol, storage origin, `pushState`), with a
  checklist in `docs/app_testing.md` — **owed** (G5); `app check` is the
  routine gate.
- **Web islands need almost nothing**: they fetch relative node paths,
  which the shell carries to the current box.
  `web/common/utils/origin.js` asks `family_get` and builds share links
  from `last_good`'s base (`/x/{id}` resolves anywhere); the account
  page's "Home is `<url>`" is the family's name and boxes. No
  nginx or `config/routes.toml` change is real here; `/f/` is the
  directory record's row and no island calls it.

## What does not retire

Deliberately **not** retiring here: `stream` paths, `brotli`, pockets,
`Event`/`Status` (the widget's vocabulary), TLS, the signed entry
format, and `client::hosts` (a different `hosts`). `stage`/`demote` stay
with the one-writer mailbox (`docs/replication.md`); blob 307s stay
(`G7`).

## Environment and lane spellings

- **`TALEBOX_ROOT`** names the family's root key; **`TALEBOX_RECORD`**
  hands a lane a record file; `TALEBOX_DIRECTORY` overrides the compiled
  directory list (`docs/family_directory.md`'s spelling). `TALEBOX_NODE`
  is gone from `scripts/`, the app and the web lane.
- **`TALEBOX_EMBED_ROOT=<hex>`** bakes a key into a per-family build; the
  runtime `TALEBOX_ROOT` could not be reused for it — lanes export it
  around builds.
- **`TALEBOX_AT`** is the one address left in `client_headless`'s lane,
  named for its one caller: `web/e2e/honesty.test.js`'s Gate, the
  killable forwarder whose loopback port no record can name.
- dacru takes `--family <key|invite>`; `--node` and `node_url` are gone
  (`door_url`, family first), and a family login writes its session under
  `families/<hex root>/token` (`docs/dacru.md`).
- `stack up` mints the stack's family through `talebox doc init` and
  returns `{root, record}` beside `{node, …}`; `test.nu` exports the two
  names above and `app.nu` no longer sets `TALEBOX_NODE`.
