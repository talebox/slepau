/**
 * **The screens this hand admitted** (`docs/vidni.md` §7.9, §7.13) — the
 * roster the family page draws beside the invite link.
 *
 * **Why the page keeps it.** Admission is the box's: `POST /auth/pair/{code}/approve`
 * binds the screen's key to the approving member and `/auth/user/device/forget`
 * takes it away, both self-scoped to the token asking. What no door answers is
 * *which* screens this member admitted — the box holds the keys (and
 * `devices.json` names their owners), but its only member-visible list is the
 * sessions, which carry a `User-Agent` and not a device. So the page keeps the
 * three facts the brief asks a roster to say — the name the screen suggested,
 * its key's **short form** (the proquint a cue is addressed to, and the name
 * *Forget this screen* resolves), and when it was admitted — at the seam it
 * learns them: the approval's own reply. It is a page-session record in a
 * store, written when an approval lands, and a reload keeps it; a hand that
 * paired a screen on another device does not see it here, which is the price of
 * the box not having a door for it. Said, not hidden.
 *
 * The row is what the box can act on: `device` is the proquint
 * (`device_name`, the same spelling the screen's `talebox:device` and the
 * cue's address use), which is exactly what forget resolves to the key.
 */
import { device_name } from "../talebox/pair.js"

/** Where the roster is kept — beside the pose's word and the kept key. */
export const STORAGE = "talebox:screens"

/** More rows than any household's wall of screens, and bounded like a store
 *  (`@stores/screens`' own habit): a page that keeps growing is a leak. */
export const ROSTER_MAX = 32

const where = () => {
	try {
		return globalThis.localStorage
	} catch {
		return null
	}
}

/** **The screens this hand admitted**, newest first. A store that refuses
 *  answers `[]` — a roster is a receipt, never a page that cannot stand. */
export function roster_of(store = where()) {
	try {
		const raw = store?.getItem(STORAGE)
		const rows = raw ? JSON.parse(raw) : []
		if (!Array.isArray(rows)) return []
		return rows
			.filter((row) => row && typeof row === "object" && row.device)
			.map((row) => ({
				device: String(row.device),
				name: String(row.name || row.device),
				at: Number(row.at) || 0,
			}))
	} catch {
		return []
	}
}

const keep = (rows, store = where()) => {
	try {
		store?.setItem(STORAGE, JSON.stringify(rows))
	} catch (e) {
		console.warn("talebox: couldn't keep the screens roster:", e)
	}
	return rows
}

/**
 * **One admission** — the name the screen suggested, when, and the short form
 * of the key it was bound to. The same key admitted twice is one row (a second
 * code for the same screen is a re-pair, not a second screen).
 */
export function admit({ pub = "", name = "", at = Date.now() } = {}, store = where()) {
	const device = device_name(pub)
	if (!device) return roster_of(store)
	const row = {
		device,
		name: String(name || device),
		at: Number(at) || Date.now(),
	}
	const rows = [row, ...roster_of(store).filter((r) => r.device !== device)]
	return keep(rows.slice(0, ROSTER_MAX), store)
}

/** **One forget** — the box's answer is the truth; this is the roster following
 *  it, so a forgotten screen stops being drawn. */
export function forget(device, store = where()) {
	const wanted = String(device || "")
	if (!wanted) return roster_of(store)
	return keep(roster_of(store).filter((r) => r.device !== wanted), store)
}
