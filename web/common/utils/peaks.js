/**
 * **An audio's face, as numbers** — the whole of the waveform's arithmetic, and
 * nothing that touches a DOM.
 *
 * A sound used to wear a baked PNG: `showwavespic` decodes the whole track once
 * per width asked (`slepau/kurji/src/db/task/convert.rs::waveform`), in one
 * colour, with nothing to scrub, fill or animate. The owner's ruling is that
 * kurji hands out the numbers and the browser draws the waveform: one artifact
 * for every width, every screen, every theme. This is the client half of that
 * contract — `GET /kurji/kurji/{id}/peaks` answers
 *
 *     { "v": 1, "buckets": 2000, "secs": 279.32, "scale": "sqrt-peak",
 *       "peaks": "<base64 of 2000 uint8>" }
 *
 * one byte per bucket, sqrt-scaled peak amplitude, `0..255` = `0..1` — and
 * everything below turns those bytes into a shape.
 *
 * **One resampling rule.** [`fold`] is the only place a bucket count changes.
 * Down it takes the *loudest* bucket in each window, because a mean would erase
 * exactly the transients a waveform is for (a snare would vanish into the room
 * tone around it). Up it repeats the nearest bucket, because a stretch must not
 * invent a shape. Every pose folds through here, so a strip and a ring of the
 * same recording are the same outline at different lengths — which is what lets
 * a person know a voice by its face.
 *
 * The drawing is `@comps/Waveform.svelte`; the numbers live here so `node
 * --test` can pin them, where there is no SVG.
 */

/** The thinnest a column (or the ring's band) may get, as a fraction of the
 *  half-height: a silent recording draws a hairline, not a void. A face must
 *  never read as "there is no sound here" when the truth is "this sound is
 *  quiet", and a fade to nothing would look like a broken face. */
export const FLOOR = 0.06;

/** The most a payload may ask us to draw — not a contract limit, a sanity
 *  limit: this is the client's own ceiling on a path's size. */
export const MAX_BUCKETS = 8192;

/** base64 → the peak bytes. A payload whose length is not the `buckets` the
 *  door promised is a payload we cannot place time along, so it is refused
 *  rather than drawn at the wrong length. */
export function unpack(base64, buckets) {
	if (typeof base64 !== "string") throw new TypeError("peaks: no payload");
	const raw = atob(base64);
	const out = new Uint8Array(raw.length);
	for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
	if (buckets != null) {
		const want = Number(buckets);
		if (!Number.isFinite(want) || want <= 0 || want > MAX_BUCKETS)
			throw new RangeError(`peaks: ${want} buckets is not a bucket count`);
		if (out.length !== want)
			throw new RangeError(`peaks: ${out.length} buckets, expected ${want}`);
	}
	return out;
}

/**
 * `n` columns from `peaks` — **max-fold down, nearest index up**: the one
 * resampling rule (see the header). A `null` or empty payload is `n` zeroes,
 * which is the hairline the caller draws for a face it does not have.
 */
export function fold(peaks, n) {
	const src = peaks ?? [];
	const cols = Math.max(0, Math.floor(Number(n) || 0));
	const out = new Uint8Array(cols);
	if (!cols || !src.length) return out;
	// Up: the nearest bucket. The stretch is a drawing convenience, never a
	// second measurement — so it repeats, it does not interpolate.
	if (src.length <= cols) {
		const last = src.length - 1;
		for (let i = 0; i < cols; i++)
			out[i] = src[cols === 1 ? 0 : Math.round((i * last) / (cols - 1))];
		return out;
	}
	// Down: the loudest bucket in the window. Windows tile the source exactly,
	// so every bucket is heard by the column it belongs to.
	for (let i = 0; i < cols; i++) {
		const from = Math.floor((i * src.length) / cols);
		const to = Math.max(from + 1, Math.floor(((i + 1) * src.length) / cols));
		let top = 0;
		for (let j = from; j < to; j++) if (src[j] > top) top = src[j];
		out[i] = top;
	}
	return out;
}

/** Two decimals is finer than a pixel of any strip, and keeps a 240-column path
 *  a few kilobytes instead of tens. */
const px = (v) => Math.round(v * 100) / 100;

