#!/usr/bin/env node
/**
 * Pixels — the first piece of lane 3 (docs/app_testing.md §Lane 3).
 *
 * Run it by hand, from the repo root:
 *
 *   node web/e2e/pixels/shoot.mjs
 *   node web/e2e/pixels/shoot.mjs --out /home/rubend/p/talebox/.tmp/pixels
 *   node web/e2e/pixels/shoot.mjs --base http://chunk.localhost:8123   # a stack already up
 *
 * It builds the worktree's bundle into `web/dist` (the dist the stack lane
 * renders, not the dev lane's `dist_watch`), raises its own `stack up` on the
 * stack lane's ports, logs in, drives the shell with a real headless chromium
 * over CDP (web/e2e/pixels/cdp.mjs), and writes, per checkpoint per size:
 *
 *   <out>/<flow>/<checkpoint>-<w>x<h>.png
 *
 * **Where `<out>` is, and why it is not this checkout.** This lane is run by
 * subagents, and a subagent works in its own worktree (`.mush/wt/N`) which is
 * deleted when it finishes — so a default of `<ROOT>/.tmp/pixels` wrote two
 * real runs' PNGs into a doomed directory and only the numbers in a report
 * survived. The evidence is the one thing that must outlive the run, so the
 * default out dir resolves to the **main checkout's** `.tmp/pixels`
 * (`git rev-parse --git-common-dir`, `main_root()` below). `--out` still
 * overrides it, and the PNG paths' shape is unchanged. The stack's own
 * scratch (`<ROOT>/.tmp/pixels/stack` — the lane's per-service db, keys,
 * logs and pool) and chromium's profile go to the same `.tmp/pixels` for the
 * same reason: a stack left by a reaped worktree has to be findable, and
 * `stack down` from the main checkout has to be able to reach it. Neither is
 * evidence: the stack dir is wiped by the next `stack up`, the profile is
 * chromium's own per-run lock.
 *
 * **The stack carries the librarian.** The service that was `lanli` is a
 * kurji task now (`docs/lanli.md`): its doors answer under kurji's own prefix
 * — `/kurji/librarian` where `/lanli/stats` was, `/kurji/members`,
 * `/kurji/marks` — so the always-shipped trio carries the words strip and the
 * bar with it and `scripts/stack.nu`'s `STACK_RAISABLE` no longer knows the
 * name. A stack raised without kurji answers 502 and the room is honest but
 * empty (the words strip reads `…`, the bar `0 of 0`). The lane's own records
 * land through kurji's real upload door, not a database edit — `seed.mjs`,
 * `docs/app_testing.md` §Lane 3.
 *
 * beside a `measurements.json` holding the numbers the shots are about — the
 * document's `scrollWidth` vs `clientWidth`, the bounding rect of every
 * control the checkpoint names, the correlation bar's own shape (its twenty
 * cell densities, every tick with its lift/kept state, the cut's fraction),
 * and the chat's (`tavla`, `media`): a row per message — its bubble, its own
 * line, its words — a row per band — every tile's box, what each `<img>`
 * really landed from (`currentSrc`, the natural size, the response's
 * content-type) — and the lightbox a walk is standing in. The stack it raised
 * is taken down again, even when the run fails; a stack that outlives this
 * script is a bug.
 *
 * ── What this is not — plainly ─────────────────────────────────────────
 *
 * - **Assertions, one checkpoint so far.** The lane grew its first asserting
 *   walk on 2026-09-27: `tavla-chat`'s `drop-middle` (the human's live bug —
 *   a drop left the message in place and appended the tail after it under
 *   fresh node keys) fails the run on what the box did, and writes its
 *   pictures, its node keys, its DOM stamps and its request log *before* it
 *   throws. Everything else still arrives as a picture and a number, and a
 *   person reads it; the wider layout-fact assertions (`clear.right <=
 *   rail.right`, no unexpected clip) are lane 3's next step, not this one.
 * - **No baseline comparison.** No golden PNGs and no pixel diff: font and AA
 *   drift across machines makes that gate cry wolf before it catches anything.
 *   `docs/app_testing.md` §Lane 3 keeps that as the later, known path.
 * - **Not wired into a `test pixels` lane.** `scripts/test.nu` does not know
 *   this exists; a person types the command above. The lane entry lands when
 *   the facts above are assertions rather than a page of numbers.
 *
 * The sizes default to 1600x1000 and 390x844 (`--sizes` overrides); the flow
 * defaults to `kurji-room`. **The room is not empty**: `seed.mjs` lands the
 * lane's corpus through kurji's own upload door before the browser opens, and
 * this file refuses to run without it — the words strip and the bar are read
 * off records, and their empty states prove nothing. The seed also refuses a
 * stack whose librarian never swept it, so a run that reaches the browser has
 * a corpus and a bar to draw.
 *
 * `--flow kurji-refused` is the other flow: the same stack, the same login,
 * and then **the kurji service is killed mid-run** (`<stack>/logs/kurji.pid`)
 * so every door of it answers through nginx as a proxy 502. That is the one
 * way this lane can show a *failure* state — a refused read, a refused pull —
 * and the shape the failure vocabulary is about (`docs/ui/plan.md` §Owed).
 * Its checkpoints, per size:
 *
 *   view-gone      (first size only, the door still alive) a bogus view id:
 *                  the door's own 404, which must keep saying "gone"
 *   view-refused   the same id with the door dead: it may still be there
 *   pull-refused   the library itself: the sentence and the retry
 *   shelf-refused  the shelf: the same, over dash counts instead of `…`
 *
 * `--flow kurji-zoom` is the lane's first **gesture** walk, and its first with
 * a **red proof**: one 2000×4000 picture landed through kurji's own upload
 * door, and then the lightbox over it (`web/apps/kurji/Details.svelte`,
 * `zoom.js`) driven with the platform's own events — a real `ctrl+wheel` (the
 * road a Mac's or a Windows precision touchpad's two-finger pinch arrives on),
 * a plain wheel and a wheel of `deltaY: +4000` that must land back on
 * *exactly* fit, a real two-finger pinch over `Input.dispatchTouchEvent`
 * (touch is already on at the phone size; the desk size turns emulation on for
 * that step and says so in its own line), the keys with nothing clicked first
 * (`0` is fit, `ArrowRight` pans a zoomed picture instead of walking), and the
 * double tap / double click, which is fit ↔ the ceiling. The lightbox opens on
 * a real click on the record's own cell in the library: `GET
 * /app/kurji/v/<id>` renders the *room* on that view, never the lightbox.
 * Every zooming checkpoint runs one assertion — the picture is zoomed, the
 * 1:1 ceiling was never broken, the view landed where the gesture asked (or on
 * the ceiling, where the geometry capped it), and the *painted* picture's own
 * box grew by exactly what the transform says — and the `fit` checkpoint runs
 * that same function against the un-zoomed page, where it must throw. A run
 * where it does not is a run whose green lines are vacuous, and it fails by
 * name. `zoom.mjs` holds the flow and the arithmetic it borrows from the app.
 *
 * ── The chat's own flows (`--flow tavla-…`) ─────────────────────────────
 *
 * The five tavla flows are this lane turned on the household chat
 * (`web/apps/tavla`), and they bring their own box: `model.mjs` is a stub,
 * OpenAI-shaped upstream (started here, no dependencies) whose answer is
 * chosen by the last word of what was typed — `long` a long markdown answer,
 * `slow` a turn that holds long enough for a camera to catch the pending
 * states, `tool` a tool round, `boom` a refusal, `silent` an empty answer.
 * The stack goes up `--one-binary`, and the stub becomes the box's own
 * **thinking row** — a `models.catalogue` entry and the `models.thinking`
 * binding, written through auth's settings door once the box is up
 * (`common::models::ask`): the process env points it at nothing any more.
 *
 *   tavla-chat     the assistant's own chat: empty, typed, pending (and a
 *                  drop refused under the running turn), her work's ledger
 *                  (opened by a click, held open across the settle), a long
 *                  answer's two ends, a tool round, **a message's own line**
 *                  (closed and open onto its words — the model that replaced
 *                  the hover strip), a file, the ⋯ / effort menus, and
 *                  **`drop-middle`** — a saved middle message dropped through
 *                  the UI, asserting the tail kept its node keys, its DOM and
 *                  its place (the lane's one asserting checkpoint)
 *   tavla-room     a seeded room: the drawer's rows (wearing no acts any more —
 *                  a chat is renamed and deleted on its settings screen), the
 *                  header with no `+`, the chat's own settings screen (`⋯` →
 *                  `Settings`): no name field on a pair, the delete's confirm
 *                  opened and kept, the box out and back in through the
 *                  screen's ticks and `Save`, a mention, somebody else's own
 *                  line on the left opened under their bubble
 *   tavla-narrow   390px: the ☰ drawer and its search, the composer's growth,
 *                  Enter-as-newline on a touch screen, a file left in the tray
 *   tavla-drawer   the drawer's own question — every row named by who the chat
 *                  is with (the box's thread, a one-to-one, a room), a
 *                  household member with no thread as a dim door whose tap
 *                  starts the draft, `New group chat` at the People tab's foot
 *                  into the picker's ticks and `Start`, the fresh group sent
 *                  into a chat and then named and deleted on its own settings
 *                  screen, and the rows' second line
 *   tavla-trouble  **it kills the stack's talebox mid-run** (`<stack>/logs/
 *                  talebox.pid`), so the last checkpoints are the island with
 *                  no box behind it — the same one-way move as kurji-refused,
 *                  and why it runs last: on a one-binary stack the same
 *                  process serves `web/dist`, so the *second* size continues
 *                  on the page already loaded instead of navigating into
 *                  nginx's own 502 page.
 *   tavla-media    the band (`MediaBand.svelte`): real files — a gif that
 *                  moves, a video with a poster, three pngs, a hand-written
 *                  pdf, a wav with a length — landed through kurji's upload
 *                  door into a room of their own (`tavla.mjs`'s `media_seed`),
 *                  then one shot per shape: one picture, a caption under it,
 *                  an album as **one** collage, the gif on its own animated
 *                  bytes, a video's poster and play mark (and no `<video>` in
 *                  the log), a pdf's card, an audio strip with a length — and
 *                  last kurji's lightbox over the chat, opened by a tap and
 *                  walked with `→` through *the message's* album.
 *
 *   tavla-acts     the message's own facts and the acts behind the hand
 *                  (`docs/ui/plan.md` §The chat's own silence, the human's
 *                  "lets do ii"): the time inside a bubble and in an answer's
 *                  head row, the words still the platform's (a double-click's
 *                  own selection), the gutter `⋯` under a hover, the menu a
 *                  right-click and a finger's long-press open (and the prose
 *                  where neither does), the selection surface — nothing, one
 *                  and three picked, Escape — and a failed send's `!` with
 *                  the acts that fix it (a door paused mid-send, then the
 *                  drain's own refusal).
 *
 * ── The play room's own flow (`--flow play-audio`) ──────────────────────
 *
 * The play room (`web/apps/play/Audio.svelte`, `/play/audio`) dials a Breeze
 * TTS stage **straight from the browser**, at a base URL its own header takes
 * — and that stage is not in this repo. So this flow brings its own: a
 * dependency-free stub (`stage.mjs`, the `model.mjs` precedent) whose roster
 * is six fixed rows and whose every clip is one quiet 440 Hz sine, raised
 * before the browser opens and closed in the `finally`. Its checkpoints (per
 * size; `streaming` is optional) are the room's roster, the clone tab, the
 * advanced knobs, one Speak's whole WAV answer, `pcm` + `sse` heard as it
 * lands, and then the room's **other page**: the header's Speech/Music switch
 * centred in the bar, and the song page's own `music`, `music-working`,
 * `music-song`, `music-score` and `music-refusal` — most of them assert
 * (`play.mjs`'s head), and no kurji corpus is seeded: the stage's url is this
 * flow's ground.
 *
 * The corpus is `tavla_seed` (bob joins by invitation, the room's first lines
 * go through the plain message door, fresh proquint ids every run), and the
 * browser is launched `hover: true`: headless chromium with no pointer reports
 * `hover: none` and would draw the chat's touch branch in a 1600px window.
 * A `size.touch` size turns touch emulation on, which is what the phone
 * pictures are about (`cdp.mjs`'s `set_viewport`).
 *
 * ── The listening's own flow (`--flow rilti-albums`) ────────────────────
 *
 * The music layer turned on the pixels lane (`docs/rilti.md` §"What done means
 * for the owner's own library"). It brings its own corpus — two albums of
 * tagged FLACs by one artist, nine tracks and five, written by ffmpeg and
 * landed through kurji's real upload door — and raises the whole family in one
 * process (`--one-binary`): `/rilti/…` is a slepau with `node = true`, so the
 * per-service trio has nothing to proxy it to. Its checkpoints are the ones the
 * plan names, each asserted rather than shot: **albums** (two, in the shelf's
 * `(artist, album)` order, with their own counts, and the tracks in filename
 * order), **playing** (the shell's one element unpaused with a moving clock,
 * the store's `playing` true, the queue on track 1), **skip** (track 2 on the
 * bar and the first track's `skip` fact in `GET /rilti/history`), **through**
 * (stepped to the last track and let to end: the queue done, one fact per
 * track, the last `done`), **next** (the rail's sentences are exactly the ones
 * the box answered the page's own ask with, read off the browser's request
 * log, and a tap that queues the pick) and **playlist** (made from the album,
 * reordered, the same
 * order in the fold and in the DOM after a real `location.reload()`, and a tap
 * that plays it). `rilti.mjs` holds the walk, the corpus and every number.
 *
 * `--flow rilti-library` is the same screen over **the box's own library and
 * no seed at all**: kurji's listing door answers the audio rows already in the
 * box, `POST /rilti/shelf` folds them, and the walk holds the screen to that
 * answer (its expectation is the shelf's rule recomputed from the rows). The
 * play, skip and history checkpoints are real FLACs streamed out of kurji, and
 * the history proves `skip` and `stop` — a real track is minutes long, so
 * `done` is named as the one departure this flow does not reach. `--token
 * <file>` hands the run a session cookie instead of a password login, which is
 * how it drives a library that belongs to an existing member (kurji's rows are
 * scoped to their author, so a second member sees an empty shelf).
 */
