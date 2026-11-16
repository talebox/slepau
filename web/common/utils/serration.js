/**
 * **The serration's bend** — a playing sound, told in the chrome's own teeth.
 *
 * The standing rent on the top edge is a rack (`gears.js::rack_h`). While a
 * sound plays, that rack is **bent**: its root line follows the record's own
 * envelope over a window of the clip, and the teeth ride the curve — the tooth
 * itself never changes shape, it only moves. Nothing here draws:
 * `@comps/Serration.svelte` paints what this file computes, the same split the
 * rest of the chrome keeps (`chrome.js` ↔ `Chrome.svelte`, `gears.js` ↔
 * `Gears.svelte`) — because this is arithmetic a person tuning the look has to
 * be able to read, and a cell test has to be able to pin.
 *
 * **Why a bend and not a swell.** The edge used to deepen uniformly under an
 * anisotropic `scaleY` plus a travelling crest of ink. The scale smeared the
 * stroke — a line that is supposed to be 0.25 module units everywhere was not —
 * and two paths under a mask was a lot of machinery for "a sound is playing".
 * A bend spends the one dimension the band has, says *which part of the sound*
 * as well as *how loud* (the shape is the record's, not a generic pulse), and
 * costs one `d` write a frame — plus, while the ink leans, the stops whose
 * derivative actually moved.
 *
 * **The channels it may take.** Motion is sync and colour is safety
 * (`docs/ui/chrome.md`), so the bend is in the tone the edge already wears and
 * it only ever dips **down** (`dy ≥ 0`): the root may never rise above the
 * frame's top edge, because that is the box the whole page hangs from.
 *
 * **And the hue turns along the curve**, at the owner's word (2026-11-02:
 * *lets have the derivative affect the hue of the serration slightly*, then
 * *no i don't mean the color of the entire serration but of points along the
 * curve*). Each **point of the curve** leans toward the tone itself **rotated
 * round the palette's own wheel** — its lightness and chroma untouched, its hue
 * a fixed turn on ([`ink_of`]) — in proportion to how hard the record is
 * *changing there* ([`tint_field`]), the most a hard change may take being the
 * `hue` knob. A tone is not a warning by itself, so the ink is never a colour of
 * its own: a *fixed* ink hue is another blue when mixed into a blue door's 195
 * (measured, and exactly the "same shit blue" the owner saw) while a rotation
 * is a distant colour on every door. The edge does not change colour and its
 * neighbours do not follow it: a passage standing still keeps the tone it has,
 * the strike's own teeth flush, and the ink is mixed under the tone, never over
 * it. **Safety is exempt**: in warn/bad the edge takes no ink at all
 * (`Serration`'s `safety` prop — its parents already know the household's
 * answer), because an amber hairline leaning violet is the one reading the top
 * edge may not make in trouble.
 *
 * The knobs below are the shipped values; `/play/gears` is where they were
 * turned (`docs/ui/plan.md` — `/play` is the gate these settle in), and the room
 * passes its own copy of this object so a number tried there is a number that
 * lands here verbatim.
 */
import { level_at } from "./peaks.js";
import { ADD, DED, P, rack_h } from "./gears.js";

/** the band the teeth live in: root line on the top edge, tips a tooth below */
export const BAND = DED + ADD;

/**
 * **How much of the record one tooth shows**, in seconds — the window, stated
 * where it belongs.
 *
 * It used to be a `window` of N seconds mapped across whatever edge the screen
 * had, which made the *density* the screen's: a 1400px edge is ~93 teeth over
 * 10 s (2.4 teeth per bucket of a real recording — 4 buckets a second,
 * `buckets_for`) while a 390px phone is ~26 teeth over the same 10 s (0.6 s per
 * tooth: three buckets folded into one). The same knobs were then a different
 * picture on every device, and the phone's was a staircase (owner's eye,
 * 2026-11-02: *the window should probably be defined by the amount of teeth and
 * the knob should be t per tooth*).
 *
 * A quarter second is the artifact's own bucket: one tooth, one number the box
 * actually measured. A wider edge then shows *more of the record* instead of
 * the same stretch in more pieces — which is what a window is.
 */
