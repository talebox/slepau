# vreji — the caretaker's room

> **Status: built** (swept 2026-09-21) — the schema v2 rulebook, the four
> endpoints, the one canvas with its head, the paint kit and the atoms all landed.
> Named and deferred: lasna/zarci log nothing yet, no 5xx middleware or latency,
> no CPU/mem/temp vitals — **vreji is not Grafana**.

vreji is the observatory — *does my box live?* — and the room where the log
becomes readable. `docs/ui/plan.md` owns the system's shape; this doc owns
vreji's meaning, its screen, its four endpoints and the recording rulebook.

## The meaning

Talebox is a family's self-hosted box, and vreji's reader is the family's
**caretaker** — not a dashboard tourist. The caretaker has three questions, in
order: *is our data safe?*, *did anything happen that shouldn't have?*, *is the
house alive?* The product is *"All quiet. Sealed 2h ago, 3 copies current.
Nothing unusual at the door. Busy week — 6 people, mostly chunk."*

**The observatory has no levers.** vreji watches; it never acts — no mutating
endpoint, ever. Evidence lives here, the buttons live in the rooms that own them
(approve → auth, resolve → chunk's inbox), and a watch line that needs a human
links out to the lever's room.

## Who gets in

- **Super-only** (`user_assert_super`), as today.
- **Gears filter by access**: a member sees only the islands they can enter, and
  all gears show to the signed-out (the pitch). vreji never appears on a
  non-super's Home.
- **`CAP_STATUS_READ` buys exactly one line**: the safety strip on Home, no
  expansion, no link. That is the *status account's* contract, not the admins':
  `can()` short-circuits for a super and no longer for an admin
  (`docs/auth_super.md`, Decision 2), so an admin holds the grant only if
  somebody wrote it down — and the strip renders nothing on a refusal.

### Home demotes, vreji absorbs

Home is the porch; vreji is the room. Home keeps its one-line verdicts and loses
the detail squatting inside them:

- The safety strip stays one line; its table **moves into vreji's Safe band**,
  and for a super the strip's tap is an `app_href` link into vreji (a plain
  `<a>` — the cross-island rule). Everyone else's strip is inert. Headline on the
  porch, table in the observatory.
- Conflicts stay (chunk's inbox), the family line stays (auth's panel), identity
  stays; download-my-data left for the account page (`docs/ui/chrome.md`,
  "Relocations") — the exit hatch is a right, not observability.

## The one screen — three bands

Six routes and the 800px column died: filters are **chips in the URL**
(`?user=bob&key=chunk_%`), never routes, so clicking a name anywhere repaints
every panel. Overview first, zoom and filter, details on demand — the nav dies
and the panels are the nav. Safe, Watched and Alive remain this doc's vocabulary
for the caretaker's three answers; on screen they are not furniture ("The second
pass").

### The head — three lines, no headings

The room opens with the three answers themselves, one line each: the verdict line
(dot, headline, backup age), the watch line (quiet or loud), the story line. No
headings above them — band names as on-screen `h2`s would put domain terms where
nobody meets them. The lines *are* the headings, and one shared grid (marker |
text | trailing detail) keeps one left edge, one right edge and the rhythm of the
panels below. Chips and the window sit level with the head: one control surface,
visibly governing everything below it, never inside one answer while the others
obey it.

**The threshold.** First paint plays the atoms dialect where the head will stand
— the island's one loading moment, because one gather means one — then the data
landing crossfades the trace into the three lines. The poll never re-performs it.

### Safe — the verdict and its history

