/**
 * Pixels: the **family player's two adoptions** — kurji's audio face and
 * tavla's band strip — for `shoot.mjs`.
 *
 * `@comps/Player.svelte` is the family's one audio player (the play room's
 * own, `apps/play/Answer.svelte` the reference caller). Two islands used to
 * hand-roll an `<audio>` element; this walk proves each adoption with the
 * same four facts, per size:
 *
 *   player_present   the family player is really there — `[data-play=player]`
 *                    with a box, wrapping a real media element (`<audio>` or the shell's
 *                    one `<video>`) with a `src` — not the browser's own controls
 *   transport_works  pressing its own ▶ ends in sound: the element leaves
 *                    `paused` and its `currentTime` moves
 *   clock_reading    the clock is the element's own — a real `m:ss`, never
 *                    `—:—`: the strip reads the *length* while paused and the
 *                    *head* while playing (the owner's sketch, `@comps/Player`),
 *                    and the viewer's ring keeps the pair `m:ss / m:ss`
 *   no_overflow      the document's own `scrollWidth` must not exceed its
 *                    `clientWidth` at either size
 *
 *   kurji-audio   the audio *stage* (`kurji/Media.svelte`'s `as === "audio"`):
 *                 the walk lands its own WAV through kurji's upload door, opens
 *                 the record's lightbox, presses the player, and shoots the
 *                 waveform-with-transport tile at 1600x1000 and 390x844.
 *   tavla-audio   the band's strip (`tavla/MediaBand.svelte`): the media
 *                 corpus' own `walk-theme.wav`, its length taken off the
 *                 player's bound `total` (never the element's
 *                 `loadedmetadata`), the transport pressed, the strip shot.
 *
 * Every failure is collected and thrown at the end of the size's walk, so a
 * red run still has the pictures.
 */
import { TAVLA } from "./tavla.mjs"
import { upload } from "./seed.mjs"

/** The kurji island's own route (`shoot.mjs`'s `ROOM`). */
const ROOM = "/app/kurji"

/** The flows this module drives; `shoot.mjs` dispatches on the name. */
export const AUDIO_FLOWS = ["kurji-audio", "tavla-audio"]

/**
 * The elements the two audio checkpoints' numbers are about, by the hooks the
 * markup itself carries. One list serves every audio checkpoint; an absent
 * selector is skipped, so a kurji picture and a tavla picture share it.
 */
export const AUDIO_NAMED = [
	// kurji: the stage's audio tile — the drawn ring, then the family transport
	".lightbox .stage-media .audio",
	".lightbox .stage-media .audio [data-scrub]",
	".lightbox .stage-media .audio [data-play=player]",
	".lightbox .stage-media .audio [data-play=player] .go",
	".lightbox .stage-media .audio [data-play=clock]",
	".lightbox .stage-media .audio [data-play=download]",
	// tavla: the band's strip — the name row and the same transport
	".media .audio",
	".media .audio .strip-name",
	".media .audio .strip-time",
	".media .audio [data-play=player]",
	".media .audio [data-play=player] .go",
	".media .audio [data-play=clock]",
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
				(errs ? `\n--- the page's own errors:\n  ${errs}` : "")
		)
	}
}

/**
 * A real WAV body, four seconds of a quiet 220 Hz tone — the record the kurji
 * walk opens. Sixteen-bit mono PCM at 24 kHz, header and all, so the door
 * reads it as `audio/wav` (`seed.mjs::mime_of`) and the browser decodes it
 * without a second thought.
 */
