/**
 * The chat's own face, pinned (`lib/face.js`; `docs/tavla.md` §0): one title
 * string in, the face and the name out.
 *
 * The splice is the web's half of the box's one line — the box only checks that
 * an answer is one line and no longer than a title may be
 * (`slepau/tavla/src/naming.rs::title_from_answer`), and the graphemes are cut
 * here, on the platform's own splitter. What a cell can hold without a browser:
 * that a ZWJ family is **one** cluster and not seven code points, that a
 * leading cluster which is not an emoji is no face at all, that the rest is
 * trimmed, and that nothing is neither.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { chat_face, split_face } from "./lib/face.js"

const FAMILY = "👨‍👩‍👧‍👦"

test("the leading emoji is the face and the rest is the name", () => {
	assert.deepEqual(split_face("🌊 Sea shanties"), { face: "🌊", name: "Sea shanties" })
	// A keycap is one cluster of its own, and a flag is two code points that
	// read as one — both are faces.
	assert.deepEqual(split_face("1️⃣ the numbers"), { face: "1️⃣", name: "the numbers" })
	assert.deepEqual(split_face("🇯🇵 Japan"), { face: "🇯🇵", name: "Japan" })
})

test("a ZWJ family counts as one cluster", () => {
	assert.equal([...FAMILY].length, 7, "four emoji and three joiners")
	assert.deepEqual(split_face(`${FAMILY} the whanau`), {
		face: FAMILY,
		name: "the whanau",
	})
})

test("only a chat that is hers wears the face", () => {
	// `chat_face(title, hers)` is what the drawer row and the header draw
	// with: the box's own thread splices, and every other chat keeps its name
	// whole — a room with people keeps the emoji a person put in it in the
	// words, because the mark beside them is the room's people, not hers.
	assert.deepEqual(chat_face("🌊 Sea shanties", true), {
		face: "🌊",
		name: "Sea shanties",
	})
	assert.deepEqual(chat_face("🌊 Sea shanties", false), {
		face: "",
		name: "🌊 Sea shanties",
	})
	assert.deepEqual(chat_face(undefined, false), { face: "", name: "" })
})

test("the rest is trimmed", () => {
	assert.deepEqual(split_face("  🌊   Sea shanties  "), { face: "🌊", name: "Sea shanties" })
})

test("a leading cluster that is not an emoji means no face", () => {
	assert.deepEqual(split_face("Sea shanties"), { face: "", name: "Sea shanties" })
	assert.deepEqual(split_face("3 shanties"), { face: "", name: "3 shanties" })
	assert.deepEqual(split_face("Été au lac"), { face: "", name: "Été au lac" })
	assert.deepEqual(split_face("@anna"), { face: "", name: "@anna" })
})

test("nothing is neither a face nor a name", () => {
	for (const nothing of ["", "   ", "\n", null, undefined]) {
		assert.deepEqual(split_face(nothing), { face: "", name: "" })
	}
})

test("a bare emoji is the face, and there is no name", () => {
	// The box's ask is `<emoji> <title>`, and a model that answers the emoji
	// alone has named the chat with it: the row then draws the face and no
	// words, rather than printing the emoji twice.
	assert.deepEqual(split_face("🌊"), { face: "🌊", name: "" })
})
