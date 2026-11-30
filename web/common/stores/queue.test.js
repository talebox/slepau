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
	after_dropped,
	departure,
	finished,
	item_of,
	next,
	place_of,
	previous,
	queue_after,
	queue_at,
	queue_of,
	track_of,
	waiting_of,
} = await import("./queue.js");

/** One tail entry — a record queued from an album that is not the one on the
 *  bar (`menu.js::queued`'s shape, `docs/ui/rilti.md` §7 C12). */
const venus = {
	id: "babab_daccc",
	kind: "audio",
	title: "Venus",
	artist: "Lady Gaga",
	album: "ARTPOP",
};
const rain = { ...venus, id: "babab_daccd", title: "Rain On Me" };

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

test("the hand's tail plays after the album and nothing before it (C12)", () => {
	// **`docs/ui/rilti.md` §3.9, §7 C12**: the album is still the queue — its
	// records, its place — and `after` is a tail behind them.
	const first = queue_of(album);
	assert.deepEqual(first.after, [], "an album opens with nothing after it");
	const queued = queue_after(queue_after(first, venus), rain);
	assert.deepEqual(queued.after.map((one) => one.title), ["Venus", "Rain On Me"], "in the order pressed");
	assert.equal(track_of(queued).title, "First", "the album's record is still on");
	assert.equal(place_of(queued), "1 of 3", "the place is the album's");
	assert.equal(waiting_of(queued), 2, "two wait");

	// the album plays through, then the tail — and only then
	const second = next(queued);
	const last = next(second);
	assert.equal(track_of(last).title, "Tenth", "the album's last record, never the tail");
	assert.equal(place_of(last), "3 of 3");
	assert.equal(waiting_of(last), 2, "still two waiting while the album plays");

	const into_tail = next(last);
	assert.equal(track_of(into_tail).title, "Venus", "the album's end steps into the tail");
	assert.equal(place_of(into_tail), "3 of 3", "**the place word stays the album's** (§3.9)");
	assert.equal(waiting_of(into_tail), 1, "the record that is on is not waiting");

	const tail_last = next(into_tail);
	assert.equal(track_of(tail_last).title, "Rain On Me");
	assert.equal(place_of(tail_last), "3 of 3");
	assert.equal(waiting_of(tail_last), 0);

	// back walks the tail too, and the album's end is the queue's end
	assert.equal(track_of(previous(into_tail)).title, "Tenth");
	assert.equal(next(tail_last), null, "the tail's last is the end — nothing loops");
});

test("an album with nothing after it still ends where it ends (C12)", () => {
	// **the pixel lane's `through` is this cell**: nothing may queue itself.
	const queue = queue_of(album);
	const last = queue_at(album, 2);
	assert.equal(next(last), null, "the last record has nothing behind it");
	assert.equal(waiting_of(queue), 0);
	assert.equal(
		departure(last, { id: "babab_dabaf", ended: true, playing: false, duration: 2, position: 2 }),
		"done",
		"played out with no tail is the album's own end",
	);
	// …and with a tail, the same ending advances into it
	const tail = queue_after(last, venus);
	assert.equal(
		departure(tail, { id: "babab_dabaf", ended: true, playing: false, duration: 2, position: 2 }),
		"advance",
	);
	const on = next(tail);
	assert.equal(
		departure(on, { id: venus.id, ended: true, playing: false, duration: 2, position: 2 }),
		"done",
		"the tail's last record's end is the queue's end",
	);
});

test("the tail's entry is the record it was queued from (C12)", () => {
	// `item_of` prefers a tail entry's own album and artist — a record queued
	// from another album says that album's name in the bar, not the queue's
	const tail = queue_after(queue_of(album), venus);
	const on = next(next(next(tail)));
	const item = item_of(tail, track_of(on));
	assert.equal(item.id, venus.id);
	assert.equal(item.src, "/kurji/kurji/babab_daccc", "kurji's one url` spelling");
	assert.equal(item.title, "Venus");
	assert.equal(item.album, "ARTPOP");
	assert.equal(item.artist, "Lady Gaga");
	// an album's own track carries neither and is the queue's, as before
	assert.equal(item_of(album, album.tracks[0]).album, "The Fame");
});

