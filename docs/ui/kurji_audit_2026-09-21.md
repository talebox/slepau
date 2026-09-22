# kurji's room — the Library and the seam

> **Status: report** (2026-09-21) — a read-only audit of `web/apps/kurji/`
> and dacru's `kurji/` room. No component or Rust code changed; §3's ids are
> the next wave's handles, and §1 answers the owner's question.

**Walked, read-only:** `web/apps/kurji/{store,views,resource_ping}.js`,
`Tabs|Room|Rail|Views|Index|Field.svelte`, `slepau/kurji/src/{views.rs,socket.rs,db/views.rs}`,
`client/src/counter.rs`, `dacru/src/{kurji.rs,fs.rs,courier.rs,room/mod.rs,sync.rs}`,
`docs/{room,kurji,dacru,anchor,family_services,notifications}.md`. No browser, no
mount — §5 says what that leaves out.

## 1. The Library, exactly

**A view** is a stored question: `{id, name, owner, membership, layout, order,
fence, edits, created, starter}` (`slepau/kurji/src/db/views.rs:53-88`) —
membership (all_of/any_of/none_of + folders in/out, `views.js:281`), layout
(`flat|by-date|by-kind|by-person|group-by-<label>` + a name scheme,
`views.js:480-506`), order (`newest|closest`), and the fence. Both surfaces
read the same resolved answer (`docs/kurji.md:342-345`; `socket.rs:550-560`).

**The Library is not a view and is never stored.** It is `view_id$ === null`
plus `question$` holding `blank_question()` in module state (`store.js:32-48`),
rendered by the same `Room.svelte` at the bare route (`Room.svelte:91-131`).
The design of record says it: "the blank question, unsaved, both wings…
narrowing the Library writes nothing" (`docs/room.md:33-42`).

| manipulation | a saved view | the Library | the gate |
|---|---|---|---|
| rename | rail name field → `PATCH {name}` (`Room.svelte:314-324`) | the same field *mints a view* (`Room.svelte:325-336`) | no record to patch |
| save / overwrite | auto-PATCH on an 800 ms trailing debounce (`Room.svelte:226-285`) | nothing; the mint is the only write | `if (view && …)`, `Room.svelte:254`; early return, `:262` |
| drop in / drag out / edge | upload + `POST /views/{id}/fence {in}` (`Room.svelte:775-806`); `do_fence("out", id)` (`:717-719`); rail edge section (`Rail.svelte:774-778`) | uploads only (bubbles to the island's body-drop, `Room.svelte:748-753`, `Index.svelte:186-201`); no × rendered (`Room.svelte:897,943`); no edge | the fence and `/edge` doors need a view id |
| membership / layout / sort | editable *and persisted* | editable, never persisted | `Room.svelte:254` |
| delete / a dir at the mount | shelf card (`Views.svelte:130-136`); `kurji/<name>/` | neither (`Views.svelte:141-190`; §2) | no id; `ViewMeta` is the mount's only list |
| tab pinning | **no one has it** — the row is the server's list in `created` order (`Tabs.svelte:31-33`, `db/views.rs:2496-2508`); no field, no UI | same | nothing exists to deny |

**Why:** persistence being off is deliberate (`docs/room.md:39-49`), and every
code gate follows from there being no record — `view_id$ === null`
(`Room.svelte:254,262,751-753,897`), no id for fence/edge (`Rail.svelte:774-778`),
no shelf row (`Views.svelte:141-190`). The one accident that matters: the
head's `view &&` guard (`Room.svelte:596-604`) makes "narrowed — not saved"
unreachable for the Library, though `docs/room.md:223` promises the head says
when a narrowing is transient — the Library's always is. Three gestures discard
it silently: the active tab (`Tabs.svelte:36-41`), `+` (`:43-49`), leaving the
island (`Index.svelte:155-165`); a reload blanks it, and nothing writes
`localStorage` (grep: none).

## 2. The seam — dacru's `kurji/` room

**What renders today.** `kurji/` is one of the mount root's four doors
(`fs.rs:64-72`). Inside: the counter's records flat and newest-first
(`Fetch::Records` → `views/all/paged`, `courier.rs:122-123`, `docs/dacru.md:550-560`),
the facet rooms, and one directory per saved view (`kurji.rs:1421-1443`); with
**exactly one** view its members also blend into `kurji/`'s top (the
single-view collapse, `kurji.rs:1423-1477`). A view dir is flat or grouped —
`by-date` → `YYYY_MM/`, `by-kind` → the eight kind words, `by-person`/
`group-by-<label>` → one `ungrouped/`, unknown/`tree` → flat (`group_key`,
`kurji.rs:1694-1712`) — named by rule (`given` keeps the leaf; `datetime` →
`YYYY_MM_DD_HH_MM_SS.ext` off taken→created, `kurji.rs:1715-1744`), plus
`.librarian` and `.status` (`kurji.rs:1621-1692`). **Derived:** the socket
`views` list whole + `views/{id}/paged` to the end (100/page, walled at 1000
pages with `complete:false` + reason, `counter.rs:40-46,344-350`); membership
and fence are resolved server-side (`kurji.rs:434-441`). **Freshness:** two 10 s TTLs (`kurji.rs:1109,1225`; `room/mod.rs:265`) + the
kernel's 1 s cache (`fs.rs:111`); no watch, poll or ping (`sync.rs:976-984` has
no kurji row), and `KurjiRoom::forget()` — "the nudge a resource ping gives"
(`kurji.rs:578-579`) — has no production caller: the `Room` trait's no-op
default wins (`room/mod.rs:805`, `fs.rs:744-752`).