function wav_bytes(seconds = 4, rate = 24000) {
	const n = seconds * rate
	const data = Buffer.alloc(n * 2)
	for (let i = 0; i < n; i++) {
		const v = Math.round(Math.sin((2 * Math.PI * 220 * i) / rate) * 0.25 * 32767)
		data.writeInt16LE(v, i * 2)
	}
	const head = Buffer.alloc(44)
	head.write("RIFF", 0)
	head.writeUInt32LE(36 + data.length, 4)
	head.write("WAVE", 8)
	head.write("fmt ", 12)
	head.writeUInt32LE(16, 16)
	head.writeUInt16LE(1, 20) // PCM
	head.writeUInt16LE(1, 22) // mono
	head.writeUInt32LE(rate, 24)
	head.writeUInt32LE(rate * 2, 28) // byte rate
	head.writeUInt16LE(2, 32) // block align
	head.writeUInt16LE(16, 34) // bits per sample
	head.write("data", 36)
	head.writeUInt32LE(data.length, 40)
	return Buffer.concat([head, data])
}

/** The name the kurji walk's record wears, and the string its cell's title
 *  is found by. Kept stable so a kept stack gains one record per run, not one
 *  per size. */
const WAV = "night-shift-notes.wav"

/** The player's own state, read off the element it draws — the `<audio>` is
 *  the player's *sibling*, not its child (`@comps/Player.svelte`: the element
 *  is the engine, the `.player` div the chrome), so it is found in the
 *  player's own parent — plus the button's aria-label and the clock. */
const PLAYER_STATE = `(() => {
	const p = document.querySelector("[data-play=player]")
	const el = p && p.parentElement && p.parentElement.querySelector("audio, video")
	const go = p && p.querySelector("button.go")
	const clock = p && p.querySelector("[data-play=clock]")
	return p && {
		box: (() => { const r = p.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, right: r.right, bottom: r.bottom } })(),
		has_audio: !!el,
		src: el ? (el.getAttribute("src") || "") : null,
		paused: el ? el.paused : null,
		time: el ? el.currentTime : null,
		duration: el ? el.duration : null,
		ready: el ? el.readyState : null,
		go_label: go ? go.getAttribute("aria-label") : null,
		clock: clock ? (clock.textContent || "").trim() : null,
	}
})()`

/** The clock must read a real time: the strip's `m:ss` (the length while
 *  paused, the head while playing), or the ring's and the timeline's pair
 *  `m:ss / m:ss`. “—:—” and `unavailable` are the two answers this refuses. */
const CLOCK = /^\d+:\d\d(?: \/ \d+:\d\d)?$/

/**
 * Drive one audio flow, one size. `ctx` is shoot.mjs's own: the stack's base
 * url, the login token (the kurji walk lands its own record through the door),
 * and the media corpus' facts (the tavla walk's room).
 */
export async function drive_audio(flow, page, size, shoot, ctx = {}) {
	if (flow === "kurji-audio") return drive_kurji(page, size, shoot, ctx)
	if (flow === "tavla-audio") return drive_tavla(page, size, shoot, ctx)
	throw new Error(`no audio walk named ${flow}`)
}

/** Press the transport, and judge it by the element it drives. Shared by both
 *  walks — the player is one player. The click is a real one at the button's
 *  own box, never a `scrollIntoView` first: kurji's phone lightbox is a
 *  scrolling room whose inspector sheet rides up over a sticky stage, and
 *  centring the button would hide it under the sheet. */
