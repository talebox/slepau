/**
 * **The queue's cells** (`@stores/queue`): one album played through, held
 * without a browser.
 *
 * Two halves, tested as two. The pure half — the order, the item handed to the
 * element, "played out is not merely paused", the departure a `sound` state
 * means — is arithmetic and needs nothing. The store half is driven on a
 * **stand-in element** (the same shape `sound.test.js` uses): the shell's one
 * `<video>` is faked with the events the store listens to, so "a track that
 * plays out advances the queue, wherever you are" is exercised as the
 * subscription that makes it true, not asserted about a description of it.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { get } from "svelte/store";

const album = {
	key: '["Lady Gaga","The Fame"]',
	artist: "Lady Gaga",
	title: "The Fame",
	cover: "babab_dabab",
	tracks: [
		{ id: "babab_dabad", title: "First" },
		{ id: "babab_dabab", title: "Second" },
		{ id: "babab_dabaf", title: "Tenth" },
	],
};

const list = {
	key: "playlist:mira/night-ferry",
	artist: "Mira Vane",
	title: "Night Ferry",
	cover: null,
	tracks: [
		{ id: "babab_dabab", title: "Slack Tide" },
		{ id: "babab_dabad", title: "Windward" },
	],
};

const {
	departure,
	finished,
	item_of,
	next,
	place_of,
	previous,
	queue_at,
	queue_of,
	track_of,
} = await import("./queue.js");

// ── the pure half ──────────────────────────────────────────────────────

test("an album opens on its first track and plays through in order", () => {
	const first = queue_of(album);
	assert.equal(track_of(first).title, "First");
	assert.equal(first.kind, "album");
	assert.equal(first.key, album.key);

	const second = next(first);
	assert.equal(track_of(second).title, "Second");

	const third = next(second);
	assert.equal(track_of(third).title, "Tenth");

	assert.equal(next(third), null, "the album ends; it is not a station");
});

test("previous walks back and stops at the first track", () => {
	const first = queue_of(album);
	const third = next(next(first));

	assert.equal(track_of(previous(third)).title, "Second");
	assert.equal(previous(first), null, "no wrap: an album is not a ring");
});

test("a queue hands the shell one item, with kurji's bytes", () => {
	assert.deepEqual(item_of(album, album.tracks[1]), {
		id: "babab_dabab",
		src: "/kurji/kurji/babab_dabab",
		kind: "audio",
		title: "Second",
		artist: "Lady Gaga",
		album: "The Fame",
	});
});

test("played out is not merely paused", () => {
	// the element's `ended` listener says so (`sound.js`), and `finished` reads
	// that word — never a clock that cannot tell a seek from an ending
	assert.equal(finished({ ended: true, playing: false, duration: 200, position: 200 }), true);
	// a pause mid-track keeps its place
	assert.equal(finished({ ended: false, playing: false, duration: 200, position: 20 }), false);
	// a body *put* at its end has not played out: `seek` writes the clock, not
	// the ending (the bug this replaces: `End` on a paused track's wave started
	// the next track by itself)
	assert.equal(finished({ ended: false, playing: false, duration: 200, position: 200 }), false);
	// still going — whatever an older event said
	assert.equal(finished({ ended: true, playing: true, duration: 200, position: 3 }), false);
	// no length known yet is never "finished"
	assert.equal(finished({ ended: true, playing: false, duration: 0, position: 0 }), false);
	assert.equal(finished(undefined), false);
});

test("a track starts the album where the tap landed, and the rest follows", () => {
	// The owner's ask, 2026-11-22: *no way to open an album to play a specific
	// track*. The album is still the queue — nine tracks, one bar — and the tap
	// chooses which one it is standing on.
	const third = queue_at(album, 2);
	assert.equal(track_of(third).title, "Tenth");
	assert.equal(place_of(third), "3 of 3");
	assert.equal(third.key, album.key, "the album is the queue, not the track");
	assert.deepEqual(
		third.tracks.map((t) => t.id),
		album.tracks.map((t) => t.id),
		"every track is still in it, in the shelf's order",
	);

	// A place is one of the album's own: the ends hold rather than pointing
	// off the album.
	assert.equal(queue_at(album, -1).index, 0);
	assert.equal(queue_at(album, 99).index, album.tracks.length - 1);
	assert.equal(queue_at(album, "1.7").index, 1, "a fraction is the track it is in");
	assert.equal(queue_at(album, 0).index, 0, "the first track is the sleeve's own tap");

	// …and an album with no tracks has no place to be, whatever is asked.
	assert.equal(queue_at({ ...album, tracks: [] }, 3).index, null);
});

test("an album with no tracks opens on nothing", () => {
	const empty = queue_of({ ...album, tracks: [] });
	assert.equal(empty.index, null);
	assert.equal(track_of(empty), undefined);
	assert.equal(next(empty), null);
	assert.equal(previous(empty), null);
});

test("a playlist keeps its own key and the hand's order", () => {
	const queue = queue_of(list);
	assert.equal(queue.kind, "playlist");
	assert.equal(queue.key, "playlist:mira/night-ferry");
	assert.deepEqual(queue.tracks.map((t) => t.title), ["Slack Tide", "Windward"]);
	assert.equal(track_of(queue).title, "Slack Tide");
	assert.equal(track_of(next(queue)).title, "Windward");
	assert.equal(place_of(queue), "1 of 2");
});

test("the place is the album's, and separate from the track's clock", () => {
	const queue = queue_of(album);
	assert.equal(place_of(queue), "1 of 3");
	assert.equal(place_of(next(queue)), "2 of 3");
	assert.equal(place_of(queue_of({ ...album, tracks: [] })), "", "no tracks, no place");

	// **One place, one rule** (`session.js::place_of`'s). This function used to
	// count the place itself *unclamped*, so a queue handed a place the album
	// has not got said `100 of 3`; the clamp is the session's, and a bar wants
	// the last track rather than a number off the album.
	assert.equal(place_of({ ...queue, index: 99 }), "3 of 3", "the last track, not off the album");
	assert.equal(place_of({ ...queue, index: -4 }), "1 of 3", "the first track, never `0 of 3`");
	assert.equal(place_of({ ...queue, tracks: [], index: 0 }), "", "no tracks, still no place");
	assert.equal(place_of({ ...queue, index: null }), "", "a queue nowhere is not `1 of 3`");

	// …and the source keeps it that way: a second spelling of the rule here is
	// exactly what this cell is written against.
	const source = readFileSync(new URL("./queue.js", import.meta.url), "utf8");
	assert.doesNotMatch(source, /index \+ 1/, "queue.js counts a place of its own again — `session.js::place_of` is the rule");
});

test("what a sound state means for the queue: advance, done, or not ours", () => {
	const first = queue_of(album);
	const last = next(next(first));

	// a real body reached its end, and there is another track
	assert.equal(
		departure(first, { id: "babab_dabad", ended: true, playing: false, duration: 2, position: 2 }),
		"advance",
	);
	// …and on the last track the album is over — `done`, never a skip
	assert.equal(
		departure(last, { id: "babab_dabaf", ended: true, playing: false, duration: 2, position: 2 }),
		"done",
	);
	// a length nobody knows is not evidence of an ending
	assert.equal(
		departure(first, { id: "babab_dabad", ended: true, playing: false, duration: 0, position: 0 }),
		null,
	);
	// a chat's voice note plays through the same element; its end is not ours
	assert.equal(
		departure(first, { id: "babab_daccc", ended: true, playing: false, duration: 2, position: 2 }),
		null,
	);
	// nothing loaded is no queue
	assert.equal(
		departure(null, { id: "babab_dabad", ended: true, playing: false, duration: 2, position: 2 }),
		null,
	);
});

// ── the store half, on a stand-in element ──────────────────────────────

/** The one `<video>`, as much of it as the store touches. */
class FakeVideo {
	constructor() {
		this.listeners = {};
		this.attrs = {};
		this.paused = true;
		this.currentTime = 0;
		this.duration = NaN;
		this.volume = 1;
		this.muted = false;
		this.error = null;
		this.poster = "";
		this.preload = "";
		this.className = "";
		this.classList = { add() {} };
		this.parentNode = null;
		this.playsInline = false;
		this._src = "";
		/** every body the store pointed it at, in order */
		this.srcs = [];
	}
	get src() {
		return this._src;
	}
	set src(v) {
		this._src = String(v);
		this.srcs.push(this._src);
	}
	setAttribute(k, v) {
		this.attrs[k] = String(v);
	}
	removeAttribute(k) {
		delete this.attrs[k];
	}
	addEventListener(type, fn) {
		(this.listeners[type] ??= []).push(fn);
	}
	removeEventListener(type, fn) {
		this.listeners[type] = (this.listeners[type] ?? []).filter((f) => f !== fn);
	}
	emit(type) {
		for (const fn of this.listeners[type] ?? []) fn();
	}
	play() {
		this.paused = false;
		this.emit("play");
		return Promise.resolve();
	}
	pause() {
		if (this.paused) return;
		this.paused = true;
		this.emit("pause");
	}
	load() {}
}

