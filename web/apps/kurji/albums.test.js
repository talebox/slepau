import test from "node:test"
import assert from "node:assert"
import {
	MARKER,
	ALBUMS_PATH,
	ALBUM_FALLBACK,
	album_path,
	embeds_of,
	parse_album,
	is_album,
	build_album,
	mint_id,
	reel_of,
} from "./albums.js"

// Known-good proquint ids (consonant-vowel alternation, underscore-joined)
const A = "babab_dabab"
const B = "losab_barub"
const C = "todag_hasil"

test("the marker is a property line the notes already know how to read", () => {
	// config/regex.toml PROPERTY, the shape chunk extracts props with
	const property = /^([a-z0-9_]+): (.*)$/m
	const m = property.exec(build_album("Summer at the lake", [A]))
	assert.ok(m, "the marker must match REGEX_PROPERTY")
	assert.equal(m[1], "album")
	assert.equal(m[2], "v1")
	assert.equal(m[0], MARKER)
})

test("only a note the new-album flow made counts as an album", () => {
	// A note with photos but no marker is a note, not an album
	assert.equal(is_album(`# Trip plan\n\n(media/${A})\n(media/${B})`), false)
	// A marker with nothing to show isn't shown
	assert.equal(is_album(`# Someday\n${MARKER}\n\n`), false)
	// No title, no album — whatever else it carries
	assert.equal(is_album(`${MARKER}\n\n(media/${A})`), false)
	// The marker quoted mid-sentence doesn't count; its own line does
	assert.equal(is_album(`# Notes\nsee ${MARKER} for how\n(media/${A})`), false)
	assert.equal(is_album(`# Lake\n${MARKER}\n\n(media/${A})`), true)
	// Nothing never throws
	assert.equal(parse_album(undefined), null)
	assert.equal(parse_album(""), null)
})

test("parse round-trips build; order kept, repeats folded, cover is first", () => {
	const value = build_album("Summer at the lake", [B, A, B, C])
	assert.deepEqual(parse_album(value), {
		title: "Summer at the lake",
		ids: [B, A, C],
		cover: B,
	})
	// Every embed kind counts, in document order
	assert.deepEqual(embeds_of(`(image/${A}) (media/${B})\n(video/${C})`), [
		A,
		B,
		C,
	])
	// A parenthetical that isn't a media id is just words
	assert.deepEqual(embeds_of(`(media/hello) (see/notes) (media/${A})`), [A])
	assert.deepEqual(embeds_of(undefined), [])
})

test("a title can't break the note's first line, or link it anywhere", () => {
	// Newlines and the `->`/`=>` title syntax are structure, not words
	const sneaky = parse_album(build_album(`Lake\n-> ${A}`, [B]))
	assert.equal(sneaky.title, "Lake")
	assert.deepEqual(sneaky.ids, [B])
	// A hand-edited `# Title -> parent` line still reads as its title
	assert.equal(
		parse_album(`# Lake -> ${A}\n${MARKER}\n\n(media/${B})`).title,
		"Lake"
	)
	// An empty title still makes a note someone can find — the room's
	// dialog opens on this same constant, so a cleared field and a
	// cancelled prompt answer with one name
	assert.equal(parse_album(build_album("", [A])).title, "New album")
	assert.equal(parse_album(build_album("  \n ", [A])).title, "New album")
	assert.equal(ALBUM_FALLBACK, "New album")
	assert.equal(parse_album(build_album(ALBUM_FALLBACK, [A])).title, ALBUM_FALLBACK)
})

test("a fresh id speaks proquint, underscore and all", () => {
	const id = mint_id()
	assert.match(id, /^[a-z]{5}_[a-z]{5}$/)
	// The shared shape from config/regex.toml
	assert.match(id, /^(?:_?[aioubdfghjklmnprstvz]{5})+$/)
	// …and it embeds like any other media id would
	assert.deepEqual(embeds_of(`(media/${id})`), [id])
})

test("every album link walks through the one path", () => {
	assert.equal(album_path(A), `/albums/${A}`)
	assert.ok(album_path(A).startsWith(ALBUMS_PATH))
})

/**
 * **An open album is a reel** (`docs/vidni.md` §7.12) — the corner act's subject
 * while a person is in one: the album's pictures, in its order, played one after
 * another. Ids only: the record's own probe decides each kind (§4).
 */
test("an album becomes the reel the corner act presents", () => {
	const album = { id: A, title: "Summer at the lake", ids: [B, C] }
	const reel = reel_of(album)
	assert.equal(reel.kind, "reel")
	assert.equal(reel.id, `reel:${A}`)
	assert.equal(reel.key, `album:${A}`, "the album's own key, so a hand marks its card")
	assert.equal(reel.title, album.title)
	assert.deepEqual(reel.items, [{ id: B }, { id: C }])
	assert.equal(reel.index, 0)
	// the shapes the box validates (`db/cue.rs::Session::validate`): an id, a
	// kind of `album | playlist | reel`, at least one item, an index inside it
	assert.ok(reel.id.trim() && reel.items.length)
	assert.ok(reel.index < reel.items.length)
	// a shelf, an empty album, or an album that lost its ids is not a subject
	assert.equal(reel_of(null), null)
	assert.equal(reel_of({ id: A, ids: [] }), null)
	assert.equal(reel_of({ title: "no id", ids: [B] }), null)
})