import { spawnSync } from "node:child_process"
import {
	existsSync,
	mkdirSync,
	readFileSync,
	readdirSync,
	rmSync,
	statSync,
	writeFileSync,
} from "node:fs"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"
import { launch, open_page, png_size, wait_for } from "./cdp.mjs"
import { WORD, login, seed } from "./seed.mjs"
import { start_model } from "./model.mjs"
import { PLAY_FLOWS, PLAY_NAMED, drive_play, start_stage } from "./play.mjs"
import { TAVLA_FLOWS, TAVLA_NAMED, drive_tavla, tavla_seed, write_uploads } from "./tavla.mjs"
import { drive_zoom } from "./zoom.mjs"
import { AUDIO_FLOWS, AUDIO_NAMED, drive_audio } from "./audio.mjs"
import { RILTI_FLOWS, RILTI_NAMED, drive_rilti, rilti_library, rilti_seed } from "./rilti.mjs"
import { ARRIVAL_FLOWS, ARRIVAL_NAMED, drive_arrival } from "./arrival.mjs"
import { VIDNI_FLOWS, VIDNI_NAMED, drive_vidni } from "./vidni.mjs"
import { SCREENS_FLOWS, drive_screens } from "./screens.mjs"
import { PAIR_FLOWS, PAIR_NAMED, drive_vidni_pair } from "./pair.mjs"
import { HOME_FLOWS, drive_home } from "./home.mjs"
import { ECHO_FLOWS, drive_echo } from "./echo.mjs"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

const ROOT = resolve(fileURLToPath(new URL("../../../", import.meta.url)))

/**
 * The **main checkout**: the one whose `.tmp` outlives this worktree.
 *
 * `git rev-parse --git-common-dir` is the one question that answers from a
 * worktree and from the main checkout alike: a worktree is told
 * `<main>/.git` (absolute), the main checkout is told `.git` (relative,
 * against its own toplevel — which is what `ROOT` is). No git at all (a
 * tarball, a detached copy) answers nothing and `ROOT` stands.
 */
function main_root() {
	try {
		const r = spawnSync("git", ["rev-parse", "--git-common-dir"], {
			cwd: ROOT,
			encoding: "utf8",
		})
		const common = (r.stdout ?? "").trim()
		if (r.status !== 0 || !common) return ROOT
		return dirname(resolve(ROOT, common))
	} catch {
		return ROOT
	}
}

/** The main checkout's root — where `.tmp/pixels` lands, evidence and all. */
const MAIN = main_root()

/** The shell's own route for the kurji island (`island_prefix`, @utils/base). */
const ROOM = "/app/kurji"

/**
 * The sizes this harness shoots. 1600x1000 is a desktop window and 390x844 a
 * phone; the room's own phone shape starts at 56em (896px) and the bar stacks
 * at 40em (640px), so 390 exercises both. `--sizes 360x800,1280x800` shoots
 * any other pair — the doc's older matrix, a bug's own window.
 *
 * **A desk size goes first.** A phone size turns touch emulation on for the
 * page's life (`cdp.mjs`'s `set_viewport` never claws it back — the same page
 * is one device per size), so every size after it goes on reading that
 * device: `(hover: none)` and `(pointer: coarse)` stay matched (measured —
 * while a dispatched press is still a mouse press with its `contextmenu`),
 * and `lib/env.js` reads exactly those — Enter becomes a newline instead of a
 * send. The desk walk's waits then fail far from their cause (measured:
 * `--sizes 390x844,1280x800` left `tavla-chat` waiting 30s for "the answer's
 * acts" and `tavla-acts` for "the first answer").
 */
const DEFAULT_SIZES = "1600x1000,390x844"

/**
 * The elements a checkpoint's numbers are about, by the selectors the app
 * itself uses. Everything present is measured; absent ones are skipped, so
 * one list serves all three checkpoints.
 *
 * `.modes` / `.shape` / `.clear` are `Rail.svelte`'s modes row — the fix that
 * gave `.shape` `flex: 1 1 auto; min-width: 0; max-width: 12em` and left
 * `clear` fixed. `.nav-row` and its children are `Tabs.svelte`'s one bar
 * grammar. `.split` / `.drawer` / `.field-bar` are `Room.svelte`'s phone
 * shape: two full-screen poses of the builder at ≤56em.
 */
const NAMED = [
	".rail",
	".drawer",
	".modes",
	".modes .seg.tiny",
	".modes .shape",
	".modes .clear",
	// the Words strip's row: the two modes, the bar, its cut and its line
	".rail .corr",
	".rail .corr .modes",
	".rail .corr .m.on",
	".rail .corr .axis",
	".rail .corr .cut",
	".rail .corr .tick",
	".rail .corr .line",
	// the ask row: one input whose text *is* the question's words, and the
	// vocabulary rows whose fixed boxes are the ones that must not move
	// (`docs/room.md` §4). Nothing to name for a kept word: the kept-word
	// chips were retired on 2026-09-22, and `.rail .ask .tok` with them.
	// `.row.vocab` is named and folded off today (`Rail.svelte`'s
	// `SHOW_VOCAB`), so it is skipped like any other box the pose lacks.
	".rail .ask",
	".rail .ask .qin",
	".rail .row.vocab",
	".rail .row.people",
	".rail .row.scroll",
	".nav-row",
	".tabs",
	".tools",
	".tabs .lens.active",
	".tabs .lens.active .edit",
	".tabs .lens.active .edit svg",
	".tools .tool",
	".tools .places",
	".split",
	".gridwrap",
	".field-bar",
	".field-bar .fb-line",
	".rail .head",
	".rail .head .name",
	".rail .line.sentence",
	// the room's own head lines, and the corner they have to clear: `.corner`
	// is the gear's invisible hitbox (`Machine.svelte`, `Chrome.svelte`'s
	// twin), i.e. the number a `.notch-clear` line's own `left` has to beat.
	// `.head-lines` is the wrapper the three quiet lines share, `.field .head`
	// is the build pose's own left-corner slot, and `.toolbar` says where the
	// band starts.
	".main .head-lines",
	".main .quiet-line",
	".field .head",
	".field .head .note",
	".corner",
	".toolbar",
	// …and the chat island's own (`tavla.mjs`). The kurji selectors are
	// skipped where they are not on the page and vice versa: one list.
	...TAVLA_NAMED,
	// …and the play room's own (`play.mjs`), which shares the list.
	...PLAY_NAMED,
	// …and the family player's two audio adoptions (`audio.mjs`).
	...AUDIO_NAMED,
	// …and the screen pose's own (`vidni.mjs`).
	...VIDNI_NAMED,
	// …and the pairing pose's and the hand's pair door (`pair.mjs`).
	...PAIR_NAMED,
	// …and the listening's (`rilti.mjs`): the shelf, the now bar and the lists.
	...RILTI_NAMED,
	// …and the open room awaiting a record (`arrival.mjs`): the grid and its cells.
	...ARRIVAL_NAMED,
	// …and home's machine (`home.mjs`): the box the gears are solved into, and
	// the first gear — the walk measures the rest itself.
	".gears-box",
	".gears-box a.app",
]

