/**
 * **The lane's contract, kept where a refactor can break it.**
 *
 * `web/e2e/pixels/rilti.mjs` is the owner's own judge, and it is never run
 * here — but it reads the screen by **classes and `data-*` hooks**, and a
 * decomposition that moves a hook into another component is invisible to every
 * other cell in this file (the lane would simply measure nothing, and its own
 * "absent selector is skipped" rule would pass the checkpoint).
 *
 * So this pins the string contract, quoted from the lane:
 *
 *   `.rilti[data-level]`, `.rilti header h1`, `.rilti header p`,
 *   `.rilti header .back (+ svg)`, `.rilti .tabs .lens.active`,
 *   `.rilti .shelf li`, `.shelf .sleeve`, `.cover`, `.cover img`,
 *   `.cover .blank`, `.cover .mark`, `.play`, `.pick`, `.name`, `.by`,
 *   `.foot`, `.count`, `.why`, `.keep`,
 *   `.rilti .songs (ol[data-album])`, `.songs li[data-id]`, `.song`, `.no
 *   (+ svg)`, `.title`, `.time`,
 *   `.rilti .lists > li`, `.lists .head .name`, `.lists .head .open`,
 *   `.lists .head .sleeve`, `.lists .head .more`, the row's menu's `.drop`
 *   (the *Delete list…* road, C11), `.rilti .songs > li .title`,
 *   `.rilti .songs .more`, and the menu's `button[aria-label="Move down"]`
 *   (the C11 patch, `docs/ui/rilti.md` §9's *as built*),
 *   `.now[data-playing|data-track|data-index|data-tracks|data-album|
 *   data-position|data-duration|data-place]`, `.now .what strong`,
 *   `.now .at .clock`, `.now .at .place`, `.now .acts button[aria-label]`,
 *   `.now .cover (img|.blank)`, `.now .progress i`.
 *
 * The lane's own selector list (`RILTI_NAMED`) is the source of truth; this
 * file restates it because a `.mjs` lane imports the CDP driver and cannot be
 * hand-fed to `node --test`.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const INDEX = read("./Index.svelte");
const BAR = read("./Bar.svelte");
const PLAY = read("./Play.svelte");
const DRILL = read("./Drill.svelte");
const TRACKS = read("./Tracks.svelte");
const LISTS = read("./Lists.svelte");
const LIST_PAGE = read("./ListPage.svelte");
const MENU = read("./Menu.svelte");
const COVER = read("./Cover.svelte");

const has = (src, shown) => assert.ok(src.includes(shown), `lost ${shown}`);
const has_all = (src, list) => list.forEach((one) => has(src, one));

test("the page still says which level it is on, and which tab", () => {
	has(INDEX, 'class="rilti"');
	// **a list's page is a level of its own** (`docs/ui/rilti.md` §3.6, §9): the
	// tab is `playlists`, a list's page is `list` — the word the patched
	// `playlist` walk waits for.
	has(INDEX, 'data-level={open_list');
	has(INDEX, '? "list"');
	// **…and the artists' root says which kind it is showing** (§3.2, §7 C13):
	// `artists` / `all-albums` / `all-tracks`, never the drill's own `albums` /
	// `tracks` — the words the lane's `level_is` reads.
	has(INDEX, 'screen_level("artists", level, kind)');
	has_all(INDEX, ["<h1>{title}</h1>", "<p>{blurb}</p>", 'class="back"', "d={CHEVRON}"]);
	has_all(INDEX, ['class="tabs"', 'class="lens"', "class:active="]);
});

test("a sleeve is one shape, and the lane's four hooks are in it", () => {
	has_all(COVER, ['class="cover"', "<img ", 'class="blank"', 'class="mark"']);
	// …and every list draws that one shape rather than a copy of it
	has_all(PLAY, ["<Cover ", 'class="shelf rail"']);
	has_all(DRILL, ["<Cover "]);
	has(BAR, "<Cover ");
});

test("the cards' own names, facts and presses", () => {
	has_all(DRILL, [
		'class="shelf"',
		'class="sleeve"',
		'class="open"',
		'class="play"',
		'class="pick"',
		'class="name"',
		'class="by"',
		'class="foot"',
		'class="count"',
		'class="keep"',
		"class:on=",
	]);
	// the rail: one row per offer, its reason under it
	has_all(PLAY, ['class="name"', 'class="by"', 'class="why"', "class:on="]);
});

test("the album's track list: the ol's key, each row's id, number, title, length", () => {
	has_all(TRACKS, [
		'class="songs"',
		"data-album={opened.key}",
		"data-id={track.id}",
		'class="song"',
		'class="no"',
		'class="title"',
		'class="time"',
		"class:on=",
	]);
	has(TRACKS, "d={HEARD}");
});

test("the playlists' rows: a name, its sleeve, its play press and its ⋯", () => {
	// **C11, as built** (`docs/ui/rilti.md` §9): the tab keeps `.lists > li`,
	// `.head .name` and the `.head .open` play press the lane reads; the sleeve
	// opens the page, the `⋯` holds the row's verbs, and the records moved to the
	// page's `.songs` (the album page's own grammar).
	has_all(LISTS, [
		'class="lists"',
		'class="head"',
		'class="name"',
		'class="sleeve"',
		'class="open"',
		'class="more"',
	]);
	has_all(LIST_PAGE, ['class="songs"', 'class="no"', 'class="title"', 'class="album"', 'class="song"', 'class="more"']);
	// the menu's rows carry their word as a name — the reorder's hook through
	// the menu at both poses (§9's patch: `button[aria-label="Move down"]`)
	has(MENU, 'aria-label={row.word}');
});

test("the bar's hooks are the queue's numbers and the element's clock", () => {
	has_all(BAR, [
		'class="now"',
		"data-playing={playing}",
		"data-track={on_bar.id}",
		"data-index={in_queue}",
		"data-tracks={of_queue}",
		"data-album={queue_key}",
		"data-position={Math.round(shown_at.position)}",
		"data-duration={Math.round(shown_at.duration)}",
		"data-place={place}",
		'class="progress"',
		'<i style:width=',
		'class="what"',
		"<strong>{on_name}</strong>",
		'class="at"',
		'class="clock"',
		'class="place"',
		'class="acts"',
	]);
	// the transports say what they do to a screen reader first (the lane reads
	// the `aria-label`s, never the glyphs)
	has_all(BAR, [
		'"Back 10 seconds" : "Previous track"',
		'"Forward 10 seconds" : "Next track"',
		'playing ? "Pause" : "Play"',
		"aria-label={stop_label}",
	]);
});

test("the corner's pills name the screen, and the door is one hold", () => {
	const DOOR = readFileSync(new URL("../../common/comps/ScreenDoor.svelte", import.meta.url), "utf8");
	has_all(DOOR, ['class="screen-marks"', 'class="screen-mark"', 'class="name"', "class:active=", "class:here"]);
	has_all(INDEX, ["<ScreenDoor ", "<Bar ", "const hold = screen_door()"]);
	// **and the pill is not drawn over the panel, nor while the bar has a door of
	// its own** (the owner, 2026-11-28, with the screenshot: the corner's
	// `▭ jokik_tajas` floating over the album's last row; and the owner's *"when
	// rilti doesn't have its player out"*, §7 C6). It is `position: fixed`, so
	// only the page can take it away: the bar says when its panel is up and when
	// it is on screen at all, and the corner is drawn only while both are false —
	// **and while the bar's own door row cannot be drawn** (a passive screen, or
	// two playing ones: audit row 3), because a door nowhere is worse than the
	// one the bar cannot carry yet.
	has_all(INDEX, [
		'{#if !player_open && (!on_air || !door || door.act === "card")}',
		"bind:open={player_open}",
		"bind:on_air",
		"bind:door",
	]);
});

/**
 * **The panel is the bar, expanded** (`docs/rilti.md` §5) — the owner's rule, and
 * the six things he counted on the panel this replaces: the record's name three
 * times, two transports, the clock and the place twice, a dead band, the corner's
 * fixed pill over the list, and the family player standing where a sheet's own
 * wave belongs.
 *
 * A surface's proof is its markup (there is no store to drive here: the numbers
 * are `@stores/bar`'s, held in `bar.test.js`): **one of each thing**, counted, so
 * a second copy is a red cell and not a screenshot.
 */
