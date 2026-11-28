# The update pass eats its own writes — a reactivity audit

> **Dated audit — it read `a33c8a34`, on 2026-11-26, and was committed at
> `1afeb93b`.** Its subject is a **Svelte rule**, not the screen/cue/cast
> contract: `$:` derives, and a side effect belongs to the handler that caused it,
> so no section of `docs/vidni.md` supersedes it and its `file:line`s are that
> tree's. Two of its rows are the room's, though, and their contract is §7's: the
> cast card is `ScreensPanel.svelte`'s (§7.13) and the row a hand reads is §7.15's
> one fold. `Cast.svelte` no longer exists, and the write it names at the panel's
> `:207` lives at `:267` as a subscription.

**Scope**: `web/apps/**` and `web/common/**`, `.svelte`/`.js`/`.ts`, minus `node_modules`.
238 components, 155 of them with `$:` statements (1,064 statements), swept; the ones with a
store writer in reach read in full. Read-only: no build, no test, no server.

## 1. The trap

Svelte runs a component's `$$.update()` — every `$:` statement — **once**, in dependency
order, inside one flush (`web/node_modules/svelte/src/runtime/internal/scheduler.js:113`):

```js
function update($$) { if ($$.fragment !== null) { $$.update(); const dirty = $$.dirty; $$.dirty = [-1]; $$.fragment.p($$.ctx, dirty); } }
```

A store write landing *inside* that pass cannot re-queue the writer, because its dirty array
is not `[-1]` (`web/node_modules/svelte/src/runtime/internal/Component.js:78`, `make_dirty`:
`if (component.$$.dirty[0] === -1) { dirty_components.push(component); … }`). The bit it sets
lands in the array `update` is about to replace, and `$$.update()` never runs again.

**The rule**: `$:` derives. A side effect belongs to the notification or the handler that
caused it — a `subscribe` callback, an `on:click`, `onMount`, an `await` continuation. A `$:`
that writes a store the same component reads leaves every statement **declared above it** —
and only those, which is why this is order-fragile and why some instances bite and some do
not — holding the pre-write value, with no flush left to correct it.

