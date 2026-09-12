# The directory — a key, and every way to reach it

> **Status: W1 (the endpoint), W2 (listing and the publisher), W3 (the
> reach card type), W4 (cards ride, peers cache, dials repair, directory
> carry), W5 (the three-field invite and the no-address road), W6 (the
> pending-invite fold) and W7 (the relay word) built 2026-09-11; W8 built
> 2026-09-12.** The index pages an in-memory shelf behind the tree's
> per-IP governor, and the lane checks exist. The 2026-09-12 `test fed`
> run was green through M1 and both directory checks, then stopped by hand
> at the address-moves check's setup assertion: its move/restore legs and
> the rest of that lane remain owed a full run. W6's live leg now
> runs: the live floor's silence rule was corrected — a member box with
> nothing live **withholds** the trim (`docs/family_cutover.md` §5), so a
> founding box keeps the facts a joiner asks for, and
> `tests/it/join_ceremony.rs::a_join_posted_at_south_is_approved_at_north`
> is un-ignored and green. The in-process fold is `invite_any_box`. It
> owns the row `docs/timeline.md` §5 gives it — `/f/<key>`, listing, reach
> cards, address-less invites, relays, multi-family — and G6's finish line
> (camping items 1, 2 and 9). The design of record is `docs/family.md`
> ("Finding a family", "Honesty"); invites' authority is
> `docs/replication.md` ("Identity under replication"); `docs/doc_format.toml`
> is the record's spec and wins on any field. `docs/family_client.md`
> consumes the surfaces built here and owns the client/app halves —
> §"The interface" is the seam. `docs/best_practices.md` binds every wave:
> one writer per file per wave, one spelling per seam, state passed not
> found, new behavior with its test, a bug fix red first.

## Scope

| in | out |
|---|---|
| `GET`/`PUT /f/<hex root>`, the own-record answer every box gives | the client's record cache, dial ladder and app boot (`docs/family_client.md`) |
| opt-in listing: the record's `listing` field, `GET /f/` | a browsable directory web page — the index is JSON, no island calls it |
| reach cards `talebox-reach-v1`: type, beacon carrier, peer cache, dial repair, directory carry | a second wire plane or a gossip round for cards |
| invites `{root, secret, at?}`: the blob, the no-address road, the pending-invite fold (W6) | the admin/app screens beyond the blob they write/read |
| relays: the card's `relay` word and what lasna already registers | a new relay protocol, NAT traversal work, WebPKI on the family plane |
| the server-side prerequisites for multi-family | a box serving two families — one box, one record |
| — | LAN discovery, a new slepau, a broker, directories that dial families |

## The ground truth (verified 2026-09-11)

- `common/src/federation.rs`: `SignedDoc { doc: String, root, sig }` is
  the TOML body byte-for-byte; `verify(root)` checks the envelope's root,
  the ed25519 signature over `talebox-doc-v1 ‖ len ‖ text`, and the body's
  root; `digest()` is blake3 over the signing payload; `epoch()` reads the
  body without a parse; `fits_the_wire()` refuses > `WIRE_MAX_BYTES` at
  signing time. `Doc.listing` (W2, 2026-09-11) is the one additive field:
  `format` stays 1, `skip_serializing_if` keeps an unlisted body's bytes
  unchanged, and a body that omits it reads as `false`.
- `common/src/wire.rs`: `WIRE_MAX_BYTES = 4096`, enforced on encode *and*
  decode; `Beacon` is `#[serde(default)]` (node/epoch/build/secs/uptime/
  doc_digest/heads/scrub/free_bytes/family_key), so a new field is additive
  both ways; `fence_by_delivery` hands a behind peer the doc on sight and
  resolves an equal-epoch fork to the **lower digest**.
- `Fed::accept_held` (`federation.rs:1281`) is the record's one accept
  rule — lower epoch → `StaleSeq`; same epoch and byte-identical →
  redelivery, free; same epoch and lower digest → replace; otherwise
  refuse. It now decides with `SignedDoc::succession` (W1, 2026-09-11), the
  same pure rule the directory speaks, so the two fences cannot diverge.
- `slepau/talebox/src/fed/node.rs`: `Node::beacon()` (L338) assembles the
  beacon, `fit()` (L1219) drops head entries until it fits 4 KiB, never the
  ceiling; `Node::heard()` (L362) files a verified peer's beacon and fences
  by delivery. `fed/transport.rs`: `should_dial` (L211) and `dialer` (L803)
  read `entry.at` from the record in force and dial it.
- The door: `web.rs::routes()` (L209) merges the node's own routes
  (`release`, `fed`, `blob`, `union`) before the dist fallback. `[front]`'s
  node keys are rendered into nginx by `scripts/nginx.nu`'s `front_host`
  (L250) **and** into `routing.rs` by `slepau/talebox/build.rs` (L264-316)
  — two hand-matched lists; `tests/dialed.toml` is the registry
  `src/web/tests_dialed.rs` and `tests/it/route_audit.rs` both read.
- Invites are one spelling again (W5, 2026-09-11): `fed/join.rs`'s
  `Invite`, `web/apps/auth/NodeInviteLink.svelte` and
  `web/apps/auth/invite_blob.test.js` all speak `{root, secret, at?}` —
  the fixture is generated by auth's `generate_js_fixtures`
  (`ends/fed/tests.rs:916`). The old five-field blob is refused by name
  (`deny_unknown_fields`), `first_boot.rs`'s `join_ceremony` prints the
  three-field example, and an address-less invite is no longer a refusal:
  `find_record` asks the directory and `post_join` dials the record's
  boxes, with `Pending { root, secret, at }` carrying the secret so a
  reboot resumes.
