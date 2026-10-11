/**
 * Kurji's zoom — the arithmetic of looking closer, whole and pure.
 *
 * The stage's picture is `object-fit: contain`, the geometry
 * `viewer.js::off_picture` already spells: painted at *fit* scale, centred in
 * the stage's box. A **view** is `{scale, x, y}` — the picture drawn at
 * `scale` times that fit, with its centre `x`/`y` screen pixels from the
 * stage's own centre. `scale: 1, x: 0, y: 0` is therefore exactly fit, which
 * is why the component's whole transform is `translate(x, y) scale(scale)`
 * about the centre: one state, one place it is clamped, and every road in
 * (a point's zoom, a pinch, a wheel, a double tap, a key) is one call
 * returning the next view.
 *
 * Pure on purpose: nothing here reads an element, a screen or an event object
 * beyond the numbers it carries — a `box` is a `getBoundingClientRect`-shaped
 * `{x, y, width, height}`, a `natural` is `[width, height]`, a `point` is
 * `{x, y}` in client coordinates. `Details.svelte` owns the DOM, the element
 * and the events; `zoom.test.js` holds these cells.
 */

/** The most the fit may be multiplied by when 1:1 would be a silly ceiling —
 *  a picture smaller than the box, which the fit already enlarges. */
export const MAX_SCALE = 8
/** Wheel travel, in pixels, that doubles the scale (a plain wheel) */
export const WHEEL_PX = 400
/** …and the same for a trackpad pinch, which arrives as a wheel with
 *  `ctrlKey` (a Mac or a Windows precision touchpad) and is far finer: a
 *  pinch is a control whose whole travel is a doubling or two. */
export const PINCH_PX = 200
/** One `deltaMode: 1` wheel line, in pixels — a line of text is about this */
export const LINE_PX = 16
/** A keyboard step: `+` and `-` multiply the scale by this */
export const KEY_STEP = 1.4
/** A keyboard arrow pan, in stage pixels */
export const PAN_STEP = 64
/** How far a pointer may wander and still be a tap, not a drag */
export const TAP_SLOP = 8
/** Two taps closer together than this are a double tap */
export const DOUBLE_MS = 320

/** Fit: the state every walk starts in, and what double-tap returns to */
export const FIT = Object.freeze({ scale: 1, x: 0, y: 0 })

/**
 * The scale a picture is painted at to *fit*: natural pixels → screen pixels.
 * 1 when there is nothing to judge by (no box yet, no natural pixels), which
 * leaves every clamp at fit rather than at a division by zero.
 */
export function fit_scale(box, natural) {
	const w = natural?.[0] ?? 0
	const h = natural?.[1] ?? 0
	if (!w || !h || !box?.width || !box?.height) return 1
	return Math.min(box.width / w, box.height / h)
}

/**
 * The most `scale` may be. The honest ceiling is **1:1** — one picture pixel
 * to one screen pixel — wherever the fit shrinks the picture, since past that
 * the screen is inventing detail; a picture *smaller* than the box is already
 * enlarged by the fit, so 1:1 is below fit and unreachable, and the ceiling
 * is `MAX_SCALE` instead. `zoom.test.js` pins both sides.
 */
export function ceiling(box, natural, max = MAX_SCALE) {
	const one = 1 / fit_scale(box, natural)
	return one > 1 ? Math.min(max, one) : max
}

/**
 * One axis of the pan clamp. The picture may slide only as far as it still
 * *covers* the stage on that axis; where it is smaller than the stage it is
 * held centred (`0`). That is the stronger reading of the brief's "never
 * panned entirely off the surface", and it is what makes returning to fit
 * land on a clean `0, 0` instead of a stray offset: at fit the picture is
 * the stage's size or smaller on both axes.
 */
const band = (offset, drawn, room) => {
	const slack = (drawn - room) / 2
	if (slack <= 0) return 0
	return offset > slack ? slack : offset < -slack ? -slack : offset
}

/** **The one place a view is made legal**: scale within [fit, ceiling], pan
 *  within what the stage can still show. */
export function clamp_view(view, box, natural, max = MAX_SCALE) {
	// Nothing to look at (no natural pixels) or nothing to look into (no box
	// yet): the geometry is unknown, and the only honest view is fit
	if (!natural?.[0] || !natural?.[1] || !box?.width || !box?.height) return { ...FIT }
	const scale = Math.min(ceiling(box, natural, max), Math.max(1, view?.scale || 1))
	const k = fit_scale(box, natural)
	return {
		scale,
		x: band(view?.x || 0, (natural?.[0] ?? 0) * k * scale, box.width),
		y: band(view?.y || 0, (natural?.[1] ?? 0) * k * scale, box.height),
	}
}

/**
 * The anchor maths every zooming road shares: about `anchor` (client
 * coordinates), scale the view by `factor` and shift the result by `shift`
 * screen pixels (a pinch's own travel). A point under the anchor keeps it.
 */
