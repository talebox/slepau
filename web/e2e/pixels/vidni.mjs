/**
 * Pixels: **the screen pose, its cue, and its fade** (`docs/vidni.md` §2, §3,
 * §5.3–§5.7) — `shoot.mjs`'s own walk for slices 3 and 4.
 *
 * A browser is never *forced* to be a screen (§1), but it may choose: the word
 * lives in `localStorage` and a boot obeys it. This walk writes
 * `talebox:pose = "screen"` *before the shell's bundle boots* — a shot sets the
 * word — and `--flow vidni-web` is the other road, where a real tap on the
 * account page's Screen row keeps it and the boot that follows proves it. The
 * same trick gives a page a **name** (`talebox:device`), because a cue is
 * addressed `cue/{device}` — a browser has no shell to hand one over.
 * Nothing here needs a television.
 *
 * **A hand is a second page.** The first page is the screen; the second is a
 * hand — a real `/app` with the shell's cast button, a real picker of the
 * screens that are up, and the three controls. Every later change of record is
 * *the same verb* written straight at the cue row through the page's own store
 * (`@stores/screens::cast`, reached through Parcel's runtime by the module's
 * own sentence, exactly as slice 2 reached the sound store) — so every pixel
 * below is downstream of a cue that came off the box's socket, never of a
 * store seeded in the page.
 *
 * The records are real and landed through kurji's own upload door: two mp3s
 * **with real looking cover art** (a colourful gradient, mjpeg attached as an
 * `attached_pic` — the case `db/probe.rs` calls `has_cover`), a real mp4, and
 * a chunk note born through `PUT /chunk/chunks`. ffmpeg is a system dependency
 * of this repo (`AGENTS.md`), and `tavla.mjs` already makes its corpus this
 * way: a record that arrives as a name is not a picture.
 *
 * Checkpoints, one throw at the end of each size's walk:
 *
 *   idle         the darkroom's ground, one gear path drawn (a non-empty `d`)
 *                centred within a few px of the viewport, **zero** tappable
 *                things under the screen root, and the shot is *not blank*.
 *   sound        a hand's `play` on the screen: the record's own cover
 *                (`image/webp` in `page.responses`) blurred on a still layer at
 *                the back, the three transport controls centred in front of it.
 *   fade-mid     with motion allowed, ~1 s into a cue's record change: the
 *                arriving layer's opacity is strictly between 0 and 1, and the
 *                shot's mean luminance is between the two landed ends'.
 *   fade-landed  at 3 s: opacity 1.
 *   fade-cut     the same change under `prefers-reduced-motion: reduce` at 1 s:
 *                opacity 1 — the cut.
 *   note         a chunk note: line 1 as the title, the body under it at
 *                reading size, and no `id:` line anywhere on the screen.
 *   video        the shell's one `<video>`, full-bleed, its response
 *                `video/*` — not a second element.
 *   superseded   a second hand casts to the same screen: the screen switches,
 *                and the first hand's page says so.
 *   refused      a hand casts to a device that is a hand: that device answers
 *                `refused`, and the casting hand is told.
 */