`web/apps/talebox/ScreensPanel.svelte:207` (`$: if (popup && $ask$ && $ask$ !== seen_ask) { … cast_asked($ask$) }`,
writing `card$` under the panel's own `$card$`) is this class and is **already fixed on the
owner's tree**; it is the reference, not a finding below.

## 2. Summary

| `file:line` | store written | read back here? | what goes stale | severity | fix |
|---|---|---|---|---|---|
| `web/apps/kurji/Room.svelte:605` | `question$` | **yes** — `$: question = $question$` at `:326` | the whole sweep: grid, count line, "narrowed — not saved", and the autosave's next offer | **high** | subscription |
| `web/apps/talebox/Screens.svelte:224` | `attached$`, `attach$`, `remote$`, `claimed$`, `sound` | **yes** — `:84`, `:86`, `:90` | the room's head words, `ours`/`quiet`, the head's door sentence | medium | subscription |
| `web/apps/talebox/ScreensPanel.svelte:166` | the same five, via `hold.take` | **yes** — `:161` | `claim` → `status` (`:254`) and the attached row's stage (`:184`) | medium | subscription — **fixed on the working tree 2026-11-26 (`stop_claim`)** |
| `web/apps/talebox/ScreensPanel.svelte:199` | `holders$` | **yes** — `:195` | who holds each screen, up to one tick | low | subscription |
| `web/apps/tavla/Header.svelte:79` | `people$` | **yes** — `:69` | nothing: the faces it would have drawn were blank anyway | low | subscription |
| `web/apps/kurji/Room.svelte:763` | `view_list$` | no | nothing in this component (readers are elsewhere) | low | — (none) |

Counts: **1 high, 2 medium, 3 low**, one of which has no consequence at all.

## 3. Findings

### 3.1 high

#### `web/apps/kurji/Room.svelte:605` — the room adopts another tab's record and keeps drawing its own question

```js
$: adopt_listing(view, $list$, dirty || in_flight);
```

The writer is `adopt_listing` (`web/apps/kurji/Room.svelte:606`), which swaps the record in and
**resets the question from it**:

```js
function adopt_listing(on_hand, list, owed) {
	const fresh = listed_record(on_hand, list, owed);
	if (!fresh || fresh === on_hand) return;
	view = fresh;
	question$.set(question_of(fresh));   // :610
}
```

The reading line is `:326`, five hundred lines earlier in the same pass:

```js
$: question = $question$;
```

Everything downstream of `question` is therefore computed twice from two different records:
`view` (a `let`, invalidated by `:609`) is the adopted one, `question` is the previous one.
What the person sees:

- `swept` (`:333`), `ids` (`:334`), `ordered_ids` (`:727`), `items_all` (`:753`),
  `display_ids` (`:762`) — the grid draws the **previous** view's list under the new view's
  fence, and `view_list$` (`:763`) publishes that wrong list to `Details.svelte:186` and to the
  walk.
- `dirty` (`:1022`) reads `asked_shape(question) !== saved_shape(view)` — true — so the head
  says *narrowed — not saved* over a record that is exactly what the box holds.
- `:464`'s autosave offer re-fires on the next unrelated invalidation and hands the **old**
  question to the save loop (`persist` → `save_now` at `:477`). `write_plan`
  (`web/apps/kurji/save.js:155`) skips a write only while `sent.at` is set (`if (sent?.at != null && at > sent.at)`),
  which is `null` on a room that has not written yet — so on a freshly opened room the stale
  question is PATCHed back over the other tab's edit, at the adopted version, and the box
  accepts it. This is the exact loss `owed` (`dirty || in_flight`) exists to prevent.

Nothing heals it: `question$` is next written by `load_view` (`:304`), which only runs on a
route change. This is the one finding with no self-repair.

Fix — the write belongs to the notification that caused it, i.e. the listing:

```js
// $: is for deriving values. The listing is the notification that moves the record.
const stop_list = list$.subscribe(() => {
	const fresh = listed_record(view, get(list$), dirty || in_flight);
	if (!fresh || fresh === view) return;
	view = fresh;
	question$.set(question_of(fresh));
});
// …and released in onDestroy, beside the rest of this island's tears.
```

The `view`/`dirty`/`in_flight` guard reads must then be `get()` (`get` is already imported at
`web/apps/kurji/Room.svelte:57`), because a callback is not a reactive statement.

### 3.2 medium

#### `web/apps/talebox/Screens.svelte:224` — taking the claim during the pass that learns the attachment changed

```js
$: if (attached && attached !== claimed_for) {
	claimed_for = attached;
	hold.take(attached);
} else if (!attached && claimed_for) {
	claimed_for = "";
	hold.let_go();
}
```

The writer is `hold.take` (`web/common/stores/screen_door.js:48`), which is
`claim(device)` then `attach(device)` (`web/common/stores/hand.js:834`, `:667`). Between them
they write **five** stores synchronously: `hand.js:697` `attached$.set(device)`,
`hand.js:687` `attach$.set({…})` (a fresh object every call, so it always notifies),
`hand.js:698` `sound_pause()`, and — because `claim` opens a reading — `hand.js:954`
`claimed$.set({…})` with `remote$.set({…})` at `:1022`.

This component reads them back at `:84` (`$attached$`), `:86` and `:90` (`$claimed$`), and
every statement that consumes those is **above** `:224`: `quiet` (`:86`), `ours` (`:90`),
`pose` (`:92`), `held` (`:109`), `told` (`:111`), `screen_name` (`:115`), `bar_words` (`:122`),
`bar_aside` (`:131`), `ours_row` (`:146`), `head_said` (`:151`).

Consequence: on the pass where the attachment lands, the room's head keeps the *pre-attach*
words — the landing sentence, the blank bar's name, a stale `ours` — instead of the screen's
row words. It heals on the claim's own clock repaint (`hand.js:1134`, `CLOCK_TICK_MS` = 1 s,
`web/apps/talebox/cue_age.js:60`), which runs from a timer and so re-enters properly; the
window is a second, and it is a second of the wrong room.

