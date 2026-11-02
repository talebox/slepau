/**
 * The picker's listing rules, pinned without a browser or a socket:
 * `comps/picker.js` is what the media picker asks the box, what it does with
 * the answer, and what it says when there is nothing to show. One cell per
 * rule — the cursor's own direction, the one answer a listing must refuse,
 * the selection's identity, and the query that is no search.
 *
 * The rules are shared (`comps/picker.js`'s head says why and who asks them),
 * so this file lives beside them, in `common/`, and not in either island's
 * components directory.
 *
 * The shapes are the door's own (`slepau/kurji/src/socket.rs`'s `dispatch`:
 * `{query, data, complete, order}`, the ask echoed back, `cursor` on it when
 * the ask carried one), so a page here is a page there.
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
	PAGE,
	accepts,
	at_end,
	empty_line,
	first_ask,
	land,
	next_ask,
	refused_line,
	select_landed,
	toggle,
	unseen_line,
} from "./picker.js";

/** One page as the door answers it: the ask echoed, the rows under it. */
const page = (query, data, extra = {}) => ({ query, data, complete: true, ...extra });

const row = (id) => ({ id, name: `${id}.png`, meta: { type: "image/png" } });
const A = row("aaa");
const B = row("bbb");
const C = row("ccc");
/** The same record as another page hands it over: equal, never the same
 *  object (`views/{id}/paged` is a read; every answer is a fresh parse). */
const B_again = row("bbb");

// ── the ask ─────────────────────────────────────────────────────────────────

test("a blank field is the plain listing, and words are the box's own search", () => {
	assert.deepEqual(first_ask(""), { limit: PAGE });
	assert.deepEqual(first_ask("  "), { limit: PAGE }, "whitespace is not a question");
	assert.deepEqual(first_ask(" lake "), { search: "lake", limit: PAGE });
});

test("a step carries the question it steps through, and stops at the end", () => {
	assert.deepEqual(next_ask([A, B], false, ""), {
		limit: PAGE,
		cursor: { after: B.id },
	});
	assert.deepEqual(next_ask([A, B], false, "lake"), {
		search: "lake",
		limit: PAGE,
		cursor: { after: B.id },
	});
	// Nothing to step past: the end of a list, and a list that never landed
	assert.equal(next_ask([A, B], true, ""), null, "a finished list has no next page");
	assert.equal(next_ask([], false, ""), null, "an empty list has no cursor");
});

// ── the answer ──────────────────────────────────────────────────────────────

test("an answer is this list's only when it answers the question on screen", () => {
	assert.equal(accepts(page({ limit: PAGE }, [A]), ""), true);
	assert.equal(accepts(page({ search: "lake", limit: PAGE }, [A]), "lake"), true);
	// The chrome's own media search asks this same view's page: an answer to
	// another question must not be spliced into this list…
	assert.equal(accepts(page({ search: "duck", limit: PAGE }, [A]), ""), false);
	assert.equal(accepts(page({ search: "duck", limit: PAGE }, [A]), "lake"), false);
	// …and neither must the listing's own first page land while a search is up
	assert.equal(accepts(page({ limit: PAGE }, [A]), "lake"), false);
	assert.equal(accepts(undefined, ""), false, "nothing has answered yet");
});

test("the first page of a question replaces the list, a step appends to it", () => {
	// the subscription's own ask carries no cursor, and neither does a search
	assert.deepEqual(land([A, B, C], page({ limit: PAGE }, [A, B])), [A, B]);
	assert.deepEqual(land([A, B, C], page({ search: "l", limit: PAGE }, [C])), [C]);
	const step = page({ limit: PAGE, cursor: { after: B.id } }, [C]);
	assert.deepEqual(land([A, B], step), [A, B, C]);
	assert.deepEqual(land([], page({ limit: PAGE }, [])), []);
});

test("a short page is the end, and the limit is the page's own", () => {
	assert.equal(at_end(page({ limit: PAGE }, new Array(PAGE).fill(A))), false);
	assert.equal(at_end(page({ limit: PAGE }, [A])), true);
	// A page that asked a different size is measured by what *it* asked
	assert.equal(at_end(page({ limit: 3 }, [A, B, C])), false);
});

