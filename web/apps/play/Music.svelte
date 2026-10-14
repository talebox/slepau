<script>
	/**
	 * Music — the song page: a style line and lyrics in, 48 kHz stereo out.
	 *
	 * The room's other half. Where `Audio.svelte` speaks text through the
	 * Breeze speech stage, this dials the **song** route on the same box
	 * (`POST /v1/audio/music`, `music.js`): the `[Tags]` line, the lyrics with
	 * the reference's section markers, the chain-of-thought choice, and — when
	 * the answer is the `json` replay record — the ABC score the box actually
	 * wrote and the per-stage timing, which nobody could see before.
	 *
	 * **A song takes tens of seconds**, so the button never looks dead: the
	 * working line counts the seconds and says which stage the choice implies,
	 * and Stop aborts. The result is the family's player for `wav`/`flac`
	 * (`@comps/Player.svelte`) with its download, or the score and the timing
	 * for `json`, and the licence is said either way — it is a real limit on
	 * what the household may do with the song.
	 *
	 * The route answers with **no model card** (`tiny-song` is not on
	 * `GET /v1/models`), so nothing here gates on one. The pure rules — the
	 * route, the body and its defaults, the frames-to-seconds arithmetic, the
	 * record and the refusal reader — live in `music.js`, celled in
	 * `music.test.js`; this file owns the DOM, the fetch and the audio.
	 */
	import { onDestroy } from "svelte";
	import Player from "@comps/Player.svelte";
	import {
		COT_MODES,
		DEFAULT_ABC_MAX_TOKENS,
		DEFAULT_CORE_FRAMES,
		DEFAULT_FORMAT,
		DEFAULT_HALO_FRAMES,
		DEFAULT_MAX_TOKENS,
		DEFAULT_SEED,
		DEFAULT_STEPS,
		LICENCE,
		SONG_RATE,
		music_url,
		refusal_of,
		replay_of,
		song_body,
	} from "./music.js";
	import Lyrics from "./Lyrics.svelte";
	import MusicAdvanced from "./MusicAdvanced.svelte";
	import Replay from "./Replay.svelte";
	import Refusal from "./Refusal.svelte";

	/** The stage base, the same one the speech room dials. */
	export let base = "http://tarak:4040";

	// the brief
	let style = "female, dreamy, synthwave";
	let lyrics = "[Verse]\nhold on to the light\n\n[Chorus]\nand sing it back";
	let cot = "full";
	let abc = "";

	// the wire's knobs
	let seed = String(DEFAULT_SEED);
	let max_tokens = String(DEFAULT_MAX_TOKENS);
	let abc_max_tokens = String(DEFAULT_ABC_MAX_TOKENS);
	let steps = String(DEFAULT_STEPS);
	let cfg = "";
	let core_frames = String(DEFAULT_CORE_FRAMES);
	let halo_frames = String(DEFAULT_HALO_FRAMES);
	let format = DEFAULT_FORMAT;

	// the answer
	let busy = false;
	let error = null;
	let elapsed = 0;
	let url = "";
	let name = "";
	let got_bytes = 0;
	let got_format = "";
	let replay = null;
	let record_url = "";
	let record_name = "";
	let ctrl = null;
	let player = null;
	let clock = null;

	$: licence = replay?.licence || LICENCE;

	function start_clock() {
		const from = Date.now();
		elapsed = 0;
		clock = setInterval(() => (elapsed = Math.round((Date.now() - from) / 1000)), 250);
	}
	function stop_clock() {
		if (clock) clearInterval(clock);
		clock = null;
	}

	/** Switching the score stage off takes a pasted score with it: there is no
	 *  stage to skip, and leaving it in would refuse the next Song. */
	function set_cot(next) {
		cot = next;
		if (next === "off") abc = "";
	}

	/** Let go of the last answer before a new one: its object URLs and the
	 *  player's road. */
	function release() {
		if (url) URL.revokeObjectURL(url);
		if (record_url) URL.revokeObjectURL(record_url);
		url = "";
		name = "";
		record_url = "";
		record_name = "";
		got_bytes = 0;
		got_format = "";
		replay = null;
		error = null;
		player?.release();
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

	async function sing() {
		release();
		let body;
		try {
			body = song_body({
				style,
				lyrics,
				cot,
				abc,
				seed,
				max_tokens,
				abc_max_tokens,
				steps,
				cfg_scale: cfg,
				core_frames,
				halo_frames,
				response_format: format,
			});
		} catch (e) {
			// A rule the body builder keeps is a refusal with the wire's own
			// name (`invalid_request_error`), rendered like any the box answers.
			error = { status: 0, code: e?.code || "invalid_request_error", message: e?.message ?? String(e) };
			return;
		}
		busy = true;
		start_clock();
		ctrl = new AbortController();
		try {
			const res = await fetch(music_url(base), {
				method: "POST",
				headers: { "Content-Type": "application/json" },
				body: JSON.stringify(body),
				signal: ctrl.signal,
			});
			if (!res.ok) {
				error = refusal_of(res.status, await read_json(res));
				return;
			}
			got_format = format;
			if (format === "json") {
				const raw = await res.text();
				let payload = null;
				try {
					payload = JSON.parse(raw);
				} catch {}
				replay = replay_of(payload);
				// The whole record — latents and all — is the download; only the
				// reader's slice ever reaches the DOM.
				record_name = "song.json";
				record_url = URL.createObjectURL(new Blob([raw], { type: "application/json" }));
			} else {
				const raw = new Uint8Array(await res.arrayBuffer());
				got_bytes = raw.byteLength;
				url = URL.createObjectURL(
					new Blob([raw], { type: format === "flac" ? "audio/flac" : "audio/wav" })
				);
				name = `song.${format}`;
				await player?.play();
			}
		} catch (e) {
			if (e?.name !== "AbortError")
				error = {
					status: 0,
					code: "unreachable",
					message: `${music_url(base)} — ${e?.message ?? e}`,
				};
		} finally {
			busy = false;
			stop_clock();
			ctrl = null;
		}
	}

	function stop() {
		ctrl?.abort();
		ctrl = null;
		busy = false;
		stop_clock();
		player?.release();
	}

	function on_player_error(refusal) {
		error = refusal;
	}

	onDestroy(() => {
		stop_clock();
		release();
	});

	$: doing =
		cot === "off"
			? "singing — no score stage"
			: cot === "melody"
				? "a melody score, then singing"
				: "a score, then singing";
</script>

<main class="music" data-play="music">
	<section class="say">
		<label class="field">
			<span class="label"
				>style <em>— the <code>[Tags]</code> line (the wire's <code>tags</code> alias)</em></span
			>
			<input
				bind:value={style}
				data-play="style"
				spellcheck="false"
				placeholder="female, dreamy, synthwave"
			/>
		</label>

		<Lyrics bind:lyrics />

		<div class="act">
			<button class="go" data-play="sing" on:click={sing} disabled={busy}>Song</button>
			{#if busy}<button data-play="stop" on:click={stop}>Stop</button>{/if}
			<div class="cot" data-play="cot" role="tablist" aria-label="chain of thought">
				{#each COT_MODES as mode}
					<button
						role="tab"
						data-cot={mode}
						aria-selected={cot === mode}
						class:on={cot === mode}
						on:click={() => set_cot(mode)}>{mode}</button
					>
				{/each}
			</div>
		</div>

		{#if busy}
			<p class="work" data-play="working">
				writing — {elapsed} s · cot {cot} · {doing}
			</p>
		{/if}
		{#if error}<Refusal {error} label="music" />{/if}

		<!-- The player is mounted whether or not a body has landed, so the
		     first song's `play()` has an instance to reach. `src=""` draws
		     nothing of it. -->
		<Player
			bind:this={player}
			src={url}
			{name}
			label="the song"
			rate={SONG_RATE}
			on_error={on_player_error}
		/>

		{#if url}
			<p class="quiet" data-play="music-facts">
				{got_bytes} bytes as {got_format.toUpperCase()} · 48 kHz stereo
			</p>
			<p class="licence" data-play="licence">Licence: {licence}</p>
		{:else if replay}
			<Replay record={replay} download={record_url} name={record_name} />
			<p class="licence" data-play="licence">Licence: {licence}</p>
		{:else if !busy && !error}
			<div class="empty" data-play="music-empty">
				<p>Nothing sung yet.</p>
				<p class="quiet">
					A style line and lyrics, then Song. A song takes tens of seconds — the
					score is written first, then it is sung, and the whole record can be
					read and downloaded when it lands.
				</p>
			</div>
		{/if}
	</section>

	<section class="side">
		<MusicAdvanced
			bind:seed
			bind:max_tokens
			bind:abc_max_tokens
			bind:steps
			bind:cfg
			bind:core_frames
			bind:halo_frames
			bind:format
			bind:abc
			{cot}
		/>
	</section>
</main>

<style>
	.music {
		flex: 1 1 auto;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 24em);
		gap: var(--pad, 0.7em);
		padding: var(--pad, 0.7em);
	}
	.say,
	.side {
		min-height: 0;
		min-width: 0;
	}
	.say {
		display: flex;
		flex-direction: column;
		gap: var(--gap, 0.6em);
		overflow-y: auto;
	}
	.say > :global(*) {
		flex: 0 0 auto;
	}
	.side {
		overflow-y: auto;
	}
	.label {
		display: block;
		font-size: var(--t-sm, 0.85em);
		opacity: 0.75;
	}
	.label em,
	.label code {
		font-style: normal;
		opacity: 0.9;
	}
	.field input {
		display: block;
		width: 100%;
		box-sizing: border-box;
		font: inherit;
	}
	.act {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
	}
	.act .go {
		font-weight: 600;
	}
	/* The chain-of-thought picker is one segmented control, its three choices
	   in the wire's own order: off · melody · full. */
	.cot {
		display: inline-flex;
		border: 1px solid var(--line, var(--border));
		border-radius: 999px;
		overflow: hidden;
	}
	.cot button {
		font: inherit;
		font-size: var(--t-sm, 0.85em);
		background: none;
		border: 0;
		padding: 0.25em 0.7em;
		opacity: 0.7;
		cursor: pointer;
	}
	.cot button.on {
		opacity: 1;
		font-weight: 600;
		background: color-mix(in srgb, var(--links, #2b6) 14%, transparent);
	}
	.cot button + button {
		border-left: 1px solid var(--line, var(--border));
	}
	.work {
		margin: 0;
		opacity: 0.85;
		font-variant-numeric: tabular-nums;
	}
	.licence {
		margin: 0;
		font-size: var(--t-sm, 0.85em);
	}
	.empty {
		border: 1px dashed var(--line, var(--border));
		border-radius: 8px;
		padding: 0.9em 0.8em;
		text-align: center;
	}
	.empty p {
		margin: 0.15em 0;
	}
	.quiet {
		opacity: 0.7;
	}
	button {
		margin: 0;
	}
	/* The phone is a layout of its own: one column, one scroll, the brief then
	   the settings, exactly as the speech room stacks. */
	@media (max-width: 44em) {
		.music {
			display: block;
			overflow-y: auto;
			padding: 0.5em;
		}
		.say,
		.side {
			overflow: visible;
		}
		.side {
			margin-top: 0.8em;
		}
	}
</style>
