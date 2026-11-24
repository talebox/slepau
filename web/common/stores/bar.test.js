/**
 * **The bar's three questions, answered in one place** (`docs/vidni.md` §7.2,
 * §7.3, §7.13) — driven, not read: `@stores/bar` is a pure derivation over
 * `remote$` (the attached screen's echo), `@stores/sound` (this hand's own
 * element) and the pair that says *which screen* (`@stores/queue::attached$`
 * for the truth, `attach$` for the reading's own facts), so a cell can set them
 * and read the bar.
 *
 * The three, and why they are not one:
 *
 * - **`id`/`title`** — which record the bar *names*: a film, else a still, else
 *   the bed's own body. A screen's *name* is never a track's title.
 * - **`transport`** — is there anything a play/pause or a seek could act on: a
 *   film's own clock, or a **bed that names a body**. A still is words, not a
 *   clock: the only thing under it is the bed.
 * - **the clock** — the seconds the bar draws, and **only while `transport`**.
 *
 * Both bugs the owner reported on 2026-11-27 are one shape — a bar inheriting a
 * clock it had no right to: an idle attached screen drew `4:54` and a playhead
 * (*"it says its in the gear and after attaching it still lets me seek?"*), and a
 * picture over a stopped room drew the same (*"i've only just put a picture on
 * the screen"*).
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { get } from "svelte/store";

import { attach$, bar$, remote$ } from "./bar.js";
import { attached$ } from "./queue.js";
import { sound } from "./sound.js";
import { attach_row } from "../../apps/talebox/cue.js";

/** the bar as it stands, without touching what stands — the new shape has two
 *  writers (`attached$` for *which screen*, `attach$` for the reading's facts),
 *  and a case about the pair cannot set them with a helper that erases both */
const bar_now = () => {
	let seen = null;
	const stop = bar$.subscribe((v) => (seen = v));
	stop();
	return seen;
};

/** the bar, once, for one echo, one attachment and one truth for which screen */
const bar_of = (echo, attach = {}) => {
	// **two writes, the way life makes them** (`@stores/screens::attach`): the
	// screen first (`attached$`, `bar.js` clears the facts when it empties), then
	// the reading's facts about it
	attached$.set(attach.attached || null);
	attach$.set({ attached: "", name: "", quiet: false, taken_at: 0, held_by: "", held_at: 0, ...attach });
	remote$.set(echo);
	return bar_now();
};

/** an attached screen's echo, with only what a case cares about */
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

test("a screen holding nothing: no body, no transport, and the stale clock is not the bar's", () => {
	// the row the screen stopped writing: a last second it never cleared
	const bar = bar_of(echo({ position: 294, duration: 294 }));
	assert.equal(bar.id, "", "nothing is named");
	assert.equal(bar.blank, true, "the bar knows it is a screen's nothing");
	assert.equal(bar.transport, false, "nothing to press");
	assert.equal(bar.position, 0, "4:54 was a sample of a screen that went quiet");
	assert.equal(bar.duration, 0);
	assert.equal(bar.playing, false);
	assert.equal(bar.title, "", "a screen's name is not a track's title");
	assert.equal(bar.under, "");
	assert.equal(bar.name, "TV", "…the screen is still named, as *where*");
	assert.equal(bar.place, "");
	assert.equal(bar.cover, "", "nothing to draw a sleeve of");
});

test("a picture over a stopped room: words, no clock, no seek", () => {
	const bar = bar_of(echo({ present: { record: "pic_1", kind: "raster", position: 0 } }));
	assert.equal(bar.id, "pic_1", "the picture names itself");
	assert.equal(bar.blank, false, "there *is* something up — it is just not a clock");
	assert.equal(bar.transport, false, "a still has no transport of its own");
	assert.equal(bar.position, 0);
	assert.equal(bar.duration, 0);
	assert.equal(bar.title, "", "`@stores/facts` names a picture, never the row");
	assert.equal(bar.film, false);
	// **the picture itself, at kurji's own rung** — a sleeve identifies a record
	// faster than its name ever did (the owner: *"can't we just pull the cover/image
	// whatever from kurji"*)
	assert.match(bar.cover, /^\/kurji\/kurji\/pic_1\?type=image\/webp&max=/);
});

