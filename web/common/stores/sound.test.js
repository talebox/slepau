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
globalThis.document = { createElement: () => fake };

const { sound, measured, play, toggle, pause, seek, stop, adopt, release, EMPTY } =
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
	assert.equal(get(measured)["/kurji/a?audio"], 10);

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
	assert.equal(fake.parentNode, null, "and release only lets go");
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
