# Phase 7 review — placards and views (2026-09-08)

Scope: everything `docs/timeline.md` §Phase 7 claims, i.e. kurji seams 1–4,
6–7 (`docs/kurji.md`) and lanli seams 2–4, 7–9 (`docs/lanli.md`), the web
views room, dacru's views tier, and the tavla tools — commits
`10fad878..17f6ca47`. Reviewed from the merged tree, a live `dev up` box
with a real mount, and headless-Chrome screenshots (`.tmp/review_shots/`).
Suites were **not** re-run here; the gate numbers in timeline.md are taken
at their word.

**Verdict: keep, don't scrap.** The core is sound — `Membership`/`Filter`/
`Layout`/`Fence`, one `resolve_membership` under both doors, plan/say/commit
around the network hop, honest-absent `null`s. The problems are seams:
one deadlock, a handful of contract lies (person/event, near-dup fold,
settle gate), and a UI that is a working wireframe, not a design.

**Where the 18k lines went** (so nobody re-counts): ~7.5k tests, ~1.5k
doc-comments, ~1.5k docs, ~1.3k unrelated work merged in (chunk conflicts
inbox, Home, client), ~6k production code — and 9k deleted (the inbox).
Volume is fine; density of prose in code is high but consistent with house
style.

---

## 1. Blockers

### 1.1 `ls kurji/` wedges the whole mount — self-deadlock (REPRODUCED)

`dacru/src/fs.rs:375–387` (`lookup`): the `match` scrutinee's
`self.media.lock().unwrap()` guard lives for the whole match; the
`Err(ENOENT)` arm calls `self.media.lock()` again (`root_view_lookup`).
`std::Mutex` is not reentrant, fuser dispatches on **one** thread → the
mount is dead for every process, forever; `PATIENCE` can't save it because
the hang is a lock, not the wire. Trigger: any `lookup` under
`MEDIA_ROOT_INO` of a name the flat room doesn't know — which `ls -l`
(and every file manager) does for `by-date`, `timeline`, … right after
`readdir`. Reproduced live: `ls -la .tmp/tale/kurji/` in D state 60 s+,
mount unusable after.

- Fix: bind the first result before matching —
  `let first = self.media.lock().unwrap().lookup(parent.0, name);` then
  `match first { … }`. The same footgun was already dodged **with a
  comment** at `fs.rs:1281` (the tree-room readdir); apply the same rule.
- Recovery on a wedged box: `fusermount -u .tmp/tale`, restart dacru.
- Test gap: nothing drives `DacruFs::lookup` itself — the views-tier tests
  exercise `MediaRoom` below the FUSE glue. Add a `DacruFs`-level test that
  does `readdir(kurji)` then `lookup(kurji, <each name>)`, which is exactly
  what the kernel does.
- Audit the pattern: `grep 'match self\..*lock().unwrap()' dacru/src/fs.rs`
  — any arm that re-locks the same room is this bug. The `unlink`→
  `is_view_dir`/rename guard paths (`fs.rs:745+`) look shaped like it too;
  check while in there.

### 1.2 Person/Event drop-ins never land as meaning — the fence half-lies

`docs/kurji.md`'s write-semantics table: person is "invertible today by
name", event "always invertible". Reality:

- `slepau/media/src/db/views.rs::invert_filter` composes tolds
  ("Rosa is in this one." / "This belongs to the X event.") with
  `label: None`;
- `slepau/lanli/src/ends.rs::CorrectBody` has **no `person` field**,
  `DB::correct` never sets `Told::person`; `Told` has **no `event` field
  at all** (`docs/lanli.md:447-451` admits this);
- `resolve.rs::person_members` reads only `Told::person` (told-only),
  `event` only from the judgment's facet index.

