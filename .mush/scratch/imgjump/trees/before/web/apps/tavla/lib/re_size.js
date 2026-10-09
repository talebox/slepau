/** The resize shell: run a pass over a node now, and again whenever the node's
 *  **drawn** size changes — the browser's own layout signal, never a guess about
 *  the words. Returns a Svelte action's `{ destroy }`.
 *
 * **Why a size shell and not a markup one** (`lib/re_run.js`): a measure of a
 * drawn body (`lib/long.js::overflows`) can only change its answer when the body
 * is drawn differently, and a body is drawn differently when its box is — the cap
 * landing (`Clamp.svelte` hands the sheet `--clamp-h`), a pane appearing, a font
 * arriving, a step the reader took. A MutationObserver sees none of those: it sees
 * the markup, so a body measured before it had a size (a page whose sheet lands
 * after the row is drawn, a row drawn inside a `display: none` branch) keeps its
 * answer forever. `ResizeObserver` fires on real layout, which is the thing the
 * measure reads.
 *
 * Total, and a failure is never silent: a node nobody can observe (a stub in a
 * cell, a browser without the constructor) still gets the pass taken now — what is
 * missing is only the re-take, and there is nothing else to say about a node that
 * does not fill its window. */
export function re_size(node, pass) {
	if (!node) return { destroy: () => {} }
	const run = () => pass(node)
	run()
	if (typeof ResizeObserver === "undefined") return { destroy: () => {} }
	const observer = new ResizeObserver(run)
	observer.observe(node)
	return {
		destroy: () => {
			observer.disconnect()
		},
	}
}
