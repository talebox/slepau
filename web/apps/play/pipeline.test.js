/**
 * The voice session's rules, under plain `node --test` — no DOM, no socket.
 *
 * Every shape below is a line the running engine on `tarak:4040` actually
 * answered this worktree's probe (`.tmp/probe_voice.py`, output kept in
 * `.tmp/probe-*.out`), copied verbatim: the `ready` the session opened with,
 * a typed turn's `turn.done` (nothing came up, so the audio legs are `null`),
 * and a microphone turn's `turn.done` (the legs fill in). The cells pin the
 * framing byte for byte, the bodies, the event vocabulary, the waterfall and
 * its gaps, and the three lamps `ready.stub` lights.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	DEFAULT_MAX_TOKENS,
	DEFAULT_SILENCE_MS,
	DEFAULT_VOICE,
	GAPS,
	RATES,
	SESSION_PATH,
	STAGES,
	UPLINK,
	VERSION,
	WATERFALL,
	audio_frame,
	cancel_frame,
	chunks_of,
	close_refusal,
	commit_frame,
	frame_bytes_of,
	frame_of,
	frame_seconds_of,
	hello_body,
	hello_frame,
	history_entry,
	history_of,
	mono_of,
	ms_line,
	pcm_s16,
	peak_of,
	ready_facts_of,
	ws_url,
	speaking_frame,
	stage_lamps,
	text_body,
	text_frame,
	turn_body,
	turn_frame,
	turns_to_history,
	UPLINK_NAMES,
	voice_frame,
	waterfall_of,
	segments_of,
} from "./pipeline.js"

const bytes = (...b) => Uint8Array.from(b)
const hex = (u8) => [...u8].map((b) => b.toString(16).padStart(2, "0")).join(" ")

/** `ready`, verbatim from the microphone probe (`rate: 24000` in HELLO). */
const READY = `{"type":"ready","v":1,"sample_rate":24000,"partial_every_ms":500,"window_ms":8000,"max_buffer_ms":30000,"silence_ms":333,"frame_ms":6,"voice":"jade","voice_instructions":null,"tts":{"rate":24000,"format":"pcm_s16le","frame_ms":80},"half_duplex":true,"stub":{"asr":false,"turn":false,"voice":false},"t0":1792160043180799}`

/** A `TEXT` turn's `turn.done` — no audio came up: four legs are `null`. */
const TYPED_DONE = `{"type":"turn.done","turn_id":7,"t_audio_first_recv":null,"t_first_partial":null,"t_end_of_turn_at":null,"t_end_of_turn_delivered":null,"t_final":null,"t_ttft":1485.546587,"t_first_clause":1834.751196,"t_first_tts_byte":2121.819551,"t_first_audio_delta":2121.855481,"t_interrupted":null,"t_response_done":2678.069772,"cache":{"looked_up":true,"hit_tokens":108,"prompt_tokens":117,"lookup_ms":2.1139200000000002},"prefill":{"tokens":9,"ms":1477.2085260000001},"queued_ms":2.210682,"step_ms_first":1477.2039260000001,"gen_tokens":7,"t":2678.069772}`

/** An `AUDIO`+`COMMIT` turn's `turn.done` — the microphone road, legs filled. */
const MIC_DONE = `{"type":"turn.done","turn_id":9,"t_audio_first_recv":33.659504999999996,"t_first_partial":3830.487261,"t_end_of_turn_at":null,"t_end_of_turn_delivered":null,"t_final":3889.45887,"t_ttft":5055.593436,"t_first_clause":5580.883792,"t_first_tts_byte":5884.751969,"t_first_audio_delta":5884.919541,"t_interrupted":null,"t_response_done":10247.380765000002,"cache":{"looked_up":true,"hit_tokens":106,"prompt_tokens":117,"lookup_ms":10.932247},"prefill":{"tokens":11,"ms":1152.686272},"queued_ms":11.008818999999999,"step_ms_first":1152.681632,"gen_tokens":48,"t":10247.380765000002}`

const frame = (data) => ({ event: "", data })

