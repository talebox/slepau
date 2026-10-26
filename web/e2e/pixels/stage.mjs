/**
 * Pixels: the **stage** the play room dials — a deterministic, OpenAI-shaped
 * Breeze TTS endpoint, in-process and dependency-free.
 *
 * The play room (`web/apps/play/Audio.svelte`, the URL `/play/audio`) is the
 * one island whose server is **not in this repo**: an operator's Breeze model
 * server, dialled straight from the browser at a base URL the room's own
 * `stage` field takes (`speech.js`'s `DEFAULT_BASE` is `http://tarak:4040`,
 * which is not there). A camera pointed at the room therefore has to raise
 * the thing the room talks to — exactly what `model.mjs` is for tavla's box.
 *
 * **Deterministic on purpose.** A real stage answers a different clip every
 * run and its roster is whatever was recorded on it, so "before" and "after"
 * pictures stop being comparable. Here every clip is the same quiet 440 Hz
 * sine (12 frames of `sse`, or a second of `wav`), the roster is six rows
 * written below, and no run waits on a GPU.
 *
 * **The four doors the room knocks on** (`speech.js`'s route table):
 *
 *   GET    /v1/models               the `tiny-voice` card `card_of` reads —
 *                                   the sample rate, the frame shape, the
 *                                   speakers the card advertises
 *   GET    /v1/audio/voices         the roster: six rows, `jade` (the room's
 *                                   own default voice) among them, filtered
 *                                   by `?q=` and the facet params, with
 *                                   `total` and `facets` back. Every row
 *                                   carries its clip's `audio_url`
 *   GET    /v1/audio/voices/{id}/audio
 *                                   the reference clip — WAV bytes, with
 *                                   `Range`/`206` and `voice_deleted`
 *   POST   /v1/audio/voices         a created voice's record; the clip is
 *                                   `ref_audio` in any container and its
 *                                   `ref_text` is derived when absent
 *   GET    /v1/audio/voices/{id}    one row by id, or the refusal
 *   DELETE /v1/audio/voices/{id}    a tombstone (`deleted_at`), not a 404
 *   POST   /v1/audio/speech         the speech: `sse` a frame per 80 ms, any
 *                                   other body one RIFF/WAVE second
 *   POST   /v1/audio/music          the song: `json` the replay record (the
 *                                   resolved request, the score, the timing,
 *                                   the latents blob the page must drop), any
 *                                   other body one 48 kHz **stereo** WAV second
 *                                   — after a ~2 s dawdle, and `503
 *                                   no_yue2_stage` for a style naming `no-stage`
 *   WS     /v1/voice/session        the room's third page: an upgraded
 *                                   socket, the framed uplink in binary
 *                                   messages, SSE events down as text
 *                                   (`session_wire`/`accept_session`, below)
 *
 * Every response carries `Access-Control-Allow-Origin: *` — the page fetches
 * this from another origin, and a `POST` with a JSON content type is not a
 * simple request, so the preflight is answered too. A `speech` body that names
 * no voice is the one request refused (`400 voice_is_named`, in the shape
 * `speech.js::refusal_of` reads); nothing else fails, so a red run is about
 * the room rather than about this file.
 *
 * `start_stage()` is the in-process form `shoot.mjs` uses; the CLI at the foot
 * is the by-hand one, for pointing a browser at a stage you raised yourself.
 */
import { createServer } from "node:http"
import { createHash } from "node:crypto"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** What the room's own constants say the stage is (speech.js, top). */
const RATE = 24000
const FRAME_SAMPLES = 1920 // 80 ms at 24 kHz
const FRAMES = 12
const HZ = 440
const AMP = 0.22 // quiet: a camera never hears it, a person does not wince

/** The song road's own shape and its own dawdle (`music.js::SONG_RATE`):
 *  a song takes tens of seconds, so the page's working line needs a window the
 *  sse `pace` — per frame, tens of ms — cannot give it. */
const SONG_RATE = 48000
const SONG_HZ = 440
const SONG_DELAY = 2000

/** The `tiny-voice` card: the shape `speech.js::card_of` reads, and the ten
 *  speakers the composer's picker offers under `speakers`. */
const CARD = {
	sample_rate: RATE,
	channels: 1,
	frame_ms: 80,
	frame_samples: FRAME_SAMPLES,
	speakers: ["S0", "S1", "S2", "S3", "S4", "S5", "S6", "S7", "S8", "S9"],
	max_frames: 750,
	max_seconds: 60,
}

/**
 * The roster: six rows, one of each shape the list has to survive — the
 * room's own default voice (a `user` row, so its row wears a `delete`), a
 * built-in, a row whose name and description are long enough to be an
 * overflow test, a `tone` array beside a `tone` string, and a row with no
 * accent at all (`character_of` drops what a row has not got). Ids are
 * `jade`, `aaliyah`, `harbourmaster`, `milo`, `noor`, `tomas`.
 */
const ROWS = [
	{
		id: "jade",
		name: "Jade",
		kind: "user",
		language_code: "en",
		gender: "female",
		age: "young",
		accent: "american",
		tone: "warm",
		description: "a quiet, unhurried reading — the voice this room was built around",
		duration_s: 8.4,
		frames: 105,
		peak_dbfs: -2.9,
		rms_dbfs: -19.12,
		seed: 7,
		created_at: "2026-09-30T09:12:04Z",
		source: "jade-kitchen.wav",
	},
	{
		id: "aaliyah",
		name: "Aaliyah",
		kind: "builtin",
		language_code: "en",
		gender: "female",
		age: "young",
		accent: "american",
		tone: "bright",
		duration_s: 9.2,
		frames: 115,
		peak_dbfs: -2.46,
		rms_dbfs: -18.39,
		seed: 1,
		created_at: "2026-04-18T11:02:00Z",
		source: "builtin/aaliyah.wav",
	},
	{
		id: "harbourmaster",
		name:
			"Harbourmaster — the low, slow one they recorded at the lock-keeper's " +
			"shed in November",
		kind: "builtin",
		language_code: "en",
		gender: "male",
		age: "old",
		accent: "british",
		tone: ["dry", "low", "unhurried"],
		description:
			"read aloud from the tide tables until the recorder's battery ran " +
			"out, which is why the last line is the weather rather than the water",
		duration_s: 12.6,
		frames: 157,
		peak_dbfs: -1.98,
		rms_dbfs: -16.4,
		seed: 3,
		created_at: "2026-08-02T07:40:00Z",
		source: "lock-keeper-november.wav",
	},
	{
		id: "milo",
		name: "Milo",
		kind: "user",
		language_code: "nl",
		gender: "male",
		age: "child",
		accent: "dutch",
		tone: "bright",
		description: "nine years old, reading his own book out loud",
		duration_s: 6.1,
		frames: 76,
		peak_dbfs: -3.4,
		rms_dbfs: -21.7,
		seed: 5,
		created_at: "2026-10-02T16:21:00Z",
		source: "milo-reading.wav",
	},
	{
		id: "noor",
		name: "Noor",
		kind: "builtin",
		language_code: "ar",
		gender: "female",
		age: "middle",
		accent: "levantine",
		tone: ["measured", "low"],
		duration_s: 10.4,
		frames: 130,
		peak_dbfs: -2.1,
		rms_dbfs: -17.8,
		seed: 2,
		created_at: "2026-05-06T08:15:00Z",
		source: "builtin/noor.wav",
	},
	{
		id: "tomas",
		name: "Tomas",
		kind: "builtin",
		language_code: "cs",
		gender: "male",
		age: "middle",
		accent: "",
		tone: "even",
		duration_s: 11.0,
		frames: 138,
		peak_dbfs: -2.7,
		rms_dbfs: -18.9,
		seed: 4,
		created_at: "2026-06-21T19:48:00Z",
		source: "builtin/tomas.wav",
	},
]

