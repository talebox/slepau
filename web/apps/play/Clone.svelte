<script>
	/**
	 * Clone — the reference clip's one home, and the voice it becomes.
	 *
	 * A dropped file and a finished microphone recording land in the same place
	 * (`land_ref`): judged by its own header before it is ever base64'd
	 * (`speech.js::ref_check` says "not a RIFF/WAVE", "not 24 kHz", "not mono"
	 * in the room's own words), then stored as a voice through `POST
	 * /v1/audio/voices` and picked from the roster like any other. It never
	 * changes what Speak sends — that is always the composer's picked voice.
	 *
	 * The component owns the capture, the fetch and the DOM: the dropped file,
	 * the `MediaRecorder` road (`getUserMedia` → `OfflineAudioContext` downmix
	 * and resample → s16le → `wrap_wav`), the transcript, the character fields,
	 * and the create. The room only hears that one landed (`on_created`), so it
	 * can ask the roster again.
	 */
	import { onDestroy } from "svelte";
	import {
		create_body,
		facts_of,
		mic_refusal,
		pcm_of_floats,
		ref_check,
		refusal_of,
		roster_url,
		SAMPLE_RATE,
		seconds_of,
		to_base64,
		wrap_wav,
	} from "./speech.js";
	import Refusal from "./Refusal.svelte";

	export let base = "";
	/** Told once one is stored, so the room can ask the roster again. */
	export let on_created = async () => {};

	let ref_name = "";
	let ref_info = "";
	let ref_reason = "";
	let ref_b64 = "";
	let ref_text = "";

	let recording = false;
	let rec_chunks = [];
	let rec_stream = null;
	let recorder = null;
	let record_error = null;

	let create_name = "";
	let create_language = "";
	let create_gender = "";
	let create_age = "";
	let create_accent = "";
	let create_tone = "";
	let create_description = "";
	let create_busy = false;
	let created = null;
	let create_note = "";
	let create_error = null;

	async function read_json(res) {
		const raw = await res.text();
		try {
			return JSON.parse(raw);
		} catch {
			return raw;
		}
	}

	/** A clip lands here whatever road it took — a dropped file or a finished
	 *  recording — so the check, the base64 and the info line are one place. */
	function land_ref(name, bytes) {
		ref_name = name;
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
		if (!create_name) create_name = name.replace(/\.[^.]+$/, "");
	}

	/** A dropped clip. */
	async function pick_ref(event) {
		const file = event.target.files?.[0];
		if (!file) return;
		land_ref(file.name, new Uint8Array(await file.arrayBuffer()));
	}

	/** The microphone road's one non-DOM step: a decoded recording, downmixed
	 *  to mono and resampled to the stage's 24 kHz by an `OfflineAudioContext`,
	 *  rendered to floats, turned into s16le (`speech.js::pcm_of_floats`) and
	 *  wrapped as the RIFF/WAVE `ref_check` accepts (`speech.js::wrap_wav`).
	 *  `MediaRecorder` answers Opus/WebM (MP4 on Safari), never WAV, so this is
	 *  where the format the stage wants is made. */
	async function to_wav(array_buffer) {
		const Ctor = window.OfflineAudioContext || window.webkitOfflineAudioContext;
		const probe = new Ctor(1, 1, SAMPLE_RATE);
		const buf = await probe.decodeAudioData(array_buffer);
		const frames = Math.max(1, Math.round((buf.duration || 0) * SAMPLE_RATE));
		const off = new Ctor(1, frames, SAMPLE_RATE);
		const src = off.createBufferSource();
		src.buffer = buf;
		src.connect(off.destination);
		src.start();
		const rendered = await off.startRendering();
		return wrap_wav(pcm_of_floats(rendered.getChannelData(0)), {
			sample_rate: SAMPLE_RATE,
			channels: 1,
		});
	}

	/** Record → stop → the clip is in hand. The mic needs a secure context:
	 *  over plain http from another host the browser offers no `mediaDevices` at
	 *  all, so the control says why (`speech.js::mic_refusal`) instead of
	 *  looking dead — as it does for a refused permission or a decode failure. */
	async function start_recording() {
		record_error = null;
		if (recording) return;
		if (!window.isSecureContext || !navigator.mediaDevices?.getUserMedia) {
			record_error = mic_refusal({
				name: "SecurityError",
				message: "not a secure context — the microphone needs https, or localhost",
			});
			return;
		}
		try {
			rec_stream = await navigator.mediaDevices.getUserMedia({ audio: true });
		} catch (e) {
			record_error = mic_refusal(e);
			return;
		}
		rec_chunks = [];
		try {
			recorder = new MediaRecorder(rec_stream);
		} catch (e) {
			stop_stream();
			record_error = mic_refusal(e);
			return;
		}
		recorder.ondataavailable = (e) => {
			if (e.data?.size) rec_chunks.push(e.data);
		};
		recorder.onstop = () => land_recording();
		recording = true;
		recorder.start();
	}

	function stop_recording() {
		if (recorder && recorder.state !== "inactive") recorder.stop();
	}

	function stop_stream() {
		rec_stream?.getTracks().forEach((t) => t.stop());
		rec_stream = null;
	}

	/** The recording's bytes, decoded and wrapped, land exactly where a dropped
	 *  file does — the same `land_ref`, so `ref_check` → `ref_b64` → create. */
	async function land_recording() {
		recording = false;
		const chunks = rec_chunks;
		rec_chunks = [];
		recorder = null;
		stop_stream();
		if (!chunks.length) return;
		const blob = new Blob(chunks, { type: chunks[0].type || "audio/webm" });
		try {
			land_ref("microphone.wav", await to_wav(await blob.arrayBuffer()));
		} catch (e) {
			record_error = {
				status: 0,
				code: "record_failed",
				message: `${e?.name ?? "the browser"} would not decode the recording — ${e?.message ?? "no reason given"}`,
			};
		}
	}

	function clear_ref() {
		ref_name = "";
		ref_info = "";
		ref_reason = "";
		ref_b64 = "";
		ref_text = "";
		record_error = null;
	}

	/** Create a voice through `POST /v1/audio/voices` from the clip and its
	 *  transcript already on the page, plus any character fields. This is the
	 *  one path that encodes a reference here, so it loads the stage — say so
	 *  while it works. */
	async function create_voice() {
		create_busy = true;
		created = null;
		create_note = "";
		create_error = null;
		const tone = create_tone.includes(",")
			? create_tone
					.split(",")
					.map((s) => s.trim())
					.filter(Boolean)
			: create_tone;
		const body = create_body({
			name: create_name,
			ref_audio: ref_b64,
			ref_text,
			language_code: create_language,
			gender: create_gender,
			age: create_age,
			accent: create_accent,
			tone,
			description: create_description,
		});
		try {
			const res = await fetch(roster_url(base), {
				method: "POST",
				headers: { "Content-Type": "application/json" },
				body: JSON.stringify(body),
			});
			if (!res.ok) {
				create_error = refusal_of(res.status, await read_json(res));
				return;
			}
			created = await res.json();
			create_note = `created ${created.id} — it is in the roster`;
			await on_created();
		} catch (e) {
			create_error = {
				status: 0,
				code: "unreachable",
				message: `${roster_url(base)} — ${e?.message ?? e}`,
			};
		} finally {
			create_busy = false;
		}
	}

	onDestroy(() => {
		if (recorder) recorder.onstop = null;
		recorder = null;
		recording = false;
		stop_stream();
	});
