/**
 * The **song route**, as the play room's music page dials it.
 *
 * `POST /v1/audio/music` on the same operator's model server (`tarak:4040`)
 * the speech room already talks to: a `style` line and `lyrics` in, 48 kHz
 * stereo audio out (YuE2-3B). This file is the wire's own arithmetic and
 * rules — the route, the body with the wire's defaults, the codec frame the
 * `max_tokens` cap counts (25 frames to the second), the replay record a
 * `response_format: "json"` answer carries, and the refusal reader — all pure
 * and celled (`music.test.js`), so `Music.svelte` owns only the DOM, the
 * fetch and the audio.
 *
 * **The model card is not a gate.** `tiny-song` is *not* on `GET /v1/models`
 * (that list carries the speech stage's cards), and the route answers with no
 * card at all — so nothing here reads one.
 *
 * **The two spellings.** `style` is the `[Tags]` line the song is written
 * from and `tags` is the reference pipeline's alias of it. One or the other,
 * or both carrying the same line; both carrying different lines is refused by
 * name (`invalid_request_error`, never silently picked). `song_body` keeps
 * that rule: it throws a `bad_request` rather than choosing a winner.
 *
 * **The ABC stage and the supplied score.** `cot` chooses the chain of
 * thought: `"off"` runs no ABC score stage, `"melody"` and `"full"` do. A
 * supplied `abc` skips that stage entirely and its ids are the plan's — legal
 * only where the stage exists, so an `abc` with `cot: "off"` is refused by
 * name as well. `abc_max_tokens` is the stage's own cap; the reference preset
 * is 4096, the wire's default 1400.
 *
 * **The record is not the page's.** A `json` answer is the replay record:
 * beside the resolved spec and the score it carries the VAE latents as base64
 * float32 — megabytes — and the token plans. `replay_of` deliberately reads
 * only what the page can draw (the score, the timing, the shape, the licence)
 * and drops `latents_f32_b64` and the plans, so nothing downstream can put
 * them in the DOM by accident. The raw record is still the caller's to
 * download.
 *
 * The refusals this route adds, said in `speech.js::refusal_note`'s voice:
 * `no_yue2_stage` (started without the weights — the route is present, the
 * stage is not), `yue2_stage_unavailable` (the lazy load refused; the message
 * carries both numbers), `yue2_failed` (the stage failed after the request
 * was admitted, e.g. its own KV cache and scratch do not fit the card).
 */
import { DEFAULT_BASE, refusal_of, url_of } from "./speech.js"

/** The refusal reader is the speech room's own — this route's refusals wear
 *  the same OpenAI envelope, so the shared one reads both. */
export { refusal_of }

export const SONG_RATE = 48000
export const SONG_CHANNELS = 2

/** The semantic stage counts **codec frames**, 25 to the second: the wire's
 *  `max_tokens` default of 1200 is 48.00 s, and `max_tokens` is what the
 *  page shows a person in seconds. */
export const FRAME_HZ = 25
export const SECONDS_PER_FRAME = 1 / FRAME_HZ // 0.04

export const DEFAULT_MAX_TOKENS = 1200
export const MAX_SECONDS = DEFAULT_MAX_TOKENS / FRAME_HZ // 48
export const DEFAULT_ABC_MAX_TOKENS = 1400
/** The reference pipeline's own ABC preset (`abc_max_tokens`). */
export const ABC_PRESET_TOKENS = 4096
export const DEFAULT_STEPS = 32
export const DEFAULT_CORE_FRAMES = 1024
export const DEFAULT_HALO_FRAMES = 16
export const DEFAULT_SEED = 831001
export const SEED_TOP = 2 ** 63

export const COT_MODES = ["off", "melody", "full"]
export const DEFAULT_COT = "full"
/** The mode's own guidance, when no `cfg_scale` is sent. */
export const CFG_OFF = 1.01
export const CFG_ON = 1
export const CFG_TOP = 20

