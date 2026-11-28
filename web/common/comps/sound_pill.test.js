/**
 * **One pill, one serration** — the shapes a person sees, pinned where a cell
 * test can hold them (the house style for the things a pure function cannot say:
 * `registry.test.js` and `read.test.js` read their sources the same way).
 *
 * What this guards is drift, not behaviour: the same transport drawn twice goes
 * out of step the first time somebody tunes it, and the corner pill it replaced
 * is the one shape that must not come back. The swell's arithmetic is
 * `@utils/serration.test.js`'s; this is only *where the ink is*.
 */
import test from "node:test";
import assert from "node:assert";
import fs from "node:fs";
import { strip_comments } from "../../lint_islands.js";

const read = (path) => fs.readFileSync(new URL(path, import.meta.url), "utf8");
import { room_source } from "../../common/stores/room_source.js";
/** **The room under *you*** — the one component both pages mount, and the only
 *  place the pill is wired (`apps/talebox/Screens.svelte`). */
const slot = () => read("../../apps/talebox/Screens.svelte");

test("the corner transport is gone, and the machine says a sound is playing another way", () => {
	const machine = read("./Machine.svelte");
	// the corner pill was a transport on the top edge: its hook, its timers, its
	// store verbs and its ✕ all went with it
	assert.doesNotMatch(machine, /data-play="transport"/);
	assert.doesNotMatch(machine, /transport_side|sound_toggle|sound_stop|retiring/);
	// what the machine kept is the serration's bend — the top edge bending along
	// the record while a sound plays (the owner's sketch, docs/ui/chrome.md)
	assert.match(machine, /<Serration\b/);
});