const fake = new FakeVideo();
class FakeNode {
	constructor() {
		this.attrs = {};
		this.style = {};
		this.children = [];
		this.parentNode = null;
	}
	setAttribute(k, v) {
		this.attrs[k] = String(v);
	}
	appendChild(node) {
		this.children.push(node);
		node.parentNode = this;
		return node;
	}
}
const body = new FakeNode();
globalThis.document = {
	createElement: (tag) => (tag === "video" ? fake : new FakeNode()),
	body,
	hidden: false,
	addEventListener() {},
};

/** The door: every fact the store posts, kept in the order it posts them. */
const posted = [];
globalThis.fetch = async (url, init = {}) => {
	posted.push({ url: String(url), body: JSON.parse(init.body ?? "null") });
	return { ok: true, status: 200, json: async () => ({}) };
};

const { attached$, begin, begin_at, last$, queue$, route_music, step, stop, take } = await import("./queue.js")
// **the reading's own facts**, imported for their subscription: `@stores/bar` is
// what clears them on `attached$`'s empty edge, and it is the only closer this
// file's world has (`@stores/screens` is not loaded here — `route_music` is the
// one seam this test installs for itself)
const { attach$ } = await import("./bar.js")
const { queue_of: queue_of_session, session_of } = await import("../../apps/talebox/session.js");
const { play: sound_play, pause: sound_pause, seek: sound_seek, sound } = await import("./sound.js");

