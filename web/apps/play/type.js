/**
 * The root font size, as arithmetic — the candidates `/play/type` judges by
 * eye. Pure, one function of the facts a browser actually gives, so the
 * bench's numbers and the pasted sheet cannot disagree (`type.test.js`, a
 * cell per candidate; `index.css`'s own rule is read from the file).
 *
 * One line governs the whole tree — `web/common/optics/styles/index.css`:
 * `html { font-size: min(15px + 0.25vw, 19px) }` — and ~234 `em`/`rem`
 * font-size declarations hang off it, the ones that matter being small
 * fractions of it (`0.85em` ×80, `0.9em` ×39, `0.8em` ×37, `0.85rem` ×22).
 * At a phone's 390 CSS px the root resolves to ≈16px, at a desk to 19px —
 * so tavla's drawer row (`index.scss`, `.conv-item { font-size: 0.85rem }`)
 * reads `0.85 × 16 ≈ 13.6px` on the phone against `0.85 × 19 ≈ 16.2px` on
 * the desk. **The phone inherits a desk ramp and gets the smaller end of
 * it.** That is the tiny feeling, and it is a rule, not a mystery.
 *
 * A second ramp already drifts: `web/common/optics/styles/home.scss` is
 * `html { font-size: min(calc(15px + 0.4vw), 24px) }` for the guest and home
 * doors — steeper, higher ceiling, two ideas of one thing. Whatever wins
 * here has to be able to govern both.
 *
 * **What a browser will and will not tell you.** It gives the viewport in CSS
 * px (`vw`/`vh`), `window.devicePixelRatio` (dppx, and `@media
 * (min-resolution: …dppx)`), and `(pointer: coarse)` / `(hover: none)`. It
 * gives **no ppi, no physical size and no viewing distance** — so any
 * "physical" scaling is a heuristic over one of those proxies, and the owner's
 * "feels flaky" is the correct instinct about them. The proxies are not even
 * equal: a retina desk reports dpr 2 and a phone dpr 3, and it is the desk
 * that is the further one. Hence `both`, which pays the density share only
 * where the pointer is coarse.
 *
 * `hover` rides in the facts (the room shows it, and a candidate that wants it
 * may read it) but no candidate does: `hover: none` and `pointer: coarse` name
 * the same primary pointer, and `coarse` is the one that says *finger*.
 *
 * `vw` is the *viewport width in CSS px* (390 on the owner's phone, ~1440 on
 * a desk), so `0.25vw` is `0.0025 × vw`.
 */

/** The shipped ramp, verbatim: `min(15px + 0.25vw, 19px)`. */
export const RAMP = (vw) => Math.min(15 + 0.0025 * vw, 19);

const clamp = (lo, x, hi) => Math.min(Math.max(lo, x), hi);

/**
 * The knobs, as turned on `/play/type`. Three, because a bench is not a
 * spreadsheet: the coarse pointer's floor, and the density share's two
 * (`f`, and the ceiling on its multiplier).
 */
export const KNOBS = {
	/** px. A coarse pointer never reads the narrow end of the ramp. */
	floor: 17,
	/** how much of the reported density is paid: `1 + (dpr − 1) × f`. */
	f: 0.5,
	/** the ceiling on that multiplier — `ceil × the ramp` is the top. */
	ceil: 1.5,
};

/** The density share, as a multiplier: `clamp(1, 1 + (dpr − 1)·f, ceil)`. */
export const share = (dpr, k = KNOBS) => clamp(1, 1 + (dpr - 1) * k.f, k.ceil);

/**
 * The candidates. Each is `of(facts, knobs)` → a root font size in px, over
 * `{vw, dpr, coarse, hover}`; `knobs` names the knobs it reads, so the room
 * can render only those (and a candidate that reads none is a finish line).
 */
