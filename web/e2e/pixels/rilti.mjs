/**
 * Pixels: **the listening, end to end** — the album shelf, the play, the skip,
 * the album played out, what's next and a playlist — for `shoot.mjs`.
 *
 *   node web/e2e/pixels/shoot.mjs --flow rilti-albums
 *
 * `docs/rilti.md` §"What done means for the owner's own library" says the
 * first end-to-end pass is judged on one real import and on the pixel lane.
 * This is the pixel half of that judgement, on a **seeded** corpus: nothing
 * here touches the owner's dev node, and the corpus is generated rather than
 * committed (a lane whose corpus is code can be read, a binary blob cannot).
 *
 * **The corpus is two albums of tagged FLACs**, landed through kurji's own
 * upload door with a `Content-Disposition` filename (`seed.mjs`'s `upload`,
 * the door a browser's drop takes). The tags are the *file's own* metadata —
 * kurji's probe (`slepau/kurji/src/db/probe.rs`, ffprobe) reads `title`,
 * `artist` and `album` off the container — so the shelf groups what the file
 * says, never what this file says about it. `ffmpeg` (at `/usr/bin/ffmpeg`)
 * writes each one: a two-second tone, mono, 8 kHz, ~13 kB, filenames in the
 * owner's shape (`01. …flac`).
 *
 * **Two albums by one artist, nine tracks and five.** One album proves
 * nothing about grouping and nothing about order; one *artist* proves the
 * grouping key is the pair — the red proof this walk was built with is
 * `group by artist only`, which folds the two into one album of fourteen and
 * fails the first checkpoint by name.
 *
 * The shelf's own order is `(artist, album)` and its tracks are the
 * filename's (`slepau/rilti/src/shelf.rs`), so the walk computes both from
 * the seed and asserts the screen and `/rilti/shelf` agree with it.
 *
 * ── The checkpoints, per size (`--sizes 1600x1000,390x844`) ─────────────
 *
 *   albums    exactly two album cards, in the shelf's `(artist, album)` order,
 *             each with its own track count and its own album tag; the shelf
 *             door's tracks for the first album are the seeded ids of
 *             `01.` … `09.` in filename order, and no two are one album
 *   playing   a tap on the album starts it: the shell's one element
 *             (`[data-sound]`, `web/common/stores/sound`) is unpaused with a
 *             moving `currentTime`, the store's `playing` is true in the app's
 *             own bar (`data-playing`), and the queue is on track 1 of 9
 *   skip      ⏭ lands track 2 **and** the first track's play fact says
 *             `ended: "skip"`, read back from `GET /rilti/history` with this
 *             walk's own session (the same author the app wrote it as)
 *   through   stepped to the last track and let to end: the queue is done
 *             (the bar is gone, the element paused), and the history holds
 *             one fact per track in filename order with the last `done` —
 *             read back from `GET /rilti/history` with this walk's own session,
 *             sliced from the album's first track so an earlier size's
 *             listening (a stop still in flight when the page loaded) cannot
 *             be mistaken for this one's
 *   next      the Play screen's rail: every pick carries the ranker's own
 *             sentence — each one exactly the sentence the box answered the
 *             page's own ask with (read off the browser's request log) — and a
 *             tap on the pick queues that album
 *   playlist  ＋ playlist on the album renders its nine tracks in filename
 *             order; a ↓ reorder is the new order in `GET /rilti/playlists`
 *             *and* in the DOM after a real `location.reload()`; a tap on the
 *             name plays the reordered list
 *
 * Every checkpoint also shoots `doc scrollWidth vs clientWidth` (no
 * horizontal overflow at either size). Failures are collected and thrown at
 * the end of the size's walk, so a red run still has its pictures and its
 * `measurements.json` (`measurements.evidence`, one entry per checkpoint per
 * size: the numbers a picture cannot carry).
 *
 * **What a seeded stack cannot show**, said once: real FLAC probe metadata
 * from a 24-bit hi-res library (the codec family and its duration are real
 * here, the bit depth and sample rate are a generated tone's), 46 files and
 * two albums at that scale (14 is the same shape, not the same size), and
 * cover art (`probe.has_cover` is false for every seeded file, so both covers
 * are the app's ♪ blank — the owner's library has pictures, and the shelf's
 * `cover` field is proved only by the unit tests and by nothing on screen).
 */
import { spawnSync } from "node:child_process"
import { mkdirSync, readFileSync, rmSync } from "node:fs"
import { join } from "node:path"
import { brotliDecompressSync } from "node:zlib"
import { json_at, upload } from "./seed.mjs"

/** The flows this module drives; `shoot.mjs` dispatches on the name. */
export const RILTI_FLOWS = ["rilti-albums"]

/** The app's own route: the shell island's prefix (`island_prefix("rilti")`). */
const APP = "/app/rilti"

/** The one program this walk generates its corpus with. Named, not searched
 *  for: a lane that silently found no ffmpeg would seed no tags, and the
 *  shelf would then prove `Unknown artist` twice. */
const FFMPEG = "/usr/bin/ffmpeg"

/**
 * The elements the checkpoints' numbers are about, by the app's own classes
 * (`web/apps/rilti/Index.svelte`). One list serves every checkpoint; an
 * absent selector is skipped, so the play-rail's `.why` is simply not
 * measured on the Albums tab and vice versa.
 */
export const RILTI_NAMED = [
	".rilti",
	".rilti header h1",
	".rilti header p",
	".rilti .tabs",
	".rilti .tabs .lens.active",
	// the shelf: a card's own cover, name, artist, count (Albums) and why (Play)
	".rilti .shelf",
	".rilti .shelf li",
	".rilti .shelf li .cover",
	".rilti .shelf li .cover img",
	".rilti .shelf li .cover .blank",
	".rilti .shelf li .name",
	".rilti .shelf li .by",
	".rilti .shelf li .count",
	".rilti .shelf li .why",
	".rilti .shelf li .keep",
	// the now bar: what is on, where the hand is, and the three transports
	".now",
	".now .what strong",
	".now .at",
	".now .acts",
	// the playlists: one list, its head, and every track row
	".rilti .lists",
	".rilti .lists > li",
	".rilti .lists .head .name",
	".rilti .lists .tracks li",
	".rilti .lists .tracks li .title",
	".rilti .lists .tracks li .moves",
]

