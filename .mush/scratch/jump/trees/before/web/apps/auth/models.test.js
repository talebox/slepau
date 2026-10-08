/**
 * The models table, read (docs/auth_super.md, §10).
 *
 * The rows below are the wire contract's — one household model that thinks
 * and draws, one that only embeds — trimmed to what a test can hold in its
 * head. Nothing here knows a knob by name: the catalogue says what the rows
 * are, a binding says which cap it needs, and the box's vocabulary says what
 * that means in words.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import {
	cap_said,
	options_for,
	row_labels,
	rows_in_flight,
	unique_names,
	wire_rows,
} from "./models.js";

const CAPS = [
	{ name: "text>text", sentence: "read and answer words" },
	{ name: "text>embedding", sentence: "turn words into numbers" },
	{ name: "text>image", sentence: "draw pictures" },
];
const ROWS = [
	{
		name: "household-big",
		url: "http://tarak:8079",
		caps: ["text>text", "text>image"],
		key_set: true,
	},
	{
		name: "embedder",
		url: "http://tarak:8080",
		caps: ["text>embedding"],
		key_set: false,
	},
];
const CATALOGUE = { name: "models.catalogue", kind: "catalogue", value: ROWS };
const THINKING = {
	name: "models.thinking",
	kind: "binding",
	cap: "text>text",
	value: "household-big",
};
const DRAW = { name: "models.draw", kind: "binding", cap: "text>image", value: "" };

test("the page's rows win over the door's — even when they are empty", () => {
	const edited = [{ name: "fresh", url: "", caps: [] }];
	assert.deepEqual(rows_in_flight(CATALOGUE, edited), edited);
	// The keeper took every row off: an empty list is an answer, not an
	// absence — the door's rows must not quietly come back.
	assert.deepEqual(rows_in_flight(CATALOGUE, []), []);
	// Untouched: what the door answered.
	assert.deepEqual(rows_in_flight(CATALOGUE, undefined), ROWS);
	// …and a box whose door never sent a catalogue has no rows at all.
	assert.deepEqual(rows_in_flight(undefined, undefined), []);
});

test("a cap is said with an arrow: what goes in, then what comes out", () => {
	// The box spells the vocabulary `input>output`; the page says the same
	// thing in the one character a person reads as *becomes*.
	assert.equal(cap_said("text>text"), "text->text");
	assert.equal(cap_said("image>text"), "image->text");
	assert.equal(cap_said("audio>text"), "audio->text");
	// A binding that names no cap has nothing to say — not `undefined->`.
	assert.equal(cap_said(undefined), "");
});

test("a row's chips are the box's vocabulary, in the box's order", () => {
	assert.deepEqual(row_labels(ROWS[0], CAPS), [
		{ name: "text>text", said: "text->text", sentence: "read and answer words", on: true },
		{
			name: "text>embedding",
			said: "text->embedding",
			sentence: "turn words into numbers",
			on: false,
		},
		{ name: "text>image", said: "text->image", sentence: "draw pictures", on: true },
	]);
	// A row with no caps says so the same way: every chip off, none missing.
	assert.deepEqual(
		row_labels({ name: "blank", caps: [] }, CAPS).map((c) => c.on),
		[false, false, false]
	);
});

test("a binding sees the rows as they stand, and who can do its job", () => {
	assert.deepEqual(options_for(THINKING, ROWS, CAPS), [
		{ name: "household-big", can: true, said: "text->text", sentence: "read and answer words" },
		{ name: "embedder", can: false, said: "text->text", sentence: "read and answer words" },
	]);
	// The cap is the *binding's*, so a blocked row can say which job it can't
	// do, in the chips' own spelling: `embedder — no text->image`.
	assert.deepEqual(options_for(DRAW, ROWS, CAPS), [
		{ name: "household-big", can: true, said: "text->image", sentence: "draw pictures" },
		{ name: "embedder", can: false, said: "text->image", sentence: "draw pictures" },
	]);
	// A row somebody just added, before Save, is already pickable.
	assert.deepEqual(
		options_for(DRAW, [{ name: "fresh", url: "", caps: ["text>image"] }], CAPS),
		[{ name: "fresh", can: true, said: "text->image", sentence: "draw pictures" }]
	);
	// A cap the box's vocabulary doesn't carry has no words to explain it, but
	// the page can still name it — the binding said which one it needs.
	assert.deepEqual(
		options_for({ cap: "audio>text" }, [{ name: "x", caps: [] }], CAPS),
		[{ name: "x", can: false, said: "audio->text", sentence: "" }]
	);
});

test("two rows wearing one name draw one option, not a crash", () => {
	// A binding picks a row by name; Svelte's keyed each refuses duplicate
	// keys outright, so an unnamed row typed twice must not take the page down.
	const rows = [
		{ name: "same", url: "http://a", caps: [] },
		{ name: "same", url: "http://b", caps: ["text>image"] },
		{ name: "", url: "http://c", caps: [] },
		{ name: "", url: "http://d", caps: [] },
	];
	assert.deepEqual(
		unique_names(rows).map((r) => r.url),
		["http://a", "http://c"]
	);
	assert.deepEqual(unique_names([]), []);
});

test("write-only means an untouched row sends no key, and Clear it sends none", () => {
	const rows = [
		{ name: "untouched", url: "http://a", caps: ["text>text"], key_set: true },
		{
			name: "typed",
			url: "http://b",
			caps: ["text>text"],
			key: "sk-new",
			key_set: false,
		},
		{ name: "cleared", url: "http://c", caps: [], key: "", key_set: true },
	];
	const before = structuredClone(rows);
	assert.deepEqual(wire_rows(rows), [
		// `key_set` is the door's answer to the page, never a value the page
		// sends back — the box keeps the key this row never mentioned.
		{ name: "untouched", url: "http://a", caps: ["text>text"] },
		{ name: "typed", url: "http://b", caps: ["text>text"], key: "sk-new" },
		{ name: "cleared", url: "http://c", caps: [], key: "" },
	]);
	// The wire's rows are its own, never the page's objects half-rewritten.
	assert.deepEqual(rows, before);
});
