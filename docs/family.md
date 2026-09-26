# The family — one key, one record, any box

How a family names itself, finds itself, and lets every box answer for
everything. This is the design of record for the half of the federation
chapter that was called ownership and routing: both are replaced by
replication and one signed file.

> **Status: built in waves, 2026-09-10 → 2026-09-12** (swept 2026-09-26 at
> `c79826f0`). The record, the merge engine and the cutover (C0–C4),
> discovery (W1–W8) and the client (F0–F7) landed; `docs/timeline.md` §2
> names what remains. It supersedes
> the federation plan's ownership half — owners, prefixes, pens and
> routing; the
> wire, the pool, entry union, the join ceremony and the recovery kit
> survive as they are. `docs/replication.md` is the engine this record
> configures, and `docs/doc_format.toml` is the record's specification —
> where this document and that file disagree about a field, the file
> wins. Where an older document disagrees about *who owns what*, this one
> wins.

## The stance

**A family is one root key and one record, and every member box is a
replica.** Nothing in the family's data plane has a home, because nothing
needs one: the index is on every member box, and the bytes are
content-addressed and placed by policy. An app knows a family — never a
server.

Three sentences that used to describe three subsystems:

- **Identity is a key.** A family's name *is* its root public key. The
  record is signed by it, so a copy can be checked against the name you
  already had — whatever served it is a phone book, not an authority.
- **Possession is a policy.** Nobody owns a dataset; the record may name
  one writer (`write = "ridif"`), and a dataset with one writer is simply
  that writer's history.
- **Reachability is the box's own word.** The record seeds addresses; a
  box re-signs where it is right now, so changing ISP costs no ceremony.

### The words

| word | what it is |
|---|---|
| **family** | the union of boxes: one root key, one record |
| **box** | one machine running the binary |
| **record** | `family.toml` — signed by the root key named inside it |
| **epoch** | the record's fence. Monotone; a lower one is refused |
| **household** | the fire unit: boxes under one roof say one word, and a number on `facts` or `blobs` counts households |
| **share** | relative disk a box offers to the pool. `0` = takes nothing new, never counted |
| **at** | how to dial a box: seeds in the record, repaired by the box's own reach card |
| **fact** | one immutable, signed write (an entry, an op) |
| **seal** | a snapshot plus the writer marks it covers |
| **blob** | content-addressed bytes, placed by policy |
| **facts** | how widely a dataset's facts are replicated |
| **blobs** | how widely a dataset's bytes are placed |
| **write** | who may write a dataset: `member`, `root`, or box names |
| **pin** | a dataset a box keeps whole beyond placement — facts, seals and the bytes they reach |
| **history** | how long seals are kept |
| **mobile** | a box that drives away: never counted, never waited on |
| **blind** | holds ciphertext only: never folds, serves, writes or signs |

Retired on purpose: *placement doc*, *node*, *owner*, *pen*, *fence*,
*home*, *prefix*, *stage*, *checkout*, *head*, *high-water*, *caps*,
*order* (folded into `write`), *copies* (renamed `facts`), *reach*
(renamed `at`), *keep* (split into `pin` and `history`), *door* (derived
from `at`) and *spread* (a count means households, always). Each of them
named a mechanism this design deletes or folds into one of the words
above.

## The record

One file, root-signed, carried by any box and any directory. Its syntax —
every field, every legal value, every default — lives in
[`docs/doc_format.toml`](doc_format.toml), which is the spec and the only
copy of it. What follows is the shape, and the rules one example can't
show.

```toml
format = 1                    # the layout's version
epoch  = 48                   # the fence
root   = "ed25519:…"          # the public key that signs, and names, the family

[dataset_defaults]            # facts / blobs / write / history
[boxes.tuvok]                 # key, household, share, at, root, blind, pin, mobile
[datasets.samn]               # the same four fields, where a dataset differs
```

**Top level.** `format` versions the layout; a newer one is refused by
name. `epoch` fences everything: signed, monotone, the unit of change.
Two records at one epoch are a fork, and every box picks the same winner
(the lower digest), so a fork stays a hiccup and never a split. There is
no family name field — the name is computed from the root key, the same
way a box's name is computed from its key.

