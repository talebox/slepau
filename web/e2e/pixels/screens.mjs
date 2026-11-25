#!/usr/bin/env node
/**
 * Pixels: **the screens panel** (`web/apps/talebox/ScreensPanel.svelte`) — the one
 * component in its two densities, at the three widths the owner asked for.
 *
 * `screens-panel` is `shoot.mjs`'s own walk for the panel, and it is deliberately
 * small: the component's *rules* are `apps/talebox/cast.test.js`'s and
 * `apps/talebox/screens.test.js`'s; what a picture is owed here is the two
 * shapes a person actually meets —
 *
 *   popup   the machine's corner card, `mode="popup"`, opened by the room's
 *           one sound row (`ScreenRow`'s cast glyph, `$door$`): the screen this
 *           hand is on keeps the bar's strip, and the others are their names,
 *           their state and their home;
 *   panel   `mode="panel"`, mounted inline in `/app/auth/account` (the temporary
 *           one-line mount this run's branch makes and reverts — the real one
 *           lands after the account page's own rewrite merges): the same rows,
 *           with the whole truth beside each and every press inline.
 *
 * The ground is real: three browser pages that say `talebox:pose = "screen"`
 * (`pair.mjs::be`), so the box lists them (`Chunk::Stages`); one hand page that
 * holds a real wav (landed through kurji's own upload door) and casts it to the
 * kitchen; a picture presented on the hall; the porch left holding nothing —
 * which is what *inactive* means here (the box has no device directory, see the
 * component's doc). Screens are separate **browser contexts** so their
 * `localStorage` pose cannot overwrite the hand's.
 *
 * **The states the walk shoots**, not only the two densities: the name prompt
 * (a pick that attaches before anyone named the screen), the card after a
 * let-go (`Detached — the screen keeps playing.`), and the panel **after a
 * press on one of its own rows** — the panel is a control, not a listing, so
 * the screen this hand is on draws the bar's strip in place.
 *
 * Every press is a real press on the panel's own controls, not a store seeded
 * behind it: the pick, the name field (the pointer's road, `docs/vidni.md`
 * §7.13), the Cast on the attached row, the present on the hall.
 */
import { crc32, deflateSync } from "node:zlib"
import { writeFileSync } from "node:fs"
import { join } from "node:path"
import { open_page, wait_for } from "./cdp.mjs"
import { be } from "./pair.mjs"
import { upload } from "./seed.mjs"

/** The flow(s) this module drives; `shoot.mjs` dispatches on the name. */
export const SCREENS_FLOWS = ["screens-panel"]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** A hand holds a record without hearing it: the parcel runtime, the store's own
 *  module, and a paused element — the same door `vidni.mjs` uses. */
const SEED = `(async () => {
	if (window.__screens_sound) return true
	const key = Object.keys(window).find((k) => /^parcelRequire/.test(k))
	if (!key) throw new Error("no parcel runtime on the page")
	const req = window[key]
	for (const src of [...document.scripts].map((s) => s.src).filter(Boolean)) {
		const text = await (await fetch(src)).text()
		const at = text.indexOf("data-sound-roost")
		if (at < 0) continue
		const ids = [...text.slice(0, at).matchAll(/[A-Za-z_$][\\w$]*\\("([^"]+)",function\\(/g)]
		if (!ids.length) continue
		window.__screens_sound = req(ids[ids.length - 1][1])
		return true
	}
	throw new Error("the sound store is not in a loaded bundle")
})()`

const PLAY = (item) => `(async () => {
	await ${SEED}
	await Promise.race([
		window.__screens_sound.play(${JSON.stringify(item)}),
		new Promise((r) => setTimeout(r, 3000)),
	])
	// the hand holds it; a paused element keeps the item and cannot retire it
	window.__screens_sound.pause()
	return true
})()`

/** **A record the hand holds**, on the same store door a page's own play takes. */
const hold = (page, item) => page.eval(PLAY(item))