test("the route is the speech route's box with the session's path", () => {
	assert.equal(SESSION_PATH, "/v1/voice/session")
	assert.equal(ws_url(), "ws://tarak:4040/v1/voice/session")
	assert.equal(ws_url("http://tarak:4040/"), "ws://tarak:4040/v1/voice/session")
	assert.equal(ws_url("http://127.0.0.1:8079"), "ws://127.0.0.1:8079/v1/voice/session")
	// the scheme swap: an `https:` base is a `wss://` socket, never a `ws://`
	assert.equal(ws_url("https://tarak:4040"), "wss://tarak:4040/v1/voice/session")
	assert.equal(ws_url("https://tarak:4040/"), "wss://tarak:4040/v1/voice/session")
})

test("a close is read as what the socket actually said", () => {
	// the engine's own clean close after an in-band refusal
	const clean = close_refusal(1000, "", "ws://tarak:4040/v1/voice/session")
	assert.equal(clean.status, 0)
	assert.equal(clean.code, "session_closed")
	assert.match(clean.message, /the engine closed the session · ws:/)
	// a refused handshake: no code was read at all, so the page names the URL
	// it dialled and the 1006 the browser reports, never a status it guessed
	const refused = close_refusal(1006, "", "ws://tarak:4040/v1/voice/session")
	assert.equal(refused.code, "ws_unreachable")
	assert.match(refused.message, /handshake was refused/)
	assert.match(refused.message, /ws:\/\/tarak:4040\/v1\/voice\/session/)
	// the shapes the room already reads hold: status, code, message
	for (const r of [clean, refused, close_refusal(1005), close_refusal(4999, "bye")])
		assert.deepEqual(Object.keys(r), ["status", "code", "message"])
	assert.match(close_refusal(1005).message, /no status/)
	assert.match(close_refusal(4999, "bye").message, /code 4999 — bye/)
	// a reason the engine did send is kept
	assert.match(close_refusal(1000, "idle").message, /— idle/)
})

test("the framing is [kind u8][len u32 BE][payload], byte for byte", () => {
	assert.equal(UPLINK.hello, 0)
	assert.equal(UPLINK.audio, 1)
	assert.equal(UPLINK.commit, 2)
	assert.equal(UPLINK.cancel, 3)
	assert.equal(UPLINK.speaking, 4)
	assert.equal(UPLINK.turn, 5)
	assert.equal(UPLINK.text, 6)

	assert.equal(hex(frame_of(UPLINK.hello)), "00 00 00 00 00")
	assert.equal(hex(frame_of(UPLINK.audio, bytes(1, 2, 3))), "01 00 00 00 03 01 02 03")
	assert.equal(hex(frame_of(UPLINK.speaking, bytes(1))), "04 00 00 00 01 01")
	// the length is big-endian, and 300 is two bytes' worth of it
	const long = frame_of(UPLINK.audio, new Uint8Array(300))
	assert.equal(hex(long.subarray(0, 5)), "01 00 00 01 2c")
	assert.equal(long.byteLength, 305)
})

test("the shutters are the wire's own one-byte and empty frames", () => {
	assert.equal(hex(commit_frame()), "02 00 00 00 00")
	assert.equal(hex(cancel_frame()), "03 00 00 00 00")
	assert.equal(hex(speaking_frame(true)), "04 00 00 00 01 01")
	assert.equal(hex(speaking_frame(false)), "04 00 00 00 01 00")
	assert.equal(hex(audio_frame(bytes(0, 0))), "01 00 00 00 02 00 00")
})

test("HELLO carries the client's own rate, and drops a blank instruction", () => {
	const body = hello_body({ rate: 48000, voice: "afonso", silence_ms: 700, t_client: 5 })
	assert.deepEqual(body, {
		v: VERSION,
		rate: 48000,
		voice: "afonso",
		system_mode: "voice",
		endpoint: { silence_ms: 700 },
		t_client: 5,
	})
	assert.equal("voice_instructions" in body, false)
	assert.deepEqual(
		hello_body({ voice_instructions: "  warm, slow  " }).voice_instructions,
		"warm, slow",
	)
	// the defaults are the route's own
	const bare = hello_body()
	assert.equal(bare.rate, 24000)
	assert.equal(bare.voice, DEFAULT_VOICE)
	assert.equal(bare.endpoint.silence_ms, DEFAULT_SILENCE_MS)
	// a hello frame round-trips: kind 0, then JSON the engine can read
	const framed = hello_frame({ rate: 16000, t_client: 9 })
	const view = new DataView(framed.buffer)
	assert.equal(framed[0], 0)
	assert.equal(view.getUint32(1, false), framed.byteLength - 5)
	assert.equal(JSON.parse(new TextDecoder().decode(framed.subarray(5))).rate, 16000)
})