- **W6 retired the bearer coupon (2026-09-11).** `redeem_node_invite`
  finds the link by its secret, sets `Invite.claim` (the box's key) and
  books the join — no burn, no id on the wire; a second key is refused
  because the secret names someone. The claim rides the union, and the
  founder's import is facts too, so a roster folds at any box. The live
  leg's lane ran once the floor's silence rule was corrected (a member box
  with nothing live withholds the trim; see the findings).
- lasna: `readme.md`'s device mode plus the relay's `:7001`; the table's
  `[slepau.lasna] relay = { device = 7000, client = 7001 }` is server
  flavor only. The relay registers a box's tunnel, and since W7 the box
  composes its own public base — `<node name>.<LASNA_RELAY_URL host>` —
  and puts it on its reach card, so a peer or phone dials it.
- `docs/family_client.md` (landed while this was written): the client's
  `RecordSource::Directory` does `GET <base>/f/<hex root>`, the
  first-contact repair asks *the answering box* for the same path, the
  default directory list is compiled in and `TALEBOX_DIRECTORY`-overridable,
  and reach cards are cached per family, consulted only when every seed
  failed.

## The shape (decided)

### The endpoint

**It lives in `slepau/talebox/src/directory.rs`, a node route like
`blob.rs`/`union.rs`/`release.rs` — not a new slepau.** A slepau has a
fold, a dataset and a door; the directory has none — it is public files
plus one pure fence, and its store is not a dataset: it never replicates
by union. A new crate, port and lane would be real cost for one endpoint,
while the one binary already carries node-level routes for exactly this
species of thing, so self-hosting is free: every box answers `/f/`, and a
directory-only deployment is `TALEBOX_FIRST_BOOT=0` plus a folder. The
dependencies are already in the binary (axum, `common::federation`,
serde, std::fs) and no global is minted: `Directory::open` reads the
environment inside `web::routes`, the way `Dist::resolve` reads
`TALEBOX_WEB_DIST`, so the public `routes(dist, node, blob)` signature the
door suite already drives is unchanged. `common/src/federation.rs` gains
one pure rule (`SignedDoc::succession`) so the directory's fence and
`Fed::accept_held` are one spelling, tested once. **W1 built both,
2026-09-11** (`slepau/talebox/src/directory.rs`, `Succession`), with the
tests below; the listing and the publisher are W2's — made 2026-09-11.

| route | who | answer |
|---|---|---|
| `GET /f/{key}` | public | the newest `SignedDoc` JSON it holds for the 32-byte root key `{key}`; `404` when it holds none |
| `PUT /f/{key}` | public, self-verifying | `200` accepted, `409` + the held record in the body, `400` malformed |
| `GET /f/` | public | the listing index (`listing = true` only), paged |
| `GET /f/{key}/at` | public | the reach cards it holds for that family, newest first |
| `PUT /f/{key}/at` | public, self-verifying | a box's signed card, only for a box the held record names |

- **`{key}` is the full root public key, 64 lowercase hex** — the spelling
  `decode_root`, the invite and `family_client.md`'s `Directory` source
  already use. The spoken name (`losab_badub`) is display-only and is
  never a lookup key: two quints cannot verify a signature, so a directory
  keyed by one could lie. A short name is a `400` that says so.
- **GET is public because the record is public and self-verifying.** The
  caller already has the root key or it would not know the path. The
  handler reads the store, and — the answer `family_client.md`'s
  first-contact repair needs — **when the asked key is the root of the
  record in force on this box, `Fed::signed()` answers even if the store
  has never seen it.** Every box is a directory for its own family, and a
  box that never published anywhere can still hand a phone its record.
- **PUT verifies the record against the key in the path**, never against
  anything the sender says: `SignedDoc::verify(&key)` refuses a body
  signed by another root, and the handler caps the request body at
  `WIRE_MAX_BYTES` so a stranger cannot stream. Then the record's own
  fence decides via `succession`: a **strictly higher epoch** replaces; an
  equal epoch that is **byte-identical** is a no-op `200`; an equal epoch
  whose digest **wins the tiebreak** replaces (the same lower-digest
  winner as every box); an equal epoch that loses, or any lower epoch, is
  `409` **with the held record as the body** — the same "here is what is
  newer" a peer gets from `fence_by_delivery`, so a stale publisher takes
  home what it missed. A body that does not verify is `400`.
- **It can withhold, never forge.** The directory holds no signing key;
  its worst lie is an old record or none, both repaired by first contact.
  It never dials a family, never fetches, never forwards.
- **Storage**: `<data_dir>/directory/<hex>.json`, `.part`-then-rename
  (`write_json`'s pattern), cards under `directory/<hex>.at/<box>.json`.
  `TALEBOX_DIRECTORY_FOLDER` moves it; `TALEBOX_DIRECTORY=0` turns the
  routes off (the `TALEBOX_WEB=0` convention); capped at
  `TALEBOX_DIRECTORY_MAX` families (default 10 000, ~64 MiB worst case) —
  a public write endpoint is a disk-fill surface, and the cap answers
  `507` rather than evicting a listed family silently. **Every `/f/`
  route sits behind the tree's per-IP governor** (W8, 2026-09-12): one
  cell every 2 s, a burst of 5, keyed by
  `common::client_ip::ClientIpKey` — the strict tier chunk and auth answer
  with, and `RATE_LIMIT_FACTOR` lifts it for the lanes. The cap, the
  4 KiB body ceiling and TLS in front remain the disk-fill bounds.
- **Errors carry kinds** (`common::error::Error`), with two deliberate,
  written-down exceptions: a miss is a literal `404` (whether a public
  record exists is not a secret), and a losing PUT's body is the held
  record JSON, not a sentence — the useful answer to code is bytes.

### Listing is opt-in

- **The record gains `listing = false`**, top-level and root-signed.
  Additive: `format` stays 1, `skip_serializing_if` keeps today's bodies
  byte-identical when false, and `docs/doc_format.toml` gains the field
  with its paragraph. Who may turn it on or off: whoever may sign a
  record, which is the root — one epoch bump, one root signature, the
  same ceremony as every other change. `doc show` gains the line.
- **What is listed**: `{key, name, epoch, updated}` — the key, the spoken
  name, the fence, and when the directory last accepted a record. No
  addresses, no box keys, no policies, no cards: the index says a family
  exists and how current the phone book is, and the record itself is one
  `GET /f/<key>` away for anyone with the key anyway. Sorted by key,
  `?after=<hex>` pages it.
- **`name`'s bytes are settled here**:
  `blake3("talebox-family-name-v1" ‖ root)[..4]` as a `Proquint<u32>` —
  two quints, `losab_badub` (the client plan's proposal, ratified). One
  producer: `client::record::family_name(root)` (family_client F0); the
  directory consumes it, never re-derives it. It collides by design and is
  display-only; the index's key is the full hex root.
- **Unlisted is not unpublished**: the directory still holds and answers
  the record for whoever has the key; listing only adds discoverability.
  The admin sentence is `docs/family.md`'s, quoted wherever the toggle is
  offered: *"The record is public. Box keys, household words and seed
  addresses are visible to anyone holding the key or a listing. A family
  that cares lists nothing and publishes only relay addresses."*
- **Publication is a task, not a ceremony**: `TALEBOX_DIRECTORY_PUBLISH`
  (comma-separated base URLs; unset = no publishing) spawns a task in
  `directory.rs` that PUTs the record in force after every accepted epoch
  and once at boot — coalesced, `Backoff`ed, never on the boot path.
  `talebox doc publish` is the same call by hand. The project runs one
  default directory (`https://talebox.dev`; the same binary, the
  deployment outside this repo), the client ships the list as an
  overridable default, and nothing here hard-codes trust in it.

**W2 built both, 2026-09-11** (`Doc.listing`, `Directory::index`, the
publisher). Three things the build settled: the index is the **store's own
shelf** — a record this box answers only because it is in force (the W1
own-root fallback) was never accepted by a directory, so it is not listed;
the page is `{families, next}` with `INDEX_PAGE` = 100 and `?after=`
taking the root key the previous page's `next` named; and the publisher
**polls `fed/doc.json` once a second** rather than watching a channel,
because there is no epoch channel to watch — `Fed` has none and
`Node::doc_applied` is `pub(super)` to `crate::fed`, outside W2's write
set. Coalescing is by digest, per directory: the bytes are PUT once, a
`409` is the held record and `Fed::accept` adopts it, and an epoch that
lands mid-retry is what the next look sends.

### Reach cards — `talebox-reach-v1`

- **The type** (`client/src/reach.rs`, shared; `common::reach` re-exports
  it, because `common` depends on `client` and the app must verify cards
  with no server in its tree):

  ```rust
  pub struct ReachCard { key: [u8; 32], at: Vec<String>, relay: String, secs: u64 }
  pub struct SignedReach { card: ReachCard, sig: [u8; 64] }
  ```

  The payload is `b"talebox-reach-v1" ‖ len(json) ‖ json`, the same
  domain-and-length shape `SignedDoc` uses, so these bytes can never
  verify as a doc, a head or a wire proof. The signer is a box's node key
  (`K_NODE`); `common::reach::CardKey` mirrors `WireKey`'s deliberate
  separation and adds only `sign`. `check()` bounds the card (**≤2
  addresses of ≤200 bytes, relay ≤200, serialized ≤1 KiB**) at sign and
  accept time — the numbers the join path already bounds addresses with
  (`auth/src/db/node.rs`'s `ADDRS_MAX`/`ADDR_LEN_MAX`).
- **The wire**: one additive `Beacon` field, `reach: Option<SignedReach>`,
  skipped when absent. `Node::beacon()` fills it from `my_addrs()` and the
  relay word; `fit()` keeps dropping head entries first, and because
  `check()` bounds the card, a legal card always fits with zero heads —
  the sign-time refusal is what makes that true, exactly as
  `fits_the_wire` does for records. `Wire::encode`'s 4 KiB ceiling stays
  the backstop; a card is never the reason a beacon cannot be sent.
- **The cache** is in the node, keyed by the sender's **32-byte key**,
  never by its two-byte name (box names collide across families by
  construction): `Node::heard()` stores a card only when the handshake
  proved the sender, the record names that key, the signature verifies,
  and `secs` is newer than what is held. Nothing evicts on eviction — the
  consult reads the record in force, so a key the record dropped stops
  matching. **Built 2026-09-11**: `<pool>/fed/reach/<hex key>.json`, one
  `SignedReach` per box, `.part`-then-rename beside `fed/doc.json` and
  loaded at boot; bounded at `MAX_CARDS` = 256, the stalest evicted at the
  cap (nothing in the plan fixed a number; the live set is the record's
  own size and the cap is for dropped boxes' files).
- **The repair rule, exactly**: `dialer` tries every seed address from
  the record first; only when all of them fail does it try the card's
  `at`, then its `relay`. `should_dial` counts card addresses the same way
  (a NAT'd box with a relay can now be dialed — and our own relay counts
  as *our* road, so a pair of relayed boxes still picks exactly one
  dialer). Cards are **addresses to dial, never URLs to fetch**. An
  address change therefore costs **no epoch and no root signature**.
  **Built 2026-09-11** (`fed::dial_roads`, `fed::should_dial`).
- **The directory can carry one too**: `PUT /f/{key}/at` takes a card
  only for a key the held record names (else `409 "publish the record
  first"`), verifies it, keeps the newest per box; `GET /f/{key}/at`
  hands them back. Accepting a newer record drops the cards of boxes it
  dropped. This is the road back for a phone that never beacons.
  **Built 2026-09-11** (both routes in `directory.rs`; a known family
  with no cards answers `[]`, an unknown key `404`, and an older card's
  `409` body is the held card, mirroring a stale publisher's `409`).

### Invites — `{root, secret, at?}`

- **One blob, three fields, one spelling.** `root` is the 64-hex root
  key, `secret` the one-time credential, `at?` at most one address to
  knock on first. No `id` (the minting box finds the link by its secret —
  `node_invite_by_secret` already does), no `tier` (the grant is held
  behind the secret; the joiner learns its tier from the signed record),
  no `addr` (the record's word is `at`). The admin screen still *shows*
  the tier, household and expiry, and stops writing them into the paste
  line.
- **It works with no address.** With no `at`, the joiner asks the
  directory: `GET <base>/f/<root>` over the compiled default list plus
  `TALEBOX_DIRECTORY`, verifies as a client would, then posts to the
  record's dialable member boxes in order until one answers. Under today's
  authority that must be the minting box; under the pending shape below,
  any box answers. `Pending` keeps `{root, secret}` and appends whichever
  door answered, so a reboot resumes. With no directory and no address,
  boot says the honest sentence (`family_client.md`'s "I have your key but
  nowhere to ask for it yet") and offers the QR/paste again.
- **The ceremony changes shape, not steps**: `first_boot`'s join keeps its
  three printed beats (`Booked. An admin needs to approve you.` / the
  decline line / the timeout line), and a missing `at` is no longer a
  refusal. Any new sentence is written to the tales' voice first.
- **W5 built the blob and the road, 2026-09-11.** `Invite` is exactly
  `{root, secret, at}` and `Pending` is `{root, secret, at}` with `at`
  empty meaning *ask again*; `join_body` carries `at` alone (auth's
  `JoinRequest` dropped `addrs`). `first_boot` resolves `at` first, else
  asks the directory list and posts to the record's dialable member boxes
  in order, remembering whichever answered so a reboot polls rather than
  re-posting a burned secret. The paste line lost `id` and `tier`; the JS
  fixture/test, the auth blob test and the terminal prompt follow the
  three fields. The any-box fold it deferred is W6, below; the app's
  first-run parser is F5.
- **The authority became a fold (W6), per `docs/replication.md`.** The
  invite stops being a local row burned at redemption: it is a pending
  fact in auth's roster (`facts = "everywhere"`) holding the secret hash,
  kind, target (a username for a person, nothing for a box), grant and
  expiry. Redeeming at any box sets a **claim** — the username, or the
  box's key — as a register merged by `(counter, author)`; the same claim
  twice books one join, and a different one is refused because the secret
  already names someone. Expiry is a fact, withdrawal a tombstone, and
  `InviteSet` (kind, user, claims, grant, max_age) keeps its shape — only
  where it writes moved. **Built 2026-09-11**: `Invite.claim`,
  `Op::InviteClaim`, first-claim-wins in `fold_auth`, `JoinRequest.id`
  gone, the decline signal keyed by the box's own key, and the import
  turned into facts (`an_imported_savefile_folds_from_its_own_log`). The
  live leg landed 2026-09-11 with the floor's silence rule: a member box
  with nothing live withholds, so the lane test
  (`a_join_posted_at_south_is_approved_at_north`) runs un-ignored; the
  matrix still proves the fold in-process.

### Relays

- A box with no road runs lasna in device mode
  (`LASNA_MODE=device:<relay-host>`, `DEVICE_ID` = its derived name,
  `LOCAL_ADDR` = its own door); the relay serves it on the wildcard device
  host (`slepau/lasna/src/server.rs`; `relay = { device, client }` in the
  table). **Built (W7, 2026-09-11):** `LASNA_RELAY_URL` is the box's
  public relay base, lasna composes it with the device id (`relay_base`,
  `public_relay_url`), `Node::beacon` puts that on the card's `relay`,
  and the dial road takes a card whose only road is its relay. For the
  **record** to point at a NAT'd family the same URL belongs in `at` at
  founding (`TALEBOX_ADDR`), and `Doc::check`'s one-dialable-box rule is
  why: *"Someone must be dialable."* Replication removes homing, not NAT.
  No new relay protocol, and no relay-side state beyond what lasna keeps
  today.

### Multi-family — the server-side prerequisites

- **One box, one record.** Multi-family is a *client* list of
  `{root, cached record}` (`family_client.md`, "Multi-family"); no box
  serves two families, and nothing here changes that. The server side is
  key-addressed wherever the client touches it: `/f/<hex root>`, sessions
  verified against the record in force (`iss = box`), opaque blob
  addresses, a family-free `/version`.
- The trap is the card cache: box *names* are two bytes and collide
  across families, so both caches key by the 32-byte key (the client's
  under `families/<hex root>/reach.json`). A card from family A can never
  be dialed for family B.

## The interface with `docs/family_client.md`

| this plan provides (owner) | the client plan consumes / owns |
|---|---|
| `GET <base>/f/<hex root>` → the `SignedDoc` JSON `{doc, root, sig}`, byte-identical to `fed/doc.json` (W1) | `family::source::Directory`'s GET and its verify/rollback ladder (F1) |
| every box answers `/f/<its own root>` from the record in force (W1) | first-contact repair through `RecordSource::AtBase` (F3) — **yes, boxes answer**, settling that open question |
| `client::reach::{ReachCard, SignedReach}`, verify + bounds, in `client/src/reach.rs` and `pub mod reach` in `client/src/lib.rs` (W3) | `client::family::reach`'s cache and rules (F1); the client never signs a card |
| the beacon field and the seed-then-card dial order (W4) | the same rule applied to targets (F3's `a_dead_seed_yields_to_the_boxes_own_reach_card`) |
| `client::record::family_name`'s bytes ratified: `blake3("talebox-family-name-v1" ‖ root)[..4]`, two quints (W2 consumes) | F0 implements it; the directory index and `doc show` print it |
| the invite blob `{root, secret, at?}` + the three-field fixture and JS contract test (W5) | the app's first-run parser and `test app` scenarios (F5); `GET /f/<key>/at` available if F3 wants cards in repair — optional |
| `TALEBOX_DIRECTORY_PUBLISH` server-side (W2) | `TALEBOX_DIRECTORY` and the compiled default list (F1) — one spelling each, never shared code |

Ordering: **W3 before F1** (the card type exists); **W2 after F0**
(`family_name`); **W4 before F3 exercises the carrier**; **W5 before F5's
parser**. W1 alone unblocks F1's directory source. W3 must not run
concurrently with F0/F1 — the three share `client/src/lib.rs` and the
`client/src/family/` tree — and W1 must not run beside F0, which touches
`common/src/federation/tests.rs` while W1 edits the type next door.

## Acceptance — what proves it

| item | proof |
|---|---|
| camping 1, key only | `test fed`'s `a key alone gets the record with no cookie` (a plain `GET /f/<root>` at both doors) — **built and green 2026-09-12**; client half: F1/F3/F5 cells + the trip |
| camping 2, any box + stale refused/repaired | existing `test fed` M1 (both doors, `/x/`) and `south refuses to roll back…`; lane check `the address moves with no new epoch` (W8, 2026-09-12 — setup assertion green, move/restore legs owed a full run); F3's `a_stale_record_is_refused_and_repaired_on_contact` |
| camping 9, homecoming | lane check `a new epoch reaches the directory` (publisher) — **built and green 2026-09-12**; walkthrough 1 (blobs heal); `tests/it/fed_boot.rs::a_boot_leaves_the_epoch_alone` (green) |
| family.md 1 — key only, survives an address change | the camping rows above |
| family.md 2 — card, no new epoch, peers keep dialing | floor A cell `address_moves` (W4, built) + `fed/tests/reach.rs`; lane check `the address moves with no new epoch` (W8, built 2026-09-12; full lane run owed) |
| family.md 3 — a week-old directory record refused and repaired | `directory::tests`' 409-with-held-record; F3's driver cell; `fed_boot`'s no-resign |
| family.md 4 — one box fences the other within a beacon | already built and green (`test fed` M1 assertion 2) |
| family.md 7 — `doc show` prints the family and the last sign | already built (`doc.rs`'s `ShowReport`/`last_sign`, `tests/it/doc.rs`); W2 added the spoken name and the listing line (`show_prints_the_spoken_name_and_the_listing_toggle`) |

Promises: discovery is not one of `docs/talebox_plan.md`'s 17, so **W1
amends the plan with promise 18** — *"a family is a key, and a key is
enough: it is found by its name, its boxes stay dialable when they move,
and joining costs a paste, not a server"* — and `docs/promises.toml`
gains `[[promise]] n = 18`; each wave appends its tests to `covers` in the
same commits (`promises.rs` fails otherwise).

## The waves

One writer per file per wave; a wave ends green, its docs' status lines
flipped and `promises.toml` reconciled in the same commits. Waves run in
parallel only where the write sets say their files don't touch;
`common/src/federation.rs` is W1's alone.

| wave | shape | lands | gate |
|---|---|---|---|
| W1 (built 2026-09-11) | serial | the endpoint, the fence spelled once, the routing rows | `agent fmt`, `agent check`, `agent test common`, `agent test talebox directory::`, `agent nginx` |
| W2 (built 2026-09-11) | after W1 and F0 | listing + the publisher | `agent fmt`, `agent check`, `agent test common`, `agent test talebox` |
| W3 (built 2026-09-11) | parallel with W1/W2 (files don't touch) | the reach card type | `agent fmt`, `agent check`, `agent test client`, `agent test common` |
| W4 (built 2026-09-11) | after W1+W3; two owners, disjoint files | cards on beacons, the cache, dial repair, directory carry | `agent fmt`, `agent check`, `agent test common`, `agent test talebox fed::`, `test matrix`, `test fed --m1` |
| W5 (built 2026-09-11) | parallel with W4 (files don't touch) | the three-field blob + the no-address road | `agent fmt`, `agent check`, `agent test talebox`, `agent test auth`, `yarn test` in `web/` |
| W6 (built 2026-09-11; live leg landed on the floor fix — see W6's note) | after W5; waits on the cutover receiver | pending invites, any box | `agent test auth`, `agent test talebox`, `test matrix`; live leg `tests/it/join_ceremony.rs::a_join_posted_at_south_is_approved_at_north` |
| W7 (built 2026-09-11) | parallel with W5/W6 | the relay word | `agent fmt`, `agent check`, `agent test lasna`, `agent test talebox`, `test matrix` |
| W8 (built 2026-09-12; the full `test fed` run owed) | last | the lane checks, the index shelf, the governor, catalog, promises, statuses | `agent fmt`, `agent check`, `agent test talebox directory::`, `agent test talebox fed_boot::`, `test matrix`, `test fed` |

**W1 — the directory answers (built 2026-09-11).**
`common/src/federation.rs` gained `Succession` and
`SignedDoc::succession(held)`, and `Fed::accept_held` now decides through
it (one spelling, both fences). New `slepau/talebox/src/directory.rs`:
`Directory { folder, max, write }`, `open` (env, off switch, cap), `get`
(store, else the record in force for this box's own root), `put`
(`verify` + `succession`, `.part`-then-rename, the 409 body), and
`routes(dir, fed)` — the record in force rather than the whole node, so a
test can drive the door with a plain `Fed`; `web.rs::routes` passes
`node.fed` — merged by `web.rs::routes`. **One read serves both verbs**:
the own-root fallback `get` answers from is also what `put` fences
against, so a box's own record can never be rolled back through its own
directory. Routing:
`[front].directory = "/f/"` in `config/routes.toml`, `front_host` in
`scripts/nginx.nu`, the `node_route` block in `build.rs`, a row in
`tests/dialed.toml` (which also grew `routing::DIRECTORY` in
`src/web/tests_dialed.rs`, the registry's node-door half).
*Not built, named:* the per-IP governor the endpoint paragraph asked for —
`tower-governor` is not in `talebox`'s dependencies and W1's write set
did not touch `slepau/talebox/Cargo.toml`; the family cap (`507`) was in.
W2, which already owned this file, took the governor or dropped the claim
the same commit it next edited the paragraph — **done 2026-09-11:
dropped** — and **W8 built it 2026-09-12**, see the endpoint paragraph.
*Tests*:
`a_record_one_epoch_ahead_succeeds_and_one_behind_is_stale`,
`at_one_epoch_the_lower_digest_wins_and_an_identical_body_is_free`,
`a_record_is_accepted_only_under_the_key_in_the_path`,
`a_refusal_hands_the_stale_publisher_the_record_it_missed`,
`a_box_answers_its_own_record_with_no_directory_state`,
`a_body_over_the_wire_ceiling_is_refused_before_it_is_read`,
`a_short_spoken_name_is_not_a_lookup_key` (all in `directory::tests`,
driven with `tower::ServiceExt::oneshot` against `routes(...)` — no
listener and no nginx), plus
`common/src/federation/tests.rs:succession_spells_the_fence_once`.
*Write set*:
`common/src/federation.rs`, `config/routes.toml`, `scripts/nginx.nu`,
`slepau/talebox/build.rs`, `slepau/talebox/src/directory.rs` (new, tests
inside), `slepau/talebox/src/lib.rs`, `slepau/talebox/src/web.rs`,
`slepau/talebox/src/web/tests_dialed.rs` (the registry's node-door half
learns `routing::DIRECTORY`), `slepau/talebox/tests/dialed.toml`,
`docs/talebox_plan.md`, `docs/promises.toml`, `docs/family_directory.md`.

**W2 — listing, and the record goes out on its own (built 2026-09-11).**
`Doc.listing` (additive: skipped when false, so an unlisted body's bytes
are exactly what `format` 1 wrote before the field existed, and `format`
stays 1), `NewDoc`, and `docs/doc_format.toml`'s field paragraph; `doc show`
gains the spoken name (`client::record::family_name`, F0's bytes, consumed
here and never re-derived) and the listing line. The index in
`directory.rs`: `Directory::index` keeps only records whose body says
`listing = true`, answers `{families, next}` sorted by key with
`?after=<hex root>` as the cursor and `INDEX_PAGE` = 100 per page, taking
the name from `client::record::family_name`; an unlisted family is not even
named, and `GET /f/<key>` still answers it. (W2 walked the store per
request; W8, 2026-09-12, replaced the walk with `Shelf` — a compact map
seeded once by `Directory::open` and kept current by every accepted PUT,
so a page is a `BTreeMap` range and never the corpus, and `admit`'s cap
counts the same map.) The publisher task
(`TALEBOX_DIRECTORY_PUBLISH`, comma-separated base URLs, unset = no
publishing): `publish_loop` looks at `fed/doc.json` every `PUBLISH_EVERY`,
PUTs the bytes to every configured base that hasn't acked that digest,
adopts a `409`'s held record through `Fed::accept` (a behind publisher takes
the newer record home), backs off on failure, and is spawned from `serve.rs`
— never awaited, so nothing here is on the boot path. `talebox doc publish`
is the same PUTs by hand. **Said plainly:** the plan's *"a `watch` on the
epoch"* is not reachable from this wave's write set — `Fed` has no epoch
channel and `Node::doc_applied` is `pub(super)` to `crate::fed` — so the
task watches by looking (a small file read a second) and acks by digest;
"once per epoch" is pinned by a counted door, not by a wakeup.
*Tests*: `only_a_listed_family_reaches_the_index`,
`unlisting_is_the_next_record_and_the_key_still_works`,
`a_listed_entry_carries_no_address_and_the_record_is_one_get_away`,
`a_new_epoch_reaches_every_configured_directory_on_its_own`,
`a_publisher_publishes_once_per_epoch`,
`a_behind_publisher_takes_the_record_the_directory_kept`,
`page_bounds_are_honoured` (all `directory::tests`; the publisher ones drive
the real task against a real in-process axum door over 127.0.0.1, no nginx),
`common/src/federation/tests.rs:a_listing_field_round_trips_and_a_body_that_says_nothing_is_unlisted`,
and `tests/it/doc.rs:show_prints_the_spoken_name_and_the_listing_toggle` +
`publish_puts_the_record_at_every_configured_directory`.
*Write set*: `docs/doc_format.toml`, `common/src/federation.rs` (the
additive field), `common/src/federation/tests.rs`,
`slepau/talebox/src/directory.rs`, `slepau/talebox/src/doc.rs`,
`slepau/talebox/src/serve.rs`, `slepau/talebox/tests/it/doc.rs`,
`docs/promises.toml`, `docs/family_directory.md`. **Not built, named:** the
per-IP governor (dropped, see the endpoint paragraph) and the W8 lane
checks, which stay W8's.

**W3 — the card exists.** `client/src/reach.rs` (shape, payload, verify,
check) and `common/src/reach.rs` (re-export, `CardKey`). *Tests*:
`a_card_verifies_only_under_the_key_that_signed_it`,
`a_card_over_the_bound_is_refused_before_it_is_signed`,
`a_tampered_address_does_not_verify`,
`the_card_key_signs_and_a_wire_proof_does_not_verify_as_a_card`.
*Write set*: `client/src/reach.rs` (new), `client/src/lib.rs`,
`common/src/reach.rs` (new), `common/src/lib.rs`, `docs/promises.toml`.

**W4 — cards ride, peers cache, dials repair (built 2026-09-11).**
`common/src/wire.rs`: `Beacon.reach` (`Option<SignedReach>`, skipped when
absent, additive both ways) with
`a_beacon_with_a_card_at_the_bound_still_fits_the_wire` at the 4 KiB edge.
`slepau/talebox/src/fed/node.rs`: `Node::beacon` signs this box's own card
(`my_addrs()` capped at two, `LASNA_RELAY_URL` — empty until W7 — and the
clock), `Cards` persists it at `<pool>/fed/reach/<hex>.json`, `heard`
verifies a received card under the record's key and keeps the strictly
newer one, `reach_of` consults the record in force.
`fed/transport.rs`: `dial_roads` (seed, card `at`, relay) is what `dialer`
tries, and `should_dial` counts the peer's card roads and our own relay, so
a pair of relayed boxes still picks exactly one dialer.
`slepau/talebox/src/directory.rs`: the `/at` siblings — GET (newest first,
`404` for an unknown key, `[]` for a known family with no cards), PUT
(only a box the held record names, `409 "publish the record first"` with
no record, `409` + the held card to a loser), and a newer record pruning
the cards of boxes it dropped. *Tests*:
`a_beacon_carries_a_boxs_card_and_a_peer_caches_it_under_its_key`,
`a_card_from_a_key_the_record_does_not_name_is_ignored`,
`a_record_that_drops_a_key_stops_that_keys_card_from_dialing`,
`an_older_card_never_replaces_the_one_in_the_cache`,
`the_seed_is_dialed_before_the_card_and_the_relay_after_both`,
`a_dead_seed_yields_to_the_card`,
`the_card_stays_while_the_heads_are_dropped` (all
`fed/tests/reach.rs`), `a_card_is_held_only_for_a_box_the_held_record_names`,
`cards_answer_newest_first_and_an_unknown_key_is_a_404`,
`a_newer_card_replaces_an_older_one_and_an_older_one_is_refused`,
`a_newer_record_drops_the_cards_of_the_boxes_it_dropped`
(`directory::tests`), and floor A cell `address_moves`
(`matrix::discovery`: a dead seed, a live card, the wire forms, the epoch
and the digest do not move, the card is the box's key and not the root's).
*Not built, named:* the live own-card answer the phrase "any box answers
its own" might suggest — `directory::routes(dir, fed)` has no node key and
W4's write set does not touch `web.rs`, so a box answers its own card only
once it has PUT one into its own store; W2's publisher or F3 can fold the
live card in when the signature is allowed to change. *Write set*: as
built above plus `fed/tests.rs` (`mod reach`, `should_dial`'s new
argument), `docs/matrix.md`, `docs/promises.toml`.

**W5 — the invite is three fields, and it works with no address.**
`fed/join.rs`: `Invite { root, secret, at }` (drop `addr`/`id`/`tier`),
`Pending { root, secret, at }` where `at` may be empty, `post_join` split
from address resolution; `first_boot.rs`: resolve `at` or ask the
directory, dial the record's boxes in order, keep the beats and the
voice; `NodeInviteLink.svelte` writes `{root, secret, at}`; the fixture
and its JS contract test follow; auth drops `JoinRequest.addrs` (the
pre-`family.md` spelling the clean-install rule deletes). *Tests*:
`the_invite_the_admin_screen_writes_is_three_fields` (replacing the
five-field assertion),
`an_invite_with_no_address_asks_a_directory_then_the_records_boxes`,
`a_join_with_no_address_resumes_from_its_pending_file`,
`an_invite_without_an_address_joins_through_a_directory_this_box_serves`
(`tests/it/join_ceremony.rs`, real process). *Write set*:
`slepau/talebox/src/fed/join.rs`, `slepau/talebox/src/fed/join/tests.rs`,
`slepau/talebox/src/first_boot.rs`, `slepau/talebox/src/first_boot/tests.rs`,
`slepau/talebox/tests/it/join_ceremony.rs`, `slepau/auth/src/db/node.rs`,
`slepau/auth/src/db/tests.rs`, `slepau/auth/src/ends/fed/tests.rs`,
`web/apps/auth/NodeInviteLink.svelte`, `web/apps/auth/invite_blob.test.js`,
`web/tests/fixtures/invite.json` (regenerated), `docs/promises.toml`.

**W6 — the invite is a fold, redeemable at any box (built 2026-09-11,
with the live leg pending).** Auth's pending facts and claims
(`db/invite.rs`, `db/node.rs`, `db/spine.rs`, `fed.rs`,
`ends/fed.rs`, `serve.rs`) and the joiner's any-box poll
(`fed/join.rs`, `first_boot.rs`). What landed: `Invite.claim` (by/at/declined),
`Op::InviteClaim { invite, user?, join? }` replacing `InviteRedeem`/
`NodeInviteRedeem`, a first-claim-wins fold (`a_second_claim_for_one_secret_
loses_by_its_counter_and_author`), `JoinRequest.id` deleted,
`claim_pending` + `GET /fed/joins/{key}` by the box's own key, the joiner's
wait keyed by the same key (so a resumed decline is audible), and the
first-boot import minting the facts its rows never had. *Tests*:
`an_invite_redeemed_at_one_box_is_a_fact_the_other_folds`,
`a_join_claimed_at_one_box_is_a_fact_the_other_folds`,
`a_second_claim_for_one_secret_loses_by_its_counter_and_author`,
`redeeming_the_same_secret_and_key_twice_books_one_join`,
`a_withdrawn_invite_is_a_tombstone_and_a_re_mint_is_a_new_id`,
`an_imported_savefile_folds_from_its_own_log`); matrix cell `invite_any_box`
(`matrix/auth.rs`); `tests/it/join_ceremony.rs` gained
`a_join_posted_at_south_is_approved_at_north`, **`#[ignore]`d pending C3's
trim** — the live leg was blocked because a first seal with no live floor
dropped the facts a joiner needs; the floor fix landed 2026-09-11 (a
member box with nothing live withholds, `docs/family_cutover.md` §5) and
the cell runs un-ignored. *Write set*: the auth files above,
`slepau/talebox/src/fed/join.rs`, `slepau/talebox/src/first_boot.rs` and
their tests, `slepau/talebox/tests/it/join_ceremony.rs`,
`slepau/talebox/src/fed/tests/matrix/auth.rs`, `docs/promises.toml`.

**W7 — the relay word (built 2026-09-11).** `slepau/lasna/src/device.rs`
exposes the public base it was started with (`relay_base`) and composes
the public URL from the device id (`public_relay_url`); `Node::beacon`
composes the card's `relay` the same way; `slepau/lasna/readme.md` and the
honesty line (*"Someone must be dialable"*) landed beside the table row
that already names the relay. The client leg landed too: a card whose
only road is its relay is offered when the record's `at` is empty
(`client/src/family/reach.rs`); blind and mobile boxes are still refused.
*Tests*: `the_public_relay_url_is_composed_from_the_device_id_and_the_base`
(lasna), `a_card_whose_only_road_is_its_relay_is_dialed_when_the_seed_is_empty`
(box side: `slepau/talebox/src/fed/tests/reach.rs`; client side:
`client/src/family/tests.rs`), and
`the_relay_word_is_the_boxes_name_in_front_of_the_base`.
*Write set*: `slepau/lasna/src/device.rs`, `slepau/lasna/readme.md`,
`slepau/talebox/src/fed/node.rs`, `slepau/talebox/src/fed/tests/reach.rs`,
`client/src/family/reach.rs`, `client/src/family/tests.rs`,
`docs/promises.toml`.

**W8 — the lane, the catalog, the statuses (built 2026-09-12).** `test
fed` grows `a key alone gets the record with no cookie`, `the address
moves with no new epoch` (re-sign the doc with a dead seed for one box;
the wire must form anyway from the card) and `a new epoch reaches the
directory`; `tests/it/fed_boot.rs` gains `a_boot_leaves_the_epoch_alone`.
The door's two costs are paid here too: `Directory::index` pages an
in-memory `Shelf` (seeded at open, kept by every accepted PUT) instead of
`read_dir`-and-parse per request, and every `/f/` route wears the per-IP
governor (`tower_governor` joins `talebox`'s manifest; the router is
served with connect info, and `directory::tests` gives each question its
own address). **Run status, 2026-09-12:** `test fed` was green through M1
and both directory checks, then stopped by hand at the address-moves
check's setup assertion (`south heard north's reach card`); the
move/restore legs and the later walkthroughs are owed a full run, and the
dated `docs/matrix.md` row lands with that run.
`test matrix` (25/25), `agent guards` and `agent nginx` are green for
this touch. `docs/testing.md` gets the directory row;
`docs/promises.toml` gains the W8 covers; `docs/family.md`'s status line
and Acceptance 1–4/7 state what is actually true; `docs/timeline.md` §2
loses what this covers; this doc's status line flips. *Gate*: `test fed`
(the one owed), `test matrix`, `agent check`, `agent fmt`. *Write set*:
`scripts/fed.nu`, `scripts/test.nu`,
`slepau/talebox/src/directory.rs` (the `Shelf` and the governor),
`slepau/talebox/Cargo.toml`, `slepau/talebox/tests/it/fed_boot.rs`,
`docs/testing.md`, `docs/matrix.md`, `docs/promises.toml`,
`docs/family.md`, `docs/timeline.md`, `docs/family_directory.md`.

## Contradictions found

- **`docs/family.md`'s spoken name cannot be the lookup key.** Two quints
  cannot verify a signature, so a directory keyed by the name could serve
  a stranger's record as the family's — the one lie the design forbids.
  The path key is the full 64-hex root; the name is display-only. Pinned
  by W1's `a_short_spoken_name_is_not_a_lookup_key`.
- **The invite is a half-migration in the tree today** (five-field writer,
  three-field reader, `at` *and* `addrs` on the wire).
  `best_practices.md` §2 calls half-migrated the expensive state; W5 is
  the one cut that ends it.
- **`docs/replication.md:173` was not what the code did — resolved by W6
  (2026-09-11).** Invites are pending facts now: redeeming sets a claim,
  idempotent by username or box key, and no single-use race remains. The
  live leg is a separate, named gap — see the entries below.
- **A savefile-era roster was rows, not facts, and the live receiver eats
  rows (fixed by W6).** Auth's first boot imported the roster into the
  spine without minting a creation fact, so the first `absorb_facts` on
  the founder's own box rebuilt the in-memory DB from a fold that lacked
  it — blanking the admin who had just minted the link. W6 gives every
  imported row its fact (`spine.rs::import_ops`, pinned by
  `an_imported_savefile_folds_from_its_own_log`).
- **C3's trim and the joiner — half fixed 2026-09-11, half named.** The
  first spelling read a member box with nothing live as "no peers" and let
  its first seal drop every fact behind the checkpoint, so the union lane
  had nothing to hand a joiner and the box's own receiver rebuilt a blank
  founder. The floor now withholds on silence (`live_floor` answers `None`
  only with no record in force), which makes the W6 lane cell green. **The
  residual is named, not hidden:** a box that *did* trim with a proven
  floor still cannot serve a later joiner the prefix, and its own fold
  reads the live log only — the fix is the snapshot road, which
  **landed 2026-09-11** (`572234b4`: `Fold::fold_over`, the durable
  one-row `BASE`, the `Sealer` installing it before the trim,
  `a_trim_without_a_base_drops_nothing`, matrix `trim_keeps_the_fold`).
  The residual is kurji's own missing `fold_over`, so a kurji log is
  never trimmed — a named disk cost.
- **`family_client.md`'s `family_name` had no producer** when this was
  written, and W2's listing needs it. **Resolved 2026-09-11:** F0 landed
  `client::record::family_name`, and W2's index and `doc show` consume it;
  the bytes were ratified here and nothing re-derives them.
- **The client plan asks whether a box answers `/f/<key>` itself.** Yes —
  from the record in force, for its own root only. That settles F3's
  first-contact repair: it stays HTTP, not the socket plane.
- **`config/routes.toml`'s node keys are hand-listed twice** — `front_host`
  in `scripts/nginx.nu` and the `node_route` calls in `build.rs`; adding
  `directory` means editing both, and that repetition predates this plan.
- **Camping item 1's literal reading** ("never met the family" + "only a
  key" + "no WAN") is undialable; `family_client.md` records the same.
  The answer is the invite's `at?`, a cached record, or a LAN-reachable
  directory, and the boot screen says which it has.

## Open questions

- **The project's default directory URL** (`https://talebox.dev`, assumed
  from `config/routes.toml`'s TLS path) is a deployment fact, not a repo
  one. If the host differs, only the client's compiled default list and
  the deployment config change.
- **Should `GET /f/<key>` return the cards too**, one round trip instead
  of the `/at` sibling? Chosen: a sibling, so the record stays
  byte-identical to `fed/doc.json`. Revisit if the second GET is a real
  cost.
- **Card age.** `secs` is self-reported and nothing expires a card; the
  consult rule (only when every seed fails, only for a key the record
  names) is what bounds the damage. Whether a card older than N days
  should be ignored is deliberately open — wall clocks are the reason
  (`docs/replication.md`, Honesty).
- **W6's live leg** was expected to wait on the cutover receiver; the
  receiver landed (C2), but the leg was blocked one layer down, by C3's
  floor rule. Fixed 2026-09-11: a member box with nothing live withholds,
  and the lane cell runs. The snapshot road (a sealed box handing a
  joiner its prefix from the checkpoint base, or the joiner bootstrapping
  from a head) remains the named work for trims with a *proven* floor.
