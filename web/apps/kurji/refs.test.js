import test from "node:test"
import assert from "node:assert"
import {
	NAME_CAP,
	short_name,
	title_of,
	dedup_sources,
	used_by_shape,
	named_notes,
	place_of,
	places_label,
	delete_shape,
	delete_ask,
	claims_line,
	spot_path,
	spot_label,
} from "./refs.js"

test("a name is kept short, and anything that isn't one is null", () => {
	assert.equal(short_name("  Trip plan  "), "Trip plan")
	assert.equal(short_name(""), null)
	assert.equal(short_name(undefined), null)
	assert.equal(short_name(12), null)
	// A chat's first line can be a paragraph; the row names it, not quotes it
	const long = short_name("lake, day 1 — " + "x".repeat(80))
	assert.equal(long.length, 40)
	assert.ok(long.endsWith("…"))
})

test("a note's title is the `props.title` field of its view, kept short", () => {
	assert.equal(title_of({ props: { title: "Trip plan", body: "x" } }), "Trip plan")
	// A view that isn't a note — a draft, or a resource another service owns
	assert.equal(title_of({ props: {} }), null)
	// Nothing to call it is null, not an empty string the UI would quote
	assert.equal(title_of({ props: { title: "  " } }), null)
	assert.equal(title_of(undefined), null)
	// A title can't grow a dialog: capped, with an honest ellipsis
	const long = title_of({ props: { title: "long ".repeat(20) } })
	assert.ok(long.length <= 40)
	assert.ok(long.endsWith("…"))
})

test("a note that claims twice is one voice", () => {
	assert.deepEqual(
		dedup_sources([
			{ service: "chunk", id: "a" },
			{ service: "chunk", id: "a" },
			{ service: "progra", id: "a" },
			{ service: "chunk", id: "b" },
		]),
		[
			{ service: "chunk", id: "a" },
			{ service: "progra", id: "a" },
			{ service: "chunk", id: "b" },
		]
	)
	assert.deepEqual(dedup_sources(), [])
})

test("used-by names every place — a note's editor, a chat's own room — up to the fold", () => {
	assert.deepEqual(used_by_shape([]), { count: 0, shown: [], folded: [] })
	const one = used_by_shape([{ service: "chunk", id: "a" }])
	assert.equal(one.count, 1)
	assert.equal(one.folded.length, 0)
	// A note's door is its editor; a chat's is the chat (`?c=`, the shell's
	// own room for a conversation — `resolve.js::landing_of`)
	assert.deepEqual(one.shown, [
		{ service: "chunk", id: "a", room: "a", kind: "note", path: "/app/edit/a" },
	])
	// A chat's wire id is the claims registry's set key, `<member>/<conversation>`
	// (`slepau/tavla/src/claims.rs`) — only the conversation is a room a door
	// can open, and only it names the chat
	assert.deepEqual(place_of({ service: "tavla", id: "alice/babab_dabab" }), {
		service: "tavla",
		id: "alice/babab_dabab",
		room: "babab_dabab",
		kind: "chat",
		path: "/app?c=babab_dabab",
	})
	// The same chat, claimed by both its people, is one place
	assert.equal(
		used_by_shape([
			{ service: "tavla", id: "alice/babab_dabab" },
			{ service: "tavla", id: "bob/babab_dabab" },
		]).count,
		1
	)
	// Six notes, two chats and a service with no room of its own: every one
	// is counted and named, the first four shown, the rest behind the fold
	const refs = [
		..."abcdef".split("").map((id) => ({ service: "chunk", id })),
		{ service: "tavla", id: "c1" },
		{ service: "tavla", id: "c2" },
		{ service: "progra", id: "x" },
	]
	const shape = used_by_shape(refs)
	assert.equal(shape.count, 9)
	assert.equal(shape.shown.length, NAME_CAP)
	assert.deepEqual(
		shape.shown.map((p) => p.id),
		["a", "b", "c", "d"]
	)
	assert.deepEqual(
		shape.folded.map((p) => p.id),
		["e", "f", "c1", "c2", "x"]
	)
	// A service this row has no room for is still named (by its own word)
	// and counted — never silently dropped, and never a door to nowhere
	assert.deepEqual(shape.folded.at(-1), {
		service: "progra",
		id: "x",
		room: "x",
		kind: "progra",
		path: null,
	})
	// The count says how many before it says which
	assert.equal(places_label(1), "1 place")
	assert.equal(places_label(6), "6 places")
})

