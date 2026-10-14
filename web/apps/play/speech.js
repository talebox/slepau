/**
 * Text-to-speech and the voice roster, as the `/play/audio` room dials them.
 *
 * The endpoints are routes on the operator's model server (`tarak:4040`):
 * `POST /v1/audio/speech`, the roster's four (`GET`/`POST /v1/audio/voices`,
 * `GET`/`DELETE /v1/audio/voices/{id}`), and the reference clip's own `GET
 * /v1/audio/voices/{id}/audio` — OpenAI's shape and no key, so the room hits
 * them straight from the browser. Everything here is pure and celled
 * (`speech.test.js`), so the room owns only the DOM, the fetch and the audio:
 * this file owns the request bodies, the WAV container raw PCM needs, the SSE
 * frames the stream hands back, the roster as the server answers it, and the
 * one clip a `POST /v1/audio/voices` reference carries — the speech route's
 * own body never reaches for a reference clip (`body_of`), so the composer
 * always speaks the picked voice.
 *
 * The stage's arithmetic, pinned here and in the cells: 24 kHz mono s16le,
 * 80 ms per frame — 1920 samples, 3840 bytes apiece — and a long text is
 * **chunked** (default on) with exactly 0.25 s of silence — 6000 samples,
 * 12000 bytes, 3.125 frames — between chunks, written as raw samples, so the
 * splice is deliberately not frame-aligned.
 *
 * **The roster is the server's answer, not a sheet filtered here.** A
 * thousand built-in voices is past what a page can hold, so the room asks
 * `GET /v1/audio/voices` with the search box's `q`, the facet controls'
 * `gender`/`age`/`accent`/`language_code`/`voice_type`/`category`, and
 * `detail=summary&facets=1`, then renders the page it gets (`roster_url`,
 * `roster_of`, `facets_of`). Every row carries its own `audio_url` for the
 * reference clip, and the composer's voice control names the chosen voice
 * rather than listing a thousand options.
 *
 * `speed` is sent only when it is exactly `1.0` (which is the absent field,
 * byte for byte); every other value is refused by name there and dropped
 * here. A container body (`wav`/`flac`) with `sse` is refused by name
 * (`unsupported_combination`), so `body_of` drops whichever stream spelling
 * would make it; a contradictory `stream`/`stream_format` pair is dropped
 * the same way, `stream_format` winning.
 *
 * **A clip alone is enough.** `create_body` carries the clip, and the exact
 * transcript when the user typed one; when it carries none the server derives
 * it by ASR. It takes any container or codec for the clip, so the room posts
 * the recorded WebM/Opus blob exactly as it came — no decode, no downmix, no
 * container of its own (`Clone.svelte`). A speech body never holds a
 * reference half.
 *
 * **The character is the row's navigation.** A roster row carries the
 * client's own character beside its measurements — `language_code`,
 * `gender`, `age`, `accent`, `tone` and a prose `description` — so
 * `character_of` prints the compact line beside `facts_of`'s measured one,
 * and `description`, the one field the detail panel used to drop, is the
 * panel's own prose.
 *
 * **The audition is the reference clip.** `preview_of` names the URL a row's
 * `▶` plays: the row's own `audio_url` when the caller has the row, and the
 * clip's own route by id otherwise (`audio_url`). No synthesis, no GPU — the
 * stage's recording, streamed as the file it is.
 *
 * `GET /v1/models`'s `tiny-voice` card advertises the stage's own numbers and
 * its speaker list; `card_of` reads the card and `card_facts_of` prints it.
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

/** The chunk splice: 0.25 s of s16le zeros at 24 kHz, between chunks. */
export const SPLICE_SAMPLES = 6000
export const SPLICE_BYTES = SPLICE_SAMPLES * BYTES_PER_SAMPLE // 12000
export const SPLICE_SECONDS = SPLICE_SAMPLES / SAMPLE_RATE // 0.25
/** 6000 / 1920 — 3.125, not a whole frame, and never rounded to one. */
export const SPLICE_FRAMES = SPLICE_SAMPLES / FRAME_SAMPLES

/** The ten released speakers, the stage's own fallback vocabulary when no
 *  card answers (`stage_line`). The roster is tarak's own surface now. */