export const MUSIC_FORMATS = ["wav", "flac", "json"]
export const DEFAULT_FORMAT = "wav"

/** The reference's section markers, in the order the palette offers them. */
export const LYRIC_MARKERS = [
	"[Intro]",
	"[Verse]",
	"[Pre-Chorus]",
	"[Chorus]",
	"[Bridge]",
	"[Instrumental]",
	"[Outro]",
]

/** The record's own model id and the constraint it carries: the licence is a
 *  real limit on what the household may do with a song, so the page shows it. */
export const MUSIC_MODEL = "tiny-song"
export const LICENCE = "CC-BY-NC-4.0 (non-commercial, research use only)"

/** The song route. */
export const music_url = (base = DEFAULT_BASE) => url_of(base, "/v1/audio/music")

/** Codec frames as seconds, 25 frames to the second. */
export const seconds_of = (frames, hz = FRAME_HZ) => (Number(frames) || 0) / hz
/** Seconds as whole codec frames, for a readout that rounds honestly. */
export const frames_of_seconds = (seconds, hz = FRAME_HZ) =>
	Math.round((Number(seconds) || 0) * hz)

/** One of the wire's own refusals, raised before a fetch is spent: the page
 *  renders it through `Refusal.svelte` like any the box answers. */
export const bad_request = (message) =>
	Object.assign(new Error(message), { code: "invalid_request_error" })

/**
 * The `POST /v1/audio/music` body, with the wire's own defaults resolved.
 *
 * `style` and `tags` are one line under two spellings: whichever is set is
 * sent as `style`, and the two carrying different lines is a `bad_request`
 * rather than a silent pick. The caps are whole numbers, `seed` in `[0, 2**63)`,
 * and `cfg_scale` — when it is sent at all — finite in `[0, 20]`; anything
 * else is refused here by the name the wire would use. A blank `abc` is no
 * score and is left out; an `abc` with `cot: "off"` has no stage to skip and
 * is refused.
 */
export function song_body(fields = {}) {
	const at = (v) => String(v ?? "").trim()
	const style = at(fields.style)
	const tags = at(fields.tags)
	if (style && tags && style !== tags)
		throw bad_request("style and tags carry different lines — send one of them, or the same line twice")
	const line = style || tags
	const lyrics = String(fields.lyrics ?? "")
	const cot = at(fields.cot) || DEFAULT_COT
	const abc = String(fields.abc ?? "")

	if (!line) throw bad_request("style is required — the [Tags] line the song is written from")
	if (!lyrics.trim()) throw bad_request("lyrics are required — the words that are sung")
	if (!COT_MODES.includes(cot))
		throw bad_request(`cot must be one of ${COT_MODES.join(", ")} — got "${cot}"`)
	if (abc.trim() && cot === "off")
		throw bad_request("a supplied abc has no score stage to skip when cot is off")

	const whole = (key, fallback, min = 1, top = null) => {
		const raw = fields[key]
		if (raw === undefined || raw === null || String(raw).trim() === "") return fallback
		const n = Number(raw)
		if (!Number.isInteger(n) || n < min || (top != null && n >= top))
			throw bad_request(`${key} must be a whole number in [${min}, ${top == null ? "∞" : top})`)
		return n
	}

	const body = {
		style: line,
		lyrics,
		cot,
		seed: whole("seed", DEFAULT_SEED, 0, SEED_TOP),
		max_tokens: whole("max_tokens", DEFAULT_MAX_TOKENS),
		abc_max_tokens: whole("abc_max_tokens", DEFAULT_ABC_MAX_TOKENS),
		steps: whole("steps", DEFAULT_STEPS),
		core_frames: whole("core_frames", DEFAULT_CORE_FRAMES),
		halo_frames: whole("halo_frames", DEFAULT_HALO_FRAMES),
		response_format: at(fields.response_format) || DEFAULT_FORMAT,
	}
	if (!MUSIC_FORMATS.includes(body.response_format))
		throw bad_request(`response_format must be one of ${MUSIC_FORMATS.join(", ")}`)

	// cfg_scale absent is the mode's own guidance (1.01 off, 1.0 otherwise),
	// so it is sent only when a person set it.
	const cfg = fields.cfg_scale
	if (cfg !== undefined && cfg !== null && String(cfg).trim() !== "") {
		const n = Number(cfg)
		if (!Number.isFinite(n) || n < 0 || n > CFG_TOP)
			throw bad_request(`cfg_scale must be a number in [0, ${CFG_TOP}]`)
		body.cfg_scale = n
	}
	if (abc.trim()) body.abc = abc
	return body
}

