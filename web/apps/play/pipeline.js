/**
 * Pipeline — the voice session's wire, in rules.
 *
 * The audio room's third page dials one more route on the same box, the
 * **websocket** `ws://…/v1/voice/session` (`pipeline.js`): one socket for a
 * conversation, so the first `AUDIO` frame reaches the session while the
 * person is still speaking, and the turn's events come back over the same
 * socket.
 *
 * **The framing is the new part.** Every uplink message is
 * `[kind: u8][len: u32 BE][payload]`, one frame per **binary** websocket
 * message — `HELLO` (0) opens the session, `TURN` (5) opens a turn with the
 * ordered transcript *before* the audio, `TEXT` (6) is a typed turn that
 * skips the ears entirely, `AUDIO` (1) is mono s16le at `HELLO.rate`,
 * `COMMIT` (2) is push-to-talk, `CANCEL` (3) stops the turn and `SPEAKING`
 * (4, one byte) is the client's own speaker flag. **The downlink is the same
 * SSE text**, one block per text message — `"event: ready\ndata: {…}\n\n"`,
 * then `turn.started`, `response.text.delta`, `speech.clause`,
 * `audio.delta`… — so the parsing is unchanged: it is
 * `speech.js::sse_parse`'s, and so is the base64-to-bytes road
 * (`speech.js::from_base64`), the floats the player eats
 * (`speech.js::pcm_floats`), the WAV container and the refusal reader.
 *
 * **The page this file is for has one showpiece**: `turn.done`'s latency
 * waterfall, which is why `WATERFALL`/`GAPS` exist here and not in the
 * component. Every leg is `null` on a turn that did not use it — a typed turn
 * has no `t_audio_first_recv`, no `t_final` — and a leg that did not run is
 * drawn as `—`, never as `0`: the difference between "instant" and "not on
 * this road" is itself the thing worth looking at.
 *
 * **`ready.stub` is read, not assumed.** It names which of the three stages
 * (`asr`, `turn`, `voice`) is a stub; this module turns it into the three
 * lamps the page shows, and answers `null` for a stage the wire did not name,
 * so the page tells the truth on its own and stays true if one is stubbed
 * again.
 *
 * `DEFAULT_BASE` and the stage's own constants come from `speech.js`: it is
 * one box, one room, one roster.
 */
import { DEFAULT_BASE, SAMPLE_RATE, from_base64, in_band_error, url_of } from "./speech.js"

/** The route's path, and the websocket URL off the same base as the speech
 *  route: the same host and path, with the socket's scheme — `ws://` for an
 *  `http:` base, `wss://` for an `https:` one. */
