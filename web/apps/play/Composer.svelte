<script>
	/**
	 * The composer — the act: the words, the voice, Speak.
	 *
	 * **The voice is named, not listed.** A thousand built-in voices is not a
	 * `<select>`: the roster list (`Voices.svelte`) *is* the picker, and this
	 * is the quiet control that says who is about to speak — the chosen
	 * voice's name and its character (`speech.js::character_of`), with the ▶
	 * beside it to audition the clip. Clicking the name takes you to the list,
	 * which is where you change it (`on_choose` is the room's tab).
	 *
	 * The composer owns only its DOM: the text and the voice are bound up to
	 * the room, and Speak/Stop are the room's (`on_speak`/`on_stop`) because
	 * the answer they start is drawn beside this in the same column.
	 */
	import { character_of } from "./speech.js";

	/** The words to speak. */
	export let text = "";
	/** The chosen voice — a roster id. */
	export let voice = "";
	/** The chosen row, when the room still holds it: its name and character. */
	export let row = null;
	export let busy = false;
	export let live = false;
	/** The audition in flight (an id) and its state (`""`, `"load"`, `"play"`). */
	export let preview_id = "";
	export let preview_state = "";
	export let on_speak = () => {};
	export let on_stop = () => {};
	export let on_audition = () => {};
	export let on_choose = () => {};

	$: character = row ? character_of(row) : "";
	$: label = row?.name || voice;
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
		<button
			class="who"
			type="button"
			data-play="voice"
			on:click={on_choose}
			title="change the voice in the roster list"
			aria-label="voice {label} — change it in the roster list"
		>
			<span class="name">{label}</span>
			{#if character}<span class="character" data-play="character">{character}</span>{/if}
		</button>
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
	/* The voice is one line: the control that names it, the audition, and who
	   that is. The name opens the list rather than a menu. */
	.voice {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.4em 0.5em;
	}
	.who {
		min-width: 0;
		display: flex;
		align-items: baseline;
		gap: 0.45em;
		flex-wrap: wrap;
		background: none;
		border: 1px solid var(--line, var(--border));
		border-radius: 6px;
		padding: 0.25em 0.6em;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.who:hover .name {
		text-decoration: underline;
	}
	.who .name {
		font-weight: 600;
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
	/* water.css's 6px button margin would push the ▶ above the control it
	   belongs to; this lays out with flex and grid, so margins are the layout's. */
	button {
		margin: 0;
	}
	.quiet {
		opacity: 0.7;
	}
</style>