const measure_js = `(() => {
	const px = (n) => Math.round(n * 10) / 10
	const box = (el) => {
		const r = el.getBoundingClientRect()
		return { x: px(r.x), y: px(r.y), w: px(r.width), h: px(r.height), right: px(r.right), bottom: px(r.bottom) }
	}
	const th = (el) => (el.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 80)
	const doc = document.documentElement
	const named = {}
	for (const sel of ${JSON.stringify(NAMED)}) {
		const el = document.querySelector(sel)
		if (!el) continue
		const cs = getComputedStyle(el)
		named[sel] = {
			...box(el),
			scrollW: el.scrollWidth,
			clientW: el.clientWidth,
			// a fixed-height row that scrolls inside itself is honest; a box
			// whose content is taller than it and does not scroll is a cut
			scrollH: el.scrollHeight,
			clientH: el.clientHeight,
			overflowX: cs.overflowX,
			// **the box the padding sits in** — the one number the ledger's flex
			// basis bug is about (2026-10-09): under content-box a 0.75rem side
			// is air *outside* the row that holds it.
			boxSizing: cs.boxSizing,
			// does this thing take the hand? A control that says none is a
			// control nobody can press (a class collision did exactly that to
			// the ask row's bar-side words)
			pointerEvents: cs.pointerEvents,
			textOverflow: cs.textOverflow,
			// the bar's one grammar is a claim about type, not just boxes
			fontSize: cs.fontSize,
			lineHeight: cs.lineHeight,
			fontWeight: cs.fontWeight,
			// the pencil is *drawn* (an <svg> path), not the ✎ dingbat — so an
			// svg child plus empty text is the evidence, in numbers
			svgChildren: el.querySelectorAll("svg").length,
			text: th(el),
			// an <input> has no textContent — the name field's *value* is the
			// owner's own complaint ("the name is empty"), so it is a number
			// here like everything else
			...(el.value !== undefined ? { value: el.value } : {}),
		}
	}
	// Any element whose own content is wider than its box — minus the three
	// honest reasons: it scrolls, it ellipsises, or it is a form control whose
	// text scrolls under the caret. What is left is a clip, and a clip is the
	// defect this lane exists to catch.
	const clips = []
	const svg_ns = "http://www.w3.org/2000/svg"
	for (const el of document.querySelectorAll("body *")) {
		if (el.namespaceURI === svg_ns) continue
		if (["INPUT", "TEXTAREA", "SELECT", "IMG", "CANVAS", "VIDEO"].includes(el.tagName)) continue
		if (el.clientWidth <= 0 || el.scrollWidth <= el.clientWidth + 1) continue
		// **The message's own gutter mark is *meant* to hang past it** (the
		// human's ruling, docs/ui/plan.md, The chat's own silence: a mark at the
		// message's own corner, where the lane beside the block is what holds it).
		// The block it hugs carries it — an absolutely placed child overflowing
		// right is its parent's overflow, whatever the mark is for — so a .msg,
		// .band or .plate whose only child past its own right edge is that mark
		// is not a clip. msg_row measures the same distance as gutter.past_msg; a
		// band too wide for the box still clips, and its own children are still
		// counted.
		if (
			el.classList?.contains("msg") ||
			el.classList?.contains("band") ||
			el.classList?.contains("plate")
		) {
			const right = el.getBoundingClientRect().right
			const only_gutter = [...el.children].every(
				(c) =>
					c.classList.contains("gutter-act") ||
					c.getBoundingClientRect().right <= right + 1
			)
			if (only_gutter) continue
		}
		// **The screen's cover is deliberately scaled past its box**
		// (docs/vidni.md §3: blur(48px) with scale(1.12), so a blurred edge
		// never shows). The pose clips it at the root; this lane's clip rule is
		// about text cut by its own box, and a television's overscan is the
		// drawing. The pose's own geometry is asserted by vidni.mjs.
		if (el.closest?.(".vidni")) continue
		const cs = getComputedStyle(el)
		const cls = [...el.classList].slice(0, 3).join(".")
		clips.push({
			el: el.tagName.toLowerCase() + (el.id ? "#" + el.id : "") + (cls ? "." + cls : ""),
			scrollW: el.scrollWidth,
			clientW: el.clientWidth,
			overflowX: cs.overflowX,
			textOverflow: cs.textOverflow,
			text: th(el).slice(0, 40),
		})
	}
	// Every chip label's own width, clipping or not — the number FEEL-5's
	// evidence is made of (span.lbl 105 > 98 at the rail's floor, where the
	// label box shrinks and a bare label like added by hand had no shelf
	// left to give). childOverflow is where the ellipsis actually lives.
	const labels = [...document.querySelectorAll(".rail .chip .lbl")].map((el) => ({
		text: th(el).slice(0, 30),
		scrollW: el.scrollWidth,
		clientW: el.clientWidth,
		textOverflow: getComputedStyle(el).textOverflow,
		childOverflow: [...el.children].map((c) => getComputedStyle(c).textOverflow),
	}))
	// The correlation bar's own shape, as numbers: the twenty cells' densities
	// (0…1, the busiest cell at 1), every tick the bar drew (its position,
	// whether it reads as a name-literal lift, whether the cut keeps it), and
	// the cut's own fraction. The PNG shows the distribution; this is what it
	// is made of, so "the two families" is countable, not a squint.
	const corr = document.querySelector(".rail .corr")
	const tab_row = [...document.querySelectorAll(".tabs .lens")].map((el) => ({
		text: th(el),
		active: el.classList.contains("active"),
		href: el.getAttribute("href") ?? el.closest("a")?.getAttribute("href") ?? undefined,
	}))
	// The shelf's cards: the title each wears and the controls each one
	// offers. The room's own view's card carries Rename and no Delete — the
	// door refuses that delete with a sentence (HOME_VIEW_STAYS), so the
	// control would only ever fail.
	const cards = [...document.querySelectorAll(".cards .card")].map((card) => ({
		title: th(card.querySelector(".title") ?? card),
		controls: [...card.querySelectorAll("button")].map((b) => th(b)),
	}))
	// **The machine's wall** (Gears.svelte on home): one row per gear — the
	// centre and radius of the circle it is drawn on, the label it wears, and
	// whether a hand actually lands on it (elementFromPoint, the only
	// question "tappable" is). Every number is client px, so it can be compared
	// with the box the gear was solved into, without knowing which pose the
	// solver picked. A gear outside that box, or under another gear's label, is
	// a gear that is not on screen whatever its d says.
	const wall_el = document.querySelector(".gears-box")
	const wall = wall_el ? box(wall_el) : null
	const gears = [...document.querySelectorAll(".gears-box a.app")].map((a) => {
		const hit = a.querySelector("circle.hit")
		const tag = a.querySelector("text.tag")
		const hb = hit ? box(hit) : null
		const tb = tag ? box(tag) : null
		const centre = hb ? { x: px(hb.x + hb.w / 2), y: px(hb.y + hb.h / 2) } : null
		const under = (p) => {
			if (!p) return null
			const el = document.elementFromPoint(p.x, p.y)
			return { in: !!(el && a.contains(el)), el: el ? el.tagName.toLowerCase() : null }
		}
		return {
			name: tag ? th(tag) : a.getAttribute("title") || "",
			href: a.getAttribute("href"),
			centre,
			r: hb ? px(hb.w / 2) : null,
			hit: hb,
			label: tb,
			opacity: a.querySelector("g.place")?.getAttribute("opacity") ?? null,
			pointer: getComputedStyle(a).pointerEvents,
			tap: centre ? under(centre) : null,
			tap_label: tb ? under({ x: tb.x + tb.w / 2, y: tb.y + tb.h / 2 }) : null,
		}
	})
	const bar = corr
		? {
				cells: [...corr.querySelectorAll(".cells .cell")].map((c) =>
					+((c.style.getPropertyValue("--d") || "0").trim() || 0)
				),
				ticks: [...corr.querySelectorAll(".ticks .tick")].map((t) => ({
					left: t.style.left,
					lifted: t.classList.contains("lifted"),
					kept: t.classList.contains("kept"),
				})),
				cut: corr.querySelector(".cut")?.style.left ?? null,
			}
		: null
	// The chat's own facts (tavla.mjs): one row per message — where its bubble
	// stands, **the clock a burst states above it** (the burst's head; a state
	// mark stands in its place while a ghost's clock is owed), **the speaker's
	// face and name in that same row** where a name is owed (a room's run head —
	// speaker below), and the gutter mark the acts stand behind. The menu and the
	// selection bar are the log's own, not a message's (below).
	const msg_row = (m) => {
		const bubble = m.querySelector(".bubble")
		const slot = m.querySelector(".msg-slot")
		const mark = m.querySelector(".state-mark")
		const gutter = m.querySelector(".gutter-act")
		const b = bubble ? box(bubble) : null
		const sl = slot ? box(slot) : null
		const g = gutter ? box(gutter) : null
		const mbox = box(m)
		return {
			role: [...m.classList].filter((c) => c !== "msg").join("."),
			speaker: th(m.querySelector(".who") ?? { textContent: "" }).trim() || null,
			text: th(m),
			bubble: b && { ...b, w: Math.round(b.w) },
			// The slot: the numeral or the mark, and whether it stands *inside*
			// the bubble's own box — the old ruling's claim, kept as a number
			// (a clock stands **above** its message now, so 0 is the honest
			// reading), and its words either way.
			slot: sl && {
				...sl,
				w: Math.round(sl.w),
				h: Math.round(sl.h),
				text: th(slot),
				said: slot.getAttribute("title"),
				in_bubble: b
					? sl.right <= b.right + 0.5 && sl.bottom <= b.bottom + 0.5 && sl.x >= b.x - 0.5
						? 1
						: 0
					: null,
			},
			mark: mark && {
				mark: th(mark),
				said: mark.getAttribute("aria-label"),
				bad: mark.classList.contains("bad"),
			},
			// The mark: how far past the message's own box its right edge stands —
			// **negative** while it hugs a block that leaves a lane (a left-hugging
			// block carries it on the lane inside the row), positive where the block
			// is the row's whole width and the mark keeps the outer gutter
			// (GutterAct.svelte, index.scss) — and its quiet-until-hover opacity.
			gutter: g && {
				w: Math.round(g.w),
				h: Math.round(g.h),
				past_msg: px(g.right - mbox.right),
				opacity: getComputedStyle(gutter).opacity,
				open: gutter.getAttribute("aria-expanded"),
			},
			picked: m.classList.contains("picked"),
			reasoning_open: m.querySelector(".reasoning")?.open ?? null,
			reasoning_chars: (m.querySelector(".reasoning pre")?.textContent ?? "").length,
			tools: [...m.querySelectorAll(".tool")].map((t) => th(t).slice(0, 60)),
			pending: !!m.querySelector(".bubble.pending"),
		}
	}
	// The transcript's band (MediaBand.svelte), message by message: what each
	// one is, the boxes it stands in, and the pictures' own proof of arrival. A
	// tile that is complete with a naturalWidth is a picture; a tile as wide
	// as its band standing under the one before it is a *stack* of pictures,
	// which is the shape an album is not.
	const band_of = (m) => {
		const media = m.querySelector(".media")
		if (!media) return null
		const mb = box(media)
		let prev_bottom = null
		const tiles = [...media.querySelectorAll(".tile")].map((t) => {
			const b = box(t)
			const im = t.querySelector("img")
			const tile = {
				cls: [...t.classList].join("."),
				box: b,
				w: Math.round(b.w),
				full_w: b.w >= mb.w - 1,
				below_prev: prev_bottom !== null && Math.abs(b.y - prev_bottom) < 2,
				img: im && {
					src: im.getAttribute("src"),
					currentSrc: im.currentSrc,
					naturalW: im.naturalWidth,
					naturalH: im.naturalHeight,
					complete: im.complete,
				},
				play: !!t.querySelector(".play"),
				more: th(t.querySelector(".more") ?? { textContent: "" }).trim() || null,
			}
			prev_bottom = b.bottom
			return tile
		})
		const collage = media.querySelector(".collage")
		const card = media.querySelector(".card")
		const audio = media.querySelector(".audio")
		const strip = audio ? th(audio.querySelector(".strip-time") ?? { textContent: "" }).trim() : ""
		return {
			msg: [...m.classList].join("."),
			box: mb,
			w: Math.round(mb.w),
			// What the band itself says: a picture's band says nothing at all —
			// no name under the picture — and a card's or a strip's says its facts.
			text: th(media),
			tiles,
			stacked: tiles.filter((t) => t.full_w && t.below_prev).length,
			collage: collage ? box(collage) : null,
			card: card && {
				...box(card),
				name: th(card.querySelector(".card-name") ?? { textContent: "" }).trim(),
				facts: th(card.querySelector(".card-facts") ?? { textContent: "" }).trim(),
				href: card.getAttribute("href"),
			},
			audio: audio && {
				...box(audio),
				name: th(audio.querySelector(".strip-name") ?? { textContent: "" }).trim(),
				time: strip || null,
				src: audio.querySelector("audio")?.getAttribute("src") ?? null,
			},
			play: !!media.querySelector(".play"),
			more: th(media.querySelector(".more") ?? { textContent: "" }).trim() || null,
			videos: m.querySelectorAll("video").length,
		}
	}
	const bands = [...document.querySelectorAll(".msg")].map(band_of).filter(Boolean)
	// kurji's lightbox over the chat (Details.svelte): the record's own name in
	// the inspector's first field, the walk's two ends, and the stage's picture
	// — shown is Media.svelte's own landing latch.
	const lightbox = document.querySelector(".lightbox")
	const viewer = lightbox
		? {
				box: box(lightbox),
				name: lightbox.querySelector(".inspector .name")?.value ?? null,
				prev_disabled: lightbox.querySelector(".walk.prev")?.disabled ?? null,
				next_disabled: lightbox.querySelector(".walk.next")?.disabled ?? null,
				stage: lightbox.querySelector(".stage") ? box(lightbox.querySelector(".stage")) : null,
				pictures: [...lightbox.querySelectorAll(".stage img")].map((im) => ({
					src: im.getAttribute("src"),
					currentSrc: im.currentSrc,
					naturalW: im.naturalWidth,
					complete: im.complete,
					shown: im.classList.contains("shown"),
				})),
				videos: lightbox.querySelectorAll("video").length,
			}
		: null
	const chat = document.querySelector("footer textarea")
	const tavla = {
		// media (hover: none) and pointer: coarse are what the touch branches
		// read; a 390px window with a desk mouse is another screen.
		hover_none: matchMedia("(hover: none)").matches,
		pointer_coarse: matchMedia("(pointer: coarse)").matches,
		sidebar: !!document.querySelector(".sidebar"),
		// The phone's list screen (the owner's ruling): the chat is in the
		// DOM and standing down behind it (visibility, not display — its scroll
		// stays), the list is the whole island, the header's one left mark is the
		// back arrow a phone goes back with where a desk has the burger mark, and
		// the backdrop is gone with the panel it was there for. Absent facts read
		// false/null.
		list_front: !!document.querySelector("main.tavla.list-front"),
		chat_hidden: (() => {
			const el = document.querySelector(".chat-area")
			return el ? getComputedStyle(el).visibility : null
		})(),
		back_mark:
			(document.querySelector(".chat-area header .ghost.icon")?.textContent || "").trim() || null,
		// **The faces of the room on screen** (the owner's rulings, 2026-09-28:
		// *faces YES, usernames no on that header*, and *actually show all the
		// participants icons* in the drawer): the discs — and the count of the ones
		// a row's leading slot has no room for — wherever the stack stands, in the
		// header's line or at a drawer row's edge (FaceStack.svelte).
		faces: [...document.querySelectorAll(".faces .photo, .faces .rest")].map((el) =>
			th(el).slice(0, 24)
		),
		menu: [...document.querySelectorAll(".menu .menu-item, .menu .menu-note")].map(th),
		// The message's acts, deliberately opened: the items it names (icon and
		// label), which are drawn off, and the refusal said where the act was.
		msg_menu: (() => {
			const el = document.querySelector(".msg-menu")
			if (!el) return null
			return {
				box: box(el),
				items: [...el.querySelectorAll(".menu-item")].map(th),
				disabled: [...el.querySelectorAll(".menu-item")].map((b) => b.disabled),
				// The refusal is a mark whose sentence is its name (a hover or a tap
				// brings the words themselves: the .refusal-words text).
				said: el.querySelector(".refusal-mark")?.getAttribute("aria-label") ?? null,
				words: th(el.querySelector(".refusal-words") ?? { textContent: "" }).trim() || null,
			}
		})(),
		// The selection surface: the count, the marks the picked set carries
		// (by their names), the ✕ out, and how many messages wear the tint.
		selection: (() => {
			const bar = document.querySelector(".sel-bar")
			if (!bar) return null
			return {
				count: th(bar.querySelector(".sel-count") ?? { textContent: "" }).trim(),
				acts: [...bar.querySelectorAll(".sel-act")].map((b) => b.getAttribute("aria-label")),
				left: bar.querySelectorAll(".sel-leave").length,
				said: bar.querySelector(".refusal-mark")?.getAttribute("aria-label") ?? null,
				picked: document.querySelectorAll(".msg.picked").length,
			}
		})(),
		// Is prose still the platform's? The selection the browser holds, as
		// text — the one fact a user-select rule would take away.
		selection_text: String(window.getSelection?.() ?? "").slice(0, 80),
		// …and the computed rule itself: prose and code answer auto (or the
		// platform's own default), never none.
		selectable: (() => {
			const prose = document.querySelector(".msg .bubble.md p, .msg .bubble.words, .msg .words")
			const code = document.querySelector(".msg .bubble.md pre, .msg .bubble.md code")
			return {
				prose: prose ? getComputedStyle(prose).userSelect : null,
				code: code ? getComputedStyle(code).userSelect : null,
			}
		})(),
		composer: chat
			? {
					...box(chat),
					value: chat.value.slice(0, 80),
					scrollH: chat.scrollHeight,
					clientH: chat.clientHeight,
				}
			: null,
		send_disabled:
			document.querySelector("footer .composer-row button:not(.attach):not(.stop-btn)")?.disabled ??
			null,
		msgs: [...document.querySelectorAll(".msg")].map(msg_row),
		// **The day is said once** (Log.svelte, the owner's ruling 2026-09-28):
		// every day label's own words and place, the sticky's (and whether it
		// stands), and the clock time each message's own line draws — the facts
		// the tavla-days walk asserts against the seed.
		days: {
			labels: [...document.querySelectorAll(".log .day-label")].map((el) => ({
				text: th(el),
				...box(el),
			})),
			sticky: (() => {
				const el = document.querySelector(".log .day-sticky")
				if (!el) return null
				return {
					text: th(el),
					on: el.classList.contains("on"),
					opacity: Number(getComputedStyle(el).opacity),
					...box(el),
				}
			})(),
			times: [...document.querySelectorAll(".msg .at")].map((el) => ({
				text: th(el),
				datetime: el.getAttribute("datetime"),
				at: Number(el.closest(".msg")?.dataset.at || 0) || null,
			})),
		},
	}
	return {
		viewport: { innerW: innerWidth, innerH: innerHeight, dpr: devicePixelRatio },
		doc: {
			clientW: doc.clientWidth,
			scrollW: doc.scrollWidth,
			overflowX: doc.scrollWidth - doc.clientWidth,
			clientH: doc.clientHeight,
			scrollH: doc.scrollHeight,
			overflowY: doc.scrollHeight - doc.clientHeight,
		},
		named,
		labels,
		bar,
		tabs: tab_row,
		cards,
		clips,
		wall,
		gears,
		tavla,
		media: { bands, viewer },
	}
})()`

