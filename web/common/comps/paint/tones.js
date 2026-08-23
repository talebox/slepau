/**
 * The house paint kit's ink — `docs/ui/vreji.md`, "One paint language".
 *
 * Colour comes from the CSS vars, always: there are no colour props in this
 * kit. A series is the room's own hue (`--h`, which is `--hue + --hue-offset`,
 * so every island's paints take that island's tilt) stepped by index, at the
 * one drawn-surface lightness (`--paint-l`). Composed as a string rather than
 * a var so the step can be an index — the vars do the theming, the index only
 * turns the wheel.
 */

/** How far apart two neighbouring series sit on the wheel, in degrees. */
const STEP = 43;

/**
 * The colour of series `i`. Fully theme-composed: light/dark, the island's
 * hue offset, and the palette's accent chroma all resolve at paint time.
 */
export const series_color = (i = 0) =>
	`oklch(var(--paint-l, 0.55) var(--c-acc, 0.2) calc(var(--h, 150) + ${
		i * STEP
	}))`;

/** The three status tones, for paints that carry a verdict rather than a series. */
export const TONES = ["", "ok", "warn", "bad"];
