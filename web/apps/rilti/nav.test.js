/**
 * **The page's own history, pinned where nothing can be driven** — the owner,
 * 2026-12-03: *Browser Back doesn't go up a level at all. … When I come back to
 * Artists the scroll position is where I left it at the top, not where I was.
 * And the only way up is that tiny chip in the corner.* And 2026-12-05: *make
 * that back button go up a level, so that things like changes in the top level
 * aren't tracked / just replaced like play/artist/playlists.*
 *
 * `drill.js`'s decisions are cells in `drill.test.js` (what a place is, whose
 * an entry is, which of the four words a press is, where the chip goes). What
 * is left is the **wire** — the browser calls, their order, the page's count of
 * its own entries, and the markup's one hook — and that can only be read as
 * source (`apps/rilti/screens.test.js`'s model, and
 * `apps/talebox/screens.test.js`'s before it). Each cell names the bug it was
 * built red against: before #269 there was no `pushState`, no `popstate`, no
 * scroll offset anywhere in the app, and the chip was missing wherever the
 * condition at `Index.svelte`'s header did not reach; before this slice every
 * move pushed, so Back walked a tab press and the chip grew the stack.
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
const body_of = (header, what) => {
	const found = new RegExp(`${header}([\\s\\S]*?)\\n\\t\\}`).exec(INDEX);
	assert.ok(found, `${what} is a function of its own`);
	return found[1];
};

test("every press goes through the one classifier, and a drill is the only thing that stacks", () => {
	// **the one road into history** (`go`): the snapshot the pure module builds
	// and the four-word answer it gives (`drill.js::move_of`). A `push` stacks
	// one entry and counts it, a `replace` rewrites this entry in place, `none`
	// writes nothing — and every level press takes this road (the tab's root, an
	// artist, an album, a found record, a list's page, the chip, the kind
	// switch, the ＋ that stands in the Playlists tab).
	has_all([
		"const to = snapshot_of(next_place, next_list, next_query);",
		"const word = move_of(here(), to, { pushes });",
		'if (word === "push") {',
		"if (push(to)) pushes += 1;",
		'if (word !== "none") write(to, Math.max(0, scroller?.scrollTop ?? 0));',
		"history.pushState(state_for(to, Math.max(0, scroller?.scrollTop ?? 0)), \"\", location.href);",
		"history.replaceState(state_for(to, at), \"\", location.href);",
	]);
	has_all([
		"go(to_tab(place, name), null, \"\")",
		"go(into_artist(place, entry))",
		"go(open_album(place, album))",
		"go(open_album({ ...place, tab: \"artists\" }, album))",
		"go({ ...place, tab: \"playlists\" }, list.id, \"\")",
		"go(into_kind(place, one.kind))",
		"go(next.place, next.list, \"\")",
	]);
	// …a push is the *only* place the page stacks an entry, and the increment
	// rides on the browser having taken it (a refused `pushState` is not an
	// entry a chip may walk back through)
	assert.equal((INDEX.match(/history\.pushState\(/g) ?? []).length, 1, "one push");
	const push = body_of("function push\\(to\\) \\{", "the push");
	assert.match(push, /return true;/, "a taken push says so");
	assert.match(push, /return false;/, "a refused push says so");
	// …and none of the handlers assigns `place` behind `go`'s back any more
	hasnt(/\n\t\tplace = (?!standing\.place)/, "a press that bypasses the entry");
});

test("a pop is the chip's alone: it asks the browser back, and the pop handler is the only countdown", () => {
	// **one level up is a `pop`** (`drill.js::move_of`) and the browser walks the
	// stack: the chip saves where it stands, asks for the entry behind, and
	// `on_pop` adopts it. Nothing is stacked and this entry is not rewritten.
	has_all([
		"function pop() {",
		"history.back();",
		'if (move_of(here(), to, { pushes }) === "pop") return pop();',
		"const snapshot = mine_of(state_now());",
		"if (!snapshot) return;",
		"if (pushes > 0) pushes -= 1;",
		"adopt(snapshot);",
	]);
	// exactly one `history.back`, and it is the chip's pop
	assert.equal((INDEX.match(/history\.back\(\);/g) ?? []).length, 1, "one Back");
	// exactly one countdown, and it is in the pop handler — a push counts up,
	// a replace and a foreign pop count nothing
	assert.equal((INDEX.match(/pushes -= 1/g) ?? []).length, 1, "one countdown");
	const on_pop = body_of("function on_pop\\(\\) \\{", "the pop handler");
	assert.match(on_pop, /if \(pushes > 0\) pushes -= 1;/, "the countdown is here");
	// **the chip never pushes**: its target is `up_standing`'s place, whose only
	// words are `pop`/`replace` (`drill.test.js` cells it), and the page's `up`
	// has no stack of its own — with nothing behind (mounted deep) it goes to
	// `go`, which replaces this entry
	const up = body_of("const up = \\(\\) => \\{", "the chip's press");
	assert.match(up, /if \(!next\) return;/, "a root's press does nothing");
	assert.doesNotMatch(up, /push\(|pushState/, "the chip stacks nothing");
	// **a tab press never pushes, even drilled into the level above it**: `go`'s
	// push branch is the `word === "push"` branch and a tab press is a
	// top-level change — the Playlists tab from a list's page lands on exactly
	// `up_standing`'s place, so `go` treats the classifier's `pop` as a replace
	const on_tab = body_of("const on_tab = \\(name\\) => \\{", "the tab press");
	assert.match(on_tab, /go\(to_tab\(place, name\), null, ""\)/);
	assert.doesNotMatch(on_tab, /push\(|pushState|history\.back\(\)/, "a tab press never stacks or pops");
	const go = body_of("const go = \\(next_place, next_list = null, next_query = \"\"\\) => \\{", "the press road");
	assert.match(go, /if \(word === "push"\) \{[\s\S]*?if \(push\(to\)\) pushes \+= 1;/, "only a push stacks");
	assert.doesNotMatch(go, /history\.(pushState|back)\(/, "go asks the helpers, never the browser");
});

test("the list's deletion drops the list and rewrites this entry — it never presses Back", () => {
	// a delete that took the open list out from under its page leaves no level
	// to walk back to: the page falls back to the tab and this entry takes its
	// place (`save_now`'s `replaceState`). It is not a press — no `go`, no
	// `history.back()` — so a chip's pop can never be played by a delete.
	const removed = body_of("if \\(list_open === list\\.id\\) \\{", "the deletion fallback");
	assert.match(removed, /shut_list\(\);/, "the page falls back to the tab");
	assert.match(removed, /save_now\(\);/, "this entry is rewritten at once");
	assert.doesNotMatch(removed, /go\(|history\.back\(\)|up\(\)/, "a delete never presses");
});

test("Back and Forward adopt an entry; a pop that is not ours changes nothing", () => {
	// **the shell's launcher owns its own pops** (`apps/talebox/Shell.svelte`'s
	// `on_pop` reads `overlay`, never ours): a pop is adopted only when
	// `drill.js::mine_of` finds this page's key, so a launcher closing cannot
	// move the drill, and this page's Back cannot close the launcher. A foreign
	// pop is not counted either (`on_pop` returns before the countdown).
	has_all([
		"<svelte:window on:popstate={on_pop} />",
		"function on_pop() {",
		"const snapshot = mine_of(state_now());",
		"if (!snapshot) return;",
		"adopt(snapshot);",
	]);
	// **adopted, never pushed again** — or Back could not finish moving
	const adopt = body_of("function adopt\\(snapshot\\) \\{", "the adopt");
	assert.doesNotMatch(adopt, /pushState|push\(/, "a pop pushes nothing");
	assert.match(adopt, /want_scroll = offset_of\(snapshot\)/, "the offset comes with the place");
	// **a reload adopts the entry it was mounted into** rather than `at_rest()`:
	// the same page, the same place (`history.state` is the only storage); the
	// count is the page's own and a mount starts it at zero
	const start = body_of("function start_from_history\\(\\) \\{", "the mount's adoption");
	assert.doesNotMatch(start, /want_scroll/, "a mount restores no offset — the reload starts at the top");
	assert.doesNotMatch(start, /pushes/, "a mount cannot know how many entries are behind it");
	has("let pushes = 0;");
	has_all([
		"function start_from_history() {",
		"const starting = mine_of(state_now());",
		"if (!starting) return write(here(), 0);",
		"standing_of(starting)",
		"start_from_history();",
	]);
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
	// DOM: every read and write goes through the guard, and every browser call
	// is tried (`try`/`catch` — iOS Safari's thousands-of-pushes cap)
	has_all([
		"const has_history = () => typeof history !== \"undefined\" && typeof location !== \"undefined\";",
		"const state_now = () => (typeof history === \"undefined\" ? null : history.state);",
	]);
	const writes = INDEX.match(/(history\.(push|replace)State\()/g) ?? [];
	assert.equal(writes.length, 2, "the two writes");
	for (const call of ["pushState", "replaceState", "back"]) {
		const needle = call === "back" ? "history.back();" : `history.${call}(`;
		const at = INDEX.indexOf(needle);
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