export const SESSION_PATH = "/v1/voice/session"
export const ws_url = (base = DEFAULT_BASE) =>
	url_of(base, SESSION_PATH).replace(/^http(s?):\/\//i, (_, tls) => (tls ? "wss://" : "ws://"))
/** The `HELLO` wire version the engine answers with. */
export const VERSION = 1
/** The engine's own defaults, as the route publishes them — and **this page's
 *  pair is its own**: a conversation opens on `jade` asked to sound `warm,
 *  intimate`, not on the speech page's roster pick (`room.js::ROOM_VOICE`).
 *  The session is the page that carries `voice_instructions`, so the two pages
 *  choose differently on purpose (the owner, 2026-10-17). */
export const DEFAULT_VOICE = "jade"
/** What the session asks the voice to sound like while the field is untouched.
 *  It rides `HELLO.voice_instructions`, and a blank field is *absent* on the
 *  wire — so clearing it clears it, rather than sending this default back. */
export const DEFAULT_INSTRUCTIONS = "warm, intimate"
export const DEFAULT_SILENCE_MS = 500
export const DEFAULT_MAX_TOKENS = 256
export const DEFAULT_SYSTEM_MODE = "voice"
/** The declared rates the picker offers, and the pacing choices in ms. */
export const RATES = [16000, 24000, 48000]
export const FRAME_MS_CHOICES = [20, 40, 80, 160]

/**
 * The uplink kinds, by the framed body's own first byte — the wire's table,
 * spelled so no call site holds a bare number.
 */
export const UPLINK = {
	hello: 0,
	audio: 1,
	commit: 2,
	cancel: 3,
	speaking: 4,
	turn: 5,
	text: 6,
}
/** The same kinds by name, for a fact line or a log. */
export const UPLINK_NAMES = ["HELLO", "AUDIO", "COMMIT", "CANCEL", "SPEAKING", "TURN", "TEXT"]

/** The three stages `ready.stub` reports on, in the order the page draws them. */
export const STAGES = [
	{ key: "asr", label: "ears", note: "the streaming ASR that turns AUDIO into words" },
	{ key: "turn", label: "head", note: "the model that writes the answer" },
	{ key: "voice", label: "voice", note: "the TTS stage that turns clauses into audio" },
]

const at = (v) => String(v ?? "").trim()
const num = (v, fallback) => {
	const n = Number(v)
	return Number.isFinite(n) ? n : fallback
}

/**
 * One uplink message as the wire frames it: a kind byte, the payload's length
 * as a big-endian u32, then the payload. This is the whole encoder — the
 * `HELLO` that opens, the `AUDIO` frames, and the one-byte `SPEAKING`.
 */
export function frame_of(kind, payload = new Uint8Array(0)) {
	const body = payload instanceof Uint8Array ? payload : new Uint8Array(payload ?? [])
	const out = new Uint8Array(5 + body.byteLength)
	out[0] = Number(kind) & 0xff
	new DataView(out.buffer).setUint32(1, body.byteLength, false)
	out.set(body, 5)
	return out
}

const json_frame = (kind, obj) => frame_of(kind, new TextEncoder().encode(JSON.stringify(obj)))

/**
 * `HELLO`'s body: `{v, rate, voice, voice_instructions?, system_mode,
 * endpoint:{silence_ms}, t_client}`. The rate is the one the *client's*
 * context runs at — the engine resamples into its own 24 kHz, which is the
 * point of declaring it — and `voice_instructions` is left out when blank.
 */
export function hello_body(fields = {}) {
	const body = {
		v: num(fields.v, VERSION),
		rate: num(fields.rate, SAMPLE_RATE),
		voice: at(fields.voice) || DEFAULT_VOICE,
		system_mode: at(fields.system_mode) || DEFAULT_SYSTEM_MODE,
		endpoint: { silence_ms: num(fields.silence_ms, DEFAULT_SILENCE_MS) },
		t_client: num(fields.t_client, 0),
	}
	const instructions = at(fields.voice_instructions)
	if (instructions) body.voice_instructions = instructions
	return body
}
export const hello_frame = (fields = {}) => json_frame(UPLINK.hello, hello_body(fields))

/**
 * One `history[]` entry as the wire takes it: the role and the words, and —
 * only where the turn really carried them — the interrupted marker and the
 * bytes of the answer the listener actually heard.
 */
export function history_entry(turn = {}) {
	const entry = { role: at(turn.role) || "user", content: String(turn.content ?? "") }
	const bytes = num(turn.spoken_bytes, 0)
	if (turn.interrupted) entry.interrupted = true
	if (bytes > 0) entry.spoken_bytes = bytes
	return entry
}

/** The ordered transcript, `TURN`'s own `history[]`. */
export const history_of = (turns) => (Array.isArray(turns) ? turns : []).map(history_entry)

/**
 * `TURN`'s body: the ordered transcript **before** the audio, so the head can
 * be looked up while the person is still speaking, plus the generation's one
 * read key and the client's clock.
 */
export function turn_body(fields = {}) {
	return {
		turn_id: num(fields.turn_id, 0),
		history: history_of(fields.history),
		gen: { max_tokens: num(fields.max_tokens, DEFAULT_MAX_TOKENS) },
		t_client: num(fields.t_client, 0),
	}
}
export const turn_frame = (fields = {}) => json_frame(UPLINK.turn, turn_body(fields))

/** `TEXT`'s body: a typed turn, entering at generation, skipping the ears. */
export function text_body(fields = {}) {
	const body = {
		turn_id: num(fields.turn_id, 0),
		text: String(fields.text ?? ""),
	}
	if (Array.isArray(fields.history) && fields.history.length) body.history = history_of(fields.history)
	return body
}
export const text_frame = (fields = {}) => json_frame(UPLINK.text, text_body(fields))

/** `AUDIO`: mono s16le at `HELLO.rate`, already framed. */
export const audio_frame = (bytes) => frame_of(UPLINK.audio, bytes)
/** `COMMIT`: push-to-talk — finalize now, no end-of-turn detection. */
export const commit_frame = () => frame_of(UPLINK.commit)
/** `CANCEL`: stop the turn, one flag for all three stages. */
export const cancel_frame = () => frame_of(UPLINK.cancel)
/** `SPEAKING`: one byte — the client's speaker is not silent, so a speech
 *  start on the other side is a barge-in. */
export const speaking_frame = (on) => frame_of(UPLINK.speaking, Uint8Array.of(on ? 1 : 0))

/**
 * One parsed SSE frame as the session's own vocabulary shapes it: the JSON
 * `data:` payload with its `type`, `audio.delta` carrying its base64 decoded
 * to the s16le bytes the player turns into floats, and an in-band `error`
 * carrying the stage's refusal object. A frame that is not JSON keeps its raw
 * text, so an unknown event is still visible rather than dropped.
 */
export function voice_frame(ev) {
	let payload = null
	try {
		payload = JSON.parse(ev?.data ?? "")
	} catch {
		payload = null
	}
	const type = (payload && typeof payload === "object" && payload.type) || ev?.event || ""
	if (type === "audio.delta") return { ...payload, type, pcm: from_base64(payload?.audio ?? "") }
	if (type === "error")
		return { ...(payload && typeof payload === "object" ? payload : {}), type, error: in_band_error(payload ?? ev?.data ?? "") }
	return payload && typeof payload === "object" ? { ...payload, type } : { type, text: ev?.data ?? "" }
}

/**
 * A websocket close as the room's own refusal shape (`refusal_of`'s
 * `{status, code, message}`) — there is no HTTP status here, so the code the
 * socket closed with is the whole fact. Measured against `tarak:4040`:
 * `1000` is the engine closing a session it is done with (its own refusal,
 * when there was one, arrived as an in-band `error` event first); `1005` is a
 * close carrying no status; `1006` — no code, no reason — is the abnormal
 * close of a refused handshake or an engine that is not there (a wrong path
 * answers `404` to the upgrade, which the renderer sees exactly this way).
 */
export function close_refusal(code, reason = "", url = "") {
	const at = url ? ` · ${url}` : ""
	const said = String(reason ?? "").trim()
	const n = Number.isFinite(Number(code)) ? Number(code) : 1005
	if (n === 1000)
		return {
			status: 0,
			code: "session_closed",
			message: `the engine closed the session${said ? ` — ${said}` : ""}${at}`,
		}
	if (n === 1006)
		return {
			status: 0,
			code: "ws_unreachable",
			message: `the socket never opened${at} — the handshake was refused, or no engine is there (close 1006)`,
		}
	if (n === 1005)
		return { status: 0, code: "session_closed", message: `the session closed with no status${at}` }
	return {
		status: 0,
		code: "session_closed",
		message: `the session closed with code ${n}${said ? ` — ${said}` : ""}${at}`,
	}
}

/**
 * The per-turn latency waterfall, in the order the stages run. `what` is the
 * leg in a phrase; the page keeps one line of it beside the number, because
 * nothing else in the room would teach a reader what `step_ms_first` is.
 */
export const WATERFALL = [
	{ key: "t_audio_first_recv", what: "the first AUDIO frame reached the session" },
	{ key: "t_first_partial", what: "the ears' first transcript.partial" },
	{ key: "t_end_of_turn_at", what: "the endpoint detector heard the silence window close" },
	{ key: "t_end_of_turn_delivered", what: "that end of turn reached the head" },
	{ key: "t_final", what: "the ears' transcript.final" },
	{ key: "t_ttft", what: "the head's first generated token" },
	{ key: "t_first_clause", what: "the first clause was cut for the voice" },
	{ key: "t_first_tts_byte", what: "the voice stage's first byte" },
	{ key: "t_first_audio_delta", what: "the first audio.delta left the box" },
	{ key: "t_response_done", what: "the answer's last token" },
]

/** The gaps between the legs that answer "where did the time go" — the four
 *  the room's own report names, plus the prefill the head pays before its
 *  first token. A gap whose legs did not both run is `null`, and drawn `—`. */
export const GAPS = [
	{ from: "t_end_of_turn_at", to: "t_final", label: "end of turn → final" },
	{ from: "t_final", to: "t_ttft", label: "final → ttft" },
	{ from: "t_ttft", to: "t_first_tts_byte", label: "ttft → first tts byte" },
	{ from: "t_first_tts_byte", to: "t_first_audio_delta", label: "first tts byte → first audio delta" },
]

/** One `turn.done` as legs, gaps and the tail the reader compares across
 *  turns. A leg the turn did not use is `null`: the page never paints it 0. */
export function waterfall_of(done = null) {
	const ms = (key) => {
		const v = done?.[key]
		return typeof v === "number" && Number.isFinite(v) ? v : null
	}
	const gaps = GAPS.map((gap) => {
		const a = ms(gap.from)
		const b = ms(gap.to)
		return { ...gap, ms: a == null || b == null ? null : b - a }
	})
	// each leg carries the gap that *ends* at it, so the panel reads in one
	// pass: the stamp, then the step that got here
	const legs = WATERFALL.map((leg) => ({
		...leg,
		ms: ms(leg.key),
		gap: gaps.find((g) => g.to === leg.key) ?? null,
	}))
	const cache = done?.cache ?? null
	const prefill = done?.prefill ?? null
	const tail = [
		{ key: "ttft", label: "prefill before the first token", ms: prefill?.ms ?? null },
		{ key: "queued_ms", label: "the turn waited in the queue", ms: ms("queued_ms") },
		{ key: "step_ms_first", label: "the first decode step", ms: ms("step_ms_first") },
	]
	return {
		legs,
		gaps,
		tail,
		cache: cache
			? { hit_tokens: num(cache.hit_tokens, 0), prompt_tokens: num(cache.prompt_tokens, 0), lookup_ms: num(cache.lookup_ms, 0), looked_up: !!cache.looked_up }
			: null,
		prefill: prefill ? { tokens: num(prefill.tokens, 0), ms: num(prefill.ms, 0) } : null,
		gen_tokens: num(done?.gen_tokens, 0),
		interrupted: done?.t_interrupted == null ? null : done.t_interrupted,
	}
}

/** Milliseconds said the way a person reads them, or `—` for a leg that never
 *  ran. Never `0.00 s` for a `null`. */
export const ms_line = (ms) =>
	typeof ms === "number" && Number.isFinite(ms) ? `${(ms / 1000).toFixed(2)} s` : "—"

/**
 * `ready`'s three lamps: `stub` names which stage is a stub, and a stage the
 * wire did not name (no `stub` object, or a key that is not a boolean) is
 * `null` — "the wire did not say", which is not the same as "real".
 */
export function stage_lamps(ready = null) {
	const stub = ready?.stub && typeof ready.stub === "object" ? ready.stub : null
	return STAGES.map((stage) => ({
		...stage,
		stub: stub && typeof stub[stage.key] === "boolean" ? stub[stage.key] : null,
	}))
}

/** The session `ready` advertises, as one sentence's worth of facts. */
export const ready_facts_of = (ready = null) =>
	ready
		? {
				v: num(ready.v, 0),
				sample_rate: num(ready.sample_rate, 0),
				silence_ms: num(ready.silence_ms, 0),
				frame_ms: num(ready.frame_ms, 0),
				partial_every_ms: num(ready.partial_every_ms, 0),
				window_ms: num(ready.window_ms, 0),
				max_buffer_ms: num(ready.max_buffer_ms, 0),
				tts_rate: num(ready.tts?.rate, 0),
				tts_frame_ms: num(ready.tts?.frame_ms, 0),
				tts_format: at(ready.tts?.format),
				half_duplex: !!ready.half_duplex,
				voice: at(ready.voice),
				t0: num(ready.t0, 0),
			}
		: null

/** Bytes of mono s16le one pacing frame fills at `rate` and `frame_ms`. */
export const frame_bytes_of = (rate, frame_ms) =>
	Math.max(2, Math.round((num(rate, SAMPLE_RATE) * num(frame_ms, 80)) / 1000) * 2)

/** The seconds one pacing frame lasts. */
export const frame_seconds_of = (rate, frame_ms) => frame_bytes_of(rate, frame_ms) / 2 / num(rate, SAMPLE_RATE)

/** s16le bytes cut into frames of `size` bytes, the last one short — what the
 *  pacer sends, one frame per `frame_seconds_of`. */
export function chunks_of(bytes, size) {
	const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes ?? [])
	const n = Math.max(2, Math.floor(num(size, 0)))
	const out = []
	for (let i = 0; i < u8.byteLength; i += n) out.push(u8.subarray(i, i + n))
	return out
}