async function press_player(page, add) {
	await page.eval(
		`(() => { const l = document.querySelector(".lightbox"); if (l) l.scrollTop = 0 })()`
	)
	const at = await page.eval(`(() => {
		const go = document.querySelector("[data-play=player] button.go")
		if (!go) return null
		const r = go.getBoundingClientRect()
		return { x: r.x + r.width / 2, y: r.y + r.height / 2 }
	})()`)
	if (at) await page.click_at(at.x, at.y)
	else await page.click_expr(`document.querySelector("[data-play=player] button.go")`)
	// The click is the gesture; the sound is the proof. `play()` resolves in a
	// tick, and metadata lands with it for a `preload="none"` tile, so the wait
	// is for the head to actually move, not for an event.
	try {
		await page.waitFor(
			`(() => { const el = document.querySelector("[data-play=player]")?.parentElement?.querySelector("audio, video"); return !!el && !el.paused })()`,
			"the transport to play",
			8000
		)
	} catch (e) {
		const why = await page
			.eval(`(() => {
				const p = document.querySelector("[data-play=player]")
				const el = p && p.parentElement && p.parentElement.querySelector("audio, video")
				const go = p && p.querySelector("button.go")
				const at = go
					? (() => { const r = go.getBoundingClientRect(); return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) })()
					: null
				return {
					go: go ? go.getAttribute("aria-label") : null,
					hit: at ? at.tagName + "." + [...at.classList].join(".") : null,
					src: el && el.currentSrc,
					error: el && el.error && (el.error.code + ":" + el.error.message),
					net: el && el.networkState,
					ready: el && el.readyState,
					paused: el && el.paused,
					errs: (window.__errors || []).slice(0, 3),
				}
			})()`)
			.catch(() => null)
		add(
			"transport_works",
			false,
			`${e.message.split("\n")[0]} — element ${JSON.stringify(why)}`
		)
		return null
	}
	// A beat of real playback, so the clock has something to say.
	await sleep(700)
	const st = await page.eval(PLAYER_STATE)
	add(
		"transport_works",
		st?.paused === false && st?.time > 0,
		st ? `after the press: paused ${st.paused}, currentTime ${st.time}` : "no player to press"
	)
	add(
		"player_present",
		!!st?.has_audio && !!st?.src,
		st ? `[data-play=player] ${st.box ? "is drawn" : "has no box"}, audio ${st.has_audio}, src “${st.src}”` : "no [data-play=player]"
	)
	add(
		"clock_reading",
		CLOCK.test(st?.clock ?? ""),
		`the clock reads “${st?.clock ?? "(absent)"}” (wants m:ss, or m:ss / m:ss — total ${st?.duration ?? "?"})`
	)
	return st
}

