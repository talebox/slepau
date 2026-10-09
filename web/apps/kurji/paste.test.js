/**
 * The library's paste rule (`paste.js`) — the household one
 * (`common/clipboard.js`), refined by what a library is for. One cell per leg:
 * a file and a path list are the ingest a drop takes, words are said, and a
 * paste with nothing in it is nothing at all.
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { NOTICE, read_clipboard } from "../../common/clipboard.js";
import { pasted } from "./paste.js";

/** A `DataTransfer` with the flavours a browser answers for. */
const clipboard = (flavors = {}, files = []) => ({
	files,
	types: Object.keys(flavors),
	getData: (type) => flavors[type] ?? "",
});

const on_paste = (flavors, { files = [], can_read_paths = false } = {}) =>
	pasted({ clip: read_clipboard(clipboard(flavors, files)), can_read_paths });

test("a pasted file is the ingest door's", () => {
	const png = { name: "cat.png", type: "image/png" };
	const call = on_paste({}, { files: [png] });
	assert.equal(call.action, "attach", "same tail as a drop, not a second one");
	assert.deepEqual(call.files, [png]);
});

test("a file manager's copy is read by the shell and lands the same way", () => {
	const call = on_paste({ "text/uri-list": "file:///home/me/a.png\n" }, { can_read_paths: true });
	assert.equal(call.action, "attach");
	assert.deepEqual(call.paths, ["file:///home/me/a.png"]);
});

test("in a browser the same paste is said, once", () => {
	const call = on_paste({ "text/uri-list": "file:///home/me/a.png\n" });
	assert.equal(call.action, "say");
	assert.equal(call.why, "paths_no_shell");
});

test("words have no home in a library, however long they are", () => {
	assert.equal(on_paste({ "text/plain": "hi" }).why, "words_no_home");
	const long = "x".repeat(9000);
	assert.equal(on_paste({ "text/plain": long }).action, "say");
	assert.equal(on_paste({ "text/plain": long }).text, NOTICE.words_no_home);
});

test("a paste with nothing in it is nothing — not even a notice", () => {
	assert.equal(on_paste({}), null);
	assert.equal(on_paste({ "text/plain": "   \n " }), null);
});

/**
 * **Where the window's paste is heard.** A `paste` is dispatched at the
 * *focused* element; with nothing focused in the room that is
 * `document.body`, and an event dispatched there never travels down to a
 * descendant — so a listener on `.main` heard none of the file-manager copies
 * this rule is for. The room has no focusable tile, so its reader hangs on the
 * window, beside the field guard that keeps a field's paste its own. A source
 * scan, the `listing_door.test.js` shape: mounting the whole room is a socket
 * and a store this cell would have to fake.
 */
test("the library's paste is heard on the window, never on the plate", () => {
	const room = readFileSync(new URL("./Room.svelte", import.meta.url), "utf8");
	assert.equal(room.match(/on:paste=/g)?.length, 1, "one subscription, not a second one");
	const at = room.indexOf("on:paste={paste}");
	const win = room.indexOf("<svelte:window");
	const end = room.indexOf("/>", win);
	assert.ok(win >= 0 && at > win && at < end, "the paste is heard where the event lands");
});
