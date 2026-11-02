import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import {
	DOUBLE_MS,
	FIT,
	KEY_STEP,
	MAX_SCALE,
	PAN_STEP,
	TAP_SLOP,
	clamp_view,
	delta_px,
	fit_scale,
	key_view,
	pan_view,
	pinch_at,
	same,
	spread,
	toggle_view,
	wheel_view,
	zoom_at,
} from "./zoom.js"

// A desk stage: 1000×800. The ceiling is `MAX_SCALE` × fit whatever the
// picture's size, so a picture the fit shrinks may go well past its own
// pixels, and one the fit enlarges reaches the same cap.
const box = { x: 40, y: 60, width: 1000, height: 800 }
const wide = [2000, 1000] // fit k = 0.5 → MAX_SCALE × fit is 4× native pixels
const frame = [1000, 800] // fit k = 1: at fit the picture *is* the box
const small = [200, 200] // fit k = 4 (the height rules) → smaller than the box

/** Where a picture's own pixel lands on the screen at `view` — the one
 *  question "does the point stay under the cursor" is asked in. */
function on_screen(b, natural, view, px, py) {
	const k = fit_scale(b, natural) * view.scale
	const w = natural[0] * k
	const h = natural[1] * k
	return {
		x: b.x + b.width / 2 + view.x - w / 2 + px * k,
		y: b.y + b.height / 2 + view.y - h / 2 + py * k,
	}
}

/** The picture's drawn rect in stage pixels, at `view` */
function drawn(b, natural, view) {
	const k = fit_scale(b, natural) * view.scale
	const w = natural[0] * k
	const h = natural[1] * k
	const x = b.x + (b.width - w) / 2 + view.x
	const y = b.y + (b.height - h) / 2 + view.y
	return { x, y, w, h, right: x + w, bottom: y + h }
}

/** The picture pixel at a screen point, at `view` — the inverse of `on_screen` */
function pixel_at(b, natural, view, point) {
	const k = fit_scale(b, natural) * view.scale
	const w = natural[0] * k
	const h = natural[1] * k
	return {
		x: (point.x - (b.x + b.width / 2 + view.x - w / 2)) / k,
		y: (point.y - (b.y + b.height / 2 + view.y - h / 2)) / k,
	}
}

test("fit is the contain-fit `off_picture` reads, and the ceiling is `MAX_SCALE`", () => {
	assert.equal(fit_scale(box, wide), 0.5)
	assert.equal(fit_scale(box, frame), 1)
	assert.equal(fit_scale(box, small), 4)
	// The ceiling is `MAX_SCALE` × fit whatever the picture's size — 1:1 is
	// not a ceiling at all, and `wide` may go four times past its pixels
	assert.equal(clamp_view({ scale: 1e6, x: 0, y: 0 }, box, wide).scale, MAX_SCALE)
	assert.equal(clamp_view({ scale: 1e6, x: 0, y: 0 }, box, frame).scale, MAX_SCALE)
	assert.equal(clamp_view({ scale: 1e6, x: 0, y: 0 }, box, small).scale, MAX_SCALE)
	// A caller may cap lower still — the `max` every road threads through
	assert.equal(clamp_view({ scale: 1e6, x: 0, y: 0 }, box, wide, 3).scale, 3)
	// Nothing to look at (no natural pixels) or nothing to look into (no box):
	// the only view that means anything is fit
	assert.equal(fit_scale(box, [0, 0]), 1)
	assert.equal(fit_scale(null, wide), 1)
	assert.deepEqual(clamp_view({ scale: 4, x: 300, y: 300 }, box, [0, 0]), FIT)
	assert.deepEqual(clamp_view({ scale: 2, x: 9, y: 9 }, null, wide), FIT)
	assert.deepEqual(clamp_view({ scale: 2, x: 9, y: 9 }, box, undefined), FIT)
})

test("the ceiling is max × fit, not native pixels: a big picture goes past 1:1", () => {
	const point = { x: 500, y: 460 }
	const view = zoom_at(FIT, box, wide, point, 1e6)
	assert.equal(view.scale, MAX_SCALE, "the cap, not 1:1")
	assert.ok(fit_scale(box, wide) * view.scale > 1, "past the picture's own pixels")
	assert.equal(fit_scale(box, wide) * view.scale, 4, "drawn four screen pixels per picture pixel")
	// …and the pan clamp still eats the overflow: it covers the stage
	const r = drawn(box, wide, view)
	assert.ok(r.x <= box.x && r.right >= box.x + box.width, "covers the box across")
	assert.ok(r.y <= box.y && r.bottom >= box.y + box.height, "and down")
	// A picture smaller than the box reaches the same cap
	assert.equal(zoom_at(FIT, box, small, point, 1e6).scale, MAX_SCALE)
})

