/**
 * The audio room's rules, under plain `node --test` — no DOM, no server.
 *
 * The module's own promise is that the page's arithmetic is the stage's
 * arithmetic and that no refused shape leaves the page by accident, so these
 * cells pin the numbers the endpoint advertises (24 kHz, 1920 samples and
 * 3840 bytes per 80 ms frame, 750 frames to the 60 s cap), the body that is
 * built from the fields, the WAV container raw PCM needs, the SSE frames the
 * stream hands back, and the clone clip's header read.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	body_of,
	FALLBACK_VOICES,
	FRAME_BYTES,
	FRAME_SAMPLES,
	frames_of,
	from_base64,
	in_band_error,
	MAX_FRAMES,
	MAX_SECONDS,
	models_url,
	pcm_floats,
	ref_check,
	refusal_of,
	seconds_of,
	speech_url,
	sse_frame,
	sse_parse,
	streams_for,
	to_base64,
	voices_of,
	wrap_wav,
} from "./speech.js"

/** The stage's own card, as `GET /v1/models` answers it (`tarak:4040`). */
const CARD = {
	object: "list",
	data: [
		{ id: "tiny-glm", object: "model", meta: { n_ctx: 32768 } },
		{
			id: "BreezeBlue/Breeze-TTS-2",
			object: "model",
			meta: { sample_rate: 24000, channels: 1, frame_ms: 80, frame_samples: 1920, speakers: FALLBACK_VOICES, max_frames: 750, max_seconds: 60 },
		},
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

test("the voice list is the stage's card, with the published ten as fallback", () => {
	const from_stage = voices_of(CARD)
	assert.deepEqual(from_stage.voices, FALLBACK_VOICES)
	assert.equal(from_stage.from, "endpoint")
	assert.equal(from_stage.model, "BreezeBlue/Breeze-TTS-2")

	const no_stage = voices_of(null)
	assert.deepEqual(no_stage.voices, ["S0", "S1", "S2", "S3", "S4", "S5", "S6", "S7", "S8", "S9"])
	assert.equal(no_stage.from, "fallback", "the room must be able to say which it got")
	assert.deepEqual(voices_of({ data: [{ id: "x" }] }).voices, FALLBACK_VOICES)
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

test("the body never carries speed, and never wav + sse", () => {
	// The stage refuses `speed` whenever it is present — there is no resampler
	// — so the page does not send one even if a field handed one over.
	assert.deepEqual(body_of({ input: "Hi.", speed: 2 }), { input: "Hi." })
	assert.deepEqual(body_of({ input: "Hi.", speed: "fast" }), { input: "Hi." })
	// `unsupported_combination`, refused by name; the picker closes it off and
	// the body cannot spell it either.
	assert.deepEqual(
		body_of({ input: "Hi.", response_format: "wav", stream_format: "sse" }),
		{ input: "Hi.", response_format: "wav" },
	)
	assert.deepEqual(streams_for("wav"), ["audio"])
	assert.deepEqual(streams_for("pcm"), ["audio", "sse"])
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
		data: JSON.stringify({ type: "speech.audio.done", frames: 17, samples: 32640, stop: "eos" }),
	})
	assert.deepEqual(done, { type: "speech.audio.done", frames: 17, samples: 32640, stop: "eos" })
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
	assert.equal(models_url(" tarak:4040 "), "tarak:4040/v1/models")
})
