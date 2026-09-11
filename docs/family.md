# The family — one key, one record, any box

How a family names itself, finds itself, and lets every box answer for
everything. This is the design of record for the half of the federation
chapter that was called ownership and routing: both are replaced by
replication and one signed file.

> **Status: agreed design, not built** (2026-09-10). It supersedes
> `docs/talebox_federation.md` on owners, prefixes, pens and routing; the
> wire, the pool, entry union, the join ceremony and the recovery kit
> survive as they are. `docs/replication.md` is the engine this record
> configures. Where an older document disagrees about *who owns what*,
> this one wins.

## The stance

**A family is one root key and one record, and every box is a replica.**
Nothing in the family's data plane has a home, because nothing needs one:
the index is on every member box, and the bytes are content-addressed and
placed by policy. An app knows a family — never a server.

Three sentences that used to describe three subsystems:

- **Identity is a key.** A family's name *is* its root public key. The
  record is signed by it, so any copy of the record is trustworthy and
  whatever served it is a phone book, not an authority.
- **Possession is a policy.** Nobody owns a dataset unless the record says
  someone must (`order = "single"`). The pen survives exactly where
  ordering genuinely needs one writer, and nowhere else.
- **Reachability is the box's own word.** The record seeds addresses; a
  box re-signs where it is right now, so changing ISP costs no ceremony.

### The words

| word | what it is |
|---|---|
| **family** | the union of boxes: one root key, one record |
| **box** | one machine running the binary |
| **record** | `family.toml` — signed by the root key named inside it |
| **epoch** | the record's fence. Monotone; a lower one is refused |
| **door** | a box that accepts client connections |
| **reach** | how to dial a box. A seed in the record, a card from the box |
| **share** | relative disk a box offers to the pool. `0` means holds, never counts |
| **keep** | a box's "hold this anyway" list — the pin |
| **copies** | how widely a dataset's **facts** are replicated |
| **blobs** | how widely a dataset's **bytes** are placed |
| **order** | `multi` = every replica folds; `single` = one writer |
| **fact** | one immutable, signed write (an entry, an op) |
| **seal** | a snapshot plus the author marks it covers |
| **blob** | content-addressed bytes, placed by policy |

Retired on purpose: *placement doc*, *node*, *owner*, *pen*, *fence*,
*home*, *prefix*, *stage*, *checkout*, *head*, *high-water*, *caps*. Each
of them named a mechanism this design deletes or folds into one of the
words above.

## The record

One file, root-signed, carried by any box and any directory:

```toml
# family.toml — signed by the root key named inside it.
format = 1
epoch  = 48

[boxes.tuvok]
key       = "ed25519:…"
household = "north"
share     = 4                          # relative disk in the pool
door      = true                       # clients may dial it
reach     = ["https://tuvok.example.net"]
root      = true                       # the root key lives here

[boxes.kilim]
key       = "ed25519:…"
household = "south"
share     = 16
door      = true
reach     = ["https://kilim.example.net"]

[boxes.ridif]
key       = "ed25519:…"
household = "north"
keep      = ["chunk"]                  # the camping pin: the notes, and what they embed

[boxes.cousin]
key       = "ed25519:…"
household = "east"
blind     = true                       # ciphertext; reads none of it

[defaults]
copies = "everywhere"                  # the facts: every member box holds the log
blobs  = "2 households"                # the bytes: two copies in one house are one fire
order  = "multi"                       # writes merge anywhere

# auth and chunk need no line at all: facts everywhere, bytes placed, any
# writer. The one exception is hardware that can't be anywhere else.
[datasets."ridif/samn"]
copies = "here"                        # never leaves the antenna's box
order  = "single"                      # it owns its history
```

### The fields

**Top level.** `format` versions the record itself; a newer one is refused
by name. `epoch` fences everything: it is signed, monotone, and the unit of
change. There is no family name field — the name is computed from the root
key, the same way a box's name is computed from its key.

**A box.**

| field | meaning | default |
|---|---|---|
| `key` | Ed25519. Signs this box's seals, reach cards and wire handshake | required |
| `household` | the fire unit `blobs` counts; two copies under one roof are one fire | `"default"` |
| `share` | relative disk offered to placement. `0` = holds only what it is told, never counted | `1` |
| `door` | may accept client connections | founder `true`, others `false` |
| `blind` | holds ciphertext and no family key; reads nothing | `false` |
| `root` | holds the root key and may sign records | `false` |
| `reach` | seed addresses to dial. Not the box's current address, only where it was last time | `[]` |
| `keep` | datasets this box holds regardless of placement — the pin. Closure is implied: pinning a dataset pins what it references | `[]` |

One key per box, one domain string per job (`talebox-node-v1` for the
wire, `talebox-seal-v1` for seals, `talebox-session-v1` for sessions,
`talebox-reach-v1` for reach cards). A box that loses its key loses its
post; eviction is an epoch bump that removes the key.

**Datasets** are exceptions. A family that says nothing gets facts
`copies = "everywhere"`, bytes `blobs = "2 households"`, `order =
"multi"`:

| field | values | meaning |
|---|---|---|
| `copies` | `"everywhere"` · `"here"` · `"2 boxes"` | how widely the **facts** are replicated. `everywhere` = every member box |
| `blobs` | `"2 households"` · `"3 boxes"` · `"here"` | how widely the **bytes** are placed. Households, never nodes, by default |
| `order` | `"multi"` · `"single"` | any replica folds, or one writer serializes |
| `write` | `"member"` · `"root"` · list of box names | who may author facts. Default `"member"` |
| `history` | `"90d,12m"` | snapshot retention, when it differs from the default |

