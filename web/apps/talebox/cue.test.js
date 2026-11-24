/**
 * **The room's one row, without a browser** (`docs/vidni.md` §7.1, §7.2): the
 * row's shape and its four groups, the **translator** that turns a press into an
 * act, the two clocks a hand's "sending…" is derived from, and the list a bed
 * names without carrying.
 *
 * Every cell here is a rule the store obeys and the box is asked to obey — no
 * socket, no element, no catalogue (`items_of`'s owners are the surfaces', and a
 * cell that needed one would be a cell about kurji).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import {
	AUTHORITY_MS,
	GROUPS,
	NOTE,
	STAGE_FRESH_MS,
	STAGE_BEAT_MS,
	QUIET_SAID,
	act_of,
	bed_of,
	claim_up,
	clock,
	clock_of,
	contested,
	dismissable_of,
	error_said_of,
	fresh_rows,
	holder_of,
	home_key_of,
	home_of,
	home_said_of,
	listed,
	NO_BED,
	obey_pose,
	owed,
	pending_of,
	pose_word_of,
	row_of,
	show_of,
	shown_of,
	stale,
	strip_of_bar,
	shown_said,
	active_of,
	attach_row,
	control_of,
	up,
} from "./cue.js"

const at = 1_700_000_000_000

/** The store's source: one cell below is about the *reader* of `GROUPS`, which
 *  is the seam `screens.js::press` is and has no unit-test host of its own. */
const SCREENS = readFileSync(new URL("../../common/stores/screens.js", import.meta.url), "utf8")

/** A bed the row can name: a list (`{kind, source}`), a lone record, or nothing. */
const list_bed = (extra = {}) => ({ kind: "album", source: "[\"A\",\"B\"]", index: 0, position: 0, playing: true, at, ...extra })
const record_bed = (extra = {}) => ({ record: "babab_dabab", index: 0, position: 0, playing: true, at, ...extra })

/** A row as the box holds it — every group, and the act's own clock (when, who). */
const state = ({ idles = "gear", bed = list_bed(), show = null, name = "", error = "", pose = "", when = at, by = "phone" } = {}) => ({
	at: when,
	by,
	name,
	idle: idles,
	bed,
	show,
	error,
	pose,
})

// ── the row ─────────────────────────────────────────────────────────────

test("a row is the act's clock, its author, and four groups", () => {
	assert.deepEqual(GROUPS, ["bed", "show", "idle", "name"])
	const row = row_of(JSON.stringify(state({ idles: { record: "babab_daccc", kind: "raster" }, name: "Kitchen" })))
	assert.equal(row.at, at)
	assert.equal(row.by, "phone")
	assert.equal(row.name, "Kitchen")
	assert.deepEqual(row.idle, { record: "babab_daccc", kind: "raster" })
	assert.equal(row.show, null, "nothing is up over the bed")
	assert.equal(row.error, "")
	// a string is the socket's value, parsed the same way — and garbage, or a
	// row with no clock, is not state at all
	assert.equal(row_of(JSON.stringify(state())).bed.index, 0)
	assert.equal(row_of("not json"), null)
	assert.equal(row_of(null), null)
	assert.equal(row_of({ by: "phone", bed: list_bed() }), null, "no clock, no row")
	// the numbers a strip may not draw are floored to zero, never NaN
	const floored = row_of(state({ bed: list_bed({ position: NaN, duration: -4 }) }))
	assert.deepEqual([floored.bed.position, floored.bed.duration], [0, 0])
	// **the two closed words on the row**: an `error` outside `ERRORS` is no word
	// at all, and a pose outside `POSE_WORDS` is nobody's
	assert.equal(row_of(state({ error: "media" })).error, "media")
	assert.equal(row_of(state({ error: "a stack trace" })).error, "")
	assert.equal(row_of(state({ pose: "screen" })).pose, "screen")
	assert.equal(row_of(state({ pose: "tv" })).pose, "")
})

/**
 * **The four groups have one owner** (`GROUPS`), and the store reads it.
 *
 * `screens.js::press` asks an act which groups it named so the card can say
 * "sending…" — and it used to spell the same four words in its own filter. Two
 * spellings of a closed vocabulary is one that can grow a fifth group and one
 * that cannot: a fifth group in `act_of` would have been an act whose state the
 * card never said was on its way. So there is one list, and the store filters
 * with it.
 */
