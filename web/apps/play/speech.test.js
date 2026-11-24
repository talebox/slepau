/**
 * The audio room's rules, under plain `node --test` — no DOM, no server.
 *
 * The module's own promise is that the page's arithmetic is the stage's
 * arithmetic and that no refused shape leaves the page by accident, so these
 * cells pin the numbers the endpoint advertises (24 kHz, 1920 samples and
 * 3840 bytes per 80 ms frame, 750 frames to the 60 s cap, the 6000-sample
 * chunk splice), the bodies built from the fields (speech and create), the
 * roster as the server's own filtered page and the facets it answers back,
 * the compact character line and the prose the panel carries, the reference
 * clip an audition plays, the stage card read with the constants as its
 * fallback, the refusal notes, the WAV container raw PCM needs, the SSE
 * frames the stream hands back, and the clip a refused run must not become —
 * the composer's own speech body never holds a reference half.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { strip_comments } from "../../lint_islands.js"

import {
	audio_url,
	body_of,
	card_facts_of,
	card_of,
	character_of,
	create_body,
	DEFAULT_BASE,
	DEFAULT_MODEL,
	facts_of,
	facets_of,
	FORMATS,
	FRAME_BYTES,
	FRAME_SAMPLES,
	frames_of,
	from_base64,
	in_band_error,
	is_deletable,
	MAX_FRAMES,
	MAX_SECONDS,
	mic_refusal,
	models_url,
	pcm_floats,
	preview_of,
	refusal_note,
	refusal_of,
	ROSTER_FILTERS,
	roster_of,
	roster_query,
	roster_url,
	seconds_of,
	SPLICE_BYTES,
	SPLICE_FRAMES,
	SPLICE_SAMPLES,
	SPLICE_SECONDS,
	speech_url,
	splice_bytes,
	splice_from_wire,
	splice_samples,
	sse_frame,
	sse_parse,
	stage_line,
	stream_clip,
	streams_for,
	to_base64,
	voice_url,
	wrap_wav,
} from "./speech.js"

/** A roster page, as `GET /v1/audio/voices` answers it (`tarak:4040`). */
const ROSTER = {
	object: "list",
	total: 2,
	data: [
		{ id: "afonso", object: "voice", name: "Afonso", kind: "builtin", source: "external-reference", frames: 106, duration_s: 8.48, peak_dbfs: -0.85, rms_dbfs: -18.49, created_at: 1791499978, deleted_at: null },
		{ id: "jade-3f2a", object: "voice", name: "Jade", kind: "user", source: "upload", frames: 60, duration_s: 4.8, peak_dbfs: -1.2, rms_dbfs: -19.0, created_at: 1791500000, deleted_at: null },
	],
	// The facets, both shapes the server may use: a value→count map and a list
	// of `{ value, count }`.
	facets: {
		language_code: { pt: 1, en: 1 },
		gender: { male: 1, female: 1 },
		age: [
			{ value: "young", count: 1 },
			{ value: "middle_aged", count: 1 },
		],
	},
}

test("the frame arithmetic is the stage's own", () => {
	assert.equal(FRAME_SAMPLES, 1920, "80 ms at 24 kHz")
	assert.equal(FRAME_BYTES, 3840, "1920 samples of s16le")
	assert.equal(MAX_SECONDS, 60, "750 frames of 80 ms")
	assert.equal(frames_of(FRAME_BYTES), 1)
	assert.equal(frames_of(MAX_FRAMES * FRAME_BYTES), MAX_FRAMES)
	assert.equal(seconds_of(FRAME_BYTES), 0.08)
	assert.equal(seconds_of(MAX_FRAMES * FRAME_BYTES), MAX_SECONDS)
})