// ── the flow ────────────────────────────────────────────────────────────

/** The Words strip's count line, landed: a number, not a settling `…` (and an
 * idle row shows its hint and never a number). */
const COUNT_LINE = `/\\d+ of \\d+/.test(document.querySelector(".rail .corr .line")?.textContent ?? "")`
/** The question's own sentence — `sentence_of`'s line in the rail's head. It
 * reads the **membership**, never the tail, so it is where a commit lands. */
const SENTENCE = `(document.querySelector(".rail .line.sentence")?.textContent ?? "").toLowerCase()`

/** The box says `text`: its own value, and the event a keystroke fires.
 * `settle` is the beat between the two events — the store has the new `q`
 * synchronously (`on:input` → `type_words`), and the rail's own
 * `$: q = question?.q` catches up in the frame it waits for. The `sleep(200)`
 * this replaces said the same thing and named no event; what Enter reads is
 * checked by `keep`'s own wait below, never by a timer. */
async function say(page, text) {
	await page.eval(`(() => {
		const el = document.querySelector(".rail .ask .qin")
		el.focus()
		el.value = ${JSON.stringify(text)}
		el.dispatchEvent(new Event("input", { bubbles: true }))
		return true
	})()`)
	await page.settle(50)
}

/** The box's text, kept: `text` goes into the box and Enter commits it — the
 * product's own path (`type_words(q, { commit_tail: true })`), which mints
 * nothing and clears nothing. The wait is the **question's own sentence**
 * naming the word as the librarian's (`Says "word"`, `views.js`'s
 * `filter_label`), which is exactly what Enter changed: the word was a live
 * tail (or a `Like "word"` bar clause) before, and a word of the question
 * after. A `q` that had not caught up would leave the old words in the
 * sentence and this wait would fail by name — so the checkpoint cannot pass
 * on a commit that never happened. */
