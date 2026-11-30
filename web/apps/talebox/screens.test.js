/**
 * **The room under *you*** (`docs/vidni.md` §7.1, §7.13, §7.14) — one list, drawn
 * from the one component both pages mount (`Screens.svelte`), and the row rules it
 * reads (`cue.js`).
 *
 * The owner's model (2026-11-27), which these cells hold:
 *
 * - a screen with something on it shows *what* it is playing, with **one**
 *   pressable control — play/pause — and **everything else on the row attaches**;
 * - a screen holding nothing is its name and where it rests, dimmer;
 * - this device's own sound is a row **only while it is detached**;
 * - attached, that screen's row *is* the bar — prev, play/pause, next, seek, and
 *   the let-go on the strip that says which screen — and the hand's own row is
 *   gone;
 * - the launcher's corner draws them all, home only the ones with something on.
 *
 * **The matrix** (`docs/vidni.md` §7.14), which is the other half of this file:
 * every pose a hand's room can be in has a *reachable* row here — a film, a bed
 * with and without a list, a still over each kind of bed, a screen holding
 * nothing, the hand's own sound, the first echo that has not landed, a screen that
 * went quiet, another hand's hold, an act in flight, a refusal, and the empty
 * room. The row *questions* are `cue.js`'s; this file is the reachability of the
 * surface — a state that only exists in a note about the design is the failure
 * these cells exist to prevent.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { compile } from "svelte/compiler";
import { room_source } from "../../common/stores/room_source.js";
import { strip_comments } from "../../lint_islands.js";
import { parse as parse_js } from "acorn";
import {
	active_of,
	channel_of,
	claim_said,
	holds_of,
	LANDING_SAID,
	over_said_of,
	press_of,
	press_of_row,
	QUIET_SAID,
	rest_cover_of,
	rest_of,
	room_pose,
	screen_at,
	title_of,
	transport_of,
	words_of,
} from "./cue.js";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const ROOM = read("./Screens.svelte");
const ROW = read("./ScreenRow.svelte");
const LIST = read("./screens_list.js");
const SHELL = read("./Shell.svelte");
const HOME = read("./Home.svelte");
/** **the row's own stylesheet** — every card the room draws is `ScreenRow.svelte`'s
 *  (4a's detached shapes, 4b's head and poses, `docs/ui/rilti.dedup.md` §3), so a
 *  cell about a row's ink reads it where it lives. */
const row_css = ROW.slice(ROW.indexOf("<style>"), ROW.indexOf("</style>"));
/** **the room's one list** (`docs/ui/rilti.dedup.md` §3): every screen is one keyed
 *  item of one `{#each}` and one `<ScreenRow>` call, the attached one first — so a
 *  cell about *the head* and a cell about *a detached row* read the same call, at
 *  its two halves of each prop. */
const ROWS = ROOM.slice(ROOM.indexOf("{#each drawn"), ROOM.indexOf("{/each}"));
/** **the row's shape per caller** — the two lines are assembled by a builder
 *  (`rows.js`), so a cell about `title`/`line`/`sleeve` reads it there and the
 *  room only hands it the facts its own folds own. */
const ROWS_JS = read("./rows.js");

const row = ({ bed = null, show = null } = {}) => ({ device: "kitchen", name: "Kitchen", bed, show });
/** where this hand's own sound's one call is — the header above names it in prose,
 *  so the search starts after that line */
const own_at = ROOM.indexOf('\n\t\t<ScreenRow\n\t\t\tshape="sound"', ROOM.indexOf("<div class=\"screens\""));

test("a screen holding something is a row; one holding nothing is a name", () => {
	// **paused is still *what it is playing***: a hand that paused a screen is owed
	// a play button, not a name — `active_of` is the other question (is a sound
	// coming out of it), and the glyph folds both
	assert.equal(holds_of(row({ bed: { record: "kama", playing: false } })), true);
	assert.equal(holds_of(row({ bed: { kind: "album", source: "kurji:x", playing: false } })), true);
	assert.equal(holds_of(row({ show: { record: "film", kind: "video", playing: true } })), true);
	assert.equal(holds_of(row({ show: { record: "note", kind: "note" } })), true, "a note is something on it");
	// nothing on either channel: the dim row
	assert.equal(holds_of(row()), false);
	assert.equal(holds_of(row({ bed: { playing: false, position: 0 } })), false);
	// and a row that is not even a row
	assert.equal(holds_of(null), false);
});

test("a film names itself; a still leaves the bed playing underneath", () => {
	const film = row({ bed: { record: "kama", playing: false }, show: { record: "film", kind: "video" } });
	assert.equal(channel_of(film).record, "film", "the film's own record and clock are the row's");
	// a picture or a note is not a film (`stage.js::exclusive_of`): the bed is what
	// is playing, and the row says so
	const still = row({ bed: { record: "kama", playing: true }, show: { record: "pic", kind: "raster" } });
	assert.equal(channel_of(still).record, "kama");
	// a lone record with no show at all is the bed too
	assert.equal(channel_of(row({ bed: { record: "kama", playing: true } })).record, "kama");
	// and a row with a list names the list
	const album = channel_of(row({ bed: { kind: "album", source: "kurji:x", index: 2 } }));
	assert.equal(album.source, "kurji:x");
	assert.equal(album.index, 2);
});

test("a row shows a glyph only where it can act: a still is words, not a clock", () => {
	// the same rule `@stores/bar::transport` keeps for the attached bar, off a row
	// (§7.3): a film's own toggle, or a bed that names a body
	assert.equal(transport_of(row({ bed: { record: "kama" } })), true);
	assert.equal(transport_of(row({ bed: { kind: "album", source: "kurji:x" } })), true, "a list is a body");
	assert.equal(transport_of(row({ show: { record: "film", kind: "video" } })), true, "a film carries its own");
	// **the owner's report** (2026-11-27: *"i've only just put a picture on the
	// screen"*): a photograph over a stopped room has nothing to play, pause or seek
	assert.equal(transport_of(row({ show: { record: "pic", kind: "raster" } })), false);
	assert.equal(transport_of(row({ show: { record: "note", kind: "note" } })), false);
	assert.equal(transport_of(row()), false);
	// …and the row draws no glyph for it: a control that cannot act is not a control
	assert.equal(press_of(row({ show: { record: "pic", kind: "raster" } })), null);
	assert.equal(press_of(row()), null);
	// while a picture over a *playing* bed keeps the bed's glyph — the music is still
	// there to pause (`bar.js::transport`'s rule, the same one)
	assert.deepEqual(
		press_of(row({ bed: { record: "kama", playing: true }, show: { record: "pic", kind: "raster" } })),
		{ verb: "pause", film: false },
	);
});

test("the row's second is the door's, and `null` while the row is words", () => {
	// **one gate for *a still is words, not a clock*** (§7.3) — the same rule as the
	// glyph's (`transport_of`), asked as a clock, so no surface re-spells it
	const now = 10_000;
	const film = row({ show: { record: "film", kind: "video", position: 12, playing: true, sampled_at: now - 4_000 } });
	assert.equal(screen_at(film, now), 16, "a film's own second, extrapolated on this page's clock");
	assert.equal(
		screen_at(row({ bed: { record: "kama", position: 30, playing: false, sampled_at: now } }), now),
		30,
		"a paused bed is its own number",
	);
	assert.equal(screen_at(row({ bed: { kind: "album", source: "kurji:x" } }), now), 0, "a list bed has a second — its start");
	// a picture, a note, or nothing at all is words: no second, and **not** the
	// zeroth one (a stopped film at its start has a second that is zero)
	assert.equal(screen_at(row({ show: { record: "pic", kind: "raster" } }), now), null);
	assert.equal(screen_at(row({ show: { record: "note", kind: "note" } }), now), null);
	assert.equal(screen_at(row(), now), null);
});

test("the row's one glyph is that screen's transport, never a cast", () => {
	// a film: its own toggle (`present_toggle`), because the bed is paused under it
	assert.deepEqual(press_of(row({ show: { record: "film", kind: "video", playing: true } })), {
		verb: "present_toggle",
		film: true,
	});
	// a paused film is still the film's toggle: pressing it plays the film again
	assert.deepEqual(press_of(row({ show: { record: "film", kind: "video", playing: false } })), {
		verb: "present_toggle",
		film: true,
	});
	// music playing → pause; music held → play (the same row, one glyph)
	assert.deepEqual(press_of(row({ bed: { record: "kama", playing: true } })), { verb: "pause", film: false });
	assert.deepEqual(press_of(row({ bed: { record: "kama", playing: false } })), { verb: "play", film: false });
	// nothing on it: there is nothing to press, and the row is the door anyway
	assert.equal(press_of(row()), null);
});

test("a screen holding nothing leads with its name and tails with where it rests", () => {
	// the owner: *"do we have any other info than just an id?"* — an idle row said
	// an id on its own and read as nothing. The **name leads** now, because the name
	// is the whole of what there is to choose between, and the rest is the quiet tail
	assert.equal(rest_of("gear"), "the gear");
	assert.equal(rest_of({ kind: "album", source: "kurji:x" }), "an album");
	assert.equal(rest_of({ kind: "playlist", source: "playlist:p" }), "a playlist");
	assert.equal(rest_of({ kind: "reel", source: "kurji:r" }), "a reel");
	// **a record's id is not a name**: a pin of one record says what kind of thing it
	// is (`cue.test.js` holds the rule; this is what the card's `home:` prefix reads)
	assert.equal(rest_of({ record: "kama", kind: "audio" }), "a sound");
	assert.equal(rest_of(undefined), "the gear", "an idle this build cannot read is the gear");
	// the row's two ends: the family's screen mark and the name leading, the rest as
	// the tail — the mark drawn, never typed. **The markup moved to
	// `ScreenRow.svelte`** (4a), and the two lines to its builder (`rows.js`): a
	// *location* change, and the id stays the handle a press and a reader get
	// (`Cast to <id>`), never the glass (the owner, 2026-11-29: *"only show the
	// screen name if its not an id"*). A screen holding something says what the
	// screen says; one holding nothing says the name it was given, which the room
	// hands over as `shown_name_of` and the builder only carries.
	assert.match(
		ROWS_JS,
		/title: holding \? \(words\.strong \?\? ""\) : name/,
		"the reading's own word on the head, the given name on a row",
	);
	assert.match(ROOM, /name: shown_name_of\(row\)/, "an id is a handle, never glass");
	assert.doesNotMatch(ROWS_JS, /name_of|shown_name_of/, "a builder reaches for no name of its own");
	// **one row draws two lines, not four classes**: the strong line is whatever the
	// row has to name and the faint one is the rest (4b: `.where`/`.rest` were the
	// sentence rows' own shapes, and one layout has one spelling)
	assert.match(ROW, /<strong title=\{row\.title \?\? ""\}>\{row\.title \?\? ""\}<\/strong>/);
	assert.match(ROW, /<span title=\{faint\}>\{faint\}<\/span>/);
	assert.doesNotMatch(ROW, /class="(where|rest|what)" title=\{\w+\}/, "no row carries a second label's own class");
	// **a screen holding nothing tails with where it rests** — the only branch the
	// builder's two lines have, and it is the roster's own question (`holds_of`),
	// asked once per row and handed over as `holding`
	assert.match(ROWS_JS, /line: holding \? \(words\.faint \?\? ""\) : idle/);
	assert.match(ROOM, /idle: rest_of\(row\.idle\)/);
	assert.match(ROOM, /\{@const holding = holds_of\(row\)\}/, "one ask, two lines");
});