test("the roster is the server's page, and its own total", () => {
	const got = roster_of(ROSTER)
	assert.equal(got.from, "endpoint")
	assert.deepEqual(got.rows.map((r) => r.id), ["afonso", "jade-3f2a"])
	assert.equal(got.total, 2)
	// An empty roster is an empty list, not a failure.
	assert.deepEqual(roster_of({ object: "list", data: [] }), { rows: [], from: "endpoint", total: 0 })
	// A page that carried fewer rows than match says so — that is what
	// "showing 40" is built on; no total means the rows are the count.
	assert.equal(roster_of({ data: [ROSTER.data[0]], total: 1000 }).total, 1000)
	assert.equal(roster_of({ data: [ROSTER.data[0]] }).total, 1)
	const none = roster_of(null)
	assert.equal(none.from, "fallback", "the room must be able to say which it got")
	assert.deepEqual(none.rows, [])
	assert.equal(none.total, 0)
	// A row with no id is not a voice to offer.
	assert.deepEqual(roster_of({ data: [{ name: "x" }] }).rows, [])
})

test("the roster's query is the server's own filter", () => {
	assert.deepEqual(ROSTER_FILTERS, ["language_code", "gender", "age", "accent", "voice_type", "category"])
	// A page wants **the full row** and the facets, always; nothing else is
	// invented. Full and not `summary`, because a summary row carries no
	// `description` — the sentence the roster row shows (2026-10-14).
	assert.equal(roster_query(), "detail=full&facets=1")
	assert.equal(roster_query({}), "detail=full&facets=1")
	// A set field travels; a blank or unset one is left out, not sent empty.
	assert.equal(
		roster_query({ q: "jade", gender: "female", language_code: "en", age: "", accent: null }),
		"language_code=en&gender=female&q=jade&detail=full&facets=1"
	)
	// A value with a space stays one value.
	assert.equal(roster_query({ q: "a b" }), "q=a%20b&detail=full&facets=1")
	// The list URL is bare (the create rides it too); the filter rides the pick.
	assert.equal(roster_url(), "http://tarak:4040/v1/audio/voices")
	assert.equal(
		roster_url("http://elsewhere:9/", { q: "jade" }),
		"http://elsewhere:9/v1/audio/voices?q=jade&detail=full&facets=1"
	)
})

test("the server's facets are the filter controls", () => {
	const f = facets_of(ROSTER)
	assert.deepEqual(
		Object.keys(f),
		["language_code", "gender", "age"],
		"in the filters' own order, a field the server left out is left out"
	)
	assert.deepEqual(f.gender, [
		{ value: "male", count: 1 },
		{ value: "female", count: 1 },
	], "a value→count map")
	assert.deepEqual(f.age, [
		{ value: "young", count: 1 },
		{ value: "middle_aged", count: 1 },
	], "a { value, count } list")
	assert.deepEqual(facets_of(null), {})
	assert.deepEqual(facets_of({ data: [] }), {}, "a page with no facets offers no controls")
	// A bare value list is kept; a value with no count is not invented a zero.
	assert.deepEqual(facets_of({ facets: { accent: ["british", "american"] } }).accent, [
		{ value: "british", count: null },
		{ value: "american", count: null },
	])
	// **The category filter is counted under another name.** The wire sends
	// `?category=` and the block counts `primary_category_code`; read by
	// filter name the whole group was dropped without a word (the server's
	// own facets: 85 ads-brand, 96 gaming, 75 animation…).
	const counted = facets_of({
		facets: { primary_category_code: { gaming: 96, animation: 75 } },
	})
	assert.deepEqual(counted.category, [
		{ value: "gaming", count: 96 },
		{ value: "animation", count: 75 },
	], "the category facet arrives under the filter it feeds")
	assert.equal(counted.primary_category_code, undefined, "and under no key of its own")
})

test("a roster row's measured facts stay one compact line", () => {
	assert.equal(
		facts_of({ duration_s: 8.48, frames: 106, peak_dbfs: -0.85, rms_dbfs: -18.49 }),
		"8.48 s · 106 frames · peak -0.85 / rms -18.49 dBFS"
	)
	assert.equal(facts_of({ id: "afonso", kind: "builtin" }), "", "no measurement, no claim")
	assert.equal(facts_of(null), "")
})

