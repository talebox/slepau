import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import {
	ANIMATED,
	album_ids,
	animates,
	band_of,
	card_line,
	card_of,
	collage_of,
	draw_of,
	shape_of,
	shape_of_name,
	shape_of_type,
} from "./lib/media_band.js"
import { FAMILIES } from "../kurji/file_icons.js"

const file = (id, name) => ({ id, name, url: `/kurji/${id}` })
const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")
const PIC = file("hobab_dabab_kizuz_bogab", "cat.png")
const GIF = file("hobab_dabab_kizuz_bogag", "party gif.gif")
const MOV = file("hobab_dabab_kizuz_bogaz", "clip.mov")
const PDF = file("hobab_dabab_kizuz_bodab", "lease.pdf")
const ZIP = file("hobab_dabab_kizuz_bodap", "notes.zip")
const SONG = file("hobab_dabab_kizuz_bodat", "song.m4a")

test("the record's own type names the element", () => {
	assert.equal(shape_of_type("image/png"), "picture")
	assert.equal(shape_of_type("image/gif"), "picture")
	// A vector is a picture to a chat: kurji's own default for one is a render.
	assert.equal(shape_of_type("image/svg+xml"), "picture")
	assert.equal(shape_of_type("video/mp4"), "video")
	assert.equal(shape_of_type("audio/mpeg"), "audio")
	assert.equal(shape_of_type("application/pdf"), "card")
	assert.equal(shape_of_type("application/zip"), "card")
	assert.equal(shape_of_type(""), "card")
})

test("a name is the old reading, and only that", () => {
	assert.equal(shape_of_name("cat.PNG"), "picture")
	assert.equal(shape_of_name("party gif.gif"), "picture")
	assert.equal(shape_of_name("clip.mov"), "card", "a video cannot be told from a name — nor from a chip")
	assert.equal(shape_of_name("lease.pdf"), "card")
	assert.equal(shape_of_name("notes"), "card")
	assert.equal(shape_of_name(undefined), "card")
})

test("what the box says beats what the name says", () => {
	// The drift the kind door exists to end: both of these used to render wrong.
	assert.equal(shape_of(MOV, { type: "video/mp4" }), "video", "a .mov is a video")
	assert.equal(shape_of(PIC, { type: "video/mp4" }), "video", "and a .png that is really a video")
	assert.equal(shape_of(MOV, { type: "image/gif" }), "picture")
})

test("no answer — asking, or refused — falls back to the name", () => {
	assert.equal(shape_of(PIC, undefined), "picture", "the moment before the box answers")
	assert.equal(shape_of(PIC, { failed: true }), "picture")
	assert.equal(shape_of(PDF, undefined), "card")
	assert.equal(shape_of(PDF, { failed: true }), "card")
})

test("only a gif asks for its own bytes: every other picture takes a rung", () => {
	assert.equal(animates({ type: ANIMATED }), true)
	assert.equal(animates({ type: "image/png" }), false)
	assert.equal(animates({ type: ANIMATED, failed: true }), false, "a refusal is not an animation")
	assert.equal(animates(undefined), false)
})

test("the album splits the way the band draws it", () => {
	const one = band_of([PIC], { [PIC.id]: { type: "image/png" } })
	assert.deepEqual(one.tiles, [PIC])
	assert.deepEqual(one.others, [])
	assert.deepEqual(one.held, [])

	// Pictures and videos are one collage, in the message's own order; an
	// audio or a card keeps its own row. (The kinds are the box's answer here:
	// the names alone could not put the .mov among the pictures.)
	const mixed = band_of([PIC, PDF, GIF, MOV, SONG], {
		[PIC.id]: { type: "image/png" },
		[GIF.id]: { type: "image/gif" },
		[MOV.id]: { type: "video/mp4" },
		[PDF.id]: { type: "application/pdf" },
		[SONG.id]: { type: "audio/mp4" },
	})
	assert.deepEqual(mixed.tiles, [PIC, GIF, MOV])
	assert.deepEqual(mixed.others, [PDF, SONG])
})

