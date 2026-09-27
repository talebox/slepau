<script>
	import { onDestroy } from "svelte"
	import UserImg from "@comps/UserImg.svelte"
	import { in_room, assistant_name } from "./store.js"
	import { has_running_tool } from "./lib/parts.js"
	import { render_md_blocks } from "./lib/markdown.js"
	import { create_reveal } from "./lib/reveal.js"
	import { inline_charts } from "./lib/inline_charts.js"
	import { export_images } from "./lib/export_images.js"
	import { copy_code } from "./lib/copy_code.js"
	import MediaBand from "./MediaBand.svelte"
	import GutterAct from "./GutterAct.svelte"
	import MsgSlot from "./MsgSlot.svelte"
	import { acts_of, side_of, stamp_said } from "./lib/acts.js"
	import { press } from "./lib/press.js"
	export let msg
	/** Is this the head of the speaker's run — the one place in a room where the
	 *  name is owed? (App.svelte's `is_run_head`.) */
	export let run_head = false
	/** Is this message's menu open? `App.svelte` holds it, by the message's
	 *  place in the log — the one state that has to outlive a settle. */
	export let menu_open = false
	/** …and this is told the anchor it was asked from: `on_acts({x, y})`. */
	export let on_acts = () => {}
	/** Selection mode (`lib/selection.js`): the header's own surface — a tap
	 *  picks the box's answer, exactly as it picks a person's words. */
	export let picking = false
	export let picked = false
	export let on_pick = () => {}

	/** What the box's own answer can be asked for (`lib/acts.js`): behind the
	 *  gutter `⋯` and the right-click — Copy, Retry, Delete. */
	$: items = acts_of(msg, { in_room: $in_room, mine: false })
	/** The document column keeps its own edge wherever it stands. */
	$: side = side_of(msg, { in_room: $in_room, mine: false })
	$: press_params = { picking, on_menu: on_acts, on_pick }

	// Reasoning details: auto-open while this message is the turn in flight,
	// respect user interaction otherwise. The `touched` mark is what keeps a
	// click honest *within* a turn: without it every streamed chunk (the box
	// pings ~4/s) would re-open the box under the person's hand, which is a
	// disclosure that cannot be folded while it matters.
	//
	// **A fold does not survive the turn.** When the box saves the message the
	// view re-keys the node — the pending id is a placeholder, not a promise
	// (`turns.rs`) — so Svelte tears the whole `<article>` down and this
	// component is freshly mounted: `touched` and `reasoning_open` are born
	// again, and the disclosure is closed. That is also why folding at the
	// settle reads *good*: the reasoning is over, and what the turn was for is
	// the words under it.
	let reasoning_open = false
	let touched = false
	$: if (msg.pending && !touched) reasoning_open = true

	// ── The letter reveal (lib/reveal.js) ────────────────────────────
	// The last part of a pending message is the one still growing — the
	// thinking before any text, then the text. Its states land ~4/s (the
	// box's throttle, docs/tavla_sync.md); between two of them the new
	// tail is revealed a few characters a frame, never past what came.
	// Decoration only: every other part renders whole, a new part starts
	// its own sweep, and the saved message (no longer pending) renders
	// its parts as they are.
	const reveal = create_reveal()
	/** `${index}:${kind}` of the part being revealed, or null. */
	let live_key = null
	/** Its revealed prefix. */
	let shown = ""
	let raf = null

	function frame() {
		raf = null
		const now = performance.now()
		shown = reveal.shown(now)
		if (!reveal.settled(now)) raf = requestAnimationFrame(frame)
	}

	$: parts = msg.parts || []
	$: live = msg.pending && parts.length ? parts[parts.length - 1] : null
	$: live_key_next = live && (live.kind === "text" || live.kind === "reasoning") ? `${parts.length - 1}:${live.kind}` : null
	$: {
		if (live_key_next !== live_key) {
			live_key = live_key_next
			// A new part: its text arrived between two states, sweep it in.
			reveal.snap("")
		}
		if (live_key_next) {
			const now = performance.now()
			reveal.feed(live.text || "", now)
			shown = reveal.shown(now)
			if (!reveal.settled(now) && !raf) raf = requestAnimationFrame(frame)
		}
	}
	$: shown_parts = live_key_next ? [...parts.slice(0, -1), { ...live, text: shown }] : parts

	// A tool-calling turn brings its thinking in rounds — reasoning, tools,
	// reasoning, tools — and one box per round is a tower of boxes with the
	// answer lost between them. The message's thinking is one disclosure,
	// drawn where the first round landed and holding every round in order.
	$: first_reasoning = shown_parts.findIndex((p) => p.kind === "reasoning")
	$: thoughts = shown_parts
		.filter((p) => p.kind === "reasoning")
		.map((p) => p.text)
		.join("\n\n")

	onDestroy(() => {
		if (raf) cancelAnimationFrame(raf)
	})

	function tool_summary(tool) {
		let args = tool.arguments
		try {
			args = JSON.stringify(JSON.parse(tool.arguments))
		} catch {}
		return args?.length > 120 ? args.slice(0, 120) + "…" : args
	}

	/** Human-readable status from the latest progress update. */
	function progress_text(tool) {
		const p = tool.progress?.[tool.progress.length - 1]
		if (!p) return null
		switch (p.status) {
			case "rewriting": return "rewriting prompt…"
			case "rewritten": return "prompt rewritten, generating…"
			case "rewrite_failed": return "rewrite failed, generating with original…"
			case "generating": return p.quantity > 1 ? `generating ${p.quantity} images…` : "generating…"
			case "image": return p.total > 1 ? `received image ${p.index}/${p.total}…` : "received image…"
			default: return null
		}
	}

	/** Extract the rewritten prompt from gen_image progress data. */
	function rewritten_prompt(tool) {
		const p = tool.progress?.find((p) => p.status === "rewritten")
		return p?.prompt || null
	}

	/** Parse the original prompt from gen_image arguments. */
	function original_prompt(tool) {
		try {
			return JSON.parse(tool.arguments)?.prompt || null
		} catch {
			return null
		}
	}

	/** Parse image results from the tool result JSON. */
	function image_results(tool) {
		if (!tool.done) return []
		try {
			const r = JSON.parse(tool.result)
			if (Array.isArray(r)) return r
		} catch {}
		return []
	}

	/** Extract non-prompt params as colored label tags. */
	function param_tags(tool) {
		try {
			const a = JSON.parse(tool.arguments)
			const tags = []
			if (a.style && a.style !== "none") tags.push({ label: a.style, cls: "tag-style" })
			if (a.aspect) tags.push({ label: a.aspect, cls: "tag-aspect" })
			if (a.quantity && a.quantity > 1) tags.push({ label: `×${a.quantity}`, cls: "tag-qty" })
			if (a.scale && a.scale !== "large") tags.push({ label: a.scale, cls: "tag-scale" })
			return tags
		} catch {}
		return []
	}

