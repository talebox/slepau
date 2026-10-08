/**
 * Text-to-speech, as the `/play/audio` room dials it.
 *
 * The endpoint is one route on the operator's model server (`tarak:4040`,
 * `POST /v1/audio/speech`), OpenAI's shape and no key — the room hits it
 * straight from the browser ("the play page just dials directly"). Everything
 * here is pure and celled (`speech.test.js`), so the room owns only the DOM,
 * the fetch and the audio: this file owns the request body, the WAV container
 * raw PCM needs, the SSE frames the stream hands back, and the one refusal a
 * clone clip can carry that the page can name before the stage does.
 *
 * The stage's arithmetic, pinned here and in the cells: 24 kHz mono s16le,
 * 80 ms per frame — 1920 samples, 3840 bytes — and the endpoint's 750-frame
 * cap is 60 s. `GET /v1/models` is the field list's own answer (`meta` on the
 * `BreezeBlue/Breeze-TTS-2` card), so the voice list comes from the stage
 * when it can be asked and from the ten published speakers when it cannot.
 *
 * `speed` is absent on purpose: the stage decodes at a fixed rate and refuses
 * the field whenever it is present, so the page never carries it. `wav` with
 * `sse` is refused by name too (`unsupported_combination`), so `body_of`
 * drops the combination the picker already closes off.
 */

/** Where the room dials unless the operator points it elsewhere. */
export const DEFAULT_BASE = "http://tarak:4040"

export const SAMPLE_RATE = 24000
export const CHANNELS = 1
export const FRAME_MS = 80
export const FRAME_SAMPLES = (SAMPLE_RATE * FRAME_MS) / 1000 // 1920
export const BYTES_PER_SAMPLE = 2
export const FRAME_BYTES = FRAME_SAMPLES * BYTES_PER_SAMPLE // 3840
export const MAX_FRAMES = 750
export const MAX_SECONDS = (MAX_FRAMES * FRAME_MS) / 1000 // 60

/** The ten released speakers, the fallback when `/v1/models` cannot answer. */
export const FALLBACK_VOICES = Array.from({ length: 10 }, (_, i) => `S${i}`)
export const DEFAULT_VOICE = "S0"
/** The id the stage advertises (`GET /v1/models`); recorded, not resolved. */
export const DEFAULT_MODEL = "BreezeBlue/Breeze-TTS-2"

/** One URL off the base, with a stray trailing slash forgiven. */
const url_of = (base, path) =>
	`${String(base || DEFAULT_BASE).trim().replace(/\/+$/, "")}${path}`

/** The speech route. */
export const speech_url = (base = DEFAULT_BASE) => url_of(base, "/v1/audio/speech")
/** The models list, where the voice card is read from. */
export const models_url = (base = DEFAULT_BASE) => url_of(base, "/v1/models")

/**
 * The voice list, and where it came from. `payload` is the parsed
 * `GET /v1/models` body, or null when that call failed: the stage's own card
 * wins, the ten published speakers are the fallback — and the room says
 * which it got (`from`).
 */
export function voices_of(payload) {
	const card = (payload?.data ?? []).find(
		(m) => Array.isArray(m?.meta?.speakers) && m.meta.speakers.length
	)
	if (card)
		return { voices: card.meta.speakers.slice(), from: "endpoint", model: card.id }
	return { voices: FALLBACK_VOICES.slice(), from: "fallback", model: DEFAULT_MODEL }
}

/**
 * The stream formats a response format can carry: `wav` needs the total byte
 * count a delta stream does not have, so the endpoint refuses `wav` + `sse`
 * by name and the picker never offers it.
 */
export const streams_for = (format) => (format === "wav" ? ["audio"] : ["audio", "sse"])

/**
 * The request body the room POSTs: one field per knob, with empty or absent
 * ones left out rather than sent as null. `cfg_scale` and `seed` are sent as
 * numbers when the field parses to one. `speed` is never here (see the
 * header); a body that still carried `wav` + `sse` drops the `stream_format`,
 * so the refused combination cannot leave the page by accident.
 */
