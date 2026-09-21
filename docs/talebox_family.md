# Talebox family — implementation plan

> **Status: built, M0–M5** (custody item 4, the family key over the
> wire, landed 2026-09-07) — see "What exists today" in
> [talebox_federation.md](talebox_federation.md) for where each workstream
> landed (`pool/`, `slepau/talebox`, the release lane, the recovery kit,
> the public tier — its pages sandboxed since 2026-09-07, §F — invites,
> service accounts, media offline). Kept as the
> record of the design; sites, mentioned below, have since been folded
> away (`auth_roles.md`), and three of its subjects have live documents of
> their own: the kit and the escrow ceremony are `docs/talebox_recovery.md`,
> the release lane is `docs/talebox_release.md`, and the filesystem door is
> `docs/dacru.md` (§History).

Chapter 2 of [the federation plan](talebox_plan.md), scoped for building:
**the family**. The itch is retired (chapter 1, the MVP — built, its plan
retired with it); this
chapter makes one node worth trusting with a family's estate — sealed,
verified, exportable, self-updating — and opens the doors people walk
through (invites, public reads). Everything here serves promises 3, 9,
10, 13 and 14 in their single-node form, plus the slices of 1 and 12
the MVP deferred (media offline, iOS). No federation work appears
below; every mechanism is shaped so chapter 3 widens it without
rewriting it.

