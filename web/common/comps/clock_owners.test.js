/**
 * **Every clock owes its owner.** The two ways a frame loop or a timer outlives
 * the thing it draws for, audited across `web/`'s shipped sources (the e2e and
 * test fixtures excluded), and pinned here one cell per owner:
 *
 *   - **a throw ends the clock** (class a): the loop re-armed *after* the
 *     frame's work, so one bad frame — a `TypeError` in the drawing — left the
 *     clock stopped for the life of the page. `Machine.svelte`'s fix is the
 *     shape (`:433`): the frame's work in a `try`, the re-arm in a `finally`,
 *     and a `catch` that says the burn — the first throw with its stack, then at
 *     most one line per `BURN_QUIET_MS`, reset by a frame that lands. A dead
 *     drawing is worse than a logged burn; an unbounded silent log is worse
 *     than both.
 *   - **a timer outlives its owner** (class b): a `setTimeout`/rAF armed by a
 *     component is not cancelled on destroy, so it fires into whatever replaced
 *     it — or acts on a page that is gone.
 *
 * A source guard, deliberately, in `atoms.test.js`/`waveform.test.js`'s idiom:
 * web's `node --test` has no DOM lane (`docs/app_testing.md` lane 3 is still a
 * plan), so what can be held is the shape that makes each leak impossible. The
 * cells read the component or module that owns the clock, never a copy of it.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { strip_comments } from "../../lint_islands.js";

const read = (rel) => strip_comments(readFileSync(new URL(rel, import.meta.url), "utf8"));

/** A slice of a source, from the first marker to the second. */
function between(src, from, to, label = from) {
	const at = src.indexOf(from);
	assert.ok(at > -1, `${label} is declared`);
	const end = src.indexOf(to, at);
	assert.ok(end > at, `${label} runs to ${to}`);
	return src.slice(at, end);
}

// ── class (b): a timer must not outlive the pose that armed it ─────────────

const DETAILS = read("../../apps/kurji/Details.svelte");

/**
 * **A lightbox that gave up on an id still owed its hold.** The 5 s wait for a
 * walk's next view (`Details.svelte:109`) is the timer that pins the old item
 * on stage; its teardown cleared `ask_timer` and the press's `hold_timer` and
 * left this one armed, so a closed lightbox wrote `media` five seconds later.
 * Three `setTimeout`s, three kept handles, all three cleared on destroy.
 */
