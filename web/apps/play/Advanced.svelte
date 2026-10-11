<script>
	/**
	 * Advanced — the wire's least-touched knobs, and the control, not the
	 * essay. It used to be a stack of bordered boxes each carrying a
	 * paragraph: "wav is a RIFF body, flac a lossless stream…", the `chunk`
	 * label wrapping around its own explanation, and the `GET /v1/models`
	 * card quoted at the bottom. The paragraphs are true and they moved into
	 * one `<details>`; what is on screen is the choice.
	 *
	 * `pick_format` is the only rule here: a container format cannot carry a
	 * delta stream, so a format that cannot take the chosen `stream_format`
	 * falls back to one that can (`speech.js::streams_for` — the endpoint
	 * refuses `wav`/`flac` + `sse` by name and the picker never offers it).
	 */
	import { FORMATS, stage_line, streams_for } from "./speech.js";

	export let format = "wav";
	export let stream = "audio";
	export let chunk = true;
	export let instructions = "";
	export let cfg = "1.0";
	export let seed = "42";
	/** The `tiny-voice` card, or null when the stage answered none. */
	export let card = null;

	$: streams = streams_for(format);

	function pick_format(next) {
		format = next;
		if (!streams_for(next).includes(stream)) stream = "audio";
	}
</script>

<section class="advanced" data-play="advanced">
	<div class="knob">
		<span class="label">response_format</span>
		<div class="choices">
			{#each FORMATS as f}
				<label class="chip" class:on={format === f}>
					<input type="radio" name="format" bind:group={format} value={f} on:change={() => pick_format(f)} />
					{f}
				</label>
			{/each}
		</div>
	</div>

	<div class="knob">
		<span class="label">stream_format</span>
		<div class="choices">
			<label class="chip" class:on={stream === "audio"}>
				<input type="radio" name="stream" bind:group={stream} value="audio" />
				audio — one body
			</label>
			<label class="chip" class:on={stream === "sse"} class:off={!streams.includes("sse")}>
				<input type="radio" name="stream" bind:group={stream} value="sse" disabled={!streams.includes("sse")} />
				sse — a frame per 80 ms, played as it lands
			</label>
		</div>
	</div>

	<label class="check">
		<input type="checkbox" bind:checked={chunk} />
		<code>chunk</code>
	</label>

	<label class="field">
		<span>instructions</span>
		<input
			bind:value={instructions}
			placeholder="design/direction"
		/>
	</label>

	<div class="row">
		<label class="field grow"><span>cfg_scale</span><input bind:value={cfg} spellcheck="false" /></label>
		<label class="field grow"><span>seed</span><input bind:value={seed} spellcheck="false" /></label>
	</div>

	<details>
		<summary>what these knobs are</summary>
		<p class="quiet">
			<b>response_format</b> — wav is a RIFF body, flac a lossless stream, pcm
			raw s16le; the room wraps pcm into a WAV, so all three play and download.
		</p>
		<p class="quiet">
			<b>stream_format</b> — sse is a frame per 80 ms, scheduled and heard as
			it lands. wav and flac have no total a delta stream could head, so sse
			is not offered for them.
		</p>
		<p class="quiet">
			<b>chunk</b> — split a long text at sentence boundaries, then clauses,
			then words, and speak the chunks in order on the one turn (between two,
			exactly 0.25 s of silence).
		</p>
		<p class="quiet">
			<b>instructions</b> is design/direction, and a <code>cfg_scale</code>
			other than <code>1.0</code> needs one.
		</p>
		<p class="quiet">
			the stage, as <code>GET /v1/models</code>'s <code>tiny-voice</code>
			card advertises it: {stage_line(card)}
			{card ? "— read from the card" : "— no card answered, so these are the room's own constants"}.
			The roster the room picks from is <code>GET /v1/audio/voices</code>, not the
			card's speaker list.
		</p>
		<p class="quiet">
			The two spellings are sent as <code>stream_format</code>: the chat-shaped
			<code>stream</code> alias has no control. No <code>speed</code> knob
			either — the stage takes it absent or exactly <code>1.0</code>. No
			<code>model</code> field: the stage records any string and resolves one
			checkpoint.
		</p>
	</details>
</section>

<style>
	.advanced {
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
		font-size: var(--t-sm, 0.85em);
		opacity: 0.75;
	}
	/* One segmented control, not a bordered box: the choices are the thing. */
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
	.chip.off {
		opacity: 0.5;
		cursor: not-allowed;
	}
	.chip input {
		margin: 0;
	}
	.check {
		display: inline-flex;
		align-items: center;
		gap: 0.4em;
	}
	.field {
		display: block;
		margin: 0;
	}
	.field > span {
		display: block;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.75;
	}
	.field input {
		display: block;
		width: 100%;
		box-sizing: border-box;
		font: inherit;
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
