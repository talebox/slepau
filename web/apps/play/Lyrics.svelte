<script>
	/**
	 * Lyrics — the words that are sung, and the section vocabulary made
	 * reachable.
	 *
	 * A bare `<textarea>` leaves a person guessing at the reference's shape;
	 * this puts the markers (`music.js::LYRIC_MARKERS`) above the box as
	 * buttons that insert one on its own line, and reads the box back
	 * (`sections_of`) to say how many blocks and sung lines it holds. The rule
	 * the box is written under is one sentence: a marker on its own line, a
	 * blank line between blocks, only the words that are sung.
	 */
	import { tick } from "svelte";
	import { LYRIC_MARKERS, sections_of } from "./music.js";

	/** The lyrics, bound up to the page. */
	export let lyrics = "";

	let box = null;

	$: sections = sections_of(lyrics);
	$: sung = sections.reduce((n, s) => n + s.lines.length, 0);
	$: names = sections.map((s) => s.marker || "unnamed");

	/** Put a marker on a line of its own at the caret, keeping whatever was
	 *  typed on either side, and leave the caret after it. */
	async function insert(marker) {
		const at = box?.selectionStart ?? lyrics.length;
		const end = box?.selectionEnd ?? at;
		const before = lyrics.slice(0, at);
		const after = lyrics.slice(end);
		// A marker belongs on a line of its own, with a blank line before a new
		// block and never a doubled one.
		const lead = !before ? "" : before.endsWith("\n\n") ? "" : before.endsWith("\n") ? "\n" : "\n\n";
		const block = `${before}${lead}${marker}\n`;
		lyrics = block + after;
		await tick();
		if (box) {
			box.focus();
			box.selectionStart = box.selectionEnd = block.length;
		}
	}
</script>

<section class="lyrics" data-play="lyrics-editor">
	<span class="label">lyrics</span>
	<div class="markers" data-play="markers">
		{#each LYRIC_MARKERS as marker}
			<button
				type="button"
				data-play="marker"
				on:click={() => insert(marker)}
				title="insert {marker} on its own line">{marker}</button
			>
		{/each}
	</div>
	<textarea
		bind:this={box}
		bind:value={lyrics}
		data-play="lyrics"
		rows="12"
		spellcheck="false"
		placeholder={"[Verse]\nthe words that are sung\n\n[Chorus]\nand the ones that come back"}
	></textarea>
	<p class="quiet" data-play="sections">
		{#if sections.length}
			{sections.length} {sections.length === 1 ? "block" : "blocks"} · {names.join(", ")} ·
			{sung} sung {sung === 1 ? "line" : "lines"} — a marker on its own line, a blank line
			between blocks
		{:else}
			a marker on its own line opens a block, a blank line between blocks, only the words
			that are sung
		{/if}
	</p>
</section>

<style>
	.lyrics {
		display: flex;
		flex-direction: column;
		gap: 0.3em;
	}
	.label {
		font-size: var(--t-sm, 0.85em);
		opacity: 0.75;
	}
	.markers {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25em;
	}
	.markers button {
		font: inherit;
		font-size: var(--t-xs, 0.75em);
		background: none;
		border: 1px solid var(--line, var(--border));
		border-radius: 999px;
		padding: 0.15em 0.5em;
		opacity: 0.8;
		cursor: pointer;
	}
	.markers button:hover {
		opacity: 1;
	}
	textarea {
		display: block;
		width: 100%;
		box-sizing: border-box;
		resize: vertical;
		font: inherit;
	}
	.quiet {
		margin: 0;
		font-size: var(--t-xs, 0.75em);
		opacity: 0.7;
	}
	button {
		margin: 0;
	}
</style>
