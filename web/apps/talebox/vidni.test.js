/**
 * **The screen's stage, without a browser** (`docs/vidni.md` §3, §7.3): what the
 * two channels decided decides the layers, a change on either channel makes a
 * new layer, and the stage never holds more than one live layer per channel
 * (plus the two that are fading). `Vidni.svelte` owns the pixels; these are its
 * rules, so a broken stage fails without a chromium in the room.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { CHANNELS, FADE, LAYERED, next_layers, top_of } from "./vidni.js"
import { drawn } from "./stage.js"

const bed = (id, extra = {}) => ({
	item: { key: id, id, title: id, cover: `/kurji/kurji/${id}?type=image/webp&max=500_2`, ...extra },
})
const present = (mode, id, extra = {}) => ({ mode, item: { key: `${mode}:${id}`, id, ...extra } })
const state = (b = null, p = null) => ({ bed: b, show: p })

const SCREENS = readFileSync(new URL("../../common/stores/screens.js", import.meta.url), "utf8")

const keys = (layers) => layers.map((l) => `${l.key}:${l.leaving ? "leaving" : "top"}`)

test("idle holds no layer; a bed, and each presentation mode, hold one", () => {
	assert.deepEqual(next_layers([], state()), { layers: [], added: [] })
	assert.deepEqual(CHANNELS, ["bed", "present"])
	assert.deepEqual(LAYERED, ["sound", "note", "image", "video", "unknown"])
	for (const mode of LAYERED) {
		const one =
			mode === "sound"
				? next_layers([], state(bed("a")))
				: next_layers([], state(null, present(mode, "x")))
		assert.equal(one.layers.length, 1, mode)
		assert.equal(one.added.length, 1, mode)
		assert.deepEqual(one.layers.map((l) => l.channel), [mode === "sound" ? "bed" : "present"], mode)
	}
})

test("a hand's show is the room's presentation, under the store's own name", () => {
	// **the store and the room speak one name** (`docs/vidni.md` §7.1, §7.3):
	// `@stores/screens::publish_stage` spreads its own `{bed, show}` onto
	// `showing$`, so `next_layers` and `drawn` must read `show` — a reader left on
	// the migration's old word `present` draws the bed and never the note, picture
	// or film a hand cast (the `still` lane, 2026-11-24: the row held the picture,
	// `showing$` held the picture, and the screen kept drawing the bed).
	const screen = state(bed("a"), present("image", "i"))
	const layers = next_layers([], screen)
	assert.deepEqual(keys(layers.layers), ["bed:a:top", "present:image:i:top"])
	assert.deepEqual(layers.added, ["bed:a", "present:image:i"])
	assert.equal(top_of(layers.layers), "present:image:i")
	// …and the room knows something is over the bed: the hairline, the cover
	// dimmed under it
	assert.equal(drawn(screen).present, true)
	assert.equal(drawn(screen).note, true)
	assert.equal(drawn(screen).transport, "hairline")
})

test("a cast's own end lands on the home, not on a blank gear", () => {
	// §7.5's landing, and the migration's dropped tail: when the show comes down
	// from the row (a `dismiss`, a `stop`) and the screen is pinned, the pin is
	// drawn again — a fridge's list or a frame's picture — even with a bed
	// playing under it (`heard`'s idle branch only fires on a row with nothing at
	// all). Without this the room keeps playing the bed and the pin is gone.
	const from = SCREENS.indexOf("function end_show(")
	const end_show = SCREENS.slice(from, SCREENS.indexOf("\n}\n", from))
	assert.match(
		end_show,
		/if \(why !== "bed" && why !== "home" && home_of\(idle\) !== "gear"\) return draw_idle\(gen\)/,
		"a show that came down from the row lands on the screen's idle",
	)
})

/**
 * **A row that has played out is a question the element answers, and a seek is
 * not an ending** (`docs/vidni.md` §7.3). The screen followed its list on a
 * clock (`s.position < s.duration - 0.25`, the old tolerance `@stores/queue`
 * itself used to re-spell), which cannot tell a track that ran out from a body
 * somebody put at its end: `End` on a paused track's wave advanced the room's
 * list by itself. `@stores/queue::finished` is the one answer — the element's
 * own `ended`, cleared by `play`/`seek`/`stop` — and `queue.test.js` holds its
 * behaviour cell (`ended: false` at `position === duration` is not finished).
 * This cell is the seam: the store asks the owner instead of deciding again.
 */
