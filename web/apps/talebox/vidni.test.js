/**
 * **The screen's stage, without a browser** (`docs/vidni.md` §3, §7.3, §7.5): what
 * the three channels decided decides the layers, a change on any channel makes a
 * new layer, and the stage never holds more than one live layer per channel
 * (plus the two that are fading). `Vidni.svelte` owns the pixels; these are its
 * rules, so a broken stage fails without a chromium in the room.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { room_source } from "../../common/stores/room_source.js"
import { POSTER_Q, poster_at } from "../../common/utils/media.js"
import { CHANNELS, FADE, LAYERED, next_layers, remote_act, top_of } from "./vidni.js"
import { drawn } from "./stage.js"

const bed = (id, extra = {}) => ({
	item: { key: id, id, title: id, cover: `/kurji/kurji/${id}?type=image/webp&max=500_2`, ...extra },
})
const present = (mode, id, extra = {}) => ({ mode, kind: mode, item: { key: `${mode}:${id}`, id, ...extra } })
const state = (b = null, p = null, idle = null, home = "gear") => ({ bed: b, show: p, idle, home })
/** **A drawn floor** — the idle channel's drawing as `screen.js::set_idle`
 *  publishes it: a record's drawing, keyed by `home_key_of`'s identity (§7.5). */
const floor = (mode, id, extra = {}) => ({
	mode,
	kind: mode,
	key: `record:${id}`,
	item: { key: `${mode}:${id}`, id, title: id, cover: `/kurji/kurji/${id}?type=image/webp&max=500_2`, ...extra },
})
/** The room's own state when it is pinned to that record. */
const at_floor = (f, b = null, p = null) => state(b, p, f, { record: f.item.id, kind: f.kind })

const SCREENS = room_source()

const keys = (layers) => layers.map((l) => `${l.key}:${l.leaving ? "leaving" : "top"}`)