test("a press's groups are GROUPS, and the store filters with the owner", () => {
	const acts = [
		act_of("load", { at, by: "phone", session: { kind: "album", key: "[\"A\"]", items: [{ id: "a" }] } }),
		act_of("play", { at, by: "phone", record: "babab_dabab" }),
		act_of("pause", { at, by: "phone", row: row_of(state()) }),
		act_of("seek", { at, by: "phone", position: 4 }),
		act_of("skip", { at, by: "phone", row: row_of(state()) }),
		act_of("stop", { at, by: "phone" }),
		act_of("release", { at, by: "phone" }),
		act_of("present", { at, by: "phone", record: "babab_dabab", kind: "note" }),
		act_of("dismiss", { at, by: "phone" }),
		act_of("pin", { at, by: "phone", home: "gear" }),
		act_of("name", { at, by: "phone", name: "Kitchen" }),
	]
	for (const act of acts) {
		assert.ok(act, "the verb names an act")
		for (const key of Object.keys(act)) {
			if (key === "at" || key === "by") continue
			assert.ok(GROUPS.includes(key), `an act names \`${key}\`, which is not one of GROUPS`)
		}
	}
	// …and the store's filter is the owner's list, never the four words again
	assert.match(SCREENS, /GROUPS\.filter\(/, "the store marks the groups with GROUPS")
	assert.doesNotMatch(
		SCREENS,
		/\["bed", "show", "idle", "name"\]/,
		"the store spells the four groups a second time — cue.js::GROUPS is the owner",
	)
})

test("a bed names a list or one record, never both and never neither", () => {
	// **an album or a playlist**: the list owner's key is the body
	const list = bed_of({ kind: "album", source: "[\"A\",\"B\"]", index: 3, position: 12, duration: 200, playing: true, at })
	assert.equal(listed(list), true)
	assert.equal(list.record, "", "a list names no record — its items are the owner's")
	assert.equal(list.index, 3)
	assert.equal(list.position, 12)
	// **a lone record**: its own id is the body, and no list is claimed
	const one = bed_of({ record: "babab_dabab", position: 4, duration: 9, playing: false, at })
	assert.equal(listed(one), false)
	assert.equal(one.record, "babab_dabab")
	assert.equal(one.playing, false)
	// nothing at all is the room's empty bed, and `bed_of` answers every field so
	// a reader never asks whether one is there
	assert.deepEqual(bed_of(null), { kind: "", source: "", record: "", index: 0, position: 0, duration: 0, playing: false, at: 0 })
	assert.equal(listed(bed_of(undefined)), false)
})

test("a show is a record or a list, and a film's clock rides it", () => {
	const film = show_of({ record: "babab_dafilm", kind: "video", index: 0, position: 42, duration: 90, playing: false, at, until: 0 })
	assert.equal(film.record, "babab_dafilm")
	assert.equal(film.kind, "video")
	assert.equal(film.position, 42, "the film's second, written by the device")
	assert.equal(film.playing, false, "…and whether it is playing: a reload reads both")
	assert.equal(film.list, null)
	// a **reel** is a list and a place in it
	const reel = show_of({ list: { kind: "reel", source: "album:babab_danote" }, index: 2, at, until: at + 8_000 })
	assert.deepEqual(reel.list, { kind: "reel", source: "album:babab_danote" })
	assert.equal(reel.index, 2)
	assert.equal(reel.until, at + 8_000, "a slideshow's own hold")
	// nothing up is `null`, and a row that names nothing is nothing
	assert.equal(show_of(null), null)
	assert.equal(show_of({}), null)
	assert.equal(show_of({ position: 4 }), null, "a clock with no body is no show")
})

test("a screen's idle is the gear, a list or a record — and a pin from a surface reads too", () => {
	assert.equal(home_of(null), "gear")
	assert.equal(home_of("gear"), "gear")
	assert.deepEqual(home_of({ kind: "playlist", source: "playlist:ana/x" }), { kind: "playlist", source: "playlist:ana/x" })
	assert.deepEqual(home_of({ record: "babab_danot", kind: "note" }), { record: "babab_danot", kind: "note" })
	// **a press pins a resolved list** (`Cast.svelte`'s reel): the row names it by
	// its owner's key, so the surface's session becomes `{kind, source}`
	assert.deepEqual(home_of({ session: { kind: "reel", key: "album:babab_danote", items: [{ id: "x" }] } }), {
		kind: "reel",
		source: "album:babab_danote",
	})
	// a value this build cannot read is **the gear**, never a pin nobody wrote
	assert.equal(home_of({}), "gear")
	assert.equal(home_of({ session: { items: [] } }), "gear")
	// …and a hand reads it in one phrase, off the row: a release's landing
	assert.equal(home_said_of("gear"), "home: the gear")
	assert.equal(home_said_of({ kind: "album", source: "k" }), "home: an album")
	assert.equal(home_said_of({ kind: "playlist", source: "playlist:x" }), "home: a playlist")
	assert.equal(home_said_of({ record: "babab_danot", kind: "note" }), "home: babab_danot")
	// the identity without the words: what "the same idle" means
	assert.equal(home_key_of("gear"), "gear")
	assert.equal(home_key_of({ kind: "album", source: "k" }), "list:album:k")
	assert.equal(home_key_of({ record: "r", kind: "note" }), "record:r")
})

// ── the translator ──────────────────────────────────────────────────────

test("a press becomes an act: each verb's own groups and fields", () => {
	const row = row_of(state({ bed: list_bed({ index: 2 }) }))
	const session = { kind: "album", key: "[\"A\",\"B\"]", title: "B", items: [{ id: "r1" }, { id: "r2" }, { id: "r3" }], index: 1 }
	const act = (verb, opts = {}) => {
		const built = act_of(verb, { at, by: "phone", row, ...opts })
		assert.ok(built, `${verb} asks for something`)
		assert.equal(built.at, at, "the act carries the press's own clock")
		assert.equal(built.by, "phone", "and its author")
		return built
	}
	// **`load` names two groups in one act** (§7.1): the list the bed becomes,
	// and the show it clears — a new bed is what a show never survives. Inside the
	// bed only what a load decides: the list, the item, the clock's zero — and
	// `record: null`, because a bed names a list **or** a record
	assert.deepEqual(act("load", { session }), {
		at,
		by: "phone",
		bed: { kind: "album", source: "[\"A\",\"B\"]", record: null, index: 1, position: 0, duration: 0, playing: true },
		show: null,
	})
	// **a reel is not a bed** (§7.3): a load of one is a slideshow, and it clears
	// the thing it replaced on **both** sides — the bed, and the show's record,
	// because a show is a record *or* a list and a merge that named only the list
	// would leave the record behind (and the box refuses that show)
	assert.deepEqual(act("load", { session: { ...session, kind: "reel", key: "album:babab_danote" } }), {
		at,
		by: "phone",
		show: {
			list: { kind: "reel", source: "album:babab_danote" },
			index: 1,
			record: null,
			kind: null,
			until: null,
		},
		bed: { kind: null, source: null, record: null, index: 0, position: 0, duration: 0, playing: false },
	})
	// **a single record takes the bed's body** — and the list's two fields go by
	// name, because a patch cannot clear a field it does not name
	assert.deepEqual(act("play", { record: "babab_dabab", kind: "audio" }), {
		at,
		by: "phone",
		bed: { kind: null, source: null, record: "babab_dabab", index: 0, position: 0, duration: 0, playing: true },
	})
	// a `play` with no record is the transport's own resume
	assert.deepEqual(act("play"), { at, by: "phone", bed: { playing: true } })
	// **a pause names the second it paused at** — the row's sample, extrapolated
	const at_ten = row_of(state({ bed: list_bed({ position: 10, playing: true, at: at - 2_000 }) }))
	assert.deepEqual(act_of("pause", { at, by: "phone", row: at_ten }), {
		at,
		by: "phone",
		bed: { playing: false, position: 12 },
	})
	// **a pause cannot write a second past the track's own end** (`session.js::
	// expected_at`): a frozen playing sample five minutes old answers its length,
	// so the act that freezes the screen freezes on 200, not on 490
	const overrun = row_of(
		state({ bed: list_bed({ position: 190, duration: 200, playing: true, at: at - 300_000 }) }),
	)
	assert.deepEqual(act_of("pause", { at, by: "phone", row: overrun }), {
		at,
		by: "phone",
		bed: { playing: false, position: 200 },
	})
	assert.deepEqual(act("seek", { position: 61 }), { at, by: "phone", bed: { position: 61 } })
	// **`skip` is the index and nothing else** — a hand that has no list still
	// knows where the list is going, and the device resolves who is there
	assert.deepEqual(act("skip"), { at, by: "phone", bed: { index: 3, position: 0, playing: true } })
	// a slideshow's skip is its own place, and a step clears the hold it replaced
	const reel_row = row_of(state({ show: { list: { kind: "reel", source: "album:a" }, index: 0, at, until: at + 8_000 } }))
	assert.deepEqual(act_of("skip", { at, by: "phone", row: reel_row }), {
		at,
		by: "phone",
		show: { index: 1, until: null },
	})
	// …and the room's own left arrow is the same act on a named place
	assert.deepEqual(act_of("skip", { at, by: "phone", row, index: 1 }).bed, { index: 1, position: 0, playing: true })
	// **`stop`/`release` empty both channels** and leave the idle alone (§7.5);
	// `null` is how a field is gone, so no reader can take it for a body
	const quiet = { kind: null, source: null, record: null, index: 0, position: 0, duration: 0, playing: false }
	assert.deepEqual(act("stop"), { at, by: "phone", bed: quiet, show: null })
	assert.deepEqual(act("release"), { at, by: "phone", bed: quiet, show: null })
	// a show is a record over the bed, and a dismiss is its absence — **`list: null`**
	// because a record arriving over a reel steps the list off by name (§7.3)
	assert.deepEqual(act("present", { present: "babab_danot", kind: NOTE }), {
		at,
		by: "phone",
		show: { record: "babab_danot", kind: NOTE, list: null, until: null },
	})
	assert.deepEqual(act("dismiss"), { at, by: "phone", show: null })
	// a hand names a screen, and a pin is its idle *and* the screen taken with it
	assert.deepEqual(act("name", { name: "Kitchen" }), { at, by: "phone", name: "Kitchen" })
	assert.deepEqual(act("pin", { home: { record: "babab_danot", kind: "note" } }), {
		at,
		by: "phone",
		idle: { record: "babab_danot", kind: "note" },
		bed: quiet,
		show: null,
	})
	// §7.10's way out is a pose row, and nothing else is in it — **the wire's own
	// shape**: `Pose {word, at, by}`, never a pre-migration `pose` field
	assert.deepEqual(act("pose", { pose: "hand" }), { at, by: "phone", word: "hand" })
})

test("a show changes sides: a record over a reel, and a reel over a record", () => {
	// **a show is a record OR a list** (`db/cue.rs::Show::validate`), and the box
	// *merges* a `show` patch into the group it holds (`ShowPatch::onto`): a
	// translator that named only the side it was setting would leave the other
	// side behind and the box would refuse the merged show — a hand's Present over
	// a reel, or a reel loaded over a note, would simply never land.
	const reel_row = row_of(
		state({ show: { list: { kind: "reel", source: "album:babab_danote" }, index: 0, at, until: at + 8_000 } }),
	)
	const over_reel = act_of("present", { at, by: "phone", row: reel_row, present: "babab_danot", kind: NOTE })
	assert.equal(over_reel.show.list, null, "the list is cleared by name")
	// the box's own merge, folded the way `ShowPatch::onto` folds it
	const merged = show_of({ ...reel_row.show, ...over_reel.show })
	assert.equal(merged.record, "babab_danot")
	assert.equal(merged.list, null, "the merged show is one record, never both")

	// …and the other way: a reel over a presented note
	const note_row = row_of(state({ show: { record: "babab_danot", kind: NOTE, at } }))
	const over_note = act_of("load", {
		at,
		by: "phone",
		row: note_row,
		session: { kind: "reel", key: "album:babab_danote", items: [{ id: "p1" }], index: 0 },
	})
	assert.equal(over_note.show.record, null, "the record is cleared by name")
	const other = show_of({ ...note_row.show, ...over_note.show })
	assert.equal(other.record, "")
	assert.deepEqual(other.list, { kind: "reel", source: "album:babab_danote" })
})

test("a press that asks for nothing writes no row at all", () => {
	const row = row_of(state())
	// a verb this build does not know — a screen that obeyed it would be taking
	// orders in a stranger's vocabulary
	for (const bad of ["here", "refused", "PLAY", "", undefined, null])
		assert.equal(act_of(bad, { at, by: "phone", row }), null, `'${bad}' is no act`)
	// a payload the verb cannot act without
	assert.equal(act_of("load", { at, by: "phone" }), null, "a load with no list")
	assert.equal(act_of("load", { at, by: "phone", session: { key: "k", items: [] } }), null, "a list with no items")
	assert.equal(act_of("seek", { at, by: "phone" }), null, "a seek with nowhere to go")
	assert.equal(act_of("seek", { at, by: "phone", position: -3 }), null)
	assert.equal(act_of("name", { at, by: "phone" }), null, "a name that names nothing")
	assert.equal(act_of("pin", { at, by: "phone" }), null, "a pin that pins nothing")
	assert.equal(act_of("pose", { at, by: "phone", pose: "tv" }), null, "a pose outside the closed words")
	assert.equal(act_of("present", { at, by: "phone" }), null, "a present of nothing")
	// **a skip at the end of what is not a list is no act**: a single record's
	// next item is the room's own ±10 s, not a row
	assert.equal(act_of("skip", { at, by: "phone", row: row_of(state({ bed: record_bed() })) }), null)
	assert.equal(act_of("skip", { at, by: "phone", row: null }), null, "a hand that has read no row")
	// **a film's transport needs a film**: a still has no clock to press
	const still = row_of(state({ show: { record: "r", kind: "raster", at } }))
	assert.equal(act_of("present_toggle", { at, by: "phone", row: still }), null)
	assert.equal(act_of("present_step", { at, by: "phone", row: still, position: 10 }), null)
})

test("a film's transport from a hand is a patch on the show's own clock", () => {
	// **the hand has no element** (§7.3): its pause is the film's own clock, where
	// the sample says the film is now — never the bed's, which is paused under it
	const film = row_of(
		state({ show: { record: "babab_dav", kind: "video", position: 12, playing: true, at: at - 2_000 } })
	)
	assert.deepEqual(act_of("present_toggle", { at, by: "phone", row: film }), {
		at,
		by: "phone",
		show: { playing: false, position: 14 },
	})
	const paused = row_of(
		state({ show: { record: "babab_dav", kind: "video", position: 14, playing: false, at } })
	)
	assert.deepEqual(act_of("present_toggle", { at, by: "phone", row: paused }), {
		at,
		by: "phone",
		show: { playing: true, position: 14 },
	})
	// ±10 s is a position on the same group
	assert.deepEqual(act_of("present_step", { at, by: "phone", row: film, position: -10 }), {
		at,
		by: "phone",
		show: { position: 4, playing: true },
	})
})

// ── the two clocks, and what is on its way ──────────────────────────────

test("an act names the groups it is about, and no other", () => {
	// **a patch, not a row** (§7.1): the groups an act names are the ones it
	// changes, and a group it never names is a group it cannot clobber — which is
	// why `pause` no longer has to restate the session and the idle
	const row = row_of(state({ bed: list_bed(), show: { record: "r", kind: NOTE, at } }))
	const session = { kind: "album", key: "k", items: [{ id: "r1" }], index: 0 }
	const groups_of = (verb, opts) => Object.keys(act_of(verb, { at, by: "phone", row, ...opts })).sort()
	assert.deepEqual(groups_of("pause"), ["at", "bed", "by"])
	assert.deepEqual(groups_of("play"), ["at", "bed", "by"])
	assert.deepEqual(groups_of("skip"), ["at", "bed", "by"])
	assert.deepEqual(groups_of("seek", { position: 2 }), ["at", "bed", "by"])
	assert.deepEqual(groups_of("dismiss"), ["at", "by", "show"])
	assert.deepEqual(groups_of("present", { present: "r" }), ["at", "by", "show"])
	assert.deepEqual(groups_of("load", { session }), ["at", "bed", "by", "show"])
	assert.deepEqual(groups_of("name", { name: "Kitchen" }), ["at", "by", "name"])
	assert.deepEqual(groups_of("pin", { home: "gear" }), ["at", "bed", "by", "idle", "show"])
	// and inside a group, only the fields the verb decides: a `skip` never restates
	// the list it is stepping through, and a `pause` never names the record
	assert.deepEqual(Object.keys(act_of("skip", { at, by: "phone", row }).bed).sort(), ["index", "playing", "position"])
	assert.deepEqual(Object.keys(act_of("pause", { at, by: "phone", row }).bed).sort(), ["playing", "position"])
	assert.deepEqual(Object.keys(act_of("dismiss", { at, by: "phone", row })), ["at", "by", "show"])
	// a field an act clears is `null`, never an empty string a reader could take
	// for a value: the list's two fields, and the record a list replaced
	const lone = act_of("play", { at, by: "phone", row, record: "babab_dabab" })
	assert.deepEqual([lone.bed.kind, lone.bed.source], [null, null])
	assert.deepEqual(Object.keys(NO_BED).filter((k) => NO_BED[k] === null).sort(), ["kind", "record", "source"])
})

test("pending is derived: my act's clock against the group it named", () => {
	const row = row_of(state({ bed: list_bed({ at }), show: null, when: at }))
	// my act is newer than the bed's clock: it is on its way
	assert.deepEqual(pending_of({ at: at + 100, verb: "skip", groups: ["bed"], title: "Fern" }, row), {
		verb: "skip",
		at: at + 100,
		title: "Fern",
	})
	// …the row's bed clock has caught up, so there is nothing to say
	assert.equal(pending_of({ at: at, verb: "skip", groups: ["bed"] }, row), null)
	assert.equal(pending_of({ at: at - 1, verb: "skip", groups: ["bed"] }, row), null)
	// **a `load` names two groups and both must answer**: the bed has landed and
	// the show has not, so the press is still on its way
	const half = row_of(state({ bed: list_bed({ at: at + 5 }), show: { record: "r", kind: "note", at }, when: at + 5 }))
	assert.ok(pending_of({ at: at + 4, verb: "load", groups: ["bed", "show"] }, half), "one group answered is not both")
	// a `show: null` act has no clock of its own, so the row's own `at` answers it
	assert.equal(pending_of({ at: at, verb: "dismiss", groups: ["show"] }, row), null)
	assert.ok(pending_of({ at: at + 9, verb: "dismiss", groups: ["show"] }, row))
	// no act, nothing in flight
	assert.equal(pending_of(null, row), null)
	assert.equal(pending_of({ at: 0, groups: ["bed"] }, row), null)
	// **a row that is gone answers nothing** (the surface audit, 2026-11-27):
	// without a row there is no group clock to wait on, so `sending…` cannot
	// stand for ever over a television that is off
	assert.equal(pending_of({ at: at + 9, groups: ["show"] }, null), null)
})

test("a claim stands only while its row is fresh; a gone screen says one sentence", () => {
	// **the claim's own liveness question** (`@stores/screens::claim`): a row
	// inside `STAGE_FRESH_MS` is a screen, a deleted row and a row past the window
	// are not — the hand's bar goes back to its own palm instead of counting up a
	// television that is off.
	assert.equal(claim_up({ at }, at + STAGE_FRESH_MS), true)
	assert.equal(claim_up({ at }, at + STAGE_FRESH_MS + 1), false)
	assert.equal(claim_up(null, at), false)
	assert.equal(QUIET_SAID, "The screen went quiet.")
})

test("the device draws only the groups that moved, by their own law", () => {
	const before = row_of(state({ bed: list_bed({ at }), show: null, when: at }))
	// nothing moved: a redelivered row is a no-op
	assert.deepEqual(owed(before, state({ bed: list_bed({ at }), show: null, when: at })), {
		bed: false,
		show: false,
		idle: false,
		name: false,
	})
	// **a stale group loses alone while its sibling lands**: the bed's clock is
	// older than the one drawn, and the show is new — the show is drawn, the bed
	// is not, and the row around it being newer changes nothing
	const next = state({
		bed: list_bed({ at: at - 500 }),
		show: { record: "babab_danot", kind: NOTE, at: at + 20, playing: true },
		when: at + 20,
	})
	assert.deepEqual(owed(before, next), { bed: false, show: true, idle: false, name: false })
	// the other way round, and both at once
	assert.deepEqual(owed(before, state({ bed: list_bed({ at: at + 1, index: 1 }), show: null, when: at + 1 })).bed, true)
	assert.deepEqual(owed(before, state({ bed: list_bed({ at: at + 1 }), show: { record: "r", kind: NOTE, at: at + 1 }, when: at + 1 })), {
		bed: true,
		show: true,
		idle: false,
		name: false,
	})
	// **a show that came down** has no clock, so its absence is news when the row
	// is newer than the one drawn — and nothing at all when it was already down
	const up_row = row_of(state({ show: { record: "r", kind: NOTE, at }, when: at }))
	assert.equal(owed(up_row, state({ show: null, when: at + 3 })).show, true)
	assert.equal(owed(before, state({ show: null, when: at + 3 })).show, false)
	// the two clockless groups are compared by value: the same idle twice is
	// nothing, and a pin that moved is a drawing
	assert.equal(owed(before, state({ idles: "gear", when: at + 3 })).idle, false)
	assert.equal(owed(before, state({ idles: { record: "r", kind: "note" }, when: at + 3 })).idle, true)
	assert.equal(owed(before, state({ name: "Kitchen", when: at + 3 })).name, true)
	// a device's first row owes what it names, and a row of nothing owes nothing
	assert.deepEqual(owed(null, state()), { bed: true, show: false, idle: false, name: false })
	assert.deepEqual(owed(null, { at }), { bed: false, show: false, idle: false, name: false })
	assert.deepEqual(owed(null, null), { bed: false, show: false, idle: false, name: false })
})

test("the film's clock is the row's, so it survives a reload", () => {
	// a screen that reloaded reads one row: what is up, and where the film is
	const reloaded = row_of(state({ bed: { ...record_bed(), at }, show: { record: "babab_dafilm", kind: "video", position: 42, duration: 90, playing: false, at } }))
	assert.equal(owed(null, reloaded).show, true, "the film is drawn again")
	assert.deepEqual(
		[reloaded.show.record, reloaded.show.kind, reloaded.show.position, reloaded.show.playing],
		["babab_dafilm", "video", 42, false],
		"paused at the second it was paused at — the device writes it, so the row carries it",
	)
	// and a hand reads the same clock off the row's sample (`session.js::bar_at`
	// is that arithmetic; the row is the only source)
	assert.equal(reloaded.show.at, at)
})

test("authority is the last hand, and the device's own echo is nobody's", () => {
	// a row the screen wrote (it beats its own clock) is not a hand holding it
	assert.deepEqual(holder_of(state({ by: "kitchen" }), "kitchen", at + 1_000), {
		from: "",
		at,
		live: false,
		until: at + AUTHORITY_MS,
	})
	// a row a hand wrote is a hold, for thirty minutes
	const held = holder_of(state({ by: "phone" }), "kitchen", at + 1_000)
	assert.equal(held.from, "phone")
	assert.equal(held.live, true)
	assert.equal(held.until, at + AUTHORITY_MS)
	// and it stops being a hold the moment authority expires
	assert.equal(holder_of(state({ by: "phone" }), "kitchen", at + AUTHORITY_MS).live, false)
	assert.equal(contested({ at }, at + AUTHORITY_MS - 1), true)
	assert.equal(contested({ at }, at + AUTHORITY_MS), false, "the edge is the edge")
	assert.equal(contested(null), false)
	assert.equal(holder_of(null), null)
})

test("a row older than two minutes is not content, and the edge is exact", () => {
	assert.equal(stale({ at }, at + 2 * 60_000 - 1), false)
	assert.equal(stale({ at }, at + 2 * 60_000), true)
	assert.equal(stale({ at }, at - 60_000), false, "a clock ahead of the page is skew, not age")
	assert.equal(stale({}), false)
	assert.equal(stale(null), false)
	// **the beat is a cadence of samples, not a clock** (§7.1): a hand's bar is
	// the page's arithmetic between two rows. The beat's own number is
	// `db/cue.rs::STAGE_BEAT_MS`'s, and `expiry.test.js` reads it out of the box
	// rather than re-asserting the literal here.
})

test("only a fresh row is a screen a hand may pick", () => {
	const now = at + 1_000
	assert.equal(up({ at }, now), true)
	assert.equal(up({ at }, at + STAGE_FRESH_MS + 1), false)
	assert.equal(up(null, now), false)
	// and the picker drops what went quiet on *its* clock, off the box's roster
	const rows = [{ device: "a", at }, { device: "b", at: at - STAGE_FRESH_MS - 1 }]
	assert.deepEqual(fresh_rows(rows, now).map((r) => r.device), ["a"])
	assert.deepEqual(fresh_rows(null, now), [])
})

/** A screen's row with one bed on it, and nothing else. */
const bed_row = (bed) => ({ at, device: "kitchen", bed })

test("a music bed that is playing is an ACTIVE screen", () => {
	// the owner's split (2026-12: *"active are the ones actually playing some form
	// of audio"*): a screen a hand is owed more visibility for than the rest.
	assert.equal(active_of(bed_row({ kind: "audio", record: "tadok_lifap", playing: true })), true)
	// a list on the bed is a music list — album and playlist are the row's own two
	// words for one (`session.js::KINDS`, `bed_of`'s doc)
	assert.equal(active_of(state({ bed: list_bed() })), true, "an album playing")
	assert.equal(active_of(state({ bed: list_bed({ kind: "playlist" }) })), true, "a playlist playing")
})

test("a film that is playing is an ACTIVE screen — its sound is its own show group", () => {
	// a film carries its own clock *and* its own sound, and the bed is paused under
	// it (§7.3): the case the card's old `shown` read as `nothing playing`
	assert.equal(
		active_of(
			state({
				bed: record_bed({ kind: "audio", playing: false }),
				show: { record: "film_rekad", kind: "video", playing: true },
			}),
		),
		true,
	)
})

test("a paused bed is a PASSIVE screen, however loud the record is", () => {
	assert.equal(active_of(bed_row({ kind: "audio", record: "tadok_lifap", playing: false })), false)
	// **a bed that names a lone record and no kind is a sound**: `kind` is the
	// list's word, and a single song has none — this is what `act_of("play")`
	// writes, and calling it passive made the hand's row vanish once the music
	// came from one record (the owner, 2026-11-27)
	assert.equal(active_of(bed_row({ kind: "", record: "tadok_lifap", playing: true })), true)
	// while a *still's* kind on the bed is a silent bed, record or no record
	assert.equal(active_of(bed_row({ kind: "raster", record: "nukok_fodol", playing: true })), false)
})

test("a note or a picture with no audio is a PASSIVE screen", () => {
	// a still is drawn, not played — and a bed that is a picture is silent
	assert.equal(
		active_of(
			state({
				bed: record_bed({ kind: "audio", playing: false }),
				show: { record: "tadok_lifap", kind: "note", playing: true },
			}),
		),
		false,
		"a note",
	)
	assert.equal(
		active_of(
			state({
				bed: record_bed({ kind: "audio", playing: false }),
				show: { record: "nukok_fodol", kind: "raster", playing: true },
			}),
		),
		false,
		"a picture",
	)
	assert.equal(active_of(bed_row({ kind: "raster", record: "nukok_fodol", playing: true })), false)
	assert.equal(active_of(null), false, "no row is not a sound")
})

test("a still over a bed that is playing is an ACTIVE screen — one hears the bed", () => {
	assert.equal(
		active_of(state({ show: { record: "nukok_fodol", kind: "raster", playing: true } })),
		true,
	)
})

test("a picker's row says a film is playing — one derivation, the attach row's own", () => {
	// the card's three words stay three; *playing* is the active answer, whichever
	// group carries the sound
	assert.equal(shown_said(state({ bed: record_bed({ kind: "audio" }) })), "playing")
	assert.equal(
		shown_said(
			state({
				bed: record_bed({ kind: "audio", playing: false }),
				show: { record: "film_rekad", kind: "video", playing: true },
			}),
		),
		"playing",
		"a film playing is not `nothing playing` — it is the sound of the room",
	)
	assert.equal(
		shown_said(state({ bed: record_bed({ kind: "audio", playing: false, position: 12 }) })),
		"paused",
		"held somewhere past its start",
	)
	assert.equal(
		shown_said(
			state({
				bed: record_bed({ kind: "audio", playing: false }),
				show: { record: "film_rekad", kind: "video", playing: false, position: 40 },
			}),
		),
		"paused",
		"a film paused at its own second is paused too",
	)
	assert.equal(shown_said(state({ bed: null })), "nothing playing")
	assert.equal(
		shown_said(state({ bed: null, show: { record: "nukok_fodol", kind: "raster", playing: false } })),
		"nothing playing",
		"a still is a picture, not a sound — nothing is playing",
	)
})

test("the attach row reads the *active* screens, and nothing else", () => {
	const playing = (device, name = "") => ({
		device,
		name,
		bed: { kind: "audio", record: "tadok_lifap", playing: true },
	})
	const paused = (device, name = "") => ({
		device,
		name,
		bed: { kind: "audio", record: "tadok_lifap", playing: false },
	})
	const film = (device, name = "") => ({
		device,
		name,
		bed: { kind: "audio", record: "tadok_lifap", playing: false },
		show: { record: "film_rekad", kind: "video", playing: true },
	})
	// **a lone record is a sound** (§7.2: a bed names a list *or* a record): its
	// `kind` is the list's word and a single song has none — judged by kind alone
	// the row disappeared the moment the music came from one record (the owner:
	// *"after hand detaches no more attach shown"*, 2026-11-27)
	const lone = { device: "tv", bed: { record: "tadok_lifap", kind: "", position: 30, duration: 200, playing: true } }
	assert.equal(active_of(lone), true, "a playing single record is active")
	assert.equal(attach_row([lone], "").say, "Attach to tv")
	assert.equal(active_of({ device: "tv", bed: { record: "tadok_lifap", playing: false } }), false, "paused is not")
	// none playing → no row at all: a passive screen keeps the pill's quieter door
	assert.equal(attach_row([], ""), null)
	assert.equal(attach_row([paused("porog")], ""), null, "a paused screen is not worth a line")
	// one playing → its name, the one press that attaches to it, and that screen's
	// own transport beside it (`control_of`: pause it without attaching)
	assert.deepEqual(attach_row([playing("kitchen", "Kitchen")], ""), {
		say: "Attach to Kitchen",
		act: "attach",
		device: "kitchen",
		control: { say: "Pause", act: "bed" },
	})
	// the house's habit when nobody has named it (§7.4): the id stands in
	assert.equal(attach_row([playing("kitchen")], "").say, "Attach to kitchen")
	// a paused screen beside the playing one is not offered — one playing is one press
	assert.equal(
		attach_row([paused("porog", "Porch"), playing("kitchen", "Kitchen")], "").device,
		"kitchen",
	)
	// two playing (a film is one) → the card's list, never a guess: a row per screen
	// would be home's second list, and each of those rows already has its transport
	// in the card
	assert.deepEqual(attach_row([playing("kitchen", "Kitchen"), film("hall", "Hall")], ""), {
		say: "2 screens are playing",
		act: "card",
		device: "",
		control: null,
	})
	// attached → **the same row, and its press lets go** (the owner: *"once a screen
	// is attached i can't detach from the same place i just attached?"*): the words
	// name the screen it is on, and the act is the detach beside the attach
	assert.deepEqual(attach_row([playing("kitchen", "Kitchen")], "kitchen"), {
		say: "Detach from Kitchen",
		act: "detach",
		device: "kitchen",
		control: null,
	})
	// a screen gone quiet is still the one this page is attached to: let go of the id
	assert.equal(attach_row([], "kitchen").say, "Detach from kitchen")
})

test("a screen's transport is for a screen making a sound, and a film's is the film's", () => {
	// the owner's control *outside* attachment: only what is audible can be paused,
	// and since active *is* playing, the one word is `Pause`
	const playing_row = {
		device: "kitchen",
		bed: { kind: "audio", record: "tadok_lifap", playing: true },
	}
	assert.deepEqual(control_of(playing_row), { say: "Pause", act: "bed" })
	assert.deepEqual(
		control_of({
			device: "hall",
			bed: { kind: "audio", record: "tadok_lifap", playing: false },
			show: { record: "film_rekad", kind: "video", playing: true },
		}),
		{ say: "Pause", act: "film" },
		"a film's transport is a show act — the bed's pause cannot act under it (§7.3)",
	)
	// **passive rows have none**: nothing audible is nothing to control
	assert.equal(control_of({ device: "porog", bed: { kind: "audio", playing: false } }), null)
	assert.equal(
		control_of({ device: "porog", show: { record: "nukok_fodol", kind: "raster", playing: true } }),
		null,
		"a picture is not a sound",
	)
})

// ── what a hand's strip reads ───────────────────────────────────────────

test("the clock is m:ss / m:ss, and never a dash", () => {
	assert.equal(clock(0), "0:00")
	assert.equal(clock(61.7), "1:01")
	assert.equal(clock(-4), "0:00")
	assert.equal(clock("nope"), "0:00")
	assert.equal(clock_of(161, 252), "2:41 / 4:12")
})

test("the card reads the bar, and only while the bar is the screen's", () => {
	// detached — no remote — the card has no bed to describe
	assert.equal(strip_of_bar(null), null)
	assert.equal(strip_of_bar({ remote: false }), null)
	const bar = {
		remote: true,
		device: "kitchen",
		name: "Kitchen",
		id: "babab_dabab",
		kind: "audio",
		title: "Fern",
		place: "2 of 9",
		playing: true,
		position: 161,
		duration: 252,
		present: null,
		home: "gear",
		error: "",
	}
	assert.deepEqual(strip_of_bar(bar), {
		name: "Kitchen",
		clock: "2:41 / 4:12",
		playing: true,
		said: "playing",
		title: "Fern",
		place: "2 of 9",
		home: "gear",
		home_said: "home: the gear",
		over: "",
		over_kind: "",
		over_said: "",
		error: "",
		error_said: "",
	})
	// **what is up over the bed** is the row's own show, placed by what it did to
	// the bed: a film owns the screen, everything else is over the music
	const note = strip_of_bar({ ...bar, present: { record: "babab_danot", kind: NOTE, at } })
	assert.equal(note.over, "babab_danot")
	assert.equal(note.over_said, "a note over the music")
	const film = strip_of_bar({ ...bar, present: { record: "babab_dafilm", kind: "video", at } })
	assert.equal(film.over_said, "a video on the screen")
	// and why nothing played rides the same fold
	assert.equal(strip_of_bar({ ...bar, error: "media" }).error_said, "won't play: the element refused it")
})

test("an error is a closed word, and a hand reads it as a sentence", () => {
	// the closed set itself is `db/cue.rs::ERRORS`'s, read out of the box in
	// `expiry.test.js`; this is what a hand reads for one
	assert.equal(error_said_of("media"), "won't play: the element refused it")
	assert.equal(error_said_of("unknown"), "won't play: the box has no such record")
	assert.equal(error_said_of("a stack"), "won't play: the screen could not play it")
	assert.equal(error_said_of(""), "", "a screen that plays says nothing about it")
})

test("a dismiss is offered only when something is up that a hand can take down", () => {
	// nothing up: no press
	assert.equal(dismissable_of(state({ show: null })), false)
	// a cast over the gear is anybody's to take down
	assert.equal(dismissable_of(state({ show: { record: "r", kind: NOTE, at } })), true)
	// **a pin is not a cast** (§7.5): the idle's own record is nobody's dismiss
	assert.equal(
		dismissable_of(state({ idles: { record: "r", kind: NOTE }, show: { record: "r", kind: NOTE, at } })),
		false,
	)
	assert.equal(
		dismissable_of(state({ idles: { record: "p", kind: "raster" }, show: { record: "r", kind: NOTE, at } })),
		true,
	)
	// a pinned **reel**: its items are the idle, so a show that is that list's
	// item is the home and not a cast
	assert.equal(
		dismissable_of(state({ idles: { kind: "reel", source: "album:a" }, bed: { ...list_bed({ source: "album:a", kind: "reel" }), at }, show: { record: "r", kind: "raster", list: { kind: "reel", source: "album:a" }, at } })),
		false,
	)
	assert.equal(
		dismissable_of(state({ idles: { kind: "reel", source: "album:a" }, show: { record: "r", kind: "raster", at } })),
		true,
	)
})

test("a play draws by the fetched kind, and a disagreeing hint draws nothing", () => {
	// the record's own probe decides the drawer, never the hand's word for it
	assert.equal(shown_of({ record: "r", kind: "audio" }, { kind: "audio", title: "Fern" }).mode, "sound")
	assert.equal(shown_of({ record: "r", kind: "video" }, { kind: "video" }).mode, "video")
	for (const kind of ["raster", "raw", "vector"]) assert.equal(shown_of({ record: "r" }, { kind }).mode, "image")
	assert.equal(shown_of({ record: "r", kind: NOTE }, { kind: NOTE, title: "T" }).mode, "note")
	// a hint that disagrees with the bytes draws the id and one sentence, and no
	// element at all (§4) — that is the kind gate, and it is this function's job
	const lie = shown_of({ record: "r", kind: "audio" }, { kind: "video" })
	assert.equal(lie.mode, "unknown")
	assert.match(lie.item.said, /The hand said audio; the box says video/)
	// an unknown draws its name and a sentence
	const unknown = shown_of({ record: "r" }, { kind: "unknown", said: "no such record" })
	assert.equal(unknown.mode, "unknown")
	assert.equal(unknown.item.said, "no such record")
	// a kind the stage has no drawer for says so, in the stage's own words
	assert.match(shown_of({ record: "r" }, { kind: "document" }).item.said, /not a document/)
	// **an empty note says so** (the surface audit, 2026-11-27): with no title and
	// no body it would be a black rectangle — the scrim, the hairline and the
	// corner clock around nothing. The stage draws its id and one sentence instead.
	const empty = shown_of({ record: "r" }, { kind: NOTE, title: " ", body: "" })
	assert.equal(empty.mode, "note")
	assert.equal(empty.item.said, "Nothing is written on this note.")
	assert.equal(shown_of({ record: "r" }, { kind: NOTE, title: "T", body: "" }).item.said, "")
})

test("a pose row carries the wire's word, and the device turns once when it hears it", async () => {
	// **the row is `pose/{device}`'s**, `Pose {word, at, by}` — a stage-shaped
	// object with a `pose` field is the split that made every ask look like
	// nothing on the wire (`docs/vidni.md` §7.10). The three words themselves are
	// `db/cue.rs::POSE_WORDS`'s, read out of the box in `expiry.test.js`.
	const pose_row = (word) => ({ word, at, by: "phone" })
	assert.equal(pose_word_of(pose_row("screen")), "screen")
	assert.equal(pose_word_of(pose_row("tv")), null)
	assert.equal(pose_word_of({}), null)
	assert.equal(pose_word_of(JSON.stringify(pose_row("hand"))), "hand")
	assert.equal(pose_word_of(state({ pose: "hand" })), null, "a stage row's `pose` is not a pose ask")
	// the rule has no browser in it: the turn is handed in, and counted
	let turned = []
	const turn = async (word) => turned.push(word)
	assert.equal(await obey_pose(pose_row("hand"), turn), "hand")
	assert.deepEqual(turned, ["hand"])
	assert.equal(await obey_pose(pose_row("tv"), turn), "")
	assert.deepEqual(turned, ["hand"], "a word this build cannot obey turns nothing")
})

/**
 * **The box keeps no per-group hand record; authority is the hand's own page**
 * (`docs/vidni.md` §7.4). `slepau/chunk/src/db/cue.rs` used to maintain a
 * `(group, at, by)` "last hand act" beside the merge clocks — `writ`, `hand`,
 * `held_at` — and nothing in the tree read it: the wire carries each group's
 * `at` and one `by` (the last act's, which after a beat is the device), and a
 * hand's `held by` is its own claim's memory. The record was deleted, and this
 * cell is the grep.
 */
test("the box keeps no per-group hand record, and a beat is nobody's", () => {
	const BOX = readFileSync(new URL("../../../slepau/chunk/src/db/cue.rs", import.meta.url), "utf8")
	assert.doesNotMatch(BOX, /fn held_at|fn hand\(|fn writ\(/, "the unread per-group hand record is gone")
	assert.doesNotMatch(BOX, /hand: Option</, "…and the field it was kept in")
	// the page's own memory is the claim's `spoke`, and it is another hand's by
	// construction: the device's own beat (`by` == its id) is nobody's
	assert.match(SCREENS, /if \(held\.from\) spoke\[device\] = \{ from: held\.from, at: held\.at \}/)
	const beat = state({ by: "kitchen", when: at + STAGE_BEAT_MS })
	assert.equal(holder_of(beat, "kitchen", at + STAGE_BEAT_MS + 1).from, "", "a beat cannot say `Held by` the screen")
})
