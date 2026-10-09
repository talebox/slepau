/**
 * The house paint kit's ink — `docs/ui/vreji.md`, "One paint language".
 *
 * Colour comes from the CSS vars, always: there are no colour props in this
 * kit. A series is the room's own hue (`--h`, which is `--hue + --hue-offset`,
 * so every island's paints take that island's tilt) stepped by index, at the
 * one drawn-surface lightness (`--paint-l`). Composed as a string rather than
 * a var so the step can be an index — the vars do the theming, the index only
 * turns the wheel.
 *
 * A series with a *name* gets identity, not an index (`series_color_for`):
 * indices reshuffle when a filter drops a series, and the same name flipping
 * colour across a chip-tap reads as a different thing. Named colours hang off
 * the base `--hue` — not `--h`, which carries the current room's own tilt —
 * so a `media` series looks like media no matter whose room paints it.
 */
import { HUES } from "@stores/registry";

/** How far apart two neighbouring series sit on the wheel, in degrees. */
const STEP = 43;
/** The golden angle: spreads hash-hues evenly however many names show up. */
const GOLDEN = 137.508;

const ink = (base, offset) =>
	`oklch(var(--paint-l, 0.55) var(--c-acc, 0.2) calc(var(--${base}, 150) + ${offset}))`;

/** A name's own spot on the wheel — same name, same hue, forever. */
const hue_of_name = (name) => {
	let acc = 0;
	for (const c of String(name)) acc = (acc * 31 + c.charCodeAt(0)) % 100000;
	return +((acc * GOLDEN) % 360).toFixed(1);
};

/**
 * The colour of series `i`. Fully theme-composed: light/dark, the island's
 * hue offset, and the palette's accent chroma all resolve at paint time.
 */
export const series_color = (i = 0) => ink("h", i * STEP);

/**
 * The colour of a *named* series — stable across filters, repolls, rooms.
 *
 * A registered slepau paints with its own registered tilt off the base
 * `--hue`; any other name hashes to its own stable spot on the wheel. Only a
 * series with no name at all falls back to `series_color(i)`.
 */
export const series_color_for = (name, i = 0) => {
	if (name == null || name === "") return series_color(i);
	if (HUES[name] != null) return ink("hue", HUES[name]);
	return ink("hue", hue_of_name(name));
};

/** The three status tones, for paints that carry a verdict rather than a series. */
export const TONES = ["", "ok", "warn", "bad"];