| dimension | the app | the mount |
|---|---|---|
| the Library | a first tab over *everything you own*, both wings | no face; the root is the **counter** (`views/all/paged` never sees the attic, `docs/kurji.md:263-266`) — and silently becomes one view's contents when exactly one exists |
| names | tab = the name as typed; duplicates allowed (`clean_name` only trims, `views.rs:207-213`) | duplicates get `_<id>` (`kurji.rs:1150-1155`); a view named like a record/facet room is **filtered out** (`fs.rs:1431-1437`) and `kurji/<name>` resolves to the record/facet (`fs.rs:697-711`) — the view is silently unreachable |
| view-dir order | tabs created-ascending (`db/views.rs:2506`) | `root_view_rows` iterates a `HashMap` (`kurji.rs:1452-1461`) — arbitrary between runs |
| order inside a view | re-sorted by the question's clock, `taken` by default (`Room.svelte:360-386,434-449`) | the paged answer's order — `created` desc + closest rank (`db/view.rs:29-33,197-198`; `socket.rs:268-278`) |
| `by-date` months | off the question's clock (`Room.svelte:434,443-449`) | `YYYY_MM/` off `taken`→`created` **always** (`kurji.rs:1694-1700`, `counter.rs:104-122`) — an "added"/"changed" clock groups by the wrong date |
| `by-person` / `group-by` / `tree` | real sections / a real tree | one `ungrouped/` / flat, said aloud in `.librarian` — a documented degrade (`docs/kurji.md:361-372`, `docs/dacru.md:311-315`) |
| fence verbs | drag in / drag out | `mv` in/out is **promised in the parity table** (`docs/kurji.md:344-349`) but `EPERM`, log sentence only (`kurji.rs:1540-1555`; `docs/dacru.md:354-358` agrees with the code) |
| freshness | a `views` ping lands in ~400 ms (`views.rs:287`, `resource_ping.js:21`, `store.js:92-141`) | ≤10 s + 1 s kernel TTL, no push |
| counts | whole-membership count when asked (`views.js:982-987`) | `.status` prints the rows actually rendered (`kurji.rs:1347-1352`) |
| name scheme | nothing sets `datetime` (`layout_wire` defaults `given`, `views.js:496`; `Room.svelte:262` only preserves it) | implements both — a feature with no app control |

