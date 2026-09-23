/**
 * The editor's keystroke logic that has no DOM in it, so `node --test` can
 * hold it (like `autosave.js`).
 *
 * The splice below is shared by both doors (`docs/notes.md`, "The touch
 * editor"): the raw textarea's `editor_typeout` and the field editor's
 * `typeout` put words at the caret by this one rule, so an emoji or a media
 * embed lands the same way whichever editor is open.
 */

/** What one Shift+Tab takes off a line: a tab, or up to four spaces */
const OUTDENT = /^(\t| {1,4})/

/**
 * **What a typeout does to the text.** The selection, when there is one,
 * goes; the words land where it was; and the words that just landed come
 * back selected — the raw `editor_typeout`'s own rule, where the caret's end
 * grows by the insert's length until it covers the insert. `v` is the whole
 * text, `[s0, s1]` the selection, `insert` the words, and the return is
 * `[next, [s0, s0 + insert.length]]`.
 *
 * Pure string work on purpose, no import: `editor.test.js` loads this
 * module straight from node, where a `@utils/` alias would not resolve.
 */
export const splice_selection = (v, [s0, s1], insert) => {
	const kept = s1 > s0 ? v.slice(0, s0) + v.slice(s1) : v
	const next = kept.slice(0, s0) + insert + kept.slice(s0)
	return [next, [s0, s0 + insert.length]]
}

/**
 * Tab with a selection: every line the selection touches steps in by one
 * tab; Shift+Tab steps them out. The selection comes back covering the
 * whole block, so the next Tab moves the same lines again. A selection
 * ending at the very start of a line doesn't touch that line — that's how
 * a drag-select over full lines lands, and indenting one more line than
 * you see selected is the classic surprise.
 */
export const indent_selection = (v, [s0, s1], { outdent = false } = {}) => {
	const start = v.lastIndexOf("\n", s0 - 1) + 1
	// A selection ending at a line's start ends on the line before
	const last = s1 > s0 && v[s1 - 1] === "\n" ? s1 - 1 : s1
	let end = v.indexOf("\n", last)
	if (end === -1) end = v.length
	const block = v.slice(start, end)
	const lines = block.split("\n")
	const moved = outdent ? lines.map((l) => l.replace(OUTDENT, "")) : lines.map((l) => `\t${l}`)
	const next = moved.join("\n")
	return [v.slice(0, start) + next + v.slice(end), [start, start + next.length]]
}