test("a zoom around a point keeps the point: what is under the cursor stays", () => {
	const point = { x: 300, y: 700 } // inside the stage, off its centre
	const under = pixel_at(box, frame, FIT, point)

	for (const factor of [1.2, 1.5, 2]) {
		const view = zoom_at(FIT, box, frame, point, factor)
		const after = on_screen(box, frame, view, under.x, under.y)
		assert.ok(Math.abs(after.x - point.x) < 1e-9, `x held at ${factor}: ${after.x}`)
		assert.ok(Math.abs(after.y - point.y) < 1e-9, `y held at ${factor}: ${after.y}`)
	}
	// Zooming back out to a scale that is still past fit holds it too
	const out = zoom_at({ scale: 2, x: 0, y: 0 }, box, frame, point, 0.8)
	const pixel = pixel_at(box, frame, { scale: 2, x: 0, y: 0 }, point)
	const after = on_screen(box, frame, out, pixel.x, pixel.y)
	assert.ok(Math.abs(after.x - point.x) < 1e-9 && Math.abs(after.y - point.y) < 1e-9)

	// …and the anchor is where the *event* is, not the stage's middle: a zoom
	// at the left edge pans right, which is the whole point of anchoring
	assert.ok(zoom_at(FIT, box, frame, { x: box.x + 1, y: box.y + 1 }, 2).x > 0)
	assert.ok(zoom_at(FIT, box, frame, { x: box.x + 999, y: box.y + 799 }, 2).x < 0)
})

test("where the clamp lands, the clamp wins — and the picture never leaves the stage", () => {
	// `wide` letterboxes vertically: at 1.2 the picture is still shorter than
	// the box, so the vertical pan is held centred and only x anchors
	const view = zoom_at(FIT, box, wide, { x: 300, y: 700 }, 1.2)
	assert.equal(view.y, 0, "the letterboxed axis cannot pan")
	assert.ok(view.x > 0, "the axis with room anchors")
	const r = drawn(box, wide, view)
	assert.ok(r.x <= box.x && r.right >= box.x + box.width, "it still covers the box")

	// Zooming out below fit has nothing to give: the view stays fit
	assert.deepEqual(zoom_at(FIT, box, wide, { x: 300, y: 700 }, 0.5), FIT)
})

test("a pinch: the distance is the scale and the midpoint is the anchor", () => {
	const from = spread({ x: 400, y: 400 }, { x: 600, y: 400 }) // d 200, mid (500, 400)
	const to = spread({ x: 300, y: 400 }, { x: 700, y: 400 }) // d 400, mid the same
	assert.deepEqual(from, { x: 500, y: 400, d: 200 })
	const view = pinch_at(FIT, box, frame, from, to)
	assert.equal(view.scale, 2)
	// The midpoint did not move, so the pixel under it is still under it
	const pixel = pixel_at(box, frame, FIT, from)
	const after = on_screen(box, frame, view, pixel.x, pixel.y)
	assert.ok(Math.abs(after.x - from.x) < 1e-9 && Math.abs(after.y - from.y) < 1e-9)

	// Two fingers that keep their distance and travel: a pan, not a zoom
	const slide = pinch_at(FIT, box, wide, from, { x: 560, y: 430, d: 200 })
	assert.equal(slide.scale, 1, "no pinch in it")
	assert.deepEqual(slide, FIT, "at fit there is nowhere to pan to")
	const zoomed = pinch_at({ scale: 2, x: 0, y: 0 }, box, frame, from, { x: 560, y: 430, d: 400 })
	assert.equal(zoomed.scale, 4)
	assert.ok(zoomed.x > 0 && zoomed.y > 0, "the midpoint's travel paned it")

	// A pinch that also moves: the ratio still rules the scale
	const both = pinch_at(FIT, box, frame, from, spread({ x: 200, y: 300 }, { x: 600, y: 500 }))
	assert.ok(both.scale > 1)
	// One finger on top of the other (d 0) is no ratio at all, never a NaN
	assert.equal(pinch_at(FIT, box, frame, { x: 5, y: 6, d: 0 }, { x: 9, y: 9, d: 0 }).scale, 1)
})

