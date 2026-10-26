/**
 * The **microphone walk**: the play room's Pipeline page as a listen loop —
 * `● record` pressed **once**, and turns that keep coming on their own —
 * walked in headless Firefox against the stub, with every frame the page sends
 * printed by the stub.
 *
 * This is the one road of that page no other lane can walk. `pixels` drives
 * chromium, which has no capture device at all, so the room's mic road was
 * only ever *looked at*; a browser that answers `getUserMedia` with a
 * synthetic device is what makes it walkable.
 *
 * What it does, in order:
 *
 *   1. raises the stage (`../pixels/stage.mjs`, the same stub the pixels lane
 *      dials) on an ephemeral port, keeping every uplink frame it hears;
 *   2. starts headless Firefox (`firefox.mjs`) on a scratch profile whose
 *      `user.js` fakes the device and the permission;
 *   3. opens `/play/audio`, points the room's own `stage` field at the stub
 *      (the room's road for that, never a rewritten bundle) and switches to
 *      the Pipeline page;
 *   4. presses `[data-play=talk]` **once** with a real pointer and never
 *      touches it again — the page says `■ stop` from then on;
 *   5. waits for a **second** turn card to arrive without a second press, then
 *      presses the button once more to end the loop;
 *   6. prints the frames the stub heard — names, sizes, spacing, peak — the
 *      two turns' own cards, the button's own labels, and a verdict.
 *
 * **The fact it holds is the loop's**: two turns from one press, and the first
 * of them closed by the detector (`t_end_of_turn_at` a number, not `—`), not
 * by a `COMMIT` nobody sent. The stub cannot hear, so what the turns *say* is
 * the stub's own script; the loop is the measurement.
 *
 * Run it (the dev lane must be up — `parcel watch` behind nginx, or any
 * server that answers `/play/audio`):
 *
 *     node web/e2e/mic/mic.mjs
 *     node web/e2e/mic/mic.mjs --page http://talebox.localhost:8000 --wait 20000
 *
 * It exits non-zero when one press does not produce a second turn, naming what
 * it saw instead — which is the bug this walk was built for.
 */
import { mkdirSync } from "node:fs"
import { resolve } from "node:path"
import { start_stage } from "../pixels/stage.mjs"
import { launch } from "./firefox.mjs"

const args = {}
for (let i = 2; i < process.argv.length; i++) {
	const key = process.argv[i].replace(/^--/, "")
	const next = process.argv[i + 1]
	if (next === undefined || next.startsWith("--")) args[key] = true
	else {
		args[key] = next
		i++
	}
}
const PAGE = String(args.page ?? "http://127.0.0.1:8000").replace(/\/+$/, "")
const WAIT = Number(args.wait ?? 20000)
const ROOT = resolve(String(args.root ?? ".tmp/mic"))
const ROOM = "/play/audio"
/** The knobs the page ships with, so the expectation is the page's own and
 *  not the walk's: 24 kHz declared, 80 ms frames. */
const KNOB_RATE = 24000
const KNOB_FRAME_MS = 80
const EXPECT_BYTES = (KNOB_RATE * KNOB_FRAME_MS) / 1000 * 2

const say = (line) => console.log(line)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
/** Within a tenth: the rate a run measures from its own frames jitters with the
 *  scheduler, and a rate that is *wrong* (8 kHz declared as 24) is nowhere near
 *  this band. */
const matches = (got, want) => Math.abs(got - want) / want <= 0.1
const a_number = (text) => text !== null && text !== undefined && /[0-9]/.test(String(text))

/** The turn cards the page itself drew, newest first, with the legs the loop
 *  is about: `t_end_of_turn_at` is the detector's, `t_first_partial` the
 *  ears'. */
