#!/usr/bin/env node
/**
 * The pixels lane's corpus — records for the kurji room, landed the way a
 * person lands them.
 *
 * Lane 3's points are about a *room with something in it*: the words strip's
 * two sides, the bar's bucket distribution, its cut and its two families of
 * marks (`docs/room.md` §4). An empty box draws every one of those as an
 * honest zero — `0 of 0`, a blank axis — and proves nothing. So the shoot
 * seeds first: `shoot.mjs` calls `seed()`, or a person runs this file:
 *
 *   node web/e2e/pixels/seed.mjs --base http://chunk.localhost:8123 \
 *        --user alice --pass alice-pass-1
 *
 * **How the records land, and why this way.** Through kurji's own upload
 * door (`POST /kurji/kurji`, `slepau/kurji/src/ends.rs`'s `media_post`) with
 * a `Content-Disposition` filename — the door a browser's drop and dacru's
 * library both speak. It stamps the arrival `drop`, which is `on_the_counter`
 * (`slepau/kurji/src/db/mod.rs`), so the records appear in the Library the
 * browse checkpoint shoots. Nothing here writes a database, a spine or a
 * media folder: if the door refuses, there are no records, and the lane says
 * so instead of shooting an empty room. The bytes are generated in this file
 * (small deterministic PNGs, distinct by construction, so each is its own
 * record) rather than committed as fixtures: a lane whose corpus is code can
 * be read, and a binary blob in a repo cannot.
 *
 * **The corpus is built around one word** — `WORD`, `guitar` — because the
 * correlation row is about one word: the shoot types it into the ask. Some
 * names carry it (the librarian's literal family, score lifted to ≥ 0.6,
 * and the room's own local literal match), the rest are musically adjacent
 * or plainly unrelated, so the bar shows both families and a corpus wider
 * than the word.
 *
 * **The librarian rides kurji** (`docs/lanli.md`): the doors this file waits
 * on are kurji's own — `GET /kurji/librarian` where `/lanli/stats` was, and
 * `POST /kurji/members` — so the always-shipped trio
 * (`stack up --services auth,chunk,kurji`, what `shoot.mjs` asks for) carries
 * them. The bar is the whole point, and this file is where that is felt: it
 * waits for the librarian's sweep to judge and vectorise the corpus
 * (`/kurji/librarian`: `facts`, `vectors`, `last_sweep.when`), and refuses to
 * hand back a corpus whose word has no scored members — a shoot over that
 * would be a picture of nothing, which is exactly the failure this file
 * exists to end. The librarian needs no household model for any of it: its
 * built-in static rung (`smuni/src/embed.rs`, potion-base-8M) embeds every
 * sweep.
 */
import { crc32, deflateSync } from "node:zlib"

/** The word the shoot types into the ask, and the corpus is built around. */
export const WORD = "guitar"

/** Log in and hand back the `auth` cookie's value. One caller: the shoot. */
export async function login(base, user, pass) {
	const r = await fetch(`${base}/login`, {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify({ user, pass }),
	})
	const body = await r.text()
	if (!r.ok) throw new Error(`login ${user} at ${base}: ${r.status} ${body}`)
	const cookie = r.headers
		.getSetCookie()
		.map((c) => /^auth=([^;]+)/.exec(c))
		.find(Boolean)
	if (!cookie) throw new Error(`login ${user} set no auth cookie: ${body}`)
	return cookie[1]
}

// ── the images ──────────────────────────────────────────────────────────
// A PNG encoder small enough to read: IHDR, one IDAT of raw RGB scanlines,
// IEND. `zlib.crc32` is Node 22's own, so there is no table here and no
// dependency either way.

