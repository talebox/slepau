/**
 * Pixels: the **play room's walk** — `/play/audio`, the TTS playground, for
 * `shoot.mjs`.
 *
 * The room (`web/apps/play/Audio.svelte`) is one screen: the act on the left
 * (the words, the voice picker, Speak, and the answer with its player) and
 * every secondary surface behind the right column's three tabs — the roster,
 * the clone, the wire's knobs. It dials a Breeze TTS stage **straight from
 * the browser** at a base URL its own header's `stage` disclosure takes, and
 * that stage is not in this repo — so this walk needs `stage.mjs`: a stub, in
 * process, whose roster is six fixed rows and whose speech is one quiet sine.
 * `shoot.mjs` starts it and hands its url over as `ctx.stage`.
 *
 * **Pointing the room at the stub is the first act of every size.** The
 * default base (`http://tarak:4040`, `speech.js`) is not there, so the room
 * opens saying `…` and lands on `roster !`; the walk waits for that answer to
 * be *behind* it (a late failure landing after the stub's would flip the chip
 * back), opens `.stage`, writes the url into its input with the event
 * Svelte's `bind:value` listens for, and clicks `↻`.
 *
 * The checkpoints, per size, in order:
 *
 *   voices     the default tab: the roster's rows, the composer, the empty
 *              answer — the list as the picker it is
 *   clone      the reference clip's home and the voice it becomes
 *   advanced   the wire's knobs — the format chips, `sse`, `chunk`
 *   answer     a Speak: the stub's second of WAV, `<audio>`'s real duration,
 *              the player and its download
 *   streaming  (optional, last) `pcm` + `sse`: the frames heard as they land,
 *              the live line, and Stop
 *
 * **Its four assertions**, failing the run by name (the pictures and the
 * numbers are written either way, `shoot.mjs`):
 *
 *   row_control_inside  at `voices`: a roster row's ▶ must be a control *of
 *                       that row* — inside its box horizontally, centred on
 *                       it vertically (it is the one thing a finger reaches
 *                       for; a ▶ floating at the margin is the bug the row
 *                       was rebuilt to end, `VoiceRow.svelte`)
 *   voice_is_a_control  at `voices`: the composer's voice is a `<select>`,
 *                       not a field you have to know an id for
 *   answer_inside       at `answer`: the answer's box must stay inside the
 *                       column that holds it (`.say`) — a player that pushes
 *                       the room wider than its pane
 *   no_overflow         at **every** checkpoint: the document's own
 *                       `scrollWidth` must not exceed its `clientWidth` (the
 *                       room is `position: fixed`, so nothing may push the
 *                       page sideways)
 *
 * Every failure is collected and thrown at the end of the size's walk, so a
 * red run still has all five pictures of that size.
 */
export { start_stage } from "./stage.mjs"

/** The room's own route (`Index.svelte`'s router, basepath `/play`). */
export const PLAY = "/play/audio"

/** The flows this module drives; `shoot.mjs` dispatches on the name. */
export const PLAY_FLOWS = ["play-audio"]

/**
 * The elements a play checkpoint's numbers are about, by the hooks the room
 * itself carries. Everything present is measured, absent ones are skipped —
 * so one list serves every checkpoint, and *missing* is a number too (the
 * download only exists once an answer has landed).
 *
 * The two `audition` hooks are scoped on purpose: the composer has one and
 * every roster row has one, and `document.querySelector` would answer with
 * whichever came first.
 */
export const PLAY_NAMED = [
	// the room's frame: the bar, its status chip, the refresh, the stage field
	"[data-play=room]",
	"[data-play=bar]",
	"[data-play=status]",
	"button.refresh",
	".stage",
	".stage input",
	// the act, and the column the answer has to stay inside
	".say",
	"[data-play=composer]",
	"[data-play=voice]",
	"[data-play=character]",
	".composer [data-play=audition]",
	"[data-play=speak]",
	// the answer and its parts
	"[data-play=answer]",
	"[data-play=empty]",
	"[data-play=streaming]",
	"[data-play=answer] [data-play=facts]",
	"[data-play=player]",
	"[data-play=player] [data-play=live]",
	"[data-play=player] [data-play=clock]",
	"[data-play=download]",
	"[data-play=refusal]",
	// the side: the tabs, the panel, and each panel's own head
	".side",
	"[data-play=tab]",
	"[data-play=panel]",
	"[data-play=voices]",
	"[data-play=count]",
	"[data-play=voice-row]",
	"[data-play=pick]",
	"[data-play=voice-row] [data-play=audition]",
	"[data-play=voice-row] [data-play=facts]",
	"[data-play=profile]",
	"[data-play=clone]",
	"[data-play=advanced]",
]

