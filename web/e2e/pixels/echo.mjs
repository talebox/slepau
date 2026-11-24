#!/usr/bin/env node
/**
 * **The echo's two clocks** — the frames a hand really receives, and the clock
 * it really draws (`docs/vidni.md` §7.1, §7.7). This is the lane's proof of the
 * slice that took the position off the wire:
 *
 *   - **frames** — a hand page watches one screen play for 100 s and every
 *     WebSocket frame it received is counted per resource (`cdp.mjs`'s
 *     `page.frames`, the same log the `cast` unit reads). The shape the slice
 *     is for: the `stage/{device}` row pings fall from one per echo beat to one
 *     per 15 s, and **`stage` (the picker's roster) pings fall to zero** while
 *     nothing about the list changes — the frame a picker drew and nobody saw.
 *   - **the clock** — with the hand attached to a *playing* screen, rilti's bar
 *     (`web/apps/rilti/Index.svelte`, `.now`'s `data-position`) is read at two
 *     moments ~4 s apart **with no echo frame between them**, and it must have
 *     moved by the elapsed seconds: the page carries the clock, the wire only
 *     samples it.
 *   - **the roster stays honest** — a play→pause still moves the picker (the
 *     box pings `stage` for a change), and a screen that stops echoing still
 *     falls out of the hand's `$screens$` inside `STAGE_FRESH_MS` (the page's
 *     own freshness filter, because the wire no longer pings the roster).
 *
 * The **before** numbers are this same flow run on the code the slice replaced;
 * the clock's "no echo frames between the samples" and the roster's local
 * expiry are the slice's red proofs, so a run on the old code fails by name and
 * still writes its numbers (`shoot.mjs` writes `measurements.json` on the way
 * out of a red run).
 *
 * Run it by hand:
 *
 *   node web/e2e/pixels/shoot.mjs --flow echo --sizes 1600x1000
 *
 * It seeds the listening's own corpus (the vidni flow's ten files, two of them
 * two-minute tones with covers) through kurji's real upload door, because the
 * clock has to have somewhere to move to.
 */
import { open_page } from "./cdp.mjs"
import { corpus } from "./vidni.mjs"

export const ECHO_FLOWS = ["echo"]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** **How long the hand is left alone with a playing screen** — the frames the
 *  slice is about, and short enough that the corpus' two-minute tone is still
 *  the screen's record when the clock is read. */
const WATCH_MS = 100_000

/** A wait whose failure says what the page was saying. */
async function wait_for(page, expression, what, timeout = 30_000) {
	try {
		return await page.waitFor(expression, what, timeout)
	} catch (e) {
		const seen = await page.eval(`document.body.innerText.slice(0, 500)`).catch(() => "(no body)")
		throw new Error(`${e.message}\n--- what the page said:\n${seen}`)
	}
}

/** The sound store, reached the way the vidni walk reaches it: a marker from
 *  the bundle that draws the roost, then the registration before it. The hand
 *  really holds a record (its id, kind and title are what the cast panel
 *  sends), and nothing is clicked to load it. */
const SEED = `(async () => {
	if (window.__echo_sound) return true
	const key = Object.keys(window).find((k) => /^parcelRequire/.test(k))
	if (!key) throw new Error("no parcel runtime on the page")
	const req = window[key]
	for (const src of [...document.scripts].map((s) => s.src).filter(Boolean)) {
		const text = await (await fetch(src)).text()
		const at = text.indexOf("data-sound-roost")
		if (at < 0) continue
		const ids = [...text.slice(0, at).matchAll(/[A-Za-z_$][\\w$]*\\("([^"]+)",function\\(/g)]
		if (!ids.length) continue
		window.__echo_sound = req(ids[ids.length - 1][1])
		return true
	}
	throw new Error("the sound store is not in a loaded bundle")
})()`

const PLAY = (item) => `(async () => {
	await ${SEED}
	await Promise.race([
		window.__echo_sound.play(${JSON.stringify(item)}),
		new Promise((r) => setTimeout(r, 3000)),
	])
	window.__echo_sound.pause()
	return true
})()`

/** The cast card, which lives in the machine's own corner — the sound slot is
 *  its door (`@comps/SoundPill` dispatches `open`). */