/** `samples` of the stub's one sound — a quiet 440 Hz sine at 24 kHz, mono,
 *  s16le — starting at sample `at`, so consecutive frames join without a
 *  click (`at` is the running sample count, not a frame index). */
function sine(samples, at = 0) {
	const bytes = new Uint8Array(samples * 2)
	const view = new DataView(bytes.buffer)
	for (let i = 0; i < samples; i++) {
		const t = (at + i) / RATE
		view.setInt16(i * 2, Math.round(Math.sin(2 * Math.PI * HZ * t) * AMP * 0x7fff), true)
	}
	return bytes
}

/** Raw s16le as the RIFF/WAVE the room plays and downloads — the same 44-byte
 *  container `speech.js::wrap_wav` writes, so `ref_check` would accept it. */
function wrap_wav(pcm, { sample_rate = RATE, channels = 1 } = {}) {
	const bytes = new Uint8Array(44 + pcm.byteLength)
	const view = new DataView(bytes.buffer)
	const ascii = (at, s) => {
		for (let i = 0; i < s.length; i++) bytes[at + i] = s.charCodeAt(i)
	}
	ascii(0, "RIFF")
	view.setUint32(4, 36 + pcm.byteLength, true)
	ascii(8, "WAVEfmt ")
	view.setUint32(16, 16, true)
	view.setUint16(20, 1, true) // PCM
	view.setUint16(22, channels, true)
	view.setUint32(24, sample_rate, true)
	view.setUint32(28, sample_rate * channels * 2, true)
	view.setUint16(32, channels * 2, true)
	view.setUint16(34, 16, true)
	ascii(36, "data")
	view.setUint32(40, pcm.byteLength, true)
	bytes.set(pcm, 44)
	return bytes
}

/** `frames` of the stub's sound as s16le **stereo** at 48 kHz — the song
 *  road's own shape (`music.js`), both channels the same so a person hears one
 *  sine rather than a pan, and `wrap_wav` gets the four-byte sample it wants. */
function stereo_sine(frames, at = 0) {
	const bytes = new Uint8Array(frames * 4)
	const view = new DataView(bytes.buffer)
	for (let i = 0; i < frames; i++) {
		const v = Math.round(
			Math.sin(2 * Math.PI * SONG_HZ * ((at + i) / SONG_RATE)) * AMP * 0x7fff
		)
		view.setInt16(i * 4, v, true)
		view.setInt16(i * 4 + 2, v, true)
	}
	return bytes
}

/** The ABC score a `json` song answers: short, several lines, and shaped like
 *  the reference's own (a header, then bars) — the page draws it as text. */
const SONG_ABC = [
	"X:1",
	"T:the stub's one song",
	"M:4/4",
	"L:1/4",
	"K:C",
	"C D E F | G A B c |",
	"c B A G | F E D C |",
].join("\n")

/** The replay record a `json` song answers, which `music.js::replay_of` reads
 *  and trims: the resolved request, the score, the token plans, the timing, and
 *  a base64 latents blob the page must never draw. */
function song_record(body) {
	return {
		spec: { ...(body ?? {}), abc: body?.abc ?? null },
		abc: SONG_ABC,
		abc_ids: [101, 102, 103, 104, 105],
		prefix: [11, 12, 13, 14],
		semantic: [21, 22, 23, 24, 25],
		latents_f32_b64: "QAAAAAAAADwAAAA8AAAAPAAAADwAAAA8AAAAPAAAADwAAAA8AAAAPAAAADw=",
		frames: 25,
		sample_rate: SONG_RATE,
		channels: 2,
		audio_seconds: 1.0,
		timing: {
			abc_seconds: 2.4,
			abc_tokens: 128,
			semantic_seconds: 6.1,
			semantic_tokens: 25,
			nar_seconds: 1.8,
			vae_seconds: 0.6,
			e2e_seconds: 11.0,
			output_tps: 2.27,
			truncated_abc: false,
			truncated_semantic: false,
		},
		object: "audio.music",
		model: "tiny-song",
		licence: "CC-BY-NC-4.0 (non-commercial, research use only)",
	}
}

/** The one refusal this stage has, in the shape `speech.js::refusal_of` reads
 *  (`error.code` names it, `error.message` says it). */
const no_voice = (said) => ({
	error: { code: "unknown_voice", message: said ?? "the body named no voice to speak with" },
})

/** The song road's one refusal — the route is present, the stage is not — in
 *  the shape `speech.js::refusal_of` reads, and the walk's own way in. */
const no_song_stage = {
	error: {
		code: "no_yue2_stage",
		message: "this stage was started without the song weights",
	},
}

/** The origin the server actually bound — the stage's own address, which the
 *  server hands back as its `url`. Set when the server listens. */
let origin = ""

/** Ids tombstoned in this run: their clip is refused `voice_deleted`, the way
 *  tarak refuses one. */
const deleted = new Set()

/** The rows as the roster answers them: each carries the `audio_url` of its
 *  own reference clip, which is what the room's audition reads directly. It is
 *  a **path**, exactly as `tarak` answers it (`/v1/audio/voices/jade/audio`) —
 *  a stub that answered an absolute URL here would hide the room's own bug,
 *  which is that a relative one belongs to the *box*, not to the page. */
function rows_now() {
	return ROWS.map((r) => ({ ...r, audio_url: `/v1/audio/voices/${r.id}/audio` }))
}

/** The roster page `GET /v1/audio/voices` answers: the `q` and facet params
 *  filter it, `total` counts the matches, and `facets` counts them over the
 *  whole roster for the controls (`detail=summary&facets=1` is what the room
 *  sends). `voice_type` is the row's own `kind`. */
function roster_page(url) {
	const at = (k) => (url.searchParams.get(k) ?? "").trim().toLowerCase()
	const q = at("q")
	const hit = rows_now().filter((r) => {
		if (q && !searchable(r).some((v) => v.includes(q))) return false
		for (const key of ["gender", "age", "accent", "language_code"])
			if (at(key) && String(r[key] ?? "").toLowerCase() !== at(key)) return false
		if (at("voice_type") && String(r.kind ?? "").toLowerCase() !== at("voice_type")) return false
		return true
	})
	return { object: "list", total: hit.length, data: hit, facets: facets() }
}