function png(width, height, px) {
	const stride = width * 3 + 1
	const raw = Buffer.alloc(stride * height)
	for (let y = 0; y < height; y++) {
		const row = y * stride
		raw[row] = 0 // filter: none
		for (let x = 0; x < width; x++) {
			const [r, g, b] = px(x, y)
			raw[row + 1 + x * 3] = r
			raw[row + 2 + x * 3] = g
			raw[row + 3 + x * 3] = b
		}
	}
	const chunk = (type, data) => {
		const body = Buffer.concat([Buffer.from(type, "latin1"), data])
		const len = Buffer.alloc(4)
		len.writeUInt32BE(data.length)
		const crc = Buffer.alloc(4)
		crc.writeUInt32BE(crc32(body) >>> 0)
		return Buffer.concat([len, body, crc])
	}
	const ihdr = Buffer.alloc(13)
	ihdr.writeUInt32BE(width, 0)
	ihdr.writeUInt32BE(height, 4)
	ihdr[8] = 8 // bit depth
	ihdr[9] = 2 // truecolour
	return Buffer.concat([
		Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
		chunk("IHDR", ihdr),
		chunk("IDAT", deflateSync(raw, { level: 9 })),
		chunk("IEND", Buffer.alloc(0)),
	])
}

/** HSL (h in degrees, s/l in percent) as 8-bit RGB — the painters' only need. */
function hsl(h, s, l) {
	const a = (s / 100) * Math.min(l / 100, 1 - l / 100)
	const f = (n) => {
		const k = (n + h / 30) % 12
		return Math.round(255 * (l / 100 - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))))
	}
	return [f(0), f(8), f(4)]
}

const W = 480
const H = 300
/** Diagonal wash, two hues. */
const wash = (h0, h1) => (x, y) => hsl(h0 + ((h1 - h0) * (x / W + y / H)) / 2, 52, 20 + 50 * (y / H))
/** Concentric bands from the middle. */
const rings = (hue) => (x, y) => {
	const d = Math.hypot(x - W / 2, y - H / 2) / (W / 2)
	return hsl(hue + 45 * d, 58, 22 + 52 * (d % 0.5))
}
/** A grid, the old chart look. */
const grid = (hue) => (x, y) => hsl(hue + (((x / 40) | 0) + ((y / 40) | 0)) % 2 * 20, 40, 28 + 40 * ((x / W + y / H) / 2))
/** Big soft dots on a dark ground. */
const dots = (hue) => (x, y) => {
	const gx = ((x / 60) | 0) * 60 + 30
	const gy = ((y / 60) | 0) * 60 + 30
	return Math.hypot(x - gx, y - gy) < 22 ? hsl(hue, 60, 62) : hsl(hue, 30, 14)
}

// ── the corpus ──────────────────────────────────────────────────────────
// Names, not contents, are what the librarian's sample reads (`pass.rs`'s
// recipe: the name, its folder, captions, labels and what people told it),
// so the six literal names are the lifted family and the three musical
// neighbours are the pure cosines the bar draws beside them.

const md = (title, body) => Buffer.from(`# ${title}\n\n${body}\n`, "utf8")
const txt = (body) => Buffer.from(body + "\n", "utf8")

const CORPUS = [
	{ name: "guitar-lesson-01.png", bytes: () => png(W, H, wash(18, 214)) },
	{ name: "guitar-chord-chart.png", bytes: () => png(W, H, grid(28)) },
	{ name: "guitar-setup-desk.png", bytes: () => png(W, H, rings(200)) },
	{ name: "guitar-on-the-train.png", bytes: () => png(W, H, wash(320, 40)) },
	{ name: "guitar-leaning-on-the-amp.png", bytes: () => png(W, H, dots(120)) },
	{ name: "guitar-night-practice.png", bytes: () => png(W, H, wash(240, 300)) },
	{ name: "amp-settings-notebook.md", bytes: () => md("amp settings", "clean channel: bass 5, mid 6, treble 6. the room is small.") },
	{ name: "pedalboard-wiring.png", bytes: () => png(W, H, grid(280)) },
	{ name: "rehearsal-room-sunday.png", bytes: () => png(W, H, rings(150)) },
	{ name: "tax-receipts-2025.md", bytes: () => md("receipts 2025", "the accountant wants them in one folder, by quarter.") },
	{ name: "sourdough-recipe.txt", bytes: () => txt("500g flour, 350g water, 100g starter, 10g salt. fold four times.") },
	{ name: "bike-route-map.png", bytes: () => png(W, H, dots(210)) },
]

/**
 * A small deterministic PNG, for a lane that attaches a picture through a
 * browser's own file picker (the tavla walks, `tavla.mjs`). Kept here because
 * the encoder is here: one picture-maker in the lane, not two.
 */
