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
family-owned nodes — without consensus protocols, external databases, or
giving up the minimalist core. Second revision (2026-08): same goals, same
refusals, redesigned after the first draft's three replication mechanisms,
serving/vault modes, and service-level ownership turned out to be special
cases of two simpler planes. Grounded in the current codebase throughout.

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
below (single writer, root key at home, ciphertext everywhere, conflict
copies over merges, no cloud dependencies) is a custody decision first and
a technical one second.

## The promises

The contract, collected. Each promise names the machinery that keeps
it and the walkthrough that tests it. Revisions may weaken a promise —
but only here, out loud, never silently in a mechanism section.

1. **The itch.** A note made on your phone, anywhere, lands home and
   syncs everywhere — no Google. Complete at the end of chapter 1.
2. **Nothing durable-acked is ever lost.** Disconnection costs at most
   a visible conflict copy — never a silent merge, never silent loss
   (journals; walkthroughs 3–5).
3. **Durability is chosen, then enforced by math.** Lose any K−1
   holders of a blob and nothing is gone; the pool heals itself
   (storage plane; walkthrough 1). At two households the default
   survives a fire but not the failure after it — stated in the
   redundancy policy, not in fine print.
4. **Every remote byte is sealed.** A keyless holder verifies
   everything and reads nothing (storage plane).
5. **Custody is key possession, chosen at invite time.** And the
   boundary is stated out loud: a member node can read everything
   (custody).
6. **No machine merges your words.** Conflicts return as named copies
   in an inbox a human empties (journals).
7. **Partition never blocks authorship.** Your writes land on your own
   LAN; only re-homing trades that away, and only as a visible doc
   line (write plane; walkthrough 3).
8. **Identity outlives its box.** Sessions survive auth's death up to
   their TTL; only mints degrade; the TTL doubles as the recovery
   deadline (walkthrough 2).
9. **Leaving is trivial, forever.** Materialized exports are plain
   files; sealed exports verify keyless; "download my data" is a
   right, not an admin favor; drills prove restores (export).
10. **The system updates itself** — readers first, auto-rollback on
    crash-loop, and old code never reads data from the future
    (releases).
11. **One install, one login, every slepau** — and one URL scheme that
    resolves at any node (the app; universal links).
12. **Offline never lies.** Pending wears the grey check; staleness is
    badged; the guest door promises nothing it can't keep (offline
    honesty).
13. **Joining is rare and heavy; logging in is routine and light.**
    ≤10 ceremonies ever; the root household is the family's help desk
    (ceremonies and operations).
14. **Two things in two places rebuild everything.** Sealed export +
    recovery passphrase reconstruct the estate on blank hardware
    (custody).
15. **Safety is one screen; currency is one query** (the front door;
    the wire).
16. **The carrier learns when, never what** — and the lock screen
    stays quiet: notifications are few and chosen (notifications).
17. **Revocation is honest.** Live sockets drop on the wire's word; a
    stolen token dies at its TTL — bounded and visible, never
    pretend-instant (custody).
18. **A family is a key, and a key is enough.** It is found by its name,
    its boxes stay dialable when they move, and joining costs a paste, not
    a server (discovery; `docs/family_directory.md`,
    `docs/family_client.md`).

## A week with talebox

The machinery below, seen from the breakfast table: one ordinary
week, each beat marked with the promises it keeps. John and Anna live
at north — tuvok on a shelf, ridif in a drawer. Anna's parents are
south — kilim, the big disk that holds the photo archive. Bob, John's
cousin, is neither member nor stranger.

**Monday.** John types `talebox` on the new box and answers one
question; root key minted, generated passphrase onto paper, epoch 1 —
a federation of one. Anna taps an invite link, picks a password,
done; the kid joins from the school bus. One login, every slepau, and
nobody types a URL again (13, 11).

**Tuesday.** Anna writes a note on the train, offline — the founding
itch, retired. Grey check on the platform; through lasna it lands
home, and the check fills only when a second copy exists. Until that
moment her phone was, silently, the backup (1, 2, 12).

**Wednesday.** The ISP dies at noon and the house doesn't notice:
notes write at LAN speed, samn keeps logging the greenhouse. The
casualties wear badges — grandma's album goes stale, the day's photos
queue for her big disk — and both right themselves at dusk when the
line returns (7, 12). The neighbor's cloud speakers were bricks till
then.

**Thursday.** John and Anna both edited the grocery list while out.
The second replay no longer fits; it returns as `Groceries
(babab-dabab)` — one quiet notification, two copies side by side,
merged by a human over coffee (6, 16).

**Friday.** Bob pastes an invite; the tier rode inside it — blind
holder — so John's phone buzzes once and he approves from the couch.
Bob's disk fills overnight, rate-limited, with ciphertext he can
never read; the safety screen retires its amber footnote, because a
fire now leaves a copy *and* somewhere to heal it (3, 4, 5). In
September the favor reverses: Bob's own pool, his own key, a corner
of John's shelf.

**Saturday.** Nothing happens; that's the feature. The fleet updated
itself Tuesday night — readers first, a toast, no ceremony. Grandma
reset her password by calling John, not a call center. Every lock
screen stayed dark all week except Thursday's one buzz (10, 13, 16).

**Sunday.** The yearly drill: John materializes the sealed export
that lives in Bob's fire safe onto a spare disk — the passphrase
lives at home — and reads what the family would actually get back.
Two things in two places rebuild everything (9, 14). In July, ridif
goes camping; that story is walkthrough 5. Bad weeks belong to the
walkthroughs — the point of the design is that the good ones are
boring.

## The slepau

What exists today (workspace members, standard `main/ends/db/socket`
layout unless noted) and how each maps onto the federation:

| slepau | job | datasets | federation notes |
|---|---|---|---|
| auth | identities, PASETO v4 tokens, admin UI | `auth` — the one global dataset, owner = root household | KBs |
| chunk | notes/documents, diff collaboration — the founding itch | `X/chunk` per household | the heaviest journal user (the app, later dacru) |
| kurji | photos/files, upload dedup, conversion planner | `X/media` per household — the dataset name did **not** follow the 2026-09-08 rename (`docs/kurji.md` seam 5); it is derived from the DB file's name and moving it would orphan every sealed head | originals → pool; conversions derivable; serving via 307 |
| samn | home sensor/radio network HQ (`samn-common` shared with firmware) | `X/samn` per node | **ownership is physical — it follows the antenna**, never checked out or failed over; history = sealed series segments |
| vreji | activity log over sonnerie, log viewer | `X/vreji` per node | append-only union; also carries the federation's own `fed/*` telemetry |
| lasna | reachability: phone anywhere → home box (tunnel/relay) | none — pure connectivity | runs on `public-ingress` nodes; a client of the doc for addresses, never in it as an owner; chapter-1 fix list in its `TO_FIX.md` |
| zarci | store backend: products, inventory events, orders | `X/zarci` per household running a shop | catalog = tiny single-writer mutable; inventory/orders = append-only events; the public tier's first commercial customer |