test("the conscience line's own question names notes only, and counts the rest", () => {
	// Six notes and a chat: four notes named, the two past the cap and the
	// chat counted as voices the delete ask cannot name
	const refs = [
		..."abcdef".split("").map((id) => ({ service: "chunk", id })),
		{ service: "tavla", id: "c1" },
	]
	assert.deepEqual(named_notes(refs), { named: ["a", "b", "c", "d"], more: 3 })
	assert.deepEqual(named_notes([{ service: "tavla", id: "c1" }]), {
		named: [],
		more: 1,
	})
})

test("the delete shape counts claimed files and dedups voices across the batch", () => {
	const ids = ["m1", "m2", "m3"]
	// Only claimed ids appear in the server's answer; m2 has none
	const refs = {
		m1: [
			{ service: "chunk", id: "a" },
			{ service: "chunk", id: "b" },
		],
		m3: [
			{ service: "chunk", id: "a" }, // the same note, again
			{ service: "progra", id: "x" },
		],
	}
	assert.deepEqual(delete_shape(ids, refs), {
		count: 3,
		claimed: 2,
		named: ["a", "b"],
		more: 1,
	})
	assert.deepEqual(delete_shape(ids, {}), {
		count: 3,
		claimed: 0,
		named: [],
		more: 0,
	})
})

test("the question is one line, singular when it's one file", () => {
	assert.equal(delete_ask(1), "Delete this file?")
	assert.equal(delete_ask(12), "Delete 12 files?")
})

test("the conscience line stays one bounded sentence, whatever the batch", () => {
	// Nothing claimed: no line at all
	assert.equal(claims_line({ count: 12, claimed: 0 }), "")
	// The shape the spec promises, verbatim
	assert.equal(
		claims_line({
			count: 12,
			claimed: 3,
			titles: ["Trip plan", "Recipes"],
			more: 1,
		}),
		'3 of them live in notes: "Trip plan", "Recipes" …and 1 more. They\'ll stay there — this only clears your library.'
	)
	// One file, one note
	assert.equal(
		claims_line({ count: 1, claimed: 1, titles: ["Trip plan"] }),
		'It lives in a note: "Trip plan". It\'ll stay there — this only clears your library.'
	)
	// Every file claimed
	assert.equal(
		claims_line({ count: 2, claimed: 2, titles: ["Trip plan"] }),
		'All of them live in notes: "Trip plan". They\'ll stay there — this only clears your library.'
	)
	// Someone else's notes never leak a title
	assert.equal(
		claims_line({ count: 5, claimed: 2, titles: ["Recipes", null, null] }),
		'2 of them live in notes: "Recipes", 2 notes you can\'t see. They\'ll stay there — this only clears your library.'
	)
	// Claimed by something that isn't a note at all
	assert.equal(
		claims_line({ count: 5, claimed: 3, titles: [], more: 1 }),
		"3 of them are still in use. They'll stay there — this only clears your library."
	)
	assert.equal(
		claims_line({ count: 1, claimed: 1, titles: [], more: 1 }),
		"It's still in use. It'll stay there — this only clears your library."
	)
})

test("a spot links into the attic, and says where it is", () => {
	const spot = {
		host: "anna-laptop",
		dirs: ["Documents", "taxes"],
		name: "w2.pdf",
		entry: "e1",
	}
	assert.equal(spot_path(spot), "/attic/hosts/anna-laptop/Documents/taxes")
	assert.equal(spot_label(spot), "anna-laptop › Documents/taxes/")
	// A file at a machine's root: just the machine
	const root = { host: "anna-laptop", dirs: [], name: "note.txt", entry: "e2" }
	assert.equal(spot_path(root), "/attic/hosts/anna-laptop")
	assert.equal(spot_label(root), "anna-laptop")
	// Folder names are the filesystem's — they can't escape their segment
	const rough = { host: "old nas", dirs: ["50% off?"], name: "x", entry: "e3" }
	assert.ok(!spot_path(rough).includes("50% off?"))
	assert.deepEqual(
		spot_path(rough).split("/").slice(2).map(decodeURIComponent),
		["hosts", "old nas", "50% off?"]
	)
})