/**
 * The corpus: one artist, two albums, fourteen tracks.
 *
 * `Night Ferry` sorts before `Paper Sun`, so the shelf's own `(artist, album)`
 * order is the order written here — and the twenty-two-and-five counts are
 * different on purpose: two albums of the same size could be one album drawn
 * twice and the picture would still look right.
 */
export const ARTIST = "Mira Vane"
export const ALBUMS = [
	{
		album: "Night Ferry",
		tracks: [
			"Windward",
			"Slack Tide",
			"Bell Buoy",
			"Charthouse",
			"Salt Marsh",
			"Two Lanterns",
			"Harbour Light",
			"Grey Fathom",
			"Landfall",
		],
	},
	{
		album: "Paper Sun",
		tracks: ["Tin Roof", "Long Shadow", "Dry Well", "First Rain", "Dust"],
	},
]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** A wait whose failure says what the page was saying — a flow that did not
 *  reach its state is otherwise a bare "false" and a stack of frames. */
async function wait_for(page, expression, what, timeout = 30000) {
	try {
		return await page.waitFor(expression, what, timeout)
	} catch (e) {
		const seen = await page.eval(`document.body.innerText.slice(0, 700)`).catch(() => "(no body)")
		throw new Error(`${e.message}\n--- what the page said:\n${seen}`)
	}
}

// ── the corpus: real FLACs, tagged by ffmpeg ────────────────────────────

/** The filename a track wears — the owner's shape (`01. Windward.flac`), the
 *  name kurji stamps on the record and the string the shelf orders by. */
const filename_of = (index, title) => `${String(index + 1).padStart(2, "0")}. ${title}.flac`

/**
 * One tagged FLAC: two seconds of a quiet tone, 8 kHz mono, so a walk can let
 * the album play *out* without waiting minutes. The tags are the point — the
 * container carries `artist`, `album` and `title`, which is all kurji's probe
 * reads (`probe.rs`'s `track(name)`), and no picture, so `has_cover` is false
 * and the album's cover is honestly `null`.
 *
 * A dashed-over sine per track (a different frequency each) keeps every file's
 * bytes its own: kurji keys a record by the hash of its content
 * (`ends::media_post`, `id_for_hash`), and fourteen copies of one blob would
 * land as one record and draw one card.
 */
function flac_of({ dir, index, title, album, freq }) {
	const name = filename_of(index, title)
	const out = join(dir, name)
	const r = spawnSync(
		FFMPEG,
		[
			"-hide_banner",
			"-loglevel",
			"error",
			"-y",
			"-f",
			"lavfi",
			"-i",
			`sine=frequency=${freq}:duration=2:sample_rate=8000`,
			"-ac",
			"1",
			"-c:a",
			"flac",
			"-compression_level",
			"12",
			"-metadata",
			`artist=${ARTIST}`,
			"-metadata",
			`album=${album}`,
			"-metadata",
			`title=${title}`,
			out,
		],
		{ encoding: "utf8" }
	)
	if (r.status !== 0)
		throw new Error(
			`ffmpeg wrote no FLAC for ${name} (status ${r.status}): ${(r.stderr ?? "").trim().slice(0, 300)}`
		)
	return { name, bytes: readFileSync(out) }
}

// ── the box's own listing door, from Node ───────────────────────────────

/**
 * **The one listing door, asked the way the app asks it.**
 *
 * The Albums tab reads the audio rows off kurji's socket (`web/apps/rilti/
 * shelf.js`: `views/{id}/paged`, `kind: "audio"`), and a walk that asserted
 * the shelf from rows it invented would prove nothing about the box. So this
 * is a socket client — Node 22's own `WebSocket`, the lane's cookie in the
 * upgrade, no dependency added — speaking the same two asks and parsing the
 * same JSON answers the app's `SocketDB` does (`{id, type, value}`, `value` a
 * JSON string).
 */
function socket(base, token, timeout = 15000) {
	const url = new URL(base)
	const where = `${url.protocol === "https:" ? "wss" : "ws"}://${url.host}/kurji/stream`
	const ws = new WebSocket(where, { headers: { cookie: `auth=${token}` } })
	ws.binaryType = "arraybuffer"
	const waiters = []
	let next_id = 1
	ws.onmessage = (ev) => {
		let text
		try {
			text =
				typeof ev.data === "string"
					? ev.data
					: brotliDecompressSync(Buffer.from(ev.data)).toString("utf8")
		} catch {
			return
		}
		let m
		try {
			m = JSON.parse(text)
		} catch {
			return
		}
		for (const w of [...waiters]) {
			if (!w.pred(m)) continue
			waiters.splice(waiters.indexOf(w), 1)
			clearTimeout(w.timer)
			w.resolve(m)
		}
	}
	const opened = new Promise((resolve, reject) => {
		ws.onopen = () => resolve()
		ws.onerror = () => reject(new Error(`kurji's socket refused the ask (${where})`))
	})
	return {
		async ask(resource, value) {
			await opened
			const id = next_id++
			const got = new Promise((resolve, reject) => {
				const timer = setTimeout(
					() => reject(new Error(`no answer for '${resource}' in ${timeout}ms`)),
					timeout
				)
				waiters.push({ pred: (m) => m.id === id, resolve, timer })
			})
			ws.send(JSON.stringify({ id, resource, ...(value === undefined ? {} : { value }) }))
			const r = await got
			if (r.type === "Err") throw new Error(`'${resource}': ${r.value}`)
			return typeof r.value === "string" ? JSON.parse(r.value) : r.value
		},
		close() {
			try {
				ws.close()
			} catch {
				/* already gone */
			}
		},
	}
}