</script>

<section class="clone" data-play="clone">
	<p class="quiet lead">
		A clip of you and its exact words — stored as a voice you then pick from
		the roster like any other. Drop one or record one; either lands in the
		same place. It never changes what Speak sends.
	</p>

	<div class="row">
		<label class="field grow">
			<span>Reference clip — 24 kHz mono RIFF/WAVE</span>
			<input type="file" accept=".wav,audio/wav,audio/*" on:change={pick_ref} />
		</label>
		<button
			class="tiny"
			on:click={recording ? stop_recording : start_recording}
			title="record a clip — the browser's audio is downmixed to 24 kHz mono and wrapped as a RIFF/WAVE here"
			>{recording ? "■ stop" : "● record"}</button
		>
	</div>
	{#if recording}
		<p class="quiet">recording — stop to keep it; the clip lands as a dropped file would.</p>
	{/if}
	{#if record_error}<Refusal error={record_error} label="mic" />{/if}
	{#if ref_name}
		<p class="quiet">
			<b>{ref_name}</b>{#if ref_info} — {ref_info}{/if}
			<button class="tiny" on:click={clear_ref}>clear</button>
		</p>
	{/if}
	{#if ref_reason}
		<p class="bad" data-play="ref-reason">
			That clip is {ref_reason} — the stage wants a 24 kHz mono RIFF/WAVE.
			Nothing will be sent.
		</p>
	{/if}

	<label class="field">
		<span>Reference transcript — exactly what the clip says</span>
		<textarea bind:value={ref_text} rows="2" placeholder="Exactly what the clip says"></textarea>
	</label>
	{#if ref_b64 && !ref_text.trim()}
		<p class="quiet" data-play="ref-wait">
			A voice is in-context continuation: the clip and its exact transcript
			travel together. Without one the endpoint answers
			<code>ref_text_required</code>, so the room sends neither.
		</p>
	{/if}

	<div class="row store">
		<label class="field grow">
			<span>Name</span>
			<input bind:value={create_name} spellcheck="false" placeholder="Jade" />
		</label>
		<button
			class="go"
			data-play="store"
			on:click={create_voice}
			disabled={create_busy || !ref_b64 || !ref_text.trim()}>Store this voice</button
		>
	</div>
	<p class="quiet">The id comes from the name — <code>Jade</code> → <code>jade</code>.</p>

	<details>
		<summary>character (optional — recorded, not spoken)</summary>
		<div class="row">
			<label class="field grow"><span>language_code</span><input bind:value={create_language} spellcheck="false" /></label>
			<label class="field grow"><span>gender</span><input bind:value={create_gender} spellcheck="false" /></label>
			<label class="field grow"><span>age</span><input bind:value={create_age} spellcheck="false" /></label>
		</div>
		<div class="row">
			<label class="field grow"><span>accent</span><input bind:value={create_accent} spellcheck="false" /></label>
			<label class="field grow">
				<span>tone</span>
				<input bind:value={create_tone} spellcheck="false" placeholder="warm, dry" />
			</label>
		</div>
		<label class="field"><span>description</span><input bind:value={create_description} spellcheck="false" /></label>
		<p class="quiet">tone takes a word, or several comma-separated.</p>
	</details>

	{#if create_busy}
		<p class="quiet">creating — this computes the clip's RVQ codes, so it loads the stage…</p>
	{/if}
	{#if create_error}<Refusal error={create_error} />{/if}
	{#if create_note}<p class="quiet" data-play="created">{create_note}</p>{/if}
	{#if created}
		<p class="quiet">
			<code>{created.id}</code> · {created.name} · {created.kind} ·
			{facts_of(created)} · seed {created.seed} ·
			peak {created.peak_dbfs} dBFS · rms {created.rms_dbfs} dBFS
		</p>
	{/if}
</section>

<style>
	.clone {
		display: flex;
		flex-direction: column;
		gap: 0.45em;
	}
	.lead {
		margin: 0;
	}
	.row {
		display: flex;
		gap: 0.6em;
		align-items: flex-end;
		flex-wrap: wrap;
	}
	.row > * {
		margin: 0;
	}
	.field {
		display: block;
		margin: 0.4em 0;
	}
	.field > span {
		display: block;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.75;
	}
	.field input:not([type="file"]),
	.field textarea {
		display: block;
		width: 100%;
		box-sizing: border-box;
		font: inherit;
	}
	.grow {
		flex: 1 1 10em;
	}
	.store {
		align-items: center;
	}
	.store .go {
		font-weight: 600;
	}
	details {
		margin-top: 0.3em;
	}
	summary {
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
