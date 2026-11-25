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
const LIST_PAGE = read("./ListPage.svelte");
const LIBRARY = read("./Library.svelte");
const LATELY = read("./Lately.svelte");
const BAR = read("./Bar.svelte");
const MENU = read("./Menu.svelte");
const PICKER = read("./Picker.svelte");
const LISTS_JS = read("./lists.js");
const MODAL = read("../../common/comps/Modal.svelte");
const DOOR = read("../../common/comps/ScreenDoor.svelte");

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

test("the rail's rows carry their identity, and the row is the press (C1)", () => {
	// **F2**: every row says `artist · N tracks · length`, not only the lead.
	has(PLAY, "identity_said(pick)");
	// **The row is the press, and no second one stands on the sleeve** (the
	// owner, 2026-11-24: *hitting the row already plays it… so? no need*): the
	// play disc that stood on every row's sleeve is gone, so a hand is offered
	// one way in rather than a mark that repeats the row's own verb.
	assert.doesNotMatch(PLAY, /class="go"/, "no play disc on the rail's sleeves");
	has_all(PLAY, ['class="open"', "on:click={() => begin(pick)}"]);
	// **F3**: the reason is a sentence in the reading ink, and every card — the
	// lead's and the rows behind it — is the family's one card (§12.17): the
	// 1.02em name, the `Lists.svelte` row's 2.9em sleeve in the leading slot, and
	// the 0.92em reason. The lead's reason is no larger than the rows': its
	// difference is the sentence, not the box.
	has_all(PLAY, [
		"font-size: 1.02em", // the card's name, 600
		"2.9em", // the card's sleeve — the playlists row's own number
		"font-size: 0.92em", // the card's reason
		"color: var(--text-main)", // …in the reading ink
	]);
});

test("a rail card's two acts are two buttons, and the card is heard whole (C2, C17)", () => {
	// **F4/F7→“no i mean WITHOUT the …”** (2026-12-03, §3.7): the card's `⋯`
	// opened a menu of exactly two rows — *Add to a list…* and *Go to the album* —
	// so the menu went and the card wears the two acts itself, 44×44 at its
	// right end, each named for a screen reader with the album it acts on.
	has_all(PLAY, [
		'on:click={() => on_picker(album_subject(pick))}',
		'on:click={() => on_album(pick)}',
		'aria-label={add_label(pick)}',
		'aria-label={go_label(pick)}',
		"Add “${pick.title}” to a list",
		"Go to “${pick.title}”",
	]);
	assert.doesNotMatch(PLAY, /class="more"|on_more|MORE/, "no ⋯ on the rail's cards");
	// **F16**: the card's label carries the reason — an `aria-label` still
	// replaces the content, so it must *be* the content: the press, the artist,
	// the count, and the ranker's sentence.
	assert.match(PLAY, /label_of = \(pick\) =>[\s\S]*?pick\.why/s, "the label names the reason");
	has(PLAY, "aria-label={label_of(pick)}");
	// …and no act sits inside the play button (a press at the button's own
	// centre — the lane's click — must not land on a verb).
	assert.match(PLAY, /<\/button>\s*<button\s+class="act"/, "the acts are siblings of the press");
});

test("the album page has a face and its own two verbs (C5)", () => {
	// **F6**: the sleeve, `▶ Play`, `＋ Add to a list`, then the records — the
	// page the design says did not exist. The face (the sleeve and the facts it
	// belongs to) is the page header's own grid (`Index.svelte`), so at the desk
	// the sleeve stands beside the facts instead of under them (audit row 6);
	// the verbs stay the album block's.
	has_all(INDEX, ['class="face"', 'class="portrait"', 'class="say"']);
	has_all(TRACKS, ['class="album"', 'class="verbs"', 'class="play"', "Add to a list"]);
	has(TRACKS, "on_picker(album_subject(opened))");
	// …and the portrait wears the `li.on` ring the cards' sleeves wear when it
	// is the queue's (audit row 6).
	assert.match(INDEX, /\.portrait\.on :global\(\.cover\)/, "the portrait rings when it is on");
	// the records keep the lane's `ol.songs`, and a row's `⋯` is its sibling
	has_all(TRACKS, ['class="songs"', 'class="song"', 'class="more"', "More for “${track.title}”"]);
	assert.match(TRACKS, /<\/button>\s*<button\s+class="more"/, "never a button in a button");
	// **F21/C16**: the ＋ and the record's reveal are the 44px floor (§11.6 T1 —
	// the ＋ was an 85×25.7 pill, the reveal a 25.7px chevron), and the card's
	// other presses are the card's own size (§12.17): the album card's ▶ is a
	// corner disc on the 2.9em sleeve, because a 44px disc would be the whole
	// sleeve.
	has_all(DRILL, ["2.9em", "1.5em"]);
	has_all(DRILL, ["width: 2.6rem;", "height: 2.6rem;"]);
});

