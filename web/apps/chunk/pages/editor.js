/**
 * The editor's keystroke logic that has no DOM in it, so `node --test` can
 * hold it (like `autosave.js`).
 */

/** What one Shift+Tab takes off a line: a tab, or up to four spaces */
const OUTDENT = /^(\t| {1,4})/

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
