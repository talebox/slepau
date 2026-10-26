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
 *   music      the room's other page: the header's three-page switch centred
 *              in the bar, then the song page's own shape — style, lyrics,
 *              sections, Song
 *   music-working  a Song under way: the working line counting seconds
 *   music-song     the whole WAV body: the player, its download, the licence
 *   music-score    `json`: the ABC score, the timing rows, the whole record
 *   music-refusal  a stage started without the song weights (`no_yue2_stage`)
 *   pipeline   the room's third page: the live voice session, its session bar
 *              and three lamps, the act and the waterfall
 *   pipeline-text   a typed turn's closed card: the stub's own answer words
 *   pipeline-waterfall  that card's legs, in stage order, with the ones this
 *              road did not use drawn `—`
 *   pipeline-endpoint   a dropped WAV clip, paced as `AUDIO`, closed by the
 *              endpoint detector — the only road that fills `t_end_of_turn_at`
 *   pipeline-cancel  a `✕ cancel` mid-answer: the interruption on the live
 *              turn, and the card it leaves behind
 *   pipeline-knobs  every `HELLO`-fixed knob, and the connect control the
 *              session bar owns
 * *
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
 *   mode_switch_centred  at the speech state: the Speech/Music/Pipeline switch
 *                       is **three** buttons, each inside the group's own box
 *                       (`[data-play=mode]`), the group centred in the bar —
 *                       not three buttons left where the lead happens to end
 *   switch_switches     the switch switches: `[data-play=music]` is drawn, no
 *                       `[data-play=tab]` survives, and the style field, the
 *                       lyrics editor, the section readout and Song are all
 *                       *inside* that root — the music page only; the new
 *                       facts below are what cover Pipeline
 * *   music_working_state  at `music-working`: the working line counts seconds
 *                       and names the cot mode — a song takes tens of seconds,
 *                       so a dead button is the bug this catches
 *   music_player        at `music-song`: a real `[data-play=player]` over a
 *                       media element with a `src`, with its download — not just bytes
 *   music_licence       at `music-song`: the record's own licence sentence
 *                       (`CC-BY-NC-4.0`) is shown
 *   music_score_shown   at `music-score`: the ABC score's several lines, the
 *                       timing's stages each wearing a `data-stage`, the whole
 *                       record's download — and no base64 blob anywhere in
 *                       the page (the reader drops the latents' megabytes)
 *   music_refusal       at `music-refusal`: a stage without the song weights
 *                       names `no_yue2_stage`
 *   pipeline_is_the_third_page  at `pipeline`: clicking the third button
 *                       draws `[data-play=pipeline]`, no `[data-play=tab]`
 *                       survives, and the session bar, the act, the player's
 *                       own host element and the waterfall are all inside it
 *   session_is_live     at `pipeline`: `[data-play=session-state]` says
 *                       `session live`, `[data-lamp]` draws exactly the three
 *                       stages (`asr`, `turn`, `voice`), each reading `real`
 *                       (the wire's own `stub` object, not a guess), and
 *                       `[data-play=session-facts]` names the rate the room
 *                       declared in `HELLO`
 *   typed_turn_is_a_turn  a typed turn: `[data-play=clauses]` and the player's
 *                       chrome were **seen while the turn was live**, and the
 *                       card it closed with carries the stub's own answer
 *                       words — a turn with no microphone and no permission
 *   waterfall_keeps_the_unused_legs  that card's `[data-play=legs]` lists all
 *                       ten legs in stage order, `t_ttft` is a real number and
 *                       `t_audio_first_recv` reads exactly `—` (no audio came
 *                       up the wire — `—` is not `0`), with one turn and no
 *                       `[data-play=compare]` yet
 *   endpoint_fills_the_end_of_turn  a dropped WAV clip, paced as `AUDIO` by
 *                       the page, has `t_end_of_turn_at` and `t_first_partial`
 *                       as numbers on its card while the typed turn's card
 *                       still shows `—` there, and the second turn draws
 *                       `[data-play=compare]` — the detector is the only road
 *                       that fills that leg
 *   cancel_is_a_barge_in  a `✕ cancel` ~400 ms into a long answer: the
 *                       `interrupted` line is drawn **while the turn is still
 *                       live**, and the card it closes is marked `interrupted`
 *                       and carries the interruption line rather than a
 *                       `[data-leg=t_interrupted]` (it is not a waterfall leg)
 *   pipeline_knobs_are_knobs  `[data-play=voice]`, `silence`, `max-tokens`,
 *                       `system-mode`, `instructions` and `announce` are all
 *                       drawn in the pipeline root's `.side` column, and
 *                       `[data-play=connect]` in the session bar that same
 *                       root owns (the page's own place for it)
 *   switch_back         the switch comes back: `[data-play=composer]` returns
 *                       and the last page visited (`[data-play=pipeline]`, and
 *                       `[data-play=music]` before it) is gone
 *   switch_writes_a_path  after the switch to Pipeline the URL is
 *                       `/play/audio/pipeline` — **the section is in the path**,
 *                       so a reload has somewhere to land (the owner,
 *                       2026-10-16: *give each section speech|music|pipeline a
 *                       path so a reload doesn't take me off the section*)
 *   reload_keeps_the_section  a **cold load** of `/play/audio/pipeline` draws
 *                       the pipeline page: the same URL a reload makes, without
 *                       a click (`Audio.svelte` reads its route's own `section`)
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
	// the room's three pages: the switch, and the song page's own hooks
	"[data-play=mode]",
	"[data-mode=speech]",
	"[data-mode=music]",
	"[data-mode=pipeline]",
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
	// the pipeline page: the live session, the act, its cards and the
	// waterfall — the hooks the third page's own numbers are about
	"[data-play=pipeline]",
	"[data-play=pipeline] [data-play=session]",
	"[data-play=session-state]",
	"[data-play=session-facts]",
	"[data-lamp=asr]",
	"[data-lamp=turn]",
	"[data-lamp=voice]",
	"[data-play=act]",
	"[data-play=say]",
	"[data-play=send]",
	"[data-play=talk]",
	"[data-play=clip]",
	"[data-play=commit]",
	"[data-play=cancel]",
	"[data-play=open-turn]",
	"[data-play=clauses]",
	"[data-play=interrupted]",
	"[data-play=waterfall]",
	"[data-play=compare]",
	"[data-play=turn-card]",
	"[data-play=legs]",
	"[data-play=pipeline-knobs]",
	"[data-play=silence]",
	"[data-play=system-mode]",
	"[data-play=instructions]",
	"[data-play=announce]",
	"[data-play=connect]",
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
	// **Three pages, one segmented control.** The switch is not a pair any
	// more: all three buttons must be drawn, each *inside* the group's own box,
	// and the group still centred in the bar — measured while the speech page
	// is the one showing, so the number is the bar's and not a page's.
	const centred = await page.eval(`(() => {
${BOX_IN_PAGE}
		const cen = (sel) => {
			const b = box(document.querySelector(sel))
			return b ? px(b.left + b.width / 2) : null
		}
		const group = box(document.querySelector("[data-play=mode]"))
		const inside = (sel) => {
			const b = box(document.querySelector(sel))
			return !!b && !!group && b.left >= group.left - 0.5 && b.right <= group.right + 0.5
		}
		return {
			mode: cen("[data-play=mode]"),
			bar: cen("[data-play=bar]"),
			group,
			speech: inside("[data-mode=speech]"),
			music: inside("[data-mode=music]"),
			pipeline: inside("[data-mode=pipeline]"),
		}
	})()`)
	const off = centred.mode != null && centred.bar != null ? centred.mode - centred.bar : null
	const in_group = centred.speech && centred.music && centred.pipeline
	add(
		"mode_switch_centred",
		off != null && Math.abs(off) <= 6 && in_group,
		`the switch's three buttons — Speech, Music, Pipeline — are ` +
			`${in_group ? "each inside" : `drawn ${[centred.speech, centred.music, centred.pipeline].filter(Boolean).length} of 3 inside`} ` +
			`the [data-play=mode] group ${centred.group ? `${centred.group.left}..${centred.group.right}` : "(absent)"}; ` +
			`its centre ${centred.mode ?? "(absent)"} vs [data-play=bar]'s ${centred.bar ?? "(absent)"}` +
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
			// The element is the player's engine, not its chrome: the shell's one
			// media element, adopted into the player's own box (Player.svelte).
			const a = root?.querySelector("audio, video") ?? null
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
			`the player ${player.player ? "is drawn" : "is absent"}, its media element ` +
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

	// ── pipeline: the room's third page — a live session, and its waterfall ──
	// The stage field was pointed at the stub at the top of this walk, and the
	// page takes the room's base **when it mounts**: the switch has to come
	// after the pointing, which it does.
	await page.click("[data-mode=pipeline]")
	const piped = await ok(`!!document.querySelector("[data-play=pipeline]")`, "the pipeline page", 8000)
	const piped_shape = await page.eval(`(() => {
		const root = document.querySelector("[data-play=pipeline]")
		const inroot = (sel) => {
			const el = document.querySelector(sel)
			return !!el && !!root && root.contains(el)
		}
		return {
			pipeline: !!root,
			tab: !!document.querySelector("[data-play=tab]"),
			session: inroot("[data-play=pipeline] [data-play=session]"),
			act: inroot("[data-play=act]"),
			// the player's *host* is the engine the family mounts whether or not
			// a frame has landed; its chrome (data-play=player) is only drawn
			// once audio does, which the typed turn's own fact judges
			player: !!root?.querySelector("audio, video"),
			waterfall: inroot("[data-play=waterfall]"),
		}
	})()`)
	add(
		"pipeline_is_the_third_page",
		piped &&
			piped_shape.pipeline &&
			!piped_shape.tab &&
			piped_shape.session &&
			piped_shape.act &&
			piped_shape.player &&
			piped_shape.waterfall,
		`the pipeline page ${piped_shape.pipeline ? "is drawn" : "never landed"}, [data-play=tab] ` +
			`${piped_shape.tab ? "is still there" : "is gone"}; inside it: the session bar ` +
			`${piped_shape.session}, the act ${piped_shape.act}, the player's host ` +
			`${piped_shape.player}, the waterfall ${piped_shape.waterfall}`
	)
	// **The section is in the path** (the owner, 2026-10-16): the switch is a
	// navigation now, so the page it opened has to be in the URL — that is what
	// a reload has to land on, checked cold at the end of the walk.
	const piped_url = await page.eval("location.pathname")
	add(
		"switch_writes_a_path",
		String(piped_url).endsWith("/pipeline"),
		`after the switch the URL is ${piped_url} — the section must be in it`
	)
	await page.settle()
	no_overflow("pipeline", await shoot("pipeline", size))

	// ── session: the connection the page holds open, and its three lamps ──
	// `ready` is read, not assumed: the room draws `stub`/`real` per stage from
	// the wire's own `stub` object, and the facts line says which rate the
	// client *declared* separately from the rate the box answers at.
	const live = await ok(
		`document.querySelector("[data-play=session-state]")?.textContent.trim() === "session live"`,
		"the live session",
		10000
	)
	const session = await page.eval(`(() => ({
		state: document.querySelector("[data-play=session-state]")?.textContent.trim() ?? null,
		facts: document.querySelector("[data-play=session-facts]")?.textContent.replace(/\\s+/g, " ").trim() ?? null,
		lamps: [...document.querySelectorAll("[data-lamp]")].map((el) => ({
			key: el.dataset.lamp,
			text: el.textContent.replace(/\\s+/g, " ").trim(),
			real: el.classList.contains("real"),
		})),
	}))()`)
	const lamp_keys = session.lamps.map((l) => l.key).join(",")
	const declared = /([0-9]+) Hz declared/.exec(session.facts ?? "")
	add(
		"session_is_live",
		live &&
			lamp_keys === "asr,turn,voice" &&
			session.lamps.every((l) => l.real && /real$/.test(l.text)) &&
			!!declared,
		`the session bar said ${session.state ? `“${session.state}”` : "(nothing)"}; ` +
			`[data-lamp] drew ${session.lamps.length ? session.lamps.map((l) => `${l.key} “${l.text}”`).join(", ") : "nothing"} ` +
			`(three lamps, each real, is the fact); the facts line ` +
			`${session.facts ? `named “${declared ? `${declared[1]} Hz declared` : session.facts}”` : "is absent"}`
	)

	// ── typed turn: the road that needs no microphone and no permission ──
	// The live turn is caught **while it is live**: `[data-play=clauses]` and
	// the player's chrome exist only between the first clause and `turn.done`,
	// which is exactly what a picture of the closed card cannot show.
	//
	// **Every step below is a named miss rather than a thrown walk.** A session
	// the page never got up (a refusal from the stage, a socket the browser would
	// not open) leaves the facts to say so one by one — and the pictures of this
	// size still land.
	if (!live)
		console.log(
			`[pixels]   no pipeline session at ${size.name}: the room never reached the stage, ` +
				`so every fact below that needs a turn will name its own miss`
		)
	await page.eval(`(() => {
		const input = document.querySelector("[data-play=say]")
		if (!input) return
		input.value = "hello there"
		input.dispatchEvent(new Event("input", { bubbles: true }))
	})()`)
	await ok(`!document.querySelector("[data-play=send]")?.disabled`, "the send button enabled", 3000)
	await page.click("[data-play=send]")
	const live_turn = await ok(
		`!!document.querySelector("[data-play=open-turn]") && ` +
			`!!document.querySelector("[data-play=clauses]") && ` +
			`!!document.querySelector("[data-play=pipeline] [data-play=player]")`,
		"the live turn's clauses and the audio that landed",
		10000
	)
	const carded = await ok(`!!document.querySelector("[data-play=turn-card]")`, "the turn's card", 10000)
	await page.settle()
	const typed = await page.eval(`(() => {
		const card = document.querySelector("[data-play=turn-card]")
		return {
			cards: document.querySelectorAll("[data-play=turn-card]").length,
			header: card?.querySelector("header")?.textContent.replace(/\\s+/g, " ").trim() ?? null,
			answer: card?.querySelector("[data-play=answer]")?.textContent.replace(/\\s+/g, " ").trim() ?? null,
		}
	})()`)
	add(
		"typed_turn_is_a_turn",
		live_turn && carded && /Hello there/.test(typed.answer ?? "") && /stub/.test(typed.answer ?? ""),
		`the live turn ${live_turn ? "showed its clauses and a player" : "was never caught with clauses and a player"}; ` +
			`the card (${typed.header ?? "none"}) said “${typed.answer ?? "(no answer)"}” — the stub's own words`
	)
	no_overflow("pipeline-text", await shoot("pipeline-text", size))

	// ── the waterfall: every leg in stage order, and the ones this road did not use ──
	const LEG_ORDER = [
		"t_audio_first_recv",
		"t_first_partial",
		"t_end_of_turn_at",
		"t_end_of_turn_delivered",
		"t_final",
		"t_ttft",
		"t_first_clause",
		"t_first_tts_byte",
		"t_first_audio_delta",
		"t_response_done",
	]
	const legs_js = `(() => {
		const cards = [...document.querySelectorAll("[data-play=turn-card]")]
		const card = cards[0] ?? null
		const ms = (c, key) => c?.querySelector("[data-leg=" + key + "] .ms")?.textContent.trim() ?? null
		return {
			order: [...document.querySelectorAll("[data-play=turn-card] [data-leg]")].map((l) => l.dataset.leg),
			ttft: ms(card, "t_ttft"),
			audio_recv: ms(card, "t_audio_first_recv"),
			compare: !!document.querySelector("[data-play=compare]"),
			cards: cards.length,
		}
	})()`
	const wf = await page.eval(legs_js)
	const a_number = (v) => /^[0-9]+\.[0-9][0-9] s$/.test(v ?? "")
	add(
		"waterfall_keeps_the_unused_legs",
		wf.order.join(",") === LEG_ORDER.join(",") &&
			a_number(wf.ttft) &&
			wf.audio_recv === "—" &&
			!wf.compare,
		`[data-play=legs] listed ${wf.order.length} legs in order [${wf.order.join(", ")}]; ` +
			`t_ttft reads ${wf.ttft ?? "(absent)"} and t_audio_first_recv ${wf.audio_recv ?? "(absent)"} ` +
			`on a typed turn (no audio came up the wire, so it is “—” and never “0”); ` +
			`[data-play=compare] is ${wf.compare ? "drawn with one turn" : "absent with one turn"}`
	)
	no_overflow("pipeline-waterfall", await shoot("pipeline-waterfall", size))

	// ── the endpoint road: a dropped clip, and the detector that closes it ──
	// The chip first: only the detector fills `t_end_of_turn_at`, and a clip
	// paced as `AUDIO` is the one way this walk can speak without a
	// microphone (headless chromium has no capture device at all).
	const endpoint_chip = `document.querySelector("input[name=pipe-close][value=endpoint]")`
	const chip_there = await page.eval(`!!${endpoint_chip}`)
	if (chip_there) await page.click_expr(`${endpoint_chip}?.closest("label")`)
	let endpoint_on = chip_there ? await page.eval(`${endpoint_chip}?.checked ?? false`) : false
	if (chip_there && !endpoint_on)
		endpoint_on = await page.eval(`(() => {
			const i = ${endpoint_chip}
			if (!i) return false
			;(i.closest("label") ?? i).click()
			return i.checked
		})()`)
	// **A real WAV, built here**: ~0.5 s of quiet 220 Hz tone, mono, 16-bit,
	// with its own 44-byte RIFF header — what the page decodes at the declared
	// rate and paces into `AUDIO` frames as if it were live.
	const CLIP_SAMPLES = 24000 / 2
	const clip_pcm = Buffer.alloc(CLIP_SAMPLES * 2)
	for (let i = 0; i < CLIP_SAMPLES; i++)
		clip_pcm.writeInt16LE(Math.round(Math.sin((2 * Math.PI * 220 * i) / 24000) * 0.1 * 0x7fff), i * 2)
	const clip_wav = Buffer.alloc(44 + clip_pcm.length)
	clip_wav.write("RIFF", 0, "ascii")
	clip_wav.writeUInt32LE(36 + clip_pcm.length, 4)
	clip_wav.write("WAVE", 8, "ascii")
	clip_wav.write("fmt ", 12, "ascii")
	clip_wav.writeUInt32LE(16, 16)
	clip_wav.writeUInt16LE(1, 20) // PCM
	clip_wav.writeUInt16LE(1, 22) // mono
	clip_wav.writeUInt32LE(24000, 24)
	clip_wav.writeUInt32LE(24000 * 2, 28)
	clip_wav.writeUInt16LE(2, 32)
	clip_wav.writeUInt16LE(16, 34)
	clip_wav.write("data", 36, "ascii")
	clip_wav.writeUInt32LE(clip_pcm.length, 40)
	clip_pcm.copy(clip_wav, 44)
	const voice_clip_path = join(tmpdir(), `play-pipeline-${size.name}.wav`)
	writeFileSync(voice_clip_path, clip_wav)
	const cards_before = await page.eval(`document.querySelectorAll("[data-play=turn-card]").length`)
	await page.set_files("[data-play=clip] input[type=file]", [voice_clip_path])
	const clip_arrived = await ok(
		`document.querySelectorAll("[data-play=turn-card]").length > ${cards_before}`,
		"the clip's own turn",
		15000
	)
	await page.settle()
	const end = await page.eval(`(() => {
		const cards = [...document.querySelectorAll("[data-play=turn-card]")]
		const num = (c, key) => c?.querySelector("[data-leg=" + key + "] .ms")?.textContent.trim() ?? null
		const typed_card = cards.find((c) => /(^|\\s)text(\\s|$)/.test(c.querySelector("header")?.textContent ?? ""))
		return {
			cards: cards.length,
			header: cards[0]?.querySelector("header")?.textContent.replace(/\\s+/g, " ").trim() ?? null,
			end: num(cards[0], "t_end_of_turn_at"),
			partial: num(cards[0], "t_first_partial"),
			typed_end: num(typed_card, "t_end_of_turn_at"),
			typed_partial: num(typed_card, "t_first_partial"),
			compare: !!document.querySelector("[data-play=compare]"),
			clip_label: document.querySelector("[data-play=clip]")?.textContent.replace(/\\s+/g, " ").trim() ?? null,
			note: document.querySelector("[data-play=session-note]")?.textContent.trim() ?? null,
			refusal: document.querySelector("[data-play=refusal]")?.textContent.replace(/\\s+/g, " ").trim() ?? null,
			errors: (window.__errors ?? []).slice(-4),
		}
	})()`)
	add(
		"endpoint_fills_the_end_of_turn",
		endpoint_on &&
			clip_arrived &&
			a_number(end.end) &&
			a_number(end.partial) &&
			end.typed_end === "—" &&
			end.typed_partial === "—" &&
			end.compare,
		`the endpoint chip was ${endpoint_on ? "on" : "never set"}; the clip's card (${end.header ?? "none"}) ` +
			`says end of turn ${end.end ?? "(absent)"} and first partial ${end.partial ?? "(absent)"}` +
			` — the detector is the only road that fills them; the typed turn's card still says ` +
			`${end.typed_end ?? "(absent)"} and ${end.typed_partial ?? "(absent)"}; ` +
			`[data-play=compare] is ${end.compare ? "drawn" : "missing"} with ${end.cards} turns; ` +
			`the clip label reads “${end.clip_label ?? "(absent)"}”, the session note ` +
			`“${end.note ?? "(none)"}”, the refusal strip ${end.refusal ? `“${end.refusal}”` : "(empty)"}` +
			`${end.errors?.length ? `, page errors [${end.errors.join(" | ")}]` : ""}`
	)
	no_overflow("pipeline-endpoint", await shoot("pipeline-endpoint", size))

	// ── cancel: the page's own barge-in, mid-answer ──
	// The stub answers a turn naming `cancel` with twelve clauses, so the ✕ has
	// something to land in the middle of; `interrupted` is caught on the *live*
	// turn, and the card it closes is the one that stays.
	await page.eval(`(() => {
		const input = document.querySelector("[data-play=say]")
		if (!input) return
		input.value = "cancel me"
		input.dispatchEvent(new Event("input", { bubbles: true }))
	})()`)
	await ok(`!document.querySelector("[data-play=send]")?.disabled`, "the send button enabled again", 3000)
	await page.click("[data-play=send]")
	const cancel_chip = await ok(`!!document.querySelector("[data-play=cancel]")`, "the cancel chip", 8000)
	await page.settle(400)
	if (cancel_chip) await page.click("[data-play=cancel]")
	const interrupted = await ok(
		`!!document.querySelector("[data-play=open-turn] [data-play=interrupted]")`,
		"the interruption while the turn is live",
		8000
	)
	const interrupted_text = await page.eval(
		`document.querySelector("[data-play=interrupted]")?.textContent.replace(/\\s+/g, " ").trim() ?? null`
	)
	const barged = await ok(
		`/interrupted/.test(document.querySelector("[data-play=turn-card] header")?.textContent ?? "")`,
		"the interrupted card",
		8000
	)
	const barge = await page.eval(`(() => {
		const card = document.querySelector("[data-play=turn-card]")
		const lines = [...(card?.querySelectorAll("p") ?? [])].map((p) => p.textContent.replace(/\\s+/g, " ").trim())
		return {
			header: card?.querySelector("header")?.textContent.replace(/\\s+/g, " ").trim() ?? null,
			line: lines.find((t) => /interrupted/.test(t)) ?? null,
			leg: !!card?.querySelector("[data-leg=t_interrupted]"),
		}
	})()`)
	add(
		"cancel_is_a_barge_in",
		interrupted &&
			/cancel/.test(interrupted_text ?? "") &&
			barged &&
			!!barge.line &&
			/cancel/.test(barge.line) &&
			!barge.leg,
		`[data-play=interrupted] ${interrupted ? `was drawn while the turn was live, saying “${interrupted_text}”` : "never appeared on the live turn"}; ` +
			`the newest card (${barge.header ?? "none"}) carries the line ${barge.line ? `“${barge.line}”` : "(none)"} ` +
			`and ${barge.leg ? "wrongly has" : "has no"} [data-leg=t_interrupted] — the interruption is not a waterfall leg`
	)
	no_overflow("pipeline-cancel", await shoot("pipeline-cancel", size))

	// ── the knobs: everything `HELLO`-fixed, and the one control that re-sends them ──
	const knobs = await page.eval(`(() => {
		const root = document.querySelector("[data-play=pipeline]")
		const side = root?.querySelector(".side") ?? null
		const in_side = (sel) => {
			const el = document.querySelector(sel)
			return !!el && !!side && side.contains(el)
		}
		const connect = document.querySelector("[data-play=connect]")
		return {
			side: !!side,
			voice: in_side("[data-play=voice]"),
			silence: in_side("[data-play=silence]"),
			max_tokens: in_side("[data-play=max-tokens]"),
			system_mode: in_side("[data-play=system-mode]"),
			instructions: in_side("[data-play=instructions]"),
			announce: in_side("[data-play=announce]"),
			// connect is the session bar's own control, not a knob: it is in the
			// same root's .say column, where the state it re-opens is
			connect: !!connect && !!root && root.contains(connect),
			connect_bar: !!connect && !!document.querySelector("[data-play=pipeline] [data-play=session]")?.contains(connect),
		}
	})()`)
	add(
		"pipeline_knobs_are_knobs",
		knobs.side &&
			knobs.voice &&
			knobs.silence &&
			knobs.max_tokens &&
			knobs.system_mode &&
			knobs.instructions &&
			knobs.announce &&
			knobs.connect_bar,
		`in the pipeline root's .side column: voice ${knobs.voice}, endpoint.silence_ms ${knobs.silence}, ` +
			`gen.max_tokens ${knobs.max_tokens}, system_mode ${knobs.system_mode}, ` +
			`voice_instructions ${knobs.instructions}, SPEAKING ${knobs.announce}; ` +
			`the connect/↻ control is ${knobs.connect_bar ? "in the session bar" : knobs.connect ? "in the root but not the session bar" : "absent"} ` +
			`(the page's own place for it — re-opening the session is the bar's act, not a knob)`
	)
	await page.settle()
	no_overflow("pipeline-knobs", await shoot("pipeline-knobs", size))

	evidence?.(`play-${size.name}-pipeline`, {
		session: session.facts,
		lamps: session.lamps,
		declared_rate: declared ? Number(declared[1]) : null,
		answer: typed.answer,
		legs: wf.order,
		ttft: wf.ttft,
		clip_legs: { end_of_turn: end.end, first_partial: end.partial, header: end.header },
		interrupted: interrupted_text,
		cancel_card: barge.header,
		knobs,
	})

	// **The switch back, and a page that stops answering.** The header's own
	// control is clicked where it is drawn — the bar is `position: fixed`, so
	// there is nothing to scroll to and `scrollIntoView` is the wrong lever —
	// and every call here is bounded: the 390px size hung twice at exactly this
	// step (the renderer stopped answering CDP after the knobs' picture), and a
	// page that goes quiet must be a named miss, never a walk that never ends.
	const bounded = (promise, ms = 5000) =>
		Promise.race([promise, new Promise((r) => setTimeout(() => r(null), ms))])
	const back_at = await bounded(
		page.eval(`(() => {
			const r = document.querySelector("[data-mode=speech]")?.getBoundingClientRect()
			return r ? { x: r.x + r.width / 2, y: r.y + r.height / 2 } : null
		})()`)
	)
	if (back_at) await bounded(page.click_at(back_at.x, back_at.y))
	else console.log(`[pixels]   the header stopped answering at ${size.name} — the switch back was not clicked`)
	const back = await bounded(ok(`!!document.querySelector("[data-play=composer]")`, "the speech page back", 8000), 12000)
	const left = (await bounded(
		page.eval(
			`({ music: !!document.querySelector("[data-play=music]"), pipeline: !!document.querySelector("[data-play=pipeline]") })`
		)
	)) ?? { music: false, pipeline: false }
	add(
		"switch_back",
		back && !left.music && !left.pipeline,
		`[data-play=composer] ${back == null ? "could not be read — the page stopped answering" : back ? "is back" : "never returned"}, ` +
			`[data-play=music] ${left.music ? "is still drawn" : "is gone"}, [data-play=pipeline] ` +
			`${left.pipeline ? "is still drawn" : "is gone"} — the last page visited must go too`
	)

	// ── a reload keeps the section (the owner, 2026-10-16) ──
	// Cold-load the section's own path rather than clicking a fourth time: what
	// was asked for is that a reload lands where the person was, and the 390px
	// hang above is why every call here is bounded.
	await bounded(page.goto(`${base}${PLAY}/pipeline`), 15000)
	const kept = await bounded(
		ok(`!!document.querySelector("[data-play=pipeline]")`, "the pipeline page on a cold load", 8000),
		12000
	)
	const landed = (await bounded(page.eval("location.pathname"))) ?? "(unreadable)"
	add(
		"reload_keeps_the_section",
		!!kept && String(landed).endsWith("/pipeline"),
		`${PLAY}/pipeline, loaded cold: the pipeline page ${kept ? "is drawn" : "never landed"} at ${landed}`
	)

	if (bad.length)
		throw new Error(`play-audio, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}