test("TURN sends the ordered transcript before the audio, and the cap", () => {
	const body = turn_body({
		turn_id: 9,
		history: [
			{ role: "system", content: "You are a helpful voice assistant." },
			{ role: "user", content: "hello" },
			{ role: "assistant", content: "hi there, how are", interrupted: true, spoken_bytes: 27 },
		],
		max_tokens: 64,
		t_client: 100,
	})
	assert.equal(body.turn_id, 9)
	assert.deepEqual(body.gen, { max_tokens: 64 })
	assert.deepEqual(body.history[0], { role: "system", content: "You are a helpful voice assistant." })
	assert.deepEqual(body.history[2], {
		role: "assistant",
		content: "hi there, how are",
		interrupted: true,
		spoken_bytes: 27,
	})
	// a clean entry carries neither marker
	assert.deepEqual(history_entry({ role: "user", content: "x" }), { role: "user", content: "x" })
	assert.equal("interrupted" in history_entry({ content: "x", interrupted: false }), false)
	assert.equal("spoken_bytes" in history_entry({ content: "x", spoken_bytes: 0 }), false)
	assert.equal(turn_body({}).gen.max_tokens, DEFAULT_MAX_TOKENS)
	assert.deepEqual(history_of(null), [])
})

test("TEXT is a typed turn, and sends no history key when there is none", () => {
	assert.deepEqual(text_body({ turn_id: 3, text: "Say hello." }), { turn_id: 3, text: "Say hello." })
	assert.deepEqual(text_body({ turn_id: 3, text: "hi", history: [] }), { turn_id: 3, text: "hi" })
	assert.deepEqual(text_body({ turn_id: 3, text: "hi", history: [{ role: "user", content: "yo" }] }), {
		turn_id: 3,
		text: "hi",
		history: [{ role: "user", content: "yo" }],
	})
	const framed = text_frame({ turn_id: 7, text: "…" })
	assert.equal(framed[0], 6)
})

test("voice_frame reads the session's own vocabulary", () => {
	const ready = voice_frame(frame(READY))
	assert.equal(ready.type, "ready")
	assert.equal(ready.sample_rate, 24000)
	assert.equal(ready.tts.frame_ms, 80)
	assert.deepEqual(ready.stub, { asr: false, turn: false, voice: false })

	const clause = voice_frame(
		frame(
			`{"type":"speech.clause","clause_id":0,"text":"I can't show you a live picture here, ","spoken":"I can't show you a live picture here,","covers":[0,38],"first":true,"turn_id":9,"t":5580.883792}`,
		),
	)
	assert.equal(clause.type, "speech.clause")
	assert.deepEqual(clause.covers, [0, 38])
	assert.equal(clause.first, true)

	const delta = voice_frame(
		frame(`{"type":"response.text.delta","delta":"Hello","index":0,"turn_id":7,"t":1048.027505}`),
	)
	assert.deepEqual(delta, { type: "response.text.delta", delta: "Hello", index: 0, turn_id: 7, t: 1048.027505 })

	const partial = voice_frame(
		frame(
			`{"type":"transcript.partial","seq":1,"text":"","stable_bytes":0,"stable_until_ms":0,"language":null,"buffer_ms":500,"decode_ms":3623.715,"rows":22,"tokens":4,"turn_id":9,"t":3830.487261}`,
		),
	)
	assert.equal(partial.type, "transcript.partial")
	assert.equal(partial.seq, 1)

	// an audio delta carries its base64 decoded, like the speech stream's
	const from_wire = voice_frame(frame(`{"type":"audio.delta","audio":"AQACAA==","seq":1,"last":false}`))
	assert.equal(from_wire.type, "audio.delta")
	assert.equal(from_wire.pcm.byteLength, 4)
	assert.deepEqual([...from_wire.pcm], [1, 0, 2, 0])

	// a frame that is not JSON keeps its text rather than vanishing
	assert.deepEqual(voice_frame({ event: "oddity", data: "not json" }), { type: "oddity", text: "not json" })
})