/** Every string a row can be found by, lowercased — the identity and the
 *  character, the same fields tarak's `q` reads. */
function searchable(r) {
	const tone = r.tone
	const tones = Array.isArray(tone) ? tone : tone == null ? [] : [tone]
	return [r.id, r.name, r.kind, r.description, r.language_code, r.gender, r.age, r.accent, ...tones]
		.map((v) => String(v ?? "").toLowerCase())
		.filter(Boolean)
}

/** The facet counts over the whole roster, the shape `speech.js::facets_of`
 *  reads (a value→count map per field; `voice_type` is the row's `kind`). */
function facets() {
	const out = {}
	for (const [field, key] of [
		["language_code", "language_code"],
		["gender", "gender"],
		["age", "age"],
		["accent", "accent"],
		["voice_type", "kind"],
	]) {
		const counts = {}
		for (const r of ROWS) {
			const v = String(r[key] ?? "").trim()
			if (v) counts[v] = (counts[v] ?? 0) + 1
		}
		if (Object.keys(counts).length) out[field] = counts
	}
	return out
}

// ── the voice session (`ws://…/v1/voice/session`) ───────────────────────
/**
 * The room's third page (`Pipeline.svelte`) holds **one websocket open**, so
 * this is the one door the stage answers on an upgraded connection rather
 * than a collected body: one **binary** message is one uplink frame, and the
 * downlink is **one SSE block per text message**. Both are `pipeline.js`'s
 * wire, byte for byte: every uplink message is
 * `[kind: u8][len: u32 BE][payload]` (`HELLO` opens the session, `TURN`
 * opens a turn with its transcript before the audio, `TEXT` types one that
 * skips the ears, `AUDIO`/`COMMIT`/`CANCEL`/`SPEAKING` are the rest), and
 * every event down is a real SSE frame.
 *
 * **The socket is hand-rolled**, the way `cdp.mjs` hand-rolls its own CDP
 * plumbing: no websocket library is in the tree's dependencies, so the
 * upgrade's `Sec-WebSocket-Accept` is computed here (`base64(sha1(key + the
 * magic GUID))`) and the frames are read and written here. The reader handles
 * the client's masked frames (unmasking them) and **continuation** (a message
 * split across frames); it does not handle ping/pong control frames or any
 * extension, and never fragments what it writes. Those are named in the
 * module's prose rather than half-done.
 *
 * **Deterministic, and short.** One answer, always the same words, cut into
 * two clauses carrying the byte spans the wire's own `covers` means — so the
 * page slices the answer it grew from the deltas and the seams land. A typed
 * turn whose text names `cancel` gets the long answer instead, which is what
 * lets the page's `✕ cancel` land mid-answer. Audio down is one quiet 24 kHz
 * `sine` frame (80 ms, `FRAME_SAMPLES`) per `audio.delta`, whatever rate the
 * `HELLO` declared — the box's own rate is what the reader is told. Nothing
 * here runs a model and no run waits for one.
 */

/** Past this, a frame is refused by name — the engine's own ceiling. */
const SESSION_MAX_FRAME = 8 * 1024 * 1024
/** How long the stub waits for the next `AUDIO` frame before calling the
 *  client's turn over. Only the wire can know a person stopped talking, and a
 *  browser sends no end-of-stream marker: a short idle is the honest proxy,
 *  and it is what makes a paced clip close itself. */
const SESSION_IDLE_MS = 250
/** **A window of audio, and the one place this stub is not the box.** The real
 *  session's detector closes a turn after `endpoint.silence_ms` of quiet *in the
 *  stream*. A headless browser's only capture device is a tone that never goes
 *  quiet, so a stub that waited for silence would never close a turn — and the
 *  page's listen loop (one press of `● record`, turns that keep coming) would
 *  never take its second turn. So the stub closes a turn once it has heard this
 *  much audio on it, which is walkable and says what it is. */
const SESSION_TURN_MS = 1200

/** The answer every run gets, and the deltas and clauses it arrives in. The
 *  clauses' spans are computed, never typed by hand: `covers` is a **byte**
 *  span of `"Hello there, this is the stub."` (30 bytes), which is what
 *  `pipeline.js::segments_of` slices the page's own answer by. */
const SESSION_ANSWER = "Hello there, this is the stub."
const SESSION_DELTAS = ["Hello", " there,", " this is", " the stub."]
const SESSION_CLAUSES = ["Hello there, ", "this is the stub."]
/** The long road a turn naming `cancel` takes: twelve clauses far enough
 *  apart (~90 ms) that a cancel ~400 ms in lands with the answer unfinished. */
const SESSION_LONG_CLAUSES = [
	"One, the first clause. ",
	"Two, a second one. ",
	"Three, and a third. ",
	"Four, still going. ",
	"Five, halfway. ",
	"Six, keeping on. ",
	"Seven, nearly there. ",
	"Eight, almost done. ",
	"Nine, one more. ",
	"Ten, the tenth. ",
	"Eleven, the eleventh. ",
	"Twelve, and the last one.",
]
/** The ears' scripted words on an `AUDIO` turn: a stub cannot hear, so the
 *  partials climb the same sentence every run and the final is its whole. */
const SESSION_PARTIALS = ["the clip", "the clip is", "the clip is playing"]
const SESSION_TRANSCRIPT = "the clip is playing"

/** The uplink's kinds, by their own first byte (`pipeline.js::UPLINK`). */
const KIND = { hello: 0, audio: 1, commit: 2, cancel: 3, speaking: 4, turn: 5, text: 6 }
const KIND_NAMES = ["HELLO", "AUDIO", "COMMIT", "CANCEL", "SPEAKING", "TURN", "TEXT"]

const b64 = (bytes) => Buffer.from(bytes).toString("base64")

/** The loudest sample in a payload of s16le — `0` for silence, and `null` for
 *  a payload that is not whole samples (a `HELLO` is JSON). It is one number
 *  per frame and the only thing that tells "the client sent audio" from "the
 *  client sent zeros", which is the fact a microphone walk is asked for. */
function s16_peak(bytes) {
	if (bytes.length < 2 || bytes.length % 2) return null
	let peak = 0
	for (let i = 0; i < bytes.length; i += 2) {
		const v = Math.abs(bytes.readInt16LE(i))
		if (v > peak) peak = v
	}
	return peak
}

/** `parts` as the wire's clauses: the text, the spoken text (markup stripped
 *  — here only the trailing space), and the byte span into the whole answer. */
function clause_spans(parts) {
	let at = 0
	return parts.map((part) => {
		const from = at
		at += Buffer.byteLength(part, "utf8")
		return { text: part, spoken: part.trim(), covers: [from, at] }
	})
}

/**
 * One turn's road: the whole answer, the deltas it arrives in, its clauses
 * with their spans, and the pace every step is scheduled at, in ms from the
 * turn's own start. The deltas and the clauses must each spell the whole
 * answer — that is the one invariant the page depends on, so it is checked
 * here rather than hoped for.
 */
