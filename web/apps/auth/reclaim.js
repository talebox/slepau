/**
 * The hand-over that follows a refusal (docs/auth_roles.md, Decision 5).
 *
 * A departed name is identity, not inventory: data is keyed by name
 * everywhere, so whoever gets `bob` next inherits the old bob's chunks,
 * media and vreji lines. `POST /auth/users` therefore refuses a departed
 * name for everyone, and `POST /auth/users/{name}/reclaim` hands it over —
 * super only, deliberate, with the password the next holder starts with.
 *
 * The box keeps no list of the departed for the page to read; the refusal
 * *is* how an admin learns a name is one. So the control lives where the
 * sentence lands — the New user dialog's rejection — and this module decides
 * who gets the button after it. The sentence is `assert_name_free`'s
 * (slepau/auth/src/db/new.rs), mirrored here by its one distinctive phrase,
 * not parsed: a refusal is `"<status> <body>"` (`fetchE`) and the body is
 * the sentence itself.
 */

/** The phrase only the departed-name refusal carries — `reclaim.test.js`
 * reads new.rs to make sure the box still says it. */
export const DEPARTED = /belonged to somebody who left/

/** Is this refusal the box saying "somebody who left held this name"? */
export const is_departed = (e) => DEPARTED.test(String(e))

/**
 * Whether the person reading the refusal gets the hand-over after it. Only
 * a super may reclaim, so everyone else keeps the sentence — which already
 * tells them who to ask.
 */
export const offer_reclaim = (e, am_super) => !!am_super && is_departed(e)
