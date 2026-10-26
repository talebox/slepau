/**
 * The expansion's cell (`@utils/expand`): one name on each side of the swap,
 * the order the transition demands (old name off before the update, new name
 * on after it), and the plain move where the browser has no view transition.
 *
 * No DOM: the test stands in a `document` whose `startViewTransition` runs the
 * callback the way the browser does — old snapshot first, then the callback,
 * then the new snapshot — which is exactly the ordering the module has to get
 * right.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

import { NAME, armed, can, clear, mark, run } from "./expand.js";

const el = () => ({ style: { viewTransitionName: "" } });

/** Put a document in place, run the cell, then take it away. */
async function with_document(document, body) {
	const had = "document" in globalThis;
	const before = globalThis.document;
	globalThis.document = document;
	try {
		return await body();
	} finally {
		if (had) globalThis.document = before;
		else delete globalThis.document;
	}
}

test("one name, one element per side: a second mark takes the first off", () => {
	clear();
	const a = el();
	const b = el();
	mark(a);
	assert.equal(a.style.viewTransitionName, NAME);
	mark(b);
	assert.equal(a.style.viewTransitionName, "", "the last marked element loses the name");
	assert.equal(b.style.viewTransitionName, NAME);
	clear();
	assert.equal(b.style.viewTransitionName, "");
	assert.equal(armed(), false, "nothing marked, nothing armed");
});

test("without startViewTransition it is today's move, and the name never leaks", async () => {
	clear();
	assert.equal(can(), false, "node has no document.startViewTransition");
	const clicked = el();
	mark(clicked);
	assert.equal(armed(), false, "no transition to arm");
	let ran = 0;
	await run(() => {
		ran++;
	});
	assert.equal(ran, 1, "the update ran exactly once");
	assert.equal(clicked.style.viewTransitionName, "", "and the mark was cleared");
});

test("a transition takes the old name off before the update and names the stage after", async () => {
	clear();
	const clicked = el();
	const stage = el();
	stage.setAttribute = () => {};
	let seen_at_update = null;
	let updated = 0;
	let finish;
	const finished = new Promise((r) => (finish = r));
	await with_document(
		{
			startViewTransition(callback) {
				const done = callback();
				return { updateCallbackDone: done, finished };
			},
			querySelector: (sel) => (sel === "[data-vt-stage]" ? stage : null),
		},
		async () => {
			mark(clicked);
			assert.equal(armed(), true, "a marked element plus the API is armed");
			await run(() => {
				updated++;
				seen_at_update = clicked.style.viewTransitionName;
			});
		},
	);
	assert.equal(updated, 1);
	assert.equal(
		seen_at_update,
		"",
		"the old element must not still wear the name while the new snapshot is taken",
	);
	assert.equal(stage.style.viewTransitionName, NAME, "the incoming stage takes the name");
	// `finished` is the animation's end, and only then does the stage let go.
	finish();
	await finished;
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(stage.style.viewTransitionName, "", "and the stage lets it go after");
});