function session_road(text, deltas, clauses, pace) {
	if (deltas.join("") !== text)
		throw new Error(`the stub's deltas must spell its answer: ${JSON.stringify(deltas.join(""))}`)
	const parts = clause_spans(clauses)
	const total = Buffer.byteLength(text, "utf8")
	const covered = parts.length ? parts[parts.length - 1].covers[1] : 0
	if (covered !== total)
		throw new Error(`the stub's clauses must spell its answer (${covered} of ${total} bytes)`)
	const end_ms = pace.first_clause_ms + (parts.length - 1) * pace.clause_ms + pace.frames * pace.frame_ms
	return { ...pace, text, deltas, parts, total, end_ms, gen_tokens: text.trim().split(/\s+/).length }
}

/** The short road every turn gets, and the long one a `cancel` turn gets. */
const SESSION_SHORT = session_road(SESSION_ANSWER, SESSION_DELTAS, SESSION_CLAUSES, {
	first_delta_ms: 60,
	delta_ms: 40,
	first_clause_ms: 220,
	clause_ms: 120,
	frames: 2,
	frame_ms: 40,
	hold_ms: 400,
})
const SESSION_LONG = session_road(
	SESSION_LONG_CLAUSES.join(""),
	SESSION_LONG_CLAUSES,
	SESSION_LONG_CLAUSES,
	{
		first_delta_ms: 30,
		delta_ms: 45,
		first_clause_ms: 70,
		clause_ms: 90,
		frames: 2,
		frame_ms: 30,
		hold_ms: 300,
	}
)

/**
 * One voice session's protocol, wired to whatever carries it: `sink.write`
 * puts one SSE block on the wire and says whether it landed, `sink.alive()`
 * says whether the carrier is still there. The websocket door below is the
 * only carrier now — the handshake has happened by the time this runs, so a
 * refusal is always an in-band `error` event (the engine's own shape: it
 * answers a bad HELLO with `event: error` and then a clean close).
 */
