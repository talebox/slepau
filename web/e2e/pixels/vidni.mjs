/**
 * Pixels: **the screen pose and its fade** (`docs/vidni.md` §3, §5.2, §5.6) —
 * `shoot.mjs`'s own walk for slice 2.
 *
 * A browser is never a screen (§1), so the word is what a shot sets: the flow
 * writes `talebox:pose = "screen"` into `localStorage` *before the shell's
 * bundle boots*, and the pose store obeys it. Nothing here needs a television.
 *
 * The sound is seeded **in the page, not the box**: the shell's one store is
 * reached through the bundle's own `parcelRequire` and handed an item (a data:
 * WAV for the element, a solid `data:` picture for the cover), which is the
 * same `@stores/sound::play` the app calls. No second element is invented and
 * no record is uploaded — slide 3's cue is what will fill this in the field.
 *
 * Checkpoints, one throw at the end of each size's walk:
 *
 *   idle         the darkroom's ground, one gear path drawn (a non-empty `d`)
 *                centred within a few px of the viewport, **zero** tappable
 *                things under the screen root, and the shot is *not blank*:
 *                bright pixels above 1% and the corners the darkroom's black.
 *   fade-mid     with motion allowed, ~1 s into a record change: the arriving
 *                layer's opacity is strictly between 0 and 1, and the shot's
 *                mean luminance is between the two landed ends' — a single end's
 *                shot would pass with no fade at all.
 *   fade-landed  at 3 s: opacity 1.
 *   fade-cut     the same change under `prefers-reduced-motion: reduce` at 1 s:
 *                opacity 1 — the cut.
 */
import { inflateSync } from "node:zlib"

/** The flow(s) this module drives; `shoot.mjs` dispatches on the name. */
export const VIDNI_FLOWS = ["vidni"]

