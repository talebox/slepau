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
export async function start_stage({ port = 0, log = null, pace = 70, song_delay = SONG_DELAY } = {}) {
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