export const PER_TOOTH = 0.25;

/** The window a given edge asks for: its teeth, at [`PER_TOOTH`] each. */
export const window_for = (teeth, K = {}) => {
	const per = Number(K.per_tooth ?? PER_TOOTH);
	const each = Number.isFinite(per) && per >= 0 ? per : PER_TOOTH;
	return Math.max(1, Math.round(Number(teeth) || 0)) * each;
};

/**
 * The shipped bend. Lengths are expressed so the same numbers hold on a phone
 * and on a wide screen: `amp` and `taper` as fractions of the edge's own
 * geometry, `per_tooth` in seconds of the clip (the window *follows* the
 * teeth, `window_for`), and the smoothing **in teeth** — never in pixels or
 * seconds, which is the one decision that keeps the bend the same shape at
 * every width and pitch.
 */
export const SWELL = {
	/** seconds of the clip one tooth shows, and so how much of the record the edge
	 *  holds (`window_for`): the artifact's own bucket, so one tooth is one number
	 *  the box measured, on every screen. As a *window* this was a different
	 *  picture per width — see [`PER_TOOTH`]. */
	per_tooth: 0.25,
	/** where the play head sits across the edge, as a fraction from the left —
	 *  a little in, so the edge leans on what is *coming*, not what has gone */
	lead: 0.12,
	/** how far the root may dip at full level, as a fraction of the band — the
	 *  whole tooth height, so a loud passage is the deepest the edge can be */
	amp: 1,
	/** the smoothing width, **in teeth** (one sample per tooth, so a width of 9
	 *  is ~10 lumps across any edge, whatever its width or pitch). In seconds or
	 *  pixels this number would mean a different shape on every screen */
	smooth_teeth: 2,
	/** how much of a strike a change of level buys, `0..1` of the band:
	 *  1 is the shipped set — the level *plus* the hit or fade (`struck`,
	 *  [`RATE_FULL`]), so a steady passage is still the level's own shape */
	rate: 1,
	/** how much of the ink a hard change may take, `0..1` of the tone — the hue
	 *  the derivative buys **at a point of the curve** ([`tint_field`]). Never
	 *  the whole edge: a sound leans the colour of the teeth that moved, it does
	 *  not replace the tone they sit in (and warn/bad take none of it at all) */
	hue: 0.55,
	/** how far round the palette's own wheel the ink sits from the tone it leans
	 *  in — degrees. A rotation and not a colour, because a fixed ink hue is a
	 *  neighbour of some door's own hue ([`ink_of`]) */
	turn: 120,
	/** **how deep the bend swells at the point the sound is heard**, as a fraction
	 *  of the band — the bell standing where the play head is (`heard_bell`), on top
	 *  of the record's own depth, so the edge says *here* and not only *how loud*.
	 *  The whole band deep (owner, 2026-11-02: *make it bell: 1*). It is the depth
	 *  half of the mark; the bead (`hear_bead`) is the same place said in ink. */
	bell: 1,
	/** …and how wide that bell is, **in teeth** (one sigma) — the same grain rule
	 *  as `smooth_teeth`: one tooth of a phone's edge and one of a desk's are the
	 *  same shape, and neither is a fraction of the screen. **One tooth**, i.e.
	 *  steep (owner, 2026-11-02: *it has to be steeper*) — the swell is ~4 teeth
	 *  across at its foot, so the head reads as a point of the record and not a
	 *  second passage. */
	bell_teeth: 1,
	/** the fraction of each end the bend tapers to nothing over, so the gear
	 *  parked in a corner keeps its exact mesh (the resting rack, exactly) */
	taper: 0.05,
	/** how the level becomes depth: `linear`, `soft` (a square-root lift, so a
	 *  quiet passage still moves) or `square` (only the loud peaks move) */
	curve: "linear",
	/** s to rise, and to fall — a meter's own manners. A quarter second each: the
	 *  bend is the shape of what was *just* heard, so it leans on the last bucket
	 *  rather than averaging the last second (owner's turn, 2026-11-02) */
	attack: 0.25,
	release: 0.25,
	/** s to settle back to the resting straight rack when the sound stops */
	settle: 2,
};

