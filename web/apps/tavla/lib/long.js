/**
 * **The fold on a message's own words** — how tall one message is *drawn*, and how
 * far a reader has opened it.
 *
 * **The clamp is a drawing rule, never a truncation of the bytes.** The words a
 * message holds are the words it holds: Copy reads them whole, the editor opens on
 * them whole (`UserMessage.svelte::start_edit`), the export is the box's own
 * markdown bytes (`lib/export_md.js::href` — the drawing is not on that road at
 * all) and the turn that answers a message names **its node**, never a shortened
 * copy (`store/turns.js::send`, `reply_to`). What this file decides is only how
 * much of them is *drawn* before the rest waits behind a tap — the same stance the
 * reply bar took (*a reference, never a copy*, `lib/reply.js`). The clamp itself is
 * CSS on the drawn body (`index.scss`, `.clamp`), so no rule here can hand a
 * shorter string to anything.
 *
 * Facts live here, and nothing else:
 *
 *   - [`CLAMP_REM`]/[`FADE_REM`] — the height a body is drawn to **at the fold**,
 *     and the short fade at its cut: **heights, never a line count** (a picture, a
 *     list or a code block is the height it is, and a clamp counted in lines would
 *     fold a three-line message holding a chart).
 *   - [`height_at`] — **how tall a row draws at a given step**: one named rule, and
 *     the arithmetic is the whole of it.
 *   - [`clampable`] — whether a message is a candidate at all: it needs words, a
 *     **persisted node** (the turn in flight is drawn whole, always), it must not
 *     be **the row this device watched arrive** ([`arrival`] — a row the reader saw
 *     land is drawn whole while it is the log's newest, so the end of the answer
 *     being read does not snap under the eye the moment it is saved), and it must
 *     not be in **the conversation that is hers alone** (`hers`): where you and the
 *     box are the whole room, the log *is* the conversation being read, not a
 *     many-voiced room being skimmed — the fold's own reason — so nothing is capped
 *     and no mark is drawn there at all.
 *   - [`arrival`] — **the newest node this device watched land**: a row that was
 *     drawn while it was still being written — a pending answer's placeholder, the
 *     ghost of a message just sent — and is drawn as itself now. [`clampable`]
 *     refuses it while nothing newer has landed, and the mark is spent the moment
 *     something else is at the tail.
 *   - [`steps`]/[`step_of`]/[`step_to`]/[`next_step`] — **how far each row is open**, by
 *     node key: a step count, and **the fold is step 0**. There is one road, and it
 *     is up: a reader **doubles what is on screen** a step at a time, and nothing folds
 *     a row back by a tap. A tap asks for [`next_step`]'s answer rather than a plain
 *     doubling, so the last line or two of a message never waits behind a button of
 *     its own (`Clamp.svelte`).
 *
 * [`overflows`] is the one measure the fold is decided by, and it lives here so
 * that the rule can be read without a browser: the drawing's own answer, handed the
 * two numbers a body's box carries.
 */

/**
 * **How tall a message's own words are drawn before the rest waits behind the
 * fold, at the fold itself**: 24rem — **twice the composer's own cap** (its field
 * is capped at 12rem, `index.scss`), so a message that fits the box a person wrote
 * it in is never folded, while a 5,000-word answer is a page and not a transcript.
 * This is the height at **step 0** ([`height_at`]); every step a reader takes is
 * this number doubled.
 *
 * A **height**, deliberately: a picture, a list or a code block in a message is
 * whatever height it is, and a clamp counted in lines would fold a three-line
 * message holding a chart. And a **device's taste**, like the tail page's fifty
 * (`lib/messages.js::PAGE`): a client constant with a name and a reason, never a
 * box setting and never a knob on the settings screen.
 */
export const CLAMP_REM = 24

