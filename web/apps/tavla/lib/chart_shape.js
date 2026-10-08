/**
 * **The shape a chart's own bytes declare** — so the `<img>` the markdown drew
 * can be reserved before `lib/inline_charts.js` swaps it for the `<svg>`.
 *
 * A chart is the one picture in a chat with no record to ask: the old route
 * (`/tavla/charts/<file>.svg`) is tavla's own file, and even a chart that *is*
 * a record (`gen_chart` → kurji, `lib/media.js::chart_svg_url`) is replaced
 * before its bytes ever land — so nothing measures one and `lib/sizes.js`
 * never learns one. The witness is the drawing itself: its root says its own
 * shape, in `viewBox` or in numeric `width`/`height`, and the action already
 * holds those bytes when it decides to swap. A chart whose bytes say no shape
 * — no `<svg>`, percent sides, a zero side — reserves nothing: a box built on
 * a guess is a wrong box, and a wrong box is a different jump.
 *
 * Dependency- and DOM-free on purpose (see docs/testing.md), so every rule
 * here is a `node --test` cell.
 */

/** One attribute's value off the first `<svg …>` tag. `[^>]*` crosses the
 *  newlines a pretty-printed chart puts between its root's attributes, and the
 *  name is anchored at a space so `width` is not read out of `stroke-width`. */
function attr(text, name) {
	const svg = /<svg\b[^>]*>/i.exec(text ?? "")
	if (!svg) return null
	const m = new RegExp(`(?:^|\\s)${name}\\s*=\\s*["']([^"']*)["']`, "i").exec(svg[0])
	return m ? m[1].trim() : null
}

/** A bare number of css pixels, or `null`: a percentage or an em is a promise
 *  to whoever lays the drawing out, not a shape this box can hold. */
function px(raw) {
	const m = /^([0-9]*\.?[0-9]+)(?:px)?$/i.exec(raw ?? "")
	return m ? Number(m[1]) : null
}

/**
 * A chart's shape: its `viewBox`'s width and height — the ratio a browser
 * gives the drawing — or, where it declares none, numeric `width`/`height`
 * sides. `null` for anything else.
 */
export function shape_of_svg(text) {
	const box = attr(text, "viewBox")
	if (box) {
		const n = box.split(/[\s,]+/).map(Number)
		if (n.length === 4 && n.every(Number.isFinite) && n[2] > 0 && n[3] > 0)
			return { w: n[2], h: n[3] }
	}
	const w = px(attr(text, "width"))
	const h = px(attr(text, "height"))
	return w > 0 && h > 0 ? { w, h } : null
}