test("a wheel: deltaY is a factor, and the modes are converted honestly", () => {
	// Up (negative deltaY) zooms in, down zooms out, anchored at the pointer
	const at = { clientX: 500, clientY: 460, deltaY: -100 } // 40px left of centre
	const anchor = { x: 500, y: 460 }
	const up = wheel_view(FIT, box, wide, at)
	assert.ok(up.scale > 1, `in: ${up.scale}`)
	assert.deepEqual(up, zoom_at(FIT, box, wide, anchor, 2 ** (100 / 400)))
	// Down (positive deltaY) zooms out, and fit is the floor it lands on
	const down = wheel_view({ scale: 2, x: 0, y: 0 }, box, wide, { ...at, deltaY: 100 })
	assert.ok(down.scale < 2)
	assert.deepEqual(wheel_view(FIT, box, wide, { ...at, deltaY: 100 }), FIT)

	// A line is a line of text, a page is the stage's own height
	assert.equal(delta_px({ deltaY: 3, deltaMode: 1 }, box), 3 * 16)
	assert.equal(delta_px({ deltaY: 1, deltaMode: 2 }, box), 800)
	assert.equal(delta_px({ deltaY: -7 }, box), -7)
	const lines = wheel_view(FIT, box, wide, { ...at, deltaY: -3, deltaMode: 1 })
	assert.deepEqual(lines, wheel_view(FIT, box, wide, { ...at, deltaY: -48, deltaMode: 0 }))
	const pages = wheel_view(FIT, box, wide, { ...at, deltaY: -1, deltaMode: 2 })
	assert.equal(pages.scale, 4, "a page is 800px: two doublings, well inside the cap")

	// The trackpad's ctrl+wheel (a pinch on a Mac or a Windows precision
	// touchpad) is finer: the same deltaY moves the scale further
	const pinch = wheel_view(FIT, box, wide, { ...at, ctrlKey: true })
	assert.ok(pinch.scale > up.scale, `${pinch.scale} > ${up.scale}`)

	// A wheel with no vertical travel (a horizontal scroll) is not ours
	assert.deepEqual(wheel_view(FIT, box, wide, { clientX: 1, clientY: 2, deltaY: 0 }), FIT)
	// …and neither is one that would only push past the ceiling
	assert.deepEqual(wheel_view({ scale: MAX_SCALE, x: 0, y: 0 }, box, wide, at), {
		scale: MAX_SCALE,
		x: 0,
		y: 0,
	})
})

test("clamping: never below fit, never above the ceiling, never off the stage", () => {
	assert.deepEqual(clamp_view({ scale: 0.2, x: 40, y: 40 }, box, wide), FIT)
	assert.equal(zoom_at(FIT, box, wide, { x: 500, y: 460 }, 1e6).scale, MAX_SCALE)
	assert.equal(zoom_at(FIT, box, small, { x: 500, y: 460 }, 1e6).scale, MAX_SCALE)

	// Dragged hard in every direction at the far end, the picture still covers
	// the box — at `MAX_SCALE` on `wide` that is four times native pixels
	for (const [dx, dy] of [[9000, 0], [-9000, 0], [0, 9000], [0, -9000]]) {
		const view = pan_view({ scale: MAX_SCALE, x: 0, y: 0 }, box, wide, dx, dy)
		const r = drawn(box, wide, view)
		assert.ok(r.x <= box.x + 1e-9 && r.right >= box.x + box.width - 1e-9, `x ${dx}: ${r.x}`)
		assert.ok(r.y <= box.y + 1e-9 && r.bottom >= box.y + box.height - 1e-9, `y ${dy}: ${r.y}`)
	}
	// A picture smaller than the box on an axis is held centred on it
	assert.equal(pan_view({ scale: 1, x: 0, y: 0 }, box, small, 500, 500).y, 0)

	// The pan is a band, not a ratchet: pushing past the edge and back
	// returns to where it started rather than accumulating drift
	const edge = pan_view({ scale: 2, x: 0, y: 0 }, box, wide, 9000, 0)
	assert.equal(edge.x, 500, "the band's far side")
	assert.equal(pan_view(edge, box, wide, -9000, 0).x, -500, "and its other")
	assert.deepEqual(pan_view(pan_view(edge, box, wide, -9000, 0), box, wide, 9000, 0), edge)

	// Returning to fit resets the pan rather than leaving a stray offset
	assert.deepEqual(clamp_view({ scale: 1, x: 137, y: -42 }, box, wide), FIT)
	assert.deepEqual(toggle_view({ scale: 1.4, x: 60, y: -30 }, box, wide, { x: 500, y: 460 }), FIT)
	assert.deepEqual(key_view({ scale: 3, x: 200, y: -100 }, box, wide, "0"), FIT)
})

