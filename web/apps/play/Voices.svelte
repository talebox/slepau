<script>
	/**
	 * The roster: the search box and the facet chips the server filters by, the
	 * page it answers (`VoiceRow.svelte` each), and the row in hand opened as
	 * its profile (`Profile.svelte`).
	 *
	 * **The list is the picker, and the server is the filter.** A thousand
	 * built-in voices is past what a page can hold, so nothing here filters a
	 * fetched sheet: the search box debounces into the server's own `q`, the
	 * facet chips into its `gender`/`age`/`accent`/`language_code`/
	 * `voice_type`/`category`, and the list renders the page that comes back
	 * (`on_search` is the room's fetch). A row's name sets the composer's voice
	 * (`on_pick`, the room's own write) and opens the row's profile — the two
	 * things a row is for — so there is no second road into the voice, and the
	 * audition lives at each row's end. Everything else here is the list's own:
	 * the query, the opened profile, the fetch-by-id and the delete. It asks the
	 * room for a refresh when it tombstones one; it never touches the answer.
	 */
	import { onDestroy } from "svelte";
	import { refusal_of, ROSTER_FILTERS, voice_url } from "./speech.js";
	import Refusal from "./Refusal.svelte";
	import Profile from "./Profile.svelte";
	import VoiceRow from "./VoiceRow.svelte";

	export let base = "";
	/** The page the server answered. */
	export let rows = [];
	/** How many voices match the current query, the server's own count. */
	export let total = 0;
	/** The server's facet controls: `{ field: [{ value, count }] }`. */
	export let facets = {};
	/** The room's line about the roster call: "" when it answered. */
	export let roster_note = "";
	/** The room's own page filter: what the server was last asked for. The
	 *  controls are seeded from it, so a tab switch (which rebuilds this
	 *  component) shows the box the page answers, not a blank one. */
	export let filter = {};
	/** The composer's chosen voice; a row's name sets it. */
	export let voice = "";
	export let preview_id = "";
	export let preview_state = "";
	export let preview_error = null;
	export let on_preview = () => {};
	/** A row was opened: it is the composer's voice from now on. */
	export let on_pick = () => {};
	/** The query or a facet changed: ask the server again. */
	export let on_search = () => {};
	/** Ask the room to ask the stage again (after a tombstone). */
	export let on_changed = async () => {};

	let q = filter?.q ?? "";
	/** The facet chips that are on, one value per field. */
	let filters = Object.fromEntries(ROSTER_FILTERS.map((k) => [k, filter?.[k] ?? ""]));
	let timer = null;
	let profile = null;
	let profile_from = "";
	let profile_note = "";
	let act_error = null;
	let lib_note = "";
	let tombstone = null;
	let fetch_id = "";

	/** The controls' state as the server wants it: the box and every chip on. */
	function current() {
		const out = { q };
		for (const [field, value] of Object.entries(filters)) if (value) out[field] = value;
		return out;
	}

	/** **No round trip inside the feel loop.** The box answers in the same
	 *  frame; the ask rides a debounce behind it (docs/room.md's rule). */
	function search_soon() {
		clearTimeout(timer);
		timer = setTimeout(() => on_search(current()), 250);
	}
	/** **The debounce dies with the panel** (`:73`): a tab switch is the roster's
	 *  own unmount, and a query typed in the last 250 ms used to reach the room's
	 *  `on_search` after the panel that asked was gone. */
	onDestroy(() => clearTimeout(timer));

	function toggle(field, value) {
		filters = { ...filters, [field]: filters[field] === value ? "" : value };
		search_soon();
	}

	/** A refusal body is JSON when it can be, plain text otherwise. */
	async function read_json(res) {
		const raw = await res.text();
		try {
			return JSON.parse(raw);
		} catch {
			return raw;
		}
	}

	/** The row in hand: it is the composer's voice from now on, and its
	 *  profile is open — no request, the list already carries the record. */
	function show_row(row) {
		on_pick(row);
		profile = row;
		profile_from = "from the list — no request";
		profile_note = "";
	}

	/** One profile by id, `GET /v1/audio/voices/{id}` — the case the list
	 *  cannot answer: an id it omits, a **tombstone**, still answered with
	 *  `deleted_at` set rather than a 404. */
	async function fetch_voice() {
		profile = null;
		profile_from = "";
		profile_note = "";
		act_error = null;
		try {
			const res = await fetch(voice_url(base, fetch_id.trim()));
			if (!res.ok) {
				act_error = refusal_of(res.status, await read_json(res));
				return;
			}
			profile = await res.json();
			profile_from = "answered by id";
			if (profile.deleted_at) profile_note = "a tombstone — deleted, and still answered";
		} catch (e) {
			act_error = {
				status: 0,
				code: "unreachable",
				message: `${voice_url(base, fetch_id)} — ${e?.message ?? e}`,
			};
		}
	}

	/** Delete one voice: a tombstone, not an unlink — its audio and record stay
	 *  on disk, its id stays reserved, and a built-in answers `403
	 *  voice_is_builtin` (the floor, shown as itself). */
	async function delete_voice(id) {
		tombstone = null;
		lib_note = "";
		act_error = null;
		try {
			const res = await fetch(voice_url(base, id), { method: "DELETE" });
			if (!res.ok) {
				act_error = refusal_of(res.status, await read_json(res));
				return;
			}
			tombstone = await res.json();
			lib_note = `${id} is tombstoned — gone from the list, still answered by id`;
			if (profile?.id === id) profile = null;
			await on_changed();
		} catch (e) {
			act_error = {
				status: 0,
				code: "unreachable",
				message: `${voice_url(base, id)} — ${e?.message ?? e}`,
			};
		}
	}