test("a picture over a playing bed: the words are the picture's, the transport the bed's", () => {
	const bar = bar_of(
		echo({
			id: "song_1",
			kind: "audio",
			playing: true,
			position: 12,
			duration: 200,
			present: { record: "pic_1", kind: "raster" },
		}),
	);
	assert.equal(bar.id, "pic_1", "what is up is the picture (§7.3)");
	assert.equal(bar.transport, true, "the music under it is still the bed's to pause");
	assert.equal(bar.playing, true);
	assert.equal(bar.position, 12);
	assert.equal(bar.duration, 200);
});

test("a film owns the clock and the transport whatever the bed is doing", () => {
	const bar = bar_of(
		echo({
			id: "song_1",
			kind: "audio",
			playing: false,
			position: 40,
			duration: 200,
			present: { record: "film_1", kind: "video", playing: true, position: 7, duration: 90 },
		}),
	);
	assert.equal(bar.film, true);
	assert.equal(bar.id, "film_1");
	assert.equal(bar.transport, true);
	assert.equal(bar.position, 7, "the film's own second, not the paused bed's 40");
	assert.equal(bar.place, "", "a film has no album place — the bed is paused under it");
	assert.equal(bar.duration, 90);
	assert.equal(bar.playing, true);
});

test("a film paused on the screen is still its own transport", () => {
	const bar = bar_of(
		echo({ present: { record: "film_1", kind: "video", playing: false, position: 30, duration: 90 } }),
	);
	assert.equal(bar.film, true);
	assert.equal(bar.transport, true, "a paused film is one press from playing");
	assert.equal(bar.playing, false);
	assert.equal(bar.position, 30);
});

test("the bed alone: a record names itself and the row's own title rides it", () => {
	const bar = bar_of(echo({ id: "song_1", kind: "audio", title: "Breakwater", playing: true, position: 64 }));
	assert.equal(bar.id, "song_1");
	assert.equal(bar.transport, true);
	assert.equal(bar.title, "Breakwater", "the caller's title, when the echo has one");
	assert.equal(bar.playing, true);
	assert.equal(bar.position, 64);
	assert.match(bar.cover, /^\/kurji\/kurji\/song_1\?/);
});

test("a note over a stopped room is a screen's nothing: chunk's id is no bar's body", () => {
	const bar = bar_of(echo({ present: { record: "note_1", kind: "note" } }));
	assert.equal(bar.id, "", "a note's words are drawn by the screen, not by this bar");
	assert.equal(bar.transport, false);
	assert.equal(bar.blank, true);
});

test("detached, the bar is this hand's own element and always a transport", () => {
	remote$.set(null);
	sound.set({ id: "own_1", src: "/kurji/kurji/own_1", title: "Own", playing: true, position: 3, duration: 30 });
	let seen = null;
	const stop = bar$.subscribe((v) => (seen = v));
	stop();
	assert.equal(seen.remote, false);
	assert.equal(seen.id, "own_1");
	assert.equal(seen.transport, true);
	assert.equal(seen.blank, false);
	assert.equal(seen.position, 3);
	assert.equal(seen.playing, true);
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
});