test("a roster row's character is the compact line beside its facts", () => {
	// The row above: a young Portuguese man, three tones.
	assert.equal(
		character_of({
			language_code: "pt",
			gender: "male",
			age: "young",
			accent: "american",
			tone: ["friendly", "bright", "articulate"],
			description: "a prose line that does not belong on the row",
		}),
		"pt · male · young · american · friendly/bright/articulate",
	)
	// A field the row has not got is left out, not spelled as a dash: only 94
	// of the hundred rows carry a tone, 28 an accent.
	assert.equal(character_of({ language_code: "fr", gender: "female", age: "middle_aged" }), "fr · female · middle_aged")
	assert.equal(character_of({ tone: "warm" }), "warm", "a bare tone is still a tone")
	assert.equal(character_of({ tone: [] }), "")
	assert.equal(character_of({ id: "afonso", kind: "builtin" }), "", "identity is not character")
	assert.equal(character_of(null), "")
	// One line each, the two of them: the row lives in a pane that must not grow.
	const lines = [
		facts_of({ duration_s: 8.48, frames: 106, peak_dbfs: -0.85, rms_dbfs: -18.49 }),
		character_of({ language_code: "pt", gender: "male", age: "young", accent: "american", tone: ["friendly", "bright", "articulate"] }),
	]
	for (const line of lines) {
		assert.ok(line && !/\n/.test(line), "a row's line never carries a newline")
		assert.ok(line.length < 80, `a row's line stays a line: ${line}`)
	}
})

test("an audition is the voice's own reference clip", () => {
	// The clip's route, as every roster row carries it (`audio_url`).
	assert.equal(audio_url(DEFAULT_BASE, "jade-3f2a"), "http://tarak:4040/v1/audio/voices/jade-3f2a/audio")
	assert.equal(
		audio_url("http://elsewhere:9/", "a b"),
		"http://elsewhere:9/v1/audio/voices/a%20b/audio",
		"an id with a space stays one path segment"
	)
	// The row's own `audio_url` wins: the audition plays the file the stage
	// already holds — no synthesis, no GPU. It is a **path** (`tarak` answers
	// `/v1/audio/voices/jade/audio`), so it is resolved against the box that
	// answered the roster: handed to the page raw, the browser would look for
	// the clip on the room's own origin (the owner's report, 2026-10-10).
	const row = { id: "jade-3f2a", audio_url: "/v1/audio/voices/jade-3f2a/audio" }
	assert.equal(
		preview_of(DEFAULT_BASE, row),
		"http://tarak:4040/v1/audio/voices/jade-3f2a/audio",
		"the row's path resolves against the box that answered"
	)
	assert.equal(
		preview_of("http://elsewhere:9/", row),
		"http://elsewhere:9/v1/audio/voices/jade-3f2a/audio",
		"and it follows the box, not the page"
	)
	assert.equal(
		preview_of(DEFAULT_BASE, { id: "jade-3f2a", audio_url: "http://other:1/x/audio" }),
		"http://other:1/x/audio",
		"an absolute URL is honoured as it stands"
	)
	assert.equal(
		preview_of(DEFAULT_BASE, { id: "jade-3f2a", audio_url: "v1/audio/voices/jade-3f2a/audio" }),
		"http://tarak:4040/v1/audio/voices/jade-3f2a/audio",
		"a path without its leading slash is still a path"
	)
	// An id with no row gets the clip's route.
	assert.equal(preview_of(DEFAULT_BASE, "afonso"), "http://tarak:4040/v1/audio/voices/afonso/audio")
	assert.equal(preview_of(DEFAULT_BASE, { id: "afonso" }), "http://tarak:4040/v1/audio/voices/afonso/audio")
})

