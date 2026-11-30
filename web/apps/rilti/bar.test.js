/**
 * **Rilti's bar is the room's bar** (`docs/vidni.md` §7.2, §7.3, §7.13) — the
 * owner: *"why is the Rilti player still not agreeing with what our player is
 * showing"*. The two bars were two derivations, and every state they spelled
 * twice drifted: a bare cast's second line, a still over a stopped room, the
 * sleeve, `landing` (the device id where the room said the name), `quiet` (a
 * live bar over a dead screen, writing presses into the void), `taken`, and a
 * refusal (`won't play:`) the room drew and rilti did not.
 *
 * **One fold now** (`cue.js::strip_of_bar` over `@stores/bar::bar$`), so this
 * file is two halves: a **source guard** that the second copy is gone from
 * `Bar.svelte` (the house's tool for "one surface reads this and not a second
 * copy" — `apps/talebox/home.test.js`'s shape), and a **driven** cell that folds
 * the bar the way the component reads it, state by state, so a regression in the
 * store is a failure here and not only in the owner's eye.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { get } from "svelte/store";

import { attach$, bar$, remote$ } from "../../common/stores/bar.js";
import { attached$ } from "../../common/stores/queue.js";
import { sound } from "../../common/stores/sound.js";
import {
	LANDING_SAID,
	QUIET_SAID,
	TAKEN_SAID,
	attach_row,
	claim_said,
	strip_of_bar,
} from "../talebox/cue.js";

const BAR = readFileSync(new URL("./Bar.svelte", import.meta.url), "utf8");
/** **the drawing is `ScreenRow`'s** (`docs/ui/rilti.dedup.md` §3; the owner,
 *  2026-12-03, overruling the audit's *"don't touch Bar.svelte"*: *bar too*). A
 *  cell about a glyph, a line or a box reads the row; a cell about a fold, a verb
 *  or the wrapper's hooks reads `Bar.svelte`. */
const ROW = readFileSync(new URL("../talebox/ScreenRow.svelte", import.meta.url), "utf8");
/** the row's own stylesheet, so a cell about a box reads the rules that draw it */
const css_of = (source) => source.slice(source.indexOf("<style>"));

/** the bar as it stands, without touching what stands — `attached$` is *which
 *  screen* and `attach$` the reading's facts, so a case about the pair sets both */
const bar_now = () => {
	let seen = null;
	const stop = bar$.subscribe((v) => (seen = v));
	stop();
	return seen;
};

/** the bar, once, for one echo, one attachment and one truth for which screen */
const bar_of = (echo, attach = {}) => {
	// **two writes, the way life makes them** (`@stores/screens::attach`): the
	// screen first (`bar.js` clears the facts when it empties), then the facts
	attached$.set(attach.attached || null);
	attach$.set({ attached: "", name: "", quiet: false, taken_at: 0, held_by: "", held_at: 0, ...attach });
	remote$.set(echo);
	return bar_now();
};

/** a screen's echo, with only what a case cares about */
const echo = (patch = {}) => ({
	device: "tv",
	name: "TV",
	id: "",
	kind: "",
	title: "",
	place: "",
	position: 0,
	duration: 0,
	playing: false,
	present: null,
	home: "gear",
	error: "",
	...patch,
});

const room = (echo, attach = {}) => strip_of_bar(bar_of(echo, attach));