/** One cue a route spy saw. The queue writes no cue itself — `@stores/screens`
 *  installs the road at boot — so a test installs its own and reads it. */
const road = () => {
	const casts = [];
	route_music((device, verb, queue) => {
		casts.push({ device, verb, queue });
		return Promise.resolve();
	});
	return casts;
};

/** A track's body reaches its end: the element says so, and the store hears
 *  it the way it hears a browser's `ended` (`sound.js`'s listener). */
function played_out(seconds = 2) {
	fake.duration = seconds;
	fake.emit("loadedmetadata");
	fake.currentTime = seconds;
	fake.emit("timeupdate");
	fake.emit("ended");
}

const at = () => get(queue$);
const state = () => get(sound);

test("a track heard out advances the queue on its own", () => {
	begin(album);
	assert.equal(at().index, 0);
	assert.equal(state().id, "babab_dabad", "the element was handed the first track");
	assert.equal(state().playing, true);

	played_out();
	assert.equal(at().index, 1, "the queue moved on by itself");
	assert.equal(track_of(at()).title, "Second");
	assert.equal(state().id, "babab_dabab", "and the element is playing the next one");
});

test("the last track's end ends the queue, and the fact says done", async () => {
	played_out(); // the second track runs out, onto the last
	assert.equal(track_of(at()).title, "Tenth");

	played_out();
	assert.equal(at(), null, "the album is over: there is no queue on the bar");
	assert.equal(state().playing, false, "and the element is paused");
	assert.deepEqual(get(last$), { id: "babab_dabaf" }, "the ranker hears what just ended");

	// The fact the store posts for a track heard out is `done`, never `skip`.
	await new Promise((r) => setTimeout(r, 0));
	const endings = posted.map((p) => `${p.body.id}:${p.body.ended}`);
	assert.deepEqual(endings, [
		"babab_dabad:done",
		"babab_dabab:done",
		"babab_dabaf:done",
	]);
	assert.ok(
		posted.every((p) => p.url === "/rilti/played"),
		`every fact went to the play door: ${JSON.stringify(posted.map((p) => p.url))}`,
	);
});

test("a duration of zero is not evidence of an ending", () => {
	posted.length = 0;
	begin(album);
	fake.duration = 0;
	fake.currentTime = 0;
	fake.emit("loadedmetadata");
	fake.emit("ended"); // playing false, position 0, duration 0
	assert.equal(at().index, 0, "the queue stayed on its track");
	assert.equal(state().playing, false, "the element really did stop");
});

