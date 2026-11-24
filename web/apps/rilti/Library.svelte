<script>
	/**
	 * **The library sheet** — `＋ Add tracks` on a list (`docs/ui/rilti.md`
	 * §3.8b): every record the shelf holds, the ones already on the list ticked
	 * and settled, the ones chosen ticked and ready, and one press that writes
	 * them all.
	 *
	 * **The search is `search.js`'s** (§3.8b, §7 C19): *Find a track* filters
	 * the shelf in place — the same rule the artists' root's field uses, so a
	 * query means the same thing in both fields — and the groups' album lines
	 * are the albums that still have a record under them. A record already on
	 * the list stays ticked and disabled wherever it is drawn.
	 *
	 * **A record already on the list cannot be unticked here** (§3.8b): taking
	 * one off is the list's row menu, where the ✕ means something. The tick is
	 * drawn (`@comps/marks.js::TICK`, a `✓` is a glyph the reader's font owns)
	 * and the row is disabled, not hidden.
	 *
	 * A refusal stays in the surface, in §5.3's words, and the sheet does not
	 * close: nothing is lost on a refusal.
	 *
	 * `screens.test.js` pins the surface ("＋ Add tracks acts: the library sheet
	 * writes one change"), and `lists.js::add` is the one `Change` it writes.
	 */
	import Modal from "@comps/Modal.svelte";
	import { CROSS, SEARCH, TICK } from "@comps/marks.js";
	import { duration_pretty } from "@utils/media";
	import { count_said } from "./drill.js";
	import { grouped_of, is_query, search_of, shelf_order, shelf_tracks } from "./search.js";

	/** the list the records are going onto */
	export let list;
	/** the shelf's albums — their tracks and their order (the sheet's rows) */
	export let albums = [];
	/** the page's playlist store (`lists.js`) */
	export let store;
	/** the surface closed where it was opened */
	export let on_close = () => {};

	/** **the field's words** (C19): the sheet's own search, matched in place */
	let query = "";
	/** **the shelf, flat** — the sheet's unfiltered list, in its own order */
	$: shelf = shelf_tracks(albums);
	/** the albums' groups the query left — the whole shelf when it is empty.
	 *  **The wide match is this sheet's** (§3.2b, §3.8b): a track picker wants
	 *  an album's records when a person types the album's name; the artists'
	 *  root's *Tracks* group does not, so `records_by_album` is asked here and
	 *  nowhere else. */
	$: groups = grouped_of(
		is_query(query) ? search_of(albums, query, { records_by_album: true }).tracks : shelf,
	);

	/** the ids chosen in this surface — the list's own ids are its state, and
	 *  the press says the count, never a second tick */
	let picked = [];
	const on_it = (id) => list.tracks.includes(id);
	const picked_up = (id) => picked.includes(id);
	const toggle = (id) => {
		if (on_it(id)) return;
		picked = picked_up(id) ? picked.filter((one) => one !== id) : [...picked, id];
	};
	/** **is every record the library holds already on this list?** — §6's state,
	 *  said in one line instead of a screen of disabled ticks. */
	$: every_on = shelf.length > 0 && shelf.every(({ track }) => (list.tracks ?? []).includes(track.id));
	/** *Add 3 tracks* — the count is the press's own word; nothing picked is
	 *  `Pick something`, and the press waits (§5.1). */
	const press_said = (n) => (n ? `Add ${count_said(n)}` : "Pick something");

	async function add() {
		if (!picked.length) return;
		/* **the library's order, not the tick order** (§3.8b): a hand that ticks
		   the third row before the first still writes the list in the shelf's own
		   order. */
		const saved = await store.add(list, shelf_order(picked, albums));
		if (saved) on_close();
	}

	/** **Escape clears the query, and only the query** (`docs/ui/rilti.md` §3.8b,
	 *  §5.3; audit row 7): the picker's name field already keeps its Escape, and
	 *  this field is the other half of C19. With words in it the press empties
	 *  the field (the ticks stay); with none it goes through to the surface, and
	 *  Escape closes the sheet. */
	function find_esc(e) {
		if (e.key !== "Escape" || !query) return;
		e.stopPropagation();
		e.preventDefault();
		query = "";
	}

	/** A refusal, in the words §5.3 gives it (`Picker.svelte`'s rule). **Only a
	 *  write may be called a write** (audit row 16d): `$store.said` is also the
	 *  fold's read reason, and *The box didn't take that* over a failed read is
	 *  a sentence about a press nobody made. */
	$: refused = $store.said
		? $store.write
			? `The box didn't take that — ${String($store.said).replace(/\.\s*$/, "")}. Try again.`
			: `${String($store.said).replace(/\.\s*$/, "")}.`
		: "";
