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
 *     { "v": 1, "buckets": 200, "secs": 279.32, "scale": "sqrt-peak",
 *       "peaks": "<base64 of 200 uint8>" }
 *
 * one byte per bucket, sqrt-scaled peak amplitude, `0..255` = `0..1` — and
 * everything below turns those bytes into a shape. **How many buckets is the
 * recording's own length's answer** ([`buckets_for`]: one per quarter second,
 * floored at 200 and capped at 2000), and the body's `buckets` is that
 * payload's real count, never a constant.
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

/** The fewest and the most buckets an artifact holds — the floor that gives a
 *  short clip the detail it can use, and the cap past which a long recording
 *  pays for shape nobody can see. Also the client's own sanity ceiling on a
 *  payload's size: no artifact, old or new, holds more than this. Mirrors
 *  `slepau/kurji/src/derive/peaks.rs::MIN_BUCKETS` / `MAX_BUCKETS`.
 */
export const MIN_BUCKETS = 200;
export const MAX_BUCKETS = 2000;

/** One bucket per quarter second — the rate [`buckets_for`] counts a
 *  recording at, and the client's spelling of
 *  `slepau/kurji/src/derive/peaks.rs::BUCKETS_PER_SEC`. The count is not
 *  carried in the payload's bytes, so a rate that drifted on either side is
 *  a length check that refuses a valid artifact (or `unpack` that throws). */
export const BUCKETS_PER_SEC = 4;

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

/**
 * **Two faces, part way between** — the morph a new record's wave is drawn with
 * (`@comps/Waveform.svelte`): `t` from 0 to 1, `n` columns, the old series at
 * the left and the new one at the right.
 *
 * **Two lengths are resampled, never truncated.** A payload's bucket count is
 * its own record's (`buckets_for`), so two tracks can arrive at 200 and 800
 * buckets while the box's `n` fits neither or both. Both are [`fold`]ed to `n`
 * first — max-down, nearest-up, the one resampling rule (`web/common/utils/
 * peaks.js:69`) — so the morph is a lerp of two amplitudes per column and
 * *neither* series loses its head or its tail: what moves is the same sound at
 * the drawing's resolution, which is what the still frames either side already
 * draw. Morphing only the shared head would cut one record at a proportion no
 * record owns.
 *
 * `t` is clamped; `0` is `from` and `1` is `to`, exactly as each is drawn at
 * rest (`fold(from, n)` / `fold(to, n)`), so a caller may finish on the shape it
 * will keep — no last-frame jump.
 */
export function blend(from, to, t, n) {
	const width = Math.max(0, Math.floor(Number(n) || 0));
	const a = fold(from, width);
	const b = fold(to, width);
	const k = Math.min(1, Math.max(0, Number(t) || 0));
	const out = new Uint8Array(width);
	for (let i = 0; i < width; i++) out[i] = Math.round(a[i] + (b[i] - a[i]) * k);
	return out;
}

/** Two decimals is finer than a pixel of any strip, and keeps a few thousand
 *  columns a few kilobytes instead of tens. */
const px = (v) => Math.round(v * 100) / 100;

/**
 * **How many buckets a recording's artifact holds** — one per quarter second,
 * floored at 200 (a short clip deserves the detail) and capped at 2000 (a long
 * recording stops paying for shape nobody can see), deterministic in the
 * record's own duration. This is the client's spelling of the server's rule,
 * `slepau/kurji/src/derive/peaks.rs::buckets` (one per
 * [`BUCKETS_PER_SEC`], floored at [`MIN_BUCKETS`] and capped at
 * [`MAX_BUCKETS`]), and the two move together: the
 * count is not carried in the payload's bytes, so each side recomputes it from
 * the same duration and a stale artifact is one whose length disagrees.
 *
 * A client that cached an older payload still holds a coherent one: the body's
 * `buckets` is that payload's real count, so its shape and its playhead are
 * one recording's — only denser than today's server would draw.
 */
export function buckets_for(secs) {
	const want = Math.round(Math.max(0, Number(secs) || 0) * BUCKETS_PER_SEC);
	return Math.max(MIN_BUCKETS, Math.min(MAX_BUCKETS, want));
}

/**
 * **How many columns the strip draws: one per two device pixels.** A column per
 * device pixel was the other extreme and it read as a hairy line — the owner's
 * verdict (*dial it back a bit*) after the fixed 240 was too coarse: two device
 * pixels is the middle, the finest a screen shows without drawing noise, and
 * the bounds keep a tile from being sticks and a 4K desk from paying for a
 * shape nobody sees.
 *
 * The count is only half the rule — see [`columns_used`], which never draws
 * more columns than the payload has buckets.
 */