async function open_cast(hand) {
	if (await hand.eval(`!!document.querySelector("[data-cast-card]")`)) return true
	const door = `document.querySelector(".strip.sound .pill .door, .corner-stack .pill .door")`
	if (await hand.eval(`!!${door}`)) {
		await hand.eval(`${door}.click()`)
	} else {
		await hand.eval(
			`document.querySelector(".mach-layer button.corner, .machine button.corner")?.click()`,
		)
		await wait_for(hand, `!!document.querySelector(".corner-stack .pill .door")`, "the sound slot", 25000)
		await hand.eval(`document.querySelector(".corner-stack .pill .door").click()`)
	}
	await wait_for(hand, `!!document.querySelector("[data-cast-card]")`, "the cast card", 25000)
	return true
}

/** Move the hand's page without a reload (`@stores/islands`' seam), so the cast
 *  card — and the screen this hand is on — is still the page's own state. */
const spa_goto = (hand, path) =>
	hand.eval(`(() => {
		history.pushState({ key: Date.now() + "" }, "", ${JSON.stringify(path)})
		window.dispatchEvent(new PopStateEvent("popstate"))
		return true
	})()`)

/** The screen page's `localStorage` reads as the screen pose and its device id;
 *  it writes nothing, so the hand page of the same origin stays a hand. */
const boot_as = (p, { device, screen = false }) =>
	p.cmd("Page.addScriptToEvaluateOnNewDocument", {
		source: `(() => {
			const from = Storage.prototype.getItem
			Storage.prototype.getItem = function (key) {
				if (key === "talebox:pose") return ${JSON.stringify(screen ? "screen" : "hand")}
				if (key === "talebox:device") return ${JSON.stringify(device)}
				return from.call(this, key)
			}
		})()`,
	})

/** **The bar's own number**, as rilti draws it (`Index.svelte`'s `.now`). */
const READ_POSITION = `(() => {
	const n = document.querySelector(".now")
	return n
		? {
				position: Number(n.dataset.position),
				track: n.dataset.track,
				playing: n.dataset.playing,
				clock: (n.querySelector(".at .clock")?.textContent || "").trim(),
			}
		: null
})()`

/** `{resource: count}` for the frames a page received in a window, pings told
 *  from answers (`@stores/socket::is_ping`: no value, no id, no type). */
function count_frames(page, { from, to, dir = "in", ping = null }) {
	const by = new Map()
	for (const f of page.frames) {
		if (f.dir !== dir || f.at < from || f.at > to || !f.json?.resource) continue
		const is_ping = typeof f.json.value === "undefined" && !f.json.id && !f.json.type
		if (ping === true && !is_ping) continue
		if (ping === false && is_ping) continue
		by.set(f.json.resource, (by.get(f.json.resource) ?? 0) + 1)
	}
	return Object.fromEntries([...by.entries()].sort(([a], [b]) => (a < b ? -1 : 1)))
}

/** The last inbound frame for a resource at or after `since`. */
function last_in(page, resource, since = 0) {
	for (let i = page.frames.length - 1; i >= 0; i--) {
		const f = page.frames[i]
		if (f.dir !== "in" || f.at < since || f.json?.resource !== resource) continue
		return f
	}
	return null
}

/** The frames a page received for a resource inside `(from, to]`. */
function frames_between(page, resource, from, to) {
	return page.frames.filter(
		(f) =>
			f.dir === "in" &&
			f.at > from &&
			f.at <= to &&
			(typeof resource === "string"
				? f.json?.resource === resource
				: resource.test(String(f.json?.resource ?? ""))),
	)
}

/** **The frames that carry a *new sample*** — a bare ping (the screen wrote a
 *  row) or an answer whose `at` is later than the one the bar already had. A
 *  re-read of the same row is a frame and not a sample: the proof is that the
 *  clock moved with no new sample, not that the socket was silent. */
function new_samples(frames, anchor_at) {
	return frames.filter((f) => {
		if (typeof f.json?.value === "undefined") return true // a ping: a write
		let value = f.json.value
		if (typeof value === "string") {
			try {
				value = JSON.parse(value)
			} catch {
				return true // not a row we can read: count it, never hide it
			}
		}
		return Number(value?.at ?? 0) > anchor_at
	})
}

