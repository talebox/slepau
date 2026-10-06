# /trash and /history/:id — what they are, and the taste pass

Worktree `mush/316`, HEAD `ba135c9b` + the fix in §1. Measured in headless
chromium against the real components and the real chunk store (a scratch
harness, `parcel build` + `--remote-debugging-pipe`, no server, no port).

## 0. What the two screens are today

**`/trash`** — `Views.svelte:58`, component `pages/Trash.svelte`.

- what it is: what you deleted lately and can still bring back. One row per
  deleted note, newest delete first; a row is the note's step 0 (the delete)
  — `db/def.rs::trash:392` (owner-only, window-limited), delivered as
  `views/trash` over the socket (`Trash.svelte:20`) and re-asked on every
  `chunks` ping (`store.js::maybe_request_views:62`). `GET /chunk/trash` is
  the same list (`ends.rs::trash_get:534`).
- drawn: `<h2 class="notch-clear">Trash</h2>` (`Trash.svelte:42`), one line
  `TRASH_LINE` "Deleted notes stay 30 days." (`history.js:32`), then rows:
  title · "deleted <PassedSince> ago" · bytes · a **History** link · a
  **Restore** button (`Trash.svelte:60-75`).
- Restore = `POST /chunk/history/{id}/0` (`Trash.svelte:28` →
  `store.js:378`, `history.js::restore_path`); the row leaves when the
  re-listed view says so, not locally.
- doors in: the well's crumb (`Well.svelte:128-132`), the drawer row
  (`comps/Drawer.svelte:94`), a receipt's `· Trash` link
  (`comps/Receipts.svelte`).
- doors out: `navigate(at("/history/{id}"))` (`Trash.svelte:36`).

**`/history/:id`** — `Views.svelte:59`, component `pages/History.svelte`;
also mounted *embedded* as the editor's panel (`Edit.svelte:409`
`open_history`, `Edit.svelte:1030-1040`, `History.svelte:53 export let
embedded`).

- what it is: a note's steps back. The first list is an HTTP read
  `GET /chunk/history/{id}` so "no history" is an answer (`History.svelte:80`),
  then live over the socket `chunks/{id}/history` with `request_on: false`
  (`:88`), re-asked on the note's broadcast (`store.js:106-108`). Retention
  window is said once: `WINDOW_LINE` "The last 32 versions, up to 30 days
  back." (`history.js:30`) ↔ `db/history.rs::KEEP=32`, `WINDOW_SECS=30d`
  (`history.rs:44,46`) — the two agree, and `history.test.js` reads the Rust.
- drawn: a `.head` (`notch-clear`) with a back arrow (route: `history.back()`;
  embedded: closes the panel), `History <name>`, and "Open the note" unless
  deleted/embedded (`History.svelte:174-191`); then a row per step —
  "Before anna's edit · 2 h ago · 1.2 kB" (`:213-225`) — opening to a folded
  line diff of that write (`:230-245`, `history.js::line_diff`/`fold_diff`),
  and **Restore this** = `POST /chunk/history/{id}/{n}` (`:155`).
- a deleted note's step 0 reads "Before <who> deleted it" and restoring it
  brings the note back (`history.js::step_line`, `newer_of`); the page says
  so in one line (`History.svelte:193-197`).
- the numbers cache is keyed by step and re-keyed whenever the listing
  renumbers (`history.js::same_step`/`rekeyed`, `History.svelte:94-100`) —
  the 36123aae fix, and it is right.

## 1. FIXED — the arrival unfold (the "weird transition")