**Genuinely fine, worth saying:** membership has one author
(`socket.rs:550-560`) and the fence rides inside that answer, so a drop in/out
is visible in the mount without dacru knowing the fence exists
(`docs/kurji.md:271-303`); a member's inode is the flat listing's own
(`kurji.rs:1268-1275`); degrades are loud (`.librarian` names an undrawable
layout, `kurji.rs:1626-1631`; `.status` carries count + why, `kurji.rs:1666-1692`);
names are remount-stable (`kurji.rs:669-676`); kind is one vocabulary whose
mime/extension mirror only covers what the paged rows don't send
(`counter.rs:89-97`).

## 3. The ranked list

Order: owner-impact, then fix size. **K1–K5 are drilled** (path, edge cases, tests, files); K6–K10 are the tail.

### K1 — The Library never says it isn't saved, and three gestures throw a narrowing away (small)

- **Broken:** you narrow the Library, see a real count, leave for another
  island (or reload, or tap `+`), and it is gone with no signal — the one line
  built for exactly this is view-gated.
- **Path:** `head_of` (`Room.svelte:596-604`) is the head's only writer;
  `go_library`/`fresh` (`Tabs.svelte:36-49`) set `view_id$` null + `question$`
  blank; `Index.svelte:155-165` blanks the same stores; `store.js:32-48`.
- **Fix (smallest):** let the head say it for the Library too — drop the
  `view &&` guard for the non-blank case and use `… · not saved — name it to
  keep` (a voice call; `docs/voice_audit_2026-09-12.md` owns the lane), and
  extract `head_of` as a testable `head_line(...)` in `views.js`.
- **Must hold / pins:** the blank Library stays silent (`:598`), `biggest` is
  transient too, the gone-view tip stays (`:876-878`), and the view wording
  quoted in `docs/room.md:223` is untouched. `views.test.js` (pure helpers; a
  component pin needs a new `web/e2e` page test), `Room.svelte`, `views.js`.
  Size: one wave slice.

### K2 — Naming the Library mints a view that is *not* the question you were looking at (small wave)

- **Broken:** type a word in the rail's tail (no Enter), watch the head count
  include it, then name the view — the word is not in the view and the count
  jumps.
- **Path:** `Rail`'s name input `on:change → on_save` (`Rail.svelte:391-394`)
  → `save_name` (`Room.svelte:314-336`) mints `{name, membership, layout, order}`
  and drops `q`; the head shows `q` (`Room.svelte:602`); `create_view` has no
  `q` (`views.js:989-994`); Enter crystallizes the tail (`Rail.svelte:209-217`);
  `question.q` is transient by design (`docs/room.md:141`).
- **Fix (smallest):** a pure `mint_membership(question)` in `views.js` —
  `q.membership` plus a `text` filter for a non-empty tail, deduped through
  `find_filter` exactly as `keep_word` does; `save_name` sends it.