export function sample_png(w = 96, h = 64) {
	return png(w, h, dots(200))
}

/**
 * **A message's worth of pictures** — `n` PNGs, one per width, so no two are
 * the same bytes. The box keys a record by the hash of its content
 * (`slepau/kurji/src/ends.rs::media_post`, `id_for_hash`), so ten copies of
 * one PNG would join one record and draw one tile: the ten-picture band the
 * pixels lane needs (`tavla.mjs`, the `tavla-chat` walk) would be a picture of
 * a message that never held ten. The width is the whole trick; the lane that
 * writes them gives them their own names, because the stage's bar names the
 * record on screen and that name is the checkpoint's number.
 */
export function many_pngs(n = 10) {
	return Array.from({ length: n }, (_, i) => sample_png(96 + i * 8, 64))
}

const mime_of = (name) =>
	name.endsWith(".png")
		? "image/png"
		: name.endsWith(".gif")
			? "image/gif"
			: name.endsWith(".mp4")
				? "video/mp4"
				: name.endsWith(".pdf")
					? "application/pdf"
					: name.endsWith(".wav")
						? "audio/wav"
						: name.endsWith(".flac")
							? "audio/flac"
							: name.endsWith(".mp3")
								? "audio/mpeg"
								: name.endsWith(".md")
									? "text/markdown"
									: "text/plain"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** One logged-in JSON call; a non-2xx is the error, with the door's words.
 *  Exported because the listening's own walk (`rilti.mjs`) reads the same
 *  doors the app does — one helper in the lane, not two. */
export async function json_at(base, token, path, { method = "GET", body } = {}) {
	const r = await fetch(`${base}${path}`, {
		method,
		headers: {
			cookie: `auth=${token}`,
			...(body !== undefined ? { "content-type": "application/json" } : {}),
		},
		...(body !== undefined ? { body: JSON.stringify(body) } : {}),
	})
	const text = await r.text()
	if (!r.ok) throw new Error(`${method} ${path}: ${r.status} ${text.slice(0, 300)}`)
	return text ? JSON.parse(text) : null
}

/**
 * One file through kurji's own upload door. Exported because the chat's media
 * corpus (`tavla.mjs`) lands the same way this file's does — a gif and a wav
 * arrive exactly as a png does, and two upload doors in one lane would be one
 * too many.
 *
 * `taken` (unix seconds) is the door's own `X-Taken` header — how a maker says
 * "I know the moment, nothing in these bytes or this name does"
 * (`slepau/tavla/src/tools/kurji.rs::keep`, `slepau/kurji/src/ends.rs`).
 * Absent is the plain door a person's drop takes, and what this corpus lands.
 *
 * `ip` is the one header a person's browser never sends and the box always
 * does: `x-real-ip`, because the chain is local and tavla speaks for itself.
 * The arrival walk passes it so the call it lands is `keep`'s own, header for
 * header (`--flow kurji-arrival`).
 */
export async function upload(base, token, name, bytes, { taken, ip } = {}) {
	const r = await fetch(`${base}/kurji/kurji`, {
		method: "POST",
		headers: {
			cookie: `auth=${token}`,
			"content-type": mime_of(name),
			// The record's own name — the door's `filename_from_disposition`
			// reads it, and the librarian's recipe embeds it.
			"content-disposition": `attachment; filename="${name}"`,
			...(taken != null ? { "x-taken": String(taken) } : {}),
			...(ip != null ? { "x-real-ip": ip } : {}),
		},
		body: bytes,
	})
	const text = await r.text()
	if (!r.ok) throw new Error(`upload ${name}: ${r.status} ${text.slice(0, 300)}`)
	const media = JSON.parse(text)
	if (!media?.id) throw new Error(`upload ${name}: no id came back: ${text.slice(0, 300)}`)
	return media
}

/**
 * Wait until the librarian has judged every landed record and written its
 * vector — the bar's ground. `facts` is what it read off kurji, `vectors`
 * what the built-in rung embedded; `last_sweep.when` must be *after* the
 * uploads, or a stale earlier sweep could satisfy the counts.
 */