**A box.** The table key is the box's name, derived from its key: a name
that doesn't derive is refused, so no box can answer for another's
identity. Beyond the fields themselves, five rules hold:

- `root` implies member; not being `blind` is what makes a box a member.
  A blind box never folds, serves, writes or signs.
- A box's key is its whole public identity — seals, reach cards, the wire
  handshake. Losing the key loses the post; eviction is an epoch bump
  that removes the key.
- `household` is the fire: two boxes under one roof say the same word,
  and a number on `facts` or `blobs` counts households. A box that says
  nothing is its own household.
- `at` is how the family dials the box. Placement hands a copy to a
  holder by dialing it, so a box the record cannot point at is never a
  counted home for bytes and never a door the record points anyone at.
  It is still a member: facts ride any connection, including one the box
  opens itself. A reach card — the box's own signed note of where it is
  now — repairs a stale address, so an ISP change costs no epoch.
- `mobile` means never counted and never waited on. `pin` keeps a dataset
  whole — its facts, its seals and the bytes they reach — beyond
  placement, and a pinned copy never counts toward `blobs`.

**Datasets.** A family that says nothing gets `facts = "everywhere"`,
`blobs = 2`, `write = "member"`, `history = "90d,12m"`:

| field | values | meaning |
|---|---|---|
| `facts` | `"everywhere"` · `"writer"` · a number | how widely the **facts** replicate, counted in households. `everywhere` = every member box |
| `blobs` | the same | how widely the **bytes** are placed, counted in households. A shortfall is amber, never a failure |
| `write` | `"member"` · `"root"` · a box name · a list | who may write. Several writers merge; one writer is one history, that box's own |
| `history` | `"90d,12m"` | how long seals are kept — a floor, not a schedule to delete on |

Lowering `facts` below `"everywhere"` is allowed and has a named cost:
only the boxes that hold the log can answer reads for that dataset. The
default is the seamless one because small truths are small.

A fact can arrive at any door — writes are local first — and a box that
isn't the writer carries it to the writer instead of folding it itself.
The door is a mailbox, not a co-author.

Dataset names are opaque and bare (`auth`, `chunk`, `samn`): nothing
parses them, and data bolted to one machine says so with `write`, not
with a prefix. A clean install starts bare-named; a name from the old
prefix world is refused, not migrated (`docs/timeline.md`, the
clean-install rule).

### What each old field became

| before | now |
|---|---|
| placement doc (`Doc`) | the record (`family.toml`) |
| `doc_epoch` | `epoch` |
| `nodes` | `boxes` |
| `node_pk` | `key` |
| `caps = ["member","root","blind","mobile"]` | `root` / `blind` / `mobile`; a member is simply not blind |
| `weight` | `share` |
| `household` | `household`, kept — it is what a number on `facts` or `blobs` counts |
| `pin = [{dataset, closure}]` | `pin = ["dataset"]` — closure is implied |
| `addrs` | `at` |
| `datasets.x.owner` | `write = "<box>"` |
| `datasets.x.policy.copies` | `blobs` — the bytes' count. It was never the log's |
| `datasets.x.policy.spread` | gone: a count means households, always |
| `redundancy = "copies:2"` | `blobs = 2` |
| `keep` (retention) | `history` |
| `[datasets."tuvok/chunk"]` | `[datasets.chunk]` — `write` carries the box, not the name |
| `order` | gone: `write` names the writer |
| `door` | derived: a box with an `at` the record can point at |
| `reach` | `at` (the field); a reach card is the box's own update to it |
| `key_epoch` | gone until re-keying exists |

One key per box, one domain string per job (`talebox-wire-v1` for the
wire, `talebox-head-v1` for sealed heads, `talebox-session-v1` for sessions,
`talebox-reach-v1` for reach cards).

## Finding a family

The family's canonical ID is the root public key. The spoken name is a
proquint of its fingerprint — `losab_badub` — so a person can say it and a
link can carry the key.