/**
 * The strip, as data: **one point per column**, `{x, y}` in the SVG's user
 * units. `w` and `h` are the *drawing's* units, not the box's — the element is
 * stretched to whatever the layout gives it (`preserveAspectRatio="none"`), so
 * the column count is the shape's, not the screen's, and every width of the
 * same strip is the same artifact.
 *
 * A column is centred in its own unit (`x = i + 0.5`); its height is the
 * amplitude, measured **the full height of the drawing and up from the floor**,
 * because the sound's face is **a line going up and down** (the owner's ruling,
 * 2026-11-01) and the box it is given is the range it must use: silence on the
 * floor, the loudest bucket on the top edge.
 */
export function strip_columns(peaks, w, h, floor = FLOOR) {
	const width = Math.max(1, Math.round(Number(w) || 0));
	const height = Math.max(0, Number(h) || 0);
	const cols = fold(peaks, width);
	const out = [];
	for (let i = 0; i < width; i++) {
		// 0..1 of the height, never below the floor: the floor is what keeps a
		// quiet recording a *line* rather than an absence
		const amp = Math.max(floor, cols[i] / 255);
		out.push({ x: i + 0.5, y: height - height * amp });
	}
	return out;
}

/** The strip's `d`: **one open polyline**, column to column.
 *
 * A line, stroked — never filled. The strip's whole trick is that its units are
 * stretched to whatever the layout gives it (`preserveAspectRatio="none"`), so
 * the stroke is drawn with `vector-effect: non-scaling-stroke` (the component's
 * own business): the path is the *shape*, and its weight is a pixel on every
 * screen rather than a width nobody chose. Columns drawn as separate strokes
 * were the stripy version of this — a comb of gaps at one size and slabs at the
 * next.
 */
export function strip_path(columns) {
	if (!columns?.length) return "";
	return `M${columns.map(({ x, y }) => `${px(x)} ${px(y)}`).join("L")}`;
}

/**
 * The ring, as data: per bucket, **one point** — `{x, y}` — **from 12 o'clock,
 * clockwise**, because that is the way a hand reads a dial and the way every
 * clock in this product turns. The radius is the bucket's amplitude above a
 * floor: `inner` is where a silent recording's line sits, so silence is still a
 * ring (a hole in the middle of a face is indistinguishable from "nothing
 * loaded"). `radius` is where the loudest bucket reaches.
 *
 * The same line as the strip, closed on itself — the sketch's sound wheel is
 * the sound's own path, not a band.
 */
export function ring_points(peaks, radius, inner, floor = FLOOR) {
	const r = Math.max(0, Number(radius) || 0);
	const base = Math.min(Math.max(0, Number(inner) || 0), r);
	const len = peaks?.length ?? 0;
	const out = [];
	for (let i = 0; i < len; i++) {
		const a = -Math.PI / 2 + (i / len) * Math.PI * 2;
		const amp = Math.max(floor, peaks[i] / 255);
		const at = base + (r - base) * amp;
		out.push({ x: Math.cos(a) * at, y: Math.sin(a) * at });
	}
	return out;
}

/** The ring's `d`: the line round and closed, whatever the bucket count. */
export function ring_path(points) {
	if (!points?.length) return "";
	return `M${points.map((p) => `${px(p.x)} ${px(p.y)}`).join("L")}Z`;
}

/**
 * Where on the dial a point is, as a fraction `0..1` from 12 o'clock clockwise
 * — the ring pose's one piece of hit-testing, kept here so the component has no
 * trigonometry and this can be cell-tested.
 */
export function turn_at(dx, dy) {
	const a = Math.atan2(Number(dx) || 0, -(Number(dy) || 0));
	const t = a / (Math.PI * 2);
	return t < 0 ? t + 1 : t;
}

/**
 * Which bucket the play head is on — clamped, and total-free: a head past the
 * end sits on the last bucket, and a position of zero on the first. `secs` is
 * the payload's own length (the artifact's), so the head and the shape agree
 * even before the element has measured anything.
 */
export function index_at(position, secs, buckets) {
	const n = Math.max(0, Math.floor(Number(buckets) || 0));
	if (!n) return 0;
	const total = Number(secs);
	const at = Number(position);
	if (!(total > 0) || !Number.isFinite(at) || at <= 0) return 0;
	return Math.min(n - 1, Math.floor((at / total) * n));
}
