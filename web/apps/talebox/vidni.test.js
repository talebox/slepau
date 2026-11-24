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

const bed = (id, extra = {}) => ({
	item: { key: id, id, title: id, cover: `/kurji/kurji/${id}?type=image/webp&max=500_2`, ...extra },
})
const present = (mode, id, extra = {}) => ({ mode, item: { key: `${mode}:${id}`, id, ...extra } })
const state = (b = null, p = null) => ({ bed: b, present: p })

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