/**
 * The replay record as the page may draw it. `latents_f32_b64` (the VAE
 * latents, base64 float32, megabytes) and the token plans are deliberately
 * left behind: the caller keeps the raw record for the download, and nothing
 * here can reach the DOM.
 */
export function replay_of(payload) {
	const p = payload && typeof payload === "object" ? payload : {}
	return {
		object: p.object ?? "",
		model: p.model ?? "",
		licence: typeof p.licence === "string" ? p.licence : "",
		abc: typeof p.abc === "string" ? p.abc : "",
		spec: p.spec && typeof p.spec === "object" ? p.spec : null,
		frames: p.frames ?? null,
		sample_rate: p.sample_rate ?? null,
		channels: p.channels ?? null,
		audio_seconds: p.audio_seconds ?? null,
		timing: p.timing && typeof p.timing === "object" ? { ...p.timing } : null,
	}
}

/**
 * The timing block as rows the page prints: each stage's own seconds, with
 * the token counts the two model stages spent them on. A stage the block has
 * not got is left out, not zeroed.
 */
export function timing_facts(timing) {
	if (!timing || typeof timing !== "object") return []
	const out = []
	const push = (label, key, extra) => {
		const n = Number(timing[key])
		if (!Number.isFinite(n)) return
		const count = extra ? Number(timing[extra.key]) : NaN
		out.push({
			label,
			value:
				`${n.toFixed(2)} s` +
				(Number.isFinite(count) && count > 0 ? ` · ${count} ${extra.unit}` : ""),
		})
	}
	push("score", "abc_seconds", { key: "abc_tokens", unit: "tokens" })
	push("sing", "semantic_seconds", { key: "semantic_tokens", unit: "tokens" })
	push("flow", "nar_seconds")
	push("vae", "vae_seconds")
	push("end to end", "e2e_seconds", { key: "output_tps", unit: "tokens/s" })
	return out
}

/** The stages the timing block says were cut short (a cap was hit), by name. */
export function truncated_stages(timing) {
	if (!timing || typeof timing !== "object") return []
	const out = []
	if (timing.truncated_abc) out.push("score")
	if (timing.truncated_semantic) out.push("sing")
	return out
}

/**
 * The lyrics split into the reference's marker blocks: a marker on its own
 * line opens a block, and every non-blank line after it is that block's sung
 * words until the next marker. A line that is not one of `LYRIC_MARKERS` is
 * just words — the reference's section vocabulary is not a parser's, it is
 * what the model reads — and words before the first marker are their own
 * unnamed block. Blank lines separate blocks, so they are not carried.
 */
export function sections_of(text) {
	const out = []
	let cur = { marker: "", lines: [] }
	for (const raw of String(text ?? "").split(/\r?\n/)) {
		const line = raw.trim()
		const marker = LYRIC_MARKERS.find((m) => m.toLowerCase() === line.toLowerCase())
		if (marker) {
			if (cur.marker || cur.lines.length) out.push(cur)
			cur = { marker, lines: [] }
		} else if (line) cur.lines.push(raw)
	}
	if (cur.marker || cur.lines.length) out.push(cur)
	return out
}