const CARDS = `(() => {
	const cards = [...document.querySelectorAll("[data-play=turn-card]")]
	return cards.map((c) => {
		const ms = (k) => c.querySelector("[data-leg=" + k + "] .ms")?.textContent.trim() ?? null
		return {
			turn: c.dataset.turn ?? null,
			header: c.querySelector("header")?.textContent.replace(/\\s+/g, " ").trim() ?? null,
			end: ms("t_end_of_turn_at"),
			partial: ms("t_first_partial"),
			audio: ms("t_audio_first_recv"),
			answer: c.querySelector("[data-play=answer]")?.textContent.replace(/\\s+/g, " ").trim() ?? null,
		}
	})
})()`

/** Every uplink frame the stub heard, the two turns, and what the button said. */
function report({ heard, cards, labels, declared }) {
	const audio = heard.filter((f) => f.name === "AUDIO")
	say("")
	say("[mic] the frames the stub heard, in order:")
	if (!heard.length) say("[mic]   (none — the session sent nothing at all)")
	for (const f of heard) {
		say(
			`[mic]   +${String(Math.round(f.at)).padStart(5)} ms  ${f.name.padEnd(8)} ` +
				`${String(f.bytes).padStart(6)} B` +
				(f.peak === null ? "" : `  peak ${f.peak}`)
		)
	}
	// The live cadence: frames a pacer's own 80 ms apart. A burst under 40 ms
	// after the last live frame (a paste, a stall and a catch-up) is left out of
	// the rate rather than averaged into it.
	const live = []
	for (const f of audio) if (!live.length || f.at - live[live.length - 1].at >= 40) live.push(f)
	const gaps = live.slice(1).map((f, i) => Math.round(f.at - live[i].at))
	const sorted = [...gaps].sort((a, b) => a - b)
	const median = sorted.length ? sorted[Math.floor(sorted.length / 2)] : null
	const span = live.length > 1 ? live[live.length - 1].at - live[0].at : 0
	const rate = span > 0 ? Math.round(((live.length - 1) * (live[0].bytes / 2)) / (span / 1000)) : null
	say("")
	say(
		`[mic] ${audio.length} AUDIO frame${audio.length === 1 ? "" : "s"}` +
			(audio.length
				? `, ${audio[0].bytes} B each (the page's ${KNOB_RATE} Hz × ${KNOB_FRAME_MS} ms is ` +
					`${EXPECT_BYTES} B), peak ${Math.max(...audio.map((f) => f.peak ?? 0))}`
				: "")
	)
	if (rate)
		say(
			`[mic] the live frames (a sub-40 ms burst left out): ${live.length}, ${median} ms apart ` +
				`(median) — ${rate} Hz measured over ${(span / 1000).toFixed(2)} s, declared ${declared ?? "?"} Hz — ` +
				(declared === null ? "the page declared no rate" : matches(rate, declared) ? "the same" : "NOT the same")
		)
	say(`[mic] the button said, in order: ${labels.map((l) => `“${l.label}”`).join(" → ")}`)
	say(`[mic] ${cards.length} turn card${cards.length === 1 ? "" : "s"} (newest first):`)
	for (const c of cards)
		say(
			`[mic]   turn ${c.turn} · end of turn ${c.end ?? "(absent)"} · first partial ${c.partial ?? "(absent)"} · ` +
				`first audio ${c.audio ?? "(absent)"} · “${c.answer ?? ""}”`
		)
	return { audio, live, median, rate }
}

const heard = []
const notes = []
const labels = []
let stage = null
let browser = null
let verdict = null

/** The button's label, taken whenever the walk looks — the page's own word for
 *  whether the loop is on. */
async function label_now(page) {
	const label = await page.eval(`(() => {
		const b = document.querySelector("[data-play=talk]")
		return b ? { label: b.textContent.trim(), on: b.classList.contains("on") } : null
	})()`)
	if (label && labels[labels.length - 1]?.label !== label.label) labels.push(label)
	return label
}