// ── the selection ───────────────────────────────────────────────────────────

test("a tap takes a record in and out by its id, keeping the order tapped", () => {
	assert.deepEqual(toggle([], A), [A]);
	assert.deepEqual(toggle([A], B), [A, B]);
	assert.deepEqual(toggle([A, B], A), [B], "a tap again takes it out");
	// A fresh answer hands over an equal record, not the same object: the
	// selection is by id, or the tile would stay lit and say the opposite.
	assert.deepEqual(toggle([B], B_again), []);
	assert.notEqual(B, B_again);
});

// ── the words ───────────────────────────────────────────────────────────────

test("the door's refusal wins, a search that reached nothing says so", () => {
	assert.equal(empty_line("", ""), "Nothing here yet — upload something.");
	assert.equal(empty_line("lake", ""), "Nothing matches “lake”.");
	assert.equal(empty_line("  ", ""), "Nothing here yet — upload something.");
	assert.equal(
		empty_line("lake", "At most 200 characters of search per ask."),
		"At most 200 characters of search per ask.",
	);
});

// ── an upload is the listing's news ─────────────────────────────────────────

test("a batch's records are selected out of the page that carries them", () => {
	// The page the fresh ask landed is the box's own answer, in the box's own
	// order (newest first). The batch's records in it are the taps the person
	// would have made — after whatever they had already chosen.
	const D = row("ddd");
	const page_after = [D, A, B];
	assert.deepEqual(select_landed([], page_after, [D.id]), [D]);
	assert.deepEqual(select_landed([C], page_after, [A.id, D.id]), [C, D, A]);
	// A record the page did not carry — a view whose question leaves it out, a
	// search that does not match — is **not** selected: Insert may only carry
	// what the person can see.
	assert.deepEqual(select_landed([], page_after, ["zzz"]), []);
	// A record already chosen (the same bytes, deduplicated by the box, or a
	// second tap on a tile) is not chosen twice.
	assert.deepEqual(select_landed([A], page_after, [A.id]), [A]);
	assert.deepEqual(select_landed([], page_after, [A.id, A.id]), [A]);
});

test("a landed record the listing does not carry says why", () => {
	assert.equal(unseen_line([A.id], [A, B], ""), "", "it is right there");
	assert.equal(unseen_line([], [A], ""), "", "nothing landed, nothing to say");
	// Two records, one page: the view's own question kept one out.
	assert.equal(unseen_line([A.id, "zzz"], [A], ""), "1 uploaded isn't in this view.");
	assert.equal(
		unseen_line(["zzz", "yyy"], [A], ""),
		"2 uploaded aren't in this view.",
	);
	// …and while a search is up, the field's words are the reason.
	assert.equal(unseen_line(["zzz"], [A], "lake"), "1 uploaded don't match “lake”.");
});

test("a refused file is said by name and by the door's own reason", () => {
	assert.equal(refused_line([]), "", "the card already says every file landed");
	assert.equal(
		refused_line([{ name: "big.mov", why: "413 Payload Too Large" }]),
		"“big.mov” didn't land — 413 Payload Too Large",
	);
	assert.equal(
		refused_line([{ name: "a.zip", why: "Network error" }, { name: "b.zip" }]),
		"2 files didn't land — Network error",
	);
	assert.equal(
		refused_line([{ why: "Network error" }]),
		"“A file” didn't land — Network error",
		"a drop the browser would not name still says something",
	);
	// **An HTML refusal is one plain line.** nginx's 413 says its sentence in
	// the page's own `<title>`; a grid full of markup is a debug dump, not a
	// person's sentence.
	assert.equal(
		refused_line([
			{
				name: "huge.bin",
				why:
					'413 <html>\r\n<head><title>413 Request Entity Too Large</title></head>\r\n' +
					'<body>\r\n<center><h1>413 Request Entity Too Large</h1></center>\r\n</body>\r\n</html>\r\n',
			},
		]),
		"“huge.bin” didn't land — 413 Request Entity Too Large",
	);
	// …and a sentence with no title is its first line, tags stripped.
	assert.equal(
		refused_line([{ name: "x", why: "502 Bad Gateway\nproxy says no" }]),
		"“x” didn't land — 502 Bad Gateway",
	);
});

