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
 *   `.rilti .lists > li`, `.lists .head .name`, `.lists .tracks li`,
 *   `.tracks li .title`, `.tracks li .moves`,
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
const COVER = read("./Cover.svelte");

const has = (src, shown) => assert.ok(src.includes(shown), `lost ${shown}`);
const has_all = (src, list) => list.forEach((one) => has(src, one));

test("the page still says which level it is on, and which tab", () => {
	has(INDEX, 'class="rilti"');
	has(INDEX, 'data-level={place.tab === "artists" ? level : place.tab}');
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

test("the playlists' rows: a name, its tracks, and each track's moves", () => {
	has_all(LISTS, [
		'class="lists"',
		'class="head"',
		'class="name"',
		'class="tracks"',
		'class="title"',
		'class="moves"',
		'class="no"',
		'class="what"',
	]);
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
		"<strong>{on_bar.title}</strong>",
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
});