/**
 * Every audio row the box lists, paged by cursor — `shelf.js`'s `rows_of`,
 * with `complete: false` still the honesty line it is on screen.
 */
async function audio_rows(base, token) {
	const s = socket(base, token)
	try {
		const views = await s.ask("views")
		const home = (Array.isArray(views) ? views : []).find((v) => v.root)
		if (!home) throw new Error("the box answered no home view")
		const rows = []
		let cursor
		for (;;) {
			const query = { kind: "audio", limit: 100, ...(cursor ? { cursor } : {}) }
			const page = await s.ask(`views/${home.id}/paged`, JSON.stringify(query))
			if (page?.complete === false)
				throw new Error(`the listing stopped early: ${page.reason ?? "no reason given"}`)
			const data = Array.isArray(page?.data) ? page.data : []
			rows.push(...data)
			if (data.length < (page?.query?.limit ?? 100)) break
			cursor = { after: data[data.length - 1].id }
		}
		return rows
	} finally {
		s.close()
	}
}

/**
 * Land the two albums through kurji's real upload door, wait for the box's
 * own probe to read each file's tags, and answer what the seed saw — the
 * numbers `shoot.mjs` keeps as `measurements.corpus`.
 *
 * Refuses the dev lane (`:8000`) by port: the owner's node holds his own
 * plays, playlists and history, and this walk writes four kinds of fact. A
 * seeded corpus is a corpus on a box this lane raised.
 */
export async function rilti_seed({ base, token, dir, log = console.log }) {
	const port = new URL(base).port
	if (port === "8000")
		throw new Error(
			`refusing to seed ${base}: :8000 is the owner's dev node, and this walk writes tracks, ` +
				`plays and playlists. Raise the lane's own stack (no --base) instead.`
		)
	rmSync(dir, { recursive: true, force: true })
	mkdirSync(dir, { recursive: true })

	const started = Date.now()
	const landed = []
	let n = 0
	for (const album of ALBUMS) {
		for (const [index, title] of album.tracks.entries()) {
			const { name, bytes } = flac_of({ dir, index, title, album: album.album, freq: 240 + 20 * n++ })
			const media = await upload(base, token, name, bytes)
			landed.push({ album: album.album, index, name, title, id: media.id, bytes: bytes.length })
		}
	}
	const total = landed.reduce((s, l) => s + l.bytes, 0)
	log(
		`[rilti] ${landed.length} tagged FLACs (${Math.round(total / 1024)} kB, ffmpeg) landed ` +
			`through kurji's upload door`
	)

	// **The tags are the file's, and the box is the one that read them.** The
	// shelf groups `meta.probe`; a record that landed but was not probed yet has
	// no album to join, so this waits for fourteen probes rather than for a
	// sleep long enough to feel safe. A tag that disagrees with what ffmpeg was
	// told is a failure here, not a confusing picture later.
	const ids = new Set(landed.map((l) => l.id))
	const want = new Map(landed.map((l) => [l.id, l]))
	const until = Date.now() + 120_000
	let probed = []
	for (;;) {
		const rows = (await audio_rows(base, token)).filter((r) => ids.has(r.id))
		probed = rows.filter((r) => {
			const p = r.meta?.probe
			const w = want.get(r.id)
			return (
				w &&
				p?.artist === ARTIST &&
				p?.album === w.album &&
				p?.title === w.title &&
				!(p?.has_cover ?? false)
			)
		})
		if (probed.length === landed.length) break
		if (Date.now() > until) {
			const got = []
			for (const r of rows) got.push(`${r.name} → ${JSON.stringify(r.meta?.probe ?? null)}`)
			throw new Error(
				`the box probed ${probed.length} of ${landed.length} seeded FLACs in 120 s; ` +
					`it read: ${got.slice(0, 4).join("; ")}`
			)
		}
		await sleep(500)
	}
	log(
		`[rilti] the probe read every tag (${probed.length} records: artist “${ARTIST}”, ` +
			`albums ${ALBUMS.map((a) => `“${a.album}”×${a.tracks.length}`).join(", ")}) in ` +
			`${Date.now() - started} ms`
	)

	return {
		artist: ARTIST,
		bytes: total,
		probed: probed.length,
		waited_ms: Date.now() - started,
		albums: ALBUMS.map((a) => ({
			title: a.album,
			tracks: a.tracks.map((title, index) => {
				const l = landed.find((x) => x.album === a.album && x.index === index)
				return { index, name: l.name, title, id: l.id }
			}),
		})),
	}
}

// ── the app's own shapes, as expressions ────────────────────────────────

/** One tab, by the word it wears. */
const lens = (name) =>
	`[...document.querySelectorAll(".rilti .tabs .lens")].find((t) => (t.textContent || "").trim() === ${JSON.stringify(name)})`

/** One album card, by its album tag. */
const card_of = (title) =>
	`[...document.querySelectorAll(".rilti .shelf li")].find((li) => (li.querySelector(".name")?.textContent || "").trim() === ${JSON.stringify(title)})`

/** One playlist, by its name — the fold answers newest first, so the first
 *  row with the name is the newest list of that name. */
const list_of = (name) =>
	`[...document.querySelectorAll(".rilti .lists > li")].find((li) => (li.querySelector(".head .name")?.textContent || "").trim() === ${JSON.stringify(name)})`

/** The now bar's transport, by the label it gives a screen reader. */
const act = (label) =>
	`document.querySelector('.now .acts button[aria-label=${JSON.stringify(label)}]')`

