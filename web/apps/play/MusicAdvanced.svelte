<script>
	/**
	 * MusicAdvanced — the song route's own knobs, and the essays out of the way.
	 *
	 * The wire's controls (`music.js`): the ABC stage's cap, the flow-matching
	 * ODE's steps, the VAE's tile sizes, the seed, the guidance — plus the
	 * supplied `abc` that skips the score stage entirely. The one rule the page
	 * enforces here: a supplied score is legal only where there is a stage to
	 * skip, so the box is dead while `cot` is `off` (`Music.svelte` clears it
	 * on the way there).
	 *
	 * `max_tokens` is the semantic stage's cap in **codec frames**, 25 to the
	 * second: the field is the wire's number and the readout beside it is the
	 * seconds a person hears.
	 */
	import {
		ABC_PRESET_TOKENS,
		CFG_OFF,
		CFG_ON,
		MUSIC_FORMATS,
		seconds_of,
	} from "./music.js";

	export let seed = "";
	export let max_tokens = "";
	export let abc_max_tokens = "";
	export let steps = "";
	export let cfg = "";
	export let core_frames = "";
	export let halo_frames = "";
	export let format = "wav";
	export let abc = "";
	/** The chain-of-thought choice, read-only here: it decides whether an `abc`
	 *  is legal at all. */
	export let cot = "full";

	$: secs = seconds_of(Number(max_tokens));
	$: secs_line = max_tokens !== "" && Number.isFinite(secs) ? `${secs.toFixed(2)} s` : "—";
	$: guidance = cot === "off" ? CFG_OFF : CFG_ON;
</script>

<section class="knobs" data-play="knobs">
	<div class="knob">
		<span class="label">response_format</span>
		<div class="choices">
			{#each MUSIC_FORMATS as f}
				<label class="chip" class:on={format === f}>
					<input type="radio" name="music-format" bind:group={format} value={f} />
					{f}
				</label>
			{/each}
		</div>
	</div>

	<label class="field" class:off={cot === "off"}>
		<span class="label">supplied abc <em>— skips the score stage</em></span>
		<textarea
			bind:value={abc}
			data-play="abc"
			rows="4"
			spellcheck="false"
			disabled={cot === "off"}
			placeholder={cot === "off"
				? "no score stage in this mode"
				: "X:1\nK:C\nC D E F …"}
		></textarea>
	</label>

	<div class="row">
		<label class="field grow">
			<span class="label">seed</span>
			<input bind:value={seed} data-play="seed" spellcheck="false" />
		</label>
		<label class="field grow">
			<span class="label">cfg_scale <em>— {guidance} when absent</em></span>
			<input bind:value={cfg} data-play="cfg" spellcheck="false" placeholder={String(guidance)} />
		</label>
	</div>

	<div class="row">
		<label class="field grow">
			<span class="label">max_tokens <em>— 25 frames = 1 s</em></span>
			<input bind:value={max_tokens} data-play="max-tokens" spellcheck="false" />
		</label>
		<span class="readout" data-play="max-seconds">{secs_line}</span>
	</div>

	<div class="row">
		<label class="field grow">
			<span class="label">abc_max_tokens <em>— preset {ABC_PRESET_TOKENS}</em></span>
			<input bind:value={abc_max_tokens} data-play="abc-max-tokens" spellcheck="false" />
		</label>
		<label class="field grow">
			<span class="label">steps</span>
			<input bind:value={steps} data-play="steps" spellcheck="false" />
		</label>
	</div>

	<div class="row">
		<label class="field grow">
			<span class="label">core_frames</span>
			<input bind:value={core_frames} data-play="core-frames" spellcheck="false" />
		</label>
		<label class="field grow">
			<span class="label">halo_frames</span>
			<input bind:value={halo_frames} data-play="halo-frames" spellcheck="false" />
		</label>
	</div>

	<details>
		<summary>what these knobs are</summary>
		<p class="quiet">
			<b>response_format</b> — wav is a float32 RIFF at 48 kHz stereo, flac a
			16-bit stereo stream, json the replay record: the score text, the
			token plans, the timing and the latents.
		</p>
		<p class="quiet">
			<b>max_tokens</b> is the semantic (singing) stage's cap in codec
			frames — 25 frames to the second, so 1200 is 48.00 s. The page shows
			the seconds; the wire counts the frames.
		</p>
		<p class="quiet">
			<b>abc_max_tokens</b> caps the ABC score stage; the reference preset
			is {ABC_PRESET_TOKENS}. <b>steps</b> is the NAR flow-matching ODE's
			midpoint count; <b>core_frames</b> / <b>halo_frames</b> are the VAE's
			tile and its overlap.
		</p>
		<p class="quiet">
			<b>cfg_scale</b> is the guidance: absent means the mode's own — {CFG_OFF}
			for <code>cot: off</code>, {CFG_ON} otherwise — and a value is finite
			in <code>[0, 20]</code>. <b>seed</b> is in
			<code>[0, 2**63)</code>.
		</p>
		<p class="quiet">
			<b>supplied abc</b> — an ABC score of your own. It skips the score
			stage and its ids are the plan's, so it is offered only where that
			stage exists: with <code>cot: off</code> there is none to skip and the
			box waits.
		</p>
		<p class="quiet">
			<b>cot</b> (the act's own picker) is the chain of thought: <code>off</code>
			runs no score stage, <code>melody</code> writes a melody, <code>full</code>
			the whole score. The route answers with no model card —
			<code>tiny-song</code> is not on <code>GET /v1/models</code> — so nothing
			here gates on one.
		</p>
	</details>
</section>

<style>
	.knobs {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
	}
	.knob {
		display: flex;
		flex-direction: column;
		gap: 0.25em;
	}
	.label {
		display: block;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.75;
	}
	.label em {
		font-style: normal;
		opacity: 0.85;
	}
	.choices {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3em;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.35em;
		padding: 0.2em 0.55em;
		border: 1px solid var(--line, var(--border));
		border-radius: 999px;
		font-size: var(--t-sm, 0.85em);
		cursor: pointer;
	}
	.chip.on {
		border-color: var(--links, #2b6);
		box-shadow: inset 0 0 0 1px var(--links, #2b6);
	}
	.chip input {
		margin: 0;
	}
	.field {
		display: block;
		margin: 0;
	}
	.field.off {
		opacity: 0.6;
	}
	.field input,
	.field textarea {
		display: block;
		width: 100%;
		box-sizing: border-box;
		font: inherit;
	}
	.field textarea {
		resize: vertical;
	}
	.row {
		display: flex;
		gap: 0.6em;
		align-items: flex-end;
		flex-wrap: wrap;
	}
	.grow {
		flex: 1 1 6em;
	}
	.readout {
		flex: 0 0 auto;
		font-size: var(--t-sm, 0.85em);
		font-variant-numeric: tabular-nums;
		opacity: 0.8;
		padding-bottom: 0.3em;
	}
	details {
		margin-top: 0.2em;
	}
	summary {
		cursor: pointer;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.8;
	}
	.quiet {
		opacity: 0.7;
	}
</style>
