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
import { room_source } from "../../common/stores/room_source.js"

import {
	AUTHORITY_MS,
	GROUPS,
	NOTE,
	CLOCK_TICK_MS,
	STAGE_FRESH_MS,
	STAGE_BEAT_MS,
	STAGE_LATE_MS,
	QUIET_SAID,
	LOST_SAID,
	LIST_WORDS,
	list_said_of,
	channels_of,
	act_of,
	age_said_of,
	bed_of,
	cast_door_of,
	claim_up,
	clock,
	clock_of,
	contested,
	witness_of,
	dismissable_of,
	dismissable_facts,
	error_said_of,
	fresh_rows,
	holder_of,
	holds_of,
	home_key_of,
	home_of,
	home_said_of,
	listed,
	NO_BED,
	obey_pose,
	owed,
	pending_of,
	drawn_row,
	drawn_rows,
	outranks,
	pose_word_of,
	row_at,
	row_of,
	same_body,
	seen_at,
	show_body,
	show_of,
	shown_of,
	stale,
	strip_of_bar,
	shown_said,
	wire_body,
	active_of,
	attach_row,
	control_of,
	up,
	// the room's own row words (§7.14): what a line says, and which pose it is in
	room_pose,
	claim_said,
	pending_said,
	PENDING_SAID,
	LANDING_SAID,
	TAKEN_SAID,
	title_of,
	over_said_of,
	present_said_of,
	bed_said_of,
	act_channel,
	held_said_of,
	poster_of,
	rest_of,
	rest_cover_of,
} from "./cue.js"
import { session_key } from "./session.js"

const at = 1_700_000_000_000

/** The store's source: one cell below is about the *reader* of `GROUPS`, which
 *  is the seam `screens.js::press` is and has no unit-test host of its own. */
const SCREENS = room_source()

/** A bed the row can name: a list (`{kind, source}`), a lone record, or nothing.
 *  `at` is the **box's merge stamp** and `sampled_at` the **device's own clock**
 *  beside the seconds — the fixture makes them the same instant, which is the
 *  ordinary case (a beat the box accepted as it arrived). */
const list_bed = (extra = {}) => ({ kind: "album", source: "[\"A\",\"B\"]", index: 0, position: 0, playing: true, at, sampled_at: at, ...extra })
const record_bed = (extra = {}) => ({ record: "babab_dabab", index: 0, position: 0, playing: true, at, sampled_at: at, ...extra })

/** A row as the box holds it — every group, the box's stamp of the last act, and
 *  its own age (`age_ms`; `heard_at` defaults to now, so a fixture is fresh). */
const state = ({ idles = "gear", bed = list_bed(), show = null, name = "", error = "", when = at, by = "phone", age = 0, heard = null } = {}) => ({
	at: when,
	by,
	age_ms: age,
	...(heard == null ? {} : { heard_at: heard }),
	name,
	idle: idles,
	bed,
	show,
	error,
})

// ── the row ─────────────────────────────────────────────────────────────

test("a row is the act's clock, its author, and four groups", () => {
	assert.deepEqual(GROUPS, ["bed", "show", "idle", "name"])
	// a row is the box's stamp, its author, its age, and four groups
	const row = row_of(JSON.stringify(state({ idles: { record: "babab_daccc", kind: "raster" }, name: "Kitchen", age: 1_200 })))
	assert.equal(row.at, at)
	assert.equal(row.by, "phone")
	assert.equal(row.age_ms, 1_200, "the box's own age rides the row")
	assert.ok(Number.isFinite(row.heard_at), "…and when this page heard it")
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
	// at all, and **the stage row carries no pose** (`docs/vidni.md` §7.1, §7.10):
	// a pose is `pose/{device}`'s own row, and the stage's old writable field was
	// deleted — a row that still names one is not read
	assert.equal(row_of(state({ error: "media" })).error, "media")
	assert.equal(row_of(state({ error: "a stack trace" })).error, "")
	assert.equal(row_of({ ...state(), pose: "screen" }).pose, undefined, "a stage row's `pose` is nobody's")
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
	assert.deepEqual(bed_of(null), {
		kind: "",
		source: "",
		record: "",
		index: 0,
		position: 0,
		duration: 0,
		playing: false,
		at: 0,
		sampled_at: 0,
	})
	assert.equal(listed(bed_of(undefined)), false)
	// **the two clocks a bed carries are two fields** (`docs/vidni.md` §7.1): the
	// box's merge stamp, and the device's own anchor beside the seconds — a sample
	// with no anchor is an intent, and it does not tick (`session.js::expected_at`)
	const sampled = bed_of({ position: 4, playing: true, at, sampled_at: at - 2_000 })
	assert.equal(sampled.at, at, "the merge stamp")
	assert.equal(sampled.sampled_at, at - 2_000, "the device's anchor")
	assert.equal(bed_of({ position: 4, playing: true, at }).sampled_at, 0, "an intent has no anchor")
})

