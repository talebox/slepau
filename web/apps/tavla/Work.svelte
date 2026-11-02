<script>
	/**
	 * **Her work, as one line** — `docs/ui/plan.md` §The chat's own silence,
	 * and the owner's ask of 2026-09-28: *tool calls should be shown in the UI
	 * inside any thinking … one expandable row with the spinner*.
	 *
	 * Closed, the strip is a mark, one word for what she is doing right now — a
	 * call's own name while one runs, `processing` from the send until the
	 * model's thinking arrives and `thinking` while it does — and two numbers: how
	 * many calls the turn made and how long it took. Open,
	 * it is the ledger — every thought and every call in the order they
	 * happened (`lib/work.js::ledger_of`), the raw call and the raw result one
	 * tap further down. **The reasoning is never drawn unasked**: a turn that
	 * thought and did nothing else shows a strip that says so and nothing more.
	 * (The owner's ruling the same day: *the UI has to be transparent as to what
	 * the agent is doing, but reasoning should be shown only when
	 * asked/clicked/tapped*.) **An opened ledger follows her while she is still
	 * thinking** — the newest thought rides its own bottom (the owner's ask,
	 * 2026-10-04: *when tapped the reasoning didn't follow the latest update / it
	 * didn't scroll with her*), and lets go when the answer lands.
	 *
	 * It carries no plate of its own until it is opened (the owner's ask: *the
	 * way that reasoning strip doesn't nag is taking off that background*): a
	 * closed strip is dim ink on the wall, its opacity lifted under the hand —
	 * the opened ledger is the one thing here with a ground, because raw
	 * thinking over a wall is a smudge.
	 *
	 * **It stands in the answer's own head row** (`AssistantMessage.svelte`'s
	 * `.head`): the clock — and, in a room, the name before it — on the left, the
	 * strip after it, and the opened ledger wrapped onto the line under the two
	 * (the owner's ask, 2026-09-28: *fold the clock on the left side so it sits on
	 * the same row as the thinking and lyra's icon*).
	 *
	 * **While she works, the mark turns** — the house's own spinner, the way
	 * motion has always said *coming* (`Wait.svelte`); the ✓ that replaces it
	 * beats once when the answer lands. **The two ticks the owner asked for
	 * (2026-09-28: *can we not have the gear running constantly while lyra is
	 * answering, just 1 tick at message send, and 1 tick on lyra finished
	 * replying*) belong to the corner gear**, and they are paid where the gear's
	 * tick contract is kept (`store/views.js`): the turn's own streaming pings
	 * are quiet, the send is a write, and the finishing save pings the list.
	 */
	import LyraMark from "./LyraMark.svelte"
	import { inline_sizes } from "./lib/inline_sizes.js"
	// **A picture a call made is a picture in this message** — an `<img>`, so its
	// url is asked over the core's loopback origin (`@utils/origin::media_url`)
	// rather than the webview's scheme door.
	import { media_url } from "@utils/origin"
	import { landed } from "./store.js"
	import { TICK_MS, detail_of, doing_of, has_work, label_of, ledger_of, line_of, spent_text } from "./lib/work.js"

	export let msg
	/** **Is the ledger open?** Held by `App.svelte`, by the answer's node key
	 *  (`work_keys`, `App.svelte::toggle_work`): a pending answer settles into
	 *  its saved node and the `<article>` is rebuilt (`turns.rs` rekeys it), so a
	 *  fold kept in here would shut under the hand that opened it — the same
	 *  reason the acts menu is held there (`App.svelte::menu_key`), and by a key
	 *  rather than a place for the same reason: a windowed log re-numbers its
	 *  rows. */
	export let open = false
	/** A tap on the strip: open it, or put it away. */
	export let on_toggle = () => {}
	/** **Does the strip lead with her mark?** Where the answer's own head
	 *  already wears her lyre — a room's run head, where a name is owed
	 *  (`MsgSlot.svelte`) — the strip leads with the state's mark alone; in her
	 *  own chat hers is the only mark the turn has. */
	export let mark = true

	/**
	 * **An opened ledger follows her** (the owner's ask, 2026-10-04: *when
	 * tapped the reasoning didn't follow the latest update / it didn't scroll
	 * with her*). A thought box is capped at 16rem and scrolls inside itself
	 * (`index.scss`), so a long reasoning shows its *start* — the newest words,
	 * the ones she is saying now, are the ones under the fold, and the box that
	 * was tapped open sat still while she talked into its basement.
	 *
	 * The action is given "this is the thought she is in" (the turn pending and
	 * this the newest box), watches the text the way the page's own autoscroll
	 * watches the log, and lets go when the answer lands: a settled ledger shows
	 * a thought from its beginning, which is where reading it begins.
	 *
	 * It changes nothing about *whether* the ledger is drawn: the fold is the
	 * page's, and a tap is what opens it (the owner's ruling of 2026-09-28,
	 * unmoved) — this only makes what is already on screen keep up.
	 */
	function follow(node, live) {
		let now = live
		const stick = () => {
			if (now) node.scrollTop = node.scrollHeight
		}
		const seen = new MutationObserver(stick)
		seen.observe(node, { childList: true, characterData: true, subtree: true })
		stick()
		return {
			update(next) {
				now = next
				stick()
			},
			destroy() {
				seen.disconnect()
			},
		}
	}

	// **Her thinking and her calls are built only when the ledger is open.**
	// Folded, nothing of them is in the DOM at all — and nothing of them is even
	// walked: the strip's own facts (`line_of`) read the two numbers it draws,
	// and the ledger (`ledger_of`) is asked for on the frame the fold opens.
	// It is the same live view either way — the folding is the *drawing's*, never
	// the data's (the transcript holds it whole, `docs/tavla_sync.md`).
	$: ledger = open ? ledger_of(msg) : []
	$: line = line_of(msg)
	$: word = doing_of(msg)
	$: spent = spent_text(line.took)
	/** **The one tick at the end of a turn** (`store/views.js::landed`): this
	 *  device watched the answer land, a breath ago — the clock here is the
	 *  animation's own, never a fact about the turn (that is `line.took`, the
	 *  box's two stamps). Every other way a log gets drawn — a reload, a chat
	 *  opened later, a scroll back — has no entry and ticks nothing. */
	$: just_landed = !!$landed && $landed.node === msg.node && Date.now() - $landed.ms < TICK_MS
	/** The settled line's own facts, in the order a person reads them: how long
	 *  it took, then how much it was — and neither is a lie when one is
	 *  missing. */
	$: facts = [spent, line.count ? (line.count === 1 ? "1 tool" : `${line.count} tools`) : ""]
		.filter(Boolean)
	/** A call's pictures (`gen_image` answers with a JSON list of them). */
	function images_of(tool) {
		if (!tool.done) return []
		try {
			const r = JSON.parse(tool.result)
			return Array.isArray(r) ? r.filter((i) => i?.url) : []
		} catch {
			return []
		}
	}