/** The curves `curve` may name, as maths — a string in a knob is not a shape. */
export const CURVES = {
	linear: (v) => v,
	soft: (v) => Math.sqrt(Math.max(0, v)),
	square: (v) => v * v,
};

/** …and through a named curve. An unknown name is `linear` — a typo in a knob
 *  must not be a blank top edge. */
export function shaped(level, curve = SWELL.curve) {
	const v = Math.max(0, Math.min(1, Number(level) || 0));
	return (CURVES[curve] ?? CURVES.linear)(v);
}

/**
 * One frame of the meter: `now` eased toward `want`, at `attack`/`release`
 * seconds. `dt` is the frame's own seconds, so a dropped frame or a 30Hz screen
 * moves the same distance in time (the loop may not assume 60).
 *
 * It is a one-pole filter, not a timer: it never overshoots and it never has an
 * epoch, so a pause and a resume land on the same picture as one long play. It
 * eases the bend's *depth* — the curve's shape is the record's and is redrawn
 * every frame — which is what makes the edge rise and fall like a meter and
 * settle back flat when the sound stops.
 */
export function follow(now, want, dt, attack = SWELL.attack, release = SWELL.release) {
	const t = want > now ? attack : release;
	if (!(t > 0)) return want;
	const k = 1 - Math.exp(-Math.max(0, Number(dt) || 0) / t);
	return now + (want - now) * k;
}

/**
 * A record's bytes as **a level at any time** — the one thing this file needs
 * from `@stores/peaks`, so the same code reads a real recording and the room's
 * synthetic one. `null` when there is nothing measured: a sound nobody has
 * counted is not a sound at level zero, and the caller draws the resting rack
 * rather than a straight line pretending to be a quiet one.
 */
export function reader(peaks, secs) {
	const n = peaks?.length ?? 0;
	if (!n || !(Number(secs) > 0)) return null;
	return (t) => level_at(t, secs, peaks) / 255;
}

/** How many teeth the edge holds — the unit the smoothing width is stated in,
 *  and the number of samples the envelope is read at (one per tooth). */
export const teeth_on_edge = (span) => Math.max(1, Math.round((Number(span) || 0) / P));

/** how much of a level change counts as a strike: this many levels a second is
 *  `1` of the `rate` knob. A bucket is a quarter second, so a level that climbs
 *  half the scale between two of them is 2/s — a hit, at the grain the box
 *  measured. */
export const RATE_FULL = 2;

/**
 * **The edge's own rate of change**, one value per tooth, in levels a second —
 * a central difference over the sampled teeth divided by how much clip a tooth
 * is (`per_tooth`), **signed**: a rise in the record is positive, a fall
 * negative.
 *
 * This is the term a level alone cannot give: a *sustained* passage is the same
 * number over and over, so a bend made of the level alone stands still there,
 * and a hit and a fade are only different depths. A derivative says what the
 * record is *doing* — zero on a plateau, loudest at a strike (owner,
 * 2026-11-02: *it would be helpful to blend in some sort of derivative*).
 *
 * The **sign is kept**, so the strike swings both ways round the level's own
 * depth — a hit pushes the root down, a fade lifts it back toward the edge —
 * and a passage that changes nothing stays exactly where the level put it. The
 * ends are one-sided, so the first and last teeth read the change they have.
 */
export function slopes(levels, per_tooth) {
	const n = levels?.length ?? 0;
	const step = Math.max(1e-6, Number(per_tooth) || 0);
	const out = new Array(n);
	for (let i = 0; i < n; i++) {
		const a = levels[Math.max(0, i - 1)] ?? 0;
		const b = levels[Math.min(n - 1, i + 1)] ?? a;
		const span = (Math.min(n - 1, i + 1) - Math.max(0, i - 1)) * step;
		out[i] = span > 0 ? (b - a) / span : 0;
	}
	return out;
}