test("a detached card is the door, and a row's transport is three glyphs, dimmed where they cannot act", () => {
	// **the door is a sibling under everything the row draws** (the pill's own
	// shape) — **on a row that has one** (the owner, 2026-11-30, of a detached card:
	// *"it should still behave the same clicking anywhere but the controls
	// attaches"*, of the hand's own row: *"full control over seek"*): a detached
	// screen's wave, words and readings fall through to it, so aiming at the screen
	// attaches and every glyph keeps its own press. The attached head and this hand's
	// own sound have no body door (`class:doored` is drawn from `attach` alone), so
	// there their wave is a seeker. **The markup is `ScreenRow.svelte`'s** (4a) — a
	// *location* change: the row's door says `take`, and the room takes the device its
	// item is on.
	assert.match(ROW, /<button\s*\n?\s*class="door"[\s\S]{0,200}?dispatch\("take"\)/);
	assert.match(ROW, /class:doored=\{!!row\.attach\}/, "only a row with an attach door lets the ink through");
	assert.match(ROOM, /on:take=\{\(\) => hold\.take\(row\.device\)\}/, "…and the head's card is no door at all (it draws none)");
	assert.match(
		row_css,
		/\.screen\.doored \.wave \{[^}]*pointer-events: none/,
		"the ink falls through to the door — where there is a door",
	);
	// …and nowhere else: the wave is a real surface, or the hand could not scrub
	const layer = row_css.slice(row_css.indexOf("\n\t.wave {"));
	assert.doesNotMatch(layer.slice(0, layer.indexOf("}")), /pointer-events/, "the wave is nobody's door");
	// …and **the transport is a fixed shape** (the owner, 2026-11-29: *"for the rows
	// make them so the next/prev buttons don't hide but look disabled"*): back,
	// play/pause, next, in the pill's order — and a glyph whose flag is false is
	// `disabled` rather than absent, so no row changes shape when a screen stops
	// being able to act (§7.3's gate is still the store's: `press_of` says *nothing
	// to press*, and the row draws that as a dimmed glyph, not as a hole)
	assert.equal((ROW.match(/class="go"/g) ?? []).length, 4, "three transports, and the row's one door");
	assert.match(ROW, /disabled=\{!row\.prev\}/);
	assert.match(ROW, /disabled=\{!row\.toggle\}/);
	assert.match(ROW, /disabled=\{!row\.skip\}/);
	assert.match(ROW, /on:click=\{\(\) => dispatch\("prev"\)\}/);
	assert.match(ROW, /on:click=\{\(\) => dispatch\("toggle"\)\}/);
	assert.match(ROW, /on:click=\{\(\) => dispatch\("skip"\)\}/);
	assert.match(row_css, /\.go\[disabled\] \{[^}]*opacity/, "a glyph with nothing to do holds no press and dims");
	assert.match(ROOM, /on:toggle=\{\(\) => \(here \? bar_toggle\(\) : press\(row, "toggle"\)\)\}/, "the room's press is that screen's transport");
	assert.match(row_css, /\.go \{[^}]*z-index: 2/);
	// **nothing else is a press on a row**: the card's door, the three transport
	// glyphs, and the row's one door glyph. **The head's presses are the row's now**
	// (4b, `docs/ui/rilti.dedup.md` §3): the two strips under the bar went with the
	// pill, so the room draws no button of its own — every press in the room is this
	// component's, and every verb comes back as an event. **4b's five buttons became
	// four**: a detached screen's card is the door, the sentence rows draw the same
	// three glyphs as any other row, and the release and the cast are one door.
	// **the room's own branch of the row**, not the panel's or the bar's: the one
	// component draws three surfaces now (the owner's *bar too*), so this cell reads
	// the card's half of `ScreenRow` — from its room `{:else}` to the stylesheet.
	const room_row = ROW.slice(ROW.indexOf('\n\t\tclass="screen"'), ROW.indexOf("\n<style>"));
	const buttons = ((ROOM + room_row).match(/<button/g) ?? []).length;
	assert.equal(buttons, 5, "the card's door, three glyphs, the row's one door");
	assert.doesNotMatch(ROOM, /<button/, "the room draws no press itself");
});

