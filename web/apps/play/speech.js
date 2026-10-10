/**
 * Text-to-speech and the voice roster, as the `/play/audio` room dials them.
 *
 * The endpoints are routes on the operator's model server (`tarak:4040`):
 * `POST /v1/audio/speech` and the roster's four (`GET`/`POST
 * /v1/audio/voices`, `GET`/`DELETE /v1/audio/voices/{id}`), OpenAI's shape
 * and no key — the room hits them straight from the browser. Everything here
 * is pure and celled (`speech.test.js`), so the room owns only the DOM, the
 * fetch and the audio: this file owns the request bodies, the WAV container
 * raw PCM needs, the SSE frames the stream hands back, the roster's rows as
 * a picker, and the one clip requirement a `POST /v1/audio/voices` reference
 * carries — the speech route's own body never reaches for a reference clip
 * (`body_of`), so the composer always speaks the picked voice.
 *
 * The stage's arithmetic, pinned here and in the cells: 24 kHz mono s16le,
 * 80 ms per frame — 1920 samples, 3840 bytes apiece — and a long text is
 * **chunked** (default on) with exactly 0.25 s of silence — 6000 samples,
 * 12000 bytes, 3.125 frames — between chunks, written as raw samples, so the
 * splice is deliberately not frame-aligned. `GET /v1/audio/voices`
 * (`server/roster.rs`) is the voice list's own answer, the ten released
 * speakers `S0`–`S9` are the fallback when that call fails, and the eleven
 * client-compatibility aliases are the server's *own* mapping onto those ten
 * — not OpenAI's voices.
 *
 * `speed` is sent only when it is exactly `1.0` (which is the absent field,
 * byte for byte); every other value is refused by name there and dropped
 * here. A container body (`wav`/`flac`) with `sse` is refused by name
 * (`unsupported_combination`), so `body_of` drops whichever stream spelling
 * would make it; a contradictory `stream`/`stream_format` pair is dropped
 * the same way, `stream_format` winning.
 *
 * **One reference, one home.** A clip and its exact transcript are a pair the
 * roster create carries (`create_body`) and nothing else does: a speech body
 * never holds either half, and a create body drops a lone half rather than
 * sending it to be refused by name.
 *
 * **The character is the picker's navigation.** A roster row carries the
 * client's own character beside its measurements — `language_code`,
 * `gender`, `age`, `accent`, `tone` and a prose `description` — so
 * `roster_search` reads those fields too, `character_of` prints the compact
 * line beside `facts_of`'s measured one, and `description`, the one field
 * the detail panel used to drop, is the panel's own prose.
 *
 * **The preview's seam.** A row's `▶` plays that voice without touching the
 * prompt. The server *will* grow a route that answers a speaker's own
 * reference clip, so an audition stops costing a synthesis call; its path
 * and shape are not published yet, so `reference_url` answers `null` today
 * and the preview takes the synthesis road (`preview_of`) with one fixed
 * audition line of about two seconds (`audition_body`). When the route lands,
 * `reference_url` returns its URL and the preview plays that instead — one
 * line in this file, one cell in `speech.test.js`.
 *
 * `GET /v1/models`'s `tiny-voice` card advertises the stage's own numbers and
 * its speaker list; `card_of` reads the card and `card_facts_of` prints it,
 * and the picker's speakers come from the card with the module's constants as
 * the fallback.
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

/** The ten released speakers, the fallback when the roster cannot answer. */
export const FALLBACK_VOICES = Array.from({ length: 10 }, (_, i) => `S${i}`)
export const DEFAULT_VOICE = "S0"
/** The stage's own id (`GET /v1/models` advertises `tiny-voice`). */
export const DEFAULT_MODEL = "tiny-voice"

/**
 * The room's own audition line, for the preview at a row's right: one fixed
 * sentence of about two seconds, so an audition is a known cost and every
 * voice is asked the same thing. It is ours, not the stage's — the stage has
 * no audition line of its own.
 */
export const AUDITION_LINE = "Hello — this is how I sound. Hear more."

/**
 * The client-compatibility aliases: OpenAI's voice *names*, mapped by the
 * server onto its own ten speakers, in this fixed order. Eleven names, ten
 * speakers — `sage` and `verse` both land on `S9`, because the alternative
 * is refusing a name a client already sends.
 */
export const ALIASES = {
	alloy: "S0",
	echo: "S1",
	fable: "S2",
	onyx: "S3",
	nova: "S4",
	shimmer: "S5",
	ash: "S6",
	ballad: "S7",
	coral: "S8",
	sage: "S9",
	verse: "S9",
}
export const ALIAS_NAMES = Object.keys(ALIASES)

/** The response formats, in the order the picker offers them. */
export const FORMATS = ["wav", "flac", "pcm"]

