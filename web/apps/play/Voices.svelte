<script>
	/**
	 * The roster: a search over the identity and the character, a bounded list
	 * of one-line rows (`VoiceRow.svelte`), and the row in hand opened as its
	 * profile (`Profile.svelte`).
	 *
	 * **The list is the picker.** A row's name sets the composer's voice (bound
	 * up) and opens the row's profile — the two things a row is for — so there
	 * is no second road into the voice, and the audition lives at each row's
	 * end. Everything here is the list's own: the query, the opened profile,
	 * the fetch-by-id and the delete. It asks the room for the rows and for a
	 * refresh when it tombstones one; it never touches the answer.
	 */
	import { refusal_of, roster_search, voice_url } from "./speech.js";
	import Refusal from "./Refusal.svelte";
	import Profile from "./Profile.svelte";
	import VoiceRow from "./VoiceRow.svelte";

	export let base = "";
	/** Every row the roster answered. */
	export let rows = [];
	/** The room's line about the roster call: "" when it answered. */
	export let roster_note = "";
	/** The composer's chosen voice; a row's name sets it. */
	export let voice = "";
	export let preview_id = "";
	export let preview_state = "";
	export let preview_error = null;
	export let on_preview = () => {};
	/** Ask the room to ask the stage again (after a tombstone). */
	export let on_changed = async () => {};

	let q = "";
	let profile = null;
	let profile_from = "";
	let profile_note = "";
	let act_error = null;
	let lib_note = "";
	let tombstone = null;
	let fetch_id = "";

	$: roster = roster_search(rows, q, 40);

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
		voice = row.id;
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
			spellcheck="false"
			aria-label="Search the roster"
			placeholder="id, name, kind — or a character: language, gender, age, accent, tone"
		/>
	</label>

	{#if roster_note}<p class="bad" data-play="roster-note">{roster_note}</p>{/if}
	<p class="count quiet" data-play="count">
		{roster.total}
		{roster.total === 1 ? "voice" : "voices"}
		{#if roster.rows.length < roster.total}— showing {roster.rows.length}{/if}
	</p>

	{#if roster.rows.length}
		<ul class="rows">
			{#each roster.rows as r (r.id)}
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
			for its profile straight from the row; a row's ▶ auditions it without
			touching your prompt.
		</p>
		<p class="quiet">
			Every row this list carries is already in hand, so opening one asks the
			server nothing. This fetches the case the list omits — an id it no
			longer shows, a tombstone still answered with <code>deleted_at</code>
			set rather than a 404.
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
	.bad {
		color: var(--tone-bad, #b00);
	}
</style>