export const CANDIDATES = [
	{
		key: "today",
		label: "today",
		what: "min(15 + 0.25·vw, 19) — the sheet's own rule, the control.",
		knobs: [],
		of: ({ vw }) => RAMP(vw),
	},
	{
		key: "touch",
		label: "touch floor",
		what: "a coarse pointer: max(floor, the ramp).",
		knobs: ["floor"],
		of: ({ vw, coarse }, k) => (coarse ? Math.max(k.floor, RAMP(vw)) : RAMP(vw)),
	},
	{
		key: "share",
		label: "density share",
		what: "the ramp × clamp(1, 1 + (dpr − 1)·f, ceil) — retina desks pay it too.",
		knobs: ["f", "ceil"],
		of: ({ vw, dpr }, k) => share(dpr, k) * RAMP(vw),
	},
	{
		key: "both",
		label: "touch + share",
		what: "composed and gated: max(floor, the share × the ramp) on a coarse pointer.",
		knobs: ["floor", "f", "ceil"],
		of: ({ vw, dpr, coarse }, k) =>
			coarse ? Math.max(k.floor, share(dpr, k) * RAMP(vw)) : RAMP(vw),
	},
];

/** By key, for the room and the artifact. */
export const CANDIDATE = Object.fromEntries(CANDIDATES.map((c) => [c.key, c]));

/** One candidate's answer, in px. */
export const size = (key, facts, k = KNOBS) => CANDIDATE[key].of(facts, k);

/** The density tiers a browser reports, ascending. `devicePixelRatio` is
 *  quantised (1, 1.25 … 4, with oddities like 2.625 on Android), and CSS can
 *  only *ask* about it: there is no `dpr` unit, so a multiplication in JS is
 *  a media-query ladder in CSS — this list is the rungs. */
export const TIERS = [1.25, 1.5, 1.75, 2, 2.25, 2.5, 3, 3.5, 4];

const num = (x) => String(Math.round(x * 1000) / 1000);

/**
 * The `@media (min-resolution: …dppx)` rungs a candidate needs, as data: one
 * `[dppx, multiplier]` row per tier whose multiplier is *new* — the cascade
 * takes the highest matching tier, so a repeated multiplier is dead text.
 * Rows are ascending, and only a candidate that pays the share has any.
 */
export function ladder(key, k = KNOBS) {
	if (!CANDIDATE[key].knobs.includes("f")) return [];
	const out = [];
	let last = num(1);
	for (const dpr of TIERS) {
		const mul = num(share(dpr, k));
		if (mul === last) continue;
		out.push([dpr, mul]);
		last = mul;
	}
	return out;
}

/**
 * The artifact: the CSS to paste over `index.css`'s `html` rule — and, where
 * the winner needs it, over `home.scss`'s too, since two ramps are two ideas
 * of one thing. The base keeps the sheet's ramp; a coarse pointer adds the
 * floor; the share is the ladder above, because `dpr` lives in JS and not in
 * CSS. Every number here comes from the same functions the room draws with,
 * so the paste is a diff and never a transcription.
 */
export function export_css(key, k = KNOBS) {
	const c = CANDIDATE[key];
	const pays = (name) => c.knobs.includes(name);
	const ramp = "min(15px + 0.25vw, 19px)";
	/** One rung's declaration: the ramp, times the share, under the floor. */
	const decl = (mul) => {
		const scaled =
			mul === 1
				? ramp
				: `min(calc((15px + 0.25vw) * ${num(mul)}), ${num(19 * mul)}px)`;
		return pays("floor") ? `max(${num(k.floor)}px, ${scaled})` : scaled;
	};
	// A coarse floor with the share switched off is still one block; with the
	// share on, the ladder's rows carry it (and the floor) per tier.
	const rows = ladder(key, k);
	const rungs = rows.length ? rows : pays("floor") ? [[null, 1]] : [];

	const blocks = [`html {\n\tfont-size: ${ramp};\n}`];
	for (const [dpr, mul] of rungs) {
		const query = [
			pays("floor") ? "(pointer: coarse)" : null,
			dpr === null ? null : `(min-resolution: ${num(dpr)}dppx)`,
		]
			.filter(Boolean)
			.join(" and ");
		blocks.push(`@media ${query} {\n\thtml {\n\t\tfont-size: ${decl(mul)};\n\t}\n}`);
	}
	return (
		`/* /play/type — candidate: ${c.label}. Replaces index.css's html rule\n` +
		`   (and home.scss's, when this wins: two ramps, one idea). */\n` +
		blocks.join("\n") +
		"\n"
	);
}
