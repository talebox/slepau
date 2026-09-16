import test from "node:test"
import assert from "node:assert"
import {
	NAME_CAP,
	title_of,
	dedup_sources,
	used_by_shape,
	delete_shape,
	delete_ask,
	claims_line,
	spot_path,
	spot_label,
} from "./refs.js"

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

test("used-by names notes up to the cap; the rest is one number", () => {
	assert.deepEqual(used_by_shape([]), { named: [], more: 0 })
	assert.deepEqual(used_by_shape([{ service: "chunk", id: "a" }]), {
		named: ["a"],
		more: 0,
	})
	// Six notes and a service that isn't chunk: four names, three counted
	const refs = [
		..."abcdef".split("").map((id) => ({ service: "chunk", id })),
		{ service: "progra", id: "x" },
	]
	const shape = used_by_shape(refs)
	assert.deepEqual(shape.named, ["a", "b", "c", "d"])
	assert.equal(shape.named.length, NAME_CAP)
	assert.equal(shape.more, 3)
	// Only another service pointing here still counts, just nameless
	assert.deepEqual(used_by_shape([{ service: "progra", id: "x" }]), {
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
