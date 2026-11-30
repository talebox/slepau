/**
 * **The sound's face, pinned where nothing can be watched** — the drawing clock
 * it now follows, the one-dash window both poses paint with, the ink it arrives
 * and leaves by, and the one hook the pixel lane samples.
 *
 * Two kinds of cell here, and the house splits them the same way
 * (`apps/talebox/screens.test.js`, `apps/rilti/screens.test.js`):
 *
 *   - **it runs**: every surface parses *and* compiles as `dom` and as `ssr`
 *     with no warning — a `.svelte` that compiles is not one that runs;
 *   - **it is the shape the owner asked for**: the played ink advances from
 *     `@utils/ink` (never from a per-frame `d` or `width`), the strip's window
 *     and the ring's arc are both one dash on a mask (a clip would cut at whole
 *     pixels — `docs/ui/rilti.md` §12.19), both say `data-played` beside
 *     `data-scrub`, both keep the slider roles a keyboard and the lane use, and
 *     both poses reach the *screen's* player with a page-clock sample.
 *
 * The bugs these were built red against, so a later edit cannot quietly bring
 * them back: the ink that stepped a second at a time (`position` was the only
 * clock, and every sample repainted the clip's `width` / the wedge's `d`), the
 * clock that a `Date.now()` on one machine and a `sampled_at` on another made
 * untrue, and the face that popped in and out of the room.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { compile, parse } from "svelte/compiler";
import { strip_comments } from "../../lint_islands.js";
import { bar_at } from "../../apps/talebox/session.js";
import { seen_at } from "../../apps/talebox/cue.js";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const WAVE = read("./Waveform.svelte");
const WAVE_BODY = strip_comments(WAVE);
const INK = read("../utils/ink.js");
const DIP = read("../utils/dip.js");
const PILL = read("./SoundPill.svelte");
const PLAYER = read("./Player.svelte");
const VIDNI = read("../../apps/talebox/Vidni.svelte");
const TRANSPORT = read("../../apps/talebox/VidniTransport.svelte");
const SCREENS = read("../../apps/talebox/Screens.svelte");
const ROW = read("../../apps/talebox/ScreenRow.svelte");

const has = (src, shown, said = "") => assert.ok(src.includes(shown), `lost ${shown}${said ? ` (${said})` : ""}`);
const attr = (src, name) => new RegExp(`\\b${name}=\\{`).test(src);

test("the face and every host that draws it parse and compile, dom and ssr, warning-free", () => {
	for (const [file, src] of [
		["Waveform.svelte", WAVE],
		["SoundPill.svelte", PILL],
		["Player.svelte", PLAYER],
		["VidniTransport.svelte", TRANSPORT],
		// **the room's row is a component of its own now** (4a, a *location* change):
		// the host that draws the strip face is `ScreenRow.svelte`, and the room feeds it
		["ScreenRow.svelte", ROW],
	]) {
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

test("the played ink is a drawing clock, computed in one place, at the frame rate", () => {
	// **one owner for "where the ink is"**: `@utils/ink`, and the component asks
	// it exactly once — a second spelling would be the step this change removed
	assert.equal((WAVE_BODY.match(/ink_at\(/g) ?? []).length, 1, "the clock is asked in exactly one place");
	has(WAVE_BODY, 'import { ink_at } from "@utils/ink"');
	// the old spelling — a fraction straight off `position` — is gone
	assert.doesNotMatch(WAVE_BODY, /position\s*\)\s*\/\s*secs/, "no second fraction of position/secs");
	assert.doesNotMatch(WAVE_BODY, /\$: frac\b/, "the old `frac` derivation is gone");
	// **a frame is owed while the sound plays, and only then** — and the entrance's
	// reduced-motion gate is not allowed anywhere near it (the advance is data)
	const run = WAVE_BODY.match(/\$: run = ([^;]+);/);
	assert.ok(run, "the run gate exists");
	assert.match(run[1], /playing/, "it asks the caller's playing fact");
	assert.match(run[1], /secs/, "…and needs a length to draw along");
	assert.doesNotMatch(run[1], /still|reduce/, "reduced motion does not stop the data");
	has(WAVE_BODY, "requestAnimationFrame(frame)", "the loop is the screen's frames");
	has(WAVE_BODY, "cancelAnimationFrame(raf)", "…and it stops");
	has(WAVE_BODY, "paint(Date.now())", "one clock: samples are stamped with Date.now()");
	assert.doesNotMatch(WAVE_BODY, /performance\.now/, "never a second clock in the same arithmetic");

	// **the sample's instant is this page's own clock**, stamped when this face
	// saw the fact move — a room's row arrives here already turned into a page
	// instant (`cue.js::seen_at`), so nothing subtracts two machines' clocks
	has(WAVE_BODY, "sampled_at = Date.now()", "the sample is anchored on the page clock");
	assert.match(
		WAVE_BODY,
		/if \(position !== seen_position \|\| secs !== seen_secs\)/,
		"a changed sample — not every render — is what re-anchors it",
	);
});

test("neither pose rebuilds geometry on the clock: no d, and a cursor is not a shape", () => {
	// the paths belong to the payload and the box (`$: columns`/`$: band_d`)…
	for (const line of WAVE_BODY.split("\n")) {
		if (/\b(strip_path|ring_path)\(/.test(line)) {
			assert.match(line, /^\s*\$: (strip_d|band_d) =/, `only the shape statements build a path: ${line.trim()}`);
		}
	}
	// …and the per-frame value is never allowed into one. **Both heads are cut out
	// first**: a cursor is not a shape, and the strip's is moved by its own
	// `x1`/`x2` on purpose (a transform is slid as a layer, which gecko rounds to
	// whole device pixels — `docs/ui/rilti.md` §12.19)
	const SHAPE = WAVE_BODY.replace(/<line\s+class="head"[\s\S]*?\/>/g, "");
	assert.doesNotMatch(SHAPE, /class="head"/, "both heads were cut out of the shape's text");
	for (const attribute of ["d", "width", "x1", "x2", "y1", "y2", "r"]) {
		assert.doesNotMatch(
			SHAPE,
			new RegExp(`\\b${attribute}=\\{[^}]*\\bplayed\\b`),
			`${attribute}= must not be recomputed from the clock`,
		);
	}
	// the strip: one dash on a mask, like the dial — a painted stencil, because a
	// clip's edge is rounded to whole device pixels and a played window that can
	// only move a column at a time is a judder the eye reads at once
	// (`docs/ui/rilti.md` §12.19)
	has(WAVE_BODY, '<mask id={window} maskUnits="userSpaceOnUse" x="0" y="0" width={view_w} height={view_h}>');
	has(WAVE_BODY, 'class="window"');
	has(WAVE_BODY, 'stroke-dasharray={view_w}');
	has(WAVE_BODY, 'stroke-dashoffset={view_w * (1 - played)}');
	has(WAVE_BODY, 'mask="url(#{window})"');
	assert.doesNotMatch(WAVE_BODY, /clipPath id=\{clip\}/, "a clip would cut the window at whole pixels");
	assert.doesNotMatch(WAVE_BODY, /scaleX\(\{played/, "neither pose fakes the fraction by scaling the drawing");
	// the ring: a dash sweep on a mask, not a wedge path; the mask is static
	has(WAVE_BODY, "const SPAN = 2 * Math.PI * BAND");
	has(WAVE_BODY, "stroke-dashoffset={SPAN * (1 - played)}");
	has(WAVE_BODY, 'class="loud"\n\t\t\t\t\td={band_d}\n\t\t\t\t\tmask="url(#{sweep})"');
	assert.doesNotMatch(WAVE_BODY, /wedge/i, "the wedge path is gone");
	assert.doesNotMatch(WAVE_BODY, /clipPath id=\{wedge\}/);
	// both heads are one fixed mark: **the dial's by a rotation, the strip's by its
	// own two x numbers** — never a translate, which is a layer gecko rounds
	// (`docs/ui/rilti.md` §12.19)
	has(WAVE_BODY, "x1={played * view_w}");
	has(WAVE_BODY, "x2={played * view_w}");
	has(WAVE_BODY, 'style="transform: rotate({played * 360}deg)"');
	assert.doesNotMatch(WAVE_BODY, /translateX\(\{played/, "the strip's head is a paint, not a layer");
});

test("both poses keep the scrub surface, the slider roles, and say how much is played", () => {
	// **the lane and the keyboard**: the strip is the svg itself; the ring's
	// scrub region is its grip group. Both carry `data-played` (six decimals —
	// 4 ms on an hour), and both svgs keep the range-input bargain.
	const played = WAVE_BODY.match(/data-played=\{played\.toFixed\(6\)\}/g) ?? [];
	assert.equal(played.length, 2, "one per pose, on each pose's scrub region");
	has(WAVE_BODY, 'data-scrub\n\t\t\t\tdata-played={played.toFixed(6)}', "the ring's grip says it");
	has(WAVE_BODY, 'data-scrub\n\t\t\tdata-played={played.toFixed(6)}', "the strip's svg says it");
	assert.equal((WAVE_BODY.match(/role="slider"/g) ?? []).length, 2, "both poses are sliders");
	assert.equal((WAVE_BODY.match(/tabindex="0"/g) ?? []).length, 2, "both are focusable");
	assert.equal((WAVE_BODY.match(/aria-valuenow=\{Math\.round\(position\) \|\| 0\}/g) ?? []).length, 2);
	assert.equal((WAVE_BODY.match(/on:keydown=\{key\}/g) ?? []).length, 2);
	// the slider's value is the *fact* the caller handed over, never the drawing
	// clock: a screen reader is told the second the shell holds
	assert.doesNotMatch(WAVE_BODY, /aria-valuenow=\{Math\.round\(played/);
});

test("a face the row cannot press is the peaks and the clock, and no scrub", () => {
	// the owner: *"you can remove the inert scrubber on detached rows but keep the
	// peaks and position of current track on that detached row"* — a screen this hand
	// is not on takes no `seek` (`Screens.svelte` hands every detached row
	// `seekable: false`), so the drawing keeps its ink and loses its press. Three
	// things make a press — the pointer, the keyboard, and the affordance — and all
	// three go together, or the row says "a control" and answers nothing.
	has(WAVE_BODY, "export let seekable = true");
	has(WAVE_BODY, "function down(e) {\n\t\tif (!seekable) return;");
	has(WAVE_BODY, "function key(e) {\n\t\tif (!seekable) return;", "a keyboard is a hand too");
	// the affordance is a class on the face, because the cursor and the refused touch
	// live on the box and the grip, not on this component's root
	has(WAVE_BODY, 'class:inert={!seekable}');
	has(WAVE_BODY, ".face.inert .bar,\n\t.face.inert .dial .hit {\n\t\tcursor: default;\n\t\ttouch-action: auto;");
	// **and a slider that cannot move says so** rather than changing what it is: the
	// role and the focus stop are the range input's bargain in every pose, and
	// `aria-disabled` is the word for "drawn, not pressable"
	assert.equal((WAVE_BODY.match(/aria-disabled=\{!seekable\}/g) ?? []).length, 2, "both poses say it");
	// the room says it, and the bar's and the panel's scrubbers stay seekable
	has(SCREENS, "seekable: false,", "a detached row's wave");
	has(ROW, "seekable={row.wave.seekable !== false}", "the caller's word, and the default is a press");
})

test("a new record's face morphs from the old series, and it is not the ink's clock", () => {
	// **the owner's morph** (2026-12-06: *"example peaks animate between one value
	// and another"*): a payload's identity change is one one-shot blend, not a
	// clear-to-hairline. `blend` is `@utils/peaks`' own — the resampling rule lives
	// there, and a cell beside it pins that two lengths morph whole
	has(WAVE_BODY, "blend,", "the helper is the peaks module's");
	has(WAVE_BODY, "const HOLD_MS = 1200;", "a face is held across the change, not dropped");
	const trig = WAVE_BODY.match(/\$: if \(peaks !== seen_peaks\) \{([\s\S]*?)\n\t\}/);
	assert.ok(trig, "a payload's identity is the trigger");
	assert.match(trig[1], /const from = held \?\? was;/, "the new face is drawn from the one on the glass");
	assert.match(trig[1], /morph_begin\(from\)/, "…as one blend");
	assert.match(trig[1], /if \(!seen_peaks\) held = null;/, "a record that never answers is the hairline after the hold");
	assert.match(WAVE_BODY, /if \(!from \|\| still\(\) \|\| typeof requestAnimationFrame !== "function"\) return;/, "reduced motion cuts the morph");
	assert.match(WAVE_BODY, /morph_start = Date\.now\(\)/, "the page's one clock, never performance.now");
	has(WAVE_BODY, "requestAnimationFrame(morph_tick)", "the one-shot runs on frames");
	has(WAVE_BODY, "cancelAnimationFrame(morph_raf)", "and stops");
	has(WAVE_BODY, "halt();\n\t\tmorph_stop();", "a destroyed face stops its morph");
	// the shape reads the blend at each pose's own resolution, so the last frame
	// is the very shape the resting drawing keeps — and a held face is drawn as it
	// was while the next ask is out
	has(WAVE_BODY, "$: drew = morphing ? blend(morph_from, peaks, morph_t, W) : (peaks ?? held);");
	has(WAVE_BODY, "$: rang = morphing ? blend(morph_from, peaks, morph_t, RING_N) : (peaks ?? held);");
	// **it is not the drawing clock**: the ink's advance still rebuilds no path,
	// and the morph's frames build exactly the two shapes they always build
	assert.match(WAVE_BODY, /\$: strip_d = strip_path\(columns\);/);
	assert.match(WAVE_BODY, /\$: band_d = ring_path\(ring_points\(fold\(rang, RING_N\), R, IN\)\);/);
	// **a held face is not an arrival**: the rise's class stays on across the gap,
	// so the morph is not drawn over a second `rise`
	assert.equal((WAVE_BODY.match(/class:risen=\{\!\!\(peaks \?\? held\)\}/g) ?? []).length, 2);
});

test("a face arrives as ink, and the box a caller gave it leaves as ink", () => {

	// the in is the drawing's own (a component can play an intro)…
	has(WAVE_BODY, 'import { dip, still } from "@utils/dip"', "one spelling of the gesture");
	has(WAVE_BODY, '<div class="face" class:inert={!seekable} style={ink ? `color: ${ink}` : null} in:dip>');
	// …and the out is the host's, on the element that holds the face: Svelte 4
	// refuses a transition on a component and destroys it without one, so a
	// wrapper's outro is the only honest place for it
	for (const [file, src, box] of [
		["SoundPill", PILL, '<div class="wavebox" out:dip>'],
		["Player", PLAYER, '<div class="wavebox ringbox" out:dip>'],
		["VidniTransport", TRANSPORT, '<div class="dial" data-vidni-ring={ring_up ? "up" : "down"} out:dip>'],
	]) {
		has(src, 'from "@utils/dip"', `${file} imports the gesture`);
		has(src, box, `${file} plays the out on the box that holds the face`);
	}
	// **except the one host whose box is a list item** — the room's row
	// (`apps/talebox/Screens.svelte`). Svelte 4 removes a keyed `{#each}` item with
	// `outro_and_destroy_block`, which keeps the item's DOM in the flow until every
	// pending outro inside it ends; a row is in the flow, so its 170 ms guest was
	// ten frames of a row that no longer exists, standing 122 px below where the
	// page's strips had been and 93 px below where they settle (the owner's 17.78 s
	// of home, `#268`). The bar the row leaves
	// for is an `{#if}`, which Svelte removes at once — so the room's two surfaces
	// are both cuts, and its cell is `apps/talebox/screens.test.js`'s.
	assert.doesNotMatch(ROW, /\bout:dip\b/, "a row leaves as a cut: its box is the list's");
	// **reduced motion cuts the decoration, and only the decoration**: the query
	// lives in one place and zeroes the transition there
	has(DIP, '"(prefers-reduced-motion: reduce)"');
	has(DIP, "duration: still() ? 0 : ms");
	// the strip's rise keeps its own switch, and the played ink has none
	const reduce_block = WAVE_BODY.slice(WAVE_BODY.indexOf("@media (prefers-reduced-motion: reduce)"));
	assert.match(reduce_block, /\.bar path\.risen \{\s*animation: none;/, "the rise is a cut under reduce");
	assert.doesNotMatch(reduce_block, /played|head|swept|will-change: auto/, "the data is never suppressed");
});

test("the drawing clock and the gesture are what the component says they are", () => {
	// the header may not keep describing the old design
	assert.doesNotMatch(WAVE, /Nothing here animates on its own/);
	assert.doesNotMatch(WAVE, /costs no frames at all\.\s*\n\s*\n/);
	has(WAVE, "@utils/ink", "the header names the clock");
	has(WAVE, "A face follows a drawing clock");
	has(WAVE, "A sound that is not\n\tplaying costs **no frames at all**");
	// and the helper keeps the one rule that makes it a clock rather than a
	// sample: a re-anchor never rewinds the ink
	has(INK, "The drawing clock never rewinds");
	has(INK, "Math.max(carried, carried + (sample_at - carried) * k)");
});

test("the screen's own player is reached: its ring's clock and its rows' samples are page clocks", () => {
	// **the ring on the cast screen** (`VidniTransport`) is fed by the stage,
	// which reads the shell's element — a `currentTime` on *this* page's clock
	// (`@stores/sound`), never a remote stamp
	has(VIDNI, "position={$sound.position}", "the room's ring gets the element's own head");
	has(TRANSPORT, "export let position = 0", "the transport's ring is a prop, not a store of its own");
	has(TRANSPORT, "playing={sound_playing}");
	has(TRANSPORT, 'pose="ring"');
	// **a hand's row of a screen** (`Screens`) is the room's sample, and its
	// anchor is an *age turned into a page instant* — `cue.js::seen_at`, not
	// `box_time - page_time` (`docs/vidni.md` §6). **One gate and one arithmetic**:
	// the row asks `cue.js::screen_at`, which is `transport_of` over `row_at`, so a
	// still's row has no second and no surface re-spells the rule (§7.3)
	has(SCREENS, "screen_at(row, now)", "the row's clock is the door, on the page's clock");
	// **the strip's props are the room's fold, handed to the row** (4a, a *location*
	// change): the same second and the same live flag, read off the same expressions
	has(SCREENS, "position: screen_at(row, now) ?? 0", "and the row's strip is drawn from it");
	has(SCREENS, "playing: live_of(row)");
	assert.doesNotMatch(SCREENS, /sampled_at: channel_of\(row\)\.sampled_at/, "never the device's stamp");
	assert.doesNotMatch(SCREENS, /Date\.now\(\) - .*\.at\b/, "never a box stamp subtracted from a page clock");
	// the row's tick is what moves it between beats, and the component then runs
	// the clock between ticks: the strip's `position` really does change
	has(SCREENS, "setInterval(() => (now = Date.now()), 1000)");
});

test("a record's own player draws the bar while a screen stands, and presses where the bar's truth is", () => {
	// **the other half of the owner's report** (2026-11-29): a viewer's player read
	// `$sound` and so drew the **paused palm** under a playing room — an attach
	// pauses the hand's element (§7.2), so the strip froze (the drawing clock only
	// runs on `playing`) and the dial did not follow the screen's position. The
	// player asks the bar's one fold (`strip_of_bar`, the same one rilti's bar
	// reads), and its presses go where the bar's truth is.
	has(PLAYER, 'import { bar$ as bar, bar_acts, playing_on } from "@stores/bar"');
	has(PLAYER, 'import { strip_of_bar, CLOCK_TICK_MS } from "../../apps/talebox/cue.js"');
	has(PLAYER, "$: strip = strip_of_bar($bar)");
	has(PLAYER, "$: room = !!strip && !!rid && String(strip.id) === rid");
	has(
		PLAYER,
		"$: current = room ? strip.position : following ? follow.position : mine ? $sound.position : 0",
	);
	has(
		PLAYER,
		"$: playing = room ? strip.playing : following ? follow.playing : mine ? $sound.playing : false",
	);
	assert.match(PLAYER, /\$: total = room\s*\?\s*strip\.duration/, "the length is the room's too");
	assert.doesNotMatch(
		PLAYER,
		/\$: playing = mine \? \$sound\.playing : false/,
		"never the palm's playing while the bar is a screen's",
	);
	// **the presses follow the bar** (§7.2, §7.3): play/pause and a seek on that
	// face are acts at the screen, through the one spelling of the three acts
	assert.match(PLAYER, /if \(room\) return bar_acts\?\.toggle\(\)/);
	assert.match(PLAYER, /if \(room\) return bar_acts\?\.seek\(/);
	// …and `@stores/bar` publishes them without importing the room's socket
	has(read("../stores/bar.js"), "export let bar_acts = null");
	has(read("../stores/bar.js"), "export const route_bar = (acts) => (bar_acts = acts)");
	has(read("../stores/screens.js"), "route_bar({ toggle: bar_toggle, seek: bar_seek");
	// **the fold's clock is anchored on the page** (`docs/vidni.md` §6): the same
	// arithmetic `Screens.svelte` draws a room's row with — `cue.js::seen_at` turns
	// the row's age into a page instant, never the device's stamp against `Date.now()`
	const HAND = read("../stores/hand.js");
	const AGE = read("../../apps/talebox/cue_age.js");
	// **one arithmetic for a row's clock** (`docs/vidni.md` §6): `cue_age.js::row_at`
	// turns the row's age into a page instant, and the claimed bar and the room's
	// own list both draw it — never `sampled_at` against `Date.now()`
	has(AGE, "export function row_at(group, row, now = Date.now())");
	has(AGE, "seen_at(row, now)");
	// …and the second the bar publishes **is that arithmetic, held per clock group**
	// (`hand.js::hold`, §7.1's hold, `docs/ui/rilti.md` §12.19): the page's number
	// is wrapped by the box's own sample, so a pause — a *word* the box merges onto a
	// last sample — cannot carry the published head backwards. The wrap is the fact
	// asserted here: a `position:` that skipped `hold` would rewind the bar.
	assert.match(
		HAND,
		/const bed_line = hold\(device, "bed", state, drawn, now\)/,
		"the bed's second is the page's, held by the box's sample",
	);
	assert.match(HAND, /const show_line = film \? hold\(device, "show", state, drawn, now\) : null/);
	// …and the word a play/pause publishes is the same line's, so a sample's echo
	// cannot flip the glyph back under a press that the box already answered
	assert.match(HAND, /playing: bed_line\.playing/);
	assert.match(HAND, /playing: show_line \? show_line\.playing : false/);
	// …and the number it holds is that arithmetic, read in the mechanism itself
	assert.match(HAND, /const drawn = row_at\(row\?\.\[slot\], row, now\)/, "the hold reads the page's second");
	assert.doesNotMatch(HAND, /bar_at\(null, bed, Date\.now\(\)\)/, "never two machines' clocks subtracted");
});

test("a record's own player follows a screen playing it when this page is not the hand on it", () => {
	// **the owner's *still*** (2026-11-29): a screen plays the record, the inspector
	// is opened on a page that is **not attached to that screen** — the bar's echo
	// is `null` there (`hand.js`'s claim publish), so the face needs the **roster's** fact
	// (`@stores/bar::playing_on`), never the bar's.
	has(PLAYER, 'import { screens$ } from "@stores/hand"');
	has(PLAYER, "if (bar_acts) stop_rows = screens$.subscribe", "the roster is read only where a room is loaded");
	assert.doesNotMatch(
		PLAYER,
		/from "@stores\/screens"/,
		"a common player never drags the room's socket in (the roster is @stores/hand's)",
	);
	// **the fold, on this page's clock** — a row's age becomes an instant here, and
	// one second between rows is the house's tick (`CLOCK_TICK_MS`, never a literal)
	has(PLAYER, "let now = Date.now()");
	has(PLAYER, "$: follow = playing_on(rows, rid, now)");
	has(PLAYER, "if (following?.playing) now = Date.now()");
	has(PLAYER, "}, CLOCK_TICK_MS)");
	// **whose record it is**: a record **this hand holds** is the hand's, playing or
	// paused — `mine`, never `$sound.playing`. The old rule read the *word*, so the
	// second after a press the palm still held the record and the face had already
	// handed itself to a screen's row: a clock seconds from the one it drew (the
	// owner, 2026-11-25: *the backtrack also happens when pausing a detached
	// screen*). A screen's row is the face's only when this hand holds nothing at
	// all — the viewer a page opens cold, the case this rule was written for; and
	// attached, the bar wins too.
	has(PLAYER, "$: following = !room && !!follow && !mine");
	assert.doesNotMatch(
		PLAYER,
		/following = !room && !!follow && !\(mine && \$sound\.playing\)/,
		"a held record is the hand's whether or not it is sounding",
	);
	// **the words**: the face says which screen it is following (`here is where`)
	has(PLAYER, 'data-follow={following ? follow.device : ""}');
	has(PLAYER, "data-follow-said");
	has(PLAYER, 'place={following ? follow.name : ""}');
	// **no press becomes a second sound**: while following, every press moves
	// nothing here — never the palm's element under the room's
	const presses = PLAYER.slice(PLAYER.indexOf("export async function play"), PLAYER.indexOf("export function push("));
	assert.equal(
		(presses.match(/if \(following\) return;/g) ?? []).length,
		5,
		"play/pause/toggle/seek/tile-seek all stop at a screen this page does not own",
	);
	assert.ok(
		presses.indexOf("if (following) return;") < presses.indexOf("await sound_play({"),
		"the follow gate stands before the element is started, never after",
	);
	// **and the local player is unchanged when there is nothing to follow**: the
	// element's own road is still there, greased by `mine`
	has(PLAYER, "await sound_play({", "a hand with no screen still plays its own element");
	has(PLAYER, "if (mine) sound_toggle();");
});

test("a cast row's clock is a page clock: a screen whose clock is wrong still moves the strip", () => {
	// **the arithmetic the row's strip is drawn from**, on a fixed clock: the
	// roster's row (`age_ms` from the box, `heard_at` from this page), the
	// device's own `sampled_at` deliberately a million — it is never read.
	const row = {
		at: 500,
		age_ms: 200,
		heard_at: 10_000,
		bed: { position: 42, duration: 300, playing: true, sampled_at: 1_000_000 },
	};
	const sample = (now) => bar_at(null, { ...row.bed, sampled_at: seen_at(row, now) }, now);
	const a = sample(10_000);
	const b = sample(11_000);
	assert.equal(a, 42.2, "the row's age becomes the instant this page read it (10 s − 0.2 s)");
	assert.equal(b, 43.2, "a page second later is a second of sound — the device's stamp is not consulted");
	assert.ok(b - a > 0.99 && b - a < 1.01, "linear on the page's own clock");
	// a paused row is its own number, and does not tick
	const paused = bar_at(null, { ...row.bed, playing: false, sampled_at: seen_at(row, 20_000) }, 20_000);
	assert.equal(paused, 42);
});
