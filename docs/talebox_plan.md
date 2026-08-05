# Talebox federation plan

Where slepau is going: from one box behind nginx to a small federation of
family-owned nodes — without consensus protocols, external databases, or
giving up the minimalist core. Distilled from a design discussion (2026-08);
grounded in the current codebase throughout.

The founding itch stays the priority: *make a note on your phone, anywhere,
synced to your devices, without Google*. Everything below serves that first,
federation second.

## What talebox is

A family's digital estate: a few always-on boxes the household owns,
federated across homes, that durably keep the family's story — notes,
photos, conversations, code, measurements — and serve it back anywhere as
apps, as files on your machine, or through an AI that knows it, with the
pieces you choose readable by the world, and none of it rented.

Short version: **self-hosted memory for a family — apps, files, and AI over
data you actually own.**

The unifying thread is custody, not microservices: every locked-in decision
below (single writer, root key at home, vault replicas, conflict copies
over merges, no cloud dependencies) is a custody decision first and a
technical one second.

## Assumptions

Everything in this plan follows from these. If one changes, revisit the plan.

1. **Audience is a family** (plus selective public read access), not
   strangers, not planet scale. Federation is a handful of households.
2. **Owning nodes are always on.** Home servers own data. Laptops and phones
   are consumers — they may buffer writes offline (outbox) but never own or
   merge data.
3. **Node count is tiny** (≤10 always-on nodes). Placement is a human
   decision recorded in a table, not an algorithm. "Discovery" is possession
   of a small signed file, not a protocol (no mDNS/DHT/gossip).
4. **Not every node is root.** Root capability (minting identities) stays on
   one machine in the home household. Other nodes verify but cannot mint.
5. **Single writer per dataset, forever.** Multi-writer mutable state is
   designed out, not solved. Chunk's diff collaboration survives because all
   writes serialize at the owning node.
6. **Proquint IDs stay.** Global uniqueness comes from node-prefixing, not
   bigger random IDs and not coordination.
7. **A bounded loss window is acceptable.** Async replication with
   minutes-scale RPO on a node that physically dies beats consensus
   complexity at this scale. Client outboxes retry in-flight writes.
8. **Failover is manual** (an admin promotes a replica). Automation, if
   ever, comes later and only touches the control plane.
9. **Data classes have different value.** Media originals and auth/chunk
   state are precious; conversion caches are disposable; logs are cheap.
10. **Service or client, nothing in between.** Every new project either
    owns data as a service (placement-doc entry, a row in the data-class
    table) or acts as a client (user token, caches, outbox — never owns,
    never merges).

## Why not CockroachDB (or any distributed DB)

- Every service's `db.rs` is an in-memory struct graph (`LockedAtomic<T>`)
  serialized to JSON — adopting distributed SQL means rewriting the heart of
  all services to gain multi-writer semantics assumption 5 already forbids.
- Raft needs 3 replicas for any fault tolerance; with 1–2 always-on nodes it
  gives *worse* availability than primary/backup, and cross-household quorum
  puts 50–150ms inside every write.
- Blobs (the data that actually matters) wouldn't live in it anyway.
- Multi-GB infrastructure under a stack that runs in tens of MB inverts the
  "cheap offline cloud" pitch.

Three ideas are stolen from that world instead: **epoch fencing** (leases
without consensus), **control-/data-plane separation**, **follower reads**.

## Layer 1 — replication, not sharding

Nothing in slepau needs to shard for scale (auth KBs, chunk MBs, media a few
TB — one disk holds it all). "Sharding" decomposes into **placement** (which
node holds what, to use household resources) and **redundancy** (disks die,
photos are irreplaceable).

Replication difficulty follows *write semantics*, not size:

| Class | Data | Mechanism | Conflicts |
|---|---|---|---|
| Append-only | vreji, samn history | delta exchange by timestamp | impossible (union) |
| Immutable blobs | media originals | hash-set diff + pull | impossible |
| Derivable cache | media conversions | **not replicated** — planner rebuilds | n/a |
| Single-writer mutable | chunk, auth, zarci, media metadata | snapshot shipping (v1) | impossible while fenced |
| Multi-writer mutable | **empty by design** | would need Raft/CRDT | — |

### Mechanism A — snapshot shipping (owned state)

Owner pushes its serialized DB to replicas on save (debounced ~60s). This is
`backup_service` with a peer target; recovery already exists
(`init::newest_backup()` boots from the newest valid backup). Promotion =
start the service on the replica. RPO = snapshot cadence.

v2 (only if the loss window bites): op-log shipping. **Ship effects, not
commands** — dispatch mints random proquint IDs, so replaying requests on a
replica is non-deterministic. Log "id X now has state S", never "create".

### Mechanism B — blob pull (media originals)

