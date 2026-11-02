/**
 * **Background sound** — whether *this device* keeps the family's one media
 * element playing while the page is hidden.
 *
 * `@stores/sound` owns one detached `<video>` for the whole session and its
 * contract is that a crossing never stops it. A **hidden page** is a different
 * thing from a crossing: a browser tab switched away from, a phone's app put
 * in the background. There the sound is the device's business — a person in a
 * room may well want it to stop — so the wish is kept here, **on this device
 * and never on the account**: a browser or a phone is what holds the tab, and
 * the same person's other phone keeps its own word (the same reason the chat
 * alerts' wish is device-local, `@stores/alerts`).
 *
 * **ON unless this device said otherwise.** Today's behaviour (nothing pauses
 * on the way out) is the default, so nobody's session changes until they turn
 * the switch off — and an absent, refused, or junk-holding store is a device
 * that never said, which is the honest ON.
 *
 * The switch is a row on the account page (`apps/auth/Account.svelte`, beside
 * Chat alerts — the Settings the identity card reaches from every island). The
 * gate that reads this wish is `@stores/sound`'s: when the wish is OFF and
 * `document.hidden` is true while the element is playing, the element pauses,
 * keeping its position and the held item; nothing resumes it on the way back.
 *
 * Pure: the store is handed in, so `background.test.js` holds every rule
 * without a browser.
 */
import { writable } from "svelte/store";

/** The device's wish, beside the alert wish (`@stores/alerts`) and one JSON
 *  shape: `{on}`. */
export const KEY = "tavla:background";

/** The device's store — or `null` where even the *read* throws (a sandboxed
 *  page). Resolved through a call so the default arguments cannot throw out of
 *  `held` (`@stores/sound`'s gate runs on the element's own tick). */
const device = () => {
	try {
		return globalThis.localStorage;
	} catch {
		return null;
	}
};

/** The device's held wish: `{on}`, and nothing else. A store that is absent,
 *  refused, or holding junk is a device that never said — and never said is
 *  **on**, because that is what the sound has always done. */
export function held(store = device()) {
	try {
		const v = JSON.parse(store?.getItem(KEY));
		if (v && typeof v === "object" && typeof v.on === "boolean") return { on: v.on };
	} catch {}
	return { on: true };
}

/** Keep the wish. A store that refuses it is said, never swallowed (the
 *  cache's own rule, `lib/storage.js::save_cache`). */
export function keep(on, store = device()) {
	try {
		store?.setItem(KEY, JSON.stringify({ on: !!on }));
	} catch (e) {
		console.warn("tavla: couldn't save the background-sound wish:", e);
	}
}

/** What the page reads and the account page's switch draws — live, so a flip
 *  reaches the element in this session and no reload is asked for. */
export const background$ = writable(held().on);

/** The switch's one tap: keep the wish and tell every reader at once. Answers
 *  what the switch says now. */
export function turn(on, store = device()) {
	const next = !!on;
	keep(next, store);
	background$.set(next);
	return next;
}
