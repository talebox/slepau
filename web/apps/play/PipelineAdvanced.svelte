<script>
	/**
	 * PipelineAdvanced — the voice session's knobs, and the essays out of the way.
	 *
	 * The wire's controls (`pipeline.js`): the rate the client's own context
	 * runs at and `HELLO` declares, the `AUDIO` frame the page paces at, the
	 * voice the session speaks in, the endpoint detector's silence window, the
	 * turn's token ceiling, the system-prompt mode, how a turn is closed, and
	 * whether the page announces that its speaker is not silent (`SPEAKING`,
	 * which is what makes a speech start a barge-in).
	 *
	 * The one rule the page enforces here is `close`: `endpoint` lets the
	 * detector close the turn after `silence_ms` of silence *in the stream* —
	 * the listen loop's own mode, since one press of `● record` then keeps
	 * opening turns — and `commit` is push-to-talk: the button, or the end of a
	 * clip. Only the first road fills `t_end_of_turn_at`, which is why the
	 * waterfall shows one as a number and the other as `—`.
	 */
	import { DEFAULT_SILENCE_MS, DEFAULT_SYSTEM_MODE, FRAME_MS_CHOICES, RATES } from "./pipeline.js";

	export let voice = "jade";
	export let silence_ms = String(DEFAULT_SILENCE_MS);
	export let max_tokens = "256";
	export let system_mode = DEFAULT_SYSTEM_MODE;
	export let instructions = "";
	export let rate = "24000";
	export let frame_ms = "80";
	export let close = "endpoint";
	export let announce = true;
	/** The roster ids the box answered (`GET /v1/audio/voices`), for the
	 *  picker's list; the field still takes any id. */
	export let roster = [];
	export let roster_note = "";
	/** `ready`'s own facts, when a session is up — the effective window, said
	 *  back so a request and what the box did are both on screen. */
	export let facts = null;
</script>

<section class="knobs" data-play="pipeline-knobs">
	<label class="field">
		<span class="label">voice <em>— a roster id, fixed at HELLO</em></span>
		<input
			bind:value={voice}
			data-play="voice"
			spellcheck="false"
			list="pipeline-voices"
			placeholder="jade"
		/>
		<datalist id="pipeline-voices">
			{#each roster as id}<option value={id}></option>{/each}
		</datalist>
	</label>
	<p class="quiet tiny">
		{roster_note ||
			(roster.length ? `${roster.length} roster ids from GET /v1/audio/voices` : "reading the roster…")}
	</p>

	<div class="knob">
		<span class="label">rate <em>— declared in HELLO, the client's own</em></span>
		<div class="choices">
			{#each RATES as r}
				<label class="chip" class:on={Number(rate) === r}>
					<input type="radio" name="pipe-rate" bind:group={rate} value={String(r)} />
					{r}
				</label>
			{/each}
		</div>
	</div>

	<div class="knob">
		<span class="label">frame <em>— the AUDIO frame the page paces at</em></span>
		<div class="choices">
			{#each FRAME_MS_CHOICES as f}
				<label class="chip" class:on={Number(frame_ms) === f}>
					<input type="radio" name="pipe-frame" bind:group={frame_ms} value={String(f)} />
					{f} ms
				</label>
			{/each}
		</div>
	</div>

	<div class="row">
		<label class="field grow">
			<span class="label">endpoint.silence_ms</span>
			<input bind:value={silence_ms} data-play="silence" spellcheck="false" />
		</label>
		<label class="field grow">
			<span class="label">gen.max_tokens</span>
			<input bind:value={max_tokens} data-play="max-tokens" spellcheck="false" />
		</label>
	</div>
	{#if facts}
		<p class="quiet tiny" data-play="silence-effective">
			asked {silence_ms} ms — the session's effective window is {facts.silence_ms} ms.
		</p>
	{/if}

	<label class="field">
		<span class="label">system_mode <em>— the spoken-style prompt</em></span>
		<input bind:value={system_mode} data-play="system-mode" spellcheck="false" placeholder="voice" />
	</label>

	<label class="field">
		<span class="label">voice_instructions <em>— optional, absent when blank</em></span>
		<input bind:value={instructions} data-play="instructions" spellcheck="false" placeholder="warm, unhurried" />
	</label>

	<div class="knob">
		<span class="label">how a turn ends</span>
		<div class="choices">
			<label class="chip" class:on={close === "commit"}>
				<input type="radio" name="pipe-close" bind:group={close} value="commit" />
				commit — push-to-talk
			</label>
			<label class="chip" class:on={close === "endpoint"}>
				<input type="radio" name="pipe-close" bind:group={close} value="endpoint" />
				endpoint — the detector closes it
			</label>
		</div>
	</div>

	<label class="check">
		<input type="checkbox" bind:checked={announce} data-play="announce" />
		<code>SPEAKING</code> while the answer's audio lands
	</label>

	<details>
		<summary>what these knobs are</summary>
		<p class="quiet">
			<b>rate</b> is the sample rate the client's own audio runs at; it goes
			in <code>HELLO</code> and the box resamples into its own 24 kHz, so
			nothing here ever hand-rolls a resampler. <b>frame</b> is how many
			milliseconds of s16le one <code>AUDIO</code> message carries — the
			wire takes a stream of bytes and the size is ours.
		</p>
		<p class="quiet">
			<b>endpoint.silence_ms</b> is the detector's window: this much silence
			<i>in the stream</i> closes the turn, and the session answers the
			effective window back in <code>ready</code>. <b>gen.max_tokens</b> is
			the turn's ceiling.
		</p>
		<p class="quiet">
			<b>system_mode</b> picks the spoken-style system prompt; the wire's own
			is <code>voice</code>. <b>voice</b> is a roster id
			(<code>GET /v1/audio/voices</code>), fixed at <code>HELLO</code> and
			echoed in <code>ready</code>; <b>voice_instructions</b> is the speech
			route's own <code>instructions</code> field.
		</p>
		<p class="quiet">
			<b>how a turn ends</b> — <code>commit</code> sends the push-to-talk
			message (or is sent when a clip runs out): the engine finalizes now and
			never runs the detector, so <code>t_end_of_turn_at</code> stays
			<code>—</code>. <code>endpoint</code> sends a little silence and lets
			the detector close the turn instead, which is the only road that fills
			that leg and <code>transcript.end_of_turn</code>.
		</p>
		<p class="quiet">
			<b>SPEAKING</b> — one byte, sent while the page believes its speaker is
			not silent. The wire's contract is that a speech start is then a
			<b>barge-in</b>; measured on this box (2026-10-17) the half-duplex
			session hears nothing between its own <code>transcript.final</code> and
			the next <code>TURN</code>, so no <code>interrupted</code> comes and
			<code>CANCEL</code> cuts nothing. <b>There is no barge-in.</b> The page
			tried cutting the answer on its own microphone's peak and the gate
			false-positived on a room, so it is off: an answer plays to its end and
			the <code>✕ cancel</code> button is the way to talk over it.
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
	.check {
		display: inline-flex;
		align-items: center;
		gap: 0.4em;
		font-size: var(--t-sm, 0.85em);
	}
	.field {
		display: block;
		margin: 0;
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
	.tiny {
		font-size: var(--t-xs, 0.75em);
		margin: 0;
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