/**
 * **The levels with the strike blended in** — `level + rate · slope/RATE_FULL`,
 * clamped to `0..1`, one value per tooth. Fed to the same `normalized` →
 * `bend_at` path as a plain level, so the strike costs no second picture: a
 * steady passage is exactly the level's own shape, a hit dips deeper than the
 * level it lands on, and a fade lifts back toward the resting edge.
 *
 * **Up is the resting line, never past it.** The root may not rise above the
 * frame's top edge — that is the box the whole page hangs from — so the lift a
 * fade buys is clamped at `0`, where the edge already stands at rest. A
 * passage at full level therefore has the whole swing to strike into; one at
 * `0.5` has half of it up and all of it down.
 *
 * `rate: 0` returns the levels untouched, which is what the shipped set says —
 * the shipped edge is the level's alone.
 */
export function struck(levels, per_tooth, K = SWELL) {
	const gain = Math.max(0, Number(K.rate) || 0);
	const n = levels?.length ?? 0;
	if (!n) return [];
	if (!(gain > 0)) return Array.from(levels);
	const d = slopes(levels, per_tooth);
	const out = new Array(n);
	for (let i = 0; i < n; i++) {
		const strike = Math.max(-1, Math.min(1, d[i] / RATE_FULL)) * gain;
		out[i] = Math.max(0, Math.min(1, (Number(levels[i]) || 0) + strike));
	}
	return out;
}

/**
 * **The sound's ink is the tone rotated, not a colour of its own.**
 *
 * The tone along the top edge is `oklch(0.55 0.16 var(--h))` (`--serration`,
 * water.css) — each island's own hue, or the household's amber/red in trouble.
 * The ink is that same ladder (the same lightness and chroma, so the lean
 * changes nothing about the line's weight) with **the tone's own hue turned by
 * [`SWELL.turn`]**.
 *
 * Why a rotation and not a fixed ink — the measurement that wrote this: #71
 * shipped one ink, `oklch(0.55 0.16 265)`, the audio family's hue. On a green
 * door (150) that is a different colour and it read. On **tavla's** edge (195)
 * 265 is *another blue*, so at `hue: 0.3` the edge looked untouched and at
 * `hue: 1` it went uniformly blue — "the same shit blue". A colour cannot be
 * distant from a hue it has not met; a fixed turn on the tone's own hue is a
 * distant colour on every door, and the distance is a number
 * ([`ink_hue`], pinned by `serration.test.js`).
 *
 * The component mixes it in **oklch**, which interpolates *hue*: a stop is then
 * a colour on the arc between the tone and its turn, at the palette's chroma,
 * so the lean is a colour and not a wash toward grey. (oklab — what this used
 * when the ink was a fixed hue — blends along the chord and loses chroma at
 * every intermediate point.) oklch's hazard was an amber leaning on a 265 ink
 * taking the arc through green; that hazard is gone at its root, because
 * **warn/bad take no ink at all** ([`SWELL.hue`] says why).
 */
export const INK_L = 0.55;
export const INK_C = 0.16;

/** the ink's hue for a tone's own hue: a fixed turn round the wheel, wrapped */
export const ink_hue = (hue, turn = SWELL.turn) => {
	const h = Number(hue);
	const t = Number(turn);
	const at = (Number.isFinite(h) ? h : 0) + (Number.isFinite(t) ? t : SWELL.turn);
	return ((at % 360) + 360) % 360;
};

/**
 * …as CSS: the palette's ladder, the tone's own `--h` turned by `turn`.
 *
 * The turn is added as a **number, not an angle**, because that is what `--h`
 * is (`calc(var(--hue) + var(--hue-offset))`, water.css — a plain number, which
 * an `oklch` hue accepts). `calc(150 + 120deg)` is a type error, and a colour
 * function that fails at computed-value time is *invalid*: the stop paints
 * black, which is how the first cut of this looked like nothing at all again —
 * found by reading the rendered pixels, not the code.
 */
export const ink_of = (turn = SWELL.turn) =>
	`oklch(${INK_L} ${INK_C} calc(var(--h) + ${ink_hue(0, turn)}))`;

/** the shipped ink, for the prose and the tests that pin it */
export const SOUND_INK = ink_of();

