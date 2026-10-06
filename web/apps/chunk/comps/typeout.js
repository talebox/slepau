/**
 * **Where a typeout lands: which field, and at what caret.**
 *
 * `Edit.svelte`'s emoji picker and media insert both type through
 * `FieldEditor.typeout`, and the writer may be in the title or the body: the
 * words belong where they are, at *their* caret, by the raw door's own rule
 * (`pages/editor.js`'s `splice_selection`). The title is an `<input>`, whose
 * `selectionStart`/`selectionEnd` are the body's own pair.
 *
 * Two defaults, both honest:
 *
 * - A control nobody has focused reports its caret at 0, so a write into a
 *   field the writer has not been in lands at the **end** of its text —
 *   where reading stopped, not where it begins (`FieldEditor`'s old
 *   `body_focused` rule, generalised to whichever field is the target).
 * - A write that has not begun anywhere begins at the top of the note: with
 *   neither field touched, the target is the **title**.
 *
 * Pure, so `field_editor.test.js` pins it without a DOM.
 *
 * @param {{title?: string, body?: string, focused?: "title"|"body",
 *   caret?: {title?: [number, number], body?: [number, number]}}} _
 *   the text of both fields, the field last focused (`undefined` for
 *   neither), and each control's own selection pair.
 * @returns {{field: "title"|"body", caret: [number, number]}}
 */
export const typeout_target = ({
	title = "",
	body = "",
	focused,
	caret,
} = {}) => {
	const field = focused === "body" ? "body" : "title";
	const [s0, s1] = caret?.[field] ?? [0, 0];
	if (focused === field || s1 > s0) return { field, caret: [s0, s1] };
	const text = String((field === "body" ? body : title) ?? "");
	return { field, caret: [text.length, text.length] };
};
