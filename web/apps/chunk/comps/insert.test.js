/**
 * The drop rule, pinned without a browser: `comps/insert.js`'s `insert_body`
 * is what a file becomes in a note. One cell per kind, the budget's own
 * edges, and the two ways it gives up (an empty or unreadable file is the
 * named link, not a crash and not a silent bare id).
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { insert_body, INSERT_BUDGET } from "./insert.js";

/** An uploaded record as `actions.media.post_many` answers it (`common/stores/media.ts`) */
const item = (id, type, kind) => ({
	id,
	meta: { type, ...(kind ? { probe: { kind } } : {}) },
});
const ID = "babab_babab_babab_babab";

test("the budget is the owner's three numbers, in one place", () => {
	assert.deepEqual(INSERT_BUDGET, { lines: 2000, columns: 6, bytes: 200000 });
});

// ── one cell per kind ───────────────────────────────────────────────────────

test("a raster is the picture", () => {
	assert.equal(
		insert_body(item(ID, "image/png")),
		`(image/${ID})`,
	);
});

test("a camera raw is the picture too (the decoder could not open it)", () => {
	assert.equal(insert_body(item(ID, "image/x-canon-cr2", "raw")), `(image/${ID})`);
});

test("an svg is a picture, never inlined markup — by mime and by name", () => {
	// the box's own kind (SourceKind::Vector)
	assert.equal(insert_body(item(ID, "image/svg+xml", "vector")), `(image/${ID})`);
	// …and the mime lying about it: an svg uploaded as text/plain is still a
	// picture, because the name says so (`SourceKind::mime_family`'s warning)
	assert.equal(
		insert_body(item(ID, "text/plain"), {
			name: "icon.svg",
			bytes: 30,
			text: "<svg>not inlined</svg>",
		}),
		`(image/${ID})`,
	);
});

test("a video is the player", () => {
	assert.equal(insert_body(item(ID, "video/mp4")), `(video/${ID})`);
});

test("an audio file is the player — the renderer is the sibling lane's", () => {
	assert.equal(insert_body(item(ID, "audio/mpeg")), `(audio/${ID})`);
});

test("a mermaid file is the graph, fenced", () => {
	const text = "graph TD\nA-->B\n";
	assert.equal(
		insert_body(item(ID, "text/plain"), {
			name: "flow.mmd",
			bytes: text.length,
			text,
		}),
		"```mermaid\ngraph TD\nA-->B\n```",
	);
});

test("a csv is a GFM pipe table", () => {
	const text = "name,age\nAnn,3\n";
	assert.equal(
		insert_body(item(ID, "text/csv"), {
			name: "report.csv",
			bytes: text.length,
			text,
		}),
		"| name | age |\n| --- | --- |\n| Ann | 3 |",
	);
});

test("a tsv is the same table, split on tabs", () => {
	const text = "a\tb\n1\t2\n";
	assert.equal(
		insert_body(item(ID, "text/tab-separated-values"), {
			name: "grid.tsv",
			bytes: text.length,
			text,
		}),
		"| a | b |\n| --- | --- |\n| 1 | 2 |",
	);
});

test("a csv's quoted field keeps its comma, and its pipe is escaped", () => {
	const text = 'name,note\nAnn,"a, b | c"\n';
	assert.equal(
		insert_body(item(ID, "text/csv"), { name: "x.csv", bytes: text.length, text }),
		"| name | note |\n| --- | --- |\n| Ann | a, b \\| c |",
	);
});

test("the name decides a csv even when the mime lies, and vice versa", () => {
	const text = "a,b\n1,2\n";
	// a csv the box called text/plain is still a table (the extension's word)
	assert.equal(
		insert_body(item(ID, "text/plain"), { name: "d.csv", bytes: text.length, text }),
		"| a | b |\n| --- | --- |\n| 1 | 2 |",
	);
	// a .txt the box called text/csv is words, not a table (the name's word)
	assert.equal(
		insert_body(item(ID, "text/csv"), { name: "notes.txt", bytes: text.length, text }),
		"```txt\na,b\n1,2\n```",
	);
});

test("code is a fenced block, its language the extension", () => {
	const text = 'print("hi")\n';
	assert.equal(
		insert_body(item(ID, "text/x-python"), {
			name: "hello.py",
			bytes: text.length,
			text,
		}),
		'```py\nprint("hi")\n```',
	);
});

test("json is a fenced block too, by the application mime", () => {
	const text = '{"a": 1}';
	assert.equal(
		insert_body(item(ID, "application/json"), {
			name: "data.json",
			bytes: text.length,
			text,
		}),
		'```json\n{"a": 1}\n```',
	);
});

test("a pdf is the named link", () => {
	assert.equal(
		insert_body(item(ID, "application/pdf"), { name: "paper.pdf", bytes: 900 }),
		`[paper.pdf](media/${ID})`,
	);
});

test("anything the box cannot name and the note cannot hold is the named link", () => {
	assert.equal(
		insert_body(item(ID, "application/zip"), { name: "box.zip", bytes: 90 }),
		`[box.zip](media/${ID})`,
	);
	// …even with bytes the caller decoded: a zip is not words, whatever
	// `file.text()` made of it
	assert.equal(
		insert_body(item(ID, "application/zip"), {
			name: "box.zip",
			bytes: 90,
			text: "PK\u0003\u0004 not words",
		}),
		`[box.zip](media/${ID})`,
	);
});

test("the link falls back to the id when the record carries no name", () => {
	assert.equal(insert_body(item(ID, "application/pdf")), `[${ID}](media/${ID})`);
});

