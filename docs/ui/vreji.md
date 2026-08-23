# vreji — the caretaker's room

`docs/ui/interiors.md` named vreji's genre (the observatory) and its
arrival (*does my box live?*). This doc is the island's full plan —
its meaning, its one screen, its endpoints, and the recording
rulebook the whole workspace writes by. It exists because the current
app is six routes of inventory dumps in an 800px column, and because
an audit found the caretaker's best data already in the DB, unread.

## The meaning

Talebox is a family's self-hosted box, and someone in that family is
the **caretaker**. That's vreji's reader — not a dashboard tourist,
not a metrics nerd. The caretaker has three questions, in this order:

1. **"Is our data safe?"** — the safety verdict. `safety.rs` already
   computes it (state, headline, reasons, seal, scrub, disk,
   k-health, replicas, builds), tested to the teeth — and it has no
   UI anywhere.
2. **"Did anything happen that shouldn't have?"** — failed logins, an
   IP nobody's seen before, an invite redeemed, a key revoked. All in
   the log today, drowned in view-events.
3. **"Is the house alive?"** — who's around, what's busy. Curiosity
   and reassurance.

A visits-counter is vanity metrics for a family box. *"All quiet.
Sealed 2h ago, 3 copies current. Nothing unusual at the door. Busy
week — 6 people, mostly chunk."* — that's a product. **vreji is the
room where the caretaker gets reassured.** The observatory metaphor
holds: observatories watch the sky for beauty *and* for incoming
rocks.