Web-only slepau — pure clients riding the release artifact, never
owners: `login` (shared sign-in), `talebox` (the landing app — grows
into the federation's front door and the installed app's home screen),
`emojis` (utility). Four more — tavla, dacru, lanli, progra — were
planned when this was written and are in the tree now (`slepau/tavla`,
`dacru/`, `slepau/lanli`, `slepau/progra`); their profiles are in "How
other projects fold in", and `docs/{dacru,lanli,anchor}.md` are their
own plans.

Two roster notes worth locking in: samn is the proof that some ownership
is *hardware-bound* (the doc records it, but no ceremony can move it away
from the radio); zarci is the proof that the append-only class isn't just
logs (money wants an event ledger + accumulator, which is exactly what
survives replication trivially).

## The shape

Three sentences carry the whole design:

- **Mutability is owned by people.** Every dataset has exactly one writing
  node, chosen by a human, recorded in one signed file. Nodes own what they
  mint.
- **Immutability is owned by the pool.** Everything durable becomes
  compressed, deduplicated, self-verifying ciphertext, placed across nodes
  by math and healed by a dumb loop. Every byte at rest, on every box, is
  sealed — and any K−1 boxes can burn.
- **Disconnection is owned by journals.** Any device can write offline on
  provisional "sticky notes" that replay at the owner when reachable; the
  ones that no longer fit come back as conflict copies for a human — never
  a machine merge.

The write plane is tiny and human. The storage plane is large and
automatic. Journals bridge the two across time. Transparent placement is
safe *only* for immutable ciphertext — transparent placement of mutable
state is leader election, which is consensus, which is the door that stays
shut. That asymmetry is the whole architecture.

The vocabulary, one line each — every term returns with its own section:

- **doc** — the signed TOML placement file: the federation's entire
  config, and its CA.
- **epoch** — the doc's version counter; higher wins, lower is refused.
- **dataset** — `prefix/service` (`tuvok/chunk`); the unit of ownership.
- **owner** — the one node that serializes a dataset's writes: the pen.
- **head** — a tiny signed record naming a dataset's latest sealed
  snapshot in the pool.
- **pool** — the encrypted, deduplicated, content-addressed blob store
  spread across nodes.
- **seal** — compress, encrypt, address: turn bytes into a pool blob
  that verifies itself anywhere.
- **K** — the copy count policy demands (`copies:2` default);
  "K-durable" = that many copies exist on nodes that count.
- **journal** — a device-local outbox of provisional writes, replayed
  at the owner, cleared on durable-ack.
- **stage** — any device that journals writes for an unreachable
  owner; it carries no authority.
- **conflict copy** — a replayed write whose base moved, returned to a
  human as a copy — never merged.
- **fence** — what a demoted node does on seeing a higher epoch: stop
  writing, immediately.
- **ceremony** — a rare human act that signs something: create, join,
  flip, evict, re-key.

## Assumptions

Everything follows from these. If one changes, revisit the plan.

1. **Audience is a family** (plus selective public read access), not
   strangers, not planet scale. Federation is a handful of households.
2. **Write-plane owners are always on.** Storage-plane *holding* is looser:
   a mobile node may hold blobs but never counts toward durability.
   Laptops and phones are clients — they journal writes offline but never
   own or merge data.
3. **Node count is tiny** (≤10). Placement of *authority* is a human
   decision recorded in a signed file; placement of *bytes* is a pure
   function of that file. "Discovery" is possession of a small signed
   artifact (invite, doc), not a protocol — no mDNS/DHT/gossip.
4. **Not every node is root.** Root capability (minting identities,
   signing the doc) stays in the home household. Other nodes verify.
5. **Single writer per dataset, forever.** A dataset is `prefix/service`;
   the node named by the prefix serializes all its writes. Multi-writer
   mutable state is designed out, not solved. Journals buffer writes for
   an unreachable owner but carry no authority.
6. **Proquint IDs stay.** Global uniqueness comes from node-prefixing.
   The prefix names the *serializer*, not the birthplace — IDs may be
   minted offline by clients and validated at replay.
7. **A bounded conflict window is acceptable.** Async replication plus
   journals means a dead node loses nothing durable-acked, and offline
   concurrency surfaces as explicit conflict copies — bounded, visible,
   human-resolved. No zero-RPO, no CRDTs.
8. **Failover is manual** (a human signs a doc flipping an owner).
   Automation, if ever, touches the control plane only.
9. **Data classes have different value.** Originals and DB state are
   precious; conversion caches are derivable and never replicated; logs
   are cheap; releases are root-signed pool tenants like everything else.
10. **Service or client, nothing in between.** Every project either owns
    datasets as a service or acts as a client (token, caches, journal —
    never owns, never merges). One box may play both planes at once:
    storage-plane holder and write-plane client (the camping Pi).

## Why not a distributed database

- **It rewrites every heart.** Each service's `db.rs` is an in-memory
  struct graph (`LockedAtomic<T>`) serialized to JSON — distributed SQL
  means rewriting the core of all services to gain multi-writer
  semantics assumption 5 forbids anyway.
- **Raft subtracts availability at this scale.** It needs 3 replicas
  for any fault tolerance; with 1–2 always-on nodes it gives *worse*
  availability than primary/backup, and cross-household quorum puts
  50–150ms inside every write.
- **Blobs wouldn't live in it anyway.** And blobs are the data that
  actually matters.
- **It inverts the pitch.** Multi-GB infrastructure under a stack that
  runs in tens of MB is the opposite of a "cheap offline cloud".

Ideas stolen instead of adopted wholesale: **epoch fencing** (leases
without consensus), **control-/data-plane separation**, **follower reads**
(all from the consensus world); **rendezvous placement** (Ceph, minus the
cluster daemons — our "cluster map" is a signed TOML file); **refs +
objects** (git); **keyed convergent addressing** (borg/restic); **conflict
copies** (Syncthing); **the outbox** (local-first apps).

## Write plane — one pen per dataset

A **dataset** is `prefix/service`: `tuvok/chunk` is the tuvok household's
notes, `kilim/media` their photos. Default rule: *nodes own what they
mint* — dataset `X/svc` is owned by node `X` unless the doc says
otherwise. The doc records only exceptions and policies, so it stays a
page long. Node names are themselves valid proquints, so a full ID is a
closed grammar: first quint ∈ doc → route; the rest is the local id.

