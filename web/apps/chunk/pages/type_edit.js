/**
 * **The DOM half of the pure rules** — the thing `./editor.js` and `./keys.js`
 * never had, and the reason a typing hack used to eat the browser's undo.
 *
 * The two doors apply a rule the same way today: compute the whole next value
 * purely, then write it back with `el.value = next` and re-seat the caret.
 * That is a *scripted wholesale replacement*: the browser's undo stack belongs
 * to the text field's own editing history (the `beforeinput`/`input`
 * transactions it builds as you type), and assigning `.value` is, in every
 * engine, the end of that history. So Ctrl+Z stopped working the moment a
 * hack ran — the owner's report. The fingerprints of the same road are the
 * hand-called `touched()`/`update_value_debounce()` beside each hack (where
 * real typing would have fired `input`) and `FieldEditor`'s `keep_value`
 * action, which existed partly to keep a redundant write from moving the
 * caret.
 *
 * This is the one place that touches a control: the rule stays pure and
 * answers `[next, [caret_start, caret_end]]`, and here that answer becomes an
 * edit **through the editor's own pipeline** — the range the rule changed is
 * selected, `document.execCommand("insertText", …)` replaces it, and the
 * caret the rule computed is seated after. The engine fires `beforeinput` and
 * `input` for that edit, exactly as it does for a keystroke, so a hack is one
 * more operation in the field's history and the person's own typing survives
 * above it. (A `setSelectionRange` after the insert is harmless: a selection
 * change is not an editing operation and does not touch undo.)
 *
 * `execCommand` is deprecated, and it is what the platform still offers for
 * this: a real insert on a `<textarea>`/`<input>` is not spellable any other
 * way without a contenteditable rewrite. It is the road today; the comment on
 * `type_edit` names what it costs and what it does when a browser refuses it.
 */

/**
 * **Apply a rule's answer as one edit.** `el` is the control, `next` the
 * value the rule computed and `caret` its own `[start, end]`. The range
 * replaced is the **minimal span the value differs from the control's in**:
 * the longest common prefix and suffix are untouched, so what `insertText`
 * replaces is exactly what the rule changed and nothing else — one editing
 * operation, one undo step, whatever arithmetic the rule did to get there.
 *
 * Deriving the range from the rule's before and after (rather than making
 * each caller re-derive the rule's own splice) is what keeps the pure rules
 * pure: they move whole values, and this alone knows how to land one.
 *
 * `execCommand` returns false when a control refuses the command (a
 * `readonly` field, an engine that dropped it). The value must still land —
 * and be saved — so the fallback writes it and fires the same `input` the
 * command would have. That road is a scripted write and costs the field's
 * undo, which is the very thing this exists to keep, so it is the exception
 * and never the road.
 */
export const type_edit = (el, next, caret) => {
	const v = el.value;
	if (v === next) return;
	const max = Math.min(v.length, next.length);
	let p = 0;
	while (p < max && v[p] === next[p]) p++;
	let q = 0;
	while (q < max - p && v[v.length - 1 - q] === next[next.length - 1 - q]) q++;
	// Focus first: an editing command acts on the field's own live selection,
	// and a control the writer is not in has none for it to act on.
	if (typeof el.focus === "function") el.focus();
	el.setSelectionRange(p, v.length - q);
	const done = document.execCommand("insertText", false, next.slice(p, next.length - q));
	if (!done) {
		el.value = next;
		el.dispatchEvent(new Event("input", { bubbles: true }));
	}
	el.setSelectionRange(caret[0], caret[1]);
};