test("a record with no id is no words at all", () => {
	assert.equal(insert_body({ meta: { type: "image/png" } }), "");
	assert.equal(insert_body(undefined), "");
});

// ── the budget's edges, for the table and the fence ────────────────────────

test("a table fits at the budget's lines and is a file one over", () => {
	const at_budget = Array(INSERT_BUDGET.lines).fill("a,b").join("\n");
	const one_over = Array(INSERT_BUDGET.lines + 1).fill("a,b").join("\n");
	assert.match(
		insert_body(item(ID, "text/csv"), { name: "x.csv", bytes: at_budget.length, text: at_budget }),
		/^\| a \| b \|/,
	);
	assert.equal(
		insert_body(item(ID, "text/csv"), { name: "x.csv", bytes: one_over.length, text: one_over }),
		`[x.csv](media/${ID})`,
	);
});

test("a table fits at 6 columns and is a file at 7", () => {
	const at_6 = "a,b,c,d,e,f\n1,2,3,4,5,6";
	const at_7 = "a,b,c,d,e,f,g\n1,2,3,4,5,6,7";
	assert.match(
		insert_body(item(ID, "text/csv"), { name: "x.csv", bytes: at_6.length, text: at_6 }),
		/^\| a \| b \| c \| d \| e \| f \|/,
	);
	assert.equal(
		insert_body(item(ID, "text/csv"), { name: "x.csv", bytes: at_7.length, text: at_7 }),
		`[x.csv](media/${ID})`,
	);
});

test("a table fits at the budget's bytes and is a file one over", () => {
	const at_budget = `a,${"b".repeat(INSERT_BUDGET.bytes - 2)}`;
	const one_over = `a,${"b".repeat(INSERT_BUDGET.bytes - 1)}`;
	assert.ok(at_budget.length === INSERT_BUDGET.bytes && one_over.length === INSERT_BUDGET.bytes + 1);
	assert.match(
		insert_body(item(ID, "text/csv"), { name: "x.csv", bytes: INSERT_BUDGET.bytes, text: at_budget }),
		/^\| a \| b/,
	);
	assert.equal(
		insert_body(item(ID, "text/csv"), { name: "x.csv", bytes: INSERT_BUDGET.bytes + 1, text: one_over }),
		`[x.csv](media/${ID})`,
	);
});

test("a fence fits at the budget's lines and is a file one over", () => {
	const at_budget = Array(INSERT_BUDGET.lines).fill("x").join("\n");
	const one_over = Array(INSERT_BUDGET.lines + 1).fill("x").join("\n");
	assert.match(
		insert_body(item(ID, "text/plain"), { name: "x.txt", bytes: at_budget.length, text: at_budget }),
		/^```txt\nx/,
	);
	assert.equal(
		insert_body(item(ID, "text/plain"), { name: "x.txt", bytes: one_over.length, text: one_over }),
		`[x.txt](media/${ID})`,
	);
});

test("a fence fits at the budget's bytes and is a file one over", () => {
	const at_budget = "x".repeat(INSERT_BUDGET.bytes);
	const one_over = "x".repeat(INSERT_BUDGET.bytes + 1);
	assert.match(
		insert_body(item(ID, "text/plain"), { name: "x.txt", bytes: INSERT_BUDGET.bytes, text: at_budget }),
		/^```txt\n/,
	);
	assert.equal(
		insert_body(item(ID, "text/plain"), { name: "x.txt", bytes: INSERT_BUDGET.bytes + 1, text: one_over }),
		`[x.txt](media/${ID})`,
	);
});

test("a line is a trailing \\n; the last line without one still counts", () => {
	// the budget's lines each way: with the final newline, and without it
	const with_nl = `${Array(INSERT_BUDGET.lines).fill("x").join("\n")}\n`;
	const without_nl = Array(INSERT_BUDGET.lines).fill("x").join("\n");
	for (const text of [with_nl, without_nl])
		assert.match(
			insert_body(item(ID, "text/plain"), { name: "x.txt", bytes: text.length, text }),
			/^```txt\n/,
			`at the budget's lines fits: ${JSON.stringify(text.slice(-6))}`,
		);
});

test("a mermaid file over budget is the named link, like any inlined kind", () => {
	const text = Array(INSERT_BUDGET.lines + 1).fill("A-->B").join("\n");
	assert.equal(
		insert_body(item(ID, "text/plain"), { name: "big.mmd", bytes: text.length, text }),
		`[big.mmd](media/${ID})`,
	);
});

test("a fence longer than any inside the words, so code about fences survives", () => {
	const text = "```\ninner\n```\n";
	const out = insert_body(item(ID, "text/plain"), {
		name: "x.md",
		bytes: text.length,
		text,
	});
	assert.ok(out.startsWith("````md\n"), out);
	assert.ok(out.endsWith("\n````"), out);
});

// ── the two ways it gives up ───────────────────────────────────────────────

test("an empty file is the named link, never an empty table or fence", () => {
	assert.equal(
		insert_body(item(ID, "text/csv"), { name: "empty.csv", bytes: 0, text: "" }),
		`[empty.csv](media/${ID})`,
	);
	assert.equal(
		insert_body(item(ID, "text/plain"), { name: "empty.txt", bytes: 0, text: "" }),
		`[empty.txt](media/${ID})`,
	);
});

test("an unreadable file is the named link — no text is not no file", () => {
	assert.equal(
		insert_body(item(ID, "text/csv"), { name: "locked.csv", bytes: 12 }),
		`[locked.csv](media/${ID})`,
	);
	assert.equal(
		insert_body(item(ID, "text/plain"), { name: "locked.txt", bytes: 12 }),
		`[locked.txt](media/${ID})`,
	);
});
