import test from "node:test"
import assert from "node:assert/strict"
import { known_words, tell_body, tell_hint, is_structured } from "./tell.js"

/** Mark words, the shape `snapshot.js` folds `/lanli/marks` into. */
const marks = (pairs) =>
	new Map(pairs.map(([kind, word]) => [`${kind}:${word}`, { kind, word, marks: new Map() }]))

const WORDS = { label: ["wedding"], person: ["Rosa"], event: ["trip"] }

test("a sentence naming a known person is structured, and the raw words stay", () => {
	const body = tell_body("Rosa is in this one", WORDS)
	assert.deepEqual(body, { text: "Rosa is in this one", person: "Rosa" })
	// The wire's own rule: a field rides when it names something, never as
	// a null (`slepau/kurji/src/db/views.rs`, `correct_body`)
	assert.deepEqual(Object.keys(body), ["text", "person"])
	assert.equal(is_structured(body), true)
})

test("a word the box has never known stays a note", () => {
	assert.deepEqual(tell_body("Grandpa Joe is in this one", WORDS), {
		text: "Grandpa Joe is in this one",
	})
	// …and with no vocabulary at all — a box whose snapshot hasn't landed
	assert.deepEqual(tell_body("Rosa is in this one"), { text: "Rosa is in this one" })
	assert.equal(is_structured(tell_body("Rosa is in this one", WORDS)), true)
	assert.equal(is_structured(tell_body("Rosa is in this one")), false)
})

test("the box's own spelling lands, not the one that was typed", () => {
	assert.equal(tell_body("rosa again", WORDS).person, "Rosa")
	assert.equal(tell_body("ROSA AND THE LAKE", WORDS).person, "Rosa")
})

test("a longer word that merely contains a known one says nothing", () => {
	for (const text of ["Rosario is in this one", "Rosa-Maria is in this one", "we rosaed the yard"])
		assert.deepEqual(tell_body(text, WORDS), { text }, text)
	// …but a possessive is still the name (`'` is a boundary, `-` isn't)
	assert.equal(tell_body("Rosa's car is in this one", WORDS).person, "Rosa")
})

test("two known words of one kind say nothing, while the other kinds still ride", () => {
	assert.deepEqual(tell_body("Rosa and Ana at the lake", { person: ["Rosa", "Ana"], label: ["lake"] }), {
		text: "Rosa and Ana at the lake",
		label: "lake",
	})
	// A name the box doesn't know never blocks the one it does — the mark
	// is true of the sentence, and the rest of it rides as text
	assert.deepEqual(tell_body("Rosa and Ana at the lake", { person: ["Rosa"], label: ["lake"] }), {
		text: "Rosa and Ana at the lake",
		label: "lake",
		person: "Rosa",
	})
})

test("the longest name the words hold wins when one contains the other", () => {
	const words = { person: ["Rosa", "Rosa Maria"] }
	assert.equal(tell_body("Rosa Maria is in this one", words).person, "Rosa Maria")
	assert.equal(tell_body("Rosa is in this one", words).person, "Rosa")
})

test("a negated word is not a name", () => {
	for (const text of [
		"Rosa isn't in this one",
		"this is not Rosa",
		"no Rosa here",
		// A tag question reads as a negation too: the guard errs toward a
		// note, never toward a mark nobody made
		"Rosa was here, wasn't she?",
	])
		assert.deepEqual(tell_body(text, WORDS), { text }, text)
	assert.equal(tell_body("Rosa is in this one", WORDS).person, "Rosa")
})

test("a word the box knows under two kinds says nothing", () => {
	const both = { label: ["lake"], event: ["lake"] }
	assert.deepEqual(tell_body("at the lake", both), { text: "at the lake" })
	assert.equal(is_structured(tell_body("at the lake", both)), false)
})

test("every kind the sentence names rides together", () => {
	assert.deepEqual(tell_body("Rosa at the wedding", WORDS), {
		text: "Rosa at the wedding",
		label: "wedding",
		person: "Rosa",
	})
})

test("known_words folds the snapshot's marks by kind", () => {
	assert.deepEqual(
		known_words(marks([["label", "wedding"], ["person", "Rosa"], ["event", "trip"], ["shelf", "keep"]])),
		{ label: ["wedding"], person: ["Rosa"], event: ["trip"] }
	)
	assert.deepEqual(known_words(), { label: [], person: [], event: [] })
})

test("the hint names the door the body chose, and never disagrees with it", () => {
	assert.equal(tell_hint("Rosa is in this one", WORDS), "Files as person “Rosa” — every room will find it.")
	assert.equal(
		tell_hint("Rosario is in this one", WORDS),
		"A note — search will find it; a person, label or event filter won't."
	)
	assert.equal(tell_hint("", WORDS), "")
	// The two functions read one rule: whichever way `tell_body` decides,
	// the sentence under the input says the same
	for (const text of ["Rosa is in this one", "Rosa isn't in this one", "at the lake", "Grandpa Joe"])
		assert.equal(tell_hint(text, WORDS).startsWith("A note"), !is_structured(tell_body(text, WORDS)), text)
})
