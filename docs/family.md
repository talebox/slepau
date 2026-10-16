# The family — one key, one record, any box

How a family names itself, finds itself, and lets every box answer for
everything. This is the design of record for the half of the federation
chapter that was called ownership and routing: both are replaced by
replication and one signed file.

> **Status: built in waves, 2026-09-10 → 2026-09-12** (swept 2026-09-26 at
> `c79826f0`). The record, the merge engine and the cutover (C0–C4),
> discovery (W1–W8) and the client (F0–F7) landed; `docs/timeline.md` §2
> names what remains. It supersedes the federation plan's ownership half —
> owners, prefixes, pens and routing; the wire, the pool, entry union, the
> join ceremony and the recovery kit survive. `docs/replication.md` is the
> engine this record configures, and `docs/doc_format.toml` is the record's
> specification — **where this document and that file disagree about a
> field, the file wins; where an older document disagrees about who owns
> what, this one wins.**

## The stance

**A family is one root key and one record, and every member box is a
replica.** Nothing in the family's data plane has a home: the index is on
every member box, and the bytes are content-addressed and placed by
policy. An app knows a family — never a server.

- **Identity is a key.** A family's name *is* its root public key. The
  record is signed by it, so a copy can be checked against the name you
  already had — whatever served it is a phone book, not an authority.
- **Possession is a policy.** Nobody owns a dataset; the record may name
  one writer (`write = "ridif"`), and such a dataset is that writer's
  history.
- **Reachability is the box's own word.** The record seeds addresses; a
  box re-signs where it is right now, so an ISP change costs no ceremony.

### The words

| word | what it is |
|---|---|
| **family** | the union of boxes: one root key, one record |
| **box** | one machine running the binary |
| **record** | `family.toml` — signed by the root key named inside it |
| **epoch** | the record's fence. Monotone; a lower one is refused |
| **household** | the fire unit: boxes under one roof say one word; `facts`/`blobs` counts are households |
| **share** | relative disk a box offers to the pool. `0` takes nothing new, never counted |
| **at** | how to dial a box: seeds in the record, repaired by the box's own reach card |
| **fact** | one immutable, signed write (an entry, an op) |
| **seal** | a snapshot plus the writer marks it covers |
| **blob** | content-addressed bytes, placed by policy |
| **facts** | how widely a dataset's facts replicate |
| **blobs** | how widely a dataset's bytes are placed |
| **write** | who may write: `member`, `root`, or box names |
| **pin** | a dataset a box keeps whole beyond placement — facts, seals, the bytes they reach |
| **history** | how long seals are kept |
| **mobile** | a box that drives away: never counted, never waited on |
| **blind** | ciphertext only: never folds, serves, writes or signs |

Retired on purpose, in the **ownership** sense this document supersedes —
each named a mechanism of prefix ownership or of a placement doc that is
deleted or folds into a word above: *placement doc*, *node*, *owner*,
*pen*, *fence*, *home*, *prefix*, *stage*, *checkout*, *head*,
*high-water*, *caps*, *order*, *copies*, *reach*, *keep*, *door*,
*spread*. Several of these words name live machinery in a *different* sense
and do **not** retire: a dataset that names one writer keeps the pen's
fence (`common::fenced`, `common::stage`), a *reach* card is how a box says
where it is, and a *door* is an address to dial. "What this supersedes, and
what stays" below is where that line is drawn.

## The record

One root-signed file, carried by any box and any directory. Its syntax —
every field, every legal value, every default — lives in
[`docs/doc_format.toml`](doc_format.toml), the spec and the only copy of
it. What follows is the shape, and the rules one example can't show.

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
(the lower digest). There is no family name field — the name is computed
from the root key, the way a box's name is computed from its key.

The newest record a box has accepted is **the record in force**: every
check — enrolment, dialing, reach cards — reads it, and a stale copy
never displaces it.

**A box.** The table key is the box's name, derived from its key: a name
that doesn't derive is refused, so no box can answer for another's
identity. Beyond the fields themselves:

- `root` implies member; not being `blind` is what makes a box a member.
  A blind box never folds, serves, writes or signs. A box's key is its
  whole public identity — seals, reach cards, the wire handshake — so
  losing the key loses the post and eviction is an epoch bump.