test("dropping a tail entry is the panel's ✕, and the place follows it (C12)", () => {
	const tail = queue_after(queue_after(queue_of(album), venus), rain);
	// a waiting entry goes; nothing else moves
	const without = after_dropped(tail, 1);
	assert.deepEqual(without.after.map((one) => one.title), ["Venus"]);
	assert.equal(without.index, tail.index);
	// a place the queue does not hold is the same queue, not a copy of it
	assert.equal(after_dropped(tail, 9), tail);
	assert.equal(after_dropped(tail, -1), tail);
	assert.equal(after_dropped(tail, 0.5), tail, "a row is a whole place");
	// an entry the queue has already stepped past sits behind the cursor: the
	// place comes down with it, or the bar points one place too far into a list
	// that shrank under it
	const on_rain = next(next(next(next(tail))));
	assert.equal(track_of(on_rain).title, "Rain On Me");
	const cut = after_dropped(on_rain, 0);
	assert.equal(track_of(cut).title, "Rain On Me", "still the record that is on");
	assert.equal(cut.index, on_rain.index - 1);
	assert.equal(waiting_of(cut), 0);
});

test("the ✕ drops the row that was pressed, not the record's first copy (C12)", () => {
	// **a record queued twice is two rows** (§4.5): *Play next* appends in the
	// order pressed and never dedupes, so a row's identity is its **place**. An
	// id-addressed drop finds the first copy whatever row the ✕ belongs to —
	// pressing the past copy of a record that is also playing later in the tail
	// then stops and restarts the record that is on.
	const tail = queue_after(queue_after(queue_of(album), venus), venus);
	assert.deepEqual(tail.after.map((one) => one.id), [venus.id, venus.id], "the same record twice");
	// the past copy goes: the second copy is untouched, in the same place
	const past = after_dropped(tail, 0);
	assert.deepEqual(past.after.map((one) => one.title), ["Venus"], "one copy left");
	assert.equal(past.index, tail.index, "the cursor did not move");
	// …and the second copy goes: the first is what is left
	const second = after_dropped(tail, 1);
	assert.deepEqual(second.after.map((one) => one.title), ["Venus"]);
	// …and an id no longer names a row: the place is the whole question
	assert.equal(after_dropped(tail, 2), tail);
});

test("re-opening the same album keeps its tail; another album is a new queue (C12)", () => {
	// a What's on row calls `begin_at($queue$, i)` — the records a hand put
	// after the album are still after it
	const tail = queue_after(queue_of(album), venus);
	const again = queue_at(tail, 1);
	assert.equal(again.index, 1, "the row's own place");
	assert.deepEqual(again.after.map((one) => one.title), ["Venus"]);
	// …while a shelf album carries no tail at all
	assert.deepEqual(queue_at(album, 0).after, []);
	assert.deepEqual(queue_of(list).after, []);
});

// ── the store half, on a stand-in element ──────────────────────────────

/** The one `<video>`, as much of it as the store touches. */
class FakeVideo {
	constructor() {
		this.listeners = {};
		this.attrs = {};
		this.paused = true;
		this._time = 0;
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
		/** **the body has played out** (HTML's `ended`), which is what makes a
		 *  `play()` asked of the element restart it from `0:00` — the wrap the
		 *  owner heard at a track's end when the next body was slow. */
		this.ended = false;
		/** a `play()` was asked and its promise has not landed yet */
		this.play_pending = false;
		/** **the finished body was heard from 0 again** — the bug, in the
		 *  element's own terms: it is never true for a body that was let go. */
		this.wrapped = false;
	}
	get src() {
		return this._src;
	}
	set src(v) {
		this._src = String(v);
		this.srcs.push(this._src);
	}
	get currentTime() {
		return this._time;
	}
	set currentTime(v) {
		// a seek on a body that has played out, with a play already asked, is
		// that body heard from 0 — the same wrap by the queue's own road
		if (this.ended && this.play_pending) this.wrapped = true;
		this._time = v;
	}
	setAttribute(k, v) {
		this.attrs[k] = String(v);
	}
	removeAttribute(k) {
		delete this.attrs[k];
		// a body with no source is gone: nothing of it can be played again
		if (k === "src") {
			this._src = "";
			this._time = 0;
			this.ended = false;
			this.play_pending = false;
		}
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
		// HTML's play(): a body that has played out starts again from its top.
		// Right for a held item (a queue's repeat); wrong for the body being
		// replaced, which is the window this fake exists to catch.
		if (this.ended) {
			this.wrapped = true;
			this.ended = false;
			this._time = 0;
		}
		this.paused = false;
		this.play_pending = true;
		this.emit("play");
		return Promise.resolve();
	}
	pause() {
		this.play_pending = false;
		if (this.paused) return;
		this.paused = true;
		this.emit("pause");
	}
	load() {
		this.ended = false;
		this.play_pending = false;
	}
}

