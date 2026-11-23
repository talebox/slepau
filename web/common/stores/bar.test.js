/**
 * **One bar, three surfaces** (`docs/vidni.md` §7.2): what the launcher's pill,
 * home's strip and the serration's ear read. The owner, 2026-11-21: *"the older
 * song is shown for anything that only shows the store values"* — while a hand
 * is attached its own element holds the last song it played locally, so every
 * surface that read `$sound` kept naming the older song. Attached, the bar is
 * the screen's echo; detached, it is `$sound`, exactly as before.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"
import { bar$, remote$ } from "./bar.js"
import { sound } from "./sound.js"

const reset = () => {
	remote$.set(null)
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0, error: null })
}

test("detached, the bar is this device's own element", () => {
	reset()
	sound.set({
		id: "babab_dabab",
		src: "/kurji/kurji/babab_dabab",
		title: "Alejandro",
		playing: true,
		position: 31,
		duration: 240,
		error: null,
	})
	const bar = get(bar$)
	assert.equal(bar.remote, false)
	assert.equal(bar.title, "Alejandro")
	assert.equal(bar.src, "/kurji/kurji/babab_dabab")
	assert.equal(bar.playing, true)
	assert.equal(bar.position, 31)
	assert.equal(bar.duration, 240)
	assert.equal(bar.pending, null)
})

test("attached, the bar is the screen's echo — never the hand's older song", () => {
	reset()
	// the palm still holds the song it last played locally (what `begin_at`
	// leaves there while attached), and the room is on another
	sound.set({
		id: "babab_dabab",
		src: "/kurji/kurji/babab_dabab",
		title: "Alejandro",
		playing: false,
		position: 31,
		duration: 240,
		error: null,
	})
	remote$.set({
		device: "nunup-batum",
		name: "Kitchen",
		session: "album:k",
		index: 1,
		id: "babab_daccc",
		title: "Boys Boys Boys",
		artist: "Lady Gaga",
		place: "2 of 3",
		of: 3,
		position: 12,
		duration: 200,
		playing: true,
		at: 1_700_000_000_000,
		pending: null,
		present: null,
	})
	const bar = get(bar$)
	assert.equal(bar.remote, true)
	assert.equal(bar.device, "nunup-batum")
	assert.equal(bar.title, "Boys Boys Boys", "the session's track, not the palm's")
	assert.equal(bar.id, "babab_daccc")
	assert.equal(bar.src, "/kurji/kurji/babab_daccc")
	assert.equal(bar.place, "2 of 3")
	// the *echo's* clock, not the paused element's
	assert.equal(bar.position, 12)
	assert.equal(bar.duration, 200)
	assert.equal(bar.playing, true)
})

test("a screen on a single record keeps its id, and asks for its name", () => {
	reset()
	// A cast single record's echo: a record and its kind, no session, no item
	// title — `@stores/screens` puts the echo's `record` on `remote$.id` and
	// leaves `title` empty on purpose.
	remote$.set({
		device: "nunup-batum",
		name: "Kitchen",
		session: "",
		index: 0,
		id: "babab_daccc",
		kind: "audio",
		title: "",
		artist: "",
		place: "",
		of: 0,
		position: 8,
		duration: 120,
		playing: true,
		at: 1_700_000_000_000,
		pending: null,
		present: null,
	})
	const bar = get(bar$)
	assert.equal(bar.id, "babab_daccc", "the record the screen is holding")
	assert.equal(bar.src, "/kurji/kurji/babab_daccc")
	assert.equal(bar.title, "", "the facts door names it — never the screen's name")
	assert.equal(bar.under, "", "…so the pill asks `facts` with the id")
	assert.equal(bar.place, "", "a bare bed claims no place in an album")
	// **a presented record still names itself the same way** (the rule this one
	// follows): empty title with an id is "ask the facts door".
	assert.equal(bar.duration, 120, "the clock is still the echo's")
})

test("a request in flight rides the bar without becoming its word", () => {
	reset()
	remote$.set({
		device: "nunup-batum",
		name: "Kitchen",
		session: "album:k",
		index: 1,
		id: "babab_daccc",
		title: "Boys Boys Boys",
		artist: "",
		place: "2 of 3",
		of: 3,
		position: 12,
		duration: 200,
		playing: true,
		at: 1_700_000_000_000,
		pending: { verb: "load", at: 1_700_000_000_100, from: "hahad", title: "Slack Tide", session: "album:k", index: 0 },
		present: null,
	})
	const bar = get(bar$)
	assert.equal(bar.title, "Boys Boys Boys", "the echo is still the bar's word")
	assert.equal(bar.pending.verb, "load")
	assert.equal(bar.pending.title, "Slack Tide", "…and the request is said beside it")
})

test("a presentation names its own record, while the bed keeps the clock", () => {
	reset()
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0, error: null })
	remote$.set({
		device: "nunup-batum",
		name: "Kitchen",
		session: "album:k",
		index: 0,
		id: "babab_daccc",
		title: "Slack Tide",
		artist: "",
		place: "1 of 3",
		of: 3,
		position: 40,
		duration: 200,
		playing: true,
		at: 1_700_000_000_000,
		pending: null,
		present: { record: "babab_daddd", kind: "note", at: 1_700_000_000_000 },
	})
	const bar = get(bar$)
	assert.equal(bar.id, "babab_daddd", "the presented record is what the bar names")
	assert.equal(bar.src, "/kurji/kurji/babab_daddd")
	assert.equal(bar.title, "", "its own name comes from the facts door, not a guess")
	assert.equal(bar.position, 40, "the clock is still the bed's")
	assert.equal(bar.playing, true)
})
