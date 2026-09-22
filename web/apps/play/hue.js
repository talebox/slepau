/**
 * The palette, in one table — `Hue.svelte` paints its panels from this file
 * and its `Copy CSS` button freezes it, so the preview and the artifact can
 * never disagree about the recipe.
 *
 * The artifact's *target* is `web/common/optics/styles/water.css`, the file
 * the palette actually ships in. So the export carries the shape that file
 * has (`:root, .hue-scope` in both themes, the offset left to the element
 * that writes it — `@stores/islands` on <body>, a door's own `index.scss`),
 * and `hue.test.js` holds the two together token for token. Pasting the copy
 * back over the palette block is a diff, never a transcription.
 *
 * Chroma sources, per recipe:
 *   "bg"/"acc" — the ground and accent knobs (`--c-bg`, `--c-acc`);
 *   "btn"      — the ground knob's louder sibling (`--c-btn`, ×1.5);
 *   "hue"      — the status chroma on the room's own hue (so it tilts);
 *   "tone"     — a fixed status hue (`--tone-ok` and friends, never tilting);
 *   "lit"      — a value that does not move with the sliders, verbatim;
 *   "ref"      — a `var()` reference to another token (`--scrollbar-thumb-hover`);
 *   "sheet"    — a value the sheet needs and the panels never paint (`--select-arrow`).
 * A recipe is [lightness, source, multiplier, alpha?].
 */
export const DEFAULTS = { hue: 150, c_bg: 0.024, c_acc: 0.2, spread: 15 };

/**
 * The machine's own scalars — see water.css and `Hue.svelte`'s panels. They
 * are numbers and not colours because their hue isn't ours to fix: the rim
 * takes the *safety* hue, a gear takes its island's, so the element that
 * knows the hue composes the oklch().
 */
export const MACHINE = {
	light: {
		"--rim-l": 0.9,
		"--rim-cm": 0.25,
		"--etch-floor-d": -0.26,
		"--etch-d": 0.44,
		"--etch-cm": 0.55,
		"--grain-d": -0.1,
		"--grain-w": 0.5,
		"--sel-l": 0.5,
		"--sel-cm": 2.3,
		"--hov-l": 0.8,
		"--hov-cm": 0.9,
	},
	dark: {
		"--rim-l": 0.3,
		"--rim-cm": 0.3,
		"--etch-floor-d": 0.12,
		"--etch-d": 0.31,
		"--etch-cm": 0.7,
		"--grain-d": 0.1,
		"--grain-w": 0.5,
		"--sel-l": 0.68,
		"--sel-cm": 1.0,
		"--hov-l": 0.3,
		"--hov-cm": 0.65,
	},
};

/** Status tones never rotate with the hue — green must always mean safe. */
export const TONES = { ok: 150, warn: 85, bad: 25 };
export const TONE_LC = { light: [0.55, 0.16], dark: [0.72, 0.15] };

/** The select arrow water.css ships: a data URI, so it carries its colour
 *  baked in (light %23161f27, dark %23efefef) and cannot ride --h. */
const ARROW_LIGHT =
	`url("data:image/svg+xml;charset=utf-8,%3C?xml version='1.0' encoding='utf-8'?%3E %3Csvg version='1.1' xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' height='62.5' width='116.9' fill='%23161f27'%3E %3Cpath d='M115.3,1.6 C113.7,0 111.1,0 109.5,1.6 L58.5,52.7 L7.4,1.6 C5.8,0 3.2,0 1.6,1.6 C0,3.2 0,5.8 1.6,7.4 L55.5,61.3 C56.3,62.1 57.3,62.5 58.4,62.5 C59.4,62.5 60.5,62.1 61.3,61.3 L115.2,7.4 C116.9,5.8 116.9,3.2 115.3,1.6Z'/%3E %3C/svg%3E")`;
const ARROW_DARK =
	`url("data:image/svg+xml;charset=utf-8,%3C?xml version='1.0' encoding='utf-8'?%3E %3Csvg version='1.1' xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' height='62.5' width='116.9' fill='%23efefef'%3E %3Cpath d='M115.3,1.6 C113.7,0 111.1,0 109.5,1.6 L58.5,52.7 L7.4,1.6 C5.8,0 3.2,0 1.6,1.6 C0,3.2 0,5.8 1.6,7.4 L55.5,61.3 C56.3,62.1 57.3,62.5 58.4,62.5 C59.4,62.5 60.5,62.1 61.3,61.3 L115.2,7.4 C116.9,5.8 116.9,3.2 115.3,1.6Z'/%3E %3C/svg%3E")`;

