/**
 * Svelte action: swap chart <img>s for inline SVG, also after {@html}
 * re-renders (streaming re-injects blocks).
 *
 * Chart SVGs are inlined (instead of left as <img>) so they inherit the page
 * color scheme: the server emits them with a transparent background and
 * currentColor text/axes. The autoscroll action's MutationObserver notices
 * the swap and re-sticks the log to the bottom.
 */
import DOMPurify from "dompurify"

async function inline_svg(img) {
	img.dataset.inlined = "1"
	try {
		const res = await fetch(img.getAttribute("src"))
		if (!res.ok) return
		const clean = DOMPurify.sanitize(await res.text(), { USE_PROFILES: { svg: true } })
		const tpl = document.createElement("template")
		tpl.innerHTML = clean
		const svg = tpl.content.querySelector("svg")
		if (!svg || !img.isConnected) return
		svg.classList.add("chart")
		svg.setAttribute("role", "img")
		if (img.alt) svg.setAttribute("aria-label", img.alt)
		img.replaceWith(svg)
	} catch {}
}

export function inline_charts(node) {
	const process = () =>
		node
			.querySelectorAll('img[src^="/tavla/charts/"][src$=".svg"]:not([data-inlined])')
			.forEach(inline_svg)
	process()
	const observer = new MutationObserver(process)
	observer.observe(node, { childList: true, subtree: true })
	return { destroy: () => observer.disconnect() }
}
