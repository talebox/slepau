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

test("the pill is one component: the player's strip pose is it, and both launchers carry it", () => {
	const player = read("./Player.svelte");
	const shell = strip_comments(read("../../apps/talebox/Shell.svelte"));
	const home = strip_comments(read("../../apps/talebox/Home.svelte"));
	const pill = read("./SoundPill.svelte");

	// the strip pose does not draw its own capsule any more — it renders the pill
	assert.match(player, /<SoundPill\b/);
	assert.doesNotMatch(player, /class:pill=/, "the capsule is SoundPill's, not the player's");

	// the launcher's corner is one column: who you are, then what is playing
	const card = shell.indexOf("<Identity />");
	const sound = shell.indexOf("<SoundPill", card + 1);
	assert.ok(card > -1, "the launcher still shows the identity card");
	assert.ok(sound > card, "the pill comes after the identity card, so it hangs under it");

	// …and home is the second mount of the same column (the owner, 2026-11-…:
	// "it should be under you strip"). Identity first, the sound directly after
	// it inside home's own `.strips` — so home's sheet and the launcher's corner
	// say one order rather than two.
	const strips = home.slice(home.indexOf('<div class="strips">'));
	const home_card = strips.indexOf("<Identity />");
	const home_sound = strips.indexOf("<SoundPill", home_card + 1);
	assert.ok(home_card > -1, "home still opens with the identity strip");
	assert.ok(home_sound > home_card, "home's pill stands under the identity strip");
	const safety = strips.indexOf("<Safety");
	assert.ok(home_sound < safety, "…and above the safety strip, not among the later ones");

	// the three things the sketch asks for, and the door that is the pill itself
	assert.match(pill, /pose="strip"/);
	assert.match(pill, /data-play="clock"/);
	assert.match(pill, /class="under"/);
	assert.match(pill, /class="door"/);
	// one clock, one rule: the length while paused, the head while playing
	assert.match(pill, /playing \|\| scrubbing\s*\?\s*duration_pretty\(Math\.floor\(position\)\)/);
});

/**
 * **One clock in the family, and it is `@utils/media`'s.** The pill and the
 * player behind it draw the same second twice; two local `m:ss` spellings is how
 * they came to draw two. `duration_pretty` is the owner, and a face that
 * starts dividing by sixty again says so here instead of drifting a second from
 * the row above it.
 */
test("the clock is the house's, never a spelling of its own", () => {
	for (const [name, src] of [
		["Player.svelte", read("./Player.svelte")],
		["SoundPill.svelte", read("./SoundPill.svelte")],
	]) {
		assert.match(src, /import \{[^}]*duration_pretty[^}]*\} from "@utils\/media"/, `${name} does not read the house's clock`);
		assert.doesNotMatch(src, /padStart\(2, "0"\)/, `${name} spells an m:ss of its own again — @utils/media::duration_pretty is the spelling`);
		assert.doesNotMatch(src, /\bconst mss\b/, `${name} has grown a local clock again`);
	}
});

test("the capsule's fill is the band's, and home gives it up inside its card", () => {
	const pill = read("./SoundPill.svelte");
	const home = strip_comments(read("../../apps/talebox/Home.svelte"));
	const shell = strip_comments(read("../../apps/talebox/Shell.svelte"));

	// **The shape is the pill's, the fill is the caller's** (owner, 2026-11-02: the
	// owner's home read as a box inside a box — the capsule's own paint inside the
	// sound strip's card — and the card is the one that stays). The default is the
	// capsule every band with no surface of its own gets, so a chat's row and the
	// launcher's corner are painted exactly as before.
	assert.match(pill, /background: var\(--pill-fill, var\(--background-alt/, "the fill names a caller's word");
	assert.doesNotMatch(shell, /--pill-fill/, "the launcher's corner keeps the capsule's own paint");

	// home: the card in `.strip` is untouched, and only the sound strip hands the
	// fill back — one screen's choice, not the pill's second shape.
	const sound = home.slice(home.indexOf(".strip.sound"), home.indexOf(".strip.line"));
	assert.match(sound, /--pill-fill: none/, "home's sound strip gives up the capsule's fill");
	assert.doesNotMatch(sound, /background:\s*none/, "…and keeps its own card");
	assert.match(home, /\.strip \{\s*background: var\(--background\)/, "the strip card is still the surface");
});

test("home's pill is the store's held item, with the shell's props and its finish rule", () => {
	const home = strip_comments(read("../../apps/talebox/Home.svelte"));
	const shell = strip_comments(read("../../apps/talebox/Shell.svelte"));

	// **Held, not playing** — the same word as the shell's: the bar (`@stores/bar`),
	// which is the screen's echo while the hand is attached and `$sound` otherwise
	// (#150) — so a pause keeps the strip (and the position a control can resume
	// from), a `stop()` takes it away, and an attached hand never draws the palm's
	// last local song. A second rule here would be a second answer.
	assert.match(home, /\$: held = !!\$bar\.remote \|\| !!\$bar\.src;/);
	assert.match(home, /\{#if held\}[\s\S]*?<SoundPill\b/);

	// **The exact mount the shell makes** — one component, so the caller only
	// hands over state. Comparing the normalised tags keeps the two from
	// drifting prop by prop: a new prop added to one pill would show here.
	const mount = (src) =>
		(src.match(/<SoundPill\b[\s\S]*?\/>/) ?? [""])[0]
			.replace(/\s+/g, " ")
			.trim();
	assert.equal(mount(home), mount(shell), "home mounts the launcher's pill, prop for prop");
	// **and the door is on it** (`docs/vidni.md` §7.13): a press anywhere but the
	// wave and the play button opens the cast card in the machine's corner, so
	// both mounts hand `open` to the one component rather than one growing a
	// second control.
	assert.match(mount(home), /\bopen="Cast on a screen"/, "the slot is the cast card's door");
	assert.match(mount(home), /\bon:open=\{toggle_card\}/, "…and both mounts open it the same way");
	// **the slot is a transport and a state**: while attached it names the screen
	// and the place in its session, and offers the one transport a session has
	// beyond play — skip — all of it the caller's (`@stores/bar`, one derivation)
	assert.match(mount(home), /\bscreen=\{\$bar\.remote \? \$bar\.name \|\| \$bar\.device : ""\}/);
	assert.match(mount(home), /\bplace=\{\$bar\.remote \? \$bar\.place : ""\}/);
	assert.match(mount(home), /\bskip=\{\$bar\.remote && !\$bar\.film && !!\$bar\.place\}/);

	// **The finish rule is the sound's, not the page's.** A finished item is
	// nobody's six seconds later — but a page is destroyed by a crossing while a
	// `setTimeout` it armed outlives it, so home's copy of the timer stopped
	// whatever the *next* island had started (a voice note heard out on home,
	// rilti opened, another record pressed, and its pill gone mid-track). The
	// timer lives in `@stores/sound::retire` now; home arms it and any transport
	// press cancels it. `Shell.svelte`'s own block is the launcher's, mounted
	// once for the session, so its `else clearTimeout` re-runs on the same
	// `$bar` change that starts the next sound.
	assert.match(home, /\$: if \(finished\) sound_retire\(\);/, "home arms the store's timer");
	assert.doesNotMatch(home, /retiring|setTimeout\(/, "home owns no timer to outlive it");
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
	// the caller's word, then the record's own, then today's id — and a name that
	// *is* the id falls through (`as_named`), which is the owner's bug fixed:
	// a note's embedded sound read `ganud_navuv_nohok_fosug`
	assert.match(pill, /as_named\(under, rid\) \|\| as_named\(facts\?\.name, rid\) \|\| rid/);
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
