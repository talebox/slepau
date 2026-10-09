<script>
	/**
	 * Audio — the room that speaks text through the Breeze TTS stage.
	 *
	 * The stage is routes on the operator's model server
	 * (`POST http://tarak:4040/v1/audio/speech` and the voice roster's four,
	 * `speech.js`'s header). There is no key and the server sends
	 * `Access-Control-Allow-Origin: *`, so the room dials it straight from
	 * the browser — no door, no knobs, no proxy (`speech.js::speech_url`).
	 *
	 * **One screen.** The room is full-bleed (`position: fixed; inset: 0`)
	 * and its own panes scroll, never the page: the act — type text, pick a
	 * voice, Speak, hear it — sits in the left column and every secondary
	 * surface lives in the right column's tab, each a fixed-height pane. The
	 * roster is a hundred rows; it is a bounded list with a search box
	 * (`speech.js::roster_search`) and its measured facts one compact line
	 * (`speech.js::facts_of`), so it can never add a page of height.
	 *
	 * **The act, in the composer.** The text, a native `<datalist>` picker
	 * over the roster's ids plus the ten speakers and the eleven aliases
	 * (searchable in every browser's own way, one line tall), Speak/Stop, the
	 * player and the download, and the refusal strip — a refusal is a result,
	 * not a crash: the status, the code, the endpoint's own words and what
	 * the code means (`speech.js::refusal_note`).
	 *
	 * **Behind the tabs.** *Voices* is the roster itself — search, the
	 * bounded list, fetch one by id (a deleted one answers with
	 * `deleted_at`), and delete (a tombstone; a built-in answers `403
	 * voice_is_builtin`). *Clone* is the one reference clip both doors share
	 * (judged by its own header, `speech.js::ref_check`): cloning the text
	 * above, and storing a voice through `POST /v1/audio/voices`. *Advanced*
	 * is the wire's least-touched knobs — `response_format`, `stream_format`,
	 * `chunk`, `instructions`, `cfg_scale`, `seed` — and the base URL is one
	 * line in the header, not a section of its own.
	 *
	 * **What was dropped, not hidden.** `model` has no control: the stage
	 * records any string and resolves one checkpoint ("one stage, one
	 * checkpoint"), so the field was a constant wearing a text box. The
	 * chat-shaped `stream` spelling has no control either: the room always
	 * spells `stream_format`. `speed` never had one — the stage accepts it
	 * absent or exactly `1.0`. The page owns the DOM, the fetch and the
	 * audio; the rules — the bodies, the WAV container raw PCM needs, the SSE
	 * frames, the roster as a picker and as a bounded search, the one
	 * reference clip both a clone and a create carry — are `speech.js`'s,
	 * celled in `speech.test.js`.
	 */
	import { onDestroy, onMount } from "svelte";
	import {
		body_of,
		create_body,
		DEFAULT_BASE,
		DEFAULT_VOICE,
		facts_of,
		FORMATS,
		FRAME_BYTES,
		frames_of,
		is_deletable,
		pcm_floats,
		ref_check,
		refusal_note,
		refusal_of,
		roster_of,
		roster_search,
		roster_url,
		SAMPLE_RATE,
		seconds_of,
		speaker_of,
		speech_url,
		splice_from_wire,
		sse_frame,
		sse_parse,
		stream_clip,
		streams_for,
		to_base64,
		voice_options,
		voice_url,
		wrap_wav,
	} from "./speech.js";

	let base = DEFAULT_BASE;
	let text = "Hello from the play page — the Breeze stage reads this out.";
	let voice = DEFAULT_VOICE;
	let groups = voice_options(null).groups;
	let roster_from = "";
	let roster_note = "";
	let rows = [];
	let q = "";
	let tab = "voices";

	let instructions = "";
	let seed = "42";
	let cfg = "1.0";
	let format = "wav";
	let stream = "audio";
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
	$: roster = roster_search(rows, q, 40);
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
		const body = body_of({
			input: text,
			voice: cloning ? "" : voice,
			instructions,
			response_format: format,
			stream_format: stream,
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
			// The refusal is recorded and the read runs on to its end: the
			// frames already in flight are the ones already heard, and a
			// `finish_stream` that asks `stream_clip` for the clip (which
			// answers null once `error` is set) is enough to keep the
			// promise — no abort, no new state, no silencing of the live
			// audio the listener is mid-way through.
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
	 * replayed and downloaded. A run the stage refused has no clip
	 * (`speech.js::stream_clip` answers null), so nothing here is minted — no
	 * URL, no name, no byte lines — and the refusal strip above is the whole
	 * answer. */
	function finish_stream() {
		live = false;
		const clip = stream_clip(pieces, error);
		if (!clip) return;
		if (!received) received = clip.pcm.byteLength;
		const wav = wrap_wav(clip.pcm);
		got_bytes = wav.byteLength;
		got_format = "wav";
		if (got_frames === 0) got_frames = Math.round(frames_of(clip.pcm.byteLength));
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
			create_note = `created ${created.id} — it is in the roster`;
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

	/** A unix-seconds stamp as a short date, for the profile a fetch lands. */
	function when(secs) {
		return secs ? new Date(secs * 1000).toISOString().replace("T", " ").slice(0, 16) : "—";
	}

	onDestroy(release);
</script>

<div class="room">
	<header class="bar">
		<a class="back" href="/play" title="back to the playground">← Play</a>
		<h1>Audio</h1>
		<label class="stage">
			<span class="sr">Base URL</span>
			<input bind:value={base} spellcheck="false" />
		</label>
		<button class="tiny" on:click={ask_stage} title="ask the roster again">↻</button>
		<span class="from" class:bad={!!roster_note} title={roster_note || "the roster answered"}>
			{#if roster_note}
				roster !
			{:else if roster_from === "endpoint"}
				{rows.length} voices
			{:else if roster_from === "fallback"}
				ten speakers
			{:else}
				…
			{/if}
		</span>
	</header>

	<main>
		<section class="say">
			<label class="text">
				<textarea bind:value={text} rows="3" placeholder="The words to speak"></textarea>
			</label>

			<div class="pick">
				<input
					class="who"
					list="voice-list"
					bind:value={voice}
					disabled={!!ref_b64}
					spellcheck="false"
					placeholder="S0…S9, an alias, or a roster id"
				/>
				<datalist id="voice-list">
					{#each groups as g}
						{#each g.options as o}
							<option value={o.value}>{voice_label(o)}</option>
						{/each}
					{/each}
				</datalist>
				<span class="note how">
					{#if ref_b64}
						cloning — the voice steps aside
					{:else if chosen_speaker}
						speaks as <b>{chosen_speaker}</b>
					{:else}
						a roster id, spoken from its own cached codes
					{/if}
				</span>
			</div>

			{#if ref_b64}
				<p class="chip">
					clone <b>{ref_name}</b> ({ref_info})
					<button class="tiny" on:click={clear_ref}>clear</button>
				</p>
			{/if}

			<div class="act">
				<button class="go" on:click={speak} disabled={busy}>Speak</button>
				{#if busy || live}
					<button on:click={stop}>Stop</button>
				{/if}
				{#if busy}
					<span class="note">working…</span>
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

			<div class="out">
				{#if live}
					<p class="note">
						streaming — {landed} bytes · {landed_frames} of {got_frames || "…"} frames ·
						{seconds_of(landed).toFixed(1)} s heard
					</p>
				{/if}
				{#if url}
					<audio bind:this={audio_el} src={url} controls preload="auto"></audio>
					<p class="note">
						{got_bytes} bytes as {got_format.toUpperCase()}
						{#if got_format === "flac"}
							· a FLAC body's bytes carry no sample count
						{:else}
							· {got_frames} frames · {got_seconds.toFixed(2)} s
							{#if received !== got_bytes}
								(the stage sent {received}; the WAV container adds {got_bytes - received})
							{/if}
						{/if}
						· <a href={url} download={name}>download {name}</a>
					</p>
					{#if got_chunks > 1}
						<p class="note">
							{got_chunks} chunks · {got_chunks - 1} splice(s) of 0.25 s = {splice}
							samples — not a whole number of 1920-sample frames.
						</p>
					{/if}
				{:else if !live && !busy && !error}
					<p class="note">Nothing yet — Speak puts the audio here.</p>
				{/if}
			</div>
		</section>

		<section class="side">
			<div class="tabs" role="tablist">
				<button
					role="tab"
					aria-selected={tab === "voices"}
					class:on={tab === "voices"}
					on:click={() => (tab = "voices")}>Voices</button
				>
				<button
					role="tab"
					aria-selected={tab === "clone"}
					class:on={tab === "clone"}
					on:click={() => (tab = "clone")}>Clone</button
				>
				<button
					role="tab"
					aria-selected={tab === "advanced"}
					class:on={tab === "advanced"}
					on:click={() => (tab = "advanced")}>Advanced</button
				>
			</div>

			<div class="panel">
				{#if tab === "voices"}
					<label class="find">
						<input bind:value={q} spellcheck="false" placeholder="search id, name or kind" />
					</label>
					{#if roster_note}<p class="bad">{roster_note}</p>{/if}
					<p class="note">
						{roster.total}
						{roster.total === 1 ? "voice" : "voices"}
						{#if roster.rows.length < roster.total}
							— showing {roster.rows.length}
						{/if}
						· a built-in is the floor (not deletable); yours
						tombstone here — and still answer by id.
					</p>
					{#if roster.rows.length}
						<ul class="roster">
							{#each roster.rows as r (r.id)}
								<li>
									<span class="nm">{r.name || r.id}</span>
									<code class="id">{r.id}</code>
									<span class="kind" class:mine={is_deletable(r)}>{r.kind}</span>
									{#if facts_of(r)}<span class="note facts">{facts_of(r)}</span>{/if}
									{#if is_deletable(r)}
										<button
											class="tiny"
											on:click={() => delete_voice(r.id)}
											title="tombstone this voice">delete</button
										>
									{/if}
								</li>
							{/each}
						</ul>
					{:else}
						<p class="note">No voice matches.</p>
					{/if}
					{#if lib_note}<p class="note">{lib_note}</p>{/if}
					{#if tombstone}
						<p class="note">
							<code>{tombstone.object}</code>: {tombstone.id} deleted —
							<code>deleted_at: {tombstone.deleted_at}</code>. The audio
							and the record stay on disk; the id stays reserved.
						</p>
					{/if}
					<details>
						<summary>fetch one by id</summary>
						<div class="row">
							<input bind:value={fetch_id} spellcheck="false" placeholder="afonso" />
							<button on:click={fetch_voice} disabled={!fetch_id.trim()}>Fetch</button>
						</div>
						{#if fetch_note}<p class="note">{fetch_note}</p>{/if}
						{#if fetched}
							<p class="note">
								<code>{fetched.id}</code> · {fetched.name} · {fetched.kind} ·
								<code>source: {fetched.source}</code> ·
								<code>deleted_at: {fetched.deleted_at ?? "null"}</code><br />
								{facts_of(fetched)} · seed {fetched.seed} · made
								{when(fetched.created_at)}
								{#if fetched.language_code}· {fetched.language_code}{/if}
								{#if fetched.gender}· {fetched.gender}{/if}
								{#if fetched.age}· {fetched.age}{/if}
								{#if fetched.accent}· {fetched.accent}{/if}
								{#if fetched.tone}
									· {Array.isArray(fetched.tone) ? fetched.tone.join("/") : fetched.tone}
								{/if}
							</p>
						{/if}
					</details>
				{:else if tab === "clone"}
					<p class="note">
						A clip of you (24 kHz mono RIFF/WAVE) and its exact words —
						it clones the text on the left (the picker steps aside), and it
						stores a voice in the roster.
					</p>
					<label class="field">
						<span>Reference clip</span>
						<input type="file" accept=".wav,audio/wav,audio/*" on:change={pick_ref} />
					</label>
					{#if ref_name}
						<p class="note">
							<b>{ref_name}</b>{#if ref_info} — {ref_info}{/if}
							<button class="tiny" on:click={clear_ref}>clear</button>
						</p>
					{/if}
					{#if ref_reason}
						<p class="bad">
							That clip is {ref_reason} — the stage wants a 24 kHz mono
							RIFF/WAVE. Nothing will be sent.
						</p>
					{/if}
					<label class="field">
						<span>Reference transcript</span>
						<textarea bind:value={ref_text} rows="2" placeholder="Exactly what the clip says"></textarea>
					</label>
					{#if ref_b64 && !ref_text.trim()}
						<p class="note">
							Cloning needs the clip's exact transcript with it — a voice is
							in-context continuation, so without one the endpoint answers
							<code>missing_reference</code> (create:
							<code>ref_text_required</code>).
						</p>
					{/if}

					<h3>Store it as a voice</h3>
					<div class="row">
						<label class="field grow">
							<span>Name</span>
							<input bind:value={create_name} spellcheck="false" placeholder="Jade" />
						</label>
						<button on:click={create_voice} disabled={create_busy || !ref_b64}>
							Store this voice
						</button>
					</div>
					<p class="note">The id comes from the name — <code>Jade</code> → <code>jade</code>.</p>
					<details>
						<summary>character (optional — recorded, not spoken)</summary>
						<div class="row">
							<label class="field grow">
								<span>language_code</span>
								<input bind:value={create_language} size="6" spellcheck="false" />
							</label>
							<label class="field grow">
								<span>gender</span>
								<input bind:value={create_gender} size="8" spellcheck="false" />
							</label>
							<label class="field grow">
								<span>age</span>
								<input bind:value={create_age} size="8" spellcheck="false" />
							</label>
						</div>
						<div class="row">
							<label class="field grow">
								<span>accent</span>
								<input bind:value={create_accent} size="10" spellcheck="false" />
							</label>
							<label class="field grow">
								<span>tone</span>
								<input bind:value={create_tone} size="16" spellcheck="false" placeholder="warm, dry" />
							</label>
						</div>
						<label class="field">
							<span>description</span>
							<input bind:value={create_description} spellcheck="false" />
						</label>
						<p class="note">tone takes a word, or several comma-separated.</p>
					</details>
					{#if create_busy}
						<p class="note">creating — this computes the clip's RVQ codes, so it loads the stage…</p>
					{/if}
					{#if create_note}<p class="note">{create_note}</p>{/if}
					{#if created}
						<p class="note">
							<code>{created.id}</code> · {created.name} · {created.kind} ·
							{facts_of(created)} · seed {created.seed} ·
							peak {created.peak_dbfs} dBFS · rms {created.rms_dbfs} dBFS
						</p>
					{/if}
				{:else}
					<div class="row">
						<fieldset>
							<legend>response_format</legend>
							{#each FORMATS as f}
								<label class="inline">
									<input type="radio" bind:group={format} value={f} on:change={() => pick_format(f)} />
									{f}
								</label>
							{/each}
							<p class="note">
								wav is a RIFF body, flac a lossless stream, pcm raw s16le —
								wrapped into a WAV here, so all three play and download.
							</p>
						</fieldset>
						<fieldset>
							<legend>stream_format</legend>
							<label class="inline"><input type="radio" bind:group={stream} value="audio" /> audio — one body</label>
							<label class="inline">
								<input type="radio" bind:group={stream} value="sse" disabled={!streams.includes("sse")} />
								sse — a frame per 80 ms, played as it lands
							</label>
							{#if !streams.includes("sse")}
								<p class="note">
									wav/flac have no total a delta stream could head, so sse
									is not offered for them.
								</p>
							{/if}
						</fieldset>
					</div>
					<label class="inline">
						<input type="checkbox" bind:checked={chunk} />
						<code>chunk</code> — split a long text at sentence boundaries,
						then clauses, then words, and speak the chunks in order on the
						one turn (between two, exactly 0.25 s of silence).
					</label>
					<label class="field">
						<span>instructions</span>
						<input bind:value={instructions} placeholder="design/direction — a cfg_scale other than 1.0 needs one" />
					</label>
					<div class="row">
						<label class="field grow">
							<span>cfg_scale</span>
							<input bind:value={cfg} size="6" spellcheck="false" />
						</label>
						<label class="field grow">
							<span>seed</span>
							<input bind:value={seed} size="6" spellcheck="false" />
						</label>
					</div>
					<p class="note">
						The two spellings are sent as <code>stream_format</code>: the
						chat-shaped <code>stream</code> alias has no control. No
						<code>speed</code> knob either — the stage takes it absent or
						exactly <code>1.0</code>. No <code>model</code> field: the
						stage records any string and resolves one checkpoint.
					</p>
				{/if}
			</div>
		</section>
	</main>
</div>

<style>
	/* Full-bleed and fixed: the room owns the viewport, its panes scroll
	   inside it, and the page itself never can. Strips is the precedent. */
	.room {
		position: fixed;
		inset: 0;
		display: flex;
		flex-direction: column;
	}
	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip: rect(0 0 0 0);
	}
	.bar {
		flex: 0 0 auto;
		display: flex;
		align-items: center;
		gap: 0.5em;
		padding: 0.45em 0.7em;
		border-bottom: 1px solid var(--border, #ccc);
		white-space: nowrap;
		overflow: hidden;
	}
	.bar h1 {
		font-size: 1.05em;
		margin: 0;
	}
	.back {
		text-decoration: none;
		opacity: 0.75;
	}
	.stage {
		flex: 1 1 auto;
		min-width: 0;
	}
	.stage input {
		display: block;
		width: 100%;
		min-width: 0;
		box-sizing: border-box;
		font: inherit;
		font-size: 0.85em;
		padding: 0.15em 0.4em;
	}
	.from {
		font-size: 0.8em;
		opacity: 0.7;
	}
	.bad {
		color: var(--tone-bad, #b00);
	}
	main {
		flex: 1 1 auto;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 24em);
		gap: 0.9em;
		padding: 0.7em 0.8em;
	}
	.say,
	.side {
		min-height: 0;
		min-width: 0;
	}
	.say {
		display: flex;
		flex-direction: column;
		gap: 0.5em;
		overflow-y: auto;
	}
	/* The composer's rows keep their height and the pane scrolls instead: a
	   refusal must never squash the player out of existence. */
	.say > * {
		flex: 0 0 auto;
	}
	.side {
		display: flex;
		flex-direction: column;
	}
	.tabs {
		flex: 0 0 auto;
		display: flex;
		gap: 0.2em;
		border-bottom: 1px solid var(--border, #ccc);
	}
	.tabs button {
		font: inherit;
		background: none;
		border: 0;
		border-bottom: 2px solid transparent;
		padding: 0.35em 0.7em;
		opacity: 0.7;
		cursor: pointer;
	}
	.tabs button.on {
		opacity: 1;
		font-weight: bold;
		border-bottom-color: currentColor;
	}
	.panel {
		flex: 1 1 auto;
		min-height: 0;
		overflow-y: auto;
		padding: 0.5em 0.1em 1em;
	}
	.panel h3 {
		font-size: 0.95em;
		margin: 1em 0 0.3em;
	}
	.panel details {
		margin-top: 0.7em;
	}
	.panel summary {
		cursor: pointer;
		opacity: 0.8;
	}
	textarea,
	input:not([type="radio"]):not([type="checkbox"]):not([type="file"]),
	select {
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
		flex: 1 1 14em;
		margin: 0;
	}
	legend {
		padding: 0 0.3em;
		opacity: 0.7;
	}
	.note {
		opacity: 0.7;
		margin: 0.3em 0;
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
		margin: 0.5em 0;
	}
	.field > span {
		opacity: 0.7;
		font-size: 0.9em;
	}
	.grow {
		flex: 1 1 10em;
	}
	.inline {
		display: flex;
		gap: 0.4em;
		align-items: baseline;
	}
	.pick input {
		width: 100%;
	}
	.chip {
		margin: 0;
		padding: 0.2em 0.5em;
		background: color-mix(in srgb, currentColor 8%, transparent);
		border-radius: 3px;
	}
	.act {
		display: flex;
		align-items: center;
		gap: 0.6em;
	}
	button.go {
		font-weight: bold;
	}
	.out {
		min-height: 0;
	}
	audio {
		width: 100%;
		margin: 0.3em 0;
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
	.find {
		display: block;
		margin: 0.4em 0;
	}
	ul.roster {
		list-style: none;
		margin: 0.3em 0;
		padding: 0;
	}
	ul.roster li {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.4em;
		padding: 0.2em 0;
		border-bottom: 1px solid var(--border, #ccc);
	}
	ul.roster .nm {
		font-weight: 500;
	}
	ul.roster .id {
		opacity: 0.7;
		font-size: 0.85em;
	}
	ul.roster .kind {
		font-size: 0.75em;
		opacity: 0.6;
		border: 1px solid currentColor;
		border-radius: 3px;
		padding: 0 0.3em;
	}
	ul.roster .kind.mine {
		opacity: 0.9;
	}
	ul.roster .facts {
		margin-left: auto;
		font-size: 0.8em;
		white-space: nowrap;
	}
	button.tiny {
		font-size: 0.85em;
		padding: 0.1em 0.4em;
	}
	/* The thumb, not the mouse: a control under a finger gets a real target.
	   The type does not shrink to make room for one. */
	@media (pointer: coarse) {
		button {
			min-height: 2.75em;
		}
		button.tiny {
			min-height: 2.4em;
			padding: 0.2em 0.6em;
		}
	}
	/* The phone: one column. The composer takes what it needs (and shrinks
	   and scrolls rather than push the page), the tab's pane takes the rest. */
	@media (max-width: 44em) {
		main {
			display: flex;
			flex-direction: column;
			gap: 0.5em;
			padding: 0.5em;
		}
		.say {
			flex: 0 1 auto;
		}
		.side {
			flex: 1 1 0;
		}
	}
</style>
