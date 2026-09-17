<script>
	import { onDestroy } from "svelte"
	import PassedSince from "@comps/PassedSince.svelte"
	import UserImg from "@comps/UserImg.svelte"
	import { busy, retry, delete_message, in_room } from "./store.js"
	import { has_running_tool } from "./lib/parts.js"
	import { render_md_blocks } from "./lib/markdown.js"
	import { create_reveal } from "./lib/reveal.js"
	import { inline_charts } from "./lib/inline_charts.js"
	import { export_images } from "./lib/export_images.js"
	import { copy_code } from "./lib/copy_code.js"
	import { absolute, iso } from "./lib/time.js"
	import FileChips from "./FileChips.svelte"

	export let msg
	/** Is this the last message in the log? (caret, pending dots, action row) */
	export let last = false

	let copied = false

	// Reasoning details: auto-open while this message is the turn in flight,
	// respect user interaction otherwise — the component survives the
	// pending→saved swap (keyed by node), so a manual close sticks.
	let reasoning_open = false
	$: if (msg.pending) reasoning_open = true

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

	async function copy() {
		try {
			await navigator.clipboard.writeText(msg.content)
			copied = true
			setTimeout(() => (copied = false), 1200)
		} catch {}
	}
</script>

<article class="msg assistant">
	{#if $in_room && msg.name}
		<!-- **Who said it** (`docs/tavla.md` §0): in a room the box's words are
		     attributed like anybody's, under the name the view already carries
		     (`name` — its own; a device never reads a knob for it). -->
		<span class="who">
			<UserImg size={16} user={msg.name} />
			<span>{msg.name}</span>
		</span>
	{/if}
	{#each shown_parts as part, pi}
		{#if part.kind === "reasoning"}
			<details class="reasoning" bind:open={reasoning_open}>
				<summary>
					{#if msg.pending && pi === shown_parts.length - 1}
						<span class="spinner" />
					{/if}
					<span>Reasoning</span>
				</summary>
				<pre>{part.text}</pre>
			</details>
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
		     writer can (`conversation/view.rs`): they are part of what it said. -->
		<FileChips files={msg.attachments} />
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

	{#if !msg.pending && (!$busy || !last)}
		<div class="actions">
			{#if msg.content}
				<button title="Copy raw markdown" on:click={copy}>{copied ? "✓" : "⧉"}</button>
			{/if}
			<!-- Retry is the assistant's-chat's (`docs/tavla.md` §2): in a room it
			     would fork a history that is everybody's. Drop stays. -->
			{#if !$in_room}
				<button title="Retry" on:click={() => retry(msg)} disabled={$busy}>↻</button>
			{/if}
			<button
				title="Delete from this conversation"
				on:click={() => delete_message(msg)}
				disabled={$busy}
			>✕</button>
		</div>
	{/if}

	<!-- When it was said (`at`), on hover — the node's own stamp, off the box
	     (`docs/tavla.md` §9, P4). A turn still running carries the moment it
	     started; the save dates the message it settles into. -->
	{#if msg.at}
		<time class="at" datetime={iso(msg.at)} title={absolute(msg.at)}>
			<PassedSince epoch_seconds={msg.at} /> ago
		</time>
	{/if}
</article>

<style>
	/* The speaker's name, above its own words — a room's messages are several
	   voices', and a name is what tells them apart. */
	.who {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		align-self: flex-start;
		font-size: 0.72rem;
		opacity: 0.55;
	}

	/* The stamp is quiet: always in the DOM — so nothing jumps when it fades in
	   — and it arrives with the hover that already brings the action row. */
	.at {
		align-self: flex-start;
		opacity: 0;
		transition: opacity 0.15s ease;
		font-size: 0.72rem;
		white-space: nowrap;
	}

	article:hover .at,
	article:focus-within .at {
		opacity: 0.5;
	}

	@media (hover: none) {
		.at {
			opacity: 0.5;
		}
	}
</style>