const fake = new FakeVideo();

/** **The prefetch's element** — a second `<audio>`, minted by `@stores/queue`
 *  for the item ahead (`warm`): it must carry the next body, `preload="auto"`,
 *  and must never be `play()`ed or adopted. */
class FakeAudio {
	constructor() {
		this.attrs = {};
		this.preload = "";
		this._src = "";
		this.played = 0;
		this.parentNode = null;
	}
	get src() {
		return this._src;
	}
	set src(v) {
		this._src = String(v);
	}
	setAttribute(k, v) {
		this.attrs[k] = String(v);
	}
	removeAttribute(k) {
		delete this.attrs[k];
		if (k === "src") this._src = "";
	}
	load() {}
	play() {
		this.played++;
		return Promise.resolve();
	}
}
const audios = [];
globalThis.Audio = class extends FakeAudio {
	constructor() {
		super();
		audios.push(this);
	}
};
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

/** The play door: every fact the store posts, in the order it posts them. */
const posted = [];
/** **Every other door the stores ask** — the prefetch's facts and peaks
 *  (`@stores/facts`, `@stores/peaks`), kept apart from the facts the queue
 *  itself posts. */
const asked = [];
globalThis.fetch = async (url, init = {}) => {
	const href = String(url);
	if (href === "/rilti/played") {
		posted.push({ url: href, body: JSON.parse(init.body ?? "null") });
		return { ok: true, status: 200, json: async () => ({}) };
	}
	asked.push(href);
	return { ok: true, status: 200, json: async () => ({}) };
};

const { attached$, begin, begin_at, drop_after, last$, play_next, queue$, route_music, step, stop, take } = await import("./queue.js")
// **the reading's own facts**, imported for their subscription: `@stores/bar` is
// what clears them on `attached$`'s empty edge, and it is the only closer this
// file's world has (`@stores/screens` is not loaded here — `route_music` is the
// one seam this test installs for itself)
const { attach$ } = await import("./bar.js")
const { queue_of: queue_of_session, session_of } = await import("../../apps/talebox/session.js");
const { play: sound_play, pause: sound_pause, resume: sound_resume, seek: sound_seek, sound } = await import("./sound.js");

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
	// **the element's own word before the event** (HTML sets `paused` and the
	// ended state, then fires `ended`): a body that has played out is the one a
	// later `play()` restarts from its top
	fake.paused = true;
	fake.play_pending = false;
	fake.ended = true;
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
	fake.paused = true;
	fake.ended = true;
	fake.emit("ended"); // playing false, position 0, duration 0
	assert.equal(at().index, 0, "the queue stayed on its track");
	assert.equal(state().playing, false, "the element really did stop");
});

// ── a finished track ends, whatever the wire is doing ──────────────────
// The owner, over a real network: *"we need to check a real bug when the
// network latency lags, the current song upon finishing keeps playing from
// start until the next song (basically wrapping at start from <1sec)"*. A
// queue advance asks for the next body while the element still holds the
// **ended** one; a `play()` asked of it in that window restarts the old bytes
// from `0:00` (HTML's own rule, deliberately — a held item's replay), and the
// queue's own start-seek landed on it too. The finished body must be let go
// **before** the next source is named (`sound.js::re_ask`), so there is nothing
// left that the wire's latency can play.
test("a track that plays out is never heard from its start while the next is on the wire", async () => {
	attached$.set(null);
	stop();
	begin(album);
	assert.equal(state().id, "babab_dabad");
	assert.equal(state().playing, true);

	// **the next body is slow**: `play()` is asked, and its promise waits for
	// bytes that are still on the wire
	const was_play = fake.play;
	let land = null;
	fake.play = () => {
		const started = was_play.call(fake);
		return new Promise((yes) => {
			land = () => started.then(yes);
		});
	};
	fake.wrapped = false;
	try {
		played_out(2);
		assert.equal(at().index, 1, "the queue moved on at once");
		assert.equal(state().id, "babab_dabab", "and the next item is what the state names");
		assert.equal(fake.wrapped, false, "the finished body was not heard again from 0");
		assert.equal(fake.src, "/kurji/kurji/babab_dabab", "the element names the next body");
	} finally {
		fake.play = was_play;
		land?.();
		await new Promise((yes) => setTimeout(yes, 0));
	}
});

