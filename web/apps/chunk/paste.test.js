/**
 * **The note's paste guard**, held without a browser: `Edit.svelte::paste`
 * asks the household rule (`common/clipboard.js`) with chunk's own budget and
 * hands the answer to the door that file already had. This file pins the two
 * halves that used to drift — the budget is the household's base, and a long
 * **text** paste ends as the named link exactly as an over-budget file does
 * (`comps/insert.js::insert_body`), instead of 3000 raw lines in the note.
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import { GUARD, decide, read_clipboard, refine } from "../../common/clipboard.js";
import { INSERT_BUDGET, insert_body } from "./comps/insert.js";

const ID = "babab_babab_babab_babab";

/** A `DataTransfer` with the flavours a browser answers for. */
const clipboard = (flavors = {}, files = []) => ({
	files,
	types: Object.keys(flavors),
	getData: (type) => flavors[type] ?? "",
});

/** The editor's own decision — the same call `Edit.svelte::paste` makes. */
const on_paste = (flavors, { files = [], can_read_paths = false } = {}) =>
	decide({
		clip: read_clipboard(clipboard(flavors, files)),
		budget: INSERT_BUDGET,
		can_read_paths,
	});

/** What `Edit.svelte::file_facts` hands `insert_body`: the words only when a
 *  file is small enough to be inlined at all, the record as the door answers
 *  it otherwise (`common/stores/media.ts::post_many`). */
const as_facts = (file, record = {}) => {
	const facts = { name: file.name, bytes: file.size };
	if (facts.bytes <= INSERT_BUDGET.bytes) facts.text = file.text;
	return insert_body({ id: ID, meta: { type: file.type } , ...record }, facts);
};

test("chunk's budget is the household's base, not a second copy of it", () => {
	assert.deepEqual(INSERT_BUDGET, GUARD);
	assert.deepEqual(INSERT_BUDGET, refine());
});

// ── the legs the note's door takes ─────────────────────────────────────────

test("a pasted picture is the upload door's", () => {
	const png = { name: "cat.png", type: "image/png" };
	const call = on_paste({}, { files: [png] });
	assert.equal(call.action, "attach");
	assert.deepEqual(call.files, [png]);
});

test("a file manager's copy is a path list the shell reads", () => {
	const call = on_paste({ "text/uri-list": "file:///home/me/a.png\n" }, { can_read_paths: true });
	assert.equal(call.action, "attach");
	assert.deepEqual(call.paths, ["file:///home/me/a.png"]);
});

test("the same copy in a browser is said, never silently dropped", () => {
	const call = on_paste({ "text/uri-list": "file:///home/me/a.png\n" });
	assert.equal(call.action, "say");
	assert.equal(call.why, "paths_no_shell");
});

test("a small pasted table stays words", () => {
	const table = "a,b\n1,2\n3,4\n";
	assert.deepEqual(on_paste({ "text/plain": table }), { action: "words", text: table });
});

// ── the hole this closes ───────────────────────────────────────────────────

test("a 3000-line paste is not 3000 lines in the note", () => {
	const long = Array.from({ length: 3000 }, (_, i) => `row ${i},value`).join("\n");
	const call = on_paste({ "text/plain": long });
	assert.equal(call.action, "insert", "over budget it is a file, not words");
	assert.equal(call.text, long, "the words are the record's");
	assert.equal(call.file.name, "pasted.txt");
	// …and the record's own rendering is the named link: the words are not
	// read back (over budget, `file_facts` never decodes them)
	assert.equal(as_facts(call.file), `[pasted.txt](media/${ID})`);
});

test("the guard's own edge: the budget's lines fit, one more does not", () => {
	const fits = Array.from({ length: INSERT_BUDGET.lines }, () => "x").join("\n");
	const over = Array.from({ length: INSERT_BUDGET.lines + 1 }, () => "x").join("\n");
	assert.equal(on_paste({ "text/plain": fits }).action, "words");
	assert.equal(on_paste({ "text/plain": over }).action, "insert");
});

test("the budget's bytes fit, one more does not", () => {
	assert.equal(on_paste({ "text/plain": "x".repeat(INSERT_BUDGET.bytes) }).action, "words");
	assert.equal(
		on_paste({ "text/plain": "x".repeat(INSERT_BUDGET.bytes + 1) }).action,
		"insert",
	);
});

test("a paste with nothing in it is nothing, not a notice", () => {
	assert.equal(on_paste({}), null);
});
