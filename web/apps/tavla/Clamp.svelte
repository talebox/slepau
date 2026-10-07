<script>
	/**
	 * **The fold on a message's own words** — the one wrapper both roles draw their
	 * words through (`UserMessage.svelte`'s bubble, `AssistantMessage.svelte`'s
	 * parts), so a person's message and her answer obey one rule, and a third kind of
	 * body tomorrow obeys it by being drawn in here.
	 *
	 * **What it measures.** The fold is decided by the browser: one measure of the
	 * drawn body — how much of it sits below this step's cap, against a line of its own
	 * leading (`lib/long.js::cut_at`, `folds`, `line_of`) — and **that measure is
	 * re-taken whenever the body is drawn differently**, which is the only thing that
	 * can change its answer: the body's own drawn size (`use:re_size`, a
	 * `ResizeObserver` on it). So a row drawn before it had a size at all — a page
	 * whose sheet lands after the row is drawn, a row drawn inside a `display: none`
	 * branch, a step in a pane that was not on screen yet — is measured the moment it
	 * is really laid out, and never kept at an answer the drawing has left behind.
	 * Never per scroll, never per keystroke, and never a character count. **The body is
	 * always measured at the height its step draws it** ([`step`],
	 * `lib/long.js::height_at`), so the one number answers the fold's question at every
	 * step — and **`Show more` is drawn only while that number says the cut is worth a
	 * tap**: a cap the words now fit has nothing to promise, and an affordance that
	 * expands to nothing is a lie. Neither has one that lifts a couple of pixels: a cut
	 * under a line of the body's own leading is **no fold at all** — the row is drawn
	 * whole (`fit`, `lib/long.js::folds`).
	 *
	 * **What it draws.** The body (its slot) inside the clamp at `height_at(step)`, and —
	 * only while the cut is real — one real `<button>` with `aria-expanded`,
	 * **`Show more`**, which takes **one step** so the height doubles and a screenful
	 * more is drawn. The mark is drawn **in flow under the cut, the message's own
	 * last line**, so it never prints over a word, and it is held by the box that
	 * holds the message — a voice's plate, a person's bubble (`UserMessage.svelte`,
	 * where the bubble wraps the fold), the document column where her words are the
	 * message (`index.scss`'s `.clamp-more`). A body whose last drawn thing is a box
	 * of its own — a code block, a card, a band — used to put the mark below that box
	 * and the message's own edge, where it read as outside (the owner's ruling,
	 * 2026-10-07: *"some messages have the show more on the outside and some on the
	 * inside — lets have them all be on the inside"*); now the message's box wraps the
	 * fold, so the mark is inside it at every kind. There is no `Show
	 * less`: the fold is lifted a step at a time and never put back by a tap. A real
	 * button, drawn and never hover-only: a finger has no hover to find it with, and a
	 * fold nobody can find is a clamp nobody can lift. It is not a `.bubble`: the words
	 * keep every selector that names them (`.msg .bubble`, the pixel lane's own reading
	 * of a message).
	 *
	 * **What it never does.** Touch the words. The message is handed in for two
	 * questions — whether it is a candidate at all (`lib/long.js::clampable`: words, a
	 * persisted node, and not the row the reader is watching land) and, at a tap, the
	 * body's own measured height (`lib/long.js::next_step`) — and the body is drawn
	 * from the slot, whole. Copy, the editor, the export and the turn that answers a
	 * message all read the message itself, never anything this component holds
	 * (`store/turns.js::send`, `reply_to`), so **the fold cuts the drawing, never the
	 * bytes**.
	 *
	 * **The clamp is worn by every candidate** (`clamped`, below): a row is capped
	 * *before* it is measured — the cap is the step's own height and the measure is
	 * read off the drawing — so a long message never flashes open for a frame. The one
	 * state read back off the measure is `fit`: a body whose cut turns out to be under
	 * a line takes the cap away again and is drawn whole (`lib/long.js::folds`). And
	 * only a candidate is capped at all: the answer still being written is drawn whole
	 * (`clampable`), and so is **the row the reader watched arrive** — the newest row,
	 * which was drawn while it was still being written (`Log.svelte::arrived`,
	 * `lib/long.js::arrival`): the eye is on its end, and capping it the moment it is
	 * saved is the snap the owner found. It folds like any other the moment a newer row
	 * lands. **And so is every row of the conversation that is hers alone** (`hers`,
	 * `lib/long.js::clampable`): in her 1:1 the log is the conversation being read, not
	 * a room skimmed, so nothing is capped there and no cap is even handed to the sheet
	 * (`--clamp-h` is drawn only for a candidate) — her answer and your own long words
	 * are drawn whole.
	 */
	import { FADE_REM, clampable, cut_at, folds, height_at, line_of, next_step } from "./lib/long.js"
	import { re_size } from "./lib/re_size.js"

	/** The message whose body this is: asked two questions and never read
	 *  (`lib/long.js::clampable`). */
	export let msg
	/** **Is this the row this device watched arrive?** — the node key the log's tail
	 *  became while it was still being written (`Log.svelte::arrived`,
	 *  `lib/long.js::arrival`), `null` for every other row. **It is drawn whole while
	 *  it is the log's newest** (`clampable`), and folds like any other once something
	 *  newer is at the tail: the mark is the log's, and it is spent there. */
	export let arrived = null
	/** **Is this conversation hers alone?** — you and the box, nobody else, and the
	 *  same of a draft with nobody named yet (`lib/rooms.js::her_chat`, which the App
	 *  hands down). **Nothing in such a conversation is capped and no mark is drawn**
	 *  (`lib/long.js::clampable`'s `hers`): the log is the conversation being read, not
	 *  a many-voiced room being skimmed. */
	export let hers = false
	/** **How far this row is open** — a step count by node key, the fold at 0
	 *  (`lib/long.js::step_of`). Held above the log (`App.svelte::long_steps`), so a
	 *  settle, a re-slice or a window cannot fold a row the reader opened. */
	export let step = 0
	/** **A tap on `Show more`**: the step that leaves no sliver behind — one up, or
	 *  one further where that step would hide less than a fold
	 *  (`lib/long.js::next_step`). The App sets the row's key to it
	 *  (`App.svelte::more_long`) and the log lands the act. The two numbers are the
	 *  browser's own reading of the clamped body: its whole height, and this step's
	 *  cap taken back to the fold (`clientHeight` *is* the cap, so halving it by the
	 *  step's own power returns the fold's height in px). */
	export let on_more = () => {}

	/** **The tap itself.** Measured where the button is only drawn while the body
	 *  overruns, so the box is the clamped one and the arithmetic is
	 *  [`next_step`]'s; a body nobody can measure asks for the plain doubling. */
	const more = () => {
		if (!box || !(box.scrollHeight > 0) || !(box.clientHeight > 0))
			return on_more(Math.max(0, step) + 1)
		on_more(
			next_step(step, {
				whole: box.scrollHeight,
				fold: box.clientHeight / 2 ** Math.max(0, step),
			}),
		)
	}

	/** The clamped body — the measure's own subject. */
	let box = null
	/** **Is the cut worth a tap?** — how much of the body sits below this step's cap,
	 *  over a line of its own leading. The browser's answer, never a guess. */
	let over = false
	/** **Is the cut a sliver?** — a body cut by less than a line hides no words, so it
	 *  is drawn **whole**, at the cap it would wear (the owner's *"just show it"*,
	 *  `lib/long.js::folds`). State of its own, and never the same as a body that
	 *  fits: a row drawn whole is still measured against this step's cap, so a picture
	 *  that lands in it can bring the fold back. */
	let fit = false

	$: candidate = clampable(msg, arrived, hers)

	/** **A row no candidate draws no cap and no mark** — the step's own height and the
	 *  short fade are handed to the sheet **only for a candidate** (`--clamp-h` is the
	 *  cap the sheet reads under `.clamped`), and the two measure states go with it: a
	 *  step kept for this row (`App.svelte::long_steps`, by node key) is left where it
	 *  is and touches nothing — no stale cap, and **no button left behind** when a
	 *  conversation becomes hers under the reader's hand. A row that later becomes a
	 *  candidate draws its cap again and is re-measured by the size shell. */
	$: if (!candidate) {
		over = false
		fit = false
	}

	/** The root's own font size, in px — what the `rem` in this step's cap is worth,
	 *  read where the sheet's `max-height` reads it. */
	const root_px = () => {
		const px = parseFloat(globalThis.getComputedStyle?.(document.documentElement)?.fontSize)
		return Number.isFinite(px) && px > 0 ? px : 16
	}

	/** **The measure, and its re-take.** Taken on the clamped body at this step's own
	 *  height, so a bigger cap that now fits takes `Show more` away rather than
	 *  promising a step that shows nothing, and a cap the words have outgrown (a
	 *  chart inlined, a picture that landed) brings it back. A body that is no
	 *  candidate at all — the turn in flight, the row the reader watched arrive, a row
	 *  of the conversation that is hers alone — is capped by nothing and cuts nothing.
	 *  Taken again by the size shell
	 *  (`lib/re_size.js`), never by a scroll and never by a guess at the words. */
	const judge = (node) => {
		if (!node) return
		const cut = cut_at(node, height_at(step) * root_px())
		over = candidate && folds(cut, line_of(node))
		fit = candidate && cut > 0 && !over
	}
