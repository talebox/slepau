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
import {
	PAGE,
	accepts,
	at_end,
	empty_line,
	first_ask,
	land,
	next_ask,
	toggle,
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
