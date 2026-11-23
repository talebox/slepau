/**
 * **What a hand is looking at** (`docs/vidni.md` §7.12) — the surface's own
 * claim about the record it is showing, and the one door the corner act reads.
 *
 * The owner, 2026-11-26: *"Couldn't the corner icon itself once u hit present
 * just 'know' what the user is looking at and present it instead of scattering
 * buttos in every screen to present their item?"* So a surface that **is** a
 * record publishes it while it is mounted — the note page its note, kurji's
 * viewer its picture, kurji's open album a **reel**, a note body's own strip the
 * record it plays — and the corner act presents that instead of every screen
 * growing a button.
 *
 * **Why a store of its own, beside `nomination$`.** It must be readable from
 * kurji, chunk and the talebox shell alike, and `@stores/screens` drags chunk's
 * socket (and the pose, the queue, the bar) into every island that names it. A
 * subject claim is one local fact, page-session like the nomination, and a
 * surface that leaves withdraws only its own claim — so the surface under it is
 * the subject again. `stage.js::subject_of` is the pure resolution (the newest
 * claim with a record wins); this file is only where the claims are kept.
 *
 * Nothing here replicates: it is never a wire field, and a reload loses it. A
 * reloaded hand opens the surface again, and the corner act knows it again.
 */
import { get, writable } from "svelte/store"
import { subject_of } from "../../apps/talebox/stage.js"

/** The claims, one per mounted surface, keyed by the owner the surface names. */
const claims = new Map()

/** **What the corner act would present right now** — the resolved subject
 *  (`{record, kind, title, session, at}`), or `null`. */
export const subject$ = writable(null)

/**
 * Publish this surface's subject. `owner` is a name only that surface uses (so
 * two mounted surfaces never overwrite each other's claim), and the claim is
 * `{record, kind, title}` or `{session}` — an album is a **reel**, not a record.
 * A claim with neither a record nor a session withdraws the owner's claim.
 */
export function publish_subject(owner, claim = {}) {
	if (!owner) return null
	const record = String(claim.record ?? "")
	const session = claim.session ?? null
	if (!record && !session) {
		drop_subject(owner)
		return null
	}
	claims.set(String(owner), {
		record,
		kind: String(claim.kind ?? ""),
		title: String(claim.title ?? ""),
		session,
		at: Date.now(),
	})
	subject$.set(subject_of(claims.values()))
	return get(subject$)
}

/** Withdraw one surface's claim — a surface leaving, or one that no longer has
 *  a single subject (an album's shelf, a chat with none). Only its own. */
export function drop_subject(owner) {
	if (!owner) return
	if (!claims.delete(String(owner))) return
	subject$.set(subject_of(claims.values()))
}