export const FALLBACK_VOICES = Array.from({ length: 10 }, (_, i) => `S${i}`)
/** The stage's own id (`GET /v1/models` advertises `tiny-voice`). */
export const DEFAULT_MODEL = "tiny-voice"

/** The response formats, in the order the picker offers them. */
export const FORMATS = ["wav", "flac", "pcm"]

/** One URL off the base, with a stray trailing slash forgiven. Shared with
 *  the song route's own builder (`music.js`). */
export const url_of = (base, path) =>
	`${String(base || DEFAULT_BASE).trim().replace(/\/+$/, "")}${path}`

/** A URL that already carries a scheme is not the stage's path to resolve. */
const ABSOLUTE = /^[a-z][a-z0-9+.-]*:\/\//i

/** The speech route. */
export const speech_url = (base = DEFAULT_BASE) => url_of(base, "/v1/audio/speech")
/** The facets a roster page filters by, in the order they are sent. */
export const ROSTER_FILTERS = [
	"language_code",
	"gender",
	"age",
	"accent",
	"voice_type",
	"category",
]

/**
 * What the facet block calls a filter, where the two spellings differ: the
 * wire filters `?category=` and counts it under `primary_category_code`.
 */
const FACET_KEY = { category: "primary_category_code" }

/**
 * The roster's own query string, from what the page's controls hold: every
 * facet that is set, the search box's `q`, and the `detail=full&facets=1` a
 * page wants back. **`full`, not `summary`**: a summary row carries the id,
 * the name, the character fields and the clip's `audio_url`, but *not* the
 * voice's own `description` — the sentence the roster row now shows, which is
 * the thing a person picks a voice by (the owner, 2026-10-10). An unset or
 * blank field is left out, not sent empty, so a bare call asks for the head of
 * the roster and its facets.
 */
export function roster_query(pick = {}) {
	const at = (v) => String(v ?? "").trim()
	const parts = []
	for (const key of ROSTER_FILTERS) {
		const value = at(pick?.[key])
		if (value) parts.push(`${key}=${encodeURIComponent(value)}`)
	}
	const q = at(pick?.q)
	if (q) parts.push(`q=${encodeURIComponent(q)}`)
	parts.push("detail=full", "facets=1")
	return parts.join("&")
}

/** The roster: `GET` lists it (filtered, when a pick is given), `POST`
 *  creates a voice. */
export const roster_url = (base = DEFAULT_BASE, pick = null) =>
	pick ? url_of(base, `/v1/audio/voices?${roster_query(pick)}`) : url_of(base, "/v1/audio/voices")
/** One voice's profile: `GET` reads it, `DELETE` tombstones it. */
export const voice_url = (base, id) => url_of(base, `/v1/audio/voices/${encodeURIComponent(id)}`)
/** The stage cards: `GET /v1/models` advertises `tiny-voice` among them. */
export const models_url = (base = DEFAULT_BASE) => url_of(base, "/v1/models")

/**
 * One voice's reference clip: `GET /v1/audio/voices/{id}/audio`, the clip as
 * `audio/wav` bytes with `Range`/`206`, refused `voice_deleted` once the id
 * is tombstoned. Every roster row already carries this URL as its own
 * `audio_url`; the builder is for an id the caller holds without the row.
 */
export const audio_url = (base, id) =>
	url_of(base, `/v1/audio/voices/${encodeURIComponent(id)}/audio`)

/**
 * The roster page as `GET /v1/audio/voices` answers it, plus where it came
 * from: the endpoint's rows and its own `total`, or an empty list from the
 * `fallback` when the call failed — the room says which it got. Deleted
 * voices are absent from this list (a tombstone is answered only by `GET
 * /v1/audio/voices/{id}`), so there is nothing to filter here.
 */
export function roster_of(payload) {
	if (payload && Array.isArray(payload.data)) {
		const rows = payload.data.filter((r) => r && typeof r.id === "string")
		const total = Number(payload.total)
		return { rows, from: "endpoint", total: Number.isFinite(total) ? total : rows.length }
	}
	return { rows: [], from: "fallback", total: 0 }
}