// The owner's report: pausing a track and pressing `End` on its wave (or the
// strip's right edge) started the next track by itself, and the fact it posted
// said `done` for a track nobody heard out. `finished` inferred the end from
// `position >= duration - 0.25`, and `seek` writes exactly that while playing
// is false.
test("a seek to the end, or a pause there, is not the track playing out", async () => {
	posted.length = 0;
	begin(album);
	await new Promise((r) => setTimeout(r, 0));
	const facts = posted.length;
	fake.duration = 30;
	fake.emit("loadedmetadata");
	fake.currentTime = 10;
	fake.emit("timeupdate");

	sound_pause();
	sound_seek(30);
	assert.equal(at().index, 0, "the album stayed on its track");
	assert.equal(state().id, "babab_dabad", "the element still holds the track it was on");
	assert.equal(state().position, 30, "the clock is at the body's end");
	assert.equal(state().playing, false);
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.length, facts, "no `done` fact for a track nobody heard out");
});

test("a hand's skip is a skip, and a stop leaves the album", async () => {
	posted.length = 0;
	assert.equal(at().index, 0);
	step(1);
	assert.equal(at().index, 1);
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.at(-1).body.ended, "skip", "left by the hand");

	stop();
	assert.equal(at(), null);
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.at(-1).body.ended, "stop");
	assert.equal(state().playing, false, "the element is paused with the queue gone");
});

test("a row tap opens the album at that track, and the element follows", async () => {
	posted.length = 0;
	begin_at(album, 2);
	assert.equal(at().index, 2, "the album is the queue, standing on the tapped track");
	assert.equal(state().id, "babab_dabaf", "the shell's element was handed that track");
	assert.equal(state().playing, true);
	await new Promise((r) => setTimeout(r, 0));

	// …and the album continues from there: the next track is the last one, and
	// the end of it ends the queue (the fact says `done`, as any ending does).
	played_out();
	assert.equal(at(), null, "the album ran out where the album ends");
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.at(-1).body.id, "babab_dabaf");
	assert.equal(posted.at(-1).body.ended, "done");
});

// ── attached: the hand's music is the screen's (§7.2) ──────────────────

test("attached, a start is one `load` to the screen and nothing plays in the palm", async () => {
	// start clean: no local queue, no element, not attached
	attached$.set(null);
	stop();
	const casts = road();
	attached$.set("nunup");

	const before = state();
	begin(album);
	assert.equal(casts.length, 1, "one write, and it is the screen's");
	assert.equal(casts[0].device, "nunup");
	assert.equal(casts[0].verb, "load");
	assert.equal(casts[0].queue.key, album.key, "the album is the session's queue");
	assert.equal(casts[0].queue.index, 0, "…on its first track");
	assert.deepEqual(state(), before, "the hand's element was handed nothing");
	assert.equal(get(queue$), null, "and the hand's bar holds no queue of its own");

	// a tap on a later track is the same album standing there
	casts.length = 0;
	begin_at(album, 1);
	assert.equal(casts.length, 1);
	assert.equal(casts[0].verb, "load");
	assert.equal(casts[0].queue.index, 1);

	// and a step is the screen's `skip`, never a local advance
	casts.length = 0;
	step(1);
	assert.deepEqual(casts.map((c) => c.verb), ["skip"]);
	assert.equal(get(queue$), null, "still nothing loaded in the palm");
	await new Promise((r) => setTimeout(r, 0));
});

test("detached, a start is the hand's own again", () => {
	attached$.set(null);
	const casts = road();
	begin(album);
	assert.deepEqual(casts, [], "a detached hand writes no cue for its own music");
	assert.equal(get(queue$).key, album.key);
	assert.equal(state().id, "babab_dabad", "the shell's one element has the first track");
	assert.equal(state().playing, true);
});

