# vreji — the caretaker's room

> **Status: built** (swept 2026-09-21) — Sequencing steps 1–7 landed: the
> schema v2 rulebook, `/query` + `/series`, the Alive canvas, the Safe and
> Watched bands, the recomposition and the atoms. What is deferred stays
> deferred and named ("Deferred, named"): lasna/zarci log nothing yet, no
> HTTP 5xx middleware or latency, and no CPU/mem/temp vitals.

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
- **Whoever holds `CAP_STATUS_READ`** gets exactly the one-line safety
  strip on Home. No expansion, no link. That's the whole contract for
  that reader — and it is the *status account's* contract, not the
  admins': `can()` short-circuits for a super and no longer for an
  admin (`docs/auth_super.md`, Decision 2), so an admin holds the grant
  only if somebody wrote it down. The strip renders nothing on a
  refusal, so an admin simply stops seeing it.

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
- Download-my-data is not vreji's either — the exit hatch is a right,
  not observability. It has since left home for the account page
  (docs/ui/chrome.md, "Relocations").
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
(The bands below are the plan's anatomy; how they compose into one
room was revised after the first build — see "The second pass —
composition".)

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
- ~~**Ceremonies**~~ — collapsed into the ledger (2026-08): the keys
  where custody changes hands were already there as `auth_*` rows,
  and the watchman saying them again was the same fact twice.

Quiet state is one line: *"Nothing unusual this week."* Lines that
need a human link out to the room with the lever, which rides the
watchman's last loud line.

### Alive — the story and the canvas

The story sentence is the headline; the window (24h / 7d / 30d /
all) replaces the old bucket-size selector — bucket size derives
from the window. The sentence adapts: busy day / week / month. All
four numbers are **window-honest** (the old `by_user` counts were
all-time):

| number | query |
|---|---|
| visits | `group=none`, flat — the sentence's spark went with the 2026-08 trim; the bar chart owns the shape |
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

## The second pass — composition

The first build landed every feature and composed none of them.
Three labeled sections stacked like a rubric, each with its own
fetch loop, its own error line, its own "Asking the log…" — it reads
as three apps sharing a scrollbar. The plan was implemented
literally; this section is what the room learned by being stood in.
The bands survive as this doc's vocabulary. They stop being
furniture.

```
┌ ● All quiet — backed up 2h ago                [chips]  [24h|7d|30d|all] ┐
│ Nothing unusual this week.                                              │
│ Busy week — 6 people, 214 visits, mostly chunk                          │
├────────────────────────────────────────────┬───────────────────────────┤
│ activity — stacked bars, updates in place  │ people · visitors ·        │
│                                            │ services (compact rows)    │
├────────────────────────────────────────────┴───────────────────────────┤
│ ledger — folded runs, tap to unfold · load older                        │
└──────────────────────────────────────────────────────────────────────┘
```

### The head — three lines, no headings

"Safe", "Watched", "Alive" as on-screen `h2`s violate this doc's own
rule — domain terms stay where the user meets them, and nobody meets
a band. The room opens with the three answers themselves, one line
each: the verdict line (dot, headline, backup age), the watch line
(quiet or loud), the story line. No headings above them; the lines
*are* the headings — structure is one shared grid (marker | text |
trailing detail), so the three answers keep one left edge and one
right edge, the rhythm of the panels below. The story's inline
spark is gone (2026-08): it was the bar chart un-stacked, and the
bar chart carries that shape. The controls (chips + window) move to
room level, one row with the head — today they render inside Alive
while Watched obeys them too, which is exactly why the bands read
as separate rooms with private rules. One control surface, visibly
governing everything below it.

### The verdict detail — a drawer, not a takeover

Expanded, the first build's Safe is the whole screen even on
desktop: a nine-row table, lanes, a 180px framed chart, a disk
strip, twelve marks — one column. Recomposed: the verdict line
expands into a drawer laid out in **two columns on desktop** — the
table one side, the history the other. The history speaks
**sentence-first with sparklines**, the way disk already does;
growth loses its framed chart for the same sentence + spark shape.
Marks cap at six, "more" reveals the rest. The lanes stay as they
are — they're the tightest paint in the band.

### One paint language

The sparklines are the island's best surface, and frappe is the odd
one out: it rebuilds from scratch on every poll (the visible
blank-and-reset), needs `!important` overrides to sit in the theme,
and vreji is its **last live user** (samn's live path is `ChartIst`;
`LimbFrappe.svelte` is dead). Drop it and grow the **house paint
kit** instead — `web/common/comps/paint/`: **Spark** (line),
**Bars** (stacked, the activity chart from the same `/query`
buckets), **Lanes** (presence). Shared kit, not island-local: Parcel
bundles per island so location is free, and the paints draw from the
global tone/hue vars, so they're app-agnostic by construction — one
theming pass dresses every app at once. All three update in place;
heights and opacity transition in CSS. The reset jank is gone by
construction, not by patching frappe's lifecycle.

What keeps the kit from becoming frappe-in-our-repo is API shape,
not folder — the three wrappers already fossilized in `comps/`
(`Chart`, `ChartIst`, `ChartJS`, one per third-party lib) are the
cautionary tale, and *wrapping someone else's options object* is
what caused them. The kit's rules: **data-shaped props, no options
bag** (`buckets`, `datasets`, `labels`, `tone` — never
`{axisOptions}`); **a new need forks a new paint or fills a slot,
never adds a mode flag** (Spark doesn't get `type="bar"` — Bars
exists); **color from the CSS vars, always** — no color props.
Endgame: `frappe-charts` and `chart.js` (zero live users) delete
with this pass, `LimbFrappe`/`ChartJS`/`Chart` with them; `chartist`
follows when samn's `Limb` migrates — which is the moment an axis
paint joins the kit, with a real second consumer proving its shape.
Zero chart dependencies.

### A repaint never blanks

The rule the 30s poll and every chip-tap must obey: **old paint
holds until new paint is ready.** Charts update in place, never
rebuild. Rows and numbers transition rather than jump-cut. A panel's
frame keeps its height while its content changes. The feed today
resets to "Asking the log…" on every chip or window change — instead
the old rows stay, dimmed, until the new page lands. Loading lines
exist on first paint only.

### The threshold — atoms land

The atoms deferral has expired: its condition was the playground
(`interiors.md`, "The motion layer"), and the playground shipped —
`comps/Atoms.svelte` *is* vreji's dialect (dots stream past, each
leaving a mark, the trace drawn as a polyline so "the trace becomes
the sparkline" is literal), tuned in `play/AtomsPlay.svelte` and
mounted nowhere else. The recomposition is what makes mounting it
right: three bands meant three "Asking the log…" lines — three
stages for one animation — while one gather means **one first-paint
moment**, the island's only loading threshold. So: first paint plays
the dialect where the head will stand, and data arriving crossfades
the trace into the head's three lines — same place, same paint
language, not a component swap (the story's Spark it used to become
went with the 2026-08 trim). The empty box (*"Nobody's been by yet."*)
plays it `loop=false`, once — the empty state is the identity
animation. The refusals hold: never on working screens, and the 30s
repoll never re-plays it — repaints never blank and never
re-perform.

### The observatory logs itself once

`vreji_query` is written per request, and one paint of the room is
~23 requests (Safe fires ten `/series`, Watched eight, Alive four,
the feed one), repolled every 30s — so a minute in the room fills
the feed with the watching of it. The audit's intent is "someone
read the log", not "someone's browser fetched 23 panels". Same shape
as `fed_fence`: **coalesce at the writer, one record per actor per
minute.** Half the feed's noise dies at the source. (This amends the
"vreji itself" row of the status board; the trace survives, the
storm doesn't.)

### The feed is a ledger, not a packet dump

Even with the self-noise gone, raw records read noisy: forty
`chunk_view`s by one person is one fact. **Fold runs client-side** —
consecutive records sharing (key, user, ip) collapse to one line
with ×N and the span (*bob · chunk_view ×41 · over 3 min*); tapping
unfolds the run. The page is 100 raw rows — folded, that still
reads short. Folding is presentation only: the raw rows are what
unfolds, and the `before=` cursor is untouched. Presentation is one
full-width grid — when | what | who | tail, thin day rules — not
the earlier hand-heading "statement" layout (see the decisions
log).

### Fewer questions per paint

~23 requests per paint is a request storm the cache forgives but the
network tab doesn't. The budget is **9**:

- Ceremonies cost zero calls — they read from the ledger's page (they
  were one `/records?key=auth_%` for a while; the 2026-08 trim
  retired even that when the watchman's ceremony lens collapsed into
  the ledger).