Originals are immutable, content-hashed (`by_hash`), named by id.
Replica diffs hash sets against the owner, pulls missing originals, verifies.
Conversions never cross the wire — the planner already self-heals missing
files into re-conversion requests. Initial multi-TB seeding: sneakernet a
disk, then delta-sync. Known caveat: the 64-bit content hash is fine between
semi-trusted family nodes, thin against a malicious replica.

### Mechanism C — time-series merge (vreji/samn)

Per key, "send records after T", union at destination. Clock skew makes
interleaving cosmetically imperfect; acceptable for logs. Build last.

### Custody modes

Per-replica setting in the placement doc:

- `serving` — replica can read and serve the data; required to take over.
- `vault` — ciphertext only; pure durability, host can't read it.

Rule of thumb: chunk/auth replicas outside your own household are always
vaults; media is a per-dataset choice.

## Layer 2 — routing and discovery are one signed document

Replication and routing must never disagree about ownership, so both read
the same artifact: the **placement doc**.

```toml
epoch = 47                          # monotonic — the split-brain story

[nodes.tuvok]
addrs = ["wg://10.11.0.1", "https://tuvok.tale.family"]
node_pk = "ed25519:..."             # per-node transport identity
caps = ["public-ingress"]           # placement hints, storage/network only

[nodes.kilim]
addrs = ["wg://10.11.0.2"]
node_pk = "ed25519:..."
caps = ["big-disk"]

[services.chunk]
owner = "tuvok"
replicas = [{ node = "kilim", mode = "vault" }]

[services.media]
owner = "kilim"                     # the big-disk machine
replicas = [{ node = "tuvok", mode = "serving" }]

[services.auth]
owner = "tuvok"                     # K_SECRET lives here and only here
```

- **Signed by the root key.** `gen_key` already generates the Ed25519 pair
  (`K_PUBLIC`/`K_SECRET`); every node verifies the doc with `K_PUBLIC` no
  matter how it arrived (HTTP poll, file copy, USB). The doc is the CA:
  enrollment = add a node's pubkey + bump epoch; eviction = remove it.
- **Epoch fencing.** Every inter-node message carries the sender's epoch;
  a higher one forces a doc refresh. An owner that reads a doc where it is
  no longer owner stops accepting writes immediately. Failover = publish
  epoch+1 with the owner flipped (manual, from the auth admin UI). A
  partitioned-but-alive old owner fences itself on reconnect. Cost: one
  integer comparison.
- **Routing is per-connection, not per-message.** Dispatch stays sync;
  `common/src/socket.rs` is untouched. Whatever terminates the client
  connection (nginx with generated config in v1, a gateway binary later)
  resolves `service → owner → addr` from the doc. Media blobs **redirect
  (307) to the serving node, never proxy** — TBs must not flow through a
  middleman.
