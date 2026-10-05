/**
 * **Chat alerts** (`docs/tavla.md` §6): the one deliberate ask for the tab's
 * voice, and the one device-local word that keeps the answer.
 *
 * `lib/tab.js` speaks where the browser allows it and nobody is looking. This
 * is the other half — *whether the person ever asked for that voice*. The
 * browser owns the permission itself (`Notification.permission`, one answer
 * per origin), so nothing here keeps a second copy of it: a denial is read off
 * the browser and said, never pretended away. What is kept here is only the
 * **wish** — a person may want the voice where the browser was never asked, or
 * the quiet where it was granted — and it is device-local for the same reason
 * the bubble budget is (`docs/tavla.md` §5): it is about *this* browser, never
 * the person or the box.
 *
 * The switch that turns it on is the account page's
 * (`apps/auth/Account.svelte` — the Settings the identity card reaches from
 * every island): a browser preference belongs on the device's own row, and the
 * permission is per origin, which the shell serves every island from. The ask
 * waits for that hand's tap, so it is never on load.
 *
 * Pure: the `Notification` API and the store are handed in, so `alerts.test.js`
 * holds every rule without a browser.
 */

/** The device's wish, beside the cache (`lib/storage.js`) and one JSON shape. */
export const KEY = "tavla:alerts"

/** The browser's three answers, as `Notification.permission` spells them. */
export const GRANTED = "granted"
export const DENIED = "denied"
export const DEFAULT = "default"

/** What the switch says: the two states, and the two the browser decides. */
export const ON = "on"
export const OFF = "off"
export const UNSUPPORTED = "unsupported"

/** The device's store — or `null` where even the *read* throws (a sandboxed
 *  page). Resolved through a call so the default arguments below cannot throw
 *  out of `speaks` (`lib/tab.js::show` runs inside a derived store). */
const device = () => {
	try {
		return globalThis.localStorage
	} catch {
		return null
	}
}

/** What the browser allows — `granted`, `denied`, `default` — or `null` where
 *  this browser has no `Notification` at all (an old webview, no page to ask). */
export function allowed(Note) {
	if (!Note) return null
	const said = Note.permission
	return said === GRANTED || said === DENIED ? said : DEFAULT
}

/** The device's held wish: `{on, asked}`, and nothing else. A store that is
 *  absent, refused, or holding junk is a device that never said — the honest
 *  empty (`lib/storage.js::load_cache`'s own stance). */
export function held(store = device()) {
	try {
		const v = JSON.parse(store?.getItem(KEY))
		if (v && typeof v === "object") return { on: !!v.on, asked: !!v.asked }
	} catch {}
	return { on: false, asked: false }
}

/** Keep the wish. A store that refuses it is said, never swallowed (the
 *  cache's own rule, `lib/storage.js::save_cache`). */
export function keep(wish, store = device()) {
	try {
		store?.setItem(KEY, JSON.stringify(wish))
	} catch (e) {
		console.warn("tavla: couldn't save the alert wish:", e)
	}
}

/** What the switch reads: **off** until the browser is granted *and* the
 *  person asked, **denied** where the browser said no (said, never pretended),
 *  and **unsupported** where there is no voice to offer. */
export function shown(Note = globalThis.Notification, store = device()) {
	const allow = allowed(Note)
	if (allow === null) return UNSUPPORTED
	if (allow === DENIED) return DENIED
	if (allow === GRANTED) return held(store).on ? ON : OFF
	return OFF
}

/** **May the tab's voice speak?** The person asked *and* the browser said yes —
 *  the one question `lib/tab.js::show` puts to this file. */
export function speaks(Note = globalThis.Notification, store = device()) {
	return allowed(Note) === GRANTED && held(store).on
}

/** Turn it on: ask the browser the first time, and remember the wish. Answers
 *  what the switch says now. **Never asks twice** — a browser that has already
 *  answered, or that was asked once and said nothing, is read, not pestered. */
export async function turn_on(Note = globalThis.Notification, store = device()) {
	const allow = allowed(Note)
	if (allow === null) return UNSUPPORTED
	if (allow === DENIED) return DENIED
	const wish = held(store)
	if (allow === DEFAULT && !wish.asked && typeof Note.requestPermission === "function") {
		keep({ ...wish, asked: true }, store)
		try {
			await Note.requestPermission()
		} catch {
			// A refused ask (no gesture, a policy) is no answer at all: the
			// switch stays where the browser put it, which is still `default`.
		}
	}
	if (allowed(Note) === GRANTED) keep({ ...held(store), on: true }, store)
	return shown(Note, store)
}

/** Turn it off: the wish goes; the browser's permission stays (no browser
 *  offers to take it back). */
export function turn_off(store = device()) {
	keep({ ...held(store), on: false }, store)
	return OFF
}
