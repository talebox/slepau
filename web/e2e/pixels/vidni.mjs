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
 * **The walk is a registry, not a chain** (2026-11-27). `walk_size` declares a
 * unit per checkpoint — `unit(name, setup, body)` — and runs them in order; the
 * whole walk is all of them, and `--only <substring>` (from `shoot.mjs`) runs
 * the matches from a cold page. The rule that keeps a UI change cheap:
 *
 *   - `body` drives only the gesture the checkpoint is *about* and asserts it,
 *     keeping the assertions, witness strings and PNG names it always had;
 *   - `setup` writes its own preconditions through the box's own doors — the
 *     stores (`queue.begin_at`, `sound.play`), a real press on a panel the walk
 *     already drives, a socket row, a page reload — and must be a no-op when
 *     the walk already stands there (that is what keeps the full walk one
 *     pass). The helpers are named for the precondition (`ensure_hand`,
 *     `ensure_session`, `ensure_pinned`, `present_note_on`, …).
 *
 * **Extending it**: add a unit where its checkpoint belongs, give it a setup
 * from that vocabulary (or a new `ensure_…` beside them), and never reach into
 * another unit's locals — cross-checkpoint facts live in the registry's shared
 * block (`hand`, `queue_hand`, `album`, `NAME`, `S`, `PIN_FROM`, and the
 * background slice's `bg_a`/`flight`/`settled` record that its third
 * checkpoint reports). A checkpoint
 * that genuinely depends on a gesture which cannot be re-written (only a press
 * that has already happened) says what it inherits in its own comment and
 * keeps its setup a no-op.
 *
 * Checkpoints, one throw at the end of each size's walk:
 *
 *   idle         the darkroom's ground, one gear path drawn (a non-empty `d`)
 *                centred within a few px of the viewport, **zero** tappable
 *                things under the screen root, the shot *not blank* — and the
 *                gear an **outline**: `fill: none` with a stroke of the room's
 *                ink, a hollow middle in the shot, and a few per cent of bright
 *                ink in its own box (a disc is ~50%). Still under reduce, which
 *                is the lane's opening state.
 *   sound        a hand's `play` on the screen: the record's own cover
 *                (`image/webp` in `page.responses`) blurred on a still layer at
 *                the back and **tinted** by a 50% black scrim (measured: the
 *                same cover patch halves its mean), and the bed's own transport
 *                is the **ring** — `@comps/Waveform`'s dial in the gear's own
 *                box and on the room's centre, the three controls in its hollow
 *                and still between two reads a second apart.
 *   morph        the owner's own transition (2026-11-21): the gear and the ring
 *                are one cross-fade on the house's 2 s, so `opacity(gear) +
 *                opacity(ring) ≈ 1` at the mid shot in both directions; the
 *                gear turns while motion is allowed and stands still under
 *                reduce; the room lands on the ring alone, and on the gear alone
 *                after the hand's Stop.
 *   dpad         the room without a pointer: every control under the stage is
 *                focusable and shows a ring of **ours** (≥2px, solid, read off
 *                the computed style after focusing), a real arrow key moves the
 *                focus along the row and wraps at both ends, a real Enter on the
 *                focused control raises a click, and the ring is *painted* (the
 *                pixels beside the button are bright). Structural proof of a
 *                remote's road, not a remote — `docs/vidni.md` §1, §6.
 *   fade-mid     with motion allowed, ~1 s into a cue's record change: the
 *                arriving layer's opacity is strictly between 0 and 1, and the
 *                shot's mean luminance is between the two landed ends'.
 *   fade-landed  at 3 s: opacity 1.
 *   fade-cut     the same change under `prefers-reduced-motion: reduce` at 1 s:
 *                opacity 1 — the cut.
 *   note         a chunk note: line 1 as the title, the body under it at
 *                reading size, and no `id:` line anywhere on the screen.
 *   video        the presentation's own `<video>`, full-bleed, its response
 *                `video/*`, and the bed's element still beside it — **two
 *                channels** (§7.3), one element each, never one minted a cast.
 *   superseded   a second hand casts to the same screen: the screen switches,
 *                and the first hand's page says so.
 *   refused      a hand casts to a device that is a hand: that device answers
 *                `refused`, and the casting hand is told.
 *
 * **Slice B's checkpoints** (§7.2, §7.7), on a hand whose rilti queue is a real
 * seeded album:
 *
 *   session      the hand's queue cast as a `load`: the screen plays item 1 of
 *                the session, and the strip says `1 of N` and the item's title
 *                while its clock moves. The hand's own element is paused, and
 *                the rilti bar draws the *echo* (its clock, its playing) — the
 *                screen's bar, not the hand's.
 *   skip         a press on the hand's Skip: the screen moves to item 2, the
 *                strip follows, and the echo's index is 2.
 *   paused       a press on the hand's Pause: the screen's element pauses and
 *                the echo says paused.
 *   drift        a forced 4 s offset on the screen's element: the hand writes
 *                exactly one `seek` and the echo comes back inside 1.5 s.
 *   named        a hand names the screen, and the strip says that name.
 *
 * **B's follow-up — attached / detached / take it with me** (the owner's
 * correction, 2026-11-21; §7.2), in place of the removed "also play here"
 * mirror:
 *
 *   attached     a *new* album started in rilti while attached is a `load`: the
 *                screen plays its item 1, and the hand's own element stays
 *                paused with its clock still.
 *   one-off      a voice note (a record outside the session) plays in the hand
 *                while the bed's clock keeps moving: a different medium, not a
 *                change of what the room is watching.
 *   detach       one press: the hand's bar is its own again, the screen's clock
 *                keeps moving, and the card says so.
 *   reattach     one press on `Attach`: the bar is the screen's again and the
 *                palm is silent.
 *   take         the hand adopts the session at the echo's position and the
 *                screen goes back to its gear.
 *
 * **The cast surface, resettled (2026-11-26)** — the floating disc is gone; a
 * record's own page carries the press, a note is rendered and live, and a reel
 * is a slideshow:
 *
 *   rendered     a note's heading, bold, list and link draw as <h2>/<strong>/<li>/<a>,
 *                and the literal `##` appears nowhere on the wall.
 *   live         a body written while the note is presented redraws the wall —
 *                no reload, no re-cast.
 *   scroll       a long note's body crawls down at the reading rate and holds at
 *                its last line.
 *   still        a presented picture is still up after 20 s (the old 8 s hold is
 *                gone; only a reel has a clock).
 *   reel         an album — published as a reel — advances at REEL_MS without a
 *                hand pressing anything.
 *   corner       from the note's page, with a screen already used, one press on
 *                the page's own button puts the note on it; no per-item button
 *                exists, and no floating act does either.
 */
import { spawnSync } from "node:child_process"
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { inflateSync } from "node:zlib"
import { open_page } from "./cdp.mjs"
import { upload } from "./seed.mjs"
import { audio_rows } from "./rilti.mjs"
import { mint_id } from "../../apps/tavla/lib/ids.js"

/** The flow(s) this module drives; `shoot.mjs` dispatches on the name. */
export const VIDNI_FLOWS = ["vidni", "vidni-web"]

/** **The gear's own units across its box** (`Vidni.svelte`: 17 teeth, the path's
 *  reach 10.5 → a 21-unit viewBox). A `stroke-width` is in these units, so this
 *  is the scale that turns one into the pixels a room sees. */
const TEETH_UNITS = 21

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
 * **The hand's surface, opened** — the cast card (`apps/talebox/Cast.svelte`),
 * which lives in the machine's own corner (`Shell.svelte`'s `.corner-stack`,
 * under the identity card) and whose door is the **sound slot**
 * (`@comps/SoundPill` dispatches `open` for a press anywhere but the wave and
 * the play button). A hand on home presses its own strip; a hand on an island
 * opens the launcher's corner first, and the pill under the identity card is
 * the same door (`docs/vidni.md` §7.13). A card a page's own press already
 * opened is left alone.
 */
async function open_cast(hand) {
	if (await hand.eval(`!!document.querySelector("[data-cast-card]")`)) return true
	const door = `document.querySelector(".strip.sound .pill .door, .corner-stack .pill .door")`
	if (await hand.eval(`!!${door}`)) {
		await hand.eval(`${door}.click()`)
	} else {
		// the launcher's self-teaching hitbox is `Machine.svelte`'s parked corner,
		// inside `.mach-layer` (`.machine` is the svg it draws on)
		await hand.eval(
			`document.querySelector(".mach-layer button.corner, .machine button.corner")?.click()`,
		)
		try {
			await wait_for(hand, `!!document.querySelector(".corner-stack .pill .door")`, "the sound slot", 25000)
		} catch (e) {
			// this helper has no screen page of its own (it is called with a hand only), so
			// the hand's own two halves are what a failure can show — `where(page, hand)`
			// was a `ReferenceError: page is not defined` that hid the real timeout
			throw new Error(`${e.message}\n--- where: ${await where(hand, hand)}`)
		}
		await hand.eval(`document.querySelector(".corner-stack .pill .door").click()`)
	}
	try {
		await wait_for(hand, `!!document.querySelector("[data-cast-card]")`, "the cast card", 25000)
	} catch (e) {
		throw new Error(`${e.message}\n--- where: ${await where(hand, hand)}`)
	}
	return true
}

/**
 * **Move the hand's page without a reload** (`@stores/islands`' seam). The URL
 * goes through history and the `popstate` the shell listens for, so the shell
 * swaps its island while the cast card — and the screen this hand was last on —
 * stays the page's own state (`device` is a page-session fact, §7.2). That is
 * what lets a hand already casting walk to a record's surface and press its own
 * button once (§7.12, §7.13).
 */
async function spa_goto(hand, path) {
	await hand.eval(`(() => {
		history.pushState({ key: Date.now() + "" }, "", ${JSON.stringify(path)})
		window.dispatchEvent(new PopStateEvent("popstate"))
		return true
	})()`)
}

/** **Open the panel's one quiet press** (`docs/vidni.md` §7.13): `Detach`,
 *  `Take it with me`, `Release to its home` and `Another screen…` live behind a
 *  `⋯` disclosure, so a lane that presses one opens it first — **and opens it
 *  with a real press**, the way a person does. An `HTMLDetailsElement`'s children
 *  stay in the DOM while it is shut, so a lane that clicked a button inside a
 *  closed fold would still *work*; it would just be proving a press no hand can
 *  reach, and it would be blind to a summary the pointer cannot find — which is
 *  the same class of blindness the panel's text fields had. */
async function open_more(hand) {
	const open = await hand.eval(`document.querySelector("[data-cast-more]")?.open ?? false`)
	if (open) return true
	await hand.click("[data-cast-more] summary")
	const now = await hand.eval(`document.querySelector("[data-cast-more]")?.open ?? null`)
	if (now !== true) throw new Error("the panel's ⋯ took no press")
	return true
}

/** **What the page's own press binds** (§7.12, §7.13) — the record's button in
 *  its own action row (kurji's inspector, chunk's editor), read as values: the
 *  record, the kind, the title, the verb `stage.js::cast_of` decides and the
 *  sentence it promises. */
const SUBJECT = `(() => {
	const b = document.querySelector("[data-cast-page]")
	if (!b) return null
	return {
		record: b.getAttribute("data-cast-record") ?? "",
		kind: b.getAttribute("data-cast-kind") ?? "",
		title: b.getAttribute("data-cast-title") ?? "",
		act: b.getAttribute("data-cast-act") ?? "",
		said: b.getAttribute("data-cast-said") ?? "",
		tooltip: b.getAttribute("title") ?? "",
	}
})()`

/** **The page's own press** (a person presses it; no floating act any more). */
async function press_page(hand) {
	await hand.eval(`document.querySelector("[data-cast-page]").click()`)
}

/** **A real tap that starts an album in rilti** — the Artists tab, the artist's
 *  own card, then the album's ▶ (`apps/rilti/Index.svelte`'s controls). A
 *  *start* in this walk is a person's tap, never a queue seeded behind them. */
async function play_album(hand, { artist, title }) {
	await hand.eval(
		`[...document.querySelectorAll(".tabs .lens")].find((b) => b.textContent.trim() === "Artists")?.click()`,
	)
	await wait_for(hand, `[...document.querySelectorAll(".shelf li .pick")].length > 0`, "the artists")
	const opened = await hand.eval(`(() => {
		const li = [...document.querySelectorAll(".shelf li")]
			.find((l) => l.querySelector(".pick .name")?.textContent.trim() === ${JSON.stringify(artist)})
		if (!li) return false
		li.querySelector(".pick").click()
		return true
	})()`)
	if (opened !== true) throw new Error(`rilti has no artist card for ${artist}`)
	await wait_for(
		hand,
		`[...document.querySelectorAll(".shelf li")].some((l) => l.querySelector(".pick .name")?.textContent.trim() === ${JSON.stringify(title)})`,
		`${artist}'s album ${title}`,
	)
	const played = await hand.eval(`(() => {
		const li = [...document.querySelectorAll(".shelf li")]
			.find((l) => l.querySelector(".pick .name")?.textContent.trim() === ${JSON.stringify(title)})
		if (!li) return false
		li.querySelector(".sleeve .play").click()
		return true
	})()`)
	if (played !== true) throw new Error(`rilti has no ▶ for ${title}`)
}

/** The hand picks up a record on its own player (`@stores/sound`, slice 2's
 *  own route) — the thing it is about to send. */
async function hold(hand, { id, kind = "audio", title = "" }) {
	await hand.eval(PLAY({ id, src: `/kurji/kurji/${id}`, kind, title }))
}

/** "Cast what the hand is holding": row 2's record verb — `Play this` for the bed,
 *  `Present` for a note, a picture or a video, out of `stage.js::cast_of`
 *  (§7.12, §7.13). **One button serves both**, so the lane finds it by the
 *  witness the verb carries and never by the word — a `Dismiss` stands beside
 *  it when something is already up, and pressing that would be another act. */
async function play_this(hand) {
	await open_cast(hand)
	const clicked = await hand.eval(`(() => {
		const b = document.querySelector("[data-cast-play], [data-cast-present]")
		if (b) { b.click(); return true }
		return document.querySelector(".cast")?.innerText ?? "(no cast on the page)"
	})()`)
	if (clicked !== true) throw new Error(`no cast act for the held record — the hand's panel says: ${clicked}`)
}

/** **Stop, on the hand's own panel** (§2's `stop`): the cue that empties the
 *  bed — the screen goes back to its gear, and the hand lets go of it. */
async function stop_this(hand) {
	await open_cast(hand)
	const clicked = await hand.eval(`(() => {
		const b = [...document.querySelectorAll(".cast .acts button")].find((b) => b.textContent.trim() === "Stop")
		if (b) { b.click(); return true }
		return document.querySelector(".cast")?.innerText ?? "(no cast on the page)"
	})()`)
	if (clicked !== true) throw new Error(`no "Stop" — the hand's panel says: ${clicked}`)
}

/** Open the picker and cast to the screen whose name says `device`. */
async function pick_screen(hand, device) {
	await open_cast(hand)
	const panel = await hand.eval(`!!document.querySelector(".cast .acts")`)
	if (panel) {
		await open_more(hand)
		await hand.eval(`document.querySelector(".cast .another").click()`)
	}
	// **By the device the row addresses, not by the words it draws** (§7.4): a
	// screen a hand has named says its *name*, and the id is the wire's address —
	// which since D is what the picker keeps across the screen's own reload
	const row = `[data-cast-screen=${JSON.stringify(device)}] .screen`
	await wait_for(hand, `!!document.querySelector(${JSON.stringify(row)})`, `the picker's row for ${device}`)
	await hand.eval(`document.querySelector(${JSON.stringify(row)}).click()`)
	// **the pick is the choice, and it closes the card** (§7.13, the surface audit):
	// the bar it leaves behind is the confirmation. A walk that goes on to read the
	// screen's own words presses the sound slot again — the door a person uses, not
	// a card kept standing over the page they cast from.
	await open_cast(hand)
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
	const text = (sel) => strip.querySelector(sel)?.textContent.trim() ?? ""
	return {
		name: text("[data-cast-name]"),
		clock: text("[data-cast-clock]"),
		what: text("[data-cast-what]"),
		place: text("[data-cast-place]"),
		title: text("[data-cast-title]"),
		pending: strip.getAttribute("data-cast-pending") ?? "",
		pendingTitle: strip.getAttribute("data-cast-pending-title") ?? "",
		index: strip.getAttribute("data-cast-index") ?? "",
		session: strip.getAttribute("data-cast-session") ?? "",
		// **what is up over the bed** (§7.3): the screen's echo's present.record.
		// Not data-cast-present: that is the panel's *button*, and a lane that
		// clicked the strip's own paragraph would be pressing nothing.
		over: strip.getAttribute("data-cast-over") ?? "",
		// …and the phrase the strip makes of it (§7.12): "a picture over the
		// music", "a video on the screen" — the kind's own word, placed by what
		// it did to the bed.
		over_said: text("[data-cast-over-said]"),
		drift: strip.getAttribute("data-cast-drift") ?? "",
		corrections: Number(strip.getAttribute("data-cast-corrections") ?? 0),
		box: { x: box.x, y: box.y, w: box.width, h: box.height },
	}
})()`

/** **A sound that is not a session** (§7.2) — a voice note, a chat clip —
 *  played through the shell's one element and **left playing**: the walk then
 *  asks whether the screen's bed moved because of it. */
const ONE_OFF = (item) => `(async () => {
	await ${SEED}
	await Promise.race([
		window.__vidni_sound.play(${JSON.stringify(item)}),
		new Promise((r) => setTimeout(r, 3000)),
	])
	return true
})()`

/** Let go of the one-off, so the hand's element is empty for the next
 *  checkpoint (a detached hand's bar is its own queue, not the last clip). */
const SOUND_STOP = `(async () => {
	await ${SEED}
	window.__vidni_sound.stop()
	return true
})()`

/** The hand's rilti bar, which becomes the screen's bar while a cast stands. */
const BAR = `(() => {
	const now = document.querySelector(".now")
	if (!now) return null
	return {
		playing: now.dataset.playing,
		index: Number(now.dataset.index ?? 0),
		tracks: Number(now.dataset.tracks ?? 0),
		place: now.querySelector(".at .place")?.textContent.trim() ?? "",
		clock: now.querySelector(".at .clock")?.textContent.trim() ?? "",
		title: now.querySelector(".what strong")?.textContent.trim() ?? "",
		line: now.querySelector(".what span")?.textContent.trim() ?? "",
		// **the request in flight** (§7.2): what the hand asked for and the echo
		// has not answered — drawn beside the echoed item, never instead of it
		pending: now.dataset.pending ?? "",
		pendingTitle: now.dataset.pendingTitle ?? "",
		by: now.querySelector(".what span")?.textContent.trim() ?? "",
		remote: now.classList.contains("remote"),
	}
})()`

/** The strip and the bar read together — they are two drawings of the same
 *  echo, and a beat landing between two reads would make an honest bar look
 *  one clock out of date. */
const CAST_AND_BAR = `(() => ({ strip: ${CAST_STRIP}, bar: ${BAR} }))()`

/** **Home's pill** — the one surface that is not rilti and used to read only
 *  `@stores/sound` (the owner: *the older song is shown for anything that only
 *  shows the store values*). It is `@comps/SoundPill` under home's sound strip;
 *  `bar$` is the same derivation the launcher's pill and the serration's ear
 *  read. */
const PILL = `(() => {
	const p = document.querySelector(".strip.sound [data-play=pill]")
	if (!p) return null
	return {
		under: p.querySelector(".under")?.textContent.trim() ?? "",
		clock: p.querySelector("[data-play=clock]")?.textContent.trim() ?? "",
		label: p.getAttribute("aria-label") ?? "",
		playing: !!p.querySelector(".go .pause"),
	}
})()`

/** **The detached hand's card** (§7.2, §7.13): the one line that says the hand
 *  has let go, and the word that attaches again — `Attach`, behind the `⋯` the
 *  press that detached it left open. There is no floating chip any more: the
 *  card is the machine's corner, and it is only there while it is open. */
const DETACHED = `(() => {
	const line = document.querySelector("[data-cast-detached]")
	if (!line) return null
	return {
		text: line.textContent.trim(),
		act: document.querySelector("[data-cast-detach]")?.textContent.trim() ?? "",
		strip: !!document.querySelector("[data-cast-strip]"),
	}
})()`

/** The screen's own clock, from its one element — what a detached hand's card
 *  cannot say and a `load` must not stop. */
const screen_time = (page) =>
	page.eval(`(() => { const v = document.querySelector("[data-sound]"); return v ? v.currentTime : null })()`)

/** A picture of one element on a page — the hand's card is a checkpoint's own
 *  evidence, not the screen's shot. */
async function crop(page, selector, name, size, ctx) {
	const box = await page.eval(`(() => {
		const el = document.querySelector(${JSON.stringify(selector)})
		if (!el) return null
		const r = el.getBoundingClientRect()
		return { x: r.x, y: r.y, w: r.width, h: r.height }
	})()`)
	if (!box) return false
	await foreground(page)
	await page.settle().catch(() => {})
	const png = await page.screenshot({
		x: Math.max(0, Math.floor(box.x) - 8),
		y: Math.max(0, Math.floor(box.y) - 8),
		width: Math.ceil(box.w) + 16,
		height: Math.ceil(box.h) + 16,
	})
	writeFileSync(join(ctx.out, "vidni", `${name}-${size.name}.png`), png)
	return true
}

/** The screen's one element — the shell's `<video>`, wherever it is roosting. */
const ELEMENT = `(() => {
	const v = document.querySelector("[data-sound]")
	if (!v) return null
	return {
		src: v.currentSrc,
		paused: v.paused,
		time: v.currentTime,
		duration: Number.isFinite(v.duration) ? v.duration : null,
		error: v.error ? v.error.code : null,
	}
})()`

const TOP_OPACITY = `(() => {
	const el = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
	return el ? Number(getComputedStyle(el).opacity) : null
})()`

/** The bed's own cover src, or "" — what record the *bed* is drawing.
 *  **Since slice C a note or a picture stands over the bed as its own layer**
 *  (§7.3), so "the cover" is the last cover on the stage and not the top
 *  layer's: a note has no cover, and the bed under it still does. */
const TOP_COVER = `(() => { const cs = [...document.querySelectorAll('.vidni .layer .cover')]; return cs.length ? cs[cs.length - 1].currentSrc : "" })()`

/** **The stage, as the walk reads it** (`docs/vidni.md` §7.3): what each
 *  channel is drawing, how the room's one transport is shaped, and where the
 *  two media elements stand. The bed is `[data-sound]` (`@stores/sound`'s one
 *  element) and the presentation's video is the one in a `.picture` box — **two
 *  elements, one per channel**, never one per cast. */
const STAGE = `(() => {
	const live = [...document.querySelectorAll('.vidni .layer:not([data-vidni-layer="leaving"])')]
	const top = live.length ? live[live.length - 1] : null
	const covers = [...document.querySelectorAll(".vidni .layer .cover")]
	const cover = covers.length ? covers[covers.length - 1] : null
	const bed = document.querySelector("[data-sound]")
	const picture = document.querySelector(".vidni .layer .picture video")
	const transport = document.querySelector(".vidni .transport")
	const go = transport ? transport.querySelector(".go") : null
	const note = top ? top.querySelector(".note") : null
	const image = top ? top.querySelector(".image") : null
	const box = (el) => {
		if (!el) return null
		const r = el.getBoundingClientRect()
		return { x: r.x, y: r.y, w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 }
	}
	return {
		live: live.map((l) => l.dataset.vidniMode),
		mode: top ? top.dataset.vidniMode : "",
		channel: top ? top.dataset.vidniChannel : "",
		note: note
			? { title: note.querySelector("h1")?.textContent ?? "", body: note.querySelector("p")?.textContent ?? "" }
			: null,
		image: image
			? { src: image.currentSrc, natural: image.naturalWidth, natural_h: image.naturalHeight, ...box(image) }
			: null,
		cover: cover ? { src: cover.currentSrc, filter: getComputedStyle(cover).filter } : null,
		bed: bed
			? { src: bed.currentSrc, paused: bed.paused, time: bed.currentTime }
			: null,
		picture: picture
			? { src: picture.currentSrc, paused: picture.paused, time: picture.currentTime, ...box(picture) }
			: null,
		transport: transport ? transport.getAttribute("data-vidni-transport") : "none",
		scrim: (() => {
			const s = document.querySelector(".vidni .layer .scrim")
			return s ? Number(getComputedStyle(s).opacity) : null
		})(),
		go: box(go),
		buttons: [...(transport ? transport.querySelectorAll("button") : [])].map(box),
		tappable: (() => {
			const b = go ? go.getBoundingClientRect() : null
			if (!b) return false
			const at = document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2)
			return !!at && !!at.closest(".transport button")
		})(),
		viewport: { w: innerWidth, h: innerHeight },
	}
})()`

/** One mode's layer opacity, by name. A layer that is fading out is still in the
 *  DOM (`Vidni.svelte`'s `prune`), so "is it gone" is "what is on top", and
 *  "is it arriving" is this. */
const OPACITY_OF = (mode) => `(() => {
	const l = [...document.querySelectorAll(".vidni .layer")].find((l) => l.dataset.vidniMode === ${JSON.stringify(mode)})
	return l ? Number(getComputedStyle(l).opacity) : null
})()`

/** **The dim under a note** (§7.3): the scrim's own opacity — 0.58 landed, 0
 *  with nothing over the cover, and something between the two while the 2 s
 *  carries it. A faded `brightness()` would have no number to read. */
const SCRIM = `(() => {
	const s = document.querySelector(".vidni .layer .scrim")
	return s ? Number(getComputedStyle(s).opacity) : null
})()`

/**
 * **The hand's queue, reached through Parcel's runtime on the page** — the same
 * road [`hold`] takes to `@stores/sound` (a store, not a seeded DOM), and the
 * only one a lane has: `@stores/queue` is the shell's, not an island's.
 *
 * **Why a reel needs it**: rilti's shelf and playlists are kurji's *audio* rows
 * (`slepau/rilti/src/shelf.rs`), so a list of *pictures* has no tab of its own
 * yet — the walk composes the queue the hand's bar reads and then casts it with
 * the panel's own **Play this**, so the cue is still the hand's (§7.3).
 */
const QUEUE = (body) => `(async () => {
	if (!window.__vidni_queue) {
		const key = Object.keys(window).find((k) => /^parcelRequire/.test(k))
		if (!key) throw new Error("no parcel runtime on the page")
		const req = window[key]
		search: for (const src of [...document.scripts].map((s) => s.src).filter(Boolean)) {
			const text = await (await fetch(src)).text()
			for (const [, id] of text.matchAll(/[A-Za-z_$][\\w$]*\\("([^"]+)",function\\(/g)) {
				let mod
				try { mod = req(id) } catch (e) { continue }
				if (mod && mod.queue$ && typeof mod.queue$.set === "function" && typeof mod.begin_at === "function") {
					window.__vidni_queue = mod
					break search
				}
			}
		}
		if (!window.__vidni_queue) throw new Error("the queue store is not in a loaded bundle")
	}
	const queue = window.__vidni_queue
	${body}
	return true
})()`

/** **The page's own chunk socket**, reached through Parcel's runtime — the
 *  object the app's focus edge wakes (`@stores/chunk::db`, `on_resume →
 *  wake()`). `refresh()` is the carried socket's focus path: it asks every open
 *  read again, which is exactly the redelivery a GTK window's focus causes. */
const SOCKET = `(async () => {
	if (!window.__pixels_db) {
		const key = Object.keys(window).find((k) => /^parcelRequire/.test(k))
		if (!key) throw new Error("no parcel runtime on the page")
		const req = window[key]
		search: for (const src of [...document.scripts].map((s) => s.src).filter(Boolean)) {
			const text = await (await fetch(src)).text()
			for (const [, id] of text.matchAll(/[A-Za-z_$][\\w$]*\\("([^"]+)",function\\(/g)) {
				let mod
				try { mod = req(id) } catch (e) { continue }
				if (mod && mod.db && typeof mod.db.refresh === "function" && mod.db.subs) {
					window.__pixels_db = mod.db
					break search
				}
			}
		}
		if (!window.__pixels_db) throw new Error("the chunk db is not in a loaded bundle")
	}
	return true
})()`

/** **Is this hand's bar the screen's?** (`docs/vidni.md` §7.2) —
 *  `@stores/queue::attached$`, reached the way the walk reaches the queue
 *  (`QUEUE` above). The card's strip is no longer always on screen (the card is
 *  the machine's corner now, not a fixed disc), so the relationship is read as
 *  what it is rather than inferred from a panel being open. */
const ATTACHED = `(async () => {
	if (!window.__vidni_queue) {
		const key = Object.keys(window).find((k) => /^parcelRequire/.test(k))
		if (!key) throw new Error("no parcel runtime on the page")
		const req = window[key]
		search: for (const src of [...document.scripts].map((s) => s.src).filter(Boolean)) {
			const text = await (await fetch(src)).text()
			for (const [, id] of text.matchAll(/[A-Za-z_$][\\w$]*\\("([^"]+)",function\\(/g)) {
				let mod
				try { mod = req(id) } catch (e) { continue }
				if (mod && mod.attached$ && typeof mod.queue$?.set === "function" && typeof mod.begin_at === "function") {
					window.__vidni_queue = mod
					break search
				}
			}
		}
		if (!window.__vidni_queue) throw new Error("the queue store is not in a loaded bundle")
	}
	let v = null
	window.__vidni_queue.attached$.subscribe((x) => (v = x))()
	return v || ""
})()`

/** A shelf album as the queue's own shape, for the one road the lane seeds. */
const album_queue = (album) => ({
	key: JSON.stringify([album.artist, album.title]),
	title: album.title,
	artist: album.artist,
	cover: null,
	tracks: album.tracks.map((t) => ({ id: t.id, title: t.title })),
})


/** **What both pages were saying**, for a failure that names its step: the
 *  screen's channels and its media, and the hand's strip and panel. */
async function where(page, hand) {
	const screen = await page
		.eval(`(() => ({
			layers: [...document.querySelectorAll(".vidni .layer")].map((l) => l.dataset.vidniMode + ":" + l.dataset.vidniLayer),
			bed: document.querySelector("[data-sound]") ? { src: document.querySelector("[data-sound]").currentSrc, paused: document.querySelector("[data-sound]").paused } : null,
			videos: document.querySelectorAll("video").length,
			text: (document.querySelector(".vidni")?.innerText ?? "").slice(0, 200),
			errors: (window.__errors || []).slice(0, 4),
		}))()`)
		.catch((why) => ({ why: String(why) }))
	const side = await (hand ?? page)
		.eval(`(() => ({
			status: document.querySelector("[data-cast-status]")?.textContent ?? "",
			strip: ${CAST_STRIP},
			said: document.querySelector(".cast .said")?.textContent ?? "",
			errors: (window.__errors || []).slice(0, 4),
		}))()`)
		.catch((why) => ({ why: String(why) }))
	return `--- screen: ${JSON.stringify(screen)}\n--- hand: ${JSON.stringify(side)}`
}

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

/** **The hand's queue is a real album** (§7.2's `load` is proved on a session
 *  the box grouped from files' own tags, not on a lane's invented object): two
 *  tagged sounds, in the shelf's filename order. */
const ALBUM = {
	artist: "Mira Vane",
	title: "Night Ferry",
	tracks: [
		{ n: 1, title: "Slack Tide" },
		{ n: 2, title: "Windward" },
	],
}

/** **A second album** — the one the hand starts *while attached*: a start there
 *  must be the screen's `load`, never a play in the palm, and a second album is
 *  how the walk tells "the screen changed" from "the same song again". One
 *  track, because the checkpoint is item 1 of it. */
const OTHER = {
	artist: "Oren Vale",
	title: "Harbour Lights",
	tracks: [{ n: 1, title: "Breakwater" }],
}

/** **The recipe's name** — the bytes below, in a word. It is the cache directory's
 *  own name: two generations of this corpus never collide, and a run that finds a
 *  finished one skips ffmpeg altogether (a checkpoint run should pay for its
 *  checkpoint, not for a 45 s fractal it will not look at until §7.3). Bump it
 *  whenever the ffmpeg lines below change; the old directory is then just stale
 *  scratch under `.tmp`.
 *
 *  What made this smaller (the owner, 2026-11-25: *make that fixed corpus
 *  smaller*): the long clip was 21 MB of 640x360@30 mandelbrot — nineteen seconds
 *  of ffmpeg and most of the corpus' upload — for a picture the walk only ever
 *  sees as *a video playing*. A smaller frame at a lower rate is the same
 *  evidence: no checkpoint reads a video's dimensions or its frame count (they
 *  read `paused`, `currentTime`, `duration`), and the 45 s length — the thing
 *  §7.3's transport needs — is untouched. The sounds keep their two minutes: a
 *  track that runs out under slice B's pause, skip and drift correction tests a
 *  different thing than the one each checkpoint names. */
const MEDIA_RECIPE = "v2-long480x270r12-clip480x270r24"

/** The corpus' ten files, by the key the walk casts them under — one spelling, so
 *  the recipe's own cache check and the ffmpeg lines below cannot drift apart. */
const MEDIA_NAMES = {
	first: "vidni-first.mp3",
	second: "vidni-second.mp3",
	harbour: "vidni-harbour.mp3",
	voice: "vidni-voice.mp3",
	clip: "vidni-clip.mp4",
	long: "vidni-long.mp4",
	picture: "vidni-picture.png",
	picture2: "vidni-picture2.png",
	picture3: "vidni-picture3.png",
	notebook: "vidni-notebook.md",
}

/** Two sounds and a clip: ffmpeg writes the bytes (a repo dependency), and
 *  each one's cover is a real gradient — not the solid greys the fade used to
 *  be shot with, because a blurred solid proves less than a blurred picture.
 *
 *  **A run that finds the recipe already made does no ffmpeg at all** (`MEDIA_RECIPE`
 *  is the directory's own name, under the lane's `.tmp`), and the files are
 *  landed by `rename` from this process's own scratch tree — so two lanes cold at
 *  the same moment each write a whole corpus and neither can leave the other half
 *  a file. */
function media_files(root) {
	const home = join(root, MEDIA_RECIPE)
	const products = () =>
		Object.fromEntries(Object.entries(MEDIA_NAMES).map(([key, name]) => [key, join(home, name)]))
	if (Object.values(MEDIA_NAMES).every((name) => existsSync(join(home, name)))) return products()
	const dir = `${home}.making-${process.pid}`
	rmSync(dir, { recursive: true, force: true })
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
	// one gradient frame and the tone is two minutes of sine — **two passes**,
	// because one pass with `-shortest`/`-frames:v 1` ends the whole output with
	// the picture (measured: a 0.99 s "song", which no clock can move in). Two
	// minutes, not thirty seconds: slice B's checkpoints sit a pause, a skip and
	// a drift correction on one track, and a track that runs out under them tests
	// a different thing than the one each checkpoint names.
	const sound = (name, tone, c0, c1, tags) => {
		const bare = write(`bare-${name}`, [
			"-f",
			"lavfi",
			"-i",
			`sine=frequency=${tone}:duration=120`,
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
		// **A tagged sound is an album to the shelf** (`db/probe.rs` reads the
		// file, never a lane's word; `shelf.rs` groups the pair). A sound with no
		// album tag — the voice note below — is left off the shelf, which is
		// exactly what a one-off sound is: nobody's album.
		const meta = ["-id3v2_version", "3", "-metadata", `title=${tags.title}`]
		if (tags.track) meta.push("-metadata", `track=${tags.track}`)
		if (tags.artist) meta.push("-metadata", `artist=${tags.artist}`)
		if (tags.album) meta.push("-metadata", `album=${tags.album}`)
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
			...meta,
		])
	}
	const made = {
		first: sound(MEDIA_NAMES.first, 220, "0x1f3a5f", "0x2a5f7a", {
			title: ALBUM.tracks[0].title,
			track: ALBUM.tracks[0].n,
			artist: ALBUM.artist,
			album: ALBUM.title,
		}),
		second: sound(MEDIA_NAMES.second, 330, "0xffd166", "0xef476f", {
			title: ALBUM.tracks[1].title,
			track: ALBUM.tracks[1].n,
			artist: ALBUM.artist,
			album: ALBUM.title,
		}),
		harbour: sound(MEDIA_NAMES.harbour, 440, "0x0f4d5a", "0x2f8f6a", {
			title: OTHER.tracks[0].title,
			track: OTHER.tracks[0].n,
			artist: OTHER.artist,
			album: OTHER.title,
		}),
		// **The voice note the one-off checkpoint plays** (§7.2): a sound that is
		// nobody's album — the seam every chat and every other island starts a
		// sound through (`@stores/sound::play`) — so the walk can prove it never
		// touches the bed.
		voice: sound(MEDIA_NAMES.voice, 180, "0x30343a", "0x5a5f66", { title: "A voice note" }),
		clip: write(MEDIA_NAMES.clip, [
			"-f",
			"lavfi",
			"-i",
			// a moving fractal, not a colour field: the shot has to show a *video*
			// playing where a cover was, and a smooth gradient photographs as one
			"mandelbrot=size=480x270:rate=24",
			"-t",
			"4",
			"-c:v",
			"libx264",
			"-preset",
			"veryfast",
			"-crf",
			"30",
			"-pix_fmt",
			"yuv420p",
		]),
		// **The transport's own clip** (§7.3): the clip above is the one that runs
		// out under `present-video`'s waits, and a picture whose end lands in the
		// middle of a strip being read is not a transport. Forty-five seconds is
		// four checkpoint's worth of reach, pause, breathe and play again — and the
		// length is the only thing about it any checkpoint reads.
		long: write(MEDIA_NAMES.long, [
			"-f",
			"lavfi",
			"-i",
			"mandelbrot=size=480x270:rate=12",
			"-t",
			"45",
			"-c:v",
			"libx264",
			"-preset",
			"veryfast",
			"-crf",
			"31",
			"-pix_fmt",
			"yuv420p",
		]),
		// **Two pictures** for slice C (§7.3): an image cast over the music is
		// held eight seconds and then gone, and a second one lets a *reel* move
		// from picture to picture by itself. **A picture with detail, not a colour
		// field**: a two-colour gradient photographs as another blurred cover, and
		// the shot has to *show* that the room is a picture now (the box's probe
		// reads either as the same `raster`). A mandelbrot frame is one still, and
		// two scales of it are two visibly different pictures.
		picture: write(MEDIA_NAMES.picture, [
			"-f",
			"lavfi",
			"-i",
			"mandelbrot=size=1600x1000:rate=1",
			"-frames:v",
			"1",
		]),
		picture2: write(MEDIA_NAMES.picture2, [
			"-f",
			"lavfi",
			"-i",
			"mandelbrot=size=1600x1000:rate=1:start_scale=0.02",
			"-frames:v",
			"1",
		]),
		// **a third picture for the reel** (§7.3, §7.12): a slideshow is three at
		// least, so the `reel` checkpoint can see it advance twice
		picture3: write(MEDIA_NAMES.picture3, [
			"-f",
			"lavfi",
			"-i",
			"mandelbrot=size=1600x1000:rate=1:start_scale=0.05",
			"-frames:v",
			"1",
		]),
		// **A record the box cannot read** (`docs/vidni.md` §4, §7.12's `page-on`):
		// `text/markdown` is `unknown` to the probe (`SourceKind::from_mime`), so the
		// screen draws its id and one sentence and no element at all — the one kind
		// that proves the cast table has no hole in it. Written, not generated: the
		// bytes are not the point, the kind is.
		notebook: (() => {
			const path = join(dir, MEDIA_NAMES.notebook)
			writeFileSync(path, "# amp settings\n\nclean channel: bass 5, mid 6, treble 6.\n")
			return path
		})(),
	}
	// **Land it by `rename`**: the scratch tree is this process's own, the recipe's
	// directory is every lane's, and a rename is the one write that cannot leave a
	// reader half a file. The bare mp3s and covers the mux went through are scratch
	// and leave with the tree.
	for (const [key, path] of Object.entries(made)) {
		mkdirSync(home, { recursive: true })
		renameSync(path, join(home, MEDIA_NAMES[key]))
	}
	rmSync(dir, { recursive: true, force: true })
	return products()
}

/** Land the corpus and the note, once per run; answer the ids the walk casts. */
let media = null
export async function corpus({ base, token, out }) {
	if (media) return media
	const marks = { start: Date.now() }
	const files = media_files(join(out, ".vidni-media"))
	marks.files = Date.now()
	const landed = {}
	for (const [key, path] of Object.entries(files)) {
		const name = path.split("/").pop()
		const record = await upload(base, token, name, readFileSync(path))
		landed[key] = record.id
	}
	marks.upload = Date.now()
	// **The box must have read the tags before the shelf can group them**: an
	// album is the probe's `(artist, album)` pair (`slepau/rilti/src/shelf.rs`),
	// so wait for the records' own probes rather than for a sleep that feels long
	// enough. The second album is waited for too: the `attached` checkpoint taps
	// its ▶ on the shelf.
	const ids = new Set([landed.first, landed.second, landed.harbour])
	const until = Date.now() + 120_000
	for (;;) {
		const rows = (await audio_rows(base, token)).filter((r) => ids.has(r.id))
		const tagged = rows.filter(
			(r) => r.meta?.probe?.artist === ALBUM.artist && r.meta?.probe?.album === ALBUM.title,
		)
		const other = rows.find(
			(r) => r.id === landed.harbour && r.meta?.probe?.album === OTHER.title,
		)
		if (tagged.length === 2 && other) break
		if (Date.now() > until)
			throw new Error(
				`the box probed ${tagged.length} of 2 ${ALBUM.title} tracks` +
					` and ${other ? "the" : "no"} ${OTHER.title} track in 120 s; ` +
					`it read: ${JSON.stringify(rows.map((r) => r.meta?.probe ?? null)).slice(0, 400)}`,
			)
		await sleep(500)
	}
	marks.probe = Date.now()
	// **A chunk note** through chunk's own door: line 1 is the title, the block
	// names the note's own id (`docs/notes.md`), and the web never parses the
	// text — the screen reads `props.title` and `body`. The `id` rides the
	// request as well as the block (`apps/kurji/albums.js`'s door): with an id
	// the box knows this is an *edit* of a note that exists, and only then does
	// it broadcast `chunks/<id>` to the screens watching it (`ends.rs::chunks_put`).
	const put_note = async (note, what) => {
		const r = await fetch(`${base}/chunk/chunks`, {
			method: "PUT",
			headers: { cookie: `auth=${token}`, "content-type": "application/json" },
			body: JSON.stringify({ id: note.id, value: `# ${note.title}\n\n${note.body}\n\nid: ${note.id}\n` }),
		})
		const said = await r.text()
		if (!r.ok) throw new Error(`landing ${what}: ${r.status} ${said.slice(0, 300)}`)
		return note
	}
	const note = await put_note(
		{
			id: mint_id(),
			title: "The room, after the power",
			body: "The power went at 2 a.m.\n\nSomething on the desk had been humming all evening.",
		},
		"the note",
	)
	// **A note with markdown in it** (§7.12's `rendered`): a heading, bold, a list
	// and a link — the four shapes the preview used to draw, and therefore the four
	// the wall must draw instead of the characters that write them.
	const rich_note = await put_note(
		{
			id: mint_id(),
			title: "What the room kept",
			body:
				"## The desk, after the power\n\n" +
				"**The lamp came back** at 2:14, and the [hall door](/app/chunk) was still open.\n\n" +
				"- the kettle\n- the radio\n- the list on the fridge\n",
		},
		"the note with markdown",
	)
	// **A note taller than any room** (§7.12's `scroll`): long enough to overflow
	// 1600x1000 and a phone alike, so the crawl has a distance to travel.
	const long_note = await put_note(
		{
			id: mint_id(),
			title: "A long list for the wall",
			body: Array.from(
				{ length: 24 },
				(_, i) => `Line ${i + 1}: the room kept its own record of the night, one line at a time.`,
			).join("\n\n"),
		},
		"the long note",
	)
	// …and a shorter one for a phone, whose measure is narrower: the crawl is a
	// distance at the room's reading rate, so a phone's note is its own length
	const short_note = await put_note(
		{
			id: mint_id(),
			title: "A short list for a small room",
			body: Array.from(
				{ length: 9 },
				(_, i) => `Line ${i + 1}: the room kept its own record of the night, one line at a time.`,
			).join("\n\n"),
		},
		"the short note",
	)
	// **An album: a reel of three pictures** (§7.12's `reel`) — a note the
	// `album: v1` marker makes (`apps/kurji/albums.js`), so the album's own page
	// publishes it as a session of pictures.
	const album_note = await put_note(
		{
			id: mint_id(),
			title: "Three pictures",
			body: `album: v1\n\n(image/${landed.picture})\n(image/${landed.picture2})\n(image/${landed.picture3})\n`,
		},
		"the album note",
	)
	// **A note with a sound written into its body** (§7.12): the twins' markup for
	// an embedded record is the bare `(audio/<id>)` (`utils/regex.js`), which
	// `formatting.js` renders into `<audio controls>` and `@utils/media_html`
	// dresses with the house's strip — a strip that is a transport and nothing
	// more (a note body gets no act, §7.13).
	const sound_note = await put_note(
		{
			id: mint_id(),
			title: "The room, with the tape",
			body: `The line that mattered:\n\n(audio/${landed.voice})\n`,
		},
		"the note with a tape",
	)
	marks.notes = Date.now()
	media = {
		...landed,
		note,
		rich_note,
		long_note,
		short_note,
		album_note,
		sound_note,
		// the album as the shelf will draw it: the filename order, with the ids
		// the upload door minted (the lane's waits are by record, not by title)
		album: {
			artist: ALBUM.artist,
			title: ALBUM.title,
			tracks: ALBUM.tracks.map((t) => ({
				...t,
				id: t.title === ALBUM.tracks[0].title ? landed.first : landed.second,
			})),
		},
		// the second album, as the shelf will draw it and the `attached` tap starts it
		other_album: {
			artist: OTHER.artist,
			title: OTHER.title,
			tracks: OTHER.tracks.map((t) => ({ ...t, id: landed.harbour })),
		},
		// the one-off: a sound that is nobody's album
		voice: landed.voice,
	}
	// **The pictures warm before a screen asks for one.** kurji answers `202`
	// for a rung it is still building, and a screen's `<img>` has no retry (a
	// viewer's has) — the lane's own uploads queue the rung, so the lane waits
	// for it rather than shooting a screen that asked a frame too early. **All at
	// once**: each rung is its own build and the lane has nothing to learn from the
	// order, so the waits overlap instead of queueing behind each other.
	await warm(base, token, [
		`/kurji/kurji/${landed.first}?type=image/webp&max=500_2`,
		`/kurji/kurji/${landed.second}?type=image/webp&max=500_2`,
		`/kurji/kurji/${landed.harbour}?type=image/webp&max=500_2`,
		`/kurji/kurji/${landed.clip}?type=image/webp&max=1000_2&ss=1`,
		`/kurji/kurji/${landed.long}?type=image/webp&max=1000_2&ss=1`,
		// a full-bleed picture is drawn from the larger rung (`cue.js::PICTURE_Q`)
		`/kurji/kurji/${landed.picture}?type=image/webp&max=2000_2`,
		`/kurji/kurji/${landed.picture2}?type=image/webp&max=2000_2`,
		// **the dial's own numbers** (§7.3): a screen's ring asks
		// `@stores/peaks` for the record's buckets as soon as the bed names one, and
		// kurji answers `202` while it builds them — a lane that shot a ":waiting"
		// face would be judging a placeholder. Warmed here so both sizes draw the
		// sound's real shape.
		`/kurji/kurji/${landed.first}/peaks`,
		`/kurji/kurji/${landed.second}/peaks`,
		`/kurji/kurji/${landed.harbour}/peaks`,
	])
	marks.warm = Date.now()
	// **Where a run's fixed minutes went** (`--only` made them visible: every
	// checkpoint pays the corpus first). ffmpeg is `0.0` when a previous run made
	// the recipe; the rest is the door, the box's probes and the rungs a screen
	// would otherwise ask for too early.
	const took = (a, b) => ((marks[b] - marks[a]) / 1000).toFixed(1)
	console.log(
		`[pixels]   vidni corpus: sound ${landed.first}, sound ${landed.second}, ` +
			`sound ${landed.harbour} (${OTHER.title}), voice ${landed.voice}, ` +
			`video ${landed.clip}, video ${landed.long}, picture ${landed.picture}, ` +
			`picture ${landed.picture2}, notebook ${landed.notebook}, note ${note.id}, ` +
			`tape note ${sound_note.id}`,
	)
	console.log(
		`[pixels]   vidni corpus cost: files ${took("start", "files")} s, ` +
			`upload ${took("files", "upload")} s, probe ${took("upload", "probe")} s, ` +
			`notes ${took("probe", "notes")} s, warm ${took("notes", "warm")} s ` +
			`(recipe ${MEDIA_RECIPE})`,
	)
	return media
}