Lowering `copies` below `"everywhere"` is allowed and has a named cost:
only the boxes that hold the log can answer reads for that dataset. The
default is the seamless one because small truths are small.

Datasets that belong to the family are bare (`auth`, `chunk`, `media`);
datasets bolted to one machine keep its name (`ridif/samn`). The prefix
means "this is that box's own business", never "this is where the data
lives".

### What each old field became

| before | now |
|---|---|
| placement doc (`Doc`) | the record (`Family`, `family.toml`) |
| `doc_epoch` | `epoch` |
| `nodes` | `boxes` |
| `node_pk` | `key` |
| `caps = ["member","root","mobile"]` | `root` / `blind`, and `share = 0` for what *mobile* meant |
| `weight` | `share` |
| `pin = [{dataset, closure}]` | `keep = ["dataset"]` |
| `addrs` | `reach`, seeds only |
| `datasets.x.owner` | gone. `order = "single"` where a writer is needed |
| `datasets.x.policy` | the dataset entry itself (`copies`, `blobs`, `order`) |
| `redundancy = "copies:2"` + `spread` | `blobs = "2 households"` |
| `keep` (retention) | `history` |
| `[datasets."tuvok/chunk"]` | `[datasets.chunk]` — family data has no box prefix |
| `key_epoch` | gone until re-keying exists |

## Finding a family

The family's canonical ID is the root public key. The spoken name is a
proquint of its fingerprint — `losab_badub` — so a person can say it and a
link can carry the key.

```mermaid
sequenceDiagram
    participant A as app
    participant D as directory
    participant B as any door
    A->>A: family key from invite, QR or build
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

**The app's boot, in full.** It holds a family key (typed, scanned, or
embedded in a per-family build — the key is public, so embedding is
harmless). It asks a directory for the record; verifies the root signature,
that the fingerprint of the record's root equals the key it asked for, and
that the epoch is not lower than the highest it has ever cached. Then it
dials the `door` boxes' `reach`, in order, and says hello with its device
key. If the directory is unreachable it uses its cached record; if a door
is unreachable it tries the next. First contact with any real box delivers
the current record — beacons fence by delivery — so a stale record repairs
itself without anyone noticing.

**What never ships in an app is a secret.** The device key is generated on
install (it already exists, `client::secret::DeviceKey`) and enrolled by
the invite. The family key is public. The directory URLs are defaults, as
overridable as a DNS resolver. An app that shipped a shared secret would
ship a credential every install of it shares.

**Reach cards.** Each box self-signs a small card — `key`, current `reach`,
relay, timestamp — under `talebox-reach-v1`. Beacons carry it; peers cache
it; the directory can carry it too. This is what makes an ISP change free:
membership and policy are the root's word and change rarely, while *where
I am right now* is the box's own word and changes whenever it likes. The
record's `reach` is only a seed. A peer uses a card only when the seed
fails, and only as addresses to dial, never URLs to fetch.

**Invites** are now `{family, secret, door?}`: the family key, a one-time
secret, and optionally one door to reach. No URL is required and none is
remembered; the invite's authority model is in `docs/replication.md`.

**Multi-family** falls out for free: an app's configuration is a list of
families, each a key plus a cached record. "Add a family" is a key, not a
server. The machine's status chrome can show which family a connection
belongs to the way it shows which island a path does.

**The family plane can stop needing WebPKI.** A box can prove possession
of its enrolled key in the handshake, exactly as lasna already does for
devices. Then TLS is a guest-door concern and family traffic is safe even
over plain HTTP between boxes. Optional, and a follow-on — but it is the
same "the record is the CA" sentence the wire already lives by.

### What a client stores

```
family key          (public, 32 bytes)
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
  box has `door = true`, the app reaches the family through a relay or
  tunnel (lasna's job).
- **The record is public.** Box keys, household labels and seed addresses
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

Superseded: `docs/talebox_federation.md` workstreams D (prefix ownership,
the ID is the route) and E (pens, checkout, demotion replay) — the parts
that made "who owns what" a permanent, per-dataset fact. The `home` claim,
`Doc::owner_of`/`owner_of_prefix`, `foreign()` in the front door, page-level
307s, `common::stage` and per-dataset prefixes for family data all retire
with them.

Kept, unchanged in spirit: the four-message wire (one message is renamed),
the pool's placement/heal/scrub/claims, entry union, the join ceremony and
tier delivery, the recovery kit, the safety screen's columns (they read
from the same seals), and every promise about durability and conflicts.

## Acceptance

The design is right when, on two real boxes in two households:

1. An app given only the family key (no URL) reaches a door, logs in, and
   keeps working when that door's address changes.
2. A box whose address changes publishes a reach card and peers keep
   dialing it — with no new record epoch and no root signature.
3. A directory that serves a week-old record is refused for rollback and
   repaired by the first box contact.
4. A record signed at one box fences the other within a beacon, exactly as
   today.
5. A `copies = "here"` dataset is never placed, and a blind box serves no
   plaintext even when asked.
6. `talebox doc show` — the CLI verb keeps its name — prints the whole
   family in one screen: boxes, policies, epoch, and what the last
   migration sign changed.
