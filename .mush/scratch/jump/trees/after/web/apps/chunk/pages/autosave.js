/**
 * What the editor does with what you typed when a save comes back rejected.
 *
 * One rule: the text in the box is yours, and only the server may say it
 * can't stay. A rejection the *socket* made up — the reply timer ran out, the
 * connection was let go — is not the server saying anything; the words stay
 * put and the save goes again when it can. A `type: Err` reply *is* the
 * server saying no (stale base, no access, not found), and then its text is
 * the note's truth again — but what you typed is handed back as a copy before
 * it leaves the box, promise 6's spirit: no machine destroys your words.
 *
 * Pure, so the rule is testable without a DOM — same shape as `@utils/honesty`.
 */

/**
 * The sentences the socket itself produces when it gives up waiting on a
 * reply (`@stores/socket`: the reply timer, `detach()`). The server never
 * spoke. `autosave.test.js` keeps this list equal to the store's own.
 */
export const TRANSIENT = ["Request timed out", "Connection released"]

/**
 * Did the server say no, or did it just not get to say?
 * @param {string|null|undefined} reason what the rejection carried
 */
export const is_transient = (reason) => !reason || TRANSIENT.includes(reason)

/**
 * @param {string|null|undefined} reason what the rejection carried
 * @param {{typed: string, saved: string}} _ the box's text, and the last the server acked
 * @returns {{value: string, resend: boolean, copy?: string}}
 *   `value` what the box holds now; `resend` go again when the socket allows;
 *   `copy` words to hand back before they leave the box, when any would
 */
export const after_rejection = (reason, { typed, saved }) =>
	is_transient(reason)
		? { value: typed, resend: true }
		: { value: saved, resend: false, copy: typed && typed !== saved ? typed : undefined }
