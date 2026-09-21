# Talebox federation — implementation plan

> **The ownership half is superseded.** Workstreams D (prefix ownership,
> the ID is the route) and E (pens, checkout, demotion replay) have become
> [the family](family.md) and [replication](replication.md): one signed
> record decides policy, every box is a replica, and a single writer is a
> dataset that names one box in `write`. The record's own specification is
> [doc_format.toml](doc_format.toml). The wire, the pool, entry union and
> the join ceremony described here remain the plan of record; where the two
> disagree about *who owns what*, the new documents win.

Chapter 3 of [the federation plan](talebox_plan.md), scoped for building:
**the federation**. The itch is retired (chapter 1, the MVP — built, its
plan retired with it), one node is worth trusting
([chapter 2](talebox_family.md)); this
chapter makes *two or more* nodes one system — a signed doc that
decides, a wire that carries, a pool that spreads and heals, and
ownership that moves only by ceremony. It implements roadmap items
7–12, in that order, because that is their dependency order.

Everything below widens a mechanism chapter 2 already built; nothing
redesigns one. The deferred hooks were kept deliberately — this
document names each hook by file and turns it into work.

Definition of done is a walkthrough, not a feature list — see
[Acceptance](#acceptance-the-camping-trip).

## Where this stands

**M0–M5 are built** (family-key delivery, the last open leg of
workstream C item 4, landed 2026-09-07 — see there). What follows in
this document is the plan as
written, and it stayed accurate — nothing below was redesigned in the
building, which is the outcome the deferred hooks were for. Three legs
of the acceptance lane are named as pending rather than quietly
omitted; they are listed under the table and printed by `test fed` on
every run.

Validation as of this writing: **704 workspace tests + 138 in `common`,
0 failing**; `cargo fmt --check` clean in both trees; `nginx check` ok
on all six flavors; `yarn build` ok; and `test fed` green on two real
boxes — 11 M1 assertions plus 24 across the four walkthroughs.

**C4 then deleted the homing half (2026-09-12).** The `home` claim,
prefix routing at the front door, `foreign()` and page-level 307s are gone
(`c9129b9b`, `18ad25b4`, `0fed6d34`); `/x/{id}` resolves locally, and a
blob's holder is the only 307 left. `Fenced`, `common::stage` and
`talebox checkout` stay for a dataset that names one writer
(`docs/family_cutover.md` C4 item 3). The tables and prose below are the
plan as written before that; where they read as live, `docs/family.md`
and `docs/replication.md` win.

| | Landed | Notes |
|---|---|---|
| **M0** the doc | ✅ | `common::federation` (`Doc`, `SignedDoc`, `Fed`), `<pool>/fed/{doc,epoch}.json`, `talebox doc show\|init\|sign\|push`, first boot signs epoch 1. Node names are **one quint**, derived from the node key — `Doc::check` refuses a name its key doesn't derive, at signing and at acceptance alike, and likewise refuses a `[datasets.*]` policy whose `write` names something that isn't a box in the doc. The family root key is `K_ROOT`/`K_ROOT_PUB` — distinct from the publisher's `K_RELEASE`, and escrowed with everything else. |
| **M1** the wire, observed | ✅ | `common::wire` (the four messages, plus the one-shot `Key`, and every pure decision), `slepau/talebox/src/fed.rs` (the transport), `/fed/stream`, `fed/*` vreji records, the safety screen's three columns live. The two-node lane (`test fed`) runs M1's acceptance and passes. |
| **M2** the pool spreads and heals | ✅ | Rendezvous placement, spread-aware `ensure_durable`, `Pool::heal` with hysteresis + `Budget`, the freshness gate with teeth, the join ceremony, and the release wave (`Gate::satisfied`) were already in; the **HTTP blob plane** now closes it. `common::blob` (the signed-request arithmetic) + `slepau/talebox/src/blob.rs` (`GET /pool/blob/{address}`, `GET /pool/holds/{address}`, `POST /pool/claim`) is the real `Placer`: a claim goes over HTTP, the holder pulls the bytes itself and re-derives the address before writing them, so a blind holder verifies every byte. The seal now ranks over `Doc::placement_nodes()` with the doc's per-dataset policy, and `slepau/talebox/src/heal.rs` runs the census on a cadence. The lane asserts M2's own sentence: **a blob sealed at north appears at south, with no human.** |
| **M3** the ID is the route | ✅, then mostly deleted | The `home` claim, doc-driven routing, `/x/{id}` and `Fenced` were in; **member-only 307 blob redirects** land with the blob plane, computed from `Doc::serving_holders` and never `holders_of`. C4 (2026-09-12) then deleted the homing half — the `home` claim, prefix routing and page 307s are gone (`c9129b9b`, `18ad25b4`, `0fed6d34`), `/x/{id}` resolves locally or 404s, and `Fenced` stays for a dataset that names one writer. Blob 307s stay. Pinned: a 307 never lands on a blind holder, and a blind box refuses a plaintext path even when asked. |
| **M4** pens move like they mean it | ✅, for a dataset that names one writer | `talebox checkout <dataset> --to <node> [--dead] [--dry-run]`, which **refuses a flip it cannot fence** — deliverability means the old owner beaconed the new epoch back, not that a frame left the box. `close_for_users` fires at doc receipt in the owning service, narrowed to the datasets whose owner actually changed. Ex-owner demotion replay is `client::demote` (fast-forward / conflict copy / duplicate, at most one copy per resource per reunion, property-tested over divergent tails). Shared-stage mode is `common::stage` + `pool::head::Pen`: opt-in via `TALEBOX_STAGE`, writes journalled durably and acked **provisional, never durable**, badged in chunk's views — and a stage **refuses to publish a head**, pinned three ways. It survives as the one-writer mailbox's local posture: a member-writable dataset folds at any door (C2) and never stages, and C4 removed its multi-writer reachability (`docs/family_cutover.md` C4 item 3). |
| **M5** the walkthroughs, as tests | ✅ | `test fed` runs M1's eleven assertions and the plan's four failure walkthroughs against two real boxes on the `fed_north`/`fed_south` lanes, through each lane's *rendered* nginx rather than the binary's socket. `test fed --m1` is the ~70s smoke. Three legs are printed as **pending** rather than silently skipped — see below. |

### The three pending legs, named

`test fed` prints each of these on every run, with the reason and the
thing that would make it reachable. A walkthrough encoded up to its
last leg and then quietly stopping is a passing test that asserts
nothing, which is worse than no test: it reads like coverage.

- **Walkthrough 2's deadline** — that a session stops working at its
  token's TTL. The TTL is the box's `max_age` setting (`auth/src/db/data.rs`,
  a day by default), and a lane can neither wait a day nor move the clock
  of a box it didn't start with a faked one. `auth`'s own tests pin expiry;
  what is federation-specific (that the *other* household honours it)
  wants a mintable short-TTL session, which is an auth change.
- **Walkthrough 3's staging leg.** Shared-stage mode only takes a
  *journalled* write — a write with no client-minted op id cannot be
  replayed idempotently, so it is fenced exactly as before — and the
  only door carrying one is chunk's socket. The lane speaks HTTP, so
  it sees the fence and not the third answer. Driving it wants the
  headless client `test e2e` already builds, pointed at a box booted
  with `TALEBOX_STAGE=1`.
- **Walkthrough 4's replay.** The trigger is real and fires in the
  lane; the *tail* is not. A node's own accepted writes go into its
  service's DB and are journalled nowhere a demotion can read them, so
  `fed::Node::replay_owed` finds no `<pool>/demote/<owner>/` and
  reports 0/0/0 — which it says out loud rather than dressing up as
  "nothing was lost". Reconstructing the tail from sealed snapshots
  past the new owner's last head is named in that function and is not
  built. What *is* built now is the other half both drains needed:
  canon is `talebox::canon`, the newest head the doc's owner signed,
  reassembled through the pool's own recovery path — so a run the
  owner will take cleanly is forecast as a fast-forward instead of as
  a copy. Where there is no doc, no head from that owner, or a blob
  this box doesn't hold, it degrades to **guessing nothing** and every
  run becomes a conflict copy again, which is the safe direction
  (visible, loses nothing) where a wrong fast-forward would silently
  overwrite.
  **Ruling, re-ratified 2026-09-07: keep it degraded.** Reconstructing
  the tail from sealed snapshots is a build this paragraph already
  names honestly, and FED-4 has since shrunk the window it would
  cover: a flip now takes force only once the node losing the pen has
  confirmed the doc — the CLI's `checkout` hands it to the node running
  on the same box and waits for its word, the web flip waits for the
  *named* old owner's beacon before anybody else hears the doc, and a
  socket that lagged past the pen move's close still closes on its next
  re-check — so an ex-owner acks nothing into the window between the
  signature and its fence. What stays degraded is the tail an ex-owner
  accepted *before* the doc reached it at all (a partition, or a box
  attested dead that wasn't): still journaled nowhere, still reported
  as 0/0/0 out loud.

Two smaller things that are built but not yet load-bearing:
`NodeKey::sign_as` is belt without braces (the refusal is enforced in
`Heads::accept`, which every published head passes), and a heal pass
measures against the doc's *default* policy because a blob doesn't
carry the dataset it was sealed under — a dataset with a stricter
override is topped up by its next seal instead.

lasna's device-leg TLS (workstream B item 7) **is built**: RFC 7250 raw
public keys over TLS 1.3, mutual, admitted only if the peer's key is in
the doc — the doc is the CA, and no WebPKI reaches this plane.
`LASNA_SECRET` demotes to belt-and-braces, checked inside TLS.
`LASNA_TLS` defaults to `auto` (wrap iff this box holds a doc enrolling
its own key), and the relay demuxes plaintext from TLS on one peeked
byte so a fleet can be upgraded without a flag day. What only a real
network can confirm is unchanged: NAT traversal through the relay,
handshake cost on a Pi, and behaviour against a genuinely half-upgraded
fleet.

## Scope

| In | Out (deferred to / refused) |
|---|---|
| Placement doc: TOML, root-signed, epoch-fenced; `common::federation` (`load`, `verify`, `owner_of`, `holders_of`) | consensus, automatic authority movement (refused forever) |
| The wire: one authenticated connection per peer pair; `Doc` / `Beacon` / `Head` / `Ping` | a broker, blob proxying (refused) |
| `fed/*` vreji records + `talebox status`; the safety screen's K-health / replica currency / build skew columns go live | — |
| Pool multi-node: rendezvous placement, remote holders, scrub/heal with hysteresis, rate-limited onboarding drains | `parity:k+m` (triggered deferral: ≥3 households *and* the disk bill hurts) |
| Node invites + join ceremony + key tiers (blind holder / member / root) | per-household sealing keys, guest pools / mutual blind holding (triggered deferral: a real trust boundary) |
| The release wave goes federation-wide: readers-first, owner-last, beacon-gated | — |
| Blob 307 redirects, `/x/{id}` universal links, `Fenced` middleware — the prefix/home half (prefix ownership, the `home` claim, doc-driven routing) is deleted 2026-09-12 | cross-node transactions (refused) |
| Checkout/return ceremony (`--dead` flip), ex-owner demotion replay, shared-stage mode (the Pi) | automatic failover (a third-node lease, only if ever truly needed) |
| lasna device leg TLS keyed by doc-delivered node keys (the `TODO(ch3)` in `device.rs`) | WebPKI on the wire (the doc is the CA; WebPKI stays a guest-door concern) |
| Onboardings float: tavla / progra / lanli / dacru in whatever order they're wanted | their own repos' work — only the seams here are scope |

Three scope honesty lines, said here rather than discovered later:

- **Two households survive the fire, not the failure after it.**
  `copies:2` × `spread = "households"` puts one copy in each house; a
  fire leaves one copy and no second household to heal into. The
  safety screen stays amber until a third household or `copies:3` —
  this chapter makes the amber *accurate*, it does not make it green.
- **The wire is a control plane, ~2 KB messages.** Blobs never ride
  it — they are pulled over HTTP against the holder, 307 semantics,
  because TBs don't ride middlemen. If a message wants to grow past a
  doc, a head, a beacon or a ping, it is in the wrong plane.
- **Ownership flips are ceremonies, never reactions.** Nothing in this
  chapter moves a pen automatically. Scrub moves bytes; humans move
  pens; the CLI refuses a flip it cannot fence (deliver the new doc to
  the old owner) unless a human attests death (`--dead`).

## What exists today (what we build on)

Chapter 2 landed in full (commit `5cfa001` and after), and left every
chapter-3 seam named in the code:

- `pool/src/head.rs` — node-signed heads (`NodeKey`, minted at pool
  init — deliberately *not* the root key, so the join ceremony adds
  keys to a doc instead of redesigning signatures), per-dataset `seq`
  high-water, and the epoch byte already in `Head` and `HighWater`
  (always 0, non-zero refused with `FromTheFuture` — a pinned test).
  `Heads::new(root, node)` verifies against one key today; the doc's
  enrolled set replaces that argument without moving anything else.
- `pool/src/lib.rs` — `ensure_durable(addr, policy, nodes)` already
  takes a node list; `Node { key, household }`, `Spread::Households`,
  `Durability`/`Shortfall` as reported state. `rank()` is the named
  rendezvous seam ("`score = blake3(address ‖ node.key)`, descending —
  and no caller notices"); `place()` is the named remote-holder seam.
  `Budget` already rate-limits (a Pi's first seal doesn't look like a
  hang) — onboarding drains reuse it.
- `pool/src/release.rs` — the release channel, self-update, crash-loop
  rollback, and `Gate { beacon, readers }`: "chapter 3's beacon seam,
  deliberately inert."
- `slepau/vreji/src/safety.rs` — the safety screen with its
  federation columns *named, not forgotten* (`Deferred`: K-health,
  replica currency, build skew — pinned by a test that says so).
- `slepau/talebox/src/first_boot.rs` — the create ceremony (root key,
  pool, escrow, epoch-1 shape); the join flow is documented as "not
  built here". `src/web.rs` + `build.rs` — the front door routes
  itself from `config/routes.toml` (one table, two consumers); the doc
  adds a *runtime* layer for foreign prefixes on top of the build-time
  local table — deleted by C4 (2026-09-12); `/x/{id}` resolves locally.
- `slepau/chunk/src/socket.rs` — durable-ack carries `seq`; the
  comment names the upgrade: "'sealed locally' → 'K replicas hold it'
  without the journal logic or the protocol fields moving."
- `slepau/auth` — tokens are `public::verify` with `K_PUBLIC` alone,
  `aud = "talebox"`, host binding gone: the first cross-node 307
  already works token-wise. `User.claims` is an open `BTreeMap` — the
  `home` field is a claim, same pattern as `caps` — deleted by C4
  (2026-09-12). Revocation watermark (`revoked_at`) is honoured by every
  service.
- `slepau/lasna` — hardened per `TO_FIX.md` (items 1–6 fixed);
  `device.rs` carries the one deliberate deferral:
  `TODO(ch3): wrap this leg in TLS (rustls) keyed by doc-delivered
  node keys.` `tokio-rustls` + `webpki-roots` are already workspace
  deps (the client core uses them).
- `common/src/socket.rs` — `ResourceMessage` with `users` scoping and
  `close_for_users` (the flip's session-drop mechanism, already
  tested); `common/src/node.rs` — `Slepau::bind/run`, the one wiring
  both the dev binaries and the talebox bin share.
- `client/` — journal (op-ids, base-version, awaiting-durable tail,
  idempotent re-drain), conn, cache: the crate the ex-owner demotion
  and the shared stage consume verbatim — written once in chapter 1
  for exactly this reason.
- `pool/src/exit.rs` — `export`/`import` *is* sneakernet seeding;
  nothing new is needed to seed a multi-TB archive at the cousin's.

## The chapter-3 slice

```
	 household north                      household south
	┌─ tuvok (talebox bin) ─────┐        ┌─ kilim ────────────────┐
	│ auth ▪ chunk ▪ kurji ▪ …  │  wire  │ auth-verify ▪ replicas │
	│ pool ── heads ── doc ─────┼════════┼── doc ── heads ── pool │
	│   epoch 48, signed root   │ 4 msgs │   epoch 48, verified   │
	└───────────┬───────────────┘        └───────────┬────────────┘
	            │ front door: own ids local,        │
	            │ a blob 307s to its holder         │
	         clients                              clients
	              blobs: HTTP pull, member holders only
```

One file decides (the doc), one key proves (root signs it, node keys
sign heads), one wire carries (four messages), one pool keeps (now
spread by math). Every box runs the same role-less binary; the doc is
its entire role config.

## Workstreams

A first (everything reads the doc). B rides A; C rides B; D rides A+B;
E rides C+D. F floats throughout.

### A. The doc — `common::federation` (item 7)

The placement doc from the plan, verbatim (`epoch`, `[nodes.*]` with
`addrs`/`node_pk`/`household`/`caps`/`weight`/`pin`, `[datasets.*]`
exceptions, `[policy.default]`). Useful even single-node: first boot
already signs "epoch 1, a federation of one" in spirit — now it does
so in fact.

1. **Format + signature.** TOML body, signed by the root key over a
   domain-separated byte payload (`talebox-doc-v1` — the
   `Head::signing_payload` pattern, reused not re-invented; serde
   field order is not a wire format). The signed doc is a pool-style
   JSON envelope `{doc, sig}`, stored beside the pool
   (`<pool>/fed/doc.json`), `.part`-then-rename like everything else.
2. **Epoch fencing.** The doc's `epoch` is a `u64` counter; each node
   persists its highest-seen epoch (`<pool>/fed/epoch.json`, beside the
   high-waters it already writes) and refuses lower docs — without
   that byte the control plane has a replay attack. Distinct from and
   unrelated to `Head.epoch: u8`, which stays the *key* epoch reserve
   (always 0 until per-household keys) — the two are named apart in
   code and doc so nobody ever conflates them.
3. **The API**: `load()`, `verify(root_pk)`, `owner_of(dataset)`
   (`owner_of` today is exactly the record's single `write`;
   [the family](family.md) superseded this workstream's prefix rule —
   a name says nothing about ownership),
   `holders_of(addr)` (rendezvous over the doc's nodes — the one
   implementation, which `pool::rank` calls), `members()` /
   `blind_holders()` (key tiers by `caps`). Dispatch stays sync;
   `common/src/socket.rs` is untouched.
4. **Dataset grammar: bare, reversed by the family.** This plan proposed
   names become `prefix/service`; [the family](family.md) settled the
   opposite — a name is **bare** (`chunk`, `auth`), and a
   `<prefix>/<service>` name is refused by the clean-install grammar
   (`pool::Heads::check_name` is one segment of `[a-z0-9_]{1,32}`;
   `docs/family_cutover.md` C0.2). Ownership never lived in a name: it is
   the record's `write`, bound through `Heads::bind_owners`.
5. **CLI + screen**: `talebox doc show|sign|push` (sign = epoch+1,
   root key required); the ceremony pages in auth's admin land with
   their mechanism (workstream C's join, D's flip). First boot's
   create path now writes the epoch-1 doc it already prints.

Tests: sign/verify round-trip, lower-epoch refusal, `owner_of` (the
single-`write` rule), a dataset no `write` names = local, tampered doc
refused, the epoch file survives a crash between write and use.

### B. The wire — four messages, one connection (item 8)

One persistent authenticated connection per peer pair, carrying
`Doc` / `Beacon` / `Head` / `Ping` — plus the one-shot `Key` that
delivers the family key — replacing what would otherwise be
four protocols. Observability ships *with the first replica, not
last*: operating a replica blind is how families lose data silently.

1. **Transport**: a websocket on the node's own front door
   (`/fed/stream` in `config/routes.toml`, so both nginx lanes and the
   binary's door route it identically). Server side is axum's ws
   (already everywhere); dial-out side reuses `client/`'s
   `tokio-tungstenite` + rustls stack. Handshake is node-key mutual
   proof: each side signs a random challenge with its `NodeKey`, the
   other side checks the pubkey against the doc. No WebPKI — the doc
   is the CA; a lower-epoch peer is answered with the newer doc
   (fencing by delivery). The wire lives in the `talebox` bin as a
   node-level task (a solo dev service has no peers); `common` carries
   the message types and a `WireHandle` services consume, mirroring
   `ResourceSender`.
2. **`Doc`** — pushed on signing; receiver verifies, persists, fences.
   An owner that reads a doc where it no longer owns a dataset stops
   accepting writes immediately (workstream D's middleware). And a live
   fed session held by a peer the new doc no longer names is closed at
   delivery — removal takes effect the moment the doc lands, not at the
   peer's next handshake.
3. **`Beacon`** — epoch + build + liveness + scrub stats, periodic
   (ride the existing 20s ping cadence). Feeds peer-down detection,
   the safety screen, and the release gate (`pool::release::Gate`
   comes alive: `readers` counted from beacons).
4. **`Head`** — dataset head updates; receiver runs
   `Heads::accept` against the doc's enrolled keys (the `node`
   argument generalizes from one key to the set — the seam named in
   `head.rs`). Applying a doc makes the enrolled set **exactly** the
   doc's keys plus the box's own (the own key survives every doc, so a
   mis-signed doc can't lock a box out of its own history): a node the
   doc no longer names has no say from that moment — its fresh heads
   bounce — while what it published while enrolled stands. High-water
   still refuses rollback, and a duplicate or equal-seq head is an
   error too (`StaleSeq`), never a silent no-op; recovery takes the
   highest verified `seq` across reachable holders.
5. **`Ping`** — cross-node `ResourceMessage` fanout, loss-tolerant
   (clients re-request views) and **terminal**: applied to the local
   `ResourceSender`, never re-forwarded (hop count 1), so fanout
   cannot loop. Ownership flips reuse `close_for_users` verbatim to
   drop client sockets so apps reconnect to the new owner.
6. **Observability**: every sync, epoch observation, fence, remote
   scrub result is a vreji record under `fed/*` keys
   (`RecordValues::parse` already skips foreign schemas), union-merged
   across nodes like any series. `talebox status` reads the merged
   view; `safety.rs` retires its `Deferred` struct — K-health, replica
   currency and build skew become real columns (and the
   named-not-forgotten test flips into the columns' own tests).
7. **lasna's deferred TLS** lands here, not separately: the device leg
   wraps in rustls keyed by doc-delivered node keys (the `TODO(ch3)`),
   and `LASNA_SECRET` demotes from the only auth to belt-and-braces.
   WireGuard retires as the documented confidentiality stopgap.

Tests: handshake refuses an unenrolled key; a stale peer is fenced by
doc delivery; a ping never travels two hops (pinned, not assumed);
`Head` over the wire hits the same high-water refusals as local; a
dropped wire reconnects with backoff and re-syncs heads by high-water
comparison, not by replay.

### C. Pool multi-node — spread, heal, join, wave (item 9)

The pool's contract does not move: `ensure_durable(addr, policy,
nodes)` keeps its signature; this workstream replaces two private
bodies and adds the loop.

1. **Rendezvous placement**: `rank()` becomes weighted rendezvous
   hashing over the doc's node list (weights + `spread` from the doc)
   — every node independently computes the same top-K holders per
   blob; no coordinator; doc changes move ~1/N of blobs. `mobile`
   nodes are excluded: **pins hold, never count** — otherwise the pool
   believes blobs are safe and then the Pi drives away.
2. **Remote holders**: `place()` on a foreign node becomes a claim
   over the wire + an HTTP blob pull *by the holder* (holder fetches
   from a node that has it — blobs never ride the wire). Blob GET is a
   new pool endpoint on the front door, node-key authenticated;
   everything self-verifies by address on arrival, so a keyless
   (blind) holder verifies every byte it stores.
3. **Scrub and heal**: the chapter-2 scrub loop grows the heal half —
   enumerate, verify, copy until policy is met — with hysteresis
   ("missing for X before repairing", so a reboot doesn't
   re-replicate TBs) and rate-limited drains onto new nodes
   (`Budget`, reused). Lazy repair is never the mechanism. GC's
   freshness gate now has teeth: sweep runs only while *every* owner's
   head is younger than the grace window — a partition pauses sweeps,
   never marking; GC starvation during a long partition is the
   accepted cost. Pins are reachability closures
   (`pin = [{ dataset, closure }]`): heads plus everything reachable,
   optionally across service references — always extra copies, never
   trusted for K.
4. **Join ceremony + invites + key tiers.** The `[j]oin` branch of
   first boot, finally: invite = root-key fingerprint + one live
   address + single-use enrollment secret + tier, pasteable or QR
   (the chapter-2 invite plumbing generalizes from users to nodes).
   The joining node mints its `NodeKey` locally; a human holding root
   approves in auth's admin — the click *is* the doc signature
   (epoch+1). Tiers are key possession: **blind holder** (doc + root
   pubkey — holds and verifies ciphertext, serves nothing plaintext),
   **member** (+ family key — materializes, serves reads, standby),
   **root** (+ `K_SECRET` — mints, signs; the key never travels).
   Keys beyond the doc arrive over the enrolled channel per tier.
   The invite ceremony says the custody line out loud: if you
   wouldn't hand them the family albums, invite their node as a blind
   holder. Escrow object #0 spreads with the pool automatically the
   day the second node joins — the ceremony doesn't change.

   **Key delivery — built 2026-09-07 (FED-1, decision D1).** What
   travels is `family.k` and nothing else: `root.pub` rode the invite,
   `root.k` never travels. *Sealed how:* it rides the wire as
   `Wire::Key` (`common::wire::SealedKey`) — the 32 bytes sealed to
   the joiner's **node** key by an ephemeral X25519 exchange against
   that Ed25519 key in Montgomery form, a `blake3` `derive_key`, and
   XChaCha20-Poly1305 with the sender's name, the doc epoch and the
   recipient's key under the tag (`pool::seal::FamilyKey::seal_for`);
   the whole envelope is Ed25519-signed by the sender under its own
   domain string (`talebox-family-key-v1`), so a receiver checks a
   name it can look up in the doc before it touches the ciphertext.
   *When:* the box that signs the approval hands it to the wire right
   behind the doc — if, and only if, the tier the **signed** doc
   records for that node is member or root, so a blind holder never
   has a message built for it. A joiner is not on the wire at
   approval (it has no doc to dial with), so **the retry is the
   beacon**: every beacon carries `family_key`, a keyed-blake3
   fingerprint of the key the box seals under, and the box holding
   `root.k` answers any member- or root-tier peer whose fingerprint
   differs with the sealed key on that same connection — once per
   beacon it hears, until they agree. A member that was off for the
   approval is caught the same way; nothing is queued. *Who is
   believed:* a key is taken only from a sender the doc records at
   root tier (the pen vouches for tiers, so it is the one box a member
   takes the household's key from), signed by the key the doc records
   for it, sealed to this box; and a box holding `root.k` never takes
   one. *What the joiner does with it:* it booted on a key it minted
   and sealed its first empty snapshots under it, so the pool
   **retires** that key (`family.k.retired`, kept for unsealing only)
   and seals under the household's from then on, on disk and in
   memory; a second, different key is refused out loud with a
   `fed_key` record and a sentence saying what to do. Pinned by
   `it/join_ceremony.rs::an_enrolled_member_ends_up_holding_the_keys_its_tier_promises`
   (the joiner's `family.k` equals the root's, byte for byte; a blind
   holder's stays its own), `fed/tests.rs` (the beacon answer, the
   blind holder, who is believed), `auth::fed::tests` (the approval
   send) and the seal round-trip and refusal tests in `pool::seal` and
   `common::wire`.
5. **Durable-ack earns its meaning.** The durable sequence upgrades
   from "sealed locally" to "K replicas hold it": the `sealed`
   resource broadcast waits on `ensure_durable` reporting no
   shortfall (single-node behaviour unchanged — `[self]`, shortfall
   reported, seal still bumps). Journal logic and protocol fields
   don't move — the chunk `socket.rs` comment, cashed in.
6. **The release wave**: `Gate` gates on beacons — readers-first,
   owner-last, self-scheduled, grace-limited so a dead peer can't pin
   the fleet. A node that owns nothing updates on sight of the head;
   an owner waits until every holder of its datasets beacons the new
   build. Format versions already ride heads (chapter 2), so old code
   refusing future snapshots is a `FromTheFuture`, not a mystery.
   Build skew is a safety-screen column, accepted at this scale.

Tests: rendezvous stability (doc ±1 node moves ~1/N addresses, pinned
with a fixture); spread honoured across households; a mobile node
never counts toward K; heal waits out hysteresis; the freshness gate
blocks sweep during a simulated partition; join end-to-end against a
throwaway second node; the wave orders reader-before-owner.

### D. Prefix ownership live — the ID is the route (item 10; **deleted by C4, 2026-09-12**)

1. **`home` claim** in auth (`User.claims`, the `caps` pattern —
   respecting `style.md`'s debug/release serde notes): the node whose
   prefix a user's fresh IDs carry and where their journals replay by
   default. Clients still mint offline — home is the serializer that
   validates at replay, not the birthplace of the ID.
2. **Doc-driven routing at the front door.** `web.rs` keeps its
   build-time table for local services and gains a runtime doc layer:
   an ID whose first quint names a foreign node routes to that owner
   — page requests proxy or 307 per the doc's `addrs`. One routing
   rule, total; the nginx lanes stay dumb TLS fronts proxying to
   `TALEBOX_WEB_SOCKET`, so nothing is rendered twice.
3. **307 blob redirects, member-only.** Media blobs redirect to a
   *member* holder, never proxy — TBs must not flow through a
   middleman, and serving means unsealing: the client-facing 307 set
   is the member-tier subset of a blob's holders (durability placement
   counts every holder; serving placement counts keys). This is where
   chapter 2's "member-only serving, decided now" is finally
   exercised — and it already works token-wise because host binding
   died in the token switch.
4. **Universal links**: `/x/{prefix-id}` resolves at any node — 307 to
   the owner or served from a local replica. One scheme for every
   resource in every slepau; one shared resolver component in
   `web/common` renders foreign ids inline (media in chunks, chunks in
   tavla). Joins `config/routes.toml` under `front`, so every door
   answers it identically.

   **As built (2026-09-07), half of each sentence — and the homing half
   deleted by C4 (2026-09-12).** "One scheme" holds
   at the door — `/x/{id}` is the whole URL — but a foreign id no longer
   307s to an owner: it resolves locally or 404s, and local resolution is
   not one resolver:
   `slepau/talebox/src/web/resolve.rs` asks each kind's public face in turn (chunk's
   `/page/{id}`, then kurji's `/kurji/{id}`) with the caller's own
   headers and serves the first face that answers, as it came — in
   place, no redirect; a 400 is "not this kind's shape", a 401/403/404
   that kind's own refusal, an unknown id `Nothing here answers to
   {id}.` The kinds are a list in code, not `routes.toml`, and kurji's
   face is the bytes (it has no per-id page). The shared component,
   `web/common`'s `Resolve.svelte`, renders *local* ids inline; its
   307-following phase — foreign ids inline — was dropped with prefix
   routing (`docs/ui/plan.md` §Resolve). "Served from a local replica" was
   not built before C4: a foreign id always went to the owner, and now it
   simply resolves here.
5. **`Fenced` middleware in `common`**: `owner_of(dataset) != me` →
   serve reads, refuse writes — `Err(Fenced)` on socket messages
   carrying `value`, the same guard as an axum layer. Wired to doc
   receipt: fencing is what makes flips safe, so it lands with the
   first flip, not after it.

Tests: the front door's decision-table tests grew the doc layer and then
lost it (a foreign prefix is gone; every id resolves locally or 404s); a
fenced node refuses a socket write and an HTTP write with the same error;
`/x/{id}` resolves locally, foreign ids included, and a link to nothing
404s; a 307 never lands on a blind holder (pinned).

### E. Stages beyond clients — moving pens, returning owners (item 11; the multi-writer half was deleted by C4, 2026-09-12 — the one-writer mailbox keeps them)

All three consumers of the client crate that aren't the app, in
ascending order of ceremony:

1. **Ex-owner demotion replay.** A fenced node that returns after
   failover diffs its divergent tail against canon and replays it
   through the journal: fast-forward or conflict copies, never silent
   loss. The "loss window" becomes a conflict-copy window — this is
   walkthrough 4, and it is the reason the journal was written once in
   Rust in chapter 1.
2. **Checkout/return ceremony**: `talebox checkout <dataset> --to
   <node>` — the prevent posture, elected knowingly for long
   relocations. The CLI refuses a flip it cannot fence (deliver the
   new doc to the old owner over the wire); the one override is
   `--dead`, a human attesting death — flipping away from a corpse
   can't split a brain that isn't there, and if the corpse was merely
   sleeping, item 1 is the net. `close_for_users` drops the moved
   dataset's client sessions so apps reconnect to the new owner.
   Screens: the flip page in auth's admin, disabled unless deliverable
   or attested.
3. **Shared-stage mode** — the Pi at the campsite: accept writes for
   an unreachable owner, journal them durably (op-id + base-version),
   serve the optimistic local view with pending entries badged, replay
   FIFO on reconnect with per-resource coalescing. A stage never
   publishes heads, never merges, never claims ownership — authority
   is what splits brains, and the stage carries none. Phones' existing
   tokens verify against it offline (`K_PUBLIC` is everywhere).

Tests: demotion replay produces fast-forwards and conflict copies,
never a lost write (property test over divergent tails); a checkout
during a partition is refused without `--dead`; the stage's journal
drains as `duplicate` on re-drain; a stage refuses to publish a head
(pinned, because it is the load-bearing refusal).

### F. Onboardings — these float (item 12)

Named so their seams stay honest, not scheduled here: **tavla**
(needs nothing federated; its dataset is bare `tavla` like everyone's —
not `prefix/tavla`, per workstream B item 4 — and `execute` stays
claims-gated), **progra** (nearly a pure
pool client — objects are blobs, refs are heads), **lanli** (after
workstream B: it is the wire's first fanout customer, consuming the
same terminal pings apps do — if the ping's shape can't carry it, fix
the ping, never add a broker), **dacru** (a client forever — consumes
the journal crate + lasna; pins are read caches, never in the doc).

Chapter-2 loose ends ride along where they belong: APK signing keys
(the lane refuses rather than ships unsigned — unblocked by minting
keys, an errand not a design), the public-media flip for embedded
images (chunk telling kurji what a public page references), and the
"blip and toast" self-update test (workstream C's throwaway second
node makes it automatable).

## Milestones

Each lands independently and leaves the stack shippable.

**M0 — the doc.** Workstream A. *Accept:* first boot writes a signed
epoch-1 doc; `talebox doc show` prints it; a lower-epoch doc is
refused with a clear error; `owner_of` answers the default rule and
the exception; single-node behaviour is otherwise byte-for-byte
chapter 2's.

**M1 — the wire, observed.** Workstream B. *Accept:* two dev nodes
hold one connection; a doc signed on one fences the other ~instantly;
heads propagate and refuse rollback; a ping re-requests a view across
nodes and never loops; `talebox status` answers "is my replica
current?" from merged `fed/*` records; the safety screen shows real
K-health/currency/skew; lasna's device leg speaks TLS keyed by doc
node keys.

**M2 — the pool spreads and heals.** Workstream C. *Accept:* a blob
sealed at north appears at south per policy without a human; pulling
a disk → heal restores K after hysteresis, rate-limited; a join
ceremony takes a blank box to blind holder with one root click; the
durable-ack tail clears only at K; a release head moves the reader
node first and the owner last; the safety screen goes green on
`copies:2 × households` for the first time.

**M3 — the ID is the route.** Workstream D. *Accept:* a note created
at north opens from a client pointed at south (it resolves locally); a
media blob 307s to a member holder and never to a blind one; `/x/{id}`
resolves at any node; a fenced node refuses writes with `Fenced` and
serves reads. The `home`-prefix leg is deleted (C4, 2026-09-12).

**M4 — pens move like they mean it.** Workstream E. *Accept:*
checkout/return round-trips with clients dropped and reconnected; a
flip during a partition is refused without `--dead`; a dead owner's
replacement serves within doc-propagation time; the returning corpse
fences, demotes, and replays its tail as conflict copies — walkthrough
4 verbatim; the Pi runs the camping trip.

**M5 — the walkthroughs, as tests.** The plan's failure walkthroughs
1–4 and the camping trip encoded in `test e2e`'s two-node lane, so
the acid tests stop being prose.

## Acceptance — the camping trip

The plan's worked example, run as a checklist against real hardware
(two boxes, one Pi, two phones). The chapter is done when all nine
pass:

1. Before: `pin tuvok/chunk` with media closure onto the Pi — a
   placement line, no ceremony; closure completeness visible on the
   pin screen.
2. At the campsite (no WAN): phones' existing tokens verify against
   the Pi offline; campers see each other's new notes; the packing
   list works; edits made at the Pi are provisional and badged (the
   shared stage is the one-writer mailbox's posture now, C4 item 3).
3. Return: journals drain — replication catch-up, not reconciliation;
   at most one conflict copy per resource per reunion.
4. A disk dies at south → the pool heals to K on its own; nothing
   durable-acked is lost; the safety screen narrates the whole arc.
5. The auth box dies → every session keeps working to TTL; recovery
   ceremony on new hardware (escrow + sealed export) restores mints;
   epoch+1 signs.
6. The WAN drops between households → both sides write on their own
   LANs (any member door folds a `write = "member"` dataset); shared
   data reads from the local replica or a local pool copy; no split
   brain, only staleness and stickies.
7. A dead owner returns after a `--dead` flip → fences, demotes,
   replays; nothing silent is lost.
8. A release: pointed at `stable`, the reader node updates first, the
   owner last, a deliberately broken build rolls back — across both
   households, no human scheduling.
9. `talebox export` at north → `import` at a brand-new third
   household → heal drains into it rate-limited; the safety screen's
   amber (two households) finally goes green.

## Validation

Per repo rules, each touched crate: `cargo check -p <crate>`,
`cargo fmt --check`, `cargo test -p <crate>`; `yarn build` in `web/`;
`nginx check` for the `/fed/stream` and `/x/` routing additions;
`app check` for the shell. New coverage as listed per workstream,
plus:

- **A two-node e2e lane.** `test e2e` today drives one node; this
  chapter needs `stack`/e2e to spawn two talebox bins with separate
  pool/DB dirs and distinct port offsets (the lane-offset mechanism
  in `config/routes.toml` already exists — add a `fed` lane rather
  than inventing a harness). This is M1's first deliverable, not an
  afterthought: every subsequent milestone's acceptance runs on it.
- Rendezvous placement gets a *fixture* test (addresses → holders
  pinned), so a hashing change can never silently re-place the world
  — the chunker-parameters lesson, reapplied.
- The wire gets loss tests (dropped, reordered, duplicated messages)
  — pings are loss-tolerant by design; prove it.

## Risks and open questions

- **The doc's `addrs` vs. reality.** Dialing peers needs reachable
  addresses; households behind NAT reach each other through lasna.
  The wire must dial through lasna's tunnel exactly like clients do —
  if that coupling turns out awkward, the fallback is both nodes
  dialing a relay, which smells like a broker. Resolve in M1 with the
  real network, not on localhost. *Found 2026-09-07 and fixed the same
  day (FED-11):* the join ceremony used to leave **both** entries
  address-less (`Doc::bootstrap` wrote none, the joiner posted
  `addrs: []`), so `fed::should_dial` had nobody to dial and no wire —
  nor anything that rides one, the family key included — formed until
  an operator signed an address in by hand. Now the founder's entry
  carries its address from epoch 1 (`first_boot::my_addrs`, through
  `Doc::bootstrap_at`): `TALEBOX_ADDR` when it is set — the front
  door's URL, and **empty means none**, a box behind NAT that dials
  out — else the door the box is bound to when the bind names a host
  (`127.0.0.1:4123` → `http://127.0.0.1:4123`; the shipped `0.0.0.0`
  names none). The joiner posts the same knowledge with its join, so
  a product join leaves a road between the two and the wire forms on
  its own; one address between a pair is enough (`Doc::wire_between`),
  the side without one dials. The approval screen prints the road
  (`Approved.why`), `Ceremony::wired()` answers "is there a transport
  and a road" rather than "is a peer connected this second", and a
  household with no address on either side is told so in one sentence
  instead of silently — the invite screen says the same when the box
  has none. `TALEBOX_ADDR` is read at founding: a box that learns its
  address later signs it in with `talebox doc sign --file`. The
  by-hand `doc sign` is gone from `it/join_ceremony.rs`;
  `scripts/fed.nu`'s stays, since `fed join` enrols by editing the doc
  rather than through the product join.
- **Two epochs, one word.** The doc epoch (u64, fencing) and the head
  key-epoch (u8, re-keying reserve) must never be conflated — naming
  in code (`doc_epoch` vs `key_epoch`) is the cheap insurance; do it
  at the first collision, not after.
- **Dataset rename migration — mooted by the clean cut.** Widening
  `chunk` → `tuvok/chunk` touches head directories, high-waters, GC
  marking and exports. [The family](family.md) made dataset names **bare**
  and the clean-install grammar refuses a `<prefix>/<service>` name
  (`docs/family_cutover.md` C0.2), so no chapter-2 pool survives to be
  renamed.
- **Heal storms.** Hysteresis and `Budget` bound repair, but the
  interaction (a node returning from two weeks off) should be measured
  on the Pi before defaults are pinned — same lesson as the first
  seal.
- **Clock skew** feeds the freshness gate and beacon liveness. Family
  boxes run NTP in practice, but the gate should tolerate hours of
  skew (compare against the *newest observed* head, not local now) —
  decide in M2, test with a skewed node.
- **Blind-holder blob serving discipline**: the 307 set must be
  computed from key tiers, and a blind holder must *refuse* plaintext
  paths even if asked (defense in depth, since it holds only
  ciphertext anyway). Pin with a test, not a comment.
- **View unions across datasets** (a user's "my notes" spanning
  datasets) is the one place chunk's sharing model feels the
  federation — acceptable at family scale, watched; if it chafes, the
  fix is in chunk's view layer, not in routing.
- **Third-party webview/browser behaviour on 307s** for media inside
  the app's asset protocol — verify under `--bundled` per repo rule,
  early in M3.

## Deferred hooks (so what comes after is a diff, not a redesign)

- `parity:k+m` stays a reserved policy word; unlocks at ≥3 households
  when the archive disk bill hurts. `ensure_durable`'s contract
  doesn't change either way.
- Per-household sealing keys: the head's key-epoch byte and the
  convergence-secret split are already shaped; built only when a
  federation actually spans a trust boundary. Cross-household dedup
  as a confirmation oracle stays the accepted floor inside one family.
- Guest pools / mutual blind holding (the semi-trusted relative):
  needs only the foreign doc + root pubkey — the blind-holder tier
  built here is deliberately sufficient.
- The tiebreaker lease (automatic failover): refused until truly
  needed; if ever built, it runs over the 2 KB control plane only —
  the data plane never learns about consensus.
- lanli's fanout is the terminal ping, dataset-scoped; if the shape
  can't carry it, the fix is the ping's shape, never a broker.
- Passkeys, when they earn their complexity; talebox.dev DDNS remains
  the optional, leavable second landlord.