test("the stage card is read, and the constants are its fallback", () => {
	// `GET /v1/models`'s tiny-voice card, as `tarak:4040` advertises it.
	const MODEL = {
		object: "list",
		data: [
			{ id: "tiny-v41", meta: { n_ctx: 500576 } },
			{ id: DEFAULT_MODEL, meta: { sample_rate: 24000, channels: 1, frame_ms: 80, frame_samples: 1920, speakers: ["S0", "S1", "S9"], max_frames: 750, max_seconds: 60 } },
		],
	}
	const card = card_of(MODEL)
	assert.deepEqual(card, {
		sample_rate: 24000,
		channels: 1,
		frame_ms: 80,
		frame_samples: 1920,
		speakers: ["S0", "S1", "S9"],
		max_frames: 750,
		max_seconds: 60,
	})
	assert.equal(card_facts_of(card), "24000 Hz · 80 ms/frame · 750 frames · 60 s · S0 S1 S9")
	// The room's line is the card's, or its own constants when there is none.
	assert.equal(stage_line(card), card_facts_of(card))
	assert.equal(stage_line(null), "24000 Hz · 80 ms/frame · 750 frames · 60 s · S0 S1 S2 S3 S4 S5 S6 S7 S8 S9")
	// No call, no card: the room says so instead of inventing one.
	assert.equal(card_of(null), null)
	assert.equal(card_of({ data: [{ id: "tiny-v41", meta: {} }] }), null)
	assert.equal(card_facts_of(null), "")
})

test("a built-in is the floor and cannot be deleted; a user voice can", () => {
	assert.equal(is_deletable({ kind: "builtin" }), false)
	assert.equal(is_deletable({ kind: "user" }), true)
	assert.equal(is_deletable(null), false)
})

test("the body carries the fields, and leaves empty ones out", () => {
	assert.deepEqual(body_of({ input: "  " }), {}, "a blank input is no input")
	assert.deepEqual(
		body_of({
			input: "Hi.",
			model: "BreezeBlue/Breeze-TTS-2",
			voice: "S3",
			instructions: "warm",
			response_format: "pcm",
			stream_format: "audio",
			cfg_scale: "1.5",
			seed: "42",
		}),
		{
			input: "Hi.",
			model: "BreezeBlue/Breeze-TTS-2",
			voice: "S3",
			instructions: "warm",
			response_format: "pcm",
			stream_format: "audio",
			cfg_scale: 1.5,
			seed: 42,
		},
	)
	// A bare utterance is just the text: the endpoint defaults the rest.
	assert.deepEqual(body_of({ input: "Hi." }), { input: "Hi." })
	assert.deepEqual(body_of({ input: "Hi.", seed: "", cfg_scale: "" }), { input: "Hi." })
	assert.deepEqual(body_of({ input: "Hi.", seed: "nope" }), { input: "Hi." })
})

test("chunk, the two stream spellings, and speed travel only as the wire wants", () => {
	// `chunk` is a boolean either way, and absent when the page has none.
	assert.deepEqual(body_of({ input: "Hi.", chunk: false }), { input: "Hi.", chunk: false })
	assert.deepEqual(body_of({ input: "Hi.", chunk: true }), { input: "Hi.", chunk: true })
	assert.deepEqual(body_of({ input: "Hi." }), { input: "Hi." })

	// `stream` is the chat-shaped spelling of `stream_format`; either alone.
	assert.deepEqual(body_of({ input: "Hi.", stream: true }), { input: "Hi.", stream: true })
	assert.deepEqual(body_of({ input: "Hi.", stream: false }), { input: "Hi.", stream: false })
	assert.deepEqual(body_of({ input: "Hi.", stream_format: "sse" }), {
		input: "Hi.",
		stream_format: "sse",
	})
	// Both together agree, and both stay.
	assert.deepEqual(body_of({ input: "Hi.", stream: true, stream_format: "sse" }), {
		input: "Hi.",
		stream: true,
		stream_format: "sse",
	})
	// A contradictory pair never leaves: `stream_format` wins, `stream` goes.
	assert.deepEqual(body_of({ input: "Hi.", stream: true, stream_format: "audio" }), {
		input: "Hi.",
		stream_format: "audio",
	})
	assert.deepEqual(body_of({ input: "Hi.", stream: false, stream_format: "sse" }), {
		input: "Hi.",
		stream_format: "sse",
	})

	// `speed` goes only when it is exactly 1.0 — the absent field, byte for
	// byte. Anything else is dropped here, not sent to be refused.
	assert.deepEqual(body_of({ input: "Hi.", speed: 1 }), { input: "Hi.", speed: 1 })
	assert.deepEqual(body_of({ input: "Hi.", speed: "1.0" }), { input: "Hi.", speed: 1 })
	assert.deepEqual(body_of({ input: "Hi.", speed: 2 }), { input: "Hi." })
	assert.deepEqual(body_of({ input: "Hi.", speed: 0.5 }), { input: "Hi." })
	assert.deepEqual(body_of({ input: "Hi.", speed: "fast" }), { input: "Hi." })
	assert.deepEqual(body_of({ input: "Hi.", speed: "" }), { input: "Hi." })
})

