/** The `{@html}` re-run shell: run a pass over a node now, and again whenever
 *  the rendered markup changes under it (a streaming block re-injected).
 *  Returns a Svelte action's `{ destroy }`. */
export function re_run(node, pass) {
	const run = () => pass(node)
	run()
	const observer = new MutationObserver(run)
	observer.observe(node, { childList: true, subtree: true })
	return { destroy: () => observer.disconnect() }
}