test("the second bar is gone: rilti reads the room's fold", () => {
	// every private copy the pass deleted, one at a time — a second derivation of
	// one screen is the bug, not the spelling
	assert.match(BAR, /strip_of_bar\(\$bar\)/);
	for (const gone of [
		/\bblank_remote\(/, // its own "a screen's nothing" bar
		/\blocal_session\b/, // its own queue/vs-screen session comparison
		/\bstate_said\(/, // its own three words for a screen
		/exclusive_of\(/, // its own film test (`bar$` decides)
		/no_prev = film[\s\S]{0,80}?true/, // the dead Back on every attached screen
		/\bremote\$/, // the echo read directly, not through the bar
		/\$:\s*remote\s*=/, // …nor a local spelling of it
		/\$:\s*pending\s*=/, // the act in flight is the bar's
	])
		assert.doesNotMatch(BAR, gone);
	// **the transports are the room's own presses**, so a medium cannot be
	// decided twice (`screens.js::bar_toggle`/`bar_prev`/`bar_skip`)
	assert.match(BAR, /import \{[^}]*\bbar_toggle\b[^}]*\} from "@stores\/screens"/s);
	assert.match(BAR, /bar_prev/);
	assert.match(BAR, /bar_skip/);
	// **what is genuinely rilti's stays**: the hand's own queue, its sleeve when the
	// session is the same picture, the opened player, and its own write refusals
	assert.match(BAR, /\$: on_queue = /);
	assert.match(BAR, /\$: own = on_queue && pose === "own"/);
	assert.match(BAR, /\$: same_session = /);
	assert.match(BAR, /\$queue\$\?\.cover/);
	// **a refusal is drawn here too, and it is the room's** (§7.6): the screen's own
	// sentence, said on the line where the press was. The bar's *own* write
	// refusals went with the panel's second transport — rilti presses screens
	// through the room's three presses now, which report by echo — so the one
	// refusal left is the reading's, and this holds it where the owner can see it
	assert.match(BAR, /\$: refused_said = strip\?\.error_said/);
	// ……and the sentence slot is one string (§12.4.9): a refusal takes it in its
	// own tone (`line_tone`), beside an act on its way and another hand's sentence
	// …the fold is the bar's, the line is the row's (`row.said` in `bar` shape)
	assert.match(BAR, /said: line_said,/);
	assert.match(ROW, /\{row\.said\}/);
	assert.match(BAR, /\$: line_said = faint_said \|\| screen_said \|\| refused_said/);
});

test("the bar's two lines, one sleeve, and one ✕ (§12.2, §12.4.2, B2/B3)", () => {
	// **the loud line is the name the buttons act on** — `on_bar` is the room's
	// record while a reading stands, and its `title` is the loud channel's word
	// (`cue.js::channels_of`), so the strong line is never a file name. It is the
	// keyed copy of a cross-fade (`transition:dip`), so a track change moves the
	// words and never the row (`ScreenRow.svelte`'s `.line` cells)
	assert.match(ROW, /<strong transition:dip\s*\n?\s*>\{row\.title\}/);
	assert.match(BAR, /title: on_name,/);
	// …and a transport's sentence rides that line, never the picture's (§12.4.9, B7)
	assert.match(ROW, /\{#if row\.act\}<i class="sending">/);
	assert.match(BAR, /act: loud_said,/);
	// **the faint line is the other channel** — its own cell in `.what`, so the
	// lane's `BAR_FIT` reads the same element it always did, and the same keyed
	// cross-fade keeps its height while the words change
	assert.match(ROW, /<span class="line faint">/);
	assert.match(ROW, /<span class="stopped" transition:dip>\{row\.stopped\}/);
	assert.match(BAR, /stopped: \$sound\.error \? STOPPED_SAID : ""/);
	assert.match(ROW, /\{:else if row\.said\}/);
	assert.match(ROW, /\{:else\}\s*<span transition:dip>\{faint\}<\/span>/);
	assert.match(BAR, /line: album_line,/);
	assert.match(BAR, /\$: album_line = words\.faint/);
	// **the two words are the door's** (`cue.js::words_of`): the bar hands it the
	// facts it alone has — the hand's queue entry, its element, the facts door's
	// name — and never joins or orders them itself (the owner: *why isn't this
	// title logic also the same one used in rilti's player*)
	assert.match(BAR, /\$: words = on_bar\s*\n?\s*\? words_of\(\{/);
	assert.match(BAR, /on_bar\.local/);
	assert.match(BAR, /\$: on_name = words\.strong/);
	// **the sleeve is the presentation's while it stands** (§12.2): `same_session`
	// yields, and a note (chunk's record) wears the blank rather than a broken ask
	assert.match(BAR, /\$: presenting = !!strip\?\.over/);
	assert.match(BAR, /presenting\s*\? chunk_owned\(strip\.over_kind\)/);
	assert.match(BAR, /: strip\.over\b/);
	// **one `✕`, drawn only where a dismiss can act** — the title is the fold's
	// (`Take the picture down`), 2.6rem like every act, and its ink is the panel's
	// tail `✕`'s own grammar
	assert.match(ROW, /\{#if row\.take\}/);
	assert.match(ROW, /class="take"[\s\S]{0,240}?dispatch\("take"\)/);
	assert.match(ROW, /aria-label=\{row\.take\}/);
	// …and the word and the press are the bar's fold and the bar's verb
	assert.match(BAR, /take: strip\?\.faint\?\.act \?\? ""/);
	assert.match(BAR, /on:take=\{take_down\}/);
	assert.match(BAR, /function take_down\(\) \{[\s\S]{0,160}?cast\(\$bar\.device, "dismiss"\)/);
	// **the ✕'s ink is the panel's tail `✕`'s own grammar** (§12.2, §12.10, B3):
	// `--text-muted` at rest, `--text-bright` on hover/focus, `--tone-bad` at 14 %
	// as its ground. The bar's rewrite dropped the rule with the old acts block,
	// and the one destructive act read as the transport beside it; it is worn by
	// the *live* ✕ again (`{#if strip?.faint?.act}` above), and the tail's own
	// `.drop` keeps the same ink one surface over.
	assert.match(css_of(ROW), /\.acts \.take:hover:not\(:disabled\),[\s\S]{0,120}?--tone-bad[^;]*14%/);
	// **0 px of height, in this pass's spelling** (§12.16): the two lines keep their
	// sizes inside `.open` (**1.05em / 0.9em, all of *its* font-size** — so a
	// `<button>` and a `span` measure one row), the strip stays one row, and the
	// numbers ride the peaks' band instead of owning a line of their own (the owner,
	// 2026-12-03: *push up those numbers into the seeker/peaks — they're not
	// interactive anyway*), so the band costs the bar no third row
	assert.match(css_of(ROW), /\.strip \.what \.line\.loud > strong \{[^}]*font-size: 1\.05em/s);
	assert.match(css_of(ROW), /\.strip \.what \.line\.faint \{[^}]*font-size: 0\.9em/s);
	// **the room's own band is not the bar's**: the row's `.top .what` and the
	// bar's `.strip .what` are two type scales, so one rule cannot size both
	assert.match(css_of(ROW), /\.top \.what strong \{/, "the room's words keep their own size");
	assert.match(css_of(ROW), /\.strip \{[^}]*display: flex/s);
	assert.match(css_of(ROW), /\.at,\s*\n\t*\.playing \{[^}]*position: absolute/s);
});

test("a bare cast: the record at the record's name, and no second line to disagree about", () => {
	// one record on the screen, no list — the bar names the record (its title word,
	// else the facts door's) and the room has nothing else to say about it
	const bar = room(echo({ id: "song_1", kind: "audio", title: "", playing: true, position: 30, duration: 200 }), {
		attached: "tv",
		name: "TV",
	});
	assert.equal(bar.pose, "bar");
	assert.equal(bar.id, "song_1");
	assert.equal(bar.transport, true);
	assert.equal(bar.session, "", "a lone record has no session to number");
	assert.equal([bar.over_said, bar.artist, bar.place].filter(Boolean).join(" · "), "", "no second line");
});

test("a still over a stopped room: a picture on the screen, not 'nothing playing'", () => {
	// the room's own word for what is up is the **loud line** now (§12.4.6):
	// `a picture on the screen`, with the bed's channel empty beneath it — shown,
	// not named, and the sleeve is the picture's own
	const bar = room(echo({ present: { record: "pic_1", kind: "raster", at: Date.now() } }), {
		attached: "tv",
		name: "TV",
	});
	assert.equal(bar.still, "a picture", "the kind's own word, still");
	assert.equal(bar.said, "nothing playing", "the screen's state word (§12.4.13)");
	assert.equal(bar.transport, false);
	assert.equal(bar.id, "", "a still with no bed under it is nobody's transport record");
	assert.equal(bar.title, "a picture on the screen", "the loud line is its phrase");
	assert.equal(bar.over_said, "a picture on the screen", "words, not a sentence about a bed nobody has");
	assert.equal(bar.faint.said, "nothing playing");
});

test("a picture over music: the song is loud, the picture is the faint line", () => {
	const bar = room(
		echo({
			id: "song_1",
			kind: "audio",
			title: "Sour Candy",
			playing: true,
			position: 12,
			duration: 200,
			present: { record: "pic_1", kind: "raster", at: Date.now() },
		}),
		{ attached: "tv", name: "TV" },
	);
	assert.equal(bar.id, "song_1", "the transport's record, never the picture's (§12.1)");
	assert.equal(bar.transport, true, "the bed under it is still what a press acts on");
	assert.equal(bar.playing, true);
	assert.equal(bar.position, 12);
	assert.equal(bar.title, "Sour Candy", "the loud line is the song's");
	assert.equal(bar.over_said, "a picture over the music");
	assert.equal(bar.faint.kind, "raster", "the sleeve is drawn of the picture");
	assert.equal(bar.faint.act, "Take the picture down", "one ✕, where a dismiss can act");
});

test("a film: its own clock, its own transport, and the bed as one word", () => {
	const bar = room(
		echo({
			id: "song_1",
			kind: "audio",
			playing: false,
			position: 40,
			duration: 200,
			present: { record: "film_1", kind: "video", playing: true, position: 7, duration: 90 },
		}),
		{ attached: "tv", name: "TV" },
	);
	assert.equal(bar.film, true);
	assert.equal(bar.id, "film_1");
	assert.equal(bar.transport, true);
	assert.equal(bar.position, 7, "the film's second, not the paused bed's 40");
	assert.equal(bar.playing, true);
	// **the bed is one word, never a name** (§12.4.5): a paused channel has no clock
	assert.equal(bar.faint.said, "the music, paused");
	assert.equal(bar.over_said, "a video on the screen", "the card's phrase for what is up");
	assert.equal(bar.faint.act, "Take the video down");
});

test("landing and quiet: the screen's name, one sentence, and no transport", () => {
	// **landing** — a screen picked a beat ago whose echo has not landed: the bar is
	// about the screen and prints the *name* the room prints, never the device id
	const landing = bar_of(null, { attached: "babab-dabab", name: "Kitchen" });
	assert.equal(landing.pose, "landing");
	assert.equal(landing.name, "Kitchen");
	assert.equal(landing.transport, false);
	assert.equal(strip_of_bar(landing), null, "there is no reading to fold");
	assert.equal(LANDING_SAID, "waiting for the screen…");
	// **quiet** — the screen went under the hand: the same nothing, and the one
	// sentence is the room's (`cue.js::claim_said`, `QUIET_SAID`); rilti used to
	// draw a live bar and write presses into the void
	const quiet = bar_of(null, { attached: "babab-dabab", name: "Kitchen", quiet: true });
	assert.equal(quiet.pose, "quiet");
	assert.equal(strip_of_bar(quiet), null);
	assert.equal(claim_said({ quiet: true }), QUIET_SAID);
	// **taken** — the sentence outlives the detach that followed it, and expires
	// with authority (`bar$` folds the clock)
	const taken = bar_of(null, { taken_at: Date.now() });
	assert.equal(taken.taken, true);
	assert.equal(claim_said({ taken: taken.taken }), TAKEN_SAID);
	assert.equal(bar_of(null, { taken_at: Date.now() - 31 * 60_000 }).taken, false);
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
});

test("a refusal is the room's sentence, drawn here too", () => {
	// `won't play:` was never drawn in rilti: the screen's error rides the bar now
	const bar = room(echo({ error: "media" }), { attached: "tv", name: "TV" });
	assert.equal(bar.error_said, "won't play: the element refused it");
});

test("one truth for which screen: the bar and its door row cannot disagree", () => {
	// **the owner's report, 2026-11-28**: *take it with me* let go of the screen and
	// the room and home drew *detached* while this bar still read it — the pose
	// `landing` (*"waiting for the screen…"* under the screen's name) and the door
	// row saying *Attach*. One truth for which screen (`attached$`); `attach$` is
	// the reading's facts, and rilti reads the same fold the room does.
	const row = {
		device: "kitchen",
		name: "Kitchen",
		at: Date.now(),
		bed: { kind: "album", source: "k", index: 0, playing: true, at: Date.now() },
	};
	// attached, the way `@stores/screens::attach` leaves it
	attach$.set({ attached: "kitchen", name: "Kitchen", quiet: false, taken_at: 0, held_by: "", held_at: 0 });
	attached$.set("kitchen");
	remote$.set(null);
	assert.equal(bar_now().pose, "landing");
	assert.equal(bar_now().name, "Kitchen", "a landing bar prints the screen's name, never a device id");
	assert.equal(attach_row([row], String(get(attached$) ?? "")).act, "detach");

	// **the let-go** — `attached$` alone, with no wire write in the path
	attached$.set(null);
	const gone = bar_now();
	assert.equal(gone.pose, "own", "the bar is the hand's own again, never a screen it left");
	assert.equal(gone.name, "", "…and no screen's name is left on it");
	assert.equal(strip_of_bar(gone), null, "a detached bar has no reading to fold");
	assert.equal(get(attach$).attached, "", "the reading's facts name no screen either");
	assert.equal(attach_row([row], String(get(attached$) ?? "")).act, "attach", "the row and the pose agree");

	// **the reverse**: another screen's stale facts lend nothing
	attached$.set("kitchen");
	attach$.set({ attached: "tv", name: "Tv", quiet: false, taken_at: 0, held_by: "", held_at: 0 });
	assert.equal(bar_now().pose, "landing");
	assert.notEqual(bar_now().name, "Tv", "a stale name from another screen is not this attachment's");
	remote$.set(echo({ device: "kitchen", name: "Kitchen" }));
	assert.equal(bar_now().pose, "bar");
	assert.equal(bar_now().name, "Kitchen");
	remote$.set(null);
	attached$.set(null);
});

test("the wash is a fact about the picture: it is kept, and crosses to the next", () => {
	// **the owner's rule for a track change** (2026-12-06: *"cover doesn't fade
	// in/out if it's the same cover"*): the sleeve's URL is the wash's identity
	// (`@utils/media::same_cover`), so a re-render of the same picture never
	// re-samples the hue — and a *different* picture is sampled while the old hue is
	// still worn (the `.now` transition carries it across), never snapped through
	// the fallback first
	assert.match(BAR, /\$: if \(!same_cover\(tint_url\(cover\), tint_for\)\)/);
	assert.match(BAR, /const src = tint_url\(id\)/);
	// the one line that made every change flash: the hue was cleared before the new
	// sample had a chance to land
	assert.doesNotMatch(BAR, /tint_for = cover;\s*\n\s*tint = "";/);
	assert.match(css_of(BAR), /transition: --bar-tint/);
});