</script>

<article class="msg assistant" class:picking class:picked use:press={press_params}>
	{#if ($in_room && run_head && (msg.name || $assistant_name)) || msg.at}
		<!-- **Who said it** (`docs/tavla.md` §0): in a room the box's words are
		     attributed like anybody's — once per run, so two turns in a row do not
		     say it twice. The name is **the name the box answers to**
		     (`$assistant_name`, `assistant.name`): the view's own `name` is the
		     model's (`models.big_name`, "household-big"), and a room that shows one
		     name in the header's chips, another in the picker and a third in the
		     mention hint is three boxes, not one. The model's name stands in while
		     the view has not landed yet.

		     **The time rides the same row** (`docs/ui/plan.md` §The chat's own
		     silence): an answer has no bubble to hold it, so its own facts are a
		     dim head row — `Lyra · 09:59` where a room draws a name, the time
		     alone in the box's own chat. -->
		<span class="who">
			{#if $in_room && run_head && (msg.name || $assistant_name)}
				<UserImg size={16} user={$assistant_name || msg.name} />
				<span>{$assistant_name || msg.name}</span>
				{#if msg.at}<span class="sep" aria-hidden="true">·</span>{/if}
			{/if}
			<MsgSlot {msg} />
		</span>
	{/if}
	{#each shown_parts as part, pi}
		{#if part.kind === "reasoning"}
			{#if pi === first_reasoning}
				<details class="reasoning" bind:open={reasoning_open}>
					<summary on:click={() => (touched = true)}>
						{#if msg.pending && pi === shown_parts.length - 1}
							<span class="spinner" />
						{/if}
						<span>Reasoning</span>
					</summary>
					<pre>{thoughts}</pre>
				</details>
			{/if}
		{:else if part.kind === "tools"}
			<div class="tools">
				{#each part.tools as tool}
					{#if tool.name === "gen_image"}
						<details class="tool gen-image" class:done={tool.done} class:stopped={tool.stopped} bind:open={tool._open}>
							<summary>
								{#if tool.done}
									<span class="status done">✓</span>
								{:else if tool.stopped}
									<span class="status stopped">✕</span>
								{:else}
									<span class="spinner" />
								{/if}
								<code>{tool.name}</code>
								<span class="args">{original_prompt(tool) || tool_summary(tool)}</span>
							</summary>
							<div class="gen-image-body">
								{#if !tool.done && !tool.stopped}
									<p class="running">{tool.preparing ? "preparing…" : (progress_text(tool) || "running…")}</p>
								{:else if tool.stopped}
									<p class="running">stopped</p>
								{/if}

								{#if original_prompt(tool)}
									<div class="prompt-section">
										<div class="prompt-label">prompt</div>
										<div class="prompt-wrap">
											<pre class="prompt-text">{original_prompt(tool)}</pre>
											{#if param_tags(tool).length > 0}
												<div class="param-tags">
													{#each param_tags(tool) as tag}
														<span class="param-tag {tag.cls}">{tag.label}</span>
													{/each}
												</div>
											{/if}
										</div>
									</div>
								{/if}

								{#if rewritten_prompt(tool)}
									<div class="prompt-section rewritten">
										<div class="prompt-label">rewritten</div>
										<pre class="prompt-text">{rewritten_prompt(tool)}</pre>
									</div>
								{/if}

								{#if image_results(tool).length > 0}
									<div class="image-grid">
										{#each image_results(tool) as img}
											<a href={img.url} target="_blank" class="image-thumb">
												<img src={img.url} alt={img.id} />
											</a>
										{/each}
									</div>
								{/if}
							</div>
						</details>
					{:else}
						<details class="tool" class:done={tool.done} class:stopped={tool.stopped}>
							<summary>
								{#if tool.done}
									<span class="status done">✓</span>
								{:else if tool.stopped}
									<span class="status stopped">✕</span>
								{:else}
									<span class="spinner" />
								{/if}
								<code>{tool.name}</code>
								<span class="args">{tool_summary(tool)}</span>
							</summary>
							{#if tool.done}
								<pre>{tool.result}</pre>
							{:else if tool.stopped}
								<p class="running">stopped</p>
							{:else}
								<p class="running">{tool.preparing ? "preparing…" : (progress_text(tool) || "running…")}</p>
								{#if !tool.preparing && tool.arguments}
									<pre class="tool-args">{tool.arguments}</pre>
								{/if}
							{/if}
						</details>
					{/if}
				{/each}
			</div>
		{:else if part.text}
			<!-- Keyed by where the block starts: a finished block keeps its DOM
			     (inlined charts, export and copy buttons) while the text grows;
			     only the block whose html changed is re-injected. -->
			<div class="bubble md" use:inline_charts use:export_images use:copy_code>
				{#each render_md_blocks(part) as block (block.key)}
					{@html block.html}
				{/each}
			</div>
		{/if}
	{/each}

	{#if msg.attachments?.length}
		<!-- The box attaches nothing to its own words, but a branch or another
		     writer can (`conversation/view.rs`): they are part of what it said,
		     drawn the transcript's way — a picture is a picture here too. -->
		<MediaBand files={msg.attachments} />
	{/if}

	{#if msg.pending && !has_running_tool(msg)}
		<!-- Waiting on the model: initial wait, prompt processing after tool
		     results, or between refetches. Tool spinners cover the rest. -->
		<div class="bubble pending"><span class="dots"><span /><span /><span /></span></div>
	{/if}

	{#if msg.stopped}
		<div class="stopped-note">■ stopped</div>
	{/if}

	{#if msg.detached}
		<!-- The messages above were moved to a new branch when something was
		     deleted; the tool results shown here stayed on the old one. -->
		<div class="detached-note" title="These tool results live on the branch this conversation left behind.">
			⚠ tool results below are no longer in the model's context
		</div>
	{/if}

	<!-- The message's own facts: its head row above (the box's answers have no
	     bubble to hold a time), and the acts behind the gutter `⋯` and the
	     right-click (`GutterAct.svelte`, `lib/press.js`) — never a line of
	     their own under the message. A live ghost is the one message with
	     state here, and the box never answers as one. -->
	<GutterAct
		{items}
		{side}
		open={menu_open}
		say={stamp_said(msg, { in_room: $in_room, mine: false })}
		{on_acts}
	/>
</article>

<style>
	/* The speaker's name, above its own words — a room's messages are several
	   voices', and a name is what tells them apart. The box's answer has no
	   bubble, so this dim row is also where its time stands. */
	.who {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		align-self: flex-start;
		font-size: 0.72rem;
		opacity: 0.55;
	}

	.sep {
		opacity: 0.8;
	}
</style>