/** One URL off the base, with a stray trailing slash forgiven. */
const url_of = (base, path) =>
	`${String(base || DEFAULT_BASE).trim().replace(/\/+$/, "")}${path}`

/** The speech route. */
export const speech_url = (base = DEFAULT_BASE) => url_of(base, "/v1/audio/speech")
/** The roster: `GET` lists it, `POST` creates a voice. */
export const roster_url = (base = DEFAULT_BASE) => url_of(base, "/v1/audio/voices")
/** One voice's profile: `GET` reads it, `DELETE` tombstones it. */
export const voice_url = (base, id) => url_of(base, `/v1/audio/voices/${encodeURIComponent(id)}`)
/** The stage cards: `GET /v1/models` advertises `tiny-voice` among them. */
export const models_url = (base = DEFAULT_BASE) => url_of(base, "/v1/models")

/**
 * The seam a preview hangs on: a speaker's own reference clip.
 *
 * **The route is not published yet.** The server will grow one that answers
 * the canonical `voice.wav` a profile was built from, so an audition stops
 * costing a synthesis call; its path and shape are not pinned, so this
 * answers `null` today and the preview falls back to synthesis
 * (`preview_of`). When the route lands, the body of this function becomes
 * `return url_of(base, `/v1/audio/voices/${encodeURIComponent(id)}/reference`)`
 * — that one line, and the preview plays the reference instead.
 */
export function reference_url(base, id) {
	void base
	void id
	return null
}

/**
 * A voice name as the ten speakers spell it: a speaker (`s3` → `S3`,
 * case-insensitive) or one of the eleven aliases (`nova` → `S4`), and `null`
 * for anything else — a roster id is not a speaker, so the server checks
 * those first and the roster after (`speech` row in the route table).
 */
export function speaker_of(voice) {
	const key = String(voice ?? "").trim().toLowerCase()
	if (/^s[0-9]$/.test(key)) return key.toUpperCase()
	return ALIASES[key] ?? null
}

/**
 * The roster as the picker offers it, plus where it came from. `payload` is
 * the parsed `GET /v1/audio/voices` body, or null when that call failed: the
 * rows are the endpoint's, and the ten published speakers are the fallback —
 * and the room says which it got (`from`), the `voices_of` pattern.
 * Deleted voices are absent from this list (a tombstone is answered only by
 * `GET /v1/audio/voices/{id}`), so there is nothing to filter here.
 */
export function roster_of(payload) {
	if (payload && Array.isArray(payload.data))
		return {
			rows: payload.data.filter((r) => r && typeof r.id === "string"),
			from: "endpoint",
		}
	return { rows: [], from: "fallback" }
}

/**
 * The voice picker: the roster's ids (with the kind that matters — a
 * `builtin` is the product's floor and cannot be deleted, a `user` is
 * yours), the stage's speakers, and the eleven aliases with the speaker each
 * maps onto, so the mapping is visible. The speakers are the `tiny-voice`
 * card's own when the caller read one (`card_of`), and this module's ten
 * `FALLBACK_VOICES` when it did not. When the roster call fails the roster
 * group is gone and the speakers are what is offered. No option shadows
 * another: a roster id can never be a speaker or an alias (the server gives
 * such a slug a hash suffix).
 */
export function voice_options(payload, card = null) {
	const { rows, from } = roster_of(payload)
	const groups = []
	if (from === "endpoint")
		groups.push({
			label: "roster",
			options: rows.map((r) => ({
				value: r.id,
				name: r.name || r.id,
				kind: r.kind === "builtin" ? "builtin" : "user",
			})),
		})
	const speakers = card?.speakers?.length ? card.speakers : FALLBACK_VOICES
	groups.push({
		label: "speakers",
		options: speakers.map((s) => ({ value: s, name: s, kind: "speaker" })),
	})
	if (from === "endpoint")
		groups.push({
			label: "aliases",
			options: ALIAS_NAMES.map((a) => ({
				value: a,
				name: a,
				kind: "alias",
				maps_to: ALIASES[a],
			})),
		})
	return { groups, from }
}

/** A roster row a client created (and so can delete) versus a built-in. */
export const is_deletable = (row) => row?.kind === "user"

/**
 * The roster through a search box, as a **bounded** surface: a
 * case-insensitive substring of what the row carries — the id, the name,
 * the kind, and the character (`language_code`, `gender`, `age`, `accent`,
 * every `tone` entry, `description`) — kept in the order the roster gave,
 * and never more than `limit` rows back, because the page draws this list
 * inside a fixed-height pane and a hundred rows do not fit a screen. A blank
 * query is the head of the roster rather than a filter, and `total` is how
 * many matched, so the page can say "40 of 100" without inventing a count.
 * Anything that is not a list to search is an empty result, not a throw.
 */