async function keep(page, text, word) {
	await say(page, text)
	await page.eval(`(() => {
		const el = document.querySelector(".rail .ask .qin")
		el.focus()
		el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }))
		return true
	})()`)
	await page.waitFor(
		`${SENTENCE}.includes(${JSON.stringify(`says "${word}"`)})`,
		`the question's sentence to say ${`Says "${word}"`}`
	)
	// The kept word's number lands with it, as at every other checkpoint: a
	// row still saying `… asking` is a picture of the wait, not of the row.
	await page.waitFor(COUNT_LINE, "the kept word's count line")
	await page.settle()
}

/**
 * kurji's room, driven once per size. Each size reloads the page, so every
 * size starts from the same state (browse, rail closed) and a pose only one
 * size has is only shot there.
 *
 *   browse  the Library as it lands: the bar's one grammar over the flow
 *   rail    the pencil opened the builder: the rail with its modes row
 *   typed   a word typed into the ask: the tail is live, the Words row in
 *           `words` mode, the bar greyed and inert (`docs/room.md` §4)
 *   bar     the same word on the bar side: a mode tapped on a *live tail*
 *           crystallizes it (`set_word_mode` — a direction made durable), so
 *           the word becomes the question's `near` clause; the cut, the
 *           density and the line
 *   kept    Enter keeps the word: the box's text is the question's words
 *           (`type_words(q, { commit_tail: true })`), so the question's own
 *           sentence says it and every row under the ask must keep the slot
 *           it had (`docs/room.md` §4's stillness — the row that grew under
 *           the hand when it held chips)
 *   kept2   two words kept: still one line, the input keeping its floor
 *   kept3   three words kept: the audit's own `ask3` pose — the row the chips
 *           wrapped in and grew by a line at. One line, always: `.ask` is
 *           `nowrap` with `overflow: hidden` and the input holds a floor
 *           inside it, and nothing under the row changes its y
 *   field   (≤56em) the rail's ▤ switched poses: the field with its one-line bar
 *
 * A size where the rail is at its narrowest (`--sizes 1100x800`: the grid
 * column's `clamp(18.5em, 23vw, 21em)` floor, ~351px) is the one the modes-row
 * defect lived at — 23vw only reaches the floor below ~1528px, so 1600 alone
 * never tests it.
 */
async function drive(page, size, shoot) {
	await page.set_viewport(size)
	await page.goto(BASE + ROOM)
	await page.waitFor(
		`!!document.querySelector(".main .toolbar") && !!document.querySelector(".main .flow")`,
		"the room's library — records, not the empty state"
	)
	await page.settle()
	await shoot("browse", size)

	await page.click(".tabs .lens.active .edit") // the pencil: browse -> build
	await page.waitFor(`!!document.querySelector(".rail .modes")`, "the rail to open")
	await page.settle()
	await shoot("rail", size)

	// A word typed: the tail is a condition the moment it exists, and the
	// words strip's row appears with the bar greyed under `words`. The word
	// is `seed.mjs`'s own — the corpus is built around it, and the two must
	// not drift.
	await say(page, WORD)
	// The count line, not `…` — and the row is live, because an idle row
	// shows its hint and never a number, so this one wait is the row's own
	// gate: the words side is priced off the landed snapshot (the literal
	// family), and an asking row is a checkpoint that would prove nothing.
	await page.waitFor(COUNT_LINE, "the words row's count line")
	await page.settle()
	await shoot("typed", size)

	// The bar side: same word, the correlation asked once and cut locally.
	// The tap is also a commit — a mode chosen on a live tail crystallizes
	// it (`set_word_mode`), so the word becomes the question's `near` clause.
	await page.click(".rail .corr .m + .m")
	await page.waitFor(`!!document.querySelector(".rail .corr .axis:not(.off)")`, "the bar side")
	// The distribution and the cut, not a settling `…`: the line's two
	// numbers are the bar's own count (`kept of hits`), and they land with
	// the `/kurji/members` answer.
	await page.waitFor(`${COUNT_LINE} && !!document.querySelector(".rail .corr .cut")`, "the bar's cut and count")
	// The tap committed the word: the question's own sentence says the near
	// clause (`Like "guitar"`, `filter_label`'s word for a `near` seed), and
	// the box goes on saying the word — `Rail.svelte`'s own fix-up puts every
	// committed word back into the text, so the box and the question can never
	// disagree about which words are asking.
	await page.waitFor(
		`${SENTENCE}.includes(${JSON.stringify(`like "${WORD}"`.toLowerCase())})`,
		"the bar's word in the question"
	)
	await page.settle(600) // let the ~300 ms settling ask land
	await shoot("bar", size)

	// Enter keeps the word. The box's text *is* the question, so the commit
	// lands in the question's own sentence (`sentence_of` reads the
	// membership and never the tail): the word the bar left as a `Like
	// "guitar"` clause is said again in the box — which is how this question
	// drops a clause, by not saying it — and Enter keeps the text as the
	// librarian's own word (`Says "guitar"`). The strips under the ask must
	// not move: that is the whole measurement this checkpoint exists for.
	await keep(page, WORD, WORD)
	await shoot("kept", size)

	// A second word in the box, kept by the same Enter: the text grows and the
	// row still cannot wrap — the pose the chips' row grew in, now answered by
	// `nowrap` and the input's own floor. The same rule holds: one line,
	// nothing below the row changes its y.
	await keep(page, `${WORD} night`, "night")
	await shoot("kept2", size)

	// A third: the audit's own `ask3` pose, the state the chip row wrapped in
	// and grew by a line at — three words asking, and the row cannot grow:
	// `.ask` is `nowrap` with `overflow: hidden`, the input a box with a floor
	// inside it. The rule is the same one line. (`night` and `practice` are
	// the seed's own words too: one record carries both beside `guitar`, so
	// the question keeps a record as its words grow rather than emptying the
	// grid.)
	await keep(page, `${WORD} night practice`, "practice")
	await shoot("kept3", size)

	if (size.phone) {
		await page.click(".rail .head .pose") // the rail's ▤: pane -> field
		await page.waitFor(
			`document.querySelector(".split")?.classList.contains("phone-field") && !!document.querySelector(".field-bar")`,
			"the field pose"
		)
		await page.settle()
		await shoot("field", size)
	}

	// The shelf: the room's own view pinned first, wearing Rename and no
	// Delete (`Views.svelte`, `docs/room.md` §1).
	await page.goto(`${BASE}${ROOM}/views`)
	await page.waitFor(`!!document.querySelector(".cards .card")`, "the shelf's cards")
	await page.settle()
	await shoot("shelf", size)
}

let door_dead = false

/** Take one service of a raised stack out from under the app: its pid file
 * is `<stack dir>/logs/<name>.pid` (`scripts/stack.nu`'s `spawn_service`).
 * A *leased* stack puts its home one level deeper (`<dir>/<shift>`, what
 * `lane_lease` hands back when another lane already holds the number), and
 * an earlier stack's pid file can still sit at the old path — so the run's
 * own pid file is tried first, and only when it is missing or dead does the
 * subdirectory scan below look for one (see the note inside for why the
 * newest-live rule alone is dangerous in a base shared with other lanes).
 * SIGKILL on purpose — this is a throwaway lane, and the point is a door
 * that is *gone*, not one shutting down politely. */
function kill_service(dir, name) {
	const alive = (pid) => {
		try {
			process.kill(pid, 0)
			return true
		} catch {
			return false
		}
	}
	const read = (f) => ({ f, pid: Number(readFileSync(f, "utf8").trim()), at: statSync(f).mtimeMs })
	// **The run's own pid file first.** `dir` is the home `stack up` answered,
	// so `logs/<name>.pid` is the box this lane raised. The subdirectory scan
	// is a fallback for a hand-passed base — but a *foreign* lane's shifted
	// home beside ours (`base/1600`) writes a newer pid file there, and an
	// mtime sort takes their box down instead of ours (a `tavla-trouble` kill
	// did exactly that once: the island's box answered after the "kill", and
	// a sibling's stack came back in the same base).
	const own = join(dir, "logs", `${name}.pid`)
	let live = []
	if (existsSync(own)) {
		const c = read(own)
		if (Number.isFinite(c.pid) && alive(c.pid)) live = [c]
	}
	if (!live.length) {
		const candidates = [own]
		for (const entry of readdirSync(dir, { withFileTypes: true })) {
			if (entry.isDirectory()) candidates.push(join(dir, entry.name, "logs", `${name}.pid`))
		}
		live = candidates
			.filter((f) => existsSync(f))
			.map(read)
			.filter((c) => Number.isFinite(c.pid) && alive(c.pid))
			.sort((a, b) => b.at - a.at)
	}
	if (!live.length) throw new Error(`no live ${name} pid under ${dir}`)
	process.kill(live[0].pid, "SIGKILL")
}

/**
 * The refused flow: what the read side says when the box isn't answering.
 * `view-gone` is shot first, with the door still up and a view id that never
 * existed — the contrast is the whole point (a 404 is a deletion; a 502 is
 * weather). Then the door dies and the same walk is taken again.
 */