- `household` is the fire: a box that says nothing is its own household.
- `at` is how the family dials the box. Placement hands a copy to a
  holder by dialing it, so a box the record cannot point at is never a
  counted home for bytes and never a door the record points anyone at —
  but it is still a member, since facts ride any connection. A reach card
  repairs a stale address, so an ISP change costs no epoch.
- `mobile` means never counted and never waited on; `pin` keeps a dataset
  whole beyond placement, and a pinned copy never counts toward `blobs`.

**Datasets.** A family that says nothing gets `facts = "everywhere"`,
`blobs = 2`, `write = "member"`, `history = "90d,12m"`:

| field | values | meaning |
|---|---|---|
| `facts` | `"everywhere"` · `"writer"` · a number | how widely the **facts** replicate, counted in households. `everywhere` = every member box |
| `blobs` | the same | how widely the **bytes** are placed, counted in households. A shortfall is amber, never a failure |
| `write` | `"member"` · `"root"` · a box name · a list | who may write. Several writers merge; one writer is one history, that box's own |
| `history` | `"90d,12m"` | how long seals are kept — a floor, not a schedule to delete on |

Lowering `facts` below `"everywhere"` is allowed and has a named cost:
only the boxes that hold the log can answer reads for that dataset. A
fact can arrive at any door — writes are local first — and a box that
isn't the writer carries it to the writer instead of folding it: the door
is a mailbox, not a co-author.

Dataset names are opaque and bare (`auth`, `chunk`, `samn`): nothing
parses them, and data bolted to one machine says so with `write`, not
with a prefix. A name from the old prefix world is refused, not migrated
(`docs/timeline.md`, the clean-install rule). One key per box, one domain
string per job: `talebox-wire-v1`, `talebox-head-v1`, `talebox-session-v1`,
`talebox-reach-v1`.

## Finding a family

The family's canonical ID is the root public key; the spoken name is a
proquint of its fingerprint — `losab_badub` — so a person can say it and
a link can carry the key.

**The directory is a phone book.** `GET /f/<key>` answers the newest
record it holds; `PUT` accepts a record whose root signature verifies and
whose epoch is higher than what it has. Any enrolled box may publish; the
directory cannot forge, because the record carries its own key — it can
only withhold. Listing is opt-in: an unlisted family is simply not
indexed, and the key remains the capability.

**The app's boot, in full.** It holds a root public key (typed, scanned,
or embedded in a per-family build — the key is public, so embedding is
harmless), asks a directory for the record, checks the root signature,
that the fingerprint of the record's root equals the key it asked for,
and that the epoch is not lower than the highest it has ever cached, then
dials the boxes the record names in `at`, in order. Unreachable directory
means the cached record, an unreachable box means the next, and first
contact with any real box delivers the current record — beacons fence by
delivery — so a stale record repairs itself (`docs/family_client.md`,
"Boot, key first").

**What never ships in an app is a secret**: the device key is generated on
install (`client::secret::DeviceKey`) and enrolled by the invite, the root
key is public, and the directory URLs are defaults, as overridable as a
DNS resolver.

**Reach cards.** Each box self-signs a small card — `key`, current `at`,
relay, timestamp — under `talebox-reach-v1`. Beacons carry it; peers
cache it; the directory can carry it too — a box publishes its own card at
`PUT /f/<key>/at` and a peer whose seeds are all spent — or whose record
names no road at all — reads it back at
`GET /f/<key>/at` before giving up, the road back for a box whose beacon
was never heard. This is what makes an ISP
change free: membership and policy are the root's word and change rarely,
while *where I am right now* is the box's own word. The record's `at` is
only a seed, and a peer uses a card only as addresses to dial, never URLs
to fetch.

**Invites** are `{root, secret, at?}`: the root public key, a one-time
secret, and optionally one address. No URL is required and none is
remembered; the invite's authority model is in `docs/replication.md`.

**Joining a box is a ceremony, and its tiers are key possession.** The
invite carries the root fingerprint, one live address, a one-use
enrollment secret and the tier; the joining box mints its keypair
locally, and a human holding root approves — the click *is* the epoch+1
signature. A **blind holder** has the record and the root public key, a
**member** adds the family key, **root** adds `secret.k`, and the family
key is sealed to the joiner's node key by beacons whose fingerprints must
agree (`docs/talebox_recovery.md`, §The keyring).