test("a double tap toggles fit ↔ the ceiling, anchored where it was tapped", () => {
	const point = { x: 260, y: 640 }
	const inn = toggle_view(FIT, box, wide, point)
	assert.equal(inn.scale, MAX_SCALE, "the ceiling: MAX_SCALE × fit, past 1:1")
	assert.deepEqual(inn, zoom_at(FIT, box, wide, point, MAX_SCALE), "anchored at the tap")
	assert.deepEqual(toggle_view(inn, box, wide, point), FIT, "and back, pan and all")

	// A picture the fit already enlarges reaches the same cap
	assert.equal(toggle_view(FIT, box, small, point).scale, MAX_SCALE)
	// A double tap at the ceiling is a zoom out, never a doubled-in ceiling
	assert.deepEqual(toggle_view({ scale: 1.0001, x: 3, y: 1 }, box, wide, point), FIT)
})

test("keys: a step in, a step out, fit, and arrows that pan", () => {
	const middle = { x: box.x + box.width / 2, y: box.y + box.height / 2 }
	assert.deepEqual(key_view(FIT, box, wide, "+"), zoom_at(FIT, box, wide, middle, KEY_STEP))
	assert.deepEqual(key_view(FIT, box, wide, "="), key_view(FIT, box, wide, "+"))
	assert.deepEqual(key_view(FIT, box, wide, "-"), zoom_at(FIT, box, wide, middle, 1 / KEY_STEP))
	assert.deepEqual(key_view(FIT, box, wide, "_"), key_view(FIT, box, wide, "-"))
	assert.equal(key_view(FIT, box, wide, "-").scale, 1, "fit is the floor")
	assert.equal(key_view(FIT, box, wide, "+").scale, KEY_STEP)
	assert.deepEqual(key_view({ scale: 2, x: 10, y: 10 }, box, wide, "0"), FIT)
	// A key's step is clamped by the same ceiling as every other road
	assert.equal(key_view({ scale: 2, x: 0, y: 0 }, box, wide, "+").scale, 2 * KEY_STEP)
	assert.equal(key_view({ scale: MAX_SCALE, x: 0, y: 0 }, box, wide, "+").scale, MAX_SCALE)

	// An arrow pushes the view, so the picture moves the other way — the way
	// a page scrolls — and an arrow at fit pans nothing at all
	const zoomed = { scale: 2, x: 0, y: 0 }
	assert.equal(key_view(zoomed, box, wide, "ArrowLeft").x, PAN_STEP)
	assert.equal(key_view(zoomed, box, wide, "ArrowRight").x, -PAN_STEP)
	assert.equal(key_view(zoomed, box, wide, "ArrowUp").y, PAN_STEP)
	assert.equal(key_view(zoomed, box, wide, "ArrowDown").y, -PAN_STEP)
	assert.deepEqual(key_view(FIT, box, wide, "ArrowRight"), FIT, "nothing to pan")

	// Keys that are not the zoom's: the caller walks, or does nothing
	for (const k of ["Escape", "Enter", "a", "PageUp", undefined]) {
		assert.equal(key_view(FIT, box, wide, k), undefined)
	}
})

test("same: the question a key handler asks before it claims a key", () => {
	const arrow = key_view(FIT, box, wide, "ArrowLeft")
	const plus = key_view(FIT, box, wide, "+")
	const minus = key_view(FIT, box, wide, "-")
	assert.equal(same(FIT, { scale: 1, x: 0, y: 0 }), true)
	assert.equal(same(FIT, arrow), true, "at fit an arrow pans nothing")
	assert.equal(same(FIT, plus), false, "a step in is a change")
	assert.equal(same(FIT, minus), true, "the floor holds")
})