test("a sound heard in the palm while attached is not a session", async () => {
	// the hand's own bar holds a queue, and then the hand attaches to a screen:
	// the queue in the palm is *not* what the screen is playing
	attached$.set(null);
	begin(album);
	attached$.set("nunup");
	const casts = road();
	const bed = get(queue$);

	// a chat plays the very same record through the palm's one element — the
	// worst case for a reader that answers an element's end by advancing a bar
	await sound_play({ id: "babab_dabad", src: "/kurji/kurji/babab_dabad", kind: "audio" });
	assert.equal(state().id, "babab_dabad");
	played_out();
	await new Promise((r) => setTimeout(r, 0));

	assert.deepEqual(casts, [], "a one-off sound writes no cue — no load, no pause, no skip");
	assert.equal(get(queue$), bed, "and the hand's own bar is untouched");
});

test("detach and re-attach are the hand's own state, and keep the queue's place", () => {
	attached$.set(null);
	begin_at(album, 1);
	const before = get(queue$);
	const casts = road();

	attached$.set("nunup");
	attached$.set(null);
	attached$.set("nunup");

	assert.deepEqual(casts, [], "the relationship is not a wire fact — nothing is written");
	assert.equal(get(queue$), before, "the hand's queue is the same object");
	assert.equal(get(queue$).index, 1, "…on the same track it was left on");
});

test("take it with me adopts at the echo's position and sends exactly one stop", async () => {
	attached$.set(null);
	stop();
	// the hand's own bar is on the album; the screen is on a session of its own
	begin(album);
	attached$.set("nunup");
	// **the reading's facts, as `@stores/screens::attach` writes them**: this
	// world has no screens store, so the pair is written here — the take below is
	// what has to leave neither of them naming a screen
	attach$.set({ attached: "nunup", name: "Nunup", quiet: false, taken_at: 0, held_by: "", held_at: 0 });
	const casts = road();

	const carried = {
		key: "playlist:take",
		kind: "playlist",
		title: "Carried",
		artist: "Mira Vane",
		cover: null,
		tracks: [{ id: "babab_daccc", title: "Carried" }],
		index: 0,
	};
	const session = session_of(carried);
	// the stand-in element still carries the last body's length; a body whose
	// length has not arrived is 0 here, so the seek is not clamped by a stale one
	fake.duration = NaN;
	assert.equal(await take(queue_of_session(session), 42.5), true);

	assert.equal(get(attached$), null, "the hand let go of the screen");
	// **the local let-go needs no wire** (`docs/vidni.md` §7.2): the reading's
	// facts stop naming the screen on `attached$`'s own edge, so a page with no
	// cast installed (this one) is not left drawing a bar for a screen the road
	// says it left
	assert.equal(get(attach$).attached, "", "the reading's facts name no screen either");
	assert.deepEqual(casts, [{ device: "nunup", verb: "stop", queue: undefined }], "exactly one stop");
	assert.equal(get(queue$).key, carried.key, "the hand's bar is the screen's session");
	assert.equal(track_of(get(queue$)).title, "Carried", "…on the item the screen was on");
	assert.equal(state().id, "babab_daccc");
	assert.equal(state().playing, true, "its own element is playing it");
	assert.equal(fake.currentTime, 42.5, "at the echo's position");
	await new Promise((r) => setTimeout(r, 0));
});

test("take it with me lets go of the screen with no cast installed at all", async () => {
	// **the Requirement's own shape** (`docs/vidni.md` §7.2): the `stop` is best
	// effort and here there is nowhere to send it — the queue's seat is empty, the
	// way it is on a page that never loaded `@stores/screens`. The hand still lets
	// go, because *which screen* is `attached$`, and the local let-go is one write.
	attached$.set(null);
	stop();
	route_music(null);
	begin(album);
	attached$.set("nunup");
	attach$.set({ attached: "nunup", name: "Nunup", quiet: false, taken_at: 0, held_by: "", held_at: 0 });
	const session = session_of({
		key: "playlist:no-cast",
		kind: "playlist",
		title: "No Cast",
		artist: "Mira Vane",
		cover: null,
		tracks: [{ id: "babab_daccd", title: "No Cast" }],
		index: 0,
	});
	fake.duration = NaN;
	assert.equal(await take(queue_of_session(session), 3), true);

	assert.equal(get(attached$), null, "the hand let go, wire or no wire");
	assert.equal(get(attach$).attached, "", "…and the reading's facts name no screen");
	assert.equal(get(attach$).quiet, false);
	assert.equal(track_of(get(queue$)).title, "No Cast");
	assert.equal(fake.currentTime, 3);
	await new Promise((r) => setTimeout(r, 0));
});