- **Must hold / pins:** a word already in the membership; Enter pressed first
  (`q` empty — no double-add); a settling meaning word still rides and settles
  later (`docs/room.md:166-170`); `layout_wire`'s name argument.
  `views.test.js` (assert parity with `keep_word`'s rule), `Room.svelte`,
  `views.js`. Size: one slice; the only product call is crystallize vs ask.

### K3 — The mount's view-dir order is arbitrary, and duplicate names wear two faces (one-liner + one decision)

- **Broken:** `ls kurji/` and the tab row are one set in two orders; two views
  with one name read identically as tabs but as `name` and `name_<id>` under
  `kurji/`.
- **Path:** `root_view_rows` iterates `self.view_by_name`, a `HashMap`
  (`kurji.rs:1452-1461`); `refresh_views` rebuilds it each 10 s rung and its
  sort (`kurji.rs:1128`) only decides who keeps a clean dirname
  (`kurji.rs:1150-1155`, `naming::suffixed`, `naming.rs:51`);
  `fs.rs`'s `kurji_root_extras` (`fs.rs:1421-1443`) emits them in that order;
  tabs are created-ascending (`Tabs.svelte:31-33`, `db/views.rs:2506`).
- **Fix (smallest):** sort the collected rows by `(created, id)` — `created`
  is already on `ViewMeta` (`counter.rs:307-317`); decide the name half
  separately (K6).
- **Must hold / pins:** the single-view collapse keeps the view's own rows
  after the dir (`kurji.rs:1466-1472`); extras ride *in front of* the records
  so row numbers stay stable across pages (`fs.rs:1266-1280`); per-directory
  clash naming stays created-ascending (`kurji.rs:1355-1363`). An in-crate
  dacru test over a three-view fixture (pattern
  `a_second_views_birth_never_breaks_the_firsts_own_path`, `kurji.rs:2419`).
  `dacru/src/kurji.rs` + tests. Size: the order half is a one-liner.

### K4 — A `by-date` view with an "added" or "changed" clock groups by the wrong date at the mount (wave)

- **Broken:** the web's month headers follow the question's clock; the mount's
  `YYYY_MM/` always follows taken→created — one view, two calendars.
- **Path:** the app uses `question.clock` (`Room.svelte:434,443-449`;
  `clock_of(membership)`, `views.js:411-412`); the clock lives only in the
  membership and `ViewMeta` carries none (`counter.rs:307-317`), so `group_key`
  uses `r.mtime_ns()` (`kurji.rs:1694-1700`), i.e. taken→created
  (`counter.rs:104-122`); `build_view` → `group_key` is the whole chain.
- **Fix (smallest):** carry the view's `clock` beside `order` on
  `views/{id}/paged` (`socket.rs:583-597` already carries `order`), parse it
  onto `Listing` (`counter.rs:326-334`), and let `group_key` choose
  `taken`/`created`/`places.mtime` (all three are on the record,
  `counter.rs:73-122`; `mtime` needs the `places` query flag — one tree walk
  per page, `db/view.rs:199-208`). Absent field → flat + `.status` says so.
- **Must hold / pins:** undated/no-place records must not invent a month (the
  app's "Sometime" tail is the model, `Room.svelte:441-443`); `datetime` names
  keep their own taken→created rule (`docs/kurji.md:295-300`). A socket test
  for the field, `read_page` in `client/src/counter.rs`, and an "added"-clock
  case on `by_date_groups_into_month_subdirectories` (`kurji.rs:2502`).
  `slepau/kurji/src/socket.rs`, `client/src/counter.rs`, `dacru/src/kurji.rs`,
  `docs/kurji.md`'s parity table. Size: real wave.

### K5 — `mv` into a view is promised in the seam's own table and refused in code (doc now, wiring later)

- **Broken:** `docs/kurji.md:344-349` says the mount's fence verb is `mv` in /
  `mv` out; the mount answers `EPERM` with a log sentence (nothing on screen).
- **Path:** `Room::rename` → `KurjiRoom::rename` (`kurji.rs:1536-1555`); the
  fence is server-side (`slepau/kurji/src/views.rs:292+`) and a drop-in needs a
  told through lanli as the person (`docs/kurji.md:271-303`) — dacru's courier
  has no lanli door for kurji (`courier.rs:816-826` dials it for facets only).
- **Fix, and what must hold** — the doc: the row becomes `mv` in/out: **not
  wired, `EPERM` with a sentence** (`docs/kurji.md:344-349`) and `:342` stops
  calling the write half parity; `docs/dacru.md:354-358` already tells the
  truth, so keep the two saying one thing. A wired version needs the told
  machinery at dacru plus a fake-wire test. Pin/touches: none for the doc;
  `docs/kurji.md`, later `dacru/src/{kurji.rs,courier.rs}`. Size: one-liner / wave.

### The tail

- **K6 — a view can be invisible at the mount by name (wave).** A view named
  like a record/facet room is filtered from the listing (`fs.rs:1431-1437`)
  and loses the lookup (`fs.rs:697-711`); a member named `.librarian`/`.status`
  yields two same-named rows (`kurji.rs:1345-1372`); a name with `/` is
  accepted (`views.rs:207-213`) and used raw as a FUSE entry
  (`kurji.rs:1150-1160`). *Fixed:* the app refuses what a directory cannot
  wear; the mount says when a name is shadowed.
- **K7 — no push to the mount, and the nudge is dead code (small).** 10 s TTLs
  (`kurji.rs:1109,1225`) + 1 s kernel TTL (`fs.rs:111`); `KurjiRoom::forget()`
  has no production caller (`kurji.rs:578-579` vs `room/mod.rs:805`); no kurji
  ping row in the syncer (`sync.rs:976-984`). *Fixed:* docs say "a 10 s poll".
- **K8 — the mount's root is the counter, not the Library (decision).** The
  Library's "everything you own" has no face; `kurji/` is the curated counter
  plus every view dir, and one view's contents when only one exists
  (`kurji.rs:1423-1477`). *Fixed:* the root says what it is, or option B.
- **K9 — `.status` and the app can report different counts (small).** `.status`
  prints rendered rows (`kurji.rs:1347-1352`); the app's answer is the whole
  membership (`views.js:982-987`). *Fixed:* say "N here" when capped
  (`complete:false`, `counter.rs:728-741`).
- **K10 — dead and dormant code (one-liners).** `FRESH_NAME` /
  `is_fresh_untouched` live only for their tests (`views.js:21-38`) though
  `docs/room.md:41-43` says the dance is gone; `ViewMeta.starter` is read by
  nobody (`counter.rs:311-317`); `datetime` naming has no app control
  (`views.js:496`); `docs/anchor.md:338-359` still calls `kurji/` "flat,
  curated tier only" and points at `docs/dacru.md`, not `docs/kurji.md:65-99`.

## 4. The Library's options

- **A — keep it ephemeral, make it loud.** K1's head line + the rail's
  "Name it to keep it on the shelf" (`Rail.svelte:393`); the narrowing still
  dies on reload. Changes: `docs/room.md` §1/§6.
- **B — a real, persisted per-person Library view** (starter-set member, delete
  refused, name fixed): gains persistence, fence, edge, drop-to-fence and a
  `kurji/Library/` dir. Costs: every edit PATCHes a question (already the view
  etiquette); "no server mint until named" dies (`docs/room.md:39-42`); an
  all-corpus view (both wings) becomes renderable at the mount. Changes:
  `docs/room.md` §1, `docs/kurji.md` (views/starters), `docs/dacru.md`, `docs/ui/interiors.md`.
- **C — persist the last Library question locally** (localStorage, per person):
  a second truth that does not travel and the box cannot see. Changes:
  `docs/room.md` §1/§2, `docs/offline.md`.
- **D — A plus a keep affordance:** the "not saved" line is a button that opens
  and focuses the rail's name field. Changes: `docs/room.md` §6 (and
  `docs/ui/chrome.md` if chrome-level).

**Recommendation: D now** (it rides K1 + K2's slice), **then decide B or C.**
B is what the owner is asking for, but it is a model change with a
mount-visible consequence; C only fixes the loss. Do not do both.

## 5. What this audit did not cover

No browser, no mount: rendering, drag and FUSE wiring are read from code and
in-crate tests (no kernel-level kurji-room test exists). Not audited: other
islands, mobile, performance/scale (`docs/ram.md`), visual type/spacing,
`docs/tales/`; the live stack was untouched. Could not tell: the kernel on a
`/` in a FUSE entry (K6), or whether the server's per-socket view cache spans
dacru's errands (`socket.rs:49-52` vs `counter.rs:687-700`).