/**
 * token -> [lightness, chroma source, multiplier, alpha?], in the order
 * water.css declares them, so the copy diffs line by line.
 *
 * The dark block carries only what the dark theme overrides: everything else
 * (`--hue`, the knobs, `--tone-*-h`) is declared once and inherits into it,
 * exactly as water.css does it.
 */
export const RECIPES = {
	light: {
		"--background-body": [0.99, "bg", 1],
		"--background": [0.955, "bg", 1],
		"--background-alt": [0.975, "bg", 1],
		"--veil": [0.99, "bg", 2, 0.72],
		"--serration": [0.55, "hue", 1],
		"--selection": [0.85, "acc", 0.5],
		"--text-main": [0.32, "bg", 1],
		"--text-bright": [0.13, "bg", 1],
		"--text-muted": [0.55, "bg", 1],
		"--links": [0.55, "acc", 1],
		"--focus": [0.6, "acc", 1, 0.67],
		"--border": [0.88, "bg", 1],
		"--code": [0.45, "acc", 1],
		"--animation-duration": [0, "lit", "0.1s"],
		"--button-base": [0.9, "btn", 1],
		"--button-hover": [0.8, "btn", 1],
		"--scrollbar-thumb": [0.75, "bg", 1],
		"--scrollbar-thumb-hover": [0, "ref", "var(--button-hover)"],
		"--form-placeholder": [0.6, "bg", 1],
		"--form-text": [0.2, "bg", 1],
		"--variable": [0, "lit", "#39a33c"],
		"--highlight": [0, "lit", "#ff0"],
		"--tone-ok": [0.55, "tone", TONES.ok],
		"--tone-warn": [0.55, "tone", TONES.warn],
		"--tone-bad": [0.55, "tone", TONES.bad],
		"--tone-ok-h": [0, "lit", TONES.ok],
		"--tone-warn-h": [0, "lit", TONES.warn],
		"--tone-bad-h": [0, "lit", TONES.bad],
		"--paint-l": [0, "lit", 0.55],
		"--select-arrow": [0, "sheet", ARROW_LIGHT],
	},
	dark: {
		"--background-body": [0.27, "bg", 1],
		"--background": [0.23, "bg", 1],
		"--background-alt": [0.25, "bg", 1],
		"--veil": [0.2, "bg", 2, 0.76],
		"--serration": [0.72, "hue", 1],
		"--selection": [0.5, "acc", 0.7],
		"--text-main": [0.87, "bg", 0.5],
		"--text-bright": [0.98, "bg", 0.3],
		"--text-muted": [0.68, "bg", 1],
		"--links": [0.72, "acc", 1],
		"--focus": [0.68, "acc", 1, 0.67],
		"--border": [0.45, "bg", 1],
		"--code": [0.8, "acc", 1],
		"--animation-duration": [0, "lit", "0.1s"],
		"--button-base": [0.33, "btn", 1],
		"--button-hover": [0.4, "btn", 1],
		"--scrollbar-thumb": [0.35, "bg", 1],
		"--scrollbar-thumb-hover": [0.3, "btn", 1],
		"--form-placeholder": [0.6, "bg", 1],
		"--form-text": [0.95, "bg", 0.3],
		"--variable": [0, "lit", "#d941e2"],
		"--highlight": [0, "lit", "#efdb43"],
		"--tone-ok": [0.72, "tone", TONES.ok],
		"--tone-warn": [0.72, "tone", TONES.warn],
		"--tone-bad": [0.72, "tone", TONES.bad],
		"--paint-l": [0, "lit", 0.72],
		"--select-arrow": [0, "sheet", ARROW_DARK],
	},
};

const round = (x) => (typeof x === "number" ? Math.round(x * 1000) / 1000 : x);
const col = (l, c, h, a) => `oklch(${round(l)} ${round(c)} ${round(h)}${a ? ` / ${a}` : ""})`;
const chroma = (token, mul) =>
	mul === 1 || mul === undefined ? `var(${token})` : `calc(var(${token}) * ${mul})`;
/** Integers keep a `.0`: water.css writes `--sel-cm: 1.0`, and a copy that
 *  silently says `1` is a one-character diff nobody asked for. */
const scalar = (v) => (typeof v === "number" && Number.isInteger(v) ? `${v}.0` : v);

/** One recipe's computed value, for the panels' inline paint. `null` for a
 *  `var()` reference: the browser resolves it where the token is declared. */
