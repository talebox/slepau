# The directory — a key, and every way to reach it

> **Status: built — W1–W8 landed 2026-09-11/12 (swept 2026-09-26 at
> `c79826f0`). This is the record of the directory's surface: `GET`/`PUT
> /f/<key>`, listing and the publisher, reach cards, address-less invites,
> relays, and the server-side prerequisites of multi-family.** Run status is
> `docs/testing.md`'s two-node row. `docs/family.md` ("Finding a family",
> "Honesty") is the design of record; `docs/replication.md` ("Identity under
> replication") owns invites' authority; `docs/doc_format.toml` wins on any
> field; and `docs/family_client.md` owns the client half — "The interface
> with `docs/family_client.md`" is the seam.

The surface is public files plus one pure fence: the record routes, opt-in
listing, reach cards, invites, relays, and the prerequisites for a box that
could serve a second family. The client's cache and boot are
`docs/family_client.md`'s.

## The shape

### The endpoint

**`slepau/talebox/src/directory.rs`, a node route like `blob.rs`/`union.rs`/
`release.rs` — not a new slepau.** Its store is not a dataset and never
replicates by union, so every box answers `/f/` for free and a
directory-only deployment is `TALEBOX_FIRST_BOOT=0` plus a folder.

| route | who | answer |
|---|---|---|
| `GET /f/{key}` | public | the newest `SignedDoc` JSON it holds for the 32-byte root key `{key}`; `404` when it holds none |
| `PUT /f/{key}` | public, self-verifying | `200` accepted, `409` + the held record in the body, `400` malformed |
| `GET /f/` | public | the listing index (`listing = true` only), paged |
| `GET /f/{key}/at` | public | the reach cards it holds for that family, newest first |
| `PUT /f/{key}/at` | public, self-verifying | a box's signed card, only for a box the held record names |

- **`{key}` is the full root public key, 64 lowercase hex** — the spelling
  `decode_root`, the invite and `family_client.md`'s `Directory` source use.
  The spoken name is display-only: two quints cannot verify a signature, so
  a short name is a `400` that says so.
- **GET is public because the record is public and self-verifying**, and
  **when the asked key is the root of the record in force on this box,
  `Fed::signed()` answers even if the store has never seen it** — every box
  is a directory for its own family.
- **PUT verifies the record against the key in the path**
  (`SignedDoc::verify(&key)`), never against anything the sender says, and
  caps the body at `WIRE_MAX_BYTES`. The fence is `succession`: a strictly
  higher epoch replaces; equal epoch and byte-identical is a no-op `200`;
  equal epoch whose digest wins the tiebreak (the lower digest) replaces;
  anything else is `409` **with the held record as the body**. A body that
  does not verify is `400`.
- **It can withhold, never forge.** No signing key is held; its worst lie is
  an old record or none, both repaired by first contact. It never dials,
  fetches or forwards.
- **Storage**: `<data_dir>/directory/<hex>.json`, `common::init::write_atomic`'s
  tmp-then-rename (fsynced), cards
  under `directory/<hex>.at/<box>.json`; `TALEBOX_DIRECTORY_FOLDER` moves it,
  `TALEBOX_DIRECTORY=0` turns the routes off, `TALEBOX_DIRECTORY_MAX` caps
  families (default 10 000) with a `507` rather than a silent eviction. Every
  `/f/` route sits behind the per-IP governor: one cell every 2 s, a burst of
  5, `common::client_ip::ClientIpKey`, `RATE_LIMIT_FACTOR` for lanes.

### Listing is opt-in

- **The record gains `listing = false`**, top-level and root-signed.
  Additive: `format` stays 1, `skip_serializing_if` keeps today's bodies
  byte-identical when false, `docs/doc_format.toml` owns the field; only
  whoever may sign a record toggles it (one epoch, one signature), and
  `doc show` gains the line.
- **What is listed**: `{key, name, epoch, updated}` — no addresses, no box
  keys, no policies, no cards; `?after=<hex>` pages it, the page being
  `{families, next}` with `INDEX_PAGE` = 100 over the store's own shelf. A
  record answered only because it is in force was never accepted, so it is
  not listed.
- **`name`'s bytes are settled here**:
  `blake3("talebox-family-name-v1" ‖ root)[..4]` as a `Proquint<u32>` — two
  quints, `losab_badub`; one producer, `client::record::family_name(root)`,
  which the directory consumes. Display-only and colliding by design; the
  index's key is the full hex root.
- **Unlisted is not unpublished**: the record is still held and answered for
  whoever has the key; the admin sentence is `docs/family.md`'s.

### Publication is a task

`TALEBOX_DIRECTORY_PUBLISH` (comma-separated base URLs; unset = no
publishing) spawns a task in `directory.rs` that PUTs the record in force
after every accepted epoch and once at boot — coalesced, `Backoff`ed, never
on the boot path, "once per epoch" pinned by a counted door rather than a
wakeup. It polls `fed/doc.json`, coalesces by digest per directory, and
adopts a `409`'s held record through `Fed::accept`; `talebox doc publish` is
the same call by hand. The same switch starts a second task for this box's
own **reach card** (`Node::reach_card`), PUT at every configured directory's
`/f/<root>/at` — its own cadence, because a record moves on an epoch and a
card moves when a network does, and republished only when the box's own
`at`/relay word changes. A card's `409` is **not** adopted: the held card is
this box's own past word, and taking it would re-point peers at an old
address behind a higher timestamp (docs/family.md, "Reach cards"). The
project runs one default directory
(`https://talebox.dev`, a deployment outside this repo); the client ships
the list as an overridable default.

