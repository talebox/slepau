<script>
	import { onMount } from "svelte";
	import Modal from "./Modal.svelte";
	import init_search from "./emoji_db";
	import { results } from "./emoji_search.js";
	import { load as load_recent, remember } from "./emoji_recent.js";

	/**
	 * The emoji picker: chunk's editor and the emojis app are the same picker,
	 * so the mounts differ in `max` alone.
	 *
	 * **One component, two poses, and the pointer picks** (`@apps/tavla/lib/env.js`:
	 * touch decides the shape, width decides nothing): on a phone it *is* the
	 * screen (`Modal`'s `full`), on a desk a centred plate. `Modal` owns the
	 * dialog's machinery — Escape, the focus trap, the element focus returns to
	 * — and the `Takeover` inside it owns the gear's berth. This file owns only
	 * the sheet: a field, a category strip, and real cells.
	 *
	 * **A word beats the screen.** The moment the field says something the
	 * answer is `emoji_search.js`'s: the query is the household's words
	 * (`@utils/match::words`) and every word must land, against the tag index
	 * behind it (`emoji_db/parse.js`). With the field empty the answer is the
	 * chosen category — **Recent** first, because a person taps a favourite
	 * emoji far more than he types for one.
	 */
	export let on_emoji_selected = () => {};
	/** Closes the picker. Omitted on the emojis page, which *is* the picker —
	 *  there the close is the browser's and no button pretends otherwise. */
	export let on_close = undefined;
	/** **The editor's own X is standing in this sheet's top-right corner** — a
	 *  finger, on the editor's takeover door (`Edit.svelte`'s `editor_close`).
	 *  Then this picker draws no × of its own and leaves the corner to it: the
	 *  picker's `.bar` pads the corner clear, and the editor's X closes this
	 *  sheet first (its `close` asks `all_off`). On a desk, and on the
	 *  `/edit/{id}` route (where the editor has no X), this stays false and
	 *  the picker keeps its own close. */
	export let editor_close = false;
	/** One screen of search hits; the mounts differ here alone. */
	export let max = 100;

	let filter = "";
	let search_input;
	let emoji_search = null;
	let catalog = null;
	let tab = null;
	let recents = load_recent();

	const coarse = () => globalThis.matchMedia?.("(pointer: coarse)").matches ?? false;

	// The trie is fetched and the category table is code-split, so a page that
	// never opens the picker pays for neither.
	init_search().then((search) => (emoji_search = search));
	onMount(() => {
		// A desk lands on the field; a phone lands on Recent, because there the
		// keyboard would cover the favourites it opened for.
		if (!coarse()) search_input?.focus();
		import("./emojis.json").then((m) => (catalog = m.default ?? m));
	});

	$: searching = filter.trim().length > 0;
	$: rows = results(filter, emoji_search, max).rows;

	$: items = catalog
		? Object.entries(catalog).map(([emoji, { name, group }]) => ({ emoji, name, group }))
		: [];
	$: groups = ordered_groups(items);
	$: tabs = [...(recents.length ? [recent_tab(recents, catalog)] : []), ...groups];
	$: active = tabs.find((t) => t.name === tab) ?? tabs[0];
	$: shown = searching ? rows : (active?.emojis ?? []);
	// The landing tab is chosen once, when the strip first has something to
	// land on — Recent when the device has one, else the first category — and a
	// pick never throws the view off the category it was browsing.
	$: if (tab === null && tabs.length) tab = tabs[0].name;

	/** The device's own row, in front of the categories when there is one. */
	function recent_tab(list, table) {
		return {
			name: "Recent",
			emojis: list.map((emoji) => ({ emoji, name: table?.[emoji]?.name ?? emoji })),
		};
	}

	/** The catalog's groups, in the catalog's own order (Unicode's). */
	function ordered_groups(items) {
		const by = new Map();
		for (const item of items) {
			if (!item.group) continue;
			if (!by.has(item.group)) by.set(item.group, []);
			by.get(item.group).push(item);
		}
		return [...by].map(([name, emojis]) => ({ name, emojis }));
	}

	/** A pick: it is now the device's latest, and the caller's is the act. */
	function pick(emoji) {
		recents = remember(emoji);
		on_emoji_selected(emoji);
	}
