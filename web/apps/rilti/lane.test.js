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
 *   `.now .cover (img|.blank)`, `.now .progress [data-scrub][data-played]` (the
 *   wave's played fraction — the `<i>` hairline it replaced is gone).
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
/** **the bar's drawing is `ScreenRow`'s** (`docs/ui/rilti.dedup.md` §3, the
 *  owner's *bar too*): the lanes' hooks are the wrapper's, the band and the words
 *  are the row's. */
const ROW = read("../talebox/ScreenRow.svelte");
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
	has(ROW, "<Cover ");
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
	// **the played ink is the wave's own dash** (2026-12-03: the `<i>` hairline with
	// its `style:width` was the old fill, and it went with it). The band the lane
	// measures is the one holding the drawing, and the fraction it reads is the
	// strip's own `data-played` — one hook, in the wave's own scrub region.
	has_all(BAR, [
		'class="now"',
		"data-playing={playing}",
		"data-track={on_bar.id}",
		"data-index={in_queue}",
		"data-tracks={of_queue}",
		"data-album={queue_key}",
		"data-position={Math.floor(shown_at.position)}",
		"data-duration={Math.floor(shown_at.duration)}",
		"data-place={place}",
	]);
	has_all(ROW, [
		'class="progress"',
		'class="what"',
		"{row.title}",
		'class="at"',
		'class="clock"',
		'class="place"',
		'class="acts"',
	]);
	// the transports say what they do to a screen reader first (the lane reads
	// the `aria-label`s, never the glyphs)
	assert.match(
		ROW,
		/class="progress"[\s\S]{0,400}?<Waveform\b/,
		"the band the lane measures holds the wave whose dash is the played window",
	);
	has_all(BAR, [
		'"Back 10 seconds" : "Previous track"',
		'"Forward 10 seconds" : "Next track"',
		// the presentation's one act is a labelled press, not a glyph the lane has
		// to guess at (`aria-label={row.take}` — the fold's own words, handed over as
		// `take`, and drawn only where a dismiss can act). **No ■ stop**: a screen
		// keeps playing when this hand lets go, and the button that wrote it went
		// with the panel.
		"take: strip?.faint?.act ?? \"\"",
	]);
	has(ROW, "aria-label={row.take}");
	has(ROW, 'playing ? "Pause" : "Play"');
});

test("the corner's one mark is the door, and the bar hands it the question", () => {
	const DOOR = readFileSync(new URL("../../common/comps/ScreenDoor.svelte", import.meta.url), "utf8");
	has_all(DOOR, [
		'class="screen-marks"',
		'class="screen-mark"',
		'class="choice"',
		'class="name"',
		"class:active=",
		"class:here",
		"export const ask",
	]);
	has_all(INDEX, ["<ScreenDoor ", "<Bar", "const hold = screen_door()"]);
	// **the corner stands down while the bar is up, and the bar carries the
	// door** (the owner, 2026-11-28: the corner's `▭ jokik_tajas` floating over
	// the album's last row; and the owner's *"when rilti doesn't have its player
	// out"*, §7 C6). It is `position: fixed`, so only the page can take it away —
	// and **the bar is the one thing that stands it down**: `quiet={on_air}`. The
	// panel that used to be the other reason is retired (the owner, 2026-12-03),
	// so the mark is drawn on every page state the bar is not on. **The bar's >1
	// press is the corner's list** (`ask_screen`): one question, one list,
	// whichever door a hand reached for.
	has_all(INDEX, [
		"<ScreenDoor bar_h={on_air ? bar_h : 0} {hold} quiet={on_air}",
		"bind:on_air",
		"const ask_screen = () => corner?.ask()",
		"on_door={ask_screen}",
	]);
	assert.doesNotMatch(INDEX, /player_open/, "the player has no panel to be open any more");
});
