<script>
	/**
	 * Audio — the room that speaks text through the Breeze TTS stage.
	 *
	 * The stage is one route on the operator's model server,
	 * `POST http://tarak:4040/v1/audio/speech` (`speech.js`'s header). There is
	 * no key and the server sends `Access-Control-Allow-Origin: *`, so the room
	 * dials it straight from the browser — no door, no knobs, no proxy
	 * (`speech.js::speech_url`). Every field the route's own table renders is
	 * on the page: the text, the model, a voice the stage advertises (or the
	 * published ten when it cannot be asked — `speech.js::voices_of`), the
	 * instructions, `cfg_scale`, `seed`, `response_format`, `stream_format`,
	 * and a clone reference. `speed` has no control: the stage has no
	 * resampler and refuses the field whenever it is present.
	 *
	 * The page owns the DOM, the fetch and the audio; the rules — the body,
	 * the WAV container raw PCM needs, the SSE frames, the clone clip's own
	 * header — are `speech.js`'s, celled in `speech.test.js`. So a `pcm` body
	 * is wrapped here into the RIFF container it lacks before it plays, an
	 * `sse` body is decoded frame by frame into a 24 kHz `AudioContext` while
	 * the rest is still in flight, and a refusal is shown as what it is:
	 * status, code, the endpoint's own message — a result, not a crash.
	 */
	import { onDestroy, onMount } from "svelte";
	import {
		body_of,
		DEFAULT_BASE,
		DEFAULT_MODEL,
		DEFAULT_VOICE,
		FALLBACK_VOICES,
		FRAME_BYTES,
		frames_of,
		models_url,
		pcm_floats,
		ref_check,
		refusal_of,
		SAMPLE_RATE,
		seconds_of,
		speech_url,
		sse_frame,
		sse_parse,
		streams_for,
		to_base64,
		voices_of,
		wrap_wav,
	} from "./speech.js";

	let base = DEFAULT_BASE;
	let text = "Hello from the play page — the Breeze stage reads this out.";
	let model = DEFAULT_MODEL;
	let voice = DEFAULT_VOICE;
	let voices = FALLBACK_VOICES.slice();
	let voices_from = "";
	let voices_note = "";

	let instructions = "";
	let seed = "42";
	let cfg = "1.0";
	let format = "wav";
	let stream = "audio";

	let ref_name = "";
	let ref_info = "";
	let ref_reason = "";
	let ref_b64 = "";
	let ref_text = "";

	let busy = false;
	let live = false;
	let landed = 0;
	let received = 0;
	let got_bytes = 0;
	let got_frames = 0;
	let url = "";
	let name = "";
	let error = null;

	let audio_el = null;
	let ctrl = null;
	let ctx = null;
	let at = 0;
	let pieces = [];

	$: streams = streams_for(format);
	$: landed_frames = Math.round(landed / FRAME_BYTES);
	$: got_seconds = seconds_of(Math.max(0, got_bytes - 44));

	/** Which voices the stage offers, and — said either way — where they came
	 * from (`speech.js::voices_of`): its own card, or the published ten when
	 * the call fails. */
	async function ask_stage() {
		voices_note = "";
		let payload = null;
		try {
			const res = await fetch(models_url(base));
			voices_note = res.ok ? "" : `the stage answered ${res.status}`;
			if (res.ok) payload = await res.json();
		} catch (e) {
			voices_note = e?.message ?? "could not reach the stage";
		}
		const got = voices_of(payload);
		voices = got.voices;
		voices_from = got.from;
		if (!voices.includes(voice)) voice = voices[0];
	}
	onMount(ask_stage);

	/** The picker cannot offer `wav` + `sse` — the endpoint refuses the
	 * combination by name, so a format that cannot carry the chosen stream
	 * falls back to one that can. */
	function pick_format(next) {
		format = next;
		if (!streams_for(next).includes(stream)) stream = "audio";
	}

	/** A dropped clip, judged by its own header before it is ever base64'd:
	 * the page says "not a RIFF/WAVE", "not 24 kHz", "not mono" in its own
	 * words (`speech.js::ref_check`), which is the `invalid_audio` the stage
	 * would name anyway. */
	async function pick_ref(event) {
		const file = event.target.files?.[0];
		if (!file) return;
		ref_name = file.name;
		const bytes = new Uint8Array(await file.arrayBuffer());
		const check = ref_check(bytes);
		if (!check.ok) {
			ref_b64 = "";
			ref_info = "";
			ref_reason = check.reason;
			return;
		}
		ref_b64 = to_base64(bytes);
		ref_reason = "";
		ref_info = `${check.sample_rate / 1000} kHz ${check.channels === 1 ? "mono" : "stereo"} · ${seconds_of(Math.max(0, bytes.byteLength - 44)).toFixed(1)} s`;
	}

	function clear_ref() {
		ref_name = "";
		ref_info = "";
		ref_reason = "";
		ref_b64 = "";
		ref_text = "";
	}

	/** Let go of the last answer — its object URL, its live context and the
	 * pieces it had scheduled — before asking for a new one. */
	function release() {
		if (url) URL.revokeObjectURL(url);
		url = "";
		name = "";
		error = null;
		received = 0;
		got_bytes = 0;
		got_frames = 0;
		landed = 0;
		pieces = [];
		live = false;
		if (audio_el) {
			audio_el.pause();
			audio_el.removeAttribute("src");
			audio_el.load();
		}
		if (ctx) {
			ctx.close();
			ctx = null;
			at = 0;
		}
	}

	async function speak() {
		release();
		busy = true;
		const cloning = !!ref_b64;
		const body = body_of({
			input: text,
			model,
			voice: cloning ? "" : voice,
			instructions,
			response_format: format,
			stream_format: stream,
			cfg_scale: cfg,
			seed,
			ref_audio: ref_b64,
			ref_text,
		});
		ctrl = new AbortController();
		try {
			const res = await fetch(speech_url(base), {
				method: "POST",
				headers: { "Content-Type": "application/json" },
				body: JSON.stringify(body),
				signal: ctrl.signal,
			});
			if (!res.ok) {
				const raw = await res.text();
				let payload = raw;
				try {
					payload = JSON.parse(raw);
				} catch {
					payload = raw;
				}
				error = refusal_of(res.status, payload);
				return;
			}
			if (stream === "sse") await read_stream(res);
			else await read_body(res);
		} catch (e) {
			if (e?.name !== "AbortError")
				error = { status: 0, code: "unreachable", message: `${speech_url(base)} — ${e?.message ?? e}` };
		} finally {
			busy = false;
			ctrl = null;
		}
	}

	/** One body: `wav` plays as it came; `pcm` is raw s16le and is wrapped
	 * into the RIFF container it lacks, so both end as an audio file. */
	async function read_body(res) {
		const raw = new Uint8Array(await res.arrayBuffer());
		received = raw.byteLength;
		const wav = format === "pcm" ? wrap_wav(raw) : raw;
		got_bytes = wav.byteLength;
		got_frames = Math.round(frames_of(Math.max(0, wav.byteLength - 44)));
		url = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }));
		name = "speech.wav";
	}

	/** `sse`: each `speech.audio.delta` frame is decoded and scheduled onto a
	 * 24 kHz context at the moment it lands, so the speech plays while later
	 * frames are still in flight; the pieces are kept for the replay and the
	 * download once the terminal frame arrives. */
	async function read_stream(res) {
		const Ctor = window.AudioContext || window.webkitAudioContext;
		try {
			ctx = new Ctor({ sampleRate: SAMPLE_RATE });
		} catch {
			ctx = new Ctor();
		}
		await ctx.resume?.();
		at = ctx.currentTime;
		live = true;
		const reader = res.body.getReader();
		const decoder = new TextDecoder();
		let buffer = "";
		for (;;) {
			const { value, done } = await reader.read();
			if (done) break;
			buffer += decoder.decode(value, { stream: true });
			const parsed = sse_parse(buffer);
			buffer = parsed.rest;
			for (const ev of parsed.events) take(sse_frame(ev));
		}
		// A last frame that arrived without its blank line is still a frame.
		for (const ev of sse_parse(`${buffer}\n\n`).events) take(sse_frame(ev));
		finish_stream();
	}

	function take(frame) {
		if (frame.type === "speech.audio.delta") {
			pieces.push(frame.pcm);
			landed += frame.pcm.byteLength;
			if (ctx) push_live(frame.pcm);
		} else if (frame.type === "speech.audio.done") {
			if (frame.frames != null) got_frames = frame.frames;
		} else if (frame.type === "speech.audio.error") {
			error = frame.error;
		}
	}

	/** One delta's samples into the context, queued after what is already
	 * scheduled — the seam between frames is the stage's own, not the
	 * browser's. */
	function push_live(bytes) {
		const floats = pcm_floats(bytes);
		const buf = ctx.createBuffer(1, floats.length, SAMPLE_RATE);
		buf.copyToChannel(floats, 0);
		const src = ctx.createBufferSource();
		src.buffer = buf;
		src.connect(ctx.destination);
		src.start(Math.max(at, ctx.currentTime));
		at += buf.duration;
	}

	/** The stream's pieces as one WAV: what was heard live is also what can be
	 * replayed and downloaded. */
	function finish_stream() {
		live = false;
		const total = pieces.reduce((n, p) => n + p.byteLength, 0);
		const all = new Uint8Array(total);
		let off = 0;
		for (const p of pieces) {
			all.set(p, off);
			off += p.byteLength;
		}
		received = total;
		const wav = wrap_wav(all);
		got_bytes = wav.byteLength;
		if (got_frames === 0) got_frames = Math.round(frames_of(total));
		url = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }));
		name = "speech-stream.wav";
	}

	function stop() {
		ctrl?.abort();
		ctrl = null;
		busy = false;
		live = false;
		if (ctx) {
			ctx.close();
			ctx = null;
			at = 0;
		}
	}

	onDestroy(release);
