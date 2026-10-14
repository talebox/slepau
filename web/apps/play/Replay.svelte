<script>
	/**
	 * Replay — the `json` answer: the score the box wrote, and the timing.
	 *
	 * A `response_format: "json"` song is not an audio body but the replay
	 * record, and the interesting half of it is text: the **ABC score** the
	 * score stage actually produced (what the melody and the chords are), and
	 * the per-stage `timing` block — the score's seconds, the singing's, the
	 * flow-matching ODE's, the VAE's, and the end-to-end number. Those are the
	 * numbers nobody could see before, so they are the page.
	 *
	 * `record` is `music.js::replay_of`'s slice — the score, the timing, the
	 * shape, the licence — never the latents (megabytes) or the token plans.
	 * The **whole** record still comes down through `download`, which is the
	 * raw body the page kept: reading and keeping are different acts.
	 */
	import {
		MUSIC_MODEL,
		SONG_CHANNELS,
		SONG_RATE,
		timing_facts,
		truncated_stages,
	} from "./music.js";

	/** The reader's slice of the record (`replay_of`). */
	export let record = null;
	/** The raw record's own object URL, for the download. */
	export let download = "";
	export let name = "";

	$: facts = timing_facts(record?.timing);
	$: cut = truncated_stages(record?.timing);
</script>

<section class="replay" data-play="replay">
	<p class="quiet" data-play="replay-facts">
		{record?.model || MUSIC_MODEL} · {record?.frames ?? "?"} frames ·
		{record?.audio_seconds ?? "?"} s at {record?.sample_rate ?? SONG_RATE} Hz × {record?.channels ??
			SONG_CHANNELS}
	</p>

	<h3>the score</h3>
	<pre class="score" data-play="score">{record?.abc || "— the record carries no score —"}</pre>

	<h3>the timing</h3>
	{#if facts.length}
		<ul class="timing" data-play="timing">
			{#each facts as fact}
				<li data-stage={fact.label}><span class="k">{fact.label}</span> <span class="v">{fact.value}</span></li>
			{/each}
		</ul>
	{:else}
		<p class="quiet">the record carries no timing block</p>
	{/if}
	{#if cut.length}
		<p class="quiet" data-play="truncated">cut short: {cut.join(", ")} — a cap was hit</p>
	{/if}

	{#if download}
		<p><a data-play="record-download" href={download} download={name}>download the whole record</a></p>
	{/if}

	{#if record?.spec}
		<details>
			<summary>the request as resolved</summary>
			<pre class="spec">{JSON.stringify(record.spec, null, 1)}</pre>
		</details>
	{/if}
</section>

<style>
	.replay {
		display: flex;
		flex-direction: column;
		gap: 0.3em;
	}
	h3 {
		margin: 0.4em 0 0;
		font-size: var(--t-sm, 0.85em);
		text-transform: lowercase;
		opacity: 0.75;
	}
	.score {
		margin: 0;
		padding: 0.5em 0.6em;
		max-height: 18em;
		overflow: auto;
		border: 1px solid var(--line, var(--border));
		border-radius: 6px;
		font-size: var(--t-xs, 0.75em);
		line-height: 1.35;
		white-space: pre;
	}
	.spec {
		margin: 0.2em 0 0;
		max-height: 14em;
		overflow: auto;
		font-size: var(--t-xs, 0.75em);
	}
	.timing {
		list-style: none;
		margin: 0;
		padding: 0;
		font-size: var(--t-sm, 0.85em);
		font-variant-numeric: tabular-nums;
	}
	.timing li {
		display: flex;
		justify-content: space-between;
		gap: 1em;
		border-bottom: 1px dotted var(--line, var(--border));
		padding: 0.1em 0;
	}
	.timing .k {
		opacity: 0.75;
	}
	.quiet {
		margin: 0;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.7;
	}
	summary {
		cursor: pointer;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.8;
	}
</style>