function anchored(here, box, natural, anchor, factor, shift, max) {
	const scale = Math.min(ceiling(box, natural, max), Math.max(1, here.scale * factor))
	// The factor the clamp actually allowed: anchoring with the asked-for one
	// would slide the picture under the cursor on the frame the ceiling lands
	const f = here.scale ? scale / here.scale : 1
	const dx = anchor.x - (box.x + box.width / 2)
	const dy = anchor.y - (box.y + box.height / 2)
	return clamp_view(
		{
			scale,
			x: here.x * f + dx * (1 - f) + (shift?.x ?? 0),
			y: here.y * f + dy * (1 - f) + (shift?.y ?? 0),
		},
		box,
		natural,
		max
	)
}

/**
 * **Zoom around a point**: what is under `point` stays under it. This is
 * `off_picture`'s containment read backwards — a factor per wheel notch, per
 * pinch frame or per keypress, and the pan that keeps the point still.
 */
export function zoom_at(view, box, natural, point, factor, max) {
	return anchored(clamp_view(view, box, natural, max), box, natural, point, factor, null, max)
}

/** Two fingers as one gesture: their midpoint, and how far apart they are */
export function spread(a, b) {
	return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, d: Math.hypot(b.x - a.x, b.y - a.y) }
}

/**
 * **A pinch**: `from` and `to` are two `spread`s — the fingers as they were
 * and as they are. The scale is the distance ratio, the anchor is the
 * midpoint they started on, and the midpoint's own travel becomes a pan, so a
 * two-finger *drag* pans instead of pinching in place.
 */
export function pinch_at(view, box, natural, from, to, max) {
	const ratio = from.d > 0 && to.d > 0 ? to.d / from.d : 1
	return anchored(clamp_view(view, box, natural, max), box, natural, from, ratio, {
		x: to.x - from.x,
		y: to.y - from.y,
	}, max)
}

/** A wheel event's `deltaY` in pixels, whatever mode the browser sent it in:
 *  pixels as they are, lines as text lines, pages as the stage's own height. */
export function delta_px(e, box, line = LINE_PX) {
	const d = e?.deltaY ?? 0
	if (e?.deltaMode === 1) return d * line
	if (e?.deltaMode === 2) return d * (box?.height || line)
	return d
}

/**
 * **A wheel**: `deltaY` → a factor, anchored where the pointer is. Positive
 * deltaY (scrolling down, fingers pushing away) zooms *out*; `ctrlKey` is the
 * road a trackpad's two-finger pinch takes on a Mac or a Windows precision
 * touchpad (the browser turns the pinch into a wheel with ctrlKey set and
 * never fires a `gesturestart`), and it is finer — `PINCH_PX`, not
 * `WHEEL_PX`. A wheel with no vertical travel is not ours to interpret.
 */
export function wheel_view(view, box, natural, e, max) {
	const px = delta_px(e, box)
	if (!px) return clamp_view(view, box, natural, max)
	const step = e?.ctrlKey ? PINCH_PX : WHEEL_PX
	return zoom_at(view, box, natural, { x: e.clientX, y: e.clientY }, 2 ** (-px / step), max)
}

/**
 * **A double tap / double click**: fit ↔ the ceiling, anchored at the point
 * tapped — unless that point cannot hold what is under it (clamping), in
 * which case the clamp wins and the picture slides back to where it can be.
 * Coming *out* of a zoom returns to fit exactly, pan and all.
 */
export function toggle_view(view, box, natural, point, max) {
	const here = clamp_view(view, box, natural, max)
	if (here.scale > 1) return { ...FIT }
	return zoom_at(here, box, natural, point, ceiling(box, natural, max), max)
}

/** Move the picture by `dx`/`dy` screen pixels from `view` */
export function pan_view(view, box, natural, dx, dy, max) {
	const here = clamp_view(view, box, natural, max)
	return clamp_view({ scale: here.scale, x: here.x + dx, y: here.y + dy }, box, natural, max)
}

/**
 * **A key**, or `undefined` for a key the zoom has no use for. `+`/`-` step
 * about the middle of the stage (the keyboard has no cursor), `0` is fit, and
 * an arrow *pushes the view* that way — so the picture moves the other way,
 * the way a page scrolls, which is what makes an arrow reveal the edge it
 * points at. Zoomed out (at fit) an arrow pans nothing and the caller is free
 * to let it walk instead (`Details.svelte`).
 */
export function key_view(view, box, natural, key, max) {
	const here = clamp_view(view, box, natural, max)
	const middle = { x: box.x + box.width / 2, y: box.y + box.height / 2 }
	switch (key) {
		case "+":
		case "=":
			return zoom_at(here, box, natural, middle, KEY_STEP, max)
		case "-":
		case "_":
			return zoom_at(here, box, natural, middle, 1 / KEY_STEP, max)
		case "0":
			return { ...FIT }
		case "ArrowLeft":
			return pan_view(here, box, natural, PAN_STEP, 0, max)
		case "ArrowRight":
			return pan_view(here, box, natural, -PAN_STEP, 0, max)
		case "ArrowUp":
			return pan_view(here, box, natural, 0, PAN_STEP, max)
		case "ArrowDown":
			return pan_view(here, box, natural, 0, -PAN_STEP, max)
		default:
			return undefined
	}
}

/** Two views the same? — the question a key handler asks before claiming a key */
export const same = (a, b) => a.scale === b.scale && a.x === b.x && a.y === b.y