Fix:

```js
// $: is for deriving values. The attachment is the notification.
const stop_attach = attached$.subscribe((on) => {
	const want = on ? String(on) : "";
	if (!want || want === claimed_for) return;
	claimed_for = want;
	hold.take(want);
});
// …and released in onDestroy, beside `hold.let_go()`.
```

`$attached$` is not the only source of `attached` (`:84` prefers `$bar.remote`), so the
callback must read `get(attached$)` — or the statement keeps its `$attached$` guard and only
the `take` moves into the subscription.

#### `web/apps/talebox/ScreensPanel.svelte:166` — the same claim-taking, one variable behind

```js
$: if (!up && claimed_for) {
	claimed_for = "";
	hold.let_go();
} else if (up && on && on !== claimed_for) {
	claimed_for = on;
	hold.take(on);
} else if (up && !on && claimed_for) { … }
```

Same writers, same five stores. The damage here is narrower because most readers sit *below*
it (`strip` `:177`, `drawn` `:181`, `facts` `:194`, `nom` `:216`) and do re-run in the same
pass. Two do not:

- `$: claim = $claimed$ && … ? $claimed$ : null` at `:161` — `claim` stays one claim behind, so
  `status` (`:254`, `claim_said(claim)`) says the previous reading's takeover/holder sentence,
  and the fallback row at `:184` (`{ device: on, ...(claim?.stage ?? {}) }`) draws the previous
  screen's stage under the newly attached device.
- `$: on = String($attached$ ?? "")` at `:155` is safe only because `attach` sets `attached$`
  to the value it already holds — a `writable` skips an equal notify.

Heals on the claim's 1 s repaint, same as above.

Fix: the `stop_attach` shape from §3.2, on `attached$`, with `claimed_for` as the guard.
`put_away()` (`:152`) and `drop_nomination()` (`:203`) are the same *shape* but **clean** —
every statement that reads `$card$`/`$nomination$` (`:156`, `:184`, `:216`) is declared after
them, so the bits they set are seen in the same pass. That contrast is the whole bug: it is
declaration order, not the write, that decides.

### 3.3 low

#### `web/apps/talebox/ScreensPanel.svelte:199` — `watch_holders` writes `holders$` under its own `$holders$`

```js
$: watch_holders(up ? drawn.map((row) => row.device) : []);
```

`watch_holders` (`web/common/stores/hand.js:473`) writes `holders$` synchronously twice: an
update per released device (`:480`), and `holders$.set({})` (`:500`) whenever the list is
empty — a fresh object, so it notifies on every run of an empty panel. The reading line is
`facts` at `:195`, which takes `holders: $holders$` and is declared **above** the watcher; it
therefore folds the previous map.

Consequence: the "who holds it" word on each row is up to one tick late. It heals on the next
`now` tick (`:258`), because `facts` reads `now` and so is guarded by it — one second of the
wrong holder when another hand takes a screen, which is the one moment the word matters.

Fix, two lines and no new lifetime — declare the watcher **above** `facts`:

```js
$: watch_holders(up ? drawn.map((row) => row.device) : []);
$: facts = drawn.map((row) => row_facts(row, { now, written, holders: $holders$, on, strip }));
```

Svelte keeps source order for statements with no dependency between them, so the write then
lands in `$$.dirty` before `facts`'s guard is read and the same pass already sees it. The
settled shape, if the ordering is not wanted as a rule, is a `screens$` subscription in the
script (`subscription`) that recomputes the device list and calls `watch_holders` from the
callback, released in `onDestroy` beside the rest.

#### `web/apps/tavla/Header.svelte:79` — `load_people()` during the pass that reads `$people$`

```js
$: if ($room.others.length) load_people()
```

