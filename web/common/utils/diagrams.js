/**
 * Mermaid fences, drawn once the HTML is in the DOM.
 *
 * Both renderers of a note (`formatting.js` here, `chunk/src/format.rs` on the
 * server) leave a ```mermaid fence as `<pre class="mermaid">source</pre>`.
 * This is the one hand that turns those into pictures wherever that HTML
 * lands — the read page, the live preview, the editor. `mermaid` is a couple
 * of megabytes, so it is imported the first time a page actually holds a
 * diagram and never on one that doesn't.
 *
 * The `<pre>` is drawn *in place* (its content swapped for the svg), never
 * replaced: under `{@html}` Svelte owns the top-level nodes it injected, and
 * a node swapped out from under it would be left behind on the next render.
 * A diagram that won't parse keeps its source on screen with one line saying
 * so — a typo mid-sentence must not take the preview down with it.
 */

let mermaid_p
const load = () => (mermaid_p ??= import("mermaid").then((m) => m.default))

const dark_q = globalThis.matchMedia?.("(prefers-color-scheme: dark)")
const theme = () => (dark_q?.matches ? "dark" : "default")

/** `${theme}\n${source}` → svg. The live preview re-injects the whole note
 *  on every save; an unchanged diagram must not be laid out again for that. */
const drawn = new Map()
/** pre → source, for a redraw when the colour scheme flips */
const sources = new WeakMap()
let seq = 0

async function draw(pre, mermaid) {
	const source = pre.textContent
	const key = `${theme()}\n${source}`
	let svg = drawn.get(key)
	if (svg === undefined) {
		const id = `diagram-${++seq}`
		try {
			;({ svg } = await mermaid.render(id, source))
			drawn.set(key, svg)
		} catch (e) {
			// A failed render can leave its scratch element behind
			document.getElementById(`d${id}`)?.remove()
			if (!pre.isConnected || pre.textContent !== source) return
			const line = document.createElement("div")
			line.className = "diagram-error"
			line.textContent = `Couldn't draw this diagram: ${String(e?.message ?? e).split("\n")[0]}`
			pre.append(line)
			return
		}
	}
	if (!pre.isConnected || pre.textContent !== source) return
	sources.set(pre, source)
	pre.innerHTML = svg
	pre.classList.add("drawn")
}

/** Draw every mermaid fence under `root` that isn't drawn yet. */
export async function render_diagrams(root) {
	const pres = [...root.querySelectorAll("pre.mermaid:not([data-diagram])")]
	if (!pres.length) return
	pres.forEach((pre) => (pre.dataset.diagram = "1"))
	const mermaid = await load()
	mermaid.initialize({ startOnLoad: false, theme: theme(), securityLevel: "strict" })
	for (const pre of pres) await draw(pre, mermaid)
}

// Colour scheme flipped: put the sources back and draw them again
dark_q?.addEventListener?.("change", () => {
	for (const pre of document.querySelectorAll("pre.mermaid.drawn")) {
		const source = sources.get(pre)
		if (source === undefined) continue
		pre.classList.remove("drawn")
		pre.textContent = source
		delete pre.dataset.diagram
	}
	render_diagrams(document)
})

/**
 * Svelte action: draw the diagrams under `node`, also after `{@html}`
 * re-renders (the preview re-injects the note on every change).
 */
export function diagrams(node) {
	const process = () => render_diagrams(node)
	process()
	const observer = new MutationObserver(process)
	observer.observe(node, { childList: true, subtree: true })
	return { destroy: () => observer.disconnect() }
}