test("the numbers a finger's own gesture is judged by", () => {
	assert.equal(TAP_SLOP, 8)
	assert.equal(DOUBLE_MS, 320)
	assert.equal(MAX_SCALE, 8)
	assert.ok(KEY_STEP > 1)
	assert.ok(PAN_STEP > 0)
	assert.deepEqual(FIT, { scale: 1, x: 0, y: 0 })
})

// `Details.svelte` is read as text, like `lint_islands.test.js` reads
// `Link.svelte`: a component cannot be imported here, but the one thing this
// rule is about — that both gestures stand down on the *same* set of controls
// — is a fact about the source.
const details = readFileSync(new URL("./Details.svelte", import.meta.url), "utf8")
const body_of = (from, to) =>
	details.slice(details.indexOf(`function ${from}(`), details.indexOf(`function ${to}(`))

/**
 * **One arbiter for "this press belongs to a control".** The pointers road
 * refused `button, a, input, select, textarea, video, audio` and the
 * swipe-to-walk road only `video, audio, button`, so a sideways drag on a
 * video's scrub (`[role="slider"]`) or on the volume field both scrubbed and
 * walked to the next record. One constant, read by both, is the fix — and the
 * second list drifting back in is what this cell stops.
 */
test("one arbiter: both gestures stand down on the same controls", () => {
	const decls = [...details.matchAll(/const CONTROL = (["'])(.*)\1/g)]
	assert.equal(decls.length, 1, "one selector, spelled once")
	const parts = decls[0][2].split(",").map((s) => s.trim())
	for (const part of ["button", "a", "input", "select", "textarea", "video", "audio", '[role="slider"]'])
		assert.ok(parts.includes(part), `CONTROL covers ${part}`)

	for (const [what, from, to] of [
		["the pointers road", "on_pointer_down", "on_pointer_move"],
		["the swipe-to-walk road", "on_touch_start", "on_touch_end"],
	]) {
		const body = body_of(from, to)
		assert.match(body, /closest\?\.\(CONTROL\)/, `${what} reads CONTROL`)
		assert.ok(
			!/closest\?\.\(\s*["']/.test(body),
			`${what} still carries a selector list of its own`
		)
	}
})

// The two rules the stutter was made of (owner, 2026-11-02: "not JUST 1
// point, it's an entire range … as if there was a hot loop there"). Both are
// text facts about `Details.svelte`, like `CONTROL` above: an engine that
// re-rasterises a scaled `<img>` mid-paint cannot be read here, but *when* we
// let it, and *when* a rung is allowed to re-select, can.

/** One named arrow's body, from its declaration to the next `\n\t}` */
const arrow = (name) => {
	const at = details.indexOf(`const ${name} = `)
	assert.ok(at > 0, `${name} is declared`)
	return details.slice(at, details.indexOf("\n\t}", at))
}

test("the ladder never climbs under a hand, and climbs when it lets go", () => {
	const ask = arrow("ask")
	assert.match(
		ask,
		/if \(gesturing\) return/,
		"a `sizes` rewrite re-selects and re-decodes the picture; it must not happen mid-gesture"
	)
	const end = arrow("end")
	assert.match(end, /gesturing = false/)
	assert.match(
		end,
		/ask\(zoom\.scale\)/,
		"the climb the gesture froze is asked again on the way out, or the picture never sharpens"
	)
	// Every road into a gesture that has no `pointerup` of its own is closed
	// by a timer: a wheel burst, or Safari's `gestureend`.
	assert.match(arrow("end_later"), /setTimeout\(end, HOLD_MS\)/)
	assert.match(details, /addEventListener\("gestureend", finish\)/)
})

test("a gesture that rescales holds one raster of the picture", () => {
	const set = arrow("set_zoom")
	assert.match(
		set,
		/if \(gesturing && next\.scale !== zoom\.scale\) hold_raster\(\)/,
		"only a scale change needs the hold: a pan paints the same pixels at the same size"
	)
	const hold = arrow("hold_raster")
	assert.match(hold, /drawImage\(im, 0, 0, w, h\)/, "the picture copied once, at its rung's own pixels")
	assert.match(hold, /im\.style\.visibility = "hidden"/, "the `<img>` stands down behind the copy")
	assert.match(arrow("drop_raster"), /removeProperty\("visibility"\)/, "and comes back sharp on release")
	assert.match(details, /class:shown=\{holding\}/, "the copy is only on screen while the hand is")
})