`load_people` (`web/apps/tavla/store/room.js:162`) writes `people$.set({ state: "loading", list: [] })`
synchronously before it returns its promise. The reading line is `:69`,
`faces = faces_of($room.others, $people$.list)`, which is declared above it.

**No visible consequence.** The one synchronous write is the `idle` → `loading` transition,
which carries the same empty list the idle row already had, and the answer that matters lands
in the promise's `.then()` (`room.js:173`) — outside the pass, so it re-queues the header and
`faces` recomputes. The early returns (`state === "here"`, a request in flight) make the write
a once-a-session event. Worth fixing only as part of a sweep: a `room.subscribe` in the script
body is the shape.

#### `web/apps/kurji/Room.svelte:763` — `view_list$` written for somebody else

```js
$: if ($editing_id$) view_list$.set(display_ids);
```

Read back by the same component: **no** (`$view_list$` appears nowhere in `Room.svelte`), so
there is no self-invalidation here; `Details.svelte:186` gets the notification normally,
because it is another component and its dirty array is `[-1]`. It is listed only so a later
sweep does not re-derive it: the write is unconditional and allocates a fresh array each run,
so every `Details` under the room re-renders on any edit of `display_ids`' inputs. No fix
needed for this bug class.

## 4. Cleared

Mechanically: all 238 `.svelte` files, every `$:` block, every called identifier matched
against a map of the 98 declared stores and the functions that `.set`/`.update` them
(`web/common/stores/*`, `web/apps/*/store.js`, `cast.js`, `owed.js`, …), one call deep plus
same-file locals. Read in full or in the relevant part, and cleared:

`web/apps/auth/Account.svelte` (`:104` `browser_pose` is pure) ·
`web/apps/chunk/Index.svelte` (`:52` writes `identity$`, read elsewhere, in `Identity.svelte`) ·
`web/apps/chunk/comps/FieldEditor.svelte` (`:143` `draft_answered`; no `$draft$` read here) ·
`web/apps/chunk/comps/MediaPicker.svelte` (`:138` `open` writes locals and a subscription only) ·
`web/apps/chunk/comps/PendingCheck.svelte` (`:28` `update` is the file's own, no store) ·
`web/apps/chunk/pages/Edit.svelte` · `web/apps/kurji/Index.svelte` (`:261` writes `identity$`, read elsewhere) ·
`web/apps/kurji/Player.svelte` (`:103` `adopt`/`release` move a DOM element, `sound.js:908`) ·
`web/apps/kurji/Record.svelte` (`:31` `editing_id$.set`, readers at `:36`/`:40` declared after it) ·
`web/apps/kurji/Room.svelte` (`:211` `sync_route` writes `view_id$`/`question$`/`rail_open$`; every
reader — `:311`, `:326`, `:339` — is declared after it, which is why `:605` bites and `:211` does not) ·
`web/apps/rilti/Menu.svelte` (`:158` `play_next` sits in a row's `run:` closure — a press) ·
`web/apps/rilti/Bar.svelte` · `web/apps/rilti/Drill.svelte` · `web/apps/rilti/Index.svelte` ·
`web/apps/rilti/Lately.svelte` · `web/apps/rilti/Library.svelte` · `web/apps/rilti/ListPage.svelte` ·
`web/apps/rilti/Lists.svelte` · `web/apps/rilti/Play.svelte` · `web/apps/rilti/Tracks.svelte` ·
`web/apps/talebox/Home.svelte` (`:187` `retire` only arms a timer, `sound.js:872`; its `stop()` runs from the timeout) ·
`web/apps/talebox/Note.svelte` · `web/apps/talebox/Run.svelte` · `web/apps/talebox/Shell.svelte` (`:115`, same `retire`) ·
`web/apps/talebox/ScreensPanel.svelte` (`:152` `put_away`, `:203` `drop_nomination` — readers declared after) ·
`web/apps/talebox/Vidni.svelte` · `web/apps/tavla/App.svelte` (`:120` `marks.mark` writes a `Map` and a `setTimeout`, `web/apps/tavla/lib/read.js:123`) ·
`web/apps/tavla/Gallery.svelte` (`:18` `load_stage` writes `stage_component$` inside a `.then()`, `web/apps/tavla/lib/gallery.js:37`) ·
`web/apps/tavla/{Attach,AssistantMessage,ChatSettings,Clamp,Composer,ConvRow,FileChips,InlineMessage,Log,MediaBand,MediaPicker,MsgSlot,Sidebar,UserMessage,Work}.svelte` ·
`web/apps/vreji/*.svelte` · `web/apps/samn/*.svelte` · `web/apps/play/*.svelte` · `web/apps/auth/*.svelte` ·
`web/common/comps/Takeover.svelte` (`:60` writes `takeovers$`; `berth$`'s readers are in `Chrome.svelte`) ·
`web/common/comps/Player.svelte` · `web/common/comps/SoundPill.svelte` · `web/common/comps/SyncStatus.svelte` ·
`web/common/routing/{Link,Router,Route}.svelte`.

**Pattern 3 is empty.** No `$:` creates a subscription directly — and the one idiom that looks
like it, `$: value$ = db.subscribeTo(…)` (12 sites: `web/apps/chunk/comps/ChunkDetails.svelte:8`,
`FieldEditor.svelte:81,91`, `pages/Edit.svelte:179`, `pages/Graph.svelte:23`,
`pages/History.svelte:106,125,133`, `pages/Preview.svelte:20`, `pages/Well.svelte:37`,
`web/apps/kurji/Details.svelte:100`, `web/apps/samn/Limb.svelte:8`), is safe by construction:
`subscribeTo` is memoised per resource (`web/common/stores/socket.ts:871`, `this.subs[resource] = sub` at `:920`),
so re-running it hands back the same store and subscribes nothing twice.

**Pattern 2 (a `$:` that assigns a variable it also reads)** is everywhere — Svelte's own latch
idiom (`$: if (x !== last) { last = x; … }`) — and is *not* this bug: the assigned variable is
not a store, the guard makes the second run a no-op, and `$$invalidate` skips an equal value.
The two that are worth a second look are recorded above as the `claimed_for`/`seen_ask`
assignments inside findings §3.2; both are guards, not values the component renders.

## 5. Not covered

- **Nothing was run.** Each severity is a reading of the code, not a reproduction. The healing
  window in §3.2 assumes the claim's clock keeps ticking (`web/common/stores/hand.js:1134`);
  a screen whose row never answers may publish less often than `CLOCK_TICK_MS`, which would
  widen those two windows from a second to a round trip.
- **`$:` ordering is the compiler's.** The "declared above / declared below" analysis assumes
  Svelte 4.2.20 preserves source order among statements with no dependency between them. It
  does for the shapes here, but a `svelte` bump that re-sorted them would move every boundary
  in this report — which is the argument for the subscription fix over the reorder one.
- **Stores written during a pass by a *child* component.** A child's `$$.update()` runs inside
  the parent's `p`, i.e. still inside `update` but *after* `$$.dirty = [-1]`, so `make_dirty`
  re-queues properly there. Not audited, because it is not this bug class; it is the reason
  `takeovers$` (`Takeover.svelte:60`) and `identity$` (`chunk/Index.svelte:52`,
  `kurji/Index.svelte:261`) are safe.
- **Writes that reach a store two calls deep through a name this sweep did not model.** The
  sweep matched direct `.set`/`.update` in a function body plus one call. `hold.take` was
  caught by name collision, not by a call graph; a differently-named wrapper (`do_it()` →
  `attach()`) would be invisible here. A real strace of the stores under a running app is the
  only honest coverage for that, and it was out of scope tonight.
- **`web/apps/talebox/cast.js`, `screen_door.js` and `hand.js` were read as writers, not
  audited as consumers** — they are not components and have no update pass of their own.