- `/series` learns `group=key`, so the count-marks (seal, scrub, gc,
  release, boot) are one call instead of six; the scrub-corrupt
  check keeps its own (`agg=max`, different question).
- Alive's four stay — different groups, honest questions.
- **The verdict's history leaves the paint.** Its five `/series` are
  hours and days wide and live behind a drawer that starts closed;
  re-asking them every thirty seconds answered nobody. They load
  when the drawer opens and repoll only while it's open — details on
  demand, which is the same principle the whole canvas is built on.
  That is what makes nine a real number and not a rounding: the
  verdict, Alive's four, the watchman's three, one ledger page.

And one gather instead of three: the bands' triplicated
load/err/signature scaffolding (plus the twice-pasted `real` /
`by_count_desc` helpers) collapse into **one orchestrated load in
the store** — a view change runs one gather, each panel renders its
slice. One error surface, one first-paint state, and the request
budget has a single place to be enforced.

### Panels adjust to their data

A one-person box renders a people panel with one row that the story
sentence already spoke. A panel earns its frame by adding rows the
head didn't already say; otherwise it doesn't render, and the grid
reflows. Empty states are one line, never an empty frame — the Safe
band already lives by this; the canvas joins it.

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
  &group=none|col0|key # col0: per-peer; key: the marks in one call
                       #   (key, second pass — see "Fewer questions")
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
stays — bounded (2026-09-07): an insert drops every answer past its
TTL and holds at most 64, the oldest going first, so a day of sliding
windows is no longer a day of memory. Legacy key names are normalized
by a small alias map in the reader so renames don't break count
continuity.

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
touching a reader. Rows leave only by retention (2026-09-07,
`common::sonnerie::retention`, `docs/persistence.md`): vreji's stay
forever unless `LOG_RETENTION_DAYS` names a window, and samn's rows
older than a year are five-minute means — one row per limb per bucket,
stamped at the bucket's start, folded in place of the raws and read
exactly as raw ones are.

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
| kurji | `media_post` / `media_get` carry bytes (un-deads the bytes column) | ✓ landed (bytes = bytes *moved*: a dedup hit still moved the upload, and a range moved its slice, not the file — so the `media_get` write waits for a resolved artifact and a request that served nothing is not a download) |
| chunk socket views | **logged** (`chunk_view`) — reads are logged only over HTTP today, but nearly all real reading is through the socket; without this the Alive story dramatically undercounts the thing it narrates | ✓ landed |
| vreji itself | logs its own reads (`vreji_query`) — the one place someone snooping the household's activity currently leaves no trace | ✓ landed |
| `node_disk` sampler | vreji samples free/total/pool bytes hourly (node record) — enables the disk trend | ✓ landed (`safety::disk_service`, off the same `df` the screen renders; no `df`, no record — an unknown beats a zero that reads as "full") |
| `<service>_boot` | one node record per service start — restart marks, crash-loops visible | ✓ landed (`Slepau::bind`, so the dev binaries and the one binary mark it identically; columns are build and bound port) |
| `chunk_cycle_cut` | one node record per parent link chunk cuts at boot to break a persisted loop (child, parent) — the box boots instead of panicking, and the cut is on record | ✓ landed (D2, `Graph::cut_cycles`; pinned by `a_persisted_loop_boots_with_one_link_cut_and_a_record`) |
| `pool_gc_skipped` | one node record per GC pass that skipped carrier heads it could not resolve (count in the first column) — the loud event POOL-2 asked for; a warn alone was invisible | ✓ landed (`common::init::backup::report_gc`; pinned by `a_skipped_carrier_head_is_a_record`) |
| `media_orphans` | one node record per boot sweep of kurji's blob store — orphans found, their bytes, how many sat past the history window and were swept, bytes freed, the grace in seconds: the blob GC's account of itself, so silent disk growth is a line on the canvas (MEDIA-4) | ✓ landed 2026-09-07 (`media::db::def::orphan_sweep`; pinned by `an_orphaned_blob_is_counted_then_swept_past_the_grace_window`) |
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
   the writer, `fed_fence` writer, kurji bytes, `chunk_view`,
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
6. **The recomposition** (second pass — see "The second pass —
   composition"): the head's three lines replace the band headings,
   controls go room-level, the verdict drawer goes two-column,
   frappe leaves for the paint kit (`comps/paint/` — frappe,
   chart.js and their dead wrappers delete with it), repaints never
   blank,
   `vreji_query` coalesces at the writer, the feed folds runs,
   `/series` learns `group=key`, ceremonies become one call, the
   three gathers become one. Pays alone: the same features, finally
   one room. **Done.**
7. **Atoms** (unblocked — the playground shipped, `comps/Atoms.svelte`
   is the dialect): rides the recomposition's single first-paint
   state — the loading threshold plays the dialect and crossfades
   into Spark; the empty state plays it once. Lands with or right
   after step 6, never before it — three loading lines would mean
   three stages. See "The threshold — atoms land". **Done**, with
   step 6.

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
| gate | super-only island; gears filter by access; `CAP_STATUS_READ` gets Home's one line only — the grant is the status account's, never an admin's ambient one |
| schema v2 | **yes** — `ssUUs`, trailing-optional, self-describing dispatch |
| chunk socket views | **logged** — the story must not be fiction |
| audit the auditor | **yes** — `vreji_query` |
| lasna/zarci coverage | **deferred** — not built out yet |
| top user honesty | solved by windowed `group=user` — no approximation shipped |
| people vs sessions | **`group=user` counts people only** — service actors (the closed slepau set: the librarian filing, chunk/tavla telling kurji what they reference) and the logged-out `public` group as absent, filtered server-side so the `top=8` fold stays honest; an empty v2 actor reads as absent too, never as a person called "". Their traffic stays in `group=service`, the ledger, and behind an explicit `user=` chip |
| filler columns | **read as absent** — a positional zero is not a fact (see "zero is absent") |
| asserting on the log | one test log for the whole workspace (`common::test_env::log_db`), emptied per run, written **inline**, and read back through a `since` window — a test can only pass on a record its own run wrote |
| band names on screen | **dropped** — plan vocabulary, not furniture; the three answer-lines are the headings |
| controls' home | **room-level** — one surface, visibly governing everything; never inside one band |
| frappe-charts | **dropped** — last live user; the house paint kit (Spark, Bars, Lanes) updates in place |
| the paint kit's home | **`comps/paint/`, shared** — Parcel bundles per island so location is free; tone/hue vars make paints app-agnostic; robustness compounds across apps |
| kit API discipline | **data-shaped props, no options bag** — a new need forks a paint or fills a slot, never a mode flag; color from CSS vars only (the three fossilized wrappers in `comps/` are the cautionary tale) |
| chart dependencies | **endgame zero** — frappe + chart.js delete now (with `Chart`/`ChartJS`/`LimbFrappe`); chartist when samn migrates, and axes join the kit then |
| repaints | **never blank** — old paint holds until new paint is ready; loading lines on first paint only |
| `vreji_query` volume | **coalesced at the writer** — one record per actor per minute, the `fed_fence` precedent |
| feed presentation | **folded runs** — ×N per (key, user, ip) run, unfold on tap; raw rows and `before=` untouched |
| ledger structure | **one full-width grid: when \| what \| who \| tail** (2026-08 rewrite) — who is the user or, anonymous, the ip: one identity per row, never two columns side by side, and none blank. No ip/bytes columns — beside each other they read as noise. Retires the hand-heading "statement" layout (`by_hand`): its who·where headings made the panel hug its content instead of filling it |
| ledger colour | **plain text, muted edges** — the key and the actor carry the row, time and the tail are muted; chips stay clickable, the underline on hover is what says so |
| ledger spine | **a clock column, thin day rules** — `14:32` anchored in its own column, a hairline across the grid where the date changes; a column of "1 m / 8 m ago" was soup, and the head already says how fresh the room is |
| ledger weights | **churn fades, errors come forward** — `_get/_view/_query/_list` runs dim (still there, still counted), `_error` keys wear the warn tone; the session poller stops being typeset like a deletion |
| ledger unfold | **×N is a button only when the raw rows carry detail** (an id, a subject) — twenty-two bare timestamps is an empty list wearing a button |
| ledger placement | **under the paint, beside the lists** — same question at two zooms in one column; a full-width band was a 40em text column alone in an 80em panel |
| verdict drawer | **checks, not stats** — the server's `checks` (per-check worst state, evidenced only) drive three dot-lines (backup, damage, disk); the dl of raw numbers folds behind "the numbers", and when the rest pass the fold's one line says so |
| request budget | **9 per paint** — one gather in the store, `group=key` on `/series`, and the verdict's history out of the paint entirely (it loads with the drawer); the ceremonies call retired with the watchman's third lens |
| `--paint-l` | the kit's one drawn-surface lightness, in `water.css` beside `--links` — the only thing the two themes disagree about, so the only thing a paint has to be told |
| atoms | **unblocked** — the playground condition is met; rides the recomposition's one first-paint moment + the empty state; trace crossfades into the head's lines; never on repolls |
| story spark | **dropped** (2026-08 trim) — it was the bar chart un-stacked; the sentence stays, the empty state keeps its atoms trace |
| watch ceremonies | **collapsed into the ledger** (2026-08 trim) — they were already there as `auth_*` rows, and the watchman saying them again was the same fact twice; failures + new faces keep the head, the front-desk lever rides the watchman's last loud line |
| "backed up" repetition | **once per level** (2026-08 trim) — the summary line says it, the drawer's seal check judges it; the dl's "Last backup sealed" row was the third copy and went |
| head structure | **one shared grid, no captions** (2026-08) — marker \| text \| trailing detail; the three answers keep one left edge and one right edge, the rhythm of the panels below; the band labels stay demoted |
| filter history | **one entry per session** (2026-08) — the first chip/window change from the clean room pushes, every further one replaces; back returns to the unfiltered room in one press and leaves the island in two, and popstate to the clean root re-arms the push |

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

**kurji** (6 sites): `media_get`, `media_del`,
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
transaction per wake-up, committed on the blocking pool one batch at
a time (2026-09-07: a disk that hangs stalls the writer, never the
runtime; a commit that panics loses its batch, says so, and the
writer takes the next); no runtime or dead task → blocking inline
fallback; `DB_PATH_LOG` unset → drop with an error (logging must
never kill a process — the crash-loop rollback writes before any
config is read); queued records are lost on `exec`, hence
`log_node_now` for the release lane. The one reader outside vreji,
samn's `record_json`, skips a record it can't read (a column type
this workspace never writes, a payload that won't decode) with one
error line instead of panicking the request.