export async function drive_echo(flow, page, size, shoot, ctx = {}) {
	const { base, token, browser } = ctx
	if (!base || !token) throw new Error("the echo flow needs the stack's base and the lane's token")
	if (!browser) throw new Error("the echo flow needs the browser (a screen is a second page)")
	const evidence = ctx.evidence ?? (() => {})
	const bad = []
	const add = (what, ok, said) => {
		if (ok) return
		bad.push(`${what} — ${said}`)
		console.log(`[pixels] FAIL ${what} — ${said}`)
	}
	const keep = (checkpoint, numbers) => evidence(`${checkpoint}-${size.name}`, numbers)

	// The corpus: two-minute tones with covers, through the door a person's drop
	// takes. The screen must play long enough for the clock to have somewhere to
	// move, and every checkpoint below is about a *playing* room.
	const records = await corpus({ base, token, out: ctx.out })
	const track = { id: records.first, kind: "audio", title: "First sound" }
	if (!track.id) throw new Error("the corpus landed no first sound")
	keep("corpus", { first: records.first, second: records.second })

	const SCREEN = `echo-screen-${size.width}`
	const HAND = `echo-hand-${size.width}`
	const STAGE_ROW = `stage/${SCREEN}`

	let screen = null
	try {
		await page.set_viewport(size)

		// ── the screen, up and playing, and the hand that casts to it ──
		screen = await open_page(browser)
		await screen.set_viewport({ width: 1200, height: 800, touch: true })
		await boot_as(screen, { device: SCREEN, screen: true })
		await screen.goto(`${base}/app`)
		await wait_for(screen, `!!document.querySelector(".vidni svg.gear")`, "the screen pose's gear", 45000)
		await page.cmd("Page.bringToFront") // the hand is the page this run reads

		// **The hand's own device and pose**, named before the bundle boots, so a
		// previous flow's word at this origin is never inherited.
		await boot_as(page, { device: HAND })
		await page.eval(`try {
			localStorage.setItem("talebox:pose", "hand");
			localStorage.setItem("talebox:device", ${JSON.stringify(HAND)});
		} catch (e) {}`)
		await page.goto(`${base}/app`)
		await wait_for(page, `!!document.querySelector("#island > *")`, "the hand's shell", 60000)
		await page.settle()

		await page.eval(PLAY({ ...track, src: `/kurji/kurji/${track.id}` }))
		await open_cast(page)
		const row = `[data-cast-screen=${JSON.stringify(SCREEN)}] .screen`
		await wait_for(page, `!!document.querySelector(${JSON.stringify(row)})`, `the picker's row for ${SCREEN}`)
		await page.eval(`document.querySelector(${JSON.stringify(row)}).click()`)
		// **The screen is the page in front while it starts** (a background tab's
		// element and timers are chromium's to hold); the hand's socket hears it
		// either way.
		await screen.cmd("Page.bringToFront")
		await sleep(300)

		// ── the screen really plays: its echo names the record and its element
		//    is unpaused (`docs/vidni.md` §7.2) ──
		await wait_for(
			screen,
			`(() => {
				const el = document.querySelector("[data-sound]")
				const cover = [...document.querySelectorAll(".vidni .layer .cover")].pop()
				return !!el && !el.paused && !!cover && cover.currentSrc.includes(${JSON.stringify(track.id)})
			})()`,
			"the screen playing the cast record",
			30000,
		)
		const echo = await (async () => {
			const until = Date.now() + 20000
			for (;;) {
				const row = page.ws_view(STAGE_ROW)
				if (row && row.record === track.id && row.playing === true) return row
				if (Date.now() > until) return row
				await sleep(200)
			}
		})()
		add(
			"echo: the screen's echo names the record and says playing",
			!!echo && echo.record === track.id && echo.playing === true && Number(echo.duration) > 0,
			`the echo row is ${JSON.stringify(echo)}; the cast record is ${track.id}`,
		)

		// ── the hand crosses to rilti without a reload: the bar is the screen's ──
		await spa_goto(page, "/app/rilti")
		await wait_for(
			page,
			`document.body.dataset.island === "rilti" && !!document.querySelector(".now")`,
			"rilti's bar on the cast record",
			20000,
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(track.id)}`,
			"the cast record's own id in the bar",
			15000,
		)

		// ── frames: 100 s with the hand attached and nothing pressed ──
		// **The screen is the front page** while the window runs: a background
		// tab's timers are chromium's to delay, and this measurement is about the
		// *app's* cadence, not the browser's. The hand still receives every frame
		// (a socket is not a timer), which is what is being counted.
		await screen.cmd("Page.bringToFront")
		const watch_from = Date.now()
		await sleep(WATCH_MS)
		const watch_to = Date.now()
		const pings = count_frames(page, { from: watch_from, to: watch_to, dir: "in", ping: true })
		const answers = count_frames(page, { from: watch_from, to: watch_to, dir: "in", ping: false })
		const asked = count_frames(page, { from: watch_from, to: watch_to, dir: "out" })
		const seconds = (watch_to - watch_from) / 1000
		const per_minute = (by) =>
			Object.fromEntries(Object.entries(by).map(([k, n]) => [k, +((n / seconds) * 60).toFixed(1)]))
		console.log(
			`[pixels]   frames over ${seconds.toFixed(0)} s on the hand: ` +
				`pings ${JSON.stringify(pings)} answers ${JSON.stringify(answers)}`,
		)
		keep("frames", {
			seconds,
			pings,
			answers,
			asked,
			pings_per_minute: per_minute(pings),
		})
		add(
			"frames: the roster is not pinged while nothing about the list changes",
			(pings.stage ?? 0) === 0,
			`the hand received ${pings.stage ?? 0} \`stage\` pings in ${seconds.toFixed(0)} s ` +
				`(per minute ${per_minute(pings).stage ?? 0}); all pings ${JSON.stringify(pings)}`,
		)
		add(
			"frames: the row is pinged at the slow beat, not every echo",
			(pings[STAGE_ROW] ?? 0) <= Math.ceil(seconds / 10) && (pings[STAGE_ROW] ?? 0) > 0,
			`the hand received ${pings[STAGE_ROW] ?? 0} \`${STAGE_ROW}\` pings in ` +
				`${seconds.toFixed(0)} s (per minute ${per_minute(pings)[STAGE_ROW] ?? 0})`,
		)

		// ── the clock: two samples ~4 s apart with no new echo sample between ──
		// **Align to a fresh sample while the screen is still the front page** —
		// its beat is honest there — then bring the hand forward so its own 1 s
		// paint is not throttled. The screen goes quiet in the background; its
		// next write is a whole beat away (at least 15 s), so the 4 s read cannot
		// straddle one. (On the old 2 s cadence it cannot help — that is the red
		// proof.)
		const align_from = Date.now()
		const align_until = align_from + 25_000
		while (Date.now() < align_until && !last_in(page, STAGE_ROW, align_from)) await sleep(100)
		await page.cmd("Page.bringToFront")
		await sleep(1200)
		const sample = async () => {
			const read = await page.eval(READ_POSITION)
			return { ...read, at: Date.now() }
		}
		// the row the bar is drawing at `first` — anything later than this in the
		// window is a *new* sample, and the red proof counts it
		const anchor_at = Number(page.ws_view(STAGE_ROW)?.at ?? 0)
		const first = await sample()
		await sleep(4200)
		const second = await sample()
		const between = frames_between(page, new RegExp(`^stage/${SCREEN}$|^stage$`), first.at, second.at)
		const samples = new_samples(between, anchor_at)
		const elapsed = (second.at - first.at) / 1000
		const moved = (second.position ?? 0) - (first.position ?? 0)
		console.log(
			`[pixels]   clock: ${first.clock} (${first.position} s) → ${second.clock} (${second.position} s) ` +
				`after ${elapsed.toFixed(2)} s; frames between: ` +
				`${JSON.stringify(between.map((f) => `${f.json.resource}@${f.at - first.at}`))}; ` +
				`new samples: ${samples.length}`,
		)
		keep("clock", {
			first: first.position,
			second: second.position,
			elapsed,
			moved,
			frames_between: between.map((f) => `${f.json.resource}@${f.at - first.at}ms`),
			new_samples: samples.map((f) => `${f.json.resource}@${f.at - first.at}ms`),
			clock: [first.clock, second.clock],
		})
		add(
			"clock: no new echo sample lands between the two samples",
			samples.length === 0,
			`${samples.length} new echo sample(s) arrived between the samples (` +
				`${samples.map((f) => `${f.json.resource}@${f.at - first.at}ms`).join(", ")}); ` +
				`the whole point is that the page ticks without one`,
		)
		add(
			"clock: the bar moved by the elapsed seconds with no new echo",
			Math.abs(moved - elapsed) <= 1.5 && moved > 1,
			`the bar went ${first.position} s → ${second.position} s (moved ${moved.toFixed(1)} s) ` +
				`in ${elapsed.toFixed(2)} s with ${samples.length} new echo samples`,
		)

		// ── the roster stays honest: a pause is a change the picker hears ──
		await open_cast(page)
		const paused_at = Date.now()
		const clicked = await page.eval(`(() => {
			const b = document.querySelector("[data-cast-toggle]")
			if (!b) return document.querySelector("[data-cast-card]")?.innerText ?? "(no card)"
			b.click()
			return true
		})()`)
		add("roster: the card offers a transport", clicked === true, `the card said: ${clicked}`)
		let row_after = null
		const until = Date.now() + 8000
		while (Date.now() < until) {
			row_after = page.ws_view("stage", { after: paused_at }) ?? row_after
			const mine = Array.isArray(row_after) ? row_after.find((r) => r.device === SCREEN) : null
			if (mine && mine.playing === false) break
			await sleep(200)
		}
		const mine = Array.isArray(row_after) ? row_after.find((r) => r.device === SCREEN) : null
		const roster_pings = frames_between(page, /^stage$/, paused_at, Date.now())
		console.log(
			`[pixels]   roster: pause changed the picker's row to ${JSON.stringify(mine && mine.playing)}; ` +
				`\`stage\` pings since the press: ${roster_pings.length}`,
		)
		keep("roster-change", {
			playing: mine?.playing ?? null,
			roster_pings: roster_pings.length,
		})
		add(
			"roster: a play→pause reaches the picker",
			!!mine && mine.playing === false && roster_pings.length > 0,
			`the picker's row for ${SCREEN} says playing=${JSON.stringify(mine?.playing)} after the pause; ` +
				`\`stage\` pings since the press: ${roster_pings.length}`,
		)

		// ── the roster stays honest: a screen that stops echoing falls out ──
		// **The picker list is opened before the screen goes quiet**, so this reads
		// the page's own freshness filter and not the box's answer to a fresh ask
		// (`another()` asks once, while the row is still fresh).
		const opened = await page.eval(`(() => {
			const more = document.querySelector("[data-cast-more]")
			if (more && !more.open) more.querySelector("summary")?.click()
			const b = document.querySelector(".cast .another")
			if (!b) return document.querySelector("[data-cast-card]")?.innerText ?? "(no card)"
			b.click()
			return true
		})()`)
		add("roster: the picker opens its list", opened === true, `the card said: ${opened}`)
		await wait_for(
			page,
			`!!document.querySelector('[data-cast-screen=${JSON.stringify(SCREEN)}]')`,
			"the picker's row before the screen goes quiet",
			15000,
		)
		// The row's own `at` is the clock the page's filter judges (a frame's
		// arrival is the read, not the sample); fall back to the frame if the row
		// was never read.
		const last_row = page.ws_view(STAGE_ROW)
		const last_echo = Number(last_row?.at) || last_in(page, STAGE_ROW)?.at || Date.now()
		const frozen_at = Date.now()
		await screen.cmd("Page.setWebLifecycleState", { state: "frozen" })
		let gone_at = null
		const gone_until = Date.now() + 80_000
		while (Date.now() < gone_until) {
			const present = await page.eval(
				`!!document.querySelector('[data-cast-screen=${JSON.stringify(SCREEN)}]')`,
			)
			if (!present) {
				gone_at = Date.now()
				break
			}
			await sleep(500)
		}
		const age = gone_at ? (gone_at - last_echo) / 1000 : null
		console.log(
			`[pixels]   roster: the quiet screen left the picker after ` +
				`${age == null ? "never (80 s)" : `${age.toFixed(1)} s since its last echo`}`,
		)
		keep("roster-quiet", {
			present: gone_at == null,
			gone_after_last_echo_s: age,
			frozen_after_ms: gone_at == null ? null : gone_at - frozen_at,
		})
		add(
			"roster: a screen that stops echoing falls out of the picker",
			gone_at != null && age != null && age <= 55,
			gone_at == null
				? `the picker still offered ${SCREEN} 80 s after its last echo`
				: `the picker's row left ${age.toFixed(1)} s after the screen's last echo ` +
					`(STAGE_FRESH_MS is 45 s, plus the page's freshness tick)`,
		)

		if (bad.length) throw new Error(`the echo flow: ${bad.length} red\n- ${bad.join("\n- ")}`)
	} finally {
		if (screen) await screen.cmd("Page.setWebLifecycleState", { state: "active" }).catch(() => {})
	}
}