/** Zero bytes for `ms` of silence at `rate`, in `frame_ms` frames — the
 *  trailing quiet the endpoint detector needs *in the stream* before it will
 *  close a turn the client did not `COMMIT`. */
export function silence_frames(ms, rate, frame_ms) {
	const n = Math.ceil(Math.max(0, num(ms, 0)) / Math.max(1, num(frame_ms, 80)))
	const size = frame_bytes_of(rate, frame_ms)
	return Array.from({ length: n }, () => new Uint8Array(size))
}

/** Float samples as s16le bytes — the file road's own encode, since a decoded
 *  clip arrives as floats and the wire wants bytes. */
export function pcm_s16(floats) {
	const list = floats instanceof Float32Array ? floats : Float32Array.from(floats ?? [])
	const out = new Uint8Array(list.length * 2)
	const view = new DataView(out.buffer)
	for (let i = 0; i < list.length; i++) {
		const v = Math.max(-1, Math.min(1, list[i]))
		view.setInt16(i * 2, v < 0 ? v * 0x8000 : v * 0x7fff, true)
	}
	return out
}

/** Several channels as the one mono stream the wire takes (the mean), so a
 *  stereo clip needs no resampler — the rate is the context's own job. */
export function mono_of(channels) {
	const list = Array.isArray(channels) ? channels : [channels]
	if (!list.length) return new Float32Array(0)
	if (list.length === 1) return list[0]
	const n = Math.min(...list.map((c) => c.length))
	const out = new Float32Array(n)
	for (const c of list) for (let i = 0; i < n; i++) out[i] += c[i] / list.length
	return out
}