function session_wire(sink, { log = null, requests = [], heard = null } = {}) {
	const opened = Date.now()
	const timers = new Set()
	const state = { started: false, open: null, rate: RATE, voice: "jade", silence_ms: 500, turn_seq: 0 }
	let buf = Buffer.alloc(0)

	/** Milliseconds since the session opened — every event's `t`. */
	const ms = () => Math.round((Date.now() - opened) * 1000) / 1000
	const later = (at, fn) => {
		const t = setTimeout(() => {
			timers.delete(t)
			try {
				fn()
			} catch (e) {
				log?.(`[stage] session step failed — ${e?.message ?? e}`)
			}
		}, Math.max(0, at))
		timers.add(t)
		return t
	}
	const stop = () => {
		for (const t of timers) clearTimeout(t)
		timers.clear()
	}
	const write = (chunk) => (sink.alive() ? sink.write(String(chunk)) : false)
	/** One SSE frame; `t` is ms since the session opened, `turn_id` is echoed by
	 *  the caller on every event of a turn. */
	const event = (type, body) => write(`event: ${type}\ndata: ${JSON.stringify({ type, t: ms(), ...body })}\n\n`)
	const in_band = (code, message, turn = null) =>
		write(
			`event: error\ndata: ${JSON.stringify({
				type: "error",
				code,
				message,
				...(turn ? { turn_id: turn.id } : {}),
				t: ms(),
			})}\n\n`
		)
	/** The head is already past: every refusal is in-band, on the socket. */
	const refuse = (code, message) => in_band(code, message)

	// — the turn ————————————————————————————————————————————————

	const open_turn = (kind, id, said, road, transcript) => {
		const turn = {
			id,
			kind,
			said,
			road,
			transcript,
			from: Date.now(),
			from_ms: ms(),
			answer: "",
			at_byte: 0,
			seq: 0,
			partial_seq: 0,
			partial_at: 0,
			clauses_heard: -1,
			text_heard: 0,
			closed_by: null,
			cancelled: false,
			idle: null,
			// the legs, all null until the road that fills one runs
			t_audio_first_recv: null,
			t_first_partial: null,
			t_end_of_turn_at: null,
			t_end_of_turn_delivered: null,
			t_final: null,
			t_ttft: null,
			t_first_clause: null,
			t_first_tts_byte: null,
			t_first_audio_delta: null,
			t_interrupted: null,
			t_response_done: null,
			last_audio_at: null,
		}
		state.open = turn
		state.turn_seq += 1
		return turn
	}

	const started = (turn, body = {}) =>
		event("turn.started", {
			turn_id: turn.id,
			history_messages: Array.isArray(body.history) ? body.history.length : 0,
			history_tokens: 107,
			cache: { looked_up: false, hit_tokens: 0, prompt_tokens: 119 },
		})

	const text_delta = (turn, delta) => {
		if (state.open !== turn || turn.cancelled) return
		if (turn.t_ttft == null) turn.t_ttft = ms()
		event("response.text.delta", { turn_id: turn.id, delta, index: turn.at_byte })
		turn.at_byte += Buffer.byteLength(delta, "utf8")
		turn.answer += delta
	}

	const clause = (turn, part, clause_id) => {
		if (state.open !== turn || turn.cancelled) return
		if (turn.t_first_clause == null) turn.t_first_clause = ms()
		event("speech.clause", {
			turn_id: turn.id,
			clause_id,
			text: part.text,
			spoken: part.spoken,
			covers: part.covers,
			first: clause_id === 0,
		})
	}

	/** One 80 ms frame of the answer at the box's own 24 kHz, whatever the
	 *  `HELLO` declared: the reader is told the downlink's rate, not the
	 *  uplink's. */
	const audio_delta = (turn, clause_id, last) => {
		if (state.open !== turn || turn.cancelled) return
		if (turn.t_first_tts_byte == null) {
			turn.t_first_tts_byte = ms()
			turn.t_first_audio_delta = Math.round((turn.t_first_tts_byte + 0.4) * 1000) / 1000
		}
		const pcm = sine(FRAME_SAMPLES, turn.seq * FRAME_SAMPLES)
		turn.seq += 1
		turn.clauses_heard = clause_id
		turn.text_heard = turn.road.parts[clause_id].covers[1]
		event("audio.delta", {
			turn_id: turn.id,
			audio: b64(pcm),
			seq: turn.seq,
			clause_id,
			samples: FRAME_SAMPLES,
			last,
		})
	}

	/** The answer's road, scheduled whole: deltas, then each clause with its
	 *  frames, then the turn closed `hold_ms` after the last frame. */
	const answer = (turn) => {
		const road = turn.road
		let at = road.first_delta_ms
		for (const delta of road.deltas) {
			later(at, () => text_delta(turn, delta))
			at += road.delta_ms
		}
		at = road.first_clause_ms
		road.parts.forEach((part, i) => {
			later(at, () => clause(turn, part, i))
			for (let f = 1; f <= road.frames; f++) {
				const last = i === road.parts.length - 1 && f === road.frames
				later(at + f * road.frame_ms, () => audio_delta(turn, i, last))
			}
			at += road.clause_ms
		})
		later(road.end_ms + road.hold_ms, () => finish(turn))
	}

	const finish = (turn) => {
		if (state.open !== turn || turn.cancelled) return
		turn.t_response_done = ms()
		event("response.done", {
			turn_id: turn.id,
			reason: "stop",
			text: turn.answer,
			interrupted: false,
			spoken_bytes: Buffer.byteLength(turn.answer, "utf8"),
			generated_tokens: turn.road.gen_tokens,
		})
		event("speech.done", {
			turn_id: turn.id,
			clause_id: turn.road.parts.length - 1,
			clauses: turn.road.parts.length,
			frames: turn.seq,
			padded_samples: 0,
		})
		done(turn)
	}

	/** The per-turn latency waterfall as `turn.done` carries it — the legs a
	 *  road did not run stay `null`, which is the page's whole point. */
	const done = (turn) => {
		const ttft = turn.t_ttft == null ? 0 : turn.t_ttft
		event("turn.done", {
			turn_id: turn.id,
			t_audio_first_recv: turn.t_audio_first_recv,
			t_first_partial: turn.t_first_partial,
			t_end_of_turn_at: turn.t_end_of_turn_at,
			t_end_of_turn_delivered: turn.t_end_of_turn_delivered,
			t_final: turn.t_final,
			t_ttft: turn.t_ttft,
			t_first_clause: turn.t_first_clause,
			t_first_tts_byte: turn.t_first_tts_byte,
			t_first_audio_delta: turn.t_first_audio_delta,
			t_interrupted: turn.t_interrupted,
			t_response_done: turn.t_response_done,
			cache: { looked_up: true, hit_tokens: 6, prompt_tokens: 117, lookup_ms: 2.1139 },
			prefill: { tokens: 9, ms: Math.round(Math.max(1, ttft - 8.2) * 1000) / 1000 },
			queued_ms: 1.4,
			step_ms_first: Math.round(Math.max(1, ttft - 8.4) * 1000) / 1000,
			gen_tokens: turn.road.gen_tokens,
			t: ms(),
		})
		state.open = null
	}

	const final = (turn, reason) => {
		// The detector's stamp is clamped to now (the stub's own wait is shorter
		// than the declared window), so the ears' final is floored at the moment
		// that end of turn was said to reach the head: never before it.
		turn.t_final = Math.max(ms(), turn.t_end_of_turn_delivered ?? 0)
		event("transcript.final", {
			turn_id: turn.id,
			reason,
			text: turn.transcript,
			language: null,
			buffer_ms: 1000,
			partials: turn.partial_seq,
			decode_ms: 27.781,
			rows: 28,
			tokens: 4,
		})
	}

	const partial = (turn) => {
		if (state.open !== turn) return
		turn.partial_seq += 1
		turn.partial_at = Date.now()
		if (turn.t_first_partial == null) turn.t_first_partial = ms()
		event("transcript.partial", {
			turn_id: turn.id,
			seq: turn.partial_seq,
			text: SESSION_PARTIALS[Math.min(turn.partial_seq - 1, SESSION_PARTIALS.length - 1)],
			stable_bytes: 0,
			stable_until_ms: 0,
			language: null,
			buffer_ms: 500,
			decode_ms: 27.5 + turn.partial_seq,
			rows: 22,
			tokens: 4,
		})
	}

	const arm_idle = (turn) => {
		if (turn.idle) {
			clearTimeout(turn.idle)
			timers.delete(turn.idle)
		}
		turn.idle = later(SESSION_IDLE_MS, () => {
			turn.idle = null
			if (state.open !== turn || turn.closed_by || turn.cancelled) return
			end_of_turn(turn)
		})
	}

	/** The detector's road: no `COMMIT` came and the client stopped sending.
	 *  `at_ms` is the last frame plus the declared silence window, clamped to
	 *  now (the stub's own wait is shorter than the wire's window, and a stamp
	 *  in the future would break the waterfall's order). */
	const end_of_turn = (turn) => {
		turn.closed_by = "endpoint"
		if (turn.idle) {
			clearTimeout(turn.idle)
			timers.delete(turn.idle)
			turn.idle = null
		}
		const since = Math.round((turn.last_audio_at ?? Date.now()) - turn.from)
		const now_since = Math.round(ms() - turn.from_ms)
		const at_ms = Math.max(since, Math.min(since + state.silence_ms, now_since))
		turn.t_end_of_turn_at = Math.round((turn.from_ms + at_ms) * 1000) / 1000
		turn.t_end_of_turn_delivered = Math.round((turn.t_end_of_turn_at + 9) * 1000) / 1000
		event("transcript.end_of_turn", {
			turn_id: turn.id,
			at_ms,
			delivered_ms: at_ms + 9,
			last_speech_ms: since,
			silence_ms: state.silence_ms,
			partials: turn.partial_seq,
		})
		final(turn, "endpoint")
		answer(turn)
	}

	/** `COMMIT` is push-to-talk: finalize now, and never run the detector —
	 *  the two legs it would have filled stay `null`. */
	const commit = (turn) => {
		if (turn.closed_by || turn.cancelled) return
		turn.closed_by = "commit"
		if (turn.idle) {
			clearTimeout(turn.idle)
			timers.delete(turn.idle)
			turn.idle = null
		}
		final(turn, "commit")
		answer(turn)
	}

	/** `CANCEL`: one flag for all three stages. The answer's scheduled steps are
	 *  dropped (`cancelled` short-circuits every one of them), `interrupted`
	 *  says what had been heard, and the turn is still closed — a beat later, so
	 *  the page can show both the interruption and the turn that ends it. */
	const cancel = (turn) => {
		if (turn.cancelled) return
		turn.cancelled = true
		if (turn.idle) {
			clearTimeout(turn.idle)
			timers.delete(turn.idle)
			turn.idle = null
		}
		turn.t_interrupted = ms()
		event("interrupted", {
			turn_id: turn.id,
			at_ms: turn.t_interrupted,
			cause: "cancel",
			spoken_bytes: turn.text_heard,
			clause_id: turn.clauses_heard,
			generated_bytes: turn.road.total,
		})
		later(500, () => {
			if (state.open !== turn) return
			turn.t_response_done = ms()
			event("response.done", {
				turn_id: turn.id,
				reason: "cancelled",
				text: turn.answer,
				interrupted: true,
				spoken_bytes: turn.text_heard,
				generated_tokens: turn.road.gen_tokens,
			})
			event("speech.done", {
				turn_id: turn.id,
				clause_id: turn.clauses_heard,
				clauses: turn.clauses_heard + 1,
				frames: turn.seq,
				padded_samples: 0,
			})
			done(turn)
		})
	}

	// — the uplink ————————————————————————————————————————————————

	const hello = (frame) => {
		let body = null
		try {
			body = JSON.parse(frame.toString("utf8"))
		} catch {}
		if (!body || typeof body !== "object")
			return refuse("invalid_request_error", "HELLO must be a JSON object"), false
		state.started = true
		state.rate = Number(body.rate) || RATE
		state.voice = String(body.voice ?? "jade")
		state.silence_ms = Number(body.endpoint?.silence_ms) || 500
		requests.push({ method: "WS", url: "/v1/voice/session", body })
		log?.(
			`[stage] session HELLO rate ${state.rate} voice ${state.voice} ` +
				`silence ${state.silence_ms} ms`
		)
		// The socket has been carrying SSE since the handshake; `ready` is the
		// first block on it, once HELLO has been read — never before.
		event("ready", {
			v: 1,
			sample_rate: state.rate,
			partial_every_ms: 500,
			window_ms: 8000,
			max_buffer_ms: 30000,
			silence_ms: state.silence_ms,
			frame_ms: 6,
			voice: state.voice,
			voice_instructions: body.voice_instructions ?? null,
			tts: { rate: RATE, format: "pcm_s16le", frame_ms: 80 },
			half_duplex: true,
			stub: { asr: false, turn: false, voice: false },
			t0: Date.now(),
		})
		return true
	}

	const take = (kind, frame) => {
		if (!state.started) {
			if (kind !== KIND.hello)
				return (
					refuse(
						"invalid_request_error",
						`the first frame must be HELLO, not ${KIND_NAMES[kind] ?? `kind ${kind}`}`
					),
					false
				)
			return hello(frame)
		}
		if (kind === KIND.hello)
			return in_band("hello_twice", "HELLO opened this session already"), false
		if (kind === KIND.audio) {
			const turn = state.open
			if (!turn) return true
			// the answer's road is already running: the engine hears nothing until
			// the next `TURN`, so neither does this
			if (turn.closed_by || turn.cancelled) return true
			turn.last_audio_at = Date.now()
			if (turn.t_audio_first_recv == null) {
				turn.t_audio_first_recv = ms()
				later(120, () => partial(turn))
			}
			if (Date.now() - turn.partial_at >= 240) partial(turn)
			// the detector: a window of audio (see `SESSION_TURN_MS`), or the
			// client going quiet (`arm_idle`)
			if (ms() - turn.from_ms >= SESSION_TURN_MS) end_of_turn(turn)
			else arm_idle(turn)
			return true
		}
		if (kind === KIND.commit) {
			if (state.open) commit(state.open)
			return true
		}
		if (kind === KIND.cancel) {
			if (state.open) cancel(state.open)
			return true
		}
		if (kind === KIND.speaking) return true
		let body = null
		try {
			body = JSON.parse(frame.toString("utf8"))
		} catch {}
		if (!body || typeof body !== "object")
			return in_band("invalid_request_error", `${KIND_NAMES[kind]} must be a JSON object`), false
		if (kind === KIND.turn || kind === KIND.text) {
			if (state.open) return in_band("turn_open", "a turn is already open"), true
			const typed = kind === KIND.text
			const road = typed && /cancel/i.test(String(body.text ?? "")) ? SESSION_LONG : SESSION_SHORT
			const turn = open_turn(
				typed ? "text" : "mic",
				Number(body.turn_id) || state.turn_seq + 1,
				typed ? String(body.text ?? "") : "",
				road,
				typed ? String(body.text ?? "") : SESSION_TRANSCRIPT
			)
			started(turn, body)
			if (typed) answer(turn)
			return true
		}
		return in_band("unknown_kind", `this stage knows no uplink kind ${kind}`), false
	}

	const drain = () => {
		for (;;) {
			if (!sink.alive()) return
			if (buf.length < 5) return
			const kind = buf[0]
			const len = buf.readUInt32BE(1)
			if (len > SESSION_MAX_FRAME)
				return refuse(
					"invalid_request_error",
					`a frame may not exceed ${SESSION_MAX_FRAME} bytes (got ${len})`
				)
			if (buf.length < 5 + len) return
			const frame = buf.subarray(5, 5 + len)
			buf = buf.subarray(5 + len)
			const name = KIND_NAMES[kind] ?? `kind ${kind}`
			// `heard` is the measurement a caller keeps; the log line is the same
			// fact for a person reading a run. The voice room's uplink is the one
			// door here where "the page sent nothing" and "the page sent silence"
			// look alike from outside, and this is what tells them apart.
			heard?.push({ name, bytes: len, at: ms(), peak: kind === KIND.audio ? s16_peak(frame) : null })
			log?.(
				`[stage] session heard ${name} ${len} bytes (+${ms()} ms)` +
					(kind === KIND.audio ? ` peak ${s16_peak(frame)}` : "")
			)
			if (!take(kind, frame)) return
		}
	}

	// The carrier's own two acts, handed back to the websocket door: bytes in,
	// and the socket gone. A truncated frame left in `buf` when the socket
	// closes is logged (it is a client bug, not a session one).
	return {
		feed(chunk) {
			buf = buf.length ? Buffer.concat([buf, chunk]) : chunk
			drain()
		},
		end() {
			if (!state.started) return refuse("invalid_request_error", "the session ended before its HELLO")
			if (buf.length)
				log?.(
					`[stage] session ended with ${buf.length} bytes of a truncated frame ` +
						`(kind ${buf[0]}, said ${buf.length >= 5 ? buf.readUInt32BE(1) : "?"})`
				)
			stop()
		},
	}
}

