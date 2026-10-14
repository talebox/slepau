/**
 * The song route's rules, under plain `node --test` — no DOM, no server.
 *
 * The module's own promise: the page's arithmetic is the wire's arithmetic
 * (48 kHz stereo, 25 codec frames to the second), a body carries the wire's
 * own defaults, the `style`/`tags` alias and the `cot`/`abc` rules are
 * refused by name rather than guessed at, and the replay record's megabytes
 * never cross into the page. `refusal_of` is the speech room's reader,
 * re-exported, so one shape reads both routes.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	ABC_PRESET_TOKENS,
	COT_MODES,
	DEFAULT_ABC_MAX_TOKENS,
	DEFAULT_CORE_FRAMES,
	DEFAULT_COT,
	DEFAULT_FORMAT,
	DEFAULT_HALO_FRAMES,
	DEFAULT_MAX_TOKENS,
	DEFAULT_SEED,
	DEFAULT_STEPS,
	FRAME_HZ,
	LICENCE,
	LYRIC_MARKERS,
	MUSIC_FORMATS,
	MUSIC_MODEL,
	SONG_CHANNELS,
	SONG_RATE,
	frames_of_seconds,
	music_url,
	refusal_of,
	replay_of,
	sections_of,
	seconds_of,
	song_body,
	timing_facts,
	truncated_stages,
} from "./music.js"

test("music_url is the song route off the same box, a stray slash forgiven", () => {
	assert.equal(music_url("http://tarak:4040"), "http://tarak:4040/v1/audio/music")
	assert.equal(music_url("http://tarak:4040/"), "http://tarak:4040/v1/audio/music")
	assert.equal(music_url(), "http://tarak:4040/v1/audio/music")
})

test("seconds_of is the codec frame: 25 to the second, so 1200 = 48 s", () => {
	assert.equal(FRAME_HZ, 25)
	assert.equal(SONG_RATE, 48000)
	assert.equal(SONG_CHANNELS, 2)
	assert.equal(DEFAULT_MAX_TOKENS, 1200)
	assert.equal(seconds_of(300), 12)
	assert.equal(seconds_of(1200), 48)
	assert.equal(frames_of_seconds(48), 1200)
	assert.equal(seconds_of(DEFAULT_MAX_TOKENS), 48)
})

test("song_body resolves the wire's own defaults", () => {
	const body = song_body({ style: "female, dreamy, synthwave", lyrics: "[Verse]\nhold on" })
	assert.deepEqual(body, {
		style: "female, dreamy, synthwave",
		lyrics: "[Verse]\nhold on",
		cot: DEFAULT_COT,
		seed: DEFAULT_SEED,
		max_tokens: DEFAULT_MAX_TOKENS,
		abc_max_tokens: DEFAULT_ABC_MAX_TOKENS,
		steps: DEFAULT_STEPS,
		core_frames: DEFAULT_CORE_FRAMES,
		halo_frames: DEFAULT_HALO_FRAMES,
		response_format: DEFAULT_FORMAT,
	})
	// absent cfg_scale is the mode's own guidance, so it is not sent
	assert.equal("cfg_scale" in body, false)
	assert.equal(DEFAULT_COT, "full")
})

test("song_body reads tags as style's alias, and refuses the two disagreeing", () => {
	assert.equal(song_body({ style: "dreamy", tags: "dreamy", lyrics: "x" }).style, "dreamy")
	assert.equal(song_body({ tags: "dreamy", lyrics: "x" }).style, "dreamy")
	assert.throws(
		() => song_body({ style: "dreamy", tags: "harsh", lyrics: "x" }),
		(e) => e.code === "invalid_request_error"
	)
})

test("song_body refuses by name: no style, no lyrics, a cot it does not have", () => {
	assert.throws(() => song_body({ lyrics: "x" }), (e) => e.code === "invalid_request_error")
	assert.throws(() => song_body({ style: "s" }), (e) => e.code === "invalid_request_error")
	assert.throws(
		() => song_body({ style: "s", lyrics: "x", cot: "half" }),
		(e) => e.code === "invalid_request_error"
	)
	for (const mode of COT_MODES) assert.equal(song_body({ style: "s", lyrics: "x", cot: mode }).cot, mode)
})

test("song_body's abc skips the score stage — only where a stage exists", () => {
	const withScore = song_body({ style: "s", lyrics: "x", cot: "full", abc: "X:1\nK:C\nCDEF" })
	assert.equal(withScore.abc, "X:1\nK:C\nCDEF")
	assert.throws(
		() => song_body({ style: "s", lyrics: "x", cot: "off", abc: "X:1" }),
		(e) => e.code === "invalid_request_error"
	)
	// a blank score is no score: it is left out, not sent empty to be refused
	assert.equal("abc" in song_body({ style: "s", lyrics: "x", cot: "off" }), false)
})

test("song_body's numbers are whole and in range; cfg_scale finite in [0, 20]", () => {
	const body = song_body({
		style: "s",
		lyrics: "x",
		seed: "7",
		max_tokens: "300",
		abc_max_tokens: "4096",
		steps: "8",
		core_frames: "512",
		halo_frames: "8",
		cfg_scale: "1.01",
	})
	assert.equal(body.seed, 7)
	assert.equal(body.max_tokens, 300)
	assert.equal(body.abc_max_tokens, ABC_PRESET_TOKENS)
	assert.equal(body.steps, 8)
	assert.equal(body.core_frames, 512)
	assert.equal(body.halo_frames, 8)
	assert.equal(body.cfg_scale, 1.01)
	for (const bad of [
		{ steps: "0" },
		{ max_tokens: "0" },
		{ abc_max_tokens: "0" },
		{ core_frames: "0" },
		{ halo_frames: "0" },
		{ seed: "-1" },
		{ seed: String(2 ** 63) },
		{ cfg_scale: "21" },
		{ cfg_scale: "-0.1" },
		{ response_format: "mp3" },
	])
		assert.throws(() => song_body({ style: "s", lyrics: "x", ...bad }), (e) => e.code === "invalid_request_error", JSON.stringify(bad))
	assert.equal(song_body({ style: "s", lyrics: "x", response_format: "json" }).response_format, "json")
	assert.deepEqual(MUSIC_FORMATS, ["wav", "flac", "json"])
})

test("replay_of carries the score and the timing, and never the megabytes", () => {
	const record = {
		object: "audio.music",
		model: MUSIC_MODEL,
		licence: LICENCE,
		abc: "X:1\nK:C\nC D E F",
		abc_ids: [1, 2, 3],
		prefix: [4],
		semantic: [5],
		latents_f32_b64: "AAAA".repeat(1000),
		spec: { style: "dreamy", seed: 831001, cfg_scale: 1 },
		frames: 300,
		sample_rate: SONG_RATE,
		channels: SONG_CHANNELS,
		audio_seconds: 12,
		timing: {
			abc_seconds: 7.4,
			abc_tokens: 400,
			semantic_seconds: 1.9,
			semantic_tokens: 48,
			nar_seconds: 2.8,
			vae_seconds: 0.09,
			e2e_seconds: 12.2,
			output_tps: 107,
			truncated_abc: false,
			truncated_semantic: false,
		},
	}
	const r = replay_of(record)
	assert.equal(r.abc, "X:1\nK:C\nC D E F")
	assert.equal(r.frames, 300)
	assert.equal(r.sample_rate, 48000)
	assert.equal(r.audio_seconds, 12)
	assert.equal(r.timing.nar_seconds, 2.8)
	assert.equal(r.licence, LICENCE)
	assert.equal(LICENCE, "CC-BY-NC-4.0 (non-commercial, research use only)")
	assert.equal("latents_f32_b64" in r, false)
	assert.equal("abc_ids" in r, false)
	assert.equal(JSON.stringify(r).includes("latents"), false)
	assert.equal(replay_of(null).abc, "")
	assert.equal(replay_of(null).timing, null)
})

test("timing_facts names each stage in seconds, and says when a stage was cut", () => {
	const timing = {
		abc_seconds: 7.4,
		abc_tokens: 400,
		semantic_seconds: 1.9,
		semantic_tokens: 48,
		nar_seconds: 2.8,
		vae_seconds: 0.09,
		e2e_seconds: 12.2,
		output_tps: 107,
	}
	const facts = timing_facts(timing)
	assert.deepEqual(
		facts.map((f) => f.label),
		["score", "sing", "flow", "vae", "end to end"]
	)
	assert.match(facts[0].value, /7\.40 s/)
	assert.match(facts[0].value, /400 tokens/)
	assert.match(facts[4].value, /107 tokens\/s/)
	assert.equal(timing_facts(null).length, 0)
	assert.deepEqual(truncated_stages({ truncated_abc: true, truncated_semantic: false }), ["score"])
})

test("sections_of reads the reference's markers, and leaves other tags as words", () => {
	const sections = sections_of("[Intro]\nla la\n\n[Verse]\nhold on\nlet go\n\n[Chorus]\nsing")
	assert.deepEqual(
		sections.map((s) => s.marker),
		["[Intro]", "[Verse]", "[Chorus]"]
	)
	assert.equal(sections[1].lines.length, 2)
	assert.equal(sections_of("").length, 0)
	assert.equal(sections_of("[Solo]\nwail")[0].marker, "")
	assert.equal(LYRIC_MARKERS.includes("[Pre-Chorus]"), true)
})

test("refusal_of is the speech room's reader, re-exported for both routes", () => {
	const r = refusal_of(503, { error: { code: "no_yue2_stage", message: "no --song weights" } })
	assert.equal(r.status, 503)
	assert.equal(r.code, "no_yue2_stage")
	assert.equal(r.message, "no --song weights")
})
