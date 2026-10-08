<script>
	/**
	 * Audio — the room that speaks text through the Breeze TTS stage.
	 *
	 * The stage is routes on the operator's model server
	 * (`POST http://tarak:4040/v1/audio/speech` and the voice roster's four,
	 * `speech.js`'s header). There is no key and the server sends
	 * `Access-Control-Allow-Origin: *`, so the room dials it straight from
	 * the browser — no door, no knobs, no proxy (`speech.js::speech_url`).
	 * Every field the speech route's own table renders is on the page: the
	 * text, the model, the voice — the roster's ids, the ten speakers and the
	 * eleven aliases the server maps onto them (`speech.js::voice_options`),
	 * with the ten as the fallback when the roster will not answer — the
	 * instructions, `cfg_scale`, `seed`, `response_format` (`wav`, `flac`,
	 * `pcm`), the stream choice (`stream_format` or the chat-shaped `stream`),
	 * `chunk`, and a clone reference. `speed` has no control: it is sent only
	 * at exactly `1.0` and the page sends none.
	 *
	 * A second section is the roster itself: create a voice from the clip and
	 * transcript, list it with its measured facts, fetch one by id (a deleted
	 * one answers with `deleted_at`), and delete a user voice — a tombstone,
	 * with a built-in's `403 voice_is_builtin` shown as itself.
	 *
	 * The page owns the DOM, the fetch and the audio; the rules — the bodies,
	 * the WAV container raw PCM needs, the SSE frames, the roster's rows as a
	 * picker, the one reference clip both a clone and a create carry — are
	 * `speech.js`'s, celled in `speech.test.js`. So a `pcm` body is wrapped
	 * here into the RIFF container it lacks before it plays, an `sse` body is
	 * decoded frame by frame into a 24 kHz `AudioContext` while the rest is
	 * still in flight, and a refusal is shown as what it is: status, code, the
	 * endpoint's own message, and what that code means here
	 * (`speech.js::refusal_note`) — a result, not a crash.
	 */
	import { onDestroy, onMount } from "svelte";
	import {
		body_of,
		create_body,
		DEFAULT_BASE,
		DEFAULT_MODEL,
		DEFAULT_VOICE,
		FORMATS,
		FRAME_BYTES,
		frames_of,
		is_deletable,
		pcm_floats,
		ref_check,
		refusal_note,
		refusal_of,
		roster_of,
		roster_url,
		SAMPLE_RATE,
		seconds_of,
		speaker_of,
		speech_url,
		splice_from_wire,
		sse_frame,
		sse_parse,
		streams_for,
		to_base64,
		voice_options,
		voice_url,
		wrap_wav,
	} from "./speech.js";

	let base = DEFAULT_BASE;
	let text = "Hello from the play page — the Breeze stage reads this out.";
	let model = DEFAULT_MODEL;
	let voice = DEFAULT_VOICE;
	let groups = voice_options(null).groups;
	let roster_from = "";
	let roster_note = "";
	let rows = [];

	let instructions = "";
	let seed = "42";
	let cfg = "1.0";
	let format = "wav";
	let stream = "audio";
	let stream_alias = false;
	let chunk = true;

	let ref_name = "";
	let ref_info = "";
	let ref_reason = "";
	let ref_b64 = "";
	let ref_text = "";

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

	let fetch_id = "";
	let fetched = null;
	let fetch_note = "";
	let lib_note = "";
	let tombstone = null;

	let busy = false;
	let live = false;
	let landed = 0;
	let received = 0;
	let got_bytes = 0;
	let got_frames = 0;
	let got_chunks = 0;
	let got_format = "";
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
	$: chosen_speaker = speaker_of(voice);
	$: splice = got_chunks > 1 ? splice_from_wire(got_frames, received / 2) : 0;

	/** The picker's own label for one offered voice: the aliases show where
	 * they land, and a roster row says whether it is the floor or yours. */
	function voice_label(o) {
		if (o.kind === "alias") return `${o.name} → ${o.maps_to}`;
		if (o.kind === "builtin") return `${o.name} (${o.value}) · built-in`;
		if (o.kind === "user") return `${o.name} (${o.value}) · yours`;
		return o.value;
	}

	/** The roster, and — said either way — where it came from
	 * (`speech.js::roster_of`): the endpoint's rows, or the ten published
	 * speakers when the call fails. The same answer fills the picker and the
	 * library's list. */
	async function ask_stage() {
		roster_note = "";
		let payload = null;
		try {
			const res = await fetch(roster_url(base));
			roster_note = res.ok ? "" : `the roster answered ${res.status}`;
			if (res.ok) payload = await res.json();
		} catch (e) {
			roster_note = e?.message ?? "could not reach the stage";
		}
		const got = voice_options(payload);
		groups = got.groups;
		roster_from = got.from;
		rows = roster_of(payload).rows;
		if (!groups.some((g) => g.options.some((o) => o.value === voice))) voice = DEFAULT_VOICE;
	}
	onMount(ask_stage);

	/** The picker cannot offer `wav`/`flac` + `sse` — the endpoint refuses the
	 * combination by name — so a format that cannot carry the chosen stream
	 * falls back to one that can. */
	function pick_format(next) {
		format = next;
		if (!streams_for(next).includes(stream)) stream = "audio";
	}

	/** A dropped clip, judged by its own header before it is ever base64'd:
	 * the page says "not a RIFF/WAVE", "not 24 kHz", "not mono" in its own
	 * words (`speech.js::ref_check`), which is the `invalid_audio` the stage
	 * would name anyway. The same check and clip serve a clone and a create. */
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
		if (!create_name) create_name = file.name.replace(/\.[^.]+$/, "");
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
		got_chunks = 0;
		got_format = "";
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
		const stream_fields = stream_alias
			? { stream: stream === "sse" }
			: { stream_format: stream };
		const body = body_of({
			input: text,
			model,
			voice: cloning ? "" : voice,
			instructions,
			response_format: format,
			...stream_fields,
			chunk,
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
				error = refusal_of(res.status, await read_json(res));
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

	/** A refusal body is JSON when it can be, plain text otherwise. */
	async function read_json(res) {
		const raw = await res.text();
		try {
			return JSON.parse(raw);
		} catch {
			return raw;
		}
	}

	/** One body: `wav` plays as it came; `flac` is a file too; `pcm` is raw
	 * s16le and is wrapped into the RIFF container it lacks, so all three end
	 * as something that plays and downloads. A FLAC body's own sample count
	 * is not in its bytes, so no frame count is claimed for it. */
	async function read_body(res) {
		const raw = new Uint8Array(await res.arrayBuffer());
		received = raw.byteLength;
		got_format = format;
		if (format === "pcm") {
			const wav = wrap_wav(raw);
			got_bytes = wav.byteLength;
			got_frames = Math.round(frames_of(Math.max(0, wav.byteLength - 44)));
			url = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }));
			name = "speech.wav";
		} else if (format === "flac") {
			got_bytes = raw.byteLength;
			got_frames = 0;
			url = URL.createObjectURL(new Blob([raw], { type: "audio/flac" }));
			name = "speech.flac";
		} else {
			got_bytes = raw.byteLength;
			got_frames = Math.round(frames_of(Math.max(0, raw.byteLength - 44)));
			url = URL.createObjectURL(new Blob([raw], { type: "audio/wav" }));
			name = "speech.wav";
		}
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
			if (frame.samples != null) received = frame.samples * 2;
			if (frame.chunks != null) got_chunks = frame.chunks;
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
		if (!received) received = total;
		const wav = wrap_wav(all);
		got_bytes = wav.byteLength;
		got_format = "wav";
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

	/** Create a voice through `POST /v1/audio/voices` from the clip and its
	 * transcript already on the page, plus any character fields. This is the
	 * one path that encodes a reference here, so it loads the stage — say so
	 * while it works. */
	async function create_voice() {
		create_busy = true;
		created = null;
		create_note = "";
		const tone = create_tone.includes(",")
			? create_tone.split(",").map((s) => s.trim()).filter(Boolean)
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
				error = refusal_of(res.status, await read_json(res));
				return;
			}
			created = await res.json();
			create_note = `created ${created.id} — it is in the roster below`;
			await ask_stage();
		} catch (e) {
			error = { status: 0, code: "unreachable", message: `${roster_url(base)} — ${e?.message ?? e}` };
		} finally {
			create_busy = false;
		}
	}

	/** One profile by id, `GET /v1/audio/voices/{id}` — a **deleted** voice is
	 * answered with its `deleted_at` set rather than a `404`, because the
	 * record still genuinely exists. */
	async function fetch_voice() {
		fetched = null;
		fetch_note = "";
		error = null;
		try {
			const res = await fetch(voice_url(base, fetch_id.trim()));
			if (!res.ok) {
				error = refusal_of(res.status, await read_json(res));
				return;
			}
			fetched = await res.json();
			if (fetched.deleted_at) fetch_note = "a tombstone — deleted, and still answered";
		} catch (e) {
			error = { status: 0, code: "unreachable", message: `${voice_url(base, fetch_id)} — ${e?.message ?? e}` };
		}
	}

	/** Delete one voice: a tombstone, not an unlink — its audio and record stay
	 * on disk, its id stays reserved, and a built-in answers `403
	 * voice_is_builtin` (the floor, shown as itself). */
	async function delete_voice(id) {
		tombstone = null;
		lib_note = "";
		error = null;
		try {
			const res = await fetch(voice_url(base, id), { method: "DELETE" });
			if (!res.ok) {
				error = refusal_of(res.status, await read_json(res));
				return;
			}
			tombstone = await res.json();
			lib_note = `${id} is tombstoned — gone from the list, still answered by id`;
			await ask_stage();
		} catch (e) {
			error = { status: 0, code: "unreachable", message: `${voice_url(base, id)} — ${e?.message ?? e}` };
		}
	}

	/** A unix-seconds stamp as a short date, for the measured facts. */
	function when(secs) {
		return secs ? new Date(secs * 1000).toISOString().replace("T", " ").slice(0, 16) : "—";
	}

	onDestroy(release);