/** **The card's door** — the room's own sound row, the cast glyph `$door$` draws
 *  (`ScreenRow`'s `cast`, `on:cast={toggle_card}`). A card already up is left
 *  alone. */
async function open_cast(page) {
	if (await page.eval(`!!document.querySelector("[data-cast-card]")`)) return true
	const clicked = await page.eval(`(() => {
		const b = document.querySelector('[data-local] .go[aria-label^="Cast"], .corner-stack .go[aria-label^="Cast"]')
		if (!b) return null
		b.click()
		return b.getAttribute("aria-label")
	})()`)
	if (!clicked)
		throw new Error(`no cast door on the hand's room: ${await page.eval("document.body.innerText.slice(0,400)")}`)
	await wait_for(page, `!!document.querySelector("[data-cast-card]")`, "the screens card", 25000)
	return true
}

/** A real press, then characters into the field a press put the focus in. */
async function type_into(page, selector, text) {
	await page.click(selector)
	await page.eval(`document.querySelector(${JSON.stringify(selector)}).select?.()`)
	await page.type(text)
	const typed = await page.eval(`document.querySelector(${JSON.stringify(selector)})?.value ?? ""`)
	if (typed !== text) throw new Error(`the field says "${typed}" (want "${text}")`)
}

/** **What both pages were saying**, for a failure that names its step: the
 *  screen's layers and media, and the hand's card — the same sentence
 *  `vidni.mjs::where` prints, with the panel's own hooks. */
async function where(hand, screen, { base = "", device = "" } = {}) {
	const at_screen = await screen
		.eval(`(() => ({
			href: location.href,
			title: document.title,
			mark: window.__screens_mark ?? null,
			pose: document.body.getAttribute("data-vidni") ?? "",
			layers: [...document.querySelectorAll(".vidni .layer")].map((l) => l.dataset.vidniMode + ":" + l.dataset.vidniLayer),
			images: [...document.querySelectorAll(".vidni img, .vidni video")].map((e) => ({ cls: e.className, src: e.currentSrc || e.src })),
			bed: document.querySelector("[data-sound]") ? { src: document.querySelector("[data-sound]").currentSrc, paused: document.querySelector("[data-sound]").paused, time: document.querySelector("[data-sound]").currentTime } : null,
			text: (document.querySelector(".vidni")?.innerText ?? document.body.innerText).slice(0, 240),
			html: document.body.innerHTML.slice(0, 240),
			errors: (window.__errors || []).slice(0, 4),
		}))()`)
		.catch((why) => ({ why: String(why) }))
	const at_hand = await hand
		.eval(`(() => ({
			card: document.querySelector("[data-screens-panel]")?.innerText ?? "(no card)",
			attached: document.querySelector("[data-screens-panel]")?.getAttribute("data-cast-attached") ?? "",
			device: document.querySelector("[data-screens-panel]")?.getAttribute("data-cast-device") ?? "",
			played: !!document.querySelector("[data-cast-play]"),
			present: !!document.querySelector("[data-cast-present]"),
			disabled: [...document.querySelectorAll("[data-screens-panel] button")].map((b) => (b.disabled ? b.textContent.trim() : "")).filter(Boolean),
			sending: document.querySelector("[data-cast-sending]")?.textContent ?? "",
			over: document.querySelector("[data-cast-over]")?.getAttribute("data-cast-over") ?? "",
			pending: document.querySelector("[data-cast-pending]")?.getAttribute("data-cast-pending") ?? "",
			strip: document.querySelector("[data-cast-strip]")?.outerHTML.slice(0, 300) ?? "",
			said: document.querySelector("[data-screens-said]")?.textContent ?? "",
			errors: (window.__errors || []).slice(0, 4),
		}))()`)
		.catch((why) => ({ why: String(why) }))
	const wire =
		base && device
			? await hand
					.eval(`(async () => {
					const one = await fetch(${JSON.stringify(base + "/chunk/stage/")} + encodeURIComponent(${JSON.stringify(device)}))
					const list = await fetch(${JSON.stringify(base + "/chunk/stage")})
					return { one: [one.status, (await one.text()).slice(0, 400)], list: [list.status, (await list.text()).slice(0, 700)] }
				})()`)
					.catch((why) => ({ why: String(why) }))
			: null
	return `--- screen: ${JSON.stringify(at_screen)}\n--- hand: ${JSON.stringify(at_hand)}${wire ? `\n--- box: ${JSON.stringify(wire)}` : ""}`
}