async function drive_refused(page, size, shoot) {
	await page.set_viewport(size)
	// Four quints — a well-formed id (`common/src/proquint.rs`) that belongs
	// to nobody. An id that doesn't *parse* is a 400, not a 404, and those
	// are two different screens.
	const missing = `${BASE}${ROOM}/v/babad_babad_babad_babad`

	if (!door_dead) {
		// A live door, a view that isn't there: gone, and nothing else.
		await page.goto(missing)
		await wait_for(page, `document.querySelector(".main .tip")?.textContent?.includes("gone")`, "a live door's own 404 (the gone tip)")
		await page.settle()
		await shoot("view-gone", size)

		console.log("[pixels] killing the stack's kurji service — every read of it is a proxy 502 now")
		kill_service(stack.dir, "kurji")
		door_dead = true
		await sleep(500)
	}

	// The same view id, the same room: the read failed, so the screen must
	// say the view is still there rather than claim it was deleted.
	await page.goto(missing)
	await wait_for(page, `document.querySelector(".main .tip")?.textContent?.includes("Couldn't load this view")`, "the refused view tip")
	await page.settle()
	await shoot("view-refused", size)

	// The library's own pull, with nothing on screen to fall back on.
	await page.goto(BASE + ROOM)
	await wait_for(page, `document.querySelector(".main .tip")?.textContent?.includes("Couldn't load the library")`, "the refused pull tip")
	await page.settle()
	await shoot("pull-refused", size)

	// The shelf: the same sentence over dash counts, never `…` forever.
	await page.goto(`${BASE}${ROOM}/views`)
	await wait_for(page, `document.querySelector(".main .tip")?.textContent?.includes("Couldn't load the library")`, "the shelf's refused pull tip")
	await page.settle()
	await shoot("shelf-refused", size)
}

/** A checkpoint's wait, with the page's own words on a timeout — a flow that
 * didn't reach its state is otherwise a bare "false" and a stack of frames. */
// ── the stack, and the login ────────────────────────────────────────────

/**
 * What `stack up` is asked to raise, beyond nginx: the always-shipped trio
 * every lane boots. **The librarian rides kurji now** — the service that was
 * `lanli` is a kurji task and its doors answer under kurji's own prefix
 * (`/kurji/librarian`, `/kurji/members`, `docs/lanli.md`), so the trio
 * carries the words strip and the bar with it, and `scripts/stack.nu`'s
 * `STACK_RAISABLE` no longer knows the name at all.
 */
const SERVICES = ["auth", "chunk", "kurji"]

/** The stack's door, for the walks that need it dark (`tavla-acts`'s queued
 *  send: a door that does not answer at all is the one failure a queue can
 *  help with). Null on a hand-passed base: the service is not ours to stop. */
function door_nu(dir, act) {
	if (!dir) return null
	nu(`source scripts/source.nu\nstack ${act}-door --dir ${nu_str(dir)}`, `stack ${act}-door`)
}

/** A single-quoted nushell string; paths we build never hold a quote. */
const nu_str = (s) => {
	if (s.includes("'")) throw new Error(`cannot hand a quote to nu: ${s}`)
	return `'${s}'`
}

function nu(script, what) {
	const r = spawnSync("nu", ["-c", script], {
		cwd: ROOT,
		encoding: "utf8",
		maxBuffer: 256 * 1024 * 1024,
	})
	if (r.status !== 0)
		throw new Error(`${what} failed (${r.status}):\n${r.stdout ?? ""}\n${r.stderr ?? ""}`)
	return r.stdout
}

function build_web() {
	const out = nu(
		"source scripts/source.nu\nbuild web",
		"build web (the bundle the stack lane serves)"
	)
	const tail = out.trim().split("\n").slice(-3).join("\n")
	console.log(`[pixels] ${tail}`)
}

function stack_up(dir, label, seed_user, { one_binary = false } = {}) {
	const script = [
		"source scripts/source.nu",
		// **Not the process env.** A model is a catalogue row and a binding
		// (`common::models::ask`, `config/knobs.toml`), so the stub is written
		// into the box's own settings after it is up —
		// [`set_thinking_model`] — and the old `TAVLA_UPSTREAM_URL` spelling
		// this line used to set is read by nothing.
		`stack up --dir ${nu_str(dir)} --label ${nu_str(label)} --seed ${nu_str(seed_user)}` +
			(one_binary ? " --one-binary" : ` --services ${nu_str(SERVICES.join(","))}`),
		"| to json -r",
	].join("\n")
	const out = nu(script, "stack up")
	const last = out.trim().split("\n").filter((l) => l.trim()).pop()
	return JSON.parse(last)
}

function stack_down(dir) {
	nu(`source scripts/source.nu\nstack down --dir ${nu_str(dir)}`, "stack down")
}

/**
 * **The box's models, through the door that owns them.** The stub becomes a
 * catalogue row and `models.thinking` names it, which is what the settings
 * page itself would write; the chat turn then dials the stub
 * (`common::models::ask`). An empty binding means the thinking row, so the
 * two boxes this lane runs (`--services` and `--one-binary`) read the same
 * list.
 *
 * Only ever called on a stack this lane raised: on a `--base` run the box is
 * somebody else's, and its models with it.
 */
async function set_thinking_model(base, token, url) {
	const r = await fetch(`${base}/auth/settings`, {
		method: "PUT",
		headers: { cookie: `auth=${token}`, "content-type": "application/json" },
		body: JSON.stringify({
			group: "models",
			values: {
				"models.catalogue": [{ name: "stub", url, caps: ["text>text"] }],
				"models.thinking": "stub",
			},
		}),
	})
	const body = await r.text()
	if (!r.ok) throw new Error(`the Models list: ${r.status} ${body.slice(0, 300)}`)
}

// ── arguments ───────────────────────────────────────────────────────────

function args(argv) {
	const out = { flow: "kurji-room", sizes: DEFAULT_SIZES, user: "alice", pass: "alice-pass-1", only: [] }
	for (let i = 0; i < argv.length; i++) {
		const a = argv[i]
		const take = () => argv[++i]
		if (a === "--flow") out.flow = take()
		else if (a === "--sizes") out.sizes = take()
		// **One checkpoint, from a cold page** (`--flow vidni`): repeatable, a
		// substring of the checkpoint's name; the walk's own `--only` (see
		// `vidni.mjs`'s registry) runs each match through its setup.
		else if (a === "--only") out.only.push(take())
		else if (a === "--out") out.out = resolve(take())
		else if (a === "--base") out.base = take()
		else if (a === "--user") out.user = take()
		else if (a === "--pass") out.pass = take()
		else if (a === "--token") out.token = take()
		else if (a === "--keep-stack") out.keep = true
		else if (a === "--no-touch") out.touch = false
		else if (a === "--help") {
			console.log(
				"usage: node web/e2e/pixels/shoot.mjs [--flow kurji-room|kurji-arrival|kurji-refused|kurji-zoom|kurji-audio|play-audio|rilti-albums|rilti-library|tavla-chat|tavla-room|tavla-narrow|tavla-drawer|tavla-trouble|tavla-media|tavla-audio|tavla-acts|tavla-days|home-gears|vidni|vidni-web|vidni-pair|screens-panel|echo]\n" +
					"       [--sizes 1600x1000,390x844] [--out <dir>] [--base <url>] [--user alice] [--pass …] [--token <file>]\n" +
					"       [--keep-stack] [--no-touch] [--only <checkpoint>]…   (vidni: run one checkpoint alone)"
			)
			process.exit(0)
		} else throw new Error(`unknown argument: ${a}`)
	}
	if (!out.out) out.out = join(MAIN, ".tmp/pixels")
	if (out.touch === undefined) out.touch = true
	out.tavla = TAVLA_FLOWS.includes(out.flow)
	out.play = PLAY_FLOWS.includes(out.flow)
	out.rilti = RILTI_FLOWS.includes(out.flow)
	out.home = HOME_FLOWS.includes(out.flow)
	out.sizes_parsed = out.sizes.split(",").map((s) => {
		const m = /^(\d+)x(\d+)$/.exec(s.trim())
		if (!m) throw new Error(`--sizes wants WxH pairs, got '${s}'`)
		const width = +m[1]
		const phone = width <= 56 * 16
		return { name: `${m[1]}x${m[2]}`, width, height: +m[2], phone, touch: phone && out.touch }
	})
	return out
}

const opts = args(process.argv.slice(2))
const LOGIN_USER = opts.user
const LOGIN_PASS = opts.pass

// ── the run ─────────────────────────────────────────────────────────────

let BASE = opts.base
let stack = null
let browser = null
let model = null
let stage = null
const measurements = { flow: opts.flow, base: null, started: new Date().toISOString(), shots: {}, evidence: {} }
let wrote_numbers = false
let shot_dir = null

/** Write the run's numbers — once, wherever the run ends. `measurements` is
 *  built as the walk goes, so the file is written on the way out of a
 *  successful run *and* of a failed one (a checkpoint's assertion is part of
 *  the incident, not a reason to lose the evidence around it). */
function write_numbers() {
	if (wrote_numbers || !shot_dir) return
	wrote_numbers = true
	writeFileSync(join(shot_dir, "measurements.json"), JSON.stringify(measurements, null, "\t") + "\n")
}