/**
 * The facets a roster page offers, as the filter controls want them: one
 * entry per field — `{ field: [{ value, count }] }` — in `ROSTER_FILTERS`'
 * order, a field the server did not answer left out. The server's shape may
 * be either a value→count map (`{ gender: { female: 612 } }`) or a list of
 * `{ value, count }` entries, so both are read; a value with no count is
 * kept as a value rather than invented a zero.
 */
export function facets_of(payload) {
	const raw = payload?.facets
	if (!raw || typeof raw !== "object") return {}
	const out = {}
	for (const field of ROSTER_FILTERS) {
		// **The facet block spells the category differently from the filter.**
		// The wire filters it as `?category=` and counts it under
		// `primary_category_code` (`/v1/audio/voices`'s own notes), so reading
		// the block by filter name dropped the whole category group in
		// silence — 85 ads-brand, 96 gaming, 75 animation and the rest never
		// reached a chip (found 2026-10-14, comparing the two spellings).
		const values = facet_values(raw[FACET_KEY[field] ?? field])
		if (values.length) out[field] = values
	}
	return out
}

function facet_values(v) {
	let list = []
	if (Array.isArray(v)) list = v.map((e) => (e && typeof e === "object" ? e : { value: e }))
	else if (v && typeof v === "object")
		list = Object.entries(v).map(([value, count]) => ({ value, count }))
	return list
		.map((e) => ({
			value: String(e?.value ?? e?.name ?? "").trim(),
			count: Number.isFinite(Number(e?.count)) ? Number(e.count) : null,
		}))
		.filter((e) => e.value)
}

/** A roster row a client created (and so can delete) versus a built-in. */
export const is_deletable = (row) => row?.kind === "user"

/**
 * A roster row's measured facts in one compact line: the seconds, the
 * model's own frames, and the peak/rms pair the profile carries — short
 * enough for a row in a bounded list. A figure the row has not got is left
 * out rather than spelled as a dash.
 */
export function facts_of(row) {
	const parts = []
	if (row?.duration_s != null) parts.push(`${row.duration_s} s`)
	if (row?.frames != null) parts.push(`${row.frames} frames`)
	if (row?.peak_dbfs != null || row?.rms_dbfs != null)
		parts.push(`peak ${row?.peak_dbfs ?? "—"} / rms ${row?.rms_dbfs ?? "—"} dBFS`)
	return parts.join(" · ")
}

/**
 * A roster row's character in one compact line — language · gender · age ·
 * accent · tone — the words a person picks a voice by. A field the row has
 * not got is left out rather than spelled as a dash (only 94 of the hundred
 * rows carry a tone, 28 an accent); `description` is the prose and is not
 * folded in here. One line, by construction: the row it goes in lives in a
 * fixed-height pane.
 */
export function character_of(row) {
	const at = (v) => String(v ?? "").trim()
	const parts = []
	for (const key of ["language_code", "gender", "age", "accent"]) {
		const value = at(row?.[key])
		if (value) parts.push(value)
	}
	const tone = row?.tone
	const tones = (Array.isArray(tone) ? tone : tone == null ? [] : [tone]).map(at).filter(Boolean)
	if (tones.length) parts.push(tones.join("/"))
	return parts.join(" · ")
}

/**
 * The stream formats a response format can carry: `wav` and `flac` need the
 * total a delta stream has not got until the last frame (`wav` a byte count,
 * `flac` a sample count), so the endpoint refuses both + `sse` by name and
 * the picker never offers it; `pcm` is raw samples and streams fine.
 */
export const streams_for = (format) => (format === "wav" || format === "flac" ? ["audio"] : ["audio", "sse"])