```mermaid
sequenceDiagram
    participant A as app
    participant D as directory
    participant B as any box
    A->>A: root public key from invite, QR or build
    A->>D: "family losab_badub"
    D-->>A: newest signed record
    Note over A: verify root signature, fingerprint of root equals the asked key, epoch never goes down
    A->>B: hello, device key
    B-->>A: session, signed by this box
    Note over A: the session verifies at every box
```

**The directory is a phone book.** `GET /f/<key>` answers the newest
record it holds; `PUT` accepts a record whose root signature verifies and
whose epoch is higher than what it has. Any enrolled box may publish; the
directory cannot forge, because the record carries its own key. It can
only withhold. The project runs one by default; a family can run its own
or hand the record around as a file or a QR code. Listing is opt-in: an
unlisted family is simply not indexed, and the key remains the capability.

**The app's boot, in full.** It holds a root public key (typed, scanned,
or embedded in a per-family build — the key is public, so embedding is
harmless). It asks a directory for the record; verifies the root
signature, that the fingerprint of the record's root equals the key it
asked for, and that the epoch is not lower than the highest it has ever
cached. Then it dials the boxes the record names in `at`, in order, and
says hello with its device key. If the directory is unreachable it uses
its cached record; if a box is unreachable it tries the next. First
contact with any real box delivers the current record — beacons fence by
delivery — so a stale record repairs itself without anyone noticing.

**What never ships in an app is a secret.** The device key is generated on
install (it already exists, `client::secret::DeviceKey`) and enrolled by
the invite. The root key is public. The directory URLs are defaults, as
overridable as a DNS resolver. An app that shipped a shared secret would
ship a credential every install of it shares.

**Reach cards.** Each box self-signs a small card — `key`, current `at`,
relay, timestamp — under `talebox-reach-v1`. Beacons carry it; peers
cache it; the directory can carry it too. This is what makes an ISP
change free: membership and policy are the root's word and change rarely,
while *where I am right now* is the box's own word and changes whenever
it likes. The record's `at` is only a seed. A peer uses a card only when
the seed fails, and only as addresses to dial, never URLs to fetch.

**Invites** are now `{root, secret, at?}`: the root public key, a one-time
secret, and optionally one address to reach. No URL is required and none
is remembered; the invite's authority model is in `docs/replication.md`.