// ── the row that waits ─────────────────────────────────────────────────
// A tile cannot be drawn from a name: its box is the picture's own shape, and
// a tile drawn before that shape is the 0 px box the bytes then grow (the
// owner's first-open jump). So the band holds it, and asks for no bytes.
test("a tile nobody has measured is held, never guessed", () => {
	assert.equal(draw_of(PIC, undefined), null, "a picture's name is not a shape")
	assert.deepEqual(band_of([PIC]).held, [PIC])
	assert.deepEqual(band_of([PIC]).tiles, [])
	assert.deepEqual(band_of([PIC, GIF]).held, [PIC, GIF])

	// A name cannot draw a *record* either — not even a card: `song.mp3` is a
	// card to the name and an `<audio>` strip to the box, and a card swapped one
	// `HEAD` later is the same mover. So a file with an `id` is held whatever
	// its name says; the name draws only a file nothing will ever answer for.
	assert.equal(draw_of(PDF, undefined), null)
	assert.equal(draw_of(MOV, undefined), null, "a name cannot tell a video from a card")
	assert.deepEqual(band_of([PDF]).held, [PDF])
	assert.deepEqual(band_of([PDF]).others, [])
	assert.equal(draw_of(PDF, { failed: true }), "card", "a refusal is an answer: the name draws")

	// A file with no `id` is no record: nothing is coming to answer for it
	// (`lib/kinds.js::want` asks the box nothing), so its name is all it has —
	// the row must not wait forever.
	assert.equal(draw_of({ name: "cat.png" }, undefined), "picture")
	assert.deepEqual(band_of([{ name: "cat.png" }]).tiles.length, 1)
})

test("a name the box can contradict is held, never drawn as a card first", () => {
	// The swap this rule exists to end: `song.mp3` is a card to the name and an
	// `<audio>` strip to the box, so a row drawn from the name is a card one
	// `HEAD` long — the layout mover again, with the name in place of the guess.
	assert.equal(draw_of({ id: "x", name: "song.mp3" }, undefined), null)
	assert.equal(
		draw_of({ id: "x", name: "song.mp3" }, { type: "audio/mpeg" }),
		"audio",
	)
	// The reverse swap is the same rule: a name's card that the box calls a
	// picture waits for the box too.
	assert.equal(
		draw_of({ id: "x", name: "notes.pdf" }, { type: "image/png" }),
		"picture",
	)
	// A box that answered a *refusal* is no longer a wait: the name draws where
	// the box gave none — a box that is down is what `lib/sizes.js` answers for.
	assert.equal(draw_of({ id: "x", name: "song.mp3" }, { failed: true }), "card")
})

test("the box's answer, or a shape this device measured, is what draws a tile", () => {
	// The box's own answer, the moment it comes.
	assert.equal(draw_of(PIC, { type: "image/png" }), "picture")
	assert.deepEqual(band_of([PIC], { [PIC.id]: { type: "image/png" } }).tiles, [PIC])
	// A refusal is an answer too — and one that says nothing about the shape: a
	// tile is drawn at once, unreserved, rather than held forever (a box that is
	// down is what `lib/sizes.js` answers for; a fresh device has nothing).
	assert.equal(draw_of(PIC, { failed: true }), "picture")
	assert.deepEqual(band_of([PIC], { [PIC.id]: { failed: true } }).tiles, [PIC])

	// A shape this device measured is proof of a picture (`lib/sizes.js`): it is
	// what draws the owner's album before the box has spoken — and it corrects a
	// name that calls a raw photograph a card.
	const raw = file("hobab_dabab_kizuz_bodak", "IMG_9752.dng")
	assert.equal(shape_of(raw, undefined), "card", "the name alone reads a dng as a card")
	assert.equal(draw_of(raw, undefined, true), "picture", "the memory reads it as a picture")
	assert.equal(shape_of(raw, undefined, true), "picture")
	assert.deepEqual(band_of([raw], {}, (f) => f.id === raw.id).tiles, [raw])
	assert.deepEqual(band_of([raw], {}, (f) => f.id === raw.id).held, [])
})

