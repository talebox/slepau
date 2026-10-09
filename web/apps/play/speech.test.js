/**
 * The audio room's rules, under plain `node --test` — no DOM, no server.
 *
 * The module's own promise is that the page's arithmetic is the stage's
 * arithmetic and that no refused shape leaves the page by accident, so these
 * cells pin the numbers the endpoint advertises (24 kHz, 1920 samples and
 * 3840 bytes per 80 ms frame, 750 frames to the 60 s cap, the 6000-sample
 * chunk splice), the bodies built from the fields (speech and create), the
 * roster's rows as a picker with the alias table, the refusal notes, the WAV
 * container raw PCM needs, the SSE frames the stream hands back, the clip a
 * refused run must not become, and the one
 * reference-clip header both a clone and a roster create carry.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	ALIASES,
	ALIAS_NAMES,
	body_of,
	create_body,
	DEFAULT_BASE,
	DEFAULT_VOICE,
	facts_of,
	FALLBACK_VOICES,
	FORMATS,
	FRAME_BYTES,
	FRAME_SAMPLES,
	frames_of,
	from_base64,
	in_band_error,
	is_deletable,
	MAX_FRAMES,
	MAX_SECONDS,
	pcm_floats,
	ref_check,
	refusal_note,
	refusal_of,
	roster_of,
	roster_search,
	roster_url,
	seconds_of,
	SPLICE_BYTES,
	SPLICE_FRAMES,
	SPLICE_SAMPLES,
	SPLICE_SECONDS,
	speaker_of,
	speech_url,
	splice_bytes,
	splice_from_wire,
	splice_samples,
	sse_frame,
	sse_parse,
	stream_clip,
	streams_for,
	to_base64,
	voice_options,
	voice_url,
	wrap_wav,
} from "./speech.js"

/** A roster page, as `GET /v1/audio/voices` answers it (`tarak:4040`). */
const ROSTER = {
	object: "list",
	data: [
		{ id: "afonso", object: "voice", name: "Afonso", kind: "builtin", source: "external-reference", frames: 106, duration_s: 8.48, peak_dbfs: -0.85, rms_dbfs: -18.49, created_at: 1791499978, deleted_at: null },
		{ id: "jade-3f2a", object: "voice", name: "Jade", kind: "user", source: "upload", frames: 60, duration_s: 4.8, peak_dbfs: -1.2, rms_dbfs: -19.0, created_at: 1791500000, deleted_at: null },
	],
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

test("the roster is the endpoint's rows, with the published ten as fallback", () => {
	const got = roster_of(ROSTER)
	assert.equal(got.from, "endpoint")
	assert.deepEqual(got.rows.map((r) => r.id), ["afonso", "jade-3f2a"])
	// An empty roster is an empty list, not a failure.
	assert.deepEqual(roster_of({ object: "list", data: [] }), { rows: [], from: "endpoint" })
	const none = roster_of(null)
	assert.equal(none.from, "fallback", "the room must be able to say which it got")
	assert.deepEqual(none.rows, [])
	// A row with no id is not a voice to offer.
	assert.deepEqual(roster_of({ data: [{ name: "x" }] }).rows, [])
})

test("the picker is the roster, the ten speakers, and the eleven aliases", () => {
	const from_stage = voice_options(ROSTER)
	assert.equal(from_stage.from, "endpoint")
	const [roster, speakers, aliases] = from_stage.groups
	assert.equal(roster.label, "roster")
	assert.deepEqual(
		roster.options.map((o) => [o.value, o.name, o.kind]),
		[
			["afonso", "Afonso", "builtin"],
			["jade-3f2a", "Jade", "user"],
		],
		"a built-in vs. yours is what the kind is for",
	)
	assert.deepEqual(speakers.options.map((o) => o.value), FALLBACK_VOICES)
	assert.equal(aliases.options.length, 11)
	assert.deepEqual(
		aliases.options.map((o) => [o.value, o.maps_to]),
		ALIAS_NAMES.map((a) => [a, ALIASES[a]]),
	)
	// No option shadows another: a roster id is checked after the speakers and
	// the aliases, and the alias values are all distinct from the speaker ids.
	const values = from_stage.groups.flatMap((g) => g.options.map((o) => o.value))
	assert.equal(new Set(values).size, values.length)

	// When the roster call fails, the ten speakers are what is offered.
	const no_stage = voice_options(null)
	assert.equal(no_stage.from, "fallback")
	assert.deepEqual(no_stage.groups.map((g) => g.label), ["speakers"])
	assert.deepEqual(no_stage.groups[0].options.map((o) => o.value), FALLBACK_VOICES)

	// An empty roster still gets the speakers and the aliases.
	assert.deepEqual(voice_options({ data: [] }).groups.map((g) => g.label), [
		"roster",
		"speakers",
		"aliases",
	])
})

test("the roster through a search box is a bounded, filtered list", () => {
	const rows = ROSTER.data
	// A blank query is the head of the roster, capped — never the whole sheet.
	assert.deepEqual(roster_search(rows, "", 1).rows.map((r) => r.id), ["afonso"])
	assert.equal(roster_search(rows, "", 1).total, 2, "the total still tells the truth")
	// Substring, case-insensitive, over the id, the name and the kind.
	assert.deepEqual(roster_search(rows, "JADE", 10).rows.map((r) => r.id), ["jade-3f2a"])
	assert.deepEqual(roster_search(rows, "afon", 10).rows.map((r) => r.id), ["afonso"])
	assert.deepEqual(roster_search(rows, "user", 10).rows.map((r) => r.id), ["jade-3f2a"])
	assert.equal(roster_search(rows, "  zzz  ", 10).total, 0, "a trimmed query, no match")
	// The cap bounds the surface; the total counts every match.
	const many = Array.from({ length: 100 }, (_, i) => ({
		id: `v${i}`,
		name: `V${i}`,
		kind: "builtin",
	}))
	assert.equal(roster_search(many, "", 40).rows.length, 40)
	assert.equal(roster_search(many, "", 40).total, 100)
	assert.equal(roster_search(many, "", 0).rows.length, 0)
	// Nothing to search is an empty result, not a throw.
	assert.deepEqual(roster_search(null, "x"), { rows: [], total: 0 })
})

test("a roster row's measured facts stay one compact line", () => {
	assert.equal(
		facts_of({ duration_s: 8.48, frames: 106, peak_dbfs: -0.85, rms_dbfs: -18.49 }),
		"8.48 s · 106 frames · peak -0.85 / rms -18.49 dBFS"
	)
	assert.equal(facts_of({ id: "afonso", kind: "builtin" }), "", "no measurement, no claim")
	assert.equal(facts_of(null), "")
})

test("the alias table is the server's own mapping onto the ten speakers", () => {
	assert.equal(ALIAS_NAMES.length, 11)
	assert.equal(DEFAULT_VOICE, "S0")
	assert.equal(ALIASES.alloy, DEFAULT_VOICE, "alloy is who speaks when nothing is named")
	assert.equal(ALIASES.nova, "S4")
	assert.equal(ALIASES.sage, "S9")
	assert.equal(ALIASES.verse, "S9", "eleven names, ten speakers — sage and verse share S9")
	for (const [name, speaker] of Object.entries(ALIASES))
		assert.ok(FALLBACK_VOICES.includes(speaker), `${name} maps onto a released speaker`)
	// Case-insensitive, and a roster id is not a speaker.
	assert.equal(speaker_of("s9"), "S9")
	assert.equal(speaker_of("NOVA"), "S4")
	assert.equal(speaker_of("Verse"), "S9")
	assert.equal(speaker_of("S10"), null)
	assert.equal(speaker_of("afonso"), null)
	assert.equal(speaker_of("jade-3f2a"), null)
	assert.equal(speaker_of(""), null)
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
	assert.equal(refusal_note("something_new"), "", "the endpoint's own codes get no invented note")
})

test("create_body names the clip and its transcript, and takes tone both ways", () => {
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

test("the clone pair travels together", () => {
	const ref = to_base64(new Uint8Array([1, 2, 3, 4]))
	assert.deepEqual(body_of({ input: "Hi.", ref_audio: ref, ref_text: "one two three" }), {
		input: "Hi.",
		ref_audio: ref,
		ref_text: "one two three",
	})
	// One without the other is kept as given: the endpoint's own
	// `missing_reference` is the result the playground wants to show.
	assert.deepEqual(body_of({ input: "Hi.", ref_audio: ref }), { input: "Hi.", ref_audio: ref })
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
	// …and the room's own clone check accepts what its wrap makes.
	assert.deepEqual(ref_check(wav), { ok: true, reason: null, sample_rate: 24000, channels: 1 })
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

test("a clone clip is judged by its own header, in the page's words", () => {
	assert.deepEqual(ref_check(new Uint8Array(64)), {
		ok: false,
		reason: "not a RIFF/WAVE",
		sample_rate: null,
		channels: null,
	})
	assert.equal(ref_check(new TextEncoder().encode("RIFFxxxxWAVE")).reason, "not a RIFF/WAVE")
	assert.equal(ref_check(wrap_wav(new Uint8Array(4), { sample_rate: 44100 })).reason, "not 24 kHz")
	assert.equal(ref_check(wrap_wav(new Uint8Array(4), { channels: 2 })).reason, "not mono")
	// The numbers it did find come back with the verdict.
	const wrong = ref_check(wrap_wav(new Uint8Array(4), { sample_rate: 16000 }))
	assert.equal(wrong.sample_rate, 16000)
	assert.equal(wrong.channels, 1)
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
	assert.equal(roster_url(" tarak:4040 "), "tarak:4040/v1/audio/voices")
	assert.equal(voice_url(DEFAULT_BASE, "jade-3f2a"), "http://tarak:4040/v1/audio/voices/jade-3f2a")
	assert.equal(
		voice_url("http://elsewhere:9/", "a b"),
		"http://elsewhere:9/v1/audio/voices/a%20b",
		"an id with a space stays one path segment",
	)
})
