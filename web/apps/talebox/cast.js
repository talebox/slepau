/**
 * **The hand's cast door** (`docs/vidni.md` §7.12, §7.13) — the two facts a
 * page's own press and the shell's card must agree on, and neither of them is a
 * wire field:
 *
 * - **the ask** — `{record, kind, title, session, at}`, the one record a page's
 *   own button binds and hands to the shell. The page knows *what* it is; the
 *   shell knows *where* it goes (the screen this hand used last, or the picker
 *   when there is none), so the press publishes and the card decides. This is
 *   why the ask is a store of its own: kurji, chunk and the talebox shell all
 *   name it, and `@stores/screens` would drag chunk's socket into every island
 *   that does.
 * - **the card** — `true` while the cast card is up. The sound slot
 *   (`@comps/SoundPill`'s `open`) and a page press with no screen both open it;
 *   the card's own ✕, Escape and a pick put it away.
 *
 * Page-session, like the nomination and the queue (§7.2): nothing here
 * replicates, a reload loses it, and a reloaded hand presses again. The verb a
 * press becomes is never decided here — it is `stage.js::cast_of`'s, read by
 * the page for its sentence and by the card for its cue.
 */
import { writable } from "svelte/store"

/** **What a page's own press bound**, waiting for the shell to send it —
 *  `{record, kind, title, session, at}` or `null`. */
export const ask$ = writable(null)

/** **Is the cast card up?** — the machine's corner, under the identity card. */
export const card$ = writable(false)

/**
 * **A page's own press.** A record with no id and no session asks for nothing:
 * a page that *is* a record always has one, and an empty ask would open the
 * card on a question nobody asked.
 */
export function ask_cast({ record = "", kind = "", title = "", session = null } = {}) {
	if (!record && !session) return null
	const ask = {
		record: String(record),
		kind: String(kind ?? ""),
		title: String(title ?? ""),
		session: session ?? null,
		at: Date.now(),
	}
	ask$.set(ask)
	return ask
}

/** Put the card up — the sound slot's press, and the answer to an ask with no
 *  screen to send it to. */
export const open_card = () => card$.set(true)

/** Put it away, and spend a nomination the person did not use (§7.12). */
export const close_card = () => card$.set(false)

/** The sound slot's one press: the card it opened is the card it puts away —
 *  one door, not a door and a second control doing the same thing. */
export const toggle_card = () => card$.update((up) => !up)