/**
 * **The least a window's own peak must reach before the ink is at full.**
 *
 * The ink is normalised against **the window's own hardest change**
 * ([`tint_field`]), not one absolute rate, so on any material the points that
 * moved most are fully inked and the steady ones are not — the edge shows
 * *where* the record moved, not *that* it moved. But a window with nothing in it
 * must not be amplified into a full flush by its own silence: below this floor
 * the divider stays the floor, and the ink is proportionally quieter. A
 * `RATE_FULL/8` = 0.25 level/s window is a soft passage; real material peaks
 * near 0.9/s, where the window's own peak is the divider and the hardest point
 * takes the knob's whole amount.
 */
export const HIT_FLOOR = RATE_FULL / 8;

/**
 * **The hue a change buys, as a field along the edge** — one value per tooth,
 * `0..K.hue`: how much of [`SOUND_INK`] the tone takes **at that point of the
 * curve**. The edge does not change colour; its *points* do (owner,
 * 2026-11-02: *i don't mean the color of the entire serration but of points
 * along the curve*), which is why this is an array and not a number: the
 * component paints it as a stroke gradient, so the ink follows the picture
 * rather than sitting over it.
 *
 * The size is the derivative's, **against this window's own peak** (`|d| /
 * max(peak, [`HIT_FLOOR`])`, clamped): one absolute rate meant that on real
 * material (which peaks near half of it) almost every stop hit the ceiling at
 * `hue: 1`, and the edge flushed as one tint instead of a wash that travels.
 * Normalised, the hardest point of the window is always fully inked and a
 * plateau still tints nothing at all — the honest answer, and the one that keeps
 * a quiet passage quiet — while a hit flushes the teeth that straddle it and
 * leaves the flat before it alone. **The sign is the geometry's, not the ink's**:
 * a rise dips the root and a fall lifts it (`struck`), and both are "the record
 * is moving here", which is what a hue can say. Two hues for the two directions
 * would be a second vocabulary for a fact the shape already spells.
 *
 * It is taken of the **levels**, never of `struck`'s output: a derivative of
 * the strike would be measuring its own echo.
 *
 * `hue: 0` returns a flat zero field, so the whole term is one knob away from
 * gone.
 */
export function tint_field(levels, per_tooth, K = SWELL) {
	const most = Math.max(0, Math.min(1, Number(K.hue) || 0));
	const n = levels?.length ?? 0;
	if (!n) return [];
	if (!(most > 0)) return new Array(n).fill(0);
	const d = slopes(levels, per_tooth);
	// the window's own peak is the divider, floored so silence cannot buy ink
	let peak = 0;
	for (let i = 0; i < n; i++) peak = Math.max(peak, Math.abs(d[i] ?? 0));
	const full = Math.max(HIT_FLOOR, peak);
	const out = new Array(n);
	for (let i = 0; i < n; i++) {
		const hard = Math.min(1, Math.abs(d[i] ?? 0) / full);
		out[i] = hard * most;
	}
	return out;
}

/**
 * **How many stops the ink's field is drawn with** — the resolution of the hue
 * along the edge, in stops per tooth of the record rather than pixels.
 *
 * **One stop per tooth** (owner, 2026-11-02: *increase the quality of the hue,
 * say 2× what's there* — it was one stop per two teeth): the field is drawn at
 * exactly the grain the record was measured at, so a strike is a point of the
 * curve a stop wide instead of a couple, and the wash between two strikes is
 * the curve's own shape rather than a straight line drawn across it. The count
 * is the teeth's (never the screen's) for the same reason `smooth_teeth` is —
 * the same record gives the same field on a phone and on a desk. The bounds are
 * the frame's: below four it is a wash, above 64 a frame is more style writes
 * than it is a picture (a desk edge's 93 teeth ask for 93 and get 64).
 */
export const stops_for = (teeth) =>
	Math.max(4, Math.min(64, Math.round(Number(teeth) || 0) || 4));