test("four tiles are a collage; the fifth is a +N", () => {
	const tiles = [1, 2, 3, 4, 5, 6, 7].map((i) => file(`hobab_dabab_kizuz_bogab${i}`, `${i}.png`))
	const plan = collage_of(tiles)
	assert.equal(plan.top, tiles[0])
	assert.deepEqual(plan.rest, tiles.slice(1, 4))
	assert.equal(plan.hidden, tiles[4], "the first of what the +N stands for")
	assert.equal(plan.more, 3, "three over the four shown")

	assert.equal(collage_of([]).top, undefined)
	assert.equal(collage_of([]).hidden, undefined)
	assert.equal(collage_of([tiles[0]]).rest.length, 0)
	assert.equal(collage_of([tiles[0]]).more, 0)
	assert.equal(collage_of(tiles.slice(0, 4)).more, 0)
	assert.equal(collage_of(tiles.slice(0, 4)).hidden, undefined, "nothing is hidden at four")
	assert.equal(collage_of(tiles.slice(0, 5)).more, 1)
})

// ── the album the band declares ─────────────────────────────────────
// The collage is a *view* of an album; `MediaBand.svelte` names the album
// itself on its container so a tap whose walk reads the DOM can still reach
// the pictures the `+N` hides (`lib/open_pictures.js`, the owner's ask,
// 2026-10-09: *I should be able to scroll through all of them, even if they're
// hidden behind a +6*).
//
// **And the album is the whole band, not its pictures** (the owner's report,
// 2026-11-03: *if I click on images the viewer comes up but doesn't let me
// scroll through the rest of the audio attachments*). The declaration takes the
// band `band_of` split — `tiles` then `others` — so a sound's strip and a
// record's card stand on the walk in the order the message reads them.
test("a band declares its own album: the tiles' records, in order", () => {
	assert.equal(album_ids(), "")
	assert.equal(album_ids({}), "")
	assert.equal(
		album_ids({ tiles: [PIC, GIF, MOV] }),
		`${PIC.id} ${GIF.id} ${MOV.id}`
	)

	// Only records: a foreign hotlink and a chart the box rendered into
	// `/tavla/charts/` are tiles no stage could open, so they are no part of the
	// walk and none of the declaration either (`lib/media.js::record_id`).
	assert.equal(
		album_ids({
			tiles: [PIC, { url: "https://example.com/cat.png" }, { url: "/tavla/charts/old.svg" }],
		}),
		PIC.id
	)
	// A tile is drawn with a *version* of the bytes; the record is what the
	// declaration names, exactly as the walk reads it off an `<img>`.
	assert.equal(album_ids({ tiles: [{ url: `${PIC.url}?type=image/webp&max=500_2` }] }), PIC.id)
})

test("a mixed message is one album: its pictures, then its rows", () => {
	// Two pictures, two sounds and a pdf — in that order — through the band's own
	// split, so what is declared is what the band draws (`band_of`).
	const SONG2 = file("hobab_dabab_kizuz_bodak", "song two.m4a")
	const KINDS = {
		[PIC.id]: { type: "image/png", size: 1 },
		[GIF.id]: { type: "image/gif", size: 2 },
		[SONG.id]: { type: "audio/mpeg", size: 3 },
		[SONG2.id]: { type: "audio/mpeg", size: 4 },
		[PDF.id]: { type: "application/pdf", size: 5, pages: 1 },
	}
	const order = [PIC, SONG, GIF, SONG2, PDF]
	const band = band_of(order, KINDS)
	assert.deepEqual(band.tiles, [PIC, GIF], "the pictures make the collage")
	assert.equal(band.others.length, 3, "the sounds and the pdf keep their rows")
	assert.deepEqual(
		album_ids(band).split(" "),
		[PIC.id, GIF.id, SONG.id, SONG2.id, PDF.id],
		"one walk: the collage's pictures, then the rows under it"
	)

	// A row that is no record (a card of a file the box does not serve) is no
	// part of the walk either — the same rule, on the other half of the band.
	assert.equal(album_ids({ others: [{ url: "https://example.com/x.zip" }] }), "")
})