/**
 * The speech request body: one field per knob, with empty or absent ones
 * left out rather than sent as null. `chunk` travels as the boolean it is;
 * `stream` and `stream_format` may both be given and must agree, so a
 * contradictory pair is dropped (`stream_format` winning) and a container
 * body's `sse` drops the stream spelling entirely. `speed` is here only when
 * it is exactly `1.0`; anything else is dropped, not sent to be refused.
 *
 * No `ref_audio`/`ref_text`: the composer always speaks the picked `voice`, so
 * a clip loaded in the Clone tab can never turn an utterance into a clone.
 * The one reference clip travels only on `create_body`.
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

	// The two spellings of the stream choice. Both may be sent; agreement is
	// the wire's rule, and a disagreement keeps `stream_format`.
	let stream = typeof fields.stream === "boolean" ? fields.stream : undefined
	const stream_format = fields.stream_format
	if (stream !== undefined && stream_format && (stream ? "sse" : "audio") !== stream_format)
		stream = undefined

	put("stream", stream)
	put("stream_format", stream_format)

	// A container with a delta stream is refused by name: drop the spelling
	// that would spell it, whichever one it is.
	const delta = body.stream_format === "sse" || body.stream === true
	if (delta && (body.response_format === "wav" || body.response_format === "flac")) {
		delete body.stream
		delete body.stream_format
	}

	put("chunk", fields.chunk)
	for (const key of ["cfg_scale", "seed"]) {
		const raw = fields[key]
		if (raw === undefined || raw === null || raw === "") continue
		const n = Number(raw)
		if (Number.isFinite(n)) body[key] = n
	}
	if (fields.speed !== undefined && fields.speed !== null && fields.speed !== "") {
		const n = Number(fields.speed)
		if (n === 1) body.speed = n
	}
	return body
}

/**
 * What a row's `▶` plays: the reference clip's own URL. The row carries it
 * (`audio_url`, on every roster row), so an audition is a fetch of bytes the
 * stage already has — no synthesis, no GPU. A caller holding only an id
 * (`"jade"`) gets the clip's route instead; `target` is either the row or
 * the id.
 */
export function preview_of(base, target) {
	const row = target && typeof target === "object" ? target : null
	const at = String(row?.audio_url ?? "").trim()
	if (!at) return audio_url(base, row ? row.id : target)
	// **A row's `audio_url` is a path, not an address.** The stage answers
	// `/v1/audio/voices/jade/audio`, and a browser handed that resolves it
	// against the *page's* origin — the room's own host, where no clip lives
	// (the owner's report, 2026-10-10: the audition asked localhost). The row
	// came from the box we asked, so the clip is that box's too; an absolute
	// URL, if a box ever answers one, is honoured as it stands.
	if (ABSOLUTE.test(at)) return at
	return url_of(base, at.startsWith("/") ? at : `/${at}`)
}

/**
 * A `POST /v1/audio/voices` body: the name, the reference clip, the optional
 * transcript and the character fields. **A clip alone is enough** — tarak
 * derives the transcript by ASR when `ref_text` is absent — so the clip
 * travels whether or not a transcript was typed, and a transcript with no
 * clip is not a reference at all and is dropped. Empty or absent fields are
 * left out; `tone` takes the string or the array of strings the harvest uses
 * (anything else is left for the endpoint to refuse by name).
 */