/**
 * A wait whose failure says what the page was saying — and what it threw
 * (`cdp.mjs` collects the page's own exceptions on `window.__errors`).
 */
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

/** One box in the page's own pixels, to a tenth — the same rounding the
 *  harness's `measure_js` uses, so a walk's number and a picture's agree. */
const BOX_IN_PAGE = `	const px = (n) => Math.round(n * 10) / 10
	const box = (el) => {
		if (!el) return null
		const r = el.getBoundingClientRect()
		return {
			left: px(r.left),
			right: px(r.right),
			top: px(r.top),
			width: px(r.width),
			height: px(r.height),
			mid: px(r.top + r.height / 2),
		}
	}`

/** The two boxes `row_control_inside` is about: the first roster row and the
 *  audition the row's own markup carries, each with the mid it is centred on. */
const ROW_BOXES = `(() => {
${BOX_IN_PAGE}
	const row = document.querySelector("[data-play=voice-row]")
	const ctl = row && row.querySelector("[data-play=audition]")
	return {
		voice: row ? row.dataset.voice ?? null : null,
		row: box(row),
		control: box(ctl),
		control_tag: ctl ? ctl.tagName : null,
	}
})()`

/** The answer's box and the column that holds it (`answer_inside`). */
const ANSWER_BOXES = `(() => {
${BOX_IN_PAGE}
	return { answer: box(document.querySelector("[data-play=answer]")), say: box(document.querySelector(".say")) }
})()`

/**
 * Drive the play room, one size. `ctx` is shoot.mjs's own: the stack's base
 * url, the **stub stage's** url, and the lane's `evidence`.
 */
