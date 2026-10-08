/**
 * **Where a typeout lands: which field, and at what caret.**
 *
 * `Edit.svelte`'s emoji picker and media insert both type through
 * `FieldEditor`, and the writer may be in the title or the body. The rule
 * they share: **the emoji follows the caret; an embed does not.**
 *
 * - **The emoji** is words wherever the writer is, at *their* caret, by the
 *   raw door's own rule (`pages/editor.js`'s `splice_selection`). The title
 *   is an `<input>`, whose `selectionStart`/`selectionEnd` are the body's own
 *   pair. Two defaults, both honest:
 *
 *   - A control nobody has focused reports its caret at 0, so a write into a
 *     field the writer has not been in lands at the **end** of its text —
 *     where reading stopped, not where it begins (`FieldEditor`'s old
 *     `body_focused` rule, generalised to whichever field is the target).
 *   - A write that has not begun anywhere begins at the top of the note:
 *     with neither field touched, the target is the **title**.
 *
 * - **An embed** does not follow the caret. `(image/<id>)`, `(video/<id>)`
 *   and `/kurji/<id>` are body syntax, so `embed` pins the field to the
 *   **body** whatever has focus — a note's *name* must never capture an
 *   embed. The caret rule is the body's own, the same two defaults above
 *   read for the body: its caret when the writer has been in it, or left a
 *   selection there, and the end of its text otherwise. That is also the
 *   pair `FieldEditor.body_selection` hands the media door, so what it asked
 *   about is what the write replaces.
 *
 * One rule with one added constraint, not two rules: `embed` changes *which*
 * field, never *where* in it. A second export would carry the same caret
 * arithmetic for the body alone and drift from this one.
 *
 * Pure, so `field_editor.test.js` pins it without a DOM.
 *
 * @param {{title?: string, body?: string, focused?: "title"|"body",
 *   caret?: {title?: [number, number], body?: [number, number]},
 *   embed?: boolean}} _
 *   the text of both fields, the field last focused (`undefined` for
 *   neither), each control's own selection pair, and whether these words are
 *   body syntax (an embed) that must not land in the title.
 * @returns {{field: "title"|"body", caret: [number, number]}}
 */
export const typeout_target = ({
	title = "",
	body = "",
	focused,
	caret,
	embed = false,
} = {}) => {
	const field = embed || focused === "body" ? "body" : "title";
	const [s0, s1] = caret?.[field] ?? [0, 0];
	if (focused === field || s1 > s0) return { field, caret: [s0, s1] };
	const text = String((field === "body" ? body : title) ?? "");
	return { field, caret: [text.length, text.length] };
};