Consequences, in decreasing order of importance:

- **Partition degrades sharing, never authorship.** Your writes land on
  your household's box over your own LAN. A WAN cut affects only *foreign*
  data — and even that stays readable from locally held pool copies.
- **One routing rule, total.** ID prefix → owner addr from the doc.
  Dispatch stays sync; `common/src/socket.rs` is untouched. Whatever
  terminates the client connection (nginx generated from the doc in v1, a
  gateway binary only if generation chafes) resolves it per-connection.
  Media blobs **redirect (307) to a member holder, never proxy** — TBs
  must not flow through a middleman, and serving means *unsealing*:
  clients are token-only, so the client-facing 307 set is the
  member-tier subset of a blob's holders. Durability placement counts
  every holder; serving placement counts keys (custody section).
- **Every node runs the full stack — which is one binary.** Services,
  web assets, pool, wire and updater ship as a single role-less artifact
  tens of MB big; the doc is its entire role config (`owner != me` →
  serve reads, refuse writes via one `common` middleware — `Err(Fenced)`
  on socket messages carrying `value`, same guard as an axum layer).
  Failover and checkout are doc flips, not deployments; RTO ≈ doc
  propagation.
- **auth is the exception that proves the rule**: one global dataset,
  owned by the root household's box, because identity is federation-wide.
  Verification is local everywhere, so auth's owner being down degrades
  only mints (logins, password changes), never sessions.
- **Users get a `home` field** in auth: the node whose prefix their
  fresh IDs carry and where their journals replay by default. Clients
  still mint offline — home is the serializer that validates at replay,
  not the birthplace of the ID.
- **Views union across datasets.** A user's "my notes" is the union over
  datasets they can read, served by whichever node they hit from its local
  + replicated heads. This is the one place chunk's sharing model feels
  the federation; acceptable at family scale, watched.

### The placement doc

```toml
epoch = 48

[nodes.tuvok]
addrs = ["wg://10.11.0.1", "https://tuvok.talebox.dev"]
node_pk = "ed25519:..."
household = "north"
caps = ["public-ingress"]
weight = 4                  # relative disk offered to the pool

[nodes.kilim]
addrs = ["wg://10.11.0.2"]
node_pk = "ed25519:..."
household = "south"
weight = 16

[nodes.ridif]               # the raspberry pi
node_pk = "ed25519:..."
household = "north"
caps = ["mobile"]           # holds blobs, never counts toward K
pin = [{ dataset = "tuvok/chunk", closure = ["media"] }]

# Datasets default to `owner = prefix node`; only exceptions are listed.
[datasets."tuvok/media"]
owner = "kilim"             # the big disk — a paid-for exception, see below

[datasets.auth]
owner = "tuvok"             # the one global dataset; K_SECRET lives here

[policy.default]
redundancy = "copies:2"
spread = "households"       # copies must land in distinct households
keep = "90d,12m"            # snapshot retention: 90 daily, 12 monthly
```

- **Signed by the root key.** `gen_key` already generates the Ed25519 pair
  (`K_PUBLIC`/`K_SECRET`); every node verifies the doc no matter how it
  arrived (wire push, file copy, USB). The doc is the CA: enrollment =
  add a pubkey + bump epoch; eviction = remove it.
- **Epoch fencing.** Every inter-node message carries the sender's epoch;
  a higher one forces a refresh. An owner that reads a doc where it no
  longer owns a dataset stops accepting its writes immediately. Each node
  persists its highest-seen epoch (one tiny file beside the DB) and
  refuses lower docs — without that byte the control plane has a replay
  attack. Cost: one integer comparison.
- **Ownership flips only happen while connected — or over a corpse.**
  Fencing works by *delivering* the new doc to the old owner; a flip
  signed during a partition manufactures the very split brain epochs
  exist to prevent, so the CLI refuses a checkout it cannot deliver.
  The one override is a human attesting death (`--dead`): flipping
  away from a corpse can't split a brain that isn't there, and if the
  corpse was merely sleeping, walkthrough 4 is the net — it fences on
  return and its tail replays as conflict copies, never as a second
  pen. Partition vs. death is a human judgment; the CLI just refuses
  to let it stay implicit.
- **Re-homing has a price, and the doc names it.** `tuvok/media →
  kilim` buys the big disk by spending consequence #1: north's photo
  writes now serialize across the WAN, and stage during a cut. Re-home
  within a household when you can; across households only when disk
  truly beats LAN authorship. That the tradeoff is a deliberate,
  visible doc line — never a default — is the point.
- **Tokens go public.** Mint with `K_SECRET` (auth owner only), verify
  with `K_PUBLIC` everywhere — the `public::verify` call is already
  written, commented out, in `auth/src/validate/mod.rs`. The audience
  becomes `"talebox"`, matching the issuer already minted today —
  `validate_audience_with(host)` binds tokens to hostnames, which would
  break the first cross-node 307 on day one. Migration cost: one forced
  re-login.

## Storage plane — the pool

One primitive under everything durable: an encrypted, compressed,
content-addressed pool of immutable blobs, spread across nodes
automatically. Backup, replication, vaulting, and sneakernet stop being
separate systems — they are the same blobs in different places.