- **Tokens go public.** Mint with `K_SECRET` (auth node only), verify with
  `K_PUBLIC` (everywhere) — the `public::verify` call is already written,
  commented out, in `auth/src/validate/mod.rs`. Migration cost: one forced
  re-login. A compromised node can serve what it hosts but cannot mint
  identities. Wrinkle to resolve early: `validate_audience_with(host)` binds
  tokens to a hostname — cross-node redirects need a federation-wide
  audience (or the doc's canonical hostnames in the audience set).
- **IDs get node prefixes.** `tuvok-babab-dabab` = node quint + locally
  unique id. Collision-free by construction (local mint + local check, as
  today), and the ID *is* the route — the routing table is `node → addr`.
  Existing data keeps its IDs under the home node's prefix. Trade-off: IDs
  reveal their home node (a feature at family scale). Migration keeps the
  old prefix as a routing alias; never rewrite IDs.
- **Cross-node invalidation pings.** Forward `ResourceMessage`s to peers
  that serve/replicate the affected dataset over one persistent
  authenticated connection per peer pair. Pings are loss-tolerant (clients
  re-request views), so this is a dumb fanout — no broker.

## Failure walkthroughs

1. **Media node's disk dies.** Serving replica has originals + metadata.
   Publish epoch+1 with ownership flipped; planner rebuilds conversions on
   demand. Lost: uploads in the last sync window; phone outboxes retry.
2. **Auth node dies.** Every existing session keeps working everywhere
   (verification is local). No fresh logins or password changes until
   restore from vault. Graceful degradation.
3. **Inter-household link drops.** Each side serves what it owns; foreign
   resources error clearly; ownership never moves automatically → no split
   brain, only staleness, repaired on reconnect.
4. **Dead owner returns after failover.** Sees the higher epoch, fences,
   demotes to replica. Its divergent tail is the documented loss window
   (v1 discards; a v2 op-log could reconcile).

## What this refuses to provide

No zero-RPO. No automatic failover. No multi-writer datasets. No cross-node
transactions. Each refusal is the door through which consensus and
distributed-DB complexity would re-enter. If auto-failover is ever truly
needed: a third tiebreaker node running a lease protocol over the 2KB
control plane only — the data plane never learns about consensus.

## How other projects fold in

Assumption 10 classified all four newcomers without adding a row to the
write-semantics table — the closest call is dacru, held off by the
conflict-copy policy already committed to.

Inference (LLM/image backends) is **not** a placement concern: tavla and
lanli send requests to a configured URL, like any upstream. Pointed at a
household box it fits the ethos; pointed at a cloud API it quietly
reintroduces the landlord. A config-level choice — watched, not
architected.

### tavla — LLM chat + tool layer (exists, `~/p/tavla`)

First onboarding of an external service; the named test of the service
skeleton. Migrate actix→axum to get auth middleware, socket protocol and
`common` for free. Conversations = single-writer mutable (a folder of
one-line-per-message `.md`, ships as snapshots). Charts = derivable.
Generated images are *not* derivable (same prompt ≠ same image) → store
them in media and reference by node-prefixed id — the first cross-service
composition. Must not slip: the `execute` tool is remote shell — tools
become claims-gated capabilities (chapter 2); `execute` admin-only or
nobody, `nsfw` a claim not a server config.

### dacru — filesystem mount (future)

A client, not a service: the chapter-1 outbox pattern promoted to the OS.
FUSE mount; title-based paths with proquint suffix only on clash
(`My Note (babab-dabab).md`); rename = title edit. Pins are disposable
read caches — never promotable replicas, never in the placement doc.
Writes: file save → diff → owning node; offline → outbox replay; stale
diff → conflict copy. Same spec as the PWA, written once, consumed twice.
Stolen-laptop custody: pins limited to the token's read rights, vault
datasets never pinnable, at-rest protection is the OS's job (FDE).

### lanli — AI metadata/tags over everything (future)

A service owning its own annotations DB (tags, embeddings, OCR,
transcripts) keyed by node-prefixed resource ids, served as
`lanli/tags/{id}`. Never writes into other services' DBs. Its data is
derivable (recomputable at inference cost) → relaxed replication. Needs a
broad read-only **service account** (chapter 2) and change notifications —
lanli is the first real customer of cross-node invalidation fanout, which
therefore stops being "polish, last" (interim: periodic view polling).
Custody: a read-everything service runs on root-household nodes only.

### progra — code hosting + UI (future)

The taxonomy's poster child: git objects = content-addressed immutable
blobs (mechanism B, with real cryptographic hashes), refs = tiny
single-writer mutable state (mechanism A). Pushes from many devices
serialize at the owner — git's own central-remote model, nothing stressed.
Public repos slot into the chapter-2 public tier (talebox can host slepau
itself); best second vertical slice after media.

| Project | Kind | Data classes | Chapter |
|---|---|---|---|
| tavla | service | single-writer + derivable; image blobs → media | onboard in 2, federate in 3 |
| dacru | client | none owned — pins are caches | 1 (shares outbox spec) |
| lanli | service | derivable annotations | 3 (after fanout) |
| progra | service | immutable blobs + tiny single-writer refs | 2 (public tier) / 3 (slice #2) |

## Roadmap

Chapters ship independently; each is a working product.

**Chapter 1 — the itch** (product priority, none of the federation work
blocks it):

1. Reachability: fix lasna per its `TO_FIX.md` (handshake auth, TLS,
   panic) — its honest job is "phone anywhere → home box". WireGuard is an
   acceptable stopgap but a third-party dependency the philosophy resists.
2. Offline capture: chunk as installable PWA — service worker for the app
   shell, IndexedDB outbox for writes, replay on reconnect. Conflict policy:
   a queued diff that no longer applies cleanly becomes a conflict copy
   (the Syncthing answer). No CRDTs; the server stays the single serializer.
   The outbox + conflict-copy spec is written once, shared with dacru.

**Chapter 2 — the family:**

3. Token switch `local → public` (step 1 of federation, useful alone).
4. Public read tier for shared chunks/media (later: progra public repos).
5. Service accounts + claims-gated capabilities — one mechanism, two
   customers: lanli's read-only-everything token, tavla's tool whitelist.

**Chapter 3 — the federation:**

6. Placement doc + epoch + `common::federation` (load, verify,
   `owner_of(service)`) — useful even single-node.
7. Snapshot shipping (extend `backup_service` with push-to-peer + an
   authenticated pull endpoint).
8. Media blob hash-pull + serving replica — the family-photos insurance,
   and the first cross-node vertical slice.
9. Routing off the doc (generate nginx upstreams first; gateway binary only
   if generation chafes).
10. Node-prefixed IDs (also unlocks dacru's stable paths and tavla's
    cross-service media references).
11. Cross-node invalidation fanout — prerequisite for lanli, real-time
    polish for everyone else.
12. Onboardings, in whatever order they're wanted: tavla (skeleton test),
    progra (slice #2), lanli (after 11), dacru (after 10 + lasna).

## One-sentence version

Layer 1 is per-write-semantics replication with a bounded loss window and no
consensus; layer 2 is a root-signed placement document with epoch fencing;
the system stays small because both layers are the same file.
