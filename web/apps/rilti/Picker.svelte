<script>
	/**
	 * **The picker — *which list?*** (`docs/ui/rilti.md` §3.8): one question,
	 * one list of the family's lists, one tick each, and one field for a list
	 * that does not exist yet. It is the second *step* of a row's `⋯`, not a
	 * second surface: `Menu.svelte` draws it in the sheet on a hand and inside
	 * the house's `Modal` at a desk (a menu cannot nest a second decision,
	 * `docs/ui/chrome.md` §The ladder).
	 *
	 * **One press is one `Change`** (`lists.js`): the whole `tracks` array with
	 * the subject's ids appended (`playlists.js::pushed`), or — the tick was
	 * already filled — with them taken off (`pulled`). Nothing is presented as
	 * saved before the fold answers (`lists.js::save` reloads it), and a
	 * refusal stays in this surface with the box's reason.
	 *
	 * The owner's two named gaps are both here: *can't make my own named empty
	 * playlist* (§C4 — *New list…*) and *can't add a track to a playlist* (§C3
	 * — the rows). The tick is a drawn path (`TICK`), because a `✓` is a glyph
	 * the reader's font owns (`@comps/marks.js`'s header).
	 */
	import { tick } from "svelte";
	import { CROSS, PLUS, TICK } from "@comps/marks.js";
	import { carries, facts_of } from "./playlists.js";
	import { ON_IT, picker_said } from "./menu.js";

	/** what the press is about (`menu.js::track_subject` / `album_subject`) */
	export let subject;
	/** the page's playlist store (`lists.js`): the fold and its acts */
	export let store;
	/** the shelf's rows — what a list's stored ids are resolved against, so a
	 *  row can say how long the list it names runs (`docs/ui/rilti.md` §3.8's
	 *  `alice · 9 tracks · 34 min`) */
	export let rows = [];
	/** *Done* — the surface closes where it was opened */
	export let on_close = () => {};

	/** is the name field open? The design's empty family opens it already. */
	let naming = false;
	/** …once, so a family the fold answers late does not reopen a field a hand
	 *  closed (`$store.lists` arrives after the read, not at mount). It opens
	 *  **with the caret in it** (`§3.8`): a field the screen opened is a field the
	 *  screen focuses, or a hand has to find it. */
	let offered = false;
	$: if (!$store.lists.length && !offered) {
		offered = true;
		open_field();
	}
	let name = "";
	let field = null;
	/** the surface's own box — where the focus lands after a create */
	let pick = null;

	async function open_field() {
		naming = true;
		await tick();
		field?.focus();
	}

	/** The write a row's press is: add the subject's tracks, or take them off
	 *  when the list already carries every one of them (the tick is a toggle). */
	const press = (list) =>
		carries(list.tracks, subject.ids) ? store.take(list, subject.ids) : store.add(list, subject.ids);

	/** *New list…* — Enter is the press, a blank name is not (`new_list` returns
	 *  `null` for one, and the box would refuse it anyway). **The new list holds
	 *  the subject's tracks** (`docs/ui/rilti.md` §2.2 #16 — the sheet's own
	 *  sentence is *Name one and this track starts it*), so its tick is already
	 *  filled when the fold answers. */
	async function make() {
		if (!name.trim()) return;
		const made = await store.create(name, subject.ids);
		if (!made) return;
		name = "";
		naming = false;
		/* **the new list's row takes the focus** (audit row 14): the field is
		   destroyed on submit, and the thing the press made is the row the fold
		   answers — its first row, because the fold is the newest version first. */
		await tick();
		pick?.querySelector(".rows .row")?.focus();
	}

	/** Escape in the field closes the field, and only the field (§3.8): the
	 *  surface's own Escape (one step back) is the Menu's. `preventDefault` too —
	 *  on the desk the picker sits in a native modal `<dialog>`, and its `cancel`
	 *  (the house's close road) is not stopped by `stopPropagation`. A name
	 *  already typed is kept, as the page's own new-list field keeps it: leaving
	 *  is not discarding (audit row 19). */
	function field_esc(e) {
		if (e.key !== "Escape") return;
		e.stopPropagation();
		e.preventDefault();
		naming = false;
	}

	/** A refusal, in the words §5.3 gives it: the surface where the press
	 *  was, never a silent tick. **Only a write is called a write** (audit row
	 *  16d): `$store.said` is also the fold's read reason. */
	$: refused = $store.said
		? $store.write
			? `The box didn't take that — ${String($store.said).replace(/\.\s*$/, "")}. Try again.`
			: `${String($store.said).replace(/\.\s*$/, "")}.`
		: "";
</script>