So a Person/Event drop-in joins `fence.in_` (visible in *this* view) but
`POST /resolve {person}` never finds it, search doesn't, other views don't
— the exact "no other room in the house ever agrees" failure the label fix
(seam 3's blind-hunt red #2) fixed for labels. Fix: give `CorrectBody` and
`DB::correct` a `person` (and add `event` to `Told` + `/resolve`), and have
`invert_filter` send them structured, like `label`. Until then the table in
kurji.md is wrong for two rows and should say so.

### 1.3 lanli settle gate delays every drop by 6 hours

`slepau/lanli/src/sweep.rs:392`: `mtime` falls back to `created` for
anything without a tree spot — every web drop, phone upload, tavla
attachment. `pass::settled` then gates it for `SETTLE_SECS` (= 6 h): no
look, no listen, and `judge_pass` holds the whole drop group. This is
verbatim the failure `docs/kurji.md:342-346` says the design avoids.
Tests miss it because every drop fixture uses `mtime: 0`. Fix: gate only
watch/ingest-sourced facts (`f.mtime == 0 || f.arrived != "ingest" || …`),
or never fall back to `created`.

### 1.4 A future mtime is gated forever and blocks its group

`pass.rs:106-109`: `now.saturating_sub(mtime) >= SETTLE` is never true for
an mtime ahead of the clock (camera clock skew, FAT/TZ, a 2050 stamp), and
`judge_pass`'s `.all(settled)` lets one such file block its directory's
judgment for years. Fix: treat `mtime > now` as settled (a broken clock is
not youth).

### 1.5 Near-dup fold hides photos from the timeline

`lanli/src/db.rs:981-995` + `clusters.rs`: only the Hamming rung is keyed
per owner; the stem rung unions across owners on `(kind, stem)` — two
cameras both emit `IMG_1234.jpg`, so A's photo can fold under B's
hash-smaller one and vanish from A's `date/…` with no representative A can
see. Same-owner: two different `IMG_1234.jpg` years apart fold across
months. An undated representative removes its whole cluster from `date/`.
`docs/lanli.md:783` promises "folding is a render, never a hiding". Fix:
fold only members sharing the representative's date key whose owners ⊆ the
representative's owners — or fold Hamming clusters only.

## 2. Bugs (real, not blockers)

1. **`/correct` group reply leaks non-owned members** — `ends.rs:199-205`:
   group ownership is any-member (`groups.rs::owners_of`), and the reply
   maps `told_members` to `{b3, media}` with no owner filter. Filter by
   `f.owners.contains(&user)`.
2. **`/correct` can lose the word on a slow model** — `read_sentence`
   (30 s client timeout) runs *before* the told is written, under a 30 s
   route `TimeoutLayer`; overrun = handler dropped, correction gone —
   against "an enhancement, never a requirement". Land the told first, or
   bound the reader (~10 s) and skip it entirely when `label` is given.
   Related hazard: nothing stops the reader hallucinating a `date` out of
   the machine-composed fence sentence ("This wears the wedding label.")
   — a told date the client then PATCHes into `taken`. Skip the reader on
   fence tolds.
3. **`GET /vocabulary` misses told-only labels** — `resolve.rs:190-192`
   enumerates `labels().keys()` (judge-rendered) only; a label that exists
   only through `POST /correct {label}` (the no-model box, the exact case
   the field exists for) resolves in `/resolve` but never shows in the
   builder's inventory. Merge `told` label names in, as the person branch
   already does.
4. **Device profile absent for any machine with only subdirs at its root**
   — `profile.rs:145` + `groups.rs`: `hosts/<machine>`'s owners come from
   *direct* members; a typical home root has none → `GET /devices` filters
   the machine out and `judge_pass` skips it. The gate test seeds files at
   the root, so it passes. Scope by `owners_of(subtree_members(...))`.
5. **`any_of` drop-in picks the user's words for them** —
   `db/views.rs::drop_plan`: first tellable filter in `any_of` wins; a drop
   into "dog OR cat" silently writes "this wears the dog label". Should
   prefer an already-true filter anywhere in the group; if none, refuse and
   name the choice ("Which is it — dog or cat? Tag it and it lands.").
6. **Builder inventory probes mutate the live view** —
   `ViewBuilder.svelte::load_inventory` PATCHes the real membership ~7×
   (kind+arrival probes), GETs after each, restores at the end. Navigating
   away / crashing mid-probe **leaves the view's membership as a probe
   filter** (data corruption, and the restore is `.catch(() => {})`).
   Each PATCH also broadcasts `views` — every tab and the mount re-fetch,
   ~15 refreshes per builder open. Replace wholesale (see §4.3).
7. **A drag-out has no "never mind"** — `DB::fence_commit` only appends;
   the only way out of `fence.out` is a drop-in, which for a meaning view
   *writes a told* ("this wears wedding") the person never said. Undo of a
   drag-out must be erasure (remove from `out`), not assertion. Needs an
   `unout` (and `unin`) on the fence door; the UI needs it for undo (§4.5).
8. **ViewGrid never pages** — `views/{id}/paged` caps at 100
   (`MAX_PAGE_LIMIT`), `ViewGrid` asks once (`limit=80`, preview 24) and
   renders "1,029 in." above 80 cells with no way to see the rest and no
   "showing N of M" line. The cursor exists (`client/counter.rs` walks it
   for the mount); the web just doesn't.
9. **Lightbox can't walk a view** — `ViewPage.open()` sets
   `$view_list$ = []`, so ←/→ in the lightbox is dead inside a view.
   Feed it the view's member ids.
10. **Notch clipping** — the gear spiral overlays content: "timeline" reads
    "imeline" on the view page, "Name" reads "ame" in the builder
    (screenshots). `head-line`/`.builder` need the notch discipline
    (`notch-clear`/`serration-pad`) the LensBar already wears.
11. **Socket dispatch blocks up to 20 s per meaning ask** —
    `socket.rs::get_view_paged` → `lanli_resolve_now` → `block_in_place`
    inside the per-socket loop: while lanli dawdles, that socket answers
    nothing (pings, other rooms' requests queue). Not a deadlock (the DB
    lock is *not* held — the blind-hunt fix is real), but the 20 s client
    timeout is the socket's worst case. Consider a shorter timeout for the
    socket path, or making dispatch async-capable (bigger seam).

## 3. Design concerns (decide, don't just patch)

1. **Two timelines disagree by a thousand items.** Library says "No dated
   memories yet" + an "Undated 1028" chip; the `timeline` *view* says
   "1,029 in." and lists everything (attic included) under one "Undated"
   header (screenshots). Both are per spec (`docs/kurji.md:151-159` — the
   door hides the attic, the view sees all), but no user will read that
   distinction off two rooms both reachable in two taps. At minimum the
   view page should not open on a wall of undated attic screenshots; see
   §4.4.
2. **`views_get` resolves the whole view (lanli round-trips included) on
   every GET** just to answer `count` — the builder calls it after every
   debounced save *and* after every fence tap. Fine at household size;
   add a `?count=0` escape before it shows up in traces.
3. **`standing_hashes` is dead across v3→v4** (`judge.rs`): v4 added
   `rhythm:`/`profile:` lines, so the versioned input hash misses for any
   group with a nonzero mtime; old judgments stand only via the `judged`
   table. Either compute the v3-shaped input for old versions or document
   that standing rides `judged`.
4. **Group-told authority**: any co-owner of one member can date/label a
   whole group (`told.rs:205-217`), and it applies to files they don't own
   (`covers`). Doc line exists only for judgments, not tolds. Decide;
   if unintended, restrict a group-told's coverage to members the author
   owns.
5. **Profile notes cap at 5 total across owners** (`profile.rs`,
   `TOLD_CAP`) — a talkative co-owner crowds the other out of every
   judgment brief. Cap per owner. Also: profiles never trigger re-judgment
   (`wants_rejudge` has no profile term) — the seam-6 gate answer won't
   change for an already-judged machine; a spend choice, but say it.
6. **Churn demotes the drop a person is watching** — a multi-sweep upload
   changes its group 2–3× → back of the queue until midnight UTC; only a
   nudge rescues it. Don't count growth-only changes for `drop/` groups.
7. **Perf at 300k rows** (all under the lanli read lock, per pass or per
   keystroke): `dup_of` linear over clusters × per-image calls; Hamming
   rung O(k²) per owner (multi-index hashing fixes); `text_members`
   lowercase-allocates 3 fields per fact per token on the `/resolve`
   keystroke path; `settle_secs()` re-reads env per candidate. None bite
   at 1k; all bite at the dead laptop's 150k.
8. **`SETTLE_SECS >= GROUP_GAP_SECS` holds by constants only** — an env
   override silently breaks arrivals' "a settled row never regains a
   member". Boot-time `warn!`/`assert!`.
9. **The rename (seam 5) deferral is right** — but phase 8 must take it
   *first*, as timeline.md already says. Nothing here contradicts that.

## 4. The UI — what it is, and what it should be

Screenshots: `.tmp/review_shots/{shelf,timeline,builder,library}.png`.
Current state is a working wireframe: bare cards (name + Edit/Delete, no
count, no preview, Delete co-equal with Edit), a builder that is a raw
form (`<select>` rows, "nothing yet" placeholders, a folders *text input*
expecting `hosts/laptop/research`), a view page whose every cell wears a
permanent destructive "×", headers clipped by the gear, and layout options
(`By person`, `Group by a label`) that visibly do nothing in the web (no
sectioning — `sections_of` handles only `by-date`) and bucket into
`ungrouped/` in the mount.

Redesign, in priority order. The organizing idea: **the preview is the
view — build it by touching it**, not by filling a form above it.

### 4.1 The shelf says what each view holds

A card = name + **count** + a 3–4 thumb strip + one muted line
("by date · 1,029" / "wedding AND 2024"). Tap = open; Edit inside the
view; **Delete demoted** to the builder (or an overflow), never co-equal
with Edit on the shelf. Counts need one cheap door: either
`GET /media/views?counts=1` answering local-only counts (`null` for
meaning views — honest, and cheap: no lanli on the listing), or the card
lazily asks its view once. Starters stay visually identical by decree
(kurji.md), which the current UI already gets right.

### 4.2 The builder is a filter rail over the live grid

One screen, two panes: the grid (the real preview, paging like §2.8) and a
rail. The rail:

- **Filter chips with typeahead from `/lanli/vocabulary`** — free-typing a
  person/label/event that can never match is the current default; the
  vocabulary door exists precisely so the person picks from words the
  corpus actually holds, with live counts on each suggestion. Keep free
  text only for `Words`.
- `all of / any of / none of` stay three words (kurji.md), but rendered as
  chip groups with a "+" each, not three empty `<h4>`s and one shared
  add-row with a group `<select>`.
- **Date range**: a from/to pair is fine; add the obvious presets (this
  year, last summer) later, not now.
- **Folders**: a picker over the tree (the attic browser already renders
  trees), not a raw path input. Until a picker exists, at least validate
  and autocomplete against `hosts/*` roots.
- **Layout**: offer only what renders — `flat`, `by-date` today. Hide
  `by-person`/`by-kind`/`group-by` until `sections_of` and the mount can
  honor them (a control that does nothing teaches people the room is
  broken).

### 4.3 Inventory is read-only

Kill the patch-probe (§2.6). "What you've got" = one `GET
/lanli/vocabulary` + the kind/arrival counts off media's existing
breakdown/timeline stats doors (or one new `GET /media/views/inventory`
answering `{filter, count}` rows media can compute locally). Zero writes,
zero pings, one round trip each. And don't hide the chips the moment one
filter lands — keep the rail's suggestions alive (they're the vocabulary,
not a one-shot onboarding).