**Multi-family** falls out for free: an app's configuration is a list of
families, each a key plus a cached record. "Add a family" is a key, not a
server.
**The family plane can stop needing WebPKI**: a box proves possession of
its enrolled key in the handshake, exactly as lasna already does for
devices, so TLS becomes a guest-door concern. Optional and a follow-on,
but the device leg is built — RFC 7250 raw public keys over TLS 1.3,
mutual, admitted only when the peer's key is in the record
(`slepau/lasna/src/tls.rs`).

### What a client stores

```
root public key     (public, 32 bytes)
cached record       (signed, with its epoch)
device key          (secret, one per install)
session             (minted by any box, verifies at any box)
journal             (unchanged — writes are local first)
```

No server URL, no host, no port. "Where do I point?" stops being a
question, and with it `home`, prefixes and the whole 307-by-id layer
retire from the client's vocabulary.

## Honesty

- **A directory can withhold, never lie** — availability is the only
  thing a phone book can cost you, and the cache and first-contact repair
  bound it.
- **Someone must be dialable.** Replication removes homing, not NAT: with
  no address in the record the app reaches the family through a relay or
  tunnel, which is exactly what belongs in `at` when a box has no road of
  its own (lasna's job).
- **The record is public.** Box keys, household words and seed addresses
  are visible to anyone holding the key or a listing; a family that cares
  lists nothing and publishes only relay addresses.
- **The record names no people** — there is no user directory here, by
  design; rosters replicate between member boxes alone
  (`docs/replication.md`).
- **Losing the last copy of the root key loses the name**, and the
  recovery kit is the answer, as it already is for everything else.
- **Two records at one epoch are a fork**, and a deterministic tiebreak
  picks the same winner on every box.

## What this supersedes, and what stays

Superseded: prefix ownership, the ID as route, and the pen as a
permanent, per-dataset fact. The `home` claim, `Doc::owner_of_prefix`,
`foreign()`, page-level 307s and per-dataset prefixes retire with C4
(2026-09-12).
The pen's machinery does **not** retire: a dataset that names one writer
keeps the fence, `Doc::owner_of` — the one-writer answer, read by
`common::fenced` and, through `Doc::owner_maps`, by `Heads::bind_owners` —
and `common::stage`'s third answer (`common/src/stage.rs`, opt-in via
`TALEBOX_STAGE`), with `client::demote`. All of it retires when no dataset
names one writer; that is the exception `docs/replication.md` states, and
it is what keeps a campsite Pi writable.

**The wire survives as it is: one persistent authenticated connection
per peer pair, each side proving its node key; the record is the CA and
no WebPKI reaches the family plane.** Four messages plus one: `Doc`,
pushed on signing, fences by delivery — a live session whose peer a new
record no longer names closes at delivery, not at its next handshake;
`Beacon` (epoch, build, liveness, scrub stats, reach cards); `Head`,
accepted only from enrolled keys, where applying a record makes the
enrolled set exactly the record's keys plus the box's own, so a mis-signed
record cannot lock a box out of its own history; `Ping`, terminal — never
re-forwarded (hop count 1), so fanout cannot loop, and carrying `close_for_users`
and `wake` so a flip drops the far box's client sockets and a turn in flight lands
quiet on it too; and the one-shot `Key`
that delivers the family key at enrollment. One road between a pair is
enough — the side with no address of its own dials (`Doc::wire_between`);
blobs never ride the wire, they are pulled over HTTP against a holder.
Witnesses: `common/src/wire.rs` and `docs/matrix.md`'s blind hunts
(`a_peer_removed_from_the_doc_does_not_keep_its_live_session`,
`a_node_removed_from_the_doc_loses_its_say_but_its_history_stands`).

Kept, unchanged in spirit: the pool's placement/heal/scrub/claims, entry
union, the join ceremony and tier delivery, the recovery kit, the safety
screen's columns, and every promise about durability and conflicts.

## Acceptance

The design is right when, on real boxes:

1. An app given only the root key (no URL) reaches a box, logs in, and
   keeps working when that box's address changes.
2. A box whose address changes publishes a reach card and peers keep
   dialing it — with no new record epoch and no root signature.
3. A directory that serves a week-old record is refused for rollback and
   repaired by the first box contact.
4. A record signed at one box fences the other within a beacon.
5. A third box that declares tuvok's household does not count as a second
   home: `blobs = 2` still places its second copy in another household.
6. A `facts = "writer"` dataset is never placed, and a blind box serves
   no plaintext even when asked.
7. `talebox doc show` prints the whole family in one screen: boxes,
   policies, epoch, and what the last migration sign changed.