`Trash.svelte:60` and `History.svelte:212` wore `transition:slide` on the
listing rows. The listing **lands after the page is on screen** (the trash is
asked for on mount; the history's first list is an HTTP read), so Svelte plays
the *intro* on the block swap and the page unfolded its whole listing from
height 0 on every visit; leaving plays nothing, because a destroyed component's
outros do not run. Fixed to `out:slide` (an arriving row is assembled; the
reader's own Restore still slides away), keeping `transition:slide` on the
history **panel** (`History.svelte:230`) where the slide is the reader's click.
Cell: `web/apps/chunk/pages/arrival.test.js`; measured 16/43 frames under full
height before, 0/44 after. Size: a tweak (done).

## 2. Plainly broken (not the transition; none of it fixed here)

- **The island's one scroller keeps its offset across a route change** —
  `Index.svelte` `.main { position:absolute; inset:0; overflow:auto }` is the
  scroller and nothing resets it; measured: entering `/trash` from a well at
  `scrollTop 800` lands at **736 with the `<h2>` 716px above the viewport**,
  and leaving `/trash` at 400 opens the *next* page at 400. Change: reset
  `scrollTop = 0` on the route change (one reactive line beside `.main`, or a
  tiny pure rule + cell). Size: **a tweak + a cell**.
- **The drawer stays open over the page it just opened** — `@comps/Drawer.svelte`
  keeps `open` in its own state, chunk's wrapper passes no props
  (`comps/Drawer.svelte:26`) and `Views.svelte:40` mounts it across every
  route, so tapping Trash navigates *behind* the open panel + backdrop. The
  shell already has the rule for its launcher (`shell.js::move` announces
  `shell:moved`; `Shell.svelte:347` closes the overlay) and the drawer never
  hears it. Change: close on navigation (the rows clear `open`, or the drawer
  listens to `shell:moved`). Size: **a tweak** (or a cell/rule in the common
  Drawer for both islands).
- **`docs/notes.md:208-211` lies about the code**: "no listing exposes a
  deleted note" — `views/trash` does (`Trash.svelte:20`, `db/def.rs::trash`);
  "the client's own id-diff stays the only delete detector" — there is no
  id-diff, the delete's own receipt asks `views/trash`
  (`store.js::file_receipt:335`). Change: rewrite the two clauses. Size:
  **a tweak (doc)**. (`docs/timeline.md` has no contradiction — its line 299
  is a goal, not a claim.)
- **`Conflicts.svelte:211` has the same arrival unfold** as the two pages
  (`.entry transition:slide` over a list that lands after mount). Left alone
  because the owner named trash/history; the same one-word change fixes it.
  Size: **a tweak**.

## 3. Taste, one line each (with what each would take)

- The trash is a flat list with no grouping by day and no "deleted at/by"
  head — the shape the owner says to redo. **a wave**.
- `Restore` is a full button on every row while `History` is a link inside
  the detail line: two weights for two verbs of one row. One row menu (or
  both as quiet buttons) would settle it. **a tweak**.
- The empty trash is `.tip.fc` (two stacked spans, `Trash.svelte:47-50`),
  the same shape as Conflicts' empty state — consistent, but it is a
  sentence, not a door. **a tweak** if he wants one.
- `padding-bottom: 40vh` on both pages (`Trash.svelte:84`,
  `History.svelte:256`) is house habit, but it is also what makes a short
  trash scrollable and the retained offset (§2) visible. **a tweak**.
- The history page's head is ordinary (not the well's fixed crumb,
  `Well.svelte:242`): leaving it scrolls the back arrow away. A fixed head
  would match the well but costs the notch dance. **a tweak**.
- Both pages override `.page`'s 800px with `max-width: 48rem`
  (`Trash.svelte:87`, `History.svelte:259`) — no desktop effect, a 720px
  column in the hand where every other page gets 800. **a tweak**.
- A step's diff is a `pre` capped at `50vh` with its own scroll
  (`History.svelte:328`): two nested
  scrollers on a phone. **a tweak** (or let it run to the page's bottom).
- `History` has two doors to one listing — the route (`/history/:id`, for a
  deleted note whose editor is closed) and the editor's panel. The owner may
  want one. **a wave** (design).
- Neither list pages or filters: trash is unbounded, history is capped at 32.
  Fine today; a search/filter is **a wave** if the trash ever gets long.
- `Trash.svelte:79` and `History.svelte:251` each render a `<slot />` that
  nothing ever fills (both are mounted by a `<Route component=…>`). Dead
  markup. **a tweak**.
- The history back arrow on the *route* door is `history.back()`
  (`History.svelte:178`) — a deep link leaves the app; the well does the same
  (`Well.svelte:96`), so it is the house's answer, not this page's. **taste**.
- Naming is consistent ("Trash", "History", "Restore this" vs "Restore") and
  the two window sentences agree with the Rust. **nothing to do**.
