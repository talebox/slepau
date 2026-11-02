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

test("the pill is one component: the player's strip pose is it, and the launcher carries it", () => {
	const player = read("./Player.svelte");
	const shell = read("../../apps/talebox/Shell.svelte");
	const pill = read("./SoundPill.svelte");

	// the strip pose does not draw its own capsule any more — it renders the pill
	assert.match(player, /<SoundPill\b/);
	assert.doesNotMatch(player, /class:pill=/, "the capsule is SoundPill's, not the player's");

	// the launcher's corner is one column: who you are, then what is playing
	const card = shell.indexOf("<Identity />");
	const sound = shell.indexOf("<SoundPill", card + 1);
	assert.ok(card > -1, "the launcher still shows the identity card");
	assert.ok(sound > card, "the pill comes after the identity card, so it hangs under it");

	// the three things the sketch asks for, and the door that is the pill itself
	assert.match(pill, /pose="strip"/);
	assert.match(pill, /data-play="clock"/);
	assert.match(pill, /class="under"/);
	assert.match(pill, /class="door"/);
	// one clock, one rule: the length while paused, the head while playing
	assert.match(pill, /playing \|\| scrubbing\s*\?\s*mss\(position\)/);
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
	// stroke, the mask, the gradient and the travelling crest all went with the
	// swell — a second path would be a second edge nobody tuned (docs/ui/chrome.md)
	assert.equal((serration.match(/<path\b/g) ?? []).length, 1, "the serration is one path");
	assert.match(serration, /setAttribute\(\s*"d"/, "the bend is written into the `d`");
	assert.doesNotMatch(serration, /scaleY|linearGradient|<mask|--swell-k|--crest-x/);
	assert.doesNotMatch(serration, /crest_at|window_of|\bgrow\(|\bweight\(/);
});