/** **The panel's one-line mount proof**: the account page carries it (this run
 *  adds the section, and reverts it before the commit — the page's own rewrite
 *  is another branch's). */
async function panel_up(page, base) {
	await page.goto(`${base}/app/auth/account`)
	await wait_for(
		page,
		`!!document.querySelector('[data-screens-panel][data-screens-mode="panel"]')`,
		"the account page's inline panel",
		60000,
	)
	await wait_for(
		page,
		`document.querySelectorAll("[data-screens-panel] [data-cast-screen]").length > 0`,
		"the panel's screen rows",
		45000,
	)
	await page.eval(
		`document.querySelector('[data-screens-panel][data-screens-mode="panel"]').scrollIntoView({ block: "center" })`,
	)
	await page.settle()
}

/** **The pixels of one row, as a fact**: the name, the words beside it and the
 *  press set — the sentence a reader of the picture is owed. */
const PANEL = `(() => {
	const root = document.querySelector('[data-screens-panel]')
	if (!root) return null
	const rows = [...root.querySelectorAll("[data-cast-screen]")].map((row) => ({
		device: row.getAttribute("data-cast-screen"),
		name: (row.querySelector(".who, .name")?.textContent ?? "").trim(),
		state: (row.querySelector(".what")?.textContent ?? "").trim(),
		home: (row.querySelector("[data-cast-home-said], [data-cast-row-home]")?.textContent ?? "").trim(),
		idle: row.classList.contains("idle"),
		clock: (row.querySelector("[data-screens-clock], [data-cast-clock]")?.textContent ?? "").trim(),
		title: (row.querySelector("[data-screens-title], [data-cast-title]")?.textContent ?? "").trim(),
		facts: (row.querySelector("[data-screens-facts]")?.innerText ?? "").trim(),
		held: (row.querySelector("[data-cast-held]")?.textContent ?? "").trim(),
		presses: [...row.querySelectorAll("button, summary")].map((b) => b.textContent.trim()).filter(Boolean),
		box: (() => { const r = row.getBoundingClientRect(); return { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) } })(),
	}))
	const box = root.getBoundingClientRect()
	return {
		mode: root.getAttribute("data-screens-mode"),
		rows,
		root: { x: Math.round(box.x), y: Math.round(box.y), w: Math.round(box.width), h: Math.round(box.height) },
		doc: { scrollW: document.documentElement.scrollWidth, clientW: document.documentElement.clientWidth },
		errors: (window.__errors || []).slice(0, 4),
	}
})()`