// ── the next item, on the wire before the bar reaches it ──────────────
// The owner: *"sound player (everywhere) should fetch next song (and all info
// needed) on the playlist so the transition is as fast as possible"*. One item
// ahead, while the current one plays — `@stores/queue`'s `warm`.
test("the next item's bytes are asked for while this one plays — one ahead, never the list", () => {
	attached$.set(null);
	stop();
	audios.length = 0;
	asked.length = 0;
	begin(album);

	assert.equal(audios.length, 1, "exactly one item ahead");
	const scratch = audios[0];
	assert.equal(scratch.src, "/kurji/kurji/babab_dabab", "the next track's body");
	assert.equal(scratch.preload, "auto");
	assert.equal(scratch.played, 0, "a prefetch never plays — the palm's element keeps the media session");
	assert.equal(scratch.parentNode, null, "and it is adopted into no view");
	assert.deepEqual(
		asked.filter((u) => u.startsWith("/kurji/")).sort(),
		["/kurji/kurji/babab_dabab/facts", "/kurji/kurji/babab_dabab/peaks"],
		"its facts and peaks are asked too, so the bar can draw it before it is on",
	);
	assert.ok(
		!asked.some((u) => u.includes("babab_dabaf")),
		"the rest of the list is never fetched for a track nobody is near",
	);
});