/**
 * Everything the bar and the shell's one element say, in one ask: the store's
 * `playing` (the app draws it), the queue's own numbers (the app's hooks) and
 * the element's clock (the store's element, `[data-sound]` — a `<video>` in
 * the roost, `sound.js`'s `roost()`).
 */
const QUEUE = `(() => {
	const now = document.querySelector(".now")
	const el = document.querySelector("[data-sound]")
	return {
		now: !!now,
		playing: now ? now.dataset.playing : null,
		track: now ? now.dataset.track : null,
		index: now ? Number(now.dataset.index) : null,
		tracks: now ? Number(now.dataset.tracks) : null,
		album: now ? now.dataset.album : null,
		title: now ? (now.querySelector(".what strong")?.textContent || "").trim() : null,
		at: now ? (now.querySelector(".at")?.textContent || "").trim() : null,
		element: el && {
			src: el.currentSrc || el.getAttribute("src") || "",
			paused: el.paused,
			time: el.currentTime,
			duration: el.duration,
			ready: el.readyState,
			error: el.error ? el.error.code : null,
		},
	}
})()`

/** The album cards as drawn: name, artist, the count it says, and whether it
 *  drew a picture or the ♪ blank. */
const CARDS = `[...document.querySelectorAll(".rilti .shelf li")].map((li) => ({
	name: (li.querySelector(".name")?.textContent || "").trim(),
	by: (li.querySelector(".by")?.textContent || "").trim(),
	count: (li.querySelector(".count")?.textContent || "").trim(),
	why: (li.querySelector(".why")?.textContent || "").trim(),
	picture: !!li.querySelector(".cover img"),
	blank: !!li.querySelector(".cover .blank"),
	keep: !!li.querySelector(".keep"),
}))`

/** A list's track titles, in the order the tab draws them. */
const LIST_TRACKS = (name) => `(() => {
	const li = ${list_of(name)}
	return li ? [...li.querySelectorAll(".tracks li .title")].map((t) => (t.textContent || "").trim()) : null
})()`

// ── the walk ────────────────────────────────────────────────────────────

/**
 * Drive `rilti-albums` for one size. `ctx` is `shoot.mjs`'s own: the stack's
 * base, the lane's login token (the history and the playlist fold are read with
 * the same session the app writes them as), the seeded corpus, and the sink
 * the checkpoint's numbers go to.
 *
 * Every assertion's failure is collected, never thrown on the spot: the walk
 * keeps shooting, and the size's line throws at the end with every reason.
 */