test("the waterfall is the legs in stage order, nulls and all", () => {
	const w = waterfall_of(JSON.parse(MIC_DONE))
	assert.deepEqual(
		w.legs.map((l) => l.key),
		WATERFALL.map((l) => l.key),
	)
	assert.equal(w.legs[0].ms, 33.659504999999996)
	assert.equal(w.legs.find((l) => l.key === "t_end_of_turn_at").ms, null)
	assert.equal(w.legs.find((l) => l.key === "t_response_done").ms, 10247.380765000002)
	assert.equal(w.gen_tokens, 48)
	assert.deepEqual(w.cache, { hit_tokens: 106, prompt_tokens: 117, lookup_ms: 10.932247, looked_up: true })
	assert.deepEqual(w.prefill, { tokens: 11, ms: 1152.686272 })

	// the four gaps the room names, each the difference of its own legs
	const gap = (label) => w.gaps.find((g) => g.label === label).ms
	assert.equal(gap("final → ttft"), 5055.593436 - 3889.45887)
	assert.equal(gap("ttft → first tts byte"), 5884.751969 - 5055.593436)
	assert.equal(gap("first tts byte → first audio delta"), 5884.919541 - 5884.751969)
	assert.deepEqual(
		w.gaps.map((g) => g.label),
		GAPS.map((g) => g.label),
	)
	// each leg carries the gap that ends at it, so the panel reads in one pass
	assert.equal(w.legs.find((l) => l.key === "t_ttft").gap.label, "final → ttft")
	assert.equal(w.legs.find((l) => l.key === "t_ttft").gap.ms, 5055.593436 - 3889.45887)
	assert.equal(w.legs.find((l) => l.key === "t_audio_first_recv").gap, null)
})

test("a typed turn's unused legs are null, never zero", () => {
	const w = waterfall_of(JSON.parse(TYPED_DONE))
	const leg = (key) => w.legs.find((l) => l.key === key)
	assert.equal(leg("t_audio_first_recv").ms, null)
	assert.equal(leg("t_final").ms, null)
	assert.equal(leg("t_end_of_turn_at").ms, null)
	assert.equal(leg("t_ttft").ms, 1485.546587)
	// a gap with a leg missing from the road is null too, and says so
	assert.equal(w.gaps.find((g) => g.label === "end of turn → final").ms, null)
	assert.equal(w.gaps.find((g) => g.label === "final → ttft").ms, null)
	assert.equal(w.gaps.find((g) => g.label === "ttft → first tts byte").ms, 2121.819551 - 1485.546587)
	assert.equal(w.interrupted, null)
	// `—`, not `0.00 s`: the difference is the thing worth showing
	assert.equal(ms_line(null), "—")
	assert.equal(ms_line(undefined), "—")
	assert.equal(ms_line(1477.208526), "1.48 s")
	assert.equal(ms_line(0), "0.00 s")
})

test("ready.stub is read into three lamps, and a silent wire is null", () => {
	const lamps = stage_lamps(JSON.parse(READY))
	assert.deepEqual(
		lamps.map((l) => l.key),
		STAGES.map((s) => s.key),
	)
	assert.deepEqual(lamps.map((l) => l.stub), [false, false, false])
	// a stage the wire calls a stub says so; one it does not name is null
	assert.deepEqual(stage_lamps({ stub: { asr: true, turn: false } }).map((l) => l.stub), [true, false, null])
	assert.deepEqual(stage_lamps({}).map((l) => l.stub), [null, null, null])
	assert.deepEqual(stage_lamps(null).map((l) => l.stub), [null, null, null])
})