import { spawnSync } from "node:child_process"
import { mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { inflateSync } from "node:zlib"
import { open_page } from "./cdp.mjs"
import { upload } from "./seed.mjs"
import { mint_id } from "../../apps/tavla/lib/ids.js"

/** The flow(s) this module drives; `shoot.mjs` dispatches on the name. */
export const VIDNI_FLOWS = ["vidni", "vidni-web"]

/** The pose's own elements, measured and kept in `measurements.json`. */
export const VIDNI_NAMED = [
	".vidni",
	".vidni svg.gear",
	".vidni svg.gear path",
	".vidni .stage",
	'.vidni .layer[data-vidni-layer="top"]',
	'.vidni .layer[data-vidni-layer="leaving"]',
	".vidni .cover",
	".vidni .picture",
	".vidni .picture video",
	".vidni .note",
	".vidni .note h1",
	".vidni .note p",
	".vidni .unknown",
	".vidni .transport",
	".vidni .transport button",
	".vidni .transport .go",
]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** A wait whose failure says what the page was saying — and what it threw. */
async function wait_for(page, expression, what, timeout = 30000) {
	try {
		return await page.waitFor(expression, what, timeout)
	} catch (e) {
		const seen = await page.eval(`document.body.innerText.slice(0, 700)`).catch(() => "(no body)")
		const errs = await page
			.eval(`(window.__errors || []).slice(0, 5).join("\\n  ")`)
			.catch(() => "")
		throw new Error(
			`${e.message}\n--- what the page said:\n${seen}` +
				(errs ? `\n--- the page's own errors:\n  ${errs}` : ""),
		)
	}
}

// ── the corpus: real files, through the door a person's drop takes ───────

/**
 * **The hand's own surface, tapped** — the shell's one act, the picker of the
 * screens that are up, and the three controls (`apps/talebox/Cast.svelte`).
 * Every cue this walk sends is a real tap on that surface, so the shots are
 * downstream of the hand's UI and the box's socket, never of a store seeded
 * behind them.
 */
async function open_cast(hand) {
	await hand.eval(`(() => {
		if (!document.querySelector(".cast .picker")) document.querySelector(".cast .act").click()
		return true
	})()`)
}

/** The hand picks up a record on its own player (`@stores/sound`, slice 2's
 *  own route) — the thing it is about to send. */
async function hold(hand, { id, kind = "audio", title = "" }) {
	await hand.eval(PLAY({ id, src: `/kurji/kurji/${id}`, kind, title }))
}

/** "Play this on the screen": the act, again, for a record the hand has since
 *  picked up (the same row, a later `at` — §2's later-wins). */
async function play_this(hand) {
	await open_cast(hand)
	const clicked = await hand.eval(`(() => {
		const b = [...document.querySelectorAll(".cast .acts button")].find((b) => b.textContent.trim() === "Play this")
		if (b) { b.click(); return true }
		return document.querySelector(".cast")?.innerText ?? "(no cast on the page)"
	})()`)
	if (clicked !== true) throw new Error(`no "Play this" — the hand's panel says: ${clicked}`)
}

/** Open the picker and cast to the screen whose name says `device`. */
async function pick_screen(hand, device) {
	await open_cast(hand)
	const panel = await hand.eval(`!!document.querySelector(".cast .acts")`)
	if (panel) await hand.eval(`document.querySelector(".cast .another").click()`)
	await wait_for(
		hand,
		`[...document.querySelectorAll(".cast .screen")].some((b) => b.textContent.includes(${JSON.stringify(device)}))`,
		`the picker's row for ${device}`,
	)
	await hand.eval(`[...document.querySelectorAll(".cast .screen")]
		.find((b) => b.textContent.includes(${JSON.stringify(device)})).click()`)
}

/** The sound store, reached the way slice 2 reached it (a marker, then the
 *  registration before it) — so the hand page really holds a record. */
const SEED = `(async () => {
	if (window.__vidni_sound) return true
	const key = Object.keys(window).find((k) => /^parcelRequire/.test(k))
	if (!key) throw new Error("no parcel runtime on the page")
	const req = window[key]
	for (const src of [...document.scripts].map((s) => s.src).filter(Boolean)) {
		const text = await (await fetch(src)).text()
		const at = text.indexOf("data-sound-roost")
		if (at < 0) continue
		const ids = [...text.slice(0, at).matchAll(/[A-Za-z_$][\\w$]*\\("([^"]+)",function\\(/g)]
		if (!ids.length) continue
		window.__vidni_sound = req(ids[ids.length - 1][1])
		return true
	}
	throw new Error("the sound store is not in a loaded bundle")
})()`

const PLAY = (item) => `(async () => {
	await ${SEED}
	// **Bounded**: a background page's play() resolves on the element's own
	// play event, and a media body whose bytes are still coming would keep this
	// promise pending — the walk needs the hand to *hold* the record (its src,
	// kind and title are what the cast panel draws), not to hear it.
	await Promise.race([
		window.__vidni_sound.play(${JSON.stringify(item)}),
		new Promise((r) => setTimeout(r, 3000)),
	])
	// **The hand holds the record; it is not the thing being listened to.** A
	// paused element keeps the item (@stores/sound holds it until stop), and
	// a record that played to its end would be retired by the shell six seconds
	// later — taking the hand's cast panel with it.
	window.__vidni_sound.pause()
	return true
})()`

/** The cast panel's own line — the sentence a hand is owed, in its place. */
const CAST_STATUS = `(document.querySelector("[data-cast-status]")?.textContent ?? "").trim()`

/** The hand's live strip of the screen's echo (`docs/vidni.md` §7.7): the name
 *  (or the device id), the clock and whether it is playing — the screen's
 *  `stage` row as `Cast.svelte` draws it. */
const CAST_STRIP = `(() => {
	const strip = document.querySelector("[data-cast-strip]")
	if (!strip) return null
	const box = strip.getBoundingClientRect()
	return {
		name: strip.querySelector("[data-cast-name]")?.textContent.trim() ?? "",
		clock: strip.querySelector("[data-cast-clock]")?.textContent.trim() ?? "",
		what: strip.querySelector("[data-cast-what]")?.textContent.trim() ?? "",
		box: { x: box.x, y: box.y, w: box.width, h: box.height },
	}
})()`

const TOP_OPACITY = `(() => {
	const el = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
	return el ? Number(getComputedStyle(el).opacity) : null
})()`

/** The top layer's cover src, or "" — what record the screen is drawing. */
const TOP_COVER = `(() => document.querySelector('.vidni .layer[data-vidni-layer="top"] .cover')?.currentSrc ?? "")()`

/** Decode one 8-bit PNG's pixels — enough for a mean, a bright count, and a
 *  corner. `box` (CSS px, dpr 1) is where a known bright thing stands: bright
 *  pixels outside it are the shot proving there is something else. */
export function pixels(png, box) {
	let pos = 8
	let width = 0
	let height = 0
	let depth = 0
	let colour = 0
	const idat = []
	while (pos < png.length) {
		const len = png.readUInt32BE(pos)
		const type = png.toString("ascii", pos + 4, pos + 8)
		const data = png.subarray(pos + 8, pos + 8 + len)
		if (type === "IHDR") {
			width = data.readUInt32BE(0)
			height = data.readUInt32BE(4)
			depth = data[8]
			colour = data[9]
		} else if (type === "IDAT") idat.push(data)
		else if (type === "IEND") break
		pos += 12 + len
	}
	if (!width || depth !== 8) throw new Error(`not an 8-bit PNG (${width}x${height}, depth ${depth})`)
	const bpp = ({ 0: 1, 2: 3, 4: 2, 6: 4 })[colour]
	if (!bpp) throw new Error(`PNG colour type ${colour} is not one this lane reads`)
	const stride = width * bpp
	const raw = inflateSync(Buffer.concat(idat))
	const out = Buffer.alloc(height * stride)
	let prev = Buffer.alloc(stride)
	let p = 0
	for (let y = 0; y < height; y++) {
		const filter = raw[p++]
		const line = raw.subarray(p, p + stride)
		p += stride
		const cur = Buffer.alloc(stride)
		for (let x = 0; x < stride; x++) {
			const a = x >= bpp ? cur[x - bpp] : 0
			const b = prev[x]
			const c = x >= bpp ? prev[x - bpp] : 0
			const v = line[x]
			let r
			if (filter === 0) r = v
			else if (filter === 1) r = v + a
			else if (filter === 2) r = v + b
			else if (filter === 3) r = v + ((a + b) >> 1)
			else if (filter === 4) {
				const q = a + b - c
				const pa = Math.abs(q - a)
				const pb = Math.abs(q - b)
				const pc = Math.abs(q - c)
				r = v + (pa <= pb && pa <= pc ? a : pb <= pc ? b : c)
			} else throw new Error(`PNG filter ${filter}`)
			cur[x] = r & 255
		}
		cur.copy(out, y * stride)
		prev = cur
	}
	const lum = (i) =>
		colour === 0 || colour === 4
			? out[i]
			: 0.2126 * out[i] + 0.7152 * out[i + 1] + 0.0722 * out[i + 2]
	let sum = 0
	let bright = 0
	let outside = 0
	for (let i = 0; i < out.length; i += bpp) {
		const l = lum(i)
		sum += l
		if (l > 200) {
			bright++
			if (box) {
				const px = (i / bpp) % width
				const py = Math.floor(i / bpp / width)
				if (px < box.x || px > box.right || py < box.y || py > box.bottom) outside++
			}
		}
	}
	const total = width * height
	// the four corners, 8×8 each — the room outside the gear/cover
	let corner = 0
	let corner_n = 0
	for (const [x0, y0] of [
		[0, 0],
		[width - 8, 0],
		[0, height - 8],
		[width - 8, height - 8],
	]) {
		for (let y = y0; y < y0 + 8; y++)
			for (let x = x0; x < x0 + 8; x++) {
				corner += lum((y * width + x) * bpp)
				corner_n++
			}
	}
	return {
		width,
		height,
		mean: sum / total,
		bright: bright / total,
		bright_outside: box ? outside : null,
		corner: corner / corner_n,
	}
}

// ── the corpus, landed once per run ─────────────────────────────────────

/** Two sounds and a clip: ffmpeg writes the bytes (a repo dependency), and
 *  each one's cover is a real gradient — not the solid greys the fade used to
 *  be shot with, because a blurred solid proves less than a blurred picture. */
function media_files(dir) {
	mkdirSync(dir, { recursive: true })
	const write = (name, args) => {
		const path = join(dir, name)
		const r = spawnSync("ffmpeg", ["-y", "-loglevel", "error", ...args, path], {
			encoding: "utf8",
		})
		if (r.status !== 0)
			throw new Error(`ffmpeg ${name} (${r.status}): ${(r.stderr ?? "").trim().slice(0, 300)}`)
		return path
	}
	// A sound's cover is its *attached picture* (`probe.rs`'s `has_cover`), and
	// an mp3's `<audio>` body plays in the screen's one element. The picture is
	// one gradient frame and the tone is thirty seconds of sine — **two passes**,
	// because one pass with `-shortest`/`-frames:v 1` ends the whole output with
	// the picture (measured: a 0.99 s "song", which no clock can move in).
	const sound = (name, tone, c0, c1) => {
		const bare = write(`bare-${name}`, [
			"-f",
			"lavfi",
			"-i",
			`sine=frequency=${tone}:duration=30`,
			"-c:a",
			"libmp3lame",
		])
		const cover = write(`cover-${tone}.png`, [
			"-f",
			"lavfi",
			"-i",
			`gradients=size=600x600:c0=${c0}:c1=${c1}`,
			"-frames:v",
			"1",
		])
		return write(name, [
			"-i",
			bare,
			"-i",
			cover,
			"-map",
			"0:a",
			"-map",
			"1:v",
			"-c:a",
			"copy",
			"-c:v",
			"mjpeg",
			"-disposition:v",
			"attached_pic",
			"-id3v2_version",
			"3",
		])
	}
	return {
		first: sound("vidni-first.mp3", 220, "0x1f3a5f", "0x2a5f7a"),
		second: sound("vidni-second.mp3", 330, "0xffd166", "0xef476f"),
		clip: write("vidni-clip.mp4", [
			"-f",
			"lavfi",
			"-i",
			"gradients=size=640x360:c0=0x3a86ff:c1=0x8338ec:speed=0.02",
			"-t",
			"2",
			"-pix_fmt",
			"yuv420p",
		]),
	}
}

/** Land the corpus and the note, once per run; answer the ids the walk casts. */
let media = null
async function corpus({ base, token, out }) {
	if (media) return media
	const files = media_files(join(out, ".vidni-media"))
	const landed = {}
	for (const [key, path] of Object.entries(files)) {
		const name = path.split("/").pop()
		const record = await upload(base, token, name, readFileSync(path))
		landed[key] = record.id
	}
	// **A chunk note** through chunk's own door: line 1 is the title, the block
	// names the note's own id (`docs/notes.md`), and the web never parses the
	// text — the screen reads `props.title` and `body`.
	const note = { id: mint_id(), title: "The room, after the power", body: "The power went at 2 a.m.\n\nSomething on the desk had been humming all evening." }
	const r = await fetch(`${base}/chunk/chunks`, {
		method: "PUT",
		headers: { cookie: `auth=${token}`, "content-type": "application/json" },
		body: JSON.stringify({
			value: `# ${note.title}\n\n${note.body}\n\nid: ${note.id}\n`,
		}),
	})
	const said = await r.text()
	if (!r.ok) throw new Error(`landing the note: ${r.status} ${said.slice(0, 300)}`)
	media = { ...landed, note }
	// **The pictures warm before a screen asks for one.** kurji answers `202`
	// for a rung it is still building, and a screen's `<img>` has no retry (a
	// viewer's has) — the lane's own uploads queue the rung, so the lane waits
	// for it rather than shooting a screen that asked a frame too early.
	await warm(base, token, [
		`/kurji/kurji/${landed.first}?type=image/webp&max=500_2`,
		`/kurji/kurji/${landed.second}?type=image/webp&max=500_2`,
		`/kurji/kurji/${landed.clip}?type=image/webp&max=1000_2&ss=1`,
	])
	console.log(
		`[pixels]   vidni corpus: sound ${landed.first}, sound ${landed.second}, ` +
			`video ${landed.clip}, note ${note.id}`,
	)
	return media
}

/** Wait for one derived rung to be built (`200`), or fail saying what came. */
async function warm(base, token, urls) {
	for (const url of urls) {
		for (let i = 0; ; i++) {
			const r = await fetch(`${base}${url}`, { headers: { cookie: `auth=${token}` } })
			if (r.ok) {
				await r.arrayBuffer()
				break
			}
			if (r.status !== 202 || i > 60)
				throw new Error(`warming ${url}: ${r.status} ${(await r.text()).slice(0, 200)}`)
			await sleep(500)
		}
	}
}

/** A page as a device of its own: the word (a screen, or explicitly a hand)
 *  and the name a cue is addressed to, before the bundle boots. **The word is
 *  always written** — `localStorage` is one origin's, so the screen page's
 *  `screen` would otherwise be inherited by every later page that is a hand. */
async function be(page, { device, screen = false }) {
	return page.cmd("Page.addScriptToEvaluateOnNewDocument", {
		source: `try {
			localStorage.setItem("talebox:pose", ${JSON.stringify(screen ? "screen" : "hand")});
			localStorage.setItem("talebox:device", ${JSON.stringify(device)});
		} catch (e) {}`,
	})
}

/** The same device, **without writing the origin's keys**: a page whose
 *  `getItem` answers the pose word and the device name it is given, and keeps
 *  nothing. The one walk that needs it is a *stale* screen (`refused`): it must
 *  boot as a screen and reload as a hand, and a plain `be` would leave its
 *  words in the one localStorage every page of the lane shares. */
async function be_virtual(page, { device, screen = false }) {
	const word = JSON.stringify(screen ? "screen" : "hand")
	await page.cmd("Page.addScriptToEvaluateOnNewDocument", {
		source: `(() => {
			const from = Storage.prototype.getItem
			Storage.prototype.getItem = function (key) {
				if (key === "talebox:pose") return ${word}
				if (key === "talebox:device") return ${JSON.stringify(device)}
				return from.call(this, key)
			}
		})()`,
	})
}

/** **The screen is the page being shot, so it keeps the foreground.** A
 *  second target (the hand) is created in front, and chromium throttles a
 *  background tab's frames — a `Page.captureScreenshot` waits for a frame that
 *  a hidden page never draws, which is how this walk once hung for thirty
 *  minutes on the shot after `fade-mid`. Bringing the screen back is one call
 *  and the shots stay real. */
const foreground = (screen) => screen.cmd("Page.bringToFront")

/** Wait for the screen's top layer to be drawing `record`'s cover. */
const draws = (record) => `(() => {
	const c = document.querySelector('.vidni .layer[data-vidni-layer="top"] .cover')
	return !!c && c.currentSrc.includes(${JSON.stringify(record)}) && c.naturalWidth > 0
})()`

/** Where the walk is, for a failure that names its step rather than hanging. */
let step = "start"
const mark = (name) => {
	step = name
	console.log(`[pixels]   vidni step ${name}`)
}

/** **A walk never hangs the lane.** Every checkpoint is bounded (the waits)
 *  and every *page* call must be too: a CDP evaluate or a screenshot whose
 *  answer never comes used to leave the whole run standing — one run sat 38
 *  minutes on a shot after `fade-mid`. So the size's walk races one clock, and
 *  losing it throws the step's own name (the stack comes down in `shoot.mjs`'s
 *  `finally` either way). */
export async function drive_vidni(flow, page, size, shoot, ctx = {}) {
	const clock = new Promise((_, lose) => {
		const t = setTimeout(
			() => lose(new Error(`vidni, ${size.name}: the walk hung at step '${step}'`)),
			8 * 60_000,
		)
		t.unref?.()
	})
	const walk = flow === "vidni-web"
		? walk_web(flow, page, size, shoot, ctx)
		: walk_size(flow, page, size, shoot, ctx)
	walk.then(
		() => clearTimeout(clock),
		() => clearTimeout(clock),
	)
	return Promise.race([walk, clock])
}

/** One size's walk. */
async function walk_size(flow, page, size, shoot, ctx = {}) {
	if (flow !== "vidni") throw new Error(`no vidni walk named ${flow}`)
	const base = ctx.base
	if (!base) throw new Error("vidni needs the stack's base url")
	if (!ctx.browser) throw new Error("vidni needs the browser (a hand is a second page)")
	const evidence = ctx.evidence ?? (() => {})
	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}

	const records = await corpus({ base, token: ctx.token, out: ctx.out })
	// **A name per size.** The box keeps a screen's two rows for the run's life —
	// the `stage` row for its freshness window (`db/cue.rs::STAGE_FRESH_MS`) and
	// the hand's `cue` until a later one replaces it — and both sizes walk the
	// same box, so a name shared between them would leave the first size's cast
	// for the second size's screen to obey on boot (and its `idle` checkpoint
	// would open on a record instead of the gear). The size's own width keeps
	// them apart.
	const SCREEN = `nunup-${size.width > 1700 ? "batun" : "batum"}-${size.width}`
	const HAND = `hahad-${size.width > 1700 ? "bodop" : "bodok"}-${size.width}`

	await page.set_viewport(size)
	// **The word and the name, before the bundle boots** (§1's browser
	// spelling): a browser is never a screen unless it is told to be one, and a
	// cue is addressed to a device it must know it is.
	await be(page, { device: SCREEN, screen: true })
	// **What came back, not what a warm cache remembered** — the sound
	// checkpoint's `image/webp` is the crash's own assertion, so the bytes are
	// fetched this run.
	await page.cmd("Network.setCacheDisabled", { cacheDisabled: true })
	await page.goto(`${base}/app`)
	await wait_for(page, `!!document.querySelector(".vidni svg.gear")`, "the screen pose's gear")
	await page.settle()

	// ── idle: black, the machine's gear, nothing else ──────────────────
	mark("idle")
	const idle = await page.eval(`(() => {
		const svg = document.querySelector(".vidni svg.gear")
		const path = svg && svg.querySelector("path")
		const d = (path && path.getAttribute("d")) || ""
		const r = path && path.getBoundingClientRect()
		const stage = document.querySelector(".vidni")
		const css = (el) => (el ? getComputedStyle(el).backgroundColor : "")
		// Chromium serializes the darkroom's palette as oklch: its first number is
		// lightness (0..1); a plain rgb() ground is its max channel (0..255).
		const light = (s) => {
			const nums = (String(s).match(/-?\\d*\\.?\\d+/g) || []).map(Number)
			return /oklch|oklab/.test(String(s)) ? (nums[0] ?? 0) : Math.max(...nums.slice(0, 3))
		}
		return {
			attr: document.body.hasAttribute("data-vidni"),
			darkroom: document.body.classList.contains("darkroom"),
			island: getComputedStyle(document.getElementById("island")).display,
			d: d.length,
			box: r ? { cx: r.x + r.width / 2, cy: r.y + r.height / 2, w: r.width, h: r.height } : null,
			viewport: { w: innerWidth, h: innerHeight },
			stage_bg: css(stage),
			body_bg: css(document.body),
			light: light(css(stage)),
			body_light: light(css(document.body)),
			oklch: /oklch|oklab/.test(css(stage)),
			controls: document.querySelectorAll("#chrome a[href], #chrome button, #chrome [role=button]").length,
		}
	})()`)
	add("pose_is_written", idle.attr && idle.darkroom, `data-vidni ${idle.attr}, darkroom ${idle.darkroom}`)
	add("no_island", idle.island === "none", `#island display ${idle.island}`)
	add("one_gear_path", idle.d > 100, `the gear's d is ${idle.d} chars`)
	add(
		"gear_is_centred",
		!!idle.box &&
			Math.abs(idle.box.cx - idle.viewport.w / 2) <= 3 &&
			Math.abs(idle.box.cy - idle.viewport.h / 2) <= 3,
		idle.box
			? `gear centre ${idle.box.cx.toFixed(1)},${idle.box.cy.toFixed(1)} vs ` +
				`${idle.viewport.w / 2},${idle.viewport.h / 2}`
			: "no path box",
	)
	add(
		"nothing_tappable",
		idle.controls === 0,
		`${idle.controls} [href]/button/[role=button] under #chrome`,
	)
	// The screen's ground is the darkroom's, dark in both themes: its stage is
	// pinned `#000` and the body keeps the darkroom's near-black (`shell.scss`,
	// `a544f9cd`) — one room, two near-blacks, and neither a light theme's white.
	add(
		"the_darkroom_ground",
		!!idle.stage_bg &&
			(idle.oklch ? idle.light <= 0.05 : idle.light <= 16) &&
			(idle.oklch ? idle.body_light <= 0.3 : idle.body_light <= 64),
		`stage ${idle.stage_bg} (lightness ${idle.light}), body ${idle.body_bg} (lightness ${idle.body_light})`,
	)
	await shoot("idle", size)
	const idle_px = pixels(
		await page.screenshot(),
		idle.box && {
			x: Math.floor(idle.box.cx - idle.box.w / 2) - 1,
			y: Math.floor(idle.box.cy - idle.box.h / 2) - 1,
			right: Math.ceil(idle.box.cx + idle.box.w / 2) + 1,
			bottom: Math.ceil(idle.box.cy + idle.box.h / 2) + 1,
		},
	)
	evidence(`idle-${size.name}`, {
		background: idle.stage_bg,
		lightness: idle.light,
		gear_chars: idle.d,
		centre: idle.box && { x: +idle.box.cx.toFixed(1), y: +idle.box.cy.toFixed(1) },
		viewport: idle.viewport,
		controls: idle.controls,
		mean: +idle_px.mean.toFixed(2),
		bright_pct: +(idle_px.bright * 100).toFixed(2),
		bright_outside_gear: idle_px.bright_outside,
		corner: +idle_px.corner.toFixed(2),
	})
	console.log(
		`[pixels]   vidni idle ${size.name}: bg ${idle.stage_bg} (lightness ${idle.light}), ` +
			`gear d ${idle.d} chars at ${idle.box?.cx.toFixed(1)},${idle.box?.cy.toFixed(1)} ` +
			`of ${idle.viewport.w}x${idle.viewport.h}, controls ${idle.controls}, ` +
			`bright ${(idle_px.bright * 100).toFixed(2)}%, mean ${idle_px.mean.toFixed(1)}, ` +
			`corners ${idle_px.corner.toFixed(1)}, bright outside the gear ${idle_px.bright_outside}`,
	)
	add(
		"idle_is_not_blank",
		idle_px.bright > 0.01 && idle_px.mean > 0.01,
		`bright ${(idle_px.bright * 100).toFixed(2)}% of ${idle_px.width}x${idle_px.height}, mean ${idle_px.mean.toFixed(1)}`,
	)
	add(
		"outside_the_gear_is_black",
		idle_px.corner < 40 && idle_px.bright_outside === 0,
		`the corners average ${idle_px.corner.toFixed(1)} (the darkroom's black); ` +
			`${idle_px.bright_outside} bright pixels outside the gear's box`,
	)

	// ── a hand, and its picker ────────────────────────────────────────
	mark("hand")
	// The hand is a page of its own: the shell's cast button, the screens that
	// echoed its `stage` row, and the one sound it is holding. A real tap on a real
	// button is the first cast of the run; every later change is a row.
	const hand = await open_page(ctx.browser)
	await hand.set_viewport({ width: 1200, height: 800, touch: true })
	await be(hand, { device: HAND })
	await hand.goto(`${base}/app`)
	await foreground(page)
	mark("hand-hold")
	await hold(hand, { id: records.first, title: "the first" })
	await wait_for(hand, `!!document.querySelector(".cast .act")`, "the hand's cast act")
	mark("hand-pick")
	await pick_screen(hand, SCREEN)
	await wait_for(page, draws(records.first), "the screen playing the hand's first record", 45000)

	// ── sound: the cover, blurred, behind three centred controls ───────
	mark("sound")
	const sound = await page.eval(`(() => {
		const top = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
		const cover = top?.querySelector(".cover")
		const transport = top?.querySelector(".transport")
		const buttons = [...(transport?.querySelectorAll("button") ?? [])]
		const vp = { w: innerWidth, h: innerHeight }
		const box = (el) => {
			const r = el.getBoundingClientRect()
			return { x: r.x, y: r.y, w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 }
		}
		const at = document.elementFromPoint(vp.w / 2, vp.h / 2)
		return {
			mode: top?.dataset.vidniMode ?? "",
			cover: cover && { src: cover.currentSrc, natural: cover.naturalWidth, filter: getComputedStyle(cover).filter, ...box(cover) },
			transport: transport && box(transport),
			buttons: buttons.map(box),
			go: transport?.querySelector(".go") ? box(transport.querySelector(".go")) : null,
			// the cover comes before the transport in the layer, and the thing at
			// the room's own centre is a control, not the picture
			behind:
				!!cover &&
				!!transport &&
				[...top.children].indexOf(cover) < [...top.children].indexOf(transport) &&
				!!at &&
				!!at.closest(".transport"),
			viewport: vp,
		}
	})()`)
	add("a_sound_is_shown", sound.mode === "sound", `the top layer is ${sound.mode || "not there"}`)
	add(
		"the_cover_is_the_records_real_picture",
		!!sound.cover && sound.cover.natural > 0 && sound.cover.src.includes(records.first),
		sound.cover ? `cover ${sound.cover.src} natural ${sound.cover.natural}` : "no cover",
	)
	add(
		"the_cover_is_blurred_on_a_still_layer",
		!!sound.cover && /blur\(48px\)/.test(sound.cover.filter),
		`the cover's filter is ${sound.cover?.filter}`,
	)
	add(
		"the_cover_covers_the_room",
		!!sound.cover && sound.cover.w >= sound.viewport.w && sound.cover.h >= sound.viewport.h,
		sound.cover
			? `cover ${sound.cover.w.toFixed(0)}x${sound.cover.h.toFixed(0)} in a ${sound.viewport.w}x${sound.viewport.h} room`
			: "no cover box",
	)
	add(
		"the_cover_is_behind_the_controls",
		sound.behind,
		"the element at the room's centre is the transport (the cover is under it)",
	)
	// **"In the middle" is the group on the room's centre** (§5's words), not
	// every thumb inside a third of the width: three thumb-sized targets need
	// 288px on a 390px phone, where a third is 130. So horizontally the rule is
	// the group's own span — the union of the buttons' boxes — centred within
	// 6px of the room, with every whole box inside the middle of the room. Where
	// the group fits a third of the width (the desk size, where the old rule
	// held) the bound is that strict third; where it cannot, the bound is the
	// middle four-fifths — the group spans three quarters of the phone, and the
	// 3px it sits left of the room's centre is what keeps it out of the middle
	// three-quarters, so the middle 80% is the tightest round bound that holds;
	// it still keeps 10% of the room (39px at 390) clear at each rim, so no
	// control hugs an edge.
	// Vertically a control is always in the middle third: the transport is one
	// line, and every room is tall enough for it.
	const third = (n) => ({ lo: n / 3, hi: (2 * n) / 3 })
	const v3 = third(sound.viewport.h)
	const roomCx = sound.viewport.w / 2
	const group = sound.buttons.length
		? {
				lo: Math.min(...sound.buttons.map((b) => b.x)),
				hi: Math.max(...sound.buttons.map((b) => b.x + b.w)),
		  }
		: { lo: 0, hi: 0 }
	const groupCx = (group.lo + group.hi) / 2
	const span = group.hi - group.lo
	const strict = span <= sound.viewport.w / 3
	const hBound = strict ? third(sound.viewport.w) : { lo: sound.viewport.w / 10, hi: (9 * sound.viewport.w) / 10 }
	const boundSaid = strict ? "the middle third" : "the middle four-fifths"
	const three = sound.buttons.length === 3
	const centred = three && Math.abs(groupCx - roomCx) <= 6
	const inside = three && sound.buttons.every((b) => b.x >= hBound.lo && b.x + b.w <= hBound.hi)
	const middle = three && sound.buttons.every((b) => b.cy > v3.lo && b.cy < v3.hi)
	const broke = !three
		? `${sound.buttons.length} controls, not three`
		: !centred
			? `the group's centre is ${Math.abs(groupCx - roomCx).toFixed(1)}px off the room's (bound 6)`
			: !inside
				? `a control's box is outside ${boundSaid} ${hBound.lo.toFixed(0)}..${hBound.hi.toFixed(0)}`
				: !middle
					? `a control is outside the middle third vertically ${v3.lo.toFixed(0)}..${v3.hi.toFixed(0)}`
					: "the group is on the room's centre and every control sits in the middle"
	add(
		"three_controls_in_the_middle",
		three && centred && inside && middle,
		`${sound.buttons.length} controls at ${sound.buttons.map((b) => `${b.cx.toFixed(0)},${b.cy.toFixed(0)}`).join(" ")}` +
			` of ${sound.viewport.w}x${sound.viewport.h}; group ${group.lo.toFixed(0)}..${group.hi.toFixed(0)}` +
			` (${span.toFixed(0)}px wide), centre ${groupCx.toFixed(1)} against the room's ${roomCx.toFixed(1)};` +
			` each box inside ${boundSaid} ${hBound.lo.toFixed(0)}..${hBound.hi.toFixed(0)} — ${broke}`,
	)
	add(
		"the_transport_is_centred",
		!!sound.go &&
			Math.abs(sound.go.cx - sound.viewport.w / 2) <= 6 &&
			Math.abs(sound.go.cy - sound.viewport.h / 2) <= 6,
		sound.go
			? `the middle control is at ${sound.go.cx.toFixed(1)},${sound.go.cy.toFixed(1)}`
			: "no middle control",
	)
	// **The crash's own assertion, made where the bytes are**: the cover the
	// backdrop drew came back as an image, whatever the cue said it was.
	const cover_hit = (page.responses ?? []).find((r) => sound.cover && r.url === sound.cover.src)
	const cover_mime = cover_hit?.contentType || cover_hit?.mimeType || ""
	add(
		"the_cover_came_back_an_image",
		/image\/webp/.test(cover_mime),
		`the cover's response is '${cover_mime || "no response"}'`,
	)
	await shoot("sound", size)
	// ── the mark inside the middle button, in both states ───────────────
	// A pause mark is two strokes with no area: **filled, it draws nothing** —
	// the app's pause button was an empty circle on WebKitGTK (2026-11-21),
	// and the lane never looked inside the button. Pixels are the only honest
	// test of "is it drawn": white ink on the button's own dark plate, inset
	// past the ring so a border can never be mistaken for a mark.
	const ink_of = async () => {
		if (!sound.go) return null
		const clip = {
			x: Math.round(sound.go.x + sound.go.w * 0.15),
			y: Math.round(sound.go.y + sound.go.h * 0.15),
			width: Math.max(2, Math.round(sound.go.w * 0.7)),
			height: Math.max(2, Math.round(sound.go.h * 0.7)),
		}
		const px = pixels(await page.screenshot(clip))
		return { bright: +(px.bright * 100).toFixed(2), mean: +px.mean.toFixed(1) }
	}
	const GO = `document.querySelector('.vidni .transport .go')`
	const GO_SAID = `${GO}?.getAttribute('aria-label')`
	// The screen may arrive paused (headless chromium refuses a play it was not
	// given a gesture for), so the two states are *made*, not assumed: a press on
	// the button is a gesture, and each state gets its own picture.
	const said = () => page.eval(GO_SAID)
	// **Press until the state changes**, not once: a real click is the only kind
	// this browser will start a sound for, and a press that lands while the
	// element is still getting its source is a press that did nothing (a lane
	// flake seen twice). The element is given a source first, then pressed.
	const press_until = async (want, tries = 10) => {
		if ((await said()) === want) return true
		await wait_for(
			page,
			`!!document.querySelector('[data-sound]')?.currentSrc`,
			"the screen's sound has a source",
			20000,
		).catch(() => {})
		for (let i = 0; i < tries; i++) {
			await page.click_expr(GO).catch(() => {})
			await sleep(400)
			if ((await said()) === want) return true
		}
		return false
	}
	const playing_ok = await press_until("Pause")
	await sleep(400)
	const playing_mark = await ink_of()
	const playing_said = await said()
	await shoot("paused-mark", size)
	add(
		"the_pause_mark_is_drawn",
		playing_ok && !!playing_mark && playing_mark.bright > 0.5 && playing_said === "Pause",
		`the button says "${playing_said}", ${playing_mark?.bright ?? 0}% of its middle is ink (mean ${playing_mark?.mean ?? 0})`,
	)
	// …and the other state, because a mark that only exists when playing is the
	// same bug from the other side (`M8 5v14M16 5v14` is two strokes, no area).
	const paused_ok = await press_until("Play")
	await sleep(300)
	const paused_mark = await ink_of()
	const paused_said = await said()
	await shoot("play-mark", size)
	add(
		"the_play_mark_is_drawn",
		paused_ok && !!paused_mark && paused_mark.bright > 0.5 && paused_said === "Play",
		`the button says "${paused_said}", ${paused_mark?.bright ?? 0}% of its middle is ink (mean ${paused_mark?.mean ?? 0})`,
	)
	// back to playing, so the fade below moves a sound that is on
	await press_until("Pause", 4)
	await sleep(300)
	evidence(`sound-${size.name}`, {
		cover: sound.cover?.src,
		cover_bytes: cover_mime,
		filter: sound.cover?.filter,
		buttons: sound.buttons.map((b) => ({ x: +b.cx.toFixed(1), y: +b.cy.toFixed(1), w: +b.w.toFixed(1) })),
		group: { lo: +group.lo.toFixed(1), hi: +group.hi.toFixed(1), span: +span.toFixed(1) },
		group_centre: +groupCx.toFixed(1),
		room_centre: +roomCx.toFixed(1),
		box_bound: { lo: +hBound.lo.toFixed(1), hi: +hBound.hi.toFixed(1), said: boundSaid },
		viewport: sound.viewport,
		// the mark inside the middle button, both states: white ink on the
		// button's plate, inset past its ring (`paused-mark`/`play-mark` shots)
		marks: { pause: playing_mark, play: paused_mark },
	})
	console.log(
		`[pixels]   vidni sound ${size.name}: ${sound.mode}, cover ${sound.cover?.natural}px ` +
			`'${cover_mime}', filter ${sound.cover?.filter}, ` +
			`${sound.buttons.length} controls at ${sound.buttons.map((b) => b.cx.toFixed(0)).join("/")} ` +
			`(middle ${sound.go?.cx.toFixed(1)}) of ${sound.viewport.w}`,
	)

	// ── the echo: the hand reads the screen's own clock ───────────────
	mark("echo")
	// **The owner's sore thumb** (`docs/vidni.md` §7.1, §7.7): while the screen
	// plays it echoes its `stage` every ~2 s with the element's *real* clock,
	// and the hand that cast draws it live. The clock's shape is `m:ss / m:ss`
	// — never a fixed number this walk wrote, never a dash — and it must
	// **move**: a strip that never changes is not a clock. That last wait is
	// the red proof's named failure (`docs/vidni.md` §6), so it says it.
	const SECONDS = /^(\d+):(\d{2}) \/ (\d+):(\d{2})$/
	const seconds_of = (clock) => {
		const m = SECONDS.exec(clock ?? "")
		return m ? Number(m[1]) * 60 + Number(m[2]) : null
	}
	const shape = (clock) => SECONDS.test(clock ?? "")
	await wait_for(hand, `(${CAST_STRIP})?.clock`, "the hand's strip", 20000)
	// the sound is playing by now (the `sound` checkpoint stood on it); the
	// strip must read that, not the boot's quiet row
	await wait_for(hand, `(${CAST_STRIP})?.what === "playing"`, "the hand's strip to say playing", 10000)
	const first_echo = await hand.eval(CAST_STRIP)
	// what the screen's own element is doing — the echo's source of truth
	const element = await page.eval(`(() => {
		const v = document.querySelector("video")
		if (!v) return null
		return {
			src: v.currentSrc,
			paused: v.paused,
			time: v.currentTime,
			duration: Number.isFinite(v.duration) ? v.duration : null,
			ready: v.readyState,
			network: v.networkState,
			err: v.error ? v.error.code : null,
		}
	})()`)
	// **The clock moves** — the wait's name is the red proof's failure.
	const began = seconds_of(first_echo?.clock) ?? 0
	await wait_for(
		hand,
		`(() => { const m = /^(\\d+):(\\d{2}) \\/ (\\d+):(\\d{2})$/.exec((${CAST_STRIP})?.clock ?? ""); ` +
			`return !!m && Number(m[1]) * 60 + Number(m[2]) > ${began} })()`,
		"the hand's strip has no clock",
		15000,
	)
	const second_echo = await hand.eval(CAST_STRIP)
	add(
		"the_strip_names_the_screen",
		first_echo?.name === SCREEN,
		`the strip's name is "${first_echo?.name}" (want ${SCREEN})`,
	)
	add(
		"the_strip_has_the_screens_clock",
		shape(first_echo?.clock),
		`the clock reads "${first_echo?.clock}" (want \`m:ss / m:ss\`)`,
	)
	add(
		"the_strip_says_playing",
		first_echo?.what === "playing",
		`the strip says "${first_echo?.what}"`,
	)
	add(
		"the_clock_moves",
		seconds_of(first_echo?.clock) !== null &&
			seconds_of(second_echo?.clock) !== null &&
			seconds_of(second_echo.clock) > seconds_of(first_echo.clock),
		`the clock went "${first_echo?.clock}" → "${second_echo?.clock}" ~2 s apart`,
	)
	// **A PNG of the hand's strip** — the picture the numbers above are about —
	// and the screen's own shot, still playing under it.
	await foreground(hand)
	await hand.settle()
	if (first_echo?.box) {
		const b = first_echo.box
		const png = await hand.screenshot({
			x: Math.max(0, Math.floor(b.x) - 6),
			y: Math.max(0, Math.floor(b.y) - 6),
			width: Math.ceil(b.w) + 12,
			height: Math.ceil(b.h) + 12,
		})
		writeFileSync(join(ctx.out, "vidni", `echo-hand-${size.name}.png`), png)
	}
	await foreground(page)
	await shoot("echo", size)
	evidence(`echo-${size.name}`, {
		first: first_echo?.clock,
		second: second_echo?.clock,
		seconds: seconds_of(second_echo?.clock) - seconds_of(first_echo?.clock),
		name: first_echo?.name,
		what: first_echo?.what,
		strip: first_echo?.box,
		element,
	})
	console.log(
		`[pixels]   vidni echo ${size.name}: "${first_echo?.name}" ` +
			`"${first_echo?.clock}" ${first_echo?.what} → "${second_echo?.clock}" ~2 s later; ` +
			`element ${JSON.stringify(element)}`,
	)

	// ── the fade: two ends and a middle, over cue changes ──────────────
	mark("fade")
	// Motion is the lane's deliberate exception: `cdp.mjs` turns reduced motion
	// **on** for every flow, and a fade wanted must be switched back.
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "no-preference" }],
	})
	await sleep(300)
	const a_px = pixels(await page.screenshot())
	await shoot("fade-first", size)

	// the change: the hand picks up the second record and sends it; a new layer
	// arrives at 0 over the one that is playing
	await hold(hand, { id: records.second, title: "the second" })
	await play_this(hand)
	await wait_for(
		page,
		`document.querySelectorAll('.vidni .layer').length >= 1 && !!document.querySelector('.vidni .layer[data-vidni-layer="top"]') && ` +
			`(${TOP_COVER}).includes(${JSON.stringify(records.second)})`,
		"the second record's layer",
	)
	await sleep(1000)
	const mid_opacity = await page.eval(TOP_OPACITY)
	await shoot("fade-mid", size)
	const mid_px = pixels(await page.screenshot())
	await sleep(2000)
	const end_opacity = await page.eval(TOP_OPACITY)
	const b_px = pixels(await page.screenshot())
	await shoot("fade-landed", size)

	add(
		"mid_is_between",
		mid_opacity !== null && mid_opacity > 0 && mid_opacity < 1,
		`the arriving layer's opacity at ~1 s is ${mid_opacity}`,
	)
	add("landed_is_one", end_opacity === 1, `at ~3 s the arriving layer's opacity is ${end_opacity}`)
	add(
		"the_middle_is_between_the_ends",
		mid_px.mean > Math.min(a_px.mean, b_px.mean) && mid_px.mean < Math.max(a_px.mean, b_px.mean),
		`means: first ${a_px.mean.toFixed(1)}, mid ${mid_px.mean.toFixed(1)}, ` +
			`landed ${b_px.mean.toFixed(1)}`,
	)
	evidence(`fade-${size.name}`, {
		first_mean: +a_px.mean.toFixed(2),
		mid_mean: +mid_px.mean.toFixed(2),
		landed_mean: +b_px.mean.toFixed(2),
		mid_opacity,
		landed_opacity: end_opacity,
	})
	console.log(
		`[pixels]   vidni fade ${size.name}: opacity mid ${mid_opacity}, landed ${end_opacity}; ` +
			`mean ${a_px.mean.toFixed(1)} → ${mid_px.mean.toFixed(1)} → ${b_px.mean.toFixed(1)}`,
	)

	// ── the cut: the same change under reduce is landed at 1 s ─────────
	mark("cut")
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "reduce" }],
	})
	await hold(hand, { id: records.first, title: "the first" })
	await play_this(hand)
	await wait_for(page, draws(records.first), "the cut's layer")
	await sleep(1000)
	const cut_opacity = await page.eval(TOP_OPACITY)
	await shoot("fade-cut", size)
	add(
		"reduced_motion_cuts",
		cut_opacity === 1,
		`under reduce the arriving layer is at opacity ${cut_opacity} after 1 s`,
	)
	evidence(`cut-${size.name}`, { opacity_1s: cut_opacity })
	console.log(
		`[pixels]   vidni cut ${size.name}: under reduce the arriving layer is at ` +
			`opacity ${cut_opacity} after 1 s`,
	)

	// ── a note: line 1 the title, the body under it, no props block ────
	mark("note")
	await hold(hand, { id: records.note.id, kind: "note", title: records.note.title })
	await play_this(hand)
	await wait_for(
		page,
		`document.querySelector('.vidni .layer[data-vidni-layer="top"] .note h1')?.textContent === ${JSON.stringify(records.note.title)}`,
		"the note's title",
	)
	await sleep(100)
	const note = await page.eval(`(() => {
		const top = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
		const h1 = top.querySelector(".note h1")
		const p = top.querySelector(".note p")
		const all = document.querySelector(".vidni").innerText
		return {
			mode: top.dataset.vidniMode,
			title: h1?.textContent ?? "",
			body: p?.textContent ?? "",
			title_count: [...document.querySelectorAll(".vidni .note h1")].filter((n) => n.textContent === ${JSON.stringify(records.note.title)}).length,
			props_drawn: /\bid:\s/.test(all),
			font: p ? parseFloat(getComputedStyle(p).fontSize) : 0,
			viewport: { w: innerWidth, h: innerHeight },
		}
	})()`)
	add("a_note_is_shown", note.mode === "note", `the top layer is ${note.mode || "not there"}`)
	add("the_title_is_line_one", note.title === records.note.title && note.title_count === 1, `title "${note.title}" ×${note.title_count}`)
	add("the_body_is_under_it", note.body.includes("The power went at 2 a.m."), `body "${note.body.slice(0, 60)}"`)
	add("the_props_block_is_not_drawn", !note.props_drawn, "no `id:` line is on the screen")
	add(
		"the_body_is_reading_size",
		note.font >= Math.max(16, note.viewport.w / 80),
		`${note.font}px on a ${note.viewport.w}px room (wants ≥ ${Math.max(16, note.viewport.w / 80).toFixed(0)})`,
	)
	await shoot("note", size)
	evidence(`note-${size.name}`, { title: note.title, title_count: note.title_count, font_px: note.font, viewport: note.viewport })
	console.log(
		`[pixels]   vidni note ${size.name}: ${note.mode}, title "${note.title}" ×${note.title_count}, ` +
			`body ${note.font}px, props drawn ${note.props_drawn}`,
	)

	// ── a video: the shell's one element, full-bleed ───────────────────
	mark("video")
	await hold(hand, { id: records.clip, kind: "video", title: "the walk's clip" })
	await play_this(hand)
	await wait_for(
		page,
		`(() => { const v = document.querySelector(".vidni video"); return !!v && !!v.currentSrc })()`,
		"the video's one element",
		30000,
	)
	await sleep(600)
	const video = await page.eval(`(() => {
		const vids = [...document.querySelectorAll("video")]
		const v = vids[0]
		const r = v?.getBoundingClientRect()
		return {
			count: vids.length,
			src: v?.currentSrc ?? "",
			poster: v?.getAttribute("poster") ?? "",
			mode: document.querySelector('.vidni .layer[data-vidni-layer="top"]')?.dataset.vidniMode ?? "",
			box: r && { w: r.width, h: r.height, x: r.x, y: r.y },
			viewport: { w: innerWidth, h: innerHeight },
			controls: document.querySelectorAll('.vidni .layer[data-vidni-layer="top"] .transport button').length,
		}
	})()`)
	const video_hit = (page.responses ?? []).find((r) => r.url === video.src)
	const video_mime = video_hit?.contentType || video_hit?.mimeType || ""
	add("a_video_is_shown", video.mode === "video", `the top layer is ${video.mode || "not there"}`)
	add("the_one_element", video.count === 1, `${video.count} <video> elements on the page`)
	add(
		"the_video_came_back_a_video",
		/video\//.test(video_mime),
		`the element's response is '${video_mime || "no response"}'`,
	)
	add(
		"the_video_is_full_bleed",
		!!video.box &&
			Math.abs(video.box.w - video.viewport.w) <= 1 &&
			Math.abs(video.box.h - video.viewport.h) <= 1,
		video.box ? `${video.box.w.toFixed(0)}x${video.box.h.toFixed(0)} in ${video.viewport.w}x${video.viewport.h}` : "no box",
	)
	add("the_video_wears_its_poster", /ss=1/.test(video.poster), `poster '${video.poster}'`)
	add("the_video_has_the_three_controls", video.controls === 3, `${video.controls} controls`)
	await shoot("video", size)
	evidence(`video-${size.name}`, { src: video.src, bytes: video_mime, poster: video.poster, box: video.box, viewport: video.viewport })
	console.log(
		`[pixels]   vidni video ${size.name}: ${video.count} element, ${video_mime || "no response"}, ` +
			`${video.box?.w.toFixed(0)}x${video.box?.h.toFixed(0)}, poster ss=${/ss=1/.test(video.poster)}`,
	)

	// ── a second hand supersedes the first ────────────────────────────
	mark("superseded")
	// The first hand is still holding the row it wrote (`claim`: "Playing on
	// …", and its three controls). The second hand casts a different record at
	// the same screen, through the same real button and picker.
	const hand2 = await open_page(ctx.browser)
	await hand2.set_viewport({ width: 1200, height: 800, touch: true })
	await be(hand2, { device: mint_id().replace("_", "-") })
	await hand2.goto(`${base}/app`)
	await foreground(page)
	await hold(hand2, { id: records.second, title: "the second" })
	await wait_for(hand2, `!!document.querySelector(".cast .act")`, "the second hand's cast act")
	await pick_screen(hand2, SCREEN)
	await wait_for(page, draws(records.second), "the screen switching to the second hand's record", 45000)
	await wait_for(
		hand,
		`${CAST_STATUS}.includes("Another hand took the screen")`,
		"the first hand being told it lost the screen",
	)
	const hand_said = await hand.eval(CAST_STATUS)
	add(
		"the_screen_switched",
		(await page.eval(TOP_COVER)).includes(records.second),
		`the screen draws ${await page.eval(TOP_COVER)}`,
	)
	add("the_first_hand_is_told", hand_said.includes("Another hand took the screen"), `the first hand says "${hand_said}"`)
	evidence(`superseded-${size.name}`, {
		hand: hand_said,
		screen: await page.eval(TOP_COVER),
		second_hand_record: records.second,
	})
	console.log(`[pixels]   vidni superseded ${size.name}: the first hand says "${hand_said}"`)

	// ── a hand addressed is refused by that hand ──────────────────────
	mark("refused")
	// The pose replicates to nobody, so the box cannot promise a picker only
	// holds screens: a `stage` row left by a device since made a hand is still
	// offered, and **the named device is the one that refuses** (§2). So a
	// third page echoes `stage` as a screen, is reloaded as a hand (its word is a
	// device fact), and is then cast at through the second hand's picker.
	const stale = await open_page(ctx.browser)
	await stale.set_viewport({ width: 1200, height: 800, touch: true })
	const STALE = `nunup-${size.width > 1700 ? "bunup" : "bubup"}-${size.width}`
	await be(stale, { device: STALE, screen: true })
	await stale.goto(`${base}/app`)
	await wait_for(stale, `!!document.querySelector(".vidni svg.gear")`, "the stale screen's pose")
	// Its stage echo is a socket write, and a write queued behind a dial is lost by
	// the reload below — the row has to *land* to be a stale row a picker offers.
	await sleep(2000)
	await be(stale, { device: STALE, screen: false })
	await stale.goto(`${base}/app`)
	await wait_for(stale, `!!document.querySelector("#island > *")`, "the same page as a hand")
	await foreground(page)
	await pick_screen(hand2, STALE)
	await wait_for(
		hand2,
		`${CAST_STATUS}.includes("This device is a hand")`,
		"the device that is a hand refusing",
	)
	const refused_said = await hand2.eval(CAST_STATUS)
	add("a_hand_refuses", refused_said.includes("This device is a hand"), `the casting hand says "${refused_said}"`)
	evidence(`refused-${size.name}`, { hand: refused_said })
	console.log(`[pixels]   vidni refused ${size.name}: "${refused_said}"`)

	if (bad.length) throw new Error(`vidni, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}

// ── the web's own screen (`--flow vidni-web`) ───────────────────────────
/**
 * **A browser can choose to be a screen** (`docs/vidni.md` §1). This walk is
 * the settings row's own proof, and it is the `vidni` walk's opposite in one
 * respect: the pose is not written into `localStorage` by the lane, it is
 * **chosen on the account page**, in a real tap, and taken by the boot that
 * follows. Everything after that boot is the pixel lane's ordinary screen —
 * the `stage` echo a picker finds, the cover and the transport, the 2 s fade, a note,
 * a video, and a hand-addressed cue refused — so the row is not a switch that
 * changes a word and leaves the screen untested: it is the door to the whole
 * flow.
 *
 * Checkpoints, per size:
 *
 *   settings     a browser hand at `/app/auth/account`: the Screen strip is
 *                offered, says it is *this browser's* word and that it is kept
 *                here, and the row reads "A hand" with Hand pressed.
 *   kept         a real tap on Screen: the word in `localStorage` is `screen`,
 *                the row now reads "A screen", and this page is still a hand —
 *                the word is taken at the tab's next load, so the row it was
 *                chosen on is still there to read.
 *   boot         the tab reloads with the lane's boot script removed: the pose
 *                comes from `localStorage` alone, the darkroom is drawn, no
 *                island is mounted, and the device keeps its name.
 *   hand         the hand's own picker, while the other page is still a hand:
 *                a hand is not offered, because it has echoed no `stage`.
 *   picker       once the word has booted a screen, the same picker finds it
 *                by name, and does not offer the hand doing the asking.
 *   sound        the hand casts a sound: the record's own cover, blurred on a
 *                still layer, and the three controls on the room's centre.
 *   fade         ~1 s into a record change the arriving layer's opacity is
 *                strictly between 0 and 1; at 3 s it is 1.
 *   note         a chunk note: line 1 the title, the body under it, no props.
 *   video        the shell's one `<video>`, full-bleed.
 *   refused      a cue cast at a device that is now a hand is refused by that
 *                device, and the casting hand is told.
 */

/** The account page's Screen strip, as a browser draws it. No class of its own
 *  (`Account.svelte`), so it is found by its heading — which is also what the
 *  red proof hides. */
const ROW = `(() => {
	const strip = [...document.querySelectorAll("section.strip")].find(
		(s) => s.querySelector("h2")?.textContent.trim() === "Screen",
	)
	const seg = [...(strip?.querySelectorAll(".seg button") ?? [])]
	return {
		present: !!strip,
		headings: [...document.querySelectorAll("section.strip h2")].map((h) => h.textContent.trim()),
		labels: seg.map((b) => b.textContent.trim()),
		pressed: seg.filter((b) => b.getAttribute("aria-pressed") === "true").map((b) => b.textContent.trim()),
		said: strip?.querySelector(".row > span")?.textContent.trim() ?? "",
		text: strip ? strip.innerText.replace(/\\s+/g, " ").trim() : "",
	}
})()`

/** The row as a sentence a failure can name. */
const row_said = (row) =>
	`${row.present ? `"${row.said}" pressed [${row.pressed.join("/")}]` : "no strip"}: ` +
	`"${row.text.slice(0, 160)}"`

/** Bring the strip into the shot: the account page is long and the row is what
 *  a picture of this checkpoint is for. */
const show_row = (page) =>
	page.eval(`(() => {
		const strip = [...document.querySelectorAll("section.strip")].find(
			(s) => s.querySelector("h2")?.textContent.trim() === "Screen",
		)
		strip?.scrollIntoView({ block: "center" })
		return !!strip
	})()`)

async function walk_web(flow, page, size, shoot, ctx = {}) {
	const base = ctx.base
	if (!base) throw new Error("vidni-web needs the stack's base url")
	if (!ctx.browser) throw new Error("vidni-web needs the browser (a hand is a second page)")
	const evidence = ctx.evidence ?? (() => {})
	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}

	const records = await corpus({ base, token: ctx.token, out: ctx.out })
	// **A name per size.** The box keeps a screen's `stage` row for its freshness
	// window (`db/cue.rs::STAGE_FRESH_MS`), and both sizes walk the same box, so a
	// name shared between them would leave the first size's screen in the second
	// size's `hand` picker. The size's own width is enough to keep them apart.
	const SCREEN = `nunup-${size.phone ? "batum" : "batun"}-${size.width}`
	const HAND = `hahad-${size.phone ? "bodok" : "bodop"}-${size.width}`
	const STALE = `nunup-${size.phone ? "bubup" : "bunup"}-${size.width}`

	await page.set_viewport(size)
	// **Page A is the settings page, a browser hand.** The boot script writes
	// the word the lane starts from and the name a cue is addressed to; its
	// identifier is kept so the flow can take it away for the boot that must
	// read `localStorage` alone.
	mark("settings")
	const boot = await be(page, { device: SCREEN })
	await page.goto(`${base}/app/auth/account`)
	await wait_for(
		page,
		`document.querySelector(".page h1")?.textContent.trim() === "Yourself"`,
		"the account page",
	)
	await page.settle()
	await show_row(page)
	let row = await page.eval(ROW)
	add("the_row_is_offered", row.present, `the account page's strips are [${row.headings.join(" | ")}]`)
	add(
		"the_choice_is_screen_or_hand",
		row.labels.join("/") === "Screen/Hand",
		`the row's controls are [${row.labels.join(" | ")}]`,
	)
	add(
		"a_browser_is_a_hand_to_begin_with",
		row.said === "A hand" && row.pressed.join("/") === "Hand",
		`the row reads ${row_said(row)}`,
	)
	add(
		"the_words_are_this_browsers",
		/this browser/i.test(row.text) && /kept in this browser/i.test(row.text),
		`the row reads ${row_said(row)}`,
	)
	evidence(`settings-${size.name}`, {
		strip: row.present,
		labels: row.labels,
		said: row.said,
		pressed: row.pressed,
		text: row.text,
	})
	console.log(`[pixels]   vidni-web settings ${size.name}: ${row_said(row)}`)
	await shoot("settings", size)
	// **The row is this walk's premise.** With no Screen strip there is no tap to
	// make and every later step would be a lie, so the checkpoint where it is
	// missing is where the walk stops, by name (the red proof hides it).
	if (!row.present) throw new Error(`vidni-web, ${size.name}:\n  - ${bad.join("\n  - ")}`)

	// ── a hand, and the picker that must not offer it ───────────────────
	mark("hand")
	const hand = await open_page(ctx.browser)
	await hand.set_viewport({ width: 1200, height: 800, touch: true })
	// **The hand is virtual on purpose.** Two pages of one browser share one
	// `localStorage`, and this browser's word is the `screen` the row just kept:
	// a `be` here would write `hand` over it and take the screen's name with it.
	// So the second page answers a hand's word and a name of its own, and the
	// origin keeps exactly what page A chose.
	await be_virtual(hand, { device: HAND })
	await hand.goto(`${base}/app`)
	await foreground(page)
	await hold(hand, { id: records.first, title: "the first" })
	await wait_for(hand, `!!document.querySelector(".cast .act")`, "the hand's cast act")
	await open_cast(hand)
	const at_first = await hand.eval(
		`[...document.querySelectorAll(".cast .screen .name")].map((n) => n.textContent.trim())`,
	)
	add(
		"picker_hides_a_hand",
		!at_first.includes(SCREEN),
		`the picker lists [${at_first.join(" | ")}] while ${SCREEN} is still a hand`,
	)
	console.log(
		`[pixels]   vidni-web hand ${size.name}: the picker lists [${at_first.join(" | ")}] ` +
			`before ${SCREEN} is a screen`,
	)

	// ── the tap: the word is kept, the page stays a hand ────────────────
	mark("kept")
	await foreground(page)
	await page.click_expr(`[...document.querySelectorAll("section.strip")]
		.find((s) => s.querySelector("h2")?.textContent.trim() === "Screen")
		.querySelector(".seg button")`)
	await wait_for(
		page,
		`localStorage.getItem("talebox:pose") === "screen"`,
		"the kept word to be `screen`",
	)
	row = await page.eval(ROW)
	const still_hand = await page.eval(`!document.body.hasAttribute("data-vidni")`)
	add(
		"the_row_reads_the_choice_it_kept",
		row.said === "A screen" && row.pressed.join("/") === "Screen",
		`the row reads ${row_said(row)}`,
	)
	add(
		"the_row_says_it_is_kept_here",
		/Kept in this browser: this tab opens as a screen/i.test(row.text),
		`the row reads ${row_said(row)}`,
	)
	add(
		"a_browser_kept_word_is_taken_at_the_load",
		still_hand,
		still_hand
			? "the page is still a hand after the tap (the word is taken by the next boot)"
			: "the page jumped to the screen on the tap",
	)
	evidence(`kept-${size.name}`, { said: row.said, pressed: row.pressed, text: row.text, word: "screen", still_hand })
	console.log(`[pixels]   vidni-web kept ${size.name}: ${row_said(row)}`)
	await shoot("kept", size)

	// One origin, one set of keys: the hand's boot below takes `talebox:device`
	// with it, so the screen's name is put back. The *word* is not touched —
	// that is the one this row kept.
	await page.eval(`localStorage.setItem("talebox:device", ${JSON.stringify(SCREEN)})`)
	await page.cmd("Page.removeScriptToEvaluateOnNewDocument", { identifier: boot.identifier })
	await page.cmd("Network.setCacheDisabled", { cacheDisabled: true })

	// ── boot: the pose comes from what the row kept ─────────────────────
	mark("boot")
	await page.goto(`${base}/app/auth/account`)
	await wait_for(page, `!!document.querySelector(".vidni svg.gear")`, "the screen's gear after the kept word")
	await page.settle()
	const booted = await page.eval(`(() => ({
		vidni: document.body.hasAttribute("data-vidni"),
		darkroom: document.body.classList.contains("darkroom"),
		island: getComputedStyle(document.getElementById("island")).display,
		word: localStorage.getItem("talebox:pose"),
		device: localStorage.getItem("talebox:device"),
		gear: (document.querySelector(".vidni svg.gear path")?.getAttribute("d") ?? "").length,
	}))()`)
	add(
		"boots_into_the_pose",
		booted.vidni && booted.darkroom && booted.island === "none" && booted.gear > 100,
		`data-vidni ${booted.vidni}, darkroom ${booted.darkroom}, island ${booted.island}, gear d ${booted.gear} chars`,
	)
	add("the_kept_word_is_what_booted", booted.word === "screen", `localStorage says "${booted.word}"`)
	add(
		"the_screen_keeps_its_name",
		booted.device === SCREEN,
		`localStorage says the device is "${booted.device}", the picker will look for ${SCREEN}`,
	)
	evidence(`boot-${size.name}`, booted)
	console.log(
		`[pixels]   vidni-web boot ${size.name}: word "${booted.word}", device "${booted.device}", ` +
			`island ${booted.island}, gear d ${booted.gear}`,
	)
	await shoot("boot", size)

	// ── the picker, once the word has booted a screen ───────────────────
	mark("picker")
	await wait_for(
		hand,
		`[...document.querySelectorAll(".cast .screen .name")].some((n) => n.textContent.trim() === ${JSON.stringify(SCREEN)})`,
		`the picker's row for ${SCREEN}`,
		30000,
	)
	const listed = await hand.eval(
		`[...document.querySelectorAll(".cast .screen .name")].map((n) => n.textContent.trim())`,
	)
	add("picker_offers_the_screen", listed.includes(SCREEN), `the picker lists [${listed.join(" | ")}]`)
	add(
		"picker_hides_the_asking_hand",
		!listed.includes(HAND),
		`the picker lists [${listed.join(" | ")}] although ${HAND} is the hand asking`,
	)
	evidence(`picker-${size.name}`, { before: at_first, after: listed, screen: SCREEN, hand: HAND })
	console.log(
		`[pixels]   vidni-web picker ${size.name}: before [${at_first.join(" | ")}] → ` +
			`after [${listed.join(" | ")}]`,
	)

	await pick_screen(hand, SCREEN)
	await wait_for(page, draws(records.first), "the screen playing the hand's first record", 45000)
	// A new layer arrives at 0 and is moved to 1 on the second frame; the cover
	// can be loaded and still be black for a frame. The shot waits for the pose
	// to say it has landed (a cut, here: `cdp.mjs` leaves reduced motion on).
	await wait_for(page, `(${TOP_OPACITY}) === 1`, "the sound's layer drawn at opacity 1")

	// ── sound: the cover, blurred, behind three centred controls ────────
	mark("sound")
	const sound = await page.eval(`(() => {
		const top = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
		const cover = top?.querySelector(".cover")
		const transport = top?.querySelector(".transport")
		const buttons = [...(transport?.querySelectorAll("button") ?? [])]
		const vp = { w: innerWidth, h: innerHeight }
		const box = (el) => {
			const r = el.getBoundingClientRect()
			return { x: r.x, y: r.y, w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 }
		}
		const at = document.elementFromPoint(vp.w / 2, vp.h / 2)
		return {
			mode: top?.dataset.vidniMode ?? "",
			cover: cover && { src: cover.currentSrc, natural: cover.naturalWidth, filter: getComputedStyle(cover).filter, ...box(cover) },
			buttons: buttons.map(box),
			go: transport?.querySelector(".go") ? box(transport.querySelector(".go")) : null,
			behind:
				!!cover &&
				!!transport &&
				[...top.children].indexOf(cover) < [...top.children].indexOf(transport) &&
				!!at &&
				!!at.closest(".transport"),
			viewport: vp,
		}
	})()`)
	add("a_sound_is_shown", sound.mode === "sound", `the top layer is ${sound.mode || "not there"}`)
	add(
		"the_cover_is_the_records_real_picture",
		!!sound.cover && sound.cover.natural > 0 && sound.cover.src.includes(records.first),
		sound.cover ? `cover ${sound.cover.src} natural ${sound.cover.natural}` : "no cover",
	)
	add(
		"the_cover_is_blurred",
		!!sound.cover && /blur\(48px\)/.test(sound.cover.filter),
		`the cover's filter is ${sound.cover?.filter}`,
	)
	add(
		"the_cover_is_behind_the_controls",
		sound.behind,
		"the element at the room's centre is the transport (the cover is under it)",
	)
	const three = sound.buttons.length === 3
	const centre = three
		? (Math.min(...sound.buttons.map((b) => b.x)) + Math.max(...sound.buttons.map((b) => b.x + b.w))) / 2
		: 0
	const middle = three && sound.buttons.every((b) => b.cy > sound.viewport.h / 3 && b.cy < (2 * sound.viewport.h) / 3)
	add(
		"three_controls_in_the_middle",
		three && Math.abs(centre - sound.viewport.w / 2) <= 6 && middle,
		`${sound.buttons.length} controls, group centre ${centre.toFixed(1)} vs the room's ${(sound.viewport.w / 2).toFixed(1)}; ` +
			`${middle ? "all in the middle third" : "a control is outside the middle third"}`
	)
	add(
		"the_transport_is_centred",
		!!sound.go &&
			Math.abs(sound.go.cx - sound.viewport.w / 2) <= 6 &&
			Math.abs(sound.go.cy - sound.viewport.h / 2) <= 6,
		sound.go ? `the middle control is at ${sound.go.cx.toFixed(1)},${sound.go.cy.toFixed(1)}` : "no middle control",
	)
	const cover_hit = (page.responses ?? []).find((r) => sound.cover && r.url === sound.cover.src)
	const cover_mime = cover_hit?.contentType || cover_hit?.mimeType || ""
	add(
		"the_cover_came_back_an_image",
		/image\/webp/.test(cover_mime),
		`the cover's response is '${cover_mime || "no response"}'`,
	)
	evidence(`sound-${size.name}`, {
		cover: sound.cover?.src,
		cover_bytes: cover_mime,
		filter: sound.cover?.filter,
		buttons: sound.buttons.map((b) => ({ x: +b.cx.toFixed(1), y: +b.cy.toFixed(1) })),
		group_centre: +centre.toFixed(1),
		room_centre: sound.viewport.w / 2,
		viewport: sound.viewport,
	})
	console.log(
		`[pixels]   vidni-web sound ${size.name}: ${sound.mode}, cover ${sound.cover?.natural}px ` +
			`'${cover_mime}', filter ${sound.cover?.filter}, ` +
			`${sound.buttons.length} controls centred ${centre.toFixed(1)} of ${sound.viewport.w}`,
	)
	await shoot("sound", size)

	// ── the fade ────────────────────────────────────────────────────────
	mark("fade")
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "no-preference" }],
	})
	await sleep(300)
	const a_px = pixels(await page.screenshot())
	await hold(hand, { id: records.second, title: "the second" })
	await play_this(hand)
	await wait_for(
		page,
		`(${TOP_COVER}).includes(${JSON.stringify(records.second)})`,
		"the second record's layer",
	)
	await sleep(1000)
	const mid_opacity = await page.eval(TOP_OPACITY)
	await shoot("fade-mid", size)
	const mid_px = pixels(await page.screenshot())
	await sleep(2000)
	const end_opacity = await page.eval(TOP_OPACITY)
	const b_px = pixels(await page.screenshot())
	await shoot("fade-landed", size)
	add(
		"mid_is_between",
		mid_opacity !== null && mid_opacity > 0 && mid_opacity < 1,
		`the arriving layer's opacity at ~1 s is ${mid_opacity}`,
	)
	add("landed_is_one", end_opacity === 1, `at ~3 s the arriving layer's opacity is ${end_opacity}`)
	add(
		"the_middle_is_between_the_ends",
		mid_px.mean > Math.min(a_px.mean, b_px.mean) && mid_px.mean < Math.max(a_px.mean, b_px.mean),
		`means: first ${a_px.mean.toFixed(1)}, mid ${mid_px.mean.toFixed(1)}, landed ${b_px.mean.toFixed(1)}`,
	)
	evidence(`fade-${size.name}`, {
		first_mean: +a_px.mean.toFixed(2),
		mid_mean: +mid_px.mean.toFixed(2),
		landed_mean: +b_px.mean.toFixed(2),
		mid_opacity,
		landed_opacity: end_opacity,
	})
	console.log(
		`[pixels]   vidni-web fade ${size.name}: opacity mid ${mid_opacity}, landed ${end_opacity}; ` +
			`mean ${a_px.mean.toFixed(1)} → ${mid_px.mean.toFixed(1)} → ${b_px.mean.toFixed(1)}`,
	)

	// ── a note, and a video ─────────────────────────────────────────────
	mark("note")
	// A note and a video are one frame's arrival (the cut), as in the `vidni`
	// walk's own `cut` step: motion is the fade's deliberate exception above, and
	// a shot of a note at opacity 0.05 is a shot of the cover it replaced.
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "reduce" }],
	})
	await hold(hand, { id: records.note.id, kind: "note", title: records.note.title })
	await play_this(hand)
	await wait_for(
		page,
		`document.querySelector('.vidni .layer[data-vidni-layer="top"] .note h1')?.textContent === ${JSON.stringify(records.note.title)}`,
		"the note's title",
	)
	await wait_for(page, `(${TOP_OPACITY}) === 1`, "the note's layer drawn at opacity 1")
	await sleep(100)
	const note = await page.eval(`(() => {
		const top = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
		const h1 = top.querySelector(".note h1")
		const p = top.querySelector(".note p")
		const all = document.querySelector(".vidni").innerText
		return {
			mode: top.dataset.vidniMode,
			title: h1?.textContent ?? "",
			body: p?.textContent ?? "",
			title_count: [...document.querySelectorAll(".vidni .note h1")].filter((n) => n.textContent === ${JSON.stringify(records.note.title)}).length,
			props_drawn: /\bid:\s/.test(all),
			font: p ? parseFloat(getComputedStyle(p).fontSize) : 0,
			viewport: { w: innerWidth, h: innerHeight },
		}
	})()`)
	add("a_note_is_shown", note.mode === "note", `the top layer is ${note.mode || "not there"}`)
	add(
		"the_title_is_line_one",
		note.title === records.note.title && note.title_count === 1,
		`title "${note.title}" ×${note.title_count}`,
	)
	add("the_body_is_under_it", note.body.includes("The power went at 2 a.m."), `body "${note.body.slice(0, 60)}"`)
	add("the_props_block_is_not_drawn", !note.props_drawn, "no `id:` line is on the screen")
	add(
		"the_body_is_reading_size",
		note.font >= Math.max(16, note.viewport.w / 80),
		`${note.font}px on a ${note.viewport.w}px room (wants ≥ ${Math.max(16, note.viewport.w / 80).toFixed(0)})`,
	)
	evidence(`note-${size.name}`, { title: note.title, title_count: note.title_count, font_px: note.font })
	console.log(
		`[pixels]   vidni-web note ${size.name}: ${note.mode}, title "${note.title}" ×${note.title_count}, ` +
			`body ${note.font}px, props drawn ${note.props_drawn}`,
	)
	await shoot("note", size)

	mark("video")
	await hold(hand, { id: records.clip, kind: "video", title: "the walk's clip" })
	await play_this(hand)
	await wait_for(
		page,
		`(() => { const v = document.querySelector(".vidni video"); return !!v && !!v.currentSrc })()`,
		"the video's one element",
		30000,
	)
	await wait_for(page, `(${TOP_OPACITY}) === 1`, "the video's layer drawn at opacity 1")
	await sleep(600)
	const video = await page.eval(`(() => {
		const vids = [...document.querySelectorAll("video")]
		const v = vids[0]
		const r = v?.getBoundingClientRect()
		return {
			count: vids.length,
			src: v?.currentSrc ?? "",
			mode: document.querySelector('.vidni .layer[data-vidni-layer="top"]')?.dataset.vidniMode ?? "",
			box: r && { w: r.width, h: r.height },
			viewport: { w: innerWidth, h: innerHeight },
			controls: document.querySelectorAll('.vidni .layer[data-vidni-layer="top"] .transport button').length,
		}
	})()`)
	const video_hit = (page.responses ?? []).find((r) => r.url === video.src)
	const video_mime = video_hit?.contentType || video_hit?.mimeType || ""
	add("a_video_is_shown", video.mode === "video", `the top layer is ${video.mode || "not there"}`)
	add("the_one_element", video.count === 1, `${video.count} <video> elements on the page`)
	add("the_video_came_back_a_video", /video\//.test(video_mime), `the element's response is '${video_mime || "no response"}'`)
	add(
		"the_video_is_full_bleed",
		!!video.box &&
			Math.abs(video.box.w - video.viewport.w) <= 1 &&
			Math.abs(video.box.h - video.viewport.h) <= 1,
		video.box ? `${video.box.w.toFixed(0)}x${video.box.h.toFixed(0)} in ${video.viewport.w}x${video.viewport.h}` : "no box",
	)
	add("the_video_has_the_three_controls", video.controls === 3, `${video.controls} controls`)
	evidence(`video-${size.name}`, { src: video.src, bytes: video_mime, box: video.box })
	console.log(
		`[pixels]   vidni-web video ${size.name}: ${video.count} element, ${video_mime || "no response"}, ` +
			`${video.box?.w.toFixed(0)}x${video.box?.h.toFixed(0)}`,
	)
	await shoot("video", size)

	// ── a cue addressed to a device that is a hand is refused ───────────
	mark("refused")
	// A pose replicates to nobody, so the picker cannot promise a list of
	// screens: a `stage` row left by a device since made a hand is still offered,
	// and **the named device refuses** (§2). The page is a *virtual* device —
	// it answers the pose word and its name without writing the origin's keys —
	// so this last step does not take the word the settings row kept.
	const stale = await open_page(ctx.browser)
	await stale.set_viewport({ width: 1200, height: 800, touch: true })
	await be_virtual(stale, { device: STALE, screen: true })
	await stale.goto(`${base}/app`)
	await wait_for(stale, `!!document.querySelector(".vidni svg.gear")`, "the stale screen's pose")
	// Its stage echo is a socket write, and a write queued behind a dial is lost by
	// the reload below — the row has to *land* to be a stale row a picker offers.
	await sleep(2000)
	await be_virtual(stale, { device: STALE, screen: false })
	await stale.goto(`${base}/app`)
	await wait_for(stale, `!!document.querySelector("#island > *")`, "the same page as a hand")
	await foreground(page)
	await pick_screen(hand, STALE)
	await wait_for(
		hand,
		`${CAST_STATUS}.includes("This device is a hand")`,
		"the device that is a hand refusing",
	)
	const refused_said = await hand.eval(CAST_STATUS)
	add("a_hand_refuses", refused_said.includes("This device is a hand"), `the casting hand says "${refused_said}"`)
	evidence(`refused-${size.name}`, { hand: refused_said })
	console.log(`[pixels]   vidni-web refused ${size.name}: "${refused_said}"`)

	if (bad.length) throw new Error(`vidni-web, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}
