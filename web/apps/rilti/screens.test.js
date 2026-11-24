/**
 * **The new surfaces are surfaces, not notes** — `docs/ui/rilti.md` §7's
 * C1–C7 and C14–C18, pinned where nothing can be driven.
 *
 * The tree's rule is that a cell is *driven* where the tree already drives
 * things: `playlists.test.js` holds the picker's arithmetic and the create's
 * change shape, `menu.test.js` its subjects and its copy, `drill.test.js` the
 * identity line, `browse.test.js` the places row's counts. What is left is the
 * markup — the words the design fixes verbatim, the press that must exist, the
 * hook the pixel lane reads — and it can only be read as source. This is
 * `apps/talebox/screens.test.js`'s model, and its second cell is the same
 * guard: **a surface that compiles is not a surface that runs**, so every
 * component here parses *and* compiles as `dom` and as `ssr`, with no warning.
 *
 * Each cell names the bug it was built red against; the old tree had no
 * `.more` anywhere (F4/F7), no album block (F6), one grey sentence for every
 * state (F17), an underline for a tab (F13), and a card whose `aria-label`
 * swallowed the ranker's sentence (F16).
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { compile, parse } from "svelte/compiler";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const INDEX = read("./Index.svelte");
const PLAY = read("./Play.svelte");
const DRILL = read("./Drill.svelte");
const TRACKS = read("./Tracks.svelte");
const LISTS = read("./Lists.svelte");
const BAR = read("./Bar.svelte");
const MENU = read("./Menu.svelte");
const PICKER = read("./Picker.svelte");

const has = (src, shown) => assert.ok(src.includes(shown), `lost ${shown}`);
const has_all = (src, list) => list.forEach((one) => has(src, one));

test("every rilti surface parses and compiles, dom and ssr, warning-free", () => {
	const files = readdirSync(new URL("./", import.meta.url)).filter((f) => f.endsWith(".svelte"));
	assert.ok(files.length >= 7, `only found ${files.length} surfaces`);
	for (const file of files) {
		const src = readFileSync(new URL(`./${file}`, import.meta.url), "utf8");
		assert.doesNotThrow(() => parse(src, { filename: file }), `${file} parses`);
		for (const generate of ["dom", "ssr"]) {
			const { warnings } = compile(src, { generate, filename: file });
			assert.deepEqual(
				warnings.map((w) => `${w.code}: ${w.message}`),
				[],
				`${file} compiles as ${generate} with no warning`,
			);
		}
	}
});

test("the rail's rows carry their identity, their mark and their sentence (C1)", () => {
	// **F2**: every row says `artist · N tracks · length`, not only the lead.
	has(PLAY, "identity_said(pick)");
	// **F4's other half**: every row's sleeve wears the ▶, not only the lead's.
	has(PLAY, 'class="go"');
	assert.doesNotMatch(PLAY, /\{#if i === 0\}\s*<span class="go"/, "the mark is on every row");
	// **F3**: the reason is a sentence in the reading ink, and the row's sleeve,
	// name and reason are the design's sizes (§3's scale).
	has_all(PLAY, [
		"font-size: 1.02em", // the row's name, 700
		"3.25em", // the row's sleeve
		"font-size: 0.92em", // the row's reason
		"font-size: 0.95em", // the lead's reason
		"color: var(--text-main)", // …both in the reading ink
	]);
});

test("a row's ⋯ opens the album menu, and the card is heard whole (C2, C17)", () => {
	// **F4/F7**: the row's one other press, 44×44 at its right end, named for a
	// screen reader as §5.1 says (*More about “ART POP”*).
	has_all(PLAY, ['class="more"', "More about “${pick.title}”", "on_more(subject_of(pick), e.currentTarget)"]);
	// **F16**: the card's label carries the reason — an `aria-label` still
	// replaces the content, so it must *be* the content: the press, the artist,
	// the count, and the ranker's sentence.
	assert.match(PLAY, /label_of = \(pick\) =>[\s\S]*?pick\.why/s, "the label names the reason");
	has(PLAY, "aria-label={label_of(pick)}");
	// …and the `⋯` never sits inside the play button (a press at the button's
	// own centre — the lane's click — must not open a menu).
	assert.match(PLAY, /<\/button>\s*<button\s+class="more"/, "the more is a sibling");
});

test("the album page has a face and its own two verbs (C5)", () => {
	// **F6**: the sleeve, `▶ Play`, `＋ Add to a list`, then the records — the
	// page the design says did not exist.
	has_all(TRACKS, ['class="album"', 'class="portrait"', 'class="verbs"', 'class="play"', "Add to a list"]);
	has(TRACKS, "on_picker(album_subject(opened))");
	// the records keep the lane's `ol.songs`, and a row's `⋯` is its sibling
	has_all(TRACKS, ['class="songs"', 'class="song"', 'class="more"', "More for “${track.title}”"]);
	assert.match(TRACKS, /<\/button>\s*<button\s+class="more"/, "never a button in a button");
	// **F21/C16**: the sleeve's ▶ is 44px on the card, and the two quiet pills
	// clear the thumb floor.
	has(DRILL, "2.75em");
	has(DRILL, "min-height: 3.2em");
});

test("one menu, two poses, two steps (C2, C3)", () => {
	has_all(MENU, [
		'class:sheet={pose === "sheet"}',
		'class:menu={pose === "menu"}',
		'pointer: coarse', // a hand gets the sheet, a desk the menu (§3.7)
		"Add to a list…",
		"Go to the album",
		"Cancel",
		'svelte:window on:keydown={esc}',
	]);
	// the desk's second decision is the top layer's, never a nested menu
	has(MENU, 'import Modal from "@comps/Modal.svelte"');
	has(MENU, "<Modal on_close={back}>");
	// rows are 44px on a desk and 52px on a hand (§3.7)
	has_all(MENU, ["2.6rem", "3.05rem"]);
	// Escape (and a modal's cancel) goes one step, never two — and a question
	// that was the whole surface closes
	assert.match(MENU, /function back\(\) \{\s*if \(at_picker\) return on_close\(\);\s*step = "actions";/);
	// **the subject is a real sentence and the picker's head is the question**
	has_all(MENU, ["subject_said(subject)", "picker_said(subject)"]);
});

test("the picker writes one Change and names its states (C3, C4)", () => {
	has_all(PICKER, [
		"store.add(list, subject.ids)",
		"store.take(list, subject.ids)",
		"store.create(name)",
		"New list…",
		"Done",
		'placeholder="Name this list"',
		"Enter to make it",
		"ON_IT", // a filled tick is a sentence, not only a colour (§5.1)
		"No lists yet. Name one and",
	]);
	// the tick is the drawn path, not a `✓` glyph (§3.8)
	has_all(PICKER, ["d={TICK}"]);
	// a refusal is said in the surface where the press was (§5.3)
	has(PICKER, "The box didn't take that —");
});

test("the corner door joins the bar (C6)", () => {
	// the pill only while the bar is not on screen — the owner's own condition
	has(INDEX, "{#if !player_open && !on_air}");
	has(INDEX, "bind:on_air");
	has(BAR, '$: on_air = !!on_bar');
});

test("the panel says what is after the album (C7)", () => {
	// **F5**: the two sections and the album's own end, in the design's words.
	has_all(BAR, ["What's on", "After this", "Then it ends — the album runs out.", 'class="section"']);
	// the panel's two halves are one grid: the records left, *After this* right
	has_all(BAR, ['class="half on"', 'class="half off"', ".panel"]);
});

test("the places row is marked, counted and plated (C14)", () => {
	// **F13**: marks, words, counts and a plate — never an underline.
	has_all(INDEX, [
		'class="tabs"',
		'class="lens-box"',
		'class="count"',
		"aria-label={one.said}",
		"d={PLAY}",
		"d={DISC_OUT}",
		"d={LIST}",
		".lens.active {",
		"background: var(--background-alt)",
	]);
	// the lane finds a lens by its own word (§9): the count is a sibling, never
	// text inside the button (a count inside would make the button's text
	// “Artists2” and `lens("Artists")` would find no place at all)
	assert.match(
		INDEX,
		/<\/button>\s*\{#if one\.count !== null\}\s*<span class="count"/,
		"the count is outside the button",
	);
	// …and the nav draws no full-width rule of its own (§3.0)
	assert.doesNotMatch(INDEX, /\.tabs \{[^}]*border-bottom/s);
});

test("the states have shapes, and the empty library has a door (C15)", () => {
	has_all(INDEX, [
		'class="plates"', // waiting, in the level's own shape
		"Reading the library…",
		"The library has no music in it yet.",
		"Nothing tagged as an album yet. Untagged music is a later slice.",
		"Open kurji",
		'app_href("kurji", "/app/kurji")',
		"This isn't the whole library", // the partial shelf, one muted line
	]);
});

test("the thumb floor and the heard reason (C16, C17)", () => {
	// **F21**: the back chip was ~24px and the ＋ playlist 25.7px on a hand.
	assert.match(INDEX, /\.back \{[\s\S]*?min-height: 3em/s, "the back chip clears 44px");
	has(PLAY, "2.6rem"); // the row's ⋯
	has(TRACKS, "2.6rem"); // the track row's ⋯
	// **F16's other half**: the bar's title line is a live region, so a track
	// change is announced and not only drawn.
	has(BAR, 'aria-live="polite"');
});

test("the sound's failure line (C18)", () => {
	has_all(BAR, [
		"The sound stopped — the box isn't answering.",
		'class="stopped"',
		"$sound.error",
		"return resume();", // ▶ retries the body (§5.3)
	]);
	has(BAR, "color: var(--tone-bad");
});

test("the tab's one create, and the empty list's one sentence (C4)", () => {
	has_all(INDEX, [
		'aria-label="New list"',
		"No lists yet.",
		"A list can start from an album",
		'placeholder="Name this list"',
	]);
	// the list that exists with nothing in it says so where it is drawn — the
	// page it will open onto is §7's C11, a later slice
	has_all(LISTS, ["Nothing here yet.", "Add to a list"]);
});