Corollary, worth its own line: **the observatory has no levers.**
vreji watches; it never acts. It has zero mutating endpoints today
and keeps it that way. Evidence lives here; the buttons live in the
rooms that own them (approve → auth, resolve → chunk's inbox).

## The two rooms of the caretaker

The caretaker also visits auth. Different question, different verb:

| | vreji — the observatory | auth — the front desk |
|---|---|---|
| question | *what happened?* | *who's waiting on me?* |
| tense | past — evidence | present — work |
| verb | watch (read-only) | act (approve, invite, revoke) |

No safety screen in auth — that would be a second indicator for one
ladder. The boundary case: `auth_login_error` from a strange IP is
*evidence* → vreji's watchman. A node waiting for approval is *work*
→ auth's queue (the chrome already badges it). A watchman line may
*link* to the front desk; the approve button never lives in vreji.

## Who gets in

- **vreji stays super-only** (`user_assert_super`, as today).
- **Gears filter by access**: a member sees only the islands they can
  enter; all gears show only to the signed-out (the pitch). vreji
  never appears on a non-super's Home.
- **Non-supers who hold `CAP_STATUS_READ`** get exactly the one-line
  safety strip on Home. No expansion, no link. That's the whole
  contract for that reader.

### Home demotes, vreji absorbs

Home is the porch; vreji is the room. Home keeps its **one-line
verdicts** and loses the detail that's been squatting inside them:

- The safety strip stays one line; the expandable `<dl>` table (the
  bulk of `talebox/Safety.svelte`) **moves into vreji's Safe band**.
  For a super, the strip's tap becomes an `app_href` link into vreji
  (a plain `<a>` — the cross-island rule). For everyone else the
  strip is inert. One truth, one place: headline on the porch, table
  in the observatory.
- Conflicts strip stays — its room is chunk's inbox, not vreji.
- The family line stays — its room is auth's panel.
- Download-my-data stays — the exit hatch is a right, not
  observability.
- Identity stays.

Home becomes purely: launcher + who you are + four one-line doors.

## The one screen — three bands

The six routes (Dash, per-service×N, Ips, Users, Details) collapse
into **one wide canvas**. Details was always "the Dash filtered by
ip/user/id"; Service was "the Dash filtered by key". So filters
become **chips in the URL** (`?user=bob&key=chunk_%`), not routes —
click a user anywhere and every panel repaints. Shneiderman
literally: overview first, zoom and filter, details on demand. The
nav dies; the panels are the nav. The 800px column dies with it.

```
┌─ SAFE     ● Green — "Sealed 2h ago, scrubbed clean, 3 copies current."      ─┐
│           [expand] → the verdict table (from Home) + the machine's history:  │
│           peer up/down lanes · growth curve · disk trend · seal/scrub/update │
│           marks on a timeline                                                │
├─ WATCHED  "Nothing unusual this week."  — or, loud:                          │
│           ⚠ 3 failed logins from 203.0.113.7 (never seen before)             │
│           • bob redeemed an invite Tue · admin key revoked Wed → front desk  │
├─ ALIVE    "Your box had a busy week — 6 people, 214 visits, mostly chunk."   │
│           [chips: user=bob ×]              window: [24h|7d|30d|all]          │
│  ┌──────────────────────────────────────┬──────────────────────────────────┐ │
│  │ activity — big chart, by service     │ people — top users, count +      │ │
│  │                                      │   mini-sparkline + last seen     │ │
│  ├──────────────────────────────────────┼──────────────────────────────────┤ │
│  │ services — small multiples           │ visitors — top ips, same shape   │ │
│  ├──────────────────────────────────────┴──────────────────────────────────┤ │
│  │ feed — raw records table (links add chips)                              │ │
│  └──────────────────────────────────────────────────────────────────────────┘ │
└───────────────────────────────────────────────────────────────────────────────┘
```

### Safe — the verdict and its history

The headline and dot from `/vreji/safety` (rendered today only on
Home), then the table, then what the snapshot never showed — the
**history** already in the DB:

- **Peer up/down lanes** — see "the uptime-lane trick" below.
- **Growth curve** — `pool_seal.bytes` over time: *"your tale is
  12 GB, +300 MB this month."*
- **Disk trend** — from the new `node_disk` sampler: *"38 GB free,
  shrinking ~2 GB/month."* The single most caretaker number that
  doesn't exist yet.
- **Marks** — seals, scrubs (corrupt>0 in red), gc, `release_update`
  / `release_rollback` ("the box updated itself Tue 03:00"), boots.

Safety stops being a snapshot and becomes a record — which is the
name of the app.

**The uptime-lane trick.** A lane per peer, colored where alive,
dark where not. No uptime feature, no state machine, no stored
spans: beacons ride the 20s ping cadence, so
`/series?key=fed_beacon&group=peer&period=1h` with `count > 0`
painted as *presence* instead of *height* is the whole
implementation. One query grammar, two paints (height = how much,
presence = whether). The same paint answers "when was this service
up" (boot marks + activity) whenever it's wanted.

### Watched — the watchman

Three canned lenses over the same two endpoints everything else uses
— **derived, never configured** (no alert rules, no thresholds UI):

- **Failures** — `key=%_error` in window, grouped by key and ip.
- **New faces** — groups whose `first_time` falls inside the window
  (the `/query` aggregate carries `first_time` next to `last_time`;
  one comparison in the same fold).
- **Ceremonies** — the keys where custody changes hands:
  `auth_register`, `auth_invite_%`, `auth_revoke`, `auth_device_new`,
  `auth_fed_%`. A feed of one-liners.

Quiet state is one line: *"Nothing unusual this week."* Lines that
need a human link out to the room with the lever.

### Alive — the story and the canvas

The story sentence is the headline; the window (24h / 7d / 30d /
all) replaces the old bucket-size selector — bucket size derives
from the window. The sentence adapts: busy day / week / month. All
four numbers are **window-honest** (the old `by_user` counts were
all-time):

| number | query |
|---|---|
| visits (+ sparkline) | `group=none, period=auto` |
| distinct people | `group=user` → count |
| top app | `group=service` → max |
| top user | `group=user` → max |

Panels: activity (stacked by service), people, visitors, services
(small multiples), feed. Top-N lists roll the tail into **"other"**
server-side (`top=N`); "other" expands via the feed with the same
chips, so nothing is unreachable. Every name in every panel is a
chip-adder. **Poll every 30s while the tab is visible** — matches
the server cache TTL; the refresh button retires.

Countries: **dropped** (needs an offline geoip database; the Ips
panel serves the curiosity). Revisitable.

## The endpoints — four, each pulling real weight

The audit's rule: the schemas are genuinely different, so two honest
query endpoints beat one with a split personality.

```
GET /vreji/query      — the human half (ip-log records)
  ?from=&to=          # window, secs
  &key=chunk_%        # wildcard
  &ip=&user=&id=      # equality filters
  &group=none|key|service|user|ip|id
  &period=3600        # optional: bucket counts into a vector
  &top=8              # keep N biggest groups + "other"
  → per group: { count, first_time, last_time, buckets?: [...] }

GET /vreji/series     — the machine half (node records)
  ?from=&to=&key=fed_beacon
  &group=none|col0    # e.g. per-peer (node-id column)
  &period=&agg=count|last|max|min|sum
  &col=0..4           # which column agg applies to
  → per group: { buckets: [...] }

GET /vreji/records    — the raw feed (today's /anything)
  + before=<secs>     # cursor for "load older"

GET /vreji/safety     — exists; unchanged
```

`query` and `series` share the window/group/period grammar. `group=
service` is the pragmatic leak (split key on `_`, take the head) —
one line server-side, saves every client re-aggregating. `keys`,
`ips`, `by_user`, `stats` retire; the 30s querystring-keyed cache
stays. Legacy key names are normalized by a small alias map in the
reader so renames don't break count continuity.

## The recording rulebook

The audit (see appendix) found the format at the root of half the
findings: IPv6 collapses to `0.0.0.0` (the watchman blind to v6
strangers), `auth_revoke` records who was revoked but loses who did
it, the bytes helper is u32-capped and dead code, samn's raw writes
panic on failure and commit per radio packet.

### Schema v2 — the ip-log grows up

Format `ssUUs`, trailing columns optional:

| col | type | meaning |
|---|---|---|
| ip | string | `"1.2.3.4"` or `"2001:db8::1"` — v6 solved |
| actor | string | **always** who held the session — the rule that fixes the inversions |
| id | u64 | resource proquint, as today |
| bytes | u64 | sizes (media, exports) — no 4 GB cap |
| subject | string | the affected *other* user — `auth_revoke` keeps both halves |

Dispatch is self-describing, no registry: format `u…` = v1 legacy
(parsed forever — sonnerie is append-only, old records never
migrate), `ss…` = v2, `UUUUU` = node record, bare `s` = samn.
Readers union v1+v2 transparently. A v3 appends columns without
touching a reader.

**Compactness, verified in the fork's source**: segments are LZ4
level 9 (`write.rs:363`), records group by key (the key stored once
per run), strings are varint-length-prefixed, and a 2-hourly
`compact_service` merges transaction files. Key-then-time sort puts
identical actors/IPs adjacent, so string repeats cost ~1–2 bytes
after compression; ip-as-string vs u32 is a wash, and v6
correctness is worth far more than the residue. A v2 view record is
~40 bytes raw, a few compressed — a busy family's 10k views/day is
~1 MB/month before compression. samn's base64 inflation (4/3) is
tolerated: payloads are tiny, identical readings fold up under LZ4,
and sonnerie has no raw-bytes column type.

### Key grammar

`<prefix>_<object>_<verb>[_error]`. Prefixes are a **closed set**:
the slepau, plus four *machine* pseudo-services — `pool`, `fed`,
`release`, `node` (the box's own vitals: `node_disk`) — which the
Alive canvas excludes and the Safe band owns. No more accidental
pseudo-services.

### The writing changes

Rows marked **✓ landed** are in, each one pinned by a test that fails
when the write is taken away. The rest are the remaining step-1 work.
This table is the only status board; nothing below repeats it.

| change | what | status |
|---|---|---|
| samn keys | `samn_` prefix (`samn_babab_dabab_01`); every radio node used to pollute the service list as its own pseudo-service | ✓ landed (built and read in one place: `common::samn`'s `node_key` / `limb_key` / `parse_key`, and the reader skips a key that isn't samn's instead of parsing an `auth_login` as a node) |
| samn writes | move onto the batching writer — no more `.unwrap()` panics (the module's own rule: logging never kills business logic), no more one blocking transaction per radio packet | ✓ landed (`log_samn`, the one-string-column shape) |
| `auth_invite_error` | splits: `auth_invite_peek_error` / `auth_invite_redeem_error` — recon and failed signups are different facts | ✓ landed |
| `auth_revoke`, `auth_service_new` | actor in the actor column, target in the subject column | ✓ landed |
| `fed_fence` | finally gets its writer — the column the safety screen reads has been permanently empty | ✓ landed (at `fenced::check`, the one place the question is answered; refusals coalesce into one record a minute, because a client retrying at the wrong door is the *normal* shape of a refusal) |
| media | `media_post` / `media_get` carry bytes (un-deads the bytes column) | ✓ landed (bytes = bytes *moved*: a dedup hit still moved the upload, and a range moved its slice, not the file — so the `media_get` write waits for a resolved artifact and a request that served nothing is not a download) |
| chunk socket views | **logged** (`chunk_view`) — reads are logged only over HTTP today, but nearly all real reading is through the socket; without this the Alive story dramatically undercounts the thing it narrates | ✓ landed |
| vreji itself | logs its own reads (`vreji_query`) — the one place someone snooping the household's activity currently leaves no trace | ✓ landed |
| `node_disk` sampler | vreji samples free/total/pool bytes hourly (node record) — enables the disk trend | ✓ landed (`safety::disk_service`, off the same `df` the screen renders; no `df`, no record — an unknown beats a zero that reads as "full") |
| `<service>_boot` | one node record per service start — restart marks, crash-loops visible | ✓ landed (`Slepau::bind`, so the dev binaries and the one binary mark it identically; columns are build and bound port) |
| renames | append-time only; the reader's alias map keeps counts continuous | ✓ landed (`auth_get_user` → `auth_user_get`, `chunk_relayed` → `chunk_relay`, `fed_khealth` → `fed_k_health`; the register is `common::vreji::KEY_ALIASES`, exact-key readers union through `alias_names`, grouping canonicalizes through `alias_key`) |
| schema v2 helpers | `ssUUs` writers (`log_actor`, `log_actor_id`, `log_actor_id_bytes`, `log_actor_subject`) + v1/v2 union reader in `common/src/vreji.rs`; the v1 writers are **gone** (the u32 ip column is a shape we read and can't produce) | ✓ landed |
| zero is absent | an id or a byte count of `0` reads back as *no column*: it is `log_actor_subject`'s positional filler, never a fact. Absent columns leave the JSON, so the feed's `{#if r.id}` can't link to a chunk called `babab` | ✓ landed |

Deferred, named: lasna/zarci log nothing (not built out yet); HTTP
5xx middleware and request latency (domain `_error` keys cover the
real cases); CPU/mem/temp vitals — **vreji is not Grafana**. Disk
earns its sampler because "am I running out?" is a family question;
load averages aren't.

## What this refuses

- **Levers.** No mutating endpoint, ever. Evidence here, buttons in
  the rooms that own them.
- **A dashboard that opens with its menu.** The nav is dead; the
  panels are the nav.
- **Routes as filters.** One canvas, chips in the URL.
- **Alert rules, thresholds, notification config.** The watchman is
  derived or it doesn't ship.
- **Grafana.** No CPU/mem/temp, no latency percentiles, no query
  builder. Disk is the one vital, because it's a family question.
- **A geoip dependency** (for now). The map lost the ship-or-drop.
- **A second safety indicator.** Home keeps the headline, vreji the
  table; auth gets neither.
- **An uptime feature.** Lanes are count-queries painted as
  presence.
- **Two query grammars.** `query` and `series` share
  window/group/period; the difference is only what's counted vs
  aggregated.

## Sequencing — each step pays alone

1. **Schema v2 + rulebook** (`common/src/vreji.rs` + call sites):
   new helpers, actor/subject rule, key splits/renames, samn onto
   the writer, `fed_fence` writer, media bytes, `chunk_view`,
   `vreji_query`, boot records, `node_disk` sampler. Pays alone: the
   log becomes honest even if no UI ever ships. **Done**, renames
   included — see the status column above.
2. **`/query` + `/series` + `records.before`** in `vreji/src/ends.rs`,
   v1+v2 union parsing, alias map, `top=N` + "other", `first_time`.
   **Done** — and the old endpoints retired with the canvas's landing
   rather than waiting for it: `keys`, `ips`, `by_user`, `stats`,
   `anything` and `/{key}` are gone, their every reader rewritten.
3. **The Alive canvas**: one route, chips, window picker, story
   strip, five panels, 30s visible-tab polling. The six routes and
   the 800px column retire. **Done.**
4. **The Safe band**: safety table moved in from Home
   (`Safety.svelte` slimmed to the strip + link), then the history —
   lanes, growth, disk, marks — over `/series`. **Done.**
5. **The Watched band**: three lenses over the same two endpoints.
   **Done.**
6. **Atoms** (deferred): vreji's dialect — *atoms stream past, each
   leaving a mark; the trace becomes the sparkline* — lands at its
   thresholds (empty state, loading) after the atoms playground
   (`interiors.md`, "The motion layer"). Not before.

## Decisions log

| decision | call |
|---|---|
| countries on the story strip | **dropped** — no geoip dependency; revisitable |
| six routes vs one canvas | **collapse** — chips in the URL |
| bucket-size selector vs window picker | **window** — bucket derives |
| liveness | **poll 30s** while visible; no socket until someone stares at vreji all day |
| long tails | server-side `top=N` + "other"; feed + chips reach everything |
| `group=service` key-prefix leak | **taken** — pragmatic, one line |
| feed pagination | `before=` cursor — yes |
| machine queries | **`/series` sibling**, not an overloaded `/query` |
| uptime lanes | count-as-presence paint, no feature |
| home strips | **demote and link** — headline on Home, table in vreji |
| auth safety screen | **no** — evidence/action boundary |
| gate | super-only island; gears filter by access; `CAP_STATUS_READ` gets Home's one line only |
| schema v2 | **yes** — `ssUUs`, trailing-optional, self-describing dispatch |
| chunk socket views | **logged** — the story must not be fiction |
| audit the auditor | **yes** — `vreji_query` |
| lasna/zarci coverage | **deferred** — not built out yet |
| top user honesty | solved by windowed `group=user` — no approximation shipped |
| filler columns | **read as absent** — a positional zero is not a fact (see "zero is absent") |
| asserting on the log | one test log for the whole workspace (`common::test_env::log_db`), emptied per run, written **inline**, and read back through a `since` window — a test can only pass on a record its own run wrote |

## Appendix — the recording census (audited 2026-08)

State of every writer at audit time, before the rulebook. ip-log
helpers: **U** = ip+user, **UI** = +id.

**auth** (26 sites, all U): `auth_login`, `auth_login_error`,
`auth_invite_error` (⚠ two failures under one key: peek + redeem),
`auth_invite_redeem`, `auth_register`, `auth_register_error`,
`auth_reset`, `auth_reset_error`, `auth_get_user` (⚠ odd verb-first
name), `auth_device_new`, `auth_logout`, `auth_service_new` (⚠ logs
the created account, not the creating admin), `auth_invite_new`,
`auth_invite_del`, `auth_revoke` (⚠ logs the revoked user, loses the
actor; two callers share the key), `auth_status`, `auth_fed_invite`,
`auth_fed_invite_del`, `auth_fed_join`, `auth_fed_approve`,
`auth_fed_decline`, `auth_fed_flip`, `auth_fed_handover`,
`auth_fed_pin`.

**chunk** (16 sites, mostly UI): `chunk_get_id`, `chunk_get_page`,
`chunk_export` (U), `chunk_put`, `chunk_del`, `chunk_relayed` (⚠
past tense, alone), `chunk_edit`, `chunk_edit_error` (3 callers),
`chunk_replay`, `chunk_signed` (⚠ id column is a *device* number,
not a chunk id — documented at the call site), `chunk_conflict`. ⚠
Socket *reads* unlogged — coverage differs by transport.

**media** (6 sites): `media_get`, `media_del`,
`media_post_limit_error`, `media_post_error`, `media_post` (2:
dedup hit + new). ⚠ None carry bytes.

**node records** (`UUUUU`): `pool_seal` (seq, chunks, new, bytes,
secs), `pool_shortfall`, `pool_scrub` (checked, bytes, corrupt,
secs, –), `pool_gc` (kept, dropped, marked, swept, freed),
`release_update` / `release_rollback` (via `log_node_now` — a
blocking write, because an `exec` follows and queued records die
with the process), `fed_sync`, `fed_epoch` (4 callers), `fed_fence`
(⚠ **no production writer** — readers and a test only), `fed_heal`,
`fed_khealth` (⚠ no underscore), `fed_beacon` (per peer heard, ~20s
cadence, carries the peer's free bytes), `fed_peer_down`. Peer ids
are u16 proquints in column 0; builds are `version_number` encoded
(`0.4.2` → 4002).

**samn** (⚠ throughout): dynamic keys `{node_quint}` /
`{node_quint}_{limb:02X}` — every radio sensor surfaces as its own
pseudo-service; one base64 string column; raw
`transaction().add_record().unwrap()` — panics on write failure,
blocking commit per event, bypasses the batching writer.

**Defects**: IPv6 → `0.0.0.0` (`ip_to_u32`, commented, pinned by a
test); `log_ip_user_id_bytes` dead code; **vreji's own reads
unlogged** — access to the audit log is unaudited; lasna and zarci
log nothing.

Of those, everything but lasna/zarci is closed: the v1 writers and
`ip_to_u32` are deleted (records already written keep being read),
and every read endpoint that touches records logs `vreji_query`.
`/safety` is the deliberate exception — it answers "is the data
safe", not who did what, and the front door polls it.

**Writer plumbing** (unchanged by this plan): all writes funnel to
one tokio task via unbounded mpsc, batched into one key-sorted
transaction per wake-up; no runtime or dead task → blocking inline
fallback; `DB_PATH_LOG` unset → drop with an error (logging must
never kill a process — the crash-loop rollback writes before any
config is read); queued records are lost on `exec`, hence
`log_node_now` for the release lane.