**Joining a box is a ceremony, and its tiers are key possession.** The
invite carries the root fingerprint, one live address, a one-use
enrollment secret and the tier; the joining box mints its keypair
locally, and a human holding root approves — the click *is* the epoch+1
signature. A **blind holder** has the record and the root public key, a
**member** adds the family key, **root** adds `K_SECRET`. The family key
is sealed to the joiner's node key over the channel its tier opens and
retried on every beacon whose fingerprint differs, until the two agree
(`docs/talebox_recovery.md`, §The keyring;
`docs/robustness_2026-09-06.md`'s FED-1).

**Multi-family** falls out for free: an app's configuration is a list of
families, each a key plus a cached record. "Add a family" is a key, not a
server. The machine's status chrome can show which family a connection
belongs to the way it shows which island a path does.

**The family plane can stop needing WebPKI.** A box can prove possession
of its enrolled key in the handshake, exactly as lasna already does for
devices. Then TLS is a guest-door concern and family traffic is safe even
over plain HTTP between boxes. Optional, and a follow-on — but it is the
same "the record is the CA" sentence the wire already lives by. The
device leg is built: lasna's TLS is RFC 7250 raw public keys over
TLS 1.3, mutual, admitted only when the peer's key is in the record,
with `LASNA_TLS=auto` wrapping iff this box holds a record enrolling its
own key (`slepau/lasna/src/tls.rs`).

### What a client stores

```
root public key     (public, 32 bytes)
cached record       (signed, with its epoch)
device key          (secret, one per install)
session             (minted by any box, verifies at any box)
journal             (unchanged — writes are local first)
```

No server URL. No host. No port. "Where do I point?" stops being a
question, and with it `home`, prefixes and the whole 307-by-id layer
retire from the client's vocabulary.

## Honesty

- **A directory can withhold, never lie.** Availability is the only thing
  a phone book can cost you; the cache and first-contact repair bound it.
- **Someone must be dialable.** Replication removes homing, not NAT. If no
  box has an address in the record, the app reaches the family through a
  relay or tunnel — and a relay address is exactly what belongs in `at`
  when a box has no road of its own (lasna's job).
- **The record is public.** Box keys, household words and seed addresses
  are visible to anyone holding the key or a listing. A family that cares
  lists nothing and publishes only relay addresses.
- **The record names no people.** There is no user directory here, by
  design. Rosters replicate between member boxes and are visible to them
  alone (see `docs/replication.md`).
- **Losing the last copy of the root key loses the name.** The recovery
  kit is the answer, as it already is for everything else.
- **Two records at one epoch are a fork**, resolved exactly as today: the
  deterministic tiebreak in `fence_by_delivery` picks the same winner on
  every box. Nothing here weakens that.

## What this supersedes, and what stays

Superseded: prefix ownership, the ID as route, and the pen as a
permanent, per-dataset fact — the parts of the federation plan that made
"who owns what" a permanent fact. The `home` claim,
`Doc::owner_of_prefix`, `foreign()` in the front door, page-level 307s
and per-dataset prefixes for family data retired with C4 (2026-09-12:
`c9129b9b`, `18ad25b4`, `0fed6d34`).

The pen's machinery does **not** retire: a dataset that names one writer
keeps the fence, `Doc::owner_of` — the one-writer answer, read by
`common::fenced` and, through `Doc::owner_maps`, by `Heads::bind_owners` —
and `common::stage`'s third answer (`common/src/stage.rs` — a box that
cannot reach the pen may stage the write, opt-in via `TALEBOX_STAGE`),
with `client::demote`. All of it retires when the one-writer path does —
the trigger is no dataset left naming one writer. That is the one
exception `docs/replication.md` states, and it is what keeps a campsite
Pi writable.

**The wire survives as it is: one persistent authenticated connection
per peer pair, each side proving its node key; the record is the CA and
no WebPKI reaches the family plane.** Four messages: `Doc`, pushed on
signing, fences by delivery — and a live session whose peer a new record
no longer names closes at delivery, not at its next handshake; `Beacon`
(epoch, build, liveness, scrub stats, reach cards); `Head`, accepted
only from enrolled keys, where applying a record makes the enrolled set
exactly the record's keys plus the box's own, so a mis-signed record
cannot lock a box out of its own history; and `Ping`, terminal — applied
locally, never re-forwarded (hop count 1), so fanout cannot loop. The
one-shot `Key` delivers the family key at enrollment. One road between a
pair is enough — the side with no address of its own dials
(`Doc::wire_between`). It is a control plane of small messages; blobs
never ride it, they are pulled over HTTP against a holder. Witnesses: `common/src/wire.rs`,
`docs/robustness_2026-09-06.md`'s FED rows, and `docs/matrix.md`'s blind
hunts (`a_peer_removed_from_the_doc_does_not_keep_its_live_session`,
`a_node_removed_from_the_doc_loses_its_say_but_its_history_stands`).

Kept, unchanged in spirit: the pool's placement/heal/scrub/claims, entry
union, the join ceremony and tier delivery, the recovery kit, the safety
screen's columns (they read from the same seals), and every promise
about durability and conflicts.

## Acceptance

The design is right when, on real boxes:

1. An app given only the root key (no URL) reaches a box, logs in, and
   keeps working when that box's address changes.
2. A box whose address changes publishes a reach card and peers keep
   dialing it — with no new record epoch and no root signature.
3. A directory that serves a week-old record is refused for rollback and
   repaired by the first box contact.
4. A record signed at one box fences the other within a beacon, exactly
   as today.
5. A third box that declares tuvok's household does not count as a second
   home: a `blobs = 2` dataset still places its second copy in another
   household.
6. A `facts = "writer"` dataset is never placed, and a blind box serves
   no plaintext even when asked.
7. `talebox doc show` — the CLI verb keeps its name — prints the whole
   family in one screen: boxes, policies, epoch, and what the last
   migration sign changed.