</script>

<Modal full label={`Add tracks to “${list.name}”`} on_close={on_close}>
	<div class="library">
		<div class="head">
			<p class="title">Add tracks to “{list.name}”</p>
			<button class="shut" on:click={on_close} aria-label="Close" title="Close">
				<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={CROSS} /></svg>
			</button>
		</div>
		<!-- **Find a track** (§3.8b, §7 C19): the same rule as the library's own
		     field (`search.js`), filtering the shelf in place — a group's line is
		     drawn only over the albums its query still has records in. -->
		<div class="find">
			<svg
				class="lens-mark"
				viewBox="0 0 16 16"
				fill="none"
				stroke="currentColor"
				stroke-width="1.6"
				stroke-linecap="round"
				aria-hidden="true"><path d={SEARCH} /></svg
			>
			<input
				class="query"
				type="search"
				bind:value={query}
				placeholder="Find a track"
				aria-label="Find a track"
				on:keydown={find_esc}
				enterkeyhint="search"
				autocomplete="off"
			/>
			{#if query}
				<button
					class="clear"
					on:click={() => (query = "")}
					aria-label="Clear the search"
					title="Clear the search"
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={CROSS} /></svg
					>
				</button>
			{/if}
		</div>
		<ul class="rows">
			{#each groups as group (group.album.key)}
				<!-- §3.8b's group line: the album's name, quiet, over its records -->
				<li class="group" aria-hidden="true">{group.album.title}</li>
				{#each group.tracks as track (track.id)}
					<li>
						<button
							class="row"
							class:on={on_it(track.id)}
							class:picked={picked_up(track.id)}
							disabled={on_it(track.id)}
							aria-pressed={picked_up(track.id)}
							on:click={() => toggle(track.id)}
							title={on_it(track.id)
								? "Already on this list. Take it off on the list's page."
								: `Put “${track.title}” on “${list.name}”`}
						>
							<span class="tick" aria-hidden="true">
								{#if on_it(track.id) || picked_up(track.id)}
									<svg
										viewBox="0 0 16 16"
										fill="none"
										stroke="currentColor"
										stroke-width="2"
										stroke-linecap="round"
										stroke-linejoin="round"><path d={TICK} /></svg
									>
								{/if}
							</span>
							<span class="name">{track.title}</span>
							<span class="time">{duration_pretty(track.duration) ?? ""}</span>
						</button>
					</li>
				{/each}
			{/each}
		</ul>
		{#if is_query(query) && !groups.length}
			<p class="said">Nothing matches “{query}”.</p>
		{:else if !groups.length}
			<!-- **§6's *nothing here*, in the sheet C19 built** (audit row 13): a
			     library with no audio was a blank list and a disabled pill. -->
			<p class="said">Nothing to add — the library has no music in it yet.</p>
		{:else if every_on}
			<!-- …and a sheet where every record is already on the list was all
			     ticks and the same disabled pill: the state in words (§6). -->
			<p class="said">Every record here is already on this list.</p>
		{/if}
		{#if refused}
			<p class="said bad">{refused}</p>
		{/if}
		<div class="foot">
			<button class="cancel" on:click={on_close}>Cancel</button>
			<button class="add" disabled={!picked.length} on:click={add}>{press_said(picked.length)}</button>
		</div>
	</div>
</Modal>

<style>
	/* ── the sheet's body: a head, the shelf's rows, and the one press ───── */

	.library {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		min-width: 0;
	}
	.head {
		display: flex;
		align-items: center;
		gap: 0.6em;
	}
	/* **Find a track** (§3.8b, §7 C19): the library's own field, at the sheet's
	   width — a 44px pill, the mark and the clear press inside it. */
	.find {
		display: flex;
		align-items: center;
		gap: 0.55em;
		box-sizing: border-box;
		width: 100%;
		min-height: 2.6rem;
		padding: 0 0.55em 0 0.75em;
		border-radius: 999px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.find .lens-mark {
		flex: none;
		width: 1em;
		height: 1em;
		color: var(--text-muted);
	}
	.find .query {
		flex: 1;
		min-width: 0;
		padding: 0.45em 0;
		border: 0;
		background: none;
		color: var(--text-bright);
		font: inherit;
	}
	.find .query:focus {
		outline: none;
	}
	.find .query::placeholder {
		color: var(--text-muted);
	}
	.find .query::-webkit-search-cancel-button {
		display: none;
	}
	.clear {
		display: grid;
		place-items: center;
		flex: none;
		width: 2.6rem;
		height: 2.6rem;
		margin-right: -0.25em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.clear svg {
		width: 0.85em;
		height: 0.85em;
	}
	.clear:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.clear:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
	}
	.title {
		flex: 1;
		min-width: 0;
		margin: 0;
		overflow: hidden;
		color: var(--text-bright);
		font-size: 1.02em;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.shut {
		display: grid;
		place-items: center;
		flex: none;
		width: 2.6rem;
		height: 2.6rem;
		margin-right: -0.6em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.shut svg {
		width: 0.9em;
		height: 0.9em;
	}
	.shut:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.rows {
		margin: 0;
		padding: 0;
		max-height: min(56vh, 30em);
		overflow-y: auto;
		overscroll-behavior: contain;
		list-style: none;
	}
	/* the group line: the album's own name over its records (§3.8b) */
	.group {
		padding: 0.6em 0.5em 0.15em;
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.8em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.group:first-child {
		padding-top: 0.1em;
	}
	.row {
		display: grid;
		grid-template-columns: 1.5em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.55em;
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
	.row:hover:not(:disabled) {
		background: color-mix(in srgb, var(--text-muted) 9%, transparent);
	}
	.row:active:not(:disabled) {
		background: color-mix(in srgb, var(--text-muted) 16%, transparent);
	}
	.row:disabled {
		cursor: default;
	}
	.tick {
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
	.row.picked .tick {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--serration) 65%, transparent);
	}
	.row.on .name {
		color: var(--text-muted);
	}
	.name {
		overflow: hidden;
		color: var(--text-bright);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.time {
		color: var(--text-muted);
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
	}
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
		align-items: center;
		justify-content: space-between;
		gap: 0.6em;
		margin-top: 0.2em;
	}
	.foot button {
		min-height: 2.6rem;
		padding: 0.4em 1em;
		border-radius: 999px;
		font: inherit;
		font-size: 0.95em;
		cursor: pointer;
	}
	.cancel {
		border: 1px solid transparent;
		background: none;
		color: var(--text-muted);
	}
	.cancel:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 10%, transparent);
	}
	.add {
		border: 1px solid var(--border);
		background: var(--background-alt);
		color: var(--text-bright);
	}
	.add:hover:not(:disabled) {
		background: color-mix(in srgb, var(--text-muted) 14%, var(--background-alt));
	}
	.add:disabled {
		opacity: 0.45;
		cursor: default;
	}
</style>