// ── the websocket door: the handshake, and the frames ───────────────────
//
// No websocket library is in the tree's dependencies, so the upgrade and the
// framing are hand-rolled here, the way `cdp.mjs` hand-rolls its own CDP
// plumbing. **What is implemented:** the RFC 6455 handshake
// (`Sec-WebSocket-Accept` is `base64(sha1(key + the magic GUID))`), the
// client's **masked** frames read and unmasked, `continuation` frames joined
// until `fin`, and unmasked text/close frames written. **What is not:** ping
// and pong control frames (a browser never sends a ping), any extension or
// subprotocol negotiation (`Sec-WebSocket-Protocol`/`-Extensions` are
// ignored), and fragmentation on the write side (every block is one frame).

/** The GUID RFC 6455 defines for `Sec-WebSocket-Accept`. */
const WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
const WS_CONT = 0x0
const WS_TEXT = 0x1
const WS_BINARY = 0x2
const WS_CLOSE = 0x8

/** base64(sha1(key + GUID)) — the whole handshake answer. */
const ws_accept = (key) => createHash("sha1").update(`${key}${WS_GUID}`).digest("base64")

/** One frame's header and payload out of `buf`, or `null` when `buf` does not
 *  hold it whole yet. Client frames are masked, so the payload is unmasked. */