export async function drive_rilti(flow, page, size, shoot, ctx = {}) {
	if (flow !== "rilti-albums") throw new Error(`no listening walk named ${flow}`)
	const { base, token, corpus } = ctx
	const evidence = ctx.evidence ?? (() => {})
	if (!base || !token) throw new Error("rilti-albums needs the stack's base and the lane's token")
	const night = corpus?.albums?.[0]
	const paper = corpus?.albums?.[1]
	if (!night || !paper || !Array.isArray(night.tracks) || !Array.isArray(paper.tracks))
		throw new Error("rilti-albums needs its seeded corpus — shoot.mjs seeds it")

	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}
	/** One checkpoint's numbers, under the name and size they belong to: a
	 *  size's walk is its own, and the second size's numbers never overwrite
	 *  the first's. */
	const keep = (checkpoint, numbers) => evidence(`${checkpoint}-${size.name}`, numbers)
	/** Overflow is the lane's plainest fact, shot at every checkpoint. */
	const no_overflow = (checkpoint, m) =>
		add(
			`${checkpoint}: no_overflow`,
			m.doc.overflowX <= 1,
			`documentElement scrollWidth ${m.doc.scrollW} vs clientWidth ${m.doc.clientW} ` +
				`(overflow ${m.doc.overflowX})`
		)

	// The seeded albums' own order: the shelf's `(artist, album)` key sorts
	// albums by artist and then by title (`shelf.rs`'s `BTreeMap`), so the walk
	// computes the order it expects rather than reading it off the screen. One
	// artist, so the title is the whole of it — and the sort is spelled with
	// both legs anyway, because the shelf's key is the pair.
	const seeded = [night, paper]
	const order_key = (album) => `${ARTIST}\u0000${album.title}`
	const in_shelf_order = [...seeded].sort((a, b) =>
		order_key(a) < order_key(b) ? -1 : order_key(a) > order_key(b) ? 1 : 0
	)
	const titles = in_shelf_order.map((a) => a.title)

	let rows_cache = null
	const seeded_rows = async () => {
		if (rows_cache) return rows_cache
		const ids = new Set(seeded.flatMap((a) => a.tracks.map((t) => t.id)))
		rows_cache = (await audio_rows(base, token)).filter((r) => ids.has(r.id))
		return rows_cache
	}

	// ── the history, as the box folds it for this walk's own session ──
	//
	// **The whole log, and this size's slice of it.** The box's history is every
	// play this session ever made — the other size's walk is in it, and so is
	// the last stop of the size before (a fact still in flight when this size's
	// page loaded can land after anything this walk has read). So the read is
	// anchored twice: `baseline` is where the fold stood before this size's
	// walk, and each assertion starts at its own first fact (the album's track
	// 1), never at a count.
	const history = () => json_at(base, token, "/rilti/history").then((h) => h?.plays ?? [])
	let baseline = 0
	const since = () => history().then((plays) => plays.slice(baseline))
	const wait_history = async (what, pred, timeout = 15000) => {
		const until = Date.now() + timeout
		let plays = []
		for (;;) {
			plays = await since()
			if (pred(plays)) return plays
			if (Date.now() > until) {
				throw new Error(
					`waited ${timeout}ms for ${what}; the history holds ${JSON.stringify(plays)}`
				)
			}
			await sleep(250)
		}
	}
	const wait_lists = async (what, pred, timeout = 15000) => {
		const until = Date.now() + timeout
		let lists = []
		for (;;) {
			lists = (await json_at(base, token, "/rilti/playlists"))?.playlists ?? []
			if (pred(lists)) return lists
			if (Date.now() > until)
				throw new Error(`waited ${timeout}ms for ${what}; the fold holds ${JSON.stringify(lists)}`)
			await sleep(250)
		}
	}

	// The app, from its own route, with the lane's cookie already set.
	await page.set_viewport(size)
	await page.goto(`${base}${APP}`)
	await wait_for(page, `!!document.querySelector(".rilti .tabs .lens")`, "the listening's own screen")
	await page.settle()

	// **The lane's session is the box's.** Every fact this walk asserts is read
	// back with this cookie, so a stack rebuilt under the run (two lanes share
	// one stack scratch, `shoot.mjs`'s header) would otherwise fail as six
	// mysteries. One door, one sentence.
	let standing = null
	const session = await history().then(
		(plays) => {
			standing = plays.length
			return null
		},
		(e) => e.message
	)
	if (session)
		throw new Error(
			`the lane's own session is not this box's (${session}) — the stack this run ` +
				`raised was probably rebuilt under it; re-run.`
		)
	baseline = standing

	// ── albums ────────────────────────────────────────────────────────
	try {
		await page.click_expr(lens("Albums"))
		await wait_for(
			page,
			`(document.querySelector(".rilti header h1")?.textContent || "").trim() === "Albums"`,
			"the Albums tab"
		)
		// **A gate, then an assertion.** The wait is only for a shelf to draw at
		// all; how many albums it drew is the walk's own claim, so a wrong
		// grouping fails with the cards it really drew and still gets its picture
		// (a wait for "two" would time out with nothing to shoot).
		await wait_for(page, `document.querySelectorAll(".rilti .shelf li").length >= 1`, "an album card")
		await page.settle()

		const cards = await page.eval(CARDS)
		const names = cards.map((c) => c.name)
		add(
			"albums: two albums",
			cards.length === 2,
			`the shelf draws ${cards.length} cards: ${JSON.stringify(names)}`
		)
		add(
			"albums: the shelf's order",
			JSON.stringify(names) === JSON.stringify(titles),
			`the cards are ${JSON.stringify(names)}, the shelf's (artist, album) order is ${JSON.stringify(titles)}`
		)
		add(
			"albums: one artist, two album tags",
			cards.every((c) => c.by === ARTIST),
			`the cards say ${JSON.stringify(cards.map((c) => c.by))}, the seed's artist is “${ARTIST}”`
		)
		add(
			"albums: each track count",
			JSON.stringify(cards.map((c) => c.count)) ===
				JSON.stringify(in_shelf_order.map((a) => `${a.tracks.length} tracks`)),
			`the counts are ${JSON.stringify(cards.map((c) => c.count))}, the seed's are ` +
				`${JSON.stringify(in_shelf_order.map((a) => `${a.tracks.length} tracks`))}`
		)
		add(
			"albums: a cover is honest",
			cards.every((c) => c.blank && !c.picture),
			`the cards draw ${JSON.stringify(cards.map((c) => (c.picture ? "a picture" : c.blank ? "the ♪ blank" : "nothing")))}; ` +
				`no seeded FLAC carries attached art`
		)

		// **The track list, as the box groups it.** The Albums tab draws counts,
		// not rows; the order the walk asserts is the shelf's own answer for the
		// same rows the app read off kurji's socket — and the Playlists tab draws
		// the same order as titles (the `playlist` checkpoint).
		const shelf = await json_at(base, token, "/rilti/shelf", {
			method: "POST",
			body: await seeded_rows(),
		})
		const by_title = new Map((shelf ?? []).map((a) => [a.title, a]))
		add(
			"albums: the door groups two albums",
			shelf.length === 2,
			`POST /rilti/shelf answered ${shelf.length} albums: ${JSON.stringify((shelf ?? []).map((a) => a.key))}`
		)
		add(
			"albums: the door's order is the shelf's",
			JSON.stringify((shelf ?? []).map((a) => a.title)) === JSON.stringify(titles),
			`the door answered ${JSON.stringify((shelf ?? []).map((a) => a.title))}, ` +
				`the (artist, album) order is ${JSON.stringify(titles)}`
		)
		for (const album of in_shelf_order) {
			const got = by_title.get(album.title)
			if (!got) {
				add("albums: the door's album", false, `no album “${album.title}” in the shelf's answer`)
				continue
			}
			add(
				`albums: “${album.title}” filename order`,
				JSON.stringify(got.tracks.map((t) => t.id)) === JSON.stringify(album.tracks.map((t) => t.id)),
				`the door's tracks are ${JSON.stringify(got.tracks.map((t) => t.title))}, ` +
					`the filenames say ${JSON.stringify(album.tracks.map((t) => t.title))}`
			)
			add(
				`albums: “${album.title}” carries its own tags`,
				got.artist === ARTIST && got.tracks.length === album.tracks.length && got.cover === null,
				`artist “${got.artist}”, ${got.tracks.length} tracks, cover ${JSON.stringify(got.cover)}`
			)
		}

		const m = await shoot("albums", size)
		no_overflow("albums", m)
		keep("albums", {
			tab: m.named[".rilti header h1"]?.text,
			active_lens: m.named[".rilti .tabs .lens.active"]?.text,
			cards,
			order: names,
			expected_order: titles,
			door: (shelf ?? []).map((a) => ({
				key: a.key,
				artist: a.artist,
				title: a.title,
				cover: a.cover,
				tracks: a.tracks.map((t) => t.title),
			})),
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("albums", false, e.message.split("\n")[0])
	}

	// ── playing ───────────────────────────────────────────────────────
	const first = night.tracks[0]
	const second = night.tracks[1]
	const last = night.tracks[night.tracks.length - 1]
	try {
		await page.click_expr(lens("Albums"))
		await wait_for(page, `!!${card_of(night.title)}`, `the “${night.title}” card`)
		await page.click_expr(`${card_of(night.title)}.querySelector(".open")`)
		await wait_for(page, `!!document.querySelector(".now")`, "the now bar")
		await wait_for(
			page,
			`document.querySelector(".now").dataset.track === ${JSON.stringify(first.id)}`,
			"the queue on track 1"
		)
		// The press is the gesture; the sound is the proof: the store's own
		// `play()` resolves in a tick and the metadata lands with it, so this is
		// a wait for a clock that moves, not for an event (`audio.mjs`'s
		// `transport_works` asks the same of the family player).
		await wait_for(
			page,
			`(() => { const el = document.querySelector("[data-sound]"); return !!el && !el.paused })()`,
			"the shell's element to play",
			10000
		)
		const started = await page.eval(QUEUE)
		await sleep(900)
		const moving = await page.eval(QUEUE)
		add(
			"playing: the store says playing",
			moving.playing === "true",
			`the bar's data-playing is “${moving.playing}” (the store's own $sound.playing)`
		)
		add(
			"playing: the element is unpaused and the clock moves",
			!!moving.element &&
				moving.element.paused === false &&
				moving.element.time > started.element.time &&
				moving.element.time > 0,
			`[data-sound] paused ${moving.element?.paused}, currentTime ${started.element?.time} → ` +
				`${moving.element?.time} of ${moving.element?.duration} (src ${moving.element?.src})`
		)
		add(
			"playing: the element holds this record",
			!!moving.element && moving.element.src.includes(`/kurji/kurji/${first.id}`),
			`the element's src is “${moving.element?.src}”, the track's id is ${first.id}`
		)
		add(
			"playing: the queue names track 1",
			moving.index === 1 && moving.tracks === night.tracks.length && moving.title === first.title,
			`the bar says “${moving.title}”, ${moving.index} / ${moving.tracks} (“${moving.at}”)`
		)
		add(
			"playing: no refusal",
			moving.element?.error == null,
			`the element carries error ${moving.element?.error}`
		)
		const m = await shoot("playing", size)
		no_overflow("playing", m)
		keep("playing", {
			bar: { title: moving.title, index: moving.index, tracks: moving.tracks, album: moving.album },
			playing: moving.playing,
			element: moving.element,
			clock: { from: started.element?.time, to: moving.element?.time },
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("playing", false, e.message.split("\n")[0])
	}

	// ── skip ──────────────────────────────────────────────────────────
	try {
		await page.click_expr(act("Next track"))
		await wait_for(
			page,
			`document.querySelector(".now").dataset.track === ${JSON.stringify(second.id)}`,
			"the queue on track 2"
		)
		// **The fact, not the picture.** The app reports the departure
		// (`report.js`) with the position the hand left it at; the box folds it
		// back for the session that wrote it, which is this walk's own cookie.
		const plays = await wait_history(
			"the first track's skip fact",
			(p) => p.some((x) => x.id === first.id)
		)
		const fact = plays.filter((x) => x.id === first.id).at(-1)
		add(
			"skip: the first track was skipped",
			fact?.ended === "skip",
			`the fact for ${first.title} says ${JSON.stringify(fact)}`
		)
		add(
			"skip: the bar says where the hand left it",
			(fact?.heard_ms ?? 0) > 0,
			`heard_ms ${fact?.heard_ms} (a skip carries the position on the bar)`
		)
		const q = await page.eval(QUEUE)
		add(
			"skip: the queue landed track 2",
			q.index === 2 && q.title === second.title,
			`the bar says “${q.title}”, ${q.index} / ${q.tracks}`
		)
		// The store's `playing` is the element's own `play` event, one task after
		// the queue moved — so the wait is the bar's hook (the next track really
		// started), and a track that never starts is the picture's own red line
		// rather than a missing shot.
		const resumed = await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the second track to play",
			10000
		).then(
			() => true,
			() => false
		)
		const after = await page.eval(QUEUE)
		add(
			"skip: still playing",
			resumed && after.playing === "true" && after.element?.paused === false,
			`data-playing “${after.playing}”, [data-sound] paused ${after.element?.paused}`
		)
		const m = await shoot("skip", size)
		no_overflow("skip", m)
		keep("skip", {
			bar: { title: after.title, index: after.index, tracks: after.tracks },
			playing: after.playing,
			element: after.element,
			played: { id: first.id, title: first.title },
			fact,
			history: plays.length,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("skip", false, e.message.split("\n")[0])
	}

	// ── through ───────────────────────────────────────────────────────
	try {
		// Step to the last track, then let **it** end: the album's own end is
		// `step(1)` with no next (`Index.svelte`), which reports `done` and stops.
		// Each press is waited on by the bar's own index, so a track that played
		// out under the hand (two seconds is short) cannot make the walk skip two.
		for (let guard = 0; guard < night.tracks.length + 2; guard++) {
			const at = await page.eval(
				`Number(document.querySelector(".now")?.dataset.index ?? 0)`
			)
			if (at >= night.tracks.length) break
			await page.click_expr(act("Next track"))
			await wait_for(
				page,
				`Number(document.querySelector(".now")?.dataset.index ?? 0) > ${at}`,
				`the queue past ${at}`,
				8000
			)
			// A hand's pace, not a metronome's: a beat of real playback before
			// the next press, so each skip's `heard_ms` is a position on the bar
			// rather than a race with `play()`.
			await sleep(250)
		}
		const at_last = await page.eval(QUEUE)
		add(
			"through: the last track is on",
			at_last.index === night.tracks.length && at_last.title === last.title,
			`the bar says “${at_last.title}”, ${at_last.index} / ${at_last.tracks}`
		)
		await wait_for(page, `!document.querySelector(".now")`, "the album's own end", 20000)
		const done = await page.eval(QUEUE)
		add("through: the queue is done", done.now === false, "the bar is still on screen")
		add(
			"through: the element stopped",
			done.element?.paused !== false,
			`[data-sound] paused ${done.element?.paused}`
		)

		// One fact per track, in filename order, the last `done`. The slice is
		// anchored on the album's own first track: everything before it is the
		// earlier size's listening (and its last stop, which may still have been
		// in flight when this size's page loaded).
		const night_ids = night.tracks.map((t) => t.id)
		const plays = await wait_history(
			"one fact per track",
			(p) => night_ids.every((id) => p.some((x) => x.id === id))
		)
		const from = plays.findIndex((x) => x.id === night_ids[0])
		const mine = plays.slice(from < 0 ? 0 : from).filter((x) => night_ids.includes(x.id))
		add(
			"through: one fact per track",
			mine.length === night_ids.length,
			`${mine.length} facts for ${night_ids.length} tracks: ${JSON.stringify(mine.map((x) => x.id))}`
		)
		add(
			"through: the facts are in filename order",
			JSON.stringify(mine.map((x) => x.id)) === JSON.stringify(night_ids),
			`the log reads ${JSON.stringify(mine.map((x) => x.id))}, ` +
				`the filenames say ${JSON.stringify(night_ids)}`
		)
		add(
			"through: the last track ran out",
			mine.at(-1)?.ended === "done",
			`the last fact is ${JSON.stringify(mine.at(-1))}`
		)
		add(
			"through: a skip is in the log",
			mine.some((x) => x.ended === "skip"),
			`the endings are ${JSON.stringify(mine.map((x) => x.ended))}`
		)
		const m = await shoot("through", size)
		no_overflow("through", m)
		keep("through", {
			queue_done: done.now === false,
			element: done.element,
			facts: mine,
			order: mine.map((x) => x.id),
			expected_order: night_ids,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("through", false, e.message.split("\n")[0])
	}

	// ── next ──────────────────────────────────────────────────────────
	try {
		await page.click_expr(lens("Play"))
		await wait_for(
			page,
			`(document.querySelector(".rilti header h1")?.textContent || "").trim() === "Play"`,
			"the Play tab"
		)
		await wait_for(page, `document.querySelectorAll(".rilti .shelf li").length > 0`, "the rank's rail")
		await page.settle()
		const rail = await page.eval(CARDS)

		// **The ranker's own words, as the box answered them.** The page's own
		// request and its answer are both in the browser's request log, so this
		// is not a re-ask at a second (or a history) that may have moved: the
		// rail must draw exactly the sentences the box handed *it*.
		const sent = await page.request_log({ match: (r) => r.url.includes("/rilti/suggest") })
		const answered = sent.filter((r) => !!r.body)
		const last_sent = answered.at(-1)
		let asked = []
		try {
			asked = JSON.parse(last_sent?.body ?? "null")?.picks ?? []
		} catch {
			asked = []
		}
		add(
			"next: the rail is drawn",
			rail.length > 0,
			`the Play tab draws ${rail.length} picks`
		)
		add(
			"next: every pick carries a sentence",
			rail.length > 0 && rail.every((p) => p.why.length > 2 && /^[a-z]/.test(p.why)),
			`the reasons are ${JSON.stringify(rail.map((p) => p.why))}`
		)
		add(
			"next: the sentence is the ranker's own",
			rail.length > 0 &&
				JSON.stringify(rail.map((p) => `${p.name}: ${p.why}`)) ===
					JSON.stringify(asked.slice(0, rail.length).map((p) => `${p.title}: ${p.why}`)),
			`the rail says ${JSON.stringify(rail.map((p) => `${p.name}: ${p.why}`))}; ` +
				`the box answered ${JSON.stringify(asked.map((p) => `${p.title}: ${p.why}`))} ` +
				`to the page's own ask (${last_sent ? "read off the request log" : "no answer logged"})`
		)
		// **A tap queues it**: the pick's own album, on its first track.
		const pick = rail[0]
		const pick_album = seeded.find((a) => a.title === pick?.name)
		if (!pick_album) throw new Error(`the rail's first pick “${pick?.name}” is not a seeded album`)
		await page.click_expr(`${card_of(pick.name)}.querySelector(".open")`)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(pick_album.tracks[0].id)}`,
			`a tap on “${pick.name}” to queue its first track`
		)
		// The store's `playing` follows the element's own `play` event, and that
		// event lands a task after `el.paused` flips — so the wait is for the
		// bar's own hook, which is the state this assertion is about (and, a
		// breath later, the element it came from).
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the tapped pick to play",
			10000
		)
		const q = await page.eval(QUEUE)
		add(
			"next: the tap queued the pick",
			q.index === 1 &&
				q.tracks === pick_album.tracks.length &&
				q.playing === "true" &&
				q.element?.paused === false,
			`the bar says “${q.title}”, ${q.index} / ${q.tracks}, data-playing “${q.playing}”, ` +
				`[data-sound] paused ${q.element?.paused}`
		)
		const m = await shoot("next", size)
		no_overflow("next", m)
		keep("next", {
			rail: rail.map((p) => ({ title: p.name, why: p.why })),
			door: asked.map((p) => ({ title: p.title, why: p.why, score: p.score })),
			page_body: last_sent?.post ?? null,
			tapped: { album: pick.name, track: q.title, index: q.index, tracks: q.tracks },
			overflowX: m.doc.overflowX,
		})
		// Leave the bar quiet for the playlist's own tap.
		await page.click_expr(act("Stop the album"))
		await wait_for(page, `!document.querySelector(".now")`, "the stop")
	} catch (e) {
		add("next", false, e.message.split("\n")[0])
	}

	// ── playlist ──────────────────────────────────────────────────────
	try {
		// A clean slate, made through the app: a list this walk made on an
		// earlier size (or an earlier kept run) is deleted on its own ✕ — the
		// tombstone door — so each size's list is made from the album and its
		// tracks are the album's, in the album's order.
		let lists = (await json_at(base, token, "/rilti/playlists"))?.playlists ?? []
		for (const list of lists.filter((l) => l.name === night.title)) {
			await page.click_expr(lens("Playlists"))
			const row = await page.eval(`!!${list_of(night.title)}`)
			if (!row) continue
			await page.click_expr(`${list_of(night.title)}.querySelector(".drop")`)
			lists = await wait_lists(
				`the “${night.title}” list to be gone`,
				(ls) => !ls.some((l) => l.id === list.id)
			)
		}

		await page.click_expr(lens("Albums"))
		await wait_for(page, `!!${card_of(night.title)}`, `the “${night.title}” card`)
		await page.click_expr(`${card_of(night.title)}.querySelector(".keep")`)
		await wait_for(
			page,
			`(document.querySelector(".rilti header h1")?.textContent || "").trim() === "Playlists"`,
			"the Playlists tab"
		)
		await wait_for(page, `!!${list_of(night.title)}`, `the “${night.title}” list`)
		const made = await wait_lists(
			`the “${night.title}” list to land`,
			(ls) => ls.some((l) => l.name === night.title)
		)
		const list = made.find((l) => l.name === night.title)
		const want_ids = night.tracks.map((t) => t.id)
		add(
			"playlist: made from the album",
			JSON.stringify(list?.tracks) === JSON.stringify(want_ids),
			`the fold holds ${JSON.stringify(list?.tracks?.map((id) => night.tracks.find((t) => t.id === id)?.title ?? id))}`
		)
		await wait_for(
			page,
			`JSON.stringify([...${list_of(night.title)}.querySelectorAll(".tracks li .title")].map((t) => t.textContent.trim())) === ` +
				JSON.stringify(JSON.stringify(night.tracks.map((t) => t.title))),
			"the list's nine tracks in filename order"
		)
		const drawn = await page.eval(LIST_TRACKS(night.title))
		add(
			"playlist: the tab draws its tracks in filename order",
			JSON.stringify(drawn) === JSON.stringify(night.tracks.map((t) => t.title)),
			`the tab draws ${JSON.stringify(drawn)}`
		)

		// A reorder, by the ↑↓ the tab offers: the first track down one place.
		const moved = [want_ids[1], want_ids[0], ...want_ids.slice(2)]
		await page.click_expr(
			`${list_of(night.title)}.querySelector('.tracks li:nth-child(1) button[aria-label="Move down"]')`
		)
		const reordered = await wait_lists(
			"the reorder to land",
			(ls) => JSON.stringify(ls.find((l) => l.id === list.id)?.tracks) === JSON.stringify(moved)
		)

		// **A reload, and the same order twice**: the DOM after a real
		// `location.reload()` and the fold's own answer.
		const loaded = page.conn.once("Page.loadEventFired", page.sessionId, 30000)
		await page.cmd("Page.reload", {})
		await loaded
		await wait_for(page, `!!document.querySelector(".rilti .tabs .lens")`, "the app after the reload")
		await page.click_expr(lens("Playlists"))
		await wait_for(page, `!!${list_of(night.title)}`, "the list after the reload")
		await page.settle()
		const after = await page.eval(LIST_TRACKS(night.title))
		const want_titles = moved.map((id) => night.tracks.find((t) => t.id === id).title)
		add(
			"playlist: the reorder survives a reload",
			JSON.stringify(after) === JSON.stringify(want_titles),
			`after the reload the tab draws ${JSON.stringify(after)}, the reorder is ${JSON.stringify(want_titles)}`
		)
		const again = (await json_at(base, token, "/rilti/playlists"))?.playlists ?? []
		add(
			"playlist: the fold answers the same order after the reload",
			JSON.stringify(again.find((l) => l.id === list.id)?.tracks) === JSON.stringify(moved),
			`GET /rilti/playlists answers ${JSON.stringify(again.find((l) => l.id === list.id)?.tracks)}`
		)

		// A tap on the name plays it, in the order the hand left it.
		await page.click_expr(`${list_of(night.title)}.querySelector(".head .open")`)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(moved[0])}`,
			"the playlist's first track on the bar"
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the playlist to play",
			10000
		)
		const q = await page.eval(QUEUE)
		add(
			"playlist: tapping it plays it",
			q.index === 1 &&
				q.tracks === night.tracks.length &&
				q.playing === "true" &&
				q.element?.paused === false,
			`the bar says “${q.title}”, ${q.index} / ${q.tracks}, data-playing “${q.playing}”, ` +
				`[data-sound] paused ${q.element?.paused}`
		)
		const m = await shoot("playlist", size)
		no_overflow("playlist", m)
		keep("playlist", {
			id: list.id,
			made: list.tracks.map((id) => night.tracks.find((t) => t.id === id)?.title ?? id),
			drawn,
			moved: moved.map((id) => night.tracks.find((t) => t.id === id)?.title ?? id),
			fold_after_reorder: reordered.find((l) => l.id === list.id)?.tracks ?? null,
			after_reload: after,
			fold_after_reload: again.find((l) => l.id === list.id)?.tracks ?? null,
			playing: { title: q.title, index: q.index, tracks: q.tracks },
			// What the page's own doors answered, in order — the app's plays, the
			// rail's asks and the fold, read off the browser's request log: a
			// refusal anywhere in the walk is visible here even where a picture
			// looks right.
			doors: (await page.request_log({ match: (r) => r.url.includes("/rilti/") })).map(
				(r) => `${r.method} ${new URL(r.url).pathname} → ${r.status}`
			),
			overflowX: m.doc.overflowX,
		})
		await page.click_expr(act("Stop the album"))
		await page.settle(200)
	} catch (e) {
		add("playlist", false, e.message.split("\n")[0])
	}

	if (bad.length) throw new Error(`rilti-albums, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}