</script>

<div class="play-room">
	<h1>Audio</h1>
	<p>
		Text out loud, through the Breeze stage on
		<code>tarak:4040</code> — dialled straight from this page, every field
		the route's own table renders. A refusal here is a result, not a crash:
		the status, the code and the endpoint's own words stay on screen.
	</p>

	<section>
		<h2>The stage</h2>
		<div class="row">
			<label class="grow">
				Base URL
				<input bind:value={base} spellcheck="false" />
			</label>
			<button on:click={ask_stage}>Ask for voices</button>
		</div>
		<p class="note">
			{#if voices_from === "endpoint"}
				{voices.length} voices from the stage's own card
				(<code>GET /v1/models</code>).
			{:else}
				The stage did not answer — the ten published speakers, S0–S9.
			{/if}
			{#if voices_note}<span class="bad"> {voices_note}</span>{/if}
		</p>
	</section>

	<section>
		<h2>What to say</h2>
		<label>
			Text
			<textarea bind:value={text} rows="3" placeholder="The words to speak"></textarea>
		</label>
		<div class="row">
			<label>
				Voice
				<select bind:value={voice} disabled={!!ref_b64}>
					{#each voices as v}
						<option value={v}>{v}</option>
					{/each}
				</select>
			</label>
			<label>
				Seed
				<input bind:value={seed} size="6" spellcheck="false" />
			</label>
			<label>
				cfg_scale
				<input bind:value={cfg} size="6" spellcheck="false" />
			</label>
			<label class="grow">
				Model
				<input bind:value={model} spellcheck="false" />
			</label>
		</div>
		<label>
			Instructions
			<input bind:value={instructions} placeholder="design/direction — a value other than 1.0 above needs one" />
		</label>
		<p class="note">
			No speed knob: the stage decodes at a fixed 24 kHz and refuses
			<code>speed</code> whenever it is present — there is no resampler.
		</p>
	</section>

	<section>
		<h2>Format</h2>
		<div class="row">
			<fieldset>
				<legend>response_format</legend>
				<label><input type="radio" bind:group={format} value="pcm" on:change={() => pick_format("pcm")} /> pcm — raw s16le, wrapped into a WAV here</label>
				<label><input type="radio" bind:group={format} value="wav" on:change={() => pick_format("wav")} /> wav — the same samples in a RIFF body</label>
			</fieldset>
			<fieldset>
				<legend>stream_format</legend>
				<label><input type="radio" bind:group={stream} value="audio" /> audio — one body</label>
				<label>
					<input type="radio" bind:group={stream} value="sse" disabled={!streams.includes("sse")} />
					sse — one frame per 80 ms, played as it lands
					{#if !streams.includes("sse")}<span class="note"> (a wav body has no total to head)</span>{/if}
				</label>
			</fieldset>
		</div>
	</section>

	<section>
		<h2>Clone a voice</h2>
		<p class="note">
			A clip of you (24 kHz mono RIFF/WAVE) and its exact words — then the
			text above is read in that voice, and the picker steps aside: a
			clone needs no <code>voice</code>.
		</p>
		<div class="row">
			<label class="grow">
				Reference clip
				<input type="file" accept=".wav,audio/wav,audio/*" on:change={pick_ref} />
			</label>
			{#if ref_name}
				<button on:click={clear_ref}>Clear</button>
			{/if}
		</div>
		{#if ref_reason}
			<p class="bad">
				That clip is {ref_reason} — the stage wants a 24 kHz mono
				RIFF/WAVE. Nothing will be sent.
			</p>
		{/if}
		{#if ref_b64}
			<p class="note">
				Cloning from <b>{ref_name}</b> ({ref_info}). Its words go below.
			</p>
			<label>
				Reference transcript
				<textarea bind:value={ref_text} rows="2" placeholder="Exactly what the clip says"></textarea>
			</label>
			{#if !ref_text.trim()}
				<p class="note">
					A clone needs the clip's exact transcript with it — without
					one the endpoint will answer <code>missing_reference</code>.
				</p>
			{/if}
		{/if}
	</section>

	<div class="row">
		<button class="go" on:click={speak} disabled={busy}>Speak</button>
		{#if busy || live}
			<button on:click={stop}>Stop</button>
		{/if}
	</div>

	{#if error}
		<p class="refusal">
			<b>{error.status === 0 ? "stream" : error.status}</b>
			{#if error.code}<code>{error.code}</code>{/if}
			{error.message}
		</p>
	{/if}

	<section>
		<h2>Result</h2>
		{#if live}
			<p>
				Streaming — {landed} bytes · {landed_frames} of {got_frames || "…"} frames
				· {seconds_of(landed).toFixed(1)} s heard so far.
			</p>
		{/if}
		{#if url}
			<audio bind:this={audio_el} src={url} controls preload="auto"></audio>
			<p class="note">
				{got_bytes} bytes as a playable WAV · {got_frames} frames ·
				{got_seconds.toFixed(2)} s
				{#if received !== got_bytes}
					(the stage sent {received}; the WAV container adds {got_bytes - received} bytes)
				{/if}
			</p>
			<p><a href={url} download={name}>Download {name}</a></p>
		{:else if !live && !busy}
			<p class="note">Nothing yet.</p>
		{/if}
	</section>
</div>

<style>
	section {
		margin: 1.5em 0;
	}
	h2 {
		font-size: 1em;
		margin: 0 0 0.4em;
	}
	label {
		display: block;
		margin: 0.4em 0;
	}
	.row {
		display: flex;
		gap: 0.8em;
		align-items: flex-end;
		flex-wrap: wrap;
	}
	.row label,
	.row fieldset {
		margin: 0;
	}
	.grow {
		flex: 1 1 14em;
	}
	/* **The paint is the sheets'** — `water.css`'s `--background` and
	   `--form-text`, both of which flip under `@media (prefers-color-scheme:
	   dark)` — so this rule only sizes the control. It used to set
	   `background: var(--bg, #fff)` with `color: inherit`, and `--bg` is no
	   token any sheet defines (Strips' own room carries its fallback dark
	   ground), so every field was a white box wearing dark mode's light
	   text. */
	input:not([type="radio"]):not([type="file"]),
	select,
	textarea {
		display: block;
		width: 100%;
		box-sizing: border-box;
		font: inherit;
	}
	textarea {
		resize: vertical;
	}
	fieldset {
		border: 1px solid var(--border, #ccc);
		border-radius: 3px;
		padding: 0.4em 0.7em 0.6em;
		flex: 1 1 18em;
	}
	legend {
		padding: 0 0.3em;
		opacity: 0.7;
	}
	fieldset label {
		display: flex;
		gap: 0.4em;
		align-items: baseline;
	}
	.note {
		opacity: 0.7;
		margin: 0.3em 0;
	}
	.bad {
		color: var(--tone-bad, #b00);
	}
	.refusal {
		border-left: 3px solid var(--tone-bad, #b00);
		padding: 0.4em 0.7em;
		background: color-mix(in srgb, var(--tone-bad, #b00) 8%, transparent);
	}
	.refusal code {
		margin-right: 0.4em;
	}
	button.go {
		font-weight: bold;
	}
	audio {
		width: 100%;
		margin: 0.4em 0;
	}
</style>