test("a seek to the end of a screen's track is not played out, so its list stays", () => {
	const body = SCREENS.slice(
		SCREENS.indexOf("function advance_at_the_end("),
		SCREENS.indexOf("\n}\n", SCREENS.indexOf("function advance_at_the_end(")),
	)
	assert.match(body, /finished\(s\)/, "the end of a track is @stores/queue::finished's answer")
	assert.doesNotMatch(
		body,
		/s\.position\s*[<>]=?\s*s\.duration|s\.duration\s*-\s*0\.25/,
		"a clock is compared with a duration again — a seek to the end would skip the room on",
	)
})

/**
 * **The claimed row has one name per fact, and a field nothing reads is gone.**
 * `claimed$` carried the state row twice (`row` and `stage`, the hand's cue's
 * word and the screen's echo's); every surface draws `stage`, so `row` was a
 * second name for one fact that could only ever disagree by being stale.
 */
test("the claimed row is `stage`, with no second name for the same state", () => {
	const from = SCREENS.indexOf("claimed$.set({")
	const set = SCREENS.slice(from, SCREENS.indexOf("})", from))
	assert.match(set, /\bstage: quiet \? null : state,/, "the surfaces' name, `stage`, is the one that stays")
	assert.doesNotMatch(set, /\brow:/, "`claimed$.row` has no reader — the row is `stage`")
})