function ws_read(buf) {
	if (buf.length < 2) return null
	const fin = (buf[0] & 0x80) !== 0
	const opcode = buf[0] & 0x0f
	const masked = (buf[1] & 0x80) !== 0
	let len = buf[1] & 0x7f
	let at = 2
	if (len === 126) {
		if (buf.length < 4) return null
		len = buf.readUInt16BE(2)
		at = 4
	} else if (len === 127) {
		if (buf.length < 10) return null
		len = Number(buf.readBigUInt64BE(2))
		at = 10
	}
	let key = null
	if (masked) {
		if (buf.length < at + 4) return null
		key = buf.subarray(at, at + 4)
		at += 4
	}
	if (buf.length < at + len) return null
	let payload = buf.subarray(at, at + len)
	if (masked) {
		const out = Buffer.allocUnsafe(len)
		for (let i = 0; i < len; i++) out[i] = payload[i] ^ key[i & 3]
		payload = out
	}
	return { fin, opcode, payload, size: at + len }
}

/** One unmasked frame — the writer only ever sends server frames, and never
 *  fragments: a text frame for an SSE block, a close to answer a close. */
function ws_frame(opcode, payload = Buffer.alloc(0)) {
	const len = payload.length
	let head
	if (len < 126) {
		head = Buffer.from([0x80 | opcode, len])
	} else if (len < 65536) {
		head = Buffer.alloc(4)
		head[0] = 0x80 | opcode
		head[1] = 126
		head.writeUInt16BE(len, 2)
	} else {
		head = Buffer.alloc(10)
		head[0] = 0x80 | opcode
		head[1] = 127
		head.writeBigUInt64BE(BigInt(len), 2)
	}
	return Buffer.concat([head, payload])
}

/**
 * The upgrade on the session's path: the handshake answer, then one voice
 * session for the life of the socket. The client's binary messages are the
 * framed uplink; the SSE blocks go back as text messages, one block each.
 * A close frame (or the socket dropping) stops the session's timers.
 */
export function accept_session(
	req,
	socket,
	head = Buffer.alloc(0),
	{ log = null, requests = [], heard = null } = {}
) {
	const key = String(req.headers["sec-websocket-key"] ?? "").trim()
	if (!key || String(req.headers["sec-websocket-version"] ?? "").trim() !== "13") {
		socket.end("HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n")
		return
	}
	socket.write(
		"HTTP/1.1 101 Switching Protocols\r\n" +
			"Upgrade: websocket\r\n" +
			"Connection: Upgrade\r\n" +
			`Sec-WebSocket-Accept: ${ws_accept(key)}\r\n\r\n`
	)
	socket.setNoDelay?.(true)
	let closed = false
	const sink = {
		alive: () => !closed && !socket.destroyed && socket.writable,
		write: (text) => {
			if (closed || socket.destroyed || !socket.writable) return false
			try {
				socket.write(ws_frame(WS_TEXT, Buffer.from(text, "utf8")))
				return true
			} catch {
				return false
			}
		},
	}
	const session = session_wire(sink, { log, requests, heard })
	let buf = Buffer.from(head)
	// A message may be split across frames: the pieces are joined until `fin`,
	// which is the one fragmentation shape handled.
	let pending = null
	let frag = WS_BINARY
	const close = () => {
		if (closed) return
		closed = true
		session.end()
		try {
			socket.end()
		} catch {}
	}
	const frames = () => {
		for (;;) {
			const f = ws_read(buf)
			if (!f) return
			buf = buf.subarray(f.size)
			if (f.opcode === WS_CLOSE) {
				try {
					socket.write(ws_frame(WS_CLOSE, f.payload))
				} catch {}
				return close()
			}
			if (f.opcode === 0x9 || f.opcode === 0xa) continue // ping/pong: not implemented
			if (f.opcode === WS_CONT) {
				if (!pending) continue
				pending = Buffer.concat([pending, f.payload])
			} else {
				frag = f.opcode
				pending = f.payload
			}
			if (!f.fin) continue
			const message = pending
			pending = null
			if (frag === WS_BINARY) session.feed(message)
			else log?.("[stage] session got a text message; the uplink is binary")
		}
	}
	socket.on("data", (chunk) => {
		buf = buf.length ? Buffer.concat([buf, chunk]) : chunk
		frames()
	})
	socket.on("close", close)
	socket.on("end", close)
	socket.on("error", close)
	log?.("[stage] WS /v1/voice/session upgraded")
}

// ── the server ──────────────────────────────────────────────────────────

/** The page fetches this from another origin, and a JSON `POST` is not a
 *  simple request: every answer carries the origin, and the preflight is
 *  answered rather than 404'd. */
const CORS = {
	"access-control-allow-origin": "*",
	"access-control-allow-methods": "GET, POST, DELETE, OPTIONS",
	"access-control-allow-headers": "content-type",
	// A page on a `*.localhost` origin asking a `127.0.0.1` stage is the one
	// cross-origin shape chromium's private-network rules can preflight; the
	// answer is here so the request never dies on a policy rather than a bug.
	"access-control-allow-private-network": "true",
	"access-control-max-age": "600",
}

function json(res, status, payload) {
	const body = Buffer.from(JSON.stringify(payload))
	res.writeHead(status, {
		...CORS,
		"content-type": "application/json",
		"content-length": body.byteLength,
	})
	res.end(body)
}

/**
 * Start the stage on `port` (0 = whatever is free) and answer with
 * `{url, requests, close}`. `requests` is the evidence: every body the room
 * sent, in order, so a picture can say which request it came from.
 */