### 4.4 The built view opens on its best face

- Fix the clipped header; put `name — 1,029 in, 9 more look close.` on one
  line (edge line already good).
- **Dated first, undated collapsed**: "1,028 undated — show them" instead
  of a wall of attic screenshots under one "Undated" header. This also
  dissolves most of §3.1's two-timelines confusion for the starter.
- Page the grid (cursor exists); "Showing 100 of 1,029" while partial.
- Lightbox walks the view (§2.9).

### 4.5 Destructive verbs get undo, not prominence

The per-cell "×" becomes hover/long-press-reveal (grids of 1,029
always-visible delete buttons read as a minefield), and a fence-out
answers with a toast: "Taken out — Undo". Undo needs the `unout` verb
(§2.7) — until it exists, honest label: "Taken out. It'll stay out unless
you drop it back in." A refusal keeps its sentence verbatim (already
right). On a blank-membership view (timeline starter = *everything*),
taking something "out of the view" reads as deleting from the library —
the toast should say what actually happened ("Hidden from timeline; it's
still in your library.").

### 4.6 Drafts don't ghost

"New view" mints a real record on tap and deletes-on-destroy
(`is_fresh_untouched`) — a closed tab still leaves "Untitled view" on the
shelf. Mint on first meaningful edit instead (name typed, filter added);
composing-is-editing still holds from that moment, and the courtesy stops
depending on `onDestroy` running.

### 4.7 Voice check

The strings are mostly in voice ("Can't count this one yet — it needs the
librarian, and it isn't answering." is right). Fix: "Folders (the real
thing, held whole)" is doc-speak — "Your folders" with placeholder text
doing the explaining; `FRESH_NAME` "Untitled view" is fine if §4.6 lands.

### 4.8 Small wires while in there

- `store.js::request_for` sends the *gallery* query (`view_query()`) for
  every resource starting with `views` — the bare `views` list and
  `views/{id}/paged` subscriptions get search/kind/sort meant for the
  grid. Special-case them.
- `ViewGrid.refresh()` re-asks with `{limit}` only, dropping nothing today
  but diverging from the subscription's own query; unify.
- A11y: `.tap` is a click-div (no keyboard/role); chips are fine.

## 5. What was verified good (don't re-review)

- The blind-hunt fix is real: meaning asks happen before any DB lock, over
  an async client (`views::lanli_resolve`), fence tolds between
  `fence_plan`/`fence_commit` with no lock held; `views_fence`/`views_get`
  confirmed lock-free across awaits.
- Owner scoping on all view doors, `GET /profile`/`DELETE /profile`,
  bare `GET /told`, `/vocabulary` counts, `/resolve`'s final owner join,
  `/arrivals`, tavla's `about`/`views` tools (asker's cookie, never service
  identity; scoping tests are real, not tautologies).
