/**
 * **The sentence the field editor shows when the box refuses a save.**
 *
 * `pages/fields.js`'s `rejection_of` sorts a rejection into three: `"resend"`
 * is the socket giving up (the words stay and the save goes again, silently),
 * `"reread"` is a base-naming refusal (one re-read), and `"refuse"` is the
 * server's own sentence standing. The last one is what a writer must see. On
 * a phone the editor *is* the screen, and the island's notification stack is a
 * card behind its plate (`@comps/Notifications.svelte`) — so the refusal
 * stands in the editor itself, beside the words it is about, with the one
 * thing that must never be in doubt: they are still here.
 *
 * The toast says the same words (the field editor's `refuse()`), because the
 * raw door's refusal has only the stack to speak in; the banner is what a
 * phone's writer can read.
 *
 * Pure, so `field_editor.test.js` pins it without a DOM.
 *
 * @param {string|null|undefined} reason the server's own sentence
 */
export const refusal_sentence = (reason) => {
	const why = String(reason ?? "").trim() || "the box said no";
	return `Not saved — ${why}. Your words are still here.`;
};
