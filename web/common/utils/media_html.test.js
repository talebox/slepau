/**
 * **The note upgrade's decisions** (`@utils/media_html`): what an element in a
 * note body is, the body to hand `Player`, and the ladder rewrite of a
 * picture's src. Pure, so a plain cell holds them — the DOM half is the sweep in
 * `media_html` and is proven in the lane. The one cell that reads the source
 * here pins what the sweep *writes*: a picture's `src` is an element's ask, so
 * it rides the media origin (`@utils/origin`).
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import {
	dress_of,
	dress_spec_of,
	ladder_src,
	off_rung,
	record_id,
	rung_up,
	sound_name,
	sound_src,
} from "./media_html.js"

const ID = "babab_babab_babab_babab"
const FORM = `/kurji/kurji/${ID}`

test("the record a src names, on both routes kurji serves", () => {
	// the formatter's own route, with its off-ladder ask
	assert.equal(record_id(`${FORM}?max=1000x`), ID)
	assert.equal(record_id(FORM), ID)
	// a markdown picture carries the bare route
	assert.equal(record_id(`/kurji/${ID}`), ID)
	// the video source's definite key names the same record
	assert.equal(record_id(`${FORM}?type=video/mp4&c_v=h264&c_a=aac`), ID)
	// not kurji's, or not a record
	assert.equal(record_id("/tavla/charts/duck.svg"), null)
	assert.equal(record_id("blob:https://box/1234"), null)
	assert.equal(record_id(""), null)
})

test("only an absolute-width ask is off the ladder", () => {
	assert.equal(off_rung(`${FORM}?max=1000x`), 1000)
	assert.equal(off_rung(`${FORM}?max=500x`), 500)
	// the ladder's own keys are already what this action asks for
	assert.equal(off_rung(`${FORM}?type=image/webp&max=1000_2`), null)
	// a bare record is the display default
	assert.equal(off_rung(FORM), null)
	assert.equal(off_rung(`${FORM}?max=1000_2&ss=1`), null)
})

test("a rung covers the box it is asked for, and is the smallest that does", () => {
	// a note card is 200–270px, so a picture in it wants the gallery's own rung
	assert.equal(rung_up(250, 250, 2), 500)
	// a dense box on a DPR-1 desk lands on the ladder's bottom rung
	assert.equal(rung_up(100, 100, 1), 125)
	// a wide page-column picture rounds up, not down: it is laid out by the page
	assert.equal(rung_up(800, 600, 2), 2000)
	// never past the ladder's top rung
	assert.equal(rung_up(4000, 4000, 2), 4000)
})

test("a note's picture is rewritten to the ladder's key for its box", () => {
	// the card's box: pre-warmed, and the same picture at the size it paints
	assert.equal(
		ladder_src(`${FORM}?max=1000x`, 250, 250, 2),
		`${FORM}?type=image/webp&max=500_2`
	)
	// a dense box on a DPR-1 desk asks the bottom rung of the same ladder
	assert.equal(
		ladder_src(`${FORM}?max=1000x`, 100, 100, 1),
		`${FORM}?type=image/webp&max=125_2`
	)
	// an unmeasured box keeps the ask's own size — same nominal rung, now warm
	assert.equal(ladder_src(`${FORM}?max=1000x`), `${FORM}?type=image/webp&max=1000_2`)
	assert.equal(ladder_src(`${FORM}?max=500x`), `${FORM}?type=image/webp&max=500_2`)
	// a bare markdown picture is already the display default, and a foreign
	// picture is not ours: both are left as the author wrote them
	assert.equal(ladder_src(`/kurji/${ID}`), null)
	assert.equal(ladder_src("/tavla/charts/duck.svg?max=1000x"), null)
	assert.equal(ladder_src(`${FORM}?type=image/webp&max=1000_2`), null)
})

test("what an element in a note body is", () => {
	// the twins' own tags, on kurji's route
	assert.equal(dress_of("AUDIO", `${FORM}`), "audio")
	assert.equal(dress_of("video", `${FORM}?type=video/mp4`), "video")
	assert.equal(dress_of("img", `${FORM}?max=1000x`), "picture")
	// a tag that is not media, or media that is not kurji's: left alone
	assert.equal(dress_of("pre", `${FORM}`), null)
	assert.equal(dress_of("audio", "/assets/theme.mp3"), null)
	assert.equal(dress_of("audio", "blob:https://box/1234"), null)
})

test("the body and the name a sound is handed", () => {
	// the <source> is what the twins mean (the mp4's definite key)
	assert.equal(sound_src(`${FORM}?raw=true`, `${FORM}?type=video/mp4`), `${FORM}?type=video/mp4`)
	assert.equal(sound_src(`${FORM}`, null), FORM)
	assert.equal(sound_src("", undefined), null)
	// the fallback anchor's words are the record's id — the note's whole name
	assert.equal(sound_name(` ${ID} `, `${FORM}`, FORM), ID)
	assert.equal(sound_name("", `${FORM}?max=1000x`, FORM), ID)
	assert.equal(sound_name("", null, `${FORM}`), ID)
	assert.equal(sound_name("", null, ""), "")
})

test("every candidate the twins' picture offers is off the ladder", () => {
	// The `srcset` is `?max=500x/1000x/2000x` with `w` descriptors — three
	// absolute-width keys, none of them a rung the pre-warm builds. There is no
	// honest `w` to rewrite them to without the record's probe, which is why the
	// upgrade asks one rung for the box instead of keeping the set.
	for (const bound of [500, 1000, 2000])
		assert.equal(off_rung(`${FORM}?max=${bound}x`), bound, `max=${bound}x is off the ladder`)
})

test("a body is dressed live, or dressed to be looked at", () => {
	const Player = function player() {}
	const Subject = function subject() {}
	// the old spelling — a component, nothing else — still dresses it live
	assert.deepEqual(dress_spec_of(Player), { Player, inert: false, Subject: null })
	// …and a well card says so, because its sound is a picture of the note's
	// body until the note is opened
	assert.deepEqual(dress_spec_of({ Player, inert: true }), { Player, inert: true, Subject: null })
	// **a body's strip publishes the record it plays as the hand's subject**
	// (`docs/vidni.md` §7.12): a note's page hands one in, a card and a served
	// page hand in none — so the subject is a body's strip only where a surface
	// offers it, never a rule this file makes for every sound in the house
	assert.deepEqual(dress_spec_of({ Player, Subject }), { Player, inert: false, Subject })
	// nothing handed in is not an inert dress, it is no dress
	assert.deepEqual(dress_spec_of(undefined), { Player: undefined, inert: false, Subject: null })
})

test("the subject is mounted beside the strip, and never on a body that only offers the note", () => {
	// the DOM half is the sweep, so the cell reads what it writes: an inert body
	// takes no subject (a card is the door), and an element with no record behind
	// it has no id a cue could name
	const source = readFileSync(new URL("./media_html.js", import.meta.url), "utf8")
	// the whole road, not its halves: the component handed in reaches the mount
	assert.match(source, /const view = mount_sound\(el, src, kind, Player, inert, Subject\)/)
	assert.match(source, /const id = Subject && !inert \? record_id\(src\) : ""/)
	assert.match(source, /props: \{ record: id, kind, title: name \}/)
})

test("the picture this action writes is an element's ask, so it wears the media origin", () => {
	// **The DOM half is a sweep** (no DOM here), so what a cell can hold is what
	// it writes: `el.setAttribute("src", …)` goes through `@utils/origin`'s
	// `media_url`, on both roads a picture comes by — the twins' off-ladder ask,
	// *and* the bare record a person writes into a note (`![duck](/kurji/<id>)`),
	// which has no rung of ours to rewrite but is still an `<img>` the scheme
	// door would buffer whole. The rung rewrite stays the ladder's own decision.
	const source = readFileSync(new URL("./media_html.js", import.meta.url), "utf8")
	assert.match(source, /import \{ media_url \} from "\.\/origin\.js"/)
	assert.match(source, /if \(next\) el\.setAttribute\("src", media_url\(next\)\)/)
	assert.match(source, /else if \(was\) el\.setAttribute\("src", media_url\(was\)\)/)
})

test("a note's picture is asked for near the eye, and decoded off the thread that paints", () => {
	// The DOM half is the sweep (above), so the cell reads what it writes — on
	// both roads a picture comes by. A note can be a long body of pictures, and a
	// decode is work the scroll's own frames pay for.
	const source = readFileSync(new URL("./media_html.js", import.meta.url), "utf8")
	assert.match(source, /el\.setAttribute\("loading", "lazy"\)/)
	assert.match(source, /el\.setAttribute\("decoding", "async"\)/)
})
