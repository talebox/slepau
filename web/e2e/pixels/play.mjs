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
 *   music      the room's other page: the header's Speech/Music switch centred
 *              in the bar, then the song page's own shape — style, lyrics,
 *              sections, Song
 *   music-working  a Song under way: the working line counting seconds
 *   music-song     the whole WAV body: the player, its download, the licence
 *   music-score    `json`: the ABC score, the timing rows, the whole record
 *   music-refusal  a stage started without the song weights (`no_yue2_stage`)
 *
 * **Its assertions**, failing the run by name (the pictures and the numbers
 * are written either way, `shoot.mjs`):
 *
 *   row_control_inside  at `voices`: a roster row's ▶ must be a control *of
 *                       that row* — inside its box horizontally, centred on
 *                       it vertically (it is the one thing a finger reaches
 *                       for; a ▶ floating at the margin is the bug the row
 *                       was rebuilt to end, `VoiceRow.svelte`)
 *   voice_names_the_pick  at `voices`: the composer's voice is a button that
 *                       names the chosen voice — with a thousand rows the
 *                       list is the picker, not a `<select>`
 *   facets_are_the_controls  at `voices`: the server's own facet counts are
 *                       drawn as the filter chips
 *   search_rides_the_server  at `voices`: typing in the box asks
 *                       `/v1/audio/voices?q=…&detail=summary&facets=1`
 *   audition_is_the_reference_clip  at `voices`: a row's ▶ hands the row's
 *                       own `audio_url` to the audio element — no synthesis
 *   clip_posted_as_recorded  at `clone`: a dropped WebM/Opus file travels
 *                       base64'd into `ref_audio`, with no `ref_text`
 *   derived_transcript_shown  at `clone`: the created record's own ASR
 *                       transcript is what the room shows back
 *   answer_inside       at `answer`: the answer's box must stay inside the
 *                       column that holds it (`.say`) — a player that pushes
 *                       the room wider than its pane
 *   mode_switch_centred  at the speech state: the Speech/Music switch is a
 *                       pair centred in the bar (`[data-play=mode]`), not two
 *                       buttons left where the lead happens to end
 *   switch_switches     the switch switches: `[data-play=music]` is drawn, no
 *                       `[data-play=tab]` survives, and the style field, the
 *                       lyrics editor, the section readout and Song are all
 *                       *inside* that root
 *   music_working_state  at `music-working`: the working line counts seconds
 *                       and names the cot mode — a song takes tens of seconds,
 *                       so a dead button is the bug this catches
 *   music_player        at `music-song`: a real `[data-play=player]` over an
 *                       `<audio src>` with its download — not just bytes
 *   music_licence       at `music-song`: the record's own licence sentence
 *                       (`CC-BY-NC-4.0`) is shown
 *   music_score_shown   at `music-score`: the ABC score's several lines, the
 *                       timing's stages each wearing a `data-stage`, the whole
 *                       record's download — and no base64 blob anywhere in
 *                       the page (the reader drops the latents' megabytes)
 *   music_refusal       at `music-refusal`: a stage without the song weights
 *                       names `no_yue2_stage`
 *   switch_back         the switch comes back: `[data-play=composer]` returns
 *                       and `[data-play=music]` is gone
 *   no_overflow         at **every** checkpoint: the document's own
 *                       `scrollWidth` must not exceed its `clientWidth` (the
 *                       room is `position: fixed`, so nothing may push the
 *                       page sideways)
 *
 * Every failure is collected and thrown at the end of the size's walk, so a
 * red run still has every picture of that size.
 */
import { tmpdir } from "node:os"
import { writeFileSync } from "node:fs"
import { join } from "node:path"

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
	"[data-play=audition-clip]",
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
	"[data-play=facets]",
	"[data-play=voice-row]",
	"[data-play=pick]",
	"[data-play=voice-row] [data-play=audition]",
	"[data-play=voice-row] [data-play=facts]",
	"[data-play=profile]",
	"[data-play=clone]",
	"[data-play=advanced]",
	// the room's two pages: the switch, and the song page's own hooks
	"[data-play=mode]",
	"[data-mode=speech]",
	"[data-mode=music]",
	"[data-play=music]",
	"[data-play=style]",
	"[data-play=lyrics-editor]",
	"[data-play=markers]",
	"[data-play=marker]",
	"[data-play=lyrics]",
	"[data-play=sections]",
	"[data-play=sing]",
	"[data-play=stop]",
	"[data-play=cot]",
	"[data-play=cot] [data-cot=full]",
	"[data-play=working]",
	"[data-play=music-facts]",
	"[data-play=licence]",
	"[data-play=music-empty]",
	"[data-play=replay]",
	"[data-play=replay-facts]",
	"[data-play=score]",
	"[data-play=timing]",
	"[data-play=timing] li",
	"[data-play=truncated]",
	"[data-play=record-download]",
	"[data-play=knobs]",
	"[data-play=knobs] input[value=json]",
	"[data-play=abc]",
	"[data-play=seed]",
	"[data-play=cfg]",
	"[data-play=max-tokens]",
	"[data-play=max-seconds]",
	"[data-play=abc-max-tokens]",
	"[data-play=steps]",
	"[data-play=core-frames]",
	"[data-play=halo-frames]",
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
	// **A wait that reports rather than throws.** Every music step below is a
	// named assertion: a road that answers nothing, or refuses, must leave the
	// size's other pictures and a failure that says which step missed — not a
	// thrown wait that takes the walk's tail with it.
	const ok = async (expression, what, timeout = 30000) => {
		try {
			await wait_for(page, expression, what, timeout)
			return true
		} catch {
			return false
		}
	}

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

	// **The list is the picker, the composer names it** (change d): with a
	// thousand rows the composer's voice is not a `<select>` — it is a quiet
	// control that names the chosen voice, and clicking it opens the list.
	const named = await page.eval(`(() => {
		const el = document.querySelector("[data-play=voice]")
		return el ? { tag: el.tagName, text: el.textContent.replace(/\\s+/g, " ").trim() } : null
	})()`)
	add(
		"voice_names_the_pick",
		named?.tag === "BUTTON" && /jade/i.test(named.text),
		`[data-play=voice] is ${named ? `a ${named.tag} saying "${named.text}"` : "absent"} — ` +
			`it must name the chosen voice, not list the roster`
	)

	// **The server's facets are the filter controls** (change d).
	const facet_fields = await page.eval(
		`[...document.querySelectorAll("[data-play=facets] [data-facet]")].map((e) => e.dataset.facet)`
	)
	add(
		"facets_are_the_controls",
		facet_fields.includes("gender") && facet_fields.includes("language_code"),
		`facets drawn: ${facet_fields.length ? facet_fields.join(", ") : "(none)"} — ` +
			`the server's own facet counts must be the filter controls`
	)

	// **The audition is the reference clip** (change a): a row's ▶ hands the
	// row's own `audio_url` to the room's audio element — no synthesis call.
	// The row's URL is a *path*, so it must arrive at the **stage's** own
	// origin: a src on the page's host is the bug the owner found, and a check
	// that only read the path's tail would pass with it.
	await page.click("[data-play=voice-row] [data-play=audition]")
	await page.settle(400)
	const audition_src = await page.eval(`document.querySelector("[data-play=audition-clip]")?.src ?? null`)
	add(
		"audition_is_the_reference_clip",
		!!audition_src &&
			audition_src.startsWith(`${stage}/v1/audio/voices/`) &&
			/\/audio$/.test(audition_src),
		`the audition element's src is ${audition_src ?? "(none)"} — it must be the stage's own clip ` +
			`route (${stage}/v1/audio/voices/<id>/audio), never the page's origin`
	)
	// Stop it again so the later checkpoints show the room at rest (the ▶ is
	// the same toggle).
	await page.click("[data-play=voice-row] [data-play=audition]")
	await page.settle(200)

	// **The search is the server's own `q`** (change d): typing asks
	// `/v1/audio/voices?q=…&detail=summary&facets=1`, and the page is what comes
	// back rather than a sheet filtered here.
	const before_search = Date.now()
	await page.eval(`(() => {
		const input = document.querySelector("[data-play=voices] input")
		if (!input) return
		input.value = "jade"
		input.dispatchEvent(new Event("input", { bubbles: true }))
	})()`)
	await page
		.waitFor(
			`document.querySelector("[data-play=count]")?.textContent.trim().startsWith("1 ")`,
			"the filtered page",
			5000
		)
		.catch(() => {})
	await page.settle(200)
	const asks = await page.request_log({
		from: before_search,
		match: (r) => r.url.includes("/v1/audio/voices?"),
	})
	const last_ask = asks[asks.length - 1]
	const count_line = await page.eval(
		`document.querySelector("[data-play=count]")?.textContent.replace(/\\s+/g, " ").trim() ?? null`
	)
	add(
		"search_rides_the_server",
		!!last_ask && /[?&]q=jade(&|$)/.test(last_ask.url) && /facets=1/.test(last_ask.url),
		`the last roster ask was ${last_ask ? last_ask.url : "(none)"}, the count line ${count_line} — ` +
			`the search must ride the server's own q, with its facets`
	)

	// ── clone: the reference clip's one home ──
	await page.click("[data-play=tab][data-tab=clone]")
	await wait_for(page, `!!document.querySelector("[data-play=clone]")`, "the clone tab")
	await page.settle()
	no_overflow("clone", await shoot("clone", size))

	// **A raw clip alone is enough** (changes b, c): a WebM/Opus file dropped on
	// the input travels as it came — base64'd into `ref_audio`, with no
	// `ref_text` — and the created record's own derived transcript is what the
	// room shows back.
	const webm = Buffer.from([
		0x1a, 0x45, 0xdf, 0xa3, 0x81, 0x00, 0x01, 0x42, 0x86, 0x81, 0x01, 0x00,
	])
	const clip_path = join(tmpdir(), `play-mic-${size.name}.webm`)
	writeFileSync(clip_path, webm)
	const before_create = Date.now()
	await page.set_files("[data-play=clone] input[type=file]", [clip_path])
	await page.settle(200)
	await page.click("[data-play=store]")
	await wait_for(page, `!!document.querySelector("[data-play=created]")`, "the created voice", 10000)
	await page.settle()
	const posts = await page.request_log({
		from: before_create,
		match: (r) => r.method === "POST" && r.url.includes("/v1/audio/voices"),
	})
	const made = posts[posts.length - 1]
	let posted = null
	try {
		posted = JSON.parse(made?.post ?? "")
	} catch {}
	const same_clip = posted?.ref_audio ? Buffer.from(posted.ref_audio, "base64").equals(webm) : false
	add(
		"clip_posted_as_recorded",
		same_clip && !("ref_text" in (posted ?? {})),
		`the create posted ${made ? (posted?.ref_audio ? `ref_audio (${posted.ref_audio.length} b64 chars)` : "no ref_audio") : "(no POST)"}` +
			`${"ref_text" in (posted ?? {}) ? ", and a ref_text" : ""} — the raw clip must travel alone, as recorded`
	)
	const derived = await page.eval(
		`document.querySelector("[data-play=created-text]")?.textContent.replace(/\\s+/g, " ").trim() ?? null`
	)
	add(
		"derived_transcript_shown",
		!!derived && derived.includes("derived"),
		`the created record showed ${derived ?? "(no transcript line)"} — the server's derived words must be shown back`
	)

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

	// ── music: the room's other page — the switch, a song, its score ──
	// The two pages are one pair in the header; the walk judges the *centre*,
	// measured while the speech page is still the one showing.
	const centred = await page.eval(`(() => {
${BOX_IN_PAGE}
		const cen = (sel) => {
			const b = box(document.querySelector(sel))
			return b ? px(b.left + b.width / 2) : null
		}
		return { mode: cen("[data-play=mode]"), bar: cen("[data-play=bar]") }
	})()`)
	const off = centred.mode != null && centred.bar != null ? centred.mode - centred.bar : null
	add(
		"mode_switch_centred",
		off != null && Math.abs(off) <= 6,
		`[data-play=mode] centre ${centred.mode ?? "(absent)"} vs [data-play=bar] centre ` +
			`${centred.bar ?? "(absent)"}` +
			(off == null ? "" : ` — ${off.toFixed(1)} off, the ceiling is 6`)
	)

	await page.click("[data-mode=music]")
	const arrived = await ok(`!!document.querySelector("[data-play=music]")`, "the music page", 8000)
	const shape = await page.eval(`(() => {
		const root = document.querySelector("[data-play=music]")
		const inroot = (sel) => {
			const el = document.querySelector(sel)
			return !!el && !!root && root.contains(el)
		}
		return {
			music: !!root,
			tab: !!document.querySelector("[data-play=tab]"),
			style: inroot("[data-play=style]"),
			lyrics: inroot("[data-play=lyrics-editor]"),
			sections: inroot("[data-play=sections]"),
			sing: inroot("[data-play=sing]"),
		}
	})()`)
	add(
		"switch_switches",
		arrived &&
			shape.music &&
			!shape.tab &&
			shape.style &&
			shape.lyrics &&
			shape.sections &&
			shape.sing,
		`the music page ${shape.music ? "is drawn" : "never landed"}, [data-play=tab] ` +
			`${shape.tab ? "is still there" : "is gone"}; inside it: style ${shape.style}, ` +
			`lyrics editor ${shape.lyrics}, sections ${shape.sections}, sing ${shape.sing}`
	)
	no_overflow("music", await shoot("music", size))

	// The answer needs the page to exist at all; without it the clicks below
	// have no target and the walk has nothing to say about a song.
	if (shape.music) {
		// **The defaults are a valid brief**: the page's own style line, lyrics
		// with their markers, cot `full` and `wav` — one click, one song.
		await page.click("[data-play=sing]")
		const working = await ok(`!!document.querySelector("[data-play=working]")`, "the working line", 8000)
		const working_text = await page.eval(
			`document.querySelector("[data-play=working]")?.textContent.replace(/\\s+/g, " ").trim() ?? null`
		)
		add(
			"music_working_state",
			working && /\d+\s*s/.test(working_text ?? "") && /cot full/.test(working_text ?? ""),
			`the working line said ${working_text ? `“${working_text}”` : "(nothing)"} — ` +
				`it must count seconds and name the cot mode`
		)
		no_overflow("music-working", await shoot("music-working", size))

		// The whole WAV body: the family's player over the blob, its download,
		// and the record's licence — the three things a person is handed.
		const sung = await ok(
			`!!document.querySelector("[data-play=music] [data-play=download]")`,
			"the song",
			15000
		)
		const player = await page.eval(`(() => {
			const root = document.querySelector("[data-play=music]")
			const p = root?.querySelector("[data-play=player]")
			// The element is the player's engine, not its chrome: it is the
			// container's own sibling (Player.svelte), not a child of it.
			const a = root?.querySelector("audio") ?? null
			return {
				player: !!p,
				audio: !!a,
				src: a?.getAttribute("src") ?? null,
				download: !!p?.querySelector("[data-play=download]"),
				licence:
					document.querySelector("[data-play=music] [data-play=licence]")?.textContent
						.replace(/\\s+/g, " ")
						.trim() ??
					null,
			}
		})()`)
		add(
			"music_player",
			sung && player.player && player.audio && !!player.src && player.download,
			`the player ${player.player ? "is drawn" : "is absent"}, its <audio> ` +
				`${player.audio ? `carries ${player.src}` : "is absent"}, the download ` +
				`${player.download ? "is there" : "is missing"}`
		)
		add(
			"music_licence",
			(player.licence ?? "").includes("CC-BY-NC-4.0"),
			`the licence line said ${player.licence ? `“${player.licence}”` : "(nothing)"} — ` +
				`the record's own licence must be shown`
		)
		no_overflow("music-song", await shoot("music-song", size))

		// **`json` is the record, not the audio**: the ABC score the box wrote and
		// the per-stage timing — and the latents the reader deliberately drops.
		await page.click("[data-play=knobs] input[value=json]")
		await page.click("[data-play=sing]")
		const scored = await ok(`!!document.querySelector("[data-play=score]")`, "the score", 15000)
		const score = await page.eval(`(() => {
			const pre = document.querySelector("[data-play=score]")
			const lis = [...document.querySelectorAll("[data-play=timing] li")]
			return {
				lines: (pre?.textContent ?? "").split("\\n").filter((l) => l.trim()).length,
				stages: lis.map((li) => li.dataset.stage ?? null),
				record: !!document.querySelector("[data-play=record-download]"),
				// The record's latents are megabytes of base64 float32; the reader
				// must leave them behind. A 40-char run is the blob's own shape —
				// strict where a word the prose might carry is not.
				blob: /[A-Za-z0-9+/]{40,}={0,2}/.test(
					document.querySelector("[data-play=music]")?.textContent ?? ""
				),
			}
		})()`)
		add(
			"music_score_shown",
			scored &&
				score.lines >= 3 &&
				score.stages.length >= 5 &&
				score.stages.every((s) => !!s) &&
				score.record &&
				!score.blob,
			`the score ${score.lines} lines, ${score.stages.length} timing rows ` +
				`[${score.stages.join(", ")}], the whole record's download ` +
				`${score.record ? "is there" : "is missing"}` +
				(score.blob ? ", and a base64 blob leaked into the page" : "")
		)
		no_overflow("music-score", await shoot("music-score", size))

		// **The refusal the route has and the walk can reach**: a stage started
		// without the song weights, asked for by name through the style line.
		await page.eval(`(() => {
			const input = document.querySelector("[data-play=style]")
			if (!input) return
			input.value = "no-stage"
			input.dispatchEvent(new Event("input", { bubbles: true }))
		})()`)
		await page.click("[data-play=sing]")
		const refused = await ok(
			`!!document.querySelector("[data-play=music] [data-play=refusal]")`,
			"the refusal",
			15000
		)
		const refusal_text = await page.eval(
			`document.querySelector("[data-play=music] [data-play=refusal]")?.textContent.replace(/\\s+/g, " ").trim() ?? null`
		)
		add(
			"music_refusal",
			refused && /no_yue2_stage/.test(refusal_text ?? ""),
			`the refusal said ${refusal_text ? `“${refusal_text}”` : "(nothing)"} — ` +
				`a stage without the song weights must name no_yue2_stage`
		)
		no_overflow("music-refusal", await shoot("music-refusal", size))

		evidence?.(`play-${size.name}-music`, {
			switch_centre: centred,
			working: working_text,
			licence: player.licence,
			score_lines: score.lines,
			timing_stages: score.stages,
			refusal: refusal_text,
		})
	}

	await page.click("[data-mode=speech]")
	const back = await ok(`!!document.querySelector("[data-play=composer]")`, "the speech page back", 8000)
	const still = await page.eval(`!!document.querySelector("[data-play=music]")`)
	add(
		"switch_back",
		back && !still,
		`[data-play=composer] ${back ? "is back" : "never returned"}, [data-play=music] ` +
			`${still ? "is still drawn" : "is gone"}`
	)

	if (bad.length)
		throw new Error(`play-audio, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}