export const COLUMNS_MIN = 120;
export const COLUMNS_MAX = 800;
export function columns_for(width, dpr = 1) {
	const px = Math.max(0, Number(width) || 0) * Math.max(1, Number(dpr) || 1);
	if (!(px > 0)) return COLUMNS_MIN;
	return Math.max(COLUMNS_MIN, Math.min(COLUMNS_MAX, Math.round(px / 2)));
}

/** **Never finer than the data.** A column count the space allows is a cap,
 *  not a plan: a payload of `buckets` buckets drawn at more columns is a
 *  staircase of repeats, which is not detail — it is a lie about the data's
 *  resolution. The one rule both poses obey: the strip through
 *  [`columns_used`], the dial through [`ring_used`]. An empty payload keeps
 *  the space's count (the flat hairline a face with no numbers is drawn as). */
function capped(want, buckets) {
	const have = Math.max(0, Math.floor(Number(buckets) || 0));
	return have ? Math.min(want, have) : want;
}

/** The strip's column count: the box's ask ([`columns_for`]), capped by the
 *  payload's own bucket count. */
export function columns_used(width, dpr = 1, buckets = 0) {
	return capped(columns_for(width, dpr), buckets);
}

/**
 * **The dial's point count**: one point per two device pixels *of rim*, since
 * a ring is read along its circumference rather than across its width — 180
 * points round a 700px face is a facet every twelve pixels, which the eye finds
 * as a polygon (the same complaint, one pose over). Bounded like the strip's.
 */
export const RING_MIN = 180;
export const RING_MAX = 1400;
export function ring_n_for(width, dpr = 1) {
	const rim = Math.PI * Math.max(0, Number(width) || 0) * Math.max(1, Number(dpr) || 1);
	if (!(rim > 0)) return RING_MIN;
	return Math.max(RING_MIN, Math.min(RING_MAX, Math.round(rim / 2)));
}

/** The dial's point count, capped by the payload's own bucket count — the
 *  same rule as [`columns_used`], one pose over. */
export function ring_used(width, dpr = 1, buckets = 0) {
	return capped(ring_n_for(width, dpr), buckets);
}

/**
 * The strip, as data: **one point per column**, `{x, y}` in the drawing's own
 * units — and for the strip those *are* its box's pixels: `Waveform` measures
 * the box and hands it back as the strip's `viewBox`, so a `stroke-width` is a
 * weight in pixels and nothing is stretched. `w` is the column count, the
 * caller's to choose ([`columns_used`]: the box's ask, capped by the payload),
 * and `x` is a column index the caller spreads across the box (a column per two
 * device pixels). The same drawing at a wider column count is the same sound
 * drawn finer.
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
 * A line, stroked — never filled. Its weight is the drawing's own
 * `stroke-width`, which is a pixel because the strip's units are its box's
 * pixels (see [`strip_columns`]): the path is the *shape* and the rule is the
 * weight. Columns drawn as separate strokes were the stripy version of this — a
 * comb of gaps at one size and slabs at the next.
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

/**
 * **The level at an instant**, read *between* the two buckets that straddle it —
 * 0..255, on the same grid as [`index_at`] (bucket `i` owns the middle of its
 * own slice, so the two agree wherever the head lands on a bucket).
 *
 * A bucket is a quarter second of the record (`buckets_for`), and the surfaces
 * that draw by *time* — the chrome's serration reads one level per tooth — are
 * finer than that: a 900px edge holds ~90 teeth over a 15s window, so a tooth
 * is a fraction of a bucket. Reading the nearest bucket there makes every
 * tooth tick over a bucket boundary at its own moment, and the whole edge
 * *crawls* — a staircase that slides (owner's eye, 2026-11-02: *this is still
 * jittery*). Interpolating makes the level continuous in time, so a tooth
 * moves instead of stepping; the payload's resolution is unchanged, only its
 * seams stop being visible.
 */
export function level_at(position, secs, peaks) {
	const n = peaks?.length ?? 0;
	if (!n) return 0;
	const total = Number(secs);
	const at = Number(position);
	if (!(total > 0) || !Number.isFinite(at)) return 0;
	// bucket `i` centred on its own slice: (i + 0.5) / n
	const x = Math.max(0, Math.min(n - 1, (at / total) * n - 0.5));
	const i = Math.floor(x);
	const a = Number(peaks[i]) || 0;
	const b = Number(peaks[Math.min(n - 1, i + 1)]) || a;
	return a + (b - a) * (x - i);
}