/** The pose's own elements, measured and kept in `measurements.json`. */
export const VIDNI_NAMED = [
	".vidni",
	".vidni svg.gear",
	".vidni svg.gear path",
	".vidni .stage",
	'.vidni .layer[data-vidni-layer="top"]',
	'.vidni .layer[data-vidni-layer="leaving"]',
	".vidni .cover",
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

/** Two seconds of a quiet tone, base64 — a body the one element can decode. */
function wav_data(seconds = 2, rate = 8000, tone = 220) {
	const n = seconds * rate
	const samples = Buffer.alloc(n * 2)
	for (let i = 0; i < n; i++)
		samples.writeInt16LE(Math.round(Math.sin((2 * Math.PI * tone * i) / rate) * 0.2 * 32767), i * 2)
	const head = Buffer.alloc(44)
	head.write("RIFF", 0)
	head.writeUInt32LE(36 + samples.length, 4)
	head.write("WAVE", 8)
	head.write("fmt ", 12)
	head.writeUInt32LE(16, 16)
	head.writeUInt16LE(1, 20)
	head.writeUInt16LE(1, 22)
	head.writeUInt32LE(rate, 24)
	head.writeUInt32LE(rate * 2, 28)
	head.writeUInt16LE(2, 32)
	head.writeUInt16LE(16, 34)
	head.write("data", 36)
	head.writeUInt32LE(samples.length, 40)
	return `data:audio/wav;base64,${Buffer.concat([head, samples]).toString("base64")}`
}

/** A solid cover at one grey — the fade needs ends whose luminance differ. */
function cover(grey) {
	const svg =
		`<svg xmlns="http://www.w3.org/2000/svg" width="500" height="500">` +
		`<rect width="500" height="500" fill="${grey}"/></svg>`
	return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

const DARK = { id: "vidni-a", title: "first", src: wav_data(2, 8000, 220), kind: "audio", artwork: cover("#141414") }
const LIGHT = { id: "vidni-b", title: "second", src: wav_data(2, 8000, 330), kind: "audio", artwork: cover("#ededed") }
const MID = { id: "vidni-c", title: "third", src: wav_data(2, 8000, 440), kind: "audio", artwork: cover("#7a7a7a") }

/**
 * Reach the shell's one sound store in the page. Parcel registers each module
 * behind a short id; the sound module is the one whose factory holds
 * `data-sound-roost`, and the id is the registration call immediately before it.
 * Every build hashes the bundle, so nothing here is pinned to a filename — only
 * to the store's own marker.
 */
const FIND_STORE = `(() => {
	if (window.__vidni_sound) return window.__vidni_sound;
	const key = Object.keys(window).find((k) => /^parcelRequire/.test(k));
	if (!key) throw new Error("no parcel runtime on the page");
	const req = window[key];
	return { req };
})()`

const SEED = `(async () => {
	const found = ${FIND_STORE};
	const req = found.req || null;
	if (found.play) { window.__vidni_sound = found; return true }
	const scripts = [...document.scripts].map((s) => s.src).filter(Boolean);
	for (const src of scripts) {
		const text = await (await fetch(src)).text();
		const at = text.indexOf("data-sound-roost");
		if (at < 0) continue;
		const ids = [...text.slice(0, at).matchAll(/[A-Za-z_$][\\w$]*\\("([^"]+)",function\\(/g)];
		if (!ids.length) continue;
		window.__vidni_sound = req(ids[ids.length - 1][1]);
		return true;
	}
	throw new Error("the sound store is not in a loaded bundle");
})()`

const PLAY = (item) => `(async () => {
	await ${SEED};
	await window.__vidni_sound.play(${JSON.stringify(item)});
	return true;
})()`

const TOP_OPACITY = `(() => {
	const el = document.querySelector('.vidni .layer[data-vidni-layer="top"]');
	return el ? Number(getComputedStyle(el).opacity) : null;
})()`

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

/** Drive one size. */
export async function drive_vidni(flow, page, size, shoot, ctx = {}) {
	if (flow !== "vidni") throw new Error(`no vidni walk named ${flow}`)
	const base = ctx.base
	if (!base) throw new Error("vidni needs the stack's base url")
	const evidence = ctx.evidence ?? (() => {})
	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}

	await page.set_viewport(size)
	// **The word, before the bundle boots** (§1's browser spelling): a browser
	// is never a screen unless it is told to be one, and this is what a shot
	// sets. Installed on every new document so a reload is the same device.
	await page.cmd("Page.addScriptToEvaluateOnNewDocument", {
		source: `try { localStorage.setItem("talebox:pose", "screen") } catch (e) {}`,
	})
	await page.goto(`${base}/app`)
	await wait_for(page, `!!document.querySelector(".vidni svg.gear")`, "the screen pose's gear")
	await page.settle()

	// ── idle: black, the machine's gear, nothing else ──────────────────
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
	add(
		"the_darkroom_ground",
		!!idle.stage_bg &&
			idle.stage_bg === idle.body_bg &&
			(idle.oklch ? idle.light <= 0.3 : idle.light <= 64),
		`stage ${idle.stage_bg} (lightness ${idle.light}), body ${idle.body_bg}`,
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

	// ── the fade: two ends and a middle ────────────────────────────────
	// Motion is the lane's deliberate exception: `cdp.mjs` turns reduced motion
	// **on** for every flow, and a fade wanted must be switched back.
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "no-preference" }],
	})
	await page.eval(PLAY(DARK))
	await wait_for(page, `!!document.querySelector('.vidni .layer[data-vidni-layer="top"]')`, "the first sound")
	await wait_for(page, `${TOP_OPACITY} === 1`, "the first layer landed")
	await sleep(300)
	const a_px = pixels(await page.screenshot())
	await shoot("fade-first", size)

	// the change: a new record arrives as a new layer at opacity 0
	await page.eval(PLAY(LIGHT))
	await wait_for(
		page,
		`!!document.querySelectorAll('.vidni .layer').length >= 1 && !!document.querySelector('.vidni .layer[data-vidni-layer="top"]')`,
		"the second sound's layer",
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
	add(
		"landed_is_one",
		end_opacity === 1,
		`at ~3 s the arriving layer's opacity is ${end_opacity}`,
	)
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
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "reduce" }],
	})
	await page.eval(PLAY(MID))
	await wait_for(page, `!!document.querySelector('.vidni .layer[data-vidni-layer="top"]')`, "the cut's layer")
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

	if (bad.length) throw new Error(`vidni, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}