export function roster_search(rows, query = "", limit = 40) {
	const list = Array.isArray(rows) ? rows : []
	const q = String(query ?? "").trim().toLowerCase()
	const hit = q ? list.filter((r) => searchable(r).some((v) => v.includes(q))) : list
	return { rows: hit.slice(0, Math.max(0, Number(limit) || 0)), total: hit.length }
}

/** Every string a row can be found by, lowercased: the identity and the
 * character — one `tone` entry per element, an unset value as nothing. */
function searchable(row) {
	const tone = row?.tone
	const tones = Array.isArray(tone) ? tone : tone == null ? [] : [tone]
	return [
		row?.id,
		row?.name,
		row?.kind,
		row?.language_code,
		row?.gender,
		row?.age,
		row?.accent,
		row?.description,
		...tones,
	]
		.map((v) => String(v ?? "").toLowerCase())
		.filter(Boolean)
}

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
 * accent · tone — the words a person picks a voice by, mirroring what
 * `roster_search` reads. A field the row has not got is left out rather than
 * spelled as a dash (only 94 of the hundred rows carry a tone, 28 an
 * accent); `description` is the prose and is not folded in here. One line,
 * by construction: the row it goes in lives in a fixed-height pane.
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
 * The reference pair travels only on `create_body`.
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
 * The audition body: the room's one fixed line (`AUDITION_LINE`), spoken by
 * the roster id the ▶ belongs to, as one `wav` body — the shape the endpoint
 * documents (`POST /v1/audio/speech`, `response_format` the default `wav`),
 * built through `body_of` so it obeys the same rules as any other request.
 * About two seconds of speech, so an audition is cheap and comparable.
 */
export function audition_body(voice) {
	return body_of({ input: AUDITION_LINE, voice, response_format: "wav" })
}

/**
 * How a row's preview is played: the reference clip when the server answers
 * one (`reference_url`), and the synthesis road otherwise — the speech route
 * with `audition_body`. `kind` is which road the caller is on; the page only
 * fetches when it is `"synthesis"`. Today the seam answers `null`, so every
 * preview is a synthesis; the day the route lands, this switches itself.
 */
export function preview_of(base, id) {
	const url = reference_url(base, id)
	if (url) return { kind: "reference", url, body: null }
	return { kind: "synthesis", url: speech_url(base), body: audition_body(id) }
}

/**
 * A `POST /v1/audio/voices` body: the name, the reference clip and its exact
 * transcript — the pair, or neither half — and the optional character fields.
 * Empty or absent fields are left out; `tone` takes the string or the array of
 * strings the harvest uses (anything else is left for the endpoint to refuse
 * by name). A sole `ref_audio` (a clip with no transcript) is not sent to be
 * refused `ref_text_required`, and a sole `ref_text` is not a reference: the
 * pair invariant is enforced here, before a round trip.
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
	if (has(fields.ref_audio) && has(fields.ref_text)) {
		body.ref_audio = fields.ref_audio
		body.ref_text = fields.ref_text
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
			return "The stage's reference requirement: a clip and its exact transcript travel together — the room's roster create carries the pair, and sends neither half alone."
		case "invalid_audio":
			return "The reference is not a 24 kHz mono RIFF/WAVE — the same requirement a roster create's clip carries."
		case "reference_will_not_encode":
			return "The request is well-formed; the codec encoder refused the audio itself."
		case "no_speech_stage":
			return "This server was started without --voice: the route is present, the stage is not."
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
			return "The recording could not be decoded into a clip; record again, or drop a clip file instead."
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
 * Floats in [-1, 1] as s16le bytes — the step between what an
 * `OfflineAudioContext` renders (24 kHz mono, the microphone road) and the
 * RIFF container that clip becomes (`wrap_wav`). The inverse of `pcm_floats`
 * where the s16 grid allows it; a sample out of range is clamped, not wrapped,
 * so full scale stays full scale.
 */
export function pcm_of_floats(floats) {
	const list = floats ?? []
	const bytes = new Uint8Array(list.length * BYTES_PER_SAMPLE)
	const view = new DataView(bytes.buffer)
	for (let i = 0; i < list.length; i++) {
		const n = Math.max(-1, Math.min(1, Number(list[i]) || 0))
		view.setInt16(i * BYTES_PER_SAMPLE, Math.round(n < 0 ? n * 0x8000 : n * 0x7fff), true)
	}
	return bytes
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
 * A reference clip's own header, read rather than trusted: the page refuses
 * in its own words what the stage would refuse anyway (`invalid_audio`) —
 * not a RIFF/WAVE, not 24 kHz, not mono. It is **one** rule for **one**
 * requirement: a `POST /v1/audio/voices` reference and a speech `ref_audio`
 * clone reference want the same 24 kHz mono RIFF/WAVE, so both are judged
 * here. The numbers it did find come back with the verdict.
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
