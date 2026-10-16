# Talebox federation plan

> **Status: chapters 1–3 built** ([the family](family.md),
> [replication](replication.md)); the mesh that grew out
> of them is [talebox_implementation.md](talebox_implementation.md). Of
> the onboardings (item 12) tavla, lanli and progra live in `slepau/` and
> dacru in `dacru/` today. The promises are enforced by
> `docs/promises.toml`; notifications (promise 16) are built since
> 2026-09-07, with only the phone legs pending. This is the vision and the
> vocabulary, kept as written.
>
> **One vocabulary change since writing:** a dataset is no longer
> `prefix/service` owned by the node its prefix names. [The
> family](family.md) made names **bare** and ownership the record's
> `write`, and the clean strip refuses a `<prefix>/<service>` name
> (the clean-install rule; `pool/src/head.rs`'s `Heads::check_name`). The
> record's own tables moved with it:
> `[nodes.x]` is `[boxes.x]` with `key`, `at`, `share`, `root`, `blind`,
> `mobile` and `pin = ["dataset"]`, `[policy.default]` is
> `[dataset_defaults]`, and `copies`/`spread`/`keep` are `blobs`/`facts`/
> `history` (`docs/doc_format.toml`; the full mapping is family.md's "What
> each old field became").
>
> **What a node carries since writing (swept 2026-09-26 at c79826f0):** the
> artifact is still one binary, but not the whole stack —
> `slepau/talebox/src/serve.rs`'s table is the witness (auth, chunk, kurji,
> tavla and vreji always; `samn`, `zarci`, `lanli` and `progra` behind
> cargo features, and `build node` carries neither samn nor zarci —
> `config/routes.toml` marks both optional, `scripts/build.nu`'s
> `NODE_FEATURES`). The sections below stay as written.

Where slepau is going: from one box behind nginx to a small federation of
family-owned nodes. The founding itch stays the priority: *make a note on your
phone, anywhere, synced to your devices, without Google* — federation second.
A family's digital estate: always-on boxes the household owns, federated across
homes, that durably keep the family's story and serve it back anywhere as apps,
as files, or through an AI that knows it, with none of it rented.

## The promises

The contract, collected. Each promise names the machinery that keeps
it and the walkthrough that tests it. Revisions may weaken a promise —
but only here, out loud, never silently in a mechanism section.

1. **The itch.** A note made on your phone, anywhere, lands home and syncs
   everywhere — no Google.
2. **Nothing durable-acked is ever lost.** Disconnection costs at most a visible
   conflict copy (journals; walkthroughs 3–5).
3. **Durability is chosen, then enforced by math.** Lose any K−1 holders of a blob
   and nothing is gone; the pool heals itself (storage plane; walkthrough 1).
4. **Every remote byte is sealed.** A keyless holder verifies everything and
   reads nothing (storage plane).
5. **Custody is key possession, chosen at invite time** — and said out loud: a
   member node can read everything (custody).
6. **No machine merges your words.** Conflicts return as named copies in an
   inbox a human empties (journals).
7. **Partition never blocks authorship.** Your writes land on your own LAN; only
   re-homing trades that away, visibly (write plane; walkthrough 3).
8. **Identity outlives its box.** Sessions survive auth's death up to their
   TTL, which is also the recovery deadline (walkthrough 2).
9. **Leaving is trivial, forever.** Materialized exports are plain files,
   sealed ones verify keyless, and drills prove restores (export).
10. **The system updates itself** — readers first, auto-rollback on
    crash-loop, old code never reads data from the future (releases).
11. **One install, one login, every slepau** — one URL scheme that resolves
    at any node (the app; universal links).
12. **Offline never lies.** Pending wears the grey check, staleness is badged,
    and the guest door promises nothing it can't keep (offline honesty).
13. **Joining is rare and heavy; logging in is routine and light.** ≤10 ceremonies
    ever; the root household is the help desk (ceremonies and operations).
14. **Two things in two places rebuild everything.** Sealed export +
    passphrase reconstruct the estate on blank hardware (custody).
15. **Safety is one screen; currency is one query** (the front door; the
    wire).
16. **The carrier learns when, never what** — and the lock screen stays
    quiet: notifications are few and chosen (notifications).
17. **Revocation is honest.** Live sockets drop on the wire's word; a stolen
    token dies at its TTL (custody).
18. **A family is a key, and a key is enough.** Found by its name, dialable when
    it moves, joined by a paste (discovery; `docs/family_directory.md`,
    `docs/family_client.md`).


## The shape

Three sentences carry the design:

- **Mutability is owned by people.** One writing node per dataset, chosen by a human
  and recorded in a signed file; nodes own what they mint.
- **Immutability is owned by the pool.** Durable data becomes compressed, deduplicated,
  self-verifying ciphertext, placed by math and healed by a dumb loop; any K−1 boxes can
  burn.
- **Disconnection is owned by journals.** Any device may write offline on provisional
  "sticky notes" that replay at the owner; what no longer fits returns as a conflict
  copy — never a machine merge.

Transparent placement is safe *only* for immutable ciphertext; placement of mutable
state is leader election — consensus, the door that stays shut. The vocabulary
(`docs/family.md` §The words has the current spelling):

- **doc** — the signed TOML placement file (the *record*) and its CA.
- **epoch** — doc version counter; higher wins, lower refused.
- **dataset** — the unit of ownership: a service's data, one pen.
- **owner** — the node that serializes a dataset's writes: the pen.
- **head** — a signed record naming a dataset's latest sealed snapshot.
- **pool** — the encrypted, deduplicated, content-addressed blob store.
- **seal** — compress, encrypt, address: a blob that verifies anywhere.
- **K** — copies policy demands; K-durable = that many counting nodes.
- **journal** — a device-local outbox, cleared on durable-ack.
- **conflict copy** — a replayed write whose base moved, returned unmerged.

## The slepau

Each service, and the dataset it maps (bare names since the vocabulary
change); the roadmap's remains are `docs/timeline.md` §2.

**auth** holds the one global dataset (identities, tokens, admin UI), root-owned.
**chunk** (notes/documents, diff collaboration — the heaviest journal user) and
**kurji** (photos/files, dedup, conversion planning) hold per household.
**samn** and **vreji** hold per node — samn is the sensor/radio HQ, and its
**ownership is physical: it follows the antenna**; vreji is the log, append-only,
carrying `fed/*`. **lasna** is reachability only, and **zarci** a shop's catalog
(mutable) and orders (events).

`login`, `talebox` and `emojis` are web-only clients, never owners; `tavla`,
`dacru`, `lanli` and `progra` are the onboardings, profiled below. A project is a
service (owns datasets) or a client (never owns, never merges) — nothing in
between.

## Write plane — one pen per dataset

A **dataset** is the unit of ownership and of a pen: exactly one node
serializes its writes, chosen by a human and recorded in the signed doc.
Default rule — *nodes own what they mint*; the doc lists only exceptions. A
node's name is a proquint, so an ID is a closed grammar: first quint in the
doc → route.

- **Partition degrades sharing, never authorship.** Writes land on your household's box
  over your own LAN; a cut affects only *foreign* data, which stays readable from pool
  copies held locally.
- **One routing rule, total.** ID prefix → owner address from the doc. Media blobs
  **redirect (307) to a member holder, never proxy** — serving means *unsealing*,
  and clients are token-only: durability placement counts every holder; serving
  placement counts keys.
- **One binary, the whole stack.** Services, web assets, pool, wire and updater ship
  as one role-less artifact; the doc is its entire role config. A node that is not a
  dataset's owner: **serve reads, refuse writes** — one `common` middleware on sockets
  and axum layers. Failover and checkout are doc flips, not deployments.
- **auth proves the rule**: one global dataset owned by the root household's box,
  because identity is federation-wide. Verification is local everywhere, so auth down
  degrades only mints, never sessions; tokens mint with `secret.k` at the root, verify
  with `public.k` anywhere — and views union across datasets, served by whichever node
  a user hits.

**Epoch fencing.** A node reading a doc where it no longer owns a dataset stops
accepting writes at once, and every node refuses a doc below its highest-seen epoch —
without that byte the control plane has a replay attack.

**Flips happen only while connected — or over a corpse.** Fencing works by *delivering*
the new doc, so the CLI refuses a checkout it cannot deliver; the override is a human
attesting death (`--dead`); a merely sleeping corpse is walkthrough 4's business.

## Storage plane — the pool

One primitive under everything durable: an encrypted, compressed, content-addressed
pool of immutable blobs, spread across nodes automatically — backup, replication,
vaulting and sneakernet are one thing.

- **Seal pipeline.** `zstd → AEAD (XChaCha20-Poly1305)`, nonce derived from
  `keyed-blake3(family_key, plaintext)`, **address = `blake3(ciphertext)`**: dedup
  survives sealing, confirmation attacks die, a *keyless* holder verifies every byte.
- **Heads.** A small signed record `(manifest addr, seq)` over chunked snapshots, and
  each node refuses a lower `seq`: a stale or malicious holder can *delay* a dataset,
  never rewind it.
- **Placement is math, not config.** Weighted rendezvous hashing over the doc's
  nodes — no coordinator, a doc change moving ~1/N of the blobs. Policy is the doc's:
  `facts`/`blobs` are `everywhere` or a number, `write` names the pen (`member`,
  `root`, or box names), `pin` keeps a dataset whole, copies spread across
  **households**, the fire unit. `mobile` nodes never count — **pins hold, never
  count** — or the Pi drives away with the pool still counting its blobs.
- **Scrub and heal.** A loop verifies and copies until policy is met; **lazy repair is
  never the mechanism** — loss accumulates on the data nobody requests.
- **Redundancy is a policy word.** A copy count is the only implemented value. Said
  loudly: at two households the default puts one copy in each house, so a fire leaves
  one copy and no second household to heal into; the fixes are a third household or a
  higher count.
- **GC.** Mark from all heads, sweep unreferenced blobs after a grace window, retention
  per the doc. Dedup makes references cross households, so **sweep is gated on
  freshness** — deletion runs only while every owner's head is younger than the window —
  and a dedup hit is a claim, not a shortcut.
- **Pins are reachability closures** — heads plus everything reachable, never trusted for
  K.

### Data classes

| Class | Examples | Fate |
|---|---|---|
| Immutable precious blobs | media originals, git objects, sealed snapshots & series segments | the pool |
| Tiny single-writer mutable | each service's DB graph, git refs | owner's RAM → sealed snapshot + signed head |
| Append-only series | vreji, samn history, zarci inventory/order events | sealed segments post-compaction (`sonnerie::compact_service`); union view at readers |
| Releases | node binary per arch (web dist embedded) + app bundles | pool blobs + root-signed channel heads; readers-first |
| Multi-writer mutable | **empty by design** | would need Raft/CRDT — |

The empty row is the load-bearing wall: everything above it is trivially
replicable or owned by one pen.

### Adoption path

On a single node the pool is a better `backup_service`: encrypted, deduplicated,
verified, GC'd backups on its own disk — today's 2-hourly trigger
(`common/src/init/backup.rs`) plus a debounced seal-on-save. A pool of one can't satisfy
a household spread: it holds what it can, shows the shortfall as amber on the safety
screen, and heals when a second household joins. Sneakernet seeding is `export` to a
disk, `import` backwards; under replication: `docs/replication.md` §The pool under
replication.

## Journals — conflicts are for humans

Three postures exist toward concurrent edits; the plan picks deliberately: prevent
(move the pen — optional), **surface** (journal + conflict copies — **the default,
everywhere**), hide (CRDTs — refused: silent merges betray custody).

The **stage** is the surface posture as a role any device can play: accept writes
for an unreachable owner, journal them durably (op-id + base-version), serve an
optimistic local view — canonical-as-of-last-sync plus the journal, badged pending
(the grey check) — then replay FIFO: fast-forward when the base still matches,
**conflict copy** when it doesn't (`My Note (babab-dabab).md`). A stage never
publishes heads, never merges, never claims ownership.

1. **Op-ids.** A random proquint per queued write, deduped by a ring inside the
   owner's DB, so retries after ambiguous failures cannot duplicate.
2. **Client-minted IDs.** Offline creates mint locally and the owner validates
   at replay (a collision re-mints) — creates are conflict-free.
3. **Durable-ack.** An entry clears when the write is K-durable, not merely
   owner-acked.
4. **Immutability is stage-proof**: an offline photo's sealed address is the same no
   matter who held it first.
5. **Replay coalesces per resource**: a summer of edits to one note replays as one net
   diff, at most one conflict copy per resource per reunion, with FIFO order *across*
   resources.

Granularity honesty: detection is per-resource base-version, so chunk gets the coarsest
treatment. One Rust crate serves the app's Tauri core, dacru's mount, shared stages and a
**demoted ex-owner** replaying its divergent tail — all draining to one serializer per
dataset: no vector clocks, no reconciliation.

## The wire — four messages, one connection

One persistent authenticated connection per peer pair (node keys from the doc),
carrying four message types — four protocols' worth:

| Message | Carries | Replaces |
|---|---|---|
| `Doc` | new placement doc, pushed on signing | polling; fencing latency → ~instant |
| `Beacon` | epoch + build + liveness + scrub stats | peer-down detection, status, update waves |
| `Head` | dataset head updates | snapshot-shipping transport |
| `Ping` | cross-node `ResourceMessage` fanout (`users`, `close_for_users`, `wake`) | a broker |

Pings are **terminal** (hop count 1) and loss-tolerant; flips reuse `close_for_users` to
drop client sockets, a turn in flight sets `wake` to keep the far box's pusher quiet,
and blobs stay off the wire, pulled over HTTP with 307 semantics.
Observability rides the cheapest data class: a `fed/*` vreji record per sync, fence and
scrub, read by `talebox status`, and shipping **with the first replica**, not last. Under
replication: `docs/family.md`.

## Custody — key distribution

Readability is key possession, so custody tiers are literally key tiers, chosen
by a human at invite time:

- **Blind holder** — doc + root pubkey: holds, verifies and serves ciphertext, reads
  nothing (the cousin's house).
- **Member node** — + the family key: materializes datasets, serves reads, stands by.
- **Root** — + `secret.k`: mints identities, signs docs; one household.

**Membership is one trust boundary, said out loud**: one family key seals the pool, so a
member node can materialize *everything* — privacy between member households is app-layer,
never custody-layer, and the semi-trusted relative gets **two federations, mutual blind
holding**. Per-household sealing keys are a triggered deferral, and revocation latency is
the token TTL. Escrow and the blank-hardware rebuild are `docs/talebox_recovery.md`.

## Everyday UX — what the family lives in

- **The front door.** The `talebox` app grows into the launcher: apps, family, search,
  and the screen answering *"is the family's data safe?"* — green/amber/red per dataset
  from the `fed/*` records (K-health, head age, disk, epoch, build skew, conflicts) —
  with a **conflicts inbox** listing copies awaiting a human, in-place *and* in-inbox,
  because copies that only sit beside their originals rot unseen.
- **Universal links — one scheme, any node.** `/x/tuvok-babab-dabab` resolves at any node,
  or is an honest 404; a blob 307 to a member holder is the only redirect left — "the ID
  is the route."
- **Names — the doc is the CA.** The app trusts node *keys*, not WebPKI, and reaches
  home through lasna when away; a family needs zero public DNS, because addresses are
  strings in a signed doc, delivered by possession. Browsers are the exception: the
  guest door and first contact need one public name with a real certificate.
- **Offline honesty — the grey check.** One `web/common` header widget in every app:
  connection state, pending-write count, sync progress.

### The app — one install, every slepau

**Tauri 2, committed**: the Svelte SPAs stay the single UI codebase, on the *system*
webview — the journal is built once.

- **One app, not nine**: the front door is its home screen, every slepau a view inside —
  single install, single login, single journal.
- **The client core is server code**: the same Rust crates nodes run (journal, socket,
  resolver, read cache), with real files and fsync; custody at the edge is token-tier,
  in the OS keystore.
- **Distribution, honestly**: Android from the family's own signed APK, desktop from the
  same pool heads as nodes, iOS from the store — pinning *your* nodes, phoning home to
  nobody.

The browser stays the **guest door**: online-first, no durability promises.

## Notifications — the attention budget

Custody includes the family's attention: short, quiet, red only when it must be —
content composed locally, the carrier learning nothing.

| Event | Source | Default audience |
|---|---|---|
| Conflict copy created | journal replay | the authors involved — the one notification that must not be muted; unresolved copies rot |
| Shared with you | sharing / public tier | the recipient |
| Node awaiting approval | join ceremony | root admins — nobody stares at a first-boot spinner |
| Safety amber 3+ days, or any red | `fed/*` records | root admins — the family sees the green screen, not the pager |
| Update applied / rolled back | release channel | admins |
| Restore drill due | retention, yearly | root admins — a backup never restored is a hope |

## Ceremonies and operations — what the admin visits

### First boot — a ceremony, once

The binary is role-less and the doc is its only config, so first boot asks
exactly one question:

```
$ talebox
No pool found on this machine.  [c]reate a new pool, or [j]oin one?
c → root key minted, passphrase generated, escrow sealed as pool object #0,
    epoch 1 signed.
j → paste invite → doc verified against the pinned root → a root admin clicks:
    approved as blind holder, epoch+1 signed, keys delivered.
```

The invite is possession of a small signed file, bootstrap edition: root-key fingerprint
+ one live address + a single-use enrollment secret + the newcomer's tier. The click that
approves a join *is* the doc signature, and the first binary arrives once — from
talebox.dev or a relative's node — every one after it from your release channel.

**Joining is a ceremony (≤10 times ever); logging in is routine** — one account
everywhere, sessions revocable, password reset at the help desk. The join's tiers are
`docs/family.md`; the escrow ceremony is `docs/talebox_recovery.md`.

### Export — the exit hatch is a feature

Everything durable is heads + content-addressed blobs, so backup-to-a-file is
mark-and-pack: `talebox export` (sealed by default; one dataset, or point-in-time) with
`talebox verify` — self-verifying with no keys, incremental, `import` the same code
backwards — and `--decrypt` materializing ordinary files, because the guarantee deserves
its name: **your data must remain readable with no talebox binary left in the world.**
Bulk import is a folder drop — the Takeout migration shipped as `dacru takeout <dir>` —
and `talebox drill` materializes onto a spare disk yearly. A cut across datasets is
per-dataset consistent, never transactional — accepted.

### Releases — the system updates itself

A release is a dataset like any other: the node binary per arch (web dist embedded)
plus the app bundles, sealed into the pool with a root-signed head per channel and
installed by the pool client the node already runs, with auto-rollback on a crash-loop
and fleet rollback by pointing the head back. Ordering is **readers-first,
writers-last, self-scheduled**, format versions riding the heads; the mechanism is
`docs/talebox_release.md`.

## Failure walkthroughs

1. **Any disk dies.** The pool heals to K from surviving holders on its own. If the node
   owned datasets: a human flips owners (epoch+1, the attested-dead flip `--dead`) and
   the standby — already running, already holding — materializes heads and serves.
   Lost: nothing durable-acked.
2. **Auth node dies.** Every session keeps working everywhere (verification is local) up
   to its token's TTL — days, which is also the clock on the recovery ceremony. No fresh
   logins or password changes until a human decrypts the root escrow on new hardware,
   materializes `auth` from the pool, signs epoch+1.
3. **Inter-household link drops.** Authorship is untouched — each side writes its
   own prefixes on its own LAN. Foreign *shared* data: reads served from locally held
   pool copies and last heads; writes stage and drain on reconnect, conflict copies
   at worst. No split brain, only staleness.
4. **Dead owner returns after failover.** Sees the higher epoch, fences, demotes —
   then *becomes a stage*: its divergent tail replays as a journal against the new
   owner. Fast-forward or conflict copies. Nothing silent is lost.
5. **The camping trip** (worked example, and the design's acid test). Before: pin
   `tuvok/chunk` with media closure onto the Pi — a placement line, no ceremony. At
   the campsite: the Pi is a shared stage + pinned holder; phones' tokens verify
   against it offline; campers see each other's new notes (client-minted IDs
   serialize at the Pi's journal); the packing list works, while editing *home-owned
   history* is provisional, badged, replayed later. Return: journals drain —
   replication catch-up, not reconciliation. For a summer at the cabin: `talebox
   checkout tuvok/chunk --to ridif` while still connected, and back again — the
   prevent posture, elected knowingly.

## What this refuses to provide

No consensus anywhere. No automatic movement of *authority* (scrub moves bytes, never
pens). No multi-writer datasets. No machine merges. No cross-node transactions. No
zero-RPO (the bound is durable-ack + head cadence). No discovery protocols. No proxying
blobs. No instant revocation — live sockets close on the wire's word, everything else
dies at token TTL; a revocation list needs a broker this design doesn't have. No
erasure coding *yet*: `parity:k+m` unlocks at ≥3 households, the policy word reserved
so it can't sneak in earlier; per-household sealing keys are the same deferral.

## How other projects fold in

Inference (LLM/image backends) is not a placement concern: tavla and lanli send requests
to a configured URL — at a household box it fits the ethos, at a cloud API it reintroduces
the landlord. Watched, not architected.

### tavla — LLM chat and tool layer

First onboarding; the named test of the service skeleton. Conversations = per-household
single-writer datasets; generated images are *not* derivable (same prompt ≠ same image), so
they live in kurji keyed by node-prefixed id — the first cross-service closure that pins
and exports must follow. `execute` is a remote shell: tools become claims-gated
capabilities, `execute` admin-only or nobody.

### dacru — filesystem mount

A client, forever: the client core promoted to the OS. FUSE mount, title-based paths with
proquint suffix only on clash, rename = title edit; pins here are read caches limited to
the token's rights — never pool holders, never in the doc. Writes: save → diff → journal →
owner; conflicts → copies beside the file.

### lanli — AI metadata/tags over everything

A service owning derivable annotation datasets (tags, embeddings, OCR) keyed by
node-prefixed resource ids. Never writes into other services' DBs; relaxed pool policy
(recomputable at inference cost). Needs the broad read-only service account and change
notifications — the wire's first fanout customer (interim: view polling), consuming the
same terminal pings apps do, so if that shape can't carry its needs the fix is the ping's
shape, never a broker. Custody: a read-everything key runs on root-household nodes only.

### progra — code hosting and UI

The pool's poster child — git's model *is* refs + objects: objects are content-addressed
immutable blobs, **refs are heads. Pushes serialize at the owner.** Public repos ride the
public read tier (talebox can host slepau itself).

## One-sentence version

One file decides, one key proves, one wire carries, one pool keeps: mutability
is owned by people (one pen per dataset), immutability by the pool (sealed,
spread, healed by math), and disconnection by journals (sticky notes that
replay, with conflicts returned to humans as copies — never merged, never
lost).