</script>

<section class="voices" data-play="voices">
	<label class="find">
		<input
			bind:value={q}
			on:input={search_soon}
			spellcheck="false"
			aria-label="Search the roster"
			placeholder="search id, name, kind, or a character"
		/>
	</label>

	{#if Object.keys(facets).length}
		<div class="facets" data-play="facets">
			{#each Object.entries(facets) as [field, values] (field)}
				<div class="facet" data-facet={field}>
					<span class="flabel">{field}</span>
					{#each values as v (v.value)}
						<button
							class="chip"
							class:on={filters[field] === v.value}
							on:click={() => toggle(field, v.value)}
							title={v.count != null ? `${v.count} match this` : "filter by this"}
						>
							{v.value}{#if v.count != null}<span class="n">{v.count}</span>{/if}
						</button>
					{/each}
				</div>
			{/each}
		</div>
	{/if}

	{#if roster_note}<p class="bad" data-play="roster-note">{roster_note}</p>{/if}
	<p class="count quiet" data-play="count">
		{total}
		{total === 1 ? "voice" : "voices"}
		{#if rows.length < total}— showing {rows.length}{/if}
	</p>

	{#if rows.length}
		<ul class="rows">
			{#each rows as r (r.id)}
				<VoiceRow
					row={r}
					picked={r.id === voice}
					audition={preview_id === r.id ? preview_state : ""}
					on_pick={show_row}
					on_preview={on_preview}
					on_delete={delete_voice}
				/>
			{/each}
		</ul>
	{:else}
		<p class="quiet">No voice matches.</p>
	{/if}

	{#if preview_error}<Refusal error={preview_error} label="audition" />{/if}
	{#if act_error}<Refusal error={act_error} />{/if}

	{#if profile}
		<Profile {profile} from={profile_from} note={profile_note} />
	{/if}

	{#if lib_note}<p class="quiet">{lib_note}</p>{/if}
	{#if tombstone}
		<p class="quiet">
			<code>{tombstone.object}</code>: {tombstone.id} deleted —
			<code>deleted_at: {tombstone.deleted_at}</code>. The audio and the record
			stay on disk; the id stays reserved.
		</p>
	{/if}

	<details class="about">
		<summary>the list, and the one profile it cannot answer</summary>
		<p class="quiet">
			A <b>built-in</b> is the product's floor and is not deletable; yours
			tombstones here — gone from the list, still answered by id. Open a row
			for its profile straight from the row; a row's ▶ auditions its reference
			clip without touching your prompt.
		</p>
		<p class="quiet">
			The list is a page, not the whole roster: the search box and the facet
			chips are the server's own filter, so a query narrows a thousand voices
			without the page ever holding them. Every row on it is already in hand,
			so opening one asks nothing; this fetches the case the list omits — an
			id it no longer shows, a tombstone still answered with
			<code>deleted_at</code> set rather than a 404.
		</p>
		<div class="row">
			<input bind:value={fetch_id} spellcheck="false" placeholder="an id the list omits" />
			<button on:click={fetch_voice} disabled={!fetch_id.trim()}>Fetch</button>
		</div>
	</details>
</section>

<style>
	.voices {
		display: flex;
		flex-direction: column;
		gap: 0.4em;
	}
	.find input {
		display: block;
		width: 100%;
		box-sizing: border-box;
		font: inherit;
	}
	.facets {
		display: flex;
		flex-direction: column;
		gap: 0.3em;
	}
	.facet {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.3em;
	}
	.flabel {
		font-size: var(--t-xs, 0.75em);
		opacity: 0.6;
	}
	.chip {
		display: inline-flex;
		align-items: baseline;
		gap: 0.3em;
		padding: 0.1em 0.5em;
		border: 1px solid var(--line, var(--border));
		border-radius: 999px;
		font-size: var(--t-xs, 0.75em);
		background: none;
		cursor: pointer;
	}
	.chip.on {
		border-color: var(--links, #2b6);
		box-shadow: inset 0 0 0 1px var(--links, #2b6);
	}
	.chip .n {
		opacity: 0.6;
	}
	.count {
		margin: 0;
	}
	ul.rows {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row {
		display: flex;
		gap: 0.5em;
		align-items: flex-end;
		margin-top: 0.4em;
	}
	.row input {
		flex: 1 1 auto;
		min-width: 0;
		font: inherit;
	}
	.about {
		margin-top: 0.5em;
	}
	.about summary {
		cursor: pointer;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.8;
	}
	.quiet {
		opacity: 0.7;
	}
	button {
		margin: 0;
	}
	.bad {
		color: var(--tone-bad, #b00);
	}
</style>