test("the body never carries a container with a delta stream", () => {
	// `unsupported_combination`, refused by name: wav or flac + sse, from
	// either spelling of the stream.
	assert.deepEqual(
		body_of({ input: "Hi.", response_format: "wav", stream_format: "sse" }),
		{ input: "Hi.", response_format: "wav" },
	)
	assert.deepEqual(body_of({ input: "Hi.", response_format: "flac", stream_format: "sse" }), {
		input: "Hi.",
		response_format: "flac",
	})
	assert.deepEqual(body_of({ input: "Hi.", response_format: "flac", stream: true }), {
		input: "Hi.",
		response_format: "flac",
	})
	// `pcm` is raw samples and streams fine.
	assert.deepEqual(body_of({ input: "Hi.", response_format: "pcm", stream: true }), {
		input: "Hi.",
		response_format: "pcm",
		stream: true,
	})
	assert.deepEqual(streams_for("wav"), ["audio"])
	assert.deepEqual(streams_for("flac"), ["audio"], "a FLAC header carries a sample count")
	assert.deepEqual(streams_for("pcm"), ["audio", "sse"])
	assert.deepEqual(FORMATS, ["wav", "flac", "pcm"])
})

test("the splice is 0.25 s of raw samples, deliberately not frame-aligned", () => {
	assert.equal(SPLICE_SAMPLES, 6000)
	assert.equal(SPLICE_BYTES, 12000)
	assert.equal(SPLICE_SECONDS, 0.25)
	assert.equal(SPLICE_FRAMES, 3.125)
	assert.equal(SPLICE_FRAMES * FRAME_SAMPLES, SPLICE_SAMPLES)
	assert.notEqual(SPLICE_FRAMES, Math.round(SPLICE_FRAMES))
	// One splice before the second chunk, none before the first or after the
	// last: n chunks carry n-1 splices.
	assert.equal(splice_samples(0), 0)
	assert.equal(splice_samples(1), 0)
	assert.equal(splice_samples(3), 12000)
	assert.equal(splice_bytes(3), 24000)
	// The wire's own numbers expose it: samples counts every sample written,
	// frames only the model's.
	assert.equal(splice_from_wire(100, 100 * FRAME_SAMPLES + 2 * SPLICE_SAMPLES), 2 * SPLICE_SAMPLES)
	assert.equal(splice_from_wire(100, 100 * FRAME_SAMPLES), 0)
})

test("a refusal code is a result to read, not always a bug", () => {
	assert.match(refusal_note("voice_deleted"), /still exists|reserved/)
	assert.match(refusal_note("voice_is_builtin"), /floor|not removable/)
	assert.match(refusal_note("device_memory"), /chunk/)
	assert.match(refusal_note("unknown_voice"), /roster/)
	// The one note that is the room's own, not the endpoint's: a browser that
	// will not start the sound by itself has not lost the audio.
	assert.match(refusal_note("autoplay"), /already there/)
	assert.equal(refusal_note("something_new"), "", "the endpoint's own codes get no invented note")
})