/**
 * **The field, as the stops a gradient can hold** — `count` values, each the
 * hardest change among **the teeth of its own cell**: the stretch of the edge
 * nearer to that stop than to the one before or after it, which is `spacing`
 * teeth wide and no wider.
 *
 * No dilation: a stop used to take the maximum over `ceil(spacing / 2)` teeth
 * *either side* of its point — a window `spacing + 2` teeth wide, overlapping its
 * neighbours' by two, so one tooth's strike inked a fifth of the edge and a hard
 * enough window inked all of it: a uniform tint, not a travelling wash. A stop
 * may now speak only for the teeth it is the nearest stop to, which is exactly
 * the span it stands for. At the shipped resolution (a stop per tooth,
 * `stops_for`) a one-tooth flare inks one stop, or two where it falls on a boundary — a couple
 * of teeth, a few percent of the edge — and every other stop is exactly the
 * tone. A flare keeps its full height instead of being averaged into its
 * neighbours, and the whole thing stays at the teeth's resolution, whatever the
 * screen's width.
 */
export function tint_stops(field, count) {
	const m = field?.length ?? 0;
	const n = Math.max(1, Math.round(Number(count) || 0));
	if (!m) return new Array(n).fill(0);
	if (n === 1) return [Math.max(0, ...field)];
	const spacing = (m - 1) / (n - 1);
	const half = spacing / 2;
	const out = new Array(n);
	for (let k = 0; k < n; k++) {
		const at = k * spacing;
		const lo = Math.max(0, Math.ceil(at - half));
		const hi = Math.min(m - 1, Math.floor(at + half));
		let v = 0;
		for (let i = lo; i <= hi; i++) v = Math.max(v, Number(field[i]) || 0);
		out[k] = v;
	}
	return out;
}

/**
 * The window, sampled **where the teeth are**: one level per tooth across the
 * edge, from `from` (the clip's seconds) at one tooth per `secs_per_tooth`.
 * `secs_per_tooth = window / teeth_on_edge`, which is what turns the smoothing
 * width from a fraction of the edge into a number of teeth.
 */
export function tooth_levels(read, from, secs_per_tooth, teeth) {
	const n = Math.max(1, Math.round(Number(teeth) || 0));
	const step = Number(secs_per_tooth) || 0;
	const out = new Array(n + 1);
	for (let i = 0; i <= n; i++) {
		const v = read ? read((Number(from) || 0) + i * step) : 0;
		out[i] = Math.max(0, Math.min(1, Number(v) || 0));
	}
	return out;
}

/**
 * …and smoothed, with the width **in teeth**. One sample per tooth, so a width
 * of `w` is a tent `w` samples wide: on a 400px edge and a 1400px one that is
 * the same *number of teeth*, and therefore the same number of lumps — measured
 * across the record's own window, not across the screen.
 *
 * A tent, not a box: two box passes in one, and it leaves no square shoulders
 * where a lump meets flat. The ends are clamped, not wrapped — an edge has two
 * ends, and the taper puts the bend at zero there anyway.
 */
export function smoothed(levels, width = SWELL.smooth_teeth) {
	const n = levels?.length ?? 0;
	if (n < 3) return Array.from(levels ?? []);
	const r = Math.max(0, Number(width) || 0) / 2;
	if (r < 0.5) return Array.from(levels);
	const hi = Math.ceil(r);
	const out = new Array(n);
	for (let i = 0; i < n; i++) {
		let sum = 0;
		let wsum = 0;
		for (let k = -hi; k <= hi; k++) {
			const w = 1 - Math.abs(k) / (r + 1);
			const j = i + k;
			if (w <= 0 || j < 0 || j >= n) continue;
			sum += levels[j] * w;
			wsum += w;
		}
		out[i] = wsum ? sum / wsum : 0;
	}
	return out;
}

/** The window's loudest tooth — the depth the meter eases toward. */
export const peak_of = (levels) =>
	(levels ?? []).reduce((m, v) => (v > m ? v : m), 0);

/**
 * …and the shape *alone*: the levels over their own peak, so the depth (a meter,
 * eased in time) and the shape (the record, redrawn every frame) can be held
 * apart and put back together exactly. Every curve here is a power law, so
 * `shaped(u) · shaped(m) = shaped(u·m)` — at rest of the meter the picture is
 * the record's own, and a bend on the way up is the same picture shallower.
 * A silent window normalizes to zeroes: silence is flat, not undefined.
 */