/**
 * **How much of the cut dissolves**: 2rem — a line and a bit at this pane's own
 * leading (`index.scss` draws a plate at 1.6) — long enough that the last drawn line
 * is softened rather than sliced, short enough that the fade does not eat a line of
 * the height [`height_at`] just promised. The sheet takes both numbers from here
 * (`Clamp.svelte` hands them down as custom properties), so the drawing holds one
 * copy of each.
 */
export const FADE_REM = 2

/** **The step a drawing is drawn at, out of whatever a caller handed in**: a whole
 *  count, floored at the fold. A step that is **not a number** at all (nothing here
 *  makes one — `step_of` answers 0 and the wrapper's own prop defaults to it — but a
 *  caller outside this module can) is the fold rather than `NaN`: a `NaN` reaches the
 *  sheet as `--clamp-h: NaNrem`, which is *invalid at computed-value time*, so the
 *  cap quietly goes and with it the fold **and its button** — every long message
 *  drawn whole, and nothing on screen to say why. */
const step_at = (step) => (Number.isFinite(step) ? Math.max(0, Math.floor(step)) : 0)

/**
 * **How tall a row draws at `step`, in rem**: `CLAMP_REM * 2^step` — 24rem at the
 * fold, then 48, 96, 192 … **Each tap on `Show more` doubles what is on screen**,
 * and that doubling *is* the rule: the height is always a whole multiple of the
 * fold, so a step can never be another step's fraction and there is no table of
 * heights to keep beside it. Step 0 is the collapsed state and the fold's own
 * height ([`CLAMP_REM`]).
 *
 * Total, and *only* the fold's own heights: a count below the fold (which nothing
 * here makes) floors at it, a fraction is the whole count it falls in, and a step
 * that is not a number at all is the fold ([`step_at`]) — so no caller can draw a
 * row shorter than a whole fold, at a fraction of one, or at no height at all.
 */
export const height_at = (step) => CLAMP_REM * 2 ** step_at(step)

/** **Does this row stand on a node of the box's own?** — the one fact the fold and
 *  the arrival rule both read: a node key, and **not** the placeholder a turn in
 *  flight wears. A `pending` row is a message-shaped thing with a node on it
 *  (`conversation/view.rs`: a `Pending` *is* a `ViewMessage`), but the key it carries
 *  is the turn's own placeholder — a different string from the node the answer saves
 *  as, which is why the mark on looking is read off the same two facts
 *  (`lib/read.js`). A ghost and an owed send carry no key at all. */
const persisted = (msg) => !!msg?.node && !msg.pending

/**
 * **Is this message a candidate for the fold?** Three facts, and all are owed:
 *
 *   - **words** — `msg.content`, this app's one reading of them for either role
 *     (`lib/work.js::doing_of` asks the same field for her answer). A picture-only
 *     message, or one of spaces, has nothing to fold.
 *   - **a persisted node** ([`persisted`]) — the key the open state is held under
 *     (`App.svelte::long_steps`), and the fact that the message is the box's own
 *     word. **The turn in flight is not a candidate**: a `pending` row's node is a
 *     placeholder, not a node (`lib/messages.js`), so there would be no key to hang
 *     the fold on — and a clamp that yanked the layout while she was still writing
 *     is the one reading nobody asked for. A ghost and an owed send are no
 *     candidates either: no node, so nowhere to hold an open row.
 *   - **not the row this device watched arrive** — `arrived` is that row's node key
 *     ([`arrival`], held by the log), and **a row the reader watched land is drawn
 *     whole while it is still the log's newest**. The log autoscrolls to its tail,
 *     so a reader is reading the end of that answer as it is written; capping it at
 *     the instant it is saved is the cut nobody asked for — the owner's *"if we're
 *     seeing her answer in front of our eyes she shouldn't snap the moment she
 *     finishes answering"*. **It is not the fold's state** ([`steps`]): nothing here
 *     opens or folds a row, and a row watched land folds like any other the moment
 *     a newer row lands, because [`arrival`] spends the mark at that landing.
 *   - **not in the conversation that is hers alone** — `hers`, the one fact the
 *     caller knows and a message cannot: you and the box, nobody else, and the same
 *     of a draft before its row exists (`lib/rooms.js::her_chat`, the pane's own
 *     predicate). **The fold keeps a many-voiced log scannable**, and that reason
 *     does not hold where the log *is* the conversation being read: there her answer
 *     and your own long words are the thing itself, so nothing is capped and no mark
 *     is drawn — the owner's *"can we take off that show more on 1:1's with Lyra"*.
 *     The tail rule above only ever saved the newest row; this saves every one of
 *     them, which is what reading a 1:1 rather than skimming a room asks for.
 *
 * Total: anything else — nothing at all, a half-built object, a message with no
 * node, a row already at the log's tail when this device first drew it, a message in
 * a room of people or in a 1:1 with a person — is not a candidate, and is drawn
 * whole. A `null` `arrived` (a reload, a chat opened later, a re-slice from history:
 * nothing here watched landing) leaves the fold as it was.
 */
