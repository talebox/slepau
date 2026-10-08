<script>
	/**
	 * The chrome's search — one overlay on every screen, scoped to the island
	 * you're standing on, one tap to widen to everything (docs/ui/plan.md,
	 * "Search — one overlay, scoped by island"). It grew out of chunk's private
	 * Ctrl-F, which is gone: the shell mounts this once and every island's
	 * source answers through it (`@stores/islands`, `search_sources`).
	 *
	 * A takeover, not furniture (docs/ui/chrome.md, "…and what a takeover does
	 * instead"): the field is autofocused and full width, so the machine
	 * berths while this is up — the house default, the bottom border. It is
	 * a *tool you open*, never ambient chrome: closed, it costs no pixels at
	 * all; the one control that opens it is the field the launcher shows,
	 * because the launcher is where the bar's on-demand jobs went. Ctrl-F is
	 * the shell's binding (`Shell.svelte`) — this component only says whether
	 * it is open.
	 *
	 * Every rule below is `@utils/search`'s — scope, grouping, the cursor,
	 * which ask counts — so what this file decides is what to paint. Every
	 * hit is an ordinary `<a href>` to its universal link: the shell's
	 * delegator, a middle-click and a new tab all treat it as one, which is
	 * why Enter *clicks* the active row rather than navigating on its behalf.
	 * A row tells a person enough to choose: its title, its group's app, and
	 * — when the source framed one — the server's own one-line `where` under
	 * it (`@utils/search::hit`), never a value the web parsed.
	 *
	 * **And a row resolves in place, so a hit no longer leaves the shell**
	 * (docs/ui/plan.md §Owed, SHELL-4): the hits list is dressed by
	 * `resolve_links`, the *same* action a note's links get, and each row
	 * carries the app its hit came from (`data-app`, `hit().app`) for the
	 * resolver's ask. A row the resolution settles is repointed to its
	 * island's own page — the shell's delegator swaps it in — and the view
	 * it was dressed with replaces the row's words; a row nothing settles,
	 * or a kind with no page (media), keeps the universal link and its own
	 * title and `where` exactly as drawn.
	 *
	 * **Back closes it.** Opening pushes one history entry and `popstate`
	 * reads it — the launcher's contract (`Shell.svelte`), copied here
	 * (docs/ui/plan.md §Owed, SHELL-6): on a phone the back gesture *is*
	 * dismiss, and a takeover that swallows it instead throws you out of the
	 * island under it.
	 */
	import { onDestroy } from "svelte";
	import Takeover from "./Takeover.svelte";
	import Loading from "./Loading.svelte";
	import Resolve from "@comps/Resolve.svelte";
	import { resolve_links } from "@utils/resolve";
	import { debounce, debounce_clear } from "@utils/timeout";
	import {
		HERE,
		ALL,
		has_here,
		default_scope,
		scoped,
		ask,
		group,
		flatten,
		step,
		latest,
		clean,
	} from "@utils/search";

	/** whether the overlay is up. Bindable: the shell opens it on Ctrl-F, the
	 *  launcher's field opens it by tap, and both close it the same way. */
	export let open = false;
	/** the sources to ask — a function, read when the overlay opens, because
	 *  which islands this box carries is settled after load (`HOSTS`) */
	export let sources = () => [];
	/** the island on screen — its hits come first, and "Here" means it */
	export let here = undefined;
	/** the launcher is up: show the field that opens this */
	export let launcher = false;

	/** the debounce key — one overlay, one timer */
	const KEY = "chrome-search";
	/** how long a keystroke waits for the next before asking */
	const SETTLE_MS = 250;

	let query = "";
	let scope = ALL;
	let srcs = [];
	let groups = [];
	let rows = [];
	let cursor = -1;
	let pending = false;
	/** the query the rows on screen answer — "" until one has */
	let answered = "";
	let input;
	let list;
	const tickets = latest();

	$: at = new Map(rows.map((r, i) => [r, i]));

	// The open edge: read the sources, pick where to look, and put the caret
	// in the field with whatever was there selected — a second Ctrl-F is
	// usually a new search, and typing replaces; an arrow key keeps it.
	let was_open = false;
	$: {
		if (open && !was_open) on_open();
		if (!open && was_open) on_close();
		was_open = open;
	}
	function on_open() {
		srcs = sources();
		scope = default_scope(srcs, here);
		// a query left in the field is re-asked by `settle` below, which runs
		// in the same flush — no second ask here
		//
		// Back closes the takeover, so opening is one history entry deeper —
		// merged into `history.state`, because an island's router may have put
		// its own keys there and this must not drop them. Pushed rather than
		// replaced, so `popstate` below has something to read.
		try {
			history.pushState({ ...history.state, search: true }, "", location.href);
		} catch {
			// iOS Safari's pushState cap. The overlay still opens; it just
			// closes by Escape and × rather than by Back.
		}
	}
	function on_close() {
		tickets.clear();
		debounce_clear(KEY);
		pending = false;
	}
	/**
	 * Close in place — Escape, the ×, a hit. The entry stays on the stack; its
	 * flag is cleared from the current entry, exactly as the launcher clears
	 * `overlay` (`Shell.svelte`), so a later Back is a real Back rather than a
	 * close of something already closed.
	 */
	function close() {
		if (!open) return;
		open = false;
		if (history.state?.search) {
			const s = { ...history.state };
			delete s.search;
			history.replaceState(s, "", location.href);
		}
	}
	/** …and Back's half: the state it lands on says whether a takeover is up. */
	function on_pop() {
		open = !!history.state?.search;
	}
	$: if (open && input) {
		input.focus();
		input.select();
	}

	// Typing waits for the keystrokes to settle; a scope flip asks at once.
	$: if (open) settle(query);
	function settle() {
		debounce(run, SETTLE_MS, KEY);
	}
	function set_scope(s) {
		scope = s;
		debounce_clear(KEY);
		run();
		input?.focus();
	}

	function run() {
		const q = clean(query);
		if (!q) {
			tickets.clear();
			groups = [];
			rows = [];
			cursor = -1;
			answered = "";
			pending = false;
			return;
		}
		const t = tickets.take();
		pending = true;
		ask(scoped(srcs, here, scope), q).then((answers) => {
			if (!tickets.current(t)) return;
			groups = group(answers, here);
			rows = flatten(groups);
			cursor = step(0, rows.length, 0);
			answered = q;
			pending = false;
		});
	}

	function on_input_key(e) {
		if (e.key === "ArrowDown" || e.key === "ArrowUp") {
			e.preventDefault();
			cursor = step(cursor, rows.length, e.key === "ArrowDown" ? 1 : -1);
			list?.querySelector(`[data-i="${cursor}"]`)?.scrollIntoView({ block: "nearest" });
		} else if (e.key === "Enter") {
			e.preventDefault();
			// a click, so the row's own link semantics (delegator, modifiers)
			// decide what happens — and `open` follows through its handler
			list?.querySelector(`[data-i="${cursor}"]`)?.click();
		}
	}
	function on_window_key(e) {
		if (open && e.key === "Escape") {
			e.preventDefault();
			e.stopPropagation();
			close();
		}
	}

	onDestroy(on_close);
