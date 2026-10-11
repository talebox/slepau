<script>
	/**
	 * Clone — the reference clip's one home, and the voice it becomes.
	 *
	 * A dropped file and a finished microphone recording land in the same place
	 * (`land_ref`) **exactly as they came**: tarak takes any container or codec
	 * for `ref_audio` and resamples server-side, so there is nothing to decode,
	 * downmix, resample or re-container here — the recorded WebM/Opus blob and
	 * the dropped file are base64'd and posted (`POST /v1/audio/voices`). The
	 * only things the page still owes are an empty clip and a name; the server
	 * owns the rest (its `reference_too_long`, its decoders).
	 *
	 * A clip alone is enough. The transcript is optional — the server derives
	 * it by ASR when `ref_text` is absent (`speech.js::create_body`) — so the
	 * Store button wants the clip and nothing else, and the created record's
	 * own `ref_text` (the derived words) is what the room shows back.
	 *
	 * It never changes what Speak sends — that is always the composer's picked
	 * voice. The component owns the capture, the fetch and the DOM; the room
	 * only hears that one landed (`on_created`), so it can ask the roster
	 * again.
	 */
	import { onDestroy } from "svelte";
	import { create_body, facts_of, mic_refusal, refusal_of, roster_url, to_base64 } from "./speech.js";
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
	 *  recording — exactly as recorded; the page only refuses the empty one. */
	function land_ref(name, bytes, type = "") {
		ref_name = name;
		if (!bytes?.byteLength) {
			ref_b64 = "";
			ref_info = "";
			ref_reason = "empty — nothing to send";
			return;
		}
		ref_b64 = to_base64(bytes);
		ref_reason = "";
		ref_info = `${(bytes.byteLength / 1024).toFixed(0)} KB · ${type || "audio"} — posted as recorded`;
		if (!create_name) create_name = name.replace(/\.[^.]+$/, "");
	}

	/** A dropped clip. */
	async function pick_ref(event) {
		const file = event.target.files?.[0];
		if (!file) return;
		land_ref(file.name, new Uint8Array(await file.arrayBuffer()), file.type);
	}

	/** Record → stop → the clip is in hand, the blob as `MediaRecorder` made
	 *  it (Opus in WebM, MP4 on Safari) — no decode step at all. The mic needs
	 *  a secure context: over plain http from another host the browser offers
	 *  no `mediaDevices`, so the control says why (`speech.js::mic_refusal`)
	 *  instead of looking dead — as it does for a refused permission. */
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

	/** The recording's bytes land exactly where a dropped file does — the same
	 *  `land_ref`, posted as the blob `MediaRecorder` produced. */
	async function land_recording() {
		recording = false;
		const chunks = rec_chunks;
		rec_chunks = [];
		recorder = null;
		stop_stream();
		if (!chunks.length) return;
		const type = chunks[0].type || "audio/webm";
		const blob = new Blob(chunks, { type });
		try {
			const name = `microphone.${/mp4|m4a/.test(type) ? "m4a" : "webm"}`;
			land_ref(name, new Uint8Array(await blob.arrayBuffer()), type);
		} catch (e) {
			record_error = {
				status: 0,
				code: "record_failed",
				message: `${e?.name ?? "the browser"} would not read the recording — ${e?.message ?? "no reason given"}`,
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

	/** Create a voice through `POST /v1/audio/voices` from the clip already on
	 *  the page, the transcript when one was typed, and any character fields.
	 *  With no transcript the server derives one by ASR, so the clip is the
	 *  only requirement. This is the one path that encodes a reference here, so
	 *  it loads the stage — say so while it works. */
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
			create_note =
				`created ${created.id} — it is in the roster` +
				(ref_text.trim() ? "" : " — its transcript was derived by ASR");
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
		A clip of you, stored as a voice you then pick from the roster like any
		other. Drop one or record one; either lands as it came — tarak takes any
		container or codec and resamples itself. It never changes what Speak sends.
	</p>

	<div class="row">
		<label class="field grow">
			<span>Reference clip — any container (WebM, WAV, MP3, FLAC…)</span>
			<input type="file" accept="audio/*,.wav,.webm,.mp3,.flac,.m4a,.ogg" on:change={pick_ref} />
		</label>
		<button
			class="tiny"
			on:click={recording ? stop_recording : start_recording}
			title="record a clip — the browser's own WebM/Opus is posted as recorded"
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
		<p class="bad" data-play="ref-reason">That clip is {ref_reason}. Nothing will be sent.</p>
	{/if}

	<label class="field">
		<span>Reference transcript — optional; exactly what the clip says</span>
		<textarea bind:value={ref_text} rows="2" placeholder="Leave it empty and the server derives it"></textarea>
	</label>

	<div class="row store">
		<label class="field grow">
			<span>Name</span>
			<input bind:value={create_name} spellcheck="false" placeholder="Jade" />
		</label>
		<button
			class="go"
			data-play="store"
			on:click={create_voice}
			disabled={create_busy || !ref_b64}>Store this voice</button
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
		{#if created.ref_text}
			<p class="quiet" data-play="created-text">
				transcript: “{created.ref_text}” — <span class="quiet">derived by the server</span>
			</p>
		{/if}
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
