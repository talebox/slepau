# The client and the app — a key, and any box

> **Status: built — F0–F7 landed 2026-09-11/12 (F7 `598e282d`; swept
> 2026-09-26 at `c79826f0`). This is the record of the client core and the
> app: the store, the boot ladder, the record cache, dialing and failover,
> sessions, and the app's key-first shell.** `test e2e` and `test app` are
> green; the full `test fed` run's status is `docs/testing.md`'s two-node
> row, and what this lane owes is the *install* proof — G5's `--bundled`
> webview lane (`docs/app_testing.md`; `docs/timeline.md` §2).
> `docs/family.md` and `docs/replication.md` are the design of record;
> `docs/family_directory.md` owns `/f/<key>`'s inside.

## What a client stores

One directory per family, named by the **root public key in hex**; the
device key stays above it:

```
<data>/device.key                        one per install (client::secret::DeviceKey)
<data>/families.json                     index: [{root, name, last?}]
<data>/families/<hex root>/family.json   the cached record {doc, sig, root, epoch, digest, fetched_at}
<data>/families/<hex root>/token         the session (client::secret::FileToken, owner-only)
<data>/families/<hex root>/journal       the queue (writes local first)
<data>/families/<hex root>/              the leaves, spelling unchanged: cache.json, reach.json,
                                         pocket/, spool/, deletes.json, media_blobs/, notices.json,
                                         kurji_cache.json, tavla_cache.json
```

The device key is deliberately above `families/`: one phone is one device in
every family, and switching never mints a second identity. Everything else is
per family, so two families never read each other's queue, token or cache.
The store is a type, not a convention: `Store::open(data)`, `Store::active()`,
`Store::switch(root)`, the handle passed to `conn::spawn_with` and every verb.

`client` depends on neither `common` nor `pool`
(`pool/src/tests.rs::the_pool_never_reaches_the_app` scans the manifests), so
`Doc` cannot be imported: `client::record` is a **projection**, pinned to
`Doc` field for field by a test in `common`, and the seams carry typed error
enums (`RecordError`, `SourceError`, `BootError`, `TargetError`).

## Boot, key first

The client is given a **root public key** — typed hex, a QR, a box's pair
link `https://<box>/pair?r=<hex>&a=<address>` (each `a` repeatable and
written exactly as the record lists it), the invite blob
`{root, secret, at}` (one address or a list of them), or a per-family
build's embedded key. Never a *typed* address: the link or the blob carries
the addresses, and a bare key names none. Boot is a ladder:

1. **Ask a source.** `RecordSource::record(root) -> Result<SignedRecord,
   SourceError>` is the one seam: `Directory { bases }`
   (`GET <base>/f/<hex root>`), `File { path }` (`fed/doc.json`'s own JSON),
   `AtBase { base }` (the box that just answered); the directory list is
   compiled in and overridable (`TALEBOX_DIRECTORY`).
2. **Verify before believing.** Envelope `root` == asked key; ed25519 over
   `talebox-doc-v1 ‖ len ‖ text`; the body's own `root` == asked key (a
   pre-`family.md` body is refused by name); `format` is not from the future;
   at least one non-blind box has a parseable `at`.
3. **Fence the epoch.** Lower epoch than the cache is refused for rollback;
   same epoch is a fork and the **lower digest wins**, on clients as on boxes;
   equal digest is a no-op.
4. **Fall back to the cache.** No source answered, or every answer refused:
   the cached record boots. No cache either: one sentence — "I have your key
   but nowhere to ask for it yet. Ask your admin for the invite link, or the
   box's address." — never a URL prompt.
5. **Dial, then repair.** The first session asks that box for `/f/<root>` and
   adopts the answer under the rules above — one call in `conn`'s connect
   prologue, never fatal.

The invite short-circuits rungs 1–2 when it carries `at?`: that address is an
`AtBase` source for one fetch and the first dial target. The pending file
keeps `{root, secret}`, so a reboot resumes the search rather than asking for
the paste again; with neither address nor directory, `docs/family.md`'s
Honesty applies: someone must be dialable.

## The record cache, and rollback

`family.json` holds the signed bytes themselves (`doc`, `root`, `sig`) plus
`epoch`, `digest` (blake3 of the signing payload — the fork tiebreak without
a re-parse) and `fetched_at`; the bytes stay verbatim so the record can be
exported or re-served, and the client never re-signs or edits a body.

