// The page's end of the wheel: `wheel.rs` hands over the *shape* of a wheel the
// engine kept to itself, and this file turns that shape into the motion the
// engine itself would have made — the box under the pointer, never the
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
// **The motion, not just the distance** (owner, 2026-11-21: *"scroll not
// working the same way as home, there's no inertia"*). A step written in one
// assignment is a page that jumps; home's own document is *animated* by the
// engine, and the eye reads the animation as weight. So the box here is moved
// by a small kinetic scroller: a target accumulated from the events, a position
// that chases it with the curve home showed when sampled every frame (~11% of
// the distance in the first frame, half at ~14ms, 90% at ~48ms, at rest by
// ~85ms — `tests/wheel.rs`'s profile leg), and — this is why it is a chase and
// not an ease on a clock — a new notch retargets mid-flight without a hitch:
// the target moves, the velocity does not. A flick of five therefore runs
// longer than one notch rather than five times as fast, which is the part of
// home a jump could not fake.
//
// **The box is written, never re-read.** `scrollTop` reads back through the
// engine's own pixel grid, so a touchpad's fractional step (0.3–0.9px, hundreds
// of events a gesture) that computed `top + step` from a read-back would lose
// its fraction every event. The float position lives here (`writes`), starts
// from the box once, and is the only thing the next step is added to.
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

	const settle = (top) => {
		const doc = document.scrollingElement || document.documentElement
		if (doc.scrollTop !== top) {
			learn.timer = setTimeout(() => settle(doc.scrollTop), 120)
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
		learn.timer = setTimeout(() => settle(doc.scrollTop), 400)
	}

	// ── the glide ─────────────────────────────────────────────────────────
	//
	// Home, sampled every frame from a real wheel (`tests/wheel.rs`, the profile
	// leg): one notch covers ~11% of its distance in the first frame, ~50% by
	// 14ms, 90% by 48ms, and is at rest ~85ms after the event — a smooth start
	// and a hard stop, the same shape at 80px a notch (X11/XTest) and 168px
	// (Wayland), and a five-notch flick overlaps into one longer run. That is
	// what a **critically damped approach** does, and it is what this is:
	//
	//     d(t) = (d₀ + (v₀ + w·d₀)·t)·e^(−w·t),   w = 1/TAU
	//
	// It starts at zero velocity, decelerates to a stop, and — the property a
	// fixed-duration ease or `scrollTo({behavior: "smooth"})` does not have —
	// takes a new target mid-flight without a hitch: the target moves, the
	// velocity does not. A notch added while the last one is still running adds
	// its distance and extends the motion, which is what makes a flick feel like
	// a flick. TAU is the measured half-distance time: 50% at 0.69·TAU, so
	// 0.015s puts half the distance at ~10ms and 90% at ~35ms of the glide
	// itself, whose first frame is already moving.
	const TAU = 0.013
	/** px: the floor of the distance a glide will not chase — inside this the
	 *  rest is the box's own. */
	const SNAP = 0.4
	/** …and the share of a gesture's own distance that counts as "there": 2% of
	 *  167px is 3px, which is where home's own animation stops (its last frame
	 *  covers ~4% and then it is done). Without this the tail of the curve — the
	 *  last 2px — takes longer than the whole rest of the gesture. */
	const SPAN = 0.02
	/** The one setting the rest of the app asks the same question of. Read per
	 *  gesture, so flipping it does not need a reload. */
	const calm = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)")

	/** The box a gesture is moving, and the float position it is being moved to.
	 *  One at a time: a wheel moves one chain, and a wheel on another box leaves
	 *  the last one where it stood. */
	let glide = null
	let frame = 0
	const clock = () => performance.now() / 1000

	/** Our own position per box — the part the engine must not round for us.
	 *  It outlives one glide on purpose: a stream of 0.35px events is a hundred
	 *  glides of one event each when the gesture is slow, and re-reading the box
	 *  between two of them is exactly how the fraction gets lost (the engine
	 *  keeps `scrollTop` to whole pixels: `0.35` reads back `0`). */
	const writes = new WeakMap()

	/** Where a box stands as far as this file is concerned: the float it was
	 *  last written to, unless the box has clearly moved without us. */
	const remembered = (el, axis) => {
		const kept = writes.get(el)
		const box = axis === "y" ? el.scrollTop : el.scrollLeft
		return kept && Math.abs(kept[axis] - box) <= 1.5 ? kept[axis] : box
	}

	const reach = (el, axis) =>
		Math.max(
			0,
			axis === "y" ? el.scrollHeight - el.clientHeight : el.scrollWidth - el.clientWidth
		)
	const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v)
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
		el.tagName.toLowerCase() +
		(el.id ? `#${el.id}` : el.className ? `.${el.className.split(" ")[0]}` : "")

	const write = (g) => {
		g.el.scrollLeft = g.x
		g.el.scrollTop = g.y
		g.wrote_x = g.x
		g.wrote_y = g.y
		const kept = writes.get(g.el)
		if (kept) {
			kept.x = g.x
			kept.y = g.y
		} else writes.set(g.el, { x: g.x, y: g.y })
	}

	/** Did the box move without us? A programmatic scroll, the engine's own
	 *  wheel, a key nobody heard — whatever it was, the box is not ours any more
	 *  and continuing from our float would drag it back. */
	const foreign = (g) =>
		Math.abs(g.el.scrollTop - g.wrote_y) > 1.5 ||
		Math.abs(g.el.scrollLeft - g.wrote_x) > 1.5

	/** The gesture is over as far as this scroller is concerned: bank what the
	 *  box really moved, and stop the frame. */
	const finish = () => {
		if (frame) cancelAnimationFrame(frame)
		frame = 0
		const g = glide
		glide = null
		if (!g) return
		tally.moved_x += g.x - g.start_x
		tally.moved_y += g.y - g.start_y
	}

	/** One frame of the chase: the critically damped step above, in closed form
	 *  so an uneven frame does not change the curve. */
	const tick = () => {
		frame = 0
		const g = glide
		if (!g) return
		// The island this box belongs to may have been swapped out under us.
		if (!g.el.isConnected) return finish()
		if (foreign(g)) return finish()
		const t = clock()
		const h = Math.min(Math.max(t - g.at, 0.001), 0.05)
		g.at = t
		// Home's animation is longer when a gesture carries more: one notch is
		// ~80ms, a five-notch flick ~190ms (`tests/wheel.rs`, the profile leg).
		// A chase whose clock is a constant ends in the same time whatever it
		// carries, so the clock grows with the span, in notches — one notch is
		// TAU, five are ~2.2 TAU.
		const span = Math.hypot(g.tx - g.start_x, g.ty - g.start_y)
		const w = 1 / (TAU * Math.sqrt(Math.max(1, span / step.notch)))
		const decay = Math.exp(-w * h)
		const chase = (d, v) => {
			const b = v + w * d
			return [(d + b * h) * decay, (v - w * b * h) * decay]
		}
		const [dx, vx] = chase(g.x - g.tx, g.vx)
		const [dy, vy] = chase(g.y - g.ty, g.vy)
		g.x = g.tx + dx
		g.y = g.ty + dy
		g.vx = vx
		g.vy = vy
		write(g)
		const snap = Math.max(SNAP, SPAN * span)
		if (Math.abs(dx) < snap && Math.abs(dy) < snap && Math.abs(vx * h) < snap && Math.abs(vy * h) < snap) {
			g.x = g.tx
			g.y = g.ty
			write(g)
			return finish()
		}
		frame = requestAnimationFrame(tick)
	}

	/** Move `el` by (`px`, `py`): a target, a float position, and the frames
	 *  that get one to the other. Answers `false` when the box has no room left
	 *  in that direction — the caller's cue to chain up, as before. */
	const move = (el, px, py) => {
		// A wheel that lands on another box is the other box's now; the one that
		// was gliding keeps the place it reached.
		if (glide && glide.el !== el) finish()
		if (glide && foreign(glide)) finish()
		const here = glide
		const x = here ? here.tx : remembered(el, "x")
		const y = here ? here.ty : remembered(el, "y")
		const tx = clamp(x + px, 0, reach(el, "x"))
		const ty = clamp(y + py, 0, reach(el, "y"))
		// No room at all: the next box up takes it (the engine's own chaining).
		// Checked *before* a glide exists, so a wall never leaves one behind.
		if (tx === x && ty === y) return false
		if ((px && tx === x) || (py && ty === y)) tally.walled = true
		if (!glide) {
			glide = {
				el,
				x,
				y,
				tx: x,
				ty: y,
				vx: 0,
				vy: 0,
				at: clock(),
				start_x: x,
				start_y: y,
				wrote_x: x,
				wrote_y: y,
			}
		}
		const g = glide
		g.tx = tx
		g.ty = ty
		if (calm?.matches) {
			// Reduced motion: the jump is the whole gesture, as it always was.
			g.x = tx
			g.y = ty
			g.vx = g.vy = 0
			write(g)
			finish()
			return true
		}
		if (!frame) {
			g.at = clock()
			frame = requestAnimationFrame(tick)
		}
		return true
	}

	// A gesture that scrolls by other means owns the box again — a key, a touch
	// drag, a resize (a tiling compositor), a page that navigates. Nothing here
	// may fight the engine for the box.
	const stop = () => finish()
	for (const type of ["keydown", "pointerdown", "touchstart", "touchmove", "resize", "popstate", "hashchange"]) {
		addEventListener(type, stop, { capture: true, passive: true })
	}
	document.addEventListener("visibilitychange", stop, { capture: true, passive: true })

	// ── the gesture's own line, once ──────────────────────────────────────
	//
	// The one number the owner's report can be: how many events, how much of
	// them, what the engine moves home for that same gesture (the calibrated
	// step), and what the island was actually moved. If those last two differ,
	// the line says by how much. `console.info` reaches the app's terminal
	// through `bridge.js` (`app/src/bridge.js`, the console copy), so a scroll
	// over an island and one over home are a two-line diff in the same log as
	// `wheel.rs`'s raw shape.
	const tally = {
		events: 0,
		units: 0,
		notches: 0,
		asked_x: 0,
		asked_y: 0,
		moved_x: 0,
		moved_y: 0,
		walled: false,
		timer: 0,
	}
	const tell = () => {
		tally.timer = 0
		if (!tally.events) return
		// A glide that outlived the quiet: its last frames are still the
		// gesture's distance, so wait for the box to land before counting.
		if (glide) {
			tally.timer = setTimeout(tell, 100)
			return
		}
		const shape = tally.notches
			? `${Math.abs(tally.notches)} notch${Math.abs(tally.notches) === 1 ? "" : "es"} ` +
				(tally.notches > 0 ? "down" : "up")
			: `${tally.events} event${tally.events === 1 ? "" : "s"}, ` +
				`${Math.abs(tally.units).toFixed(2)} units`
		const where = (asked, moved) =>
			`home ${asked.toFixed(1)}px, island ${moved.toFixed(1)}px ` +
			`(${moved - asked > 0 ? "+" : ""}${(moved - asked).toFixed(1)})`
		const line = tally.asked_y || !tally.asked_x
			? where(tally.asked_y, tally.moved_y)
			: where(tally.asked_x, tally.moved_x)
		const both =
			tally.asked_y && tally.asked_x
				? `, across: ${where(tally.asked_x, tally.moved_x)}`
				: ""
		console.info(
			`[wheel] gesture: ${shape}, ${line}${both}` +
				(tally.walled ? " — the box was at its end" : "")
		)
		tally.events = 0
		tally.units = 0
		tally.notches = 0
		tally.asked_x = 0
		tally.asked_y = 0
		tally.moved_x = 0
		tally.moved_y = 0
		tally.walled = false
	}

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
		// …and it is one line, whatever became of it.
		tally.events++
		tally.units += dy
		tally.notches += ny
		tally.asked_x += px
		tally.asked_y += py
		clearTimeout(tally.timer)
		tally.timer = setTimeout(tell, 320)
		for (let el = document.elementFromPoint(x, y); el; el = el.parentElement) {
			// The document is the engine's own scroller and already works: stop
			// before it, on every page, in every pose.
			if (el === document.body || el === document.documentElement) break
			if (!takes(el, px, py)) continue
			if (!move(el, px, py)) continue // at its end: chain up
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
