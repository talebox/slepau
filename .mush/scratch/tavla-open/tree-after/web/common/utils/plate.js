/**
 * A gear, as a bitmap — the one way found to move a big one smoothly.
 *
 * An svg path is re-rastered on the CPU every time its transform moves, and
 * what that costs is the *area it invalidates* rather than what it draws.
 * Measured on a phone: one gear grown to the screen's corners costs 40–100ms a
 * frame, and seven of them gliding into their seats drops a third of the
 * frames in the flight. None of the obvious economies touch it — a plain
 * circle in place of the 98-segment gear measures the same, so does dropping
 * the stroke, so does turning anti-aliasing off. Hiding the path is the only
 * thing that helps, which is the tell: it is the raster, not the geometry.
 *
 * A bitmap is a texture, and the compositor scales and spins one for free. So
 * while a gear is in flight it is drawn *once* into a canvas, the svg node
 * stands down, and every frame after that is one transform on a layer.
 *
 * Two callers: the launcher's dive (`Machine.svelte`, one gear covering the
 * screen) and home's glide (`Gears.svelte`, every gear at once). Both hand the
 * paints in rather than have this file read the DOM — the colours are the
 * svg's own, asked of the node the plate stands in for, and only the caller
 * knows which node that is.
 */

/** a little air round the tip circle, so the stroke's outer half isn't clipped
 *  by the canvas edge */
const AIR = 1.06;
/** a colour nothing in the machine uses, for `took` */
const SENTINEL = "#010203";

/**
 * How big a bitmap a gear of this many css pixels is worth.
 *
 * Deliberately under-sampled: three quarters of the span's device pixels, and
 * at most two. What the plate carries while it is *bigger* than it was drawn
 * is the flat interior, which has no detail to lose, and the trip is over in
 * half a second. Sampling at full device density measured indistinguishable
 * and cost four times the texture — which is a phone's memory bus, once per
 * gear, on the one frame that can least afford it.
 */
export function plate_size(span, lo = 128, hi = 1280, factor = 0.75) {
	const dpr = Math.min(globalThis.devicePixelRatio || 1, 2);
	return Math.max(lo, Math.min(hi, Math.round(span * dpr * factor)));
}

/**
 * Set a canvas paint, and say whether it landed.
 *
 * `fillStyle = "url(#grad)"` is not an error, it is a no-op — the old paint
 * stays and the gear comes out in whatever was there before, which on a fresh
 * context is black. So it is written over a colour nothing uses and read back.
 */
function took(ctx, key, paint) {
	if (!paint || paint === "none") return false;
	ctx[key] = SENTINEL;
	ctx[key] = paint;
	return ctx[key] !== SENTINEL;
}

/**
 * Give a canvas the gear's own box — the tip circle, centred on the element's
 * origin — and a context drawing in the gear's own units, so that whatever
 * goes in is placed by the caller's existing transform.
 *
 * Everything here can fail on somebody's phone, and the failures are all
 * silent: a canvas past the device's area cap comes back a different size, a
 * context can simply be refused. So it returns null rather than a broken
 * plate, and the caller keeps the svg.
 */
function open_plate(cv, tip, size, box) {
	if (!cv || !(tip > 0) || !(size > 0) || !(box > 0)) return null;
	cv.width = cv.height = size;
	if (cv.width !== size) return null;
	const ctx = cv.getContext("2d");
	if (!ctx) return null;
	ctx.clearRect(0, 0, size, size);
	ctx.translate(size / 2, size / 2);
	ctx.scale(size / 2 / (tip * AIR), size / 2 / (tip * AIR));
	cv.style.width = cv.style.height = `${2 * box}px`;
	cv.style.margin = `${-box}px 0 0 ${-box}px`;
	cv.style.transformOrigin = `${box}px ${box}px`;
	return ctx;
}

/**
 * Draw one gear into a canvas.
 *
 * @param cv    the canvas to draw into
 * @param path  the gear's `d`, centred on its own origin
 * @param tip   its tip radius, in the path's units
 * @param size  the raster, square, in device pixels (`plate_size`)
 * @param box   the radius the canvas is to have on screen at scale 1, in the
 *              css pixels the caller's transform scales
 * @param fill  the gear's fill, as the svg computed it
 * @param stroke,width  …and its stroke, in the path's units
 * @returns whether the plate can be shown
 */
export function draw_plate(cv, { path, tip, size, box, fill, stroke, width }) {
	if (!path) return false;
	try {
		const ctx = open_plate(cv, tip, size, box);
		if (!ctx) return false;
		const filled = took(ctx, "fillStyle", fill);
		const lined = width > 0 && took(ctx, "strokeStyle", stroke);
		// nothing a canvas can paint — a gradient paint-server, say. The svg can
		// draw it and we can't, so let it.
		if (!filled && !lined) return false;
		const d = new Path2D(path);
		if (filled) ctx.fill(d);
		if (lined) {
			ctx.lineWidth = width;
			ctx.stroke(d);
		}
		return true;
	} catch {
		return false;
	}
}

/**
 * …and the word on it, in a plate of its own.
 *
 * Its own, because the gear turns and the word does not — the svg says the
 * same thing by making the label the metal's *sibling*, and a texture that has
 * to hold still while another one spins has to be a second texture. It wears
 * the gear's box all the same, so both ride one pose; and it is drawn a little
 * denser than the metal, because a soft letter reads as a mistake where a soft
 * tooth doesn't.
 *
 * @param text  the word
 * @param font  a css `font` shorthand, sized in the gear's own units
 * @param fill  its colour, as the svg computed it
 */
export function draw_word(cv, { text, tip, size, box, font, fill }) {
	if (!text || !font) return false;
	try {
		const ctx = open_plate(cv, tip, size, box);
		if (!ctx) return false;
		if (!took(ctx, "fillStyle", fill)) return false;
		ctx.font = font;
		// the svg's `text-anchor: middle` and `dy` centring (see TEXT_DY) —
		// canvas computes `middle` robustly on every engine, so no nudge here
		ctx.textAlign = "center";
		ctx.textBaseline = "middle";
		ctx.fillText(text, 0, 0);
		return true;
	} catch {
		return false;
	}
}