The verdict line carries `/vreji/safety`'s headline and dot, plus the last
backup's age. Expanded it is a **drawer, not a takeover**, two columns on desktop:
the server's `checks` as two dot-lines (backup, damage) with the disk's line
under them (no dot: the screen doesn't judge it), the machine's history beside
them — sentence-first with sparklines:

- **Peer up/down lanes** — the uptime-lane trick below.
- **Growth and disk** — `pool_seal:<dataset>` bytes over time (`pool_seal%`,
  the whole family, since each service seals its own dataset) and the hourly `node_disk`
  sampler: *"your tale is 12 GB, +300 MB this month"*, *"38 GB free, shrinking
  ~2 GB/month"* — the most caretaker number there is.
- **Marks** — seals, scrubs (corrupt in red), gc, updates, rollbacks, a note
  that won't heal, boots. A family's mark (`pool_seal:<dataset>`) earns its
  line without naming its dataset — three lanes seal minutes apart, so the lane
  would split one `sealed a backup ×40` into three — and the shortfall is no
  mark at all: it is the checks' line (`history.js::mark_of`).

**The uptime-lane trick.** A lane per peer, lit where alive, dark where not. No
uptime feature, no state machine, no stored spans: the beacons ride the 20s ping
cadence, so painting a count query as *presence* instead of *height* is the whole
implementation — one grammar, two paints.

### Watched — the watchman

Two canned lenses over the same endpoints everything else uses — **derived,
never configured** (no alert rules, no thresholds UI): **failures** (the `_error`
keys in the window, by key and by ip) and **new faces** (groups whose `first_time`
falls inside it). Ceremonies live in the ledger now — they were already `auth_*`
rows. Quiet is one line — *"Nothing unusual this week."* A line that needs a human
links out to the room with the lever; the lever rides the watchman's last loud line.

### Alive — the story and the canvas

The story sentence is the headline and every number in it is **window-honest** —
visits, distinct people, top app, top user, all through the one `/query` grammar.
The window picker (24h / 7d / 30d / all) replaces the bucket-size selector, and
bucket size derives from the window.

Below it: the activity paint stacked by service, the people / visitors / services
lists beside it, the ledger under the paint — the same question at two zooms. Each
list rolls its tail into a server-side "other" (`top=N`), and every name in every
panel adds a chip. **Poll every 30s while the tab is visible** — the server's cache
TTL — so the refresh button retired; countries are dropped (no offline geoip DB).

## The second pass — composition

The first build landed every feature and composed none: three labeled sections
stacked like a rubric, each with its own fetch loop, error line and "Asking the
log…" — three apps sharing a scrollbar. The bands stay vocabulary, not furniture.

```
┌──────────────────────────────────────────────────────────────┐
│ ● All quiet — backed up 2h ago   [chips]  [24h|7d|30d|all]   │
│ Nothing unusual this week. · Busy week — 6 people, 214 visits │
├──────────────────────────────┬───────────────────────────────┤
│ activity — Bars, in place    │ people · visitors · services  │
├──────────────────────────────┴───────────────────────────────┤
│ ledger — folded runs, tap to unfold · load older             │
└──────────────────────────────────────────────────────────────┘
```

**One gather.** A view change runs one orchestrated load and each panel renders
its slice — one error surface, one first-paint moment, one place the request budget
can be enforced. **A repaint never blanks**: the old paint holds until the new one
is ready — charts update in place, numbers transition, a frame keeps its height,
and a chip or window change dims the old rows instead of clearing them.

### One paint language

The house paint kit is `web/common/comps/paint/`: **Spark** (line), **Bars**
(stacked, the activity chart over the same `/query` buckets), **Lanes**
(presence). All three take data-shaped props, draw colour from the CSS vars and
update in place — heights and opacity transition in CSS. Shared, not island-local:
Parcel bundles per island so location is free, and one theming pass dresses every
app at once.

frappe-charts left with this pass (vreji was its last live user; it rebuilt on
every poll and needed `!important`), and `chartist` follows when samn's `Limb`
migrates to an axis paint. What keeps the kit from becoming another frappe is API
shape, not folder: **data-shaped props, no options bag**; **a new need forks a
paint or fills a slot, never adds a mode flag** (Spark doesn't get `type="bar"` —
Bars exists); **color from the CSS vars, always**.

### The feed is a ledger, not a packet dump

Raw records read noisy — forty `chunk_view`s by one person is one fact. The feed
**folds runs client-side**: consecutive records sharing (key, user, ip) collapse to
one line with ×N and the span, unfolding on tap where the raw rows carry detail.
Folding is presentation only — the raw rows are what unfolds and the `before=`
cursor is untouched. The ledger is one full-width grid — when | what | who | tail,
thin day rules — churn dimmed, `_error` in the warn tone.

### Panels adjust to their data

A panel earns its frame by adding rows the head didn't already say; otherwise it
doesn't render and the grid reflows. Empty states are one line, never an empty
frame.

## The endpoints — four, each pulling real weight

The schemas are genuinely different: two honest query endpoints beat one with a
split personality.

```
GET /vreji/query      — the human half (ip-log records)
  ?from=&to=&key=chunk_%     # window secs (0 = all time / now), wildcard key
  &ip=&user=&id=             # equality filters
  &group=none|key|service|user|ip|id
  &period=3600               # optional: bucket counts into a vector
  &top=8                     # keep N biggest groups + "other"
  → per group: { count, first_time, last_time, buckets?: [...] }
GET /vreji/series     — the machine half (node records)
  ?from=&to=&key=fed_beacon
  &group=none|col0|key       # col0: per peer; key: the marks in one call
  &period=&agg=count|last|max|min|sum
  &col=0..4                  # which column agg applies to
  → per group: { buckets: [...] }
GET /vreji/records    — the raw feed, newest first
  &before=<secs>             # the "load older" cursor
GET /vreji/safety     — the verdict; exists, unchanged
```

`query` and `series` share the one window/group/period grammar; the difference is
only what's counted (records) against what's aggregated (node records).
`group=service` is the pragmatic leak — split the key on `_`, take the head; one
line server-side, so no client re-aggregates. `group=user` counts people only:
service sessions and the logged-out `public` group are absent, filtered
server-side so the tail fold stays honest. The pre-canvas endpoints retired with
the routes that consumed them, the 30s querystring-keyed cache is bounded, and a
renamed key is simply a different key — the retired spelling is not folded in
(the compatibility rule, `docs/timeline.md`).

## The recording rulebook

The log is one append-only database for the whole box; this is the writers' half
of its contract. The audit found the format at the root of half its findings: IPv6
collapsed to `0.0.0.0`, `auth_revoke` lost the actor, bytes were u32-capped, samn's
writes panicked and committed per packet.

**Format `ssUUs`, trailing columns optional and contiguous:**

| col | type | meaning |
|---|---|---|
| ip | string | `"1.2.3.4"` or `"2001:db8::1"` — v6 solved |
| actor | string | **always** who held the session — the rule that fixes the inversions |
| id | u64 | resource proquint, as before |
| bytes | u64 | sizes (media, exports) — no 4 GB cap |
| subject | string | the affected *other* user — `auth_revoke` keeps both halves |

Dispatch is self-describing, no registry: `ss…` is the ip-log record, `UUUUU` a node
record, a bare `s` samn; a `u…` row (an older build's v1) is **not** read, and a
v3 appends columns
without touching a reader. **A zero is absent**: an id or byte count of `0` reads
back as *no column* — a positional filler is never a fact.

**Keys are `<prefix>_<object>_<verb>[_error]`.** Prefixes are a closed set: the
slepau, plus four *machine* pseudo-services — `pool`, `fed`, `release`, `node`
(the box's own vitals, `node_disk`) — excluded from the Alive canvas and owned by
the Safe band; samn's records carry their `samn_` prefix. Renames are append-time
only, and a renamed key's old rows are **not** folded in — the key is exactly
what is written (the compatibility rule, `docs/timeline.md`). A **per-dataset**
node record carries the dataset as the key's suffix — `pool_seal:<dataset>`,
`pool_shortfall:<dataset>` — because its five columns are all numbers, and a
reader asking for the box's seals means the whole family, never one lane.

The writing rules:

- Every write goes through the v2 helpers (`log_actor`, `log_actor_id`,
  `log_actor_id_bytes`, `log_actor_subject`); the v1 writers are gone — a u32 ip
  column is a shape this workspace reads and can no longer produce.
- A failure gets its own key: `auth_invite_peek_error` and
  `auth_invite_redeem_error`, never one shared key.
- A byte count is bytes *moved* (kurji's `media_get` writes what the request
  served); an event that must survive an `exec` writes through `log_node_now`.
- A service marks its own start (`<service>_boot`), and a lane's whole
  life is rows: `<service>_boot_try` committed *before* its port binds (a
  lane that never came up is then a row rather than an absence),
  `<service>_boot` when it comes up — whose third column is what the life
  before it left behind, `LIFE_NO_GOODBYE` being the crash record, since a
  crash cannot write its own — `<service>_boot_error` when its build died,
  and `<service>_exit` when it reaches its teardown. The box's samplers
  write node records too: `node_disk` hourly (disk earns its sampler — "am I
  running out?" is a family question), `pool_gc_skipped` when a pass skips a
  carrier head it can't resolve, `media_orphans` per boot sweep, and
  `chunk_unhealable` (the note's id, and the conflict copies this box had
  counted when it spoke) once one note has forked past the threshold
  (`slepau/chunk/src/unhealable.rs`) — one row per note, however many forks
  follow, because the log is what remembers it.
- vreji logs its own reads (`vreji_query`), coalesced at the writer: one record per
  actor per minute, the `fed_fence` precedent.
- Logging never kills business logic: writes funnel to one batching task, with no
  runtime or a dead task they fall back to a blocking inline write, and with
  nowhere to write it they drop with an error. A hung disk stalls the writer,
  never the runtime; a commit that panics loses its batch and says so.
- Retention is `docs/persistence.md`'s: vreji keeps everything unless the
  `storage.log_keep` setting names a window; samn keeps a year raw, then folds
  older rows into five-minute means.

**Compactness.** Segments are LZ4-compressed, records group by key so the key is
stored once per run, strings are varint-length-prefixed, and the 2-hourly upkeep
compacts transaction files (`maintenance_service`). Key-then-time sort puts
identical actors and ips adjacent, so string repeats cost a byte or two after
compression: ip-as-string against u32 is a wash, and v6 correctness is worth far
more than the residue.