export async function start_stage({
	port = 0,
	log = null,
	pace = 70,
	song_delay = SONG_DELAY,
	heard = null,
} = {}) {
	const requests = []
	const server = createServer((req, res) => {
		const chunks = []
		req.on("data", (c) => chunks.push(c))
		req.on("end", async () => {
			const raw = Buffer.concat(chunks).toString("utf8")
			const path = String(req.url ?? "/").split("?")[0]
			let body = null
			try {
				body = raw ? JSON.parse(raw) : null
			} catch {}
			if (req.method !== "OPTIONS")
				requests.push({ method: req.method, url: req.url, body })
			log?.(`[stage] ${req.method} ${path}`)

			if (req.method === "OPTIONS") {
				res.writeHead(204, CORS)
				res.end()
				return
			}
			if (req.method === "GET" && path === "/v1/models") {
				json(res, 200, { object: "list", data: [{ id: "tiny-voice", object: "model", meta: CARD }] })
				return
			}
			const url = new URL(req.url ?? "/", "http://stage")
			if (path === "/v1/audio/voices") {
				if (req.method === "GET") {
					json(res, 200, roster_page(url))
					return
				}
				if (req.method === "POST") {
					// The room's own Clone tab stores one; the clip arrives as
					// `ref_audio` in whatever container it was recorded in, and the
					// transcript is derived when the request carried none.
					if (!body?.ref_audio)
						return json(res, 400, {
							error: { code: "missing_reference", message: "a create needs a reference clip" },
						})
					const name = String(body?.name ?? "").trim() || "Stub Voice"
					json(res, 200, {
						id: "stub-voice",
						object: "voice",
						name,
						kind: "user",
						language_code: body?.language_code ?? null,
						gender: body?.gender ?? null,
						age: body?.age ?? null,
						accent: body?.accent ?? null,
						tone: body?.tone ?? null,
						duration_s: 8.0,
						frames: 100,
						peak_dbfs: -2.5,
						rms_dbfs: -18.0,
						seed: 1,
						created_at: "2026-10-10T00:00:00Z",
						source: "the reference clip this request carried",
						// The server's own ASR: the request's words when it typed any,
						// otherwise what it heard.
						ref_text: String(body?.ref_text ?? "").trim() || "the words the server heard in the clip",
					})
					return
				}
			}
			// The reference clip itself: WAV bytes with `Range`/`206`, the length
			// of the row's own `duration_s`, refused `voice_deleted` once the id
			// is tombstoned.
			const clip = /^\/v1\/audio\/voices\/([^/]+)\/audio$/.exec(path)
			if (clip && req.method === "GET") {
				const id = decodeURIComponent(clip[1])
				const row = ROWS.find((r) => r.id === id)
				if (deleted.has(id))
					return json(res, 403, { error: { code: "voice_deleted", message: `${id} was tombstoned` } })
				if (!row) return json(res, 404, no_voice(`no voice ${id} on this stage`))
				const bytes = wrap_wav(sine(Math.round((row.duration_s ?? 2) * RATE)))
				const range = /^bytes=(\d*)-(\d*)$/.exec(String(req.headers.range ?? "").trim())
				if (range) {
					const start = range[1] ? Number(range[1]) : 0
					const end = range[2]
						? Math.min(Number(range[2]), bytes.byteLength - 1)
						: bytes.byteLength - 1
					if (start > end || start >= bytes.byteLength) {
						res.writeHead(416, { ...CORS, "content-range": `bytes */${bytes.byteLength}` })
						res.end()
						return
					}
					const slice = bytes.subarray(start, end + 1)
					res.writeHead(206, {
						...CORS,
						"content-type": "audio/wav",
						"accept-ranges": "bytes",
						"content-range": `bytes ${start}-${end}/${bytes.byteLength}`,
						"content-length": slice.byteLength,
					})
					res.end(Buffer.from(slice))
					return
				}
				res.writeHead(200, {
					...CORS,
					"content-type": "audio/wav",
					"accept-ranges": "bytes",
					"content-length": bytes.byteLength,
				})
				res.end(Buffer.from(bytes))
				return
			}
			const one = /^\/v1\/audio\/voices\/([^/]+)$/.exec(path)
			if (one) {
				const id = decodeURIComponent(one[1])
				const row = ROWS.find((r) => r.id === id)
				if (req.method === "GET") {
					if (!row) return json(res, 404, no_voice(`no voice ${id} on this stage`))
					json(res, 200, row)
					return
				}
				if (req.method === "DELETE") {
					// A tombstone is answered, not 404'd (`Voices.svelte`'s fetch
					// door tells the two apart by `deleted_at`); its clip is refused
					// from now on. A built-in is the floor and refuses by name.
					if (row?.kind === "builtin")
						return json(res, 403, {
							error: { code: "voice_is_builtin", message: `${id} is a built-in voice` },
						})
					deleted.add(id)
					json(res, 200, {
						object: "voice.deleted",
						id,
						deleted_at: "2026-10-10T00:00:00Z",
					})
					return
				}
			}
			if (req.method === "POST" && path === "/v1/audio/speech") {
				if (!String(body?.voice ?? "").trim()) {
					json(res, 400, no_voice("the request named no voice"))
					return
				}
				if (body?.stream_format === "sse" || body?.stream === true) {
					res.writeHead(200, {
						...CORS,
						"content-type": "text/event-stream",
						"cache-control": "no-cache",
						connection: "keep-alive",
					})
					for (let i = 0; i < FRAMES; i++) {
						if (res.writableEnded || res.destroyed) return
						const frame = sine(FRAME_SAMPLES, i * FRAME_SAMPLES)
						res.write(
							`data: ${JSON.stringify({
								type: "speech.audio.delta",
								audio: Buffer.from(frame).toString("base64"),
							})}\n\n`
						)
						await sleep(pace)
					}
					if (res.writableEnded || res.destroyed) return
					res.write(
						`data: ${JSON.stringify({
							type: "speech.audio.done",
							frames: FRAMES,
							samples: FRAMES * FRAME_SAMPLES,
							chunks: 1,
						})}\n\n`
					)
					res.end()
					return
				}
				// One whole body: a second of the same sine, so `<audio>` gets a
				// real duration and the room's facts line has real numbers.
				const bytes = wrap_wav(sine(RATE))
				res.writeHead(200, {
					...CORS,
					"content-type": "audio/wav",
					"content-length": bytes.byteLength,
				})
				res.end(Buffer.from(bytes))
				return
			}
			// **The song road** (`music.js`): a style line and lyrics in, 48 kHz
			// stereo out — or the replay record for `json`. It dawdles first, because
			// a song takes tens of seconds and the page's working line is the point;
			// a style naming `no-stage` is how the walk reaches the refusal.
			if (req.method === "POST" && path === "/v1/audio/music") {
				if (/no-stage/i.test(String(body?.style ?? ""))) {
					json(res, 503, no_song_stage)
					return
				}
				await sleep(song_delay)
				if (res.writableEnded || res.destroyed) return
				if (body?.response_format === "json") {
					json(res, 200, song_record(body))
					return
				}
				const bytes = wrap_wav(stereo_sine(SONG_RATE), {
					sample_rate: SONG_RATE,
					channels: 2,
				})
				res.writeHead(200, {
					...CORS,
					"content-type": "audio/wav",
					"content-length": bytes.byteLength,
				})
				res.end(Buffer.from(bytes))
				return
			}
			json(res, 404, {
				error: { code: "not_found", message: `${req.method} ${path} is not a door this stage has` },
			})
		})
	})
	// The one door that is not a request/response: the voice session rides an
	// upgraded socket, so it is answered here and never through `req.on("end")`.
	server.on("upgrade", (req, socket, head) => {
		const path = String(req.url ?? "/").split("?")[0]
		if (path !== "/v1/voice/session") {
			socket.end("HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
			return
		}
		accept_session(req, socket, head, { log, requests, heard })
	})
	return new Promise((resolve, reject) => {
		server.on("error", reject)
		server.listen(port, "127.0.0.1", () => {
			const at = server.address()
			origin = `http://127.0.0.1:${at.port}`
			resolve({
				url: origin,
				requests,
				close: () => new Promise((done) => server.close(done)),
			})
		})
	})
}

// ── by hand ─────────────────────────────────────────────────────────────
// `node web/e2e/pixels/stage.mjs --port 4040`, then open `/play/audio` on a
// stack and type that base URL into the room's own `stage` field.

if (import.meta.url === `file://${process.argv[1]}`) {
	const args = {}
	for (let i = 2; i < process.argv.length; i += 2)
		args[process.argv[i].replace(/^--/, "")] = process.argv[i + 1]
	const stage = await start_stage({ port: Number(args.port ?? 4040), log: console.log })
	console.log(`[stage] listening at ${stage.url} — the play room's own base URL field takes it`)
}