// ── the two surfaces ask the same door (their source, read as text) ────────
//
// The rules above are pure and tested as rules; **who calls them and with
// what** is the components' half, and these files reach for Svelte, a socket
// and the DOM, so plain `node --test` reads them instead of importing them
// (`apps/kurji/listing_door.test.js`'s shape). The bug these pin: the picker's
// Upload opened the composer's own file input, whose files became attachments
// on the draft at once — the library never heard of them, the listing never
// changed, and the person had nothing to pick.

const source = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const TAVLA_PICKER = source("../../apps/tavla/MediaPicker.svelte");
const TAVLA_COMPOSER = source("../../apps/tavla/Composer.svelte");
const CHUNK_PICKER = source("../../apps/chunk/comps/MediaPicker.svelte");
const CHUNK_EDIT = source("../../apps/chunk/pages/Edit.svelte");

test("tavla's picker uploads through the one batch door, never to the draft", () => {
	assert.match(TAVLA_PICKER, /import media from "@stores\/media"/);
	assert.match(TAVLA_PICKER, /media\.post_many\(files/, "one batch, one card");
	assert.match(TAVLA_PICKER, /uploaded_ids\(records\)/, "the records that landed");
	assert.match(TAVLA_PICKER, /if \(pending\.length\) ask\(true\)/, "the ping's own re-ask");
	// …and that re-ask is the subscription's own question — the first page of
	// the field's words, no cursor — so the order stays the box's.
	assert.match(TAVLA_PICKER, /reset \? first_ask\(query\) : next_ask\(items, done, query\)/);
	assert.match(TAVLA_PICKER, /selected = select_landed\(selected, items, pending\)/);
	assert.match(TAVLA_PICKER, /refused_line\(failed\)/, "a refused file is not swallowed");
	// The old road is gone whole: no prop handed in for the composer to open
	// its input, and no attachment call anywhere in the picker.
	assert.doesNotMatch(TAVLA_PICKER, /on_pick_files/);
	assert.doesNotMatch(TAVLA_PICKER, /attach_records\(/);
});

test("tavla's composer keeps the attach door and hands nothing to the picker", () => {
	assert.doesNotMatch(TAVLA_COMPOSER, /on_pick_files/, "the draft-attach prop is gone");
	assert.doesNotMatch(TAVLA_COMPOSER, /<input type="file"/, "the composer has no file input");
	// The draft's own door is still the paste/drop one, and Insert is still the
	// only way a picked record becomes an attachment.
	assert.match(TAVLA_COMPOSER, /attach\(list\)/);
	assert.match(TAVLA_COMPOSER, /if \(records\?\.length\) attach_records\(records\)/);
});

test("chunk's picker behaves the same way: upload, land, pick", () => {
	assert.match(CHUNK_PICKER, /import media from "@stores\/media"/);
	assert.match(CHUNK_PICKER, /media\.post_many\(files/);
	assert.match(CHUNK_PICKER, /uploaded_ids\(records\)/);
	assert.match(CHUNK_PICKER, /if \(pending\.length\) ask\(true\)/);
	assert.match(CHUNK_PICKER, /reset \? first_ask\(query\) : next_ask\(items, done, query\)/);
	assert.match(CHUNK_PICKER, /selected = select_landed\(selected, items, pending\)/);
	assert.match(CHUNK_PICKER, /refused_line\(failed\)/);
	// The editor no longer owns the picker's upload, and no upload anywhere
	// types a record into the note before the person inserts it.
	assert.doesNotMatch(CHUNK_PICKER, /on_upload/);
	assert.doesNotMatch(CHUNK_PICKER, /add_media_from_files\(|editor_typeout\(/);
	assert.doesNotMatch(CHUNK_EDIT, /on_upload=/);
	// Insert is still the one road from a tile into the note.
	assert.match(CHUNK_PICKER, /on:click=\{\(\) => on_insert\?\.\(selected\)\}/);
	assert.match(CHUNK_EDIT, /add_media_from_selected\(items\)/);
});