export function create_body(fields = {}) {
	const body = {}
	const put = (key, value) => {
		if (value === undefined || value === null) return
		if (typeof value === "string" && value.trim() === "") return
		body[key] = value
	}
	put("name", fields.name)
	const has = (v) => v !== undefined && v !== null && String(v).trim() !== ""
	if (has(fields.ref_audio)) {
		body.ref_audio = fields.ref_audio
		if (has(fields.ref_text)) body.ref_text = fields.ref_text
	}
	for (const key of ["language_code", "gender", "age", "accent", "description"])
		put(key, fields[key])
	const tone = fields.tone
	if (typeof tone === "string") put("tone", tone)
	else if (Array.isArray(tone)) {
		const tones = tone.map((t) => String(t ?? "").trim()).filter(Boolean)
		if (tones.length) body.tone = tones
	}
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
 * A microphone failure as the room's own refusal. `getUserMedia`'s DOMException
 * name is mapped to a code the page can explain (`refusal_note`) and its own
 * words are kept. The insecure-context case is the page's, not the browser's:
 * `navigator.mediaDevices` is simply absent over plain http from another host,
 * so the caller hands a synthetic `SecurityError` in (`Audio.svelte`).
 */
export function mic_refusal(err) {
	const name = String(err?.name ?? "")
	const code =
		name === "SecurityError"
			? "mic_insecure"
			: name === "NotAllowedError" || name === "PermissionDeniedError"
				? "mic_denied"
				: name === "NotFoundError" || name === "DevicesNotFoundError"
					? "mic_missing"
					: name === "NotSupportedError"
						? "mic_unsupported"
						: "mic_failed"
	return {
		status: 0,
		code,
		message: `${name || "getUserMedia"} — ${err?.message ?? "no reason given"}`,
	}
}

/**
 * What a refusal code means here, in one sentence the page can put under the
 * endpoint's own message — because several of these are *results to read*,
 * not bugs: a deleted voice's record still exists, a built-in is the floor,
 * and `device_memory` is a prompt past one turn rather than a broken card.
 * An unknown code (the endpoint adds its own) gets no note.
 */
export function refusal_note(code) {
	switch (code) {
		case "voice_deleted":
			return "The record still exists — GET /v1/audio/voices/{id} answers it with deleted_at set, and its id stays reserved, so a new upload of that name gets a new id."
		case "voice_is_builtin":
			return "A built-in is the product's default roster and is not removable; only a voice created through POST /v1/audio/voices can be deleted."
		case "device_memory":
			return "The request's own arenas would not fit the card; the message carries what it needs and what is free. A long input is chunked, so this is a prompt past one turn — chunk: false on a long text."
		case "unknown_voice":
			return "Not a speaker, an alias, or a roster id — the message lists the roster; a deleted id is voice_deleted instead."
		case "voice_not_found":
			return "No root has that id; the message lists the roster."
		case "input_too_long":
			return "Past what one turn can hold (or past the operator's prompt budget); chunk: true splits a long text at sentence boundaries."
		case "unsupported_combination":
			return "A container body (wav/flac) has no total for a delta stream, and two stream spellings must agree."
		case "unsupported_speed":
			return "Only absent or exactly 1.0 is accepted; a real speed would be a pitch-preserving time-stretch, which is not built there."
		case "reference_too_long":
			return "The clip's frames plus its transcript's ids are past the operator's prompt budget; the message carries the numbers."
		case "missing_reference":
			return "The create carried no clip at all. A clip alone is enough — the server derives its transcript by ASR when ref_text is absent — so this is a request with neither half."
		case "invalid_audio":
			return "The clip could not be decoded — tarak takes any container or codec (WAV/RF64/AIFF/CAF/FLAC/MP3/Ogg/WebM-Opus/MP4-AAC/ALAC, any channel count) and resamples to 24 kHz itself, so this is bytes the decoders refused."
		case "reference_will_not_encode":
			return "The request is well-formed; the codec encoder refused the audio itself."
		case "no_speech_stage":
			return "This server was started without --voice: the route is present, the stage is not."
		case "no_yue2_stage":
			return "This server was started without the song weights: the music route is present, the stage is not."
		case "yue2_stage_unavailable":
			return "The song stage's lazy load refused; the message carries both numbers — what it needs and what is free."
		case "yue2_failed":
			return "The song stage failed after the request was admitted — often the request's own KV cache and scratch do not fit the card. The message names both numbers."
		case "autoplay":
			return "The browser refused to start playback on its own; press play on the player (or the row's ▶) — the audio is already there."
		case "mic_insecure":
			return "The microphone needs a secure context — https, or localhost. This page is neither, so the browser offers no microphone; open the room over https or on localhost, or drop a clip file instead."
		case "mic_denied":
			return "Permission was refused — allow the microphone for this site in the browser, then record again, or drop a clip file instead."
		case "mic_missing":
			return "The browser can see no microphone to record from; drop a clip file instead."
		case "mic_unsupported":
			return "This browser cannot capture audio through MediaRecorder here; drop a clip file instead."
		case "mic_failed":
			return "The browser could not start the capture; try again, or drop a clip file instead."
		case "record_failed":
			return "The recording could not be read into a clip to send; record again, or drop a clip file instead."
		default:
			return ""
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
 * The `tiny-voice` card out of a `GET /v1/models` body: the stage's own
 * arithmetic and its speaker list, or `null` when the call failed or this
 * build advertises no voice card. Nothing is invented from the module's
 * constants here — the caller decides what to do without one.
 */
export function card_of(payload) {
	const list = Array.isArray(payload?.data) ? payload.data : []
	const meta = list.find((m) => m?.id === DEFAULT_MODEL)?.meta
	if (!meta || typeof meta !== "object") return null
	return {
		sample_rate: meta.sample_rate ?? null,
		channels: meta.channels ?? null,
		frame_ms: meta.frame_ms ?? null,
		frame_samples: meta.frame_samples ?? null,
		speakers: Array.isArray(meta.speakers)
			? meta.speakers.filter((s) => typeof s === "string" && s.trim())
			: [],
		max_frames: meta.max_frames ?? null,
		max_seconds: meta.max_seconds ?? null,
	}
}

/** The card as the room's one line: what the stage advertises, `""` when
 * there is no card to read. A figure the card has not got is left out, not
 * zeroed. */
export function card_facts_of(card) {
	if (!card) return ""
	const parts = []
	if (card.sample_rate) parts.push(`${card.sample_rate} Hz`)
	if (card.frame_ms) parts.push(`${card.frame_ms} ms/frame`)
	if (card.max_frames) parts.push(`${card.max_frames} frames`)
	if (card.max_seconds) parts.push(`${card.max_seconds} s`)
	if (card.speakers?.length) parts.push(card.speakers.join(" "))
	return parts.join(" · ")
}

/**
 * The stage line the room shows: the card's own numbers when there is a card
 * (`card_facts_of`), and this module's constants when there is not — the
 * fallback is said, never silently dressed as the box's answer. The
 * arithmetic itself (the frame sizes, the 60 s ceiling) stays the constants
 * this file pins; only the label is the card's.
 */
export function stage_line(card) {
	if (card) return card_facts_of(card)
	return `${SAMPLE_RATE} Hz · ${FRAME_MS} ms/frame · ${MAX_FRAMES} frames · ${MAX_SECONDS} s · ${FALLBACK_VOICES.join(" ")}`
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
 * visible rather than dropped. Delta PCM comes back base64-decoded, and the
 * terminal `done` carries `chunks` and `chunk_frames` beside `frames` and
 * `samples` — `samples` counts every sample written, the splices included,
 * while `frames` counts the model's own.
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
			chunks: payload?.chunks ?? null,
			chunk_frames: payload?.chunk_frames ?? null,
			stop: payload?.stop ?? null,
		}
	if (type === "speech.audio.error")
		return { type, error: in_band_error(payload ?? ev.data) }
	return { type, text: ev.data }
}

/**
 * A delta run's pieces as the one clip it may become: the concatenated PCM,
 * or `null` when the run carried a `speech.audio.error`. The stage refuses
 * *in* the 200 body, so a refused run still has every delta that arrived
 * before the refusal — a prefix of the speech, not the speech — and a clip
 * minted from it would present that fragment as the answer
 * (`Audio.svelte::finish_stream`). A refusal is a result, not a crash: the
 * caller mints no URL, no name and no byte lines, and the error strip is the
 * whole outcome. A clean run, empty or not, is the clip: `{ pcm }`.
 */
export function stream_clip(pieces, error = null) {
	if (error) return null
	const list = Array.isArray(pieces) ? pieces : []
	const total = list.reduce((n, p) => n + p.byteLength, 0)
	const pcm = new Uint8Array(total)
	let off = 0
	for (const p of list) {
		pcm.set(p, off)
		off += p.byteLength
	}
	return { pcm }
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

/** The silence between `chunks` chunks, in samples and in bytes. */
export const splice_samples = (chunks) => Math.max(0, (Number(chunks) || 0) - 1) * SPLICE_SAMPLES
export const splice_bytes = (chunks) => Math.max(0, (Number(chunks) || 0) - 1) * SPLICE_BYTES

/**
 * The splice a `done` frame's own numbers expose: `samples` counts every
 * sample written and `frames` only the model's, so their difference is the
 * silence, exactly (three chunks of silence is not a whole number of frames).
 */
export const splice_from_wire = (frames, samples) =>
	Math.max(0, (Number(samples) || 0) - (Number(frames) || 0) * FRAME_SAMPLES)