test("a body has one spelling, and the box's `Body` is the same four words", () => {
	// **the client's spelling** (`docs/vidni.md` §7.1): a list is its kind, its
	// source and its index; a lone body is its record. The half a shape does not
	// use is empty, so a field a merged row left behind cannot make one body read
	// as two (the end-of-track guard, `room_race.test.js`)
	assert.deepEqual(wire_body({ kind: "album", source: "s", index: 2, record: "left over" }), {
		kind: "album",
		source: "s",
		index: 2,
		record: "",
	})
	assert.deepEqual(wire_body({ kind: "album", source: "", index: 7, record: "r" }), {
		kind: "",
		source: "",
		index: 0,
		record: "r",
	})
	// a show's body is a reel and its item, or the one film, in the same shape
	assert.deepEqual(show_body({ list: { kind: "reel", source: "album:1" }, index: 3, record: "item" }), {
		kind: "reel",
		source: "album:1",
		index: 3,
		record: "",
	})
	assert.deepEqual(show_body({ record: "film" }), { kind: "", source: "", index: 0, record: "film" })
	assert.deepEqual(show_body(null), { kind: "", source: "", index: 0, record: "" })

	// **one comparison** — the wire's guard, `moved_on`'s question and the room
	// fake's all ask `same_body`, so they cannot disagree about "same"
	assert.equal(same_body({ kind: "album", source: "s", index: 1 }, { source: "s", kind: "album", index: 1, record: "x" }), true)
	assert.equal(same_body({ record: "a", index: 9 }, { record: "a" }), true, "an index beside a record is no second body")
	assert.equal(
		same_body({ kind: "album", source: "s", index: 1 }, { kind: "album", source: "s", index: 2 }),
		false,
		"the index is part of a list's body — a re-cast at another item is not the same body",
	)

	// **the box's `Body` is pinned to the same shape** — read out of the Rust the
	// way `cue_numbers.test.js` reads the box's windows: a field added or renamed
	// there is this cell's subject moving, and it names both files
	const BOX = readFileSync(new URL("../../../slepau/chunk/src/db/cue.rs", import.meta.url), "utf8")
	const body = BOX.match(/pub struct Body \{([\s\S]*?)\n\}/)
	assert.ok(body, "slepau/chunk/src/db/cue.rs no longer spells `pub struct Body` — this cell watches nothing")
	const fields = [...body[1].matchAll(/pub ([a-z_]+):/g)].map((match) => match[1])
	assert.deepEqual(fields, Object.keys(wire_body({})), "the box's `Body` and the page's `wire_body` are one spelling")
	// …and the box's one canonical form is `plain`'s, which `same` compares: a
	// client that stopped sending a plain body would be one the box cannot match
	assert.match(BOX, /fn plain\(&self\) -> Body \{/)
	assert.match(BOX, /fn same\(&self, other: &Body\) -> bool \{ self\.plain\(\) == other\.plain\(\) \}/)
})

test("the page's smaller doubles are one spelling each", () => {
	// **one tick** (`cue_age.js::CLOCK_TICK_MS`): the grace a claimed bar is owed
	// past its beat and the claimed bar's own repaint are the *same clock*, so the
	// store imports it instead of spelling a second `1_000`. A grown tick used to
	// make every healthy screen flap *the screen isn't answering* before an echo.
	assert.equal(STAGE_LATE_MS, CLOCK_TICK_MS)
	const HAND = readFileSync(new URL("../../common/stores/hand.js", import.meta.url), "utf8")
	assert.doesNotMatch(HAND, /const CLOCK_TICK_MS =/, "the claim's tick is cue.js::CLOCK_TICK_MS, not a second literal")

	// **one session key** (`session.js::session_key`): `kind:key`, the word a bar
	// compares a hand's queue with a screen's list by — three places used to build
	// the string themselves
	assert.equal(session_key("album", "[\"A\"]"), "album:[\"A\"]")
	assert.match(HAND, /session: list \? session_key\(list\.kind, list\.key\)/)
	const BAR = readFileSync(new URL("../rilti/Bar.svelte", import.meta.url), "utf8")
	assert.match(BAR, /session_key\(\$queue\$\.kind, \$queue\$\.key\)/)
	assert.doesNotMatch(BAR, /`\$\{\$queue\$\.kind\}:\$\{\$queue\$\.key\}`/, "no second spelling of one session's key")

	// **one exclusive predicate** (`stage.js::exclusive_of`): the drawn layer
	// carries its kind and the stage asks the table — a new exclusive kind is one
	// edit, not eleven `"video"` literals
	const VIDNI = readFileSync(new URL("./vidni.js", import.meta.url), "utf8")
	assert.doesNotMatch(VIDNI, /[!=]==\s*"video"/, "the layer code compares no kind to a `\"video\"` literal")
	const STAGE = readFileSync(new URL("./VidniStage.svelte", import.meta.url), "utf8")
	assert.match(STAGE, /exclusive_of\(layer\.kind\)/, "the stage asks the predicate, not the mode")
})

test("a show is a record or a list, and a film's clock rides it", () => {
	const film = show_of({ record: "babab_dafilm", kind: "video", index: 0, position: 42, duration: 90, playing: false, at, until: 0 })
	assert.equal(film.record, "babab_dafilm")
	assert.equal(film.kind, "video")
	assert.equal(film.position, 42, "the film's second, written by the device")
	assert.equal(film.playing, false, "…and whether it is playing: a reload reads both")
	assert.equal(film.list, null)
	// a **reel** is a list and a place in it
	const reel = show_of({ list: { kind: "reel", source: "album:babab_danote" }, index: 2, at, sampled_at: at - 1_000, until: at + 8_000 })
	assert.deepEqual(reel.list, { kind: "reel", source: "album:babab_danote" })
	assert.equal(reel.index, 2)
	assert.equal(reel.at, at, "the show's merge stamp is the box's")
	assert.equal(reel.sampled_at, at - 1_000, "…and its sample anchor is the device's")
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
	assert.equal(home_said_of({ record: "babab_danot", kind: "note" }), "home: a note")
	// **a record's id is not a name** (the house's rule): a pin of one record says
	// what kind of thing it is, which is what a hand can act on before anyone asks
	// the record's owner — it used to read `home: babab_danot`
	assert.equal(rest_of({ record: "kama", kind: "audio" }), "a sound")
	assert.equal(rest_of({ record: "pic", kind: "raster" }), "a picture")
	assert.equal(rest_of({ kind: "reel", source: "album:x" }), "a reel")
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
	// **`load` names one group and only one** (§7.1): the list the bed becomes.
	// The `show` group is **not named at all**, so whatever is on top stands — the
	// owner's ask (2026-11-28: *"make the screen not change the view to the music
	// when setting a new bed and instead keep showing the cast (what's on top)"*).
	// Inside the bed only what a load decides: the list, the item, the clock's zero
	// — and `record: null`, because a bed names a list **or** a record
	assert.deepEqual(act("load", { session }), {
		at,
		by: "phone",
		bed: { kind: "album", source: "[\"A\",\"B\"]", record: null, index: 1, position: 0, duration: 0, playing: true },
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
	// name, because a patch cannot clear a field it does not name. The show is
	// not named here either: a song under a picture leaves the picture up
	assert.deepEqual(act("play", { record: "babab_dabab", kind: "audio" }), {
		at,
		by: "phone",
		bed: { kind: null, source: null, record: "babab_dabab", index: 0, position: 0, duration: 0, playing: true },
	})
	// a `play` with no record is the transport's own resume
	assert.deepEqual(act("play"), { at, by: "phone", bed: { playing: true } })
	// **a pause names the intent alone** (the one-clock pass, §7.1): the second a
	// hand extrapolates on *its* clock is not the second the screen's own element
	// is at, and writing it made a three-second-slow television jump by the skew.
	// The hand's own bar freezes where it saw the song (`drawn_row` below), and
	// that drawing never reaches the wire.
	const at_ten = row_of(state({ bed: list_bed({ position: 10, playing: true, sampled_at: at - 2_000 }) }))
	assert.deepEqual(act_of("pause", { at, by: "phone", row: at_ten }), {
		at,
		by: "phone",
		bed: { playing: false },
	})
	// **a frozen playing sample five minutes old answers its length, not 490**
	// (`session.js::expected_at`): the clamp is the drawing's, so the projection
	// freezes on 200 and still no act carries the number. **The age is the row's
	// own** (`heard_at` five minutes back, `cue_age.js::seen_at`): a device's
	// `sampled_at` on `Date.now()`'s clock is exactly the mix the one-clock pass
	// removed, so the fixture says the age the page keeps
	const overrun = row_of(
		state({ bed: list_bed({ position: 190, duration: 200, playing: true, sampled_at: at - 300_000 }) }),
		at - 300_000,
	)
	const frozen = drawn_row(overrun, null, { at, by: "phone", groups: ["bed"], patch: { bed: { playing: false } } })
	assert.equal(frozen.bed.position, 200, "the hand's drawing freezes on the track's own length")
	assert.equal(frozen.bed.sampled_at, at, "…anchored at the press: the second it froze at is the bar's")
	assert.equal(overrun.bed.position, 190, "the row it drew from is untouched")
	assert.deepEqual(act("seek", { position: 61 }), { at, by: "phone", bed: { position: 61 } })
	// **`skip` is the index and nothing else** — a hand that has no list still
	// knows where the list is going, and the device resolves who is there. The
	// new body's `duration` is **zero**, not the one it left: a patch leaves the
	// fields it does not name, so a skip that named only `position: 0` carried the
	// previous item's length onto the new item's row
	assert.deepEqual(act("skip"), { at, by: "phone", bed: { index: 3, position: 0, duration: 0, playing: true } })
	// a slideshow's skip is its own place, and a step clears the hold it replaced
	const reel_row = row_of(state({ show: { list: { kind: "reel", source: "album:a" }, index: 0, at, until: at + 8_000 } }))
	assert.deepEqual(act_of("skip", { at, by: "phone", row: reel_row }), {
		at,
		by: "phone",
		show: { index: 1, until: null },
	})
	// …and the room's own left arrow is the same act on a named place
	assert.deepEqual(act_of("skip", { at, by: "phone", row, index: 1 }).bed, {
		index: 1,
		position: 0,
		duration: 0,
		playing: true,
	})
	// **`stop`/`release` empty both channels** and leave the idle alone (§7.5);
	// `null` is how a field is gone, so no reader can take it for a body
	const quiet = { kind: null, source: null, record: null, index: 0, position: 0, duration: 0, playing: false }
	assert.deepEqual(act("stop"), { at, by: "phone", bed: quiet, show: null })
	assert.deepEqual(act("release"), { at, by: "phone", bed: quiet, show: null })
	// a show is a record over the bed, and a dismiss is its absence — **`list: null`**
	// because a record arriving over a reel steps the list off by name (§7.3), and
	// **the clock is zeroed** because a body is a new clock: a merge would keep the
	// old film's seconds until the device's first sample
	assert.deepEqual(act("present", { present: "babab_danot", kind: NOTE }), {
		at,
		by: "phone",
		show: { record: "babab_danot", kind: NOTE, list: null, until: null, position: 0, duration: 0, sampled_at: 0 },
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

test("a bed-setting act names no `show`: a new bed is not a new screen", () => {
	// **The owner's ask** (2026-11-28): *"make the screen not change the view to
	// the music when setting a new bed and instead keep showing the cast (what's on
	// top)"*. The two channels are two groups (§7.3), and an act that does not
	// name a group cannot touch it — so a `load` of a list and a `play` of a record
	// leave whatever is up standing. `null` is the show **taken down**, and only
	// the acts that mean that say it.
	const session = { kind: "album", key: "album:babab_danote", items: [{ id: "r1" }], index: 0 }
	for (const [verb, opts] of [
		["load", { session }],
		["play", { record: "r1", kind: "audio" }],
	]) {
		const act = act_of(verb, { at, by: "phone", ...opts })
		assert.ok(act, `${verb} asks for something`)
		assert.equal("show" in act, false, `a ${verb} act leaves the show group alone`)
	}
	// **the acts that do take a screen down still say so** — the explicit ones, the
	// room's own quiet, and a bed's own end (`clear`: a still or a film that is up
	// stays over a bed that is simply gone)
	assert.deepEqual(act_of("dismiss", { at, by: "phone" }), { at, by: "phone", show: null })
	assert.equal(act_of("stop", { at, by: "phone" }).show, null)
	assert.equal(act_of("release", { at, by: "phone" }).show, null)
	assert.equal(act_of("pin", { at, by: "phone", home: "gear" }).show, null)
	assert.equal("show" in act_of("clear", { at, by: "phone" }), false)
	// …and a `present` values the group: the top channel's own act
	assert.equal(act_of("present", { at, by: "phone", present: "r1", kind: "raster" }).show.record, "r1")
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

test("a presented record is a new body, so its clock starts at zero", () => {
	// the owner's report: a new film's row drew the *old* film's seconds until its
	// first sample. A `show` patch leaves every field it does not name standing
	// (`ShowPatch::onto`), so the act must name the clock it means — zero — and
	// `sampled_at: 0` is the wire's own "an intent, not a sample" (nothing ticks
	// from it until the device's first reading of the new film).
	const old = show_of({ record: "the_old_film", kind: "video", position: 42, duration: 90, playing: true, at, sampled_at: at - 5_000 })
	const next = act_of("present", { at: at + 100, by: "phone", present: "the_new_film", kind: "video" })
	const merged = show_of({ ...old, ...next.show })
	assert.equal(merged.record, "the_new_film")
	assert.equal(merged.position, 0, "the new film starts at its own zero")
	assert.equal(merged.duration, 0, "…and has no length until its own sample")
	assert.equal(merged.sampled_at, 0, "…and nothing to extrapolate from")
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
	// **a list is not a ring** (§7.9): the last item's next names an item nobody
	// holds — the device drew `unknown` and the room blanked — so a press that
	// knows the list's length asks for nothing, while a step to a place it does
	// hold (the left arrow) is still an act
	const last = row_of(state({ bed: list_bed({ index: 2 }) }))
	assert.equal(act_of("skip", { at, by: "phone", row: last, of: 3 }), null, "the last item's next is nothing")
	assert.equal(
		act_of("skip", { at, by: "phone", row: last, of: 0 }).bed.index,
		3,
		"…while a presser that has not resolved the list still names the step it always did",
	)
	assert.equal(
		act_of("skip", { at, by: "phone", row: last, index: 1, of: 3 }).bed.index,
		1,
		"the room's own left arrow names a place the list holds",
	)
	// a slideshow's last item is the end of the reel too (a cast's reel does not
	// loop — only a pinned one does, and that is the device's `after_of`)
	const reel_last = row_of(state({ show: { list: { kind: "reel", source: "album:a" }, index: 2, at } }))
	assert.equal(act_of("skip", { at, by: "phone", row: reel_last, of: 3 }), null)
	// **a film's transport needs a film**: a still has no clock to press
	const still = row_of(state({ show: { record: "r", kind: "raster", at } }))
	assert.equal(act_of("present_toggle", { at, by: "phone", row: still }), null)
	assert.equal(act_of("present_step", { at, by: "phone", row: still, position: 10 }), null)
})

test("a film's transport from a hand is a patch on the show's own clock", () => {
	// **the hand has no element** (§7.3): its pause is the show group's own word,
	// and the device pauses where its own element is — a hand's extrapolated second
	// beside it would seek a skewed screen by the skew
	const film = row_of(
		state({ show: { record: "babab_dav", kind: "video", position: 12, playing: true, at: at - 2_000, sampled_at: at - 2_000 } }),
	)
	assert.deepEqual(act_of("present_toggle", { at, by: "phone", row: film }), {
		at,
		by: "phone",
		show: { playing: false },
	})
	const paused = row_of(
		state({ show: { record: "babab_dav", kind: "video", position: 14, playing: false, at, sampled_at: at } }),
	)
	assert.deepEqual(act_of("present_toggle", { at, by: "phone", row: paused }), {
		at,
		by: "phone",
		show: { playing: true },
	})
	// ±10 s is a **seek intent** on the same group: a target, drawn from the
	// show's own sample anchor (`expected_at`) and never from the box's stamp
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
	const film_row = row_of(state({ bed: list_bed(), show: { record: "r", kind: "video", playing: true, at } }))
	const session = { kind: "album", key: "k", items: [{ id: "r1" }], index: 0 }
	const groups_of = (verb, opts) => Object.keys(act_of(verb, { at, by: "phone", row, ...opts })).sort()
	assert.deepEqual(groups_of("pause"), ["at", "bed", "by"])
	assert.deepEqual(groups_of("play"), ["at", "bed", "by"])
	assert.deepEqual(groups_of("skip"), ["at", "bed", "by"])
	assert.deepEqual(groups_of("seek", { position: 2 }), ["at", "bed", "by"])
	assert.deepEqual(groups_of("dismiss"), ["at", "by", "show"])
	assert.deepEqual(groups_of("present", { present: "r" }), ["at", "by", "show"])
	// **a bed-setting act is about the bed and nothing else** (§7.3): a `load` at a
	// row with a show up names no `show`, so what is on top is untouched by the new
	// bed — the group a new bed does not name is the group it cannot clobber
	assert.deepEqual(groups_of("load", { session }), ["at", "bed", "by"])
	assert.deepEqual(groups_of("name", { name: "Kitchen" }), ["at", "by", "name"])
	assert.deepEqual(groups_of("pin", { home: "gear" }), ["at", "bed", "by", "idle", "show"])
	// and inside a group, only the fields the verb decides: a `skip` never restates
	// the list it is stepping through, and a `pause` never names the record. The
	// new item's `duration` **is** named (`0`): a patch leaves the fields it does
	// not name, and the previous body's length would otherwise ride the new body's
	// row until its own first sample
	assert.deepEqual(Object.keys(act_of("skip", { at, by: "phone", row }).bed).sort(), ["duration", "index", "playing", "position"])
	assert.deepEqual(Object.keys(act_of("pause", { at, by: "phone", row }).bed).sort(), ["playing"])
	// a film's transport names its own group and one word in it: a second here
	// would be a sample a hand never took — `present_step` is the seek, and it
	// says `position` as an **intent**
	const toggle = act_of("present_toggle", { at, by: "phone", row: film_row })
	assert.deepEqual(Object.keys(toggle).sort(), ["at", "by", "show"])
	assert.deepEqual(Object.keys(toggle.show).sort(), ["playing"])
	assert.deepEqual(Object.keys(act_of("dismiss", { at, by: "phone", row })), ["at", "by", "show"])
	// a field an act clears is `null`, never an empty string a reader could take
	// for a value: the list's two fields, and the record a list replaced
	const lone = act_of("play", { at, by: "phone", row, record: "babab_dabab" })
	assert.deepEqual([lone.bed.kind, lone.bed.source], [null, null])
	assert.deepEqual(Object.keys(NO_BED).filter((k) => NO_BED[k] === null).sort(), ["kind", "record", "source"])
})

test("pending is derived: my act's box stamp against the group it named", () => {
	const row = row_of(state({ bed: list_bed({ at }), show: null, when: at }))
	// **the box answers a write with its own standing row** (`slepau/chunk/src/
	// socket.rs`), and `screens.js::press` reads each named group's witness off it
	// (`witness_of`): one clock — the box's merge stamp — asking itself. Before
	// that answer there is no stamp, so the act is still on its way.
	assert.equal(witness_of(row, "bed"), at)
	assert.equal(witness_of(row, "show"), at, "a group that is down answers with the row's own stamp")
	assert.deepEqual(pending_of({ at: at + 100, verb: "skip", groups: ["bed"], title: "Fern" }, row, at + 200), {
		verb: "skip",
		at: at + 100,
		title: "Fern",
		lost: false,
	})
	// the group answers with the stamp the answer named: landed, and silent
	assert.equal(pending_of({ at: at, verb: "skip", groups: ["bed"], stamps: { bed: at } }, row), null)
	// **a row newer than the hand's own clock is not the hand's act**: `last.at` is
	// the press's deadline, never a stamp to compare, so the answer's stamp is the
	// only thing that can quiet the strip
	const answer = { at: at + 100, verb: "skip", groups: ["bed"], stamps: { bed: at + 100 } }
	assert.equal(pending_of(answer, row, at + 101).lost, false, "inside one beat it is still on its way")
	assert.equal(pending_of(answer, row, at + 100 + STAGE_BEAT_MS).lost, true, "one beat is the deadline")
	// …and a later echo
	assert.equal(
		pending_of(answer, row_of(state({ bed: list_bed({ at: at + 100 }), show: null, when: at + 100 })), at + 101),
		null,
	)
	// **a `load` names two groups and both must answer**: the bed has landed and
	// the show has not, so the press is still on its way
	const half = row_of(state({ bed: list_bed({ at: at + 5 }), show: { record: "r", kind: "note", at }, when: at + 5 }))
	assert.ok(
		pending_of(
			{ at: at + 4, verb: "load", groups: ["bed", "show"], stamps: { bed: at + 5, show: at + 4 } },
			half,
			at + 10,
		),
		"one group answered is not both",
	)
	// a `show: null` act has no clock of its own, so the row's own `at` answers it
	assert.equal(pending_of({ at: at, verb: "dismiss", groups: ["show"], stamps: { show: at } }, row), null)
	assert.ok(pending_of({ at: at + 9, verb: "dismiss", groups: ["show"], stamps: { show: at + 9 } }, row, at + 10))
	// no act, nothing in flight
	assert.equal(pending_of(null, row), null)
	assert.equal(pending_of({ at: 0, groups: ["bed"] }, row), null)
	// **a row that is gone answers nothing** — so the beat's deadline is the only
	// thing left (the owner: a dead screen showed *sending…* for up to 45 s)
	const gone = pending_of({ at: at + 9, groups: ["show"], stamps: { show: at + 9 } }, null, at + 9 + STAGE_BEAT_MS - 1)
	assert.equal(gone.lost, false, "inside one beat it is still on its way")
	assert.equal(pending_of({ at: at + 9, groups: ["show"], stamps: { show: at + 9 } }, null, at + 9 + STAGE_BEAT_MS).lost, true)
})

test("a claim stands only while its row is fresh; a gone screen says one sentence", () => {
	// **the claim's own liveness question** (`@stores/screens::claim`): a row
	// inside `STAGE_FRESH_MS` **of its age** is a screen, a deleted row and a row
	// past the window are not — the hand's bar goes back to its own palm instead of
	// counting up a television that is off.
	assert.equal(claim_up({ at, age_ms: 0, heard_at: at }, at + STAGE_FRESH_MS), true)
	assert.equal(claim_up({ at, age_ms: STAGE_FRESH_MS + 1, heard_at: at }, at), false)
	assert.equal(claim_up({ at, age_ms: 0, heard_at: at }, at + STAGE_FRESH_MS + 1), false, "the page's own hold ages it too")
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
	// **one group's stamp moving is news about that group only**: the bed's clock is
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

test("authority is the last hand, and it is an age, not two clocks", () => {
	// a row the screen wrote (it beats its own clock) is not a hand holding it
	assert.deepEqual(holder_of(state({ by: "kitchen" }), "kitchen", at + 1_000), {
		from: "",
		at: at + 1_000,
		live: false,
		until: at + 1_000 + AUTHORITY_MS,
	})
	// a row a hand wrote is a hold, for thirty minutes **of its own age** — the
	// instant it carries is on the reader's clock (`seen_at`), never the box's
	const held = holder_of(state({ by: "phone" }), "kitchen", at + 1_000)
	assert.equal(held.from, "phone")
	assert.equal(held.live, true)
	assert.equal(held.until, at + 1_000 + AUTHORITY_MS)
	// and it stops being a hold the moment authority expires
	assert.equal(holder_of(state({ by: "phone", heard: at }), "kitchen", at + AUTHORITY_MS).live, false)
	assert.equal(contested({ at }, at + AUTHORITY_MS - 1), true)
	assert.equal(contested({ at }, at + AUTHORITY_MS), false, "the edge is the edge")
	assert.equal(contested(null), false)
	assert.equal(holder_of(null), null)
})

/**
 * **Authority's expiry is an age** (`docs/vidni.md` §7.4, §7.6) — the one-clock
 * rule the campaign broke here, and only here: `holder_of` used to return the
 * **box's** stamp and three readers subtracted **this page's** `Date.now()`
 * from it. A box a minute fast kept a hold no hand had; a page a minute fast
 * lost one that was live. The row serves `age_ms` for exactly this, and
 * `seen_at` turns that age into the one page-clock instant a caller may keep.
 *
 * The cell moves the two clocks apart on purpose: the first row is stamped at
 * epoch millisecond 1 with `age_ms: 0` — fifty-five years behind this page —
 * and it is a hold, because the box says it was just written. The mirror is
 * stamped on the reader's own second and served thirty minutes old: nobody's,
 * however recent its stamp looks.
 */
test("a hold's expiry is the box's age carried forward, never a box stamp minus Date.now()", () => {
	const now = at
	// **a box whose clock is far behind the page's**: the stamp is ancient on
	// this page's clock, and the served age says the hold is new
	const skewed = { at: 1, age_ms: 0, heard_at: now, by: "phone" }
	assert.equal(
		holder_of(skewed, "kitchen", now + 10 * 60_000).live,
		true,
		"a row the box stamped fifty-five years behind this page is as old as the box says it is",
	)
	// the page's own hold carries the age forward on its tick (`age_of`): the
	// same fresh row, heard a minute ago, is a minute old
	assert.equal(holder_of({ ...skewed, heard_at: now - 60_000 }, "kitchen", now).live, true)
	assert.equal(
		holder_of({ ...skewed, heard_at: now - 31 * 60_000 }, "kitchen", now).live,
		false,
		"and thirty-one minutes of the page's own holding is authority expired",
	)
	// **the mirror**: a stamp on the reader's second, served thirty minutes old —
	// the box's age is the hold's, not the stamp's
	const served_old = { at: now, age_ms: AUTHORITY_MS, heard_at: now, by: "phone" }
	assert.equal(
		holder_of(served_old, "kitchen", now).live,
		false,
		"a hold the box says is thirty minutes old is nobody's, however recent its stamp looks",
	)
	assert.equal(seen_at(served_old, now), now - AUTHORITY_MS, "`seen_at` is the age, on the page's clock")
})

test("a row older than two minutes is not content, and the edge is exact", () => {
	// **age is served, not subtracted** (`docs/vidni.md` §7.6): the box says how
	// old the row was when it served it (`age_ms`), the page adds the time it has
	// held it (`heard_at`), and a reader's clock never meets a writer's
	assert.equal(stale({ at, age_ms: 2 * 60_000 - 1, heard_at: at }, at), false)
	assert.equal(stale({ at, age_ms: 2 * 60_000, heard_at: at }, at), true)
	// the page's own hold ages the row too: served fresh, held for a minute
	assert.equal(stale({ at, age_ms: 0, heard_at: at }, at + 60_000), false)
	assert.equal(stale({ at, age_ms: 0, heard_at: at }, at + 120_000), true)
	// **a screen whose clock is behind the page is not old**: `at` is the box's
	// stamp, and a row stamped *ahead* of the reader's clock (a slow page, a fast
	// box) is still aged by `age_ms` alone
	assert.equal(stale({ at: at + 60_000, age_ms: 119_999, heard_at: at }, at), false)
	assert.equal(stale({ at: at + 60_000, age_ms: 120_000, heard_at: at }, at), true)
	// a row with no stamp is not content at all, and neither is no row
	assert.equal(stale({}), false)
	assert.equal(stale(null), false)
	// **the beat is a cadence of samples, not a clock** (§7.1): a hand's bar is
	// the page's arithmetic between two rows. The beat's own number is
	// `db/cue.rs::STAGE_BEAT_MS`'s, and `expiry.test.js` reads it out of the box
	// rather than re-asserting the literal here.
})

test("only a fresh row is a screen a hand may pick", () => {
	const now = at + 1_000
	assert.equal(up({ at, age_ms: 0, heard_at: at }, now), true)
	assert.equal(up({ at, age_ms: STAGE_FRESH_MS, heard_at: at }, at), true, "the edge is inside")
	assert.equal(up({ at, age_ms: STAGE_FRESH_MS + 1, heard_at: at }, at), false)
	assert.equal(up(null, now), false)
	// **a row with no clock is not a row** (`row_of` refuses it first), so the
	// picker's judge and the stale judge agree about `at: 0` — `stale` always
	// refused it, `up` used to read it as "as old as the page's hold", which let a
	// malformed roster row through as a screen that was up
	assert.equal(up({ at: 0, age_ms: 0, heard_at: now }, now), false)
	assert.equal(claim_up({ at: 0, age_ms: 0, heard_at: now }, now), false)
	// **a screen with an hour of skew is still up**: the box served its row a second
	// ago, and freshness is that age, not a difference between the screen's clock
	// and this page's
	assert.equal(up({ at: at - 3_600_000, age_ms: 1_000, heard_at: at }, at), true)
	// and the picker drops what went quiet on *its* clock, off the box's roster
	const rows = [
		{ device: "a", at, age_ms: 0, heard_at: at },
		{ device: "b", at, age_ms: STAGE_FRESH_MS + 1, heard_at: at },
	]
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

test("the attach row reads every screen, and nothing else", () => {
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
	assert.equal(attach_row([lone], "").say, "Cast to tv")
	assert.equal(active_of({ device: "tv", bed: { record: "tadok_lifap", playing: false } }), false, "paused is not")
	// no screen at all → no row: a line about nothing is a line spent
	assert.equal(attach_row([], ""), null)
	// a passive screen is a screen too (the owner, 2026-12-03: *the casting button
	// always be there if there's any screen (active or inactive)*): it is where the
	// next press plays, so it gets the same row and the same press
	assert.deepEqual(attach_row([paused("porog")], ""), {
		say: "Cast to porog",
		act: "attach",
		device: "porog",
		control: null,
	})
	// one playing → its name, the one press that casts to it, and that screen's
	// own transport beside it (`control_of`: pause it without attaching)
	assert.deepEqual(attach_row([playing("kitchen", "Kitchen")], ""), {
		say: "Cast to Kitchen",
		act: "attach",
		device: "kitchen",
		control: { say: "Pause", act: "bed" },
	})
	// the house's habit when nobody has named it (§7.4): the id stands in
	assert.equal(attach_row([playing("kitchen")], "").say, "Cast to kitchen")
	// two screens, one of them passive → still a question: a row per screen would
	// be home's second list, and the press opens the one picker this house has
	assert.deepEqual(attach_row([paused("porog", "Porch"), playing("kitchen", "Kitchen")], ""), {
		say: "2 screens",
		act: "card",
		device: "",
		control: null,
	})
	// two playing (a film is one) → the card's list, never a guess: a row per screen
	// would be home's second list, and each of those rows already has its transport
	// in the card
	assert.deepEqual(attach_row([playing("kitchen", "Kitchen"), film("hall", "Hall")], ""), {
		say: "2 screens",
		act: "card",
		device: "",
		control: null,
	})
	// attached → **the same row, and its press lets go** (the owner: *"once a screen
	// is attached i can't detach from the same place i just attached?"*): one word
	// for one act (`docs/vidni.md` §7.13), and the strip beside it names the screen
	assert.deepEqual(attach_row([playing("kitchen", "Kitchen")], "kitchen"), {
		say: "Let go",
		act: "detach",
		device: "kitchen",
		control: null,
	})
	// a screen gone quiet is still the one this page is attached to: the same word
	assert.equal(attach_row([], "kitchen").say, "Let go")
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
	// **the second that has not elapsed is not on the clock**: the floor is
	// `@utils/media::played_pretty`'s, so no face reads ahead of the sound
	assert.equal(clock(59.9), "0:59")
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
		transport: true,
		// **does the bed hold a body** — `@stores/bar`'s own third input for the
		// faint line (§12.4.6); a raw bar without it is read off its transport
		holds: true,
	}
	assert.deepEqual(strip_of_bar(bar), {
		pose: "bar",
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
		// **the two channels** (§12.1): a bed alone is loud and the faint line is the
		// surface's own provenance (`album · artist`), so the fold says nothing faint
		faint: { said: "", kind: "", act: "" },
		error: "",
		error_said: "",
		id: "babab_dabab",
		kind: "audio",
		still: "",
		device: "kitchen",
		blank: false,
		transport: true,
		film: false,
		position: 161,
		duration: 252,
		artist: "",
		session: "",
		index: 0,
		of: 0,
		taken: false,
		held_by: "",
	})
	// **what is up over the bed** is the row's own show, placed by what it did to
	// the bed: a film owns the screen, everything else is over the music — and the
	// fold's faint line follows the channel rule (§12.4.13): a note is
	// `a note over the music`, a film leaves the bed `the music, paused`
	const note = strip_of_bar({ ...bar, present: { record: "babab_danot", kind: NOTE, at } })
	assert.equal(note.over, "babab_danot")
	assert.equal(note.over_said, "a note over the music")
	assert.equal(note.faint.said, "a note over the music")
	assert.equal(note.faint.kind, NOTE, "the sleeve is drawn of the note's kind (and is blank)")
	const film = strip_of_bar({ ...bar, present: { record: "babab_dafilm", kind: "video", at } })
	assert.equal(film.over_said, "a video on the screen")
	assert.equal(film.faint.said, "the music, paused")
	// and why nothing played rides the same fold
	assert.equal(strip_of_bar({ ...bar, error: "media" }).error_said, "won't play: the element refused it")
})

test("the blank screen is the same word on the bar and on the card", () => {
	// **one truth for what a screen is doing** (`docs/vidni.md` §7.13): a screen
	// attached and holding nothing was *paused* on the bar and *nothing playing*
	// on the card. Both are `state_said`'s now — the bar had a fourth spelling.
	const blank = {
		remote: true,
		device: "kitchen",
		name: "Kitchen",
		id: "",
		kind: "",
		playing: false,
		position: 0,
		duration: 0,
		transport: false,
		blank: true,
		present: null,
		home: "gear",
		error: "",
	}
	assert.equal(strip_of_bar(blank).said, "nothing playing")
	assert.equal(shown_said({ idle: "gear", bed: {}, show: null }), "nothing playing", "the card's own word for the same screen")
	// **the loud line is the screen's name and the faint one where it rests**
	// (§12.4.10): the bar no longer draws `home: the gear` as its loudest word
	assert.equal(strip_of_bar(blank).title, "Kitchen")
	assert.equal(strip_of_bar(blank).faint.said, "home: the gear")
	// a body held past its start is `paused` on both — **a still's state word is
	// `nothing playing` and the phrase says what it is** (§12.4.13)
	assert.equal(strip_of_bar({ ...blank, id: "babab_dabab", kind: "audio", transport: true, position: 12 }).said, "paused")
	assert.equal(strip_of_bar({ ...blank, kind: "raster", still: "a picture" }).said, "nothing playing", "a picture over a stopped room")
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
	// **the bar's entry is the same rule** (`dismissable_facts`, §12.4.2, B3): the
	// echo's own show/idle/bed in, one answer out — a picture over the gear can be
	// taken down and a pinned picture cannot
	assert.equal(dismissable_facts({ record: "p", kind: "raster" }, "gear", null), true)
	assert.equal(dismissable_facts({ record: "p", kind: "raster" }, { record: "p", kind: "raster" }, null), false)
	assert.equal(dismissable_facts({ record: "p", kind: "raster" }, { kind: "reel", source: "album:a" }, { kind: "reel", source: "album:a" }), false)
	assert.equal(dismissable_facts(null, "gear", null), false)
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

// ── the room under *you*: one row, every state (§7.14) ──────────────────

/**
 * **Which row the room's head is** — and the invariant the whole matrix hangs
 * on: **a hand that is attached never sees its own sound.** The bug this exists
 * for is the one a press makes: `attached$` is set the moment the hand picks a
 * screen, and the screen's first echo lands a beat later, so a room that decided
 * *attached* from the echo alone drew the palm's own last song under a screen it
 * had just been sent to (and on a quiet screen, for ever).
 */
test("the room's head is the attachment, not the reading", () => {
	// detached: the hand's own sound may stand
	assert.equal(room_pose(""), "own")
	assert.equal(room_pose("", { echo: false, quiet: false }), "own")
	// attached without a reading — the first echo has not landed
	assert.equal(room_pose("tv"), "landing")
	assert.equal(LANDING_SAID, "waiting for the screen…")
	// attached with the screen's reading in hand
	assert.equal(room_pose("tv", { echo: true }), "bar")
	// …and a screen that went quiet under the hand is not a bar
	assert.equal(room_pose("tv", { echo: true, quiet: true }), "quiet")
	// the echo cannot make a room out of no attachment: the reading is a *reading*
	assert.equal(room_pose("", { echo: true }), "own")
})

test("a row's title is what is on it, or what kind of thing it is", () => {
	const bed = { bed: { record: "song", kind: "audio", playing: true } }
	assert.equal(title_of(bed, "Breakwater"), "Breakwater", "a sound names itself")
	assert.equal(title_of(bed, ""), "a sound", "…and the kind word stands in until the owner answers")
	// **a still's kind is the whole of it**: a picture's name is the file it was
	// uploaded as, so the row never says it (`SoundPill`'s `still-name` rule, said
	// once for the rows too)
	const still = { show: { record: "pic", kind: "raster" } }
	assert.equal(title_of(still, "tavla_f953e2a2-….png"), "a picture")
	assert.equal(title_of({ show: { record: "n", kind: "note" } }, ""), "a note")
	// a reel is a kind, not "something"
	assert.equal(title_of({ show: { list: { kind: "reel", source: "album:x" }, index: 1 } }, ""), "a slideshow")
	// a film names itself and is *not* a still: it has a clock of its own
	assert.equal(
		title_of({ show: { record: "film", kind: "video", playing: true } }, "Night Mail"),
		"Night Mail",
	)
})

test("a still over a sound says so; a bed alone says nothing", () => {
	// a bed alone: the wave and the clock already say *a sound*
	assert.equal(over_said_of({ bed: { record: "song", kind: "audio", playing: true } }), "")
	// a picture over the music — the sentence the row owed and did not have
	assert.equal(
		over_said_of({ bed: { record: "song", kind: "audio", playing: true }, show: { record: "p", kind: "raster" } }),
		"a picture over the music",
	)
	// a film owns the screen and pauses the bed (§7.3)
	assert.equal(over_said_of({ show: { record: "f", kind: "video", playing: true } }), "a video on the screen")
	// …and a still with nothing under it is its own title, so it says nothing twice
	assert.equal(over_said_of({ show: { record: "p", kind: "raster" } }), "")
	// **one spelling with the card**: `strip_of_bar` folds the same words
	const bar = {
		remote: true,
		device: "tv",
		name: "TV",
		id: "song",
		kind: "audio",
		title: "Fern",
		place: "2 of 9",
		playing: true,
		position: 1,
		duration: 9,
		present: { record: "p", kind: NOTE },
		home: "gear",
		error: "",
		transport: true,
	}
	// **the same flag the room's bar passes** (`Screens.svelte`'s `bar_sub`): what
	// is up over a *bed with a body* is the full sentence, and a still over a
	// stopped room is its kind alone — one fold, one spelling
	assert.equal(strip_of_bar(bar).over_said, present_said_of(bar.present, { transport: true }))
	assert.equal(present_said_of(bar.present), "a note over the music")
	const stopped = strip_of_bar({ ...bar, id: "", kind: "raster", transport: false, present: { record: "p", kind: "raster" } })
	assert.equal(stopped.over_said, "a picture on the screen")
	assert.equal(stopped.faint.said, "nothing playing", "and the bed's empty channel says so")
	assert.equal(stopped.title, "a picture on the screen", "the loud line is the phrase: shown, not named")
	assert.equal(stopped.still, "a picture", "and the kind's own word is still the still's")
	// a bar with no transport says only what kind of thing is up — and
	// **`over the music` is a lie with nothing under it** (§12.4.6, B4): the third
	// input is whether the bed holds a body, so a still over a stopped room is
	// `on the screen`, the one new string this pass adds
	assert.equal(present_said_of(bar.present, { transport: false }), "a note")
	assert.equal(present_said_of(bar.present, { holds: false }), "a note on the screen")
	assert.equal(present_said_of(null), "")
})

test("a bed that names a list says *not yet* — never the gear, never the screen's name twice", () => {
	// **one word or the other, and neither of them `blank`** (`docs/vidni.md` §7.2):
	// a screen cast a list is playing a track of an album, and the item's words are
	// the list owner's — so *not yet* is said on the name line (there is no title
	// to say), with the refusal beside it for a list nobody can answer.
	const waiting = {
		remote: true,
		device: "tv",
		name: "TV",
		id: "",
		kind: "",
		title: "reading the list…",
		place: "",
		playing: false,
		position: 0,
		duration: 0,
		present: null,
		home: "gear",
		error: "",
		transport: false,
		holds: true,
		blank: false,
		unresolved: true,
		gone: false,
		session: "album:k",
	}
	const { loud, faint } = channels_of(waiting)
	assert.equal(loud.name, "reading the list…");
	assert.equal(faint.said, "", "there is no other channel to say");
	assert.equal(faint.act, "");
	assert.equal(LIST_WORDS.unresolved, "reading the list…");
	assert.equal(list_said_of(waiting), "reading the list…");
	// **the refusal**, not a blank: the owner answered nothing
	const gone = { ...waiting, title: "the list is gone", unresolved: false, gone: true }
	assert.equal(channels_of(gone).loud.name, "the list is gone")
	assert.equal(LIST_WORDS.gone, "the list is gone")
	assert.equal(list_said_of(gone), "the list is gone")
	// **a picture over an unread list is still the other channel** (§12.1): the
	// phrase is the faint line while the name line says *not yet*
	const picture = { ...waiting, present: { record: "pic_1", kind: "raster" } }
	assert.equal(channels_of(picture).loud.name, "reading the list…")
	assert.equal(channels_of(picture).faint.said, "a picture over the music", "the bed names a body, so the phrase says *over*")
	// **`blank` keeps its one job**: the gear is the screen's name and its home,
	// and a bar that names no list has neither of the two words
	const gear = { ...waiting, title: "", holds: false, blank: true, unresolved: false, gone: false, session: "" }
	assert.equal(channels_of(gear).loud.name, "TV")
	assert.equal(channels_of(gear).faint.said, "home: the gear")
	assert.equal(list_said_of(gear), "")
	assert.equal(list_said_of(null), "", "no bar, no word");
	// **and the strip reads the fold**, so the card and rilti's bar say the same
	assert.equal(strip_of_bar(waiting).title, "reading the list…")
	assert.equal(strip_of_bar(waiting).blank, false)
	assert.equal(strip_of_bar(gone).title, "the list is gone")
});

test("a sentence sits on the channel whose act it was", () => {
	// **B7's one rule** (§12.4.9): a transport's act is the loud channel's, and a
	// presentation's is the faint one — a lost `dismiss` said on the song's line is
	// the same bug in a smaller font
	for (const verb of ["play", "pause", "skip", "stop", "prev", "seek", "load"])
		assert.equal(act_channel(verb), "loud", verb);
	for (const verb of ["present", "dismiss"])
		assert.equal(act_channel(verb), "faint", verb);
	assert.equal(act_channel(""), "loud", "nothing in flight is the transport's channel, the bar's own");
	assert.equal(act_channel("a stack"), "loud", "a verb this table cannot read is never the screen's line");
});

test("a film leaves the bed one word, and a still with no bed leaves it empty", () => {
	// **the third input** (§12.4.6, §12.5): `over the music` with nothing under it
	// is a lie, and a paused channel has no name
	assert.equal(bed_said_of(true), "the music, paused");
	assert.equal(bed_said_of(false), "nothing playing");
});

test("a sleeve is drawn only where a door can answer", () => {
	// kurji's rung for a record it holds
	assert.match(poster_of("pic", "raster"), /^\/kurji\/kurji\/pic\?/)
	assert.match(poster_of("song", "audio"), /^\/kurji\/kurji\/song\?/)
	// **a note is chunk's** (`stage.js::chunk_owned`) and an unread kind is a
	// sentence: kurji can only refuse both, and a broken `<img>` is the browser's
	// torn glyph where the row expected a picture
	assert.equal(poster_of("n", "note"), "")
	assert.equal(poster_of("x", "unknown"), "")
	assert.equal(poster_of("", "audio"), "")
})

test("who else is driving a screen is a word, and this hand is not others", () => {
	const mine = state({ by: "phone", when: at })
	// the row is this hand's own act: nobody else is in the room
	assert.equal(held_said_of(mine, "kitchen", "phone", at + 1), "")
	// another hand wrote it, and the hold is live (§7.4)
	assert.equal(held_said_of(state({ by: "tablet", when: at }), "kitchen", "phone", at + 1), "held by tablet")
	// …but a hold expires: an old author still says who spoke last, and not that
	// the screen is theirs
	assert.equal(held_said_of(state({ by: "tablet", when: at, heard: at }), "kitchen", "phone", at + AUTHORITY_MS), "")
	// the screen echoing itself is nobody's hold at all
	assert.equal(held_said_of(state({ by: "kitchen", when: at }), "kitchen", "phone", at + 1), "")
})

test("an act on its way, and the three sentences about a screen", () => {
	assert.equal(pending_said({ verb: "play", at }), PENDING_SAID)
	assert.equal(PENDING_SAID, "sending…")
	assert.equal(pending_said(null), "", "a screen answering its hand says nothing")
	// **one fold, two surfaces**: the card's `data-cast-status` and the room's strip
	assert.equal(claim_said(null), "")
	assert.equal(claim_said({ quiet: true }), QUIET_SAID)
	assert.equal(claim_said({ taken: true }), TAKEN_SAID)
	assert.equal(TAKEN_SAID, "Another hand took the screen.")
	assert.equal(claim_said({ held_by: "tablet" }), "Held by tablet — a press takes it over.")
	// the order: a quiet screen is not a screen any more, whatever else is true
	assert.equal(claim_said({ quiet: true, taken: true, held_by: "tablet" }), QUIET_SAID)
	// **an act nobody answered says so** — one beat after the press it is not
	// "sending…" any more, and a projection cannot hide it (the deadline is the
	// row's, not the drawn one)
	assert.equal(pending_said({ verb: "play", at, lost: true }), LOST_SAID)
	assert.equal(LOST_SAID, "the screen didn't take it")
})

// ── a press on the glass before the box answers (§7.1, §7.2) ────────────

/** the act a `skip` writes, as `@stores/screens` keeps it: the groups and the
 *  values a projection patches with */
const act_skip = (when, extra = {}) => {
	const act = act_of("skip", { at: when, by: "phone", row: row_of(state({ bed: list_bed({ at }), show: null, when: at })) })
	const patch = {}
	for (const group of GROUPS) if (group in act) patch[group] = act[group]
	return { at: act.at, by: act.by, verb: "skip", groups: GROUPS.filter((g) => g in act), title: "", patch, ...extra }
}

test("a press is drawn from the act it already holds, and only while the echo is behind", () => {
	const row = state({ bed: list_bed({ at }), show: null, when: at })
	const last = act_skip(at + 100)
	assert.deepEqual(last.groups, ["bed"])
	// **the row a press makes**: the bed's next item, playing, and the author moves
	// with the act — the row's `at` does not, because it is the box's merge stamp
	// and a drawing must not invent one
	const drawn = drawn_row(row, null, last)
	assert.equal(bed_of(drawn.bed).index, 1)
	assert.equal(bed_of(drawn.bed).playing, true)
	assert.equal(drawn.at, at, "the drawing leaves the box's stamp alone")
	assert.equal(drawn.by, "phone", "the author moves with the act, as the box's own row does")
	// **the box's answer says the act landed**: `stamps` is the box's own witness of
	// the group from the write's answer, and the projection is then a no-op — the
	// rule is that stamp, not the row's clock
	const landed = { ...last, stamps: { bed: at + 100 } }
	const caught = state({ bed: list_bed({ at: at + 100 }), show: null, when: at + 100 })
	assert.equal(drawn_row(caught, null, landed), caught)
	// …and one that is *ahead* of the answer is never walked back, while a row
	// stamped *before* the answer is still drawn
	const ahead = state({ bed: list_bed({ at: at + 200 }), show: null, when: at + 200 })
	assert.equal(drawn_row(ahead, null, landed), ahead)
	assert.equal(bed_of(drawn_row(row, null, landed).bed).index, 1, "the roster is behind the answer, so the press shows")
	// before the answer there is no stamp at all: the press is exactly what is drawn
	assert.equal(bed_of(drawn_row(row, null, last).bed).index, 1)
	// **a seek is a target, not a sample** (the one-clock pass): over a playing bed
	// with its own anchor, the hand's second is drawn at the press — the target the
	// act named, anchored there, so the bar ticks from it (`drawn_row`'s clock rule)
	const playing_row = state({ bed: list_bed({ position: 10, playing: true, sampled_at: at - 5_000 }), show: null, when: at })
	const seeking = drawn_row(playing_row, null, { at, by: "phone", groups: ["bed"], patch: { bed: { position: 60 } } })
	assert.equal(seeking.bed.position, 60, "the target is drawn at once")
	assert.equal(seeking.bed.sampled_at, at, "…anchored at the press, and never a device's `sampled_at`")
	// a **beat** names both, so its sample anchor rides with the seconds it measured
	const beating = drawn_row(playing_row, null, { at, by: "tv", groups: ["bed"], patch: { bed: { position: 11, sampled_at: at } } })
	assert.equal(beating.bed.sampled_at, at, "a sample keeps the device's own clock")
	// **a show's patch takes the show down by name, and leaves the bed standing**
	const dismiss = { at: at + 300, by: "phone", groups: ["show"], patch: { show: null } }
	assert.equal(drawn_row(state({ show: { record: "r", kind: NOTE, at }, when: at }), null, dismiss).show, null)
	// a group the act does not name is never touched, and a row that is not a row
	// (or an act with no values) is handed back untouched
	const still = state({ show: { record: "r", kind: NOTE, at }, when: at })
	const show_patch = { at: at + 50, by: "phone", groups: ["show"], patch: { show: { record: "r2", kind: NOTE } } }
	const over = drawn_row(still, null, show_patch)
	assert.equal(over.show.record, "r2")
	assert.equal(over.show.kind, NOTE, "the patch's fields ride, the un-named ones keep")
	assert.equal(drawn_row(row, null, { at: at + 1, groups: ["bed"] }), row, "no values, no drawing")
	assert.equal(drawn_row(null, null, last), null)
	// **two presses in one round trip step twice** — the projection is what the
	// next press reads (the owner: pause→play inside one round trip is pause+play,
	// never pause twice)
	const twice = act_skip(at + 200, { patch: { bed: { index: 2, position: 0, playing: true } } })
	assert.equal(bed_of(drawn_row(drawn, null, twice).bed).index, 2)
})

test("a lost act is said, never drawn: the glyph and the sentence are one state", () => {
	// **the lost-flight pair** (`docs/vidni.md` §7.2, `docs/ui/rilti.md` §12.4.9):
	// the bar's glyph is `channels_of`'s `playing`, drawn from the row the page
	// *draws* (a press is projected on it at once), and its sentence is
	// `pending_said(pending_of(...))`, derived from the row the box *holds*. One
	// act, two answers: a press the screen never took kept its projection (the
	// glyph showed the **wanted** pause) while the sentence said *the screen didn't
	// take it* — the bar denying in words what its button was wearing. A lost act is
	// now **said, never drawn**: the glass goes back to the heard row, so the two
	// directions say one state each.
	const row = state({ bed: list_bed({ at, playing: true, position: 30 }), show: null, when: at })
	const flight = act_flight("pause")
	assert.deepEqual(flight.patch.bed, { playing: false }, "a pause names one word")
	// **in flight**: the wanted state is on the glass, and the sentence says it is on
	// its way — the pair a person reads as *the press went out*
	const sent = pending_of(flight, row, flight.at + 1)
	assert.equal(sent.lost, false)
	assert.equal(pending_said(sent), PENDING_SAID)
	assert.equal(bed_of(drawn_row(row, null, flight).bed).playing, false, "the glyph shows the wanted pause")
	// **lost**: one beat, no answer — the sentence is the refusal, and the glass is
	// the row the box holds (the bed is still playing)
	const lost = { ...flight, lost: true }
	const gone = pending_of(lost, row, lost.at + STAGE_BEAT_MS)
	assert.equal(gone.lost, true)
	assert.equal(pending_said(gone), LOST_SAID)
	assert.equal(bed_of(drawn_row(row, null, lost).bed).playing, true, "no projection: the bed is the screen's")
	// **the reverse direction**: an act the box answered is not "sending…" and its
	// projection is a no-op over the row that reaches it
	const landed = { ...flight, stamps: { bed: at + 100 } }
	const caught = state({ bed: list_bed({ at: at + 100, playing: false }), show: null, when: at + 100 })
	assert.equal(pending_of(landed, caught, landed.at + 1), null, "sent and answered is silent")
	assert.equal(pending_said(null), "")
	assert.equal(drawn_row(caught, null, landed), caught, "and the heard row is the glass")
	assert.equal(bed_of(drawn_row(caught, null, landed).bed).playing, false, "the glyph is the heard pause")
});

/** the flight `@stores/screens` keeps for a hand's press, as `drawn_row` folds it */const act_flight = (verb, opts = {}) => {
	const act = act_of(verb, { at: opts.at ?? at, by: "phone", ...opts })
	assert.ok(act, `${verb} asks for something`)
	const groups = GROUPS.filter((group) => group in act)
	const patch = {}
	for (const group of groups) patch[group] = act[group]
	return { at: act.at, by: act.by, verb, groups, title: "", patch, stamps: null }
}

test("a press that starts a clock is drawn from the press, not from the sample under it", () => {
	// **the owner's recording, frame by frame** (2026-11-30): pressing play on a
	// paused screen flipped the glyph in one frame, and the bar's clock read `0:28`
	// for two frames before snapping back to `0:23`. The projection was
	// extrapolating a *started* clock from the paused row's stale sample — five
	// seconds of a pause nobody played — and the box's echo was what corrected it.
	// **A press that starts a clock anchors it at the press.**
	const press = at + 5_000
	// the paused row is five seconds old on *this page's* clock (`heard_at` is the
	// instant its stamp was read), and its `sampled_at` is the device's own clock —
	// a minute ahead here, which is why no drawing may subtract it from a page clock
	const paused = {
		...state({ bed: record_bed({ position: 23, playing: false, at, sampled_at: at + 60_000 }), when: at }),
		heard_at: at,
	}
	// **the bar while paused**: its own number, and it does not tick
	assert.equal(row_at(paused.bed, paused, press), 23)
	// **a play starts there**: 23 at the press, 24 a second into it — never
	// position + (press − sample) = 28
	const played = drawn_row(paused, null, act_flight("play", { at: press, row: row_of(paused) }))
	assert.equal(played.bed.playing, true, "the glyph flips with the act")
	assert.equal(row_at(played.bed, played, press), 23, "a play is anchored at the press")
	assert.equal(row_at(played.bed, played, press + 1_000), 24, "…and it climbs from there")
	// **the echo lands on the same number**: the device's sample of its own element
	// (at 23.3 s, 300 ms after the press) is what the glass already draws
	const echoed = {
		...paused,
		at: press + 300,
		heard_at: press + 300,
		bed: { ...paused.bed, position: 23.3, playing: true, sampled_at: press + 300 },
	}
	assert.equal(
		row_at(echoed.bed, echoed, press + 300),
		row_at(played.bed, played, press + 300),
		"nothing jumps when the box's echo lands",
	)
	// **a seek is a target**, and it may start a clock too: 61 at the press on a
	// playing row (not 61 + the row's five seconds), and it runs on from there
	const playing = { ...paused, bed: { ...paused.bed, playing: true } }
	assert.equal(row_at(playing.bed, playing, press), 28, "the bar read 28 at the press")
	const seeking = drawn_row(playing, null, act_flight("seek", { at: press, row: row_of(playing), position: 61 }))
	assert.equal(row_at(seeking.bed, seeking, press), 61, "a seek draws its target at the press")
	assert.equal(row_at(seeking.bed, seeking, press + 1_000), 62, "…and the clock runs from there")
})

test("a press that stops a clock freezes it where the bar stood", () => {
	// **the other direction of the same rule**: a pause keeps the second the bar
	// was drawing at the press (the row's extrapolated second, 28), never the last
	// sample on the row (23) — and it does not carry on from either.
	const press = at + 5_000
	const playing = {
		...state({ bed: record_bed({ position: 23, playing: true, at, sampled_at: at + 60_000 }), when: at }),
		heard_at: at,
	}
	assert.equal(row_at(playing.bed, playing, press), 28, "the bar read 28 at the press")
	const stopped = drawn_row(playing, null, act_flight("pause", { at: press, row: row_of(playing) }))
	assert.equal(stopped.bed.playing, false, "the glyph flips with the act")
	assert.equal(row_at(stopped.bed, stopped, press), 28, "a pause keeps the second the bar read")
	assert.equal(row_at(stopped.bed, stopped, press + 5_000), 28, "…frozen")
	// the echo (the device paused at 28) lands on it, so the number does not rewind
	const echoed = {
		...playing,
		at: press + 300,
		heard_at: press + 300,
		bed: { ...playing.bed, position: 28, playing: false, sampled_at: press + 300 },
	}
	assert.equal(row_at(echoed.bed, echoed, press + 300), 28)
	// **a seek on a paused row is frozen at its target** — an intent is where the
	// element will be, and the element stays paused until someone plays it
	const frozen = { ...playing, bed: { ...playing.bed, playing: false } }
	const sought = drawn_row(frozen, null, act_flight("seek", { at: press, row: row_of(frozen), position: 61 }))
	assert.equal(row_at(sought.bed, sought, press), 61)
	assert.equal(row_at(sought.bed, sought, press + 1_000), 61, "a paused seek does not tick")
	// **a film's toggle is the same rule on the `show` group** (§7.3): the film the
	// bar was drawing at 17 freezes there, not at the last sample's 12
	const film = {
		record: "babab_dafilm",
		kind: "video",
		list: null,
		index: 0,
		position: 12,
		duration: 90,
		playing: true,
		at,
		sampled_at: at + 60_000,
		until: 0,
	}
	const filming = { ...state({ bed: record_bed({ position: 23, playing: false }), show: film, when: at }), heard_at: at }
	assert.equal(row_at(filming.show, filming, press), 17)
	const toggled = drawn_row(filming, null, act_flight("present_toggle", { at: press, row: row_of(filming) }))
	assert.equal(toggled.show.playing, false)
	assert.equal(row_at(toggled.show, toggled, press), 17, "the film freezes where the bar drew it")
	assert.equal(row_at(toggled.show, toggled, press + 1_000), 17)
})

test("a drawing that moves one clock carries the other channel to the same instant", () => {
	// **a bed-setting act names the bed alone** (§7.3): a picture arriving over a
	// playing bed must not make the bed's clock rewind by the row's age — the bed is
	// part of the row the drawing re-aged, so its second is carried to the press.
	const press = at + 5_000
	const playing = {
		...state({ bed: record_bed({ position: 23, playing: true, at, sampled_at: at + 60_000 }), when: at }),
		heard_at: at,
	}
	const still = drawn_row(playing, null, act_flight("present", { at: press, row: row_of(playing), present: "katu_rup", kind: "raster" }))
	assert.equal(row_at(still.bed, still, press), 28, "the bed keeps the second the bar drew")
	assert.equal(row_at(still.bed, still, press + 1_000), 29, "…and it keeps running")
	// **a new body's clock is the act's own word** (`sampled_at: 0`, an intent): the
	// drawing does not tick a second nobody measured — the device's first sample is
	// what puts a real anchor on it (`cue.js::act_of`'s `present`)
	assert.equal(still.show.sampled_at, 0, "a new body keeps the act's own intent")
	assert.equal(row_at(still.show, still, press), 0)
})

test("the box's answer outranks the roster until the roster catches up", () => {
	const roster = [
		{ device: "tv", at, name: "TV" },
		{ device: "kitchen", at: at + 500, name: "Kitchen" },
	]
	// **the presser's own row**: the row's notice skips the presser (a reply
	// already carried that row), the answer is the box's own standing row
	const answered = { tv: { device: "tv", at: at + 100, name: "TV", bed: list_bed({ at: at + 100 }) } }
	const rows = drawn_rows(roster, answered)
	assert.equal(rows.length, 2)
	assert.equal(rows[0].at, at + 100, "the answer outranks an older roster row")
	assert.equal(rows[1].at, at + 500, "…and never a newer one")
	// equal is the roster's: the echo has caught up (`>=`)
	assert.equal(drawn_rows([{ device: "tv", at: at + 100 }], answered)[0].at, at + 100)
	// an answer for a screen the roster does not name yet is added (a press at a
	// screen whose ping this page has not had)
	const fresh = drawn_rows([], answered)
	assert.equal(fresh.length, 1)
	assert.equal(fresh[0].device, "tv")
	// nothing answered is the roster itself, and a row with no device is no screen
	assert.equal(drawn_rows(roster, null).length, 2)
	assert.equal(drawn_rows([{ at }], {}).length, 0)
})

test("one row answers what this page has heard and what it has drawn", () => {
	// **the fold the store reads** (§7.1, §7.2): one row, the box's answer to this
	// page's own write, and the act still on the glass — one call, one clock. These
	// are the three jobs the fold has: the projection, the answer's rank, and the
	// answer's own redelivery (the same stamp again).
	const roster = { device: "tv", at, bed: list_bed({ at }), show: null }
	// before the box answers there is no answer: the act is the drawing
	const last = act_skip(at + 100)
	assert.equal(bed_of(drawn_row(roster, null, last).bed).index, 1)
	// the answer lands, and it outranks the roster row the act was pressed over
	const answer = { device: "tv", at: at + 100, bed: list_bed({ at: at + 100, index: 1 }), show: null }
	assert.equal(bed_of(drawn_row(roster, answer, null).bed).index, 1)
	// …and the act's own stamp makes the projection a no-op over it (`witness_of`
	// reaches the stamp, `outranks` says so): the answer is the row, untouched
	const landed = { ...last, stamps: { bed: at + 100 } }
	assert.equal(drawn_row(roster, answer, landed), answer, "a landed act draws nothing over the answer")
	// **a redelivered answer is the same stamp again**: equal is heard (`>=`), and
	// it changes nothing — the row is not walked backwards, and the act does not
	// draw twice (the box's replay of a write is answered with the standing row)
	assert.equal(outranks(at + 100, at + 100), true, "the echo of the row it answered is its equal")
	assert.equal(drawn_row(roster, answer, last).bed.index, 1, "…and the same answer is still the row")
	assert.equal(bed_of(drawn_rows([roster], { tv: answer }, { tv: landed })[0].bed).index, 1)
	// an answer older than the row it is drawn over loses to the row
	assert.equal(outranks(at + 100, at + 200), false, "a stale answer never walks a newer row backwards")
	assert.equal(drawn_row({ ...roster, at: at + 200 }, answer, null).at, at + 200)
	// …and an answer with no roster row under it is the row (a press at a screen
	// whose ping this page has not had): `drawn_row` and the roster agree
	assert.equal(drawn_row(null, answer, null).at, at + 100)
	assert.equal(bed_of(drawn_row(null, answer, last).bed).index, 1)
	// a row that is not a row is handed back untouched, as it always was
	assert.equal(drawn_row(null, null, last), null)
})

test("a door exists while another screen is up, attached or not", () => {
	const later = at + 1_000
	const up = { device: "tv", at, name: "TV" }
	const other = { device: "tablet", at, name: "Tablet", by: "ruben" }
	const door = (rows, opts = {}) => cast_door_of(rows, { me: "phone", now: later, ...opts })
	// **one other screen up**: there is somewhere for a cast to land
	assert.equal(door([up]), "Cast to a screen")
	assert.equal(door([up, other]), "Cast to a screen")
	// **attached is not *cannot act*** (the owner: having cast a picture from a
	// record's own page, *"the cast button of the inspector grays out forever"*):
	// another record's press while attached means *put this on the screen
	// instead*, which is the very act the press performs — `cast.js::ask_cast`
	// hands the record to the shell, the press claims the screen it is on and
	// sends `cast_of`'s verb (§7.12). The attachment is not an input at all, so a
	// caller that still passes one cannot close the door it opened.
	assert.equal(
		door([up], { attached: "tv" }),
		"Cast to a screen",
		"an attached hand's press replaces what that screen shows",
	)
	// …and the attachment never made a door either: no screen up is no door
	assert.equal(door([], { attached: "tv" }), "", "no screen up, attached or not")
	// **this hand is never a screen** — its own row is the palm's sound
	assert.equal(door([{ ...up, device: "phone" }]), "")
	assert.equal(door([]), "")
	assert.equal(door([{ ...up, device: "phone" }], { attached: "tv" }), "")
	// a screen that went quiet is not a door, and one another hand holds is (a
	// takeover is legal, §7.4)
	assert.equal(
		door([{ ...up, age_ms: STAGE_FRESH_MS + 1, heard_at: at }]),
		"",
		"a row outside the freshness window is not a door",
	)
	assert.equal(door([other]), "Cast to a screen")
})

test("a screen that stopped answering says how old its last word is", () => {
	const row = state({ when: at, heard: at })
	assert.equal(age_said_of(row, at + STAGE_BEAT_MS), "", "inside the beat it is answering")
	// **a beat is a promise, not a metronome**: the row lands a frame after the box
	// accepted it and the strip reads it on its own second, so the sentence waits
	// one tick past the beat — judged at exactly one beat, every healthy screen
	// flapped it for a moment before each echo (the owner, 2026-11-28)
	assert.equal(age_said_of(row, at + STAGE_BEAT_MS + 1), "", "a beat one tick late is not silence")
	assert.equal(
		age_said_of(row, at + STAGE_BEAT_MS + STAGE_LATE_MS + 1),
		"the screen isn't answering — last word 16 s ago",
	)
	assert.equal(age_said_of(row, at + 12_000), "")
	// a screen that is gone has no word to age, and a row the box served a moment
	// ago is not silent — whatever its own stamp says
	assert.equal(age_said_of(null, at), "")
	assert.equal(age_said_of({ at: at - 5_000, age_ms: 0, heard_at: at }, at), "")
})

// ── anything with a clock that runs out is cleared (§7.3, §7.5) ──────────

test("a finished list clears the bed: no pause at the end, no replay, no error", () => {
	const act = act_of("clear", { at: at + 100, by: "tv" })
	// **the bed group is emptied by naming every body field `null`** — the wire's
	// one spelling of a clear (`db/cue.rs`'s patch) — and the show group is not
	// named at all, so a still or a film on top stays up
	assert.deepEqual(act.bed, NO_BED)
	assert.equal(act.show, undefined, "a film or a still that is up is left standing")
	assert.equal(act.error, undefined, "a finished list is not a refusal")
	// the projection draws the clear at once — and **a drawing is not an answer**:
	// before the box's stamp there is no witness, so the strip still says
	// "sending…" for one round trip rather than claiming a merge it has not seen
	const playing = state({ bed: list_bed({ at }), show: null, when: at })
	const press = { at: act.at, by: "tv", groups: ["bed"], patch: { bed: act.bed } }
	const cleared = drawn_row(playing, null, press)
	assert.equal(bed_of(cleared.bed).record, "")
	assert.equal(listed(bed_of(cleared.bed)), false, "the screen holds nothing on the bed")
	assert.ok(pending_of(press, cleared, act.at + 1), "the hand's own drawing does not answer its act")
	// …and the box's own answer is the same state: the cleared group's clock is
	// the act's stamp, so no act is left "sending…" over a screen that really is empty
	assert.equal(
		pending_of(
			{ at: act.at, groups: ["bed"], stamps: { bed: act.at } },
			row_of(state({ bed: { ...NO_BED, at: act.at }, show: null, when: act.at })),
			act.at + 1,
		),
		null,
	)
	// a still over the cleared bed is still what the screen holds
	const with_still = row_of(
		state({ bed: { ...NO_BED, at: act.at }, show: { record: "pic", kind: "raster", at: act.at }, when: act.at }),
	)
	assert.equal(holds_of(with_still), true, "the picture is the screen's now")
	assert.equal(holds_of(row_of(state({ bed: { ...NO_BED, at: act.at }, show: null, when: act.at }))), false)
})

test("a screen at rest wears the picture it rests on, and a list wears words", () => {
	// **the row draws what is showing first** (`words_of`'s `cover`); a screen holding
	// nothing has only its `idle` to wear, and nothing read it — so an idle picture
	// drew no sleeve at all (the owner, 2026-12-03: *"on a screen with an idle picture
	// the screen row draws no artist cover OR idle picture"*)
	const picture = rest_cover_of({ record: "kama_tulip", kind: "audio" })
	assert.ok(picture.includes("kama_tulip"), "the record's own poster rung")
	assert.equal(rest_cover_of({ kind: "album", source: "ruben/p1" }), "", "the wire carries the reference, never its items");
	assert.equal(rest_cover_of("gear"), "", "the gear is no sleeve");
	assert.equal(rest_cover_of(null), "");
	assert.equal(rest_cover_of({ kind: "note", record: "n1" }), "", "a note is chunk's record: kurji's rung can only refuse it");
});