/** kurji: land a WAV, open its lightbox, press the family player. */
let landed_id = null
async function drive_kurji(page, size, shoot, { base, token }) {
	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}
	// The corpus `shoot.mjs` seeds is pictures and words: a record the audio
	// stage can be opened on is this walk's own, landed once through kurji's
	// upload door (`seed.mjs`, the browser's own door) and reused for the
	// second size.
	if (!landed_id) {
		landed_id = (await upload(base, token, WAV, wav_bytes())).id
		await sleep(1000)
	}

	await page.set_viewport(size)
	await page.goto(`${base}${ROOM}`)
	await wait_for(page, `!!document.querySelector(".main .flow")`, "the room's library")
	await page.settle()

	// The record's own cell, found by the name its title carries. Browse mode
	// draws the room's *flow* (`Room.svelte`'s `.flow`, a justified row of
	// `.element` cells) — the `.field`/`.cell` shape is the rail-open build
	// pose, not this one.
	const cell_at = (name) => `(() => {
		const cell = [
			...document.querySelectorAll(".main .flow [title]"),
		].find((c) => (c.getAttribute("title") || "").includes(${JSON.stringify(name)}))
		return cell ?? null
	})()`
	const find_and_click = async () => {
		if (!(await page.eval(`!!(${cell_at(WAV)})`))) return false
		await page.click_expr(cell_at(WAV))
		return true
	}
	const open = async () => {
		if (await find_and_click()) return true
		// The newest record is not in the home view's window: `added` orders by
		// the record's own clock, so a body that just landed is its first row.
		const added = `[...document.querySelectorAll(".tabs .lens")].find((t) => (t.textContent || "").trim() === "added")`
		if (await page.eval(`!!(${added})`)) {
			await page.click_expr(added)
			await wait_for(page, `!!document.querySelector(".main .flow")`, "the added view", 15000)
			await page.settle(400)
			if (await find_and_click()) return true
		}
		const titles = await page.eval(
			`[...document.querySelectorAll(".main .flow [title]")].map((c) => c.getAttribute("title"))`
		)
		throw new Error(
			`the library draws no cell for ${WAV} (id ${landed_id}); cells: ${JSON.stringify(titles)}`
		)
	}
	try {
		await open()
	} catch (e) {
		// A kept stack whose snapshot predates the record: reload and look again.
		await page.goto(`${base}${ROOM}`)
		await wait_for(page, `!!document.querySelector(".main .flow")`, "the room's library")
		await page.settle()
		await open()
	}
	await wait_for(
		page,
		`!!document.querySelector(".lightbox .stage-media .audio [data-play=player]")`,
		"the audio stage's family player"
	)
	await page.settle()

	// **The face is drawn, not fetched** (`@comps/Waveform`): the stage's audio
	// tile carries a `[data-scrub]` region, which is the shape a person sees and
	// drags. The old baked-waveform `<img>` is gone.
	await wait_for(
		page,
		`!!document.querySelector(".lightbox .stage-media .audio [data-scrub]")`,
		"the drawn waveform"
	).catch(() => {})

	const st = await press_player(page, add)
	if (st) {
		const m = await shoot("audio", size)
		add(
			"no_overflow",
			m.doc.overflowX <= 1,
			`documentElement scrollWidth ${m.doc.scrollW} vs clientWidth ${m.doc.clientW} ` +
				`(overflow ${m.doc.overflowX})`
		)
		const face = m.named[".lightbox .stage-media .audio [data-scrub]"]
		const player = m.named[".lightbox .stage-media .audio [data-play=player]"]
		const tile = m.named[".lightbox .stage-media .audio"]
		add(
			"tile_inside",
			!!tile && !!player && player.bottom <= tile.bottom + 1 && player.right <= tile.right + 1,
			`the transport ${player ? `${player.x}..${player.right} x ${player.y}..${player.bottom}` : "is absent"}, ` +
				`the tile ${tile ? `${tile.x}..${tile.right} x ${tile.y}..${tile.bottom}` : "is absent"} ` +
				`(the face ${face ? "drawn" : "absent"})`
		)
	}
	// Leave the lightbox for the next size: Escape is `Details.svelte`'s own.
	await page.key("Escape", { keyCode: 27 })
	await page.settle(200)

	if (bad.length) throw new Error(`kurji-audio, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}

/** tavla: open the media room `tavla_seed` landed, press the strip. */
async function drive_tavla(page, size, shoot, { base, corpus }) {
	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}
	const media = corpus?.media
	if (!media?.room) throw new Error("tavla-audio needs the media corpus — shoot.mjs seeds it")

	await page.set_viewport(size)
	await page.goto(`${base}${TAVLA}?c=${media.room}`)
	await wait_for(
		page,
		`document.querySelector(".chat-area header h1")?.textContent?.includes(${JSON.stringify(media.title)})`,
		"the media room open"
	)
	// The band's kind comes off one `HEAD` per record (`lib/kinds.js`): the
	// audio is a card until it answers.
	await wait_for(
		page,
		`!!document.querySelector(".media .audio [data-play=player]")`,
		"the band's audio strip",
		40000
	)
	// **The length is the point**: it must arrive off the player's bound
	// `total` (`preload="metadata"`), never `—:—`.
	try {
		await wait_for(
			page,
			`(() => { const t = document.querySelector(".media .audio .strip-time"); return !!t && /\\d/.test(t.textContent) })()`,
			"the strip's length",
			15000
		)
	} catch (e) {
		add("length_arrived", false, e.message.split("\n")[0])
	}
	const el = await page.eval(
		`(() => { const a = document.querySelector(".media .audio audio, .media .audio video"); return a && { paused: a.paused, dur: a.duration, preload: a.getAttribute("preload") } })()`
	)
	add(
		"length_arrived",
		!!el && Number.isFinite(el?.dur) && el.dur > 0,
		el ? `the element's duration is ${el.dur} (preload ${el.preload})` : "no element"
	)
	const st = await press_player(page, add)
	if (st) {
		const m = await shoot("strip", size)
		add(
			"no_overflow",
			m.doc.overflowX <= 1,
			`documentElement scrollWidth ${m.doc.scrollW} vs clientWidth ${m.doc.clientW} ` +
				`(overflow ${m.doc.overflowX})`
		)
	}
	if (bad.length) throw new Error(`tavla-audio, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}