// ── a strip's door, and the transport's own presses ─────────────────
// The band hands the walk to its doors with the album it declared, so a press
// on a sound opens the *message*, not a list of one — and the transport keeps
// its presses (the play button and the wave are the player's, `@comps/SoundPill`).
// Source pins: what a tap does is wired in the components, not in a pure helper.
test("the band's doors open the message's album, and the transport opens nothing", () => {
	const band = read("./MediaBand.svelte")
	const pill = read("../../common/comps/SoundPill.svelte")

	// The declaration is the whole band (`tiles` *and* `others`), not its tiles.
	assert.match(band, /\$: album = album_ids\(band\)/)
	assert.ok(!/album_ids\(band\.tiles\)/.test(band), "not the pictures alone")

	// Every door opens `walk` — the album as the stage takes it — at the record
	// the hand pressed. `[file.id]` is the one-item album this replaced.
	assert.match(band, /open_stage\(walk, file\.id\)/, "the strip's door")
	assert.ok(!/open_stage\(\[file\.id\]/.test(band), "never a list of one")

	// The strip's door is the player's own `open`, not its play or its wave: the
	// band binds `open`/`on:open` and nothing of the transport.
	assert.match(band, /open="open the record"/)
	assert.match(band, /on:open=\{\(\) => open_plain\(row\.file\)\}/)
	assert.ok(!/on:toggle=\{[^}]*open_plain/.test(band), "a play press is not a door")
	assert.ok(!/on:seek=\{[^}]*open_plain/.test(band), "nor is a scrub")

	// …and the pill keeps them: one transparent `door` under the row, the play
	// button dispatching `toggle` and the wave its own `seek`, so a control is a
	// control wherever the pill stands (the launcher, a note, this chat).
	assert.match(pill, /class="door"[\s\S]{0,200}dispatch\("open", \{ el: root \}\)/)
	assert.match(pill, /on:click=\{\(\) => dispatch\("toggle"\)\}/)
	// …and the wave is a seek only where there is something to seek: a bar with no
	// transport (a picture over a stopped room, `@stores/bar::transport`) keeps the
	// wave as the shape of what is up and takes no pointer
	assert.match(pill, /on:seek=\{\(e\) => transport && dispatch\("seek", e\.detail\)\}/)
})

test("a card wears its family's icon and the facts the record answered", () => {
	const bytes = (n) => `${n} B`
	const pdf = card_of(PDF, { type: "application/pdf", size: 15_000_000, pages: 12 }, bytes)
	assert.equal(pdf.label, "pdf")
	assert.equal(pdf.size, "15000000 B")
	assert.equal(pdf.pages, 12)
	assert.equal(card_line(pdf), "pdf · 15000000 B · 12 pages")

	const zip = card_of(ZIP, { type: "application/zip", size: 2048 }, bytes)
	assert.equal(zip.label, "zip")
	assert.equal(zip.icon, FAMILIES.archive, "a zip's family is archive — named, never guessed")
	assert.equal(card_line(zip), "zip · 2048 B")

	const one_page = card_of(PDF, { type: "application/pdf", pages: 1 }, bytes)
	assert.equal(card_line(one_page), "pdf · 1 page")

	// A record nobody answered for says what the name says and nothing more:
	// a size nobody knows is silence, never a "0 B".
	const silent = card_of(PDF, { failed: true }, bytes)
	assert.equal(silent.label, "pdf")
	assert.equal(silent.size, undefined)
	assert.equal(silent.pages, undefined)
	assert.equal(card_line(silent), "pdf")
	assert.equal(card_line(card_of(file("hobab_dabab_kizuz_bogab", "mystery"), undefined, bytes)), "file")
})