async function wait_for_sweep(base, token, since, records, log, timeout = 60_000) {
	const until = Date.now() + timeout
	let stats = null
	for (;;) {
		stats = await json_at(base, token, "/kurji/librarian").catch((e) => {
			throw new Error(
				`the stack has no working librarian (${e.message}). ` +
					`Raise it with: stack up --services auth,chunk,kurji`
			)
		})
		const swept = (stats?.last_sweep?.when ?? 0) >= since
		if (stats?.facts >= records && stats?.vectors >= records && swept) return stats
		if (Date.now() > until)
			throw new Error(
				`the librarian didn't settle in ${timeout}ms: facts ${stats?.facts}, ` +
					`vectors ${stats?.vectors}, last_sweep ${stats?.last_sweep?.when} (uploads at ${since})`
			)
		await sleep(500)
	}
}

/**
 * Land the corpus, wait for the sweep, and answer what the seed saw — the
 * numbers `shoot.mjs` puts in `measurements.json` as `corpus`, so a run's
 * pictures can be read beside the box they were shot on.
 *
 * Refuses, rather than answering, when the word has no scored members: the
 * checkpoints after that would render an honest empty bar and prove nothing.
 */
export async function seed({ base, token, word = WORD, log = console.log }) {
	const since = Math.floor(Date.now() / 1000)
	const landed = []
	for (const f of CORPUS) {
		const media = await upload(base, token, f.name, f.bytes())
		landed.push({ name: f.name, id: media.id })
	}
	log(`[seed] ${landed.length} records landed through /kurji/kurji (arrival drop)…`)

	const stats = await wait_for_sweep(base, token, since, landed.length, log)
	log(
		`[seed] the librarian swept: facts ${stats.facts}, vectors ${stats.vectors}, ` +
			`judgments ${stats.judgments}, sweep ${stats.last_sweep?.ms ?? "?"}ms`
	)

	// The bar's own question, at the door the island asks it of: every
	// positive cosine for the word, literal lifts included. Asked until two
	// answers agree — a set that is still moving is not ground to shoot from,
	// and the run that first showed this asked once and read 10 where the
	// island's later ask found 11.
	const ask = () =>
		json_at(base, token, "/kurji/members", {
			method: "POST",
			body: {
				filters: [{ near: { seed: { type: "word", value: word }, threshold: 0 } }],
			},
		}).then((answer) => answer?.sets?.[0] ?? [])
	let set = []
	let was = null
	const until = Date.now() + 30_000
	for (;;) {
		set = await ask()
		const now = set.map(([id, s]) => `${id}:${s}`).join(" ")
		if (set.length && now === was) break
		if (Date.now() > until) break
		was = now
		await sleep(750)
	}
	if (!set.length)
		throw new Error(
			`the librarian scored nothing for '${word}' — the corpus landed but the bar ` +
				`would be 0 of 0; refusing to shoot a picture that proves nothing`
		)
	const scores = set.map(([, s]) => s).sort((a, b) => b - a)
	log(
		`[seed] '${word}': ${set.length} scored members over ${stats.facts} records — ` +
			`scores ${scores.slice(0, 6).map((s) => s.toFixed(3)).join(", ")}` +
			(scores.length > 6 ? ", …" : "") +
			` (${scores.filter((s) => s < 0.6).length} below the literal floor)`
	)
	return {
		word,
		records: landed.length,
		names: landed.map((l) => l.name),
		facts: stats.facts,
		vectors: stats.vectors,
		judgments: stats.judgments,
		swept: stats.last_sweep?.when ?? null,
		scored: set.length,
		scores: scores.map((s) => Math.round(s * 1000) / 1000),
	}
}

// ── by hand ─────────────────────────────────────────────────────────────
// `node web/e2e/pixels/seed.mjs --base http://chunk.localhost:8123 --user …`

if (import.meta.url === `file://${process.argv[1]}`) {
	const args = {}
	for (let i = 2; i < process.argv.length; i += 2) {
		const key = process.argv[i].replace(/^--/, "").replace(/-/g, "_")
		args[key] = process.argv[i + 1]
	}
	const base = args.base ?? "http://chunk.localhost:8123"
	const user = args.user ?? "alice"
	const pass = args.pass ?? "alice-pass-1"
	const token = await login(base, user, pass)
	const summary = await seed({ base, token })
	console.log(JSON.stringify(summary, null, "\t"))
}
