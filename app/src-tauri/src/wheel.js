// The page's end of the wheel: `wheel.rs` hands over a delta the engine kept
// to itself. An init script, so it exists before any bundle boots and on every
// page the webview loads.
//
// **Never the document.** The poses that scroll the document already do it —
// home above all, and every page the app only redirects through — and the
// engine's own scroll is the one that works there. A page-side scroll on top of
// it would move home twice as fast. What this scrolls instead is the inner box
// every other pose scrolls: chunk's `.main`, vreji's `.room`, tavla's `main`, a
// document island's `.doc` — `position: absolute; inset: 0; overflow: auto`
// inside an island that clips (`shell.scss`, and `web/e2e/pixels/scroll.mjs`
// pins that shape).
//
// **Why it does not ask the engine first.** It could look for a `wheel` event
// of the engine's own to know whether the engine is scrolling this gesture —
// and that test is a lie on both sides (measured 2026-11-20): the engine
// dispatches the wheel *after* the call that asks (two separate hops into the
// web process), and on engines where it does scroll, it dispatches one anyway.
// So this applies what it is given, every time, by the engine's own measured
// step — the distance a wheel moves home — rather than by half a gesture's
// worth of guesswork. What that costs is the engine's glide on the days the
// engine works; what it buys is one speed, everywhere, always.
//
// The box under the pointer moves first; if it is at its end the delta goes to
// the next one up, the way the engine's own scroll chaining would.
;(() => {
	if (window.__talebox_wheel__) return

	// The values that make a box a scroll container, as `overflow` spells them.
	const SCROLLS = new Set(["auto", "scroll", "overlay"])

	/** Can `el` take this wheel at all? Range in the axis asked for, and an
	 *  overflow that would use it. */
	const takes = (el, dx, dy) => {
		const css = getComputedStyle(el)
		return (
			(dy !== 0 && SCROLLS.has(css.overflowY) && el.scrollHeight > el.clientHeight) ||
			(dx !== 0 && SCROLLS.has(css.overflowX) && el.scrollWidth > el.clientWidth)
		)
	}

	/** What the page calls it, for the log line: the element's own name. */
	const name = (el) =>
		el.tagName.toLowerCase() + (el.id ? `#${el.id}` : el.className ? `.${el.className.split(" ")[0]}` : "")

	/** Called by `wheel.rs` as `__talebox_wheel__(x, y, dx, dy)`: CSS pixels,
	 *  the pointer in the page's own coordinates, plus is down. Answers with
	 *  which hand took it, so the log says who moved the page and why. */
	window.__talebox_wheel__ = (x, y, dx, dy) => {
		for (let el = document.elementFromPoint(x, y); el; el = el.parentElement) {
			// The document is the engine's own scroller and already works: stop
			// before it, on every page, in every pose.
			if (el === document.body || el === document.documentElement) break
			if (!takes(el, dx, dy)) continue
			const [left, top] = [el.scrollLeft, el.scrollTop]
			// `+=` clamps at both ends, which is what a wheel does.
			if (dx) el.scrollLeft = left + dx
			if (dy) el.scrollTop = top + dy
			if (el.scrollLeft === left && el.scrollTop === top) continue // at its end: chain up
			console.debug(`[wheel] ${name(el)} → ${Math.round(el.scrollLeft)},${Math.round(el.scrollTop)}`)
			return "scrolled"
		}
		console.debug(`[wheel] nothing scrolls at ${Math.round(x)},${Math.round(y)}`)
		return "nothing"
	}
})()