test("a pause, a new queue and a stop all let the warmed bytes go", async () => {
	attached$.set(null);
	stop();
	audios.length = 0;
	begin(album);
	const first = audios.at(-1);
	assert.ok(first.src, "warmed while the first track plays");

	// **a pause is a track nobody may play next**: no data behind a stopped bar
	sound_pause();
	assert.equal(first.src, "", "the pause let the body go");

	// playing again warms it again
	await sound_resume();
	assert.equal(audios.at(-1).src, "/kurji/kurji/babab_dabab", "a resumed sound warms its next again");

	// a new queue is a new next, and the old body is abandoned
	const other = {
		kind: "playlist",
		key: "playlist:ana/other",
		title: "Other",
		artist: "Ana",
		cover: null,
		tracks: [
			{ id: "babab_daccc", title: "One" },
			{ id: "babab_daccd", title: "Two" },
		],
	};
	begin(other);
	assert.equal(audios.at(-1).src, "/kurji/kurji/babab_daccd", "the new queue's next item is warmed");
	assert.ok(
		audios.filter((one) => one.src === "/kurji/kurji/babab_dabab").every((one) => one === first),
		"and the old queue's item is not fetched twice",
	);

	// **cancelling the queue cancels it**
	stop();
	assert.equal(audios.at(-1).src, "", "a stopped queue fetches nothing behind it");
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

test("a step onto a record the queue already holds starts it from the top", () => {
	// **The seeker's own bug** (the owner: *in rilti's own player, prev/next
	// work, but the seeker stays at the old position instead of starting from
	// the beginning*). A queue's place is the item, and a line may
	// carry one record twice (a playlist, *Play next* of the record the album
	// already has). `@stores/sound::play` keeps the body **and the clock** for a
	// record it is already holding — the strip-and-viewer rule — so a step onto
	// the second copy moved the queue and left the element, and the wave, at the
	// old second. A start is a new play: both go to `0:00`.
	stop();
	const twice = {
		kind: "playlist",
		key: "playlist:ana/twice",
		title: "Twice",
		artist: "Ana",
		tracks: [album.tracks[0], { ...album.tracks[0] }],
	};
	begin(twice);
	assert.equal(at().index, 0);
	fake.duration = 190;
	fake.emit("loadedmetadata");
	fake.currentTime = 100;
	fake.emit("timeupdate");
	assert.equal(state().position, 100);
	step(1);
	assert.equal(at().index, 1, "the queue moved on to the second copy");
	assert.equal(fake.currentTime, 0, "the element starts the new item at its own zero");
	assert.equal(state().position, 0, "…and so does the second the wave draws");
	stop();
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

// ── the tail: what a hand put after the album (C12) ────────────────────

test("play next puts a record after the album, and nothing plays yet", async () => {
	attached$.set(null);
	stop();
	begin(album);
	const was = state();

	assert.equal(play_next(venus), true);
	assert.deepEqual(at().after.map((one) => one.title), ["Venus"]);
	assert.equal(at().index, 0, "the album is still where it was");
	assert.equal(state(), was, "nothing was started, paused or handed to the element");

	// a second press queues behind the first — the order the hand pressed them
	assert.equal(play_next(rain), true);
	assert.deepEqual(at().after.map((one) => one.title), ["Venus", "Rain On Me"]);
	// no queue, no tail: *play next* with nothing on is not a queue of one
	stop();
	assert.equal(play_next(venus), false);
	assert.equal(at(), null);
	await new Promise((r) => setTimeout(r, 0));
});

test("the tail plays after the album's last record, and only then", async () => {
	posted.length = 0;
	attached$.set(null);
	stop();
	begin(album);
	play_next(venus);

	// the album plays through, its own records first
	played_out();
	assert.equal(track_of(at()).title, "Second");
	played_out();
	assert.equal(track_of(at()).title, "Tenth", "the album's last record, never the tail");
	assert.equal(state().id, "babab_dabaf");

	// …and its end steps into the hand's tail
	played_out();
	assert.equal(track_of(at()).title, "Venus");
	assert.equal(state().id, venus.id, "the element is playing the queued record");
	assert.equal(state().playing, true);
	assert.equal(place_of(at()), "3 of 3", "the bar's place stays the album's");
	assert.equal(waiting_of(at()), 0);

	// the tail's last record's end is the queue's end — the album's own end
	played_out();
	assert.equal(at(), null, "the queue is over");
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.at(-1).body.id, venus.id);
	assert.equal(posted.at(-1).body.ended, "done");
	assert.ok(
		posted.some((p) => p.body.id === "babab_dabaf" && p.body.ended === "done"),
		"the album's last record still reports its own done",
	);
});

test("the panel's ✕ drops a waiting entry, and dropping the one on hears the next", async () => {
	attached$.set(null);
	stop();
	begin(album);
	play_next(venus);
	play_next(rain);

	// a waiting entry: the queue is untouched where it stands
	assert.equal(drop_after(1), true);
	assert.deepEqual(at().after.map((one) => one.title), ["Venus"]);
	assert.equal(at().index, 0);

	// step into the tail, then drop the record that is on: it is a stop, and the
	// queue moves to what stands behind it
	step(1);
	step(1);
	step(1);
	assert.equal(track_of(at()).title, "Venus");
	assert.equal(state().id, venus.id);
	play_next(rain);
	assert.equal(drop_after(0), true);
	assert.equal(track_of(at()).title, "Rain On Me", "the next entry is on");
	assert.equal(state().id, rain.id);

	// …and dropping the last one ends the album, as its own end would
	assert.equal(drop_after(0), true);
	assert.equal(at(), null, "no queue left to draw");
	assert.equal(state().playing, false);
	// a place the queue does not hold is no write at all
	assert.equal(drop_after(9), false);
	await new Promise((r) => setTimeout(r, 0));
});

test("the ✕ on a past copy of a record that is also playing leaves it playing (C12)", async () => {
	// **the row's place, not the record's id** (§4.5): the old id-addressed
	// drop found the first copy, so the ✕ on the past row posted a `stop` and
	// restarted the very record that was on.
	posted.length = 0;
	attached$.set(null);
	stop();
	begin(album);
	play_next(venus);
	play_next(venus);
	// the album plays through onto the *second* Venus
	played_out();
	played_out();
	played_out();
	played_out();
	assert.equal(at().index, 4, "standing on the second copy");
	assert.equal(track_of(at()).title, "Venus");
	const was = state().id;
	// let the facts the album's own endings posted land before the count
	await new Promise((r) => setTimeout(r, 0));
	const facts = posted.length;

	// the ✕ on the past copy (row 0): that row goes, and nothing else moves
	assert.equal(drop_after(0), true);
	assert.equal(at().index, 3, "the place comes down with the row behind it");
	assert.equal(track_of(at()).title, "Venus", "the playing copy is still on");
	assert.equal(state().id, was, "the element was handed nothing new");
	assert.equal(state().playing, true, "…and never paused");
	assert.deepEqual(at().after.map((one) => one.title), ["Venus"], "one copy left");
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(posted.length, facts, "no stop fact for a drop that did not touch the sound");
});