</script>

<Modal {on_close} full>
	<div class="picker">
		<div class="bar" class:corner={editor_close}>
			<input
				bind:this={search_input}
				bind:value={filter}
				type="text"
				placeholder="Search emoji…"
				aria-label="Search emoji"
				autocomplete="off"
				autocapitalize="off"
				spellcheck="false" />
			{#if on_close && !editor_close}
				<button type="button" class="close" aria-label="Close" on:click={on_close}
					>×</button
				>
			{/if}
		</div>

		{#if !searching && tabs.length > 1}
			<nav class="tabs" aria-label="Emoji categories">
				{#each tabs as t (t.name)}
					<button
						type="button"
						title={t.name}
						aria-pressed={active?.name === t.name}
						class:active={active?.name === t.name}
						on:click={() => (tab = t.name)}>{t.name}</button
					>
				{/each}
			</nav>
		{/if}

		<div class="grid">
			{#each shown as { emoji, name } (emoji)}
				<button
					type="button"
					class="cell"
					title={name}
					aria-label={name}
					on:click={() => pick(emoji)}>{emoji}</button
				>
			{/each}
		</div>

		{#if searching && emoji_search && !rows.length}
			<p class="empty">No emoji found.</p>
		{/if}
	</div>
</Modal>

<style>
	.picker {
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
		height: 100%;
		min-height: 0;
	}
	/* A phone's own insets: the sheet *is* the screen there (`Modal`'s `full`,
	   which pads nothing), so the notch and the gesture bar are its edges. */
	@media (pointer: coarse) {
		.picker {
			padding: calc(env(safe-area-inset-top, 0px) + 0.6rem) 0.65rem
				calc(env(safe-area-inset-bottom, 0px) + 0.6rem) 0.65rem;
		}
	}

	.bar {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	/* **The corner the editor's X owns** (`editor_close`): the bar's own
	   content stops short of it, so neither the field nor anything else sits
	   under the X. The X is a square off the screen's own edge
	   (`--button-icon-size`), which is what fits here. */
	.bar.corner {
		padding-right: var(--button-icon-size);
	}
	.bar input {
		flex: 1;
		min-width: 0;
		margin: 0;
	}

	.tabs {
		display: flex;
		gap: 0.25rem;
		overflow-x: auto;
		padding-bottom: 0.3rem;
		scrollbar-width: thin;
	}
	.tabs button {
		flex: 0 0 auto;
		margin: 0;
		padding: 0.3rem 0.65rem;
		font-size: 0.8rem;
		white-space: nowrap;
		border: 1px solid transparent;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.tabs button:hover {
		color: var(--text-bright);
	}
	.tabs button.active {
		color: var(--text-bright);
		background: var(--selection);
		border-color: var(--selection);
	}

	/* Rows of the sheet's own numbers — a cell is the size a thumb needs and
	   nothing else draws it. */
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(2.75rem, 1fr));
		gap: 0.15rem;
		align-content: start;
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		scrollbar-width: thin;
	}
	.cell {
		aspect-ratio: 1;
		margin: 0;
		padding: 0;
		font-size: 1.6rem;
		line-height: 1;
		border: none;
		border-radius: 0.5rem;
		background: none;
		cursor: pointer;
	}
	.cell:hover,
	.cell:focus-visible {
		background: var(--selection, #8882);
	}

	.close {
		flex: 0 0 auto;
		margin: 0;
		padding: 0.2rem 0.6rem;
		font-size: 1.2rem;
		line-height: 1;
		border: 1px solid transparent;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.close:hover {
		color: var(--text-bright);
	}

	.empty {
		margin: 1rem 0;
		text-align: center;
		color: var(--text-muted);
	}
</style>