test("a detached row's ends are the fold's, at its own device, without attaching", () => {
	// **the owner, 2026-11-29** on the row's transport: *"if we're putting the
	// next/prev buttons and its technically able to do so even while detached don't
	// make them disabled.. it reads broken... its clearly on a playlist and the
	// buttons are there already stealing screenspace so let me activate them"*. So a
	// row's ←/→ are not a second rule: they are `@stores/press::press_act`'s, on the
	// state one row folds into (`cue.js::press_of_row`) — the same fold the bar
	// presses with (`hand.js::bar_act`) — and the glyphs stand enabled exactly where
	// that fold answers.
	const list = row({ bed: { kind: "album", source: "kurji:x", index: 2, position: 5, playing: false } });
	assert.deepEqual(press_of_row(list, "skip", { of: 9 }), { do: "skip", index: 3 }, "the next item");
	// **the owner's ten-second rule**: inside a song's first ten seconds ← is the
	// item before; past them it is this song's own `0:00`
	assert.deepEqual(press_of_row(list, "prev", { of: 9 }), { do: "skip", index: 1 });
	assert.deepEqual(
		press_of_row({ ...list, bed: { ...list.bed, position: 30 } }, "prev", { of: 9 }),
		{ do: "start", channel: "bed" },
	);
	assert.equal(press_of_row(list, "skip", { of: 0 }), null, "a list this page has not read names no next item");
	// a film's ends are its own ±10 s (its unit is the second, §7.3)
	const film = row({ show: { record: "film", kind: "video", position: 20, duration: 600, playing: false } });
	assert.deepEqual(press_of_row(film, "skip", { of: 0 }), { do: "step", seconds: 10 });
	assert.deepEqual(press_of_row(film, "prev", { of: 0 }), { do: "step", seconds: -10 });
	// …and `null` where the screen has nothing to press: the still's words, not a
	// transport (the gate is `transport_of`'s, §7.3)
	assert.equal(press_of_row(row({ show: { record: "pic", kind: "raster" } }), "toggle"), null);
	// **the room draws the fold's flags and presses with the fold** — the send is
	// `cast` at the row's own device, the road a screen this hand is not attached to
	// already had; a row's ends never claim, attach or move the hand (§7.2)
	assert.match(ROOM, /prev: here \? \$bar\.transport : !!press_of_row\(row, "prev", \{ of: of_of\(row\) \}\)/);
	assert.match(ROOM, /skip: here \? head_skip : !!press_of_row\(row, "skip", \{ of: of_of\(row\) \}\)/);
	assert.match(ROOM, /toggle: here \? \$bar\.transport : !!press_of_row\(row, "toggle"\)/);
	assert.match(ROOM, /const act = press_of_row\(row, verb, \{ of: of_of\(row\) \}\)/);
	assert.match(ROOM, /cast\(row\.device, name, \{ row, \.\.\.extra \}\)/);
	const press = ROOM.slice(ROOM.indexOf("function press(row, verb)"), ROOM.indexOf("</script>"));
	assert.doesNotMatch(press, /\battach\(|\bclaim\(|send_current|send_named/, "a row's ends do not attach");
});

test("the head, the poses and this hand's own sound are the one component", () => {
	// **the plan's invariant** (`docs/ui/rilti.dedup.md` §3, 4b): the bar you hold and
	// the row you press are the same markup with a mark added — so no state change
	// can move a word, a clock or a wave. One call honours a pose, one honours this
	// hand's own sound (the row with no screen), and which row it is is a prop — never
	// a second file to drift from the first
	assert.match(ROOM, /<ScreenRow\s*\n\t*shape="sound"/, "this hand's own sound is the same row");
	assert.match(ROW, /export let shape = "screen"/);
	assert.match(ROW, /class:on=\{ident\.ink === "accent"\}/, "the mark is the door's, in the accent");
	assert.match(row_css, /\.go\.on \{[^}]*color: var\(--serration\)/);
});

test("one list, one call: the attached screen is a row in the room's own each", () => {
	// **the owner, 2026-11-30**: *"why is the peaks re-doing its animation on
	// attach/detach? there's more simplification here we haven't done"* — because the
	// attached screen was drawn **twice, in two branches**: the head's `{#if}` and its
	// own row in the roster. Attaching moved it between them, so Svelte destroyed one
	// component and created another, `Waveform` mounted afresh and its intro ink
	// replayed. One keyed `{#each}` over every screen, one `<ScreenRow>`, `here` as a
	// prop: a keyed item whose key has not changed keeps its component, so the wave
	// keeps its element across the flip.
	//
	// **No DOM is mounted in this lane** (source and folds, no jsdom), so the element's
	// survival is not measured here: what is pinned is the shape that makes it true —
	// one list, one call in it, the attached device first, and no second site in the
	// compiled output where a screen could be created.
	const list = ROOM.slice(ROOM.indexOf('<div class="screens"'), ROOM.indexOf("<style>"));
	assert.equal((list.match(/\{#each /g) ?? []).length, 1, "one list");
	assert.match(list, /\{#each drawn as row \(row\.device\)\}/, "keyed by the device: a screen keeps its item");
	assert.equal((ROWS.match(/<ScreenRow/g) ?? []).length, 1, "one call inside it");
	assert.ok(list.indexOf("{/each}") < list.lastIndexOf("<ScreenRow"), "…and this hand's own sound is outside it");
	assert.match(ROWS, /device: row\.device,/, "…about the screen its item is");
	assert.match(ROWS, /\{@const here = String\(row\.device\) === attached\}/, "the head is the item whose device is the attachment");
	assert.match(ROWS, /shape=\{here \? "read" : "screen"\}/, "…and which row it is is a prop, so attaching changes no row's identity");
	assert.match(ROWS, /on:seek=\{\(e\) => bar_seek\(e\.detail\)\}/, "and the wave's seek is the reading's");
	// **and only the screen this hand is on may ask for a second**: a `seek` names a
	// body's second, and a hand not on that screen cannot write one — so a detached
	// row's wave is `seekable: false` (the peaks, the head and the clock stay; the
	// owner: *"you can remove the inert scrubber on detached rows but keep the peaks
	// and position of current track on that detached row"*)
	assert.match(ROWS, /seekable: false,/);
	assert.doesNotMatch(ROWS, /on:seek=\{\(e\) => here && bar_seek/);
	// **one `new ScreenRow` for a screen**: the list's item is the only place a screen
	// can be mounted, so no branch is left that could mount it twice (the old head was
	// a second one — the remount the owner saw)
	const code = compile(ROOM, { generate: "dom", filename: "Screens.svelte" }).js.code;
	assert.equal((code.match(/new ScreenRow\(/g) ?? []).length, 2, "the item, and this hand's own sound");
});

test("a row is a sample, two lines, and a thumb's height", () => {
	// the clock is the one gate (`cue.js::screen_at`, over `cue_age.js::row_at`) on
	// the page's own tick, never a stream — one spelling with `playing_on`
	assert.match(ROOM, /^\t\tscreen_at,$/m, "the room asks the door for its row's clock");
	assert.match(ROOM, /from "\.\/cue\.js"/);
	// **and the tick has to be *said*** (the owner, 2026-11-28: *"the clock for
	// detached screens isn't updating opportunistically like an attached one"*):
	// Svelte's dependency analysis cannot see a `now` read inside a helper, so the
	// row's clock and its wave take the tick as an argument — otherwise the row is
	// drawn once and never moves while an attached bar (republished by the claim
	// every second) does.
	assert.doesNotMatch(ROOM, /\bat_of\b/, "no local gate: the row asks `screen_at` and gets null while it is words");
	// **and the reading itself is the house's played second** — `cue.js::clock`,
	// the one the claimed bar and the strip draw, so a row and a bar cannot read a
	// second apart. The local `clock_of` this file kept is gone: it was one of the
	// six spellings, and a copy is the way they drifted.
	assert.match(ROOM, /import \{[^}]*\bclock\b[^}]*\} from "\.\/cue\.js"/);
	// **the row's clock is handed over as the fold's own word** (4a, a *location*
	// change): the room still spells `screen_at` on `now`, and the row draws the
	// string it was given — so the tick is said where the expression is drawn
	assert.match(ROOM, /clock: here \? head_clock : transport_of\(row\) \? clock\(screen_at\(row, now\)\) : ""/);
	assert.match(ROW, /\{#if row\.clock\}<span class="clock">\{row\.clock\}<\/span>\{\/if\}/);
	assert.match(ROOM, /position: screen_at\(row, now\) \?\? 0/, "the wave's head is the row's second");
	assert.match(ROOM, /setInterval\(\(\) => \(now = Date\.now\(\)\), 1000\)/);
	assert.match(row_css, /\.top \{[^}]*min-height: 44px/, "a row is a thumb's target");
	assert.match(row_css, /\.what strong \{[^}]*text-overflow: ellipsis/, "a name never wraps the row");
	// **the words are the elastic part, the wave is the floor**: no graphic takes a
	// name's width, which is the row the owner called ugly
	assert.match(row_css, /\.what \{[^}]*flex: 1 1 auto/);
	assert.match(row_css, /\.wave \{[^}]*flex: 0 0 auto/);
	// **one card in every state** (4b): a screen holding nothing is told apart by its
	// words and its dimmed glyphs, not by a card of its own — `.idle`/`.pose` were the
	// two shapes the row used to draw, and their rules went with the shapes
	assert.doesNotMatch(row_css, /\.screen\.(idle|pose)\b/, "one row, so one card's rules");
	assert.match(row_css, /\.go\[disabled\] \{[^}]*opacity: 0\.3/, "a screen holding nothing keeps the glyphs, dimmed");
	assert.match(row_css, /\.screen \{[^}]*border: 1px solid var\(--border\)/, "a row is a card, not a faded wash");
	// **the words are the list owner's**: a row asks `items_of`/`facts_of`, it never
	// fetches a catalogue of its own
	assert.match(LIST, /import \{ items_of \} from "@stores\/screens"/);
	assert.match(LIST, /await items_of\(\{ kind: chan\.kind, source: chan\.source \}\)/);
	assert.match(LIST, /facts_of\(record\)/);
	assert.doesNotMatch(LIST, /fetch\(|fetchJson|\/rilti\/shelf|\/kurji\//);
	// **a lone record has no by-line, and the column is deleted, not faked**: the
	// facts door's `Facts` has never carried an `artist` (or an `album`), and the
	// roster's row vocabulary carries no name either, so `facts?.artist` was a
	// read of a field that does not exist — a permanently empty word. The row
	// shape keeps `by` (a list's own title still fills it above).
	assert.match(LIST, /const out = \{ title: "", by: "", place: ""/);
	assert.doesNotMatch(LIST, /facts\?\.artist/, "the empty column stays deleted");
});

test("a row that leaves leaves at once: no guest holds the list's box", () => {
	// **the bug this cell exists for** (`#268`, the owner's 17.78 s of home at 60
	// fps): the attach at 6.567 s put the bar where the row was **in one frame** —
	// and the row stayed, at full ink, for ten more (n=395…404): 86 px tall, 8 px
	// under the bar, so every strip below the room stood **122 px** below where it
	// had been (and **93 px** below where it settles) until the row went at
	// 6.750 s. The only thing fading was the wave inside it, because only the wave
	// wore the guest (`@utils/dip`'s 170 ms — 10.2 frames at 60 fps).
	//
	// **why a fade held a box**: Svelte 4 removes a keyed `{#each}` item with
	// `outro_and_destroy_block` (`svelte/internal/each.js`), which keeps the item's
	// DOM *in the flow* until every pending outro inside it ends. So an `out:` on
	// any element of a row is a layout decision, not an ink one — and the row's box
	// is the list's. The bar the row becomes is an `{#if}`, which Svelte removes at
	// once (`if_block.$destroy()`, no `outro_and_destroy_block`), so the room's two
	// surfaces are both **cuts** and the state change is one frame. The compiled
	// surface is what runs, so the compiled surface is what is checked. **The item's
	// markup is `ScreenRow.svelte`'s now** (4a) — a *location* change, and both are
	// read so an `out:` added to either is caught
	for (const [file, src] of [
		["Screens.svelte", ROOM],
		["ScreenRow.svelte", ROW],
	])
		assert.doesNotMatch(
			compile(src, { generate: "dom", filename: file }).js.code,
			/create_out_transition/,
			`${file} plays no out: an item's outro holds its box`,
		);
	// …and the rule in the markup, where a person adds one back
	assert.doesNotMatch(
		ROOM.slice(0, ROOM.indexOf("<style>")) + ROW.slice(0, ROW.indexOf("<style>")),
		/\bout:\w+/,
		"a row's ink never waits on the layout",
	);
	assert.match(ROW, /<span class="wave" aria-hidden="true">/, "the face is drawn for the arrangement it has");
	// **the bar's face still leaves as ink**: its host is `@comps/SoundPill`, whose
	// `wavebox` is inside an `{#if}` block — an outro there costs no layout, which is
	// the whole difference between the two surfaces
	assert.match(read("../../common/comps/SoundPill.svelte"), /<div class="wavebox" out:dip>/);
});

test("a clock the room draws never changes width as it counts", () => {
	// **measured, `#268`**: the bar's play/pause was pressed four times (n=723,
	// 773, 848, 954) and the clock's ink box was `(1315, 543, 1348, 555)` in the
	// frames either side of every one — `0:28` → `0:23`, a head → a total, and no
	// pixel moved, because a clock is tabular. Without the rule the number would
	// breathe once a second and take the row's right-hand column with it: the clock
	// is `flex: 0 0 auto` at the end of both surfaces, so its width is its place.
	// The two poses carry it — the row's and the pill's — and the second is the one
	// a rewrite would forget.
	assert.match(row_css, /\.clock \{[^}]*font-variant-numeric: tabular-nums/);
	assert.match(
		read("../../common/comps/SoundPill.svelte"),
		/\.clock \{[^}]*font-variant-numeric: tabular-nums/,
		"the bar's clock is the same width at every second",
	);
});

test("a row says what is up over the sound, and what kind of thing it is", () => {
	// **the second line**, in the order the door keeps: *what is happening*, then
	// *what is it*, then *who* — the row hands `cue.js::words_of` its facts and
	// neither joins nor orders them itself (the owner: *so many things that have
	// different answers for the same godamn thing*)
	const words = ROOM.slice(ROOM.indexOf("const words_of_row"), ROOM.indexOf("const peaks_of_row"));
	assert.match(words, /words_of\(\{/);
	assert.match(words, /title: word\(row, "title"\)/);
	assert.match(words, /by: word\(row, "by"\)/);
	assert.match(words, /place: word\(row, "place"\)/);
	assert.match(words, /held: held_said_of\(row, row\.device, me\(\), now\)/, "and who else is driving it");
	assert.doesNotMatch(words, /\.join\(" · "\)/, "the join is the door's, never the room's");
	// **the strong word** is the title, or the kind where a title would say nothing —
	// and it reaches the card as the fold's own line (4b: `title_of_row` was a third
	// call of the same words door per row per tick; the fold asks it once)
	assert.match(ROWS_JS, /title: holding \? \(words\.strong \?\? ""\) : name/);
	assert.equal(title_of(row({ show: { record: "pic", kind: "raster" } }), "tavla_f953e2a2.png"), "a picture");
	// **a sleeve only where a door can answer** (`cue.js::poster_of`), and the room
	// never asks a note's id at kurji's facts door (`chunk_owned`). **The sleeve is
	// the words door's answer** (the owner, 2026-11-29: *"detached and attached rows
	// have different answer for what the cover should be"* — and *"for the picture
	// its correct for the cover to show the picture"*): one expression for every row,
	// the picture first, so the attached card cannot wear another one
	assert.match(ROWS_JS, /sleeve: words\.cover \?\? ""/, "the sleeve is the row's");
	assert.match(LIST, /!chunk_owned\(chan\.kind\) \? await facts_of\(record\) : null/);
	// …and where there is no transport the row draws no seeker: words, not a clock.
	// **The gate is the caller's and the row draws the props** (4a, a *location*
	// change): no transport, nothing handed over, nothing drawn
	assert.match(ROOM, /clock: here \? head_clock : transport_of\(row\) \? clock\(screen_at\(row, now\)\) : ""/);
	assert.match(ROOM, /wave: here\s*\n\t*\? bar_wave\s*\n\t*: transport_of\(row\)/, "the detached row's floor is gated by the fold");
	assert.match(ROW, /\{#if row\.clock\}<span class="clock">/);
	assert.match(ROW, /\{#if row\.wave\}\s*\n\t*<span class="wave"/);
});

test("a screen playing a list wears the record the list resolved", () => {
	// **the owner's defect**: a screen playing an album wore no sleeve. A bed that
	// names a *list* carries `{kind, source, index}` and no `record`
	// (`slepau/chunk/src/db/cue.rs:339-341`), so `words_of`'s record fell through to
	// nothing and `poster_of` was never asked — while the resolved item's id was
	// already in hand (`screens_list.js:58`) and the device page was already drawing
	// that same item (`screen.js:1455-1475`). The room hands the door the id now, so
	// the row and the screen it describes cannot disagree.
	const words = ROOM.slice(ROOM.indexOf("const words_of_row"), ROOM.indexOf("const peaks_of_row"));
	assert.match(words, /id: word\(row, "record"\)/, "the resolved item's id reaches the words door");
	const bed = { kind: "album", source: "Mira Vane/Night Ferry", index: 1, position: 12, duration: 200, playing: true };
	// …and the door turns it into the record's own rung (`@utils/media::poster_at`,
	// the one URL a record's picture lives at — a pure function of the id)
	assert.equal(
		words_of({ row: row({ bed }), words: { title: "Second", record: "n2" }, id: "n2" }).cover,
		"/kurji/kurji/n2?type=image/webp&max=500_2&ss=1",
		"the item's own picture",
	);
	assert.equal(
		words_of({ row: row({ bed }), words: { title: "Second" } }).cover,
		"",
		"without the id there is nothing to join a key to — the old answer, and why the row was bare",
	);
	// **a note is still chunk's** (`cue_read.js::poster_of`'s gate): the new id path
	// must not start asking kurji for a record it can only refuse
	assert.equal(
		words_of({ row: row({ bed }), words: { title: "Second", record: "n2", kind: "note" }, id: "n2" }).cover,
		"",
	);
});

test("a screen resting on a list wears the list's sleeve", () => {
	// **the other half of the same defect**: `rest_cover_of` answers a list's idle
	// with `""` by construction (`cue_read.js:698-702` — the wire carries the
	// reference, never its items), so an album, a playlist or a reel at rest drew no
	// picture at all. `@stores/lists::list_cover_of` resolves it (cached per
	// `kind:source`, one ask per list for the page's life), and the room hands the
	// fold its own copy of that cache — so a late answer is one repaint, and a
	// repaint is a cache read rather than the first ask.
	const fold = ROOM.slice(ROOM.indexOf("const rest_sleeve_of"), ROOM.indexOf("const peaks_of_row"));
	assert.match(fold, /rest_cover_of\(row\.idle\) \|\| list_cover_of\(home_of\(row\.idle\), covers\)/);
	assert.match(ROOM, /rest_cover: rest_sleeve_of\(row, \$list_covers\$\)/, "the row gets the resolved sleeve");
	assert.match(
		ROOM,
		/import \{ list_cover_of, list_covers\$ \} from "@stores\/lists"/,
		"the sleeve's owner is the list's store, not a second catalogue",
	);
	// a record's own idle never reaches the store (the `||` is the door's answer
	// first), and the gear is no list and no sleeve at all
	assert.notEqual(rest_cover_of({ record: "kama_tulip", kind: "audio" }), "");
	assert.equal(rest_cover_of("gear"), "");
});

test("a record's facts are the store's ask, never a fetch of the room's own", () => {
	// **one ask per record per page session** (`@stores/facts`): the room draws a
	// bed, a show and a pin out of the same facts, and a drawing a newest row
	// cancelled is re-driven (`screen.js::draw_bed`) — so the read goes through the
	// store that keeps the session's answer and joins the asks in flight, the door
	// the card's own name already asks (`sound.js::ask_name`). A `fetch` beside it
	// was a second door for one record, and a refusal the page then forgot.
	const STORE = strip_comments(room_source());
	assert.doesNotMatch(STORE, /kurji\/\$\{[^}]+\}\/facts/, "the facts door is the store's to open");
	assert.match(STORE, /import \{ facts_of \} from "\.\/facts\.js"/, "the store is the room's one way in");
	assert.match(STORE, /const facts = await facts_of\(record\)/, "and the truth read is its answer");
});

test("the room's bar draws the two channels, and the file name leaves by the fold", () => {
	// **§12.8, B5**: the head's two words are `cue.js::words_of`'s — the loud
	// channel's word over the other channel's phrase, never the presentation's
	// file name, because `$bar.title`/`$bar.id` are the **transport's** record now
	// (`cue.js::channels_of`). The room hands the door the facts its layout draws:
	// the bar's artist and place ride this line because this head has no `.at`
	// place of its own (rilti's bar does, and passes neither).
	assert.match(
		ROOM,
		/\$: bar_words = words_of\(\{\s*bar: \$bar,\s*screen: screen_name,\s*pose,\s*by: \$bar\.artist,\s*place: \$bar\.place,?\s*\}\)/,
	);
	assert.doesNotMatch(ROOM, /present_said_of\(\$bar\.present/, "the phrase is the fold's, never a second call");
	// **one head**: the attached screen's own row when the roster has it, the bar's
	// two words for the beat before it — and **the row's strong is the screen's own
	// word**, not the page's richer reading (the owner, 2026-11-29)
	// **one head**: the attached screen's own row when the roster has it, the bar's
	// two words for the beat before it — and **the row's strong is the screen's own
	// word**, not the page's richer reading (the owner, 2026-11-29). **A pose is that
	// same row with one sentence** (4b): its name is the strong line and the sentence
	// the faint one, so the two lines are always these two cells
	assert.match(
		ROOM,
		/\$: head_words = \{\s*\n\t*\.\.\.\(ours_row \? words_of_row\(ours_row\) : bar_words\),/,
	);
	assert.match(ROOM, /\$: head_words = \{[\s\S]{0,200}?strong: screen_name, faint: head_said/, "a pose: the name over its one sentence");
	assert.match(ROWS_JS, /line: holding \? \(words\.faint \?\? ""\) : idle/);
	// **the sleeve is the row's, attached or not** (the owner, 2026-11-29: *"detached
	// and attached rows have different answer for what the cover should be"*): one
	// expression, the picture of the record the row names — the screen's own row, in
	// the same list, so the attached card cannot get a presentation's sleeve where a
	// detached row gets the bed's
	assert.match(ROWS_JS, /sleeve: words\.cover \?\? ""/, "the sleeve is the row's");
	assert.doesNotMatch(ROOM, /sleeve: here \?/);
	// **the retired joins are gone**: no surface builds its own ` · ` line
	assert.doesNotMatch(ROOM, /\$: bar_(sub|said|faint) =/);
});

test("one sound is one row: the screen's bar, or this hand's own", () => {
	// **the room's head is the attachment's** (`cue.js::room_pose`): attached, the
	// screen's bar; detached, this hand's own sound — and never both
	assert.match(ROOM, /\$: pose = room_pose\(attached, \{ echo: \$bar\.remote, quiet \}\)/);
	assert.match(ROOM, /\$: attached = \$bar\.remote \? String\(\$bar\.device \?\? ""\) : String\(\$attached\$ \?\? ""\)/);
	assert.match(ROOM, /\{#each drawn as row \(row\.device\)\}[\s\S]*?<ScreenRow/);
	// …and this hand's own row **stays drawn while attached** (the owner: *"if the
	// palm is playing a song we shouldn't hide the palm's row when attached … it
	// makes the user think that nothing was playing locally"*): the gate is the
	// element's own body, never the pose — and never `$bar`, which attached is the
	// screen's record (`bar.js:758`)
	assert.match(ROOM, /\$: held = !!\$sound\.src/);
	assert.doesNotMatch(ROOM, /\$: held = pose ===/);
	assert.match(ROOM, /\{#if held\}/);
	// **the other screens' rows do not draw a pill**: one wave, three glyphs, one door
	assert.match(ROWS, /<ScreenRow/);
	assert.doesNotMatch(ROOM, /<SoundPill/, "the room mounts no pill: every row is `ScreenRow`");
});

test("the room's head is one of four poses, and every one of them is drawn", () => {
	// **the matrix** (§7.14), as the surface can reach it: `own` (the hand's own
	// sound), `bar` (the screen's reading), `landing` (a screen picked a beat ago
	// whose first echo has not landed) and `quiet` (a screen that went silent under
	// the hand). The pure fold is `cue.test.js`'s; this is that each pose has a row
	assert.deepEqual(
		[room_pose(""), room_pose("tv", { echo: true }), room_pose("tv"), room_pose("tv", { quiet: true })],
		["own", "bar", "landing", "quiet"],
	);
	// `landing` and `quiet` share one row with the reading: the screen's name, one
	// sentence, the release — the **same** `ScreenRow` call, its two lines chosen by
	// the pose (4b, §3: two markup branches and a separate `.strip` block became one row)
	const head = ROWS;
	assert.match(ROOM, /\$: head_said =\s*\n\t*pose === "bar"\s*\n\t*\? \$bar\.blank/);
	assert.match(head, /row=\{here \? row_of_read\(facts\) : row_of_screen\(facts\)\}/, "a pose is one sentence in the same row");
	assert.match(ROOM, /: pose === "quiet"\s*\n\t*\? QUIET_SAID\s*\n\t*: LANDING_SAID/);
	assert.equal(LANDING_SAID, "waiting for the screen…");
	assert.equal(QUIET_SAID, "The screen went quiet.");
	// **never the palm's own song under an attached screen**: the hand's own row is
	// `pose === "own"` and nothing else (the bug: a hand that had just pressed
	// *attach* saw its own last track for as long as the box took to answer)
	const sentence = ROOM.slice(ROOM.indexOf("$: head_said"), ROOM.indexOf("$: head_door"));
	assert.doesNotMatch(sentence, /<SoundPill|\$bar\.(src|under|palm)/, "the head's sentence is the screen's");
	// …and the release is the one press all of them keep, as the screen's own door
	assert.equal((head.match(/<ScreenRow/g) ?? []).length, 1, "landing, quiet and the reading are one row");
	// **the release is one field** (4b): `cast` and `let_go` were two props the caller
	// had to keep exclusive (`here && !head_said` chose between them, and the gear row
	// that got neither had no release at all) — one `door` word, drawn by every row
	// the hand is on, dispatched as one verb
	assert.equal((head.match(/door: here \? head_door : "",/g) ?? []).length, 1);
	assert.doesNotMatch(head, /let_go=|cast=\{here/, "no second release spelling");
	// **the release is the screen mark at the row's end** (the owner, 2026-11-29:
	// *"bring back the screen icon / detach action"*): the row that is the hand's wears
	// the accent on its own door, and its word keeps the screen's name while the row
	// has transports to speak for it
	assert.match(head, /on:door=\{\(\) => \(pose === "quiet" \? let_go_here\(\) : hold\.leave\(\)\)\}/);
	assert.match(ROOM, /\$: head_door = \$bar\.transport\s*\n\t*\? "Let go"/);
});

test("a bar holding nothing is the same row: its sentence, and the press it keeps", () => {
	// the owner: *"it says its in the gear and after attaching it still lets me
	// seek?"* — a screen with nothing on it lends the bar nothing (`bar.js::blank`):
	// **4b folds the strip into the row's own sentence** (`docs/ui/rilti.dedup.md`
	// §3): the words an act on its way owed a hand ride the same faint line as where
	// the screen rests, and the clock and the floor are gated on `$bar.transport` —
	// **but the glyphs stay**, dimmed, because a row does not re-earn its presses by
	// changing shape (4c: the blank bar used to draw one worded control)
	assert.match(ROOM, /\? \$bar\.blank\s*\n\t*\? \[rest_of\(\$bar\.home\), bar_aside\]\.filter\(Boolean\)\.join\(" · "\)/);
	assert.match(ROOM, /\$: head_clock = \$bar\.transport \? bar_clock : ""/, "no clock at a screen with nothing to play");
	assert.match(ROOM, /\$: bar_wave = \$bar\.transport\b/);
	assert.match(ROOM, /prev: here \? \$bar\.transport : !!press_of_row\(row, "prev"/);
	assert.match(ROOM, /toggle: here \? \$bar\.transport : !!press_of_row\(row, "toggle"\)/);
	// …and the sentence the screen owes a hand is the row's own tail now, not a strip
	assert.match(
		ROOM,
		/\$: bar_aside = \[[\s\S]{0,320}?error_said_of\(\$bar\.error\),[\s\S]{0,200}?pending_said\(\$bar\.pending\),[\s\S]{0,400}?age_said_of\(ours\?\.stage, now\)/,
		"the screen's own sentence: why nothing played, what is on its way, and how old a silent screen's word is",
	);
	assert.match(ROOM, /\[rest_of\(\$bar\.home\), bar_aside\]\.filter\(Boolean\)\.join\(" · "\)/);
	// **the strip is gone** (4b): one card, no second box under the bar
	assert.doesNotMatch(ROOM, /class="strip"/, "no card over a strip: the sentence is the row");
	assert.doesNotMatch(row_css, /\.screen\.(idle|pose)\b/, "one card in every state, so no second card's rules");
});

test("the hand's own sound is the same card as a screen's, with the cast on its controls", () => {
	// the owner: the detached pill *"looks related to nothing"*. Same card, same
	// facts shape, the same faint line a screen's reading wears — and its doors are
	// the card's. **The strip under it is gone** (the owner, 2026-12-03: *remove the
	// row that says this hand + cast button and instead put the cast button on the
	// left side of the controls like we did in rilti's player*): `this hand` was a
	// second row naming a thing the row already is. **4b draws it as `ScreenRow`**,
	// the one component every other card in the room uses (`docs/ui/rilti.dedup.md`
	// §3) — no `SoundPill`, and no download chip anywhere on it
	const own = ROOM.slice(ROOM.indexOf("$: own_row"), ROOM.indexOf("$: for (const row"));
	const own_call = ROOM.slice(own_at, ROOM.indexOf("{/if}", own_at));
	assert.match(own_call, /shape="sound"/, "no screen: this hand's own sound");
	// **the palm is an identity only beside another row** (the owner, 2026-12-03):
	// the count is what the surface really draws — `drawn` is the filtered, reordered
	// list the `{#each}` above renders, not the roster — and one row has nothing to
	// be told apart from
	assert.match(own_call, /many=\{drawn\.length > 0\}/, "the hand's mark is drawn only when a screen's row is");
	assert.doesNotMatch(own, /class="strip"/, "one object, not a card over a strip");
	assert.doesNotMatch(own, /class="where own"/, "…and no row says `this hand`");
	assert.match(own, /door: \$door\$/, "the cast is the row's door");
	// **and its presses act on the palm** (`press.js::bar_state` reads `at: "screen"`
	// the moment the bar is a screen's, `:184`, so `bar_toggle`/`bar_seek` from this
	// row drove the screen the hand is on). The decisions stay the one fold
	// (`press_act` with this element's state); only the road is `@stores/sound`'s
	assert.match(own, /prev: !!press_act\(palm_state, "prev"\)/);
	assert.match(own, /toggle: !!press_act\(palm_state, "toggle"\)/);
	assert.match(ROOM, /import \{ seek as sound_seek, sound, toggle as sound_toggle \} from "@stores\/sound"/);
	assert.match(own_call, /on:toggle=\{\(\) => palm_press\("toggle"\)\}/);
	assert.match(own_call, /on:prev=\{\(\) => palm_press\("prev"\)\}/);
	// …and **a next item is the queue's, not the attachment's** (the owner,
	// 2026-12-03: *"next button is disabled when attached but enabled when
	// detached… attached state shouldn't really affect this behaviour"*): the glyph
	// is live while this hand's queue has somewhere to go, and the press is the
	// store's own step, which rides to the screen while one is attached
	assert.match(ROOM, /import \{ attached\$, next as queue_next, queue\$, step as queue_step \} from "@stores\/queue"/);
	assert.match(own, /skip: palm_skip/);
	assert.match(ROOM, /\$: palm_skip = !!\(\$queue\$ && queue_next\(\$queue\$\)\)/);
	assert.match(own_call, /on:skip=\{\(\) => queue_step\(1\)\}/);
	assert.match(own_call, /on:door=\{toggle_card\}/);
	assert.doesNotMatch(own, /\bsrc=/, "no download chip: the row takes no `src`");
	// **a door exists only if it can act** (`cue.js::cast_door_of`): the word and
	// the press come from the screens, not from a literal (the owner: a Cast button
	// with no screens available) — so the row is handed `""` and draws no glyph
	assert.match(ROOM, /import \{ toggle_card, door\$ \} from "\.\/cast\.js"/);
	assert.match(ROW, /\{#if row\.door\}/, "the row draws no door it cannot act with");
});

test("the attached bar's next is drawn only where the list has a next", () => {
	// **a list is not a ring** (§7.9): the head's ⏭ is `@stores/screens::bar_skip`,
	// which is the *next item* — and at the last item there is no next, so the
	// control was a press that asked for nothing (§7.2's act table). `$bar.place`
	// stays drawn at *2 of 2*, which is why the guard is the index and the length,
	// never “there is a place”; a film's next is its own +10 s, which always has
	// somewhere to go. **A flag the caller does not offer draws a dimmed glyph**
	// (the owner, 2026-11-29), and a row with no transport has no next at all — so
	// the gate is the transport *and* the list's own question (`SoundPill`'s old
	// `<{#if transport && skip}>`, moved into the caller's flag)
	assert.match(ROOM, /\$: head_skip = \$bar\.transport && \(\$bar\.film \|\| \$bar\.index \+ 1 < \$bar\.of\)/);
	assert.doesNotMatch(ROOM, /skip=\{\$bar\.film \|\| !!\$bar\.place\}/);
});

test("the empty room says nothing, and home is silent too", () => {
	// the owner, 2026-11-29: the corner said `No screens yet.` and he took the
	// sentence away — an empty room is drawn as the room, nothing said (`docs/vidni.md`
	// §7.13, the table's `the empty room` row). Both surfaces are silent, so the cell
	// asserts the *absence*, which is the whole rule now.
	assert.doesNotMatch(ROOM, /No screens yet/);
	assert.doesNotMatch(ROOM, /<p class="none">/);
});

test("the bar that is already the screen's is not a door to *where to?*", () => {
	// the owner, 2026-11-27: *"also clicking on it opens this screen? huhh…"* — the
	// cast card is the question *where to?*, and a hand attached to a screen has
	// answered it: the attached bar has no `open` door at all, and neither has this
	// hand's own row's body — the card's one way in there is the `cast` glyph left of
	// the controls, so its wave is a seeker (the owner, 2026-11-30: *"the hand row
	// should have full control over seek and only touching on the screen icon brings
	// up the attach"*, and the element the pill used to hand on is read by nothing)
	const head = ROWS;
	assert.doesNotMatch(head, /open="Cast to a screen"/, "the attached bar asks nothing");
	assert.doesNotMatch(head, /\bon:open=/, "…and opens nothing");
	const own_call = ROOM.slice(own_at, ROOM.indexOf("{/if}", own_at));
	assert.match(own_call, /on:seek=\{\(e\) => palm_press\("seek", e\.detail\)\}/, "its wave is a seeker: no body door takes the press");
	assert.doesNotMatch(own_call, /\bopen=|on:open=/, "no element door: the cast glyph is the card's one way in");
	assert.match(ROOM, /door: \$door\$/, "…and that glyph is the cast door's own word");
	assert.match(own_call, /on:door=\{toggle_card\}/, "…the same press the pill's body was");
	// the attached head *has* a door, and it is the release: the screen mark at the
	// row's end, one press, in the accent (the owner, 2026-11-29)
	assert.match(ROOM, /\$: head_door = \$bar\.transport\s*\n\t*\? "Let go"/);
	assert.match(head, /on:door=\{\(\) => \(pose === "quiet" \? let_go_here\(\) : hold\.leave\(\)\)\}/);
});

test("the bar's reading is the attachment's, not the surface's", () => {
	// the owner, 2026-11-28: *"it seems rilti's attach and the shell's are
	// disconnected somehow?"* — rilti's bar and this room are two surfaces in
	// **one** document (an island mounts into the shell's page), and a claim used
	// to belong to a surface: crossing rilti → the shell's pose released the only
	// one there was, and `remote$` went with it, so the room drew the hand detached
	// while `attached$` still named the screen (and rilti's bar fell back to the
	// screen's *nothing*). One reading per screen per document, and the
	// **attachment** holds it — `attach` takes it, `detach` gives it back, and a
	// surface's release only gives back its own reference.
	const STORE = room_source();
	assert.match(STORE, /const claims = new Map\(\)/, "one reading per screen, kept by device");
	assert.match(STORE, /entry\.refs\+\+/);
	assert.match(
		STORE,
		/function settle\(device, entry\) \{[\s\S]*?if \(String\(get\(attached\$\).*?\) === device\) return/,
		"a release never closes the reading of the screen the hand is on",
	);
	assert.match(STORE, /export function attach\(device\)[\s\S]*?release: claim\(key\)/, "attaching takes the reading");
	assert.match(STORE, /export function detach\(\) \{\s*holding\?\.release\(\)\s*holding = null/, "letting go gives it back");
	// …and no other road writes the attachment: a cast attaches through the same
	// two words, so there is one owner of *which screen this hand is on*
	const cast = STORE.slice(STORE.indexOf("export function cast("), STORE.indexOf("/** **The attachment's own reference"));
	assert.match(cast, /attach\(device\)/);
	assert.match(cast, /\bdetach\(\)/);
	assert.doesNotMatch(cast, /attached\$\.set/, "a cast attaches; it does not write the field");
	// rilti gives back its own reference on the way out, and nothing else
	const RILTI = read("../rilti/Index.svelte");
	assert.match(RILTI, /onDestroy\(hold\.let_go\)/, "crossing away is not a detach");
});

test("the corner draws the whole room; home draws only what is on — and what it is on", () => {
	// the owner, 2026-11-27: *"For Home we show only active screens. For Shell's
	// corner stack we show them all"*
	assert.match(SHELL, /<Screens all \/>/);
	assert.match(HOME, /<Screens \/>/);
	assert.match(ROOM, /export let all = false/);
	assert.match(
		ROOM,
		/\$: rows = \(\$screens\$ \?\? \[\]\)\.filter\(\s*\n?\s*\(row\) => row\?\.device && \(all \|\| holds_of\(row\) \|\| String\(row\.device\) === attached\)/,
	);
	// **the attached screen is never dropped by home's filter**: a hand on a screen
	// that is resting at its gear is still on that screen, and its row is the bar
	assert.match(ROOM, /String\(row\.device\) === attached\)/);
	// both mounts are the same component, so the two pages cannot drift
	assert.match(SHELL, /import Screens from "\.\/Screens\.svelte"/);
	assert.match(HOME, /import Screens from "\.\/Screens\.svelte"/);
});

test("a seek that names a second is a sample at once, not a wait for the beat", () => {
	// the owner, 2026-11-28: *"seeking … doesn't update that seek time … as if it's
	// stuck … the old state"*. A hand's seek is an intent (a second and no anchor),
	// and the row's anchor comes back only from the element's own jump detection —
	// which has a 1.5 s stride, so a small seek (a slow scrub, a tap near the
	// playhead) never echoed, and the bar stood still on the last sample until the
	// beat. The device echoes the intent it just applied, and that is what makes
	// the clock resume: `draw_bed`'s intent branch ends in `echo()`.
	//
	// **The intent branch owns no stride of its own** (the owner, 2026-12-03: *that
	// scrubber/peaks in a strip … not moving in subsecond increments*): it borrowed
	// `sound`'s 1.5 s echo stride and swallowed every fine step of a drag until it
	// crossed one, then jumped. A second with no anchor *is* a person's press, so it
	// is applied at face value — `0.05` s, under a frame's worth of audio, is the
	// rounding below which two numbers are the same second. The 1.5 s stride is the
	// element's own jump detector's, and stays there.
	const STORE = room_source();
	const branch = STORE.slice(
		STORE.indexOf("if (!mine && !bed.sampled_at) {"),
		STORE.indexOf("sync_element()", STORE.indexOf("if (!mine && !bed.sampled_at) {")),
	);
	assert.match(branch, /sound_seek\(bed\.position\)/, "the element follows a hand's second");
	assert.match(
		branch,
		/Math\.abs\(Number\(clock\.position\) - Number\(bed\.position\)\) > 0\.05/,
		"…at its face value: no stride borrowed from the element's own echo",
	);
	assert.match(branch, /\n\t\techo\(\)/, "…and the row is re-anchored to it at once");
	// the element's own jump detection is still the other road (a big seek, a
	// gesture on the television itself) — one stride, `sound`'s own, on the
	// element's own tick rather than on a row's second
	assert.match(STORE, /Math\.abs\(at - was_at\) > 1\.5/);
	// a film is covered by its element's own `timeupdate` echo (`picture_element`),
	// so the bed is the only channel that needed this
	assert.match(STORE, /el\.addEventListener\("timeupdate", \(\) => \{[\s\S]{0,240}?echo\(\)/);
});

test("a surface that compiles is not a surface that runs", () => {
	// **the class of bug this exists for**: Svelte compiles an unknown identifier as
	// a global, so a call to something the file never imported is a green build and a
	// white page. The owner's dev node found two of them in this pass
	// (`active_of is not defined`, `chunk_owned is not defined`), and no suite cell
	// could see either — so the room's own names are read here: every lowercase call
	// in the file (the script and the markup, never the stylesheet) is either
	// imported, declared, or one of the four globals the template genuinely calls.
	const GLOBALS = new Set(["setInterval", "clearInterval", "parseInt", "setTimeout"]);
	const calls = (src) => {
		const body = src.slice(0, src.lastIndexOf("<style>"));
		const imported = new Set();
		for (const m of body.matchAll(/import\s+([\s\S]*?)\s+from\s+["'][^"']+["']/g))
			for (const part of m[1].replace(/[{}]/g, " ").split(",")) {
				const name = part.trim().split(/\s+as\s+/).pop().trim();
				if (name) imported.add(name);
			}
		const declared = new Set();
		for (const m of body.matchAll(/\b(?:function|const|let|var)\s+([a-z][a-z0-9_]*)/g)) declared.add(m[1]);
		const called = new Set();
		for (const m of body.matchAll(/(^|[^.\w])([a-z][a-z0-9_]*)\(/g)) called.add(m[2]);
		return [...called].filter((n) => !imported.has(n) && !declared.has(n) && !GLOBALS.has(n));
	};
	assert.deepEqual(calls(ROOM), [], "the room calls only what it imports or declares");
	assert.deepEqual(calls(ROW), [], "…and so does the row it draws (4a)");
	assert.deepEqual(calls(read("../../common/comps/SoundPill.svelte")), [], "…and so does the bar");
});

/**
 * **A name a surface uses must be a name it has** — the second half of the cell
 * above, and the bug that got past it (the owner's console, 2026-11-28):
 * `Bar.svelte` shipped `streamed is not defined`, because the rewrite that
 * deleted a local left one reference behind. Svelte compiles an unknown
 * identifier as a global, so the build was green, the markup compiled, and the
 * page was white — and the `calls` check above sees only *calls*, never a name
 * used as a value.
 *
 * So every surface's `<script>` is parsed (both blocks) and every identifier it
 * **reads** is required to be one it declares, imports, or that the platform
 * provides: a `let`/`const`/`var`, a function or class, an import (renames
 * included), a parameter, a `$:` assignment's own target, a property key or a
 * member's name (those are not names this file owns), or a browser global (a
 * bare `addEventListener` is `window`'s, which is the one loose spelling the
 * platform allows — and `new Image()` is the platform's own constructor, which
 * no import can supply). An identifier that is none of those is a name nothing
 * has.
 */
const FREE = new Set(
	`if else for of in const let var function return new typeof this true false null undefined void do while switch
	case break continue await async throw try catch finally delete instanceof yield class extends super static
	Math Date Number String Boolean Array Object Promise Set Map WeakMap WeakSet Symbol BigInt Proxy Reflect RegExp
	Error TypeError RangeError Intl JSON isNaN isFinite parseInt parseFloat encodeURIComponent decodeURIComponent
	Infinity NaN globalThis window document navigator console performance crypto
	setTimeout clearTimeout setInterval clearInterval requestAnimationFrame cancelAnimationFrame
	requestIdleCallback queueMicrotask structuredClone fetch matchMedia getComputedStyle
	Event CustomEvent EventTarget AbortController AbortSignal Blob File FormData Headers Response Request
	URL URLSearchParams URLPattern localStorage sessionStorage indexedDB location history atob btoa
	ResizeObserver MutationObserver IntersectionObserver PerformanceObserver
	HTMLImageElement HTMLVideoElement HTMLCanvasElement HTMLElement Element Node Image
	Uint8Array Int8Array Uint16Array Int16Array Uint32Array Int32Array Float32Array Float64Array
	ArrayBuffer SharedArrayBuffer DataView TextDecoder TextEncoder MediaRecorder MediaSource WebSocket
	AudioContext webkitAudioContext AudioWorkletNode OffscreenCanvas DOMPoint DOMMatrix CanvasRenderingContext2D
	addEventListener removeEventListener dispatchEvent postMessage innerHeight innerWidth devicePixelRatio
	visualViewport speechSynthesis SpeechSynthesisUtterance Notification DOMException queueMicrotask`
		.split(/\s+/)
		.filter(Boolean),
);

/** Crude but sufficient: a walk of the ESTree, no scope, no types. */
const walk = (node, fn) => {
	if (!node || typeof node !== "object") return;
	if (Array.isArray(node)) return node.forEach((one) => walk(one, fn));
	if (typeof node.type !== "string") return;
	fn(node);
	for (const key of Object.keys(node)) {
		if (key === "loc" || key === "start" || key === "end" || key === "range") continue;
		walk(node[key], fn);
	}
};

/** every name a binding pattern declares (`x`, `{a, b: c}`, `[d]`, `…e = 1`) */
const bound = (pattern, into) => {
	if (!pattern) return;
	if (pattern.type === "Identifier") into.add(pattern.name);
	else if (pattern.type === "ObjectPattern")
		for (const p of pattern.properties) bound(p.type === "RestElement" ? p.argument : p.value, into);
	else if (pattern.type === "ArrayPattern") for (const p of pattern.elements) bound(p, into);
	else if (pattern.type === "RestElement") bound(pattern.argument, into);
	else if (pattern.type === "AssignmentPattern") bound(pattern.left, into);
};

/** the names a surface reads that nothing in it declares */
function unknown_names(src) {
	const blocks = [...src.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/g)].map((m) => m[1]);
	if (!blocks.length) return [];
	const declared = new Set();
	const mute = new Set();
	const trees = blocks.map((block) => parse_js(block, { ecmaVersion: "latest", sourceType: "module" }));
	for (const tree of trees)
		walk(tree, (node) => {
			if (node.type === "ImportDeclaration") {
				for (const one of node.specifiers) declared.add(one.local.name);
				walk(node, (inner) => mute.add(inner));
			}
			if (node.type === "VariableDeclarator") bound(node.id, declared);
			if (node.type === "FunctionDeclaration" || node.type === "FunctionExpression") bound(node.id, declared);
			if (node.type.startsWith("Function") || node.type === "ArrowFunctionExpression")
				for (const p of node.params) bound(p, declared);
			if (node.type === "CatchClause") bound(node.param, declared);
			if (node.type === "ClassDeclaration" || node.type === "ClassExpression") bound(node.id, declared);
			// `$: name = …` declares its own target, and a write is not a read
			if (node.type === "AssignmentExpression" && node.operator === "=") {
				bound(node.left, declared);
				bound(node.left, mute);
			}
			// a key and a member's name are not names this file owns
			// `$:` is a label, not a name this file reads
			if (node.type === "LabeledStatement") mute.add(node.label);
			if (node.type === "MemberExpression" && !node.computed) mute.add(node.property);
			if ((node.type === "Property" || node.type === "MethodDefinition") && !node.computed)
				mute.add(node.key);
		});
	const named = new Set();
	for (const tree of trees)
		walk(tree, (node) => {
			if (node.type === "Identifier" && !mute.has(node)) named.add(node.name);
		});
	const has = (name) =>
		declared.has(name) || (name.startsWith("$") && declared.has(name.slice(1))) || FREE.has(name);
	return [...named].filter((name) => !has(name));
}

test("a surface uses only names it declares, imports or the platform provides", () => {
	// the cell above reads calls; this reads **every name**, and it exists because
	// `streamed` (rilti's bar) and `remote_named` were deleted by a rewrite and left
	// behind as references — a green suite, a white page, a console full of
	// `ReferenceError`. The surfaces are the ones this room's campaign owns: every
	// page of the hand's room and the shell, rilti's page, and the two shared
	// components they draw.
	const dir = (path) =>
		readdirSync(new URL(path, import.meta.url))
			.filter((one) => one.endsWith(".svelte"))
			.map((one) => [path + one, read(path + one)]);
	const surface = [
		...dir("./"),
		...dir("../rilti/"),
		["common/comps/SoundPill.svelte", read("../../common/comps/SoundPill.svelte")],
		["common/comps/ScreenDoor.svelte", read("../../common/comps/ScreenDoor.svelte")],
	];
	assert.ok(surface.length >= 20, `the list is the room's surfaces, not a sample (${surface.length})`);
	const broken = surface
		.map(([path, src]) => [path, unknown_names(src)])
		.filter(([, names]) => names.length)
		.map(([path, names]) => `${path}: ${names.join(", ")}`);
	assert.deepEqual(broken, [], "every name a surface reads is a name it has");
});

test("a paused screen keeps the row, and its glyph is the play it is owed", () => {
	// `active_of` is *is a sound coming out of it* — the row's `live` — and it is
	// not the question that decides whether the row exists (`holds_of`)
	assert.match(ROOM, /\$: drawn = attached/, "the roster, ordered: the attached screen first");
	assert.match(
		ROOM,
		/rows\.find\(\(row\) => String\(row\.device\) === attached\) \?\? \{ device: attached \}/,
		"…and a device the roster forgot keeps its row, or a hand could not let go of it",
	);
	assert.match(ROOM, /\.\.\.rows\.filter\(\(row\) => String\(row\.device\) !== attached\)/);
	assert.match(ROOM, /const live_of = \(row\) => active_of\(row\)/);
	assert.match(ROOM, /playing: live_of\(row\)/, "the row's `live` is the wave's own `playing` (4a)");
	// **the row's `live` is its wave's `playing`** — the fact is the fold's, and the
	// row's three spellings read it there. **The hook's own states went with the
	// shapes** (4c): `data-live` and `class:paused` were a *detached screen's* row and
	// nothing else, and no lane selects them (`web/e2e/pixels/screens.mjs` reads
	// `[data-local]` and `data-screen`); a paused row is now told apart by its glyph
	// and its still wave, not by a second class on the card
	assert.doesNotMatch(ROW, /data-live|class:paused/, "no hook that only a cell reads");
	// the glyph says which press it is: pause while it plays, play while it does not
	assert.match(ROW, /\$: playing = !!row\.wave\?\.playing/);
	assert.match(ROW, /aria-label=\{playing \? "Pause" : "Play"\}/);
	// the sentence about another hand is the card's own fold (§7.4), one spelling
	assert.match(ROOM, /\$: ours = \$claimed\$ && String\(\$claimed\$\.device \?\? ""\) === attached \? \$claimed\$ : null/);
	assert.match(ROOM, /\$: told = claim_said\(ours\)/);
	assert.equal(claim_said({ held_by: "tablet" }), "Held by tablet — a press takes it over.");
});

// ── the machine's own half (§7.1, §7.3, §7.4) ───────────────────────────

test("a screen that hears nothing is one press from the palm's own music", () => {
	// **the owner, offline while attached**: *"what happens when a device goes
	// offline while you're attached to it"*. The row keeps the let-go, and at a
	// screen that went quiet that one press is **let go and play here** — `attach`
	// paused the palm's element, and a detach that never resumed it needed a second
	// press on a bar that had just changed shape.
	assert.match(ROOM, /on:door=\{\(\) => \(pose === "quiet" \? let_go_here\(\) : hold\.leave\(\)\)\}/);
	assert.match(ROOM, /Let go and play here/);
	assert.match(ROOM, /\$bar\.palm/, "a hand with no body of its own only lets go");
	const STORE = room_source();
	assert.match(STORE, /export function let_go_here\(\) \{\s*\n\s*detach\(\)\s*\n\s*if \(get\(sound\)\.src\) sound_resume\(\)/);
	// …and a plain detach never resumes: the screen keeps playing, the hand may
	// have paused on purpose
	const detach = STORE.slice(STORE.indexOf("export function detach()"), STORE.indexOf("export function let_go_here()"));
	assert.doesNotMatch(detach, /sound_resume\(/, "letting go is not a play");
});

test("a screen's beat is never the write the throttle swallows", () => {
	// **One beat** (§7.1): a playing screen and an idle one echo alike. The
	// throttle exists so two roads to the same words inside one beat write once;
	// it must never take the beat itself, or a screen whose key stops moving — a
	// paused one, a still, a note — writes every *other* beat (~30 s), because
	// `last_echo.at` is stamped a few ms after the interval fires. The hand then
	// says *“the screen isn't answering”* about a screen that never stopped (the
	// owner, 2026-11-28).
	const STORE = room_source();
	// one echo, two words: the beat, and `after_start` — the drawing's own sample,
	// which the `starting` counter must not silence (`screen.js::echo`)
	assert.match(STORE, /function echo\(beat = false, after_start = false\)/);
	assert.match(STORE, /if \(!beat && key === last_echo\.key && at - last_echo\.at < STAGE_BEAT_MS\) return/);
	assert.match(STORE, /setInterval\(\(\) => echo\(true\), STAGE_BEAT_MS\)/);
});

test("a hand is never offered itself, held by or not", () => {
	// **the row of the device this page is** is the palm's own sound, and offering
	// it as a screen made a press claim itself, attach, pause the palm and sit in
	// `landing` for 45 s
	const STORE = room_source();
	assert.match(STORE, /\.filter\(\s*\(row\) => row\?\.device && String\(row\.device\) !== mine,?\s*\)/);
	const DOOR = read("../../common/stores/screen_door.js");
	assert.match(DOOR, /export function marks_of\(rows, attached = ""\)/);
	// the corner's list is the picker's, and the picker's is `screens$` — one
	// answer, so the two cannot drift — and it drops this page's own device too,
	// for a caller that hands it a raw list
	assert.match(DOOR, /const who = me\(\)/);
	assert.match(DOOR, /row\?\.device && String\(row\.device\) !== who/);
});

test("a press at a dead row is not written, and a fresh one is", () => {
	const STORE = room_source();
	// **a client-side write is refused at a screen whose row is not fresh**
	// (`cue.js::claim_up`): a press must not resurrect a dead row on the box
	assert.match(
		STORE,
		/const reading = opts\.row \?\? heard_of\[device\] \?\? null\s*\n\s*if \(reading && !claim_up\(reading\)\) return Promise\.resolve\(null\)/,
	);
	// …and a screen this page has no reading of yet (`landing`) still hears the act
	assert.match(STORE, /const heard_of = \{\}/);
});

test("a finished list leaves the bed empty, and an empty screen goes to its gear", () => {
	const STORE = room_source();
	// **anything with a clock that runs out is cleared** (§7.3, §7.5): the last
	// item's end (and a lone record's) writes `clear` — the bed group emptied by
	// name — never a pause at the end, never a replay
	const end = STORE.slice(STORE.indexOf("function advance_at_the_end("), STORE.indexOf("function beat_idle("));
	assert.match(end, /want = \{ playing: false \}/);
	assert.match(end, /press_here\("skip"\)/, "a list with a next item advances…");
	assert.match(end, /press_here\("clear"\)/, "…and the last item's act is the clear's");
	assert.doesNotMatch(end, /\becho\(\)/, "a finished list is not left as a paused sample at its end");
	assert.doesNotMatch(end, /stage_error|failed\(/, "a finished list is not a refusal");
	// the intent is off before the act, so `sync_element` cannot resume the finished
	// body while the clear is on its way (the replay the owner reported) — and it
	// only ever resumes the element for **the row's own body** (a still in a bed's
	// list is nobody's sound)
	// **no film owns the screen**, whether the cast's or the floor's (§7.5): the
	// predicate that answers it for both channels is `film_up`'s, so the resume
	// cannot read a film's element as the bed's body while a pin holds the wall
	assert.match(STORE, /const film_up = \(\) => exclusive_of\(stage\.show\?\.kind\) \|\| exclusive_of\(stage\.idle\?\.kind\)/);
	assert.match(STORE, /const on = !!want\.playing && on_body && !film_up\(\)/);
	// **a film that plays out is a clock too** (§7.3): a list's next item takes the
	// screen, a lone film is cleared — one path, `advance_reel`'s own (`dismiss` at
	// the end, `skip` inside a list, the pinned reel's loop)
	const ended = STORE.slice(STORE.indexOf('addEventListener("ended"'), STORE.indexOf('addEventListener("timeupdate"'));
	assert.match(ended, /if \(!film_up\(\)\) return/);
	assert.match(ended, /advance_reel\(\)/);
	// **one predicate for the room's one exclusive channel** (§7.3): the store
	// asks `stage.js::exclusive_of` wherever a film decides the bed's fate (echo,
	// sync, the drawing, the film element's events) and never compares a kind or a
	// mode to a `"video"` literal of its own — a new exclusive kind is one table's
	// edit, not eleven (the `createElement("video")` tag is an element, not a rule)
	assert.doesNotMatch(STORE, /[!=]==\s*"video"/, "the store spells no exclusive kind itself");
	// **the loop is the show's own**, not the idle's: a *cast* reel over a pinned
	// home still ends (the owner's invariant)
	assert.match(STORE, /const at = after_of\(now, \{ pin: !!stage\.show\?\.pinned \}\)/);
	assert.doesNotMatch(ended, /press_here\("dismiss"\)/, "the one path is the reel's, never a second spelling");
	// **the idle is a channel, and it is drawn on its own edges** (§7.5): the row
	// this page is born into, and a pin that moved — never "the room is quiet".
	// The gear is the idle channel's empty value, which `draw_idle`'s own branch
	// draws (an empty floor clears what a pin left)
	assert.match(
		STORE,
		/if \(\(!prev \|\| owes\.idle\) && idle_drawn !== home_key_of\(next\.idle\)\) draw_idle\(gen\)/,
		"the pin is drawn on its own edges, not as an empty room's fallback",
	)
	assert.match(STORE, /if \(pin === "gear"\) \{/)
	// **a pin's note stays live on its own channel** (§7.12): the note's one
	// subscription writes the re-read body back to *whichever* channel drew it —
	// a write aimed at the show's slot would leave a pinned note frozen on the
	// wall the moment it was edited
	const live = STORE.slice(STORE.indexOf("function watch_note("), STORE.indexOf("function stop_note("));
	assert.match(live, /const show = stage\[which\]/, "the write lands on the channel that holds the note");
	assert.match(live, /\[which\]: \{ \.\.\.show, item \}/, "…and it is that channel's write");
	assert.doesNotMatch(live, /stage = \{ \.\.\.stage, show:/, "never the show's slot by name");
});

test("one claim store, and every surface asks it about its own screen", () => {
	// **`claimed$` is one slot for N readings** (`@stores/screens::claim` keeps one
	// per device): a surface that reads it without naming its screen can print
	// another screen's sentence, so every read is guarded by device
	const CAST = read("./ScreensPanel.svelte");
	assert.match(CAST, /\$: claim = \$claimed\$ && String\(\$claimed\$\.device \?\? ""\) === on \? \$claimed\$ : null/);
	assert.match(CAST, /claim_said\(claim\)/);
	assert.match(CAST, /dismissable_of\(row\.row\)/);
	assert.doesNotMatch(CAST, /\$claimed\$\?\./, "the card reads its screen's claim and no other");
	assert.doesNotMatch(CAST, /\$claimed\$\.(?!device)/, "…and every field of it comes from `claim`");
	const STORE = room_source();
	assert.match(
		STORE,
		/const device = String\(get\(attached\$\) \?\? ""\)[\s\S]{0,200}?const held = get\(claimed\$\)[\s\S]{0,300}?if \(!device \|\| String\(held\?\.device \?\? ""\) !== device\) return false/,
		"taking a session is the attached screen's, never another claim's",
	);
});

test("a row's sleeve wears the page's pinned bytes, and asks on load", () => {
	// **A sleeve served as a stand-in keeps the stand-in for ever**, unless
	// something hands the element a *different* URL: a rung still building is the
	// original's bytes with `no-store` + `x-upgrade-eta`
	// (`slepau/kurji/src/ends.rs:493-511`), and the browser reuses a same-document
	// image by URL whatever the headers say. So the row reads the page's pin —
	// `@stores/upgrade`, the very list `Media.svelte`'s viewer paints from — and
	// asks the door on `load`. A `src` swap onto an already-fetched `blob:` is the
	// swap-not-a-flash the house relies on: the element is never re-created (a
	// repaint of the canonical URL would paint the pinned stand-in from cache,
	// without touching the network), and the row is keyed by device, so it
	// survives the room's repaints.
	assert.match(
		ROW,
		/import \{ upgrade_of, upgrade_when_ready, upgraded\$ \} from "@stores\/upgrade";/,
		"the sleeve's pin is the shared store's, not a second list of its own"
	);
	assert.match(
		ROW,
		/\$: sleeve = upgrade_of\(\$upgraded\$, row\.sleeve\) \?\? row\.sleeve;/,
		"the bytes shown are the pinned ones where the page has them"
	);
	assert.match(
		ROW,
		/<img\s+src=\{sleeve\}\s+alt=""\s+loading="lazy"\s+on:load=\{\(\) => upgrade_when_ready\(row\.sleeve\)\}\s+\/>/,
		"…and the element asks on load, so a stand-in is upgraded in place"
	);
	// **only where there is a sleeve**: a row with no picture (`row.sleeve` is
	// "", `cue.js::poster_of`'s answer for a note or the gear) asks nothing at all
	const sleeve_at = ROW.indexOf("{#if row.sleeve}");
	assert.ok(sleeve_at > 0, "the sleeve is the block's own");
	const sleeve_block = ROW.slice(sleeve_at, ROW.indexOf("{/if}", sleeve_at));
	assert.match(sleeve_block, /on:load=\{\(\) => upgrade_when_ready\(row\.sleeve\)\}/, "…and no empty ask");
	// **the sleeve is `row.sleeve`'s** (`cue.js::poster_of`) and the door is asked
	// about that ask, never about the pinned URL a browser cannot answer for
	assert.doesNotMatch(ROW, /<img[^>]*\bsrc=\{row\.sleeve\}/, "no picture wears the canonical URL directly");
});

test("the picker's rows are the store's, and the one it adds is no cast", () => {
	// **No DOM is mounted in this lane** (`screens.test.js:321`: source and folds,
	// no jsdom), so this is a *source* cell, and it says so plainly. The rule it
	// pins is the owner's (*"skip drawing the cast glyph on the hand if there's no
	// screens available"*), one surface over from `Screens.svelte`'s palm row:
	// `ScreensPanel.svelte`'s picker row is a `Cast to <screen>` press
	// (`[data-cast-screen] .pick`, the harness's selector), so it may be drawn only
	// off a row that is a screen — never off the hand's own body.
	const CAST = read("./ScreensPanel.svelte");
	// **the list is the store's** (`@stores/screens::screens$`, already filtered of
	// this page's own device and of every screen outside the freshness window):
	// a second fold here would be a second answer to *which screens are up*
	assert.match(CAST, /\$: roster = \(\$screens\$ \?\? \[\]\)\.filter\(\(row\) => row\?\.device\)/);
	assert.doesNotMatch(strip_comments(CAST), /cast_door_of|fresh_rows|STAGE_FRESH_MS/, "no second count of the screens");
	// **the one row the panel adds is this hand's own attachment** — kept after its
	// echo aged out so the row is the only way off a screen (§7.1) — and it is
	// `here`, which is what makes it the echo rather than the `.pick`
	assert.match(
		CAST,
		/if \(on && !rows\.some\(\(row\) => String\(row\.device\) === on\)\)\s*\n\s*rows\.push\(\{ device: on, \.\.\.\(claim\?\.stage \?\? \{\}\) \}\)/,
		"the panel's own row is the attachment, never a screen it does not have",
	);
	const panel = ROW.slice(ROW.indexOf('{:else if shape === "panel"}'), ROW.indexOf("{:else}\n\t<div", ROW.indexOf('{:else if shape === "panel"}')));
	assert.ok(panel.length > 0, "the panel's shape is its own block");
	const here_at = panel.indexOf("{#if row.here}");
	const pick_at = panel.indexOf('class="pick"');
	assert.ok(here_at > -1 && pick_at > here_at, "a row this hand is on is the echo; only the others are the press");
	const echo = panel.slice(here_at, panel.indexOf("{:else}", here_at));
	assert.doesNotMatch(echo, /class="pick"|row\.attach/, "the row this hand is on is no cast to itself");
	// …and its attach word is the row's, for the row the panel has
	assert.match(CAST, /attach: `Cast to \$\{row\.name \|\| row\.device\}`/);
});
