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
	// the element's `ended` listener leaves the clock at the duration
	assert.equal(finished({ playing: false, duration: 200, position: 200 }), true);
	// a pause mid-track keeps its place
	assert.equal(finished({ playing: false, duration: 200, position: 20 }), false);
	// still going
	assert.equal(finished({ playing: true, duration: 200, position: 3 }), false);
	// no length known yet is never "finished"
	assert.equal(finished({ playing: false, duration: 0, position: 0 }), false);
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
});

test("what a sound state means for the queue: advance, done, or not ours", () => {
	const first = queue_of(album);
	const last = next(next(first));

	// a real body reached its end, and there is another track
	assert.equal(
		departure(first, { id: "babab_dabad", playing: false, duration: 2, position: 2 }),
		"advance",
	);
	// …and on the last track the album is over — `done`, never a skip
	assert.equal(
		departure(last, { id: "babab_dabaf", playing: false, duration: 2, position: 2 }),
		"done",
	);
	// a length nobody knows is not evidence of an ending
	assert.equal(
		departure(first, { id: "babab_dabad", playing: false, duration: 0, position: 0 }),
		null,
	);
	// a chat's voice note plays through the same element; its end is not ours
	assert.equal(
		departure(first, { id: "babab_daccc", playing: false, duration: 2, position: 2 }),
		null,
	);
	// nothing loaded is no queue
	assert.equal(departure(null, { id: "babab_dabad", playing: false, duration: 2, position: 2 }), null);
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

const { begin, begin_at, last$, mirror, queue$, step, stop } = await import("./queue.js")
const { queue_of: queue_of_session, session_of } = await import("../../apps/talebox/session.js");
const { sound } = await import("./sound.js");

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

test("also play here mirrors the session into the one element, and reports no second play", async () => {
	// **§7.2's explicit toggle**: the screen's session is put into the hand's own
	// element on the same item — and because the fact is owed when a listen is
	// *left* (`report.js`), a mirror of the listen already standing reports none.
	posted.length = 0;
	begin(album);
	assert.equal(at().index, 0);
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.length, 0, "a start is not a fact; a departure is");

	const session = session_of(album);
	assert.equal(await mirror(queue_of_session(session), 0), true);
	assert.equal(at().key, album.key, "the hand's bar is the same album");
	assert.equal(at().index, 0, "…on the screen's item");
	assert.equal(state().id, "babab_dabad", "…and the one element is playing it");
	assert.equal(state().playing, true);
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.length, 0, "the same listen is never reported twice");

	// leaving it is one fact, exactly as any hand's skip is
	step(1);
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.length, 1);
	assert.equal(posted[0].body.id, "babab_dabad");
	assert.equal(posted[0].body.ended, "skip");

	// a different album mirrored over it leaves the old listen as `stop`
	posted.length = 0;
	await mirror(queue_of_session(session_of(list)), 0);
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.length, 1);
	assert.equal(posted[0].body.id, "babab_dabab", "the track that is on is left as a stop");
	assert.equal(posted[0].body.ended, "stop");
	assert.equal(state().id, "babab_dabab", "the list is now playing here");
});
