/**
 * **The identity card's second door, and the one it gave up.**
 *
 * The owner's ask: *replace the sign out button in the identity by a search
 * button, and remove the search from the machine pose since identity will have
 * it now.* Three things follow, and none of them is a layout question:
 *
 *   the door works        the card's magnifier opens the chrome's search, and
 *                         it is the same flag Ctrl-K writes — one store, not a
 *                         local the card could never reach (`Shell.svelte`)
 *   …or it is absent      only the shell mounts the overlay, so the card
 *                         behind an app's own door draws no button at all: a
 *                         control that cannot open anything is worse than none
 *   …and the key survives the card was the one place every island wore a way
 *                         out; the drawer that carries the card behind a door
 *                         keeps a key of its own, so no island is a session
 *                         you cannot leave
 *
 * Source guards, like `apps/talebox/shell.test.js`: web's `node --test` has no
 * DOM lane, so these read the files that own the rules and the store they
 * write.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { get } from "svelte/store";
import { strip_comments } from "../../lint_islands.js";
import { search$, open_search } from "../stores/chrome.js";

const here = new URL("./", import.meta.url);
const code = (rel) => strip_comments(readFileSync(new URL(rel, here), "utf8"));

const identity = code("Identity.svelte");
const drawer = code("Drawer.svelte");

/** every `.svelte` file under a tree, as `relative path → source` */
function svelte_files(at, prefix = "") {
	return readdirSync(at, { withFileTypes: true }).flatMap((e) => {
		if (e.isDirectory()) return svelte_files(new URL(`${e.name}/`, at), `${prefix}${e.name}/`);
		if (!e.name.endsWith(".svelte")) return [];
		return [[`${prefix}${e.name}`, readFileSync(new URL(e.name, at), "utf8")]];
	});
}

test("the card's magnifier opens the chrome's search", () => {
	search$.set(false);
	open_search();
	assert.equal(get(search$), true, "the door the card presses is the overlay's own flag");
	search$.set(false);

	assert.match(
		identity,
		/<button\b[^>]*on:click=\{open_search\}/,
		"the card's second act is the search"
	);
	assert.match(identity, /aria-label="Search"/, "…and it says what it is");
	// The same `.act` geometry as Settings: one row of two doors, not a
	// differently-shaped control wedged in beside a gear.
	assert.match(identity, /class="act"[\s\S]{0,120}on:click=\{open_search\}/);
	// A <button>, never an <a>: there is no page to go to.
	assert.ok(!/<a\b[^>]*open_search/.test(identity), "the search is not an anchor");
});

test("with no search to open, the button is absent — never dead", () => {
	// The overlay is the shell's and nobody else's. That is the whole reason
	// the card can be honest about it: one mount, one `IN_SHELL`.
	const mounts = [
		...svelte_files(new URL("../", here), "common/"),
		...svelte_files(new URL("../../apps/", here), "apps/"),
	].filter(([, src]) => /import\s+\w+\s+from\s+"[^"]*Search\.svelte"/.test(src));
	assert.deepEqual(
		mounts.map(([p]) => p),
		["apps/talebox/Shell.svelte"],
		"only the shell mounts the search overlay"
	);

	// …so the card's search act lives inside the shell guard, and the guard is
	// the one the drawer already uses for its own chrome (`IN_SHELL`).
	assert.match(
		identity,
		/\{#if IN_SHELL\}(?:(?!\{\/if\})[\s\S])*?aria-label="Search"(?:(?!\{\/if\})[\s\S])*?\{\/if\}/,
		"the search act is drawn only where the overlay is"
	);
});

test("the card carries no key — and the drawer that stands for it does", () => {
	assert.ok(!/logout/.test(identity), "sign out left the identity card");

	// Behind an app's own door the drawer is the only chrome there is, so it is
	// where the key has to be — one tap, in the panel, and only for a session
	// that exists. Inside the shell the door is the account page, reached
	// through the card's own Settings (`apps/auth/Account.svelte`).
	assert.match(drawer, /<button\b[^>]*on:click=\{logout\}>Sign out<\/button>/, "the drawer signs out");
	assert.match(drawer, /\{#if signed_in\}/, "…only when there is a session to end");
	assert.match(
		drawer,
		/if \(!IN_SHELL\)[\s\S]*signed_in/,
		"…and only behind a door, where the card's Settings is the way out instead"
	);
	assert.match(drawer, /import Identity from "\.\/Identity\.svelte"/, "the card is still the drawer's");
});