| candidate vs cache | what the client does |
|---|---|
| higher epoch, verifies | adopt; rewrite `family.json`; the next dial uses its boxes |
| equal epoch, lower digest | adopt (the family's fork winner) |
| equal epoch, same digest | no-op |
| equal epoch, higher digest | ignore; the cache is already the winner |
| lower epoch | refuse, keep the cache, mark the source *behind* |
| bad signature / wrong root / unknown format | refuse; it is not this family |

A forked record never wedges a client: it keeps the winner and lets the next
contact repair; a stale record never rolls anyone back — refusal is by epoch,
stated, not silent.

## Dialing and failover

The dial plan is a pure function of the record plus the reach cache:

- **Targets.** For each box in the record (BTreeMap order), skip blind and
  mobile boxes; each `at` entry in order becomes a
  `Target { tls, host, port, base }`, an `at`-less box still offered the roads
  its cached card carries. `last_good` — the target that answered most
  recently — is tried first, so the normal case is one hop.
- **Reach cards.** A box's own signed card (shape: `docs/family_directory.md`;
  `client/src/reach.rs`: `key`, `at`, `relay`, `secs`) is cached only for a
  key the record names, and consulted **only when every seed target for that
  box has failed** — a seed that can't be parsed is spent by definition, and
  an `at`-less box starts there — addresses to dial, never URLs to fetch.
  The dialer asks the configured directories (`TALEBOX_DIRECTORY`) for the
  family's cards (`GET <base>/f/<root>/at`, `family::source::Directory::cards`)
  and offers each to the cache, under the cache's own
  verify/record/newer-`secs` rules — the dead-seed repair, for a box whose
  beacons were never heard. The same step runs at the boot door
  (`conn::Config::over`) when the record names nowhere to dial at all, before
  the connection refuses: a no-road family whose peer published a card is
  reachable, and only a record *and* directory with no road answer
  `TargetError::NoRoad`.
- **Failure memory.** Each target gets its own failure window; when everything
  has failed, the loop falls back to the overall backoff (10 s, ×1.3, cap
  60 s) and its `Status::Offline` sentence. A session that dies mid-drain
  re-dials the next target — `journal.reset_sent()` runs before every dial,
  and op-id dedupe stops a double landing.
- **HTTP obeys the same plan.** The one-shot helpers (login, delete, media,
  batch) try the current target first and step to the next on a *transport*
  failure only; an HTTP answer never causes a hop. `Uploader::post` takes the
  `Target` the drain gave it.
- **Transport rules do not move** — TLS, signed entries, per-service `stream`
  paths, brotli-binary on chunk, the read/idle deadlines; only *which base* a
  request goes to becomes a decision. Witnesses
  (`slepau/talebox/src/fed/tests/conn_driver.rs`):
  `a_key_alone_boots_against_the_second_box`,
  `a_stale_record_is_refused_and_repaired_on_contact`,
  `a_dead_seed_yields_to_the_boxes_own_reach_card`,
  `a_journal_queued_at_one_box_drains_at_the_next`.

## Sessions

The auth side owns the shape (`slepau/auth/src/session.rs`): one node key,
`talebox-session-v1`, `iss = <box>`, and `resolve` against the record in
force — every service's `authenticate` runs through it. The client adds the
*any box*:

- **Login** runs against the current target; the `auth` cookie is stored
  under the family, not a node.
- **Refresh** goes to the target that answered, and on a transport failure or
  a refusal tries the next dialable box; the `MintRequest` is device-signed
  and `host` is that target's host. A box that cannot mint refuses by name.
- **The pocket path is untouched**: a fresh session can still arrive sealed
  to the device, and `Event::Token` still persists it.
- **What retired**: the *session* branch of the shared key —
  `auth::session::resolve`'s `iss = talebox` path and `Signer::open`'s
  fallback — and the client's test fixtures (`conn_driver.rs::token`,
  `conn_blind.rs::expired_token`), box-signed now. `public.k`/`secret.k` stay
  for the **service tokens** (`auth::service::mint`).

## The journal drains wherever

Writes are local first, unchanged:

- one journal per family, one `Store`, and `run` owns the loop: try the
  current target, drain in `DRAIN_WINDOW` batches, and on a lost wire reset
  the send marks and re-dial the next target;
- op ids are the author's and travel with the entry, so a write that landed at
  A and is re-offered at B is the box's `duplicate` to answer, not a second
  note (`roaming_journal` proves this across two doors).