export async function drive_play(flow, page, size, shoot, ctx = {}) {
	const { base, stage, evidence } = ctx
	if (flow !== "play-audio") throw new Error(`no play walk named ${flow}`)
	if (!stage) throw new Error("play-audio needs its own stage — shoot.mjs raises the stub")

	// The failures are collected and thrown once, at the end of the size's
	// walk: a broken box is a picture worth having, and the other checkpoints'
	// facts are what say which half of the room it is.
	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}
	const no_overflow = (checkpoint, m) =>
		add(
			"no_overflow",
			m.doc.overflowX <= 1,
			`${checkpoint} at ${size.name}: documentElement scrollWidth ${m.doc.scrollW} ` +
				`vs clientWidth ${m.doc.clientW} (overflow ${m.doc.overflowX})`
		)

	// The one thing every walk owes the harness first: this size's viewport.
	await page.set_viewport(size)
	await page.goto(`${base}${PLAY}`)
	await wait_for(page, `!!document.querySelector("[data-play=room]")`, "the room")
	// The default base's own answer, before the room is pointed anywhere: it is
	// a failure at `tarak:4040`, and a *late* failure landing after the stub's
	// would flip the chip back to `roster !`. Bounded and forgiving — what
	// matters is that it is behind us, not what it said.
	await page
		.waitFor(
			`document.querySelector("[data-play=status]")?.textContent.trim() !== "…"`,
			"the default base",
			15000
		)
		.catch(() => {})
	// The room's own way in: the `stage` disclosure opened, its input set with
	// the event Svelte's `bind:value` listens for, then `↻`.
	const pointed = await page.eval(`(() => {
		const box = document.querySelector(".stage")
		if (box) box.open = true
		const input = box?.querySelector("input")
		if (!input) return false
		input.value = ${JSON.stringify(stage)}
		input.dispatchEvent(new Event("input", { bubbles: true }))
		return true
	})()`)
	if (!pointed) throw new Error("the room has no stage field to point at the stub")
	await page.click("button.refresh")
	await wait_for(
		page,
		`document.querySelector("[data-play=status]")?.textContent.includes("voices")`,
		"the roster"
	)
	// The address is how the walk got here, not the room's look: fold the
	// disclosure back so the pictures show the header a person sees.
	await page.eval(`(() => { const b = document.querySelector(".stage"); if (b) b.open = false })()`)
	await page.settle()

	// ── voices: the roster as a picker, the composer, the empty answer ──
	const voices = await shoot("voices", size)
	no_overflow("voices", voices)

	const row = await page.eval(ROW_BOXES)
	if (!row.row || !row.control) {
		add(
			"row_control_inside",
			false,
			`the first roster row ${row.row ? `(data-voice=${row.voice})` : "is not drawn"}, ` +
				`so ${row.row ? "no [data-play=audition] stands inside it" : "neither is its audition"}`
		)
	} else {
		const inside = row.control.left >= row.row.left - 0.5 && row.control.right <= row.row.right + 0.5
		const centred = Math.abs(row.control.mid - row.row.mid) <= 2.5
		add(
			"row_control_inside",
			inside && centred,
			`the row (data-voice=${row.voice}) spans ${row.row.left}..${row.row.right}, ` +
				`its ${row.control_tag} audition ${row.control.left}..${row.control.right}` +
				(inside ? "" : " — outside the row horizontally") +
				`; the row's mid is ${row.row.mid}, the control's ${row.control.mid} ` +
				`(${(row.control.mid - row.row.mid).toFixed(1)} off)` +
				(centred ? "" : " — further than 2.5")
		)
	}

	const tag = await page.eval(`document.querySelector("[data-play=voice]")?.tagName ?? null`)
	add(
		"voice_is_a_control",
		tag === "SELECT",
		`[data-play=voice] is ${tag ?? "absent"}, not a SELECT`
	)

	// ── clone: the reference clip's one home ──
	await page.click("[data-play=tab][data-tab=clone]")
	await wait_for(page, `!!document.querySelector("[data-play=clone]")`, "the clone tab")
	await page.settle()
	no_overflow("clone", await shoot("clone", size))

	// ── advanced: the wire's knobs ──
	await page.click("[data-play=tab][data-tab=advanced]")
	await wait_for(page, `!!document.querySelector("[data-play=advanced]")`, "the advanced tab")
	await page.settle()
	no_overflow("advanced", await shoot("advanced", size))

	// ── answer: one Speak, one whole WAV body ──
	await page.click("[data-play=tab][data-tab=voices]")
	await wait_for(page, `!!document.querySelector("[data-play=voices]")`, "the roster list")
	await page.click("[data-play=speak]")
	// The player's download is the room's own "the answer landed" (a `src` and
	// a name are what draw it); the autoplay may be refused by the browser and
	// that is a refusal strip beside the player, not a missing answer.
	await wait_for(
		page,
		`!!document.querySelector("[data-play=answer] [data-play=download]")`,
		"the answer"
	)
	await page.settle()
	no_overflow("answer", await shoot("answer", size))

	const ans = await page.eval(ANSWER_BOXES)
	if (!ans.answer || !ans.say) {
		add(
			"answer_inside",
			false,
			`${ans.answer ? "the column (.say)" : "the answer"} is not drawn`
		)
	} else {
		const fits = ans.answer.width > 0 && ans.answer.right <= ans.say.right + 1 && ans.answer.left >= ans.say.left - 1
		add(
			"answer_inside",
			fits,
			`the answer is ${ans.answer.left}..${ans.answer.right} (w ${ans.answer.width}), ` +
				`its column .say ${ans.say.left}..${ans.say.right}`
		)
	}
	// The numbers the pictures carry away: the answer's box, its column, and
	// the row's own control — one key per size, so both sizes survive.
	evidence?.(`play-${size.name}`, { answer: ans.answer, say: ans.say, row: row.row, control: row.control })

	// ── streaming (optional, last): `pcm` + `sse`, heard as it lands ──
	// `sse` is not offered for a container format (`speech.js::streams_for`),
	// so the `pcm` chip comes first — the disabled radio is the room's own
	// rule, not a bug this walk is here to report.
	await page.click("[data-play=tab][data-tab=advanced]")
	await wait_for(page, `!!document.querySelector("[data-play=advanced]")`, "the advanced tab")
	await page.click("input[value=pcm]")
	await page.click("input[value=sse]")
	await page.click("[data-play=speak]")
	try {
		await wait_for(
			page,
			`!!document.querySelector("[data-play=streaming]")`,
			"the streaming line",
			10000
		)
		await page.settle()
		no_overflow("streaming", await shoot("streaming", size))
	} catch (e) {
		// The stub's frames are quick and the walk is late: a run that missed
		// the live window says so rather than pretending to a picture it has not
		// got. The four checkpoints above are the deliverable.
		console.log(`[pixels]   no streaming checkpoint at ${size.name}: ${e.message.split("\n")[0]}`)
	}
	// Stop, where it is still standing (the stream is over in about a second).
	const stop = await page.eval(`(() => {
		const b = [...document.querySelectorAll("button")].find((x) => x.textContent.trim() === "Stop")
		if (!b) return null
		const r = b.getBoundingClientRect()
		return { x: r.x + r.width / 2, y: r.y + r.height / 2 }
	})()`)
	if (stop) await page.click_at(stop.x, stop.y)

	if (bad.length)
		throw new Error(`play-audio, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}