try {
	mkdirSync(ROOT, { recursive: true })
	stage = await start_stage({ port: 0, log: (l) => notes.push(l), heard })
	say(`[mic] the stub is up at ${stage.url}`)

	browser = await launch({ profile: `${ROOT}/profile`, log: say })
	const { page } = browser

	await page.goto(`${PAGE}${ROOM}`)
	await page.waitFor(`!!document.querySelector("[data-play=room]")`, "the play room")
	say(
		`[mic] ${PAGE}${ROOM} — secure context ${await page.eval("window.isSecureContext")}, ` +
			`mediaDevices ${await page.eval("!!navigator.mediaDevices")}`
	)
	// The room's default base (`tarak:4040`) is not there; its answer has to be
	// *behind* us before the stub's, or the chip flips back to `roster !`.
	await page
		.waitFor(`document.querySelector("[data-play=status]")?.textContent.trim() !== "…"`, "the default base's answer", 15000)
		.catch(() => {})
	// The room's own way in: the `stage` disclosure opened, its input set with
	// the event Svelte's `bind:value` listens for, then `↻`.
	const pointed = await page.eval(`(() => {
		const box = document.querySelector(".stage")
		if (box) box.open = true
		const input = box?.querySelector("input")
		if (!input) return false
		input.value = ${JSON.stringify(stage.url)}
		input.dispatchEvent(new Event("input", { bubbles: true }))
		return true
	})()`)
	if (!pointed) throw new Error("the room has no stage field to point at the stub")
	await page.eval(`document.querySelector("button.refresh")?.click()`)
	await page.waitFor(`document.querySelector("[data-play=status]")?.textContent.includes("voices")`, "the roster from the stub")
	await page.eval(`(() => { const b = document.querySelector(".stage"); if (b) b.open = false })()`)

	// The Pipeline page takes the room's base **when it mounts**, so the switch
	// comes after the pointing.
	await page.eval(`document.querySelector("[data-mode=pipeline]")?.click()`)
	await page.waitFor(`!!document.querySelector("[data-play=pipeline]")`, "the pipeline page")
	await page.waitFor(
		`document.querySelector("[data-play=session-state]")?.textContent.trim() === "session live"`,
		"the session the page opens on mount",
		15000
	)
	const refusal = await page.eval(
		`document.querySelector("[data-play=pipeline] [data-play=refusal]")?.textContent.replace(/\\s+/g, " ").trim() ?? null`
	)
	if (refusal) say(`[mic] the page is showing a refusal: ${refusal}`)
	// What the page says it declared, off its own bar (`… Hz declared`) — the
	// number the frames are then measured against.
	const declared = await page.eval(`(() => {
		const text = document.querySelector("[data-play=session-facts]")?.textContent ?? ""
		const m = /([0-9]+) Hz declared/.exec(text)
		return m ? Number(m[1]) : null
	})()`)
	say(`[mic] the session declares ${declared ?? "(no rate)"} Hz`)
	// The loop's own mode, off the page: `endpoint` is what lets the engine's
	// detector close a turn, which is what the whole walk rests on.
	const close_knob = await page.eval(
		`document.querySelector("input[name=pipe-close]:checked")?.value ?? null`
	)
	say(`[mic] how a turn ends: ${close_knob ?? "(no knob)"}`)

	// — one press of `● record`, and then the walk keeps its hands off ————
	const frames_before = heard.length
	await label_now(page)
	say("[mic] pressing [data-play=talk] once with a real pointer")
	await page.press("[data-play=talk]")
	await page.release()
	const on = await page
		.waitFor(`document.querySelector("[data-play=talk]")?.classList.contains("on") ?? false`, "the record toggle on", 15000)
		.catch(() => false)
	await label_now(page)
	say(`[mic] the button is ${on ? "on (■ stop)" : "still off"} — no further press`)

	// The loop's fact: a *second* turn card, with the button untouched.
	const two = on
		? await page
				.waitFor(`document.querySelectorAll("[data-play=turn-card]").length >= 2`, "a second turn, one press", WAIT)
				.catch(() => false)
		: false
	await label_now(page)
	const while_recording = await page.eval(`(() => ({
		talk: document.querySelector("[data-play=talk]")?.textContent.trim() ?? null,
		open: document.querySelector("[data-play=open-turn]")?.dataset.turn ?? null,
		cards: document.querySelectorAll("[data-play=turn-card]").length,
	}))()`)
	say(
		`[mic] ${two ? "a second turn arrived" : "no second turn"} — ${while_recording.cards} card(s), ` +
			`the livest turn ${while_recording.open ?? "(none open)"}, the button “${while_recording.talk}”`
	)

	// — ■ stop ends the loop, and no further turn follows ——————————————
	await page.press("[data-play=talk]")
	await page.release()
	const off = await page
		.waitFor(
			`(document.querySelector("[data-play=talk]")?.textContent.trim() ?? "").includes("record")`,
			"the button back to ● record",
			15000
		)
		.catch(() => false)
	await label_now(page)
	// The turn in progress finalizes the knob's way (a little silence for the
	// detector), so it closes *after* the press — and nothing opens behind it.
	await page
		.waitFor(`!document.querySelector("[data-play=open-turn]")`, "the turn in progress to close", 8000)
		.catch(() => {})
	const cards_at_stop = await page.eval(`document.querySelectorAll("[data-play=turn-card]").length`)
	await sleep(2500)
	const cards_after = await page.eval(`document.querySelectorAll("[data-play=turn-card]").length`)
	const still_open = await page.eval(`!!document.querySelector("[data-play=open-turn]")`)
	const quiet = cards_after === cards_at_stop && !still_open
	say(
		`[mic] stopped (the button ${off ? "says ● record" : "did NOT go back"}); ${cards_at_stop} cards at the stop, ` +
			`${cards_after} 2.5 s later, the livest turn ${still_open ? "still open" : "closed"}`
	)

	const cards = (await page.eval(CARDS)) ?? []
	const out = report({ heard, cards, labels, declared })
	const fresh = heard.slice(frames_before).filter((f) => f.name === "AUDIO")
	const sized = fresh.length > 0 && fresh.every((f) => f.bytes === EXPECT_BYTES)
	const rated = out.rate !== null && declared !== null && matches(out.rate, declared)
	// The oldest card is the loop's first turn: the detector closed it (a
	// number, not `—`), which is what lets the loop run without a `COMMIT`.
	const loops_turn = [...cards].reverse().find((c) => a_number(c.end))
	const second = cards.length >= 2
	verdict = {
		ok: !!on && second && sized && rated && !!loops_turn && off && quiet,
		why: !on
			? "the record toggle never turned on (the press opened no turn)"
			: !second
				? `one press produced ${cards.length} turn card(s) — the loop never opened its second turn ` +
					`(${fresh.length} AUDIO frames were heard while the mic was up)`
				: !sized
					? `${fresh.length} AUDIO frames arrived, but not of ${EXPECT_BYTES} B`
					: !rated
						? `${out.rate} Hz measured against ${declared ?? "?"} declared`
						: !loops_turn
							? `two turns closed, but neither card shows t_end_of_turn_at — a COMMIT closed them, not the detector`
							: !off
								? "■ stop did not end the loop: the button never went back to ● record"
								: !quiet
									? `■ stop did not end the loop: ${cards_after} cards after it and the livest turn ` +
										`${still_open ? "still open" : "closed"}`
									: `${fresh.length} AUDIO frames of ${fresh[0].bytes} B, ${out.rate} Hz measured against ` +
										`${declared} declared, and ${cards.length} turns from one press — the first closed by the ` +
										`detector (end of turn ${loops_turn.end}), the rest arriving with the button untouched ` +
										`(${heard.filter((f) => f.name === "TURN").length} TURN frames, no COMMIT: ` +
										`${heard.filter((f) => f.name === "COMMIT").length} sent)`,
		out,
	}
} catch (e) {
	verdict = { ok: false, why: `the walk threw: ${e?.message ?? e}` }
} finally {
	await browser?.close()
	await stage?.close?.()
}

say("")
say(`[mic] ${verdict.ok ? "PASS" : "FAIL"} — ${verdict.why}`)
if (!verdict.ok) {
	say("[mic] the stub's own log:")
	for (const line of notes) say(`[mic]   ${line}`)
}
process.exit(verdict.ok ? 0 : 1)
