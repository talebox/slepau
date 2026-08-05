# Talebox MVP — implementation plan

Chapter 1 of [the federation plan](talebox_plan.md), scoped for building:
**the itch**. *A note made on your phone, anywhere, lands home and syncs
everywhere — no Google.* Everything here serves promise 1, plus the
slices of promises 2, 6, 12 and 16 that the itch cannot ship without.
No federation work appears below; nothing below blocks federation later.

Definition of done is a walkthrough, not a feature list — see
[Acceptance](#acceptance-the-tuesday-test).

## Scope

| In | Out (deferred to) |
|---|---|
| Journal crate: op-ids, base-version, client-minted IDs, coalescing, ack-clearing | pool / sealing / heads (ch. 2) |
| chunk server: idempotent replay, create-with-client-id, conflict copies | placement doc, epochs, the wire (ch. 3) |
| Tauri 2 app shell — Linux desktop + Android | iOS (store lane; nothing in the app changes for it) |
| lasna hardening per its `TO_FIX.md`; WireGuard stays the stopgap | doc-delivered node keys (ch. 3) |
| Offline-honesty widget, pending badges, conflicts inbox (in chunk) | front-door safety screen (ch. 2 item 4) |
| In-app conflict badge/notification while the app runs | platform push, APNs/FCM empty wakes |
| One configured home node, cookie auth as today | token switch `local → public`, `aud = "talebox"` (ch. 2 item 3), `home` field (ch. 3 item 10) |
| Offline capture for **chunk** only | media offline upload (first post-MVP consumer — immutable, can't conflict), dacru, tavla |

Two scope honesty lines, said here rather than discovered later:

- **Durable-ack is owner-ack in the MVP.** The plan clears journal
  entries on K-durability; a federation of one has no K. The MVP clears
  on *owner applied + persisted* and the ack message carries an outcome
  field, so chapter 2 upgrades the meaning of one field, not the
  protocol. Until then the phone's cleared journal trusts the owner's
  existing 2-hourly `backup_service` — the same trust the browser
  extends today.
- **iOS is cut from the MVP, not from chapter 1.** The store lane is an
  external dependency (account, review, signing) with zero architectural
  feedback — the plan itself notes nothing inside the app changes for
  it. It starts the moment desktop + Android prove the shell.

## What exists today (what we build on)

- `common/src/socket.rs` — the shared socket loop. `SocketMessage`
  {id, type, resource, value} with empty fields omitted on the wire:
  new optional fields are backwards-compatible by construction. Wire
  format is pinned by tests.
- `web/common/stores/socket.ts` — `SocketDB` with an **injectable
  `make_socket`** (built for tests): the exact seam where the app swaps
  the real WebSocket for a bridge into the Rust core. `socket_status$`
  already distinguishes dead from loading.
- `slepau/chunk` — `dispatch()` handles `chunks/{id}/value` writes via
  `DB::update_chunk` (exists-only; creates ride `PUT /chunks` over
  HTTP); the Edit view already exposes `value_hash = fnv1a(value)` —
  the base-version marker, already shipped to clients.
- `slepau/lasna` — the reachability tunnel, dormant, with a written
  review (`slepau/lasna/TO_FIX.md`): 2 critical, 4 should-fix items.
- auth — PASETO v4 **Local** tokens in an `auth` cookie, host-bound.
  Single-node MVP never crosses hosts, so the chapter-2 token switch is
  not a dependency.
- `web/apps/talebox` — the landing app (future front door); `login`,
  `chunk` SPAs; Parcel targets in `web/package.json`.
- `test_e2e` (`docs/testing.md`) — full-stack harness to extend.

## The MVP slice

```
	phone / desktop app (Tauri 2)
	┌────────────────────────────────────┐
	│ webview: existing Svelte SPAs      │
	│   SocketDB(make_socket=bridge) ────┼──┐ Tauri IPC
	│   fetch helpers → bridge           │  │
	├────────────────────────────────────┤  │
	│ client core (Rust, crate `client`) │◄─┘
	│   journal ▪ read cache ▪ conn      │
	│   token in OS keystore             │
	└─────────────┬──────────────────────┘
	              │ wss + cookie (one connection)
	       lasna tunnel (or WireGuard)
	              │
	        home node: nginx → chunk/auth
	          op dedupe ▪ base check ▪ conflict copies
```

The webview renders; **all network belongs to the core**. Writes enter
the journal first, always — online is just a journal that drains
instantly. The browser keeps talking straight to the node: it is the
guest door, online-first, unchanged.

## Workstreams

Ordered by dependency, not importance. A blocks B blocks C; D is
independent throughout; E's widget can start any time, but its pending
badges wait on C's bridge.

### A. Protocol + chunk server (the part that's miserable to retrofit)

The plan is explicit: op-id idempotency ships in chapter 1 because
retrofitting it into a live protocol is miserable. It lands **first**,
before any app exists, invisible to current browsers.

1. `SocketMessage` gains two optional fields (serde `default` +
   `skip_serializing_if`, so the pinned wire format only grows):
   - `op: Option<String>` — client-minted proquint per queued write;
   - `base: Option<String>` — the `value_hash` the write was made
     against.
2. chunk `DB` gains a **dedupe ring** — last N op-ids per user with
   their recorded outcome, a field *inside the DB struct* so it
   serializes and ships with backups like everything else. A replayed
   op returns its recorded outcome; retries after ambiguous failures
   cannot double-apply.
3. Write dispatch on `chunks/{id}/value` becomes, in order:
   - op seen in ring → return recorded outcome (idempotent);
   - id unknown and `base` absent → **create with the client-minted
     id** (validate proquint, owner = user); id already taken →
     `Err(IdTaken)`, client re-mints — creates are conflict-free;
   - `base` matches current `fnv1a(value)` → apply (fast-forward), as
     today;
   - `base` mismatch → **conflict copy**: a new chunk owned by the
     writer, child of the original, title suffixed ` (op-proquint)`,
     carrying a conflict marker; the original stays untouched. Notify
     the authors involved (scoped `ResourceMessage`, existing
     machinery);
   - no `op`/`base` at all (today's browser) → current behavior,
     unchanged.
4. Ok replies to journaled writes carry a small JSON outcome:
   `{outcome: applied|created|conflict|duplicate, id, conflict_id?}`.
   `outcome` is where K-durability slots in chapter 2.
5. vreji records: `chunk_replay`, `chunk_conflict` (alongside existing
   `chunk_edit`) — conflicts that aren't logged rot unseen.
6. Tests ride the existing `chunk/src/socket.rs` dispatch-test pattern:
   dedupe, create/collision, fast-forward, conflict, legacy path.

Open design point, decided at implementation: where the conflict marker
lives. Recommendation: an `Option<ChunkId>` field (`conflict_of`) on
the chunk struct with serde defaults — but check `style.md` first
(debug/release serde differences) before touching chunk serialization.
The inbox and in-place surfacing both key off it.

### B. The client core — crate `client/`

New root-level crate (auto-member via path dependency, like `common`).
**No axum, no server deps** — it must build for Android. Modules:

- `proto` — `SocketMessage`, `MessageType` and the text/brotli codec
  **move here** (they are pure serde + brotli); `common::socket`
  re-exports them so every service path (`common::socket::SocketMessage`)
  compiles untouched. `common` keeps the axum loop and adapts the codec
  to axum's ws `Message`.
- `journal` — the crate the plan names, with its chapter-1 consumers in
  mind (app now; dacru, shared stages, demoted ex-owners later):
  - entry = `{op, resource, value, base, queued_at}`;
  - append-only file per node-account in the app data dir, fsync on
    append, compacted on clear — real files, real fsync; the
    browser-storage eviction problem never gets to exist;
  - **FIFO across resources, coalesced within one**: edits to the same
    resource collapse to one net write against the oldest base — at
    most one conflict copy per resource per reunion;
  - cleared on ack (`applied|created|conflict|duplicate` all clear —
    a conflict copy *is* the write landing, as a copy);
  - exposes `pending_count()` and per-resource pending state for the
    UI.
- `cache` — last-known views/values per subscribed resource, persisted,
  served instantly on open; **optimistic overlay**: canonical-as-of-
  last-sync plus the journal, pending entries flagged.
- `conn` — one tokio-tungstenite connection to the configured node with
  `SocketDB`-mirrored backoff; attaches the `auth` cookie; drains the
  journal on (re)connect before anything else; a `login(user, pass)`
  call that hits auth over HTTPS and stores the token in platform
  secure storage (`keyring` crate / Tauri plugin per target; sandboxed
  file fallback behind FDE where no keystore exists).

The core is a library plus a thin headless test binary — e2e tests
drive replay/conflict flows without any webview.

### C. The app — Tauri 2 shell, `app/`

- `app/src-tauri` wraps the **existing Svelte bundles** (Parcel `dist`
  output; a small app entry that mounts talebox home → chunk view →
  login). No SPA rewrite; the webview only renders.
- `app/` is its **own workspace**, excluded from the root one
  (consuming `client/` by path) — otherwise every service `cargo check`
  grows GTK/webkit system deps and mobile targets. `client/` stays in
  the root workspace; the seam between them is pure Rust.
- The bridge: a WebSocket-shaped object over Tauri IPC handed to
  `SocketDB`'s existing `make_socket` parameter; `fetchE`/`fetchJson`
  in `web/common/utils` get the same transport shim when running inside
  the shell (feature-detected, browser path untouched).
- First-run screen: node address (`https://…` — own domain, talebox.dev
  DDNS, or WG address) → login → done. Members never type it again.
- Targets: **Linux desktop first** (dev loop, no store), **Android
  second** (the phone is the itch). macOS/Windows best-effort, untested
  webview matrix accepted for the MVP.
- Toolchain tax paid once and encoded in `scripts/` (`app.nu`:
  `build_app`, `run_app`, `build_app_android` with SDK/signing env),
  per repo convention.

### D. lasna hardening — `TO_FIX.md`, verbatim

Fix before the tunnel is ever re-enabled; WireGuard remains the
acceptable stopgap so this never blocks milestones M1–M2.

| # | Fix |
|---|---|
| 1 | Auth on `DEVICE`/`SESSION` handshake lines — MVP: random 256-bit shared secret (`LASNA_SECRET`) on both ends; doc-verified node keys are the ch. 3 upgrade. TLS (rustls) on the device leg. |
| 2 | `decode_device_id_from_subdomain`: `parts.get(1)`, return `InvalidHostFormat` — kill the panic |
| 3 | Remove `PENDING_CONNECTIONS` entries on every error path after insert (or expiry sweep) |
| 4 | Cap handshake `read_line` (`AsyncReadExt::take`) |
| 5 | Split stream halves so disconnect-monitoring stops polling under the write lock |
| 6 | Don't buffer past `\n` on the handshake (or pass the `BufReader` along) |
| nits | fail loudly on unset `DEVICE_ID`, explicit `--mode` enum, dead error variants |

### E. Web UX — honesty widgets

- `web/common`: the **offline-honesty header widget** the plan
  specifies — connection state (owner ✓ / offline), pending-write
  count, sync progress — fed by `socket_status$` plus the bridge's
  `pending_count()`. Embedded by chunk and talebox home; inert in the
  plain browser (guest door promises nothing it can't keep).
- chunk app: **grey check** on notes with pending journal entries
  (per-resource pending state from the bridge); filled on ack.
- chunk app: **conflicts inbox** — a view filtering on the conflict
  marker; each entry opens original and copy side-by-side; resolving is
  human (edit the original, delete the copy). Copies also surface
  in-place as children of their originals. One in-app badge/native
  desktop notification when a conflict lands while the app runs.

## Milestones

Each lands independently and leaves the stack shippable.

**M0 — the protocol grows (server only).** Workstream A complete behind
optional fields; browsers unaffected; `cargo test -p chunk` covers
dedupe/create/conflict/legacy. *Accept:* replaying the same op twice
over a raw websocket applies once; a stale-base write yields a conflict
copy child.

**M1 — the core drains a journal (headless).** Crate `client` with
proto move + journal + cache + conn; e2e: queue offline → connect →
drain → verify; kill -9 mid-queue → restart → nothing lost, nothing
doubled. *Accept:* headless binary passes the replay suite against a
live chunk.

**M2 — desktop app, offline capture.** Tauri shell on Linux: login,
browse (cache-served on open), edit online, edit offline with grey
checks, reconnect drains, badges fill. *Accept:* pull the network cable
mid-edit; note lands when it returns; UI never lied.

**M3 — the phone, anywhere.** Android build; lasna hardened (or WG
profile documented as the stopgap); phone on LTE writes home. *Accept:*
airplane mode on the train → note at home before you are.

**M4 — conflicts are for humans.** Inbox + side-by-side + in-place
copies + notification; acceptance walkthrough passes end-to-end; docs
updated (`readme.md` app section, `docs/testing.md` new e2e cases).

## Acceptance — the Tuesday test

The plan's Tuesday, run as a checklist. The itch is retired when all
seven pass:

1. Phone in airplane mode: create a note, edit another → both wear the
   grey check; app killed and reopened → still there, still grey.
2. Network returns (away from home, via lasna or WG): journal drains,
   checks fill, no user action.
3. The note is on the desktop app and in a browser at home.
4. Meanwhile someone edited the same note at home: the offline edit
   returns as `Note (babab-dabab)` beside the original and in the
   inbox — original untouched, nothing merged, nothing lost.
5. Force an ambiguous failure mid-drain (cut the link after send):
   retry produces no duplicate (op-id dedupe).
6. The browser experience is byte-for-byte today's (guest door
   unchanged).
7. `test_e2e` covers 1–5 headlessly via the core.

## Validation

Per repo rules, each touched crate: `cargo check -p <crate>`,
`cargo fmt --check`, `cargo test -p <crate>`; `yarn build` in `web/`;
`nu -c 'source scripts/source.nu; test_e2e'` for the full stack. New
coverage: proto wire-pinning tests move with the types (the pinned
format now includes `op`/`base` omission), chunk dispatch tests (M0),
journal crate unit tests + headless e2e (M1), a lasna handshake test
(auth required, oversize line refused, bad Host no longer panics).

## Risks and open questions

- **Webview matrix** (the plan's named ongoing tax): test on the oldest
  webview a family device actually runs — WebKitGTK on Linux, Android
  System WebView. Parcel's `--public-url /web` vs Tauri asset serving
  needs one early spike in M2.
- **Cookie handling in the core**: tungstenite/reqwest must present the
  `auth` cookie exactly as nginx/auth expect; host-bound Local tokens
  mean the configured node address must match what auth minted for —
  fine single-node, revisit at ch. 2 token switch.
- **Token TTL vs long offline stretches**: journal outlives the token
  by design (it's device-local); a stale token means drain waits for
  re-login — the widget must say so ("signed out — tap to sync"), never
  spin.
- **`fnv1a` as base-version**: non-cryptographic, fine for conflict
  detection at family scale (it guards against staleness, not
  adversaries — custody of the write path is the token's job). Noted so
  nobody "upgrades" it needlessly.
- **Conflict-marker serialization**: chunk struct changes must respect
  `style.md`'s debug/release serde notes; decide `conflict_of` field vs
  prop-line before M0 code review.
- **Keystore on Linux**: keyring services vary; the file fallback
  behind FDE is the honest floor, matching the plan's at-rest stance.
- **Coalescing across creates** (create + edits to the same new id):
  collapse to one create carrying the final value — specified here so
  the journal tests pin it.

## Deferred hooks (so chapter 2 is a diff, not a redesign)

- `outcome` field upgrades from owner-ack to K-durable when the pool
  lands (ch. 2 item 4) — journal clearing logic already keys on it.
- Token switch to public verification + `aud = "talebox"` forces one
  re-login; the core's keystore already holds exactly one token, so the
  migration is a 401 → login round-trip.
- The conflicts inbox is the seed of the front door's safety screen
  (ch. 2 item 4); the offline-honesty widget is its header.
- The journal crate's next consumers in order: media offline upload
  (stage-proof by construction), dacru, shared stages, demoted
  ex-owners (ch. 3 item 11).

## Decisions taken at implementation

The questions this plan left open, answered. Each one is pinned by a test,
so a future change has to argue with the suite rather than with prose.

- **The conflict marker is a prop line, not a struct field.** A copy's
  value carries `conflict_of: <original-id>`, which the existing property
  extraction turns into `props.conflict_of` for free — no change to chunk
  serialization, so no debug/release serde question to get wrong, and old
  savefiles round-trip untouched. `ChunkView` *also* lifts it into a
  `conflict_of` field so the prop-less Notes view can mark a copy in
  place. It travels in the value the way `share:` and parents already do,
  which is what makes resolving it human: deleting the line is how you say
  "resolved".
- **A replay is told `duplicate`, and still told where the write landed.**
  The ring records the original outcome; a replay gets that record with
  `outcome` relabelled `duplicate`, keeping `id`/`conflict_id`. So
  `duplicate` means something, and an idempotent retry still learns the
  id it created.
- **`IdTaken`/`NotFound`/`AuthError` are not recorded in the ring.** They
  aren't applied writes; the client re-mints (creates stay conflict-free)
  or surfaces the refusal.
- **Readers get an error, not a copy.** A conflict copy for someone who
  was never allowed to write is a write we invented for them. A copy needs
  write access to the original.
- **A copy keeps the writer's text verbatim, `share:` line included**, so
  the collaborator who has to help resolve it can see it.
- **The journal's fifth outcome, `Dropped`, is client-only.** An owner
  only ever says one of the four; `Dropped` is how the journal records "this
  op left the queue because we re-minted a taken id", instead of lying with
  one of the four.
- **A refused write stays in the journal**, marked sent so the drain moves
  on, and is retried on the next reconnect. Silently dropping someone's
  note is the one thing this whole design exists to prevent.
- **Signed-out is detected by asking.** A stale cookie is *downgraded to
  `public`*, not rejected, so the core asks `user` on connect and treats
  "we are public while holding a token" as signed out — the widget says
  "signed out — tap to sync" and the journal keeps everything.
- **The token is a `0600` file in the app data dir**, behind whatever FDE
  the device has, with a `TokenStore` trait so a platform keystore drops in
  per target. That's the honest floor the plan asks for; `keyring` has no
  Android support, so it would have been a second mechanism, not a first.
- **One TLS stack, no HTTP client dependency.** `conn` opens TCP/TLS itself
  (`tokio-rustls` + webpki roots) and reuses it for both the websocket and
  the login POST, so the cookie is handled exactly rather than
  approximately, and the Android build stays lean.
- **Rate limits are env-scalable** (`RATE_LIMIT_FACTOR`, default 1). The
  e2e stack turns them off; without that the suite measures a token bucket
  instead of the protocol.