- **Seal pipeline.** `zstd → AEAD (XChaCha20-Poly1305)`, nonce derived
  from `keyed-blake3(family_key, plaintext)`, **address =
  `blake3(ciphertext)`**. Each choice buys one property:
  - deterministic encryption — same plaintext, same key ⇒ same address,
    so dedup survives sealing;
  - keyed nonce derivation — confirmation attacks die for anyone
    without the family key (keyholders can still probe — the threat
    model's floor is the family, accepted);
  - ciphertext addressing — *keyless* nodes verify every byte they hold.

  Replaces the 64-bit `by_hash` proquint as the cross-node integrity
  story (it stays as kurji's local dedup index).
- **Heads.** Per dataset, a tiny signed record `(manifest addr, seq)`
  published by the owner. Mutable state shrinks to this — the owner
  chunks the serialized snapshot (content-defined, so consecutive
  snapshots share every chunk that didn't change), seals the chunks,
  and the head names the manifest listing them. Without chunking,
  snapshot dedup would be ≈ zero and every head cadence would ship the
  whole DB graph across the WAN — this is the one borg/restic idea the
  pool cannot skip. Recovery is `init::newest_backup()` generalized:
  fetch head → fetch manifest → fetch chunks → deserialize → run.
- **Heads get the epoch treatment.** Each node persists a per-dataset
  `seq` high-water beside its epoch byte and refuses lower heads;
  recovery asks every reachable holder and takes the highest verified
  `seq`. Signatures already make forgery impossible — the high-water
  closes the rollback half: a stale or malicious holder can *delay* a
  dataset, never rewind it.
- **Placement is math, not config.** Weighted rendezvous hashing over
  the doc's node list — every node independently computes the same top-K
  holders per blob (weights and `spread` from the doc). No coordinator;
  doc changes move ~1/N of blobs. `mobile` nodes are excluded: **pins
  hold, never count** — otherwise the pool believes blobs are safe and
  then the Pi drives away.
- **Scrub and heal.** A loop enumerates, verifies (blobs self-verify by
  address), and copies until policy is met — with hysteresis ("missing
  for X before repairing", so a reboot doesn't re-replicate TBs) and
  rate-limited drains onto new nodes. Verify-on-read is a fast path;
  **lazy repair is never the mechanism** — silent loss accumulates
  exactly on the data nobody requests, which in a family archive is most
  of it.
- **Redundancy is a policy word, not an architecture.** `copies:K` is the
  only implemented value. `parity:k+m` (Reed–Solomon on the redundancy
  tail, owner keeps a full copy) is a *triggered deferral*: legal only at
  ≥3 households — below that, surviving a house fire mathematically
  forces ≈ mirroring anyway — and implemented only when the archive
  tier's disk bill actually hurts. The pool's contract
  (`ensure_durable(addr, policy)`) doesn't change either way. Said
  loudly, not in a footnote: at two households the default
  (`copies:2` × `spread`) puts one copy in each house, so a fire
  leaves one copy and no second household to heal into — the default
  *survives* the fire, not the failure after it. The fixes are a third
  household or `copies:3`; the safety screen stays amber until one
  happens.
- **GC.** Mark from all heads (each single-writer, so no races), sweep
  unreferenced blobs after a grace window, retention per the `keep`
  policy. Dedup makes references cross datasets and households — a
  household can *reference* a blob it never uploaded — so **sweep is
  gated on freshness**: deletion runs only while every owner's head is
  younger than the grace window. A partition pauses sweeps, never
  marking; GC starvation during a long partition is the accepted cost,
  because deletion is the one chore that can always wait. And a dedup
  hit is a claim, not a shortcut — referencing an existing blob still
  calls `ensure_durable`. This is the one place pool complexity is real
  (the borg/restic prune problem, at family scale); it gets tests
  before it gets features.
- **Pins are reachability closures.** A pinned dataset pulls its heads
  plus everything reachable, optionally across service references
  (`closure = ["media"]` — notes without their images are half a pin).
  Pins are placement constraints, always *extra* copies, never trusted
  for K.

### Data classes

| Class | Examples | Fate |
|---|---|---|
| Immutable precious blobs | media originals, git objects, sealed snapshots & series segments | the pool |
| Tiny single-writer mutable | each service's DB graph, git refs | owner's RAM → sealed snapshot + signed head |
| Append-only series | vreji, samn history, zarci inventory/order events | sealed segments post-compaction (`sonnerie::compact_service`); union view at readers |
| Provisional journals | client outboxes, stage journals | device-local, cleared on durable-ack; never pooled |
| Derivable caches | media conversions | not pooled — the planner already rebuilds missing files |
| Releases | node binary per arch (web dist embedded) + app bundles | pool blobs + root-signed channel heads; self-update, readers-first |
| Multi-writer mutable | **empty by design** | would need Raft/CRDT — |

The empty row is the load-bearing wall. Everything above it is either
trivially replicable (immutable) or owned by exactly one pen.

### Adoption path

On a single node the pool is simply a better `backup_service`: encrypted,
deduplicated, verified, GC'd backups on its own disk — same 2-hourly
trigger as today (`common/src/init/backup.rs`), plus a debounced
seal-on-save: tight RPO against the local disk on day one, against the
federation once replicas exist. A pool of one can't satisfy
`spread = "households"` — it holds what it can, shows the shortfall as
amber on the safety screen, and heals to policy the day a second
household joins; unsatisfiable policy is a visible state, never an
error. Federation then adds nothing new: it widens the same pool along
the doc's node list. Sneakernet seeding of a multi-TB archive is
`export` to a disk, drive, `import` — the same code path as any restore.

## Journals — conflicts are for humans

Three postures exist toward concurrent edits. The plan names all three
and picks deliberately:

| Posture | Mechanism | Verdict |
|---|---|---|
| Prevent | move the pen (checkout ceremony) | optional tool for long relocations |
| **Surface** | journal + replay + conflict copies | **the default, everywhere** |
| Hide | CRDTs, machine merge | refused — silent merges betray custody |

The **stage** is the surface posture as a role any device can play: accept
writes for an unreachable owner, journal them durably (op-id +
base-version), serve an optimistic local view — canonical-as-of-last-sync
plus the journal, pending entries visibly badged (the grey checkmark every
family member already understands) — then replay FIFO on reconnect.
Fast-forward when the base still matches; **conflict copy** when it
doesn't (`My Note (babab-dabab).md`, the Syncthing answer). A stage never
publishes heads, never merges, never claims ownership. Authority is what
splits brains; the stage carries none.

Mechanics that make it sound:

1. **Op-ids.** The client mints a random proquint per queued write; the
   owner keeps a dedupe ring (last N per user) *inside the DB struct*, so
   it serializes and ships with everything else. Retries after ambiguous
   failures cannot duplicate. This ships in chapter 1 — retrofitting
   idempotency into a live protocol is miserable.
2. **Client-minted IDs.** Offline creates mint their proquint locally;
   the owner validates at replay (collision at family scale ≈ never, and
   handled by re-mint). Creates are thereby conflict-free, and "guest
   capture" stops being a special case — the prefix names the serializer,
   not the birthplace.
3. **Durable-ack.** Journal entries clear when the write is K-durable,
   not merely owner-acked — so during a trip, each note's author's phone
   silently remains its second copy.
4. **Immutability is stage-proof by construction.** An offline photo
   upload can't conflict, ever — its sealed address is the same no matter
   who held it first. Staging costs exactly as much as data is mutable,
   which in this system is almost nothing.
5. **Replay coalesces per resource.** A summer of edits to one note
   replays as one net diff against one base — at most one conflict
   copy per resource per reunion. FIFO order still holds *across*
   resources (creates land before edits); coalescing happens within
   one. Op-by-op replay of a long journal would flood the inbox after
   exactly the trip the stage exists for.

Granularity honesty: conflict detection is per-resource base-version,
so chunk — the most-edited dataset in the system — gets the coarsest
treatment: two offline edits to one note conflict as wholes even when
they touched different paragraphs. chunk's diff machinery may narrow
that window later; the posture (surface, never merge) is the part that
won't move.

One Rust crate, four consumers: the talebox app (its Tauri core embeds
it), dacru's mount, shared stages (the Pi), and a **demoted ex-owner** —
a fenced node that returns after failover diffs its divergent tail
against canon and replays it as a journal: fast-forward or conflict
copies, never silent loss. This replaces the first draft's
op-log-shipping idea entirely; the "loss window" becomes a
*conflict-copy window*. The browser is deliberately absent from the
list — it's the guest door, online-first (see "The app").

Not a mesh, though it feels like one from every chair: write anywhere,
sync eventually, conflicts explicit. All journals drain to one serializer
per dataset, so conflict detection stays a single base-version comparison
at one place — no vector clocks, no peer-to-peer reconciliation, ever.

## The wire — four messages, one connection

One persistent authenticated connection per peer pair (node keys from the
doc), carrying four message types — replacing what would otherwise be four
protocols:

| Message | Carries | Replaces |
|---|---|---|
| `Doc` | new placement doc, pushed on signing | HTTP polling; fencing latency → ~instant |
| `Beacon` | epoch + build + liveness + scrub stats | peer-down detection, status, update waves |
| `Head` | dataset head updates | snapshot-shipping transport |
| `Ping` | cross-node `ResourceMessage` fanout | a broker |

Pings are loss-tolerant (clients re-request views) and **terminal** —
applied locally, never re-forwarded (hop count 1), so fanout can't loop.
Ownership flips reuse the existing `close_for_users` machinery to drop
client sockets so apps reconnect to the new owner. Blobs stay off the
wire — pulled over HTTP with 307 semantics, because the wire is a
middleman and TBs don't ride middlemen.

Observability rides the cheapest data class: every sync, epoch
observation, fence, scrub result is a vreji record under `fed/*` keys
(`RecordValues::parse` already skips foreign schemas), union-merged across
nodes like any series. `talebox status` reads the merged view — "is my
replica current?" is a query, not a guess. This ships **with the first
replica**, not last: operating a replica blind is how families lose data
silently.

## Custody — key distribution

Sealing everything dissolved the serving/vault distinction: every remote
byte is ciphertext, and *readability is key possession*. So custody
tiers are literally key tiers, chosen by a human at invite time:

- **Blind holder** — doc + root pubkey. Holds and verifies ciphertext,
  adds durability, reads nothing — and *serves* nothing plaintext:
  clients are token-only, so client-facing blob 307s land on member
  holders, never here. Durability placement and serving placement are
  different sets; only the second needs keys. Statics and routing
  still work keyless — a blind holder is a fine front door that can't
  read what it forwards. The cousin's house.
- **Member node** — + the family key. Can materialize datasets, serve
  reads, act as standby.
- **Root** — + `K_SECRET`. Mints identities, signs docs. One household;
  the key itself never travels.

Apps and browsers sit below all three tiers: token-only. The family key
never installs on a phone; a stolen device exposes its token's read
rights, revocable in auth, with at-rest protection from the OS
(keystore, sandbox, FDE). Revocation is honest about its mechanism:
`close_for_users` drops live sessions the moment the wire hears it,
and everything else dies at token TTL — short-lived tokens (days, not
months) refreshed against auth's owner. Verification stays local by
design, so the TTL *is* the revocation latency: chosen, bounded,
visible — not a CRL protocol pretending to be instant.

**Membership is one trust boundary — said out loud.** One family key
seals the whole pool, so a member node can materialize *everything*;
and because serving means unsealing, member boxes decrypt other
households' data as a matter of routine. Privacy between member
households is app-layer (auth read rights), never custody-layer. The
invite ceremony says exactly that: if you wouldn't hand them the
family albums, invite their node as a blind holder. The semi-trusted
relative who wants talebox — not just to host yours — gets the other
shape: **two federations, mutual blind holding**. Each family its own
pool and key, each holding the other's ciphertext; blind holding was
built keyless precisely so durability never has to cross a trust
boundary. (A guest pool needs only the foreign doc + root pubkey — a
deferral, noted, not yet built.)

**Per-household keys are parity's sibling: a triggered deferral.**
Nothing is built until a federation actually spans a trust boundary,
but the door is shaped now so it can't demand a redesign later. The
family key currently fuses two jobs: it is the *convergence secret*
(per-blob keys derive from plaintext through it — why equal bytes
seal to equal addresses) and the *read key*. The upgrade un-fuses
them: blobs seal under per-blob keys derived from a shared convergence
secret — dedup and compression survive untouched, addresses keep
their shape — while each household wraps the per-blob keys it may
read under its own key, inside its own manifests. The honest cost is
information-theoretic, not implementation: cross-household dedup *is*
a confirmation oracle (seal the bytes, find the address already
there, learn another household has them). Inside one family that is
the accepted floor; across a real boundary it becomes a per-pair
choice — shared convergence (dedup kept, oracle accepted) or split
convergence (isolation kept, dedup lost). Both fit the same pool.

**The root key is pool object #0**: `K_SECRET` (and the family key)
encrypted under a recovery passphrase and spread like any blob — so the
federation's root of trust no longer dies with one machine. Every
blind holder possesses this ciphertext, so it is built to survive
offline brute force: argon2id with hostile parameters (memory-hard,
a full second per guess), and the ceremony *generates* the passphrase
(diceware, ≥128 bits) — human-invented passphrases are refused, this
once. The ceremony is codified: first boot generates the passphrase and
seals the kit as object #0 (`slepau/talebox/src/first_boot.rs`,
`pool/src/escrow.rs`); the restore side is
[talebox_recovery.md](talebox_recovery.md), pinned by a blank-hardware
rebuild test. If both the root box
*and* the passphrase are lost: existing sessions and docs keep
verifying, but nothing new signs —
re-key ceremony, re-enroll nodes, one family-wide re-login. Painful,
survivable, documented.

The disaster-recovery kit is two things in two places: **a sealed export
+ the recovery passphrase**. Together they reconstruct everything on
blank hardware; separately each is useless.

## Everyday UX — what the family lives in

Every screen in this section and the next is a face on machinery the
plan already has; nothing in either invents a mechanism.

### The front door — apps, family, one safety screen

The `talebox` app grows into the launcher — in the browser and as the
installed app's home screen: apps, family, search (titles and
filenames from day one — lanli's semantic layer later), and the one
screen that answers *"is the family's data safe?"* —
green/amber/red per dataset straight from the `fed/*` records: K-health,
head age, disk, epoch, build skew, pending conflicts. Its **conflicts
inbox** lists copies awaiting a human; conflicts surface in-place *and*
in-inbox, because copies that only sit beside their originals rot
unseen.

### Universal links — one scheme, any node

`/x/tuvok-babab-dabab` resolves at any node — served from the local
replica of the indexes, or an honest 404 where no replica has it. The
record's prefix no longer routes, and a blob 307 to a member holder is
the only redirect the door still sends. One URL scheme for every
resource in every slepau; apps render each other's ids inline through
one shared resolver component (media in chunks, chunks in tavla). The
visible payoff of "the ID is the route."

### Names — the doc is the CA

Members never type a URL. The app trusts node *keys*, not WebPKI —
pinned from the invite today, from the placement doc once it exists —
and reaches home through lasna when away. A family needs zero public
DNS: addresses are strings in a signed doc, delivered by possession.

Browsers are the exception, twice: the guest door, and first contact —
the invite link a kid taps must serve the app over valid HTTPS before
there is any app to pin keys. That takes one public name with a real
certificate: bring your own domain, or use the community DDNS + relay
at **talebox.dev**, run first by the project so minimal onboarding is
real. Named honestly: talebox.dev is the second soft landlord (the
iOS store lane is the first) — optional, self-hostable, leavable any
time, because addrs are just strings in a doc you sign.

### Offline honesty — the grey check

One `web/common` header widget embedded by every app: connection state
(owner ✓ / staging / offline), pending-write count, sync progress.
Pending writes wear the grey check every family member already
understands from messaging apps.

### The app — one install, every slepau

**Tauri 2, committed.** The Svelte SPAs remain the single UI codebase —
the web is still the only minimalist abstraction that spans everything;
every alternative bundles a rendering engine, a corporate toolchain, or
a rewrite. But the installed experience is a thin Rust shell on the
*system* webview, and it's committed now rather than deferred for one
reason: the journal is chapter-1 foundational, and building it twice —
TypeScript-on-browser-storage first, Rust later — is the only real
waste on the table.

- **One app, not nine.** The front door is its home screen; every
  slepau is a view inside. Single install, single login, single
  journal.
- **The client core is server code.** The shell embeds the same Rust
  crates nodes run — journal (op-ids, base-version, durable-ack),
  socket protocol, resolver, read cache — and the webview only renders.
  One implementation of the offline story for app, dacru, and shared
  stages. Journals live in real files with real fsync; the
  browser-storage eviction problem never gets to exist.
- **Notifications carry nothing.** Platform push (APNs/FCM — the
  unavoidable OS lane on phones) delivers an empty wake; the core
  fetches content over its own socket, through lasna when away. The
  carrier learns *when*, never *what*. Desktop Linux skips the vendor
  entirely: own socket, native notifications.
- **Custody at the edge is token-tier.** The family key never installs
  on a phone; secrets sit in the OS keystore; at-rest protection is the
  sandbox plus FDE. A stolen device exposes one token's read rights,
  revocable in auth.
- **Distribution, honestly.** Android: the federation serves its own
  signed APK — install from the family's node, update from the release
  head, no store. Desktop: bundles update from the same pool heads as
  nodes. iOS: the one landlord that remains — the store lane (or EU
  alt-distribution), named and accepted; nothing inside the app changes
  for it. The store build is published upstream — one Apple account
  for every family; it ships a shell that pins *your* nodes and phones
  home to nobody.
- **The toolchain tax is real** — Xcode, Android SDK, and signing keys
  join the build. Paid once, encoded in `scripts/`. The webview matrix
  is the second tax, and it's *ongoing*: WKWebView, WebView2, Android
  System WebView, WebKitGTK all render the same SPAs — test on the
  oldest webview a family device actually runs.

The browser stays as the **guest door**: every node serves the web apps
for borrowed computers, public pages, and first contact — online-first,
no durability promises. Capture-anywhere is the app's job.

### Notifications — the attention budget

Custody includes the family's attention: the list is short, defaults
are quiet, and red is the only loud color. Transport is the empty
push from "The app" — content is fetched and composed locally, the
carrier learns nothing. The whole list:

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

The binary is role-less and the doc is its only config, so first boot
asks exactly one question:

```
$ talebox
No pool found on this machine.
  [c]reate a new pool, or [j]oin one?

c → Root key minted (this key IS the family) — recovery passphrase: ****
    Escrow sealed as pool object #0. This node: tuvok. Epoch 1 signed.
    A federation of one.

j → Paste invite: tale1-fadok-tuvok-...-hodid
    Contacting kilim... doc epoch 48 verified ✓
    Waiting for approval from a root admin...     (shows up in auth's UI)
    Approved as blind holder. Receiving placement... 214 GB assigned.
```

The invite is "discovery is possession of a small signed file", bootstrap
edition: root-key fingerprint + one live address + a single-use
enrollment secret + the tier chosen for the newcomer, pasteable or QR.
The joining node mints its keypair locally; a human holding root
approves — one click, tier pre-filled from the invite, and the click
*is* the doc signature (epoch+1). Keys beyond the doc arrive over the
enrolled channel per the chosen tier — users never touch raw keys
except the passphrase.

Step zero is honest too: the very first binary is downloaded once —
from talebox.dev, or copied from a relative's node; it is one file —
and every binary after it comes from your own pool's release channel.
Hardware is one line: any always-on box with an SSD; Pi-class clears
chapters 1–2.

**Joining is a ceremony (≤10 times ever); logging in is routine.** Nodes
join pools; phones and laptops log in through auth, exactly as today.
The flows should *feel* that different — weight for the first, nothing
for the second. That keeps assumption 2 enforced by flow, not docs.

### Invites — people join like nodes do, only lighter

One account works at every node and every slepau (token `aud =
"talebox"`). An admin generates an invite link/QR; the kid opens it on
their phone, picks a password, their `home` node is pre-set. Password
reset = the root household is the family's help desk — custody applied
to humans. Sessions are listed and revocable in auth's UI. Passwords
now; passkeys only when they earn their complexity. The help desk's
own lockout has an answer too: root admins reset theirs at the box's
CLI — possession of the machine is the last credential.

### Export — the exit hatch is a feature

Everything durable is heads + content-addressed blobs, so backup-to-a-file
is mark-and-pack, not a subsystem:

```
$ talebox export --out family.tale            # everything, sealed
$ talebox export --dataset tuvok/chunk ...    # one dataset
$ talebox export --prefix tuvok ...           # one household
$ talebox export --as-of 2026-01-01 ...       # point-in-time (retention)
$ talebox export --decrypt --out ~/exit/      # materialized: plain files
$ talebox verify family.tale                  # offline, no keys needed
```

- **Sealed** (default): ciphertext + signed heads + index. Self-verifying
  end-to-end with no keys — anyone can check it, no one can read it. Safe
  on any USB stick or cloud drive; incremental by construction
  (re-export appends missing blobs); `import` is the same code backwards
  and *is* the sneakernet mechanism.
- **Materialized** (`--decrypt`, needs the family key): not an archive —
  ordinary files. JSON DBs, photos in folders. The guarantee deserves its
  name: **your data must remain readable with no talebox binary left in
  the world.** "None of it rented" is only true if leaving is trivial.

Honesty line: a cut across datasets is per-dataset consistent (single
writer guarantees it) but not transactional — a tavla→kurji reference can
dangle by one head cadence. That's the no-cross-node-transactions refusal
showing up in export, accepted.

Three companions:

- **Self-service**: "Download my data" gives any user a materialized
  export scoped to their read rights, no admin involved — the exit hatch
  is a personal right, not an admin feature.
- **Bulk import**: drag a folder into kurji/chunk; `by_hash` dedup makes
  re-runs harmless. The named migration is a Google Takeout importer
  (albums, JSON sidecars) — "without Google" begins by moving out
  cleanly. **Built** as `dacru takeout <dir>` (`dacru/src/takeout/`): a
  folder drop rather than an ingest, so the photos land in the gallery
  with their albums and their dates rather than in the attic.
- **Drills, CLI-only**: `talebox drill family.tale` materializes
  onto a spare disk and prints what the family would actually get back.
  A backup never restored is a hope, not a backup.

### Releases — the system updates itself

A release is a dataset like any other: the node binary per arch — web
dist embedded, so that artifact is literally one file — plus the app
bundles (desktop, Android APK; the iOS build rides the store lane),
sealed into the pool with a root-signed head per channel (`stable`,
`canary`). The updater is the pool client the node already runs:

1. New head arrives over the wire → pull blob → the address
   self-verifies, the head signature proves root.
2. Write beside the current binary, re-exec in place. Clients blip and
   reconnect (`SocketDB` already does); the front door toasts the
   version.
3. A crash-loop inside the grace window auto-rolls back to the kept
   previous binary and writes a vreji record. Fleet-wide rollback =
   point the head back — old release blobs are still pooled under
   `keep`.

Apps ride the same heads: desktop updates like a node, Android fetches
its APK from the family's own node, iOS waits on its store.

Ordering is **readers-first, writers-last, self-scheduled**: new code
must read old data (cheap, mandatory — serde with defaults), old code
cannot read new data (expensive, refused). So a node that owns nothing
updates the moment it sees the head, and an owner waits until every
holder of its datasets beacons the new build — grace-limited, so a dead
peer can't pin the fleet. A merely *slow* peer degrades only its own
neighborhood: once the owner moves on, the laggard can't materialize
new-format snapshots until it catches up, so its clients lose those
reads — build skew on the safety screen, accepted at this scale. No
coordinator: one comparison against beacons, the same shape as epoch
fencing. Format versions ride heads, so
an old binary never loads a snapshot from the future. Single-node, the
same path is the chapter-2 self-updater; federation just widens the
wave.

### Screens — every ceremony gets one

Everything a human signs gets a page in auth's admin (the CLI does the
same): invite a node (the tier picker lives here) and approve its join
(one click — the click is the doc signature), flip an owner (disabled
unless the fence is deliverable or a human attests death — `--dead`),
pin a dataset (progress = closure
completeness), retention/GC preview ("frees 212 GB — these snapshots
go"), evict a node, re-key.

## Failure walkthroughs

1. **Any disk dies.** The pool heals to K from surviving holders on its
   own. If the node owned datasets: a human flips owners (epoch+1,
   the attested-dead flip — `--dead`), the standby — already running,
   already holding — materializes heads and serves. Conversions rebuild via the planner. Lost: nothing
   durable-acked; client journals replay the rest.
2. **Auth node dies.** Every session keeps working everywhere
   (verification is local) up to its token's TTL — days, which is also
   the clock on running the recovery ceremony. No fresh logins or
   password changes until a human decrypts the root escrow on new
   hardware, materializes `auth` from the pool, signs epoch+1.
   Graceful degradation, with a deadline.
3. **Inter-household link drops.** Authorship is untouched — each side
   writes its own prefixes on its own LAN. Foreign *shared* data: reads
   served from locally held pool copies and last heads; writes stage and
   drain on reconnect, conflict copies at worst. No split brain, only
   staleness and stickies.
4. **Dead owner returns after failover.** Sees the higher epoch, fences,
   demotes — then *becomes a stage*: its divergent tail replays as a
   journal against the new owner. Fast-forward or conflict copies. The
   first draft discarded this tail; now nothing silent is lost.
5. **The camping trip** (worked example, and the design's acid test).
   Before: pin `tuvok/chunk` with media closure onto the Pi — a
   placement line, no ceremony. At the campsite: the Pi is a shared
   stage + pinned holder. Phones' existing tokens verify against it
   offline (public keys); campers see each other's new notes (client-
   minted IDs serialize at the Pi's journal); the packing list works.
   Editing *home-owned history* is provisional, badged, replayed later.
   Return: journals drain — replication catch-up, not reconciliation.
   For a summer at the cabin, where weeks of conflict copies would
   grate: `talebox checkout tuvok/chunk --to ridif` while still
   connected, and back again — the prevent posture, elected knowingly.

## What this refuses to provide

No consensus anywhere. No automatic movement of *authority* (scrub moves
bytes, never pens). No multi-writer datasets. No machine merges — CRDTs
hide exactly what families need surfaced. No cross-node transactions. No
zero-RPO (the bound is durable-ack + head cadence). No discovery
protocols. No proxying blobs. No instant revocation — live sockets
close on the wire's word, everything else dies at token TTL; a
revocation list needs a broker this design doesn't have. No erasure
coding *yet* — a triggered deferral, not a refusal: `parity:k+m`
unlocks at ≥3 households when the archive disk bill hurts, and the
policy word is reserved so it can't sneak in earlier or demand a
redesign later. Per-household sealing keys are the same kind of
deferral (custody section): reserved for a real trust boundary, built
no sooner. If automatic failover is
ever truly needed: a third tiebreaker node running a lease over the 2KB
control plane only — the data plane never learns about consensus.

## How other projects fold in

Inference (LLM/image backends) is still not a placement concern: tavla
and lanli send requests to a configured URL. Pointed at a household box
it fits the ethos; pointed at a cloud API it quietly reintroduces the
landlord. A config-level choice — watched, not architected.

### tavla — LLM chat + tool layer (exists, `~/p/tavla`)

First onboarding; the named test of the service skeleton (actix→axum for
auth middleware, sockets, `common`). Conversations = per-household
single-writer datasets (`tuvok/tavla`), snapshots + heads like everything
else. Generated images are *not* derivable (same prompt ≠ same image) →
store in kurji, reference by node-prefixed id — the first cross-service
closure that pins and exports must follow. Must not slip: `execute` is a
remote shell — tools become claims-gated capabilities (chapter 2),
`execute` admin-only or nobody, `nsfw` a claim not a server config.

### dacru — filesystem mount (future)

A client, forever: the client core promoted to the OS. FUSE mount,
title-based paths with proquint suffix only on clash, rename = title
edit. Pins here are read caches limited to the token's rights — never
pool holders, never in the doc (laptops aren't nodes). Writes: save →
diff → journal → owner; conflicts → conflict copies beside the file,
where a human already lives. Same crate as the app — written once,
linked everywhere. At-rest custody on a stolen laptop is the OS's job
(FDE).

### lanli — AI metadata/tags over everything (future)

A service owning derivable annotation datasets (tags, embeddings, OCR)
keyed by node-prefixed resource ids. Never writes into other services'
DBs. Relaxed pool policy (recomputable at inference cost). Needs the
broad read-only service account (chapter 2) and change notifications —
lanli is the wire's first fanout customer (interim: view polling).
First-party means architected, not watched: lanli consumes the same
terminal pings apps do — dataset-scoped resource keys, re-request on
notify, hop count 1. If that shape can't carry its needs, the fix is
the ping's shape, never a broker. Custody: a read-everything key runs
on root-household nodes only.

### progra — code hosting + UI (future)

The pool's poster child — git's model *is* refs + objects, so progra is
nearly a pure pool client: objects are content-addressed immutable blobs
(real crypto hashes, which the pool now has natively), refs are heads.
Pushes serialize at the owner like git's own central remote. Public
repos ride the chapter-2 public tier (talebox can host slepau itself).

| Project | Kind | Data classes | Earliest |
|---|---|---|---|
| tavla | service | single-writer datasets; image blobs → kurji | onboard during ch. 2, federate in ch. 3 |
| dacru | client | none owned — journal + read cache | after ch. 1 (consumes the journal crate + lasna) |
| lanli | service | derivable annotations | ch. 3, after the wire (item 8) |
| progra | service | pool blobs + heads, natively | ch. 2 (public tier); federates as slice #2 in ch. 3 |

## Roadmap

Chapters ship independently; each is a working product.

**Chapter 1 — the itch** (product priority; no federation work blocks it):

1. Reachability: fix lasna per its `TO_FIX.md` (handshake auth, TLS,
   panic) — "phone anywhere → home box". Staging covers gaps; it doesn't
   replace the wire. WireGuard stays an acceptable stopgap. Names,
   decided: the app pins node keys (invite-delivered now,
   doc-delivered in chapter 3); WebPKI and DNS stay guest-door
   concerns — your own domain or the talebox.dev DDNS.
2. The client core + the app: the journal crate in Rust (op-ids,
   base-version, client-minted IDs, durable-ack clearing) shared
   verbatim with nodes, inside a Tauri 2 shell wrapping the existing
   Svelte bundles — offline chunk capture on Android, iOS and desktop,
   pending badges, conflict copies + the conflicts inbox, the shared
   offline-honesty widget. The browser stays the guest door. Written
   once — app, dacru, shared stages, and demoted ex-owners all consume
   it. The founding itch is complete at the end of this chapter.

**Chapter 2 — the family:**

3. Token switch `local → public`, audience → `"talebox"` (one forced
   re-login). Useful alone; prerequisite for every cross-node story.
4. Pool v1, single node: seal/verify/GC/retention/export/import + the
   restore drill, replacing `backup_service` internals (same 2h trigger
   + debounced seal-on-save). Immediately valuable as encrypted,
   deduped, verified backups — and the release channel rides it from day
   one: the single-node binary updates itself from its own pool, and
   Android installs the family's own signed APK from it. Federation
   later widens both without new code paths. The pool's four sharp
   edges are answered *here*, single-node, before federation can
   amplify them: chunked snapshots (dedup across snapshots), the
   freshness-gated sweep (GC × dedup × partition), per-dataset head
   high-water (anti-rollback), and member-only serving (decided now,
   exercised in chapter 3). The safety screen ships here too, in
   single-node form — scrub results, backup age, disk, policy
   shortfall, all from local vreji — because operating even one pool
   blind is how data dies silently.
5. Key escrow ceremony: root + family keys sealed as pool object #0;
   recovery kit documented (sealed export + passphrase). Manual, day one.
6. Public read tier for shared chunks/media; user-invite links (people
   join as lightly as logging in); service accounts + claims-gated
   capabilities — one mechanism, two customers (lanli's
   read-only-everything, tavla's tool whitelist).

**Chapter 3 — the federation:**

7. Placement doc + epochs + `common::federation` (`load`, `verify`,
   `owner_of(dataset)`, `holders_of(addr)`, persisted epoch + head
   high-waters). Useful even single-node.
8. The wire: doc push, beacons, heads, terminal pings; `fed/*` vreji
   records + `talebox status`; the safety screen (item 4) goes
   federation-wide — replica currency, K-health, build skew.
   Observability ships with the first replica, not last.
9. Pool multi-node: rendezvous placement, scrub/heal with hysteresis,
   rate-limited onboarding drains; invites + join ceremony + key tiers.
   The release wave goes federation-wide here: readers-first,
   owner-last, self-scheduled from beacons.
10. Prefix ownership live: `home` field, doc-generated nginx routing,
    307 blob redirects, universal links (`/x/{id}` resolves at any
    node), dataset-default rule. Unlocks dacru's stable paths and
    tavla's cross-service references.
11. Stages beyond clients: shared-stage mode (the Pi), checkout/return
    ceremony, ex-owner demotion replay.
12. Onboardings, in whatever order they're wanted — these float, and
    tavla needs nothing federated, so it can land during chapter 2:
    tavla (skeleton test), progra (slice #2), lanli (after item 8),
    dacru (after item 2 + lasna).

## One-sentence version

One file decides, one key proves, one wire carries, one pool keeps:
mutability is owned by people (one pen per dataset), immutability by the
pool (sealed, spread, healed by math), and disconnection by journals
(sticky notes that replay, with conflicts returned to humans as copies —
never merged, never lost).