/** Wait for one derived rung to be built (`200`), or fail saying what came. */
async function warm(base, token, urls) {
	await Promise.all(urls.map((url) => warm_one(base, token, url)))
}

async function warm_one(base, token, url) {
	for (let i = 0; ; i++) {
		const r = await fetch(`${base}${url}`, { headers: { cookie: `auth=${token}` } })
		if (r.ok) {
			await r.arrayBuffer()
			return
		}
		if (r.status !== 202 || i > 60)
			throw new Error(`warming ${url}: ${r.status} ${(await r.text()).slice(0, 200)}`)
		await sleep(500)
	}
}

/** **The boot script the last size left on the screen page.** `be()` is a
 *  `Page.addScriptToEvaluateOnNewDocument`, a registration that outlives the
 *  size that made it — while the *word* it writes is the word of the size that
 *  made it too. The 1600 walk's script therefore wrote `pose=screen` (and its
 *  own device id) on the phone size's every later load, so §7.10's switch —
 *  which reloads to take the word the sheet wrote — came back as a **screen**
 *  again and `pose-idle` failed 20 s later with the gear still up. One size
 *  alone never shows it: the script it removes is the only one there. */
let size_boot = null

/** Take a boot script off a page — and a script the flow already took off
 *  itself is not a failure (`walk_size`'s §7.10 and `walk_web`'s boot both
 *  remove their own, so the identifier a size hands on may be spent). */