test("one menu, two poses, two steps (C2, C3)", () => {
	has_all(MENU, [
		'class:sheet={pose === "sheet"}',
		'class:menu={pose === "menu"}',
		'pointer: coarse', // a hand gets the sheet, a desk the menu (§3.7)
		"Add to a list…",
		"Go to the album",
		"Cancel",
		"svelte:window on:keydown",
	]);
	// **a dialog that takes and holds the focus** (audit row 7): the first row on
	// mount, Tab stays inside, the press that opened it gets the focus back, and
	// the surface says it is modal. Only the desk's picker had the house `Modal`.
	has_all(MENU, ['aria-modal="true"', "was_focused", "last.focus()", "first.focus()", "trap(e)"]);
	// the desk's second decision is the top layer's, never a nested menu
	has(MENU, 'import Modal from "@comps/Modal.svelte"');
	assert.match(MENU, /<Modal on_close=\{back\} label=\{picker_said\(subject\)\}>/);
	// …and the dialog it opens has a name a screen reader can say
	has_all(MODAL, ['export let label = ""', "aria-label={label || undefined}"]);
	// rows are 44px on a desk and 52px on a hand (§3.7)
	has_all(MENU, ["2.6rem", "3.05rem"]);
	// Escape (and a modal's cancel) goes one step, never two — a picker that was
	// the whole surface closes, a picker one step in goes back to the rows, and
	// the rows close the surface (audit row 8: the rows' rung was missing)
	assert.match(
		MENU,
		/function back\(\) \{\s*if \(at_picker\) return on_close\(\);\s*if \(step === "picker"\) return void \(step = "actions"\);\s*on_close\(\);\s*\}/,
	);
	// **the subject is a real sentence and the picker's head is the question**
	has_all(MENU, ["subject_said(subject)", "picker_said(subject)"]);
});