</script>

<!-- **The clamp, and the mark that steps it.** For a candidate, `--clamp-h` —
     this step's height, out of the module's own rule (`lib/long.js::height_at`) —
     and `--clamp-fade` are handed to the sheet, so the drawing holds no second
     copy of either: `index.scss` owns what the cap and the fade *look* like, and
     the module owns how tall and how far. A row no candidate hands the sheet
     neither, and wears no cap to read. -->
<div
	class="clamp"
	class:clamped={candidate}
	class:fit
	class:over
	style={candidate ? `--clamp-h:${height_at(step)}rem;--clamp-fade:${FADE_REM}rem` : null}
>
	<!-- The body, and the words whole: the slot is the caller's own drawing
	     (`UserMessage.svelte`, `AssistantMessage.svelte`). `use:re_size` is the
	     house's own shell (`lib/re_size.js`): the pass is taken the moment the body
	     is drawn — the action runs after the element is in the document, in both
	     svelte 3 (the compiler this app is built with) and 4 — and taken again
	     whenever its drawn size changes, which is what a cap that has not landed
	     yet, a pane that was off screen or a picture that arrives late all do. So a
	     body that grows past the clamp can never be cut in silence. -->
	<div class="clamp-body" bind:this={box} use:re_size={judge}>
		<slot />
	</div>
	<!-- **The tap, and only while there is still more to show**: the cut is worth a
	     tap at this step, so the next one is a screenful more — and where it would leave
	     only a sliver, the tap takes that too (`lib/long.js::next_step`). Drawn in flow
	     under the cut, inside the message's own box (`.clamp-more`). -->
	{#if over}
		<button class="clamp-more" aria-expanded={step > 0} on:click={more}>
			Show more
		</button>
	{/if}
</div>
