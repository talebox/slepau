/**
 * **A page opens at its top.** chunk's one scroller is `Index.svelte`'s
 * `.main` (`position: absolute; inset: 0; overflow: auto`) and nothing reset it
 * across a route change — measured, before the fix: entering `/trash` from a
 * well scrolled to 800 landed at 736 with the page's `<h2>` 716px above the
 * viewport, and leaving `/trash` at 400 opened the next page at 400.
 *
 * The rule is `route.js`'s, and the history and the box are both parameters, so
 * a fake of each drives it here — the only way a scroll offset gets checked
 * without a browser (the same shape as `apps/tavla/autoscroll.test.js`).
 *
 * What no fake can reach is the *wiring*: that the box handed over is the one
 * `.main`, and that the drawer closes on the same URL. Those two are pinned as
 * source below — a pin, not a behaviour, and it says so.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { owes_reset, watch_scroller } from "./route.js";

/**
 * As much of `routing/history.js` as this rule asks of one: a location, its
 * listeners, and a `go` that moves the URL the way `navigate` does — the
 * listeners hear the new location once it has moved, in registration order.
 */
function fake_history(path = "/well/") {
	const listeners = [];
	const history = {
		location: { pathname: path },
		listen: (fn) => {
			listeners.push(fn);
			return () => listeners.splice(listeners.indexOf(fn), 1);
		},
		go: (next) => {
			// A real location's pathname carries no query and no hash.
			history.location = { pathname: next.split(/[?#]/)[0] };
			for (const fn of [...listeners]) fn({ location: history.location });
		},
	};
	return history;
}

/** The box, with only the one property the reset writes. */
const fake_box = (scrollTop = 0) => ({ scrollTop });

test("a page opens at its top, not where the last one was left", () => {
	const history = fake_history("/well/");
	const box = fake_box();
	watch_scroller(history, () => box);

	box.scrollTop = 800; // read down the well
	history.go("/trash");
	assert.equal(box.scrollTop, 0, "the trash did not open at 736");

	box.scrollTop = 400; // read down the trash
	history.go("/notes");
	assert.equal(box.scrollTop, 0, "leaving at 400 left the next page at 400");
});

test("only a new path owes a reset", () => {
	assert.equal(owes_reset({ pathname: "/trash" }, { pathname: "/notes" }), true);
	assert.equal(
		owes_reset({ pathname: "/notes" }, { pathname: "/notes" }),
		false,
	);

	const history = fake_history("/notes");
	const box = fake_box(300);
	watch_scroller(history, () => box);

	history.go("/notes?page=2");
	assert.equal(box.scrollTop, 300, "a query on the same path is the same page");
	history.go("/notes#later");
	assert.equal(box.scrollTop, 300, "…and so is a hash");
	history.go("/notes");
	assert.equal(box.scrollTop, 300, "…and so is the row for the page you are on");
	history.go("/trash");
	assert.equal(box.scrollTop, 0, "a new path is not");
});

test("the box is asked for at each move, not captured before it exists", () => {
	// `.main` is inside the gate's slot: it is still `undefined` at the island's
	// `onMount`, and capturing it there threw inside `navigate` on the first move
	// (measured in the harness, 2026-10-06: every route change threw a TypeError
	// and no page opened).
	const history = fake_history("/well/");
	let box;
	watch_scroller(history, () => box);
	history.go("/trash");
	assert.equal(box, undefined, "before the gate answers there is no box");
	box = fake_box(400);
	history.go("/notes");
	assert.equal(box.scrollTop, 0, "the box that arrived late is reset too");
});

test("the unlistener is the island's", () => {
	const history = fake_history("/well/");
	const box = fake_box(42);
	const stop = watch_scroller(history, () => box);
	stop();
	history.go("/trash");
	assert.equal(box.scrollTop, 42, "a destroyed island resets nothing");
});

test("the box is `.main`, and the drawer closes on the same URL", () => {
	const index = readFileSync(new URL("./Index.svelte", import.meta.url), "utf8");
	assert.match(
		index,
		/<div class="main" bind:this=\{main\}>/,
		"the island's one scroller is the element handed over",
	);
	assert.match(
		index,
		/onMount\(\(\) => watch_scroller\(globalHistory, \(\) => main\)\)/,
		"…and the URL is what moves it, with the box asked for at the move",
	);

	const drawer = readFileSync(
		new URL("./comps/Drawer.svelte", import.meta.url),
		"utf8",
	);
	assert.match(
		drawer,
		/<Drawer bind:open>/,
		"the common drawer's state is bound",
	);
	assert.match(
		drawer,
		/onDestroy\(globalHistory\.listen\(\(\) => \(open = false\)\)\)/,
		"a move closes the panel, whatever the path did",
	);
});