<div class="pick" bind:this={pick}>
	<p class="head">{picker_said(subject)}</p>

	{#if $store.lists.length}
		<ul class="rows">
			{#each $store.lists as list (list.id)}
				{@const on = carries(list.tracks, subject.ids)}
				<li>
					<button
						class="row"
						class:on
						aria-pressed={on}
						on:click={() => press(list)}
						title={`${on ? "Take it off" : "Put it on"} “${list.name}”`}
					>
						<span class="tick" aria-hidden="true">
							{#if on}
								<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"
									><path d={TICK} /></svg
								>
							{/if}
						</span>
						<span class="name">{list.name}</span>
						<span class="facts">
							{facts_of(list, rows)}{#if on}<span class="here"> · {ON_IT}</span>{/if}
						</span>
					</button>
				</li>
			{/each}
		</ul>
	{:else}
		<!-- The empty family, with the field already open (`§3.8`): the one
		     place the app says how a list is made when there is none to press. -->
		<p class="empty">
			No lists yet. Name one and {subject.kind === "album" ? "these tracks start" : "this track starts"} it.
		</p>
	{/if}

	{#if naming}
		<form class="new" on:submit|preventDefault={make}>
			<input
				bind:this={field}
				bind:value={name}
				on:keydown={field_esc}
				type="text"
				placeholder="Name this list"
				aria-label="Name this list"
			/>
			<span class="hint">Enter to make it</span>
			{#if $store.lists.length}
				<button type="button" class="shut" on:click={() => (naming = false)} aria-label="Cancel the new list" title="Cancel the new list">
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={CROSS} /></svg>
				</button>
			{/if}
		</form>
	{:else}
		<button class="new-row" on:click={open_field}>
			<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={PLUS} /></svg>
			<span>New list…</span>
		</button>
	{/if}

	{#if refused}
		<p class="said bad">{refused}</p>
	{/if}

	<div class="foot">
		<button class="done" on:click={on_close}>Done</button>
	</div>
</div>

<style>
	/* ── the picker's one question ───────────────────────────────────────── */

	.pick {
		display: flex;
		flex-direction: column;
		gap: 0.5em;
		min-width: 0;
	}
	.head {
		margin: 0;
		color: var(--text-main);
		font-size: 0.95em;
		font-weight: 600;
		line-height: 1.3;
	}
	.rows {
		margin: 0;
		padding: 0;
		list-style: none;
		max-height: min(52vh, 26em);
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	/* A row is the whole press: the tick, the name and its facts (`§3.8`'s
	   `tick, name, facts`), 44px tall so a thumb finds it and a desk's mouse
	   does not have to aim. */
	.row {
		display: grid;
		grid-template-columns: 1.5em minmax(0, 1fr);
		grid-template-areas:
			"tick name"
			"tick facts";
		align-items: center;
		gap: 0 0.55em;
		box-sizing: border-box;
		width: 100%;
		min-height: 2.6rem;
		padding: 0.35em 0.5em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.row:hover {
		background: color-mix(in srgb, var(--text-muted) 9%, transparent);
	}
	.row:active {
		background: color-mix(in srgb, var(--text-muted) 16%, transparent);
	}
	.tick {
		grid-area: tick;
		display: grid;
		place-items: center;
		width: 1.4em;
		height: 1.4em;
		border-radius: 4px;
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--text-muted) 45%, transparent);
		color: var(--serration);
	}
	.tick svg {
		width: 0.95em;
		height: 0.95em;
	}
	.row.on .tick {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--serration) 65%, transparent);
		background: color-mix(in srgb, var(--serration) 12%, transparent);
	}
	.name {
		grid-area: name;
		overflow: hidden;
		color: var(--text-bright);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.facts {
		grid-area: facts;
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.8em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.here {
		color: var(--serration);
	}
	.empty {
		margin: 0;
		padding: 0.2em 0.5em;
		color: var(--text-muted);
		font-size: 0.92em;
		line-height: 1.35;
	}

	/* ── a list that is not there yet ────────────────────────────────────── */

	.new {
		display: flex;
		align-items: center;
		gap: 0.5em;
		box-sizing: border-box;
		min-height: 2.6rem;
		padding: 0.2em 0.5em;
		border-radius: 8px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.new input {
		flex: 1;
		min-width: 0;
		padding: 0.35em 0.2em;
		border: 0;
		background: none;
		color: var(--text-bright);
		font: inherit;
	}
	.new input:focus {
		outline: none;
	}
	.new input::placeholder {
		color: var(--text-muted);
	}
	.hint {
		flex: none;
		color: var(--text-muted);
		font-size: 0.72em;
	}
	.shut {
		display: grid;
		place-items: center;
		flex: none;
		width: 2.6rem;
		height: 2.6rem;
		margin-right: -0.5em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.shut svg {
		width: 0.85em;
		height: 0.85em;
	}
	.shut:hover {
		color: var(--text-bright);
	}
	.new-row {
		display: flex;
		align-items: center;
		gap: 0.5em;
		min-height: 2.6rem;
		padding: 0.3em 0.5em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: var(--text-main);
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.new-row:hover {
		background: color-mix(in srgb, var(--text-muted) 9%, transparent);
	}
	.new-row svg {
		width: 1em;
		height: 1em;
		flex: none;
	}

	/* ── the foot ───────────────────────────────────────────────────────── */

	.said {
		margin: 0;
		padding: 0 0.5em;
		font-size: 0.86em;
	}
	.said.bad {
		color: var(--tone-bad, var(--text-main));
	}
	.foot {
		display: flex;
		justify-content: flex-end;
		margin-top: 0.2em;
	}
	.done {
		min-height: 2.6rem;
		min-width: 5em;
		padding: 0.4em 1em;
		border: 1px solid var(--border);
		border-radius: 999px;
		background: var(--background-alt);
		color: var(--text-bright);
		font: inherit;
		font-size: 0.95em;
		cursor: pointer;
	}
	.done:hover {
		background: color-mix(in srgb, var(--text-muted) 14%, var(--background-alt));
	}
	.done:active {
		background: color-mix(in srgb, var(--text-muted) 22%, var(--background-alt));
		transform: scale(0.97);
	}
</style>