export function body_of(fields = {}) {
	const body = {}
	const put = (key, value) => {
		if (value === undefined || value === null) return
		if (typeof value === "string" && value.trim() === "") return
		body[key] = value
	}
	put("input", fields.input)
	put("model", fields.model)
	put("voice", fields.voice)
	put("instructions", fields.instructions)
	put("response_format", fields.response_format)
	put("stream_format", fields.stream_format)
	put("ref_audio", fields.ref_audio)
	put("ref_text", fields.ref_text)
	for (const key of ["cfg_scale", "seed"]) {
		const raw = fields[key]
		if (raw === undefined || raw === null || raw === "") continue
		const n = Number(raw)
		if (Number.isFinite(n)) body[key] = n
	}
	if (body.response_format === "wav" && body.stream_format === "sse")
		delete body.stream_format
	return body
}

/**
 * The endpoint's refusal as the page shows it: status, code, its own message.
 * A body that is not OpenAI's envelope keeps whatever text it has, and one
 * with no words of its own falls back to the status.
 */
export function refusal_of(status, payload) {
	const err =
		payload && typeof payload === "object" && payload.error && typeof payload.error === "object"
			? payload.error
			: payload && typeof payload === "object"
				? payload
				: null
	return {
		status,
		code: err?.code || err?.type || "",
		message:
			err?.message || (typeof payload === "string" && payload.trim()) || `HTTP ${status}`,
	}
}

/**
 * The in-band `speech.audio.error` event, as the refusal the page shows. The
 * stage sends the same object it would have sent as an HTTP error body, so
 * the shape matches `refusal_of`'s — with no status, because the response
 * head was a 200.
 */
export function in_band_error(payload) {
	const err = payload && typeof payload === "object" ? payload : null
	return {
		status: 0,
		code: err?.code || err?.type || "",
		message:
			err?.message || (typeof payload === "string" && payload.trim()) || "the stream failed",
	}
}

/**
 * One chunk of `text/event-stream` split into the frames it holds whole, plus
 * the tail that is still in flight — the reader calls this as bytes land and
 * feeds the tail back with the next chunk. A frame is the lines before a
 * blank one; `data:` lines of one frame join with newlines, as the spec says.
 */
export function sse_parse(buffer) {
	const text = String(buffer ?? "").replace(/\r/g, "")
	const events = []
	let rest = text
	for (;;) {
		const at = rest.indexOf("\n\n")
		if (at < 0) break
		const frame = rest.slice(0, at)
		rest = rest.slice(at + 2)
		const ev = { event: "", data: "" }
		for (const line of frame.split("\n")) {
			if (line.startsWith("event:")) ev.event = line.slice(6).trim()
			else if (line.startsWith("data:")) ev.data += (ev.data ? "\n" : "") + line.slice(5).trim()
		}
		if (ev.event || ev.data) events.push(ev)
	}
	return { events, rest }
}

/**
 * One parsed SSE frame as the stage shapes it: a `data:` line carrying JSON
 * whose `type` names the event (`speech.audio.delta`, `...done`, `...error`).
 * A frame that is not JSON keeps its raw text, so an unknown event is still
 * visible rather than dropped. Delta PCM comes back base64-decoded.
 */
export function sse_frame(ev) {
	let payload = null
	try {
		payload = JSON.parse(ev.data)
	} catch {
		payload = null
	}
	const type = (payload && typeof payload === "object" && payload.type) || ev.event || ""
	if (type === "speech.audio.delta")
		return { type, pcm: from_base64(payload?.audio ?? "") }
	if (type === "speech.audio.done")
		return {
			type,
			frames: payload?.frames ?? null,
			samples: payload?.samples ?? null,
			stop: payload?.stop ?? null,
		}
	if (type === "speech.audio.error")
		return { type, error: in_band_error(payload ?? ev.data) }
	return { type, text: ev.data }
}

/** s16le samples as floats in [-1, 1) — what Web Audio's `copyToChannel` eats. */
export function pcm_floats(bytes) {
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
	const out = new Float32Array(Math.floor(bytes.byteLength / BYTES_PER_SAMPLE))
	for (let i = 0; i < out.length; i++) out[i] = view.getInt16(i * BYTES_PER_SAMPLE, true) / 0x8000
	return out
}