</script>

{#if has_work(msg)}
	<div class="work" class:open={open}>
		<!-- The strip: a mark, a word for what she is doing, numbers when it is
		     over. No sentence, ever — the words here are the box's own names for
		     what it is doing (`lib/work.js::doing_of`), and the ledger is where
		     the rest of them live.

		     **A tick, not a turn** — and the tick belongs to the *gear*, not to her
		     line (the owner's ask, 2026-09-28: *can we not have the gear running
		     constantly while lyra is answering, just 1 tick at message send, and 1
		     tick on lyra finished replying*, answered where the gear's own tick
		     contract is kept: `store/views.js`, `socket.quiet_resources`). Here she
		     works the way the house says work looks — **motion says coming**
		     (`Wait.svelte`) — and her `✓` beats once when the answer lands, and
		     only on a device that watched it land. -->
		<button
			class="work-strip"
			class:live={msg.pending}
			type="button"
			aria-expanded={open}
			title="her thinking and the calls she made"
			on:click={on_toggle}
		>
			{#if mark}<LyraMark size={16} />{/if}
			{#if msg.pending}
				<span class="spinner" aria-hidden="true" />
			{:else if line.stopped}
				<span class="mark state stopped" class:tick={just_landed} aria-hidden="true">■</span>
			{:else}
				<span class="mark state done" class:tick={just_landed} aria-hidden="true">✓</span>
			{/if}
			{#if word}<span class="doing">{word}</span>{/if}
			{#if facts.length}<span class="facts">{facts.join(" · ")}</span>{/if}
		</button>

		{#if open && ledger.length}
			<!-- **The ledger** — her work in her own order, and the words it is
			     named by are the surface's own right to name its items. Nothing to
			     show opens nothing: a strip tapped in the first second of a turn
			     stands open and fills in under the hand (`ledger.length`).

			     **And while she is still thinking, an opened ledger follows her**
			     (the owner's ask, 2026-10-04): the newest thought rides its own
			     bottom (`follow`), because a capped box that never follows is where
			     the last reasoning hides. -->
			<div class="ledger">
				{#each ledger as item, i}
					{#if item.kind === "thought"}
						<pre
							class="thought"
							use:follow={msg.pending && i === ledger.length - 1}>{item.text}</pre
						>
					{:else}
						<details class="call" class:done={item.tool.done} class:stopped={item.tool.stopped}>
							<summary>
								{#if item.tool.done}
									<span class="state done" aria-hidden="true">✓</span>
								{:else if item.tool.stopped}
									<span class="state stopped" aria-hidden="true">✕</span>
								{:else}
									<span class="spinner" aria-hidden="true" />
								{/if}
								<span class="label">{label_of(item.tool.name)}</span>
								{#if detail_of(item.tool)}<span class="detail">{detail_of(item.tool)}</span>{/if}
							</summary>
							<!-- What she asked, and what came back: the raw call, for
							     when the question is what she actually did. -->
							{#if item.tool.arguments}
								<pre class="raw">{item.tool.arguments}</pre>
							{/if}
							{#if images_of(item.tool).length}
								<!-- **A picture a call made is a picture in this message**: a tap
								     opens kurji's stage on it, with the message's own pictures as the
								     walk (`lib/open_pictures.js`) — not a new browser tab on the record,
								     which is how a *file* opens and not how a picture does.

								     **No alt text**: the call's answer carries the picture's url and
								     nothing a reader could use — it used to wear the record id, a
								     proquint nobody reads aloud — and her words beside it say what the
								     picture is. Decorative, and said so (`alt=""`). -->
								<!-- `width: false`: a tile's cell already sets the box's width
								     (`.pictures img` is `width: 100%`), so only the
								     record's own ratio is reserved here — one `HEAD` a
								     record, cached (`lib/inline_sizes.js`). -->
								<div class="pictures" use:inline_sizes={{ width: false }}>
									{#each images_of(item.tool) as img}
										<button type="button">
											<!-- A ledger's pictures are in the DOM whether or not the call
											     that drew them was unfolded, so they are asked for like
											     the band's: near the eye, and off the paint's thread. -->
											<img src={media_url(img.url)} alt="" loading="lazy" decoding="async" />
										</button>
									{/each}
								</div>
							{:else if item.tool.result}
								<pre class="raw result">{item.tool.result}</pre>
							{/if}
						</details>
					{/if}
				{/each}
			</div>
		{/if}
	</div>
{/if}
