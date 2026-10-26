<script>
	/**
	 * Audio — the room that speaks text through the Breeze TTS stage, sings a
	 * song, and holds a whole voice conversation open.
	 *
	 * **The room, not the machinery.** This file is the layout and the state
	 * wiring: the two columns, the header, the tabs, the state the pieces
	 * share, and the fetch that turns a Speak into an answer. Everything with
	 * an idea of its own is a component beside it — `Composer.svelte` (the
	 * words, the voice, Speak), `Answer.svelte` (the result and its refusal),
	 * `Voices.svelte` (the roster, its rows, its profile), `Clone.svelte` (the
	 * reference clip and the voice it becomes), `Advanced.svelte` (the wire's
	 * knobs) — and the player is the family's own
	 * (`@comps/Player.svelte`), which is what lets the room be the stage's
	 * hardest case: a body that arrives whole, and an `sse` stream whose 80 ms
	 * frames are scheduled into an `AudioContext` as they land.
	 *
	 * **The stage is not ours.** `speech.js`'s header: the operator's model
	 * server (`POST /v1/audio/speech` and the roster's routes), dialled straight
	 * from the browser. The room owns the DOM, the fetch and the audio; the
	 * rules — the bodies, the WAV container raw PCM needs, the SSE frames, the
	 * roster as the server's filtered page and the facets it answers back, the
	 * reference clip a roster create carries, and the s16le a rendering turns
	 * into — stay in `speech.js`, celled in `speech.test.js`.
	 *
	 * **One screen.** The room is full-bleed (`position: fixed; inset: 0`) and
	 * its own panes scroll. The act sits in the left column — type, pick a
	 * voice, Speak, hear it — and every secondary surface lives behind the
	 * right column's tabs. The roster is a bounded list with a search over the
	 * identity and the character; on a phone the two columns become one
	 * column with one scroll and the tabs stuck to its top, which is a layout
	 * of its own rather than the desk's squeezed. The roster is a page the
	 * server filters and facet-counts; the composer names the voice it chose.
	 */
	import { onDestroy, onMount } from "svelte";
	import {
		body_of,
		card_of,
		DEFAULT_BASE,
		facets_of,
		frames_of,
		models_url,
		pcm_floats,
		preview_of,
		refusal_of,
		roster_of,
		roster_url,
		seconds_of,
		speech_url,
		splice_from_wire,
		sse_frame,
		sse_parse,
		stream_clip,
		streams_for,
		wrap_wav,
	} from "./speech.js";
	import { navigate } from "routing";
	import Answer from "./Answer.svelte";
	import Composer from "./Composer.svelte";
	import Voices from "./Voices.svelte";
	import Clone from "./Clone.svelte";
	import Advanced from "./Advanced.svelte";
	import Music from "./Music.svelte";
	import Pipeline from "./Pipeline.svelte";
	import { ROOM_VOICE, section_of, section_path } from "./room.js";
	import { sound, pause as sound_pause } from "@stores/sound";

	/** The room's three pages: the speech page it has always been, the song
	 *  page beside it, and the voice-session page that keeps one connection
	 *  open. **The path says which** (the owner, 2026-10-16: *give each section
	 *  speech|music|pipeline a path so a reload doesn't take me off the
	 *  section*): `Index.svelte` routes `audio/:?section` and hands this its own
	 *  param, so the switch navigates and the page follows the URL — a reload, a
	 *  link and the back button all land where they say. */
	export let section = "";
	let mode = section_of(section);
	$: mode = section_of(section);
	/** The switch: a navigation, never an assignment — one writer, the URL. */
	const go = (next) => {
		if (next === mode) return;
		navigate(section_path(next));
	};
	/** What the voice-session page says it is — a live session, or none —
	 *  bound up so the bar carries it (`Pipeline.svelte` sets it). */
	let pipeline_note = "";

	let base = DEFAULT_BASE;
	/** The origin's own name for what the room says first, and the voice it
	 *  says it in: a roster id the stage answers from its cached codes. */
	let text = "Hi, this is Lyra running on Tarak. How can I help you today?";
	let voice = ROOM_VOICE;
	/** The active server filter: the search box's `q` and the facet chips. */
	let pick = {};
	let roster_from = "";
	let roster_note = "";
	let rows = [];
	/** The server's own page count and facet counts. */
	let total = 0;
	let facets = {};
	/** The chosen row, when the room still holds it: the name it speaks as. */
	let chosen = null;
	let tab = "voices";
	let card = null;

	let instructions = "";
	let seed = "42";
	let cfg = "1.0";
	let format = "wav";
	let stream = "audio";
	let chunk = true;

	// the answer — the request's own state; the player owns the audio
	let busy = false;
	let live = false;
	let received = 0;
	let got_bytes = 0;
	let got_frames = 0;
	let got_chunks = 0;
	let got_format = "";
	let url = "";
	let name = "";
	let error = null;
	let pieces = [];
	let ctrl = null;
	let answer = null;

	// the audition — one at a time, its own hidden element
	let preview_id = "";
	let preview_state = "";
	let preview_error = null;
	let preview_src = "";
	let preview_seq = 0;
	let preview_el = null;

	$: streams = streams_for(format);
	$: got_seconds = seconds_of(Math.max(0, got_bytes - 44));
	$: splice = got_chunks > 1 ? splice_from_wire(got_frames, received / 2) : 0;

	/** The roster page, and — said either way — where it came from
	 * (`speech.js::roster_of`): the server's page for the current filter, or an
	 * empty list when the call fails. The room renders the page it is handed
	 * and the facets beside it (`facets_of`); it filters nothing here. */
	async function ask_stage() {
		roster_note = "";
		let payload = null;
		try {
			const res = await fetch(roster_url(base, pick));
			roster_note = res.ok ? "" : `the roster answered ${res.status}`;
			if (res.ok) payload = await res.json();
		} catch (e) {
			roster_note = e?.message ?? "could not reach the stage";
		}
		// The stage card, read here so the Advanced line is the box's own
		// (`speech.js::card_of`); a failure leaves the room on its constants.
		let models = null;
		try {
			const res = await fetch(models_url(base));
			if (res.ok) models = await res.json();
		} catch {}
		card = card_of(models);
		const got = roster_of(payload);
		rows = got.rows;
		roster_from = got.from;
		total = got.total;
		facets = facets_of(payload);
		// The composer names the chosen voice from the row when this page
		// carries it; a filter that hides it keeps the last row in hand, so the
		// name never blanks just because the page changed.
		chosen = rows.find((r) => r.id === voice) ?? chosen;
	}
	onMount(ask_stage);

	/** The search box or a facet chip changed: re-ask the server with the new
	 *  filter and render the page it answers. */
	function search(next) {
		pick = next;
		ask_stage();
	}

	/** A row was opened: it is the composer's voice from now on, and the room
	 *  keeps the whole row so the composer can name it without another fetch. */
	function choose(row) {
		voice = row.id;
		chosen = row;
	}

	/** Let go of the last answer — its object URL and the player's live road —
	 * before asking for a new one. */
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
		pieces = [];
		answer?.release();
	}

	async function speak() {
		release();
		stop_preview();
		busy = true;
		// The composer speaks the picked voice, always: the clip and its
		// transcript are the Clone tab's to store, and `body_of` carries no
		// reference at all — a loaded clip can never blank the voice here.
		const body = body_of({
			input: text,
			voice,
			instructions,
			response_format: format,
			stream_format: stream,
			chunk,
			cfg_scale: cfg,
			seed,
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
	 * is not in its bytes, so no frame count is claimed for it. The click ends
	 * in sound: the player's `play()` is the whole second step. */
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
		await answer?.play();
	}

	/** `sse`: each `speech.audio.delta` frame is decoded and scheduled onto the
	 *  player's 24 kHz context the moment it lands, so the speech plays while
	 *  later frames are still in flight; the pieces are kept for the replay and
	 *  the download once the terminal frame arrives. */
	async function read_stream(res) {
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
			// The player converts nothing: the pure half turns s16le into the
			// floats an AudioContext wants (`speech.js::pcm_floats`).
			answer?.push(pcm_floats(frame.pcm));
		} else if (frame.type === "speech.audio.done") {
			if (frame.frames != null) got_frames = frame.frames;
			if (frame.samples != null) received = frame.samples * 2;
			if (frame.chunks != null) got_chunks = frame.chunks;
		} else if (frame.type === "speech.audio.error") {
			// The refusal is recorded and the read runs on to its end: the
			// frames already in flight are the ones already heard, and a
			// `finish_stream` that asks `stream_clip` for the clip (which
			// answers null once `error` is set) keeps the promise — no abort,
			// no new state, no silencing of the live audio the listener is
			// mid-way through.
			error = frame.error;
		}
	}

	/** The stream's pieces as one WAV: what was heard live is also what can be
	 * replayed and downloaded. A run the stage refused has no clip
	 * (`speech.js::stream_clip` answers null), so nothing here is minted. The
	 * player's `end` leaves the frames already scheduled to play out. */
	function finish_stream() {
		answer?.end();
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
		answer?.release();
	}

	/** The player's own refusal — a source it would not decode, an autoplay the
	 *  browser refused, a page with nowhere to play — is a result to read. */
	function on_answer_error(refusal) {
		error = refusal;
	}

	/** One audition at a time: starting a row's ▶ (or the composer's) stops the
	 *  last, **and the shell's sound** — the store owns the family's one media
	 *  element, and two songs at once is the bug one element exists to prevent.
	 *  This stays its own `<audio>` rather than becoming the store's element:
	 *  `audio.mjs`'s lane reads the clip off `[data-play=audition-clip]`, and a
	 *  preview belongs to a row's own state, not to the OS notification. */
	function stop_preview() {
		preview_seq += 1;
		if (preview_el) {
			preview_el.pause();
			preview_el.removeAttribute("src");
			preview_el.load();
		}
		preview_src = "";
		preview_id = "";
		preview_state = "";
	}

	/** A row's ▶ (or the composer's): `speech.js::preview_of` names the row's
	 * own reference clip (`audio_url`), or the clip's route when only the id is
	 * in hand. There is nothing to fetch first — the element streams the
	 * stage's own bytes, no GPU, no synthesis — so the whole audition is the
	 * `src` and the `play()`. The row shows its own state while it works (`…`,
	 * then `■`), and a refusal or an unreachable stage is said beside the list
	 * rather than left looking dead. A preview that is stopped (or overtaken by
	 * the next one) touches nothing on its way out: every write below is held
	 * by the sequence `stop_preview` bumps. */
	async function preview(target) {
		const id = typeof target === "string" ? target : target?.id;
		if (!id) return;
		if (preview_id === id && preview_state) {
			stop_preview();
			return;
		}
		stop_preview();
		// …and the shell's item stands down for the preview
		sound_pause();
		const seq = preview_seq;
		preview_error = null;
		preview_id = id;
		preview_state = "load";
		if (!preview_el) {
			preview_id = "";
			preview_state = "";
			return;
		}
		const src = preview_of(base, target);
		preview_src = src;
		preview_el.src = src;
		preview_state = "play";
		try {
			await preview_el.play();
		} catch (e) {
			if (seq !== preview_seq) return;
			preview_error = refusal_of(0, {
				error: { code: "autoplay", message: `${src} — ${e?.message ?? e}` },
			});
			preview_id = "";
			preview_state = "";
		}
	}

	/** The element's own refusal — a 404 from the clip's route, a tombstoned
	 * voice, a clip it will not decode — said beside the list rather than left
	 * silent. */
	function preview_broke() {
		if (!preview_id) return;
		preview_error = refusal_of(0, {
			error: {
				code: "preview_failed",
				message: `${preview_src || preview_of(base, preview_id)} — the audio element would not play it`,
			},
		});
		stop_preview();
	}

	$: if ($sound.playing && preview_id) stop_preview();

	onDestroy(() => {
		stop_preview();
		release();
	});
</script>

<div class="room" data-play="room">
	<header class="bar" data-play="bar">
		<div class="lead">
			<a class="back" href="/play" title="back to the playground">← Play</a>
			<h1>Audio</h1>
		</div>
		<!-- The room's three pages as one deliberate control, centred in the bar:
		     a segmented control, not three stray buttons. -->
		<div class="modes" role="tablist" aria-label="mode" data-play="mode">
			<button
				role="tab"
				data-mode="speech"
				aria-selected={mode === "speech"}
				class:on={mode === "speech"}
				title="text out loud — the speech page"
				on:click={() => go("speech")}>Speech</button
			>
			<button
				role="tab"
				data-mode="music"
				aria-selected={mode === "music"}
				class:on={mode === "music"}
				title="a song — the music page"
				on:click={() => go("music")}>Music</button
			>
			<button
				role="tab"
				data-mode="pipeline"
				aria-selected={mode === "pipeline"}
				class:on={mode === "pipeline"}
				title="a conversation — the voice-session page"
				on:click={() => go("pipeline")}>Pipeline</button
			>
		</div>
		<div class="tail">
			{#if mode === "pipeline" && pipeline_note}
				<span class="from quiet" data-play="session" title="the voice session this page holds open">
					{pipeline_note}
				</span>
			{/if}
			<span
				class="from quiet"
				class:bad={!!roster_note}
				title={roster_note || "the roster answered"}
				data-play="status"
			>
				{#if roster_note}
					roster !
				{:else if roster_from === "endpoint"}
					{total} {total === 1 ? "voice" : "voices"}
				{:else}
					…
				{/if}
			</span>
			<button class="tiny refresh" on:click={ask_stage} title="ask the roster again">↻</button>
			<details class="stage">
				<summary title="the stage this room dials">stage</summary>
				<label class="stagefield">
					<input bind:value={base} spellcheck="false" aria-label="stage base URL" />
				</label>
			</details>
		</div>
	</header>

	{#if mode === "music"}
		<Music {base} />
	{:else if mode === "pipeline"}
		<Pipeline {base} bind:note={pipeline_note} />
	{:else}
	<main>
		<section class="say">
			<Composer
				bind:text
				bind:voice
				row={chosen}
				{busy}
				{live}
				{preview_id}
				{preview_state}
				on_speak={speak}
				on_stop={stop}
				on_audition={preview}
				on_choose={() => (tab = "voices")}
			/>
			<Answer
				bind:this={answer}
				{error}
				{busy}
				{url}
				{name}
				{got_bytes}
				{got_format}
				{got_frames}
				{got_seconds}
				{received}
				{got_chunks}
				{splice}
				on_error={on_answer_error}
				bind:live
			/>
		</section>

		<section class="side">
			<div class="tabs" role="tablist">
				<button
					role="tab"
					data-play="tab"
					data-tab="voices"
					aria-selected={tab === "voices"}
					class:on={tab === "voices"}
					on:click={() => (tab = "voices")}>Voices</button
				>
				<button
					role="tab"
					data-play="tab"
					data-tab="clone"
					aria-selected={tab === "clone"}
					class:on={tab === "clone"}
					on:click={() => (tab = "clone")}>Clone</button
				>
				<button
					role="tab"
					data-play="tab"
					data-tab="advanced"
					aria-selected={tab === "advanced"}
					class:on={tab === "advanced"}
					on:click={() => (tab = "advanced")}>Advanced</button
				>
			</div>

			<div class="panel" data-play="panel">
				{#if tab === "voices"}
					<Voices
						{base}
						{rows}
						{total}
						{facets}
						filter={pick}
						{roster_note}
						{voice}
						{preview_id}
						{preview_state}
						{preview_error}
						on_preview={preview}
						on_pick={choose}
						on_search={search}
						on_changed={ask_stage}
					/>
				{:else if tab === "clone"}
					<Clone {base} on_created={ask_stage} />
				{:else}
					<Advanced
						bind:format
						bind:stream
						bind:chunk
						bind:instructions
						bind:cfg
						bind:seed
						{card}
					/>
				{/if}
			</div>
		</section>
	</main>
	{/if}

	<!-- The audition's own element, out of the panes so switching tabs never
	     tears a preview down mid-sentence; it is hidden, the ▶ shows. Its own
	     `data-play` hook tells it from the answer's player. -->
	<audio
		data-play="audition-clip"
		bind:this={preview_el}
		hidden
		preload="none"
		on:ended={stop_preview}
		on:error={preview_broke}
	></audio>
</div>

<style>
	/* Full-bleed and fixed: the room owns the viewport, its panes scroll
	   inside it, and the page itself never can. Strips is the precedent.
	   One type scale and one spacing rhythm, in the tokens below: everything
	   the components draw is a multiple of these. */
	.room {
		position: fixed;
		inset: 0;
		display: flex;
		flex-direction: column;
		--pad: 0.7em;
		--gap: 0.6em;
		--line: var(--border, #ccc);
		--t-xl: 1.15em;
		--t-md: 0.95em;
		--t-sm: 0.85em;
		--t-xs: 0.75em;
	}
	/* water.css gives every `button` a 6px margin (a stacked form's rhythm);
	   this room lays out with flex and grid, so a control centres on its line
	   rather than sitting above it (`VoiceRow.svelte` measured it). */
	button {
		margin: 0;
	}
	.bar {
		flex: 0 0 auto;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
		align-items: center;
		gap: 0.5em;
		padding: 0.4em var(--pad);
		border-bottom: 1px solid var(--line);
		white-space: nowrap;
	}
	.lead,
	.tail {
		display: flex;
		align-items: center;
		gap: 0.5em;
		min-width: 0;
	}
	.tail {
		justify-content: flex-end;
	}
	.bar h1 {
		font-size: var(--t-xl);
		margin: 0;
	}
	.back {
		text-decoration: none;
		opacity: 0.75;
	}
	/* The two pages as one segmented control: a pill, its halves split by the
	   same rule as its border, the live half bright. Grid centres it in the
	   bar whatever the lead and tail weigh. */
	.modes {
		display: inline-flex;
		justify-self: center;
		border: 1px solid var(--line);
		border-radius: 999px;
		overflow: hidden;
	}
	.modes button {
		font: inherit;
		font-size: var(--t-sm);
		background: none;
		border: 0;
		padding: 0.25em 0.9em;
		opacity: 0.65;
		cursor: pointer;
	}
	.modes button.on {
		opacity: 1;
		font-weight: 600;
		background: color-mix(in srgb, var(--links, #2b6) 14%, transparent);
	}
	.modes button + button {
		border-left: 1px solid var(--line);
	}
	/* The status and the address are the room's quietest line: work leads. */
	.from {
		font-size: var(--t-xs);
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.bad {
		color: var(--tone-bad, #b00);
	}
	.quiet {
		opacity: 0.7;
	}
	.refresh {
		background: none;
		border: 0;
		padding: 0.2em 0.4em;
		font-size: var(--t-md);
		opacity: 0.55;
		cursor: pointer;
	}
	.refresh:hover {
		opacity: 1;
	}
	.stage {
		font-size: var(--t-xs);
	}
	.stage summary {
		cursor: pointer;
		opacity: 0.7;
	}
	.stagefield {
		display: block;
		margin-top: 0.3em;
	}
	.stagefield input {
		display: block;
		width: 100%;
		box-sizing: border-box;
		font: inherit;
		font-size: var(--t-xs);
		padding: 0.15em 0.4em;
	}
	main {
		flex: 1 1 auto;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 24em);
		gap: var(--pad);
		padding: var(--pad);
	}
	.say,
	.side {
		min-height: 0;
		min-width: 0;
	}
	.say {
		display: flex;
		flex-direction: column;
		gap: var(--gap);
		overflow-y: auto;
	}
	.say > :global(*) {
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
		border-bottom: 1px solid var(--line);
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
		font-weight: 600;
		border-bottom-color: currentColor;
	}
	.panel {
		flex: 1 1 auto;
		min-height: 0;
		overflow-y: auto;
		padding: 0.5em 0.1em 1em;
	}
	/* The thumb, not the mouse: a control under a finger gets a real target.
	   The type does not shrink to make room for one. */
	@media (pointer: coarse) {
		button {
			min-height: 2.4em;
		}
	}
	/* **The phone is a layout of its own**: one column, one scroll, and the
	   tabs stuck to its top — not two nested panes squeezed into 390 px. The
	   composer and the answer read as the room's work; the panel follows them
	   down one scroll instead of scrolling inside a shrunken box. */
	@media (max-width: 44em) {
		/* One row of chrome, then the switch on a line of its own, centred —
		   the phone's own header, not the desk's squeezed. */
		.bar {
			display: flex;
			flex-wrap: wrap;
			justify-content: space-between;
			row-gap: 0.4em;
		}
		.lead {
			order: 1;
		}
		.tail {
			order: 2;
		}
		.modes {
			order: 3;
			flex: 1 1 100%;
		}
		/* Two equal halves fill the row: a segmented control the thumb can hit,
		   not a wide pill with two small words lost in its middle. */
		.modes button {
			flex: 1 1 0;
			text-align: center;
		}
		main {
			display: block;
			overflow-y: auto;
			padding: 0.5em;
		}
		.say {
			overflow: visible;
			gap: 0.5em;
		}
		.side {
			margin-top: 0.8em;
		}
		.tabs {
			position: sticky;
			top: 0;
			z-index: 1;
			background: var(--background-body, #fff);
		}
		.panel {
			overflow: visible;
			padding: 0.5em 0 1em;
		}
		.stage[open] {
			flex: 1 1 100%;
		}
	}
</style>