export function clampable(msg, arrived = null, hers = false) {
	if (hers) return false
	if (!persisted(msg)) return false
	if (msg.node === arrived) return false
	return !!String(msg.content ?? "").trim()
}

/**
 * **The newest node this device watched arrive** — the row drawn while it was still
 * being written, and drawn as itself now, and no newer node since.
 *
 * `seen` is the row the drawn log's tail was a moment ago (`null` before this
 * component has drawn a log at all), `tail` the row it is drawn as now, and
 * `arrived` the node that was being watched a moment ago. The answer is the mark
 * now, and the rule is three lines:
 *
 *   - **the tail is not a persisted row** ([`persisted`]) — a pending answer's
 *     placeholder, a ghost, an owed send: nothing has landed, so the mark stands.
 *     A ghost is a row the reader is watching arrive, and it has not become itself
 *     yet.
 *   - **the tail was not persisted a moment ago and is now** — this device watched
 *     that row become itself: the answer written in front of the eye, the long
 *     message just sent coming back saved. That node is the mark, and [`clampable`]
 *     draws it whole.
 *   - **a different node is at the tail** — a newer message landed, another chat's
 *     log was drawn, a window re-sliced the list: the mark is spent and the row it
 *     named folds like any other. **This is the whole of when a row folds back.**
 *
 * A tail that is the same node as a moment ago (`null` included) keeps the mark: a
 * row the log already held when this device last looked is no row it watched land,
 * and nothing newer has come to spend a mark that is standing.
 *
 * **Never the height, never the words**: this decides only whether [`clampable`]
 * caps the drawing at all, and a row no candidate wears no cap and draws no
 * `Show more` (`Clamp.svelte`).
 */
export function arrival(seen, tail, arrived = null) {
	const node = persisted(tail) ? tail.node : null
	if (!node) return arrived
	if (seen && !persisted(seen)) return node
	return seen && seen.node === node ? arrived : null
}

/**
 * **How much of a drawn body sits below `cap`** — the body's own drawn height
 * (`scrollHeight`) past the cap the row stands at, in px, and never less than
 * nothing. This is the one measure a row's fold is decided by (`Clamp.svelte`, in
 * the shell that runs after the browser has drawn it); [`folds`] reads the number.
 *
 * **`cap` is the row's own height, not the body's `clientHeight`.** The two agree
 * while the row wears the cap (`--clamp-h` is this module's number, handed to the
 * sheet) and part company exactly where it matters: a row **drawn whole** because
 * its cut was a sliver has no `clientHeight` cap to read, and a picture that lands
 * in it afterwards still has to be measured against the cap it would wear.
 *
 * Total: nothing drawn hides nothing.
 */
export const cut_at = (box, cap) =>
	box ? Math.max(0, box.scrollHeight - cap) : 0