try {
	if (!BASE) {
		// The chat needs a box to talk to: the stub upstream (`model.mjs`)
		// answers in scripted sentences, so every run's pictures are
		// comparable and every checkpoint is reachable by typing its word.
		if (opts.tavla) {
			model = await start_model({ log: (m) => console.log(`[pixels] ${m}`) })
			console.log(`[pixels] stub model at ${model.url}`)
		}
		build_web()
		const dir = join(MAIN, ".tmp/pixels/stack")
		console.log(`[pixels] stack up (${dir})…`)
		stack = stack_up(dir, "pixels", `${opts.user}:${opts.pass}`, {
			// `vidni` casts the hand's **rilti** queue, and rilti is not one of the
			// services a per-service stack raises (`stack`'s `STACK_RAISABLE`), so
			// that walk runs the one binary — as the rilti walks already do.
			one_binary: opts.tavla || opts.rilti || opts.flow === "vidni" || opts.flow === "echo",
		})
		BASE = stack.node
		console.log(`[pixels] stack up at ${BASE} (shift dir ${stack.dir})`)
	}
	// **The play room's own server.** The stage a play flow dials is not in this
	// repo and not on the stack (the room fetches it straight from the browser),
	// so this lane is its stage: a stub with a fixed roster and one quiet sine
	// (`stage.mjs`). It belongs to the *walk*, not to the box, so it is raised
	// whatever the base is — and closed in the `finally` below.
	if (opts.play) {
		stage = await start_stage({ log: (m) => console.log(`[pixels] ${m}`) })
		console.log(`[pixels] stub stage at ${stage.url}`)
	}
	measurements.base = BASE

	const token = opts.token
		? readFileSync(opts.token, "utf8").trim()
		: await login(BASE, LOGIN_USER, LOGIN_PASS)
	if (opts.token)
		console.log(`[pixels] the session token is the one in ${opts.token} (no password login)`)
	else console.log(`[pixels] logged in as ${LOGIN_USER} (the lane's own user)`)

	// The stub the chat walks talked to: the box's own thinking row, written
	// after it is up (`model.mjs` is already listening). A `--base` run writes
	// nothing — that box's models are its owner's business.
	if (model) {
		await set_thinking_model(BASE, token, model.url)
		console.log(`[pixels] the thinking row is the stub at ${model.url}`)
	}

	if (opts.play) {
		// The play room's ground is a **stage**, not records: nothing is written
		// to the stack and there is no corpus to land — the walk points the room
		// at the stub's own url, and that url is what this run's numbers carry.
		measurements.corpus = { stage: stage.url }
	} else if (opts.tavla) {
		// The chat's ground is people and history, landed through the real
		// doors (`tavla.mjs`): bob joins by invitation, the room's first lines
		// go through the plain message door, and alice's dot is the box's own
		// derivation rather than a flag. `tavla-media` asks for the band's own
		// corpus on top of that — real files through kurji's upload door, into a
		// room of its own, written beside the run's other scratch (`.uploads`).
		measurements.corpus = await tavla_seed({
			base: BASE,
			token,
			media: opts.flow === "tavla-media" || opts.flow === "tavla-audio",
			media_dir: join(opts.out, ".uploads"),
			// The day labels and the sticky need a conversation with more than
			// one day in it: the `tavla-days` walk's own corpus, staged in the
			// box's data folder (which only a stack this lane raised has —
			// `days_seed` says so on a `--base` run).
			days: opts.flow === "tavla-days",
			data_dir: stack ? join(stack.dir, "tavla") : null,
			owner: LOGIN_USER,
			// The drawer's dim door needs a household member alice has no thread
			// with: a real one, invited through auth's own door (`tavla.mjs`'s
			// `MILO`), only where the walk shows it. The box's own door always
			// stands (`lib/rooms.js::box_door`), so no seed knob is owed for it.
			roster_extra: opts.flow === "tavla-drawer",
		})
	} else if (opts.rilti) {
		// The listening's ground is **its own library**: for `rilti-albums` two
		// albums of tagged FLACs, generated by ffmpeg and landed through kurji's
		// real upload door, so the shelf groups what the files' own metadata
		// says. For `rilti-library` there is no seed at all: the box's own audio
		// rows are the library, read off kurji's listing door and folded by the
		// shelf's door before the browser opens.
		measurements.corpus =
			opts.flow === "rilti-library"
				? await rilti_library({
						base: BASE,
						token,
						log: (m) => console.log(`[pixels] ${m}`),
					})
				: await rilti_seed({
						base: BASE,
						token,
						dir: join(opts.out, ".flacs"),
						log: (m) => console.log(`[pixels] ${m}`),
					})
	} else if (
		opts.flow === "vidni" ||
		opts.flow === "vidni-web" ||
		opts.flow === "echo" ||
		PAIR_FLOWS.includes(opts.flow)
	) {
		// The screen's ground is its own pose, seeded **in the page** (`vidni.mjs`),
		// and the records a hand casts land through kurji's own door inside the
		// walk — two sounds with real cover art, a clip, and a chunk note — so
		// the lane's shared corpus is not what these shots are about and the
		// librarian is owed nothing. `vidni-web` is the same screen chosen on the
		// account page, so its ground is the same corpus. `vidni-pair`'s ground
		// is the pairing door itself and the member the lane logs in as; nothing
		// is cast.
		measurements.corpus = { word: "vidni", records: 0 }
	} else if (opts.flow === "screens-panel") {
		// **The screens panel's ground is three real screen pages** (`screens.mjs`):
		// the component is about the box's roster, and its records are landed through
		// kurji's own upload door inside the walk — the room's shared corpus is not
		// what these shots are about.
		measurements.corpus = { word: "screens-panel", records: 0 }
	} else if (opts.home) {
		// Home's ground is the registry itself: the wall is one gear per island
		// the box carries (`@stores/registry`), and the walk's facts are that
		// list. No records to land — an empty box still draws six gears.
		measurements.corpus = { gears: "the registry" }
	} else {
		// The room's records, before the browser opens: the words strip and the
		// bar are about the corpus, and an empty box draws both as an honest zero.
		measurements.corpus = await seed({ base: BASE, token })
	}

	const profile = join(ROOT, ".tmp/pixels/.chrome-profile")
	// **A run is its own profile** (`shoot.mjs`'s own words below), so the one the
	// last run left behind is scratch: it holds a `talebox:pose` word and an `auth`
	// cookie, and both outlive the stack they were written against
	// (`TALEBOX_LANE_SHIFT` isolates ports, stacks and data — never the browser).
	// A flow that boots on the previous flow's word is a screen nobody paired, and
	// one that carries a dead stack's cookie lands as `public`: two other walks
	// went red on exactly that tonight. The flow boots a page for every size it
	// walks, so a cold profile costs it nothing it was not already paying.
	rmSync(profile, { recursive: true, force: true })
	// The chat's own pictures are asked to judge a *hover-revealed* meta line:
	// headless chromium with no pointer reports `hover: none` and draws the
	// touch branch in a 1600px window, so the tavla flows ask for a desk
	// browser (`cdp.mjs`'s `launch`, the blink settings). Kurji's walks keep
	// the lane's old default.
	browser = await launch({ profile, hover: opts.tavla })
	const page = await open_page(browser)
	/**
	 * **Every flow starts from a clean origin.** The lane keeps one Chromium
	 * profile across runs and `TALEBOX_LANE_SHIFT` isolates ports, stacks and data
	 * but **not the browser**: `vidni-web`'s `kept` checkpoint leaves
	 * `localStorage["talebox:pose"] = "screen"` at the lane's own origin, and the
	 * next flow boots as an unpaired screen ("approve it from your phone") instead
	 * of the room — `home-gears` failed that way with *"waited 20000ms for the
	 * machine's gears"*. Worse, a stale `auth` cookie minted by a **different
	 * shift's** stack is one the next stack refuses, so a seeded flow lands as
	 * `public` (`kurji-arrival`: *"This is for members"* while the seed had just
	 * written twelve records as alice). Both went green once the origin was wiped.
	 * So the wipe is the runner's, once, before the cookie this run means to set.
	 */
	await page.cmd("Storage.clearDataForOrigin", { origin: BASE, storageTypes: "all" })
	await page.cmd("Network.setCookie", {
		name: "auth",
		value: token,
		url: BASE + "/",
		path: "/",
		secure: false,
	})

	shot_dir = join(opts.out, opts.flow)
	mkdirSync(shot_dir, { recursive: true })
	const files = opts.tavla ? write_uploads(join(opts.out, ".uploads")) : null
	console.log(`[pixels] flow ${opts.flow}: ${opts.sizes_parsed.map((s) => s.name).join(", ")}`)
	console.log(
		`[pixels] evidence: ${shot_dir}/<checkpoint>-<w>x<h>.png` +
			(MAIN === ROOT ? " (this checkout)" : ` (the main checkout, ${MAIN})`)
	)

	/**
	 * **Where the minutes go** (the owner, 2026-11-25: *"why is this vidni gate
	 * taking sooo freaking long to run, any change in vidni takes forever"*).
	 * A walk is ~90 checkpoints and each one awaits a real transition — a 2 s
	 * cross-fade, the 8 s hold, the 15 s idle beat, a 2 s press-and-hold — so the
	 * total is the sum of waits nobody can shorten without weakening the
	 * assertion. What *was* missing is the account: which checkpoint spent the
	 * time (its own measurement, or the wait before it). Printed beside the line
	 * the checkpoint already writes, so a run is also its own profile.
	 */
	let last_shoot = Date.now()
	const started_at = Date.now()
	async function shoot(checkpoint, size) {
		const t0 = Date.now()
		const since = t0 - last_shoot
		const m = await page.eval(measure_js)
		const png = await page.screenshot()
		const got = png_size(png)
		if (got.width !== size.width || got.height !== size.height)
			console.warn(
				`[pixels]   ! ${checkpoint}-${size.name}: PNG is ${got.width}x${got.height}`
			)
		writeFileSync(join(shot_dir, `${checkpoint}-${size.name}.png`), png)
		const at = (k) => m.named[k]
		measurements.shots[`${checkpoint}-${size.name}`] = { png: got, ...m }
		const clips = m.clips.filter(
			(c) => c.textOverflow !== "ellipsis" && !["auto", "scroll"].includes(c.overflowX)
		)
		const t = m.tavla
		console.log(
			`[pixels]   ${checkpoint}-${size.name}: ` +
				`doc ${m.doc.scrollW}/${m.doc.clientW} (overflow ${m.doc.overflowX}); ` +
				`modes ${at(".modes")?.scrollW ?? "–"}/${at(".modes")?.clientW ?? "–"}; ` +
				`clear.right ${at(".modes .clear")?.right ?? "–"} vs rail.right ${at(".rail")?.right ?? "–"}; ` +
				`corr ${at(".rail .corr .m.on")?.text ?? "–"} cut.x ${at(".rail .corr .cut")?.x ?? "–"} ` +
				`line “${at(".rail .corr .line")?.text ?? "–"}”; ` +
				`tabs [${m.tabs.map((t) => `${t.active ? "*" : ""}${t.text}`).join(" | ")}]` +
				(m.cards.length
					? `; cards [${m.cards.map((c) => `${c.title}: ${c.controls.join("/")}`).join(" | ")}]`
					: "") +
				`; unexpected clips ${clips.length}` +
				// The chat's own facts: who spoke, where the bubbles stand, the time's
				// slot *inside* each message (or the state mark in its place), the
				// gutter `⋯` and the menu it opens, and the selection surface.
				(m.named[".log"]
					? `\n[pixels]     chat: sidebar ${t.sidebar} list-front ${t.list_front} chat ${t.chat_hidden} ` +
						`mark “${t.back_mark ?? "–"}” hover-none ${t.hover_none} ` +
						// The day, said once (`Log.svelte`): the label rows' words in order,
						// the sticky's own state and words, and every message's clock time.
						`labels [${t.days.labels.map((l) => JSON.stringify(l.text)).join(" | ")}] ` +
						`sticky ${
							t.days.sticky
								? `${t.days.sticky.on ? "on" : "off"} “${t.days.sticky.text}” (${t.days.sticky.opacity})`
								: "–"
						} ` +
						`times [${t.days.times.map((x) => x.text).join(" | ")}] ` +
						`msgs ${t.msgs.length} ` +
						`[${t.msgs
							.map(
								(x) =>
									`${x.role}${x.pending ? "*pending" : ""}${x.speaker ? `<${x.speaker}>` : ""} ` +
									`w${x.bubble?.w ?? "–"}` +
									(x.slot
										? ` slot “${x.slot.text || x.slot.said}” in${x.slot.in_bubble}`
										: " no slot") +
									(x.mark ? ` MARK ${x.mark.mark}${x.mark.bad ? ".bad" : ""} “${x.mark.said}”` : "") +
									(x.gutter
										? ` gutter ${x.gutter.w}x${x.gutter.h} past+${x.gutter.past_msg} op${x.gutter.opacity}`
										: " no gutter") +
									(x.picked ? " PICKED" : "")
							)
							.join(" | ")}] ` +
						`msg-menu ${
							t.msg_menu
								? `[${t.msg_menu.items.join(" | ")}]` +
									` off[${t.msg_menu.disabled.map((d, i) => (d ? i : "")).filter((v) => v !== "").join("/")}]` +
									(t.msg_menu.said ? ` said “${t.msg_menu.said}”` : "") +
									(t.msg_menu.words ? ` words “${t.msg_menu.words}”` : "")
								: "–"
						} ` +
						`sel ${
							t.selection
								? `${t.selection.count} [${t.selection.acts.join("/")}] picked ${t.selection.picked}` +
									(t.selection.said ? ` said “${t.selection.said}”` : "")
								: "–"
						} ` +
						`selectable “${t.selection_text}” user-select ${t.selectable.prose}/${t.selectable.code} ` +
						`composer ${t.composer ? `${Math.round(t.composer.w)}x${Math.round(t.composer.h)}` : "–"} ` +
						`send-disabled ${t.send_disabled} ` +
						// A row you are not in wears no acts at all any more: the ✎/✕
						// moved to the chat's own settings screen, so the number here is
						// `–` where the old rule asked for `none`.
						`hidden-acts ${at(".sidebar .conv-item:not(.active) .conv-acts")?.pointerEvents ?? "–"} ` +
						`menu [${t.menu.join(" | ")}]`
					: "")
		)
		// **The numbers are handed back** — a walk that owes an assertion about
		// what this checkpoint drew (the ledger's right edge, say) judges the same
		// measurement the file already keeps, never a probe of its own.
		last_shoot = Date.now()
		console.log(
			`[pixels]   ⋯ ${checkpoint}-${size.name}: ` +
				`measured in ${((last_shoot - t0) / 1000).toFixed(1)}s, ` +
				`${(since / 1000).toFixed(1)}s since the last checkpoint ` +
				`(${((last_shoot - started_at) / 1000).toFixed(0)}s into the run)`
		)
		return m
	}

	for (const size of opts.sizes_parsed) {
		if (opts.play)
			await drive_play(opts.flow, page, size, shoot, {
				base: BASE,
				stage: stage?.url,
				evidence: (n, v) => (measurements.evidence[n] = v),
			})
		else if (AUDIO_FLOWS.includes(opts.flow))
			await drive_audio(opts.flow, page, size, shoot, {
				base: BASE,
				token,
				corpus: measurements.corpus,
			})
		else if (PAIR_FLOWS.includes(opts.flow))
			await drive_vidni_pair(opts.flow, page, size, shoot, {
				base: BASE,
				// A hand is a second page with the lane's own session; the screen is
				// the page being shot, and its cookie is removed first (`pair.mjs`).
				browser,
				token,
				out: opts.out,
				evidence: (name, value) => (measurements.evidence[name] = value),
			})
		else if (VIDNI_FLOWS.includes(opts.flow))
			await drive_vidni(opts.flow, page, size, shoot, {
				base: BASE,
				// **A hand is a second page** (`docs/vidni.md` §2): the walk opens
				// its own `/app`, taps the shell's cast button, and picks the
				// screen the box says is up.
				browser,
				token,
				out: opts.out,
				// A checkpoint (or a substring's worth) from a cold page, through
				// its own setup, instead of the walk; empty is the whole walk.
				only: opts.only,
				// What a picture cannot carry: the pixel means, the arriving layer's
				// opacity at the middle and the ends, and the cut — the fade's proof.
				evidence: (name, value) => (measurements.evidence[name] = value),
			})
		else if (SCREENS_FLOWS.includes(opts.flow))
			await drive_screens(opts.flow, page, size, shoot, {
				base: BASE,
				// The hand is the page being shot; the screens are pages of their own,
				// each in a browser context so its pose word is its own.
				browser,
				token,
				out: opts.out,
				evidence: (name, value) => (measurements.evidence[name] = value),
			})
		else if (RILTI_FLOWS.includes(opts.flow))
			await drive_rilti(opts.flow, page, size, shoot, {
				base: BASE,
				// The same session the app writes its plays and lists as: the history
				// and the playlist fold are read back with this cookie, so "the fact
				// landed" is the author's own answer and not somebody else's.
				token,
				corpus: measurements.corpus,
				// **The cast unit's screen is a second page** (`rilti.mjs`'s `cast`):
				// a hand casts one record to a real screen, and the bar it reads must
				// be the screen's echo — a browser page that says it is one.
				browser,
				// One checkpoint, from a cold page: `--only cast` runs the unit alone,
				// the way the vidni walk's `--only` does.
				only: opts.only,
				// What a picture cannot carry: the queue's index, the element's clock,
				// every fact the history folded, the ranker's sentences and the
				// reorder the fold kept — one entry per checkpoint per size.
				evidence: (name, value) => (measurements.evidence[name] = value),
			})
		else if (opts.tavla)
			await drive_tavla(opts.flow, page, size, shoot, {
				base: BASE,
				files,
				// What the seed landed: a walk may read the room it opens and the names
				// its waits expect off it, and may write what it found back (the gif's
				// response, the walk's two ends) where `measurements.json` keeps it.
				corpus: measurements.corpus,
				kill: (name) => kill_service(stack?.dir ?? join(MAIN, ".tmp/pixels/stack"), name),
				// The door itself, paused and resumed (`tavla-acts`'s queue): null
				// when this run was pointed at a stack it did not raise.
				pause_door: stack ? () => door_nu(stack.dir, "pause") : null,
				resume_door: stack ? () => door_nu(stack.dir, "resume") : null,
				// **Where a checkpoint leaves the facts a picture cannot carry.** An
				// asserting walk (`tavla-chat`'s `drop-middle`) hands its node keys,
				// its request log and its PATCH here, and `measurements.json` —
				// written even when the run fails — is then a report of what the box
				// did, not only of what it looked like.
				evidence: (name, value) => {
					measurements.evidence[name] = value
				},
			})
		else if (ARRIVAL_FLOWS.includes(opts.flow))
			await drive_arrival(page, size, shoot, {
				base: BASE,
				// The lane's own session: the picture lands as the member whose door
				// the open room is drawn on, which is the user the arrival's ping
				// is scoped to.
				token,
				evidence: (name, value) => (measurements.evidence[name] = value),
			})
		else if (opts.flow === "kurji-refused") await drive_refused(page, size, shoot)
		else if (HOME_FLOWS.includes(opts.flow))
			await drive_home(opts.flow, page, size, shoot, { base: BASE, token })
		else if (ECHO_FLOWS.includes(opts.flow))
			await drive_echo(opts.flow, page, size, shoot, {
				base: BASE,
				token,
				// **A hand is a second page** (`docs/vidni.md` §2): the screen a hand casts
				// to is a real browser page, and `echo.mjs` opens it itself.
				browser,
				out: opts.out,
				evidence: (name, value) => (measurements.evidence[name] = value),
			})
		else if (opts.flow === "kurji-zoom")
			await drive_zoom(page, size, shoot, {
				base: BASE,
				// The lane's own token, held inside the `try` above — the flow's
				// picture lands through kurji's upload door, which is the door a
				// person's drop takes.
				token,
				// **What a picture cannot carry.** An asserting walk hands its
				// numbers here and `measurements.json` — written even when the run
				// fails — is then a report of what the gesture did, not only of what
				// the screen looked like: the view's scale and pan off the transform,
				// the painted box, and the ceiling `zoom.js`'s own maths computed.
				evidence: (name, value) => {
					measurements.evidence[name] = value
				},
			})
		else await drive(page, size, shoot)
	}

	if (model) {
		measurements.model = {
			url: model.url,
			requests: model.requests.map((r) => r.script),
		}
	}
	measurements.finished = new Date().toISOString()
	write_numbers()
	console.log(`[pixels] numbers: ${join(shot_dir, "measurements.json")}`)
	console.log(
		"[pixels] done — the pictures and the numbers are the deliverable; the flows " +
			"that assert were asserted (tavla-chat's drop-middle and ledger, the album walk, " +
			"and `--flow kurji-zoom`'s pinch, wheel, keys and its own red proof)."
	)
} catch (e) {
	// **A red run is still a report.** The lanes' first assertions land in an
	// incident: an assertion that fires must not take the pictures and the
	// numbers down with it, so the failure is written into the same file and
	// the error is re-thrown for the exit code.
	measurements.failed = e?.stack ?? String(e)
	write_numbers()
	throw e
} finally {
	if (model) await model.close()
	if (stage) await stage.close()
	if (browser) await browser.close()
	if (stack && !opts.keep) {
		console.log("[pixels] stack down")
		try {
			stack_down(stack.dir)
		} catch (e) {
			console.error(`[pixels] stack down failed — a lane may still be up:\n${e.message}`)
			process.exitCode = 1
		}
	} else if (stack && opts.keep) {
		console.log(`[pixels] --keep-stack: ${stack.node} is still up; take it down with ` +
			`nu -c 'source scripts/source.nu; stack down --dir ${stack.dir}'`)
	}
}