export function normalized(levels) {
	const n = levels?.length ?? 0;
	const p = peak_of(levels);
	const out = new Array(n);
	for (let i = 0; i < n; i++) out[i] = p > 0 ? levels[i] / p : 0;
	return out;
}

/**
 * The taper, `0→1→0` across the edge and smooth (a kink at the taper's shoulder
 * would read as a second, hard tooth). It is **exactly 0** at both ends, which
 * is the whole point: the gear parked in a corner meshes the rack it has always
 * meshed, so no gear code has to know that the edge bends at all.
 *
 * `taper` is the fraction of the edge each side; `0` is no taper (the room's
 * other end of the knob, where the corner gear rides the bend and grinds).
 */
export function taper_at(u, taper = SWELL.taper) {
	const t = Math.max(0, Math.min(0.5, Number(taper) || 0));
	const x = Number(u) || 0;
	if (!(t > 0)) return x >= 0 && x <= 1 ? 1 : 0;
	const f = Math.max(0, Math.min(1, Math.min(x, 1 - x) / t));
	return f * f * (3 - 2 * f);
}

/**
 * **The bell at the point the sound is heard** — a Gaussian in *edge* fractions,
 * centred on the play head's own place (`lead`, the same number the window leans
 * from) and answered as a fraction of the band, like the bend itself.
 *
 * The bend says how loud the record is at every tooth; this says **where** the
 * edge is standing in it — one swell travelling along the root as the record
 * plays. A curve and not a spike because a point of a 9px hairline reads as a
 * glitch. It is not scaled by the level (a quiet passage is heard at the same
 * place as a loud one), and `bell: 0` is the record alone.
 *
 * The other half of the mark is the bead on the edge (`hear_bead`): the same
 * place, said in ink instead of depth. Both stand at `lead` by construction.
 */
export function heard_bell(u, teeth, K = SWELL) {
	const amp = Math.max(0, Number(K.bell) || 0);
	if (!(amp > 0)) return 0;
	const n = Math.max(2, Math.round(Number(teeth) || 0));
	const lead = Math.max(0, Math.min(1, Number(K.lead) || 0));
	const sigma = Math.max(0.01, Number(K.bell_teeth) || 0) / (n - 1);
	const d = (Number(u) || 0) - lead;
	return amp * Math.exp(-0.5 * (d / sigma) ** 2);
}

/**
 * **The bend at a point of the edge**, as a fraction of the band's height
 * (`BAND * this` is module units). `s` is the tooth's own x, so a point's depth
 * is a function of where it is, not of which tooth it belongs to — which is what
 * makes the tips ride the root instead of the teeth staying square.
 *
 * `levels` are one level per tooth (`tooth_levels`), `span` the edge's length in
 * module units, and `lvl` the meter's eased depth, `0..1`. Feed it `normalized`
 * levels and a `lvl` in the shaped curve's own units (see `normalized`: the two
 * recombine to exactly the record's own depth). Never negative: the root dips,
 * it never rises out of the frame.
 */
export function bend_at(s, span, levels, K = SWELL, lvl = 1) {
	const w = Number(span) || 0;
	const n = levels?.length ?? 0;
	if (!(w > 0) || n < 2) return 0;
	const u = Math.max(0, Math.min(1, (Number(s) || 0) / w));
	const i = u * (n - 1);
	const j = Math.floor(i);
	const a = levels[j] ?? 0;
	const b = levels[Math.min(n - 1, j + 1)] ?? a;
	const level = a + (b - a) * (i - j);
	const amp = Math.max(0, Number(K.amp) || 0);
	const g = Math.max(0, Math.min(1, Number(lvl) || 0));
	const taper = taper_at(u, K.taper);
	// The record's own depth, and the bell standing at the hear point on top of it
	// — both held by the meter (`g`, so nothing survives the sound's end) and both
	// tapered, so the corner gear's mesh is untouched.
	return taper * g * (amp * shaped(level, K.curve) + heard_bell(u, n, K));
}