/** One record's own PNG, small and deterministic — the hall's still. */
function png(width, height, px) {
	const stride = width * 3 + 1
	const raw = Buffer.alloc(stride * height)
	for (let y = 0; y < height; y++) {
		const row = y * stride
		raw[row] = 0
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
	ihdr[8] = 8
	ihdr[9] = 2
	return Buffer.concat([
		Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
		chunk("IHDR", ihdr),
		chunk("IDAT", deflateSync(raw, { level: 9 })),
		chunk("IEND", Buffer.alloc(0)),
	])
}

/** A real four-second wav — a bed with a clock and a length, not a colour field. */
function wav(seconds = 4, rate = 8000) {
	const n = seconds * rate
	const buf = Buffer.alloc(44 + n * 2)
	buf.write("RIFF", 0)
	buf.writeUInt32LE(36 + n * 2, 4)
	buf.write("WAVE", 8)
	buf.write("fmt ", 12)
	buf.writeUInt32LE(16, 16)
	buf.writeUInt16LE(1, 20)
	buf.writeUInt16LE(1, 22)
	buf.writeUInt32LE(rate, 24)
	buf.writeUInt32LE(rate * 2, 28)
	buf.writeUInt16LE(2, 32)
	buf.writeUInt16LE(16, 34)
	buf.write("data", 36)
	buf.writeUInt32LE(n * 2, 40)
	for (let i = 0; i < n; i++)
		buf.writeInt16LE(Math.round(Math.sin((2 * Math.PI * 220 * i) / rate) * 3000), 44 + i * 2)
	return buf
}

let media = null
/** **Was a size walked in this run?** — the box's roster is a freshness window,
 *  not a directory (`docs/vidni.md` §7.1): a screen's row stays listed for 45 s
 *  after its last beat, and this walk closes a size's three screen pages before
 *  the next size's pictures. The pause is that window, so the next picture lists
 *  the screens this run is about and not the last walk's too. */
let walked = false
/** Land the two records once per run, through the door a person's drop takes. */
async function corpus({ base, token }) {
	if (media) return media
	const sound = await upload(base, token, "evening_song.wav", wav())
	const picture = await upload(
		base,
		token,
		"evening_light.png",
		png(480, 300, (x, y) => [40 + ((x * 200) / 480) | 0, 60 + ((y * 120) / 300) | 0, 150]),
	)
	media = { sound, picture }
	return media
}

/** **One size's walk.** `page` is the hand (the page every shot is of); the
 *  screens are extra pages of their own. */
export async function drive_screens(flow, page, size, shoot, ctx = {}) {
	if (flow !== "screens-panel") throw new Error(`no screens walk named ${flow}`)
	const base = ctx.base
	if (!base) throw new Error("screens-panel needs the stack's base url")
	if (!ctx.browser) throw new Error("screens-panel needs the browser (a hand's room is real screens)")
	const token = ctx.token
	const out = ctx.out
	const evidence = ctx.evidence ?? (() => {})
	const records = await corpus({ base, token })

	// **the last size's screens have to leave the roster** (see `walked`)
	if (walked) await sleep(46_000)
	walked = true

	// **A name per size** (§7.4): the box keeps a screen's row and its durable
	// name for the run's life, so two sizes sharing a device would show one
	// walk's kitchen in the other's panel.
	const KITCHEN = `nunup-batum-${size.width}`
	const HALL = `nunup-batun-${size.width}`
	const PORCH = `nunup-babup-${size.width}`
	const HAND = `hahad-bodok-${size.width}`

	const screens = []
	/** A screen is a page of its own — its own context, so its `talebox:pose`
	 *  word does not overwrite the hand's (`cdp.mjs::open_page`'s `context`). */
	async function screen_up(device) {
		const screen = await open_page(ctx.browser, { context: true })
		await screen.cmd("Network.setCookie", {
			name: "auth",
			value: token,
			url: base + "/",
			path: "/",
			secure: false,
		})
		await screen.set_viewport({ width: 960, height: 600 })
		await be(screen, { device, screen: true })
		await screen.goto(`${base}/app`)
		await wait_for(screen, `!!document.querySelector(".vidni svg.gear")`, `the screen ${device}`, 60000)
		await screen.eval(`window.__screens_mark = Date.now(); document.title`)
		screens.push(screen)
		return screen
	}

	const kitchen = await screen_up(KITCHEN)
	const hall = await screen_up(HALL)
	const porch = await screen_up(PORCH)

	/** **A box as a picture's clip**, in the viewport's own pixels: the card can
	 *  scroll, and a clip that sticks out of the window is not a screenshot at all
	 *  (`Page.captureScreenshot` refuses it). */
	const clip_of = (box) => ({
		x: Math.max(0, Math.floor(box.x)),
		y: Math.max(0, Math.floor(box.y)),
		width: Math.max(1, Math.ceil(Math.min(box.w, size.width - Math.max(0, box.x)))),
		height: Math.max(1, Math.ceil(Math.min(box.h, size.height - Math.max(0, box.y)))),
	})
	/** **One state, as a picture and as facts** — the card cropped beside the
	 *  window shot, and the rows the expression above reads. */
	async function snap(name) {
		await page.settle()
		await shoot(name, size)
		const box = await page.at("[data-screens-panel]")
		if (box)
			writeFileSync(
				join(out, "screens-panel", `${name}-card-${size.name}.png`),
				await page.screenshot(clip_of(box)),
			)
		const seen = await page.eval(PANEL)
		evidence(`${name}-${size.name}`, seen)
		console.log(
			`[pixels]   screens ${name} ${size.name}: ${seen?.rows
				.map((r) => `${r.name || "?"}:${r.state}${r.idle ? " (idle)" : ""} [${r.presses.join("/")}]`)
				.join(" | ")}`,
		)
		return seen
	}

	// **the hand**, at the width this shot is about
	await page.set_viewport(size)
	await be(page, { device: HAND })
	await page.goto(`${base}/app`)
	await wait_for(page, `!!document.querySelector("#island > *")`, "the hand's shell", 60000)
	await page.settle()
	// **what the hand holds** (§7.2): while a screen is attached, `sound.play`
	// rides to that screen instead of the palm — so a record a *card* is to send
	// to the screen it is on is held while the hand is detached.
	await hold(page, {
		id: records.picture.id,
		src: `/kurji/kurji/${records.picture.id}`,
		kind: "raster",
		title: "Evening light",
	})
	await wait_for(page, `!!document.querySelector('[data-local] .go[aria-label^="Cast"]')`, "the room's cast door", 20000)

	// **§7.4's first half, once per screen**: an unnamed screen's pick attaches
	// it *and* opens the one field a pick cannot fill, so the card stays up while
	// the name is typed (`naming` is what re-opens it). Naming the last screen
	// first would leave no card to shoot with an attachment; naming three in a
	// row leaves the card up, the last pick attached, and every row named.
	async function named(device, name, { shot = "" } = {}) {
		await page.click(`[data-cast-screen="${device}"] .screen`)
		await wait_for(page, `!!document.querySelector("[data-cast-name-input]")`, `the ${name}'s name prompt`, 25000)
		if (shot) await snap(shot)
		await type_into(page, "[data-cast-name-input]", name)
		await page.click("[data-cast-name-save]")
		await wait_for(
			page,
			`document.querySelector('[data-cast-screen="${device}"] [data-cast-name]')?.textContent.trim() === ${JSON.stringify(name)}`,
			`the ${name}'s name on the row`,
			30000,
		)
		// **the press after a press waits its turn**: a write's latch disables
		// every button until the box answers, and the name's echo (the row) can
		// land a beat before that answer — the same beat a person takes
		await wait_for(
			page,
			`!document.querySelector("[data-screens-panel] button[disabled]")`,
			`the card between writes`,
			20000,
		)
	}

	await open_cast(page)

	// **the porch is named first and left holding nothing** — the *inactive* row
	await named(PORCH, "Porch")

	// **the hall, holding a picture**: the record the hand holds goes over the
	// screen it is on (`present`, §7.3), and the hall's own page proves it. This
	// pick is also §7.4's name prompt, shot before a character is typed.
	await named(HALL, "Hall", { shot: "naming" })
	await wait_for(page, `!!document.querySelector("[data-cast-present]")`, "the picture's Cast press", 20000)
	await page.click("[data-cast-present]")
	try {
		await wait_for(
			hall,
			`(() => {
				const im = document.querySelector(".vidni img.image, .vidni .picture img, .vidni .picture video")
				if (!im) return false
				return String(im.currentSrc || im.src || "").includes(${JSON.stringify(records.picture.id)})
			})()`,
			"the hall's picture",
			45000,
		)
	} catch (e) {
		writeFileSync(join(out, "screens-panel", "hall-failed.png"), await hall.screenshot())
		throw new Error(`${e.message}\n${await where(page, hall, { base, device: HALL })}`)
	}

	// **the card's rare acts are real presses** (§7.13's row 3): `More…`, then
	// `Detach` — the screen keeps its picture and the palm has its sound again.
	await page.click("[data-cast-more] summary")
	await page.click("[data-cast-detach]")
	await wait_for(page, `!!document.querySelector("[data-cast-detached]")`, "the detached sentence", 25000)

	// **the state a screen is in after a let-go** is shot from the panel, which
	// draws the rare acts inline (the card keeps them behind `More…`).

	// now detached, the wav stays in the palm — the record the kitchen will play
	await hold(page, {
		id: records.sound.id,
		src: `/kurji/kurji/${records.sound.id}`,
		kind: "audio",
		title: "Evening song",
	})
	await wait_for(
		page,
		`(document.querySelector("[data-cast-pin]")?.getAttribute("title") ?? "").includes("Evening song")`,
		"the wav is the hand's hold",
		25000,
	)

	// **the kitchen, playing the wav** — the record the hand holds takes the
	// bed's place (`play`, §7.2), and the hand is attached to it
	await named(KITCHEN, "Kitchen")
	// the record the hand holds goes to the screen it is on: the card's own Cast
	await page.click("[data-cast-play]")
	try {
		await wait_for(
			kitchen,
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && (v.currentSrc || "").includes(${JSON.stringify(records.sound.id)}) })()`,
			"the kitchen playing the wav",
			45000,
		)
		await wait_for(
			page,
			`(() => { const c = document.querySelector("[data-cast-clock]")?.textContent ?? ""; return /0:0[1-9] \\/ /.test(c) })()`,
			"the kitchen's clock on the card",
			45000,
		)
	} catch (e) {
		writeFileSync(join(out, "screens-panel", "kitchen-failed.png"), await kitchen.screenshot())
		throw new Error(`${e.message}\n${await where(page, kitchen, { base, device: KITCHEN })}`)
	}

	// **the popup**: the screen this hand is on keeps the bar's own drawing, the
	// other rows are their name, state and home.
	const popup = await snap("popup")

	// **the inline panel** — the account page's one-line mount
	await panel_up(page, base)
	const panel = await snap("panel")
	console.log(`[pixels]   screens panel ${size.name}: doc ${panel?.doc.scrollW}/${panel?.doc.clientW}`)
	if (panel && panel.doc.scrollW > panel.doc.clientW + 1)
		throw new Error(`the panel overflows ${size.name}: ${panel.doc.scrollW} > ${panel.doc.clientW}`)

	// **the panel is a control, not a listing** (§7.10): its row is the door, and
	// the press is the same one the card's picker takes (claim + attach). The
	// panel stays, and the screen this hand is on draws the bar's strip in place.
	await page.click(`[data-cast-screen="${KITCHEN}"] .screen`)
	await wait_for(
		page,
		`!!document.querySelector('[data-screens-panel][data-screens-mode="panel"] [data-cast-strip]')`,
		"the panel's here row",
		30000,
	)
	await snap("panel-attached")

	// **the let-go, from the panel**: the panel has the room, so the rare act is
	// inline rather than behind `More…` — and the sentence the old card owed a
	// detached screen stands on the row this panel picked last (§7.2).
	await page.click('[data-screens-panel][data-screens-mode="panel"] [data-cast-detach]')
	await wait_for(
		page,
		`!!document.querySelector('[data-screens-panel][data-screens-mode="panel"] [data-cast-detached]')`,
		"the panel's detached sentence",
		25000,
	)
	await snap("panel-detached")

	await sleep(200)
	for (const screen of screens) await screen.cmd("Page.close").catch(() => {})
}