test("ready's own facts are the session's, not the page's guesses", () => {
	const facts = ready_facts_of(JSON.parse(READY))
	assert.equal(facts.sample_rate, 24000)
	assert.equal(facts.silence_ms, 333)
	assert.equal(facts.frame_ms, 6)
	assert.equal(facts.window_ms, 8000)
	assert.equal(facts.tts_rate, 24000)
	assert.equal(facts.tts_frame_ms, 80)
	assert.equal(facts.half_duplex, true)
	assert.equal(facts.voice, "jade")
	assert.equal(ready_facts_of(null), null)
})

test("the pacing frame is the rate's own arithmetic", () => {
	assert.equal(frame_bytes_of(24000, 80), 3840)
	assert.equal(frame_bytes_of(16000, 20), 640)
	assert.equal(frame_bytes_of(48000, 160), 15360)
	assert.equal(frame_seconds_of(24000, 80), 0.08)
	assert.ok(RATES.includes(24000))
	// s16le bytes in, frames out: the last one may be short
	assert.deepEqual(
		chunks_of(Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]), 4).map((c) => c.byteLength),
		[4, 4, 2],
	)
	assert.deepEqual(chunks_of(new Uint8Array(0), 4), [])
})

test("floats become s16le, and channels become the one mono stream", () => {
	const pcm = pcm_s16(Float32Array.from([0, 1, -1, 0.5]))
	const view = new DataView(pcm.buffer)
	assert.equal(view.getInt16(0, true), 0)
	assert.equal(view.getInt16(2, true), 0x7fff)
	assert.equal(view.getInt16(4, true), -0x8000)
	assert.equal(view.getInt16(6, true), 16383) // 0.5 * 0x7fff, truncated
	// a stereo pair is the mean of the two, so nothing needs a resampler here
	const mono = mono_of([Float32Array.from([1, 0]), Float32Array.from([0, 1])])
	assert.deepEqual([...mono], [0.5, 0.5])
	assert.deepEqual([...mono_of([Float32Array.from([1, 2])])], [1, 2])
	assert.equal(mono_of([]).length, 0)
})

test("a frame's peak is the loudest sample it carries, signed or not", () => {
	const one = pcm_s16(Float32Array.from([0, 0.25, -0.5]))
	assert.equal(peak_of(one), 16384) // 0.5 * 32768, the negative one
	assert.equal(peak_of(new Uint8Array(3840)), 0) // silence is a real answer
	assert.equal(peak_of(new Uint8Array(0)), 0)
	// the full negative rail is 32768 in magnitude, not -32768
	assert.equal(peak_of(Uint8Array.from([0x00, 0x80])), 32768)
})

test("the answer is cut at the clause spans the wire names", () => {
	const answer = "Hello there, it's great to meet you."
	const clauses = [
		{ clause_id: 0, covers: [0, 13], text: "Hello there, " },
		{ clause_id: 1, covers: [13, 36], text: "it's great to meet you." },
	]
	assert.deepEqual(
		segments_of(answer, clauses).map((s) => [s.text, s.clause?.clause_id ?? null]),
		[
			["Hello there, ", 0],
			["it's great to meet you.", 1],
		],
	)
	// a span the answer has not caught up with yet is clamped, and a hole
	// between two clauses stays plain text
	const partial = segments_of("Hello th", [{ covers: [0, 13] }])
	assert.deepEqual(partial.map((s) => s.text), ["Hello th"])
	assert.deepEqual(segments_of("abcdef", [{ covers: [0, 2] }, { covers: [4, 6] }]).map((s) => s.text), [
		"ab",
		"cd",
		"ef",
	])
	assert.deepEqual(segments_of("abc", []), [{ text: "abc", clause: null }])
	assert.deepEqual(segments_of("", []), [])
})

test("the history after a closed turn keeps an interrupted answer marked", () => {
	const history = turns_to_history([
		{ said: "what's the weather", answer: "It's warm and", interrupted: true, spoken_bytes: 27 },
		{ said: "say hello", answer: "Hello there." },
		{ said: "", answer: "" },
	])
	assert.deepEqual(history, [
		{ role: "user", content: "what's the weather" },
		{ role: "assistant", content: "It's warm and", interrupted: true, spoken_bytes: 27 },
		{ role: "user", content: "say hello" },
		{ role: "assistant", content: "Hello there." },
	])
	assert.deepEqual(turns_to_history(null), [])
})