</script>

<svelte:window on:keydown={on_window_key} on:popstate={on_pop} />

{#if launcher && !open}
	<!-- The one control: a field in the launcher, where the bar's on-demand
	     jobs live (docs/ui/chrome.md, "The overlay"). Top-right, off the
	     racks and the ring on either shape; above the veil, which would
	     otherwise take the tap as a dismiss. -->
	<button type="button" class="field" on:click={() => (open = true)}>
		<svg fill="currentColor" viewBox="0 0 16 16" aria-hidden="true">
			<path
				d="M11.742 10.344a6.5 6.5 0 1 0-1.397 1.398h-.001c.03.04.062.078.098.115l3.85 3.85a1 1 0 0 0 1.415-1.414l-3.85-3.85a1.007 1.007 0 0 0-.115-.1zM12 6.5a5.5 5.5 0 1 1-11 0 5.5 5.5 0 0 1 11 0z"
			/>
		</svg>
		<span>Search…</span>
	</button>
{/if}

{#if open}
	<Takeover />
	<div class="search" role="dialog" aria-modal="true" aria-label="Search">
		<div class="sheet">
			<div class="bar">
				<input
					bind:this={input}
					bind:value={query}
					on:keydown={on_input_key}
					placeholder="Search…"
					autocomplete="off"
					autocapitalize="off"
					spellcheck="false"
					role="combobox"
					aria-expanded={rows.length > 0}
					aria-controls="chrome-search-hits"
					aria-activedescendant={cursor >= 0 ? `chrome-search-hit-${cursor}` : undefined}
				/>
				{#if pending}
					<Loading size="1em" />
				{/if}
				{#if has_here(srcs, here)}
					<div class="scope" role="group" aria-label="Where to look">
						<button
							type="button"
							class:active={scope === HERE}
							aria-pressed={scope === HERE}
							on:click={() => set_scope(HERE)}>Here</button
						>
						<button
							type="button"
							class:active={scope === ALL}
							aria-pressed={scope === ALL}
							on:click={() => set_scope(ALL)}>Everything</button
						>
					</div>
				{/if}
				<button type="button" class="close" aria-label="Close" on:click={close}
					>×</button
				>
			</div>

			<div
				class="hits"
				id="chrome-search-hits"
				role="listbox"
				bind:this={list}
				use:resolve_links={Resolve}
			>
				{#each groups as g (g.name)}
					<section>
						<h3>{g.label}</h3>
						{#each g.hits as h (h.app + h.id)}
							{@const i = at.get(h)}
							<a
								id="chrome-search-hit-{i}"
								data-i={i}
								data-app={h.app}
								role="option"
								aria-selected={i === cursor}
								class="hit"
								class:active={i === cursor}
								href={h.href}
								on:mouseenter={() => (cursor = i)}
								on:click={close}
							>
								<span class="title">{h.title}</span>
								{#if h.where}<span class="where">{h.where}</span>{/if}
							</a
							>
						{/each}
						{#if g.more}
							<p class="more">…and {g.more} more</p>
						{/if}
					</section>
				{/each}
				{#if !groups.length && answered && !pending}
					<p class="empty">No hits.</p>
				{/if}
			</div>
		</div>
	</div>
{/if}

<style>
	/* The launcher's field. Fixed to the viewport like the veil it sits over,
	   and above it (10) — a tap here is a tap on this, not a dismiss. The
	   raised machine shares 11; this is rendered after it and holds the one
	   corner neither pose reaches. */
	.field {
		position: fixed;
		top: calc(env(safe-area-inset-top, 0px) + 0.75em);
		right: calc(env(safe-area-inset-right, 0px) + 0.75em);
		z-index: 11;
		pointer-events: auto;
		display: flex;
		align-items: center;
		gap: 0.5em;
		margin: 0;
		padding: 0.45em 0.9em;
		font-size: 0.9rem;
		border: 1px solid var(--border);
		border-radius: 999px;
		color: var(--text-muted);
		background: var(--background);
		cursor: text;
	}
	.field svg {
		width: 1em;
		height: 1em;
	}
	.field:hover {
		color: var(--text-bright);
	}

	/* The surface. A takeover replaces the room: the whole viewport, over the
	   island (the chrome's layer is above it) and under the shell's cover.
	   `pointer-events` opts back in — the chrome's host is transparent to the
	   pointer by decree, and this is the one thing in it meant to catch
	   everything while it is up. */
	.search {
		position: fixed;
		inset: 0;
		z-index: 10;
		pointer-events: auto;
		overflow-y: auto;
		background: var(--background-body);
	}
	.sheet {
		max-width: 40rem;
		margin: 0 auto;
		padding: 1.25em;
		padding-top: calc(env(safe-area-inset-top, 0px) + 1.25em);
		padding-bottom: 40vh;
	}
	.bar {
		display: flex;
		align-items: center;
		gap: 0.5em;
		flex-wrap: wrap;
	}
	input {
		flex: 1;
		min-width: 12em;
		margin: 0;
		padding: 0.55em 0.8em;
		font-size: 1.1em;
		border-radius: 8px;
		background: var(--background);
	}
	.scope {
		display: flex;
		gap: 2px;
	}
	.scope button,
	.close {
		margin: 0;
		padding: 0.4em 0.8em;
		font-size: 0.85em;
		border: 1px solid transparent;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.scope button:hover,
	.close:hover {
		color: var(--text-bright);
	}
	.scope button.active {
		color: var(--text-bright);
		background: var(--selection);
		border-color: var(--selection);
	}
	.close {
		font-size: 1.2em;
		line-height: 1;
		padding: 0.2em 0.5em;
	}
	/* No press-jump on any of these: the row and the active scope already
	   carry the signal, and the global button:active translate reads as the
	   bar shifting under a tap. */
	.scope button:active,
	.close:active,
	.field:active {
		transform: none;
	}

	.hits {
		margin-top: 0.5em;
	}
	h3 {
		margin: 1.2em 0 0.3em;
		font-size: 0.78em;
		font-weight: bold;
		letter-spacing: 0.05em;
		text-transform: uppercase;
		color: var(--text-muted);
	}
	.hit {
		display: block;
		padding: 0.5em 0.75em;
		border-radius: 8px;
		color: var(--text-bright);
		text-decoration: none;
		overflow: hidden;
	}
	/* The row's own two lines, each cut to one — the title a person reads,
	   then the source's where under it in the quiet ink. */
	.title,
	.where {
		display: block;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.where {
		margin-top: 0.1em;
		font-size: 0.85em;
		color: var(--text-muted);
	}
	.hit.active {
		background: var(--selection);
	}
	.more,
	.empty {
		margin: 0.4em 0.75em;
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.empty {
		margin-top: 1.5em;
		text-align: center;
	}
</style>