/**
 * Raw s16le PCM put inside a RIFF/WAVE container, so bytes the browser will
 * not play as a file play and download as one. The header is 44 bytes of
 * canonical PCM `fmt ` (`wrap_wav` is the whole container — no extensible
 * chunk, since the stage is always 16-bit mono).
 */
export function wrap_wav(pcm, { sample_rate = SAMPLE_RATE, channels = CHANNELS } = {}) {
	const bits = 16
	const bytes = new Uint8Array(44 + pcm.byteLength)
	const view = new DataView(bytes.buffer)
	const ascii = (at, s) => {
		for (let i = 0; i < s.length; i++) bytes[at + i] = s.charCodeAt(i)
	}
	ascii(0, "RIFF")
	view.setUint32(4, 36 + pcm.byteLength, true)
	ascii(8, "WAVE")
	ascii(12, "fmt ")
	view.setUint32(16, 16, true) // fmt chunk size
	view.setUint16(20, 1, true) // PCM
	view.setUint16(22, channels, true)
	view.setUint32(24, sample_rate, true)
	view.setUint32(28, (sample_rate * channels * bits) / 8, true)
	view.setUint16(32, (channels * bits) / 8, true)
	view.setUint16(34, bits, true)
	ascii(36, "data")
	view.setUint32(40, pcm.byteLength, true)
	bytes.set(pcm, 44)
	return bytes
}

/**
 * A dropped clone clip's own header, read rather than trusted: the page
 * refuses in its own words what the stage would refuse anyway
 * (`invalid_audio`) — not a RIFF/WAVE, not 24 kHz, not mono. The numbers it
 * did find come back with the verdict, so the page can say what the clip is.
 */
export function ref_check(bytes) {
	const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes ?? [])
	const ascii = (at, n) => String.fromCharCode(...u8.subarray(at, at + n))
	if (u8.byteLength < 44 || ascii(0, 4) !== "RIFF" || ascii(8, 4) !== "WAVE")
		return { ok: false, reason: "not a RIFF/WAVE", sample_rate: null, channels: null }
	const view = new DataView(u8.buffer, u8.byteOffset, u8.byteLength)
	let at = 12
	while (at + 8 <= u8.byteLength) {
		const size = view.getUint32(at + 4, true)
		if (ascii(at, 4) === "fmt " && at + 8 + 16 <= u8.byteLength) {
			const channels = view.getUint16(at + 10, true)
			const sample_rate = view.getUint32(at + 12, true)
			if (sample_rate !== SAMPLE_RATE)
				return { ok: false, reason: "not 24 kHz", sample_rate, channels }
			if (channels !== CHANNELS) return { ok: false, reason: "not mono", sample_rate, channels }
			return { ok: true, reason: null, sample_rate, channels }
		}
		at += 8 + size + (size % 2) // chunks sit on even bounds
	}
	return { ok: false, reason: "not a RIFF/WAVE", sample_rate: null, channels: null }
}

/** Bytes as base64, in chunks a `String.fromCharCode` call will take. */
export function to_base64(bytes) {
	const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes ?? [])
	let s = ""
	for (let i = 0; i < u8.length; i += 0x8000)
		s += String.fromCharCode(...u8.subarray(i, i + 0x8000))
	return btoa(s)
}

/** base64 back to bytes, whitespace forgiven. */
export function from_base64(text) {
	const clean = String(text ?? "").replace(/\s+/g, "")
	if (!clean) return new Uint8Array(0)
	const bin = atob(clean)
	const bytes = new Uint8Array(bin.length)
	for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i)
	return bytes
}

/** Samples in a byte count of s16le. */
export const samples_of = (bytes) => Math.floor(bytes / BYTES_PER_SAMPLE)
/** Seconds those samples last at `rate`. */
export const seconds_of = (bytes, rate = SAMPLE_RATE) => samples_of(bytes) / rate
/** Frames those bytes fill, at the stage's own 3840 bytes apiece. */
export const frames_of = (bytes) => bytes / FRAME_BYTES