/**
 * **Is that cut worth a fold?** — the cut against `line`, one line of the body's own
 * leading ([`line_of`]).
 *
 * **A cut under a line hides no words.** The last line is drawn, its descenders
 * clipped at most, and the fade over it is the only thing the reader loses — a
 * `Show more` there is a button that shows nothing (the owner, 2026-10-07: *"show
 * more on things that only expand literally a few pixels … just show it no need for
 * show more"*). So a sliver is not a fold: the row is drawn whole, at the cap it
 * would wear (`Clamp.svelte`'s own state).
 *
 * `line` 0 — a body whose sheet names a leading this module cannot read — is the
 * answer to the pixel it always was: any cut at all is a fold.
 */
export const folds = (cut, line = 0) => cut > line

/**
 * **One line of a drawn body's own leading**, in px — the slack a cut has to beat
 * ([`folds`]).
 *
 * The browser's own computed `line-height`: a sheet that names a *number* (the
 * bubble's 1.6) computes to px, and one that leaves it `normal` says "normal" — no
 * height this module can read, and then nothing is slack. `style` is injected so the
 * answer can be read without a browser (`long.test.js`); a body nobody can ask, and
 * a leading that is not a positive number, are both 0.
 */
export const line_of = (
	el,
	style = typeof getComputedStyle === "function" ? getComputedStyle : null
) => {
	if (!el || typeof style !== "function") return 0
	const line = parseFloat(style(el)?.lineHeight)
	return Number.isFinite(line) && line > 0 ? line : 0
}

/** **How far each row is open, empty** — a step count by node key, and **the fold
 *  is step 0** ([`step_of`]), so an empty map is every row folded. Held above the
 *  log (`App.svelte::long_steps`) so that a settle, a re-slice or a window cannot
 *  fold a row under the hand that opened it. */
export const steps = () => new Map()

/** **How far the row under `key` stands** — a step count, and **0 is the fold**: a
 *  key the map does not hold is collapsed, so the empty map and a row at the fold
 *  are one fact and there is no "open" boolean beside the count. Total — no map, or
 *  no key in it, answers 0. */
export const step_of = (steps, key) => steps.get(key) ?? 0

/** **One more step on the row**: `key` at one step past where it stood, in a
 *  **new** Map — never the one handed in, because Svelte draws on the new value
 *  (the shape `App.svelte::work_keys` keeps for her ledger). */
export function step_to(steps, key, step) {
	const next = new Map(steps)
	next.set(key, Math.max(0, step))
	return next
}

/** **One more step on the row** — [`step_to`] at one past where it stood. This is
 *  the jump's own expander (`lib/jump.js::to_node`, `App.svelte::expand_node`); a
 *  tap on `Show more` asks for [`next_step`]'s answer instead, which can be that
 *  step and one more. */
export function step_up(steps, key) {
	return step_to(steps, key, step_of(steps, key) + 1)
}

/** **The step a tap on `Show more` asks for** — one past where the row stands, and
 *  **one more while that step would leave less than a whole fold hidden**.
 *
 * A tap is a reader asking for the rest of the message, so a step that would cut
 * the last sliver — less than the fold's own height ([`CLAMP_REM`], the screenful
 * they were already shown) — is not a step: it is another button for a line or
 * two. The doubling ([`height_at`]) makes that one question: `whole` is the body's
 * whole height and `fold` its height at step 0, both in px **as the browser drew
 * them** (`Clamp.svelte` measures the clamped box), and the answer is the smallest
 * step above `step` whose cap either covers `whole` or still leaves a fold or more
 * to read. The cap doubles, so this is at most one step beyond the plain one.
 *
 * Total: a body nobody measured (`whole` or `fold` not a positive number) answers
 * `step + 1` — the plain doubling, never a stuck row.
 */
export function next_step(step, { whole, fold } = {}) {
	const at = step_at(step)
	if (!(whole > 0) || !(fold > 0)) return at + 1
	const cap = (n) => fold * 2 ** n
	let next = at + 1
	while (cap(next) < whole && whole - cap(next) < fold) next += 1
	return next
}