### Reach cards — `talebox-reach-v1`

- **The type** (`client/src/reach.rs`, shared; `common::reach` re-exports it
  so the app can verify cards with no server in its tree):

  ```rust
  pub struct ReachCard { key: [u8; 32], at: Vec<String>, relay: String, secs: u64 }
  pub struct SignedReach { card: ReachCard, sig: [u8; 64] }
  ```

  The payload is `b"talebox-reach-v1" ‖ len(json) ‖ json`, the same
  domain-and-length shape `SignedDoc` uses, so these bytes can never verify
  as a doc, a head or a wire proof. The signer is a box's node key
  (`K_NODE`); `check()` bounds the card — **≤2 addresses of ≤200 bytes,
  relay ≤200, serialized ≤1 KiB** — at sign and accept time
  (`auth/src/db/node.rs`'s `ADDRS_MAX`/`ADDR_LEN_MAX`).
- **The wire**: one additive `Beacon` field, `reach: Option<SignedReach>`,
  skipped when absent; `Node::beacon()` fills it from `my_addrs()` and the
  relay word, and `fit()` drops head entries first — a bounded card always
  fits with zero heads.
- **The cache** is keyed by the sender's **32-byte key**, never its two-byte
  name (names collide across families): `Node::heard()` stores a card only
  when the handshake proved the sender, the record names that key, the
  signature verifies, and `secs` is newer than what is held. Nothing evicts
  on eviction — the consult reads the record in force, so a key the record
  dropped stops matching. Cards live at `<pool>/fed/reach/<hex key>.json`,
  one `SignedReach` per box, `common::init::write_atomic`'s tmp-then-rename,
  `MAX_CARDS` = 256.
- **The repair rule, exactly**: `dialer` tries every seed address from the
  record first; only when all fail does it try the card's `at`, then its
  `relay`, and `should_dial` counts card addresses the same way, so a pair
  of relayed boxes still picks exactly one dialer. Cards are **addresses to
  dial, never URLs to fetch**; an address change costs **no epoch and no
  root signature**.
- **The directory can carry one too**: `PUT /f/{key}/at` takes a card only
  for a key the held record names (else `409 "publish the record first"`),
  verifies it, keeps the newest per box; `GET /f/{key}/at` hands them back,
  and accepting a newer record drops the cards of boxes it dropped. A box
  publishes its own card here (the publisher task above), and a peer whose
  every seed has failed reads it back (the client's dialer,
  `docs/family_client.md`). This is the road back for a phone that never
  beacons; a known family with no cards answers `[]`, an unknown key `404`.

### Invites — `{root, secret, at?}`

- **One blob, three fields, one spelling.** `root` is the 64-hex root key,
  `secret` the one-time credential, `at?` the address to knock on first —
  one address or a list of them, because a box handing a device its own
  roads writes a list and the node invite writes the single string
  (`app/src-tauri/src/core/family.rs::Spec::parse` takes both). No `id` (the
  minting box finds the link by its secret), no `tier` (the grant is held
  behind the secret), no `addr` (the record's word is `at`). The admin
  screen still *shows* tier, household and expiry, and stops writing them
  into the paste line.
- **The link is the other spelling of the same thing**: the box's pair link
  `https://<box>/pair?r=<64-hex>&a=<address>`, with one repeatable `a` per
  address (percent-encoded as a query value is fine). It carries no secret
  — it is the road to the box for a device that already has, or is about to
  be given, the family key.
- **It works with no address.** With no `at`, the joiner asks the directory:
  `GET <base>/f/<root>` over the compiled default list plus
  `TALEBOX_DIRECTORY`, verifies as a client would, then posts to the
  record's dialable member boxes in order until one answers — `Pending {
  root, secret, at }` appending whichever door answered, so a reboot
  resumes. With no directory and no address, boot says the honest sentence
  (`family_client.md`'s "I have your key but nowhere to ask for it yet. Ask
  your admin for the invite link, or the box's address.").
- **The ceremony changes shape, not steps**: `first_boot`'s join keeps its
  three printed beats (`Booked. An admin needs to approve you.` / the
  decline line / the timeout line), and a missing `at` is no longer a
  refusal. Any new sentence is written to the tales' voice first.
- **The authority is a fold** (`docs/replication.md`): the invite is a
  pending fact in auth's roster (`facts = "everywhere"`) holding the secret
  hash, kind, target, grant and expiry. Redeeming at any box sets a
  **claim** — the username, or the box's key — merged by `(counter, author)`;
  the same claim twice books one join, a different one is refused because
  the secret already names someone. Expiry is a fact, withdrawal a tombstone,
  and `InviteSet` (kind, user, claims, grant, max_age) keeps its shape — only
  where it writes moved. Witnesses:
  `an_imported_savefile_folds_from_its_own_log`,
  `a_join_posted_at_south_is_approved_at_north`.

### Relays

- A box with no road runs lasna in device mode
  (`LASNA_MODE=device:<relay-host>`, `DEVICE_ID` = its derived name,
  `LOCAL_ADDR` = its own door) and the relay serves it on the wildcard device
  host (`slepau/lasna/src/server.rs`; `relay = { device, client }` in the
  table). `LASNA_RELAY_URL` is the box's public relay base; lasna composes it
  with the device id, `Node::beacon` puts that on the card's `relay`, and the
  dial road takes a card whose only road is its relay.
- For the **record** to point at a NAT'd family the same URL belongs in `at`
  at founding — first boot asks for it when the box knows no door of its own
  (`TALEBOX_ADDR`, or the answer to the question, with the machine's own LAN
  address as the default) — because of `Doc::check`'s one-dialable-box rule:
  *"Someone must be dialable."* A LAN address counts; nothing asks that the
  door be public. Replication removes homing, not NAT. The founding answer is
  not the last word: `at` is a line in the signed record, so a later epoch
  moves it — the keeper's **Where peers dial this box** card on auth's
  settings page (`POST /auth/fed/address`, `docs/auth_super.md` §10) signs
  the new one, and every peer takes it like any other doc.

### Multi-family — the server-side prerequisites

- **One box, one record.** Multi-family is a *client* list of
  `{root, cached record}` (`family_client.md`, "Multi-family"); no box serves
  two families. The server side is key-addressed wherever the client touches
  it: `/f/<hex root>`, sessions verified against the record in force
  (`iss = box`), opaque blob addresses, a family-free `/version`.
- The trap is the card cache: box *names* are two bytes and collide across
  families, so both caches key by the 32-byte key (the client's under
  `families/<hex root>/reach.json`).

## The interface with `docs/family_client.md`

| this record provides (owner) | the client record consumes / owns |
|---|---|
| `GET <base>/f/<hex root>` → the `SignedDoc` JSON `{doc, root, sig}`, byte-identical to `fed/doc.json` | `family::source::Directory`'s GET and its verify/rollback ladder |
| every box answers `/f/<its own root>` from the record in force | first-contact repair through `RecordSource::AtBase` — **yes, boxes answer**, settling that open question |
| `client::reach::{ReachCard, SignedReach}`, verify + bounds, in `client/src/reach.rs` and `pub mod reach` in `client/src/lib.rs` | `client::family::reach`'s cache and rules; the client never signs a card |
| the beacon field and the seed-then-card dial order | the same rule applied to targets (`a_dead_seed_yields_to_the_boxes_own_reach_card`) |
| `client::record::family_name`'s bytes ratified: `blake3("talebox-family-name-v1" ‖ root)[..4]`, two quints | the client implements it; the directory index and `doc show` print it |
| the invite blob `{root, secret, at?}` (one address or a list) and the pair link `…/pair?r=<hex>&a=<address>` + the three-field fixture and JS contract test | the app's first-run parser and `test app` scenarios; `Directory::cards`'s `GET /f/<key>/at`, which the dialer's dead-seed repair runs |
| `TALEBOX_DIRECTORY_PUBLISH` server-side | `TALEBOX_DIRECTORY` and the compiled default list — one spelling each, never shared code |

## Acceptance — what proves it

| item | proof |
|---|---|
| camping 1, key only | `test fed`'s `a key alone gets the record with no cookie` (a plain `GET /f/<root>` at both doors); client half: the client cells + the trip |
| camping 2, any box + stale refused/repaired | `test fed` M1 (both doors, `/x/`) and `south refuses to roll back…`; lane check `the address moves with no new epoch`; the client's `a_stale_record_is_refused_and_repaired_on_contact` |
| camping 9, homecoming | lane check `a new epoch reaches the directory` (publisher); walkthrough 1 (blobs heal); `tests/it/fed_boot.rs::a_boot_leaves_the_epoch_alone` |
| family.md 1 — key only, survives an address change | the camping rows above |
| family.md 2 — card, no new epoch, peers keep dialing | floor A cell `address_moves` + `fed/tests/reach.rs`; lane check `the address moves with no new epoch` |
| family.md 3 — a week-old directory record refused and repaired | `directory::tests`' 409-with-held-record; the client's driver cell; `fed_boot`'s no-resign |
| family.md 4 — one box fences the other within a beacon | `test fed` M1 assertion 2 |
| family.md 7 — `doc show` prints the family and the last sign | `doc.rs`'s `ShowReport`/`last_sign`, `tests/it/doc.rs`; the spoken name and listing line: `show_prints_the_spoken_name_and_the_listing_toggle` |

Promises: discovery is not one of `docs/talebox_plan.md`'s 17, so **promise
18 owns this surface** — *"a family is a key, and a key is enough: it is
found by its name, its boxes stay dialable when they move, and joining costs
a paste, not a server"* — and its `covers` are reconciled in
`docs/promises.toml` (`promises.rs` fails otherwise).

## Contradictions found

- **A spoken name is not a lookup key.** `losab_badub` is display-only:
  two quints cannot verify a signature, so a directory keyed by one could
  lie — `/f/<key>` takes the full root public key, 64 lowercase hex, the
  spelling the invite and the client's `Directory` source use, and the
  caches key by the 32-byte key for the same reason.

## Open questions

- **The project's default directory URL** (`https://talebox.dev`, assumed
  from `config/routes.toml`'s TLS path) is a deployment fact, not a repo
  one.
- **Card age.** `secs` is self-reported and nothing expires a card; the
  consult rule bounds the damage. Whether an old card should be ignored is
  deliberately open — wall clocks are the reason (`docs/replication.md`,
  Honesty).
- **A box does not answer its own card live.** The own-root fallback answers
  its record, but `directory::routes(dir, fed)` has no node key, so a box's
  card answers only once the box has PUT one into its own store. Fold the
  live card in when the signature is allowed to change.