test("create_body carries the clip, its transcript when typed, and tone both ways", () => {
	assert.deepEqual(create_body({}), {})
	assert.deepEqual(
		create_body({
			name: "Jade",
			ref_audio: "AAE=",
			ref_text: " the words ",
			language_code: "en",
			gender: "",
			age: "young",
			accent: "",
			tones: "",
			tone: ["warm", "", "dry"],
			description: "a voice",
		}),
		{
			name: "Jade",
			ref_audio: "AAE=",
			ref_text: " the words ",
			language_code: "en",
			age: "young",
			tone: ["warm", "dry"],
			description: "a voice",
		},
	)
	assert.deepEqual(create_body({ name: "j", ref_audio: "x", ref_text: "y", tone: "warm" }).tone, "warm")
	// A blank name/clip/transcript is left for the endpoint to refuse by name.
	assert.deepEqual(create_body({ name: "  ", ref_text: "" }), {})
})

test("the speech body never carries a reference clip", () => {
	// The composer speaks the picked voice, always: a clip loaded in the Clone
	// tab is that tab's to store, so Speak never quietly becomes a clone.
	const ref = to_base64(new Uint8Array([1, 2, 3, 4]))
	assert.deepEqual(
		body_of({ input: "Hi.", voice: "S3", ref_audio: ref, ref_text: "one two three" }),
		{ input: "Hi.", voice: "S3" },
	)
	// Even handed alone, there is nowhere for a reference half to go.
	assert.deepEqual(body_of({ input: "Hi.", ref_audio: ref }), { input: "Hi." })
	assert.deepEqual(body_of({ input: "Hi.", ref_text: "one two three" }), { input: "Hi." })
})

test("a clip alone is enough, and a transcript alone is no reference", () => {
	// The new rule: the clip travels whether or not its transcript was typed —
	// the server derives the words by ASR when `ref_text` is absent.
	assert.deepEqual(create_body({ name: "Jade", ref_audio: "AAE=" }), { name: "Jade", ref_audio: "AAE=" })
	assert.deepEqual(create_body({ name: "Jade", ref_audio: "AAE=", ref_text: "the words" }), {
		name: "Jade",
		ref_audio: "AAE=",
		ref_text: "the words",
	})
	// A transcript with no clip is not a reference at all.
	assert.deepEqual(create_body({ name: "Jade", ref_text: "the words" }), { name: "Jade" })
	assert.deepEqual(create_body({ name: "Jade", ref_audio: "  ", ref_text: "  " }), { name: "Jade" })
})

test("a microphone failure is a refusal the page can explain", () => {
	// `getUserMedia`'s DOMException names map to codes with a note, so a
	// refused mic or a plain-http page says why rather than looking dead.
	assert.deepEqual(mic_refusal({ name: "NotAllowedError", message: "denied" }), {
		status: 0,
		code: "mic_denied",
		message: "NotAllowedError — denied",
	})
	assert.equal(mic_refusal({ name: "SecurityError", message: "plain http" }).code, "mic_insecure")
	assert.equal(mic_refusal({ name: "NotFoundError", message: "none" }).code, "mic_missing")
	assert.equal(mic_refusal({ name: "NotSupportedError", message: "noluck" }).code, "mic_unsupported")
	assert.equal(mic_refusal(null).code, "mic_failed")
	assert.match(mic_refusal(null).message, /getUserMedia — no reason given/)
	// Every code it can raise has a sentence, and the insecure context names
	// the road back (https, or localhost).
	for (const code of ["mic_insecure", "mic_denied", "mic_missing", "mic_unsupported", "mic_failed", "record_failed"])
		assert.ok(refusal_note(code), `${code} must say why`)
	assert.match(refusal_note("mic_insecure"), /https|localhost/)
})

test("wrap_wav is a RIFF container a reader can walk back", () => {
	const pcm = new Uint8Array(FRAME_BYTES)
	const wav = wrap_wav(pcm)
	assert.equal(wav.byteLength, 44 + FRAME_BYTES)
	const at = (i, n) => String.fromCharCode(...wav.subarray(i, i + n))
	assert.equal(at(0, 4), "RIFF")
	assert.equal(at(8, 4), "WAVE")
	assert.equal(at(12, 4), "fmt ")
	assert.equal(at(36, 4), "data")
	const view = new DataView(wav.buffer)
	assert.equal(view.getUint32(4, true), 36 + FRAME_BYTES)
	assert.equal(view.getUint16(20, true), 1, "PCM")
	assert.equal(view.getUint16(22, true), 1, "mono")
	assert.equal(view.getUint32(24, true), 24000)
	assert.equal(view.getUint32(28, true), 48000, "byte rate")
	assert.equal(view.getUint32(40, true), FRAME_BYTES)
})