/** …and as `rack_path` takes it: `(s) => dy`, module units, positive down. */
export const bend_of = (span, levels, K = SWELL, lvl = 1) => (s) =>
	bend_at(s, span, levels, K, lvl) * BAND;

/**
 * **The bead where the sound is heard** — the listener's own place on the edge
 * (owner, 2026-11-02: *a semicircle, radius 4px at that edge, white on dark and
 * dark on white*). The bend says *how loud* at every tooth; this says **here**,
 * and nothing in the record's own shape can: a quiet passage and a loud one are
 * told apart by the bend, and never by *where the ear is*.
 *
 * A half disc whose flat side is the **top edge of the screen** — the rack's own
 * root line, `rail.x − dir·DED`, which `rack_h(DED, 1, …)` puts at `y = 0` —
 * with its dome hanging down into the page, over the teeth's roots. Measured on
 * the lane: flat side at viewport y 0, dome to y 4. A bead hanging from the
 * edge, not a shape floating in the rack (owner, 2026-11-02: *it's not at the
 * edge*; the arc's sweep must be 0, which is *down* in this y-down drawing —
 * sweep 1 puts the half disc above the viewport, where nothing shows).
 * `HEAR_R` is stated in **module units**, like every length in this drawing, and
 * lands at ~4px at the settled 15px pitch, so the bead is 4px on the screen the
 * owner looked at and scales with the rack like everything else. `lead` is the
 * same number the window leans from, so the bead and the picture's own head are
 * one place by construction.
 */
export const HEAR_R = 0.84;
/** The line the bead hangs from: the chrome's rack root (`root = rail.x - dir·DED`
 *  at `rail.x = DED` and `dir = 1`), which is the screen's own top edge. */
export const HEAR_Y = 0;
export function hear_bead(span, lead = SWELL.lead, r = HEAR_R) {
	const w = Number(span) || 0;
	const rr = Math.max(0, Number(r) || 0);
	if (!(w > 0) || !(rr > 0)) return "";
	const u = Math.max(0, Math.min(1, Number(lead) || 0));
	const x = u * w;
	const fx = (v) => Math.round(v * 1000) / 1000;
	// the arc sweeps *down* (positive y in this drawing, sweep 0 — see the doc:
	// sweep 1 would put the half disc above the viewport, where nothing shows)
	return `M${fx(x - rr)} ${fx(HEAR_Y)}A${fx(rr)} ${fx(rr)} 0 0 0 ${fx(x + rr)} ${fx(HEAR_Y)}Z`;
}

/**
 * The serration's whole path for this frame — `rack_h` with the bend baked into
 * the `d`, so the teeth's travel (`--slide`) carries the bend with them and the
 * frame costs one string and one write. With no levels it is the straight rack,
 * passed as no bend at all: the resting hairline is byte for byte the one every
 * door has always drawn.
 */
export const bent_rack = (span, levels, K = SWELL, lvl = 1) =>
	rack_h(DED, 1, 0, 0, Number(span) || 0, levels ? bend_of(span, levels, K, lvl) : null);

/**
 * **What a frame costs**, over a rolling window — the room prints these numbers
 * instead of claiming the edge is cheap (docs/ui/chrome.md, "The playground").
 * A rebuild, one `setAttribute` (90–105 teeth, a ~6KB string), and the handful
 * of gradient stops the ink moved (never the ones that stood still).
 */
export function frame_clock(size = 120) {
	const ring = new Float64Array(Math.max(1, Math.round(Number(size) || 120)));
	let n = 0;
	let at = 0;
	return {
		size: ring.length,
		get n() {
			return n;
		},
		push(ms) {
			ring[at] = Math.max(0, Number(ms) || 0);
			at = (at + 1) % ring.length;
			if (n < ring.length) n++;
		},
		get mean() {
			if (!n) return 0;
			let s = 0;
			for (let i = 0; i < n; i++) s += ring[i];
			return s / n;
		},
		/** the worst frame *still in the window* — a spike leaves after `size` */
		get max() {
			let m = 0;
			for (let i = 0; i < n; i++) if (ring[i] > m) m = ring[i];
			return m;
		},
		clear() {
			n = 0;
			at = 0;
		},
	};
}