test("the panel is the bar expanded: one sleeve, one name, one clock, one transport", () => {
	const count = (re) => (BAR.match(re) || []).length;
	// **one of each** — the strip's row *is* the panel's head, so nothing it draws
	// may be written twice: the sleeve, the name, the reading's two numbers and the
	// three transport glyphs are each here once
	assert.equal(count(/<Cover /g), 1, "one sleeve");
	assert.equal(count(/<strong>\{on_name\}<\/strong>/g), 1, "the name once");
	assert.equal(count(/class="clock"/g), 1, "one clock");
	assert.equal(count(/class="place"/g), 1, "one place");
	assert.equal(count(/class="main"/g), 1, "one play/pause");
	// …and the family `Player` is gone from the sheet: the wave is the family's own
	// drawing — **the strip on the hand, the dial at the desk** (`docs/ui/rilti.md`
	// §11.1), one component in its own two poses, chosen once at mount by
	// `matchMedia` (the house's road) so a resize never re-poses a panel under a
	// finger — and the panel's layout follows that choice (`.now.desk`), not a
	// second media query
	assert.doesNotMatch(BAR, /from "@comps\/Player\.svelte"/);
	assert.doesNotMatch(BAR, /class="sheet-acts"|class="sheet-player"|class="shade"/);
	has_all(BAR, [
		'<Waveform',
		'pose="strip"',
		'pose="ring"',
		"on:seek={(e) => seek(e.detail)}",
		'window.matchMedia?.("(min-width: 40rem)")',
		"class:desk",
		".now.desk .queue {",
	]);
	// **the two clocks are the drawings' own ends** (§11.1): two `.end` spans in
	// `.wave` at both poses — the strip's grid ends on a hand, the dial's hollow at
	// a desk — so `wave.ends` reads two numbers wherever the panel is. Written
	// once per pose in the source (four), two drawn.
	assert.equal(
		count(/class="end(?: here)?"/g),
		4,
		"two clocks (one wears `.here`) in each of the two poses"
	);
	// **the one new press this slice adds** (§11.2): `＋ Play next` on every queue
	// row, a sibling of the row's play button, writing the store's own `queue_after`
	// through `play_next` — the same act the track menu's *Play next* has, and its
	// undo is the tail's ✕ one section down
	has_all(BAR, ['class="next"', 'aria-label="Play next"', "play_next(queued(track"]);
	// **one transport, and every glyph able to act**: no second acts row in the
	// sheet, no ■ at a screen (a screen keeps playing when the hand lets go, so its
	// row ends with the let-go)
	assert.doesNotMatch(BAR, /class="sheet-acts"/);
	has_all(BAR, ["{#if !strip}", "on:click={stop_bar}"]);
	// **the album's rows are the album page's rows**: the number cell, the meter in
	// it while that row is on (`Tracks.svelte`'s mark), the length tabular at the
	// right, and no hairline between rows fighting the panel's edges
	has_all(BAR, ['class="queue"', 'class="no"', 'class="title"', 'class="time"', "d={HEARD}"]);
	// the sheet's own door, in words, where the floating pill used to be
	has_all(BAR, ['class="toward"', "{door_name}"]);
});
