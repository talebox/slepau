/**
 * The picker's recents: which emoji *this device* picked, most recent first.
 *
 * Device state, never household state — it rides `localStorage`, not the
 * socket — so the rule lives here bare (`emoji_recent.test.js`) and the
 * component only paints the answer. The store is a parameter rather than a
 * global so a sandboxed frame, where touching `localStorage` throws, degrades
 * to "no recents" instead of taking the picker down with it.
 */

/** Where the list is kept. One key, one island — the picker is every island's. */
export const KEY = "emoji:recent";

/** How many a person's recent row holds. A row is a glance, not a history. */
export const KEEP = 24;

/** What a stored value means: a JSON array of strings, or none. Garbage — a
 *  truncated write, a neighbour's key — reads as empty, never as a throw. */
export function read(raw) {
	try {
		const list = raw ? JSON.parse(raw) : [];
		return Array.isArray(list) ? list.filter((e) => typeof e === "string") : [];
	} catch {
		return [];
	}
}

/** The list after a pick: `emoji` first, once, and no longer than `keep`. */
export function push(list, emoji, keep = KEEP) {
	return [emoji, ...list.filter((e) => e !== emoji)].slice(0, keep);
}

/** The device's list, or none where there is no store. */
export function load(store = globalThis.localStorage) {
	try {
		return read(store?.getItem(KEY));
	} catch {
		return [];
	}
}

/** Remember a pick and answer the new list. A store that refuses the write
 *  (full, or closed) still answers the pick — recents are a convenience. */
export function remember(emoji, store = globalThis.localStorage) {
	const next = push(load(store), emoji);
	try {
		store?.setItem(KEY, JSON.stringify(next));
	} catch {
		/* nothing to keep it in */
	}
	return next;
}