test("a closed lightbox owes no wait for the next view", () => {
	const teardown = between(DETAILS, "onDestroy(() => {", "})", "Details' teardown");
	const armed = [...DETAILS.matchAll(/(\w+) = setTimeout\(/g)].map((m) => m[1]);
	assert.deepEqual(
		[...new Set(armed)].sort(),
		["ask_timer", "hold", "hold_timer"],
		"every wait the lightbox arms is a kept handle",
	);
	for (const handle of ["ask_timer", "hold", "hold_timer"])
		assert.match(
			teardown,
			new RegExp(`clearTimeout\\(${handle}\\)`),
			`${handle} is cleared when the lightbox goes`,
		);
});

const VIDNI = read("../../apps/talebox/Vidni.svelte");

/**
 * **A screen pose torn down with a sheet or a strip up kept three timers and
 * the prune** — the hold's clock, the sheet's ten seconds, the transport's
 * three, and the layer prune. `onMount`'s teardown cleared `stale` and nothing
 * else, so a pose the shell left mid-sheet armed the next pose's room from a
 * dead component. The handles are the pose's, and every one of them dies with
 * it.
 */
test("a screen pose that is torn down owes no timer (§7.10)", () => {
	const teardown = between(VIDNI, "return () => {", "</script>", "Vidni's teardown");
	// every `setTimeout` in the room is a kept handle — none is dropped
	const armed = [...VIDNI.matchAll(/(\w+) = setTimeout\(/g)].map((m) => m[1]);
	assert.deepEqual(
		[...new Set(armed)].sort(),
		["hide_timer", "hold_timer", "sheet_timer", "stale"],
		"every `setTimeout` is a kept handle, and all four are the room's",
	);
	for (const handle of ["hold_timer", "sheet_timer", "hide_timer", "stale"])
		assert.match(
			teardown,
			new RegExp(`clearTimeout\\(${handle}\\)`),
			`${handle} is armed by the pose and cleared by its teardown`,
		);
});

// ── class (a): a throw must not end the clock ─────────────────────────────

/** The shape `Machine.svelte:433` sets, asserted where the loop's own body lives. */
function guarded(loop, label, arm = /requestAnimationFrame\s*\(/) {
	assert.match(loop, /\btry \{/, `${label}: the frame's work is guarded`);
	assert.match(loop, /\} catch \(e\) \{/, `${label}: a throw is described, never swallowed`);
	assert.match(loop, /console\.error\(/, `${label}: the throw is said out loud`);
	assert.match(loop, /BURN_QUIET_MS = 5000/, `${label}: the quiet is a named interval`);
	assert.match(loop, /- said >= BURN_QUIET_MS/, `${label}: …and the burn is throttled by it`);
	assert.match(loop, /burnt = 0/, `${label}: a good frame resets the count`);
	const fin = loop.indexOf("} finally {");
	assert.ok(fin > -1, `${label}: the re-arm is the finally's`);
	assert.match(loop.slice(fin), arm, `${label}: the re-arm is the finally's`);
	assert.match(loop, /,\s*e,?\s*\)/, `${label}: the throw (and its stack) is the line's tail`);
}

const VIDNI_GEAR = read("../../apps/talebox/VidniGear.svelte");
const NOTE = read("../../apps/talebox/Note.svelte");
const GEARS = read("../../common/comps/Gears.svelte");
const COVER = read("../../common/stores/cover.js");
const WAVE = read("../../common/comps/Waveform.svelte");
const PASSED = read("../../common/comps/PassedSince.svelte");
const ASSISTANT = read("../../apps/tavla/AssistantMessage.svelte");
const CHIPS = read("../../apps/tavla/FileChips.svelte");
const AUTOSCROLL = read("../../apps/tavla/lib/autoscroll.js");

/**
 * **The idle gear's clock** (`VidniGear.svelte:55`): a throw in the one property
 * write used to end the floor's turn for the life of the pose.
 */
test("the idle gear's frame re-arms in a finally", () => {
	const loop = between(VIDNI_GEAR, "onMount(() => {", "</script>", "the gear's clock");
	guarded(loop, "the idle gear");
	assert.equal(
		(loop.match(/requestAnimationFrame\(tick\)/g) ?? []).length,
		2,
		"two arms and no third: the finally's, and the mount's first",
	);
});

/**
 * **The wall's crawl** (`Note.svelte:95`): the loop must never stop, and a throw
 * in a frame is a bad frame — the note would otherwise freeze mid-line.
 */
test("the note's crawl re-arms in a finally", () => {
	const loop = between(NOTE, "function crawl()", "function measure(", "the crawl");
	guarded(loop, "the crawl");
	assert.equal(
		(loop.match(/requestAnimationFrame\(step\)/g) ?? []).length,
		2,
		"two arms and no third: the finally's, and the crawl's first",
	);
});

/**
 * **The room's/guest's gear clock** (`Gears.svelte:523`): the machine's own
 * drawing, re-armed after its work until this change.
 */
test("the gears' clock re-arms in a finally", () => {
	const loop = between(GEARS, "let burnt = 0;", "return () => io.disconnect();", "the gears' clock");
	guarded(loop, "the gears");
	assert.equal(
		(loop.match(/requestAnimationFrame\(tick\)/g) ?? []).length,
		2,
		"two arms and no third: the finally's, and the mount's first",
	);
});

/**
 * **The shell's cover** (`cover.js:167`) is both classes: the first frame's
 * handle used to be dropped (so no chain could be cancelled), and the chain
 * re-armed only in the `else` — so a throw in `calm_step` left a full-screen
 * slab over the page for good. Its one difference from the frame loops: when the
 * wait cannot be measured, the release *is* the next frame — uncover now.
 */
test("the cover's wait keeps its handle, and a throw uncovers rather than hides", () => {
	const drop = between(COVER, "export function drop()", "export function covering", "drop");
	assert.match(COVER, /let drop_raf = 0;/, "the wait's handle is the module's, kept");
	assert.match(drop, /if \(drop_raf\) cancelAnimationFrame\(drop_raf\)/, "one chain: a second wait takes the handle");
	assert.match(
		drop,
		/\} finally \{\s*if \(!done\) drop_raf = requestAnimationFrame\(tick\);/,
		"the re-arm is the finally's",
	);
	assert.match(
		drop,
		/\} catch \(e\) \{[\s\S]*set\(null\)[\s\S]*console\.error\(/,
		"a throw uncovers now, and says why",
	);
	assert.equal(
		(drop.match(/requestAnimationFrame/g) ?? []).length,
		2,
		"two arms: the finally's, and the first",
	);
});

/**
 * **The waveform's morph** (`Waveform.svelte:290`): its ink frame (`:411`)
 * re-arms first and is the model; a one-shot that throws has exactly one
 * resting state, so it lands there rather than leaving `morphing` true.
 */
test("the morph's frame re-arms in its finally, and a throw lands on the resting face", () => {
	const tick = between(WAVE, "function morph_tick()", "function morph_stop()", "the morph");
	assert.match(
		tick,
		/\} finally \{\s*morph_raf = morphing \? requestAnimationFrame\(morph_tick\) : 0;/,
		"the re-arm is the finally's, and only while the morph is moving",
	);
	assert.match(tick, /\} catch \(e\) \{[\s\S]*morph_t = 1;[\s\S]*morphing = false;[\s\S]*console\.error\(/, "a throw cuts to the resting face, out loud");
	assert.equal((tick.match(/requestAnimationFrame/g) ?? []).length, 1, "one arm, and it is the finally's");
});

/**
 * **The chained clock** (`PassedSince.svelte:18`): its next wait is armed in the
 * `finally`, so a throw in the arithmetic cannot freeze a timestamp.
 */
test("the passed-since chain re-arms its wait in a finally", () => {
	guarded(PASSED, "the passed-since clock", /setTimeout\s*\(/);
	assert.match(
		PASSED,
		/\} finally \{\s*if \(wait\) clear = setTimeout\(\(\) => update\(\), wait\);\s*\}/,
		"the next wait is the finally's",
	);
	assert.match(PASSED, /onDestroy\(\(\) => clearTimeout\(clear\)\)/, "and the destroy still clears it");
});

/**
 * **The letter reveal** (`AssistantMessage.svelte:101`): a one-shot sweep, so a
 * throw ends *this* sweep (the next state retries) — but never silently.
 */
test("the letter reveal's frame re-arms in a finally", () => {
	const loop = between(ASSISTANT, "let burnt = 0", "$: parts = msg.parts", "the reveal's frame");
	guarded(loop, "the letter reveal");
	assert.match(loop, /if \(more\) raf = requestAnimationFrame\(frame\)/, "a frame is owed only while the sweep moves");
});

/**
 * **The tray's one loop** (`FileChips.svelte:556`): `wake()` used to be called
 * from inside the work, so a throw in the row's geometry froze an autoscroll or
 * a coast mid-row.
 */
test("the tray's frame wakes again from its finally", () => {
	const loop = between(CHIPS, "let burnt = 0", "async function on_key", "the tray's frame");
	guarded(loop, "the tray", /wake\(\)/);
	assert.match(
		loop,
		/\} finally \{[\s\S]*if \(row && \(lift \|\| flung\)\) wake\(\)/,
		"the next frame is the finally's, and only while there is work",
	);
	assert.doesNotMatch(
		loop.slice(loop.indexOf("function step(t)")),
		/^\t\t\twake\(\)$/m,
		"no arm left inside the work",
	);
});

/**
 * **The log's ease** (`autoscroll.js:223`): unguarded, a throw in the scroller's
 * own arithmetic ended the follow and the streaming tail was never caught again.
 */
test("the log's easing frame re-arms in a finally", () => {
	const loop = between(AUTOSCROLL, "let burnt = 0", "const taken = () =>", "follow");
	guarded(loop, "the log's ease");
	assert.equal(
		(loop.match(/requestAnimationFrame\(follow\)/g) ?? []).length,
		1,
		"one arm, in the finally",
	);
});

// ── the one that is not mounted: a landmine with its shape written down ─────────

const CHROME_RAW = readFileSync(new URL("../../common/comps/Chrome.svelte", import.meta.url), "utf8");

/**
 * **`Chrome.svelte` is not mounted** — `Machine.svelte` replaced it — and its
 * loop still re-arms after the work. The code is left alone on purpose (it is
 * the old drawing, not a live one); the comment beside the loop is the fix, and
 * this cell is its guard: whoever mounts it again can read what shape it owes.
 */
test("the unmounted chrome says what shape a re-mount owes", () => {
	assert.match(CHROME_RAW, /unmounted landmine/i, "the file says it is not mounted");
	assert.match(CHROME_RAW, /Machine\.svelte/, "…and which drawing replaced it");
	assert.match(CHROME_RAW, /BURN_QUIET_MS = 5000/, "…and the quiet interval a re-mount owes");
	assert.match(CHROME_RAW, /requestAnimationFrame\(loop\)` in a `finally`/, "…the re-arm in a finally");
	assert.match(CHROME_RAW, /logs the first throw with its stack/, "…and a throw said out loud");
});

// ── class (b), the rest: a clock that acts after the page is gone ──────────

const VOICES = read("../../apps/play/Voices.svelte");
const VIEWS = read("../../apps/chunk/pages/Views.svelte");
const CORRELATION = read("../../apps/kurji/Correlation.svelte");
const LOG = read("../../apps/tavla/Log.svelte");
const MEDIA = read("../../apps/kurji/Media.svelte");

/** `Voices.svelte:73` — a query typed in the last 250 ms asked the room for a
 *  roster after the panel that asked was gone. */
test("a search debounce dies with the roster panel", () => {
	assert.deepEqual(
		[...VOICES.matchAll(/(\w+) = setTimeout\(/g)].map((m) => m[1]),
		["timer"],
		"the debounce is the panel's one timer, kept",
	);
	assert.match(VOICES, /onDestroy\(\(\) => clearTimeout\(timer\)\)/, "…and the unmount clears it");
});

/** `Views.svelte:50` — `navigate` belongs to `routing`, so an island that
 *  unmounted still moved the page 50 ms later. */
test("a landing dies with the island", () => {
	assert.match(VIEWS, /let landing = 0;/, "the 50 ms landing keeps its handle");
	assert.match(VIEWS, /landing = setTimeout\(/, "…and the timer is the island's");
	assert.match(VIEWS, /onDestroy\(\(\) => clearTimeout\(landing\)\)/, "…which the unmount clears");
});

/** `Correlation.svelte:111` — a coalesced drag frame wrote the room's cut after
 *  the row that armed it was gone. */
test("a drag's coalescer dies with the row", () => {
	const up = between(CORRELATION, "function up()", "onDestroy(up)", "up");
	assert.match(up, /if \(raf\) cancelAnimationFrame\(raf\)/, "`up` is the one cancel road");
	assert.match(CORRELATION, /onDestroy\(up\)/, "…and the unmount is the same road");
});

/** `Log.svelte:267` — a seam reading armed by a draw re-read the scroller (and
 *  could `fill` a window) after the log was gone. */
test("the log's seam reading dies with the log", () => {
	const teardown = between(LOG, "onDestroy(() => {", "})", "the log's teardown");
	assert.match(
		teardown,
		/if \(seam_frame\) cancelAnimationFrame\(seam_frame\)/,
		"the seam's frame is cancelled on destroy",
	);
});

/** `Media.svelte:249` — `too_long()`'s 4 s timer was the one timer the tile
 *  never cleared: a landing left it armed, and an unmount left it running. */
test("the tile's warm deadline dies with the tile", () => {
	assert.match(MEDIA, /let deadline;/, "the 4 s deadline keeps its handle");
	assert.match(MEDIA, /deadline = setTimeout\(no, WARM_MS\)/, "…armed by `too_long`");
	assert.match(
		MEDIA,
		/clearTimeout\(warming_timer\);\s*clearTimeout\(deadline\);/,
		"a landing clears it",
	);
	const teardown = between(MEDIA, "onDestroy(() => {", "})", "the tile's teardown");
	assert.match(teardown, /clearTimeout\(deadline\)/, "…and so does the unmount");
});