async function unbe(page, boot) {
	if (!boot?.identifier) return
	await page
		.cmd("Page.removeScriptToEvaluateOnNewDocument", { identifier: boot.identifier })
		.catch(() => {})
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

/**
 * **A real press held on the stage** (`docs/vidni.md` §7.10): `mousePressed`,
 * wait past the 2 s threshold, `mouseReleased`. A synthetic pointer event would
 * prove the listener and not the gesture; this is the pointer a person has.
 */
async function hold_at(page, x, y, ms = 2400) {
	await page.cmd("Input.dispatchMouseEvent", {
		type: "mousePressed",
		x,
		y,
		button: "left",
		clickCount: 1,
	})
	await sleep(ms)
	await page.cmd("Input.dispatchMouseEvent", {
		type: "mouseReleased",
		x,
		y,
		button: "left",
		clickCount: 1,
	})
}

/** §7.10's sheet, as a checkpoint reads it. */
const SHEET = `(() => {
	const el = document.querySelector("[data-vidni-sheet]")
	if (!el) return { up: false }
	const b = el.querySelector("[data-vidni-switch]")
	const cs = getComputedStyle(el)
	const r = el.getBoundingClientRect()
	return {
		up: true,
		role: el.getAttribute("role"),
		said: el.querySelector("[data-vidni-said]")?.textContent.trim() ?? "",
		act: b?.textContent.trim() ?? "",
		close: !!el.querySelector(".close"),
		veil: !!document.querySelector(".vidni .veil"),
		focused: document.activeElement === el,
		box: { x: r.x, y: r.y, w: r.width, h: r.height },
		style: { background: cs.backgroundColor, radius: cs.borderRadius, font: cs.fontFamily },
	}
})()`

/** The last cue row this page said or heard for `cue/{device}` — the words a
 *  checkpoint keeps in `measurements.json`, off the socket itself. */
function cue_row(page, device) {
	for (let i = page.frames.length - 1; i >= 0; i--) {
		const f = page.frames[i]
		if (f.json?.resource !== `cue/${device}`) continue
		let v = f.json.value
		if (typeof v === "string") {
			try {
				v = JSON.parse(v)
			} catch {
				continue
			}
		}
		if (v && v.verb) return v
	}
	return null
}

/** Wait for the screen's bed to be drawing `record`'s cover. */
const draws = (record) => `(() => {
	const cs = [...document.querySelectorAll('.vidni .layer .cover')]
	const c = cs[cs.length - 1]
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
	// **a failing assertion says so when it fails**: the walk is one long
	// function, so a `bad` list read only at the end is invisible to anyone
	// whose run stopped thirty checkpoints later
	const add = (what, ok, said) => {
		if (ok) return
		bad.push(`${what} — ${said}`)
		// **said when it happens, not only at the end**: a walk that dies later (a
		// red proof can break a step the rest of the run depends on) must still
		// leave the cells it failed in the log, or the failure a red proof quotes
		// would be a timeout instead of the name it belongs to
		console.log(`[pixels] FAIL ${what} — ${said}`)
		console.error(`[pixels] RED ${what} — ${said}`)
	}

	/** **A text field a person can press, and then type into** (`docs/vidni.md`
	 *  §7.13; the owner, 2026-11-25: *i can't type on the pair text input or on the
	 *  name input..?*).
	 *
	 *  The lane had been blind to this class: it typed with the focus handed over
	 *  (a driver library's `page.type(selector)` focuses its subject first), so no
	 *  cell ever asked the one question that was broken — does the **pointer**
	 *  reach the field? The panel mounts inside `#chrome`, a layer that is
	 *  transparent to the pointer by decree (`shell.scss`), so a press fell through
	 *  to the page behind, the field never took focus and the keys went to the
	 *  document.
	 *
	 *  So: the hit test at the field's own centre, a **real**
	 *  `mousePressed`/`mouseReleased` there (`Page.click`, which hit-tests), then
	 *  character events into whatever has the focus — this side never calls
	 *  `focus()`. The field is cleared the way a person clears one (its text is
	 *  selected and the next character replaces it), because the name prompt opens
	 *  prefilled with the device id.
	 *
	 *  The press is *not* made when the hit test says the pointer cannot see the
	 *  field: that press would land on the page behind it (which is the bug), and
	 *  this walk has a session to finish. The cell then fails on the two facts it
	 *  has — what the pointer found, and that the field took no focus — which is
	 *  the same sentence in red. */
	async function pointer_field(page, selector, text, what) {
		const hit = await page.eval(`(() => {
			const el = document.querySelector(${JSON.stringify(selector)})
			if (!el) return { there: false }
			// **a field below the fold is not under the pointer**: the family page is
			// long and its six-character field sits well past a 1200x800 viewport, so the
			// hand scrolls it in first — the road a person takes, and the only one a
			// pointer has (elementFromPoint outside the viewport is null)
			el.scrollIntoView({ block: "center" })
			const r = el.getBoundingClientRect()
			const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)
			const name = (n) => n
				? n.tagName.toLowerCase() +
					(typeof n.className === "string" && n.className.trim()
						? "." + n.className.trim().split(/\\s+/).join(".")
						: "")
				: "nothing"
			return {
				there: true,
				reaches: at === el || el.contains(at),
				at: name(at),
				box: { x: r.x, y: r.y, w: r.width, h: r.height },
			}
		})()`)
		if (!hit?.there) throw new Error(`no ${what} field on the hand's panel (${selector})`)
		await page.eval(`document.activeElement?.blur?.()`)
		if (hit.reaches) await page.click(selector)
		const focused = await page.eval(
			`document.activeElement === document.querySelector(${JSON.stringify(selector)})`,
		)
		if (focused) {
			// the caret's own way of clearing a field: select all, then type over it
			await page.eval(`document.querySelector(${JSON.stringify(selector)}).select()`)
			await page.type(text)
		}
		const typed = await page.eval(
			`document.querySelector(${JSON.stringify(selector)})?.value ?? ""`,
		)
		add(
			`the_${what}_field_takes_the_pointer`,
			hit.reaches && focused && typed === text,
			`the pointer at the field's centre finds ${hit.at}; the field ` +
				`${focused ? "took the focus" : "took no focus"} and says "${typed}" ` +
				`(want "${text}")`,
		)
		await page.eval(`document.activeElement?.blur?.()`)
		return { reaches: hit.reaches, at: hit.at, focused, typed, box: hit.box }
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
	// cue is addressed to a device it must know it is. **Kept** (§7.10): the
	// idle sheet's Switch to hand must be the thing that writes this page's
	// word, so the lane's boot script is removed before that press — otherwise
	// it would write `screen` again over the reload the way back takes.
	// **The last size's word is still registered on this page** (`size_boot`):
	// it would write its own pose and name over every load of this size's walk.
	await unbe(page, size_boot)
	const boot = await be(page, { device: SCREEN, screen: true })
	size_boot = boot
	// **What came back, not what a warm cache remembered** — the sound
	// checkpoint's `image/webp` is the crash's own assertion, so the bytes are
	// fetched this run.
	await page.cmd("Network.setCacheDisabled", { cacheDisabled: true })
	await page.goto(`${base}/app`)
	// **The screen is the page being walked, so it owns the foreground.** A
	// second size boots on a page a previous size's hand had brought forward;
	// a background tab never runs `requestAnimationFrame`, so `settle` (and
	// every shot) would wait forever for a frame nobody draws.
	await foreground(page)
	await wait_for(page, `!!document.querySelector(".vidni svg.gear")`, "the screen pose's gear")
	await page.settle()

	const units = []
	const unit = (name, setup, body) => units.push({ name, setup, body })

	// ── the checkpoint registry ────────────────────────────────────────
	// **Every checkpoint is a unit** (`{ name, setup, body }`), and `setup`
	// writes its own precondition through the box's own doors — a store write,
	// a real press on the panel the walk already drives, a socket row, a
	// reload — so a checkpoint can run from a cold page (the lane's `--only`)
	// and the whole walk is the same units in order, their setups no-ops
	// where the walk already stands. The body drives only the gesture the
	// checkpoint is *about* and asserts it; the assertions, witness strings,
	// PNG names and checkpoint names are the ones this walk always had.
	//
	// The shared facts a unit may need live here, in the walk's own scope —
	// never in another unit's body. A unit that needs `hand`, `queue_hand`,
	// `hand2`, `surface_hand`, `pill_hand`, `bg_hand`, `album`, `NAME`, a
	// measurement or the rich note's address reads it from this block.
	const first = { id: records.first, title: "the first" }
	const second = { id: records.second, title: "the second" }
	const album = records.album
	const new_album = records.other_album
	const new_track = new_album.tracks[0]
	const NAME = `Kitchen ${size.width}`
	const THREE_ALBUM = {
		...album,
		tracks: [...album.tracks, { n: 3, title: OTHER.tracks[0].title, id: records.harbour }],
	}
	const THREE = JSON.stringify(album_queue(THREE_ALBUM))
	const NOTE_PATH = `/app/chunk/edit/${records.note.id}`
	const RICH_NOTE_PATH = `/app/chunk/edit/${records.rich_note.id}`

	let hand = null
	let hand2 = null
	let queue_hand = null
	let surface_hand = null
	let pill_hand = null
	let bg_hand = null
	/** facts a checkpoint measured that a later one's setup may need to
	 *  re-write (the gear's own box, what is presented, who pinned). */
	const S = {}
	let PIN_FROM = null
	/** **What the background slice measured** (`background`, `background-pending`)
	 *  and `background-resume` reports beside its own numbers. Three checkpoints
	 *  over one hidden screen: the checkpoint that showed the element's clock move
	 *  is the one that took the reading, and the evidence is written once at the end
	 *  of the slice. Left `null` under `--only background-resume` — a fact about the
	 *  run, not a missing measurement. */
	let bg_a = null
	let bg_b = null
	let bg_ran = null
	let bg_start = null
	let bg_echo_c = null
	let bg_beat = null
	let bg_obeyed = null
	let before_freeze = null
	let flight = null
	let ask_t0 = null
	let settled = null

	const SECONDS = /^(\d+):(\d{2}) \/ (\d+):(\d{2})$/
	const seconds_of = (clock) => {
		const m = SECONDS.exec(clock ?? "")
		return m ? Number(m[1]) * 60 + Number(m[2]) : null
	}
	const shape = (clock) => SECONDS.test(clock ?? "")

	const screen_src = () =>
		page.eval(`document.querySelector("[data-sound]")?.currentSrc ?? ""`)
	const is_attached = async (h) => !!(h && (await h.eval(ATTACHED).catch(() => "")))


	/** **The picker's row for a screen, by device** — the row carries
	 *  `data-cast-screen` (its device id) whatever name a hand has given it, so
	 *  this press is not hostage to the `named` checkpoint's title. */
	const pick_device = async (hand, device) => {
		// **the list is one press away from the screen** (§7.13): a hand already
		// driving a screen opens the card on *that* screen, so a lane that wants the
		// list presses `⋯` → `Another screen…` first — the same road `pick_screen`
		// takes, and the one a person takes.
		return pick_screen(hand, device)
	}

	/** **A record, presented from its own surface** — walk the hand's page to the
	 *  record's own address (`@stores/islands`' seam, no reload: the screen this
	 *  hand was last on survives), read what the **page's own button** binds, press
	 *  it once, and answer the card only when there is no screen yet. Every
	 *  checkpoint below is the owner's answer 3 read one step further: the record's
	 *  own page is where a person presses, never a floating disc.
	 *
	 *  Answers the act's witnesses and the picker's sentence, so a checkpoint can
	 *  hold both.
	 */
	const present_from = async (hand, path, what, shot = "") => {
		// a page that is not already the shell's cannot pushState across origins — the
		// first record opens the hand's shell, and every later surface is the seam's
		const here = await hand.eval(`location.href`).catch(() => "")
		if (!here.startsWith(`${base}/app`)) {
			await hand.goto(`${base}/app`)
			await wait_for(hand, `!!document.querySelector("#island > *")`, "the hand's shell", 60000)
		}
		await spa_goto(hand, path)
		try {
			await wait_for(
				hand,
				`(() => { const b = document.querySelector("[data-cast-page]"); return !!b && !!b.getAttribute("data-cast-act") && !b.disabled && !!b.getAttribute("data-cast-record") })()`,
				`the ${what}'s own press`,
				60000,
			)
		} catch (e) {
			const said = await hand.eval(`document.body.innerText.slice(0, 400)`).catch(() => "(no page)")
			throw new Error(`${e.message}\n--- the ${what}'s page says: ${said}`)
		}
		const surface = await hand.eval(SUBJECT)
		// **The page's own button, and the sentence it promises**, as pictures: the two
		// things this slice is about, taken where a person sees them.
		if (shot) await crop(hand, "[data-cast-page]", `${shot}-button`, size, ctx)
		await press_page(hand)
		// **One press to the screen the hand was last on**; with no screen yet the
		// card opens on the record, and that is the one question a press could not
		// answer.
		let nom = { said: "", title: "", kind: "" }
		if (!(await hand.eval(`!!document.querySelector("[data-cast-strip]")`))) {
			// the card may simply be down — the sound slot is its door, not a second question
			await open_cast(hand)
			// **another hand may have taken the screen between units** (§7.4): the card
			// says `Detached — the screen keeps playing.` and offers `Attach`, which is
			// one press and the same press a person makes
			if (await hand.eval(`!!document.querySelector("[data-cast-detached]")`)) {
				await open_more(hand)
				await hand.eval(`document.querySelector("[data-cast-detach]")?.click()`)
			}
			try {
				await wait_for(
					hand,
					`!!document.querySelector("[data-cast-strip]") || !!document.querySelector("[data-cast-screen]")`,
					`the page press's answer for the ${what}`,
					20000,
				)
			} catch (e) {
				const panel = await hand.eval(
					`(() => { const c = document.querySelector("[data-cast-card]"); return { device: c?.getAttribute("data-cast-device") ?? null, attached: c?.getAttribute("data-cast-attached") ?? null, href: location.href, text: c?.innerText ?? "(no cast card)" } })()`,
				)
				throw new Error(`${e.message}\n--- the card: ${JSON.stringify(panel)}`)
			}
		}
		if (!(await hand.eval(`!!document.querySelector("[data-cast-strip]")`))) {
			await wait_for(
				hand,
				`!!document.querySelector("[data-cast-nomination]")`,
				`the card opening on the ${what}`,
				20000,
			)
			nom = await hand.eval(`(() => {
				const p = document.querySelector("[data-cast-nomination]")
				return {
					said: (p?.textContent ?? "").replace(/\\s+/g, " ").trim(),
					title: p?.querySelector("[data-cast-nomination-title]")?.textContent.trim() ?? "",
				}
			})()`)
			if (shot) await crop(hand, "[data-cast-card]", `${shot}-picker`, size, ctx)
			await pick_device(hand, SCREEN)
			// **the pick is the choice, and it closes the card** (§7.13): the bar it
			// leaves behind is the confirmation. A person who wants the screen's own
			// words presses the sound slot again, so that is what this walk does —
			// the same door, not a card kept standing over the page they cast from.
			await open_cast(hand)
		}
		// **The card is the screen's once the press lands** (§7.12): the record is
		// spent, the strip is the echo's. A card that never got there says so here,
		// with its own words, instead of as three failed assertions later.
		try {
			await wait_for(
				hand,
				`!!document.querySelector("[data-cast-strip]") || !!document.querySelector("[data-cast-name-input]")`,
				`the card to become the screen's after presenting the ${what}`,
				25000,
			)
		} catch (e) {
			const panel = await hand.eval(
				`(() => ({ text: document.querySelector("[data-cast-card]")?.innerText ?? "(no cast card)", status: document.querySelector("[data-cast-status]")?.textContent ?? "", said: document.querySelector("[data-cast-card] .said")?.textContent ?? "" }))()`,
			)
			throw new Error(`${e.message}\n--- the card: ${JSON.stringify(panel)}`)
		}
		// **and the strip is the echo's, a beat later** (§7.13): the card draws it
		// off `@stores/bar`, so the press that lands on the wall is a sentence the
		// hand reads only once the screen has echoed it
		await wait_for(
			hand,
			`!!document.querySelector("[data-cast-strip]")`,
			`the strip to become the screen's after presenting the ${what}`,
			30000,
		)
		S.presented = path
		return { surface, nom }
	}

	/** **The sentence a press promises** (`cast_of(kind).said`, §7.12): the
	 *  picker's own line when the press had to ask which screen, and the act's own
	 *  tooltip when it did not — the same words in the same place a person reads
	 *  them. */
	const said_of = (from) => from?.nom?.said || from?.surface?.said || ""

	/** **The note whose own title is on the wall** — the layer's title, not just
	 *  "a note is up": a note replacing a note must not be read while the one it
	 *  replaces is still the top layer. */
	const note_up = (title) => `(() => {
		const l = document.querySelector('.vidni .layer[data-vidni-layer="top"] .note')
		if (!l) return false
		const t = l.querySelector('[data-note-title]')?.textContent.trim() ?? ""
		return t === ${JSON.stringify(title)}
	})()`
	/** **The layer has landed** — a presentation arrives on the 2 s fade (§7.3),
	 *  so a shot read the instant the module appears is a blend of two things.
	 *  Every §7.12 checkpoint waits for its own mode's layer to reach opacity 1
	 *  before it reads a number or takes a picture. */
	const top_landed = (mode) => `(() => {
		const l = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
		return !!l && l.dataset.vidniMode === ${JSON.stringify(mode)} && Number(getComputedStyle(l).opacity) === 1
	})()`

	/** The nomination is **spent** by the press that used it (§7.12): the panel is
	 *  the screen's now, and no record is waiting in it. */
	const spent = (hand) =>
		hand.eval(
			`!document.querySelector("[data-cast-nomination]") && !!document.querySelector("[data-cast-strip]")`,
		)
	//
	// **A frames read is a snapshot, so this waits for one.** A hand's page holds
	// every WebSocket frame it has been sent, so the row is usually already there —
	// but a *live* claim's row is a push that arrives on the screen's own beat, and
	// a read made a few milliseconds early used to fail a checkpoint for a reason
	// that was the lane's clock and not the box's (`a_screens_name_survives_its_own
	// _reload` red once at each size across this slice's runs). Polling is the
	// honest repair: the row is state, and a beat is two seconds (§7.1).
	const stage_of_row = async (page, device, tries = 30) => {
		for (let n = 0; n < tries; n++) {
			for (let i = page.frames.length - 1; i >= 0; i--) {
				const f = page.frames[i]
				if (f.json?.resource !== `stage/${device}`) continue
				let v = f.json.value
				if (typeof v === "string") {
					try {
						v = JSON.parse(v)
					} catch {
						continue
					}
				}
				if (v && v.at) return v
			}
			await sleep(150)
		}
		return null
	}

	/** The strip's `home:` line — the echo's own words for where a release lands. */
	const HOME_SAID = `(document.querySelector("[data-cast-home-said]")?.textContent ?? "").trim()`
	// ── the setup vocabulary ───────────────────────────────────────────
	// Each helper writes one precondition and is a no-op when the walk
	// already stands there, so the full walk pays almost nothing and a
	// single checkpoint pays one page (and one reload at most).

	/** The screen page, at its gear, its layers gone. */
	async function ensure_gear() {
		const at_gear = await page.eval(
			`document.body.hasAttribute("data-vidni") &&
				document.querySelector(".vidni svg.gear")?.dataset.vidniGear === "up" &&
				!document.querySelector(".vidni .layer")`,
		)
		if (at_gear) return
		await be(page, { device: SCREEN, screen: true })
		await page.goto(`${base}/app`)
		await wait_for(page, `!!document.querySelector(".vidni svg.gear")`, "the screen pose's gear", 45000)
		await foreground(page)
	}

	/** A hand's own page, as a second device would be — no record held yet. */
	async function ensure_hand_page() {
		if (hand) return
		hand = await open_page(ctx.browser)
		await hand.set_viewport({ width: 1200, height: 800, touch: true })
		await be(hand, { device: HAND })
		await hand.goto(`${base}/app`)
		await foreground(page)
		await wait_for(hand, `!!document.querySelector("#island > *")`, "the hand's shell", 60000)
	}

	/** The hand is holding `record` on its own element (not cast). */
	async function ensure_hand_holding(record = first) {
		await ensure_hand_page()
		const held = await hand.eval(
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && (v.currentSrc || "").includes(${JSON.stringify(record.id)}) })()`,
		)
		if (!held) await hold(hand, record)
		await wait_for(hand, `!!document.querySelector("#island > *")`, "the hand's shell", 30000)
	}

	/** A hand attached to this screen, its bed drawing `record` (or, with no
	 *  record, drawing any live bed). */
	async function ensure_hand(record = first) {
		if (hand && (await is_attached(hand))) {
			if (!record) {
				if (
					await page.eval(
						`!!document.querySelector('.vidni .layer[data-vidni-channel="bed"]:not([data-vidni-layer="leaving"])')`,
					)
				)
					return
			} else if (await page.eval(draws(record.id))) return
		}
		if (!record) record = first
		await ensure_hand_holding(record)
		if (!(await page.eval(draws(record.id)))) {
			await pick_screen(hand, SCREEN)
			await wait_for(page, draws(record.id), "the screen playing the hand's record", 45000)
		}
		await foreground(page)
	}

	/** A second hand, holding a record (the superseding hand of `superseded`). */
	async function ensure_second_hand(record = second) {
		if (!hand2) {
			hand2 = await open_page(ctx.browser)
			await hand2.set_viewport({ width: 1200, height: 800, touch: true })
			await be(hand2, { device: mint_id().replace("_", "-") })
			await hand2.goto(`${base}/app`)
		}
		if (!(await hand2.eval(`!!document.querySelector("#island > *")`))) {
			await hold(hand2, record)
			await wait_for(hand2, `!!document.querySelector("#island > *")`, "the second hand's shell", 30000)
		}
		await foreground(page)
	}

	/** A hand page on rilti's shelf with the album in its queue (no cast yet). */
	async function ensure_queue_hand() {
		if (queue_hand) return
		queue_hand = await open_page(ctx.browser)
		await queue_hand.set_viewport({ width: 1200, height: 800, touch: true })
		await be(queue_hand, { device: `hahad-${size.width > 1700 ? "fusop" : "fosop"}-${size.width}` })
		await queue_hand.goto(`${base}/app/rilti`)
		await foreground(page)
		await wait_for(queue_hand, `!!document.querySelector(".tabs .lens")`, "rilti's tabs", 60000)
		await play_album(queue_hand, album)
		await wait_for(queue_hand, `!!document.querySelector(".now")`, "the album on the hand's bar", 30000)
		await wait_for(
			queue_hand,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the hand's own element to start the album",
			30000,
		)
	}

	/** A session on this screen: `album` (at `index`, when it matters) playing,
	 *  a hand that cast it, and the strip behind it. */
	async function ensure_session(which = album, { index } = {}) {
		const want = which.tracks[index ?? 0]
		const place = `${(index ?? 0) + 1} of ${which.tracks.length}`
		if (queue_hand) {
			const strip = await queue_hand.eval(CAST_STRIP).catch(() => null)
			if (strip) {
				const src = await screen_src()
				const on = which.tracks.some((t) => src.includes(t.id))
				if (on && (index === undefined || strip.place === place)) return
				await queue_hand.eval(
					QUEUE(`queue.begin_at(${JSON.stringify(album_queue(which))}, ${index ?? 0})`),
				)
				await foreground(page)
				await play_this(queue_hand)
				await wait_for(page, draws(want.id), "the session's item", 60000).catch(() => {})
				await foreground(page)
				return
			}
		}
		await ensure_queue_hand()
		await queue_hand.eval(
			QUEUE(`queue.begin_at(${JSON.stringify(album_queue(which))}, ${index ?? 0})`),
		)
		await foreground(page)
		await pick_screen(queue_hand, SCREEN)
		await wait_for(page, draws(want.id), "the screen playing the session's item", 60000)
		await foreground(page)
		await wait_for(
			queue_hand,
			`(${CAST_STRIP})?.what === "playing" && !/\\/ 0:00$/.test((${CAST_STRIP})?.clock ?? "")`,
			"the screen's playing row on the strip",
			20000,
		).catch(() => {})
	}

	/** The screen's name, as a hand gave it (the panel's own field). */
	async function ensure_named(name = NAME) {
		await ensure_queue_hand()
		if ((await queue_hand.eval(CAST_STRIP).catch(() => null))?.name === name) return
		if (!(await is_attached(queue_hand))) {
			await queue_hand.eval(QUEUE(`queue.begin_at(${JSON.stringify(album_queue(album))}, 0)`))
			await foreground(page)
			await pick_screen(queue_hand, SCREEN)
			await wait_for(page, draws(album.tracks[0].id), "the bed", 60000).catch(() => {})
		}
		await open_cast(queue_hand)
		await wait_for(queue_hand, `!!document.querySelector("[data-cast-name-input]")`, "the name field", 30000)
		await pointer_field(queue_hand, "[data-cast-name-input]", name, "name")
		await queue_hand.eval(`document.querySelector("[data-cast-name-save]")?.click()`)
		await wait_for(queue_hand, `(${CAST_STRIP})?.name === ${JSON.stringify(name)}`, "the screen's name", 20000)
		await foreground(page)
	}

	/** The hand has let go: the card says so and the screen plays on. */
	async function ensure_detached() {
		await ensure_session(new_album, { index: 0 })
		await ensure_named(NAME)
		await open_cast(queue_hand)
		if (await is_attached(queue_hand)) {
			await open_more(queue_hand)
			// **a person waits for the button; they do not press through it.** The card's
			// own `busy` latch disables the rare acts while the cast above is still in
			// flight (a slow ack under a loaded machine), and a click on a disabled
			// button is a press on nothing — the same loop the corner cleanup makes.
			const press = () =>
				queue_hand.eval(`(() => {
					const b = document.querySelector("[data-cast-detach]")
					if (!b) return "no detach on the card"
					if (b.disabled) return "disabled"
					b.click()
					return true
				})()`)
			let said = await press()
			for (let i = 0; i < 6 && said !== true; i++) {
				await sleep(1500)
				said = await press()
			}
			if (said !== true) throw new Error(`the card's Detach: ${said}`)
		}
		try {
			await wait_for(
				queue_hand,
				`!!document.querySelector("[data-cast-detached]")`,
				"the card detached",
				15000,
			)
		} catch (e) {
			const card = await queue_hand.eval(`(() => {
				const c = document.querySelector("[data-cast-card]")
				return {
					card: !!c,
					device: c?.getAttribute("data-cast-device") ?? "",
					attached: c?.getAttribute("data-cast-attached") ?? "",
					detach: !!document.querySelector("[data-cast-detach]"),
					text: (c?.innerText ?? "(no card)").replace(/\\s+/g, " ").slice(0, 240),
				}
			})()`)
			throw new Error(`${e.message}\n--- the card: ${JSON.stringify(card)}`)
		}
	}

	/** The hand's own queue, playing in the palm and **not attached** — the road
	 *  `pick_device` needs (an attached hand's panel shows its rows, not the
	 *  screen list). */
	async function ensure_palm(which = album) {
		await ensure_queue_hand()
		await queue_hand.eval(
			QUEUE(`queue.begin_at(${JSON.stringify(album_queue(which))}, 0)`),
		)
		if (await is_attached(queue_hand)) {
			await open_cast(queue_hand)
			await open_more(queue_hand)
			await queue_hand.eval(`document.querySelector("[data-cast-detach]")?.click()`)
			await wait_for(
				queue_hand,
				`!!document.querySelector("[data-cast-detached]")`,
				"the card detached",
				15000,
			)
		}
		await foreground(page)
	}

	/** The §7.12 hand: on a record's own surface (the page `present_from` walks). */
	async function ensure_surface_hand() {
		if (surface_hand) return surface_hand
		surface_hand = await open_page(ctx.browser)
		await surface_hand.set_viewport({ width: 1200, height: 800, touch: true })
		await be(surface_hand, { device: `hahad-${size.width > 1700 ? "dibup" : "dibok"}-${size.width}` })
		await surface_hand.goto(`${base}/app`)
		await foreground(page)
		await wait_for(surface_hand, `!!document.querySelector("#island > *")`, "the hand's shell", 60000)
		return surface_hand
	}

	/** Home's own hand (the pill's page), attached so its panel is real. */
	async function ensure_pill_hand() {
		if (!pill_hand) {
			pill_hand = await open_page(ctx.browser)
			await pill_hand.set_viewport({ width: 1200, height: 800, touch: true })
			await be(pill_hand, { device: `hahad-${size.width > 1700 ? "pigop" : "pigok"}-${size.width}-pill` })
			await pill_hand.goto(`${base}/app`)
			await wait_for(pill_hand, `!!document.querySelector("#island > *")`, "home", 60000)
		}
		if (!(await is_attached(pill_hand))) {
			await pill_hand.eval(QUEUE(`queue.queue$.set(${THREE}); queue.begin_at(${THREE}, 0)`))
			await wait_for(pill_hand, `!!document.querySelector(".now")`, "the hand's own bar", 30000).catch(() => {})
			await foreground(page)
			await pick_screen(pill_hand, SCREEN)
			await wait_for(page, draws(THREE_ALBUM.tracks[0].id), "the bed", 60000).catch(() => {})
			await foreground(page)
		}
		return pill_hand
	}

	/** The §7.12 hand **attached** to this screen, over a playing bed: the ground
	 *  of every checkpoint whose own page carries a press. A fresh hand is given a
	 *  record and the picker's own press (a `play`, a real bed), because a page
	 *  press on a detached hand has no screen to answer. */
	async function ensure_surface_attached() {
		await ensure_surface_hand()
		if (await is_attached(surface_hand)) return
		await hold(surface_hand, first)
		await pick_screen(surface_hand, SCREEN)
		await wait_for(page, draws(first.id), "the bed the §7.12 hand cast", 45000)
		await foreground(page)
	}

	/** The screen's home is a picture (`pin`), written through the picker's own
	 *  Pin press, and the cue's `from` kept for the authority cell. */
	async function ensure_pinned(picture = records.picture) {
		const drawn = () =>
			page.eval(
				`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); return !!i && (i.currentSrc || "").includes(${JSON.stringify(picture)}) })()`,
			)
		if (await drawn()) return
		await ensure_gear()
		await ensure_surface_hand()
		await surface_hand.goto(`${base}/app/kurji/k/${picture}`)
		await wait_for(
			surface_hand,
			`(${SUBJECT})?.record === ${JSON.stringify(picture)}`,
			"the picture's own press",
			60000,
		)
		// **a page with no screen yet**: its own press opens the card on the record,
		// and Pin is the question it could not answer (`docs/vidni.md` §7.13)
		await press_page(surface_hand)
		await wait_for(
			surface_hand,
			`!!document.querySelector('[data-cast-screen="${SCREEN}"]')`,
			"the picker's list of screens",
			20000,
		)
		const pinned = await surface_hand.eval(`(() => {
			const b = document.querySelector('[data-cast-screen="${SCREEN}"] [data-cast-pin]')
			if (!b) return "the screen's row has no Pin"
			b.click()
			return true
		})()`)
		if (pinned !== true) throw new Error(`the picker's row: ${pinned}`)
		await wait_for(page, `(() => {
			const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image')
			return !!i && (i.currentSrc || "").includes(${JSON.stringify(picture)})
		})()`, "the screen to draw its pin", 45000)
		await wait_for(page, `${OPACITY_OF("image")} === 1`, "the pin's picture to land", 10000)
		PIN_FROM = cue_row(surface_hand, SCREEN)?.from ?? null
		await foreground(page)
	}

	/** A note over a bed, its own page's press (`present_from`). */
	async function present_note_on({ index = 0 } = {}) {
		if (S.presented === NOTE_PATH) return
		await ensure_session(album, { index })
		await present_from(queue_hand, NOTE_PATH, "note")
		S.presented = NOTE_PATH
	}

	/** The rich note (`rendered`/`live`), presented from its own page. */
	async function present_rich_note() {
		if (S.presented === RICH_NOTE_PATH) return
		await ensure_surface_attached()
		await present_from(surface_hand, RICH_NOTE_PATH, "note")
		S.presented = RICH_NOTE_PATH
	}

	/** The §7.12 hand attached to this screen (a page's own press). */
	async function present_note_on_surface() {
		await ensure_surface_attached()
	}

	/** The background group's ground: a three-track session cast to this screen
	 *  from a hand nobody is looking at (left on `to`'s item). */
	async function bg_scenario({ to = 0 } = {}) {
		const place = `${to + 1} of 3`
		if (
			bg_hand &&
			(await bg_hand.eval(`(${CAST_STRIP})?.place === ${JSON.stringify(place)}`).catch(() => false)) &&
			(await page.eval(
				`document.body.hasAttribute("data-vidni") && document.querySelector("[data-sound]")?.paused === false`,
			).catch(() => false))
		)
			return
		await be(page, { device: SCREEN, screen: true })
		await page.goto(`${base}/app`)
		await wait_for(page, `!!document.querySelector(".vidni")`, "the tab back as a screen", 30000)
		await foreground(page)
		if (!bg_hand) {
			bg_hand = await open_page(ctx.browser)
			await bg_hand.set_viewport({ width: 1200, height: 800, touch: true })
			await be(bg_hand, { device: `hahad-${size.width > 1700 ? "bagop" : "bagok"}-${size.width}-bg` })
			await bg_hand.goto(`${base}/app/rilti`)
			await foreground(page)
			await wait_for(bg_hand, `!!document.querySelector(".tabs .lens")`, "rilti's tabs", 60000)
		}
		await bg_hand.eval(QUEUE(`queue.queue$.set(${THREE}); queue.begin_at(${THREE}, 0)`))
		await wait_for(bg_hand, `!!document.querySelector(".now")`, "the hand's own bar", 30000)
		await foreground(page)
		await pick_screen(bg_hand, SCREEN)
		try {
			await wait_for(
				page,
				`(() => { const v = document.querySelector("[data-sound]"); return !!v && !!v.currentSrc && v.currentSrc.includes(${JSON.stringify(THREE_ALBUM.tracks[0].id)}) })()`,
				"the screen playing the session's first item",
				60000,
			)
			await wait_for(bg_hand, `(${CAST_STRIP})?.place === "1 of 3"`, "the strip's 1 of 3", 30000)
		} catch (e) {
			throw new Error(`${e.message}\n${await where(page, bg_hand)}`)
		}
		if (to > 0) {
			await bg_hand.eval(`document.querySelector("[data-cast-skip]")?.click()`)
			await wait_for(bg_hand, `(${CAST_STRIP})?.place === ${JSON.stringify(place)}`, `the strip's ${place}`, 20000)
		}
		await foreground(page)
	}


	// ── idle: black, the machine's gear, nothing else ──────────────────
	unit("idle", async () => {}, async () => {
	const idle = await page.eval(`(() => {
		const svg = document.querySelector(".vidni svg.gear")
		const path = svg && svg.querySelector("path")
		const d = (path && path.getAttribute("d")) || ""
		const r = path && path.getBoundingClientRect()
		// **the ink is a line, not a disc** (2026-11-21): a fill and a stroke are
		// two different drawings, and the computed style is where the difference
		// is declared — the pixels below are where it is *seen*.
		const ink = path ? getComputedStyle(path) : null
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
			// the svg's own box: rotation cannot change a declared size, and this is
			// the box the ring has to arrive in (§7.3)
			svg: svg
				? { w: parseFloat(getComputedStyle(svg).width), h: parseFloat(getComputedStyle(svg).height) }
				: null,
			ink: ink
				? { fill: ink.fill, stroke: ink.stroke, width: parseFloat(ink.strokeWidth) || 0 }
				: null,
			turn: svg ? getComputedStyle(svg).transform : "",
			viewport: { w: innerWidth, h: innerHeight },
			stage_bg: css(stage),
			body_bg: css(document.body),
			light: light(css(stage)),
			body_light: light(css(document.body)),
			oklch: /oklch|oklab/.test(css(stage)),
			controls: document.querySelectorAll("#chrome a[href], #chrome button, #chrome [role=button]").length,
		}
	})()`)
	S.gear_path = idle.box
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
	// **the stroke is ink too**: the path's bounding box is its *geometry*, and an
	// outline reaches half a stroke past it — so the box the room is judged
	// outside of wears that margin, and a bright pixel beyond it is something
	// else in the room (there is nothing else in this room).
	const stroke_px = (idle.ink?.width ?? 0) * ((idle.svg?.w ?? 0) / TEETH_UNITS)
	const pad = Math.ceil(stroke_px / 2) + 1
	const idle_px = pixels(
		await page.screenshot(),
		idle.box && {
			x: Math.floor(idle.box.cx - idle.box.w / 2) - pad,
			y: Math.floor(idle.box.cy - idle.box.h / 2) - pad,
			right: Math.ceil(idle.box.cx + idle.box.w / 2) + pad,
			bottom: Math.ceil(idle.box.cy + idle.box.h / 2) + pad,
		},
	)
	// **The gear is an outline** (2026-11-21 — the owner: "it's supposed to be an
	// outline not a filled white gear btw"). Its pixels are measured here, for the
	// evidence and the assertions below: the middle of its own box (a filled gear
	// is the room's ink there, ~247), the bright fraction of the box (a stroke is
	// a few per cent; a disc is about half), and the transform twice — still under
	// reduce, which is where the lane opens.
	const core = Math.max(8, Math.round((idle.box?.w ?? 40) * 0.04))
	const core_px = idle.box
		? pixels(
				await page.screenshot({
					x: Math.round(idle.box.cx - core / 2),
					y: Math.round(idle.box.cy - core / 2),
					width: core,
					height: core,
				}),
			)
		: null
	const ink_px = idle.box
		? pixels(
				await page.screenshot({
					x: Math.floor(idle.box.cx - idle.box.w / 2),
					y: Math.floor(idle.box.cy - idle.box.h / 2),
					width: Math.ceil(idle.box.w),
					height: Math.ceil(idle.box.h),
				}),
			)
		: null
	/** the stroke's weight in screen px: the path's units through the box's scale */
	const ink_px_wide = stroke_px
	const still_a = await page.eval(`getComputedStyle(document.querySelector(".vidni svg.gear")).transform`)
	await sleep(700)
	const still_b = await page.eval(`getComputedStyle(document.querySelector(".vidni svg.gear")).transform`)
	evidence(`idle-${size.name}`, {
		background: idle.stage_bg,
		lightness: idle.light,
		gear_chars: idle.d,
		centre: idle.box && { x: +idle.box.cx.toFixed(1), y: +idle.box.cy.toFixed(1) },
		box: idle.box && { w: +idle.box.w.toFixed(1), h: +idle.box.h.toFixed(1) },
		svg: idle.svg,
		ink: idle.ink && { ...idle.ink, px: +ink_px_wide.toFixed(2) },
		hollow_mean: core_px && +core_px.mean.toFixed(2),
		ink_pct: ink_px && +(ink_px.bright * 100).toFixed(2),
		still_under_reduce: still_a === still_b,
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
			`of ${idle.viewport.w}x${idle.viewport.h}, outline ${idle.ink?.width} of the path's units ` +
			`(${ink_px_wide.toFixed(1)}px) with fill "${idle.ink?.fill}", hollow mean ` +
			`${core_px?.mean.toFixed(1)}, ink ${((ink_px?.bright ?? 0) * 100).toFixed(2)}% of its box, ` +
			`controls ${idle.controls}, bright ${(idle_px.bright * 100).toFixed(2)}%, ` +
			`mean ${idle_px.mean.toFixed(1)}, corners ${idle_px.corner.toFixed(1)}, ` +
			`bright outside the gear ${idle_px.bright_outside}, still ${still_a === still_b}`,
	)
	add(
		"idle_is_not_blank",
		idle_px.bright > 0.002 && idle_px.mean > 0.01,
		`bright ${(idle_px.bright * 100).toFixed(2)}% of ${idle_px.width}x${idle_px.height}, mean ${idle_px.mean.toFixed(1)}`,
	)
	add(
		"outside_the_gear_is_black",
		idle_px.corner < 40 && idle_px.bright_outside === 0,
		`the corners average ${idle_px.corner.toFixed(1)} (the darkroom's black); ` +
			`${idle_px.bright_outside} bright pixels outside the gear's box`,
	)
	// **The gear is an outline** (2026-11-21 — the owner: "it's supposed to be an
	// outline not a filled white gear btw"). Two facts, one declared and one
	// seen: the path's computed `fill` is `none` with a stroke of the room's ink,
	// and in the shot the middle of the gear is black while its ink is a *line*
	// near the rim — the bright fraction inside the gear's own box is a stroke's
	// (a few per cent), where a filled gear's is about half of it.
	add(
		"the_gear_is_stroked_not_filled",
		!!idle.ink && idle.ink.fill === "none" && idle.ink.width > 0 && !/none/.test(idle.ink.stroke),
		`the path's fill is "${idle.ink?.fill}" with a stroke of "${idle.ink?.stroke}" ` +
			`${idle.ink?.width} of the drawing's own units (${ink_px_wide.toFixed(1)}px on this room's ` +
			`${idle.svg?.w?.toFixed(0)}px gear)`,
	)
	add(
		"the_gear_centre_is_hollow",
		!!core_px && core_px.mean < 12,
		`the ${core}x${core}px middle of the gear averages ${core_px?.mean.toFixed(1)} ` +
			`(a filled gear is ~247 there: the room's ink)`,
	)
	add(
		"the_gears_ink_is_a_ring_not_a_disc",
		!!ink_px && ink_px.bright > 0.005 && ink_px.bright < 0.15,
		`${((ink_px?.bright ?? 0) * 100).toFixed(2)}% of the gear's own box is bright ink — ` +
			`a line around the rim, where a filled gear's disc is ~78%`,
	)
	// **and motion is only on when the lane allowed it**: `cdp.mjs` opens every
	// flow with `reduce`, but a later checkpoint switches it off and the *second*
	// size inherits that — so the read is the media query's own answer, not an
	// assumption. Under reduce: the same transform twice; with motion allowed: two
	// different ones. (That it *turns* when allowed is asserted again by `morph`,
	// where the switch is deliberate.)
	const still = await page.eval(`matchMedia("(prefers-reduced-motion: reduce)").matches`)
	add(
		"the_gear_moves_only_when_motion_is_allowed",
		still ? still_a === still_b : still_a !== still_b,
		`reduce ${still}: the gear's transform was ${still_a === still_b ? "the same" : "different"} ` +
			`700 ms apart (${still_a})`,
	)

	})

	// ── a hand, and its picker ────────────────────────────────────────
	unit("hand", async () => {}, async () => {
	// The hand is a page of its own: the shell's cast button, the screens that
	// echoed its `stage` row, and the one sound it is holding. A real tap on a real
	// button is the first cast of the run; every later change is a row.
	hand = await open_page(ctx.browser)
	await hand.set_viewport({ width: 1200, height: 800, touch: true })
	await be(hand, { device: HAND })
	await hand.goto(`${base}/app`)
	await foreground(page)
	})

	unit("hand-hold", ensure_hand_page, async () => {
	await hold(hand, { id: records.first, title: "the first" })
	await wait_for(hand, `!!document.querySelector("#island > *")`, "the hand's shell")
	})

	unit("hand-pick", ensure_hand_holding, async () => {
	// **A field on the family page is pressable** (§7.9, §7.13): the six-character
	// field a television cannot fill for itself has no home in the cast card any
	// more — it lives beside the invite link, and the cell is the pointer's own
	// road into it: a press at the field's centre, then characters.
	await hand.goto(`${base}/app/auth/fed`)
	await wait_for(hand, `!!document.querySelector("[data-fed-pair-input]")`, "the family page's pair field", 60000)
	const pair_hit = await pointer_field(hand, "[data-fed-pair-input]", "ZANOKU", "pair")
	await crop(hand, "[data-fed-pair-input]", "pair-field", size, ctx)
	evidence(`pair-field-${size.name}`, pair_hit)
	console.log(
		`[pixels]   vidni pair-field ${size.name}: the pointer finds ${pair_hit.at}, ` +
			`${pair_hit.focused ? "the field takes the focus" : "NO FOCUS"}, it says "${pair_hit.typed}"`,
	)
	// …and the hand comes back to its shell and picks the screen it will cast to
	// for the rest of the walk: the sound slot is the card's door (§7.13).
	await hand.goto(`${base}/app`)
	await wait_for(hand, `!!document.querySelector("#island > *")`, "home's strips", 60000)
	// **A reload is a page-session loss** (§7.2): the record the hand was holding
	// went with the page it was holding it on, and a hand holding nothing has no
	// sound slot — which is the card's only door on a page that is not a record
	// (§7.13). So the record the walk casts is bound again through the same store
	// door `hand-hold` used, instead of pressing the corner and finding no door.
	await hold(hand, { id: records.first, title: "the first" })
	await foreground(page)
	await pick_screen(hand, SCREEN)
	await wait_for(page, draws(records.first), "the screen playing the hand's first record", 45000)

	})

	// ── sound: the ring over the blurred, tinted cover ──────────────────
	unit("sound", ensure_hand, async () => {
	// **The room has landed before it is measured.** The cross-fade is the house's
	// 2 s and the *second* size's page opens with motion allowed (`cdp.mjs` opens
	// the first with reduce, and a later checkpoint switches it off and never back),
	// so a checkpoint that measured the instant the cue landed would measure a
	// half-drawn room — the gear still up and the cover at 40%. The `morph`
	// checkpoint is the one that *looks* at the middle; this one waits for the end.
	await wait_for(
		page,
		`(() => {
			const g = document.querySelector(".vidni svg.gear")
			const t = document.querySelector(".vidni .transport")
			return !!g && Number(getComputedStyle(g).opacity) === 0 &&
				!!t && Number(getComputedStyle(t).opacity) === 1
		})()`,
		"the gear's fade out to land",
		15000,
	)
	const sound = await page.eval(`(() => {
		const top = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
		const cover = top?.querySelector(".cover")
		// **the transport is the stage's since slice C** (§7.3): one strip whose
		// shape follows the channels — the cover's full controls, the bed's
		// hairline under a note, or the video's own
		const transport = document.querySelector(".vidni .transport")
		const buttons = [...(transport?.querySelectorAll("button") ?? [])]
		const vp = { w: innerWidth, h: innerHeight }
		const box = (el) => {
			const r = el.getBoundingClientRect()
			return { x: r.x, y: r.y, w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 }
		}
		const at = document.elementFromPoint(vp.w / 2, vp.h / 2)
		// **the ring** (§7.3): the bed's own transport is Waveform's dial in the
		// gear's own box, and the three controls sit in its hollow
		const dial = document.querySelector(".vidni .transport .dial")
		// **the gear's box is read with its turn taken off**: a rotated element's
		// bounding box is its rotated extent, and what the ring has to match is the
		// box the gear *is*, not the square its rotation sweeps
		const gear = document.querySelector(".vidni svg.gear")
		let gear_box = null
		if (gear) {
			const was = gear.style.transform
			gear.style.transform = "none"
			const r = gear.getBoundingClientRect()
			gear_box = { w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 }
			gear.style.transform = was
		}
		const strip = document.querySelector(".vidni .transport")
		return {
			mode: top?.dataset.vidniMode ?? "",
			cover: cover && { src: cover.currentSrc, natural: cover.naturalWidth, filter: getComputedStyle(cover).filter, ...box(cover) },
			transport: transport && box(transport),
			gap: strip ? getComputedStyle(strip).columnGap : "",
			room_dial: strip ? getComputedStyle(strip).getPropertyValue("--room-dial") : "",
			ring: transport?.dataset.vidniTransport ?? "none",
			dial: dial ? { ...box(dial), state: dial.dataset.vidniRing } : null,
			gear: gear_box,
			scrim: (() => {
				const s = document.querySelector(".vidni .layer .scrim")
				return s ? Number(getComputedStyle(s).opacity) : null
			})(),
			buttons: buttons.map(box),
			go: transport?.querySelector(".go") ? box(transport.querySelector(".go")) : null,
			// the cover comes before the transport in the layer, and the thing at
			// the room's own centre is a control, not the picture
			behind:
				!!cover &&
				!!transport &&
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
	// **The bed's own transport is the ring** (§7.3, the owner's ask): the
	// family's own dial (`@comps/Waveform`'s `pose="ring"`) in the gear's own box —
	// so idle → playing is a cross-fade *in place* — with the room's three
	// controls in its hollow. One transport, never two: the `full` strip is gone.
	add(
		"the_beds_transport_is_the_ring",
		sound.ring === "full" && !!sound.dial && sound.dial.state === "up",
		`transport "${sound.ring}", the dial ${sound.dial ? `is up (${sound.dial.state})` : "is absent"}`,
	)
	const sized =
		!!sound.dial &&
		!!sound.gear &&
		Math.abs(sound.dial.w - sound.gear.w) <= 1 &&
		Math.abs(sound.dial.h - sound.gear.h) <= 1
	const concentric =
		!!sound.dial &&
		!!sound.gear &&
		Math.abs(sound.dial.cx - sound.viewport.w / 2) <= 3 &&
		Math.abs(sound.dial.cy - sound.viewport.h / 2) <= 3 &&
		Math.abs(sound.gear.cx - sound.viewport.w / 2) <= 3 &&
		Math.abs(sound.gear.cy - sound.viewport.h / 2) <= 3
	add(
		"the_ring_is_the_gears_own_size",
		sized && concentric,
		`the dial is ${sound.dial?.w.toFixed(1)}x${sound.dial?.h.toFixed(1)} at ` +
			`${sound.dial?.cx.toFixed(1)},${sound.dial?.cy.toFixed(1)} against the gear's ` +
			`${sound.gear?.w.toFixed(0)}x${sound.gear?.h.toFixed(0)} at ` +
			`${sound.gear?.cx.toFixed(1)},${sound.gear?.cy.toFixed(1)} of a ` +
			`${sound.viewport.w}x${sound.viewport.h} room`,
	)
	// …and the rim lands where the teeth were: the dial's own drawing is 196 units
	// across with the band's outer radius at 90 (`@comps/Waveform`), and the gear's
	// ink reached half its own box's width at rest (`idle.box`)
	const rim_r = (sound.dial?.w ?? 0) * (90 / 196)
	const teeth_w =
		S.gear_path?.w ??
		(await page.eval(`(() => { const p = document.querySelector(".vidni svg.gear path"); return p ? p.getBoundingClientRect().width : 0 })()`))
	const teeth_r = teeth_w / 2
	add(
		"the_ring_lands_where_the_teeth_were",
		rim_r > 0 && teeth_r > 0 && Math.abs(rim_r - teeth_r) / teeth_r <= 0.08,
		`the dial's rim is ${rim_r.toFixed(1)}px from the centre; the gear's ink reached ` +
			`${teeth_r.toFixed(1)}px (${(((rim_r - teeth_r) / Math.max(1, teeth_r)) * 100).toFixed(1)}% out)`,
	)
	// **The cover behind it is tinted, and the number is the scrim's own** (§7.3):
	// the same crop of the cover twice — once with the scrim suppressed (one inline
	// style, put straight back), once as the room draws it. A black `#000` at
	// opacity a multiplies a pixel by (1 - a), so a 50% scrim **halves the mean**;
	// that ratio, read off the two shots, is the assertion. The crop is a strip of
	// cover at the room's left, clear of the ring and of every control at both
	// sizes.
	const patch = {
		x: Math.round(size.width * 0.02),
		y: Math.round(size.height * 0.32),
		width: Math.max(8, Math.round(size.width * 0.12)),
		height: Math.max(8, Math.round(size.height * 0.3)),
	}
	const scrim_set = (opacity) =>
		page.eval(`(() => {
			const s = document.querySelector(".vidni .layer .scrim")
			if (!s) return null
			s.style.transition = "none"
			s.style.opacity = ${JSON.stringify(opacity)}
			return Number(getComputedStyle(s).opacity)
		})()`)
	const bare_scrim = await scrim_set("0")
	const bare_px = pixels(await page.screenshot(patch))
	const scrim_landed = await scrim_set("")
	const tinted_px = pixels(await page.screenshot(patch))
	await page.eval(`(() => {
		const s = document.querySelector(".vidni .layer .scrim")
		if (s) s.style.transition = ""
		return true
	})()`)
	const tint_ratio = tinted_px.mean / Math.max(0.01, bare_px.mean)
	add(
		"the_cover_is_tinted_behind_the_ring",
		scrim_landed === 0.5 &&
			bare_scrim === 0 &&
			tint_ratio > 0.46 &&
			tint_ratio < 0.54 &&
			!/brightness/.test(sound.cover?.filter ?? "none"),
		`the scrim is ${scrim_landed}: the same patch of cover averages ` +
			`${bare_px.mean.toFixed(1)} bare and ${tinted_px.mean.toFixed(1)} tinted ` +
			`(ratio ${tint_ratio.toFixed(3)}; a 50% black scrim halves it), and the cover's ` +
			`filter is "${sound.cover?.filter}" — a scrim, not a brightness filter`,
	)
	// **The buttons stay put** (§7.3): the ring may carry progress — its played arc
	// and head move with the clock — but a control that moves under a hand is the
	// bug this rule exists for. Two reads a second apart: the same three boxes, and
	// the same pixels in the middle button's own core (the dial's ink never enters
	// the hollow, so a change there would be the *button* moving or changing).
	const box_read = () =>
		page.eval(`(() => [...document.querySelectorAll(".vidni .transport button")].map((b) => {
			const r = b.getBoundingClientRect()
			return { x: r.x, y: r.y, w: r.width, h: r.height }
		}))()`)
	const go_crop = sound.go && {
		x: Math.round(sound.go.x + sound.go.w * 0.2),
		y: Math.round(sound.go.y + sound.go.h * 0.2),
		width: Math.max(4, Math.round(sound.go.w * 0.6)),
		height: Math.max(4, Math.round(sound.go.h * 0.6)),
	}
	const boxes_a = await box_read()
	const go_a = go_crop ? pixels(await page.screenshot(go_crop)) : null
	await sleep(1000)
	const boxes_b = await box_read()
	const go_b = go_crop ? pixels(await page.screenshot(go_crop)) : null
	const held_still =
		boxes_a.length === 3 &&
		boxes_a.every((b, i) =>
			["x", "y", "w", "h"].every((k) => Math.abs(b[k] - boxes_b[i][k]) < 0.5),
		)
	add(
		"the_buttons_do_not_move",
		held_still && !!go_a && !!go_b && Math.abs(go_a.mean - go_b.mean) < 1.5,
		`the three controls are at ${boxes_a.map((b) => `${b.x.toFixed(1)},${b.y.toFixed(1)}`).join(" ")} ` +
			`and, 1 s later, ${boxes_b.map((b) => `${b.x.toFixed(1)},${b.y.toFixed(1)}`).join(" ")}; ` +
			`the middle button's core averages ${go_a?.mean.toFixed(1)} → ${go_b?.mean.toFixed(1)}`,
	)
	await shoot("sound", size)

	// ── dpad: the room a remote can drive ─────────────────────────────────
	// **A television has no pointer** (`docs/vidni.md` §1), so every control the
	// stage draws has to be reachable with arrows and OK *and* has to show
	// focus: a ring nobody can see is a button nobody can press. The D-pad
	// reaches the page as arrow keys (`KEYCODE_DPAD_DOWN` → `ArrowDown`), and the
	// **row is walked with the vertical axis** since the horizontal arrows became
	// the timeline (§7.3, `skip-key`): one row's worth of motion, no behaviour
	// lost. Chromium moves focus on nothing by itself, spatial navigation being
	// off, so this is `Vidni.svelte::remote_key`'s walk — and the ring is read off
	// the computed style *after focusing*, because that is the only place a
	// stylesheet's promise can be checked.
	//
	// **This is structural proof, not a television's remote.** It says the row
	// is reachable and drawn; it cannot say that a real remote sends these keys,
	// that its OK arrives as `Enter`, or that 3px of white reads from a sofa —
	// those are §6's ledger and a device's answer.
	const dpad = await page.eval(`(() => {
		const strip = document.querySelector(".vidni .transport")
		const els = [...document.querySelectorAll(".vidni button, .vidni [tabindex], .vidni a[href]")]
		const rows = els.map((el) => {
			el.focus()
			const cs = getComputedStyle(el)
			return {
				label: (el.getAttribute("aria-label") || el.textContent || "").trim().slice(0, 24),
				tabIndex: el.tabIndex,
				disabled: el.disabled === true || el.getAttribute("aria-disabled") === "true",
				reached: document.activeElement === el,
				ring: el.matches(":focus-visible"),
				style: cs.outlineStyle,
				width: parseFloat(cs.outlineWidth) || 0,
				color: cs.outlineColor,
			}
		})
		// start from a known end so a key's move is unambiguous, and count real
		// clicks to prove OK reaches the control it is drawn on
		window.__dpad_clicks = 0
		document.addEventListener("click", () => window.__dpad_clicks++, true)
		const buttons = [...strip.querySelectorAll("button")]
		if (buttons.length) buttons[0].focus()
		return { rows, count: rows.length, buttons: buttons.length }
	})()`)
	// a real Tab first: the keyboard is the modality a remote is, and it is what
	// makes a `:focus-visible` honest. Then back to the row's first control, so
	// what the arrows do below is a known start.
	await page.key("Tab", { keyCode: 9 })
	await page.eval(`document.querySelectorAll(".vidni .transport button")[0].focus()`)
	const walk_focus = async (key, keyCode) => {
		await page.key(key, { keyCode })
		return page.eval(`(() => {
			const buttons = [...document.querySelectorAll(".vidni .transport button")]
			return { at: buttons.indexOf(document.activeElement), count: buttons.length }
		})()`)
	}
	// one full lap from the first control: ↓ ↓ ↓ wraps to it, ↑ wraps back
	const downs = [
		await walk_focus("ArrowDown", 40),
		await walk_focus("ArrowDown", 40),
		await walk_focus("ArrowDown", 40),
	]
	const left = await walk_focus("ArrowUp", 38)
	// **and OK**: a real Enter on whatever is focused — the type a device sends a
	// remote's centre button as (`\r` text; a raw keydown activates nothing)
	await page.cmd("Input.dispatchKeyEvent", {
		type: "keyDown",
		key: "Enter",
		code: "Enter",
		windowsVirtualKeyCode: 13,
		nativeVirtualKeyCode: 13,
		text: "\r",
	})
	await page.cmd("Input.dispatchKeyEvent", {
		type: "keyUp",
		key: "Enter",
		code: "Enter",
		windowsVirtualKeyCode: 13,
		nativeVirtualKeyCode: 13,
	})
	const clicks = await page.eval(`window.__dpad_clicks`)
	add(
		"every_control_is_focusable",
		dpad.count > 0 && dpad.rows.every((r) => r.reached && r.tabIndex >= 0 && !r.disabled),
		`${dpad.count} interactive elements under the stage: ` +
			dpad.rows.map((r) => `"${r.label}" tabIndex ${r.tabIndex}${r.disabled ? " DISABLED" : ""}`).join(", "),
	)
	// ours, not the engine's hairline: a `1px auto` outline is what a page gets
	// for free and what nobody can see from across a room
	add(
		"every_control_shows_focus",
		dpad.count > 0 && dpad.rows.every((r) => r.ring && r.width >= 2 && r.style === "solid"),
		`after focusing: ` +
			dpad.rows
				.map((r) => `"${r.label}" ${r.style} ${r.width}px ${r.color} (focus-visible ${r.ring})`)
				.join(", "),
	)
	// the ring is painted, not only declared: the pixels beside a control's own
	// box are brighter with the ring than with none
	await page.eval(`document.querySelectorAll(".vidni .transport button")[1].focus()`)
	await page.settle()
	const ring_box = dpad.buttons
		? await page.eval(`(() => {
			const b = document.querySelectorAll(".vidni .transport button")[1].getBoundingClientRect()
			return { x: b.x, y: b.y, w: b.width, h: b.height }
		})()`)
		: null
	const ring_px = ring_box
		? pixels(await page.screenshot(), {
				x: Math.round(ring_box.x - 8),
				y: Math.round(ring_box.y + ring_box.h / 2 - 2),
				right: Math.round(ring_box.x - 2),
				bottom: Math.round(ring_box.y + ring_box.h / 2 + 2),
			})
		: null
	add(
		"the_focus_ring_is_painted",
		!!ring_px && ring_px.bright > 0,
		ring_px
			? `the 6x4px strip just left of the focused control is ${(ring_px.bright * 100).toFixed(2)}% bright (mean ${ring_px.mean.toFixed(1)})`
			: "no control to measure",
	)
	const lap = [...downs, left].map((r) => r.at).join("→")
	add(
		"arrows_move_the_focus",
		dpad.buttons === 3 &&
			downs[0].at === 1 &&
			downs[1].at === 2 &&
			downs[2].at === 0 &&
			left.at === 2,
		`from control 0: ↓ ↓ ↓ ↑ landed on ${lap} of ${dpad.buttons} (want 1→2→0→2)`,
	)
	add(
		"ok_reaches_the_control",
		clicks >= 1,
		`a real Enter on the focused control raised ${clicks} click(s)`,
	)
	evidence(`dpad-${size.name}`, {
		controls: dpad.count,
		rows: dpad.rows.map((r) => ({
			label: r.label,
			tabIndex: r.tabIndex,
			disabled: r.disabled,
			outline: `${r.style} ${r.width}px`,
			focus_visible: r.ring,
		})),
		lap: [...downs, left].map((r) => r.at),
		clicks,
		ring_bright_pct: ring_px ? +(ring_px.bright * 100).toFixed(2) : null,
	})
	console.log(
		`[pixels]   vidni dpad ${size.name}: ${dpad.count} controls, outlines ` +
			dpad.rows.map((r) => `${r.style} ${r.width}px`).join(" / ") +
			`, arrows ${lap}, Enter ${clicks} click(s), ring ${ring_px ? `${(ring_px.bright * 100).toFixed(2)}%` : "-"}`,
	)
	await shoot("dpad", size)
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
		transport: sound.ring,
		dial: sound.dial && {
			w: +sound.dial.w.toFixed(1),
			h: +sound.dial.h.toFixed(1),
			cx: +sound.dial.cx.toFixed(1),
			cy: +sound.dial.cy.toFixed(1),
			state: sound.dial.state,
		},
		gear: sound.gear && { w: +sound.gear.w.toFixed(1), h: +sound.gear.h.toFixed(1) },
		rim: { dial: +rim_r.toFixed(1), teeth: +teeth_r.toFixed(1) },
		tint: {
			scrim: scrim_landed,
			bare: +bare_px.mean.toFixed(2),
			tinted: +tinted_px.mean.toFixed(2),
			ratio: +tint_ratio.toFixed(3),
		},
		still: { boxes: boxes_b.length, moved: !held_still, go: [go_a?.mean, go_b?.mean] },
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
			`'${cover_mime}', filter ${sound.cover?.filter}, tint ${tint_ratio.toFixed(3)} ` +
			`(${bare_px.mean.toFixed(1)} → ${tinted_px.mean.toFixed(1)} at scrim ${scrim_landed}); ` +
			`the ring in ${sound.dial?.w.toFixed(0)}x${sound.dial?.h.toFixed(0)} at ` +
			`${sound.dial?.cx.toFixed(1)},${sound.dial?.cy.toFixed(1)} (gear ${sound.gear?.w.toFixed(0)}), ` +
			`rim ${rim_r.toFixed(1)} vs teeth ${teeth_r.toFixed(1)}; ` +
			`${sound.buttons.length} controls at ${sound.buttons.map((b) => b.cx.toFixed(0)).join("/")} ` +
			`(middle ${sound.go?.cx.toFixed(1)}) of ${sound.viewport.w}`,
	)

	})

	// ── the morph: the gear into the ring, and back ────────────────────
	// **The owner's own words** (2026-11-21): "couldn't we just smoothly transition
	// the rotating white gear ... to the audio player in circle mode? and transition
	// smoothly back when stopped playing". One 2 s cross-fade **in place** — the
	// same centre, the same diameter — the gear's silhouette going out as the ring
	// comes up.
	//
	// **The arithmetic of a cross-fade**: both ends run the house's one duration
	// (`--vidni-fade`, 2 s) on the same `ease-in-out` clock from the same instant,
	// so at any moment in between `opacity(gear) + opacity(ring) ≈ 1`. That sum,
	// read off the computed styles at the two mid shots, is the assertion: it is
	// *one* cross-fade, not two animations that happen to overlap. The shots'
	// means are reported beside it and must sit between the two landed ends'.
	unit("morph", ensure_hand, async () => {
	// motion is the lane's deliberate exception (`cdp.mjs` opens with reduce), and a
	// fade wanted must be switched back — exactly as the `fade` checkpoint does
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "no-preference" }],
	})
	await sleep(300)
	const MORPH = `(() => {
		const op = (sel) => { const el = document.querySelector(sel); return el ? Number(getComputedStyle(el).opacity) : null }
		const box = (sel) => { const el = document.querySelector(sel); if (!el) return null; const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, cx: r.x + r.width / 2, cy: r.y + r.height / 2 } }
		return {
			gear: op(".vidni svg.gear"),
			ring: op(".vidni .transport.ring"),
			dial: op(".vidni .transport .dial"),
			bed: op('.vidni .layer[data-vidni-channel="bed"]'),
			gear_box: box(".vidni svg.gear"),
			dial_box: box(".vidni .transport .dial"),
			layers: document.querySelectorAll(".vidni .layer").length,
			live: document.querySelectorAll('.vidni .layer:not([data-vidni-layer="leaving"])').length,
		}
	})()`
	// **the gear turns while motion is allowed** — the other half of the `idle`
	// checkpoint's stillness under reduce: the same computed transform, twice,
	// 700 ms apart
	const turn_a = await page.eval(`getComputedStyle(document.querySelector(".vidni svg.gear")).transform`)
	await sleep(700)
	const turn_b = await page.eval(`getComputedStyle(document.querySelector(".vidni svg.gear")).transform`)
	add(
		"the_gear_turns_when_motion_is_allowed",
		turn_a !== turn_b,
		`the gear's transform went ${turn_a} → ${turn_b} in 700 ms`,
	)
	// — the ring as it landed (the `sound` checkpoint stood on it)
	const morph_landed = await page.eval(MORPH)
	await shoot("morph-ring", size)
	const morph_ring_px = pixels(await page.screenshot())
	// — **the return**: the hand's own Stop empties the bed (§2)
	await stop_this(hand)
	await wait_for(
		page,
		`document.querySelector(".vidni svg.gear")?.dataset.vidniGear === "up"`,
		"the gear coming back",
		20000,
	)
	await sleep(900)
	const morph_back_mid = await page.eval(MORPH)
	await shoot("morph-return-mid", size)
	await sleep(1600)
	const morph_back = await page.eval(MORPH)
	await shoot("morph-idle", size)
	const morph_gear_px = pixels(await page.screenshot())
	// — and out again: the hand holds its record and picks the same screen
	await foreground(page)
	await hold(hand, { id: records.first, title: "the first" })
	await pick_screen(hand, SCREEN)
	await wait_for(
		page,
		`!!document.querySelector('.vidni .layer[data-vidni-channel="bed"]:not([data-vidni-layer="leaving"])')`,
		"the bed arriving again",
		45000,
	)
	await sleep(900)
	const morph_mid = await page.eval(MORPH)
	await shoot("morph-mid", size)
	const morph_mid_px = pixels(await page.screenshot())
	await sleep(1700)
	const morph_in = await page.eval(MORPH)
	await shoot("morph-playing", size)
	const morph_play_px = pixels(await page.screenshot())
	// back to the lane's own state, so every checkpoint after this is the one it was
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "reduce" }],
	})
	// one cross-fade: the two opacities are two halves of one whole. **The ring's
	// opacity is the transport's** — the dial has no opacity of its own (it is a
	// child of `.transport.ring`), so what is read here is the strip's.
	const one_fade = (at) =>
		at.gear !== null && at.ring !== null && Math.abs(at.gear + at.ring - 1) <= 0.15
	const halves = (at) =>
		one_fade(at) &&
		at.gear > 0.15 &&
		at.gear < 0.85 &&
		at.bed !== null &&
		at.bed > 0 &&
		at.bed < 1
	add(
		"the_ring_grows_out_of_the_gear",
		halves(morph_mid) && morph_mid.bed > 0 && morph_mid.bed < 1,
		`~1 s into the cast: gear ${morph_mid.gear}, ring ${morph_mid.ring} (sum ${(morph_mid.gear + morph_mid.ring).toFixed(2)}), ` +
			`the bed's cover ${morph_mid.bed} — both shapes half drawn, on one clock`,
	)
	add(
		"the_morph_lands_on_the_ring_alone",
		morph_in.gear === 0 && morph_in.ring === 1 && morph_in.live === 1,
		`at 2.6 s: gear ${morph_in.gear}, ring ${morph_in.ring}, ${morph_in.live} live layer(s) — the bed`,
	)
	add(
		"the_gear_comes_back_when_the_bed_stops",
		halves(morph_back_mid) && morph_back_mid.bed > 0 && morph_back_mid.bed < 1,
		`~1 s after the Stop: gear ${morph_back_mid.gear}, ring ${morph_back_mid.ring} ` +
			`(sum ${(morph_back_mid.gear + morph_back_mid.ring).toFixed(2)}), the cover ${morph_back_mid.bed}`,
	)
	add(
		"the_room_is_the_gear_alone",
		morph_back.layers === 0 && morph_back.gear === 1 && morph_back.ring === null && morph_back.dial === null,
		`after the fade: ${morph_back.layers} layer(s), gear ${morph_back.gear}, ` +
			`the ring ${morph_back.ring === null ? "unmounted" : morph_back.ring}`,
	)
	add(
		"the_morph_is_one_shape_in_the_middle",
		morph_mid_px.mean > Math.min(morph_ring_px.mean, morph_gear_px.mean) &&
			morph_mid_px.mean < Math.max(morph_ring_px.mean, morph_gear_px.mean),
		`the shot's mean ~1 s in is ${morph_mid_px.mean.toFixed(1)}, between the ring landed ` +
			`${morph_ring_px.mean.toFixed(1)} and the gear alone ${morph_gear_px.mean.toFixed(1)}`,
	)
	evidence(`morph-${size.name}`, {
		turn: { a: turn_a, b: turn_b },
		landed: { gear: morph_landed.gear, ring: morph_landed.ring, dial: morph_landed.dial, bed: morph_landed.bed },
		morph_back_mid: { gear: morph_back_mid.gear, ring: morph_back_mid.ring, bed: morph_back_mid.bed },
		back: { gear: morph_back.gear, ring: morph_back.ring, layers: morph_back.layers },
		mid: { gear: morph_mid.gear, ring: morph_mid.ring, dial: morph_mid.dial, bed: morph_mid.bed },
		morph_in: { gear: morph_in.gear, ring: morph_in.ring, live: morph_in.live },
		means: {
			ring: +morph_ring_px.mean.toFixed(2),
			gear: +morph_gear_px.mean.toFixed(2),
			out_mid: +morph_mid_px.mean.toFixed(2),
			playing: +morph_play_px.mean.toFixed(2),
		},
		boxes: { gear: morph_in.gear_box, dial: morph_in.dial_box },
	})
	console.log(
		`[pixels]   vidni morph ${size.name}: gear→ring ${morph_mid.gear}+${morph_mid.ring}=${(morph_mid.gear + morph_mid.ring).toFixed(2)} ` +
			`~1 s in, landed ${morph_in.gear}/${morph_in.ring}; stop → ${morph_back_mid.gear}+${morph_back_mid.ring}=` +
			`${(morph_back_mid.gear + morph_back_mid.ring).toFixed(2)}, gear alone ${morph_back.gear} with ${morph_back.layers} layer(s); ` +
			`means ${morph_gear_px.mean.toFixed(1)} → ${morph_mid_px.mean.toFixed(1)} → ${morph_ring_px.mean.toFixed(1)}`,
	)

	})

	// ── §7.10's way out, while a sound plays ─────────────────────────
	// **A hold on the cover, not on a control** (`docs/vidni.md` §7.10): the
	// press lands in the bottom-left of the room, away from the transport, and
	// is held past the threshold. The sheet must come up **and the music must
	// keep playing**: a screen's only interruption of a room is not a pause.
	unit("pose-hold", ensure_hand, async () => {
	const held_before = await page.eval(ELEMENT)
	await hold_at(page, Math.round(size.width * 0.1), Math.round(size.height * 0.82))
	try {
		await wait_for(page, `!!document.querySelector("[data-vidni-sheet]")`, "the sheet never came up", 6000)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, hand)}`)
	}
	const hold_sheet = await page.eval(SHEET)
	const held_at = await page.eval(ELEMENT)
	await sleep(1500)
	const held_later = await page.eval(ELEMENT)
	add(
		"a_hold_on_the_cover_opens_one_sheet",
		hold_sheet.up && hold_sheet.role === "dialog" && hold_sheet.said === "This device is a screen" && hold_sheet.act === "Switch to hand",
		`the sheet says "${hold_sheet.said}" / "${hold_sheet.act}" (role ${hold_sheet.role})`,
	)
	add(
		"the_bed_kept_playing_under_the_sheet",
		!!held_at && !!held_later && held_at.paused === false && held_later.paused === false && held_later.time > held_at.time + 0.8,
		`the bed was at ${Number(held_at?.time).toFixed(2)} s when the sheet came up and ` +
			`${Number(held_later?.time).toFixed(2)} s 1.5 s later (paused ${held_at?.paused}/${held_later?.paused})`,
	)
	await shoot("pose-hold", size)
	await page.key("Escape")
	try {
		await wait_for(page, `!document.querySelector("[data-vidni-sheet]")`, "the sheet to close on Escape", 5000)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, hand)}`)
	}
	evidence(`pose-hold-${size.name}`, {
		sheet: { said: hold_sheet.said, act: hold_sheet.act, role: hold_sheet.role, close: hold_sheet.close, style: hold_sheet.style },
		screen: { viewport: { w: size.width, h: size.height }, press: { x: Math.round(size.width * 0.1), y: Math.round(size.height * 0.82) } },
		bed: { before: held_before?.time, sheet_up: held_at?.time, later: held_later?.time, paused: held_later?.paused },
	})
	console.log(
		`[pixels]   vidni pose-hold ${size.name}: the sheet says "${hold_sheet.said}" / "${hold_sheet.act}"; ` +
			`the bed ran ${Number(held_at?.time).toFixed(2)} → ${Number(held_later?.time).toFixed(2)} s under it`,
	)

	})

	// ── the echo: the hand reads the screen's own clock ───────────────
	unit("echo", ensure_hand, async () => {
	// **The owner's sore thumb** (`docs/vidni.md` §7.1, §7.7): while the screen
	// plays it echoes its `stage` every ~2 s with the element's *real* clock,
	// and the hand that cast draws it live. The clock's shape is `m:ss / m:ss`
	// — never a fixed number this walk wrote, never a dash — and it must
	// **move**: a strip that never changes is not a clock. That last wait is
	// the red proof's named failure (`docs/vidni.md` §6), so it says it.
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

	})

	// ── the fade: two ends and a middle, over cue changes ──────────────
	unit("fade", ensure_hand, async () => {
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
	// **Sampled at ~1.3 s, not at the exact half.** A 2 s crossfade has the
	// leaving layer fading to 0 and the arriving fading up over black, so at the
	// exact half the composite is *darker* than either end (0.5·new +
	// 0.25·old) — the mean is different from both ends but not between them.
	// A touch past the middle keeps every assertion honest: opacity strictly
	// inside (0, 1), and a mean between the two landed ends'.
	await sleep(1300)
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

	})

	// ── the cut: the same change under reduce is landed at 1 s ─────────
	unit("cut", () => ensure_hand(null), async () => {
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

	})

	// ── a note: line 1 the title, the body under it, no props block ────
	unit("note", ensure_hand, async () => {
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

	})

	// ── a video: the presentation's own element, full-bleed ──────────────
	unit("video", ensure_hand, async () => {
	await hold(hand, { id: records.clip, kind: "video", title: "the walk's clip" })
	await play_this(hand)
	await wait_for(
		page,
		`!!document.querySelector(".vidni .layer .picture video")`,
		"the presented video's element",
		30000,
	)
	await sleep(600)
	const video = await page.eval(`(() => {
		// **one element per channel since slice C** (§7.3): the presentation's
		// video, and the bed's own element — never one minted per cast
		const vids = [...document.querySelectorAll("video")]
		const v = document.querySelector(".vidni .layer .picture video")
		const bed = document.querySelector("[data-sound]")
		const top = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
		const r = v?.getBoundingClientRect()
		return {
			count: vids.length,
			presented: document.querySelectorAll(".vidni .layer .picture video").length,
			beds: document.querySelectorAll("[data-sound]").length,
			src: v?.currentSrc ?? "",
			paused: v ? v.paused : null,
			poster: v?.getAttribute("poster") ?? "",
			mode: top?.dataset.vidniMode ?? "",
			live: [...document.querySelectorAll('.vidni .layer:not([data-vidni-layer="leaving"])')].map((l) => l.dataset.vidniMode),
			bed: bed ? { src: bed.currentSrc, paused: bed.paused, time: bed.currentTime } : null,
			box: r && { w: r.width, h: r.height, x: r.x, y: r.y },
			viewport: { w: innerWidth, h: innerHeight },
			controls: document.querySelectorAll(".vidni .transport button").length,
			transport: document.querySelector(".vidni .transport")?.getAttribute("data-vidni-transport") ?? "",
			each: vids.map((e) => ({
				src: e.getAttribute("src") ?? "",
				cls: e.className,
				parent: e.parentElement ? e.parentElement.className || e.parentElement.tagName : "",
				marks: e.getAttributeNames().filter((n) => n.startsWith("data")).join(","),
			})),
		}
	})()`)
	const video_hit = (page.responses ?? []).find((r) => r.url === video.src)
	const video_mime = video_hit?.contentType || video_hit?.mimeType || ""
	add("a_video_is_shown", video.mode === "video", `the top layer is ${video.mode || "not there"}`)
	add(
		"one_element_per_channel",
		video.count === 2 && video.presented === 1 && video.beds === 1,
		`${video.count} <video> elements: ${video.presented} presentation, ${video.beds} bed — one per channel, never one per cast`,
	)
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
	// **the grown checkpoint** (§7.7 C): the bed is paused under it, and it is
	// resumed when the video ends — the music does not stop for a note, and a
	// video is the one thing that stops it
	add(
		"the_bed_is_paused_under_the_video",
		video.bed?.paused === true && video.transport === "video",
		`the bed's element is ${video.bed?.paused ? "paused" : "playing"} while the video's is ` +
			`${video.paused ? "paused" : "playing"} (transport "${video.transport}")`,
	)
	add(
		"the_video_is_alone_on_the_stage",
		video.live.join(",") === "video",
		`the live layers are [${video.live.join(" | ")}]`,
	)
	await shoot("video", size)
	await wait_for(
		page,
		`(() => { const v = document.querySelector("[data-sound]"); return !!v && v.paused === false })()`,
		"the bed to resume when the video ends",
		25000,
	)
	const after_clip = await page.eval(STAGE)
	add(
		"the_bed_resumes_when_the_video_ends",
		after_clip.bed?.paused === false && after_clip.mode === "sound",
		`after the clip the top layer is ${after_clip.mode} and the bed is ` +
			`${after_clip.bed?.paused ? "paused" : "playing"}`,
	)
	evidence(`video-${size.name}`, {
		src: video.src,
		bytes: video_mime,
		poster: video.poster,
		box: video.box,
		viewport: video.viewport,
		elements: { videos: video.count, presented: video.presented, bed: video.beds },
		each: video.each,
		bed_under: video.bed,
		transport: video.transport,
		live: video.live,
		after: { mode: after_clip.mode, bed: after_clip.bed },
	})
	console.log(
		`[pixels]   vidni video ${size.name}: ${video.count} elements (${video.presented} presented, ` +
			`${video.beds} bed) ${JSON.stringify(video.each)}, ${video_mime || "no response"}, ` +
			`${video.box?.w.toFixed(0)}x${video.box?.h.toFixed(0)}, poster ss=${/ss=1/.test(video.poster)}, ` +
			`bed ${video.bed?.paused ? "paused" : "playing"} → ${after_clip.bed?.paused ? "paused" : "playing"}`,
	)

	})

	// ── a second hand supersedes the first ────────────────────────────
	unit("superseded", ensure_hand, async () => {
	// The first hand is still holding the row it wrote (`claim`: "Playing on
	// …", and its three controls). The second hand casts a different record at
	// the same screen, through the same real button and picker.
	hand2 = await open_page(ctx.browser)
	await hand2.set_viewport({ width: 1200, height: 800, touch: true })
	await be(hand2, { device: mint_id().replace("_", "-") })
	await hand2.goto(`${base}/app`)
	await foreground(page)
	await hold(hand2, { id: records.second, title: "the second" })
	await wait_for(hand2, `!!document.querySelector("#island > *")`, "the second hand's shell")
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

	})

	// ── a hand addressed is refused by that hand ──────────────────────
	unit("refused", ensure_second_hand, async () => {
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

	})

	// ── B: the session follows the hand ──────────────────────────────
	// **The hand's queue is rilti's own** (`docs/vidni.md` §7.2): a real album
	// from the seeded corpus, tapped on the shelf's ▶ into the shell's queue,
	// then cast as a `load`. The screen plays item 1 of N, and every later
	// transport press below is a cue the screen obeys — the hand's own element
	// is paused by the cast.
	unit("session-cast", async () => {}, async () => {
	queue_hand = await open_page(ctx.browser)
	await queue_hand.set_viewport({ width: 1200, height: 800, touch: true })
	await be(queue_hand, { device: `hahad-${size.width > 1700 ? "fusop" : "fosop"}-${size.width}` })
	await queue_hand.goto(`${base}/app/rilti`)
	await foreground(page)
	await wait_for(queue_hand, `!!document.querySelector(".tabs .lens")`, "rilti's tabs")
	await play_album(queue_hand, ALBUM)
	await wait_for(queue_hand, `!!document.querySelector(".now")`, "the album on the hand's bar")
	await wait_for(
		queue_hand,
		`document.querySelector(".now")?.dataset.playing === "true"`,
		"the hand's own element to start the album",
	)
	})

	unit("session-pick", ensure_queue_hand, async () => {
	await pick_screen(queue_hand, SCREEN)
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && !!v.currentSrc && v.currentSrc.includes(${JSON.stringify(album.tracks[0].id)}) })()`,
			"the screen playing the session's first item",
			60000,
		)
	} catch (e) {
		const panel = await queue_hand.eval(`document.querySelector(".cast .picker")?.innerText ?? ""`)
		const strip = await queue_hand.eval(CAST_STRIP)
		const screen = await page.eval(
			`(() => { const v = document.querySelector("[data-sound]"); return v ? { src: v.currentSrc, paused: v.paused } : null })()`,
		)
		throw new Error(
			`${e.message}\n--- hand panel:\n${panel}\n--- strip: ${JSON.stringify(strip)}\n` +
				`--- screen element: ${JSON.stringify(screen)}`,
		)
	}
	await foreground(page)
	await wait_for(queue_hand, `(${CAST_STRIP})?.place === "1 of 2"`, "the strip's place", 30000)
	await wait_for(queue_hand, `(${CAST_STRIP})?.title === ${JSON.stringify(album.tracks[0].title)}`, "the strip's title")
	// **the echo is a row, and a row is a beat behind the screen's own element**
	// (§7.1): the row a `load` writes is written before the new bed has a clock,
	// so a strip read at that instant still says "paused 0:00 / 0:00". The walk
	// waits for the screen's playing row — the checkpoints below compare the
	// bar with the *strip*, and a bar one row behind its own strip is the row's
	// age, not the bar's mistake
	await wait_for(
		queue_hand,
		`(${CAST_STRIP})?.what === "playing" && !/\\/ 0:00$/.test((${CAST_STRIP})?.clock ?? "")`,
		"the screen's playing row on the strip",
		15000,
	)

	const both = await queue_hand.eval(CAST_AND_BAR)
	const cast_strip = both?.strip ?? null
	const screen_el = await page.eval(ELEMENT)
	const hand_el = await queue_hand.eval(ELEMENT)
	const bar = both?.bar ?? null
	add(
		"the_screen_plays_the_sessions_first_item",
		!!screen_el?.src && screen_el.src.includes(album.tracks[0].id),
		`the screen's element is ${screen_el?.src}`,
	)
	add(
		"the_strip_says_1_of_N",
		cast_strip?.place === "1 of 2",
		`the strip's place is "${cast_strip?.place}"`,
	)
	add(
		"the_strip_says_the_items_title",
		cast_strip?.title === album.tracks[0].title,
		`the strip's title is "${cast_strip?.title}" (want ${album.tracks[0].title})`,
	)
	add(
		"the_strip_names_the_session",
		!!cast_strip?.session && !!cast_strip?.index,
		`the strip's session "${cast_strip?.session}" is on item ${cast_strip?.index}`,
	)
	add("the_strip_has_a_clock", shape(cast_strip?.clock), `the clock reads "${cast_strip?.clock}"`)
	// the clock moves while the screen plays the session
	const cast_began = seconds_of(cast_strip?.clock) ?? 0
	await wait_for(
		queue_hand,
		`(() => { const m = /^(\\d+):(\\d{2}) \\/ (\\d+):(\\d{2})$/.exec((${CAST_STRIP})?.clock ?? ""); `+
			`return !!m && Number(m[1]) * 60 + Number(m[2]) > ${cast_began} })()`,
		"the session strip's clock did not move",
		15000,
	)
	const cast_strip2 = await queue_hand.eval(CAST_STRIP)
	add(
		"the_sessions_clock_moves",
		seconds_of(cast_strip2?.clock) > seconds_of(cast_strip?.clock),
		`the clock went "${cast_strip?.clock}" → "${cast_strip2?.clock}"`,
	)
	// **Casting moves the sound** (§7.2): the hand's own element is paused, and
	// its bar draws the screen's echo — playing, with the screen's clock.
	add(
		"casting_pauses_the_hands_own_element",
		hand_el?.paused === true,
		`the hand's element is ${hand_el?.paused ? "paused" : "still playing"} on ${hand_el?.src}`,
	)
	add(
		"the_hands_bar_is_the_screens_bar",
		bar?.remote === true && bar?.playing === "true" && bar?.place === "1 of 2",
		`the bar says ${bar?.playing} ${bar?.place} ("${bar?.title}") while the element is `+
			`${hand_el?.paused ? "paused" : "playing"}`,
	)
	add(
		"the_hands_bar_clock_is_the_echo",
		bar?.clock === cast_strip?.clock,
		`the bar reads "${bar?.clock}", the strip reads "${cast_strip?.clock}"`,
	)
	await foreground(page)
	await shoot("session", size)
	await foreground(queue_hand)
	await queue_hand.settle()
	if (cast_strip?.box) {
		const b = cast_strip.box
		const png = await queue_hand.screenshot({
			x: Math.max(0, Math.floor(b.x) - 6),
			y: Math.max(0, Math.floor(b.y) - 6),
			width: Math.ceil(b.w) + 12,
			height: Math.ceil(b.h) + 12,
		})
		writeFileSync(join(ctx.out, "vidni", `session-hand-${size.name}.png`), png)
	}
	// the screen stays the page being walked: its echoes and its media must not
	// be the background tab's
	await foreground(page)
	evidence(`session-${size.name}`, {
		screen: screen_el,
		hand: { paused: hand_el?.paused, src: hand_el?.src },
		strip: cast_strip,
		session: cast_strip?.session,
		echo_index: Number(cast_strip?.index ?? 0),
		bar,
	})
	console.log(
		`[pixels]   vidni session ${size.name}: screen ${screen_el?.src?.split("/").pop()} ` +
			`"${cast_strip?.place}" "${cast_strip?.title}" ${cast_strip?.clock} ` +
			`(hand element ${hand_el?.paused ? "paused" : "playing"}, bar ${bar?.playing} ${bar?.clock})`,
	)

	})

	// ── skip-key: **the room's own arrows are the timeline** (§7.3) ─────
	// The owner, 2026-11-25: *pressing right/left on the screen should skip a song
	// not just forward 10s or so. Doing what spotify does right always skips
	// forward, left goes to beginning of song except in first 10s in which case it
	// goes to the previous song.* Until this checkpoint the arrows were the focus
	// walk over the transport row, so right-then-OK was +10 s — the rule now lives
	// in `stage.js::left_of` (its own cell pins both ends of the ten seconds) and
	// the acts in `@stores/screens::skip`/`rewind`.
	//
	// **Read off the screen's own element, not the strip's echo**: the three keys
	// happen inside one echo beat, and the hand attached to the screen watches the
	// same echo — a position it did not ask for is a *drift* it corrects within
	// `DRIFT_MIN_MS` (§7.2). That correction is the hand's business and this
	// checkpoint's subject is the room's keys, so each leg reads the element the
	// room is actually playing. The index is the record in its `src`.
	unit("skip-key", () => ensure_session(album, { index: 0 }), async () => {
	const key_start = await queue_hand.eval(CAST_STRIP)
	const key_src = (el) => String(el?.src ?? "")
	const TEN_4 = album.tracks[1].id
	const TEN_1 = album.tracks[0].id
	// the strips are read once the row has been given a beat to follow: a key is
	// one write, and the echo behind it is 2 s (`STAGE_BEAT_MS`)
	const right_ok = await (async () => {
		await foreground(page)
		await page.key("ArrowRight", { keyCode: 39 })
		try {
			await wait_for(page, `(${ELEMENT})?.src?.includes(${JSON.stringify(TEN_4)})`, "the next item after the right arrow", 20000)
			return true
		} catch {
			return false
		}
	})()
	const right_el = await page.eval(ELEMENT)
	let right_strip = null
	try {
		await wait_for(queue_hand, `(${CAST_STRIP})?.place === "2 of 2"`, "the strip's second item", 20000)
		right_strip = await queue_hand.eval(CAST_STRIP)
	} catch {
		right_strip = await queue_hand.eval(CAST_STRIP).catch(() => null)
	}
	add(
		"the_right_arrow_takes_the_sessions_next_item",
		right_ok && key_src(right_el).includes(TEN_4) && right_strip?.place === "2 of 2",
		`after the right arrow the bed is ${key_src(right_el)?.split("/").pop()} and the strip says ` +
			`"${right_strip?.place}" (was "${key_start?.place}")`,
	)
	// **left, more than ten seconds in**: the song's own beginning, same item
	let at_ten = null
	let at_zero = null
	let prev_ok = false
	if (right_ok) {
		try {
			await wait_for(page, `(${ELEMENT})?.time > 10.2`, "ten seconds into the second item", 25000)
			at_ten = await page.eval(ELEMENT)
			await page.key("ArrowLeft", { keyCode: 37 })
			// read at once: the element is the room's clock, and the hand's correction
			// (a different subject) needs a 2 s echo before it can even be written
			at_zero = await page.eval(ELEMENT)
			// **a second left, inside the first ten seconds**: the item before this one
			await page.key("ArrowLeft", { keyCode: 37 })
			try {
				await wait_for(page, `(${ELEMENT})?.src?.includes(${JSON.stringify(TEN_1)})`, "the previous item after the second left", 20000)
				prev_ok = true
			} catch {
				prev_ok = false
			}
		} catch {
			at_ten = at_ten ?? (await page.eval(ELEMENT).catch(() => null))
		}
	}
	add(
		"the_left_arrow_goes_to_the_songs_beginning",
		!!at_zero && Number(at_zero.time) < 1 && key_src(at_zero) === key_src(at_ten),
		at_ten && at_zero
			? `left at ${Number(at_ten.time).toFixed(1)} s put the same item at ` +
				`${Number(at_zero.time).toFixed(2)} s (${key_src(at_zero)?.split("/").pop()})`
			: `the second item never reached ten seconds (${JSON.stringify(at_ten)})`,
	)
	const prev_el = await page.eval(ELEMENT)
	let prev_strip = null
	try {
		await wait_for(queue_hand, `(${CAST_STRIP})?.place === "1 of 2"`, "the strip's first item again", 20000)
		prev_strip = await queue_hand.eval(CAST_STRIP)
	} catch {
		prev_strip = await queue_hand.eval(CAST_STRIP).catch(() => null)
	}
	add(
		"the_left_arrow_goes_to_the_previous_item_inside_ten_seconds",
		prev_ok && key_src(prev_el).includes(TEN_1) && prev_strip?.place === "1 of 2",
		`after the second left the bed is ${key_src(prev_el)?.split("/").pop()} and the strip says ` +
			`"${prev_strip?.place}"`,
	)
	await foreground(page)
	await shoot("skip-key", size)
	await crop(queue_hand, ".cast .picker", "skip-key-bar", size, ctx)
	await foreground(page)
	evidence(`skip-key-${size.name}`, {
		before: { place: key_start?.place, index: key_start?.index },
		right: { src: key_src(right_el), place: right_strip?.place },
		left_at_ten: { from: at_ten?.time, to: at_zero?.time, src: key_src(at_zero) },
		prev: { src: key_src(prev_el), place: prev_strip?.place },
		left_ms: 10_000,
	})
	console.log(
		`[pixels]   vidni skip-key ${size.name}: right → ${right_strip?.place} ` +
			`(${key_src(right_el)?.split("/").pop()}); left at ${Number(at_ten?.time ?? 0).toFixed(1)} s → ` +
			`${Number(at_zero?.time ?? 0).toFixed(2)} s; left again → ${prev_strip?.place} ` +
			`(${key_src(prev_el)?.split("/").pop()})`,
	)

	})

	// ── skip: the session's next item (§7.9's answered question) ──────
	unit("session-skip", () => ensure_session(album, { index: 0 }), async () => {
	await queue_hand.eval(`document.querySelector("[data-cast-skip]")?.click()`)
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && !!v.currentSrc && v.currentSrc.includes(${JSON.stringify(album.tracks[1].id)}) })()`,
			"the screen did not move to the next item",
			15000,
		)
	} catch (e) {
		const strip = await queue_hand.eval(CAST_STRIP)
		const screen = await page.eval(ELEMENT)
		throw new Error(`${e.message}\n--- strip: ${JSON.stringify(strip)}\n--- screen: ${JSON.stringify(screen)}`)
	}
	await foreground(page)
	await wait_for(
		queue_hand,
		`(${CAST_STRIP})?.place === "2 of 2"`,
		"the strip did not follow the skip",
		20000,
	)
	await wait_for(
		queue_hand,
		`(${CAST_STRIP})?.index === "2"`,
		"the echo's index did not become 2",
		20000,
	)
	const skip_strip = await queue_hand.eval(CAST_STRIP)
	add(
		"the_strip_followed_the_skip",
		skip_strip?.place === "2 of 2" && skip_strip?.title === album.tracks[1].title,
		`the strip says "${skip_strip?.place}" "${skip_strip?.title}"`,
	)
	add("the_echo_index_is_two", skip_strip?.index === "2", `the echo's index is ${skip_strip?.index}`)
	await foreground(page)
	await shoot("session-skip", size)
	evidence(`skip-${size.name}`, { strip: skip_strip, echo_index: Number(skip_strip?.index ?? 0) })
	console.log(
		`[pixels]   vidni skip ${size.name}: "${skip_strip?.place}" "${skip_strip?.title}" ` +
			`echo index ${skip_strip?.index}`,
	)

	})

	// ── named: a hand gives the screen its name (§7.4's first half) ────
	unit("session-named", ensure_session, async () => {
	const prefill = await queue_hand.eval(
		`document.querySelector("[data-cast-name-input]")?.value ?? ""`,
	)
	add(
		"the_name_prompt_defaults_to_the_device_id",
		prefill === SCREEN,
		`the prompt is prefilled "${prefill}" (want ${SCREEN})`,
	)
	// **The same press, on the other field** (§7.13): the name prompt is a field
	// that exists only to be typed into, so the lane gives it the pointer and the
	// keys — never a `value =` behind the UI's back (which is what stood here, and
	// what made this panel's dead text fields invisible to every run).
	const name_hit = await pointer_field(queue_hand, "[data-cast-name-input]", NAME, "name")
	await crop(queue_hand, ".cast .picker", "name-field", size, ctx)
	evidence(`name-field-${size.name}`, name_hit)
	console.log(
		`[pixels]   vidni name-field ${size.name}: the pointer finds ${name_hit.at}, ` +
			`${name_hit.focused ? "the field takes the focus" : "NO FOCUS"}, it says "${name_hit.typed}"`,
	)
	await foreground(queue_hand)
	await queue_hand.eval(`document.querySelector("[data-cast-name-save]")?.click()`)
	await wait_for(
		queue_hand,
		`(${CAST_STRIP})?.name === ${JSON.stringify(NAME)}`,
		"the strip to show the name a hand gave the screen",
		20000,
	)
	const named = await queue_hand.eval(CAST_STRIP)
	add("the_strip_shows_the_name", named?.name === NAME, `the strip's name is "${named?.name}"`)
	// the name is on the **stage row** the screen writes, and the strip reads it
	// from there — so this also proves the row, not just a UI word
	add(
		"the_name_rides_the_screens_echo",
		(named?.place ?? "") !== "" && named?.name === NAME,
		`the strip says "${named?.name}" over "${named?.place}"`,
	)
	await foreground(queue_hand)
	await queue_hand.settle()
	if (named?.box) {
		const b = named.box
		const png = await queue_hand.screenshot({
			x: Math.max(0, Math.floor(b.x) - 6),
			y: Math.max(0, Math.floor(b.y) - 6),
			width: Math.ceil(b.w) + 12,
			height: Math.ceil(b.h) + 12,
		})
		writeFileSync(join(ctx.out, "vidni", `named-hand-${size.name}.png`), png)
	}
	await foreground(page)
	evidence(`named-${size.name}`, { name: named?.name, prefill })
	console.log(`[pixels]   vidni named ${size.name}: the strip says "${named?.name}"`)

	})

	// ── paused: the hand's pause is the screen's pause ────────────────
	unit("session-paused", ensure_session, async () => {
	await queue_hand.eval(`document.querySelector("[data-cast-toggle]")?.click()`)
	await foreground(page)
	await wait_for(
		page,
		`document.querySelector("[data-sound]")?.paused === true`,
		"the screen's element did not pause",
		20000,
	)
	await foreground(page)
	await wait_for(
		queue_hand,
		`(${CAST_STRIP})?.what === "paused"`,
		"the echo did not say paused",
		20000,
	)
	const paused_strip = await queue_hand.eval(CAST_STRIP)
	const paused_el = await page.eval(ELEMENT)
	add("the_screen_is_paused", paused_el?.paused === true, `the screen's element is ${paused_el?.paused}`)
	add("the_echo_says_paused", paused_strip?.what === "paused", `the echo says "${paused_strip?.what}"`)
	add(
		"the_hands_toggle_offers_play",
		(await queue_hand.eval(`document.querySelector("[data-cast-toggle]")?.textContent.trim()`)) === "Play",
		"the transport offers Play once the echo says paused",
	)
	await foreground(page)
	await shoot("session-paused", size)
	evidence(`paused-${size.name}`, { element: paused_el, strip: paused_strip })
	console.log(`[pixels]   vidni paused ${size.name}: element paused ${paused_el?.paused}, echo "${paused_strip?.what}"`)

	// resume the screen, so the drift below is judged on a moving clock
	await queue_hand.eval(`document.querySelector("[data-cast-toggle]")?.click()`)
	await foreground(page)
	await wait_for(
		page,
		`document.querySelector("[data-sound]")?.paused === false`,
		"the screen to resume",
		20000,
	)

	})

	// ── drift: one seek past 1.5 s, no storm ─────────────────────────
	unit("session-drift", ensure_session, async () => {
	const before_drift = await queue_hand.eval(CAST_STRIP)
	const forced = await page.eval(`(() => {
		const v = document.querySelector("[data-sound]")
		if (!v) return null
		const top = Number.isFinite(v.duration) ? v.duration - 1 : v.currentTime + 4
		v.currentTime = Math.min(top, v.currentTime + 4)
		return v.currentTime
	})()`)
	let drift_state = null
	const drift_until = Date.now() + 20000
	for (;;) {
		drift_state = await queue_hand.eval(CAST_STRIP)
		const seen = drift_state?.corrections ?? 0
		const off = drift_state?.drift === "" ? null : Math.abs(Number(drift_state?.drift))
		if (seen > (before_drift?.corrections ?? 0) && off != null && off <= 1.5) break
		if (Date.now() > drift_until) break
		await sleep(300)
	}
	const seeks = (drift_state?.corrections ?? 0) - (before_drift?.corrections ?? 0)
	const drift_now = drift_state?.drift === "" ? null : Math.abs(Number(drift_state?.drift))
	add(
		"the_drift_came_back_inside_1_5s",
		drift_now != null && drift_now <= 1.5,
		`the hand's drift is ${drift_state?.drift} s after a forced 4 s offset`,
	)
	add(
		"exactly_one_seek",
		seeks === 1,
		`the hand wrote ${seeks} correction(s) for the forced offset`,
	)
	await foreground(page)
	await shoot("session-drift", size)
	evidence(`drift-${size.name}`, {
		forced_position: forced,
		drift: drift_state?.drift,
		corrections: seeks,
		before: before_drift?.corrections,
	})
	console.log(
		`[pixels]   vidni drift ${size.name}: forced ${forced?.toFixed(2)} s; ` +
			`drift now ${drift_state?.drift} s, ${seeks} seek(s)`,
	)

	})

	// ── attached: a start is a `load`, and the palm stays quiet ────────
	// **The owner's correction** (2026-11-21): *"if u start playing something
	// while attached it SHOULD mirror … the user is just changing what's being
	// played"* — and it is not a mirror: the hand's music is the screen's, so a
	// start is a `load` and nothing plays in the palm.
	unit("attached", ensure_session, async () => {
	await play_album(queue_hand, new_album)
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && !!v.currentSrc && v.currentSrc.includes(${JSON.stringify(new_track.id)}) && v.paused === false })()`,
			"the screen playing the new album's first item",
			60000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, queue_hand)}`)
	}
	await wait_for(
		queue_hand,
		`(${CAST_STRIP})?.title === ${JSON.stringify(new_track.title)}`,
		"the strip on the new album's item",
		20000,
	)
	const attached_strip = await queue_hand.eval(CAST_STRIP)
	// **The palm is not playing it**: two samples of the hand's own element, and
	// the screen's item is not on it at all.
	const palm_a = await queue_hand.eval(ELEMENT)
	await sleep(1300)
	const palm_b = await queue_hand.eval(ELEMENT)
	add(
		"the_screen_plays_the_new_albums_first_item",
		attached_strip?.place === "1 of 1" && attached_strip?.title === new_track.title,
		`the strip says "${attached_strip?.place}" "${attached_strip?.title}"`,
	)
	add(
		"the_palm_stays_quiet",
		palm_b?.paused === true &&
			Math.abs(Number(palm_b?.time ?? 0) - Number(palm_a?.time ?? 0)) < 0.25,
		`the hand's element is ${palm_b?.paused ? "paused" : "playing"} at ${palm_b?.time} s ` +
			`(was ${palm_a?.time} s on ${palm_a?.src})`,
	)
	await foreground(page)
	await shoot("attached", size)
	await crop(queue_hand, ".now", "attached-bar", size, ctx)
	await foreground(page)
	evidence(`attached-${size.name}`, {
		album: { artist: new_album.artist, title: new_album.title, item: new_track.title, record: new_track.id },
		strip: attached_strip,
		palm: { paused: palm_b?.paused, time: palm_b?.time, was: palm_a?.time, src: palm_a?.src },
	})
	console.log(
		`[pixels]   vidni attached ${size.name}: the screen plays "${attached_strip?.title}" ` +
			`(${attached_strip?.place}); the palm is ${palm_b?.paused ? "paused" : "playing"} ` +
			`at ${palm_b?.time} s`,
	)

	})

	// ── a sound that is not a session plays in the hand ───────────────
	// **"A different medium, not a change of what the room is watching"**
	// (§7.2): the voice note is nobody's album (no album tag), it plays through
	// the palm's one element, and the bed must not move.
	unit("one-off", () => ensure_session(new_album, { index: 0 }), async () => {
	await queue_hand.eval(
		ONE_OFF({
			id: records.voice,
			src: `/kurji/kurji/${records.voice}`,
			kind: "audio",
			title: "A voice note",
		}),
	)
	await wait_for(
		queue_hand,
		`(() => { const v = document.querySelector("[data-sound]"); return !!v && !!v.currentSrc && v.currentSrc.includes(${JSON.stringify(records.voice)}) && v.paused === false })()`,
		"the voice note playing in the hand",
		30000,
	)
	const oneoff_hand = await queue_hand.eval(ELEMENT)
	await foreground(page)
	const bed_a = await screen_time(page)
	await sleep(2200)
	const bed_b = await screen_time(page)
	const oneoff_screen = await page.eval(ELEMENT)
	const oneoff_strip = await queue_hand.eval(CAST_STRIP)
	add(
		"a_voice_note_plays_in_the_hand",
		!!oneoff_hand?.src && oneoff_hand.src.includes(records.voice) && oneoff_hand.paused === false,
		`the hand's element is ${oneoff_hand?.paused ? "paused" : "playing"} ${oneoff_hand?.src}`,
	)
	add(
		"the_beds_clock_keeps_moving_under_a_voice_note",
		Number(bed_b) > Number(bed_a) + 1,
		`the screen's clock went ${Number(bed_a).toFixed(2)} → ${Number(bed_b).toFixed(2)} s ` +
			`under the voice note`,
	)
	add(
		"the_bed_is_still_the_screens_item",
		!!oneoff_screen?.src &&
			oneoff_screen.src.includes(new_track.id) &&
			oneoff_screen.paused === false &&
			oneoff_strip?.title === new_track.title,
		`the screen is ${oneoff_screen?.paused ? "paused" : "playing"} ${oneoff_screen?.src}; ` +
			`the strip says "${oneoff_strip?.title}"`,
	)
	await foreground(page)
	await shoot("one-off", size)
	await crop(queue_hand, ".cast .picker", "one-off-hand", size, ctx)
	await foreground(page)
	await queue_hand.eval(SOUND_STOP)
	evidence(`one-off-${size.name}`, {
		voice: records.voice,
		hand: { src: oneoff_hand?.src, paused: oneoff_hand?.paused },
		bed: { before: bed_a, after: bed_b, src: oneoff_screen?.src, paused: oneoff_screen?.paused },
		strip: { title: oneoff_strip?.title, place: oneoff_strip?.place },
	})
	console.log(
		`[pixels]   vidni one-off ${size.name}: the hand plays the voice note; the bed's clock ` +
			`${Number(bed_a).toFixed(2)} → ${Number(bed_b).toFixed(2)} s ("${oneoff_strip?.title}")`,
	)

	})

	// ── detach: one press, the bar is the hand's own, the screen plays on ──
	unit("detach", async () => { await ensure_session(new_album, { index: 0 }); await ensure_named() }, async () => {
	// **the `⋯` is a press, not a picture** (§7.13): the pointer must find the
	// summary the fold hangs on — a disclosure nobody can open is the same dead
	// press as a text field nobody can type in
	const more_hit = await queue_hand.eval(`(() => {
		const s = document.querySelector("[data-cast-more] summary")
		if (!s) return { there: false }
		const r = s.getBoundingClientRect()
		const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)
		const found = at === s || s.contains(at) || at?.closest?.("summary") === s
		return { there: true, reaches: found, at: at ? at.tagName.toLowerCase() : "nothing", w: r.width, h: r.height }
	})()`)
	add(
		"the_more_press_takes_the_pointer",
		more_hit.there && more_hit.reaches && more_hit.w > 8 && more_hit.h > 8,
		`the pointer at the ⋯'s centre (${more_hit.w?.toFixed(0)}x${more_hit.h?.toFixed(0)} px) finds ${more_hit.at}`,
	)
	await open_more(queue_hand)
	// the attached panel with its one quiet press open: the three rows and the
	// four rare acts (§7.13), for the owner's eye
	await crop(queue_hand, ".cast .picker", "more-open", size, ctx)
	// **what the card says the screen is**, read while it is still the screen's
	// (§7.13): the strip is `@stores/bar`'s, so a detached card has none
	const before_strip = await queue_hand.eval(CAST_STRIP)
	await foreground(page)
	await queue_hand.eval(`document.querySelector("[data-cast-detach]")?.click()`)
	try {
		await wait_for(queue_hand, `!!document.querySelector("[data-cast-detached]")`, "the card detached", 15000)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, queue_hand)}`)
	}
	const card = await queue_hand.eval(DETACHED)
	const detach_bar = await queue_hand.eval(BAR)
	const moved_a = await screen_time(page)
	await sleep(2200)
	const moved_b = await screen_time(page)
	add(
		"detaching_returns_the_hands_own_bar",
		!detach_bar || detach_bar.remote === false,
		detach_bar
			? `the bar says remote ${detach_bar.remote} ("${detach_bar.title}")`
			: "the hand's bar is gone (it had nothing of its own)",
	)
	add(
		"the_screens_clock_keeps_moving_after_detach",
		Number(moved_b) > Number(moved_a) + 1,
		`the screen's clock went ${Number(moved_a).toFixed(2)} → ${Number(moved_b).toFixed(2)} s`,
	)
	add(
		"the_card_names_the_screen_and_its_item",
		before_strip?.name === NAME && before_strip?.title === new_track.title,
		`the strip said "${before_strip?.name}" on "${before_strip?.title}"`,
	)
	add(
		"detaching_says_so_and_offers_the_way_back",
		/detached/i.test(card?.text ?? "") && card?.act === "Attach" && card?.strip === false,
		`the card says "${card?.text}" and offers ${card?.act || "nothing"}`,
	)
	await foreground(page)
	await shoot("detached", size)
	await crop(queue_hand, "[data-cast-card]", "detached-card", size, ctx)
	// **the detached panel is the same card with the bed's absent** (§7.13),
	// and the disclosure is still open where the press that detached it left it —
	// so the shot shows `Attach` in the place `Detach` was
	await crop(queue_hand, ".cast .picker", "detached-bar", size, ctx)
	await foreground(page)
	evidence(`detach-${size.name}`, {
		card,
		strip: { name: before_strip?.name, title: before_strip?.title },
		bar: detach_bar,
		screen: { before: moved_a, after: moved_b },
	})
	console.log(
		`[pixels]   vidni detach ${size.name}: the card says "${card?.text}"; ` +
			`the screen's clock ${Number(moved_a).toFixed(1)} → ${Number(moved_b).toFixed(1)} s`,
	)

	})

	// ── re-attach: one press on `Attach`, the bar is the screen's again ──
	unit("reattach", ensure_detached, async () => {
	await open_more(queue_hand)
	await queue_hand.eval(`document.querySelector("[data-cast-detach]")?.click()`)
	try {
		await wait_for(
			queue_hand,
			`!document.querySelector("[data-cast-detached]") && !!document.querySelector("[data-cast-strip]")`,
			"the bar attached again",
			15000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, queue_hand)}`)
	}
	const re_bar = await queue_hand.eval(BAR)
	const re_hand = await queue_hand.eval(ELEMENT)
	add(
		"reattaching_makes_the_bar_the_screens_again",
		re_bar?.remote === true && re_bar?.playing === "true",
		`the bar says remote ${re_bar?.remote}, ${re_bar?.playing} ("${re_bar?.title}")`,
	)
	add(
		"the_palm_is_silent_again",
		!re_hand?.src || re_hand?.paused === true,
		`the hand's element is ${re_hand?.src ? (re_hand.paused ? "paused" : "playing") : "empty"}`,
	)
	await foreground(page)
	await shoot("reattached", size)
	await crop(queue_hand, ".cast .picker", "reattached-bar", size, ctx)
	await foreground(page)
	evidence(`reattach-${size.name}`, { bar: re_bar, hand: { src: re_hand?.src, paused: re_hand?.paused } })
	console.log(
		`[pixels]   vidni reattach ${size.name}: the bar says remote ${re_bar?.remote}, ` +
			`${re_bar?.playing} ("${re_bar?.title}"); the palm is ` +
			`${re_hand?.src ? (re_hand.paused ? "paused" : "playing") : "empty"}`,
	)


	// ── C: the two-channel stage (§7.3, §7.7 C) ──────────────────────
	// A **bed** (the music) and a **presentation** over it. Every number below
	// is read off the screen itself (`STAGE`) and off the hand's strip, which
	// is the screen's own `stage` echo — so "the bed still plays under the
	// note" is the element *and* the row a hand reads.

	})

	// the album again from its own start, so the bed is on item 1 of 2
	unit("present-cast", ensure_session, async () => {
	const queue_album = album_queue(album)
	await queue_hand.eval(QUEUE(`queue.begin_at(${JSON.stringify(queue_album)}, 0)`))
	await foreground(page)
	await play_this(queue_hand)
	await foreground(page)
	try {
		await wait_for(page, draws(album.tracks[0].id), "the bed back on the album's first item", 45000)
	} catch (e) {
		// the card's own row is what a failure has to name: a press on a disabled
		// `Play this` is a press on nothing, and the strip is what the screen answered
		const card = await queue_hand.eval(`(() => ({
			device: document.querySelector("[data-cast-card]")?.getAttribute("data-cast-device") ?? "",
			act: document.querySelector("[data-cast-play]") ? "play" : document.querySelector("[data-cast-present]") ? "present" : "none",
			disabled: document.querySelector("[data-cast-play], [data-cast-present]")?.disabled ?? null,
			said: (document.querySelector(".cast .said")?.textContent ?? "").trim(),
		}))()`)
		throw new Error(`${e.message}\n${await where(page, queue_hand)}\n--- the card: ${JSON.stringify(card)}`)
	}
	await wait_for(queue_hand, `(${CAST_STRIP})?.place === "1 of 2"`, "the strip's place again", 20000)

	})

	// ── **the dead `Dismiss`** (the owner, 2026-11-25: *dismiss button doesn't
	// work*) ─────────────────────────────────────────────────────────
	// On a live screen with **nothing presented**, `screens.js`'s
	// `end_presentation` answers `false` at its first line: no echo moves, no
	// sentence is written — the press did nothing at all, which is what the
	// owner saw. The panel's honesty rule (`docs/vidni.md` §7.13) is that an act
	// does not exist when it has nothing to do, and this is its cell: the stage
	// is empty, so there is no `Dismiss` to press — and the press, in a build
	// that still offered it, moves nothing and says nothing.
	unit("dismiss-empty", ensure_session, async () => {
	const empty_before = await queue_hand.eval(CAST_STRIP)
	const empty_press = await queue_hand.eval(`(() => {
		const b = document.querySelector("[data-cast-dismiss]")
		const said = () => document.querySelector(".cast .said")?.textContent.trim() ?? ""
		const was = said()
		const buttons = [...document.querySelectorAll(".cast .picker button")].map((b) => b.textContent.trim())
		if (!b) return { offered: false, said: was, buttons }
		b.click()
		return { offered: true, said: was, buttons }
	})()`)
	await crop(queue_hand, ".cast .picker", "dismiss-empty-bar", size, ctx)
	// a cue is a round trip: two echo beats (§7.2) is long enough for an obeyed
	// press to have changed the strip, and nothing here is waited *on*
	await sleep(2600)
	const empty_after = await queue_hand.eval(CAST_STRIP)
	const empty_said = await queue_hand.eval(
		`document.querySelector(".cast .said")?.textContent.trim() ?? ""`,
	)
	add(
		"nothing_up_offers_no_dismiss",
		!empty_press.offered && (empty_before?.over ?? "") === "",
		`the stage's present is "${empty_before?.over}" and the panel offers ` +
			`[${empty_press.buttons.join(" | ")}]`,
	)
	add(
		"a_dismiss_with_nothing_up_moves_nothing",
		(empty_after?.over ?? "") === "" &&
			empty_after?.index === empty_before?.index &&
			empty_after?.what === "playing" &&
			!empty_said,
		`after the press (offered: ${empty_press.offered}) the strip is ` +
			`${empty_after?.place} "${empty_after?.what}", present "${empty_after?.over}", ` +
			`and the panel says "${empty_said || "nothing"}"`,
	)
	evidence(`dismiss-empty-${size.name}`, {
		before: { over: empty_before?.over, index: empty_before?.index, what: empty_before?.what },
		offered: empty_press.offered,
		buttons: empty_press.buttons,
		after: { over: empty_after?.over, index: empty_after?.index, what: empty_after?.what },
		said: empty_said,
	})
	console.log(
		`[pixels]   vidni dismiss-empty ${size.name}: the stage's present is ` +
			`"${empty_before?.over}", Dismiss ${empty_press.offered ? "is offered and moved nothing" : "is not offered"}, ` +
			`the strip is still ${empty_after?.what} ${empty_after?.place}`,
	)

	})

	// ── a note over a playing bed, and the hairline under it ──────────
	unit("present-note", ensure_session, async () => {
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "no-preference" }],
	})
	await sleep(300)
	const FULL_GO = await page.eval(
		`document.querySelector('.vidni .transport .go')?.getBoundingClientRect().height ?? 0`,
	)
	// **The note's own page is its press** (§7.12, §7.13): the hand is already on a
	// screen (the bed above was cast from the picker), so one press on the note's
	// own button puts the note on it — no reload, no picker, no per-item button.
	await spa_goto(queue_hand, `/app/chunk/edit/${records.note.id}`)
	try {
		await wait_for(
			queue_hand,
			`(${SUBJECT})?.record === ${JSON.stringify(records.note.id)}`,
			"the note's own press",
			60000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n--- the press: ${JSON.stringify(await queue_hand.eval(SUBJECT))}`)
	}
	await press_page(queue_hand)
	S.presented = NOTE_PATH
	await foreground(page)
	try {
		await wait_for(
			page,
			`!!document.querySelector('.vidni .layer[data-vidni-layer="top"] .note')`,
			"the note over the bed",
			20000,
		)
	} catch (e) {
		const screen = await page.eval(`(() => ({
			layers: [...document.querySelectorAll(".vidni .layer")].map((l) => l.dataset.vidniMode + ":" + l.dataset.vidniLayer + ":" + l.dataset.vidniChannel),
			text: document.querySelector(".vidni").innerText.slice(0, 300),
			bed: document.querySelector("[data-sound]") ? document.querySelector("[data-sound]").currentSrc : null,
			errors: (window.__errors || []).slice(0, 6),
		}))()`).catch((why) => ({ why: String(why) }))
		const said = await queue_hand.eval(`(() => ({
			status: document.querySelector("[data-cast-status]")?.textContent ?? "",
			strip: ${CAST_STRIP},
			sound: (() => { const s = document.querySelector("[data-sound]"); return s ? { src: s.currentSrc, kind: null } : null })(),
			panel: [...document.querySelectorAll(".cast button")].map((b) => b.textContent.trim() + (b.disabled ? "(disabled)" : "")),
			said: document.querySelector(".cast .said")?.textContent ?? "",
			cast: document.querySelector(".cast")?.innerText ?? "",
			errors: (window.__errors || []).slice(0, 6),
		}))()`).catch((why) => ({ why: String(why) }))
		throw new Error(`${e.message}\n--- screen: ${JSON.stringify(screen, null, 1)}\n--- hand: ${JSON.stringify(said, null, 1)}`)
	}
	// **a note arriving over a cover is the 2 s fade** (§5.6, §7.3) — sampled a
	// touch past the middle, like the `fade` checkpoint says why
	await sleep(1300)
	const note_mid = await page.eval(OPACITY_OF("note"))
	const dim_mid = await page.eval(SCRIM)
	await sleep(2000)
	const note_landed = await page.eval(`(() => {
		const top = document.querySelector('.vidni .layer[data-vidni-layer="top"]')
		return top && top.dataset.vidniMode === "note" ? Number(getComputedStyle(top).opacity) : null
	})()`)
	const dim_landed = await page.eval(SCRIM)
	const over_bed = await page.eval(STAGE)
	const strip_a = await queue_hand.eval(CAST_STRIP)
	await sleep(2400)
	const over_bed_2 = await page.eval(STAGE)
	const strip_b = await queue_hand.eval(CAST_STRIP)
	add(
		"a_note_is_over_the_bed",
		over_bed.mode === "note" && over_bed.note?.title === records.note.title,
		`the top layer is ${over_bed.mode} "${over_bed.note?.title ?? ""}"`,
	)
	add(
		"the_note_arrives_with_a_fade",
		note_mid !== null && note_mid > 0 && note_mid < 1 && note_landed === 1,
		`the note's layer is at opacity ${note_mid} ~1.3 s in and ${note_landed} landed`,
	)
	// **the bed keeps playing under it** (§7.3): the element's own clock and the
	// echo's, which is what a hand reads
	add(
		"the_bed_still_plays_under_the_note",
		over_bed.bed?.paused === false && (over_bed.bed?.src ?? "").includes(album.tracks[0].id),
		`the bed's element is ${over_bed.bed?.paused ? "paused" : "playing"} on ${over_bed.bed?.src}`,
	)
	add(
		"the_beds_element_clock_moves_under_the_note",
		(over_bed_2.bed?.time ?? 0) > (over_bed.bed?.time ?? 0) + 1,
		`the element went ${over_bed.bed?.time?.toFixed(2)} s → ${over_bed_2.bed?.time?.toFixed(2)} s`,
	)
	add(
		"the_beds_echo_clock_moves_under_the_note",
		seconds_of(strip_b?.clock) !== null &&
			seconds_of(strip_a?.clock) !== null &&
			seconds_of(strip_b.clock) > seconds_of(strip_a.clock),
		`the strip's clock went "${strip_a?.clock}" → "${strip_b?.clock}" ~2 s apart`,
	)
	add(
		"the_echo_says_the_note_is_up",
		strip_a?.over === records.note.id && strip_b?.over === records.note.id,
		`the strip's present is "${strip_a?.over}" → "${strip_b?.over}"`,
	)
	// **the transport under a note is a hairline** (§7.3, the owner's word):
	// thinner than the cover's own controls, measured on the middle one, and
	// still a target a hand can press
	add(
		"the_transport_is_a_hairline",
		over_bed.transport === "hairline" &&
			!!over_bed.go &&
			FULL_GO > 0 &&
			over_bed.go.h <= FULL_GO / 2,
		`the strip's middle control is ${over_bed.go?.h?.toFixed(1)}px against the cover's ` +
			`${FULL_GO.toFixed(1)}px (transport "${over_bed.transport}")`,
	)
	add(
		"the_hairline_still_takes_a_press",
		over_bed.tappable,
		"the element at the hairline's middle control is the control",
	)
	add(
		"the_cover_is_dimmed_under_the_note",
		(dim_landed ?? 0) > 0.4 && !/brightness/.test(over_bed.cover?.filter ?? "none"),
		`the scrim under the cover is at ${dim_landed} and the cover's filter is "${over_bed.cover?.filter}"`,
	)
	// **and it dims on the same 2 s** (§7.3, §5.6): the cover going into the
	// dark is a fade like everything else, not a cut — a `brightness()` cannot
	// be sampled half way, a scrim can
	add(
		"the_dim_comes_with_the_same_fade",
		dim_mid !== null && dim_mid > 0 && dim_mid < (dim_landed ?? 0),
		`the scrim went ${dim_mid} at ~1.3 s to ${dim_landed} landed`,
	)
	await shoot("note-over-bed", size)
	// **the same panel with something presented** (§7.13): row 2 is `Dismiss` in
	// the place the record's verb stood, and row 3 is still one quiet press away
	await crop(queue_hand, ".cast .picker", "note-bar", size, ctx)
	await foreground(page)
	evidence(`present-note-${size.name}`, {
		mode: over_bed.mode,
		note: over_bed.note?.title,
		bed: over_bed.bed,
		bed_after: over_bed_2.bed,
		strip: { clock: strip_a?.clock, after: strip_b?.clock, present: strip_a?.over, what: strip_b?.what },
		transport: over_bed.transport,
		hairline: over_bed.go,
		full: FULL_GO,
		cover_filter: over_bed.cover?.filter,
		dim: { mid: dim_mid, landed: dim_landed },
		opacity: { mid: note_mid, landed: note_landed },
		tappable: over_bed.tappable,
	})
	console.log(
		`[pixels]   vidni present-note ${size.name}: "${over_bed.note?.title}" over ` +
			`${over_bed.bed?.paused ? "a PAUSED" : "a playing"} bed ` +
			`("${strip_a?.clock}" → "${strip_b?.clock}"), transport ${over_bed.transport} ` +
			`${over_bed.go?.h?.toFixed(0)}px vs ${FULL_GO.toFixed(0)}px, fade ${note_mid}→${note_landed}`,
	)

	})

	// ── a bed's skip does not dismiss the note (the owner's answer) ───
	unit("note-skip", () => present_note_on({ index: 0 }), async () => {
	await queue_hand.eval(`document.querySelector("[data-cast-skip]")?.click()`)
	await foreground(page)
	await wait_for(queue_hand, `(${CAST_STRIP})?.place === "2 of 2"`, "the bed's skip under the note", 20000)
	const after_skip = await page.eval(STAGE)
	const under_strip = await queue_hand.eval(CAST_STRIP)
	add(
		"a_bed_skip_does_not_dismiss_the_note",
		after_skip.mode === "note" && after_skip.note?.title === records.note.title,
		`after the skip the top layer is ${after_skip.mode} "${after_skip.note?.title ?? ""}"`,
	)
	add(
		"the_bed_advanced_under_the_note",
		(after_skip.bed?.src ?? "").includes(album.tracks[1].id) && under_strip?.index === "2",
		`the bed's element is ${after_skip.bed?.src} (echo index ${under_strip?.index})`,
	)
	add(
		"the_echo_still_says_the_note_is_up",
		under_strip?.over === records.note.id,
		`the strip's present is "${under_strip?.over}"`,
	)
	await shoot("note-skip", size)
	evidence(`note-skip-${size.name}`, {
		mode: after_skip.mode,
		note: after_skip.note?.title,
		bed: after_skip.bed,
		echo: { index: under_strip?.index, place: under_strip?.place, present: under_strip?.over },
	})
	console.log(
		`[pixels]   vidni note-skip ${size.name}: still "${after_skip.note?.title}" while the bed ` +
			`is ${after_skip.bed?.src?.split("/").pop()} (${under_strip?.place})`,
	)

	})

	// ── dismiss brings the cover back, and the bed's place is untouched ─
	unit("dismiss", () => present_note_on({ index: 1 }), async () => {
	// **the screen keeps the foreground while a fade runs**: chromium does not
	// animate a hidden tab's layers — a class that changes on a hidden page lands
	// at its end value at once (the note's *arrival* is sampled the same way, and
	// that is why `foreground` comes before the press there too) — so the screen
	// is already the page in front when the hand's press lands
	await foreground(page)
	await queue_hand.eval(`document.querySelector("[data-cast-dismiss]")?.click()`)
	const series = []
	for (let i = 0; i < 8; i++) {
		series.push({ note: await page.eval(OPACITY_OF("note")), dim: await page.eval(SCRIM) })
		await sleep(200)
	}
	const dismiss_mid = series.map((s) => s.note).find((o) => o !== null && o > 0.05 && o < 0.95)
	await wait_for(
		page,
		`!document.querySelector('.vidni .layer[data-vidni-layer="top"] .note')`,
		"the note to be taken down",
		20000,
	)
	// **and the fade lands before the shot**: the room as a person sees it after
	// the note, not the ghost of the two layers crossing. If the bed's own level is
	// 0.5 (the ring's tint) or 0 (nothing playing), the wait is for the scrim to
	// *stop moving* — a wait that names the number would turn a missing tint into a
	// timeout instead of the assertion that says so (`dismiss`'s own `back.scrim`).
	const scrim_settled = await (async () => {
		let was = await page.eval(SCRIM)
		for (let i = 0; i < 60; i++) {
			await sleep(120)
			const now = await page.eval(SCRIM)
			if (now === was && now !== null) return now
			was = now
		}
		return was
	})()
	const back = await page.eval(STAGE)
	const back_strip = await queue_hand.eval(CAST_STRIP)
	add(
		"the_cover_returns_with_a_fade",
		dismiss_mid !== undefined,
		`the note's layer went ${JSON.stringify(series.map((s) => s.note))} after the dismiss`,
	)
	// **and the light comes back on the same 2 s** (§7.3): the note's scrim is off
	// while the note is going and the cover is back at its own **50% tint** when it
	// has gone — the level the ring leaves it at, not `0`: the bed's face is the
	// player, and the cover behind it stays a shade down (`the_cover_is_tinted_behind_the_ring`)
	add(
		"the_cover_comes_back_tinted",
		series.some((s) => s.dim !== null && s.dim > 0 && s.dim < 0.58) && back.scrim === 0.5,
		`the scrim went ${JSON.stringify(series.map((s) => s.dim))} and settled at ${scrim_settled}, ` +
			`is ${back.scrim} after (the note's 0.58 → the cover's own 0.5)`,
	)
	add(
		"the_cover_is_back",
		back.mode === "sound" &&
			back.transport === "full" &&
			(back.cover?.src ?? "").includes(album.tracks[1].id),
		`the top layer is ${back.mode}, transport ${back.transport}, cover ${back.cover?.src}`,
	)
	// **a presentation ending is not a session change** (§7.3): the bed's index
	// and clock are where the skip left them
	add(
		"a_dismiss_leaves_the_beds_place_alone",
		back_strip?.index === "2" && back_strip?.place === "2 of 2",
		`the strip says "${back_strip?.place}" (index ${back_strip?.index}) after the dismiss`,
	)
	add(
		"the_echo_says_nothing_is_up",
		back_strip?.over === "",
		`the strip's present is "${back_strip?.over}"`,
	)
	add(
		"the_bed_never_stopped",
		back.bed?.paused === false,
		`the bed's element is ${back.bed?.paused ? "paused" : "playing"} after the note went`,
	)
	await shoot("cover-returned", size)
	evidence(`dismiss-${size.name}`, {
		mode: back.mode,
		transport: back.transport,
		cover: back.cover?.src,
		bed: back.bed,
		echo: { index: back_strip?.index, place: back_strip?.place, present: back_strip?.over },
		opacity_mid: dismiss_mid,
		series,
	})
	console.log(
		`[pixels]   vidni dismiss ${size.name}: ${back.mode} again, "${back_strip?.place}" ` +
			`still ${back_strip?.place === "2 of 2" ? "right" : "WRONG"}, present "${back_strip?.over}"`,
	)

	})

	// ── an image: full-bleed, and **still there after 20 s** ────────
	// The owner's correction: a presented photograph is a **cast**, and a cast lasts
	// until something replaces it or a hand dismisses it (§7.3's three modes).
	// The old 8 s image hold would have taken this down twice over.
	unit("still", ensure_session, async () => {
	await present_from(queue_hand, `/app/kurji/k/${records.picture}`, "picture", "still-viewer")
	await foreground(page)
	await wait_for(
		page,
		`!!document.querySelector('.vidni .layer[data-vidni-layer="top"] .image')`,
		"the picture",
		30000,
	)
	const appeared = Date.now()
	await sleep(500)
	const image = await page.eval(STAGE)
	const image_strip = await queue_hand.eval(CAST_STRIP)
	const image_hit = (page.responses ?? []).find((r) => r.url === image.image?.src)
	const image_mime = image_hit?.contentType || image_hit?.mimeType || ""
	add(
		"a_picture_is_drawn_full_bleed",
		image.mode === "image" &&
			(image.image?.natural ?? 0) > 0 &&
			Math.abs((image.image?.w ?? 0) - image.viewport.w) <= 1 &&
			Math.abs((image.image?.h ?? 0) - image.viewport.h) <= 1,
		`the picture is ${image.image?.w?.toFixed(0)}x${image.image?.h?.toFixed(0)} ` +
			`(${image.image?.natural}px wide) in ${image.viewport.w}x${image.viewport.h}`,
	)
	// **…and it is asked for the rung the box it paints in needs** (§3): `max=N_2`
	// is an *area* bound, so the picture's own pixels are what "not upscaled"
	// means — a full-bleed picture whose bytes are smaller than its box is being
	// stretched (the owner, 2026-11-25: *presenting an image on a screen loads
	// only its low resolution version?* — it did: the facts door's gallery rung,
	// `max=500_2` = 250 000 pixels, across a 1600×1000 room). The stage's ask is
	// `@utils/media::PICTURE_STAGE_Q` (`max=2000_2`, 4 000 000 px², the rung
	// `initial_versions` pre-warms for an image) and the ladder's top rung is the
	// zoom's, not a television's.
	const shot_pixels = (image.image?.natural ?? 0) * (image.image?.natural_h ?? 0)
	const box_pixels = image.viewport.w * image.viewport.h
	add(
		"the_picture_is_asked_at_the_stage_rung",
		(image.image?.natural ?? 0) >= image.viewport.w && shot_pixels >= box_pixels,
		`the picture's bytes are ${image.image?.natural}x${image.image?.natural_h} ` +
			`(${shot_pixels} px) for a ${image.viewport.w}x${image.viewport.h} room ` +
			`(${box_pixels} px): ${shot_pixels >= box_pixels ? "enough" : "UPSCALED"}`,
	)
	add(
		"the_picture_came_back_a_picture",
		/image\/webp/.test(image_mime),
		`the picture's response is '${image_mime || "no response"}'`,
	)
	add(
		"the_bed_plays_under_the_picture",
		image.bed?.paused === false && image.transport === "hairline",
		`the bed's element is ${image.bed?.paused ? "paused" : "playing"}, transport "${image.transport}"`,
	)
	add(
		"the_echo_says_the_picture_is_up",
		image_strip?.over === records.picture,
		`the strip's present is "${image_strip?.over}"`,
	)
	// **the shot is the picture, not the crossing into it** (§5.6): the arrival's
	// 2 s is proved by `present-note`'s own mid sample, and a shot half way
	// through it is a blend of the picture and the cover behind it
	await wait_for(page, `${OPACITY_OF("image")} === 1`, "the picture's layer to land", 8000)
	await shoot("image", size)
	// **a cast has no clock** (§7.3): twenty seconds later the picture is still
	// the room. The red proof is the old 8 s timer put back on a single picture —
	// it fails `a_presented_picture_is_still_up_after_twenty_seconds` by name.
	await sleep(20_000)
	const still_after = await page.eval(STAGE)
	const still_strip = await queue_hand.eval(CAST_STRIP)
	add(
		"a_presented_picture_is_still_up_after_twenty_seconds",
		still_after.mode === "image" && (still_after.image?.src ?? "").includes(records.picture),
		`20 s later the top layer is ${still_after.mode} (${still_after.image?.src ?? "nothing"})`,
	)
	add(
		"the_echo_still_says_the_picture_is_up",
		still_strip?.over === records.picture,
		`the strip's present is "${still_strip?.over}" at ${still_strip?.clock}`,
	)
	await shoot("still", size)
	// …and a hand's own word takes it down, like any cast
	await foreground(page)
	await queue_hand.eval(`document.querySelector("[data-cast-dismiss]")?.click()`)
	await foreground(page)
	await wait_for(
		page,
		`!document.querySelector('.vidni .layer[data-vidni-layer="top"] .image')`,
		"the picture, taken down by the hand's dismiss",
		20000,
	)
	const after_image = await page.eval(STAGE)
	await wait_for(queue_hand, `(${CAST_STRIP})?.over === ""`, "the echo to say the picture is down", 10000)
	const image_back = await queue_hand.eval(CAST_STRIP)
	add(
		"a_dismiss_takes_a_cast_down_and_the_bed_returns",
		after_image.mode === "sound" && after_image.transport === "full" && image_back?.over === "",
		`after the dismiss the top layer is ${after_image.mode}, transport "${after_image.transport}", ` +
			`present "${image_back?.over}"`,
	)
	await wait_for(
		page,
		`!document.querySelector('.vidni .layer[data-vidni-mode="image"]')`,
		"the picture's layer to go",
		10000,
	)
	await shoot("image-returned", size)
	evidence(`still-${size.name}`, {
		mode: image.mode,
		src: image.image?.src,
		bytes: image_mime,
		box: { w: image.image?.w, h: image.image?.h },
		// **the picture's own pixels against the room's** (§3): the one number a
		// shot cannot carry, and the one the rung is chosen by
		natural: { w: image.image?.natural, h: image.image?.natural_h, px: shot_pixels },
		viewport: image.viewport,
		box_px: box_pixels,
		bed: image.bed,
		echo_present: image_strip?.over,
		still_after: { mode: still_after.mode, src: still_after.image?.src, present: still_strip?.over },
		after: { mode: after_image.mode, transport: after_image.transport },
	})
	console.log(
		`[pixels]   vidni still ${size.name}: ${image.image?.w?.toFixed(0)}x` +
			`${image.image?.h?.toFixed(0)} '${image_mime}', bed ${image.bed?.paused ? "paused" : "playing"}, ` +
			`still up 20 s later (${still_after.mode}), then the hand took it down`,
	)

	})

	// ── a video: it owns the screen and pauses the bed ────────────────
	unit("present-video", ensure_session, async () => {
	await present_from(queue_hand, `/app/kurji/k/${records.clip}`, "video", "present-video-viewer")
	await foreground(page)
	await wait_for(
		page,
		`(() => { const v = document.querySelector('.vidni .layer .picture video'); return !!v && !!v.currentSrc })()`,
		"the presented video",
		30000,
	)
	await sleep(600)
	const exclusive = await page.eval(STAGE)
	const exclusive_strip = await queue_hand.eval(CAST_STRIP)
	const clip_hit = (page.responses ?? []).find((r) => r.url === exclusive.picture?.src)
	const clip_mime = clip_hit?.contentType || clip_hit?.mimeType || ""
	add(
		"a_video_is_presented",
		exclusive.mode === "video" && (exclusive.picture?.src ?? "").includes(records.clip),
		`the top layer is ${exclusive.mode} on ${exclusive.picture?.src}`,
	)
	add(
		"the_video_came_back_a_video",
		/video\//.test(clip_mime),
		`the presented element's response is '${clip_mime || "no response"}'`,
	)
	// **no cover behind a video, and the video's own transport** (§7.3)
	add(
		"the_video_owns_the_screen",
		exclusive.live.join(",") === "video" && exclusive.transport === "video",
		`the live layers are [${exclusive.live.join(" | ")}], transport "${exclusive.transport}"`,
	)
	add(
		"the_video_is_full_bleed",
		Math.abs((exclusive.picture?.w ?? 0) - exclusive.viewport.w) <= 1 &&
			Math.abs((exclusive.picture?.h ?? 0) - exclusive.viewport.h) <= 1,
		`the video is ${exclusive.picture?.w?.toFixed(0)}x${exclusive.picture?.h?.toFixed(0)} in ` +
			`${exclusive.viewport.w}x${exclusive.viewport.h}`,
	)
	// **the bed is paused, and a hand can read that** (§7.3)
	add(
		"the_bed_is_paused_under_the_video",
		exclusive.bed?.paused === true && (exclusive.bed?.src ?? "").includes(album.tracks[1].id),
		`the bed's element is ${exclusive.bed?.paused ? "paused" : "playing"} on ${exclusive.bed?.src}`,
	)
	add(
		"the_echo_says_the_bed_is_paused",
		exclusive_strip?.what === "paused",
		`the strip says "${exclusive_strip?.what}"`,
	)
	await wait_for(page, `${OPACITY_OF("video")} === 1`, "the video's layer to land", 8000)
	await shoot("video-exclusive", size)
	// **the bed resumes when the video ends** (§7.3) — the clip runs out
	const paused_at = exclusive.bed?.time ?? 0
	await wait_for(
		page,
		`(() => { const v = document.querySelector("[data-sound]"); return !!v && v.paused === false })()`,
		"the bed to resume when the video ends",
		25000,
	)
	await wait_for(
		page,
		`!document.querySelector('.vidni .layer[data-vidni-layer="top"] .picture')`,
		"the video to be taken down",
		25000,
	)
	const resumed = await page.eval(STAGE)
	add(
		"the_bed_resumes_when_the_video_ends",
		resumed.mode === "sound" &&
			resumed.bed?.paused === false &&
			(resumed.bed?.src ?? "").includes(album.tracks[1].id),
		`after the video the top layer is ${resumed.mode} and the bed is ` +
			`${resumed.bed?.paused ? "paused" : "playing"} on ${resumed.bed?.src}`,
	)
	add(
		"the_bed_resumed_where_it_was_paused",
		Math.abs((resumed.bed?.time ?? 0) - paused_at) <= 6,
		`the bed paused at ${paused_at?.toFixed(1)} s and resumed at ${resumed.bed?.time?.toFixed(1)} s`,
	)
	await wait_for(
		page,
		`!document.querySelector('.vidni .layer[data-vidni-mode="video"]') && ${OPACITY_OF("sound")} === 1`,
		"the video's layer to go and the cover to land",
		10000,
	)
	await shoot("video-returned", size)
	evidence(`present-video-${size.name}`, {
		mode: exclusive.mode,
		src: exclusive.picture?.src,
		bytes: clip_mime,
		live: exclusive.live,
		transport: exclusive.transport,
		bed: exclusive.bed,
		echo: { what: exclusive_strip?.what },
		paused_at,
		resumed: { mode: resumed.mode, bed: resumed.bed },
	})
	console.log(
		`[pixels]   vidni present-video ${size.name}: ${exclusive.mode} over ${exclusive.live.length} ` +
			`live layer(s), bed ${exclusive.bed?.paused ? "paused" : "playing"} → ` +
			`${resumed.bed?.paused ? "paused" : "playing"} at ${resumed.bed?.time?.toFixed(1)} s`,
	)

	})

	// ── a video's transport: away by default, back on a gesture ────────
	unit("video-controls", ensure_session, async () => {
	// **The owner's report**: *"when playing a video the controls stay stuck in
	// the middle of the screen obstructing the video view"*. A video's transport
	// is a strip at the bottom of the room, away unless a gesture just asked for
	// it (`stage.js::transport_shown`, §7.3) — and **away means unfocusable, not
	// merely transparent**: `opacity: 0` alone still takes a tap and a D-pad's
	// focus, which is the second half of the same bug.
	await present_from(queue_hand, `/app/kurji/k/${records.long}`, "video", "video-controls-viewer")
	await foreground(page)
	await wait_for(
		page,
		`(() => { const v = document.querySelector(".vidni .layer .picture video"); return !!v && !!v.currentSrc && v.paused === false })()`,
		"the long video playing",
		30000,
	)
	// **the band, in the assertion's own words**: the middle 50% of the room's
	// width by the middle 50% of its height — the picture a person is looking at
	const STRIP_STATE = `(() => {
		const strip = document.querySelector(".vidni .transport")
		const buttons = [...(strip ? strip.querySelectorAll("button") : [])]
		const box = (el) => {
			const r = el.getBoundingClientRect()
			return { x: r.x, y: r.y, w: r.width, h: r.height }
		}
		const vp = { w: innerWidth, h: innerHeight }
		// the middle 50% x 50%: x in [w/4, 3w/4], y in [h/4, 3h/4]
		const band = { x: vp.w / 4, y: vp.h / 4, right: (vp.w * 3) / 4, bottom: (vp.h * 3) / 4 }
		const inside = (b) =>
			!!b && b.x < band.right && b.x + b.w > band.x && b.y < band.bottom && b.y + b.h > band.y
		const cs = strip ? getComputedStyle(strip) : null
		return {
			transport: strip ? strip.getAttribute("data-vidni-transport") : null,
			opacity: cs ? Number(cs.opacity) : null,
			visibility: cs ? cs.visibility : null,
			aria: strip ? strip.getAttribute("aria-hidden") : null,
			inert: strip ? strip.hasAttribute("inert") : null,
			box: strip ? box(strip) : null,
			band,
			over_band: buttons.filter((b) => inside(box(b))).length,
			buttons: buttons.map((b) => {
				const r = b.getBoundingClientRect()
				const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)
				const s = getComputedStyle(b)
				return {
					box: box(b),
					tabIndex: b.tabIndex,
					pointer: s.pointerEvents,
					label: b.getAttribute("aria-label") || "",
					focused: document.activeElement === b,
					ring: {
						style: s.outlineStyle,
						width: parseFloat(s.outlineWidth) || 0,
						color: s.outlineColor,
						focus_visible: b.matches(":focus-visible"),
					},
					hit: hit ? hit.tagName.toLowerCase() : "",
				}
			}),
			playing: (() => {
				const v = document.querySelector(".vidni .layer .picture video")
				return v ? { paused: v.paused, time: v.currentTime, duration: v.duration } : null
			})(),
			viewport: vp,
		}
	})()`
	// **the shot is the picture, not the crossing into it** (§5.6): the bed's own
	// cover is still under a half-faded layer until the 2 s has landed
	await wait_for(page, `${OPACITY_OF("video")} === 1`, "the long video's layer to land", 8000)
	await sleep(400)
	const resting = await page.eval(STRIP_STATE)
	// **the picture is unobstructed**: nothing of the transport is in the middle
	// 50% of the room's width by the middle 50% of its height — the band a person
	// is actually watching — and the strip itself is not drawn at all
	add(
		"the_video_picture_is_unobstructed",
		resting.transport === "video" && resting.opacity === 0 && resting.over_band === 0,
		`at rest the transport is "${resting.transport}" at opacity ${resting.opacity}, and ` +
			`${resting.over_band} of its ${resting.buttons.length} controls sit in the middle 50% x 50% band ` +
			`(x ${resting.band.x.toFixed(0)}–${resting.band.right.toFixed(0)}, y ${resting.band.y.toFixed(0)}–${resting.band.bottom.toFixed(0)})`,
	)
	// **and gone is gone**: not focusable (`tabIndex -1`), not read
	// (`aria-hidden`), not pressed (`pointer-events: none`, and a tap at each
	// control's own centre lands on the picture instead)
	add(
		"an_away_transport_is_not_focusable",
		resting.visibility === "hidden" &&
			resting.aria === "true" &&
			resting.inert === true &&
			resting.buttons.length === 3 &&
			resting.buttons.every((b) => b.tabIndex === -1 && b.pointer === "none" && b.hit !== "button"),
		`away is ${resting.visibility} (opacity ${resting.opacity}), aria-hidden "${resting.aria}", inert ${resting.inert}; ` +
			resting.buttons
				.map(
					(b) =>
						`[tabIndex ${b.tabIndex}, pointer-events ${b.pointer}, a tap lands on "${b.hit}"]`,
				)
				.join(", "),
	)
	await shoot("video-away", size)
	// **a gesture brings it back**: a pointer move across the picture
	await page.cmd("Input.dispatchMouseEvent", {
		type: "mouseMoved",
		x: Math.round(resting.viewport.w / 2),
		y: Math.round(resting.viewport.h / 2),
	})
	await sleep(600)
	const came = await page.eval(STRIP_STATE)
	add(
		"a_gesture_brings_the_strip_back",
		came.transport === "video" &&
			came.opacity === 1 &&
			came.visibility === "visible" &&
			came.aria === null &&
			came.buttons.length === 3 &&
			came.over_band === 0 &&
			came.buttons.every((b) => b.tabIndex === 0 && b.box.y > came.viewport.h / 2 && b.box.h >= 56),
		`after a pointer move the strip is "${came.transport}" at opacity ${came.opacity} (${came.visibility}), ` +
			`its controls at ` +
			came.buttons
				.map((b) => `${b.label} ${b.box.w.toFixed(0)}x${b.box.h.toFixed(0)} at y ${b.box.y.toFixed(0)}`)
				.join(", ") +
			` of a ${came.viewport.h}-tall room`,
	)
	// **a remote's arrow lands in it** (§1): the same keys `remote_key` walks the
	// transport with, and the 3px ring the `dpad` checkpoint built — a television
	// has no pointer, so this is the only way its controls are reached. The walk
	// is the **vertical** axis since the horizontal arrows became the timeline
	// (§7.3, `skip-key`), so a video's row is reached with `ArrowUp`.
	await page.key("ArrowUp", { keyCode: 38 })
	await sleep(200)
	const focused = await page.eval(STRIP_STATE)
	const on = focused.buttons.find((b) => b.focused)
	add(
		"the_strip_keeps_the_sofa_ring",
		!!on && on.ring.style === "solid" && on.ring.width >= 3 && on.ring.focus_visible,
		on
			? `the focused control ("${on.label}") wears ${on.ring.style} ${on.ring.width}px ${on.ring.color} (focus-visible ${on.ring.focus_visible})`
			: "no control in the strip took the focus",
	)
	await shoot("video-shown", size)
	// **it does the job**: the middle control pauses the video's own element
	// (`present_toggle`, §7.3) — and the strip **stays up while paused**, the one
	// asymmetry with playback: a picture with no controls is a room nobody can
	// start again from a remote
	await page.click(".vidni .transport .go")
	await wait_for(
		page,
		`(() => { const v = document.querySelector(".vidni .layer .picture video"); return !!v && v.paused === true })()`,
		"the video to pause from the strip's own control",
		8000,
	)
	const held = await page.eval(STRIP_STATE)
	await sleep(3600)
	const still_held = await page.eval(STRIP_STATE)
	add(
		"the_strip_pauses_the_video_and_stays",
			held.playing?.paused === true &&
			still_held.buttons.some((b) => b.label === "Play") &&
			still_held.opacity === 1 &&
			still_held.buttons.every((b) => b.tabIndex === 0),
		`a click on the middle control left the picture ${held.playing?.paused ? "paused" : "playing"} ` +
			`(${still_held.buttons.map((b) => b.label).join("/")}), and 3.6 s later the strip is ` +
			`still at opacity ${still_held.opacity} with tabIndex ${still_held.buttons.map((b) => b.tabIndex).join("/")}`,
	)
	await shoot("video-paused", size)
	// **they leave on their own**: play it again from the strip, and three
	// seconds of nothing take it away (`stage.js::STRIP_MS`)
	await page.click(".vidni .transport .go")
	await wait_for(
		page,
		`(() => { const v = document.querySelector(".vidni .layer .picture video"); return !!v && v.paused === false })()`,
		"the video to play again",
		8000,
	)
	await sleep(3800)
	const gone = await page.eval(STRIP_STATE)
	add(
		"the_strip_leaves_on_its_own",
		gone.opacity === 0 &&
			gone.visibility === "hidden" &&
			gone.buttons.every((b) => b.tabIndex === -1),
		`3.8 s after the last gesture the strip is opacity ${gone.opacity}, ${gone.visibility}, ` +
			`tabIndex ${gone.buttons.map((b) => b.tabIndex).join("/")}`,
	)
	// **and a key brings it back to a control**, not just to the glass. `ArrowUp`
	// is the walk now (the horizontal arrows are the timeline, §7.3) — so this is
	// the vertical axis doing what the horizontal one used to.
	await page.key("ArrowUp", { keyCode: 38 })
	await sleep(500)
	const keyed = await page.eval(STRIP_STATE)
	const landed = keyed.buttons.find((b) => b.focused)
	add(
		"an_arrow_brings_it_back_and_lands_on_a_control",
		keyed.opacity === 1 && !!landed && landed.ring.style === "solid" && landed.ring.width >= 3,
		keyed.opacity === 1
			? landed
				? `an arrow brought the strip back and focused "${landed.label}" (${landed.ring.style} ${landed.ring.width}px)`
				: "the strip came back but no control took the focus"
			: `an arrow left the strip at opacity ${keyed.opacity} (${keyed.visibility})`,
	)
	evidence(`video-controls-${size.name}`, {
		resting: {
			transport: resting.transport,
			opacity: resting.opacity,
			visibility: resting.visibility,
			aria: resting.aria,
			inert: resting.inert,
			over_band: resting.over_band,
			band: resting.band,
			viewport: resting.viewport,
		},
		came: { opacity: came.opacity, visibility: came.visibility, box: came.box },
		focused: on && { label: on.label, ring: on.ring },
		paused: { playing: held.playing, opacity: still_held.opacity },
		gone: { opacity: gone.opacity, visibility: gone.visibility, tabIndex: gone.buttons.map((b) => b.tabIndex) },
		keyed: landed && { label: landed.label, ring: landed.ring },
	})
	console.log(
		`[pixels]   vidni video-controls ${size.name}: at rest ${resting.transport} opacity ${resting.opacity} ` +
			`(${resting.visibility}, ${resting.over_band} controls in the middle band), a gesture took it to ` +
			`opacity ${came.opacity}, the middle control paused it and the strip stayed ` +
			`(opacity ${still_held.opacity} after 3.6 s), then left by itself (${gone.visibility}) and an arrow ` +
			`brought it back to "${landed?.label ?? "nothing"}"`,
	)

	})

	// ── a reel: rilti's queue of pictures and a track, by kind ────────
	unit("reel", ensure_session, async () => {
	// **A reel is a session whose items are pictures and notes as well as tracks**
	// (§7.3). rilti's shelf and playlists are kurji's *audio* rows, so a list of
	// pictures has no tab yet: the walk composes the queue the hand's bar reads
	// (the same store `@stores/queue`) and then casts it with the panel's own
	// **Play this** — the cue is still the hand's, sent from its own panel.
	const reel = {
		kind: "reel",
		key: "reel:the-wall",
		title: "The wall",
		artist: album.artist,
		tracks: [
			{ id: records.picture, title: "Hall", kind: "raster" },
			{ id: records.picture2, title: "Stairs", kind: "raster" },
			{ id: album.tracks[0].id, title: album.tracks[0].title, kind: "audio" },
		],
	}
	await queue_hand.eval(QUEUE(`queue.queue$.set(${JSON.stringify(reel)})`))
	// **the queue's own item is on the hand's element** (§7.13): the panel's row 2
	// says one thing, and "the queue" is what the hand holds when its element is
	// carrying the queue's own item (the id the queue handed `play` —
	// `@stores/queue`'s `departure` makes the same comparison). So the reel's first
	// item is put on the element first, exactly as pressing ▶ on a list does.
	await hold(queue_hand, { id: records.picture, kind: "raster", title: "Hall" })
	await play_this(queue_hand)
	await foreground(page)
	await wait_for(
		page,
		`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); ` +
			`return !!i && i.currentSrc.includes(${JSON.stringify(records.picture)}) && i.naturalWidth > 0 })()`,
		"the reel's first picture",
		45000,
	)
	const reel_appeared = Date.now()
	await sleep(400)
	const reel_one = await page.eval(STAGE)
	const reel_strip = await queue_hand.eval(CAST_STRIP)
	add(
		"a_reel_draws_its_first_item_by_kind",
		reel_one.mode === "image" && (reel_one.image?.src ?? "").includes(records.picture),
		`the reel's item 1 is drawn as ${reel_one.mode} (${reel_one.image?.src})`,
	)
	add(
		"a_reel_of_pictures_has_no_bed",
		reel_one.live.join(",") === "image" && reel_one.transport === "none",
		`the live layers are [${reel_one.live.join(" | ")}], transport "${reel_one.transport}"`,
	)
	add(
		"the_strip_says_where_the_reel_is",
		reel_strip?.place === "1 of 3" && reel_strip?.title === "Hall",
		`the strip says "${reel_strip?.place}" "${reel_strip?.title}"`,
	)
	// the shot is the picture, not the crossing into it (§5.6) — and the reel's
	// own clock was already read, so waiting costs the 8 s nothing
	await wait_for(page, `${OPACITY_OF("image")} === 1`, "the reel's first picture to land", 8000)
	await shoot("reel-item", size)
	// the reel moves on by itself, by kind (the 8 s hold, §7.3)
	await wait_for(
		page,
		`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); ` +
			`return !!i && i.currentSrc.includes(${JSON.stringify(records.picture2)}) && i.naturalWidth > 0 })()`,
		"the reel's second picture, by itself",
		16000,
	)
	const reel_advanced_ms = Date.now() - reel_appeared
	const reel_two = await page.eval(STAGE)
	add(
		"a_reel_plays_through_by_kind",
		(reel_two.image?.src ?? "").includes(records.picture2),
		`the reel's item 2 is ${reel_two.image?.src}`,
	)
	add(
		"the_reels_own_item_is_held_eight_seconds",
		reel_advanced_ms >= 6500 && reel_advanced_ms <= 13000,
		`the reel moved on after ${(reel_advanced_ms / 1000).toFixed(1)} s`,
	)
	// the reel is under way and the cover has faded in with it (§7.3)
	await wait_for(
		page,
		`(() => { const l = [...document.querySelectorAll(".vidni .layer")].find((l) => l.dataset.vidniMode === "image"); ` +
			`return !!l && Number(getComputedStyle(l).opacity) === 1 })()`,
		"the reel's second picture to land",
		8000,
	)
	await shoot("reel-next", size)
	// **a hand's skip moves the presentation, not only the bed** (§7.3)
	await queue_hand.eval(`document.querySelector("[data-cast-skip]")?.click()`)
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const v = document.querySelector("[data-sound]"); ` +
				`return !!v && !!v.currentSrc && v.currentSrc.includes(${JSON.stringify(album.tracks[0].id)}) && v.paused === false })()`,
			"the reel's track, after a skip",
			25000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, queue_hand)}`)
	}
	await wait_for(queue_hand, `(${CAST_STRIP})?.place === "3 of 3"`, "the strip to follow the reel's skip", 15000)
	const reel_three = await page.eval(STAGE)
	const reel_under_strip = await queue_hand.eval(CAST_STRIP)
	add(
		"a_skip_moves_the_reels_presentation",
		reel_three.mode === "sound" && reel_three.image === null,
		`after the skip the top layer is ${reel_three.mode} (the picture is ${reel_three.image ? "still up" : "gone"})`,
	)
	add(
		"the_reels_track_plays_on_the_bed",
		reel_three.bed?.paused === false && reel_three.transport === "full",
		`the bed is ${reel_three.bed?.paused ? "paused" : "playing"} on ${reel_three.bed?.src}, ` +
			`transport "${reel_three.transport}"`,
	)
	add(
		"the_strip_followed_the_reel",
		reel_under_strip?.place === "3 of 3",
		`the strip says "${reel_under_strip?.place}"`,
	)
	await shoot("reel-track", size)
	evidence(`reel-${size.name}`, {
		reel: { kind: reel.kind, key: reel.key, items: reel.tracks.map((t) => `${t.kind}:${t.title}`) },
		one: { mode: reel_one.mode, src: reel_one.image?.src, live: reel_one.live, transport: reel_one.transport },
		two: { src: reel_two.image?.src, advanced_ms: reel_advanced_ms },
		three: { mode: reel_three.mode, bed: reel_three.bed, transport: reel_three.transport },
		echo: { place: reel_strip?.place, after: reel_under_strip?.place },
	})
	console.log(
		`[pixels]   vidni reel ${size.name}: [${reel.tracks.map((t) => t.kind).join(" → ")}] ` +
			`drew ${reel_one.mode} → ${reel_two.mode ?? "image"} (${(reel_advanced_ms / 1000).toFixed(1)} s) ` +
			`→ ${reel_three.mode} on a skip ("${reel_under_strip?.place}")`,
	)

	})

	// ── take it with me: the hand adopts at the echo's position ──────
	// **Detaching's useful sibling** (§7.2): the hand carries the music out and
	// the screen goes back to its gear. `stop` is the seam D's `release`/home
	// replaces (`@stores/queue::take`).
	unit("take", ensure_session, async () => {
	// let the screen get somewhere in its track, so "at the echo's position" is a
	// number a hand can be wrong about (a take at 0:00 would pass by accident)
	await sleep(4000)
	const take_echo = await queue_hand.eval(CAST_STRIP)
	const screen_before = await page.eval(ELEMENT)
	const read_at = Date.now()
	const took = await queue_hand.eval(`(() => {
		const b = document.querySelector("[data-cast-take]")
		if (!b) return "no Take it with me on the hand's panel"
		b.click()
		return true
	})()`)
	if (took !== true) throw new Error(`the hand's panel: ${took}`)
	const press_at = Date.now()
	const taken_record = album.tracks[0].id
	try {
		await wait_for(
			queue_hand,
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && !!v.currentSrc && v.currentSrc.includes(${JSON.stringify(taken_record)}) && v.paused === false })()`,
			"the hand to take the music",
			30000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, queue_hand)}`)
	}
	// the seek follows the play by a frame; read it after that frame, not inside it
	await sleep(400)
	const taken_hand = await queue_hand.eval(ELEMENT)
	// where the screen was when the button was pressed — the echo's position, one
	// reading old, moved on by the press
	const want = Number(screen_before?.time ?? 0) + (press_at - read_at) / 1000
	add(
		"take_it_with_me_plays_at_the_echo",
		taken_hand?.paused === false && Math.abs(Number(taken_hand?.time ?? 0) - want) <= 1.5,
		`the hand is at ${Number(taken_hand?.time).toFixed(2)} s; the screen was at ` +
			`${Number(screen_before?.time).toFixed(2)} s when the button was pressed ` +
			`(want ${want.toFixed(2)} ±1.5)`,
	)
	await foreground(page)
	try {
		// **The gear is mounted for the room's whole life** (§7.3 — it is the
		// "nothing" the ring cross-fades with), so "back at its gear" is the gear
		// *up* and every layer gone, not the element's existence.
		await wait_for(
			page,
			`document.querySelector(".vidni svg.gear")?.dataset.vidniGear === "up" && !document.querySelector(".vidni .layer")`,
			"the screen back at its gear",
			20000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, queue_hand)}`)
	}
	const after_take = await page.eval(`(() => ({
		gear: document.querySelector(".vidni svg.gear")?.dataset.vidniGear === "up",
		layers: document.querySelectorAll(".vidni .layer").length,
		bed: document.querySelector("[data-sound]") ? document.querySelector("[data-sound]").currentSrc : "",
		playing: document.querySelector("[data-sound]") ? !document.querySelector("[data-sound]").paused : false,
	}))()`)
	add(
		"the_screen_is_back_at_its_gear",
		after_take.gear && after_take.layers === 0 && !after_take.playing,
		`the gear is ${after_take.gear ? "drawn" : "missing"}, ${after_take.layers} layer(s), ` +
			`the bed is ${after_take.playing ? "still playing" : "quiet"} (${after_take.bed})`,
	)
	await shoot("take", size)
	await crop(queue_hand, ".now", "take-bar", size, ctx)
	await foreground(page)
	evidence(`take-${size.name}`, {
		echo: { place: take_echo?.place, title: take_echo?.title, position: screen_before?.time },
		hand: { src: taken_hand?.src, paused: taken_hand?.paused, time: taken_hand?.time, want },
		screen: after_take,
	})
	console.log(
		`[pixels]   vidni take ${size.name}: the hand plays at ${Number(taken_hand?.time).toFixed(2)} s ` +
			`(the echo said ${take_echo?.clock}, the screen ${Number(screen_before?.time).toFixed(2)} s); ` +
			`the screen is ${after_take.gear ? "at its gear" : "not at its gear"}`,
	)


	// ── §7.12: every kind, cast from the record's own surface ───────
	// **The owner's ask** — *"let's get what should happen for any media type and
	// how the user in the hand gets to select what to cast"*. Every checkpoint
	// below opens a record **where it lives** — kurji's viewer for a picture, a
	// video, a sound and a file the box cannot read; chunk's note page for a note
	// — presses that surface's own **Present on…**, and answers the shell's one
	// picker with the screen. **Nothing here holds the record in the shell's one
	// element first**: that element is the music, and a picture in it would stop
	// the bed (§7.3). C's own checkpoints above keep the panel's road, and these
	// prove the road a person actually takes.
	//
	// The bed is re-cast first, because `take` carried the music out of the room:
	// these shots are about a picture, a note and a video **over** playing music.


	})

	// ── a picture, from kurji's viewer ──────────────────────────────
	unit("picture-on", async () => { await ensure_palm(); await ensure_surface_hand() }, async () => {
	await queue_hand.eval(QUEUE(`queue.begin_at(${JSON.stringify(album_queue(album))}, 0)`))
	await pick_device(queue_hand, SCREEN)
	await foreground(page)
	await wait_for(page, draws(album.tracks[0].id), "the bed on the album's first item again", 60000)
	const picture_on = await present_from(surface_hand, `/app/kurji/k/${records.picture}`, "picture", "picture-on-viewer")
	await foreground(page)
	try {
		await wait_for(
			page,
			`!!document.querySelector('.vidni .layer[data-vidni-layer="top"] .image')`,
			"the picture, presented from its own surface",
			45000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	await wait_for(page, top_landed("image"), "the picture's layer to land", 10000)
	const picture_on_stage = await page.eval(STAGE)
	const picture_on_strip = await surface_hand.eval(CAST_STRIP)
	const picture_on_spent = await spent(surface_hand)
	add(
		"the_pictures_own_page_names_it",
		picture_on.surface.record === records.picture && picture_on.surface.kind === "raster",
		`the picture's own press binds ${picture_on.surface.record} ` +
			`(${picture_on.surface.kind}, "${picture_on.surface.title}")`,
	)
	add(
		"the_buttons_sentence_is_the_kinds_own",
		/shows over the music until you take it down/.test(picture_on.surface.said),
		`the button promises "${picture_on.surface.said}"`,
	)
	add(
		"the_picker_names_the_record_and_what_it_will_do",
		picture_on.nom.title === "vidni-picture.png" &&
			// **one act, one word** (the surface audit): the sentence is `Cast` and
			// `cast_of().said`, with no kind in brackets
			/^Cast /.test(picture_on.nom.said) &&
			/shows over the music until you take it down/.test(picture_on.nom.said),
		`the picker says "${picture_on.nom.said}"`,
	)
	add(
		"a_picture_from_its_own_surface_lands_on_the_screen",
		picture_on_stage.mode === "image" && (picture_on_stage.image?.src ?? "").includes(records.picture),
		`the top layer is ${picture_on_stage.mode} (${picture_on_stage.image?.src})`,
	)
	add(
		"and_the_music_keeps_playing_under_it",
		picture_on_stage.bed?.paused === false && picture_on_stage.transport === "hairline",
		`the bed is ${picture_on_stage.bed?.paused ? "paused" : "playing"} on ${picture_on_stage.bed?.src}, ` +
			`transport "${picture_on_stage.transport}"`,
	)
	add(
		"the_strip_says_the_picture_is_over_the_music",
		picture_on_strip?.over === records.picture && picture_on_strip?.over_said === "a picture over the music",
		`the strip says "${picture_on_strip?.over_said}" (present "${picture_on_strip?.over}")`,
	)
	add(
		"the_nomination_is_spent_by_the_press",
		picture_on_spent,
		"the panel is the screen's, with no record waiting in it",
	)
	await shoot("picture-on", size)
	await foreground(page)
	evidence(`picture-on-${size.name}`, {
		surface: picture_on.surface,
		picker: picture_on.nom,
		mode: picture_on_stage.mode,
		src: picture_on_stage.image?.src,
		box: { w: picture_on_stage.image?.w, h: picture_on_stage.image?.h },
		viewport: picture_on_stage.viewport,
		bed: picture_on_stage.bed,
		transport: picture_on_stage.transport,
		echo: { over: picture_on_strip?.over, said: picture_on_strip?.over_said },
	})
	console.log(
		`[pixels]   vidni picture-on ${size.name}: the page pressed ${picture_on.surface.title} ` +
			`("${picture_on.nom.said}"); the screen draws ${picture_on_stage.mode} ` +
			`over a ${picture_on_stage.bed?.paused ? "PAUSED" : "playing"} bed, strip "${picture_on_strip?.over_said}"`,
	)

	})

	// ── a video, from the same viewer: it takes the screen ──────────
	unit("video-on", ensure_surface_attached, async () => {
	const video_on = await present_from(surface_hand, `/app/kurji/k/${records.clip}`, "video", "video-on-viewer")
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const v = document.querySelector('.vidni .layer .picture video'); return !!v && !!v.currentSrc })()`,
			"the video, presented from its own surface",
			45000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	await wait_for(page, top_landed("video"), "the video's layer to land", 10000)
	const video_on_stage = await page.eval(STAGE)
	const video_on_strip = await surface_hand.eval(CAST_STRIP)
	add(
		"the_videos_own_page_names_it",
		video_on.surface.kind === "video" && video_on.surface.record === records.clip,
		`the video's own press binds ${video_on.surface.record} (${video_on.surface.kind})`,
	)
	add(
		"the_picker_says_a_video_takes_the_screen",
		/takes the screen, and the music pauses until it ends/.test(said_of(video_on)),
		`the press promises "${said_of(video_on)}"`,
	)
	add(
		"a_video_from_its_own_surface_owns_the_screen",
		video_on_stage.mode === "video" &&
			video_on_stage.live.join(",") === "video" &&
			video_on_stage.transport === "video",
		`the live layers are [${video_on_stage.live.join(" | ")}], transport "${video_on_stage.transport}"`,
	)
	add(
		"and_it_pauses_the_music",
		video_on_stage.bed?.paused === true,
		`the bed's element is ${video_on_stage.bed?.paused ? "paused" : "playing"} on ${video_on_stage.bed?.src}`,
	)
	add(
		"the_strip_says_the_video_is_on_the_screen",
		video_on_strip?.over_said === "a video on the screen",
		`the strip says "${video_on_strip?.over_said}"`,
	)
	await shoot("video-on", size)
	// …and the bed comes back when the clip runs out (§7.3), so the note below
	// lands over music rather than over a pause nobody asked for
	const video_paused_at = video_on_stage.bed?.time ?? 0
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && v.paused === false })()`,
			"the bed to resume when the video from the surface ends",
			25000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	const video_on_resumed = await page.eval(STAGE)
	add(
		"the_music_resumes_when_that_video_ends",
		video_on_resumed.bed?.paused === false &&
			Math.abs((video_on_resumed.bed?.time ?? 0) - video_paused_at) <= 6,
		`the bed paused at ${video_paused_at?.toFixed(1)} s and resumed at ${video_on_resumed.bed?.time?.toFixed(1)} s`,
	)
	evidence(`video-on-${size.name}`, {
		surface: video_on.surface,
		picker: video_on.nom,
		mode: video_on_stage.mode,
		src: video_on_stage.picture?.src,
		live: video_on_stage.live,
		transport: video_on_stage.transport,
		bed: video_on_stage.bed,
		echo: { over: video_on_strip?.over, said: video_on_strip?.over_said },
		resumed: video_on_resumed.bed,
	})
	console.log(
		`[pixels]   vidni video-on ${size.name}: ${video_on_stage.mode} over ${video_on_stage.live.length} ` +
			`live layer(s), bed ${video_on_stage.bed?.paused ? "paused" : "playing"} → ` +
			`${video_on_resumed.bed?.paused ? "paused" : "playing"} at ${video_on_resumed.bed?.time?.toFixed(1)} s`,
	)

	})

	// ── a note, from chunk's own page ───────────────────────────────
	unit("note-on", ensure_surface_attached, async () => {
	const note_on = await present_from(surface_hand, `/app/chunk/edit/${records.note.id}`, "note", "note-on-page")
	await foreground(page)
	try {
		await wait_for(
			page,
			`!!document.querySelector('.vidni .layer[data-vidni-layer="top"] .note')`,
			"the note, presented from its own page",
			45000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	await wait_for(page, top_landed("note"), "the note's layer to land", 10000)
	const note_on_stage = await page.eval(STAGE)
	const note_on_strip = await surface_hand.eval(CAST_STRIP)
	const note_on_text = await page.eval(
		`(() => { const l = document.querySelector('.vidni .layer[data-vidni-layer="top"]'); return l ? l.innerText : "" })()`,
	)
	add(
		"the_note_page_binds_its_note",
		note_on.surface.record === records.note.id && note_on.surface.kind === "note",
		`the note's own press binds ${note_on.surface.record} (${note_on.surface.kind})`,
	)
	add(
		"the_picker_says_a_note_shows_until_a_hand_takes_it_down",
		/shows over the music until you take it down/.test(said_of(note_on)),
		`the press promises "${said_of(note_on)}"`,
	)
	add(
		"a_note_from_its_own_page_is_drawn_as_a_note",
		note_on_stage.mode === "note" && note_on_stage.note?.title === records.note.title,
		`the top layer is ${note_on_stage.mode} "${note_on_stage.note?.title ?? ""}"`,
	)
	add(
		"a_note_is_line_one_and_its_body_and_no_props",
		note_on_text.includes(records.note.title) &&
			note_on_text.includes(records.note.body.split("\n")[0]) &&
			!/\bid:/.test(note_on_text),
		`the note's layer says "${note_on_text.replace(/\s+/g, " ").slice(0, 120)}"`,
	)
	add(
		"and_the_music_plays_under_the_note",
		note_on_stage.bed?.paused === false && note_on_stage.transport === "hairline",
		`the bed is ${note_on_stage.bed?.paused ? "paused" : "playing"}, transport "${note_on_stage.transport}"`,
	)
	add(
		"the_strip_says_the_note_is_over_the_music",
		note_on_strip?.over === records.note.id && note_on_strip?.over_said === "a note over the music",
		`the strip says "${note_on_strip?.over_said}"`,
	)
	await shoot("note-on", size)
	await foreground(page)
	evidence(`note-on-${size.name}`, {
		surface: note_on.surface,
		picker: note_on.nom,
		mode: note_on_stage.mode,
		note: note_on_stage.note,
		text: note_on_text.slice(0, 400),
		bed: note_on_stage.bed,
		transport: note_on_stage.transport,
		echo: { over: note_on_strip?.over, said: note_on_strip?.over_said },
	})
	console.log(
		`[pixels]   vidni note-on ${size.name}: the page pressed "${note_on.surface.title}" ` +
			`("${note_on.nom.said}"); the screen draws ${note_on_stage.mode} "${note_on_stage.note?.title}" ` +
			`over a ${note_on_stage.bed?.paused ? "PAUSED" : "playing"} bed`,
	)

	})

	// ── a record the box cannot read: its id and one sentence ───────
	unit("page-on", ensure_surface_attached, async () => {
	const page_on = await present_from(surface_hand, `/app/kurji/k/${records.notebook}`, "notebook", "page-on-viewer")
	await foreground(page)
	try {
		await wait_for(
			page,
			`!!document.querySelector('.vidni .layer[data-vidni-layer="top"] .unknown')`,
			"the sentence, presented from its own surface",
			45000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	await wait_for(page, top_landed("unknown"), "the sentence's layer to land", 10000)
	const page_on_stage = await page.eval(STAGE)
	const page_on_strip = await surface_hand.eval(CAST_STRIP)
	const page_on_text = await page.eval(
		`(() => { const l = document.querySelector('.vidni .layer[data-vidni-layer="top"]'); return l ? l.innerText : "" })()`,
	)
	add(
		"the_unreadable_records_own_page_names_it",
		page_on.surface.record === records.notebook && page_on.surface.kind === "unknown",
		`the record's own press binds ${page_on.surface.record} (${page_on.surface.kind})`,
	)
	add(
		"the_picker_says_a_sentence_and_the_music_plays_on",
		/shows as its name and one sentence, and the music keeps playing/.test(said_of(page_on)),
		`the press promises "${said_of(page_on)}"`,
	)
	add(
		"an_unreadable_record_draws_no_element_at_all",
		page_on_stage.mode === "unknown" &&
			page_on_stage.live.includes("unknown") &&
			page_on_stage.image === null &&
			page_on_stage.picture === null,
		`the top layer is ${page_on_stage.mode}, image ${page_on_stage.image?.src ?? "none"}, ` +
			`video ${page_on_stage.picture?.src ?? "none"}`,
	)
	// §4's drawer: the record's id **and one sentence**
	add(
		"and_says_which_record_it_cannot_read",
		page_on_text.includes(records.notebook) && /nothing is drawn|can't tell|not a/.test(page_on_text),
		`the layer says "${page_on_text.replace(/\s+/g, " ").slice(0, 160)}"`,
	)
	add(
		"the_music_keeps_playing_under_a_sentence",
		page_on_stage.bed?.paused === false,
		`the bed's element is ${page_on_stage.bed?.paused ? "paused" : "playing"}`,
	)
	add(
		"the_strip_says_a_sentence_over_the_music",
		page_on_strip?.over_said === "a sentence over the music",
		`the strip says "${page_on_strip?.over_said}"`,
	)
	await shoot("page-on", size)
	await foreground(page)
	evidence(`page-on-${size.name}`, {
		surface: page_on.surface,
		picker: page_on.nom,
		mode: page_on_stage.mode,
		text: page_on_text.slice(0, 400),
		image: page_on_stage.image,
		picture: page_on_stage.picture,
		bed: page_on_stage.bed,
		echo: { over: page_on_strip?.over, said: page_on_strip?.over_said },
	})
	console.log(
		`[pixels]   vidni page-on ${size.name}: "${page_on_text.replace(/\s+/g, " ").slice(0, 90)}" ` +
			`with the bed ${page_on_stage.bed?.paused ? "paused" : "playing"}`,
	)

	})

	// ── a sound, from the same viewer: it takes the music's place ───
	unit("sound-on", ensure_surface_attached, async () => {
	const sound_on = await present_from(surface_hand, `/app/kurji/k/${records.voice}`, "sound", "sound-on-viewer")
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && !!v.currentSrc && v.currentSrc.includes(${JSON.stringify(records.voice)}) })()`,
			"the screen's bed, replaced by the sound from its own surface",
			45000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	await wait_for(page, top_landed("sound"), "the new bed's layer to land", 10000)
	// **The echo is a row, and a row is a beat behind the element** (§7.1): the row
	// that says "this record is the bed, and no session" arrives after the sound
	// does, so the assertions below read a settled strip — a strip one beat old is
	// the row's age, not the cast's mistake
	await wait_for(
		surface_hand,
		`(${CAST_STRIP})?.session === ""`,
		"the strip's session to clear after the sound",
		20000,
	).catch(() => {})
	const sound_on_stage = await page.eval(STAGE)
	const sound_on_strip = await surface_hand.eval(CAST_STRIP)
	add(
		"the_sounds_own_page_names_it",
		sound_on.surface.record === records.voice && sound_on.surface.kind === "audio",
		`the sound's own press binds ${sound_on.surface.record} (${sound_on.surface.kind})`,
	)
	// **a sound is the bed** (§7.3): `cast_of` says `play`, and the picker's
	// sentence says what a sound does — it is not presented over anything
	add(
		"the_picker_says_a_sound_takes_the_musics_place",
		/takes the music's place on the screen/.test(said_of(sound_on)),
		`the press promises "${said_of(sound_on)}"`,
	)
	add(
		"a_sound_from_its_own_surface_becomes_the_bed",
		sound_on_stage.mode === "sound" &&
			(sound_on_stage.bed?.src ?? "").includes(records.voice) &&
			sound_on_stage.bed?.paused === false,
		`the top layer is ${sound_on_stage.mode}, the bed ${sound_on_stage.bed?.paused ? "paused" : "playing"} ` +
			`on ${sound_on_stage.bed?.src}`,
	)
	add(
		"and_it_is_not_a_session",
		sound_on_strip?.over === "" && sound_on_strip?.session === "",
		`the strip's present is "${sound_on_strip?.over}", its session "${sound_on_strip?.session}"`,
	)
	await shoot("sound-on", size)
	await foreground(page)
	evidence(`sound-on-${size.name}`, {
		surface: sound_on.surface,
		picker: sound_on.nom,
		mode: sound_on_stage.mode,
		bed: sound_on_stage.bed,
		echo: { over: sound_on_strip?.over, session: sound_on_strip?.session, said: sound_on_strip?.over_said },
	})
	console.log(
		`[pixels]   vidni sound-on ${size.name}: the page's "${sound_on.surface.said}" made ` +
			`${records.voice} the bed (${sound_on_stage.bed?.paused ? "paused" : "playing"}), ` +
			`strip present "${sound_on_strip?.over}"`,
	)

	})

	// ── a sound written into a note's body ─────────────────────────
	// **A record inside someone else's words** (§7.12, §7.13): the note's own page
	// dresses its body with the house's strip (`@utils/media_html`, handed
	// `Player`), and **the strip is a transport and nothing more** — a note body
	// gets no act. The page's own square door is the note's press, and the body's
	// sound does not take it away from the note.
	// The preview pane is a device setting (`explicit_preview`, off by default), so
	// the press that opens it is the pane's own door.
	unit("sound-in-a-note", ensure_surface_attached, async () => {
	await spa_goto(surface_hand, `/app/chunk/edit/${records.sound_note.id}`)
	try {
		await wait_for(surface_hand, `!!document.querySelector(".preview-btn")`, "the note's preview door", 60000)
		await surface_hand.eval(`document.querySelector(".preview-btn").click()`)
		await wait_for(
			surface_hand,
			`!!document.querySelector('[data-media-view] [data-play="player"] button.go')`,
			"the strip the body's sound is dressed with",
			30000,
		)
	} catch (e) {
		const said = await surface_hand
			.eval(
				`(() => ({
					text: document.body.innerText.slice(0, 300),
					subject: ${SUBJECT},
					strips: document.querySelectorAll("[data-media-view]").length,
					errors: (window.__errors || []).slice(0, 6),
				}))()`,
			)
			.catch(() => "(no page)")
		throw new Error(`${e.message}\n--- the note's page: ${JSON.stringify(said)}`)
	}
	// **The note's own press is the page's** (`docs/vidni.md` §7.12, §7.13): a
	// sound written into a body is drawn by the house's strip and **gets no act**
	// (the owner: a note body gets no act) — the editor's one square door binds
	// the note, and playing the body's sound does not change what the page will
	// cast. This is the reverse of what the deleted `CastSubject.svelte` used to
	// claim, and the reverse is the design.
	const body_before = await surface_hand.eval(SUBJECT)
	add(
		"a_note_s_page_presses_its_note",
		body_before?.record === records.sound_note.id && body_before?.kind === "note",
		`the note's own press binds ${body_before?.record} (${body_before?.kind})`,
	)
	const acts_in_body = await surface_hand.eval(
		`document.querySelectorAll('[data-media-view] [data-cast-page]').length`,
	)
	add(
		"a_sound_in_a_notes_body_gets_no_act_of_its_own",
		acts_in_body === 0,
		`the body carries ${acts_in_body} cast button(s)`,
	)
	await surface_hand.eval(`document.querySelector('[data-media-view] [data-play="player"] button.go').click()`)
	await sleep(1500)
	const body_after = await surface_hand.eval(SUBJECT)
	add(
		"and_playing_it_leaves_the_page_s_press_on_the_note",
		body_after?.record === records.sound_note.id && body_after?.kind === "note",
		`after the body's sound plays the press still binds ${body_after?.record} (${body_after?.kind})`,
	)
	// **the press sends the note**, rendered, over the bed (§7.3's present channel)
	await press_page(surface_hand)
	await foreground(page)
	try {
		await wait_for(
			page,
			note_up(records.sound_note.title),
			"the note, one press after the page bound it",
			30000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	const body_note = await page.eval(STAGE)
	add(
		"the_note_from_a_body_s_page_is_drawn_as_a_note",
		body_note.mode === "note" && (body_note.note?.title ?? "") === records.sound_note.title,
		`the top layer is ${body_note.mode} "${body_note.note?.title ?? ""}"`,
	)
	evidence(`sound-in-a-note-${size.name}`, {
		before: body_before,
		after: body_after,
		actions_in_body: acts_in_body,
		mode: body_note.mode,
	})
	console.log(
		`[pixels]   vidni sound-in-a-note ${size.name}: the body's strip carries no act (${acts_in_body}); ` +
			`the page's press stayed on ${body_after?.record} and the wall drew ${body_note.mode}`,
	)

	// ── §7.12's second half: the note rendered, live, and fitted ───────
	// The owner's first finding: a note on a wall is not raw markdown, it changes
	// while it is up, and a body taller than the room crawls. Each is its own
	// checkpoint, driven from a page's own press as everything above.

	})

	// ── rendered: the preview's own policy, on the wall ─────────────
	unit("rendered", ensure_surface_attached, async () => {
	await present_from(surface_hand, `/app/chunk/edit/${records.rich_note.id}`, "note", "rendered-page")
	await foreground(page)
	try {
		await wait_for(page, note_up(records.rich_note.title), "the rendered note's layer to land", 20000)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	const rendered = await page.eval(`(() => {
		const l = document.querySelector('.vidni .layer[data-vidni-layer="top"] .note')
		if (!l) return null
		const words = (sel) => [...l.querySelectorAll(sel)].map((el) => (el.textContent ?? "").trim())
		return {
			h2: words("h2"),
			strong: words("strong"),
			li: words("li"),
			a: [...l.querySelectorAll("a")].map((el) => ({ words: (el.textContent ?? "").trim(), href: el.getAttribute("href") ?? "" })),
			body: l.querySelector("[data-note-body]")?.innerText.replace(/\\s+/g, " ").trim() ?? "",
			literal: (l.textContent ?? "").includes("##"),
		}
	})()`)
	add(
		"a_note_is_drawn_rendered_not_as_markdown",
		(rendered?.h2.length ?? 0) > 0 &&
			(rendered?.strong.length ?? 0) > 0 &&
			(rendered?.li.length ?? 0) >= 3 &&
			(rendered?.a.length ?? 0) > 0,
		`the note drew h2 ${JSON.stringify(rendered?.h2)}, strong ${JSON.stringify(rendered?.strong)}, ` +
			`${rendered?.li.length} li, ${rendered?.a.length} link(s) ${JSON.stringify(rendered?.a)}`,
	)
	add(
		"and_no_markdown_characters_are_left_on_the_wall",
		rendered?.literal === false,
		`the layer's text ${rendered?.literal ? "still holds '##'" : "holds no '##'"} — ` +
			`"${rendered?.body?.slice(0, 100)}"`,
	)
	await shoot("rendered", size)
	evidence(`rendered-${size.name}`, { h2: rendered?.h2, strong: rendered?.strong, li: rendered?.li, a: rendered?.a, body: rendered?.body })
	console.log(
		`[pixels]   vidni rendered ${size.name}: h2 ${JSON.stringify(rendered?.h2)} ` +
			`${rendered?.li.length} li, ${rendered?.a.length} link(s), no '##' on the wall`,
	)

	})

	// ── live: a write while it is up redraws the wall ────────────────
	unit("live", present_rich_note, async () => {
	const live_body =
		"## The desk, after the power\n\n" +
		"**The lamp came back** at 2:14, and the [hall door](/app/chunk) was shut for the night. " +
		"The kettle was cold and the radio was playing the shipping forecast.\n\n" +
		"- the kettle\n- the radio\n- the list on the fridge\n"
	const wrote = await fetch(`${base}/chunk/chunks`, {
		method: "PUT",
		headers: { cookie: `auth=${ctx.token}`, "content-type": "application/json" },
		body: JSON.stringify({
			id: records.rich_note.id,
			value: `# ${records.rich_note.title}\n\n${live_body}\n\nid: ${records.rich_note.id}\n`,
		}),
	})
	if (!wrote.ok) throw new Error(`writing to the presented note: ${wrote.status} ${await wrote.text()}`)
	try {
		// **no reload, no recast**: the screen's own `chunks/{id}` subscription
		// re-reads the note and the wall redraws
		await wait_for(
			page,
			`(() => { const l = document.querySelector('.vidni .layer[data-vidni-layer="top"] .note'); return !!l && l.innerText.includes("shipping forecast") })()`,
			"the wall to redraw with the note's new words",
			20000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	const live_text = await page.eval(
		`(() => { const l = document.querySelector('.vidni .layer[data-vidni-layer="top"] .note'); return l ? l.innerText.replace(/\\s+/g, " ").trim() : "" })()`,
	)
	const live_echo = await surface_hand.eval(CAST_STRIP)
	add(
		"a_note_edited_while_it_is_up_redraws_on_the_wall",
		live_text.includes("shipping forecast") && !live_text.includes("still open"),
		`the wall now says "${live_text.slice(0, 140)}"`,
	)
	add(
		"and_it_is_the_same_cast",
		live_echo?.over === records.rich_note.id,
		`the echo's present is still "${live_echo?.over}"`,
	)
	await shoot("live", size)
	evidence(`live-${size.name}`, { text: live_text.slice(0, 400), echo: live_echo?.over })
	console.log(
		`[pixels]   vidni live ${size.name}: the wall redrew to "${live_text.slice(0, 80)}" ` +
			`with the echo still on ${live_echo?.over}`,
	)

	})

	// ── scroll: a body taller than the room crawls, then holds ───────
	unit("scroll", ensure_surface_attached, async () => {
	// **A crawl is an animation, so this checkpoint asks for motion.** `cdp.mjs`
	// opens every page at `prefers-reduced-motion: reduce` and `Note.svelte` honours
	// it — a reduced-motion note is **cut**, not crawled (`data-note-plain="cut"`),
	// which is that note's own promise and not a bug for this checkpoint to find.
	// The full walk was only ever green here because `present-note` (earlier, and
	// about the note over a bed) turns motion on and nothing turns it back off; a
	// cold `--only scroll` inherited the lane's cut and sat at `top: 0` of 801 px
	// with the plan right all along. So the unit says its own word — **before** the
	// layer arrives, because the note measures and plans on mount and a plan that
	// is already standing is not restarted.
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "no-preference" }],
	})
	const long_for_size = size.phone ? records.short_note : records.long_note
	await present_from(surface_hand, `/app/chunk/edit/${long_for_size.id}`, "long note", "scroll-page")
	await foreground(page)
	try {
		// **the note's own title, and its own plan**: a note taller than the room
		// must have measured itself as one before anything is read off it
		await wait_for(
			page,
			`(() => {
				const l = document.querySelector('.vidni .layer[data-vidni-layer="top"] .note')
				const h = l?.querySelector('[data-note-body]')
				if (!h) return false
				const t = l.querySelector('[data-note-title]')?.textContent.trim() ?? ""
				return t === ${JSON.stringify(long_for_size.title)} && h.getAttribute("data-note") === "scroll"
			})()`,
			"the long note's layer to land, planned as a crawl",
			20000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	const SCROLL = `(() => {
		const h = document.querySelector('.vidni .layer[data-vidni-layer="top"] .note [data-note-body]')
		return h ? {
			top: h.scrollTop,
			max: h.scrollHeight - h.clientHeight,
			plan: Number(h.getAttribute("data-note-distance")),
			state: h.getAttribute("data-note"),
			motion: h.getAttribute("data-note-plain"),
		} : null
	})()`
	const scroll_a = await page.eval(SCROLL)
	add(
		"and_the_room_s_own_plan_is_the_distance_the_body_can_travel",
		scroll_a?.plan === scroll_a?.max && scroll_a?.plan > 0,
		`the room planned ${scroll_a?.plan} px and the body's own extent is ${scroll_a?.max} px ` +
			`(${scroll_a?.state}/${scroll_a?.motion})`,
	)
	await sleep(4000)
	const scroll_b = await page.eval(SCROLL)
	add(
		"a_long_note_crawls_down_the_room",
		// a short enough crawl can reach its last line inside the four seconds this
		// waits, which is the crawl *having happened* — the checkpoint below is the
		// one that says it stops there
		scroll_a?.state === "scroll" && (scroll_b.top > scroll_a.top || scroll_b.top >= scroll_b.max - 1),
		`the body's top went ${scroll_a?.top} → ${scroll_b?.top} px of ${scroll_b?.max} ` +
			`(${scroll_a?.state}/${scroll_a?.motion})`,
	)
	try {
		await wait_for(
			page,
			`(() => { const h = document.querySelector('.vidni .layer[data-vidni-layer="top"] .note [data-note-body]'); return !!h && h.scrollTop >= h.scrollHeight - h.clientHeight - 1 })()`,
			"the note's crawl to reach its last line",
			90000,
		)
	} catch (e) {
		throw new Error(
			`${e.message}\n--- the crawl stood at: ${JSON.stringify(await page.eval(SCROLL))} ` +
				`(began ${JSON.stringify(scroll_a)}, 4 s in ${JSON.stringify(scroll_b)})\n` +
				`${await where(page, surface_hand)}`,
		)
	}
	// **the last line, then the hold**: the wait above lands on the frame the crawl
	// is *one pixel* short of its end (a frame late is what the clamp is for), so
	// the end is read after one beat of it — the claim is that it stops there, and
	// a sample taken mid-arrival would say it stopped a pixel early
	await sleep(700)
	const scroll_end = await page.eval(SCROLL)
	await sleep(1500)
	const scroll_held = await page.eval(SCROLL)
	add(
		"and_it_holds_at_the_end",
		scroll_end.top >= scroll_end.max - 1 && scroll_held.top === scroll_end.top,
		`it stopped at ${scroll_end.top} of ${scroll_end.max} px, still ${scroll_held.top} 1.5 s later`,
	)
	await shoot("scroll", size)
	evidence(`scroll-${size.name}`, { mid: scroll_b, end: scroll_end, held: scroll_held, note: long_for_size.id })
	console.log(
		`[pixels]   vidni scroll ${size.name}: the body crawled ${scroll_a?.top} → ${scroll_end?.top} ` +
			`of ${scroll_end?.max} px and held`,
	)

	})

	// ── the page's press: one press, the screen you were on, no per-item button ──
	unit("corner", present_note_on_surface, async () => {
	// the hand is on the screen it cast to above; the note's own page binds the
	// note, and one press on its button puts it up — no picker, no nomination
	await spa_goto(surface_hand, `/app/chunk/edit/${records.note.id}`)
	try {
		await wait_for(
			surface_hand,
			`(${SUBJECT})?.record === ${JSON.stringify(records.note.id)}`,
			"the note's own press",
			60000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	const per_item = await surface_hand.eval(`document.querySelectorAll("[data-present-on]").length`)
	const nominated = await surface_hand.eval(`!!document.querySelector("[data-cast-nomination]")`)
	// **The press's own frame is watched, not sampled** (§7.12). A regression here
	// opens the card's *picker* — the branch that draws `[data-cast-nomination]` and
	// clears `data-cast-device` (a hand with no screen) — and then may still send, so
	// a picker that shows for one socket ack is the same regression as one that
	// stays. Both witnesses are therefore taken around the press itself: did the card
	// ever draw a question, and is it still the screen's. (Reading only
	// `[data-cast-nomination]` *after* the echo, as this checkpoint used to, could
	// never come back true for a hand that has a screen: the element is not drawn in
	// the branch that hand gets, so the proof by name was green by construction —
	// found 2026-11-24 while making it fail.)
	await surface_hand.eval(`(() => {
		const seen = { nomination: !!document.querySelector("[data-cast-nomination]") }
		const look = () => { if (document.querySelector("[data-cast-nomination]")) seen.nomination = true }
		seen.observer = new MutationObserver(look)
		seen.observer.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true })
		window.__cast_press = seen
		return true
	})()`)
	await press_page(surface_hand)
	await foreground(page)
	const asked = await surface_hand.eval(`(() => {
		const s = window.__cast_press
		s?.observer?.disconnect()
		const c = document.querySelector("[data-cast-card]")
		return {
			nomination: !!s?.nomination,
			card: !!c,
			device: c?.getAttribute("data-cast-device") ?? "",
			attached: c?.getAttribute("data-cast-attached") ?? "",
		}
	})()`)
	// **The note and the echo are the same claim's other two facts**, so a press
	// that asked and never sent reports its name instead of timing out over it.
	const landed = await wait_for(
		page,
		`(() => { const l = document.querySelector('.vidni .layer[data-vidni-layer="top"] .note'); return !!l && l.innerText.includes(${JSON.stringify(records.note.title)}) })()`,
		"the note, one press after the page bound it",
		25000,
	)
		.then(() => "")
		.catch((e) => e.message)
	// **A person presses the sound slot for the screen's own words** (the surface
	// audit): a pick closes the card, and the echo is read through its door — not a
	// card left standing over the page they cast from.
	if (!landed) await open_cast(surface_hand)
	const corner_echo = landed
		? null
		: await (async () => {
				// the wall is the screen's; the **echo** is the screen's second half, and it
				// lands a socket round trip later — so the strip is what this waits on, not
				// the layer (a cast that never echoed is a cast a hand cannot read)
				try {
					await wait_for(
						surface_hand,
						`(${CAST_STRIP})?.over === ${JSON.stringify(records.note.id)}`,
						"the echo to name the note the press cast",
						20000,
					)
				} catch (e) {
					return null
				}
				return surface_hand.eval(CAST_STRIP)
			})()
	// **The claim**: one press sent the note to the screen this hand was on, and it
	// asked nothing on the way.
	add(
		"one_press_on_the_page_puts_the_note_on_a_screen",
		nominated === false &&
			asked.nomination === false &&
			(!asked.card || asked.device === SCREEN) &&
			landed === "" &&
			corner_echo?.over === records.note.id,
		`the echo's present is "${corner_echo?.over}"; the press asked no question ` +
			`(nomination ${nominated} → ${asked.nomination}) and the card stayed the screen's ` +
			`(device "${asked.device}", attached ${asked.attached}); ` +
			(landed === "" ? "the note landed" : `the note did not land: ${landed}`),
	)
	// (the two readings above are the witness; nothing is read off the card again
	// after the echo, because a card that asked and was spent would be gone by then)
	// **One throw is left in this unit's body: the colour of the card's own press at
	// the top (a precondition). The claim's four facts are above, so each failure
	// is reported by name at the end of the size's walk.
	add(
		"and_no_per_item_present_button_is_left_on_the_page",
		per_item === 0,
		`the note's page holds ${per_item} per-item cast button(s)`,
	)
	await shoot("corner", size)
	evidence(`corner-${size.name}`, {
		subject: await surface_hand.eval(SUBJECT),
		echo: corner_echo?.over,
		per_item,
		asked,
	})
	console.log(
		`[pixels]   vidni corner ${size.name}: one press, the note on the screen (${corner_echo?.over}); ` +
			`the card is ${asked.device ? `the screen's (${asked.device})` : "a picker"}, ` +
			`${per_item} per-item button(s)`,
	)

	// **The cleanup, not a claim** — and it must not be able to fail the walk.
	// One `stop` from the hand whose record is up: `stop` is *release to its home*
	// (§7.5), so the room lands on its pin when it has one and on its gear when it
	// has none. A box whose `stage` row still names a pin for this device — a
	// previous `--only` run's `home-after-cast`, inside `STAGE_FRESH_MS` — draws
	// that pin, which is the right answer and not a leftover; and a walk that has
	// to be at the gear for `pose-idle` below is taken there by that checkpoint's
	// own setup (`ensure_gear` reloads). So this waits for the note to be down and
	// says a line if it is not, instead of throwing.
	// one press on the panel's **Stop** — and, if the panel's own `busy` latch is
	// still up from the cast (a write whose ack is slow under a loaded machine),
	// the press is made again once it clears.
	const press_stop = () =>
		surface_hand.eval(`(() => {
			const b = [...document.querySelectorAll(".cast .acts button")].find((b) => b.textContent.trim() === "Stop")
			if (!b) return "no Stop on the panel"
			if (b.disabled) return "disabled"
			b.click()
			return true
		})()`)
	let stop_said = await press_stop()
	for (let i = 0; i < 6 && stop_said !== true; i++) {
		await sleep(2000)
		stop_said = await press_stop()
	}
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const l = document.querySelector('.vidni .layer[data-vidni-layer="top"]'); return !l || l.dataset.vidniMode !== "note" })()`,
			"the note down after §7.12",
			20000,
		)
	} catch (e) {
		console.log(
			`[pixels]   vidni corner ${size.name}: the note was still up after Stop ` +
				`(${stop_said}) — left to pose-idle's own setup: ${e.message}`,
		)
	}

	})

	// ── §7.10: the idle screen's own way back ───────────────────────
	// **The owner's one-way door, closed on the device itself** (§7.10): the
	// screen is at its gear (`take` left it there), a hold on that gear opens
	// the sheet, and *Switch to hand* writes this tab's own word and takes the
	// load that applies it — the shell comes back with its island and the gear
	// is gone. **A browser tab is the honest test**: same origin, no app bridge,
	// so the word is `localStorage`'s and nothing else's.
	unit("pose-idle", ensure_gear, async () => {
	// The lane's other pages share this origin's `localStorage`, and a hand's
	// boot left `hand` there. This page is a screen, so its word is `screen`:
	// written here so the checkpoint watches the *sheet* change it, not a
	// sibling page's boot script.
	await page.eval(`localStorage.setItem("talebox:pose", "screen")`)
	const idle_word_before = await page.eval(`localStorage.getItem("talebox:pose")`)
	// remove the lane's boot word: the reload must take what the sheet wrote (§1)
	if (boot?.identifier)
		await page.cmd("Page.removeScriptToEvaluateOnNewDocument", { identifier: boot.identifier })
	await foreground(page)
	const idle_vp = await page.eval(`({ w: innerWidth, h: innerHeight })`)
	await hold_at(page, Math.round(idle_vp.w / 2), Math.round(idle_vp.h / 2))
	try {
		await wait_for(page, `!!document.querySelector("[data-vidni-sheet]")`, "the sheet never came up", 6000)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, hand)}`)
	}
	const idle_sheet = await page.eval(SHEET)
	add(
		"the_idle_gear_opens_the_sheet",
		idle_sheet.up && idle_sheet.said === "This device is a screen" && idle_sheet.act === "Switch to hand",
		`the sheet says "${idle_sheet.said}" / "${idle_sheet.act}" over the gear`,
	)
	await shoot("pose-idle-sheet", size)
	const idle_reload = page.conn.once("Page.loadEventFired", page.sessionId, 30000)
	await page.click("[data-vidni-switch]")
	// a load that never comes is the checkpoint's own named failure below, not
	// an unnamed 30 s page-event timeout
	await idle_reload.catch(() => {})
	try {
		await wait_for(
			page,
			`(() => {
				const island = document.getElementById("island")
				return !document.body.hasAttribute("data-vidni") &&
					!!island && getComputedStyle(island).display !== "none" &&
					!!document.querySelector("#island > *") &&
					!document.querySelector(".vidni svg.gear")
			})()`,
			"the shell did not come back",
			20000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, hand)}`)
	}
	const idle_back = await page.eval(`(() => ({
		word: localStorage.getItem("talebox:pose"),
		vidni: document.body.hasAttribute("data-vidni"),
		gear: !!document.querySelector(".vidni svg.gear"),
		island: getComputedStyle(document.getElementById("island")).display,
		mounted: !!document.querySelector("#island > *"),
	}))()`)
	add(
		"the_idle_screen_comes_back_as_a_hand",
		idle_word_before === "screen" && idle_back.word === "hand" && !idle_back.vidni && !idle_back.gear && idle_back.island !== "none" && idle_back.mounted,
		`the word was ${idle_word_before} and is ${idle_back.word}; data-vidni ${idle_back.vidni}, ` +
			`gear ${idle_back.gear}, #island ${idle_back.island} (mounted ${idle_back.mounted})`,
	)
	await shoot("pose-idle-back", size)
	evidence(`pose-idle-${size.name}`, {
		sheet: { said: idle_sheet.said, act: idle_sheet.act, role: idle_sheet.role, close: idle_sheet.close, style: idle_sheet.style },
		word: { before: idle_word_before, after: idle_back.word },
		shell: idle_back,
	})
	console.log(
		`[pixels]   vidni pose-idle ${size.name}: the sheet said "${idle_sheet.said}" / "${idle_sheet.act}"; ` +
			`the word went ${idle_word_before} → ${idle_back.word}; #island ${idle_back.island}, gear ${idle_back.gear}`,
	)

	})

	// ── §7.10: from a hand, a `pose` cue turns a screen ──────────────
	// **The road to a television you cannot reach** (§7.10): a *second* screen
	// page echoes its own `stage`, the hand's picker lists its row with
	// **Switch to hand** beside the pick, and a real press on that action sends
	// one `pose` cue — the device answers by writing its own word. The spare's
	// boot script is removed first, so the reload takes that word (§1).
	unit("pose-cue", ensure_second_hand, async () => {
	const POSE = `nunup-${size.width > 1700 ? "dubup" : "dubut"}-${size.width}`
	const spare = await open_page(ctx.browser)
	await spare.set_viewport(size)
	const spare_boot = await be(spare, { device: POSE, screen: true })
	await spare.goto(`${base}/app`)
	await wait_for(spare, `!!document.querySelector(".vidni svg.gear")`, "the spare screen's gear")
	if (spare_boot?.identifier)
		await spare.cmd("Page.removeScriptToEvaluateOnNewDocument", { identifier: spare_boot.identifier })
	await foreground(hand2)
	await open_cast(hand2)
	if (await hand2.eval(`!!document.querySelector(".cast .acts")`)) {
		await open_more(hand2)
		await hand2.eval(`document.querySelector(".cast .another").click()`)
	}
	await wait_for(
		hand2,
		`!!document.querySelector('[data-cast-screen="${POSE}"]')`,
		`the picker's row for ${POSE}`,
		20000,
	)
	const pose_row = await hand2.eval(`(() => {
		const r = document.querySelector('[data-cast-screen="${POSE}"]')
		const b = r?.querySelector("[data-cast-pose]")
		return { row: !!r, name: r?.querySelector(".name")?.textContent.trim() ?? "", act: b?.textContent.trim() ?? "", title: b?.getAttribute("title") ?? "" }
	})()`)
	add(
		"the_picker_row_offers_the_way_back",
		pose_row.row && pose_row.act === "Switch to hand",
		`the row for ${pose_row.name || POSE} offers "${pose_row.act}" (${pose_row.title})`,
	)
	await crop(hand2, ".cast .picker", "pose-cue-picker", size, ctx)
	const spare_word_before = await spare.eval(`localStorage.getItem("talebox:pose")`)
	const spare_reload = spare.conn.once("Page.loadEventFired", spare.sessionId, 30000)
	const pressed = await hand2.eval(`(() => {
		const r = document.querySelector('[data-cast-screen="${POSE}"]')
		const b = r?.querySelector("[data-cast-pose]")
		if (!b) return "the row has no Switch to hand"
		b.click()
		return true
	})()`)
	if (pressed !== true) throw new Error(`the picker's row: ${pressed}`)
	// as above: the named failure is "the screen did not turn" (`wait_for`), not
	// a page-event timeout that says where the walk was waiting rather than
	// what the screen refused
	await spare_reload.catch(() => {})
	try {
		await wait_for(
			spare,
			`(() => {
				const island = document.getElementById("island")
				return !document.body.hasAttribute("data-vidni") &&
					!!island && getComputedStyle(island).display !== "none" &&
					!!document.querySelector("#island > *") &&
					!document.querySelector(".vidni svg.gear")
			})()`,
			"the screen did not turn",
			20000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(spare, hand2)}`)
	}
	const spare_back = await spare.eval(`(() => ({
		word: localStorage.getItem("talebox:pose"),
		vidni: document.body.hasAttribute("data-vidni"),
		gear: !!document.querySelector(".vidni svg.gear"),
		island: getComputedStyle(document.getElementById("island")).display,
		mounted: !!document.querySelector("#island > *"),
	}))()`)
	const pose_cue = cue_row(hand2, POSE)
	add(
		"a_pose_cue_turns_the_screen",
		spare_word_before === "screen" && spare_back.word === "hand" && !spare_back.vidni && !spare_back.gear && spare_back.mounted,
		`${POSE}: the word was ${spare_word_before} and is ${spare_back.word}; ` +
			`data-vidni ${spare_back.vidni}, gear ${spare_back.gear}, #island mounted ${spare_back.mounted}`,
	)
	add(
		"the_pose_cue_is_the_hand_asking",
		pose_cue?.verb === "pose" && pose_cue?.pose === "hand" && !!pose_cue?.from,
		`the cue on the socket is ${JSON.stringify(pose_cue)}`,
	)
	await crop(spare, "#island", "pose-cue", size, ctx)
	evidence(`pose-cue-${size.name}`, {
		device: POSE,
		row: pose_row,
		cue: pose_cue,
		word: { before: spare_word_before, after: spare_back.word },
		shell: spare_back,
	})
	console.log(
		`[pixels]   vidni pose-cue ${size.name}: the row offered "${pose_row.act}", the cue was ` +
			`${pose_cue?.verb}:${pose_cue?.pose} from ${pose_cue?.from}; ${POSE}'s word ` +
			`went ${spare_word_before} → ${spare_back.word}`,
	)

	// leave the screen forward for the next size's boot: a hand its walk brought
	// to the front would leave the next size's page a background tab, whose
	// `requestAnimationFrame` never runs
	await foreground(page)

	})

	// ── background: a screen nobody is looking at still obeys ──────────
	// The owner's report (2026-11-21): a hand starts a track and its bar keeps
	// saying the old one "until it randomly syncs when the window is focused",
	// and focusing a GTK screen replays the last cue. Three cells, because there
	// are three different promises: the screen *obeys* while hidden, the bar
	// draws the screen's **echo** (with the request visibly in flight) rather
	// than the hand's own queue, and the focus edge **refreshes — it never
	// replays** a command.
	unit("background", ensure_second_hand, async () => {
	// **This tab was turned into a hand by `pose-idle`** (§7.10's own purpose: the
	// word went screen → hand and the tab took the load that applies it). Every
	// step from here is a screen's, so the device's boot word is re-armed and the
	// tab loads again — the same door, backwards.
	await bg_scenario({ to: 0 })
	// **nobody is looking at either page**: a third target takes the foreground,
	// so the screen and the casting hand are background tabs from here
	await foreground(hand2)
	await sleep(600)
	const bg_t0 = Date.now()
	bg_obeyed = null
	await bg_hand.eval(`document.querySelector("[data-cast-skip]")?.click()`)
	try {
		await wait_for(bg_hand, `(${CAST_STRIP})?.place === "2 of 3"`, "the echo of the skip", 15000)
		bg_obeyed = Date.now() - bg_t0
	} catch (e) {
		throw new Error(`a backgrounded screen did not obey\n${await where(page, bg_hand)}`)
	}
	add(
		"a_backgrounded_screen_obeys_within_the_bound",
		bg_obeyed !== null && bg_obeyed <= 1500,
		`the echo named item 2 in ${bg_obeyed} ms (the bound is 1500)`,
	)
	// **The screen is still *playing* while nobody is looking** — the owner's
	// worry is a screen that stops when nobody watches it, and the honest witness
	// of that is **the element's own clock**, not the echo's. The echoed
	// `position` is a *row's age*, twice over: it is written at the skip's own
	// instant — before the new item has a clock — and it is written again only on
	// `screens.js::watch`'s `setInterval(2000)` beat, which a hidden tab's timers
	// are Chromium's to throttle. So `0:00 / 2:00` on the strip is a fact about a
	// beat or a fetch, and a cell that reads only it cannot tell "the screen
	// stopped" from "nobody asked it lately". Both witnesses are read here — the
	// element's `currentTime`/`paused` off `[data-sound]`, the echoed `position`
	// off the hand's strip — and the run prints both, whichever of them moved.
	const witness = async () => ({
		el: await page.eval(ELEMENT),
		echo: await bg_hand.eval(CAST_STRIP),
		hidden: await page.eval("document.hidden"),
		// the device's own wish (`@stores/background`; ON unless the person turned
		// it off): `@stores/sound`'s `gate` pauses a hidden page's element **only**
		// when this is off, so a paused element here would name the rule that did it
		wish: await page.eval(
			`(() => { try { return localStorage.getItem("tavla:background") } catch (e) { return "(no store)" } })()`,
		),
	})
	const secs = (t) => (t == null ? "–" : `${Number(t).toFixed(2)} s`)
	// **The sample must sit inside playback, not inside the `load`.** The skip's
	// echo names item 2 at once (221 ms above) while that item's own bytes are
	// still coming to a hidden tab, so the row reads `0:00 / 2:00` for as long as
	// the fetch takes — and a 2.4 s window opened there measures the fetch, not a
	// screen that stops when nobody watches. The element is asked to be *running*
	// first (`!paused && currentTime > 0.2`), which is the same fact the cells
	// below are about; how long that took is printed, because it is the window
	// the old cell was sampling blind.
	const bg_start_t0 = Date.now()
	try {
		await wait_for(
			page,
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && !v.paused && v.currentTime > 0.2 })()`,
			"the hidden screen's element to run",
			20000,
		)
		bg_start = Date.now() - bg_start_t0
	} catch (e) {
		bg_start = null
	}
	bg_a = await witness()
	await sleep(2400)
	bg_b = await witness()
	bg_ran = Number(bg_b.el?.time ?? 0) - Number(bg_a.el?.time ?? 0)
	add(
		"the_background_clock_still_advances",
		!!bg_a.el && !!bg_b.el && bg_a.el.paused === false && bg_b.el.paused === false && bg_ran > 1.5,
		`the hidden screen's element ran ${secs(bg_a.el?.time)} → ${secs(bg_b.el?.time)} in 2.4 s ` +
			`(paused ${bg_a.el?.paused}/${bg_b.el?.paused}, hidden ${bg_a.hidden}/${bg_b.hidden}, ` +
			`started ${bg_start ?? "never"} ms after the skip's echo); ` +
			`the echo carried "${bg_a.echo?.clock}" → "${bg_b.echo?.clock}"`,
	)
	// **…and the echo still arrives at all** — not on time, which is why this is a
	// second cell: **one new beat since the sample above**, inside a window wide
	// enough that a throttled timer is still an answer. A strip that never moves
	// while the element runs is a hand told a stale second forever; that is the
	// failure left here, and it is not the cell above's.
	bg_beat = null
	const bg_beat_t0 = Date.now()
	const bg_from = seconds_of(bg_b.echo?.clock) ?? seconds_of(bg_a.echo?.clock) ?? 0
	try {
		await wait_for(
			bg_hand,
			`(() => { const m = /^(\\d+):(\\d{2}) \\/ (\\d+):(\\d{2})$/.exec((${CAST_STRIP})?.clock ?? ""); ` +
				`return !!m && Number(m[1]) * 60 + Number(m[2]) > ${bg_from} })()`,
			"the hidden screen's next echo",
			30000,
		)
		bg_beat = Date.now() - bg_beat_t0
	} catch (e) {
		bg_beat = null
	}
	bg_echo_c = await bg_hand.eval(CAST_STRIP)
	add(
		"the_background_echo_still_arrives",
		bg_beat !== null,
		`the echo's clock went "${bg_b.echo?.clock}" → "${bg_echo_c?.clock}" ` +
			`(${bg_beat ?? "no"} ms after the 2.4 s sample; the window is 30000 — a hidden tab's beat is Chromium's to be late)`,
	)
	await foreground(page)
	await shoot("background", size)

	})

	// ── the bar is the echo; the request is in flight beside it ────────
	unit("background-pending", () => bg_scenario({ to: 1 }), async () => {
	// **freeze the screen's page**: the app's webview gives JS nothing back while
	// its window is asleep, which is the state a hand's bar must tell the truth
	// about. A frozen page cannot answer, so the bound here is on the *bar* (the
	// echoed item, with the request visibly on its way) — the settle is the cell
	// after it.
	await page.cmd("Page.setWebLifecycleState", { state: "frozen" })
	before_freeze = await bg_hand.eval(CAST_AND_BAR)
	ask_t0 = Date.now()
	// the hand asks for **item 1 by name** — a different item from the echoed one
	await bg_hand.eval(QUEUE(`queue.begin_at(${THREE}, 0)`))
	await sleep(400)
	flight = await bg_hand.eval(CAST_AND_BAR)
	add(
		"the_bar_names_the_echoed_item",
		flight?.bar?.place === "2 of 3" && flight?.bar?.title === THREE_ALBUM.tracks[1].title,
		`the bar says "${flight?.bar?.place}" "${flight?.bar?.title}" while the screen is "2 of 3"`,
	)
	add(
		"the_request_is_visible_in_flight",
		flight?.bar?.pending === "load" && flight?.bar?.pendingTitle === THREE_ALBUM.tracks[0].title,
		`the bar's pending is "${flight?.bar?.pending}" "${flight?.bar?.pendingTitle}" ` +
			`(${Date.now() - ask_t0} ms after the tap); the strip's is "${flight?.strip?.pending}"`,
	)
	add(
		"the_bar_does_not_show_the_request_as_done",
		flight?.bar?.title !== THREE_ALBUM.tracks[0].title,
		`the bar's title is "${flight?.bar?.title}" — the request is not drawn as the truth`,
	)
	// the picture of the promise: the bar, the echoed item and the request on it
	await foreground(bg_hand)
	await bg_hand.settle().catch(() => {})
	await crop(bg_hand, ".now", "background-bar", size, ctx)
	// ── the visible edge settles it, and never replays ────────────────
	await page.cmd("Page.setWebLifecycleState", { state: "active" })
	await foreground(page)
	const settle_t0 = Date.now()
	settled = null
	try {
		await wait_for(bg_hand, `(${CAST_STRIP})?.place === "1 of 3"`, "the screen's answer after the edge", 15000)
		settled = Date.now() - settle_t0
	} catch (e) {
		throw new Error(`the screen did not settle on the visible edge\n${await where(page, bg_hand)}`)
	}
	add(
		"a_frozen_screen_settles_on_the_visible_edge",
		settled !== null && settled <= 1500,
		`the echo named item 1 ${settled} ms after the window came back (the bound is 1500)`,
	)
	const after_settle = await bg_hand.eval(CAST_AND_BAR)
	add(
		"the_request_is_cleared_by_the_echo",
		(after_settle?.bar?.pending ?? "") === "",
		`the bar's pending is "${after_settle?.bar?.pending}" once the echo reflects the load`,
	)

	})

	// **the last cue executed is a `skip`** — from 1 of 3 to 2 of 3. `refresh()`
	// is the app's own focus path (`on_resume → wake() → refresh()` on a carried
	// socket): every open read is asked again, so the cue row comes back. That
	// is state, never a second act (`cue.js::obeyed`), and without the guard a
	// GTK window's focus skipped again — the owner's 2026-11-21 report.
	unit("background-resume", () => bg_scenario({ to: 0 }), async () => {
	await bg_hand.eval(`document.querySelector("[data-cast-skip]")?.click()`)
	await wait_for(bg_hand, `(${CAST_STRIP})?.place === "2 of 3"`, "the skip to 2 of 3", 15000)
	const skip_index = (await bg_hand.eval(CAST_STRIP))?.index
	await page.eval(SOCKET)
	const refreshed_at = Date.now()
	await page.eval(`window.__pixels_db.refresh()`)
	await sleep(1200)
	const replay_index = (await bg_hand.eval(CAST_STRIP))?.index
	add(
		"a_focus_reread_does_not_replay_the_last_skip",
		replay_index === skip_index,
		`the echo's index was ${skip_index} before the re-read and ${replay_index} after ` +
			`(${Date.now() - refreshed_at} ms; a replay would have moved it to 3)`,
	)
	// **and the real edge too**: blur the screen, then focus it — the window's own
	// `visibilitychange`/`focus`, the event a GTK window sends on the way back
	await foreground(hand2)
	await sleep(400)
	await foreground(page)
	await sleep(700)
	const focused_index = (await bg_hand.eval(CAST_STRIP))?.index
	add(
		"focusing_the_screen_does_not_move_the_item",
		focused_index === skip_index,
		`the echo's index is ${focused_index} after a blur and focus (was ${skip_index})`,
	)
	// …and a **new** skip is still obeyed
	await bg_hand.eval(`document.querySelector("[data-cast-skip]")?.click()`)
	try {
		await wait_for(bg_hand, `(${CAST_STRIP})?.place === "3 of 3"`, "a new skip to 3 of 3", 15000)
	} catch (e) {
		throw new Error(`a new skip was not obeyed after the focus\n${await where(page, bg_hand)}`)
	}
	const new_index = (await bg_hand.eval(CAST_STRIP))?.index
	add(
		"a_new_skip_still_moves_the_item",
		new_index !== skip_index,
		`a new skip moved the echo's index ${skip_index} → ${new_index}`,
	)
	// the bar has no request left on it once the echo has answered
	const after_new = await bg_hand.eval(CAST_AND_BAR)
	add(
		"the_bar_follows_the_screen_after_the_focus",
		after_new?.bar?.pending === "" && after_new?.bar?.place === "3 of 3",
		`the bar says "${after_new?.bar?.place}", pending "${after_new?.bar?.pending}"`,
	)
	await foreground(page)
	await shoot("background-settled", size)
	evidence(`background-${size.name}`, {
		obeys_ms: bg_obeyed,
		element: {
			first: bg_a.el?.time,
			second: bg_b.el?.time,
			run_ms: bg_ran * 1000,
			started_ms: bg_start,
			paused: [bg_a.el?.paused, bg_b.el?.paused],
			hidden: [bg_a.hidden, bg_b.hidden],
			src: bg_a.el?.src,
			wish: bg_a.wish,
		},
		echo: { first: bg_a.echo?.clock, second: bg_b.echo?.clock, later: bg_echo_c?.clock, beat_ms: bg_beat },
		before_freeze: { place: before_freeze?.bar?.place, title: before_freeze?.bar?.title },
		in_flight: {
			place: flight?.bar?.place,
			title: flight?.bar?.title,
			pending: flight?.bar?.pending,
			pending_title: flight?.bar?.pendingTitle,
			strip_pending: flight?.strip?.pending,
			after_ms: Date.now() - ask_t0,
		},
		settle_ms: settled,
		focus: { before: skip_index, after: replay_index, focused: focused_index, new_skip: new_index },
	})
	console.log(
		`[pixels]   vidni background ${size.name}: a hidden screen obeyed in ${bg_obeyed} ms ` +
			`(element ${secs(bg_a.el?.time)} → ${secs(bg_b.el?.time)} in 2.4 s, paused ${bg_a.el?.paused} → ` +
			`${bg_b.el?.paused}, hidden ${bg_a.hidden}, started ${bg_start ?? "never"} ms after the skip; ` +
			`its echo carried "${bg_a.echo?.clock}" → "${bg_b.echo?.clock}", the next beat in ${bg_beat ?? "never"} ms); a frozen one held "${flight?.bar?.place}" ` +
			`"${flight?.bar?.title}" with "${flight?.bar?.pending}" in flight and settled in ` +
			`${settled} ms; a focus re-read left the index at ${replay_index} (was ${skip_index}), ` +
			`a new skip moved it to ${new_index}`,
	)

	})

	// ── one bar, three surfaces: home's pill is the same echo ────────
	// The owner (2026-11-21): *the older song is shown for anything that only
	// shows the store values*. While a hand is attached its own element holds the
	// last song it played locally, so a surface reading `$sound` names the older
	// song; `@stores/bar` is the one derivation all three read, and its
	// transport writes cues at the screen while attached.
	unit("pill", async () => {}, async () => {
	pill_hand = await open_page(ctx.browser)
	await pill_hand.set_viewport({ width: 1200, height: 800, touch: true })
	const PILL_HAND = `hahad-${size.width > 1700 ? "pigop" : "pigok"}-${size.width}-pill`
	await be(pill_hand, { device: PILL_HAND })
	await pill_hand.goto(`${base}/app`)
	await foreground(page)
	await wait_for(pill_hand, `!!document.querySelector("#island > *")`, "home")
	// **the palm holds an older song than the queue it will cast** — the owner's
	// exact shape: Breakwater in the element, Night Ferry in the queue
	await pill_hand.eval(QUEUE(`queue.queue$.set(${THREE}); queue.begin_at(${THREE}, 0)`))
	await wait_for(pill_hand, `(${PILL})?.under === ${JSON.stringify(THREE_ALBUM.tracks[0].title)}`, "the detached pill on the hand's own song")
	await pill_hand.eval(PLAY({ id: records.harbour, src: `/kurji/kurji/${records.harbour}`, kind: "audio", title: OTHER.tracks[0].title }))
	await wait_for(pill_hand, `(${PILL})?.under === ${JSON.stringify(OTHER.tracks[0].title)}`, "the palm on the older song")
	await foreground(page)
	// **by the device, not by the words the row draws**: since D the name a hand
	// gave this tab survives its own reload (§7.4), so its row says `Kitchen …`
	// and the picker is addressed by the id underneath it
	await pick_screen(pill_hand, SCREEN)
	try {
		await wait_for(
			page,
			`(() => { const v = document.querySelector("[data-sound]"); return !!v && !!v.currentSrc && v.currentSrc.includes(${JSON.stringify(THREE_ALBUM.tracks[0].id)}) })()`,
			"the screen playing the session's first item for the pill",
			60000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n--- pill: ${JSON.stringify(await pill_hand.eval(PILL))}\n${await where(page, pill_hand)}`)
	}
	// one beat for the echo to reach the page's own bar (it is a ping + a
	// re-read, not a tick — a green run sees it in ~200 ms)
	await sleep(1200)
	const pill_echo = await pill_hand.eval(CAST_AND_BAR)
	const pill = await pill_hand.eval(PILL)
	const pill_under = String(pill?.under ?? "")
	add(
		"the_home_pill_is_the_screens_bar",
		// the pill's title line is `screen · place · title` (the surface audit's
		// "the subject", #199): the *screen's* title is in it, the palm's is not
		pill_under.includes(THREE_ALBUM.tracks[0].title) && !pill_under.includes(OTHER.tracks[0].title),
		`home's pill says "${pill_under}" (the palm holds "${OTHER.tracks[0].title}", the screen is on ` +
			`"${THREE_ALBUM.tracks[0].title}")`,
	)
	add(
		"the_pill_clock_is_the_echo",
		!!pill?.clock && (pill_echo?.strip?.clock ?? "").split(" / ").includes(pill.clock),
		`the pill's clock reads "${pill?.clock}", the cast strip's "${pill_echo?.strip?.clock}"`,
	)
	// the pill's play/pause is a **cue at the screen**, never the palm's element:
	// the screen pauses, and the hand's own older song stays paused
	await pill_hand.eval(`document.querySelector(".strip.sound [data-play=pill] .go")?.click()`)
	try {
		await wait_for(page, `document.querySelector("[data-sound]")?.paused === true`, "the screen's pause from the pill", 20000)
	} catch (e) {
		throw new Error(`the pill did not pause the screen\n${await where(page, pill_hand)}`)
	}
	const palm_after_pill = await pill_hand.eval(ELEMENT)
	add(
		"the_pill_presses_the_screen_not_the_palm",
		palm_after_pill?.paused === true,
		`the screen is paused; the palm's element is ${palm_after_pill?.paused ? "paused" : "playing " + palm_after_pill?.src}`,
	)
	await wait_for(pill_hand, `(${CAST_STRIP})?.what === "paused"`, "the echo's pause", 20000)
	await foreground(pill_hand)
	await pill_hand.settle().catch(() => {})
	await crop(pill_hand, ".strip.sound", "pill", size, ctx)
	// ── detach hands the bar back to the palm ─────────────────────────
	await open_more(pill_hand)
	await pill_hand.eval(`document.querySelector("[data-cast-detach]")?.click()`)
	try {
		await wait_for(pill_hand, `(${PILL})?.under === ${JSON.stringify(OTHER.tracks[0].title)}`, "the pill back on the palm's sound", 20000)
	} catch (e) {
		throw new Error(`the pill did not return to the hand's own sound\n--- pill: ${JSON.stringify(await pill_hand.eval(PILL))}\n${await where(page, pill_hand)}`)
	}
	const pill_off = await pill_hand.eval(PILL)
	add(
		"the_pill_detaches_to_the_hands_sound",
		pill_off?.under === OTHER.tracks[0].title,
		`detached, home's pill says "${pill_off?.under}" (the palm's own "${OTHER.tracks[0].title}")`,
	)
	await foreground(page)
	evidence(`pill-${size.name}`, {
		attached: pill,
		strip_clock: pill_echo?.strip?.clock,
		screen_paused: true,
		palm: { paused: palm_after_pill?.paused },
		detached: pill_off,
	})
	console.log(
		`[pixels]   vidni pill ${size.name}: attached home's pill says "${pill?.under}" ` +
			`${pill?.clock} (the palm holds "${OTHER.tracks[0].title}"); a press paused the screen; ` +
			`detached it says "${pill_off?.under}"`,
	)

	// ── D: the home, the pin, and a name that outlives the page ─────────
	// **A screen's home is the gear, or a pin** (§7.5): a fridge tablet pinned to
	// a note, a frame on one picture, a photo frame on a reel. A pin is a hand's
	// act for the reason a name is — the screen has no input — and it is drawn by
	// the same kind table as a cast, with **one** difference: it does not end. A
	// cast takes the screen, and when it is released or ends the screen fades back
	// to its home; `release` does the same on demand.
	//
	// The `stage` row as the box holds it — the screen's own echo, which is where a
	// hand reads a screen's `home` and `present.until`, and where the name a hand
	// gave it lives between one page and the next (§7.4).

	})

	unit("pin", ensure_surface_hand, async () => {
	// The picture is what its own page presses (§7.12, §7.13), and the picker's
	// **Pin** press spends it instead of casting it: a pin is what the screen does
	// when nobody is casting.
	await surface_hand.goto(`${base}/app/kurji/k/${records.picture}`)
	try {
		await wait_for(
			surface_hand,
			`(${SUBJECT})?.record === ${JSON.stringify(records.picture)}`,
			"the picture's own press",
			60000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(surface_hand)}`)
	}
	// **a page with no screen yet** opens the card on its record: the questions a
	// press did not answer — which screen, and how (once / pin / slideshow)
	await press_page(surface_hand)
	try {
		await wait_for(
			surface_hand,
			`!!document.querySelector('[data-cast-screen="${SCREEN}"]')`,
			"the picker's list of screens",
			20000,
		)
	} catch (e) {
		const panel = await surface_hand.eval(`document.querySelector(".cast")?.innerText ?? "(no cast card)"`)
		throw new Error(`${e.message}\n--- the card: ${panel}`)
	}
	const pin_row_before = await surface_hand.eval(`(() => {
		const row = document.querySelector('[data-cast-screen="${SCREEN}"]')
		const b = row?.querySelector("[data-cast-pin]")
		return {
			row: !!row,
			home: row?.querySelector("[data-cast-row-home]")?.textContent.trim() ?? "",
			act: b?.textContent.trim() ?? "",
			title: b?.getAttribute("title") ?? "",
		}
	})()`)
	await crop(surface_hand, ".cast .picker", "pin-picker", size, ctx)
	// the press a hand makes, and **no cast**: the nomination becomes the home
	const pinned = await surface_hand.eval(`(() => {
		const b = document.querySelector('[data-cast-screen="${SCREEN}"] [data-cast-pin]')
		if (!b) return "the screen's row has no Pin"
		b.click()
		return true
	})()`)
	if (pinned !== true) throw new Error(`the picker's row: ${pinned}`)
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); ` +
				`return !!i && i.currentSrc.includes(${JSON.stringify(records.picture)}) && i.naturalWidth > 0 })()`,
			"the screen to draw its pin",
			45000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, surface_hand)}`)
	}
	await wait_for(page, `${OPACITY_OF("image")} === 1`, "the pin's picture to land", 10000)
	const pin_stage = await page.eval(STAGE)
	const pin_cue = cue_row(surface_hand, SCREEN)
	PIN_FROM = pin_cue?.from ?? PIN_FROM
	const pin_echo = await stage_of_row(surface_hand, SCREEN)
	await wait_for(surface_hand, `${HOME_SAID}.includes("vidni-picture.png")`, "the strip's home line", 20000)
	const pin_home_said = await surface_hand.eval(HOME_SAID)
	// the strip's own word for it, off its `data-cast-home` — the same phrase the
	// span draws, read as a value so a red proof can name it
	const pin_strip_home = await surface_hand.eval(
		`document.querySelector("[data-cast-strip]")?.getAttribute("data-cast-home") ?? ""`,
	)
	add(
		"the_row_offers_a_pin_and_says_where_the_screen_lives",
		pin_row_before.row &&
			pin_row_before.act === "Pin to vidni-picture.png" &&
			/Pin this screen to vidni-picture\.png/.test(pin_row_before.title),
		`the row for ${SCREEN} offers "${pin_row_before.act}" (${pin_row_before.title}) beside its ` +
			`"${pin_row_before.home}"`,
	)
	add(
		"a_pin_is_one_cue_from_the_hand",
		pin_cue?.verb === "pin" && pin_cue?.home?.record === records.picture && pin_cue?.home?.kind === "raster",
		`the cue is ${pin_cue?.verb} home ${JSON.stringify(pin_cue?.home)}`,
	)
	add(
		"a_pinned_picture_takes_the_screen",
		pin_stage.mode === "image" && (pin_stage.image?.src ?? "").includes(records.picture) && pin_stage.transport === "none",
		`the room is ${pin_stage.mode} (${pin_stage.image?.src}), transport "${pin_stage.transport}", ` +
			`live [${pin_stage.live.join(" | ")}]`,
	)
	add(
		"a_pin_does_not_end_and_the_echo_says_so",
		pin_echo?.home?.record === records.picture &&
			pin_echo?.present?.record === records.picture &&
			!Number(pin_echo?.present?.until),
		`the echo's home is ${JSON.stringify(pin_echo?.home?.record)}, its present ${JSON.stringify(pin_echo?.present)}`,
	)
	add(
		"the_strip_says_where_a_release_lands",
		pin_home_said === "home: vidni-picture.png" &&
			pin_strip_home === pin_home_said &&
			pin_echo?.home?.title === "vidni-picture.png",
		`the strip says "${pin_home_said}" (data-cast-home "${pin_strip_home}"), the echo's home title ` +
			`"${pin_echo?.home?.title ?? "(none)"}"`,
	)
	await shoot("pin", size)
	evidence(`pin-${size.name}`, {
		row: pin_row_before,
		cue: pin_cue,
		mode: pin_stage.mode,
		src: pin_stage.image?.src,
		transport: pin_stage.transport,
		echo: { home: pin_echo?.home, present: pin_echo?.present },
		strip: { home: pin_strip_home, home_said: pin_home_said },
	})
	console.log(
		`[pixels]   vidni pin ${size.name}: the row offered "${pin_row_before.act}" ` +
			`(${pin_row_before.title}), the cue is ${pin_cue?.verb} → ${JSON.stringify(pin_cue?.home?.record)}; ` +
			`the room draws ${pin_stage.mode} with transport "${pin_stage.transport}", strip "${pin_home_said}"`,
	)

	})

	// ── a screen's name must outlive its own reload ───────────────────
	// The owner's tablet reboots and comes back **nameless** today: the name is a
	// hand's `name` intent carried on the `stage` row, that row's only writer is
	// the screen, and a fresh page re-echoes blank (§7.4). The repair is the one
	// this checkpoint proves: the screen re-reads its own last row at boot and
	// keeps the name it finds — and the home with it, so a fridge comes back on its
	// list rather than on a blank gear.
	unit("name-survives-reload", async () => { await ensure_named(); await ensure_pill_hand(); await ensure_pinned() }, async () => {
	const named_before = (await surface_hand.eval(CAST_STRIP))?.name ?? ""
	await page.goto(`${base}/app`)
	await foreground(page)
	try {
		await wait_for(page, `!!document.querySelector(".vidni")`, "the screen to boot again", 45000)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page)}`)
	}
	await wait_for(
		page,
		`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); ` +
			`return !!i && i.currentSrc.includes(${JSON.stringify(records.picture)}) })()`,
		"the reloaded screen to come back on its pin",
		45000,
	)
	// **The echo is read while the hand is still on the screen** — its claim's own
	// beat is what keeps `stage/<device>` arriving, and the picker below lets go of
	// it. The read is a snapshot of what the box sent, so it is taken where the box
	// is still talking (`stage_of_row`'s own note).
	// **The echo is read while a hand is still on the screen** — its claim's own
	// beat is what keeps `stage/<device>` arriving, and the picker below lets go of
	// it. The read falls through to the other hand for the case the pin was written
	// by a hand that has since detached (it keeps only the frames it heard while it
	// held the room). `await` on each: `stage_of_row` polls, and a promise is never
	// nullish, so a missing `await` would silently skip the fallback.
	const reloaded_echo =
		(await stage_of_row(pill_hand, SCREEN)) ?? (await stage_of_row(surface_hand, SCREEN))
	// a hand's picker is the surface the name is read on (§7.4)
	await foreground(pill_hand)
	await open_cast(pill_hand)
	if (await pill_hand.eval(`!!document.querySelector(".cast .acts")`)) {
		await open_more(pill_hand)
		await pill_hand.eval(`document.querySelector(".cast .another").click()`)
	}
	try {
		await wait_for(
			pill_hand,
			`document.querySelector('[data-cast-screen="${SCREEN}"] .name')?.textContent.trim() === ${JSON.stringify(NAME)}`,
			"the reloaded screen's name in a hand's picker",
			30000,
		)
	} catch (e) {
		const rows = await pill_hand.eval(
			`[...document.querySelectorAll("[data-cast-screen]")].map((r) => r.innerText.replace(/\\s+/g, " ").trim())`,
		)
		throw new Error(`${e.message}\n--- the picker lists ${JSON.stringify(rows)}`)
	}
	const reloaded_row = await pill_hand.eval(`(() => {
		const row = document.querySelector('[data-cast-screen="${SCREEN}"]')
		return {
			name: row?.querySelector(".name")?.textContent.trim() ?? "",
			home: row?.querySelector("[data-cast-row-home]")?.textContent.trim() ?? "",
			held: row?.querySelector("[data-cast-held]")?.textContent.trim() ?? "",
		}
	})()`)
	add(
		"a_screens_name_survives_its_own_reload",
		reloaded_row.name === NAME && reloaded_row.name !== SCREEN && reloaded_echo?.name === NAME,
		`the picker's row says "${reloaded_row.name}" (the device is ${SCREEN}), the echo's name ` +
			`"${reloaded_echo?.name ?? "(none)"}"`,
	)
	add(
		"and_the_pin_survives_with_it",
		reloaded_row.home === "home: vidni-picture.png" && reloaded_echo?.home?.record === records.picture,
		`the row says "${reloaded_row.home}", the echo's home ${JSON.stringify(reloaded_echo?.home?.record)}`,
	)
	// **authority**: the hand that wrote the last intent holds the screen, and a
	// second hand is told so — `held by <who>` (§7.4)
	add(
		"a_second_hand_sees_who_holds_the_screen",
		reloaded_row.held === `held by ${PIN_FROM}`,
		`the row says "${reloaded_row.held}" (the pin was written by ${pin_cue?.from})`,
	)
	await crop(pill_hand, ".cast .picker", "name-survives-reload", size, ctx)
	evidence(`name-survives-reload-${size.name}`, {
		name: { before: named_before, after: reloaded_row.name, device: SCREEN },
		home: reloaded_row.home,
		held: reloaded_row.held,
		echo: { name: reloaded_echo?.name, home: reloaded_echo?.home, at: reloaded_echo?.at },
	})
	console.log(
		`[pixels]   vidni name-survives-reload ${size.name}: the page reloaded and its picker row ` +
			`still says "${reloaded_row.name}" (not ${SCREEN}), "${reloaded_row.home}", "${reloaded_row.held}"`,
	)

	})

	// ── a cast's own end lands on the home, not on nothing ─────────────
	// §7.5's second half: a cast **takes** the screen, and when it ends — a hand's
	// dismiss, the same road as any cast's end since §7.3's lifetimes split — the
	// screen fades back to its home. The second picture is presented from its own
	// surface the way §7.12 presents anything, and the fridge's list — the pin — is
	// what the room is left with.
	unit("home-after-cast", async () => { await ensure_pinned(); await ensure_pill_hand() }, async () => {
	await present_from(pill_hand, `/app/kurji/k/${records.picture2}`, "picture", "home-after-cast-viewer")
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); ` +
				`return !!i && i.currentSrc.includes(${JSON.stringify(records.picture2)}) && i.naturalWidth > 0 })()`,
			"the cast's picture to take the screen",
			45000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, pill_hand)}`)
	}
	const cast_over_pin = await page.eval(STAGE)
	// **The hand's own word ends the cast, and the `Dismiss` is conditional** (§7.13,
	// `Cast.svelte`'s `{#if dismissable}`): `cue.js::dismissable_of` offers the press
	// only while the echo says something is up. `present_from` waits for
	// `[data-cast-strip]`, which the *previous* presentation already satisfied, so a
	// press made the instant the top layer changes can land in the beat where the
	// hand's row still names it and the button is not yet there — a click on nothing.
	// So the press waits on **this presentation's own witness**: the strip naming
	// the picture that was just cast, and the press it offers with it.
	try {
		await wait_for(
			pill_hand,
			`(() => { const s = document.querySelector("[data-cast-strip]"); ` +
				`return !!s && s.getAttribute("data-cast-over") === ${JSON.stringify(records.picture2)} && ` +
				`!!document.querySelector("[data-cast-dismiss]") })()`,
			"the hand's echo to say the picture is up (and offer its Dismiss)",
			30000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(pill_hand)}`)
	}
	await foreground(pill_hand)
	await pill_hand.eval(`document.querySelector("[data-cast-dismiss]")?.click()`)
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); ` +
				`return !!i && i.currentSrc.includes(${JSON.stringify(records.picture)}) && !i.currentSrc.includes(${JSON.stringify(records.picture2)}) })()`,
			"the screen to come back to its pin",
			25000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, pill_hand)}`)
	}
	const back_home = await page.eval(STAGE)
	add(
		"a_cast_takes_the_screen",
		cast_over_pin.mode === "image" && (cast_over_pin.image?.src ?? "").includes(records.picture2),
		`the cast's picture is ${cast_over_pin.image?.src} (${cast_over_pin.mode})`,
	)
	add(
		"a_casts_end_lands_on_the_home",
		back_home.mode === "image" && (back_home.image?.src ?? "").includes(records.picture),
		`when the cast ended the room drew ${back_home.image?.src} (${back_home.mode}) — the pin, not a gear`,
	)
	await wait_for(page, `${OPACITY_OF("image")} === 1`, "the pin's picture to land again", 10000)
	await shoot("home-after-cast", size)
	evidence(`home-after-cast-${size.name}`, {
		cast: { mode: cast_over_pin.mode, src: cast_over_pin.image?.src },
		home: { mode: back_home.mode, src: back_home.image?.src },
	})
	console.log(
		`[pixels]   vidni home-after-cast ${size.name}: a cast of ${records.picture2} took the screen; ` +
			`its end left the room on its pin (${back_home.image?.src}) — not a gear`,
	)

	})

	// ── release: a hand puts the screen back on its home on demand ────
	// The same landing, asked for instead of waited for (§7.5): a cast is up (the
	// hand's own queue, cast from the picker as slice B's `load`) and one press
	// takes it off and fades the screen back to the pin.
	unit("release", async () => { await ensure_pinned(); await ensure_pill_hand() }, async () => {
	// a cast of a picture from the same surface again, and the press that takes it
	// off: the home on demand rather than at a hand's dismiss
	await foreground(pill_hand)
	await present_from(pill_hand, `/app/kurji/k/${records.picture2}`, "picture", "release-viewer")
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); ` +
				`return !!i && i.currentSrc.includes(${JSON.stringify(records.picture2)}) })()`,
			"the second cast to take the screen from the pin",
			45000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, pill_hand)}`)
	}
	const cast_over_pin2 = await page.eval(STAGE)
	await foreground(pill_hand)
	await open_more(pill_hand)
	const released = await pill_hand.eval(`(() => {
		const b = document.querySelector("[data-cast-release]")
		if (!b) return "the strip has no Release to its home"
		b.click()
		return b.textContent.trim()
	})()`)
	if (released === "the strip has no Release to its home") throw new Error(released)
	await foreground(page)
	// **Before anything else could take it down**: a press that landed and a
	// dismissal that ran out look the same a few seconds later, and only one of
	// them is the verb this checkpoint is about — so the window is short, and a
	// release the screen ignored fails here by name.
	try {
		await wait_for(
			page,
			`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); ` +
				`return !!i && i.currentSrc.includes(${JSON.stringify(records.picture)}) })()`,
			"the screen to go back to its home on a release",
			6000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, pill_hand)}`)
	}
	const released_echo = await stage_of_row(pill_hand, SCREEN)
	const released_cue = cue_row(pill_hand, SCREEN)
	add(
		"a_release_is_one_cue_and_lands_on_the_home",
		released_cue?.verb === "release" &&
			released_echo?.home?.record === records.picture &&
			!(released_echo?.session ?? ""),
		`the cue is ${released_cue?.verb}; the echo's home is ${JSON.stringify(released_echo?.home?.record)}, ` +
			`its session ${JSON.stringify(released_echo?.session ?? "")}`,
	)
	await wait_for(page, `${OPACITY_OF("image")} === 1`, "the pin to land after the release", 10000)
	await shoot("release", size)
	evidence(`release-${size.name}`, {
		cast: { mode: cast_over_pin2.mode, bed: cast_over_pin2.bed, transport: cast_over_pin2.transport },
		press: released,
		cue: released_cue,
		echo: { home: released_echo?.home, session: released_echo?.session ?? "" },
	})
	console.log(
		`[pixels]   vidni release ${size.name}: a cast was up (${cast_over_pin2.mode}, ` +
			`transport "${cast_over_pin2.transport}"); "${released}" sent ${released_cue?.verb} and the room ` +
			`is its pin again (home ${JSON.stringify(released_echo?.home?.record)})`,
	)

	})

	// ── §7.6: a cue older than two minutes is not a cue ────────────────
	// **The promise**: a screen that wakes goes to its **home** rather than
	// starting a ten-minute-old video to an empty room. One screen of its own, a
	// hand's row written ten minutes in the past, and the room watched twice —
	// before and after the screen's own reload (the wake).
	//
	// **How an old row is made without waiting ten minutes**: the hand's clock is
	// moved, not the code — the same proof `cue.test.js` and D's authority cell
	// use for their thirty minutes. `Date.now` is stubbed on the hand's page for
	// the one press, so the `load` it writes says ten minutes ago; the box stores
	// it (a device's first cue always applies, later-wins has nothing to lose to)
	// and the screen judges the row it is handed, exactly as it would a row that
	// aged while its socket was down. It is also the honest shape of a hand whose
	// clock is behind: its casts are ignored, visibly, and the repair is the clock.
	unit("stale-cue", ensure_pill_hand, async () => {
	const AGED = `nunup-${size.width > 1700 ? "dulob" : "dulok"}-${size.width}`
	const stale_screen = await open_page(ctx.browser)
	await stale_screen.set_viewport(size)
	await be(stale_screen, { device: AGED, screen: true })
	await stale_screen.goto(`${base}/app`)
	try {
		await wait_for(stale_screen, `!!document.querySelector(".vidni svg.gear")`, `the stale screen ${AGED}'s gear`, 30000)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(stale_screen, pill_hand)}`)
	}
	await foreground(pill_hand)
	// **The hand holds a record, and no queue** — the panel's chrome is only drawn
	// while a hand holds something, has a screen, or has a nomination
	// (`Cast.svelte`'s `{#if hand && (held || device || nom)}`), and the viewer's
	// reloads emptied the shell's one element. Holding one also decides what the
	// press below casts: a `play` of this record, ten minutes in the past — which
	// is why the album this hand opened earlier is cleared first. A hand that
	// still holds a queue casts the queue (`send_current` → `load`), and that is
	// a different cue than the one this checkpoint is about.
	await pill_hand.eval(QUEUE(`queue.queue$.set(null)`))
	await hold(pill_hand, { id: album.tracks[0].id, kind: "audio", title: album.tracks[0].title })
	// **The press is one synchronous block with the clock moved** (above): the
	// page never runs through an `await` with a clock ten minutes behind, so
	// nothing but the row's own `at` is affected by the trick.
	await open_cast(pill_hand)
	await open_more(pill_hand)
	await pill_hand.eval(`document.querySelector(".cast .another")?.click() ?? true`)
	await sleep(400)
	const row_sel = `[data-cast-screen=${JSON.stringify(AGED)}] .screen`
	try {
		await wait_for(pill_hand, `!!document.querySelector(${JSON.stringify(row_sel)})`, `the picker's row for ${AGED}`, 30000)
	} catch (e) {
		const rows = await pill_hand.eval(
			`[...document.querySelectorAll("[data-cast-screen]")].map((r) => r.getAttribute("data-cast-screen"))`,
		)
		const picker = await pill_hand.eval(`(document.querySelector(".cast .picker")?.innerText ?? "(no picker)").slice(0, 300)`)
		throw new Error(`${e.message}\n--- the picker offered: ${JSON.stringify(rows)}\n--- it said: ${picker}`)
	}
	const stale_at = Date.now() - 10 * 60_000
	const stale_pressed = await pill_hand.eval(`(() => {
		const b = document.querySelector(${JSON.stringify(row_sel)})
		if (!b) return "the row went away"
		const real = Date.now
		Date.now = () => ${stale_at}
		try { b.click() } finally { Date.now = real }
		return true
	})()`)
	if (stale_pressed !== true) throw new Error(`the stale press: ${stale_pressed}`)
	// the box's row is the hand's, ten minutes old, and it is the row a screen
	// reads on waking: nothing later replaced it
	const stale_cue = cue_row(pill_hand, AGED)
	// the row the screen was handed: a `play` of the record the hand held, ten
	// minutes old
	add(
		"an_old_play_is_written_and_stays_the_hand_s",
		stale_cue?.verb === "play" && stale_cue?.at === stale_at && stale_cue?.record === album.tracks[0].id,
		`the cue is ${JSON.stringify({ verb: stale_cue?.verb, record: stale_cue?.record, at: stale_cue?.at })}`,
	)
	// **the room does not move**: not a second of it plays, and the gear stays up
	await sleep(2500)
	const stale_room = await stale_screen.eval(STAGE)
	const stale_strip = await pill_hand.eval(CAST_STRIP)
	add(
		"an_old_cue_is_not_obeyed",
		stale_cue?.at === stale_at && stale_room.live.length === 0 && !(stale_room.bed?.src ?? ""),
		`the cue says ${JSON.stringify({ verb: stale_cue?.verb, at: stale_cue?.at, from: stale_cue?.from })} ` +
			`(${Math.round((Date.now() - stale_at) / 1000)} s old); the room is drawing ` +
			`${JSON.stringify(stale_room.live)} and its element is ${JSON.stringify(stale_room.bed)}`,
	)
	add(
		"and_the_hand_s_strip_says_nothing_new",
		stale_strip?.what === "paused" &&
			stale_strip?.clock === "0:00 / 0:00" &&
			!stale_strip?.over &&
			!stale_strip?.over_said &&
			stale_strip?.pending === "",
		`the strip says "${stale_strip?.what}" ${stale_strip?.clock}, over "${stale_strip?.over_said}", ` +
			`pending "${stale_strip?.pending}" (a request answered by a later echo is dropped, never stranded)`,
	)
	await crop(stale_screen, ".vidni", "stale-cue", size, ctx)
	// **the wake itself**: the page reloads, and its boot subscription hands it the
	// same ten-minute-old row. A screen that boots and finds an old `play` must not
	// start it — the room is its home, and the cue row is untouched (no `refused`:
	// a stale row is not a cue to answer).
	await foreground(stale_screen)
	await stale_screen.goto(`${base}/app`)
	try {
		await wait_for(
			stale_screen,
			`!!document.querySelector(".vidni svg.gear") && !document.querySelector(".vidni .layer")`,
			`${AGED}'s gear after the wake`,
			30000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(stale_screen, pill_hand)}`)
	}
	await sleep(2500)
	const woken_room = await stale_screen.eval(STAGE)
	const woken_cue = cue_row(pill_hand, AGED)
	const woken_strip = await pill_hand.eval(CAST_STRIP)
	add(
		"a_waking_screen_renders_its_home_and_writes_nothing",
		woken_room.live.length === 0 &&
			!(woken_room.bed?.src ?? "") &&
			woken_cue?.at === stale_at &&
			woken_cue?.verb === "play" &&
			woken_strip?.what === "paused" &&
			!woken_strip?.over_said,
		`after the reload the room is drawing ${JSON.stringify(woken_room.live)} (its element ` +
			`${JSON.stringify(woken_room.bed)}); the cue row is still ` +
			`${JSON.stringify({ verb: woken_cue?.verb, at: woken_cue?.at })} — the screen wrote nothing — ` +
			`and the strip says "${woken_strip?.what}" over "${woken_strip?.over_said}"`,
	)
	await crop(pill_hand, ".cast .picker", "stale-cue-picker", size, ctx)
	const stale_before = { mode: stale_room.mode, live: stale_room.live, bed: stale_room.bed }
	evidence(`stale-cue-${size.name}`, {
		device: AGED,
		cue: { verb: stale_cue?.verb, at: stale_cue?.at, age_ms: Date.now() - stale_at },
		before: { ...stale_before, strip: stale_strip },
		after: { mode: woken_room.mode, live: woken_room.live, bed: woken_room.bed, strip: woken_strip, cue: woken_cue },
	})
	console.log(
		`[pixels]   vidni stale-cue ${size.name}: ${AGED}'s cue is a ${stale_cue?.verb} ` +
			`${Math.round((Date.now() - stale_at) / 1000)} s old; the room drew nothing ` +
			`(live ${JSON.stringify(woken_room.live)}) and the hand's strip said "${woken_strip?.what}" "${woken_strip?.clock}"`,
	)

	})

	// ── §7.6: a record that will not play says so and fades home ───────
	// **The second promise**: the box's stage row carries an `error` — a refusal's
	// name, never a stack — the hand's strip says why, and the room fades home
	// after the beat. The record is the cheapest honest one: an id the box has
	// never had, in the hand's own queue (a `load`, the panel's own Play this).
	unit("error", async () => { await ensure_pinned(); await ensure_pill_hand() }, async () => {
	const GHOST_RECORD = "babab_zonok"
	const GHOST = JSON.stringify({
		key: "ghost:zonok",
		title: "nothing plays",
		artist: "",
		cover: null,
		tracks: [{ id: GHOST_RECORD, title: "a record that will not play" }],
	})
	// detached first: a hand that starts a sound while attached is casting it
	// (§7.2), and this queue is for the *press* the step is about
	await open_more(pill_hand)
	await pill_hand.eval(`document.querySelector("[data-cast-detach]")?.click()`)
	await pill_hand.eval(QUEUE(`queue.queue$.set(${GHOST}); queue.begin_at(${GHOST}, 0)`))
	await foreground(pill_hand)
	await pick_screen(pill_hand, SCREEN)
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const l = document.querySelector('.vidni .layer[data-vidni-layer="top"]'); return !!l && l.dataset.vidniMode === "unknown" })()`,
			"the refusal's sentence on the stage",
			45000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, pill_hand)}`)
	}
	const error_stage = await page.eval(STAGE)
	const error_text = await page.eval(
		`(() => { const l = document.querySelector('.vidni .layer[data-vidni-layer="top"]'); return l ? l.innerText : "" })()`,
	)
	// **the strip reads the echo, and the echo is a round trip behind the layer the
	// room draws from its own store**: a sampled read here is a race the checkpoint
	// lost once — the layer was up and the hand's sentence had not arrived yet
	try {
		await wait_for(
			pill_hand,
			`!!(document.querySelector("[data-cast-error-said]")?.textContent ?? "").trim()`,
			"the hand's strip to say why",
			15000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, pill_hand)}`)
	}
	const error_echo = await stage_of_row(pill_hand, SCREEN)
	const error_said = await pill_hand.eval(
		`(document.querySelector("[data-cast-error-said]")?.textContent ?? "").trim()`,
	)
	add(
		"a_record_that_will_not_play_writes_its_name",
		error_echo?.error === "unknown" && /^won't play: the box has no such record$/.test(error_said),
		`the echo's error is ${JSON.stringify(error_echo?.error)}; the strip says "${error_said}"`,
	)
	add(
		"and_the_room_says_which_record_it_could_not_read",
		error_stage.mode === "unknown" && error_text.includes(GHOST_RECORD),
		`the top layer is ${error_stage.mode} and says "${error_text.replace(/\s+/g, " ").slice(0, 120)}"`,
	)
	await crop(pill_hand, ".cast .picker", "error-picker", size, ctx)
	// **the room fades home after the beat** (§7.6, `stage.js::ERROR_MS`): the
	// pin is back, and the word is still on the echo — it is *why* the room is home
	// and the next thing that plays is what clears it. The screen is brought
	// forward first: a background tab's `requestAnimationFrame` never runs, and a
	// layer that cannot flip to `arrived` never leaves `opacity: 0`.
	await foreground(page)
	try {
		await wait_for(
			page,
			`(() => { const i = document.querySelector('.vidni .layer[data-vidni-layer="top"] .image'); ` +
				`return !!i && i.currentSrc.includes(${JSON.stringify(records.picture)}) })()`,
			"the room to fade home to its pin after the beat",
			20000,
		)
	} catch (e) {
		throw new Error(`${e.message}\n${await where(page, pill_hand)}`)
	}
	await wait_for(page, `${OPACITY_OF("image")} === 1`, "the pin's picture to land again", 20000)
	const home_after_error = await stage_of_row(pill_hand, SCREEN)
	const said_after = await pill_hand.eval(
		`(document.querySelector("[data-cast-error-said]")?.textContent ?? "").trim()`,
	)
	add(
		"the_error_fades_home_after_the_beat_and_stays_readable",
		home_after_error?.error === "unknown" &&
			!(home_after_error?.session ?? "") &&
			said_after === error_said,
		`the echo's home is ${JSON.stringify(home_after_error?.home?.record)}, its session ` +
			`${JSON.stringify(home_after_error?.session ?? "")}, its error ${JSON.stringify(home_after_error?.error)}; ` +
			`the strip still says "${said_after}"`,
	)
	await shoot("error", size)
	evidence(`error-${size.name}`, {
		record: GHOST_RECORD,
		echo: { error: error_echo?.error, session: error_echo?.session ?? "", present: error_echo?.present },
		strip: error_said,
		sentence: error_text.slice(0, 300),
		home: { mode: "image", record: home_after_error?.home?.record, error: home_after_error?.error, strip: said_after },
	})
	console.log(
		`[pixels]   vidni error ${size.name}: ${GHOST_RECORD} wrote error "${error_echo?.error}", the strip said ` +
			`"${error_said}", and the room is its pin again with the word still on the echo ("${said_after}")`,
	)

	})

	// ── run ────────────────────────────────────────────────────────────
	// `--only` runs the units whose name holds one of its substrings, in
	// this order, each from a cold page through its own setup; no flag is
	// the whole walk, the same units, their setups no-ops.
	const only = (ctx.only ?? []).filter(Boolean)
	const runs = only.length
		? units.filter((u) => only.some((part) => u.name.includes(part)))
		: units
	if (!runs.length)
		throw new Error(
			`vidni: --only matched no checkpoint (${only.join(", ")}); ` +
				`this walk has ${units.map((u) => u.name).join(", ")}`,
		)
	for (const u of runs) {
		mark(u.name)
		await u.setup()
		await u.body()
	}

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
	// **a failing assertion says so when it fails**: the walk is one long
	// function, so a `bad` list read only at the end is invisible to anyone
	// whose run stopped thirty checkpoints later
	const add = (what, ok, said) => {
		if (ok) return
		bad.push(`${what} — ${said}`)
		console.log(`[pixels] FAIL ${what} — ${said}`)
		console.error(`[pixels] RED ${what} — ${said}`)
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
	// **and the last size's word, taken off this page** (`size_boot`): a browser
	// hand's boot script would otherwise answer for the size that is not here
	await unbe(page, size_boot)
	const boot = await be(page, { device: SCREEN })
	size_boot = boot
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
	await wait_for(hand, `!!document.querySelector("#island > *")`, "the hand's shell")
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
		// **the transport is the stage's since slice C** (§7.3): one strip whose
		// shape follows the channels — the cover's full controls, the bed's
		// hairline under a note, or the video's own
		const transport = document.querySelector(".vidni .transport")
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
	// **Sampled at ~1.3 s, not at the exact half.** A 2 s crossfade has the
	// leaving layer fading to 0 and the arriving fading up over black, so at the
	// exact half the composite is *darker* than either end (0.5·new +
	// 0.25·old) — the mean is different from both ends but not between them.
	// A touch past the middle keeps every assertion honest: opacity strictly
	// inside (0, 1), and a mean between the two landed ends'.
	await sleep(1300)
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
		// **one element per channel** (§7.3): the presented video and the bed's own
		const vids = [...document.querySelectorAll("video")]
		const v = document.querySelector(".vidni .layer .picture video")
		const bed = document.querySelector("[data-sound]")
		const r = v?.getBoundingClientRect()
		return {
			count: vids.length,
			presented: document.querySelectorAll(".vidni .layer .picture video").length,
			src: v?.currentSrc ?? "",
			mode: document.querySelector('.vidni .layer[data-vidni-layer="top"]')?.dataset.vidniMode ?? "",
			bed: bed ? { src: bed.currentSrc, paused: bed.paused } : null,
			box: r && { w: r.width, h: r.height },
			viewport: { w: innerWidth, h: innerHeight },
			controls: document.querySelectorAll(".vidni .transport button").length,
			transport: document.querySelector(".vidni .transport")?.getAttribute("data-vidni-transport") ?? "",
			live: [...document.querySelectorAll('.vidni .layer:not([data-vidni-layer="leaving"])')].map((l) => l.dataset.vidniMode),
		}
	})()`)
	const video_hit = (page.responses ?? []).find((r) => r.url === video.src)
	const video_mime = video_hit?.contentType || video_hit?.mimeType || ""
	add("a_video_is_shown", video.mode === "video", `the top layer is ${video.mode || "not there"}`)
	add(
		"one_element_per_channel",
		video.count === 2 && video.presented === 1,
		`${video.count} <video> elements, ${video.presented} of them presented`,
	)
	add("the_video_came_back_a_video", /video\//.test(video_mime), `the element's response is '${video_mime || "no response"}'`)
	add(
		"the_video_is_full_bleed",
		!!video.box &&
			Math.abs(video.box.w - video.viewport.w) <= 1 &&
			Math.abs(video.box.h - video.viewport.h) <= 1,
		video.box ? `${video.box.w.toFixed(0)}x${video.box.h.toFixed(0)} in ${video.viewport.w}x${video.viewport.h}` : "no box",
	)
	add("the_video_has_the_three_controls", video.controls === 3, `${video.controls} controls`)
	// **the bed is paused under it** (§7.3, the grown checkpoint)
	add(
		"the_bed_is_paused_under_the_video",
		video.bed?.paused === true && video.transport === "video" && video.live.join(",") === "video",
		`the bed's element is ${video.bed?.paused ? "paused" : "playing"} (transport "${video.transport}", ` +
			`live [${video.live.join(" | ")}])`,
	)
	evidence(`video-${size.name}`, {
		src: video.src,
		bytes: video_mime,
		box: video.box,
		elements: { videos: video.count, presented: video.presented },
		bed_under: video.bed,
		transport: video.transport,
	})
	console.log(
		`[pixels]   vidni-web video ${size.name}: ${video.count} elements (${video.presented} presented), ` +
			`${video_mime || "no response"}, ${video.box?.w.toFixed(0)}x${video.box?.h.toFixed(0)}, ` +
			`bed ${video.bed?.paused ? "paused" : "playing"}`,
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
