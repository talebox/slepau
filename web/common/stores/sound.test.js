/**
 * **The sound's cell** (`@stores/sound`): one element, one item, one sound.
 *
 * No browser: a stand-in `document.createElement("video")` with the few things
 * the store touches (events, `play`/`pause`, `currentTime`, `duration`), so the
 * state machine that every view reads can be exercised headlessly. The store's
 * element is created once and cached, so the flow is one sequential test.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { get } from "svelte/store";
import { VIDEO_POSTER_Q, VIDEO_STAGE_Q } from "../utils/media.js";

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
		/** every URL the store pointed the element at, in order (`src` writes) */
		this.srcs = [];
		this._src = "";
		this.preload = "";
		this.className = "";
		this.classList = { add() {} };
		this.parentNode = null;
		this.playsInline = false;
	}
	get src() {
		return this._src;
	}
	/** A write here is the element being re-pointed — the thing the store must
	 *  not do to a record it already holds. */
	set src(v) {
		this._src = String(v);
		this.srcs.push(this._src);
	}
	setAttribute(k, v) {
		this.attrs[k] = String(v);
	}
	removeAttribute(k) {
		delete this.attrs[k];
		// a body with no source is gone: nothing of it can be played again
		if (k === "src") {
			this._src = "";
			this.currentTime = 0;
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
/** A stand-in for anything that is not the video: the store's roost is a plain
 *  element holding the one video while no view has it (`sound.js`'s `roost`). */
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
	// The gate reads `hidden` and listens for the event (`sound.js::gate`):
	// the wish is read, never latched, so a stand-in document must be able to
	// be hidden and to announce it — and to stay silent, which is what
	// Android's WebView does.
	hidden: false,
	listeners: {},
	addEventListener(type, fn) {
		(this.listeners[type] ??= []).push(fn);
	},
	emit(type) {
		for (const fn of this.listeners[type] ?? []) fn();
	},
};

/**
 * **The shell, as a sound wants it** (`@stores/bridge`): every word the page
 * says to the phone's media notification, and the transport keys the card
 * sends back. Installed before the store is imported because the store
 * registers its listener when its one element is born — and a browser, which
 * is this suite's other half, has no shell at all (the cell at the end takes
 * it away and proves nothing is said).
 */
const said = [];
let pressed = null;
const shell = {
	version: 1,
	now_playing: (state) => said.push(state),
	now_playing_clear: () => said.push({ clear: true }),
	on_media: (cb) => {
		pressed = cb;
		return () => {
			pressed = null;
		};
	},
};
globalThis.__talebox__ = shell;

const { sound, measured, play, reload, resume, toggle, pause, seek, stop, retire, adopt, release, toggle_mute, measure, route_sound, route_card, card_refresh, EMPTY } =
	await import("./sound.js");

const state = () => get(sound);

test("one element, one item: play() replaces, and the state follows the element", async () => {
	assert.equal(state().src, "", "nothing playing at import");
	assert.equal(state().kind, "");

	await play({ src: "/kurji/a?audio", kind: "audio", title: "first", href: "/app/tavla?c=x" });
	assert.equal(state().src, "/kurji/a?audio", "the item is the one held");
	assert.equal(state().title, "first");
	assert.equal(state().href, "/app/tavla?c=x");
	assert.equal(state().playing, true, "the element's own play event set it");
	assert.equal(fake.src, "/kurji/a?audio", "the element carries the body");
	assert.equal(fake.attrs.playsinline, "", "and the phone must keep it inline");

	// The element's clock is the state's clock.
	fake.currentTime = 3.5;
	fake.emit("timeupdate");
	assert.equal(state().position, 3.5);
	fake.duration = 10;
	fake.emit("loadedmetadata");
	assert.equal(state().duration, 10, "a measured length is kept for the strip");
	assert.equal(get(measured)["a"], 10, "the length is remembered by record, not by URL");

	// One sound at a time is structural: the next play replaces the body.
	await play({ src: "/kurji/b?audio", kind: "audio", title: "second" });
	assert.equal(state().src, "/kurji/b?audio");
	assert.equal(fake.src, "/kurji/b?audio");
	assert.equal(state().position, 0, "a new body starts at zero");
	assert.equal(state().duration, 0, "its length is not the old one's");
});

test("toggle, pause, seek: the transport's whole vocabulary", async () => {
	fake.duration = 20;
	fake.currentTime = 5;
	fake.emit("loadedmetadata");
	pause();
	assert.equal(state().playing, false);
	toggle();
	await Promise.resolve();
	await Promise.resolve();
	assert.equal(state().playing, true, "toggle resumes the current item");

	seek(15);
	assert.equal(fake.currentTime, 15);
	seek(999);
	assert.equal(fake.currentTime, 20, "clamped to the length");
	seek(-5, false);
	assert.equal(fake.currentTime, 15, "a step is from the head");
});

test("adopt and release move the one element, and never pause it", async () => {
	const box = { children: [], appendChild(node) { this.children.push(node); node.parentNode = this; }, removeChild(node) { this.children = this.children.filter((n) => n !== node); node.parentNode = null; } };
	assert.equal(state().playing, true);
	adopt(box);
	assert.equal(fake.parentNode, box, "the view's box holds the picture");
	assert.equal(state().playing, true, "adoption is not a pause");
	release(box);
	// **Not `null`**: an element out of the document is a *paused* element
	// (HTML pauses a media element removed from its document), and a view's
	// unmount is exactly that event — the chat switch that used to silence a
	// voice note mid-sentence (`sound.js::roost`).
	assert.notEqual(fake.parentNode, null, "release never leaves the element in the void");
	assert.equal(fake.parentNode.attrs["data-sound-roost"], "", "it goes back to the roost");
	assert.equal(fake.parentNode.parentNode, body, "and the roost is in the document");
	assert.equal(state().playing, true);
});

test("stop() pauses and forgets; the next play starts clean", async () => {
	stop();
	assert.equal(fake.paused, true);
	assert.deepEqual(state(), EMPTY, "the item is gone");
	await play({ src: "/kurji/c?audio", title: "third" });
	assert.equal(state().src, "/kurji/c?audio");
	assert.equal(state().playing, true);
	assert.equal(state().error, null);
});

test("mute is not a trap: a new thing plays out loud", async () => {
	await play({ src: "/kurji/d?video", kind: "video", title: "clip" });
	toggle_mute();
	assert.equal(fake.muted, true, "the one element is muted");
	assert.equal(state().muted, true, "and the state says so");

	// The trap: only kurji's video chrome draws a mute, so the next voice note
	// in a strip went on silently with nothing on screen able to undo it.
	await play({ src: "/kurji/e?audio", kind: "audio", title: "note" });
	assert.equal(fake.muted, false, "a new item is a new listen");
	assert.equal(state().muted, false, "the state follows the element");
	assert.equal(state().volume, fake.volume, "and the volume shown is the one heard");

	// A slider dragged to zero is the same bug from the other side: the new
	// item is not left playing into silence.
	fake.volume = 0;
	toggle_mute();
	await play({ src: "/kurji/f?audio", title: "next" });
	assert.equal(fake.muted, false);
	assert.equal(fake.volume > 0, true, "a new listen is not a silent one");
	assert.equal(fake.volume, state().volume);

	// The transport honours a mute; it does not decide one.
	pause();
	fake.muted = true;
	toggle();
	assert.equal(fake.muted, true, "resuming the held item stays muted");
});

// §4.3 of `.tmp/media-viewer-audit.md`: a decode or an HTTP failure was
// reported as an *autoplay* refusal ("the browser would not start it"), which
// is a lie about the body — and a retry then offered the element a src it had
// already given up on, so the second answer was the same lie again.
test("a body that would not load says so in its own words, and a retry re-asks it", async () => {
	fake.error = { code: 4, message: "no supported source was found" };
	fake.play = () => Promise.reject(new Error("NotSupportedError"));
	await play({ src: "/kurji/gone?audio", kind: "audio", title: "gone" });
	assert.equal(state().error?.code, "media", "the element's own refusal, never `autoplay`");
	assert.match(state().error.message, /no supported source/, "…in the element's own words");
	assert.doesNotMatch(state().error.message, /would not start playback/);

	// Asking again is `load()`: re-assigning the same src is not a re-ask
	// browsers agree on, and an errored element has already given up on it.
	let loaded = 0;
	const was_load = fake.load;
	fake.load = () => {
		loaded++;
	};
	fake.play = () => {
		fake.error = null;
		fake.paused = false;
		fake.emit("play");
		return Promise.resolve();
	};
	reload();
	assert.equal(loaded, 1, "the one element was asked again, not just the chrome around it");
	assert.equal(state().error, null, "and the refusal went with the ask that produced it");
	await resume();
	assert.equal(state().playing, true, "the same item, fetched again, plays");
	fake.load = was_load;
});

// ── a body that will not decode stops the palm's clock ─────────────────
// The owner's report: a FLAC whose record carried the wrong mime — the UI said
// the sound had stopped, and **the scrubber's position went on moving**. The
// element had said `play` and then `error`, and no `pause` ever came: the
// refusal published the error and left `playing` true, so every drawing clock
// that counts while the word says playing (`@utils/ink::ink_at`, through
// `@comps/Waveform`'s frames and `@comps/Serration::position_at`) counted a
// sound that was not there. A body that would not load is not a sound at all
// (`card.js::own_card` draws no card for it); the palm's clock is frozen where
// the last `timeupdate` left it.
test("an element error stops the palm's clock at the last second it heard", async () => {
	stop();
	fake.error = null;
	await play({ src: "/kurji/kurji/flac?type=audio/mpeg", kind: "audio", title: "flac" });
	fake.duration = 200;
	fake.emit("loadedmetadata");
	fake.currentTime = 12.4;
	fake.emit("timeupdate");
	assert.equal(state().playing, true);

	// the element gives up on the bytes: an `error`, and no `pause` of its own
	fake.error = { code: 4, message: "no supported source was found" };
	fake.emit("error");

	assert.equal(state().error?.code, "media", "the refusal is the element's own");
	assert.equal(state().playing, false, "a body that would not load is no longer a playing sound");
	assert.equal(state().waiting, false, "…nor one waiting on bytes");
	assert.equal(state().position, 12.4, "the clock freezes at the last second a tick carried");
	fake.error = null;
});

// ── a pause is the store's word, not only the element's event ──────────
// `@stores/queue::halt` (`queue.js:388`) is a `pause()` — an album put down, a
// list stopped — and `pause()` used to be only `el.pause()`. An element that
// has stopped itself (a decode failure leaves it paused, and the browser owes
// the store no second `pause` event) fires nothing, so the state kept saying
// `playing: true` with nothing playing and the scrubber kept counting
// (`@utils/ink`). The press means *stopped*: the one writer says so, and the
// element's own event, when it comes, confirms the position.
test("a pause publishes the word even when the element has already stopped itself", async () => {
	stop();
	fake.error = null;
	await play({ src: "/kurji/kurji/quiet?audio", kind: "audio", title: "quiet" });
	fake.duration = 90;
	fake.emit("loadedmetadata");
	fake.currentTime = 21;
	fake.emit("timeupdate");
	assert.equal(state().playing, true);

	// the element stopped on its own and told nobody: the queue's stop is this call
	fake.paused = true;
	pause();
	assert.equal(state().playing, false, "the palm's clock stops with the press");
	assert.equal(state().position, 21, "…at the second the last tick left");
});

// ── the identity is the record, not the URL ───────────────────────────
// The owner's report: a sound started in a conversation, opened in that
// record's own viewer, drew a paused stage at `0:00` — because every view asked
// `$sound.src === src`, and one record has several spellings (a note's
// rendition, the viewer's own query, the bare route). A press there re-pointed
// the one element (restart from zero) and replaced the store's `src`, so
// walking back made the conversation's strip look dead while the sound played.

test("one record, several spellings: the id is read off every URL the product emits", async () => {
	const spellings = [
		["/kurji/kurji/abc", "abc"],
		["/kurji/kurji/abc?max=1000x", "abc"],
		["/kurji/kurji/abc?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k", "abc"],
		["https://box.example/kurji/kurji/abc?type=audio/mpeg", "abc"],
		["/kurji/abc", "abc"],
	];
	for (const [src, id] of spellings) {
		stop();
		await play({ src, kind: "audio", title: id });
		assert.equal(state().id, id, `${src} names one record`);
		assert.equal(state().src, src, "…and the bytes are the ones this caller asked for");
	}

	// A body nothing can name is still an item — by its src, and with no id.
	stop();
	await play({ src: "blob:https://box/1234", title: "still uploading" });
	assert.equal(state().id, "", "a blob names no record");
	assert.equal(state().src, "blob:https://box/1234");
});

test("the same record again: one element, the clock kept, no src written", async () => {
	stop();
	fake.srcs.length = 0;
	await play({ src: "/kurji/kurji/abc", kind: "audio", title: "note" });
	assert.deepEqual(fake.srcs, ["/kurji/kurji/abc"], "the first load points the element once");
	fake.duration = 12;
	fake.emit("loadedmetadata");
	fake.currentTime = 7.5;
	fake.emit("timeupdate");
	assert.equal(state().position, 7.5);

	// The viewer asks the same record by another spelling: the note's rendition
	// is kept, the clock is not thrown away, and nothing is re-pointed.
	await play({
		src: "/kurji/kurji/abc?type=audio/mpeg&max=1000x",
		kind: "audio",
		title: "viewer name",
		href: "/app/kurji?m=abc",
	});
	assert.deepEqual(fake.srcs, ["/kurji/kurji/abc"], "the element was not re-pointed");
	assert.equal(fake.src, "/kurji/kurji/abc", "…it still holds the spelling that started it");
	assert.equal(fake.currentTime, 7.5, "the element's clock survived — no restart from zero");
	assert.equal(state().position, 7.5, "…and the state reads the element");
	assert.equal(state().duration, 12, "with the length it already knew");
	assert.equal(state().src, "/kurji/kurji/abc", "the bytes are the ones loaded");
	assert.equal(state().id, "abc", "the record is the identity of the item");
	assert.equal(state().title, "viewer name", "only the presentation is refreshed");
	assert.equal(state().href, "/app/kurji?m=abc");
	assert.equal(state().kind, "audio", "and the loaded body's own kind, which the chrome draws");
	assert.equal(state().playing, true, "it went on playing");
});

test("a different record is a new item: the element is re-pointed, from zero", async () => {
	fake.srcs.length = 0;
	await play({ src: "/kurji/kurji/zzz?type=audio/mpeg", kind: "audio", title: "next" });
	assert.deepEqual(fake.srcs, ["/kurji/kurji/zzz?type=audio/mpeg"], "the one element follows the record");
	assert.equal(state().src, "/kurji/kurji/zzz?type=audio/mpeg");
	assert.equal(state().id, "zzz");
	assert.equal(state().position, 0, "a new record starts at zero");
	assert.equal(state().duration, 0, "and is not the old record's length");
});

// **A finished track must really end** — the owner, over a real network: *"when
// the network latency lags, the current song upon finishing keeps playing from
// start until the next song (basically wrapping at start from <1sec)"*. Naming
// a new `src` on a media element leaves the old body playable until the new
// resource's first data arrives, and a `play()` on an ended body restarts it
// from `0:00` (HTML's own rule) — so the *old* bytes were heard while the next
// were on the wire. The element is emptied before the next source is named.
test("a body being replaced is let go before the next one is named", async () => {
	stop();
	await play({ src: "/kurji/kurji/old?audio", kind: "audio", title: "old" });
	fake.duration = 40;
	fake.emit("loadedmetadata");
	fake.currentTime = 40;
	fake.emit("timeupdate");
	fake.emit("ended");
	assert.equal(state().ended, true, "the store heard the body play out");

	// the next body's bytes are slow: the element is asked to play only after the
	// old source has been dropped, so nothing of the finished track is left to
	// restart at its zero
	const order = [];
	const was_load = fake.load;
	const was_play = fake.play;
	fake.load = () => order.push(`load:${fake.src}`);
	fake.play = () => {
		order.push(`play:${fake.src}`);
		fake.paused = false;
		fake.emit("play");
		return Promise.resolve();
	};
	try {
		await play({ src: "/kurji/kurji/new?audio", kind: "audio", title: "new" });
		assert.deepEqual(
			order,
			["load:", "play:/kurji/kurji/new?audio"],
			"the old body is dropped before the new one is named and asked to play",
		);
	} finally {
		fake.load = was_load;
		fake.play = was_play;
	}
});

test("a measured length belongs to the record, so another spelling asks nothing", async () => {
	stop();
	assert.equal(get(measured)["abc"], 12, "the note's spelling measured it");
	const before = fake.srcs.length;
	await measure("/kurji/kurji/abc?type=audio/mpeg&max=1000x");
	assert.equal(fake.srcs.length, before, "a record already measured is not loaded again");
});

// ── a picture's cover ─────────────────────────────────────────────────
// The owner's report (2026-11-02): *videos showing up without a cover at all
// everywhere they can be played*. A video's `poster` is the one picture it has
// before its first frame, and every caller hands a **key** — the facts door's
// answer, a ladder rung — or nothing at all. A bare key on the element is a
// relative path (`type=image/webp&max=500_2&ss=1` under whatever route the page
// is on), so the cover never loads: the join is `@utils/media::poster_at`'s,
// and the element only ever wears the URL it answers.
test("a video's element wears the composed poster, whatever the caller had", async () => {
	stop();
	// a caller that has only an id: the ladder's own key, joined to the record
	await play({ src: "/kurji/kurji/abc?type=video/mp4", kind: "video", title: "clip" });
	assert.equal(fake.poster, `/kurji/kurji/abc?${VIDEO_POSTER_Q}`, "an absolute record URL");

	// a facts answer: the door's key, joined — never the key itself
	await play({ src: "/kurji/kurji/zzz", kind: "video", poster: VIDEO_POSTER_Q });
	assert.equal(fake.poster, `/kurji/kurji/zzz?${VIDEO_POSTER_Q}`);

	// a caller that already holds a URL (the twins' markup, the stage's rung)
	await play({
		src: "/kurji/kurji/yyy",
		kind: "video",
		poster: `/kurji/kurji/yyy?${VIDEO_STAGE_Q}`,
	});
	assert.equal(fake.poster, `/kurji/kurji/yyy?${VIDEO_STAGE_Q}`, "a whole URL is kept");

	// an audio has no picture to wear one: its image is `artwork`, the OS's
	await play({ src: "/kurji/kurji/xxx", kind: "audio", title: "note" });
	assert.equal(fake.poster, "", "a sound is not given a cover");
});

// ── the device's word about a hidden page ──────────────────────────────
// `@stores/sound` is one element for the whole session and a crossing never
// pauses it. A *hidden page* is a different question — a tab switched away
// from, an app in the background — and it is the device's (`@stores/background`,
// ON unless this browser says no). The default must change nobody's session;
// the OFF must pause, keep the place and the held item, and never resume by
// itself. The hide is simulated (`document.hidden`) on both roads, because
// that is the one thing a headless test cannot do for real.
test("a hidden page pauses only where the device said no, keeps its place, and never resumes itself", async () => {
	const { background$, turn } = await import("./background.js");
	assert.equal(get(background$), true, "ON unless this device said otherwise");

	stop();
	await play({ src: "/kurji/kurji/keep", kind: "audio", title: "note" });
	fake.duration = 60;
	fake.emit("loadedmetadata");
	fake.currentTime = 12;
	fake.emit("timeupdate");

	// Hidden with the wish ON: the sound is the point, so it goes on. Both roads
	// are tried — the event, and the re-read on the element's own tick.
	globalThis.document.hidden = true;
	globalThis.document.emit("visibilitychange");
	fake.currentTime = 13;
	fake.emit("timeupdate");
	assert.equal(fake.paused, false, "the default keeps playing");
	assert.equal(state().playing, true);

	assert.equal(turn(false), false, "the device says no");
	assert.equal(get(background$), false, "…and the element reads the live store");
	// **No `visibilitychange` here**: Android's WebView drops it, so the hide is
	// read off the element's own `timeupdate` — the same answer, one tick later.
	fake.currentTime = 14;
	fake.emit("timeupdate");
	assert.equal(fake.paused, true, "the wish is read, never latched from the event");
	assert.equal(state().position, 14, "the pause keeps the place, so one tap resumes");
	assert.equal(state().src, "/kurji/kurji/keep", "the item is still held — the pill is that record");
	assert.equal(state().duration, 60, "and its length is still known");

	// Back in front: no auto-resume. A pause in a room is the person's.
	globalThis.document.hidden = false;
	globalThis.document.emit("visibilitychange");
	fake.emit("timeupdate");
	assert.equal(fake.paused, true, "coming back does not restart the sound");
	assert.equal(state().playing, false);
	await resume();
	assert.equal(fake.paused, false, "one tap does");
	assert.equal(fake.currentTime, 14, "…from where it stopped");

	// A video stage is the same element, so the same rule governs it.
	globalThis.document.hidden = true;
	await play({ src: "/kurji/kurji/clip?type=video/mp4", kind: "video", title: "clip" });
	assert.equal(fake.paused, false, "a play is a person's act, and it starts");
	fake.currentTime = 3;
	fake.emit("timeupdate");
	assert.equal(fake.paused, true, "but a hidden page with the wish off stops the picture too");
	assert.equal(state().position, 3);

	// Leave the device as it was found: ON is the default the rest of the
	// suite (and the next test file) must see.
	globalThis.document.hidden = false;
	turn(true);
	assert.equal(get(background$), true);
});

// ── the body's own origin ──────────────────────────────────────────────
// **The element's spelling and the item's identity are two different
// things.** Inside the app the core serves node paths on a loopback HTTP
// origin (`__talebox__.media_origin`), and that is where a body has to be
// fetched from: the webview's scheme door buffers a whole file, caps a range
// at 4 MiB and answers no `content-length`, which is why an `<audio>` could
// not be scrubbed. So `@utils/origin::media_url` goes on at the element (and
// on the cover, and on the OS's artwork) — while the store keeps the door path
// it was handed, because that is the record's identity (`record_id`,
// `load_src`, the retry).
const LOOP = "http://127.0.0.1:51234/m/0123456789abcdef0123456789abcdef";

test("with an origin up, the element asks over it while the item keeps its door path", async () => {
	globalThis.__talebox__ = { media_origin: LOOP };
	try {
		stop();
		fake.srcs.length = 0;
		await play({ src: "/kurji/kurji/abc?type=audio/mpeg", kind: "audio", title: "note" });
		assert.equal(fake.src, `${LOOP}/kurji/kurji/abc?type=audio/mpeg`, "the body rides the origin");
		assert.equal(state().src, "/kurji/kurji/abc?type=audio/mpeg", "…and the item is still the path");
		assert.equal(state().id, "abc", "which is what makes it a record");

		// A retry asks the same body again, and the origin is not a node path
		// of its own (idempotent), so nothing doubles.
		fake.srcs.length = 0;
		reload();
		assert.deepEqual(fake.srcs, [], "a reload re-asks in place, it does not re-point");
		assert.equal(fake.src, `${LOOP}/kurji/kurji/abc?type=audio/mpeg`, "the ask is unchanged");

		// A video's cover is fetched by the element too
		await play({ src: "/kurji/kurji/zzz?type=video/mp4", kind: "video", title: "clip" });
		assert.equal(fake.poster, `${LOOP}/kurji/kurji/zzz?${VIDEO_POSTER_Q}`, "the cover rides it too");

		// …and a measured length is a range read like any other
		stop();
		fake.srcs.length = 0;
		await measure("/kurji/kurji/unmeasured?type=audio/mpeg&max=1000x");
		assert.deepEqual(
			fake.srcs,
			[`${LOOP}/kurji/kurji/unmeasured?type=audio/mpeg&max=1000x`],
			"metadata is asked over the origin as well"
		);
	} finally {
		stop();
		globalThis.__talebox__ = shell;
	}
	fake.srcs.length = 0;
});

test("the OS's artwork is a body fetched on its own clock, so it rides the origin too", async () => {
	// `navigator.mediaSession` is the lock screen's control surface. It is
	// stubbed here because the artwork is the one URL this store hands to a
	// fetcher that is not our element (and the file's cells run without a DOM).
	const seen = [];
	Object.defineProperty(globalThis, "navigator", {
		value: { mediaSession: { set metadata(v) { seen.push(v); } } },
		configurable: true,
	});
	globalThis.MediaMetadata = class MediaMetadata {
		constructor(init) {
			Object.assign(this, init);
		}
	};
	globalThis.__talebox__ = { media_origin: LOOP };
	try {
		stop();
		seen.length = 0;
		await play({
			src: "/kurji/kurji/abc?type=audio/mpeg",
			kind: "audio",
			title: "note",
			artwork: `/kurji/kurji/abc?type=image/webp&max=500_2`,
		});
		const last = seen[seen.length - 1];
		assert.deepEqual(
			last.artwork,
			[{ src: `${LOOP}/kurji/kurji/abc?type=image/webp&max=500_2` }],
			"the cover the OS fetches is the one the element would"
		);
	} finally {
		stop();
		globalThis.__talebox__ = shell;
		delete globalThis.MediaMetadata;
		delete globalThis.navigator;
	}
});

test("a caller with only a record gets the record's own picture, and one with a picture keeps it", async () => {
	// **The album queue hands `play()` a record and nothing else** (`queue.js:68`):
	// no poster, no artwork. The card was drawing that absence — an Android shade
	// with no cover (the owner: *"android notification is also missing cover
	// image?"*) — so the ladder's own rung is composed where the id is, the rule
	// the video's `poster` follows in the same object. The `ss=1` in an audio's key
	// is the planner's to strip (`plan::gate`), which is what makes it the same
	// pre-warmed `500_2` every tile asks.
	globalThis.__talebox__ = { ...shell, media_origin: "http://127.0.0.1:41009/m/s3cret" };
	try {
		stop();
		said.length = 0;
		await play({
			id: "song",
			src: "/kurji/kurji/song",
			kind: "audio",
			title: "Breakwater",
			artist: "Mira Vane",
			album: "Night Ferry",
		});
		assert.equal(
			said.at(-1).artwork,
			"http://127.0.0.1:41009/m/s3cret/kurji/kurji/song?type=image/webp&max=500_2&ss=1",
			"the record's own rung, over the shell's credential-free origin"
		);

		// A caller that has a picture of its own (`Media.svelte`'s poster) is not
		// overruled: the card wears what the element was handed.
		said.length = 0;
		await play({
			id: "shade",
			src: "/kurji/kurji/shade",
			kind: "audio",
			title: "Shade",
			artwork: "/kurji/kurji/shade?type=image/webp&max=1000_2",
		});
		assert.equal(
			said.at(-1).artwork,
			"http://127.0.0.1:41009/m/s3cret/kurji/kurji/shade?type=image/webp&max=1000_2",
			"the caller's own picture is the one the card wears"
		);
	} finally {
		stop();
		globalThis.__talebox__ = shell;
	}
});

// ── the phone's own surface ──────────────────────────────────────────
// A browser's `navigator.mediaSession` *is* the media notification. The app's
// Android WebView has no such surface at all, so the same words go to the
// shell's card (`NowPlaying.kt`) — and the card's own keys come back onto the
// very same handler table `session_wire()` builds. One table, two consumers.
test("a sound is said to the phone, and the phone's keys press the same transport", async () => {
	stop();
	said.length = 0;
	// This cell is the app on a phone *with* a media origin, which is what makes
	// the face a URL the card can fetch with no cookie.
	globalThis.__talebox__ = { ...shell, media_origin: "http://127.0.0.1:41009/m/s3cret" };
	// a new body has no length until its metadata arrives
	fake.duration = NaN;
	await play({
		src: "/kurji/kurji/abc?type=audio/mpeg",
		kind: "audio",
		title: "note",
		artist: "anna",
		album: "room",
		artwork: "/kurji/kurji/abc?type=image/webp&max=500_2",
	});
	let heard = said.at(-1);
	assert.equal(heard.key, "abc", "the record is the card's identity");
	assert.equal(heard.title, "note");
	assert.equal(heard.artist, "anna");
	assert.equal(heard.album, "room");
	assert.equal(heard.playing, true, "the element is the one that knows");
	assert.equal(heard.duration, 0, "no length yet");
	assert.equal(
		heard.artwork,
		"http://127.0.0.1:41009/m/s3cret/kurji/kurji/abc?type=image/webp&max=500_2",
		"the shell's own origin is what makes a node path fetchable"
	);

	// A length is the card's scrubber, and it is said the moment it is known —
	// a sound paused before its first second would otherwise have none.
	fake.duration = 30;
	fake.emit("loadedmetadata");
	assert.equal(said.at(-1).duration, 30);
	assert.equal(state().duration, 30);

	// A pause is said, and so is the place it stopped
	fake.currentTime = 12;
	pause();
	heard = said.at(-1);
	assert.equal(heard.playing, false);
	assert.equal(heard.position, 12);

	// **The position tick is `session_position`'s own** — one throttle for both
	// surfaces, never a second timer. A clock of the cell's own, so the second
	// does not have to pass.
	const real_now = Date.now;
	let clock = real_now();
	Date.now = () => clock;
	fake.emit("timeupdate");
	const before = said.length;
	clock += 400;
	fake.emit("timeupdate");
	assert.equal(said.length, before, "inside the second, nothing is said twice");
	clock += 1200;
	fake.currentTime = 14;
	fake.emit("timeupdate");
	assert.equal(said.at(-1).position, 14, "once a second, where the sound is");
	Date.now = real_now;

	// ── the card's keys, pressed on the page's own table ──
	assert.equal(typeof pressed, "function", "the store listens for them");
	pressed({ action: "play" });
	await Promise.resolve();
	await Promise.resolve();
	assert.equal(state().playing, true, "the card's play is the page's play");

	pressed({ action: "seekforward" });
	assert.equal(fake.currentTime, 24, "forward is ten seconds, from where it is");
	pressed({ action: "seekbackward" });
	assert.equal(fake.currentTime, 14, "back is the same ten");
	pressed({ action: "seekto", position: 3 });
	assert.equal(fake.currentTime, 3, "a scrub lands where it was put");
	pressed({ action: "pause" });
	assert.equal(state().playing, false);
	pressed({ action: "nonsense" });
	assert.equal(state().playing, false, "a word the table does not know is nothing");

	// Played to its end is over: the card comes down with the sound
	said.length = 0;
	fake.emit("ended");
	assert.deepEqual(said.at(-1), { clear: true });

	// …and so does a stop
	said.length = 0;
	await play({ src: "/kurji/kurji/zzz?audio", kind: "audio", title: "next" });
	assert.equal(said.at(-1).key, "zzz", "a new record is a new card");
	stop();
	assert.deepEqual(said.at(-1), { clear: true }, "nothing held, nothing drawn");

	// **In a browser none of this exists.** The same calls must say nothing at
	// all — not a warning, not a throw, not a call.
	delete globalThis.__talebox__;
	said.length = 0;
	await play({ src: "/kurji/kurji/abc?audio", kind: "audio", title: "in a browser" });
	fake.duration = 30;
	fake.emit("loadedmetadata");
	fake.currentTime = 5;
	fake.emit("timeupdate");
	seek(6);
	pause();
	stop();
	assert.deepEqual(said, [], "a browser has no shell to tell");
	// Leave the file as it was found (the fake is module state, like the element)
	globalThis.__talebox__ = shell;
});

// ── an interrupted ask is not a refusal ────────────────────────────────
// The owner's report: tap a record while its body is still buffering, tap
// another one (or pause) inside that window — and the *new* record wore "the
// browser would not start it", with the clock replaced by `unavailable`, while
// it was playing perfectly well. Re-pointing the element rejects the previous
// `play()` with `AbortError` and leaves `e.error` null, so `refuse_play` took
// the *autoplay* branch and wrote that refusal onto the newer item.
test("a play() another ask interrupted is not the browser refusing the new one", async () => {
	stop();
	fake.error = null;
	const was_play = fake.play;
	/** every in-flight `play()`, resolved or rejected by the cell by hand */
	const pending = [];
	fake.play = () => {
		fake.paused = false;
		fake.emit("play");
		return new Promise((resolve, reject) => pending.push({ resolve, reject }));
	};
	const aborted = (what) => Object.assign(new Error(`The play() request was interrupted by ${what}`), { name: "AbortError" });
	try {
		const first = play({ src: "/kurji/kurji/slow?audio", kind: "audio", title: "A" });
		const second = play({ src: "/kurji/kurji/mine?audio", kind: "audio", title: "B" });
		assert.equal(pending.length, 2, "both asks are in flight");
		assert.equal(state().id, "mine", "the newer item is the one held");

		// the second ask starts; the first is rejected by the re-point
		pending[1].resolve();
		await second;
		pending[0].reject(aborted("a new load request"));
		await first;
		assert.equal(state().error, null, "an interruption is no refusal at all");
		assert.equal(state().playing, true, "the record that is playing says it is");
		assert.equal(state().id, "mine", "…and it is still the one held");

		// **…even when the ask is the same generation**: a retry re-asks in place
		// (`reload`), which aborts the call it interrupted without another `play`
		const third = play({ src: "/kurji/kurji/mine?type=audio/mpeg", kind: "audio", title: "B" });
		reload();
		assert.equal(pending.length, 3);
		pending[2].reject(aborted("a call to load()"));
		await third;
		assert.equal(state().error, null, "a `load()` interrupting a play is no refusal either");
	} finally {
		fake.play = was_play;
		fake.error = null;
	}
});

// ── a retirement belongs to the sound, not to the page ─────────────────
// Home is an island (`@stores/islands`), so a crossing destroys it — and a
// `setTimeout` it armed outlived it: a voice note heard out on home's strip,
// rilti opened within six seconds, another record pressed, and six seconds
// after the note ended `sound_stop()` took the *new* sound away mid-track.
test("a retirement is the sound's timer: a later play cancels it, nothing else does", async () => {
	stop();
	await play({ src: "/kurji/kurji/note?audio", kind: "audio", title: "note" });
	fake.duration = 2;
	fake.emit("loadedmetadata");
	fake.currentTime = 2;
	fake.emit("timeupdate");
	fake.emit("ended");
	assert.equal(state().ended, true, "the note played out");

	// home armed the retirement and is gone; the next island starts a record
	retire(20);
	await play({ src: "/kurji/kurji/later?audio", kind: "audio", title: "later" });
	await new Promise((r) => setTimeout(r, 60));
	assert.equal(state().src, "/kurji/kurji/later?audio", "the newer sound was not retired by a timer it never asked for");
	assert.equal(state().id, "later");
	assert.equal(fake.paused, false, "…and it is still playing");

	// armed and left alone, it does let the item go — that is the rule
	retire(10);
	await new Promise((r) => setTimeout(r, 50));
	assert.equal(state().src, "", "a finished item retires itself");
	assert.deepEqual(state(), EMPTY);
});

// ── "played out" is the element's word, never a clock at the length ────
// `queue.js::finished` used to infer it from `position >= duration - 0.25`,
// which cannot tell a body that ran out from one that was *put* at its end:
// pausing a track and pressing `End` on its wave (or the strip's right edge)
// started the next track by itself, with a `done` fact for a track nobody
// heard out.
test("`ended` is set by the element's own ending, and a seek clears it", async () => {
	stop();
	await play({ src: "/kurji/kurji/chime?audio", kind: "audio", title: "chime" });
	fake.duration = 8;
	fake.emit("loadedmetadata");
	assert.equal(state().ended, false, "a fresh play has not played out");

	pause();
	seek(8);
	assert.equal(state().playing, false);
	assert.equal(state().position, 8, "put at the end, where `End` on the wave puts it");
	assert.equal(state().ended, false, "…which is not an ending");

	fake.currentTime = 8;
	fake.emit("timeupdate");
	fake.emit("ended");
	assert.equal(state().ended, true, "the element's own ending is");
	assert.equal(state().position, 8);

	await resume();
	assert.equal(state().ended, false, "asking again is not an ending");
	seek(3);
	assert.equal(state().ended, false, "…and neither is a seek");
});

/**
 * **A hand's play while a screen is attached is the screen's** (§7.2): the seam
 * `@stores/screens` installs answers "taken", so the palm's own element is never
 * pointed at the record — one sound, in the body a person asked for. A page with
 * no screen attached answers `false` and plays it here, which is the same door.
 */
test("a play the screens store takes never reaches the palm's element", async () => {
	assert.equal(typeof route_sound, "function", "the store offers the seam");
	const held = state();
	const rides = [];
	const was = route_sound((item) => {
		rides.push(item);
		return true;
	});
	await play({ src: "/kurji/attached?audio", id: "attached_rec", kind: "sound", title: "upstairs" });
	assert.deepEqual(
		rides.map((i) => [i.id, i.kind, i.title]),
		[["attached_rec", "sound", "upstairs"]],
		"the record, its kind and its name rode to the screen",
	);
	assert.equal(state(), held, "nothing about the palm's sound moved");
	assert.equal(fake.src, held.src, "and the element was not pointed at it");
	route_sound(() => false);
	await play({ src: "/kurji/local?audio", id: "local_rec", kind: "audio", title: "here" });
	assert.equal(state().id, "local_rec", "no screen attached: the palm plays it");
	assert.equal(fake.src, "/kurji/local?audio", "and the element carries it");
	route_sound(was);
});

// ── the card is the room's, not one element's ─────────────────────────
// The owner's bug: attaching a screen left the phone's lock screen naming the
// hand's own paused song while the screen played another — and its ▶ started a
// *second* body in the palm. `shell.js::route_card` hands this store the bar's
// fold (`@stores/bar::bar$`) and its four presses (`bar_acts`); the card is
// theirs while a screen holds something, and the element's only while it does
// not (`@stores/card::card_of`).

/** the bar `bar$` builds while an attached screen plays `Sour Candy` */
const playing_screen = () => ({
	remote: true,
	pose: "bar",
	blank: false,
	transport: true,
	device: "tabula",
	name: "Kitchen",
	id: "sour",
	title: "Sour Candy",
	artist: "Lady Gaga",
	cover: "/kurji/kurji/sour?max=500_2",
	playing: true,
	position: 47,
	duration: 158,
	session: "album:mira-night-ferry",
	index: 1,
	of: 6,
	present: null,
	film: false,
});

/** the four presses `@stores/screens` installs, recorded instead of cast */
const recording_acts = (calls) => ({
	toggle: () => calls.push("toggle"),
	seek: (seconds) => calls.push(["seek", seconds]),
	prev: () => calls.push("prev"),
	skip: () => calls.push("skip"),
});

test("with a screen attached the card is the screen's, and its keys cast instead of playing here", async () => {
	stop();
	// the ride to a screen is off: this cell wants a palm that really plays (the
	// test above leaves the taking seam installed)
	route_sound(() => false);
	said.length = 0;
	globalThis.__talebox__ = { ...shell };
	// the palm still holds a *playing* body under the attach (a note's strip can
	// start one without asking the stage): the stale element the old card read
	globalThis.__talebox__ = { ...shell, media_origin: "http://127.0.0.1:41009/m/s3cret" };
	await play({ src: "/kurji/kurji/old?audio", kind: "audio", title: "the older song" });
	assert.equal(fake.paused, false, "the palm really is playing");
	const calls = [];
	const bar = playing_screen();
	route_card(() => ({ bar, acts: recording_acts(calls) }));

	let card = said.at(-1);
	assert.equal(card.key, "sour", "the screen's record is the card, never the palm's");
	assert.equal(card.title, "Sour Candy");
	assert.equal(card.playing, true, "the screen is playing, whatever the palm's element says");
	assert.equal(card.position, 47);
	assert.equal(card.duration, 158);
	assert.equal(card.can_prev, true, "a session's ⏮ is a press");
	assert.equal(card.can_next, true, "…and so is its ⏭");
	assert.equal(
		card.artwork,
		"http://127.0.0.1:41009/m/s3cret/kurji/kurji/sour?max=500_2",
		"the picture the phone fetches is the sleeve, over the shell's credential-free origin",
	);

	// **a headset's pause casts the cue at the screen** — it does not pause the
	// palm's element, which is a second body the room cannot see
	pressed({ action: "pause" });
	assert.deepEqual(calls, ["toggle"]);
	assert.equal(fake.paused, false, "the palm's element was never touched");
	assert.equal(said.at(-1).playing, false, "…and the card is the press's, at once");

	// **a play while the room already plays is not a toggle**: the key names a
	// state, it does not flip one (`want`)
	bar.playing = true;
	card_refresh();
	const before = calls.length;
	pressed({ action: "play" });
	assert.equal(calls.length, before, "nothing to do: the room is already playing");

	// once the echo says paused, play is the same toggle
	bar.playing = false;
	card_refresh();
	pressed({ action: "play" });
	assert.equal(calls.at(-1), "toggle");

	// **the OS has four arrow words and the bar one pair** — prev/next and a
	// headset's ±10 s are the bar's own arrows (a session steps an item; a film
	// steps its own seconds)
	calls.length = 0;
	pressed({ action: "nexttrack" });
	pressed({ action: "seekforward" });
	pressed({ action: "previoustrack" });
	pressed({ action: "seekbackward" });
	assert.deepEqual(calls, ["skip", "skip", "prev", "prev"], "the four words are two presses");

	// a seek from the card anchors at the pressed second, and the echo will
	// confirm (or correct) it; the palm's element never moves
	const palm_at = fake.currentTime;
	pressed({ action: "seekto", position: 30 });
	assert.deepEqual(calls.at(-1), ["seek", 30]);
	assert.equal(said.at(-1).position, 30, "the pressed second is the card's at once");
	assert.equal(fake.currentTime, palm_at, "the palm's element never moved");

	// **a still over a stopped bed has no transport, so no key acts** — the card
	// says what is up and draws no dead arrow
	const still = { ...bar, transport: false, playing: false, position: 0, duration: 0, present: { record: "pic", kind: "raster" }, cover: "" };
	route_card(() => ({ bar: still, acts: recording_acts(calls) }));
	card = said.at(-1);
	assert.equal(card.title, "a picture on the screen");
	assert.equal(card.playing, false);
	assert.equal(card.position, 0);
	assert.equal(card.can_prev, false, "a still's ⏮ is not drawn");
	assert.equal(card.can_next, false);
	calls.length = 0;
	pressed({ action: "play" });
	pressed({ action: "nexttrack" });
	pressed({ action: "seekto", position: 5 });
	assert.deepEqual(calls, [], "nothing to press, nothing pressed");

	// **detached again: the element is the truth and the card is its own** — the
	// local verbs come back, and the ⏮ is the record's start (a palm has no next)
	route_card(() => null);
	card = said.at(-1);
	assert.equal(card.title, "the older song");
	assert.equal(card.playing, true);
	assert.equal(card.can_prev, true);
	assert.equal(card.can_next, false, "a lone sound has no next");
	pressed({ action: "nexttrack" });
	assert.equal(fake.paused, false, "…so a stray next asks for nothing");
	pressed({ action: "previoustrack" });
	assert.equal(fake.currentTime, 0, "the card's ⏮ on the palm's own sound is its start");

	stop();
	globalThis.__talebox__ = shell;
});

test("the room's clock anchors on change — a beat of the echo is not a publish", async () => {
	stop();
	said.length = 0;
	globalThis.__talebox__ = { ...shell };
	const calls = [];
	let bar = { ...playing_screen(), position: 10, duration: 100 };
	const real_now = Date.now;
	let clock = real_now();
	Date.now = () => clock;
	try {
		// the room's card is anchored at the second the fold says, now
		route_card(() => ({ bar, acts: recording_acts(calls) }));
		const born = said.at(-1);
		assert.equal(born.position, 10);
		const count = said.length;

		// a beat later the echo says 10.4 — inside the hysteresis (~1 s): the OS
		// is already counting, so nothing is said and the shade's clock does not
		// jump back once a second
		clock += 1000;
		bar = { ...bar, position: 10.4 };
		card_refresh();
		assert.equal(said.length, count, "a beat of the echo is not a publish");
		assert.equal(said.at(-1), born, "the same card stands");

		// …and a second the echo really disagrees with (a seek it owns) is said
		clock += 1000;
		bar = { ...bar, position: 14 };
		card_refresh();
		assert.equal(said.at(-1).position, 14, "a real disagreement re-anchors the card");

		// a paused room does not drift: five seconds later, same second, no word
		bar = { ...bar, playing: false, position: 14 };
		clock += 1000;
		card_refresh();
		const stopped = said.length;
		clock += 5000;
		card_refresh();
		assert.equal(said.length, stopped, "a paused clock is anchored at speed 0");
	} finally {
		Date.now = real_now;
	}
	route_card(() => null);
	stop();
	globalThis.__talebox__ = shell;
});

test("the hand's own sound under a screen holding nothing is the card that gets drawn", async () => {
	stop();
	route_sound(() => false);
	said.length = 0;
	globalThis.__talebox__ = { ...shell };
	await play({ src: "/kurji/kurji/here?audio", kind: "audio", title: "here", artist: "anna" });
	pause();
	// a screen went quiet under the hand (`pose: quiet`): the room names nothing,
	// and the palm's held body is the only sound there is — a card about silence
	// would be worse, and a card about the *screen* would be a lie
	route_card(() => ({ bar: { remote: false, pose: "quiet", blank: true, transport: false }, acts: recording_acts([]) }));
	const card = said.at(-1);
	assert.equal(card.key, "here");
	assert.equal(card.title, "here");
	assert.equal(card.playing, false);
	assert.equal(card.can_prev, true, "the palm's own verbs, not the quiet screen's");
	assert.equal(card.can_next, false);
	route_card(() => null);
	stop();
	globalThis.__talebox__ = shell;
});

test("a card wearing a record's id is said again once the facts door names it", async () => {
	stop();
	said.length = 0;
	globalThis.__talebox__ = { ...shell };
	// **the door itself, stubbed** (`@stores/facts`): a film's echo names the
	// record and not its words (§7.3), so the card wears the id until the ask
	// lands — the same rung, and the same cache, the bar's own pill uses
	const asked = [];
	const real_fetch = globalThis.fetch;
	globalThis.fetch = async (url) => {
		asked.push(String(url));
		return {
			ok: true,
			status: 200,
			json: async () => ({ name: "Aurora borealis", kind: "video", mime: "video/mp4" }),
		};
	};
	try {
		const bar = {
			...playing_screen(),
			id: "aurora272",
			title: "",
			present: { record: "aurora272", kind: "video" },
			film: true,
			session: "",
			index: 0,
			of: 0,
		};
		route_card(() => ({ bar, acts: recording_acts([]) }));
		assert.equal(said.at(-1).title, "aurora272", "the id, until the door speaks");
		assert.deepEqual(asked, ["/kurji/kurji/aurora272/facts"], "one ask, for the record the card is about");
		// the answer is a promise chain away (facts_of → ask → the payload)
		await new Promise((done) => setTimeout(done, 0));
		assert.equal(said.at(-1).title, "Aurora borealis", "the record's own name — and the card said again");
		// **one ask per record**: the next echo re-says the same card, and the
		// door's answer is the page's memory (`@stores/facts`'s `cache`)
		const count = said.length;
		card_refresh();
		assert.equal(asked.length, 1, "the door is asked once");
		assert.equal(said.at(-1).title, "Aurora borealis");
		assert.equal(said.length, count, "…and the same card is not news");
	} finally {
		globalThis.fetch = real_fetch;
		route_card(() => null);
		stop();
		globalThis.__talebox__ = shell;
	}
});

// ── the card's arrows on this hand's own sound ─────────────────────────
// The owner's phone: *in the Android notification's media controls, neither prev
// nor next does anything* — and in rilti's own player the same two arrows
// worked. The card was the palm's own (no screen attached), so the OS
// word landed on `arrow`'s hand branch, which knew only the element: `nexttrack`
// returned without pressing anything ("a palm has no next") and `previoustrack`
// was the record's `0:00`. The bar for that same state presses `@stores/queue`'s
// own two verbs (`Bar.svelte::go` → `step`), so the notification was a second
// answer to one state. `@stores/queue` installs the palm's pair here
// (`sound.js::route_own`, the seam that keeps this file out of a cycle).

test("a palm playing a queue's track: the card's arrows are the queue's own", async () => {
	stop();
	said.length = 0;
	globalThis.__talebox__ = { ...shell };
	// `@stores/queue` is imported here, not at the top: the cells above are a
	// palm with no queue, and the queue's subscription would move their sound.
	const { begin, stop: queue_stop } = await import("./queue.js");
	try {
		begin({
			kind: "album",
			key: "ana/card",
			title: "Card",
			artist: "Ana",
			tracks: [
				{ id: "card_one", title: "One", artist: "Ana" },
				{ id: "card_two", title: "Two", artist: "Ana" },
			],
		});
		assert.equal(state().id, "card_one", "the palm's element holds the queue's first track");
		const card = said.at(-1);
		assert.equal(card.key, "card_one", "and the card is the palm's own");

		pressed({ action: "nexttrack" });
		assert.equal(state().id, "card_two", "the card's ⏭ is the queue's next item, never a dead press");

		pressed({ action: "previoustrack" });
		assert.equal(state().id, "card_one", "…and its ⏮ is the item before");
		assert.equal(state().position, 0, "the new item starts at its own zero");
		assert.equal(card.can_next, true, "a queue's track has a next item, so the card draws ⏭");
		assert.equal(card.can_prev, true);
	} finally {
		queue_stop();
		stop();
		globalThis.__talebox__ = shell;
	}
});