function value_of(mode, [l, kind, mul, a], h, cbg, cacc) {
	switch (kind) {
		case "tone":
			return col(l, TONE_LC[mode][1], mul, a);
		case "hue":
			return col(l, TONE_LC[mode][1] * (mul ?? 1), h, a);
		case "lit":
			return mul;
		case "ref":
		case "sheet":
			return null;
		case "acc":
			return col(l, cacc * (mul ?? 1), h, a);
		case "btn":
			return col(l, cbg * 1.5 * (mul ?? 1), h, a);
		default:
			return col(l, cbg * (mul ?? 1), h, a);
	}
}

/** …and its symbolic form: the same recipe, still referencing the knobs —
 *  what water.css declares. */
function symbolic_of(mode, [l, kind, mul, a]) {
	const alpha = a ? ` / ${a}` : "";
	switch (kind) {
		case "tone":
			return `oklch(${round(l)} ${round(TONE_LC[mode][1])} ${mul})`;
		case "hue":
			return `oklch(${round(l)} ${round(TONE_LC[mode][1] * (mul ?? 1))} var(--h)${alpha})`;
		case "lit":
		case "ref":
		case "sheet":
			return `${mul}`;
		case "acc":
			return `oklch(${round(l)} ${chroma("--c-acc", mul)} var(--h)${alpha})`;
		case "btn":
			return `oklch(${round(l)} ${chroma("--c-btn", mul)} var(--h)${alpha})`;
		default:
			return `oklch(${round(l)} ${chroma("--c-bg", mul)} var(--h)${alpha})`;
	}
}

/** The tokens one panel paints with. `mach` is passed at every call site
 *  rather than defaulted to `machine`: Svelte re-runs a template expression
 *  when something *named in it* changes, and a default argument is named in
 *  here, where it can't be seen. Defaulted, the knobs only landed on reload. */
export function tokens(mode, h, cbg, cacc, mach) {
	// The hue itself, and not only the colours built from it: anything that
	// composes its own oklch() downstream (every gear, the rim) reads --h,
	// and --h resolves where it is declared.
	const out = { "--hue": h, "--h": h };
	for (const [name, recipe] of Object.entries(RECIPES[mode])) {
		const v = value_of(mode, recipe, h, cbg, cacc);
		if (v !== null) out[name] = v;
	}
	Object.assign(out, mach[mode]);
	return out;
}

export const style_of = (mode, h, cbg, cacc, mach) =>
	Object.entries(tokens(mode, h, cbg, cacc, mach))
		.map(([k, v]) => `${k}:${v}`)
		.join(";");

/** One theme's declarations, indented for the block it lands in, in the order
 *  water.css declares them: the recipes, the machine's scalars, then the
 *  sheet-only values (`--select-arrow`, last in water.css). */
function block(mode, indent) {
	const recipes = Object.entries(RECIPES[mode]);
	const row = ([name, recipe]) => `${indent}${name}: ${symbolic_of(mode, recipe)};`;
	const sheet = ([, [, kind]]) => kind === "sheet";
	return [
		...recipes.filter((r) => !sheet(r)).map(row),
		// scalars, verbatim — the machine composes its own oklch()
		...Object.entries(MACHINE[mode]).map(([name, v]) => `${indent}${name}: ${scalar(v)};`),
		...recipes.filter(sheet).map(row),
	].join("\n");
}

/**
 * The freeze artifact: what `Copy CSS` hands back, and what a person pastes
 * over water.css's palette block. Same two selectors the file uses (the
 * palette re-runs on `.hue-scope`, which is the element the tilt is written
 * on), so the offset stays where the app puts it.
 *
 * `offsets` is the fan (`{name: offset}`, `@stores/registry` + the doors):
 * it is *named* here, because no stylesheet reads it — `@stores/islands`
 * writes an island's tilt inline on <body>, and a door writes its own at the
 * top of its index.scss.
 */
export function export_css({ hue, c_bg, c_acc }, offsets = {}) {
	const fan = Object.entries(offsets)
		.map(([name, off]) => `${name} ${off > 0 ? "+" : ""}${off}`)
		.join(" · ");
	return `/* Painted in /play/hue — one hue, a small offset per island. */
:root,
.hue-scope {
	--hue: ${hue};
	--hue-offset: 0;
	--h: calc(var(--hue) + var(--hue-offset));
	--c-bg: ${c_bg};
	--c-acc: ${c_acc};
	--c-btn: calc(var(--c-bg) * 1.5);
${block("light", "\t")}
}
@media (prefers-color-scheme: dark) {
	:root,
	.hue-scope {
${block("dark", "\t\t")}
	}
}
/* The fan, where it actually lives — no class here reads it:
   @stores/islands writes an island's tilt inline on <body> from
   @stores/registry, and a door writes its own at the top of its
   index.scss, :root { --hue-offset: N; }. ${fan} */
`;
}