test("the idle is a channel: the floor is always first, and the gear is its empty value", () => {
	// a caller that names no idle channel (the pure cells below) holds no layer…
	assert.deepEqual(next_layers([], state()), { layers: [], added: [] })
	assert.deepEqual(CHANNELS, ["idle", "bed", "present"])
	assert.deepEqual(LAYERED, ["gear", "sound", "note", "image", "video", "unknown"])
	// …and the room's own state always has one: the pin's drawing, or the gear,
	// which is a layer of its own — never an overlay that appears when the room
	// is quiet (the owner, 2026-12-06)
	const gear = next_layers([], state(null, null, { mode: "gear" }))
	assert.deepEqual(keys(gear.layers), ["idle:gear:top"])
	assert.deepEqual(gear.added, ["idle:gear"])
	// a pin of a picture is the floor, painted under everything
	const pinned = next_layers([], at_floor(floor("image", "p")))
	assert.deepEqual(keys(pinned.layers), ["idle:record:p:top"])
	assert.equal(top_of(pinned.layers), "idle:record:p")
	// **a bed over a drawn floor draws no layer** (§7.5, the owner 2026-12-06: a
	// pin is wallpaper, and a cast is a widget on it): the cover would hide the
	// pin. The bed's element plays on and its strip is `stage.js::drawn`'s
	// answer — the floor stays the only layer
	const over = next_layers(pinned.layers, at_floor(floor("image", "p"), bed("a")))
	assert.deepEqual(over.added, [])
	assert.deepEqual(keys(over.layers), ["idle:record:p:top"])
	assert.equal(drawn(at_floor(floor("image", "p"), bed("a"))).transport, "hairline")
	// …and on an **empty floor** the bed is the fullscreen player, as it always was
	assert.equal(drawn(state(bed("a"))).transport, "full")
	// a pin that moves is a new floor, and the old one walks out on the 2 s
	const moved = next_layers(pinned.layers, at_floor(floor("image", "q")))
	assert.deepEqual(moved.added, ["idle:record:q"])
	assert.deepEqual(keys(moved.layers), ["idle:record:p:leaving", "idle:record:q:top"])
	// each kind of record a floor may draw is one layer, mode for mode
	for (const mode of ["note", "image", "video", "unknown"]) {
		const one = next_layers([], at_floor(floor(mode, "x")))
		assert.equal(one.layers.length, 1, mode)
		assert.equal(one.added.length, 1, mode)
		assert.deepEqual(one.layers.map((l) => l.channel), ["idle"], mode)
	}
	// a bed, and each presentation mode, hold one layer of their own — with no
	// idle channel named, which is how a caller says "there is no floor here"
	for (const mode of LAYERED.filter((one) => one !== "gear")) {
		const one = mode === "sound" ? next_layers([], state(bed("a"))) : next_layers([], state(null, present(mode, "x")))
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
		/if \(why !== "bed" && why !== "home" && \(on_idle\(\) \|\| exclusive_of\(stage\.idle\?\.kind\)\)\)/,
		"a show that came down from the row draws the home it covered: a list pin's item, or a film's element",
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
	assert.match(
		set,
		/\bstage: quiet \? null : drawn,/,
		"the surfaces' name, `stage`, is the one that stays — drawn as this hand sees it",
	)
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
	assert.match(idle, /if \(home_key_of\(idle\) !== key\) return false\n\t\treturn draw_idle\(generation, \{ own \}\)/)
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

test("a new song in the same picture keeps the cover; a different one fades", () => {
	// **the owner's rule** (2026-12-06: *"cover doesn't fade in/out if it's the same
	// cover"*): a session's own sleeve dresses every item, so a track change inside
	// one album is the *same* cover layer — nothing fades, nothing reloads
	const album = { kind: "album", key: "Night Ferry", title: "Night Ferry", cover: "night_1" }
	const first = next_layers([], { ...state(bed("a")), session: album })
	const second = next_layers(first.layers, { ...state(bed("b")), session: album })
	assert.deepEqual(second.added, [], "the same picture is not a new layer")
	assert.deepEqual(keys(second.layers), ["bed:a:top"], "the layer already on the glass stays")
	assert.equal(second.layers[0].item.id, "b", "…while its item is the next song's")
	assert.equal(second.layers[0].item.cover, poster_at("night_1", POSTER_Q), "one picture for one album")

	// a **different** picture is the existing cross-fade: out with the old, in with
	// the new, both on the glass for the house's 2 s
	const other = { ...album, cover: "night_2" }
	const third = next_layers(second.layers, { ...state(bed("c")), session: other })
	assert.deepEqual(third.added, ["bed:c"])
	assert.deepEqual(keys(third.layers), ["bed:a:leaving", "bed:c:top"])

	// **a blank is not a picture**: two records with no cover are two records, and
	// their change is still the transition (there is no URL to prove otherwise)
	const lone = next_layers([], state(bed("a", { cover: "" })))
	assert.deepEqual(next_layers(lone.layers, state(bed("b", { cover: "" }))).added, ["bed:b"])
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

/**
 * **The gear is the idle channel's empty value, painted first** (`docs/vidni.md`
 * §7.5) — a floor with nothing pinned, not an overlay that appears when the room
 * is quiet. It is a layer like any other (so a cast over it is a cross-fade in
 * place), and what is **conditional** is its own clock: a floor behind a cover is
 * not looked at (the owner, 2026-11-27: *shouldn't the screen hide the gear so
 * its not eating DOM and rendering when it doesn't have to?*).
 */
test("the gear is the floor's empty value, and it is painted first", () => {
	// a screen with nothing pinned: the gear is the floor, and it is the face
	const gear = next_layers([], state(null, null, { mode: "gear" }))
	assert.deepEqual(keys(gear.layers), ["idle:gear:top"])
	assert.equal(top_of(gear.layers), "idle:gear")
	// something is up: the gear **stays the floor** — a pin has the standing of a
	// cast — and the thing over it is the top of the stage
	const playing = next_layers(gear.layers, state(bed("a"), null, { mode: "gear" }))
	assert.deepEqual(keys(playing.layers), ["idle:gear:top", "bed:a:top"])
	assert.equal(top_of(playing.layers), "bed:a")
	// a note over the bed, a film instead of it, a picture or a sentence with no
	// bed at all — the gear is the face in none of them, and the floor in all
	for (const shown of [
		next_layers(playing.layers, state(bed("a"), present("note", "n"), { mode: "gear" })),
		next_layers(playing.layers, state(bed("a"), present("video", "v"), { mode: "gear" })),
		next_layers([], state(null, present("image", "i"), { mode: "gear" })),
		next_layers([], state(null, present("unknown", "u"), { mode: "gear" })),
	])
		assert.notEqual(
			top_of(shown.layers),
			"idle:gear",
			`the gear is the face under ${shown.layers.map((l) => l.key).join()}`,
		)
	// …and a `stop` gives it back on the first frame of the fade: a *leaving*
	// layer does not hold the room, so emptying it is a cross-fade and not a wait
	const emptying = next_layers(playing.layers, state(null, null, { mode: "gear" }))
	assert.deepEqual(keys(emptying.layers), ["idle:gear:top", "bed:a:leaving"])
	assert.equal(top_of(emptying.layers), "idle:gear")
})

/**
 * **The stage draws the floor, and the gear with it** (§7.5, §7.3):
 * `Vidni.svelte` no longer mounts a gear of its own — the idle channel's layer
 * draws it (`VidniStage.svelte`), so the floor is always painted and idle →
 * playing stays a cross-fade in place. The only thing that stays conditional is
 * the gear's own clock.
 */
test("the stage draws the gear on the floor, and only its clock is conditional", () => {
	const room = readFileSync(new URL("./Vidni.svelte", import.meta.url), "utf8")
	const stage = readFileSync(new URL("./VidniStage.svelte", import.meta.url), "utf8")
	const drawing = readFileSync(new URL("./VidniGear.svelte", import.meta.url), "utf8")
	assert.doesNotMatch(room, /<VidniGear\b/, "the room draws no gear of its own")
	assert.doesNotMatch(room, /gear_of/, "…and the old nothing-rule left `vidni.js`")
	assert.match(stage, /import VidniGear from "\.\/VidniGear\.svelte"/, "the floor layer draws it")
	assert.match(
		stage,
		/\{#if layer\.mode === "gear"\}[\s\S]{0,200}?<VidniGear up=\{layer\.key === top_key\}/,
		"`up` is `top_of`'s answer: the gear is seen while nothing is live over it",
	)
	// **a floor behind a cover is not looked at**: the clock stands still, and the
	// ink fades on the house's one duration
	assert.match(drawing, /if \(!still && up\)/, "the gear's own rAF obeys `up`")
	assert.match(drawing, /\.gear\.up \{/, "and its ink does")
	// **the room's other two drawings were already conditional**: the transport is
	// gated on a shape or a bed, the words on a bed
	assert.match(room, /\{#if transport !== "none" \|\| bed_here\}/)
	assert.match(room, /\{#if bed_here && transport !== "video"\}/)
})

test("the strip's ⏮/⏭ are the room's skips, not a ten-second step", () => {
	// **The owner's report** (2026-11-25): *"forward/back on screen still seek
	// instead of skipping/prev song"* — the arrows had been the timeline since
	// §7.3, but the strip's two buttons still pressed `@stores/sound`'s `back`/
	// `forward`, which are ±10 s on the bed and say nothing about a song. Since the
	// dedup round (2026-12-02) all four controls are **one fold**
	// (`@stores/screens::screen_press` → `press.js`): the session's next/previous
	// item, +10 s and the start with no session, and a **video**'s own ±10 s
	// (`stage.js`'s lifetime table: a film's unit is a second, not a song). The
	// hold is the room's (`Vidni.svelte`); the words are the strip's
	// (`VidniTransport.svelte`).
	const room = readFileSync(new URL("./Vidni.svelte", import.meta.url), "utf8");
	const strip = readFileSync(new URL("./VidniTransport.svelte", import.meta.url), "utf8");
	assert.doesNotMatch(room, /\bforward\(\)|\bback\(\)/, "no bare ±10 s seek on the bed");
	assert.match(room, /screen_press\("skip"\)/, "the forward button is the fold's next");
	assert.match(room, /screen_press\("prev"\)/, "…and back is the fold's previous");
	assert.doesNotMatch(room, /transport === "video" \?/, "the press spells no `video` branch of its own");
	// the words follow the act: a session is a song, a single record is seconds
	assert.match(room, /\$showing\$\.session/, "the strip knows whether it is on a session");
	assert.match(strip, /songs\s*\n?\s*\? "Next song"/, "and a session's forward says *song*");
	assert.match(strip, /songs\s*\n?\s*\? "Previous song"/, "…and so does back");
	assert.match(strip, /"Back to the start"/, "a single record says what is left of it");
});

/**
 * **The room's remote is one table** (`docs/vidni.md` §7.3) — the owner's keys
 * (2026-11-30): *"can we make the center button play/pause and top/bottom
 * buttons not do anything for now"*. The answers are cells here and not a
 * browser in the room; the comps are asked below, because the focus walk and
 * the ring it drew are the half a pure table cannot hold.
 */
test("a remote's keys: arrows are the timeline, the centre is play/pause, the vertical is nothing", () => {
	assert.equal(remote_act("ArrowLeft"), "prev")
	assert.equal(remote_act("ArrowRight"), "skip")
	for (const key of ["Enter", " ", "Spacebar", "MediaPlayPause"])
		assert.equal(remote_act(key), "toggle", `${key === " " ? "space" : key} is the centre`)
	for (const key of ["ArrowUp", "ArrowDown", "Tab", "Escape", "a", ""])
		assert.equal(remote_act(key), null, `${key || "no key"} is not the room's`)
})

/**
 * **A television's controls are pressed, never focused** (the owner, 2026-11-30:
 * the focus look was *"ugly"*, and a centre press landed on whatever the walk
 * had found). The room keeps one keymap, the three buttons refuse the focus and
 * the ring the old walk was drawn for is gone.
 */
test("the room's controls take no focus, and no ring is left on the glass", () => {
	const room = readFileSync(new URL("./Vidni.svelte", import.meta.url), "utf8");
	const strip = readFileSync(new URL("./VidniTransport.svelte", import.meta.url), "utf8");
	// one keymap, read by the one handler — a private branch would be a second
	// meaning for a key, and Android's D-pad replay (`app/src/bridge.js`) reaches
	// this same handler
	assert.match(room, /remote_act/, "the room asks `vidni.js::remote_act`");
	assert.doesNotMatch(room, /ArrowRight" \? "skip"/, "no key spelled a second time");
	// a button is pressed, never focused
	assert.equal(
		(strip.match(/^\t+tabindex="-1"$/gm) ?? []).length,
		3,
		"all three controls refuse focus"
	);
	assert.doesNotMatch(strip, /export function walk/, "no vertical walk between them");
	assert.doesNotMatch(strip, /button:focus-visible/, "no ring for a remote to leave behind");
	assert.match(strip, /\.transport button:active/, "a press is the one state a control has");
	assert.match(room, /:global\(:focus-visible\)/, "and the room draws no browser outline");
	// **a short OK is the transport's and a held one is §7.10's** (§1): the short
	// press is read at `keyup`, off the timer that says the hold never fired — one
	// key, not two presses
	assert.match(room, /const short = hold_timer !== 0;/);
	assert.match(room, /if \(short && screen_press\("toggle"\)\) e\.preventDefault\(\);/);
	// …and the vertical pair is swallowed, not read
	assert.match(room, /e\.key === "ArrowUp" \|\| e\.key === "ArrowDown"/);
})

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