Definition of done is a walkthrough, not a feature list — see
[Acceptance](#acceptance-the-weekend-test).

## Scope

| In | Out (deferred to) |
|---|---|
| Token switch `local → public`, `aud = "talebox"`, one forced re-login | `home` field, cross-node routing (ch. 3 item 10) |
| Pool v1, single node: seal / chunk / heads / scrub / GC / retention, replacing `backup_service` internals | rendezvous placement, multi-node scrub/heal, blind holders (ch. 3 item 9) |
| Export / import / verify / drill CLI — the exit hatch | sneakernet across households (same code, ch. 3) |
| Key escrow ceremony: root + family keys as pool object #0; recovery kit documented | per-household sealing keys (triggered deferral, custody section) |
| Releases: one node binary, root-signed channel heads, self-update + crash-loop rollback, APK served from the node | the federation-wide update wave (ch. 3 item 9) |
| Safety screen, single-node, in the talebox front door | K-health / replica currency / build skew columns (ch. 3 item 8) |
| Public read tier for shared chunks/media; user-invite links; service accounts + claims-gated capabilities | the wire, `fed/*` cross-node union (ch. 3 item 8) |
| Media offline upload — the journal's first new consumer | dacru, shared stages, demoted ex-owners (ch. 3 item 11) |
| iOS store lane — starts now that desktop + Android proved the shell | nothing; it was cut from the MVP, not from chapter 1 |

tavla floats: the roadmap lets it onboard during this chapter, but it
lives in its own repo and nothing below depends on it — it is not
scope here.

Three scope honesty lines, said here rather than discovered later:

- **A pool of one buys verifiability, not fire safety.** `copies:2` ×
  `spread = "households"` is unsatisfiable on one box; the pool holds
  what it can and the safety screen shows the shortfall as amber —
  a visible state, never an error. What this chapter actually buys:
  encrypted, deduplicated, *self-verifying* backups with an RPO of
  seconds instead of 2 hours, plus sealed exports that put copies
  off-box by hand. Physical redundancy arrives with the second
  household.
- **Durable-ack gets its mechanism here, not its meaning.** The MVP
  cleared journals on owner-ack and reserved the `outcome` field for
  the upgrade. This chapter builds the two-stage shape (ack → durable,
  see workstream B) keyed on the node's sealed sequence — but on a
  single node the pool shares a disk with the DB, so "durable" means
  *crash-consistent and verified*, not *survives the house*. Chapter 3
  changes only what bumps the durable sequence (K replicas instead of
  the local seal); the protocol and the journal logic don't move again.
- **The one binary is a packaging change, not an architecture change.**
  Releases want "the node binary per arch — one file". Services stay
  exactly the crates they are; a new `talebox` bin runs their routers
  in one process and embeds the web dist. nginx stays in front for TLS
  and routing, unchanged — replacing it is a chapter-3 question
  (doc-generated config), not this one.
  *(Since answered, earlier than planned: the binary is its own front
  door — `slepau/talebox/src/web.rs` routes the same `config/routes.toml`
  the nginx flavors are rendered from, so a family node needs nothing
  installed in front. nginx remains the door for TLS/subdomain/server
  deployments, proxying to `TALEBOX_WEB_SOCKET`.)*

## What exists today (what we build on)

- `common/src/init/backup.rs` — `backup_service`: 2-hourly JSON dumps
  into `DB_BACKUP_FOLDER`, plain text, no verification, no retention.
  `common/src/init/mod.rs::newest_backup()` — recovery by newest file;
  the exact seam the pool generalizes (fetch head → manifest → chunks →
  deserialize).
- `slepau/auth/src/validate/mod.rs` — the `public::verify` call is
  already written, commented out, one line above the live
  `local::decrypt`; `KP` (Ed25519 pair) is already loaded; `gen_key`
  already mints it. `validate_audience_with(host)` is the host binding
  the switch removes.
- Every service authenticates through `auth::validate::authenticate` —
  the switch happens in one file and lands everywhere.
- `slepau/chunk` — `share: public read` prop, `is_public()`, the public
  `/page/{id}` route, and a test suite already pinning what public
  *cannot* see: the public tier's seed.
- `slepau/kurji` — `by_hash` content dedup (retries are already
  harmless), `MEDIA_FOLDER` originals (precious → pool), `CACHE_FOLDER`
  conversions (derivable — the planner rebuilds them; never pooled).
- `client/` — journal, cache, conn, proto, secret; the headless test
  binary; op-id dedupe making re-drains safe by construction. The
  bridge deliberately refuses kurji's stream with *"The app doesn't
  carry media yet"* (pinned by `app/src/bridge.test.js`) — workstream G
  is the planned removal of that refusal.
- `blake3` is already a workspace dependency; vreji already records
  per-service events; `scripts/` is where toolchain taxes get encoded.
- `app/` — the Tauri shell, proven on Linux + Android, with the
  `--bundled` lane and `stack_up`/`stack_down` for driving app and
  guest door against one dataset.

## The chapter-2 slice

```
	           ┌── talebox (one binary) ──────────────┐
	nginx ──── │ auth ▪ chunk ▪ kurji ▪ vreji ▪ …      │
	           │        │ save / 2h tick               │
	           │        ▼                              │
	           │ pool: seal → verify → scrub → GC      │
	           │   heads ▪ seq high-water ▪ retention  │
	           │   releases channel ▪ escrow obj #0    │
	           └──────────┬────────────────────────────┘
	                      │ export / import / verify / drill
	                 family.tale  (sealed, keyless-verifiable)
```

One primitive under everything durable. Backups, releases, escrow and
the exit hatch are the same blobs in different places — that is the
whole point of building the pool before the federation.

## Workstreams

A first (small, forces the one re-login before anything else piles on).
B is the trunk; C, D and E ride it. F and G are independent throughout.

### A. Token switch — `local → public`, `aud = "talebox"`

Useful alone; prerequisite for every cross-node story. One file does
the work, one re-login pays for it.

1. Mint with `K_SECRET` (`public::sign`), verify with `K_PUBLIC`
   (`public::verify` — uncomment the line, delete its neighbor).
   Audience becomes the literal `"talebox"`, matching the issuer
   already minted today; `validate_audience_with(host)` goes — it
   would break the first cross-node 307 in chapter 3, and it stops
   mattering the moment tokens verify by key instead of by host.
2. `K_PRIVATE` (the symmetric key) retires from the validate path.
   Custody consequence worth stating: after this, a box needs only
   `K_PUBLIC` to *verify* — the shape blind holders need in chapter 3.
   `K_SECRET` stays where auth runs, as today.
3. TTL shortens to days (the plan's revocation stance: the TTL *is*
   the revocation latency — chosen, bounded, visible). The core's
   keystore holds exactly one token, so migration is a 401 → login
   round-trip; the widget already says "signed out — tap to sync".
4. Tests: mint/verify round-trip, old local token refused (downgrades
   to `public`, per the MVP's signed-out decision), audience pinned.

### B. Pool v1 — crate `pool/`

New root-level workspace crate. No axum, no server deps — `common`
consumes it for backup/recovery, the `talebox` bin exposes its CLI,
and nothing about it may leak into `client` (the app never seals).

- **Seal pipeline** (the plan's, verbatim): `zstd → XChaCha20-Poly1305`,
  nonce derived `keyed-blake3(family_key, plaintext)`, **address =
  `blake3(ciphertext)`**. Deterministic encryption keeps dedup;
  keyed nonces kill confirmation attacks for non-keyholders;
  ciphertext addressing lets keyless holders verify every byte.
  New workspace deps: `zstd`, `chacha20poly1305`, a content-defined
  chunker (FastCDC), `argon2` (workstream C). Chosen versions ride
  `[workspace.dependencies]` per repo convention.
- **Store layout**: content-addressed files under a pool folder
  (fan-out subdirs), written `.part`-then-rename like kurji's uploads —
  a crash never leaves a blob that looks complete.
- **Chunked snapshots.** The owner serializes its DB graph, cuts it
  with content-defined chunking, seals the chunks, writes a manifest;
  the **head** is a tiny signed record `(manifest addr, seq)`.
  Without chunking, snapshot dedup ≈ zero and every cadence ships the
  whole DB — the one borg/restic idea the pool cannot skip. Sharp edge
  #1, answered here with a test: two consecutive snapshots of a large
  DB with one small edit share all but O(1) chunks.
- **Head high-water.** Per-dataset `seq` persisted beside the DB
  (with the epoch byte's future home); lower heads refused. Sharp edge
  #3: a stale or malicious holder can delay a dataset, never rewind
  it. Recovery takes the highest verified `seq` — single-node that is
  a one-liner, and the test pins it before federation amplifies it.
- **Head signing: mint a node keypair at pool init.** The plan's heads
  are signed by the *owner node*; single-node the tempting shortcut is
  the root key. Resist it: pool creation mints an Ed25519 node key
  (the first-boot ceremony's seed), heads sign with it, and the root
  key signs only what chapter 2 actually needs it for — release
  channel heads and the escrow object. Chapter 3's join ceremony then
  adds keys to a doc instead of redesigning signatures.
- **Scrub and GC.** A loop enumerates and verifies (blobs self-verify
  by address) on a schedule; results are vreji records (`pool_scrub`,
  `pool_seal`, `pool_gc` — operating even one pool blind is how data
  dies silently). GC is mark-from-heads, sweep after a grace window,
  retention per `keep = "90d,12m"`. Sharp edge #2, the
  **freshness-gated sweep**: deletion runs only while every owner's
  head is younger than the grace window — trivial with one owner,
  which is exactly why the test is written now, not during a
  partition. A dedup hit is a claim, not a shortcut: referencing an
  existing blob still calls `ensure_durable`.
- **The API is federation-shaped from day one**:
  `ensure_durable(addr, policy)` against a node list — single-node the
  list is `[self]` and policy shortfall is a reported state, not an
  error. Chapter 3 slots rendezvous hashing into placement without
  touching a caller. Sharp edge #4 (member-only serving) is *decided*
  here — serving means unsealing, so client-facing reads come only
  from keyholders — and exercised at the first 307 in chapter 3.
- **`backup_service` replacement.** Same 2-hourly trigger, plus a
  debounced seal-on-save: tight RPO against the local disk on day
  one, against the federation once replicas exist. Recovery
  generalizes `newest_backup()`: try pool head first, fall back to
  legacy JSON backups (they stay readable; migration is additive).
- **Durable-ack, the mechanism.** chunk's Ok outcome gains a `seq`
  field — the snapshot sequence the write will seal under — and the
  node exposes its latest sealed sequence as a socket resource
  (broadcast on seal, pollable on connect). The journal keeps acked
  entries in a compacted "awaiting durable" tail until
  `sealed_seq ≥ entry.seq`, then clears. Re-draining that tail after
  a crash is harmless by construction — op-id dedupe answers
  `duplicate`. The grey check still fills at ack (the MVP's UX
  stands); the honesty widget gains "sealed *n*s ago".

### C. Custody — escrow ceremony and the recovery kit

Manual, day one; codified later. Nothing here waits on code beyond
the pool's seal call.

1. The **family key** joins the keyring: minted at pool init,
   `keys/`-resident (gitignored, as ever), loaded like `K_SECRET`.
2. **Pool object #0**: `K_SECRET` + the family key, encrypted under a
   recovery passphrase — argon2id with hostile parameters (memory-hard,
   a full second per guess), passphrase *generated* (diceware,
   ≥128 bits); human-invented passphrases refused, this once.
3. The **recovery kit** is two things in two places: a sealed export +
   the passphrase. `docs/` gets the ceremony written down: where the
   paper lives, what the yearly drill proves, what dies if both are
   lost (nothing verifies less; nothing new signs — re-key, re-enroll,
   one family-wide re-login. Painful, survivable, documented).
4. **The family key travels — over the wire, sealed (2026-09-07).**
   Custody *is* key possession, and a second box gets it from the box
   holding `root.k`, never from a person: sealed to the new box's node
   key and signed, on the wire it is enrolled on — at approval if it
   is connected, otherwise in answer to its first beacon (every beacon
   carries a fingerprint of the key the box seals under, and the pen
   re-sends until they agree). Only a member- or root-tier box is ever
   sent one; a blind holder holds ciphertext and nothing that opens
   it. The joiner's own minted key is retired beside the household's
   rather than deleted, so nothing sealed before the key landed goes
   dark. The invite defaults to blind, and choosing member makes the
   approval screen say the consequence: *This machine will be able to
   read everything in the pool.* Mechanism, retry and the tests that
   pin it: [talebox_federation.md](talebox_federation.md), workstream
   C item 4.

### D. The exit hatch — export / import / verify / drill

Everything durable is heads + content-addressed blobs, so this is
mark-and-pack, not a subsystem. Lands as `talebox` subcommands:

```
$ talebox export --out family.tale            # everything, sealed
$ talebox export --dataset chunk ...          # one dataset
$ talebox export --as-of 2026-01-01 ...       # point-in-time (retention)
$ talebox export --decrypt --out ~/exit/      # materialized: plain files
$ talebox verify family.tale                  # offline, no keys needed
$ talebox import family.tale                  # the same code backwards
$ talebox drill --kit family.tale             # yearly; prints what you'd get back
```

- **Sealed** (default): ciphertext + signed heads + index.
  Self-verifying with no keys; incremental by construction (re-export
  appends missing blobs); `import` is the sneakernet mechanism
  chapter 3 seeds archives with.
- **Materialized** (`--decrypt`): not an archive — ordinary files,
  JSON DBs, photos in folders. The guarantee deserves its name:
  readable with no talebox binary left in the world.
- **Self-service**: "Download my data" in the front door gives any
  user a materialized export scoped to their read rights — a right,
  not an admin favor.
- Honesty line, carried over: a cut across datasets is per-dataset
  consistent, never transactional — a chunk→kurji reference can dangle
  by one head cadence. Accepted, stated.

### E. Releases — the system updates itself

1. **The one binary**: new bin crate `slepau/talebox` running every
   service's router in one process (they are already libraries with
   `main.rs` shims), web dist embedded, statics served as nginx does
   today. Ports/config unchanged, nginx unchanged; `run_stack` gains a
   one-binary mode. The dev loop keeps per-service binaries — the one
   binary is the *release artifact*.
2. **Channel heads**: `stable` / `canary`, root-signed, in the pool
   like any head. A release = node binary per arch + app bundles
   (desktop, Android APK; iOS rides the store lane).
3. **Self-update**: new head → pull blob → address self-verifies,
   signature proves root → write beside current binary → re-exec.
   Clients blip and reconnect (`SocketDB` already does); the front
   door toasts the version. A crash-loop inside the grace window
   auto-rolls back to the kept previous binary and writes a vreji
   record. Fleet-wide rollback = point the head back.
4. **Format versions ride heads** from the first release: old code
   never loads a snapshot from the future. Cheap now (a refused load
   and a clear error), mandatory before chapter 3's readers-first
   wave has to reason about it.
5. **Android installs the family's own signed APK from the node** —
   update from the release head, no store. APK signing keys join
   `keys/`; the signing step joins `scripts/` (the toolchain tax,
   paid once, encoded).

### F. Doors — public tier, invites, service accounts

- **Public read tier.** chunk's `share: public read` + `/page/{id}` grow
  into the deliberate thing: public chunks and *public media* (shared
  file links) readable logged-out, everything else still refusing
  `public` exactly as the existing test suite pins. The front door
  renders public pages as the guest face.
  *Pages are sandboxed (2026-09-07, CHUNK-5 / D3).* A page keeps its raw
  HTML — it is a note, `<script>` and all — and renders on the cookie's
  origin, so every `/page/{id}` answer carries
  `Content-Security-Policy: sandbox allow-scripts` (`chunk/src/ends.rs`,
  `PAGE_CSP`): the page runs in an opaque origin, scripts included, with
  no cookie on anything it loads or calls and no same-origin api in reach;
  the visit itself still carries the cookie (a member sees a private page
  and its edit button, and the links out navigate in place). Costs, named:
  an embed of *private* media in a page loses its credentials (public
  media is unaffected); `target=_blank` links and popups don't open; the
  page's own module script and fonts are cross-origin fetches, so `/web/`
  answers `Access-Control-Allow-Origin: *` (public, hashed bytes). If
  private embeds ever matter, the upgrade is a cookie-less pages origin of
  its own in `config/routes.toml` — never `allow-same-origin`.
- **User-invite links.** An admin generates a link/QR (single-use
  enrollment secret); the kid opens it, picks a password, done —
  people join as lightly as logging in. Password reset = the root
  household is the help desk; admins reset their own at the box's CLI
  (possession of the machine is the last credential). Sessions listed
  and revocable in auth's admin — verify what the admin UI already
  shows and close the gap.
- **Service accounts + claims-gated capabilities.** One mechanism,
  two named future customers (lanli's read-only-everything, tavla's
  tool whitelist). `UserClaims` gains a `caps` claim (serde defaults,
  and check `style.md`'s debug/release notes before touching it);
  services gate features on claims, not config. Ships with one real
  consumer in-repo: the safety screen's read-only status account, so
  the mechanism isn't speculative.
- **Safety screen, single-node** — the front door's one question,
  *"is the family's data safe?"*: last seal age, scrub result, disk,
  retention/GC preview, policy shortfall (the amber that says "one
  household"), pending conflicts (the MVP's inbox is its seed, per
  the deferred hook). All from local vreji records. Ships with the
  first pool, not after it.

### G. Chapter-1 leftovers — media offline, iOS

- **Media offline upload** — the journal's first new consumer, chosen
  because it is stage-proof by construction: immutable content can't
  conflict, and `by_hash` already makes retries harmless. The app
  spools the file into its data dir, journals an upload entry
  referencing it, drains over the bridge's HTTP path on reconnect;
  the bridge's *"doesn't carry media yet"* refusal comes out, and
  kurji's `SocketDB` rides the core's connection. Grey checks on
  pending photos, same widget, no new UX invented.
- **iOS store lane.** External dependency (account, review, signing),
  zero architectural feedback — nothing inside the app changes. The
  store build is published upstream: one Apple account for every
  family; it ships a shell that pins *your* node and phones home to
  nobody. Starts immediately; blocks nothing; its tax is encoded in
  `scripts/` like Android's was.

## Milestones

Each lands independently and leaves the stack shippable.

**M0 — the token switch.** Workstream A; one forced re-login;
browsers and app otherwise unaffected. *Accept:* tokens verify with
`K_PUBLIC` alone; a pre-switch token downgrades to `public` and the
app shows "signed out — tap to sync", never a spinner.

**M1 — a pool of one seals the backups.** `pool/` crate + the
`backup_service` replacement + scrub + vreji records + durable-ack
plumbing. *Accept:* delete the DB and legacy backups → the node
recovers from its own pool head at boot; flip one byte in a blob →
scrub flags it; two snapshots differing by one edit share all but
O(1) chunks; the journal's awaiting-durable tail clears when the seal
lands and re-drains as `duplicate` after a kill -9.

**M2 — the exit hatch.** Export/import/verify/drill + the escrow
ceremony performed and documented. *Accept:* a sealed export verifies
on a machine with no keys; blank hardware + `family.tale` + the
passphrase rebuild the estate; the drill prints plain files a human
recognizes as theirs.

**M3 — the system updates itself.** The one binary + channel heads +
self-update + rollback + APK from the node. *Accept:* pointing
`stable` at a new build updates the node with one client blip; a
crash-looping build rolls itself back and the vreji record says so;
a phone installs and updates the APK from the family's node.

**M4 — the doors and the screen.** Public tier, invites, service
accounts, safety screen. *Accept:* an invite link creates a member
end-to-end with no admin touching a password; a public page reads
logged-out while `get_chunks("public")` stays empty; the safety
screen is amber (one household) and says why.

**M5 — the leftovers.** Media offline + iOS lane underway. *Accept:*
airplane-mode photo lands home when the network returns, no duplicate
on retry; kurji's stream rides the core instead of the refusal.

## Acceptance — the weekend test

The plan's Saturday and Sunday (plus Monday's invite), run as a
checklist. The chapter is done when all nine pass:

1. An invite link on a fresh phone → password picked → member browsing
   notes, no URL typed, no admin knowing the password. The session is
   visible and revocable in auth's admin.
2. The stable head moves → the node updates itself; clients blip,
   reconnect, toast. A deliberately broken build rolls back without a
   human.
3. Password reset happens at the help desk (admin resets grandma's),
   and the admin's own at the box's CLI.
4. `talebox export` → `verify` passes keyless on another machine →
   `drill` materializes files readable with no talebox binary.
5. Blank hardware + sealed export + recovery passphrase rebuild the
   estate; at most one family-wide re-login.
6. The DB and legacy backups deleted → boot recovers from the pool
   head, highest verified `seq`.
7. One corrupted blob → scrub catches it, the safety screen goes red,
   and the honest remedy is stated (restore from export; healing needs
   a second household).
8. An airplane-mode photo wears the grey check, lands home on
   reconnect, and an ambiguous-failure retry creates no duplicate.
9. The browser guest door is byte-for-byte chapter 1's, except the one
   re-login.

## Validation

Per repo rules, each touched crate: `cargo check -p <crate>`,
`cargo fmt --check`, `cargo test -p <crate>`; `yarn build` in `web/`;
`nu -c 'source scripts/source.nu; test e2e'` for the full stack;
`app check` for the shell. New coverage: pool property tests (seal
round-trip, dedup determinism, chunker stability across an
insertion), the freshness-gated sweep, head high-water refusal,
recovery-from-head in `test e2e`, an update-then-rollback test driven
against a throwaway node, token mint/verify pinning, and the journal's
awaiting-durable re-drain.

## Risks and open questions

- **Crypto choices are additions to `[workspace.dependencies]`** and
  the pool must not leak into `client` — the app never seals; keep the
  dependency direction pinned by a test-of-absence in CI if cheap.
- **Seal throughput on Pi-class hardware** for a multi-GB
  `MEDIA_FOLDER`: first seal must be incremental and rate-limited, or
  first boot after upgrade looks like a hang. Measure early (M1), on
  the Pi.
- **Chunker parameters** (min/avg/max) trade dedup ratio against
  manifest size; pick once, pin with a fixture, and version them in
  the manifest so a change can't silently split every address.
- **Durable-ack UX**: the grey check fills at ack (unchanged); if
  family testing shows people want the deeper signal, it's a widget
  change, not a protocol one. Watch, don't build.
- **The one binary's config collisions** (ports, env, per-service
  `lazy_static` config) — the services already run side by side, but
  one process means one env; audit for name clashes before M3.
- **`caps` claim shape** in `UserClaims` must respect `style.md`'s
  debug/release serde notes (the `_super`/`admin` pattern is the
  template).
- **APK + release signing custody**: two more secrets in `keys/`,
  named in the escrow ceremony doc so the recovery kit actually
  rebuilds the release lane too.
- **Legacy backups linger** until retention says otherwise — they are
  plaintext JSON beside an encrypted pool. Decide their deletion
  policy in M1 rather than leaving both forever.
- **Public media tier** needs a deliberate decision about hotlinking
  and conversion costs (public traffic hitting the planner); default
  to serving originals + existing cached conversions only.

## Deferred hooks (so chapter 3 is a diff, not a redesign)

- `ensure_durable(addr, policy)` already takes a node list; rendezvous
  placement and real K land behind the same signature.
- Heads, `seq` high-waters and the node keypair are exactly what the
  wire transports and the doc enrolls; the epoch byte's file sits
  beside the high-water file it already writes.
- The durable sequence upgrades from "sealed locally" to "K replicas
  hold it" — journal logic and protocol fields don't move.
- Member-only serving is decided now; the first cross-node 307
  exercises it.
- `export`/`import` *is* sneakernet seeding; the safety screen's
  columns are the federation-wide ones minus replica data.
- The release channel becomes the readers-first wave by adding beacon
  gating — the artifact, heads and rollback are already built.
- The escrow object spreads with the pool automatically the day a
  second household joins; the ceremony doesn't change.