</script>

<div class="play-room">
	<h1>Audio</h1>
	<p>
		Text out loud, through the Breeze stage on
		<code>tarak:4040</code> — dialled straight from this page, every field
		the speech route's own table renders, plus the voice roster. A refusal
		here is a result, not a crash: the status, the code, the endpoint's own
		words and what the code means stay on screen.
	</p>

	<section>
		<h2>The stage</h2>
		<div class="row">
			<label class="grow">
				Base URL
				<input bind:value={base} spellcheck="false" />
			</label>
			<button on:click={ask_stage}>Ask for the roster</button>
		</div>
		<p class="note">
			{#if roster_from === "endpoint"}
				{rows.length} voices from the roster
				(<code>GET /v1/audio/voices</code>).
			{:else if roster_from === "fallback"}
				The roster did not answer — the ten published speakers, S0–S9.
			{:else}
				Asking the roster…
			{/if}
			{#if roster_note}<span class="bad"> {roster_note}</span>{/if}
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
					{#each groups as g}
						<optgroup label={g.label}>
							{#each g.options as o}
								<option value={o.value}>{voice_label(o)}</option>
							{/each}
						</optgroup>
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
		<p class="note">
			The aliases (<code>alloy</code>, <code>nova</code>, …) are the
			<b>server's own</b> mapping onto the same ten speakers —
			<code>alloy</code>→S0, <code>nova</code>→S4, <code>verse</code>→S9 —
			not OpenAI's voices.
			{#if chosen_speaker}
				<b>{voice}</b> speaks as <b>{chosen_speaker}</b>.
			{:else}
				<b>{voice}</b> is a roster id, spoken from its own cached codes.
			{/if}
		</p>
		<label>
			Instructions
			<input bind:value={instructions} placeholder="design/direction — a value other than 1.0 above needs one" />
		</label>
		<p class="note">
			No speed knob: the stage accepts <code>speed</code> absent or exactly
			<code>1.0</code> (a real speed would be a pitch-preserving
			time-stretch, not built there), so this page sends none.
		</p>
	</section>

	<section>
		<h2>Format</h2>
		<div class="row">
			<fieldset>
				<legend>response_format</legend>
				{#each FORMATS as f}
					<label>
						<input type="radio" bind:group={format} value={f} on:change={() => pick_format(f)} />
						{f}
						{#if f === "wav"}— the default: a RIFF body{/if}
						{#if f === "flac"}— a lossless FLAC stream{/if}
						{#if f === "pcm"}— raw s16le, wrapped into a WAV here{/if}
					</label>
				{/each}
			</fieldset>
			<fieldset>
				<legend>stream</legend>
				<label><input type="radio" bind:group={stream} value="audio" /> audio — one body</label>
				<label>
					<input type="radio" bind:group={stream} value="sse" disabled={!streams.includes("sse")} />
					sse — one frame per 80 ms, played as it lands
					{#if !streams.includes("sse")}<span class="note"> (wav/flac have no total to head)</span>{/if}
				</label>
				<label>
					<input type="checkbox" bind:checked={stream_alias} />
					spell it with <code>stream</code> (the chat-shaped alias)
				</label>
			</fieldset>
		</div>
	</section>

	<section>
		<h2>Chunking</h2>
		<label class="inline">
			<input type="checkbox" bind:checked={chunk} />
			<code>chunk</code> — split a long text at sentence boundaries (then
			clauses, then words) and speak the chunks in order on the one turn.
		</label>
		<p class="note">
			Between two chunks the stage writes exactly <b>0.25 s</b> of silence —
			6000 samples of s16le zeros, 3.125 of its 80 ms frames — as raw
			samples, so the splice is deliberately <b>not</b> frame-aligned.
			<code>chunk: false</code> sends the whole text as one turn and
			refuses by name what does not fit.
		</p>
	</section>

	<section>
		<h2>Reference clip</h2>
		<p class="note">
			A clip of you (24 kHz mono RIFF/WAVE) and its exact words. It serves
			two doors: clone it for the text above (the picker then steps aside —
			a clone needs no <code>voice</code>), and store it in the roster as a
			voice below. The same 24 kHz mono RIFF/WAVE is required by both.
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
					Cloning needs the clip's exact transcript with it — a voice is
					in-context continuation, so without one the endpoint answers
					<code>missing_reference</code> (create: <code>ref_text_required</code>).
				</p>
			{/if}
		{/if}
	</section>

	<section>
		<h2>Voice library</h2>
		<p class="note">
			The roster is a directory of directories; a voice is <b>built-in</b>
			(the operator's default roster, the product's floor — it cannot be
			deleted) or <b>yours</b> (created here, deletable). Deleted voices
			are absent from this list and nowhere else: <code>GET
			/v1/audio/voices/&#123;id&#125;</code> still answers one with its
			<code>deleted_at</code>, and its id stays reserved.
		</p>

		<h3>Create from the clip above</h3>
		<div class="row">
			<label>
				Name
				<input bind:value={create_name} spellcheck="false" placeholder="Jade" />
			</label>
			<label>
				language_code
				<input bind:value={create_language} size="6" spellcheck="false" />
			</label>
			<label>
				gender
				<input bind:value={create_gender} size="8" spellcheck="false" />
			</label>
			<label>
				age
				<input bind:value={create_age} size="8" spellcheck="false" />
			</label>
		</div>
		<div class="row">
			<label>
				accent
				<input bind:value={create_accent} size="10" spellcheck="false" />
			</label>
			<label>
				tone
				<input bind:value={create_tone} size="16" spellcheck="false" placeholder="warm, dry" />
			</label>
			<label class="grow">
				description
				<input bind:value={create_description} spellcheck="false" />
			</label>
		</div>
		<p class="note">tone takes a word, or several comma-separated.</p>
		<div class="row">
			<button on:click={create_voice} disabled={create_busy || !ref_b64}>
				Store this voice
			</button>
			{#if create_busy}
				<span class="note">creating — this computes the clip's RVQ codes, so it loads the stage…</span>
			{/if}
		</div>
		{#if create_note}<p class="note">{create_note}</p>{/if}
		{#if created}
			<p class="note">
				<code>{created.id}</code> · {created.name} · {created.kind} ·
				{created.frames} frames · {created.duration_s} s ·
				peak {created.peak_dbfs} dBFS · rms {created.rms_dbfs} dBFS
			</p>
		{/if}

		<h3>The roster</h3>
		{#if lib_note}<p class="note">{lib_note}</p>{/if}
		{#if tombstone}
			<p class="note">
				<code>{tombstone.object}</code>: {tombstone.id} deleted —
				<code>deleted: {String(tombstone.deleted)}</code>,
				<code>deleted_at: {tombstone.deleted_at}</code>. The audio and the
				record stay on disk.
			</p>
		{/if}
		{#if rows.length}
			<div class="scroll">
				<table>
					<thead>
						<tr>
							<th>id</th><th>name</th><th>kind</th><th>frames</th>
							<th>s</th><th>peak</th><th>rms</th><th>created</th><th></th>
						</tr>
					</thead>
					<tbody>
						{#each rows as r (r.id)}
							<tr>
								<td><code>{r.id}</code></td>
								<td>{r.name}</td>
								<td>{r.kind}</td>
								<td>{r.frames ?? "—"}</td>
								<td>{r.duration_s ?? "—"}</td>
								<td>{r.peak_dbfs ?? "—"}</td>
								<td>{r.rms_dbfs ?? "—"}</td>
								<td>{when(r.created_at)}</td>
								<td>
									<button
										class="tiny"
										title={is_deletable(r) ? "tombstone this voice" : "built-in: 403 voice_is_builtin"}
										on:click={() => delete_voice(r.id)}
									>
										Delete
									</button>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{:else}
			<p class="note">No voices in the list (the roster is empty, or did not answer).</p>
		{/if}

		<h3>Fetch one by id</h3>
		<div class="row">
			<label class="grow">
				id
				<input bind:value={fetch_id} spellcheck="false" placeholder="afonso" />
			</label>
			<button on:click={fetch_voice} disabled={!fetch_id.trim()}>Fetch</button>
		</div>
		{#if fetch_note}<p class="note">{fetch_note}</p>{/if}
		{#if fetched}
			<p class="note">
				<code>{fetched.id}</code> · {fetched.name} · {fetched.kind} ·
				<code>source: {fetched.source}</code> ·
				<code>deleted_at: {fetched.deleted_at ?? "null"}</code><br />
				{fetched.frames} frames · {fetched.duration_s} s ·
				peak {fetched.peak_dbfs} dBFS · rms {fetched.rms_dbfs} dBFS ·
				seed {fetched.seed}
				{#if fetched.language_code}· {fetched.language_code}{/if}
				{#if fetched.gender}· {fetched.gender}{/if}
				{#if fetched.age}· {fetched.age}{/if}
				{#if fetched.accent}· {fetched.accent}{/if}
				{#if fetched.tone}· {Array.isArray(fetched.tone) ? fetched.tone.join("/") : fetched.tone}{/if}
			</p>
		{/if}
	</section>

	<div class="row">
		<button class="go" on:click={speak} disabled={busy}>Speak</button>
		{#if busy || live}
			<button on:click={stop}>Stop</button>
		{/if}
	</div>

	{#if error}
		<div class="refusal">
			<p>
				<b>{error.status === 0 ? "stream" : error.status}</b>
				{#if error.code}<code>{error.code}</code>{/if}
				{error.message}
			</p>
			{#if refusal_note(error.code)}
				<p class="note">{refusal_note(error.code)}</p>
			{/if}
		</div>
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
				{got_bytes} bytes as a playable {got_format.toUpperCase()}
				{#if got_format === "flac"}
					· the stage's own sample count is not in a FLAC body's bytes
				{:else}
					· {got_frames} frames · {got_seconds.toFixed(2)} s
					{#if received !== got_bytes}
						(the stage sent {received}; the WAV container adds {got_bytes - received} bytes)
					{/if}
				{/if}
			</p>
			{#if got_chunks > 1}
				<p class="note">
					{got_chunks} chunks on the one turn, {got_chunks - 1} splice(s) of
					0.25 s each = {splice} samples of silence. That is not a whole
					number of 1920-sample frames — samples − frames×1920 = {splice}.
				</p>
			{/if}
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
	h3 {
		font-size: 0.95em;
		margin: 1em 0 0.3em;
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
	input:not([type="radio"]):not([type="checkbox"]):not([type="file"]),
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
	fieldset label,
	label.inline {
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
	.refusal p {
		margin: 0.2em 0;
	}
	.refusal code {
		margin-right: 0.4em;
	}
	.scroll {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.9em;
	}
	th,
	td {
		text-align: left;
		padding: 0.2em 0.4em;
		border-bottom: 1px solid var(--border, #ccc);
		white-space: nowrap;
	}
	th {
		opacity: 0.7;
		font-weight: normal;
	}
	button.tiny {
		font-size: 0.85em;
		padding: 0.1em 0.4em;
	}
	button.go {
		font-weight: bold;
	}
	audio {
		width: 100%;
		margin: 0.4em 0;
	}
</style>