/** The loudest sample one s16le frame carries, of 32768 — the one number a
 *  client needs to tell a voice in the room from the room itself. The page
 *  gates its barge-in and its `no_speech` reopen on it; the engine's own VAD
 *  is the engine's. */
export function peak_of(bytes) {
	const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes ?? [])
	let peak = 0
	for (let i = 0; i + 1 < u8.byteLength; i += 2) {
		const v = Math.abs(((u8[i] | (u8[i + 1] << 8)) << 16) >> 16)
		if (v > peak) peak = v
	}
	return peak
}

/**
 * The answer's own text cut at the clauses' byte spans: each covered run with
 * the clause that speaks it, and the gaps between as plain text — what lets
 * the page mark the span a `speech.clause` names rather than describing it.
 * Spans are clamped to the text and sorted, since the wire's `covers` is a
 * byte offset the page's string may not have caught up with yet.
 */
export function segments_of(text, clauses) {
	const s = String(text ?? "")
	const spans = (Array.isArray(clauses) ? clauses : [])
		.map((c) => ({ clause: c, a: Number(c?.covers?.[0]), b: Number(c?.covers?.[1]) }))
		.filter((c) => Number.isFinite(c.a) && Number.isFinite(c.b) && c.b > c.a)
		.map((c) => ({ ...c, a: Math.max(0, c.a), b: Math.min(s.length, c.b) }))
		.filter((c) => c.b > c.a)
		.sort((x, y) => x.a - y.a)
	const out = []
	let at = 0
	for (const c of spans) {
		if (c.a > at) out.push({ text: s.slice(at, c.a), clause: null })
		out.push({ text: s.slice(c.a, c.b), clause: c.clause })
		at = Math.max(at, c.b)
	}
	if (at < s.length) out.push({ text: s.slice(at), clause: null })
	return out
}

/**
 * The history after one closed turn: what the person said (the final
 * transcript, or the typed text) and what the box answered, with an
 * interrupted answer marked exactly as the engine keeps it — the flag and the
 * bytes that were heard.
 */
export function turns_to_history(turns) {
	const out = []
	for (const turn of Array.isArray(turns) ? turns : []) {
		const said = at(turn?.said)
		const answer = String(turn?.answer ?? "")
		if (said) out.push({ role: "user", content: said })
		if (answer) {
			const entry = { role: "assistant", content: answer }
			if (turn.interrupted) {
				entry.interrupted = true
				entry.spoken_bytes = num(turn.spoken_bytes, 0)
			}
			out.push(entry)
		}
	}
	return out
}