test("the picker writes one Change and names its states (C3, C4)", () => {
	has_all(PICKER, [
		"store.add(list, subject.ids)",
		"store.take(list, subject.ids)",
		// **the create carries the subject** (`docs/ui/rilti.md` §2.2 #16): the
		// sheet's own sentence is *Name one and this track starts it*, so the
		// list is made with the ids, and the tick derives from the fold
		"store.create(name, subject.ids)",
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
	// the mark only while the bar is not on screen — the owner's own condition —
	// **and the bar's own door is there for every screen since 2026-12-03** (*the
	// casting button always be there if there's any screen (active or inactive)*),
	// so the corner hands the same question to its list (`ScreenDoor`'s `ask`)
	// instead of keeping a press the bar cannot draw.
	has(INDEX, "{#if !player_open}");
	has(INDEX, "const ask_screen = () => corner?.ask()");
	has(INDEX, "bind:on_air");
	has(INDEX, "bind:door");
	has(INDEX, "on_door={ask_screen}");
	has(BAR, '$: on_air = !!on_bar');
	has(BAR, '$: door = door_row');
});

test("the panel says what is after the album (C7)", () => {
	// **F5**: the two sections and the album's own end, in the design's words.
	has_all(BAR, ["What's on", "After this", "Then it ends — the album runs out.", 'class="section"']);
	// **§11.3's shape** (the tuning pass): *What's on* is the queue in its own
	// scroller, *After this* is the tail pinned under it — one column on the hand,
	// the queue two columns (`columns: 2`) beside the dial's column at a desk, and
	// still no second scroller for the page.
	has_all(BAR, ['class="panel"', 'class="list"', 'class="after"', "columns: 2", "grid-template-areas"]);
	has(BAR, ".list.more {");
});

test("the places row is marked, counted and plated (C14)", () => {
	// **F13**: marks, words, counts and a plate — never an underline — and the
	// plate is the button itself (§12.16): a target you cannot see until you
	// stand on it is a target the eye has to guess at.
	has_all(INDEX, [
		'class="tabs"',
		'class="count"',
		'class="word"',
		"aria-label={one.said}",
		"d={PLAY}",
		"d={DISC_OUT}",
		"d={LIST}",
		".lens.active {",
		"background: var(--background-alt)",
		"background: color-mix(in srgb, var(--text-muted) 7%, transparent)",
	]);
	// no wrapper: the drawn plate is the press, so its target is its size
	assert.doesNotMatch(INDEX, /class="lens-box"/, "the press is the plate");
	// the count is inside the button, and the walk reads a lens by `.word` (§9):
	// a count read as text would make the lens's `textContent` “Artists8” and
	// `lens("Artists")` would find no place at all
	assert.match(
		INDEX,
		/<span class="word">\{one\.name\}<\/span>\s*\{#if one\.count !== null\}\s*<span class="count"/,
		"the count rides inside the button, after the word",
	);
	// …and the nav draws no full-width rule of its own (§3.0)
	assert.doesNotMatch(INDEX, /\.tabs \{[^}]*border-bottom/s);
});

test("the states have shapes, and the empty library has a door (C15)", () => {
	has_all(INDEX, [
		'class="plates"', // waiting, in the level's own shape
		"Reading the library…",
		"The library has no music in it yet.",
		"Nothing tagged as an album yet. This box files music by its album tag; untagged files aren't shown here yet.",
		"Open kurji",
		'app_href("kurji", "/app")',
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

test("an empty list is not drawn with a play press that cannot act (C4)", () => {
	// **Audit row 2**: the whole head was a play button, and `begin(album_of(empty))`
	// sets a queue with no tracks that `start` halts — no bar, no sentence,
	// nothing moves. The first thing a hand does with the list it just named is
	// press that head. A control that cannot act is broken, not quiet (§8), so
	// the play press is drawn only where the list has something to play, and the
	// empty row's own sentence is its word — **and the page says it the same
	// way** (C11: `▶ Play` is drawn only over records).
	assert.match(
		LISTS,
		/\{:else if playable\}[\s\S]{0,400}?class="open"/,
		"the play press is only where a list can play",
	);
	assert.match(LISTS, /\{:else\}[\s\S]{0,700}?class="still"/, "an empty list's head is not a press");
	// …and the page's own play is gated on the records the library still names,
	// not on the stored ids: a list of gone records has rows and nothing to start
	has_all(LIST_PAGE, ["$: playable = album_of(list, rows).tracks.length > 0;", "{#if playable}"]);
});

test("the forms and the places take a press, not only a hover (C14, §3.0)", () => {
	// **Audit row 19's `:active`**: the places lens, the new-list press, and the
	// surface's *Done* / *Cancel* answered a hover and nothing else — a press on
	// glass with no give reads as a dead control.
	assert.match(INDEX, /\.lens:active[^{]*\{/, "the places lens gives under the finger");
	assert.match(INDEX, /\.new:active[^{]*\{/, "…and the header's ＋");
	assert.match(PICKER, /\.done:active[^{]*\{/, "…and the picker's Done");
	assert.match(MENU, /\.cancel:active[^{]*\{/, "…and the sheet's Cancel");
});

test("the tab's one create, and the empty list's one sentence (C4)", () => {
	has_all(INDEX, [
		'aria-label="New list"',
		"No lists yet.",
		"Open an album and press Add to a list",
		'placeholder="Name this list"',
	]);
	// **The list that exists with nothing in it says so where it is drawn**: the
	// page C11 opens says §5.2's two lines, and they name the press a hand finds,
	// not a menu's mark (audit row 18).
	has_all(LIST_PAGE, [
		"Nothing here yet.",
		"Press ＋ Add tracks, or open any album and press ＋ on a track.",
	]);
});

test("a list row's ⋯ is the third object C2 promises (C2, C4, §4.4)", () => {
	// **Audit row 5**: the Playlists tab had no `⋯` — no rename anywhere, and a
	// family list's delete one thumb-width from its play press with no words.
	// The row's `⋯` is the same surface the rail and the album open, now with the
	// row's two acts, *Rename…* and *Delete list…* (C11's confirm, `Index`), and
	// the unconfirmed ✕ is gone from the row.
	has_all(LISTS, ['class="more"', 'aria-label={`More for “${list.name}”`}', "Rename…", "Delete list…"]);
	has(LISTS, "<Menu");
	has(LISTS, "store.rename(list, rename_name)");
	// …and the rename is the box's one change shape (`playlists.js::renamed`)
	has(LISTS, "acts={row_acts(menu.list)}");
	assert.doesNotMatch(LISTS, /class="drop"/, "the row's one-press ✕ is gone: a family list is confirmed");
});

test("Escape in the picker's name field closes the field, and only the field (C4)", () => {
	// **Audit row 8**: `stopPropagation` does not cancel a native modal
	// `<dialog>`'s Escape, so on the desk the field's Escape closed the whole
	// picker through `Modal`'s `cancel`. The field cancels the event too.
	assert.match(
		PICKER,
		/function field_esc\(e\) \{[\s\S]{0,220}?e\.preventDefault\(\)/,
		"the field's Escape is prevented, not only stopped",
	);
});

test("the picker's rows say how long the list runs (C3, §3.8)", () => {
	// **Audit row 12**: `alice · 9 tracks` where §3.8's drawing and §5.1's facts
	// say `alice · 9 tracks · 34 min`. The rows are the page's own (the tab
	// resolves a list's ids against them), so the picker is handed them — and the
	// line is `playlists.js::facts_of`'s one home, shared with the tab's rows and
	// the page's facts (C11).
	has_all(PICKER, ["export let rows = []", "facts_of(list, rows)"]);
	has(INDEX, "{rows}");
});

test("the bar's failure line is the whole line, and a streamed record gets it (C18)", () => {
	// **Audit row 11**: the sentence was a suffix inside the one ellipsized album
	// line (a second ellipsis inside an ellipsis, clipped on a phone) and was
	// drawn only for `own` — a queue — so a record streamed on its own failed
	// silently. It replaces the line, and `$sound.error` alone gates it.
	assert.match(
		BAR,
		/\{#if \$sound\.error\}[\s\S]{0,1000}?class="stopped"/,
		"the failure line stands where the album line stood",
	);
	assert.doesNotMatch(BAR, /own && \$sound\.error/, "a streamed record's failure is said too");
});

test("the bar's five acts clear the thumb floor (C16, §6)", () => {
	// **Audit row 15**: 2.1em ≈ 35.7px at 390 — the smallest press in the room
	// was the one a thumb needs most.
	assert.match(BAR, /\.acts button \{[\s\S]*?width: 2\.6rem;[\s\S]*?height: 2\.6rem;/);
});

test("a refused list write is a sentence, and its Try again is the write (C15)", () => {
	// **Audit row 9**: the tab printed the box's status line (`400 A playlist
	// needs a name (…)`) and its *Try again* re-read the fold instead of retrying
	// the press. The store keeps the refused body and re-posts it; the tab wraps
	// the cleaned reason in §5.3's sentence and presses that retry.
	has(INDEX, "lists.retry()");
	has(INDEX, "The box didn't take that — {$lists.said}.");
	assert.match(LISTS_JS, /const retry = \(\) => \(refused_write \? save\(refused_write\) : load\(\)\)/);
	assert.match(LISTS_JS, /refused_write = body/);
	has(LISTS_JS, "said: reason_of(why(e) || \"The playlist didn't save.\")");
});

test("the loading plates keep the level's count (C15, §6)", () => {
	// **Audit row 13**: three row-plates everywhere, and two card-plates on the
	// artists' root with the third hidden — §6 asks for four plate boxes at the
	// cards' places at the desk, the count the shelf's own grid draws.
	assert.match(
		INDEX,
		/plates === "cards"\}[\s\S]{0,300}?<span><\/span><span><\/span><span><\/span><span><\/span>/,
		"four card plates at the cards' places",
	);
	assert.doesNotMatch(INDEX, /span:nth-child\(3\)[\s\S]{0,40}?display: none/, "none is hidden");
});

test("the album card's press is a 44px ＋ named for its album (C1, §3.3; §11.6 T1)", () => {
	// **T1**: at 390 the foot's three facts fought for 167.8px, so the count a
	// card is named for read `9 tr…` and the `＋ list` pill drew over its
	// length. The label the pill wore is the square press's accessible name now;
	// the foot's line is `count · length`.
	has(DRILL, "aria-label={`Make a list from “${album.title}”`}");
	assert.doesNotMatch(DRILL, /<span>list<\/span>/, "the word left the foot for the press's name");
	assert.doesNotMatch(DRILL, /<span>playlist<\/span>/, "the card is not a playlist shortcut");
	// …and the count is still the count, its own element (`CARD_CLIP`'s text).
	has(DRILL, 'class="count"');
});

test("who made it is the fold's creator, not the last hand on it (C1, §4.4)", () => {
	// **Audit row 16**: `author` is the winning change's hand, so one reorder by
	// bob turned anna's list into `bob · 10 tracks`. The box carries the creator
	// on the read shape (`playlist.rs::Listed::creator`) and the screen says it —
	// one line, `playlists.js::facts_of`, drawn by the tab's rows, the page under
	// its name, the picker's rows and the desk's *Your lists* (C9/C10/C11).
	has_all(LISTS, ["facts_of(list, rows)"]);
	has_all(PICKER, ["facts_of(list, rows)"]);
	has_all(LIST_PAGE, ["facts_of(list, rows)"]);
	has(read("./playlists.js"), "who_of(list)");
});

test("the artist page is the header §3.3 draws (C1)", () => {
	// **Audit row 17**: the one screen the design draws and nobody built — a
	// borrowed sleeve, the name and `8 albums · 44 tracks · 5 h 12 min`.
	has(INDEX, "class:artist={face.artist}");
	// the artist's face is the band's borrowed sleeve (`browse.js::artists_of`'s
	// cover), lit while one of its albums is on the bar
	has(INDEX, "artist: true, cover: band.cover");
	// …and its fact line is `drill.js::artist_facts` (§5.1's *the artist page's
	// facts*), pinned driven in `drill.test.js`
	has(INDEX, "blurb_of(place.tab, level, opened, band, cold, {");
	has(INDEX, "family: family_said($lists.lists, rows)");
	// **and a list's page wears its own face** (§3.6): the artist's pose at
	// `7.5em`/`8.5em`, the same `Cover` every other sleeve is
	has(INDEX, "class:list={face.list}");
});

test("the small inconsistencies are taken one at a time (row 19)", () => {
	// **the places count's accessible name**: a drawn `0` that the name omits is a
	// number a screen reader never hears (`Artists, 0 artists`).
	assert.match(INDEX, /Artists, \$\{artists_said\(artists\.length\)\}/);
	assert.match(INDEX, /Playlists, \$\{lists_said\(\$lists\.lists\.length\)\}/);
	// **the panel's section lines are an `h2`** under the page's `h1`: a panel
	// with `h3`s and no `h2` is a heading level with nothing above it.
	assert.doesNotMatch(BAR, /<h3 class="section"/);
	assert.equal((BAR.match(/<h2 class="section">/g) ?? []).length, 2, "two section lines, both h2");
	// **the field the picker opens is focused** — it opens through the same
	// `open_field()` the *New list…* row uses, so the caret is in it.
	assert.match(PICKER, /offered = true;\s*open_field\(\);/);
});

test("the Play tab's lower half is a fact: Lately, from the history door (C9)", () => {
	// **F1**: the Play tab's dead half said nothing. The box already records
	// every play — `GET /rilti/history` (`slepau/rilti/src/ends.rs::history`)
	// answers `{plays: [{id, at, heard_ms, ended}]}` — and the strip resolves it
	// against the shelf the page already holds, by the row's `(artist, album)`
	// tags: no new door, no box change, and no second vocabulary for the whens
	// (`lately.js::when_of` mirrors `rank.rs::when_of`).
	has_all(INDEX, [
		'"/rilti/history"',
		"lately_of(plays, albums, rows, now_s(), tz_offset_of())",
		"lately={lately}",
	]);
	has_all(PLAY, ["<Lately", "rows={lately}"]);
	has_all(LATELY, [
		'class="lately"',
		"Lately",
		"begin(row.album)",
		"row.album.title",
		"row.when",
		"{#if rows.length}",
	]);
	// **nothing played draws nothing at all** (the slice's rule): the strip is
	// inside the `{#if rows.length}`, and the empty state is the page's silence
	assert.match(
		LATELY,
		/\{#if rows\.length\}[\s\S]*?\{#each rows/,
		"the strip is drawn only over facts",
	);
	assert.doesNotMatch(LATELY, /<p[^>]*>Nothing played yet/, "no empty line: an absent strip is the state");
	// …and the whens are the ranker's own words, not a second dialect
	has(read("./lately.js"), "last night");
});

test("the desk's Play tab is two columns, and the phone's one (C10)", () => {
	// §3.1's drawing: the rail's 40em beside *Lately* + *Your lists*' 24em at
	// ≥42rem; one column below it, with *Lately* under the rail.
	has(PLAY, "grid-template-columns: minmax(0, 40em) minmax(0, 24em)");
	has_all(PLAY, [
		'class="board"',
		'class="rail-col"',
		'class="side"',
		'class="yours"',
		"Your lists",
		"all {lists.length} list",
		"No lists yet.",
		"Make one",
		"on_playlists",
	]);
	// …and at 390 the fact column's list block is not drawn: the Playlists lens
	// is one press above the rail, so a second list block would be a second tab
	// strip (the design's refusal, §10 Q1's grammar)
	assert.match(PLAY, /\.yours \{\s*display: none;/, "the desk's lists block is the desk's");
});

test("the Playlists tab draws no tracks: a list is a place (C11)", () => {
	// **F10/F11**: nine tracks was twenty-seven controls in the tab, and a head
	// that deleted a family list with no confirm. The tab draws rows now; the
	// records live on the page the row's sleeve opens.
	assert.doesNotMatch(LISTS, /class="tracks"/, "no track list in the tab");
	assert.doesNotMatch(LISTS, /Move up|Move down|Remove from the list/, "no arrows in the tab");
	has_all(LISTS, [
		'class="lists"',
		'class="head"',
		'class="sleeve"',
		'class="open"',
		'class="name"',
		'class="by"',
		"aria-label={`Open “${list.name}”`}",
		"begin(album_of(list, rows))",
		"facts_of(list, rows)",
	]);
});

test("a list's page is the place its row opened (C11)", () => {
	has_all(LIST_PAGE, [
		'class="songs"',
		"begin(album_of(list, rows))",
		"begin_at(album_of(list, rows), track.play)",
		"Add tracks",
		"Rename…",
		"Delete list…",
		"Nothing here yet.",
		"Press ＋ Add tracks, or open any album and press ＋ on a track.",
		"no longer in the library",
		"Take it off",
		"Move up",
		"Move down",
		"Go to the album",
	]);
	// **the desk's arrows are hover/focus only** (audit row 10, §3.6): the
	// phone's flow keeps one play press and one `⋯`; a mouse gets the same two
	// presses the row menu carries, under `(hover: hover)`.
	has_all(LIST_PAGE, [
		'class="nudges"',
		'class="nudge"',
		"row_acts(track).find((a) => a.id === one.id)",
		"@media (hover: hover)",
		":focus-within",
	]);
	assert.doesNotMatch(LIST_PAGE, /aria-label="Move up"/, "the arrows take their word from the row's own acts");
});

test("a container's ring is the bar's fold — five sleeves, no queue of their own", () => {
	// **the owner's report, 2026-12-01**: *"the playlist play icon doesn't feel to
	// update with the screen when attached … as if they were two different
	// states"*. The record rows were one fold (`@stores/bar::mark_of`); the
	// **containers** — a list's row, an album's card, a lead pick, a Lately row, a
	// page's own face — still compared this hand's queue, which a cast never writes
	// (`@stores/queue::begin_at` sends a `load` and touches nothing here). They read
	// `lit_key_of` now, and an artist's card `artist_lit` (its key is the shelf's,
	// the echo's session having none), driven in `common/stores/bar.test.js`.
	const sites = [
		["Lists.svelte", LISTS, ["lit_key_of"]],
		["Play.svelte", PLAY, ["lit_key_of"]],
		["Lately.svelte", LATELY, ["lit_key_of"]],
		["Drill.svelte", DRILL, ["lit_key_of", "artist_lit"]],
		["Index.svelte", INDEX, ["lit_key_of", "artist_lit"]],
	];
	for (const [file, src, folds] of sites) {
		assert.doesNotMatch(src, /\$queue\$\?\.key ===/, `${file} compares no queue key of its own`);
		assert.doesNotMatch(src, /\$queue\$\.artist ===/, `${file} compares no queue artist of its own`);
		assert.ok(src.includes('from "@stores/bar"'), `${file} reads the bar's fold`);
		for (const fold of folds) assert.ok(src.includes(fold), `${file} reads ${fold}`);
	}
});

test("a page's mark is the record the bar names, never the queue's place", () => {
	// **the owner's screenshot, 2026-11-30**: the list page marked row 1, the bar
	// named 7, and the screen played 3 — three currents in one moment. The pages
	// marked off `$queue$`'s index while the bar read the room's echo; both ask one
	// fold now (`@stores/bar::mark_of`, over `on_bar_of`, driven in
	// `common/stores/bar.test.js`).
	for (const page of [LIST_PAGE, TRACKS]) {
		has_all(page, [
			'import { bar$ as bar, mark_of } from "@stores/bar"',
			"on_id = mark_of($bar, $queue$, $sound)",
			"class:on={!!on_id && on_id === track.id}",
			"{#if on_id === track.id}",
		]);
		assert.doesNotMatch(page, /track_of\(\$queue\$\)/, "no private spelling of \"what is playing\"");
	}
	// …and the bar itself reads the same fold, so the two names cannot disagree
	has_all(BAR, ["on_bar_of($bar, $queue$, $sound)", "{on_name}"]);
});

test("the place is drawn once, and it is the lane's `.at .place`", () => {
	// **defect 3**: `album_line` joined `strip.place` while the `.at` column drew
	// it again (the owner: *"the clock and the place are drawn twice"*). The lane
	// reads `data-place` and `.at .place` (§9), so those stay and the line's copy
	// goes. **`.at .place` is a place in the DOM, not a rule** (2026-12-03: the
	// numbers went up into the peaks and `.at` is one span over them, so the two
	// numbers are its own children and its own type — the lane's selector still
	// matches, which is the contract this cell keeps).
	assert.match(
		BAR,
		/<span class="at"[^>]*>[\s\S]{0,200}?<span class="place">\{place\}<\/span>/,
		"the lane's `.at .place` is nested where the selector reads it",
	);
	has_all(BAR, [
		"data-place={place}",
		'<span class="place">{place}</span>',
		// **the faint line is the other channel's** (§12.1, §12.2): while a
		// presentation stands it is the phrase (`strip.faint.said`), and with nothing
		// over the bed it is the loud channel's provenance — the place is still drawn
		// once, in `.at`
		"[on_bar?.local?.album, on_bar?.local?.artist || strip.artist]",
	]);
	assert.doesNotMatch(BAR, /strip\.over_said[^;]*strip\.place/, "the faint line repeats no place");
	const drawn = BAR.replace(/data-place=\{place\}/g, "");
	assert.equal((drawn.match(/\{place\}/g) ?? []).length, 1, "the place has one drawing");
});

test("the bar's name is the page's tag, and the box's file name only the fallback", () => {
	// **defect 2**: the box names a record by its file name (`07 Take My Pain
	// Away.flac`); the row says the tag. The bar asks `on_bar.local` (the hand's
	// queue, by id) first, and spends the facts door's ask only for a record this
	// page cannot name.
	has_all(BAR, [
		"on_bar.local?.title || on_bar.title || as_named(named, on_bar.id)",
		"name_wanted = !on_bar?.local && on_bar?.id ? on_bar.id : \"\"",
		"on_bar?.local?.album",
		"on_bar?.local?.artist || strip.artist",
	]);
});

test("the delete is a confirm, and the honest sentence follows (C11, §5.1)", () => {
	has_all(INDEX, [
		"Delete “{list_confirm.name}”?",
		"It's a family list — everyone loses it.",
		"Keep it",
		">Delete<",
		"Deleted “{list_undo.name}”.",
		"put_list_back",
		"change_of(list, now_s())",
		"lists.forget(list)",
	]);
	// …and a list's delete is no longer one unconfirmed ✕ on its row
	assert.doesNotMatch(LISTS, /class="drop"/);
});

test("＋ Add tracks acts: the library sheet writes one change (C11, §3.8b)", () => {
	// a control that cannot act is broken, not quiet (§8) — so the page's
	// second verb opens the shelf the page already holds and writes the box's
	// one `Change` (`lists.js::add`).
	has_all(LIBRARY, [
		"Add tracks to “{list.name}”",
		"store.add(list, shelf_order(picked, albums))",
		"Pick something",
		'aria-label="Close"',
		"Already on this list",
	]);
});

test("the panel's After this is the queue's tail, and every row drops with a ✕ (C12)", () => {
	// **F5's second half** (`docs/ui/rilti.md` §3.9, §4.5): the section was
	// honest about the empty case only. A record a hand put after the album is
	// drawn with the album it came from and a ✕ that drops it — and when nothing
	// is queued the album's own end is still the line the lane's `through` pins.
	has_all(BAR, [
		'aria-label="Queued after the album"',
		"$queue$.after",
		"drop_after(i)",
		"Drop “${one.title}”",
		"d={CROSS}",
		"waiting_of($queue$)",
	]);
	// the tail is drawn only over rows; the album's end is the line under it
	assert.match(
		BAR,
		/\{#if \$queue\$\.after\?\.length\}[\s\S]*?\{:else\}[\s\S]{0,300}?Then it ends — the album runs out\./,
		"the empty case is still the album's own end",
	);
	// **the bar's place stays the album's** (§3.9): the index clamp and the
	// `+ n` over what waits — never a second album's numbering
	has(BAR, "Math.min($queue$.index, $queue$.tracks.length - 1) + 1");
	has(BAR, "${place_of($queue$)}${waiting ? ` + ${waiting}` : \"\"}");
});

test("Play next is real, and disabled with its sentence when nothing is on (C12, §3.7)", () => {
	// **§3.7's own words**: *its words when it has nothing to follow* — the row
	// is disabled with the sentence, never hidden. It is the first row of a
	// record's menu, and an album's menu does not grow one.
	// …and it does not pretend the library is the whole story when a screen has
	// the music: the two states, each with its own sentence (audit row 15)
	has_all(MENU, [
		'word: "Play next"',
		"Nothing is on this phone. Play the album to start from here.",
		"The music is on the screen — let go to queue here.",
		"$attached$ ? ON_SCREEN : NOTHING_ON",
		"play_next(subject.after)",
		"disabled: !can_next",
		"can_next = !!$queue$ && !$attached$",
		':else if row.id === "next"',
	]);
	assert.match(MENU, /\.\.\.\(subject\.after/, "the row is drawn only for a record's subject");
	// …and a list's own record row hands the tail's entry with its subject, so
	// the same surface offers the same verb on a list's page (a record the
	// library no longer names has no bytes to queue, so it has no entry)
	has_all(LIST_PAGE, ["queued(row_menu.track", "after: row_menu.track.missing"]);
});

test("the library's search and its kind switch are the screen at 100 albums (C13)", () => {
	// **F12** (`docs/ui/rilti.md` §3.2–§3.2b): the field filters in place — the
	// design's placeholder, the clear press, the drawn mark — and the switch is
	// three counted words, never a second tab strip.
	has_all(INDEX, [
		'placeholder="Find an album, an artist, a track"',
		'aria-label="Clear the search"',
		"d={SEARCH}",
		"bind:value={query}",
		'class="kinds"',
		'class="kind"',
		"class:active={kind === one.kind}",
		"into_kind(place, one.kind)",
		"KINDS.map",
	]);
	// the switch is drawn only while the field is empty, and it stands on the h1's
	// line, not in a band of its own (`docs/ui/rilti.md` §11.6 T6)
	assert.match(INDEX, /\{#if [^}]*!searching[^}]*\}[\s\S]{0,700}?class="kinds"/, "the switch goes while searching");
	assert.match(INDEX, /<\/nav>[\s\S]{0,1200}?class="kinds"/, "the switch stands under the places row");
	assert.doesNotMatch(
		INDEX,
		/class="head"[\s\S]{0,2000}?class="kinds"/,
		"…and not on the h1's line (the owner, §12.16): “put it underneath of the play/artists/playlists nav”",
	);
	// **its h1 is the kind and its level says `all-`** (§3.2, §9)
	has(INDEX, "title_of(place.tab, level, opened, band, kind)");
	has(INDEX, 'screen_level("artists", level, kind)');
	// the matches: a count line, the kind groups and §5.2's empty sentence
	has_all(DRILL, [
		"search_of(albums, query)",
		"{matches_said(found.count)}",
		'class="group">Artists',
		'class="group">Albums',
		'class="group">Tracks',
		"Nothing matches “{query}”.",
		"Clear the search",
		"on_find(album, track)",
	]);
	// …and a found record is **marked and scrolled into view** on its album's page
	// — the reveal the flat row's chevron asks for (§3.2b)
	has_all(TRACKS, [
		"export let reveal",
		"class:found={reveal === track.id}",
		"scrollIntoView",
		"bind:this={list}",
	]);
	// **the flat row plays** (`docs/ui/rilti.md` §3.2b, overturned 2026-12-02):
	// the owner tapped a track in the artists' *Tracks* kind and the layout
	// jumped into the album instead of playing it. The row is play-from-here —
	// the album as the queue at that record (`begin_at`, the album page's own
	// road, index from `browse.js::at_of`) — and the reveal is the 44×44 chevron
	// at the row's right, a sibling of the play press (never a button in a
	// button), naming both records.
	has_all(DRILL, [
		"begin_at(album, at_of(album, track))",
		"class=\"show\"",
		"on_find(album, track)",
		"aria-label={`Show “${track.title}” in “${album.title}”`}",
		"class:on={on}",
		"<Cover src={album.cover} lit={on} />",
	]);
	assert.match(DRILL, /<\/button>[\s\S]{0,400}?<button\s+class="show"/, "the reveal is a sibling");
	assert.doesNotMatch(DRILL, /title={`Open “\$\{album\.title\}” at/, "the row's press is not the reveal");
});

test("the library sheet's search is the same one, one search two callers (C19)", () => {
	// **§3.8b's one L's missing half**: the sheet lists and ticks; now it also
	// finds. One rule (`search.js`), so a query means the same in both fields.
	has_all(LIBRARY, [
		'placeholder="Find a track"',
		"search_of(albums, query, { records_by_album: true })",
		"shelf_tracks(albums)",
		"grouped_of(",
		"Nothing matches “{query}”.",
		'aria-label="Clear the search"',
		"d={SEARCH}",
	]);
});

test("the back chip from the flat Albums list names the place it goes to (row 1)", () => {
	// **Audit row 1**: an album opened from the root's *Albums* kind (or a
	// search's album cards) left `place.artist` null, so the chip still wore the
	// album's artist while `up_of` landed on the root. Every road into an album
	// takes the drill's one rule (`drill.js::open_album`, driven red in
	// `drill.test.js`), so the chip's word and the level it goes to are one place.
	has_all(INDEX, ["open_album(place, album)", 'open_album({ ...place, tab: "artists" }, album)']);
	assert.doesNotMatch(INDEX, /into_album\(\{ \.\.\.place, tab/, "no road sets the artist by hand");
});

test("a refused playlists read is not also an empty family (row 2)", () => {
	// **Audit row 2**: `$lists.said` was drawn and the very next branch drew *No
	// lists yet.* under it. The empty family is drawn only when the fold
	// answered — or when the refusal was a write, which leaves the family empty
	// for real and keeps its one press here.
	has(INDEX, "{#if !$lists.lists.length && (!$lists.said || $lists.write)}");
});

test("a new list lands on its own page (row 5, §2.2 #17)", () => {
	// **Audit row 5**: the create wrote the `Change` and dropped the field; the
	// list appearing as a row was the only answer to *make this*. `lists.create`
	// answers the body it wrote, and the press opens that list's page.
	assert.match(INDEX, /const made = await lists\.create\(list_name\);[\s\S]{0,700}?show_list\(made\)/);
	assert.match(INDEX, /show_list\(made\);[\s\S]{0,160}?name_press\?\.focus\(\)/, "the focus follows it");
	// …and the store's create answers the body it wrote, not a boolean
	assert.match(LISTS_JS, /return saved \? body : false/);
});

test("Escape clears both search fields, and the sheet's keeps its ticks (rows 6–7)", () => {
	// **Audit row 6**: the root's field had no key handler at all. **Row 7**: the
	// sheet's Escape closed the whole surface and dropped the ticks; with words
	// in the field it clears the query (`preventDefault` cancels the native
	// dialog's `cancel` too), with none it goes through and closes the sheet.
	has_all(INDEX, ["on:keydown={find_esc}", "function find_esc(e)"]);
	has_all(LIBRARY, ["on:keydown={find_esc}", "e.preventDefault()"]);
	assert.match(LIBRARY, /function find_esc\(e\) \{[\s\S]{0,220}?query = ""/);
});

test("one Escape closes one level of the ladder (row 8)", () => {
	// **Audit row 8**: the bar's window listener ran before the menu's, so a
	// press with a surface up closed the panel *and* the surface. The bar
	// ignores Escape while a surface stands (`docs/ui/chrome.md` §The ladder).
	has_all(BAR, ["const surface_up", '".surface, .modal"', "!surface_up() && shut()"]);
});

test("a list's h1 is a rename press (row 9, §3.6, §4.4)", () => {
	// **Audit row 9**: §3.6 says *press the h1 → it becomes a field*, and §4.4
	// lists it as a rename road; the build's only road was the page's `⋯`.
	has_all(INDEX, ['class="h1-press"', "on:click={() => open_list_rename(open_list)}"]);
});

test("one album in Lately says so (row 11, §3.1, §5.2)", () => {
	// **Audit row 11**: the strip drew and nothing said *One so far.* at one row.
	has_all(LATELY, ["{#if rows.length === 1}", "One so far."]);
});

test("the library sheet has words for its two empty shelves (row 13, §6)", () => {
	// **Audit row 13**: an empty library was a blank list and a disabled pill;
	// a library every record of which is on the list was the same. Both states
	// say which nothing they are.
	has_all(LIBRARY, [
		"Nothing to add — the library has no music in it yet.",
		"Every record here is already on this list.",
	]);
});

test("a typed Enter and a delete leave the focus somewhere (row 14, §3.10)", () => {
	// **Audit row 14**: the fields were destroyed on submit and the confirm
	// restored a press that no longer stood in the document, so a keyboard fell
	// to `<body>` after a create, a rename and a delete. Each act hands the focus
	// to the thing it made or the one press it leaves.
	has_all(INDEX, [
		"name_press?.focus()",
		"undo_button?.focus()",
		"lists_try?.focus()",
		"bind:this={undo_button}",
		"bind:this={lists_try}",
	]);
	has_all(LISTS, ['row?.querySelector(".open, .more")?.focus()']);
	has_all(PICKER, ['pick?.querySelector(".rows .row")?.focus()']);
});

test("the small words are true ones (row 16, §4)", () => {
	// **16d**: `$store.said` is also the fold's *read* reason; only a refused
	// write may be called *The box didn't take that*.
	has(LIBRARY, "$store.write");
	has(PICKER, "$store.write");
	// **16c**: the sheet appends in the library's order (driven in search.test.js)
	has(LIBRARY, "shelf_order(picked, albums)");
	// **16e**: the file header's absent list loses *search* — it shipped.
	assert.doesNotMatch(INDEX, /download, search/, "search is not absent any more");
});

test("the two row-title sentences are not a form's (§4)", () => {
	// §4's second rewrite: a disabled *Move up* says why it is quiet in the
	// screen's voice — `Already first.`, not `It is the first track.`
	has_all(LIST_PAGE, ['"Already first."', '"Already last."']);
	assert.doesNotMatch(LIST_PAGE, /It is the first track\.|It is the last track\./);
});

test("the ranker's seed is the element's word, never the queue's place", () => {
	// **the same disease, one store over**: `refresh()` told the box the queue's
	// track was *playing*, so a fresh page with a restored queue braked an album
	// nobody was hearing (`docs/vidni.md` §7: a queue standing on a track is not
	// the track playing). The seed is `$sound.playing` and `$sound.id` — the one
	// element's own two words.
	has_all(INDEX, ['playing: $sound.playing ? $sound.id : ""']);
	assert.doesNotMatch(INDEX, /playing: track_of\(\$queue\$\)/);
});

test("the corner door's near-misses are the door's, and a press is a press", () => {
	// **the hole** (the owner: *"look at how buggy the taps here feel"*): the
	// corner was `pointer-events: none` with `auto` on each pill alone, so a
	// thumb 3px off a pill — or in the 0.35rem between two — fell through to the
	// scroll column behind it and pressed a list row or an album card. The
	// wrapper is the door's box now, its transparent pad takes the near-miss, and
	// the negative margin keeps the pills where they were; no surface is painted.
	const css = DOOR.slice(DOOR.indexOf("<style>"), DOOR.indexOf("</style>"));
	const wrapper = css.match(/\.screen-marks \{([^}]*)\}/)?.[1] ?? "";
	has(wrapper, "pointer-events: auto");
	has(wrapper, "padding: 0.5rem");
	has(wrapper, "margin: -0.5rem");
	assert.doesNotMatch(wrapper, /pointer-events: none/);
	// **and a press is a press**: the pill had hover, focus and *here*, and no
	// `:active` — the one door a thumb reaches for never moved under it. It wears
	// the bar's own gesture (`.acts button:active`): the 22% muted wash, the
	// `scale(0.92)` — one spelling of *pressed*, not a second.
	const pressed = css.match(/\.screen-mark:active \{([^}]*)\}/)?.[1] ?? "";
	has(pressed, "transform: scale(0.92)");
	has(pressed, "color-mix(in srgb, var(--text-muted) 22%, transparent)");
});