test("one mark for a row's drawings, and no key a cancelled drawing keeps", () => {
	// **`heard` draws both channels in the same tick** (§7.1): `draw_show` and
	// `draw_bed` both really await (a list's items, a record's facts), so a mark
	// each would have the second abort the first while the first's key stayed set
	// — a picture cast over a playing bed was started, cancelled, remembered as
	// drawn, and could never be pressed again (only a different record recovered
	// the screen). The mark is the row's and both draws answer to it.
	assert.match(SCREENS, /const gen = \+\+generation\n\tif \(next\.error/, "one mark, taken for the row")
	assert.match(SCREENS, /if \(owes\.show\) draw_show\(next\.show, gen\)/)
	assert.match(SCREENS, /if \(owes\.bed\) draw_bed\(next\.bed, gen\)/)
	// …no drawing takes a mark of its own, so a sibling cannot cancel it
	for (const fn of ["start_show", "start_bed", "draw_show", "draw_bed", "draw_idle"]) {
		const at = SCREENS.indexOf(`async function ${fn}(`)
		assert.ok(at > 0, `${fn} is still a drawing`)
		const body = SCREENS.slice(at, SCREENS.indexOf("\n}\n", at))
		assert.doesNotMatch(body, /\+\+generation/, `${fn} answers to the row's mark`)
	}
	// …and a channel's key is claimed before its await, so a redelivered row cannot
	// start a second drawing, and **given back and re-driven** when another row
	// cancels it: the newer row is the truth, so if it still names this body the
	// drawing is still owed — and no later `owed` will ask again (the group's
	// clock has moved). Without the retry the picture a playing bed's echo
	// cancelled stayed undrawn for ever.
	for (const [fn, awaited, drawn, keyfn, field] of [
		["draw_show", "await start_show(show, gen)", "show_drawn", "show_key", "show"],
		["draw_bed", "await start_bed(bed, gen)", "bed_drawn", "bed_key", "bed"],
	]) {
		const at = SCREENS.indexOf(`async function ${fn}(`)
		const body = SCREENS.slice(at, SCREENS.indexOf("\n}\n", at))
		assert.ok(body.indexOf(`${drawn} = key`) < body.indexOf(awaited), `${fn} claims its key before the await`)
		assert.match(body, new RegExp(`if \\(${drawn} === key\\) ${drawn} = ""`), `${fn} gives its key back`)
		assert.match(
			body,
			new RegExp(`if \\(row && ${keyfn}\\(row\\.${field}\\) === key\\) return ${fn}\\(row\\.${field}, generation\\)`),
			`${fn} re-drives what the newer row still wants`,
		)
	}
	// …and the idle's key is claimed and given back the same way, with the same
	// retry (`again()` at every await that can be cancelled)
	const idle_at = SCREENS.indexOf("async function draw_idle(")
	const idle = SCREENS.slice(idle_at, SCREENS.indexOf("\n}\n", idle_at))
	assert.ok(idle.indexOf("idle_drawn = key") < idle.indexOf("await items_of(pin)"))
	assert.match(idle, /if \(idle_drawn === key\) idle_drawn = ""/)
	assert.match(idle, /if \(home_key_of\(idle\) !== key\) return false\n\t\treturn draw_idle\(generation\)/)
	assert.equal((idle.match(/if \(gen !== generation\) return again\(\)/g) ?? []).length, 5, "every cancelled await retries")
})

test("a new bed is a new layer; the same one is refreshed, not remounted", () => {
	const first = next_layers([], state(bed("a")))
	assert.deepEqual(keys(first.layers), ["bed:a:top"])
	assert.deepEqual(first.added, ["bed:a"])

	// the same record again — playing flips, the title arrives: same layer
	const again = next_layers(first.layers, state(bed("a", { title: "a, named" })))
	assert.deepEqual(again.added, [])
	assert.equal(again.layers.length, 1)
	assert.equal(again.layers[0].item.title, "a, named")

	// a different record: the top one leaves, the new one arrives over it
	const b = next_layers(again.layers, state(bed("b")))
	assert.deepEqual(b.added, ["bed:b"])
	assert.deepEqual(keys(b.layers), ["bed:a:leaving", "bed:b:top"])

	// …and a third record while `a` is still fading keeps at most two
	const c = next_layers(b.layers, state(bed("c")))
	assert.equal(c.layers.length, 2)
	assert.deepEqual(c.layers.map((l) => l.key), ["bed:b", "bed:c"])
})

test("a note is a second layer over the bed, and the cover stays under it", () => {
	const playing = next_layers([], state(bed("a")))
	const noted = next_layers(playing.layers, state(bed("a"), present("note", "n")))
	assert.deepEqual(noted.added, ["present:note:n"])
	assert.deepEqual(keys(noted.layers), ["bed:a:top", "present:note:n:top"])
	// the presentation is the top of the stage — what the room's centre shows
	assert.equal(top_of(noted.layers), "present:note:n")

	// **the cover returning after it** (§7.3): the note leaves, the bed is untouched
	// — and the note does not change places to do it: a moved node would land at
	// `opacity: 0` instead of fading to it (the pixel lane's `cover-returned`)
	const back = next_layers(noted.layers, state(bed("a")))
	assert.deepEqual(back.added, [])
	assert.deepEqual(keys(back.layers), ["bed:a:top", "present:note:n:leaving"])
	assert.equal(top_of(back.layers), "bed:a")
})

test("a video is drawn with no cover behind it, and the cover returns when it ends", () => {
	const playing = next_layers([], state(bed("a")))
	const reel = next_layers(playing.layers, state(bed("a"), present("video", "v")))
	assert.deepEqual(reel.added, ["present:video:v"])
	// **no cover behind a video** (§7.3): the bed's layer is on its way out
	assert.deepEqual(keys(reel.layers), ["bed:a:leaving", "present:video:v:top"])
	assert.equal(top_of(reel.layers), "present:video:v")

	// the video ends: the cover fades back in, on the same 2 s, *under* the
	// video's own leaving layer (no node moves, §3)
	const done = next_layers(reel.layers, state(bed("a")))
	assert.deepEqual(keys(done.layers), ["bed:a:top", "present:video:v:leaving"])
	assert.deepEqual(done.added, ["bed:a"])
})

test("a presentation with no bed is the whole room", () => {
	const one = next_layers([], state(null, present("image", "i")))
	assert.deepEqual(keys(one.layers), ["present:image:i:top"])
	assert.equal(top_of(one.layers), "present:image:i")
	// and taking it down leaves the gear — on the same 2 s: emptying the room is
	// a fade, never a cut (the return half of the gear's cross-fade, §7.3)
	const down = next_layers(one.layers, state())
	assert.deepEqual(down.added, [])
	assert.deepEqual(keys(down.layers), ["present:image:i:leaving"])
	assert.equal(top_of(down.layers), null)
	// …and it stays leaving until its owner prunes it, never re-arriving
	assert.deepEqual(keys(next_layers(down.layers, state()).layers), ["present:image:i:leaving"])
})

test("stopping empties the stage on the fade, so the gear comes back under it", () => {
	const a = next_layers([], state(bed("a")))
	const stopped = next_layers(a.layers, state())
	assert.deepEqual(stopped.added, [])
	assert.deepEqual(keys(stopped.layers), ["bed:a:leaving"])
	assert.equal(top_of(stopped.layers), null)
})

test("the fade is two seconds", () => {
	assert.equal(FADE, 2000)
})

test("the strip's ⏮/⏭ are the room's skips, not a ten-second step", () => {
	// **The owner's report** (2026-11-25): *"forward/back on screen still seek
	// instead of skipping/prev song"* — the arrows had been the timeline since
	// §7.3, but the strip's two buttons still pressed `@stores/sound`'s `back`/
	// `forward`, which are ±10 s on the bed and say nothing about a song. A
	// screen's transport speaks the room's language (`screens.js::skip`/
	// `rewind`: the session's next/previous item, and with no session +10 s and
	// the start), and a **video** keeps its own ±10 s (`stage.js`'s lifetime
	// table: a film's unit is a second, not a song). The hold is the room's
	// (`Vidni.svelte`); the words are the strip's (`VidniTransport.svelte`).
	const room = readFileSync(new URL("./Vidni.svelte", import.meta.url), "utf8");
	const strip = readFileSync(new URL("./VidniTransport.svelte", import.meta.url), "utf8");
	assert.doesNotMatch(room, /\bforward\(\)|\bback\(\)/, "no bare ±10 s seek on the bed");
	assert.match(room, /present_step\(10\) : skip\(\)/, "the forward button is the session's next");
	assert.match(room, /present_step\(-10\) : rewind\(\)/, "…and back is the session's previous");
	// the words follow the act: a session is a song, a single record is seconds
	assert.match(room, /\$showing\$\.session/, "the strip knows whether it is on a session");
	assert.match(strip, /songs\s*\n?\s*\? "Next song"/, "and a session's forward says *song*");
	assert.match(strip, /songs\s*\n?\s*\? "Previous song"/, "…and so does back");
	assert.match(strip, /"Back to the start"/, "a single record says what is left of it");
});

/**
 * **The doc names the store's own function** (`docs/vidni.md` §7.3, §7.5). Three
 * places said `screens.js::end_presentation` while the function has been
 * `end_show` — a doc that names a function nothing has sends a reader looking
 * for a repair that is already there under another name.
 */
test("the doc names end_show, the function screens.js actually has", () => {
	const doc = readFileSync(new URL("../../../docs/vidni.md", import.meta.url), "utf8")
	assert.match(SCREENS, /function end_show\(/, "the store's function is end_show")
	assert.match(doc, /screens\.js::end_show/)
	assert.doesNotMatch(doc, /end_presentation/, "a function the store does not have")
})
