// The page's end of the wheel: `wheel.rs` hands over the *shape* of a wheel the
// engine kept to itself, and this file turns that shape into the distance the
// engine itself would have moved — the box under the pointer, never the
// document.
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
// So this applies what it is given, every time. What that costs is the engine's
// glide on the days the engine works; what it buys is one speed, everywhere,
// always.
//
// The box under the pointer moves first; if it is at its end the delta goes to
// the next one up, the way the engine's own scroll chaining would.
;(() => {
	if (window.__talebox_wheel__) return

	// The values that make a box a scroll container, as `overflow` spells them.
	const SCROLLS = new Set(["auto", "scroll", "overlay"])

	// ── what one step of a wheel is worth, in this engine's own terms ──────
	//
	// Not a constant, and not this file's to invent: the distance the engine
	// moves a box for one notch — or for one unit of a smooth event — is the
	// engine's own number, for its own display. So it is *measured from the
	// engine*: from the one box the engine scrolls itself, the document, every
	// time a wheel goes over a page whose document scrolls (home). Same display,
	// same engine, same gesture as the island's — an island then moves exactly
	// as far as home moves, by construction, whatever the event's own units are
	// called on that machine.
	//
	// This is the fix for the owner's *"scroll is way faster on Home than in any
	// of the slepau"* (2026-11-21). A constants-in-Rust step was a step for the
	// display it was measured on: the same notch moves this engine's document
	// 168px on Wayland and 112px under X11 on one machine (measured 2026-11-21,
	// `tests/wheel.rs`), and a desktop that calls a notch one axis unit instead
	// of fifteen makes a pixels-per-unit constant wrong by fifteen — islands at
	// 11px a notch against home's 168, which is the factor he reported.
	//
	// Two numbers because a wheel has two shapes: `notch` for a notched wheel
	// (which carries no deltas, only a direction) and `unit` for a smooth
	// trackpad's axis units. The seeds are the Wayland numbers measured
	// 2026-11-20 — fifteen units a notch — and are only what the very first
	// wheel uses, before the engine has moved its document once.
	const KEY = "talebox.wheel.step"
	const SEED = { notch: 167, unit: 167 / 15 }
	let step = SEED
	try {
		const kept = JSON.parse(localStorage.getItem(KEY) || "null")
		if (kept && kept.notch > 0 && kept.unit > 0) step = kept
	} catch {}

	/** Remembered across launches: a display does not change under them, and the
	 *  first wheel after a launch should not be the wrong speed. */
	const save = () => {
		try {
			localStorage.setItem(KEY, JSON.stringify(step))
		} catch {}
	}

	// ── learning it from the engine ───────────────────────────────────────
	//
	// What we handed over since the gesture began, and where the document stood
	// when it began — read again once the gesture is over *and* the document has
	// come to rest, because the engine's scroll glides and the distance so far
	// is not the distance.
	//
	// Two gestures answer nothing and are skipped: one that moved the document
	// nowhere (an island: its document has no range, and the engine scrolls none
	// of the page), and one that ran into an end of the document — a wall is not
	// a step. Everything else is the engine's own answer, in the engine's own
	// pixels.
	const learn = { live: false, units: 0, notches: 0, from: 0, timer: 0 }

	const rest = (top) => {
		const doc = document.scrollingElement || document.documentElement
		if (doc.scrollTop !== top) {
			learn.timer = setTimeout(() => rest(doc.scrollTop), 120)
			return
		}
		learn.timer = 0
		learn.live = false
		const moved = top - learn.from
		const asked = learn.notches || learn.units
		if (!asked || !moved || moved > 0 !== asked > 0) return
		if (moved > 0 ? top >= doc.scrollHeight - doc.clientHeight - 1 : top <= 1) return
		const next = { notch: step.notch, unit: step.unit }
		// A gesture is one shape: a notched wheel never sends deltas, and a
		// trackpad never sends notches.
		if (learn.notches) next.notch = Math.abs(moved / learn.notches)
		else next.unit = Math.abs(moved / learn.units)
		if (next.notch === step.notch && next.unit === step.unit) return
		step = next
		save()
		console.debug(
			`[wheel] the engine's step here: ${step.notch.toFixed(2)}px a notch, ` +
				`${step.unit.toFixed(3)}px a unit`
		)
	}

	const watch = (dy, ny) => {
		const doc = document.scrollingElement || document.documentElement
		if (!learn.live) {
			learn.live = true
			learn.units = 0
			learn.notches = 0
			learn.from = doc.scrollTop
		}
		// Vertical only: the engine's step is one number in pixels, and it is the
		// same one on both axes.
		learn.units += dy
		learn.notches += ny
		clearTimeout(learn.timer)
		learn.timer = setTimeout(() => rest(doc.scrollTop), 400)
	}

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

	/** Called by `wheel.rs` as `__talebox_wheel__(x, y, dx, dy, nx, ny)`: the
	 *  pointer in the page's own coordinates, then the wheel's own shape — the
	 *  event's deltas (`dx`, `dy`: a smooth event's, in the display's axis
	 *  units, zero for a notched wheel) and how many notches it is (`nx`, `ny`:
	 *  ±1 on one axis for a notched wheel, zero for a smooth event). Answers
	 *  with which hand took it, so the log says who moved the page and why. */
	window.__talebox_wheel__ = (x, y, dx, dy, nx, ny) => {
		const px = dx * step.unit + nx * step.notch
		const py = dy * step.unit + ny * step.notch
		// Before anything moves: this gesture is also a measurement of what the
		// engine does with the same shape, wherever its own document scrolls.
		watch(dy, ny)
		for (let el = document.elementFromPoint(x, y); el; el = el.parentElement) {
			// The document is the engine's own scroller and already works: stop
			// before it, on every page, in every pose.
			if (el === document.body || el === document.documentElement) break
			if (!takes(el, px, py)) continue
			const [left, top] = [el.scrollLeft, el.scrollTop]
			// `+=` clamps at both ends, which is what a wheel does.
			if (px) el.scrollLeft = left + px
			if (py) el.scrollTop = top + py
			if (el.scrollLeft === left && el.scrollTop === top) continue // at its end: chain up
			console.debug(`[wheel] ${name(el)} → ${Math.round(el.scrollLeft)},${Math.round(el.scrollTop)}`)
			return "scrolled"
		}
		console.debug(`[wheel] nothing scrolls at ${Math.round(x)},${Math.round(y)}`)
		return "nothing"
	}

	/** What this page is using, in CSS pixels — `wheel.rs`'s probe reads it, and
	 *  so does anyone asking why an island moved what it moved. */
	Object.defineProperty(window.__talebox_wheel__, "step", {
		get: () => ({ notch: step.notch, unit: step.unit }),
	})
})()
