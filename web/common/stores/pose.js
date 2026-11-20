/**
 * **The device's pose** — `hand` or `screen` (`docs/vidni.md` §1).
 *
 * The pose is a **device fact**: it describes this box's hardware, replicates to
 * nobody, and is not the family's business. It has two halves and each has one
 * owner:
 *
 *   the word      the member's — `auto | screen | hand`, stored in the app's
 *                 `device.json` beside `device.key`, written by the account
 *                 page's row (`@stores/bridge::device_word`);
 *   the hardware  Kotlin's, read once per boot (`Vidni.kt`), and turned into
 *                 the answer by Rust's one pure `resolve` — the page decides
 *                 nothing, it draws `pose` and obeys.
 *
 * **A browser has no hardware answer**, and a browser is never a screen: its
 * user-agent string cannot say whether a touchscreen is in the room. So the
 * word is the whole story there, in `localStorage`, exactly as
 * `@stores/background` keeps its wish — and for the same one reason: the pixel
 * lane runs the bundle in chromium, not the app, so the word is what a shot
 * sets. The app answers the file; a browser, only itself. The table itself is
 * Rust's, tested in `core::vidni`, and is not spelled a second time here.
 */
import { get, writable } from "svelte/store";
import { app_info, device_word, in_app } from "./bridge";

/** This device's word, in a browser's own store. */
export const KEY = "talebox:pose";
export const WORDS = ["auto", "screen", "hand"];

/** The device's store — or `null` where even the read throws. */
const device = () => {
	try {
		return globalThis.localStorage;
	} catch {
		return null;
	}
};

/** The word this browser was last told to be; `auto` when it never said. */
export function held(store = device()) {
	try {
		const v = store?.getItem(KEY);
		return WORDS.includes(v) ? v : "auto";
	} catch {
		return "auto";
	}
}

/** Keep the browser's word. A store that refuses is said, never swallowed. */
export function keep(word, store = device()) {
	const next = WORDS.includes(word) ? word : "auto";
	try {
		store?.setItem(KEY, next);
	} catch (e) {
		console.warn("talebox: couldn't save the pose word:", e);
	}
	return next;
}

/**
 * **What a browser's word means**: `screen` is a screen — the lane's spelling,
 * with the hardware half left to the unit test — and anything else is a hand.
 * Not `resolve` again: that table is Rust's, and a second copy here could only
 * drift from the one that ships.
 */
export const browser_pose = (word) => (word === "screen" ? "screen" : "hand");

/** The word in force, the pose drawn, and whether a hand could drive it. */
export const word$ = writable(held());
export const pose$ = writable(browser_pose(held()));
export const touch$ = writable(false);

/** Apply an app answer (or a browser's word) to the three stores. */
function settle(word, pose, touch) {
	word$.set(WORDS.includes(word) ? word : "auto");
	pose$.set(pose === "screen" ? "screen" : "hand");
	touch$.set(!!touch);
}

/**
 * **Read the pose at boot, before the shell draws.** In the app this is one
 * `shell_state` ask — `resolve`'s answer and the hardware that produced it; in
 * a browser it is the word already in `localStorage`. Resolves the pose it
 * settled on.
 */
export async function boot() {
	if (!in_app) {
		const word = held();
		settle(word, browser_pose(word), false);
	} else {
		const info = await app_info();
		settle(info?.word ?? "auto", info?.pose ?? "hand", info?.touch);
	}
	const { get } = await import("svelte/store");
	return get(pose$);
}

/**
 * The settings row's one tap: keep the member's word and apply the answer. In
 * the app that answer comes back from `device_word` (`resolve` read again with
 * this boot's hardware); in a browser it is this device's own spelling.
 */
export async function turn(word) {
	const next = WORDS.includes(word) ? word : "auto";
	if (!in_app) {
		keep(next);
		settle(next, browser_pose(next), false);
		return next;
	}
	const answer = await device_word(next);
	settle(answer?.word ?? next, answer?.pose ?? "hand", answer?.touch);
	return next;
}
