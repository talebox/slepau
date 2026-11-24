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

test("a presented picture names its own record, while the bed keeps the clock", () => {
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
		present: { record: "babab_daddd", kind: "raster", at: 1_700_000_000_000 },
	})
	const bar = get(bar$)
	assert.equal(bar.id, "babab_daddd", "the presented picture is kurji's, and the bar names it")
	assert.equal(bar.src, "/kurji/kurji/babab_daddd")
	assert.equal(bar.title, "", "its own name comes from the facts door, not a guess")
	assert.equal(bar.position, 40, "the clock is still the bed's")
	assert.equal(bar.playing, true)
})

// **A note is chunk's record** (`stage.js::chunk_owned`): its id at kurji's
// `/{id}/peaks` and `/{id}/facts` can only be refused — the owner's report
// (2026-11-22) is exactly these two requests, every echo. The bar must keep the
// bed and hand the pill/ear nothing else, while a note is up.
test("a note over the bed is drawn nowhere by the bar — the bed keeps the pill", () => {
	reset()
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
		present: { record: "tadok_lifap", kind: "note", at: 1_700_000_000_000 },
	})
	const bar = get(bar$)
	assert.equal(bar.id, "babab_daccc", "the note's id is never the bar's record")
	assert.equal(bar.src, "/kurji/kurji/babab_daccc", "the music still has its face")
	assert.equal(bar.title, "Slack Tide", "the bed is what is playing")
	assert.equal(bar.under, "Slack Tide")
	assert.equal(bar.position, 40, "the clock is still the bed's")
	assert.equal(bar.present.record, "tadok_lifap", "the card still says the note is up (§7.13)")
})

// **The top channel owns the transport** (the surface audit, 2026-11-27): while
// a film is up, the bed is paused and the film's `show` clock is what a hand
// reads — the phone used to clock the *music* while a film played, and had no
// press that could pause the film.
test("a film's own clock is the bar's, and it says the transport is the film's", () => {
	reset()
	remote$.set({
		device: "nunup-batum",
		name: "Kitchen",
		session: "album:k",
		index: 1,
		id: "babab_daccc",
		title: "Slack Tide",
		artist: "",
		place: "2 of 3",
		of: 3,
		// the bed's own sample: paused under the film, at its frozen second
		position: 40,
		duration: 200,
		playing: false,
		at: 1_700_000_000_000,
		pending: null,
		present: {
			record: "babab_dafilm",
			kind: "video",
			at: 1_700_000_000_000,
			until: 0,
			position: 62,
			duration: 600,
			playing: true,
		},
	})
	const bar = get(bar$)
	assert.equal(bar.film, true, "the bar says the transport is a film's")
	assert.equal(bar.id, "babab_dafilm", "the film is what the bar names")
	assert.equal(bar.position, 62, "the film's clock, not the paused bed's")
	assert.equal(bar.duration, 600)
	assert.equal(bar.playing, true)
	// a still keeps the bed's clock — it has no clock of its own
	remote$.set({
		device: "nunup-batum",
		name: "Kitchen",
		id: "babab_daccc",
		title: "Slack Tide",
		position: 40,
		duration: 200,
		playing: true,
		present: { record: "babab_dapic", kind: "raster", at: 1_700_000_000_000 },
	})
	const still = get(bar$)
	assert.equal(still.film, false)
	assert.equal(still.position, 40, "the music under a picture is still the clock")
	assert.equal(still.playing, true)
})

// **The spy**: the pill asks `@stores/peaks`/`@stores/facts` with `bar.id` and
// the ear parses `bar.src` — those are kurji's record doors, so a note's id must
// never reach `fetch` through the bar.
test("a note's id is never asked at kurji's doors, and a picture's is", async () => {
	const { id_of, peaks_of } = await import("./peaks.js")
	const { facts_of } = await import("./facts.js")
	const asked = []
	globalThis.fetch = async (url) => {
		asked.push(String(url))
		return { status: 404, ok: false, headers: { get: () => null }, json: async () => null }
	}
	reset()
	const echo = (present) => ({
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
		present,
	})

	remote$.set(echo({ record: "tadok_lifap", kind: "note", at: 1_700_000_000_000 }))
	const bar = get(bar$)
	// what the two faces of the bar actually ask for
	await Promise.all([peaks_of(bar.id), facts_of(bar.id), peaks_of(id_of(bar.src))])
	assert.equal(bar.id, "babab_daccc", "the note's id is never the bar's record")
	assert.ok(
		asked.every((url) => !url.includes("tadok_lifap")),
		`a note's id reached a kurji door: ${asked}`
	)

	remote$.set(echo({ record: "babab_dacee", kind: "raster", at: 1_700_000_000_000 }))
	const picture = get(bar$)
	await Promise.all([peaks_of(picture.id), facts_of(picture.id)])
	assert.equal(picture.id, "babab_dacee")
	assert.ok(
		asked.some((url) => url.includes("babab_dacee")),
		"a picture is kurji's: its own face and facts are asked"
	)
	delete globalThis.fetch
})