test("the tree has one RIFF container, and the pixel walks import it", () => {
	// **`wrap_wav` is the survivor** (`docs/vidni.md` §6): the play room, the
	// stage that answers it and the kurji walk's record all write the same 44
	// bytes for the same PCM, and three hand-built headers were three chances to
	// drift one from the others. A walk that spells `RIFF` again is the red.
	for (const rel of ["../../e2e/pixels/play.mjs", "../../e2e/pixels/stage.mjs", "../../e2e/pixels/audio.mjs"]) {
		const src = strip_comments(readFileSync(new URL(rel, import.meta.url), "utf8"))
		assert.match(
			src,
			/import \{[^}]*\bwrap_wav\b[^}]*\} from "\.\.\/\.\.\/apps\/play\/speech\.js"/,
			`${rel} imports the one container`,
		)
		assert.doesNotMatch(src, /RIFF/, `${rel} spells the container again`)
	}
})

test("pcm_floats decodes s16le to the -1..1 the AudioContext takes", () => {
	// +32767, -32768, 0 in little-endian s16.
	const bytes = new Uint8Array([0xff, 0x7f, 0x00, 0x80, 0x00, 0x00])
	const f = pcm_floats(bytes)
	assert.equal(f.length, 3)
	assert.ok(f[0] > 0.999 && f[0] < 1)
	assert.equal(f[1], -1)
	assert.equal(f[2], 0)
})

test("sse_parse holds whole frames and gives the tail back", () => {
	const one = 'data: {"type":"speech.audio.delta","audio":"AAE="}\n\n'
	const { events, rest } = sse_parse(one + 'data: {"type":"speech.audio.do')
	assert.equal(events.length, 1)
	assert.equal(events[0].data, '{"type":"speech.audio.delta","audio":"AAE="}')
	assert.equal(rest, 'data: {"type":"speech.audio.do', "the half frame waits for the next chunk")
	// Feeding the tail back completes the second frame.
	const more = sse_parse(rest + 'ne","frames":1}\n\n')
	assert.equal(more.events.length, 1)
	assert.equal(more.events[0].data, '{"type":"speech.audio.done","frames":1}')
	assert.equal(more.rest, "")
	// An `event:` line and several `data:` lines are the spec's shape too.
	const named = sse_parse("event: ping\ndata: one\ndata: two\n\n")
	assert.deepEqual(named.events[0], { event: "ping", data: "one\ntwo" })
})

test("sse_frame names the stage's events and decodes the delta", () => {
	const delta = sse_frame({
		event: "",
		data: JSON.stringify({ type: "speech.audio.delta", audio: to_base64(new Uint8Array([1, 2])), mime_type: "audio/pcm" }),
	})
	assert.equal(delta.type, "speech.audio.delta")
	assert.deepEqual([...delta.pcm], [1, 2])

	const done = sse_frame({
		event: "",
		data: JSON.stringify({ type: "speech.audio.done", frames: 17, samples: 32640, chunks: 2, chunk_frames: [8, 9], stop: "eos" }),
	})
	assert.deepEqual(done, {
		type: "speech.audio.done",
		frames: 17,
		samples: 32640,
		chunks: 2,
		chunk_frames: [8, 9],
		stop: "eos",
	})
	// The endpoint's own frame count is the module's arithmetic: 17 frames.
	assert.equal(frames_of(17 * FRAME_BYTES), 17)

	const error = sse_frame({
		event: "",
		data: JSON.stringify({ type: "speech.audio.error", code: "speech_failed", message: "the chain gave out" }),
	})
	assert.equal(error.error.code, "speech_failed")
	assert.equal(error.error.message, "the chain gave out")

	const unknown = sse_frame({ event: "", data: "keep-alive" })
	assert.equal(unknown.type, "")
	assert.equal(unknown.text, "keep-alive")
})

