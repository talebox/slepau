/**
 * **The page's own history, pinned where nothing can be driven** — the owner,
 * 2026-12-03: *Browser Back doesn't go up a level at all. … When I come back to
 * Artists the scroll position is where I left it at the top, not where I was.
 * And the only way up is that tiny chip in the corner.*
 *
 * `drill.js`'s decisions are cells in `drill.test.js` (what a place is, whose
 * an entry is, whether a press moves, where the chip goes). What is left is the
 * **wire** — the browser calls, their order, and the markup's one hook — and
 * that can only be read as source (`apps/rilti/screens.test.js`'s model, and
 * `apps/talebox/screens.test.js`'s before it). Each cell names the bug it was
 * built red against: before this slice there was no `pushState`, no `popstate`,
 * no scroll offset anywhere in the app, and the chip was missing wherever the
 * condition at `Index.svelte`'s header did not reach.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { compile } from "svelte/compiler";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const INDEX = read("./Index.svelte");

const has = (shown) => assert.ok(INDEX.includes(shown), `lost ${shown}`);
const has_all = (list) => list.forEach(has);
const hasnt = (re, why) => assert.doesNotMatch(INDEX, re, why);

test("every press that moves the place writes one entry, and only a move writes one", () => {
	// **the one road into history** (`go`): the snapshot the pure module builds,
	// the press-moves question the pure module answers, and a push only when the
	// answer is yes — a tab press from the tab you are on must not stack an
	// entry (a re-press of the same album neither).
	has_all([
		"const to = snapshot_of(next_place, next_list, next_query);",
		"const moved = press_moves(here(), to);",
		"if (moved) save_now();",
		"if (moved) push(to);",
		"history.pushState(state_for(to, Math.max(0, scroller?.scrollTop ?? 0)), \"\", location.href);",
		"history.replaceState(state_for(to, at), \"\", location.href);",
	]);
	// **every level press takes that road** — the tab's root, an artist, an
	// album, a found record, a list's page, the chip, the kind switch, and the
	// ＋ that stands in the Playlists tab
	has_all([
		"go(to_tab(place, name), null, \"\")",
		"go(into_artist(place, entry))",
		"go(open_album(place, album))",
		"go(open_album({ ...place, tab: \"artists\" }, album))",
		"go({ ...place, tab: \"playlists\" }, list.id, \"\")",
		"go(into_kind(place, one.kind))",
		"go(next.place, next.list, \"\")",
	]);
	// …and none of the handlers assigns `place` behind `go`'s back any more
	hasnt(/\n\t\tplace = (?!standing\.place)/, "a press that bypasses the entry");
});

test("Back and Forward adopt an entry; a pop that is not ours changes nothing", () => {
	// **the shell's launcher owns its own pops** (`apps/talebox/Shell.svelte`'s
	// `on_pop` reads `overlay`, never ours): a pop is adopted only when
	// `drill.js::mine_of` finds this page's key, so a launcher closing cannot
	// move the drill, and this page's Back cannot close the launcher.
	has_all([
		"<svelte:window on:popstate={on_pop} />",
		"function on_pop() {",
		"const snapshot = mine_of(state_now());",
		"if (!snapshot) return;",
		"adopt(snapshot);",
	]);
	// **adopted, never pushed again** — or Back could not finish moving
	const adopt = /function adopt\(snapshot\) \{([\s\S]*?)\n\t\}/.exec(INDEX);
	assert.ok(adopt, "the adopt is a function of its own");
	assert.doesNotMatch(adopt[1], /pushState|push\(/, "a pop pushes nothing");
	assert.match(adopt[1], /want_scroll = offset_of\(snapshot\)/, "the offset comes with the place");
	// **a reload adopts the entry it was mounted into** rather than `at_rest()`:
	// the same page, the same place (`history.state` is the only storage)
	has_all([
		"function start_from_history() {",
		"const starting = mine_of(state_now());",
		"if (!starting) return write(here(), 0);",
		"standing_of(starting)",
		"start_from_history();",
	]);
	const start = /function start_from_history\(\) \{([\s\S]*?)\n\t\}/.exec(INDEX);
	assert.ok(start, "the mount's adoption is a function of its own");
	assert.doesNotMatch(start[1], /want_scroll/, "a mount restores no offset — the reload starts at the top");
	// the entry's offset is not the place's: two presses of one place are one
	// place whatever the scroll (`drill.test.js` cells it; this is the wire)
	has("offset_of(entry) === at");
});

test("scroll lives in the island's own scroller, comes back after the draw, and is clamped", () => {
	// **the thing that scrolls is `.scroll`**, never the window: `#island` clips
	// (`apps/talebox/shell.scss`), so `scrollY` is always 0 here and a restore
	// written there would be a no-op that looked like a fix.
	has_all([
		'<div class="scroll" bind:this={scroller} on:scroll={on_scroll}>',
		"const on_scroll = () => save_entry(place, list_open, query);",
		"scroller.scrollTop",
	]);
	// **the load race**: a pop can land while the shelf or the lists' fold is
	// still being read, so the restore waits for them (`loading` is both) and
	// then runs after the level's own DOM update (`await tick()`)
	has_all([
		"$: if (want_scroll != null && !loading) put_back(want_scroll);",
		"async function put_back(at) {",
		"await tick();",
		"if (want_scroll !== at || !scroller) return;",
	]);
	// **the clamp is the level's own height**: a shorter list must not leave a
	// hand past its end
	has_all([
		"const max = Math.max(0, scroller.scrollHeight - scroller.clientHeight);",
		"scroller.scrollTop = Math.min(at, max);",
	]);
	// …and a scroll that stops is written into the entry it belongs to
	has("save_timer = setTimeout(() => {");
});

test("nothing throws without a state, without history, or with a refused push", () => {
	// a state is `null` on the first entry of a tab and in a page driven with no
	// DOM: every read and write goes through the guard, and both writes are
	// tried (`try`/`catch` — iOS Safari's thousands-of-pushes cap)
	has_all([
		"const has_history = () => typeof history !== \"undefined\" && typeof location !== \"undefined\";",
		"const state_now = () => (typeof history === \"undefined\" ? null : history.state);",
	]);
	const writes = INDEX.match(/(history\.(push|replace)State\()/g) ?? [];
	assert.equal(writes.length, 2, "the two writes, both inside a try");
	for (const call of ["pushState", "replaceState"]) {
		const at = INDEX.indexOf(`history.${call}(`);
		assert.ok(at > 0, `${call} is a call`);
		const around = INDEX.slice(Math.max(0, at - 500), at + 200);
		assert.match(around, /try \{/, `${call} is tried`);
		assert.match(around, /catch \{/, `${call} is caught`);
	}
});

test("the chip is drawn by the pure question, on every level below a root", () => {
	// **the chip's condition is `drill.js::can_go_up`**, not a second copy of
	// the level rules in the markup; the press is `up_standing`, and the word is
	// the level it goes to (`up_word`, *Playlists* on a list's page).
	has_all([
		"{#if can_go_up(place.tab, level, !!open_list)}",
		"on:click={up}",
		"title={`Back to ${up_word}`}",
		"const next = up_standing(place, level, open_list ? list_open : null);",
		"$: up_word = up_word_of(level, band, opened, !!open_list);",
	]);
	// **a 44px target at the hand**: 3em of the chip's own 0.9em is 45.9px at a
	// hand's 17px root (it was 0.86em, 43.86px — the one control under the
	// floor), and 5.5em across is the places row's own floor
	assert.match(INDEX, /\.back \{[\s\S]*?min-height: 3em;[\s\S]*?min-width: 5\.5em;/, "the chip's box");
	assert.match(INDEX, /\.back \{[\s\S]*?font-size: 0\.9em;/, "the type the floor is measured in");
	// …and it is the one way up, so a root (where no `up_standing` exists) draws
	// none: the tab strip is the way back there
	hasnt(/\{#if \(place\.tab === "artists" && level !== "artists"\) \|\| open_list\}/, "the old condition");
});

test("every rilti surface still parses and compiles, dom and ssr, warning-free", () => {
	// a page that wires history is still a page: the same guard
	// `apps/rilti/screens.test.js` holds, restated for this slice's own file
	for (const generate of ["dom", "ssr"]) {
		const { warnings } = compile(INDEX, { generate, filename: "Index.svelte" });
		assert.deepEqual(
			warnings.map((w) => `${w.code}: ${w.message}`),
			[],
			`Index.svelte compiles as ${generate} with no warning`,
		);
	}
});
