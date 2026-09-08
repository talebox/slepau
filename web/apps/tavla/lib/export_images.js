/**
 * Svelte action: attach a hover-revealed export button to every image
 * (both <img> elements and inlined svg.chart) inside a message bubble.
 *
 * Like inline_charts, re-runs after {@html} re-renders (MutationObserver).
 * The button overlays the top-right corner of the image and appears on
 * hover (opacity 0 → 1, matching .msg .actions behavior).
 *
 * inline_charts replaces <img> → <svg> asynchronously; this action's
 * observer catches the new svg.chart and wraps it. Regular <img>s
 * (e.g. /kurji/kurji/<id>) are wrapped on the first pass.
 */

/**
 * Normalize a string into a safe filename: keep only [A-Za-z0-9],
 * replace separator chars with underscores, collapse runs, trim edges.
 * Returns "untitled" if nothing usable remains.
 */
function safe_name(raw) {
	const cleaned = (raw || "")
		.replace(/[^A-Za-z0-9]+/g, "_")
		.replace(/^_+|_+$/g, "")
	return cleaned || "untitled"
}

/** Download an <img> by fetching its src (works for same-origin /tavla/charts, /kurji). */
async function download_img(img) {
	const src = img.getAttribute("src")
	if (!src) return
	// Derive a base name from alt text or URL, preserve extension
	const filename = src.split("/").pop()?.split("?")[0] || "image"
	const ext = filename.includes(".") ? filename.split(".").pop() : ""
	const base = img.alt || filename.replace(/\.[^.]+$/, "")
	const name = ext ? `${safe_name(base)}.${ext}` : safe_name(base)
	try {
		const res = await fetch(src)
		const blob = await res.blob()
		trigger_download(blob, name)
	} catch {}
}

/** Download an <svg> by serializing to an SVG blob. */
function download_svg(svg) {
	const clone = svg.cloneNode(true)
	clone.setAttribute("xmlns", "http://www.w3.org/2000/svg")
	const text = new XMLSerializer().serializeToString(clone)
	const blob = new Blob([text], { type: "image/svg+xml" })
	// Use aria-label (set by inline_charts from img.alt) or a text element
	const label = svg.getAttribute("aria-label") || svg.querySelector("text")?.textContent
	trigger_download(blob, `${safe_name(label)}.svg`)
}

function trigger_download(blob, name) {
	const url = URL.createObjectURL(blob)
	const a = document.createElement("a")
	a.href = url
	a.download = name
	document.body.appendChild(a)
	a.click()
	a.remove()
	URL.revokeObjectURL(url)
}

function make_button(target) {
	const btn = document.createElement("button")
	btn.className = "img-export"
	btn.title = "Download"
	btn.type = "button"
	btn.textContent = "⬇"

	if (target.tagName === "IMG") {
		btn.addEventListener("click", (e) => {
			e.preventDefault()
			e.stopPropagation()
			download_img(target)
		})
	} else {
		btn.addEventListener("click", (e) => {
			e.preventDefault()
			e.stopPropagation()
			download_svg(target)
		})
	}
	return btn
}

/**
 * Attach export button to a target by wrapping it in a positioned span.
 * Using a <span> (not a <div>) is valid inside <p>, which is where
 * markdown places inline images/charts.
 */
function attach(target) {
	if (!target.isConnected || !target.parentElement) return
	const btn = make_button(target)
	const wrapper = document.createElement("span")
	wrapper.className = "img-wrap"
	target.parentElement.insertBefore(wrapper, target)
	wrapper.appendChild(target)
	wrapper.appendChild(btn)
}

/** Attach export buttons to all eligible images in a node. */
function process(node) {
	// Regular <img> elements (generated images, charts not yet inlined)
	node.querySelectorAll("img:not([data-exported])").forEach((img) => {
		img.dataset.exported = "1"
		// Skip chart <img>s — inline_charts will replace them with svg
		if (img.getAttribute("src")?.startsWith("/tavla/charts/")) return
		attach(img)
	})
	// Inlined chart SVGs
	node.querySelectorAll("svg.chart:not([data-exported])").forEach((svg) => {
		svg.dataset.exported = "1"
		attach(svg)
	})
}

export function export_images(node) {
	const run = () => process(node)
	run()
	const observer = new MutationObserver(run)
	observer.observe(node, { childList: true, subtree: true })
	return { destroy: () => observer.disconnect() }
}
