<script>
	/**
	 * The composer — the act: the words, the voice, Speak.
	 *
	 * **The voice is a control, not a field.** It used to be a bare input the
	 * user had to know a roster id for, with the real picker a datalist; now it
	 * is a native `<select>` over the same vocabulary the roster answered
	 * (`speech.js::voice_options`: the roster by name, the stage's speakers, and
	 * the compatibility aliases with where they land), plus the chosen voice's
	 * own character line and an **audition** beside it, so "who am I about to
	 * speak as" is answered on the spot. A row in the Voices list is the other
	 * end of the same picker: it sets this select (`bind:voice`).
	 *
	 * The composer owns only its DOM: the text and the voice are bound up to
	 * the room, and Speak/Stop are the room's (`on_speak`/`on_stop`) because the
	 * answer they start is drawn beside this in the same column.
	 */
	import { character_of, speaker_of } from "./speech.js";

	/** The words to speak. */
	export let text = "";
	/** The chosen voice — a roster id, a speaker, or an alias. */
	export let voice = "";
	/** `voice_options`'s groups, the picker's whole vocabulary. */
	export let groups = [];
	/** The roster's rows, to read the chosen voice's character. */
	export let rows = [];
	export let busy = false;
	export let live = false;
	/** The audition in flight (an id) and its state (`""`, `"load"`, `"play"`). */
	export let preview_id = "";
	export let preview_state = "";
	export let on_speak = () => {};
	export let on_stop = () => {};
	export let on_audition = () => {};

	/** The picker's own label for one offered voice: the aliases show where
	 *  they land, and a roster row says whether it is the floor or yours. */
	function option_label(o) {
		if (o.kind === "alias") return `${o.name} → ${o.maps_to}`;
		if (o.kind === "builtin") return `${o.name} (${o.value}) · built-in`;
		if (o.kind === "user") return `${o.name} (${o.value}) · yours`;
		return o.value;
	}

	$: chosen = rows.find((r) => r.id === voice) ?? null;
	$: character = chosen ? character_of(chosen) : "";
	$: lands_on = speaker_of(voice);
</script>

<form class="composer" data-play="composer" on:submit|preventDefault={on_speak}>
	<label class="text">
		<textarea
			bind:value={text}
			rows="3"
			placeholder="The words to speak"
			aria-label="The words to speak"
		></textarea>
	</label>

	<div class="voice">
		<label class="who">
			<select bind:value={voice} data-play="voice" aria-label="Voice">
				{#each groups as g}
					<optgroup label={g.label}>
						{#each g.options as o}
							<option value={o.value}>{option_label(o)}</option>
						{/each}
					</optgroup>
				{/each}
			</select>
		</label>
		<button
			class="audition"
			type="button"
			data-play="audition"
			disabled={!voice}
			on:click={() => on_audition(voice)}
			title={preview_id === voice && preview_state
				? "stop this audition"
				: "audition this voice — it does not touch your prompt"}
			aria-label={preview_id === voice && preview_state
				? `stop the audition of ${voice}`
				: `audition ${voice}`}
		>
			{preview_id === voice && preview_state ? (preview_state === "load" ? "…" : "■") : "▶"}
		</button>
		<span class="character" data-play="character">
			{#if chosen}{chosen.name || chosen.id}{:else if lands_on}speaks as {lands_on}{:else}{voice}{/if}
			{#if character}<span class="quiet">· {character}</span>{/if}
		</span>
	</div>

	<div class="act">
		<button class="go" type="submit" data-play="speak" disabled={busy}>Speak</button>
		{#if busy || live}
			<button type="button" on:click={on_stop}>Stop</button>
		{/if}
		{#if busy}<span class="quiet">working…</span>{/if}
	</div>
</form>

<style>
	.composer {
		display: flex;
		flex-direction: column;
		gap: var(--gap, 0.6em);
	}
	.text textarea {
		display: block;
		width: 100%;
		box-sizing: border-box;
		resize: vertical;
		font: inherit;
	}
	/* The voice is one line: the picker, the audition, and who that is. */
	.voice {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.4em 0.5em;
	}
	.who {
		min-width: 0;
	}
	.who select {
		display: block;
		width: 100%;
		font: inherit;
	}
	.audition {
		flex: 0 0 auto;
		width: 2em;
		height: 2em;
		display: grid;
		place-items: center;
		padding: 0;
		border-radius: 50%;
	}
	.character {
		grid-column: 1 / -1;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.8;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.act {
		display: flex;
		align-items: center;
		gap: 0.6em;
	}
	.act .go {
		font-weight: 600;
	}
	/* A control under a finger gets a real target; the audition is the one
	   button here water.css leaves small. */
	@media (pointer: coarse) {
		.audition {
			width: 2.6em;
			height: 2.6em;
		}
	}
	/* water.css's 6px button margin would push the ▶ above the picker it
	   belongs to; this lays out with flex and grid, so margins are the layout's. */
	button {
		margin: 0;
	}
	.quiet {
		opacity: 0.7;
	}
</style>