- Serde back-compat: `Told`'s new fields, `ProfileNote`, `phash`/`ingest`
  flags all `#[serde(default)]`; old-savefile tests exist and load real
  fixtures. Views ride the spine whole (`K_VIEWS`) with replay ops.
- `ensure_starters` mints once, on list *or* create; starters delete like
  anything; `migrate_hand_promotions` is idempotent and boot-safe;
  `put_on_the_counter` keeps `counted` and the fence in step both ways.
- Churn is runtime-only, fingerprint is change-only (no-op passes don't
  count), ordering not starvation. Settle gate is skip-not-drop and reads
  mtime (the *fallback* is the bug, §1.3).
- Arrivals: one row per (batch|owner, day), `saturating_sub`, asker-scoped.
- The named gate tests in both docs' seam lists exist and assert their
  promises (checked by name, incl. the it-suite re-aims).
- `dacru`'s courier discipline (EAGAIN past PATIENCE, stale-serve+refresh)
  is right *below* the FUSE glue; the deadlock (§1.1) is in the glue.

## 6. Suggested order

1. §1.1 dacru deadlock (one-line fix + `DacruFs`-level test) — the box is
   unusable without it.
2. §2.6 builder probe (data corruption) + §4.3 read-only inventory.
3. §1.3/§1.4 settle gate (drops caption again) — with drop fixtures that
   carry real mtimes.
4. §1.2 person/event told path (API + `invert_filter`), then kurji.md's
   table matches reality again.
5. §1.5 near-dup fold scoping.
6. §2.1–2.5 lanli bugs (small, independent).
7. §4 UI pass as one seam: shelf cards → builder rail → view page
   (paging/undo/undated collapse) — with `unout` (§2.7) landing alongside.
8. §3 decisions written into kurji.md/lanli.md's open-questions sections.