test("a run the stage refused yields no clip", () => {
	// The room's own seam: the body's bytes → `sse_parse` → `sse_frame` →
	// the fold `Audio.svelte::take` does over what it hands back.
	const run = (text) => {
		const pieces = []
		let error = null
		for (const ev of sse_parse(text).events) {
			const frame = sse_frame(ev)
			if (frame.type === "speech.audio.delta") pieces.push(frame.pcm)
			else if (frame.type === "speech.audio.error") error = frame.error
		}
		return { pieces, error }
	}
	const delta = `data: ${JSON.stringify({
		type: "speech.audio.delta",
		audio: to_base64(new Uint8Array([1, 2, 3, 4])),
	})}\n\n`
	const refusal = `data: ${JSON.stringify({
		type: "speech.audio.error",
		code: "speech_failed",
		message: "the chain gave out",
	})}\n\n`
	const done = `data: ${JSON.stringify({ type: "speech.audio.done", frames: 1, samples: 2 })}\n\n`

	// A clean run of deltas is the clip.
	const clean = run(delta + delta + done)
	assert.deepEqual([...stream_clip(clean.pieces, clean.error).pcm], [1, 2, 3, 4, 1, 2, 3, 4])

	// The same deltas, then the stage's own refusal: no clip at all, so
	// `finish_stream` mints no url and no name.
	const refused = run(delta + refusal + done)
	assert.equal(refused.pieces.length, 1, "the frames before the refusal still arrived")
	assert.equal(stream_clip(refused.pieces, refused.error), null)
	// And the refusal's own code and words survive for the strip.
	assert.equal(refused.error.code, "speech_failed")
	assert.equal(refused.error.message, "the chain gave out")
})

test("base64 makes the round trip both ways", () => {
	const bytes = new Uint8Array(70000).map((_, i) => (i * 7) % 256)
	assert.deepEqual(from_base64(to_base64(bytes)), bytes)
	assert.deepEqual([...from_base64("AAE=")], [0, 1])
	assert.deepEqual([...from_base64("")], [])
	assert.deepEqual([...from_base64(" AA E= \n")], [0, 1])
})

test("a refusal keeps the endpoint's status, code and words", () => {
	assert.deepEqual(
		refusal_of(400, { error: { message: "no such voice", type: "invalid_request_error", code: "unknown_voice" } }),
		{ status: 400, code: "unknown_voice", message: "no such voice" },
	)
	assert.deepEqual(refusal_of(503, "unavailable: stage"), {
		status: 503,
		code: "",
		message: "unavailable: stage",
	})
	assert.deepEqual(refusal_of(400, {}), { status: 400, code: "", message: "HTTP 400" })
	// The in-band event is the same shape with no HTTP status.
	assert.deepEqual(
		in_band_error({ code: "speech_failed", message: "it gave out" }),
		{ status: 0, code: "speech_failed", message: "it gave out" },
	)
	assert.equal(in_band_error("").message, "the stream failed")
})

test("the URLs come off the base, a trailing slash forgiven", () => {
	assert.equal(speech_url(), "http://tarak:4040/v1/audio/speech")
	assert.equal(speech_url("http://elsewhere:9/"), "http://elsewhere:9/v1/audio/speech")
	assert.equal(roster_url(), "http://tarak:4040/v1/audio/voices")
	assert.equal(models_url(), "http://tarak:4040/v1/models")
	assert.equal(models_url("http://elsewhere:9/"), "http://elsewhere:9/v1/models")
	assert.equal(roster_url(" tarak:4040 "), "tarak:4040/v1/audio/voices")
	assert.equal(voice_url(DEFAULT_BASE, "jade-3f2a"), "http://tarak:4040/v1/audio/voices/jade-3f2a")
	assert.equal(
		voice_url("http://elsewhere:9/", "a b"),
		"http://elsewhere:9/v1/audio/voices/a%20b",
		"an id with a space stays one path segment",
	)
})