test("the pill is one component, and the room under *you* is the only place it is wired", () => {
	const player = read("./Player.svelte");
	const shell = strip_comments(read("../../apps/talebox/Shell.svelte"));
	const home = strip_comments(read("../../apps/talebox/Home.svelte"));
	const pill = read("./SoundPill.svelte");
	const room = slot();

	// the strip pose does not draw its own capsule any more — it renders the pill
	assert.match(player, /<SoundPill\b/);
	assert.doesNotMatch(player, /class:pill=/, "the capsule is SoundPill's, not the player's");

	// **one owner of the slot** (the owner, 2026-11-27: *a list of screens under
	// you*): the launcher's corner and home both mount the room, and the room is
	// the only file that mounts the pill for the bar
	assert.match(shell, /<Screens\b/);
	assert.match(home, /<Screens\b/);
	assert.doesNotMatch(shell, /<SoundPill\b/, "the launcher spells no second slot");
	assert.doesNotMatch(home, /<SoundPill\b/, "…and neither does home");
	// the room's order: who you are, then the screens, then this hand's own sound
	const card = shell.indexOf("<Identity />");
	assert.ok(card > -1 && shell.search(/<Screens\b/) > card, "the room hangs under the identity card");

	// the three things the sketch asks for, and the door that is the pill itself
	assert.match(pill, /pose="strip"/);
	assert.match(pill, /data-play="clock"/);
	assert.match(pill, /class="words"/);
	assert.match(pill, /class="door"/);
	// one clock, one rule: the length while paused, the head while playing — and
	// both through the house's played second, which floors them together
	assert.match(pill, /playing \|\| scrubbing\s*\?\s*played_pretty\(position\)/);
	// …and the room hands the cast card a press that says what it does: **the
	// pill's own cast door** (`SoundPill`'s `cast`, left of ⏮), because the strip
	// that said *this hand* and *Cast* in a word is gone (the owner, 2026-12-03:
	// *remove the row that says this hand + cast button and instead put the cast
	// button on the left side of the controls like we did in rilti's player*)
	assert.match(room, /on:door=\{toggle_card\}/);
	// **a door exists only if it can act** (`cue.js::cast_door_of`): the word the
	// room's own row wears comes from the screens, not from a literal. **The
	// pill's own cast button is gone** (2026-11-28, the audit): no caller passed
	// `cast`, so it was a glyph nothing could reach — the room's rows are
	// `ScreenRow`'s and their door is its own (`docs/vidni.md` §7.13).
	assert.match(room, /door: \$door\$/);
	assert.doesNotMatch(pill, /export let cast|\{#if cast\}/);
});

test("the clock is the house's, never a spelling of its own", () => {
	for (const [name, src] of [
		["Player.svelte", read("./Player.svelte")],
		["SoundPill.svelte", read("./SoundPill.svelte")],
	]) {
		assert.match(src, /import \{[^}]*played_pretty[^}]*\} from "@utils\/media"/, `${name} does not read the house's played second`);
		assert.doesNotMatch(src, /padStart\(2, "0"\)/, `${name} spells an m:ss of its own again — @utils/media::played_pretty is the spelling`);
		assert.doesNotMatch(src, /Math\.floor\(/, `${name} floors a second at the call site again — played_pretty owns the floor`);
		assert.doesNotMatch(src, /\bconst mss\b/, `${name} has grown a local clock again`);
	}
});

test("the capsule's fill is the band's, and a row around it never draws a second box", () => {
	const pill = read("./SoundPill.svelte");
	const room = slot();

	// **The shape is the pill's, the fill is the caller's** (owner, 2026-11-02: a
	// box inside a box). The default is the capsule every band with no surface of
	// its own gets, so a chat's row is painted exactly as before.
	assert.match(pill, /background: var\(--pill-fill, var\(--background-alt/, "the fill names a caller's word");
	// **a row that holds the pill gives it the surface**: the room's bar was that
	// row, and the pill inside it painted nothing — the "box inside a box" the strip
	// card used to have, one layer up. **4b draws the room's cards with
	// `ScreenRow`** (`docs/ui/rilti.dedup.md` §3), so the room holds no pill to
	// repaint: it draws its own `.pic` sleeve, and the retired `--pill-fill` override
	// is read off the row instead of the room's stylesheet
	const row = read("../../apps/talebox/ScreenRow.svelte");
	const row_css = row.slice(row.indexOf("<style>"), row.indexOf("</style>"));
	assert.doesNotMatch(room, /<SoundPill/, "the room mounts no pill: every card is `ScreenRow`");
	assert.match(row_css, /\.pic \{[^}]*width: 2\.4em/, "the row draws its own sleeve");
});

test("the room draws one sound at a time: the screen's bar, or this hand's own", () => {
	const room = slot();
	const home = strip_comments(read("../../apps/talebox/Home.svelte"));

	// **the rule the owner gave** (2026-11-27): *if any of the screens is attached
	// the normal LOCAL sound controls is hidden and what's shown for that screen's
	// row is the upgraded (attached sound controls, prev, play/pause, next, seek,
	// detach)* — one sound is one row, and the bar is the screen's (§7.2). The pose
	// is the attachment's (`Screens.svelte`, `cue.js::room_pose`), never the echo's:
	// an attached hand with no reading yet is *landing*, not detached.
	assert.match(room, /\$: pose = room_pose\(attached, \{ echo: \$bar\.remote, quiet \}\)/);
	// **and this hand's own row is no longer the detached one** (the owner, later:
	// *"if the palm is playing a song we shouldn't hide the palm's row when attached
	// … it makes the user think that nothing was playing locally"*): its gate is the
	// element's own body, and its facts are `@stores/sound`'s — `$bar` attached is the
	// **screen's** record (`bar.js:758`), and a row drawn from it drew the screen twice
	assert.match(room, /\$: held = !!\$sound\.src/, "the local row is the palm's body, whatever the pose");
	assert.doesNotMatch(room, /\$: held = pose ===/);
	assert.match(room, /sleeve: poster_of\(\$sound\.id, \$sound\.kind\)/);
	assert.match(room, /position: Number\(\$sound\.position\) \|\| 0/, "the palm's clock is the element's");
	// **the attached screen is the room's one list's favourite item** (§3, one call):
	// `here` is the whole of the head, so no screen is drawn in two places and
	// attaching cannot move it between components
	assert.match(room, /\{#each drawn as row \(row\.device\)\}/, "one list, keyed by the device");
	const attached = room.slice(room.indexOf("{#each drawn"), room.indexOf("{/each}"));
	assert.match(attached, /<ScreenRow/, "the attached screen's row is the one component");
	// the attached row is upgraded: back, play, next (a film's next is its own +10 s)
	// in the row, and **the let-go as the row's last glyph** — one press, the same one
	// rilti's bar wears, so an attached card is one object
	assert.match(attached, /prev: here \? \$bar\.transport/);
	assert.match(
		attached,
		/skip: here \? head_skip/,
		"a next is drawn only where there is one: a list is not a ring",
	);
	assert.match(room, /\$: head_door = \$bar\.transport\s*\n\t*\? "Let go"/);
	assert.match(attached, /on:door=\{\(\) => \(pose === "quiet" \? let_go_here\(\) : hold\.leave\(\)\)\}/);
	// …and a screen with **nothing to play** says its sentence in that same row: no
	// wave, no clock, no transport at a screen with nothing (§7.2) — **and its glyphs,
	// dimmed** (4c: the row does not re-earn its presses by changing shape)
	assert.match(attached, /row=\{here \? row_of_read\(facts\) : row_of_screen\(facts\)\}/);
	assert.match(attached, /door: here \? head_door : "",/);
	assert.match(read("../../apps/talebox/ScreenRow.svelte"), /<strong title=\{row\.title \?\? ""\}>/, "one card, not a card over a strip");
	// the local row is the same card: no screen, and its cast glyph is the one press
	// (the owner, 2026-12-03: the row that said *this hand* is gone)
	const local = room.slice(room.indexOf("{#if held}"));
	assert.match(local, /<ScreenRow/);
	assert.match(room, /\$: own_row = row_of_sound\(\{/, "no screen: this hand's own sound");
	// **a builder carries no device for the palm** — `rows.js`'s empty word is `""`
	assert.match(read("../../apps/talebox/rows.js"), /device: "",/, "the palm's row has no screen to name");
	assert.doesNotMatch(local, /class="strip"/, "one object, not a card over a strip");
	assert.doesNotMatch(local, /let_go=/, "a detached hand has nothing to let go of");
	assert.doesNotMatch(local, /screen=\{\$bar/, "…and no screen to name");
	assert.match(local, /on:door=\{toggle_card\}/, "its one act is the cast card's door");
	// **home mounts the room, and the room is where the list comes from**
	assert.match(home, /<Screens \/>/);
	// home keeps only the sound's own end (`$bar.remote` says whether it is this
	// hand's), and mounts no slot of its own
	assert.doesNotMatch(home, /<SoundPill\b/);
	assert.doesNotMatch(home, /\$bar\.(src|position|duration|place|name|under)/);
});

test("the pill's transport is one row for every medium, and the wave is its floor", () => {
	const pill = read("./SoundPill.svelte");
	const screens = room_source();

	// the two controls the owner asked for, and the words a caller hands them
	assert.match(pill, /export let prev = false/);
	assert.match(pill, /export let skip = false/);
	assert.match(pill, /dispatch\("prev"\)/);
	assert.match(pill, /dispatch\("skip"\)/);

	// **one order, whichever machine is playing**: back, play, next — in the DOM and
	// in the bar pose alike, so no shape re-orders the transport
	const body = pill.slice(pill.indexOf('data-play="pill"'));
	assert.ok(body.indexOf('dispatch("prev")') < body.indexOf('dispatch("toggle")'), "back sits before play");
	assert.ok(body.indexOf('dispatch("toggle")') < body.indexOf('dispatch("skip")'), "next sits after play");
	// **the let-go is not a verb of the pill's own**: the room's own row names it
	// (`Let go`, §7.13), so the capsule has no release glyph of its own between the
	// transports
	assert.doesNotMatch(pill, /export let detach|dispatch\("detach"\)/);

	// **one box for the glyph buttons** — two spellings of one button is how a row
	// goes ragged (the `.next` box this replaced was the second)
	assert.match(pill, /\.go \{/);
	assert.doesNotMatch(pill, /\.next \{|\.drop \{/, "no second or third box grew back");
	// **there is one shape**: the `bar` pose this file carried was passed by no
	// caller once the room's cards became `ScreenRow`'s, and it went with the
	// prop (2026-11-28)
	assert.doesNotMatch(pill, /export let bar|\.pill\.bar /);
	assert.match(pill, /\.thumb \{[^}]*width: 2\.2em/, "the sleeve has a size of its own — a dot was the bug");

	// **back is a `skip` that names its index** (§7.2, §7.3): the wire has no
	// previous verb, and the index is the place **the fold chose**
	// (`press.js::press_act` → `{do: "skip", index}`); the bar only spells the
	// cue, and `cue.js::act_of`'s `step_of` takes that place as the target
	assert.match(screens, /export const bar_prev = \(\) => bar_act\("prev"\)/);
	assert.match(screens, /cast\(bar\.device, "skip", \{ index: act\.index, of: bar\.of \}\)/);
	assert.match(screens, /index: opts\.index \?\? null/);
	// a film's back and next are its own ±10 s, and a detached hand's is its
	// record's start — all of them the fold's `do`s, spelled once in this road
	assert.match(screens, /return Promise\.resolve\(present_step\(act\.seconds, bar\.device\)\)/);
	assert.match(screens, /Promise\.resolve\(sound_seek\(0\)\)/);
	assert.match(screens, /const act = press_act\(bar_state\(bar\), verb, opts\)/);
});

test("a bar with nothing to press draws no glyph, no clock and no seek", () => {
	// the owner (2026-11-27): *"it says its in the gear and after attaching it still
	// lets me seek?"* and, the same day, a picture over a stopped room — both are a
	// bar inheriting a clock it has no right to. `transport` is the caller's fact
	// (`@stores/bar::transport`: a film's own clock, or a bed with a body), and with
	// it off the pill keeps its words and loses the rest.
	const pill = read("./SoundPill.svelte");
	assert.match(pill, /export let transport = true/);
	assert.match(pill, /\{#if transport && prev\}/, "no back control without a transport");
	assert.match(pill, /\{#if transport\}\s*\n\s*<button\s*\n\s*class="go"/, "no play/pause without a transport");
	assert.match(pill, /\{#if transport && skip\}/, "no next item without a transport");
	assert.match(pill, /\{#if transport\}\s*\n\s*<span class="clock"/, "no clock without a clock");
	// **no wavebox at all**: a seeker over a photograph is a control that cannot act
	// (the owner: *"the seeker is still visible even for an unseekable media kind?"*)
	// …and the box plays the face's outro (`@utils/dip`: a component cannot outro
	// itself), so the box is still exactly where the transport is
	assert.match(pill, /\{#if transport\}\s*\n\s*<div class="wavebox" out:dip>/);
	assert.doesNotMatch(pill, /class:still/, "the wave is not drawn and then hushed");
	// …and it says what *kind* of thing it is: a picture's name is the file it was
	// uploaded as, and the sleeve beside it already says which picture it is
	assert.match(pill, /<strong>\{said \|\| place \|\| titled\}<\/strong>/);
	// **the screen is not the capsule's**: the room draws it as its own strip under
	// the bar (`Screens.svelte`), so the pill stays a transport and nothing crowds it
	assert.doesNotMatch(pill, /export let screen\b/);
	assert.match(pill, /\$: on_wall = words_line\(words\)/);
	// …and the row says what *kind* of thing it is, which the caller owns
	assert.match(pill, /export let said = ""/);
	// …and the room hands the head's press over the fold's own answer, never a
	// second guess: a row with no transport is handed no clock and no wave at all
	// (`ScreenRow` draws the glyphs it is offered, dimmed where the flag is false)
	const room = slot();
	assert.match(room, /\$: head_clock = \$bar\.transport \? bar_clock : ""/);
	assert.match(room, /\$: bar_wave = \$bar\.transport\b/);
	assert.match(room, /\? \$bar\.blank/, "the screen's nothing is a sentence row, not a bar");
});

test("the guest door draws no transport: a guest is never handed a sound", () => {
	const home = strip_comments(read("../../apps/talebox/Home.svelte"));
	// Home's `door` path is served without the shell (`home.js`): there is no
	// machine, no identity card and no one signed in — so the guest branch must
	// draw `Gears` and nothing of the store's. The pill lives in the `{:else}`
	// branch, and this is the assertion that keeps it there.
	const open = home.indexOf("{#if door}");
	const else_at = home.indexOf("{:else}", open);
	assert.ok(open > -1 && else_at > open, "home still branches on `door`");
	const guest = home.slice(open, else_at);
	assert.match(guest, /<Gears\b/, "a guest still gets the machine");
	assert.doesNotMatch(guest, /<SoundPill|\$sound|sound_toggle/, "a guest draws no transport");
});

test("the pill asks the record for its own name, and an id is not a name", () => {
	const pill = read("./SoundPill.svelte");
	// **One ask per record** (`@stores/facts`), imported here rather than plumbed
	// through `Player`: a note's inline embed, a chat's strip and the shell's
	// launcher all mount this component, and one import is one shared answer.
	assert.match(pill, /from "@stores\/facts"/);
	assert.match(pill, /facts_of\(rid\)/);
	// **the words are `cue.js::words_of`'s** (the owner: *why isn't this title
	// logic also the same one used in rilti's player*): the caller's word, then the
	// record's own, then the kind word — **an id is never glass** (`as_named`), so
	// the old `|| rid` fallback is gone (`docs/vidni.md` §7.13).
	assert.match(pill, /words_of\(\{[\s\S]{0,200}?title: under/);
	assert.match(pill, /name: facts\?\.name/);
	assert.match(pill, /id: rid/);
	assert.match(pill, /\$: titled = words\.strong/);
	assert.doesNotMatch(pill, /\|\| rid/, "a record id is a handle, never glass");
	// …and the save chip is named the same way, `""` (nothing) when only an id is
	// known, so the door's own `Content-Disposition` decides the saved filename
	assert.match(pill, /name=\{filed\}/);
	assert.match(pill, /as_named\(name, rid\) \|\| as_named\(facts\?\.name, rid\)/);
});

test("the serration is one component: no door draws the teeth by hand", () => {
	for (const file of ["./Machine.svelte", "./Chrome.svelte"]) {
		const src = read(file);
		assert.match(src, /<Serration\b/, `${file} draws the serration`);
		// the class moves with the component; a hand-drawn strip would be a
		// second top edge nobody tuned
		assert.doesNotMatch(src, /class="serration"/, `${file} still hand-draws the teeth`);
	}
	// the swell is nobody's but the component's, and its driver is the sound
	const serration = read("./Serration.svelte");
	assert.match(serration, /prefers-reduced-motion/);
	assert.match(serration, /requestAnimationFrame/);
	// one path, and one `d` written a frame: the anisotropic scale that smeared the
	// stroke, the mask and the travelling crest all went with the swell — a second
	// path would be a second edge nobody tuned (docs/ui/chrome.md).
	//
	// `linearGradient` is no longer banned. It was, when a gradient meant the
	// retired crest of ink travelling the edge as a second shape; the one this
	// component draws now is the **hue's field** (`tint_field`): stops along the
	// edge, each a tone mixed toward the family's sound ink by the derivative *at
	// that point*, referenced only while a record is moving and never at rest.
	// The mark is still one path with one colour; the ink is the colour, not a
	// second shape. Pinned in `serration.test.js` ("the sound's ink is the
	// family's own…").
	// **One path is written a frame, and one other shape is drawn at all**: the
	// listener's bead (`hear_bead`) — a half disc whose `d` is a function of the
	// span and `lead`, never touched by the loop, and the one mark on the edge that
	// says *where* the sound is heard rather than *how loud* (owner, 2026-11-02).
	// A third path would be a second edge nobody tuned.
	assert.equal((serration.match(/<path\b/g) ?? []).length, 2, "the rack, and the bead");
	assert.match(serration, /class="strip" d=\{rest\} bind:this=\{strip\}/);
	assert.match(serration, /<g class="hear" class:on=\{ear\}[^>]*>\s*<path d=\{bead\} \/>/);
	assert.match(serration, /setAttribute\(\s*"d"/, "the bend is written into the `d`");
	assert.doesNotMatch(serration, /scaleY|<mask|--swell-k|--crest-x/);
	assert.doesNotMatch(serration, /crest_at|window_of|\bgrow\(|\bweight\(/);
});