test("the bar knows the attachment's own pose — and never lends the palm's song while attached", () => {
	// **`landing`**: a screen picked a beat ago, its first echo not landed. The
	// bar is about the screen — its name, no body of the palm's — and it says so
	// (the owner: the room drew its own last track under a screen it had just
	// been sent to)
	const landing = bar_of(null, { attached: "kitchen", name: "Kitchen" });
	assert.equal(landing.pose, "landing");
	assert.equal(landing.remote, false);
	assert.equal(landing.device, "kitchen", "the screen is named…");
	assert.equal(landing.name, "Kitchen");
	assert.equal(landing.id, "", "…and no record of the palm's is lent to it");
	assert.equal(landing.src, "");
	assert.equal(landing.transport, false, "nothing to press at a screen with no reading");
	// **`quiet`**: the screen went under the hand — the same nothing, and the only
	// sentence is the claim's (`cue.js::QUIET_SAID`, drawn by the surface)
	const quiet = bar_of(null, { attached: "kitchen", name: "Kitchen", quiet: true });
	assert.equal(quiet.pose, "quiet");
	assert.equal(quiet.transport, false);
	// **`bar`**: the echo stands, and the pose is the reading's
	const read = bar_of(echo({ id: "song_1", kind: "audio", playing: true }), {
		attached: "kitchen",
		name: "Kitchen",
	});
	assert.equal(read.pose, "bar");
	// **`own`**: detached, this hand's element — and now the *palm's* own body is
	// named, which is what a quiet screen's one press resumes
	sound.set({ id: "own_1", src: "/kurji/kurji/own_1", title: "Own", playing: false, position: 0, duration: 30 });
	const own = bar_of(null, {});
	assert.equal(own.pose, "own");
	assert.equal(own.palm, true, "the hand's own element is still there to play");
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
	// **the two sentences that outlive the reading** (§7.4): a takeover and a hold
	// are clocks, and they expire with authority — no timer, one comparison
	const took = bar_of(null, { taken_at: Date.now() });
	assert.equal(took.taken, true);
	assert.equal(bar_of(null, { taken_at: Date.now() - 31 * 60_000 }).taken, false, "a day-old take is not news");
	const held = bar_of(null, { held_by: "tablet", held_at: Date.now() });
	assert.equal(held.held_by, "tablet");
	assert.equal(bar_of(null, { held_by: "tablet", held_at: Date.now() - 31 * 60_000 }).held_by, "");
});

test("one truth for which screen: a bar cannot outlive it, and the door row agrees", () => {
	// **the owner's report, 2026-11-28**: *take it with me* let go of the screen
	// (`attached$` → `null`) and the room and home drew *detached* while rilti's
	// bar still read the screen — pose `landing` (*"waiting for the screen…"* and
	// the screen's name) and a door row that said *Attach*. One truth for which
	// screen: `attached$` alone, `attach$` the reading's facts — driven here the
	// way `@stores/queue::take` drives it, with the facts written behind
	// `attach$`'s back and no wire in the path at all.
	const row = {
		device: "kitchen",
		name: "Kitchen",
		at: Date.now(),
		bed: { kind: "album", source: "k", index: 0, playing: true, at: Date.now() },
	};
	// attached, as `@stores/screens::attach` writes the pair (facts first, then
	// the truth — the order `attach` makes them in)
	attach$.set({ attached: "kitchen", name: "Kitchen", quiet: false, taken_at: 0, held_by: "", held_at: 0 });
	attached$.set("kitchen");
	remote$.set(null);
	assert.equal(bar_now().pose, "landing");
	assert.equal(bar_now().name, "Kitchen");
	assert.equal(attach_row([row], String(get(attached$) ?? "")).act, "detach", "the row is the let-go while the hand is on it");

	// **the let-go**: the truth, alone — and the bar, the facts and the row go
	// with it or they do not agree about one screen
	attached$.set(null);
	const gone = bar_now();
	assert.equal(gone.pose, "own", "the bar is the hand's own again — never `landing` for a screen it left");
	assert.equal(gone.name, "", "…and no screen's name is left on it");
	assert.equal(gone.device, "");
	assert.equal(get(attach$).attached, "", "the reading's facts name no screen either");
	const door = attach_row([row], String(get(attached$) ?? ""));
	assert.equal(door.act, "attach", "the row says attach to the screen that is still playing");
	assert.equal(door.say, "Attach to Kitchen");

	// **the reverse**: the facts cannot lend a screen the truth does not name (a
	// half-applied pair — the reading of another screen entirely)
	attached$.set("kitchen");
	attach$.set({ attached: "tv", name: "Tv", quiet: false, taken_at: 0, held_by: "", held_at: 0 });
	remote$.set(null);
	assert.equal(bar_now().pose, "landing", "attached, with no reading that is this screen's");
	assert.equal(bar_now().name, "kitchen", "the device id, not the other screen's name");
	assert.notEqual(bar_now().name, "Tv", "a stale name from another screen is not this attachment's");
	// …and the reading that *does* name it is the bar's
	remote$.set(echo({ device: "kitchen", name: "Kitchen" }));
	assert.equal(bar_now().pose, "bar");
	assert.equal(bar_now().name, "Kitchen");
	remote$.set(null);
	attached$.set(null);
});