## Multi-family

`families.json` lists what this install holds: root, spoken name, and which
one is active; "add a family" is a key, never a server. Each family's cell
(record, target list, `last_good`) is opened by the store and handed to a
`conn` core; switching retires the old core and starts the new one against
its own journal. The chrome shows the active family's spoken name beside
`safety` — one status surface. The switcher itself is the account page's
(`Account.svelte`): every family this install holds, the running one tagged
`here`, a tap on another to move the whole app there — a real page load,
never a route — and "Add a family". It rode the identity card until the
list and the card's own job were told apart (docs/ui/chrome.md,
"Relocations").

## The app (G5)

The Tauri shell boots key-first:

- **First run** accepts the root key (hex), an invite JSON or an invite link,
  each yielding `(root, secret?, at?)`; on Android the same string can be
  scanned — a Scan button on that screen fills the same field a paste does,
  and the core's parser reads it once (`commands::scan`). The camera paint
  itself is still a device-pass. **Or it is picked, not typed**: the same
  screen lists the **boxes in this house** (`commands::nearby`,
  `docs/vidni.md` §7.9.1) — one UDP probe answered by every box on the
  network — and a picked row is a `family_set` with `{root, at}`, the same
  act as a paste. A television has no keyboard, and this is the address step
  it used to be unable to take; a browser tab has no UDP, so the paste stays
  its road.
- **The `talebox://` door**: a shared pair link
  `talebox://pair?r=<hex>&a=<address>` opens the app and takes the same
  parse as a paste — one format, a second door, no second reader
  (`Spec::parse`, `src-tauri/src/deeplink.rs`). Android registers
  `VIEW`/`BROWSABLE` on the `singleTask` activity; the Arch package's
  `.desktop` declares `MimeType=x-scheme-handler/talebox;` with `Exec=… %u`.
  A custom scheme cannot be verified like an `https` app link, so with more
  than one app claiming `talebox` Android may show a chooser — and an
  `https` app link is impossible here anyway, because an intent filter needs
  a concrete host and the host is each box's own address.
- **The shell's commands** are `family_get`/`family_set`/`families`/
  `family_switch` (`node_get`/`node_set` retired), plus `nearby` (the boxes in
  this house, `docs/vidni.md` §7.9.1); `shell_state` reports the
  family's name, whether we hold a token, and whether this device has a code
  scanner (`scan` is the phone's own). `http::forward` and `protocol.rs`
  carry to the current target; the islands are served by any box at the same
  paths.
- **Offline promises bind unchanged** (`docs/offline.md`): mirror, pending
  creates, the delete queue, search fallback, the media LRU and the honesty
  state are per-family; one wording change there ("the node" → "the box that
  answered"; the conflict copy is the fold's, per `docs/replication.md`).
- **Proof**: `test app` covers the key-first scenarios — boot from
  `TALEBOX_ROOT` plus a record file, no URL; sign in; offline
  create/read/delete; door dark and back; the journal drains and the badge
  clears. `app run --bundled`/`app stack --bundled` is the manual proof for
  what a headless lane cannot see (asset protocol, storage origin,
  `pushState`), with a checklist in `docs/app_testing.md` — **owed** (G5).

## What retires from `conn` — the list, with its replacement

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

## What does not retire

Deliberately **not** retiring here: `stream` paths, `brotli`, pockets,
`Event`/`Status` (the widget's vocabulary), TLS, the signed entry format, and
`client::hosts` (a different `hosts`). `stage`/`demote` stay with the
one-writer mailbox (`docs/replication.md`); blob 307s stay (`G7`).

## Environment and lane spellings

- **`TALEBOX_ROOT`** names the family's root key; **`TALEBOX_RECORD`** hands a
  lane a record file; `TALEBOX_DIRECTORY` overrides the compiled directory
  list (`docs/family_directory.md`'s spelling). `TALEBOX_NODE` is gone from
  `scripts/`, the app and the web lane.
- **`TALEBOX_EMBED_ROOT=<hex>`** bakes a key into a per-family build; lanes
  export it around builds.
- **`TALEBOX_AT`** is the one address left in `client_headless`'s lane:
  `web/e2e/honesty.test.js`'s Gate, the killable forwarder whose loopback
  port no record can name.
- dacru takes `--family <key|invite>`; `--node` and `node_url` are gone, and a
  family login writes its session under `families/<hex root>/token`
  (`docs/dacru.md`).
