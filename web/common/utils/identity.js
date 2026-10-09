/**
 * **One name, one identity** — the hash every surface that draws a person,
 * a household or a room agrees on.
 *
 * FNV-1a, 32-bit — tiny and stable; enough to spread names over four marks
 * (`mark_of`, the discs `UserImg.svelte` draws where no photo is) and a wheel
 * of hues (`hue_of`: the disc, a message bubble, the pane behind them, and a
 * household's plot on the federation map, `fed_map.js`). **One range of that
 * wheel is the box's own** ([`BOX_HUES`]): her chats and her own mark live
 * inside it, and nobody else's hue is allowed in ([`hue_of`], [`box_hue_of`]).
 *
 * **The two spellings, and which won.** The disc's own truth is
 * `(fnv1a(name) >>> 2) % 360`: the two low bits have already picked the mark,
 * so the hue starts *above* them — one hash, two answers that cannot walk the
 * wheel in step with each other. The copy that lived in `fed_map.js` read
 * `(h >>> 0) % 360`, the mark's own bits again; it drifted from the disc in
 * the low bits, so a household's plot could sit a little off the hue of its
 * own boxes' faces. That spelling lost. There is one `hue_of` now, and a
 * name's disc and its bubble are the same hue by construction — they call the
 * same function.
 *
 * **The one place a hue leaves the webview.** Everything above is a *hue* —
 * a number CSS reads on a disc, a bubble, a pane. The phone's shade has no
 * CSS: the shell bakes a face before any page is up, so what crosses the door
 * is a concrete sRGB triple ([`tint_of`]) beside the mark ([`mark_of`]) that
 * picks the glyph. The fold from oklch to sRGB is the engine's, never this
 * module's — a hue is written into a probe and the engine's own answer is read
 * back, exactly the conversion the disc is painted by, so it cannot drift from
 * it when the palette moves. Where the engine can't answer, a 1×1 canvas is the
 * same conversion by another door; with no DOM at all the honest answer is
 * `null`.
 */

/**
 * FNV-1a, 32-bit. `s` is coerced to a string, so a name that is missing
 * (`undefined`, `null`) hashes as the empty string rather than throwing —
 * a face with no name yet is the caller's problem to gate, not this one's.
 */
export function fnv1a(s) {
	const str = String(s ?? "");
	let h = 0x811c9dc5;
	for (let i = 0; i < str.length; i++) {
		h ^= str.charCodeAt(i);
		h = Math.imul(h, 0x01000193);
	}
	return h >>> 0;
}

/** One hash, two answers: the low bits pick the mark… */
export const mark_of = (name) => fnv1a(name) & 3;

/**
 * **The box's own band** (the owner's ruling, 2026-10-04: *I want her in the hue
 * range 240 to 300, everything else from <230 and >310 is everyone else's
 * range*).
 *
 * A pane's colour is a fact about *who the conversation is with*, and a hash
 * alone cannot say *this one is one of hers*: her own threads came out at 184,
 * 185, 25 and 316 — two of them one degree apart — and a room called `The troo`
 * sat at 15 beside her 1:1's 17. So one range is reserved. **240–300 is hers**:
 * her chats spread inside it and her own mark sits in it ([`box_hue_of`]), while
 * every person, room and household draws from a wheel that does not contain it
 * ([`hue_of`]).
 *
 * The band is cut out of **her name's own hash**, so it moves when a keeper
 * renames the box; and it is that box's — a name wears a different hue here than
 * on a box named otherwise, which is the one place this module's “every surface
 * agrees” is agreement *about this box*.
 */
export const BOX_HUES = [240, 300];

/** The ten degrees of margin either side of her band — the owner's *<230 and
 *  >310*: nobody draws a hue that is a step away from hers, so “near her band”
 *  can never be a coincidence of two hashes. */
const MARGIN = 10;

/** **Everybody else's wheel**: the hues her band and its margins leave — 0–229
 *  and 310–359 — which is 280 of them, and 230 is where the lower stretch ends.
 *
 * A name is **folded onto this wheel** (`% 280`), not moved out of the band once
 * it lands inside: the band is not a place a colour can be pushed out of, it is
 * a place this wheel simply does not contain — so no name can be inside it, and
 * retuning [`BOX_HUES`] cannot leave a hole in the rule. What the fold costs is
 * what a smaller wheel always costs: two names can share a hue, roughly as often
 * as they already could on the whole 360. */
const FREE_LOW = BOX_HUES[0] - MARGIN;
const FREE_HUES = 360 - (BOX_HUES[1] - BOX_HUES[0]) - 2 * MARGIN;

/** …the next ones pick its hue — **never in the box's own band** ([`BOX_HUES`]):
 *  everyone else's wheel starts above the margin and jumps hers. */
export const hue_of = (name) => {
	const m = (fnv1a(name) >>> 2) % FREE_HUES;
	return m < FREE_LOW ? m : m + (360 - FREE_HUES);
};

/** **The box's own hue** — her mark's, and the pane of a chat with her alone
 *  (`lib/rooms.js::pane_hue`): the same hash as ever, laid inside her band
 *  instead of onto the wider wheel. */
export const box_hue_of = (name) =>
	BOX_HUES[0] + ((fnv1a(name) >>> 2) % (BOX_HUES[1] - BOX_HUES[0]));

/**
 * The disc's lightness and chroma, as the notification shade paints it: the
 * same 0.16 chroma `UserImg.svelte` draws, and `--paint-l`'s **dark** value.
 *
 * **The shade's lightness is spelled, not read.** A notification's shade is
 * the dark one whatever theme the app is showing, and `--paint-l`
 * (`common/optics/styles/water.css`) is 0.55 in the light block and **0.72 in
 * the `@media (prefers-color-scheme: dark)` block**. Reading the live custom
 * property would hand back the light value on a light-themed app, so the
 * constant is written here — the same 0.72 that dark block spells.
 */
const TINT_L = 0.72;
const TINT_C = 0.16;

/** hue → `#rrggbb`, so the engine is asked once per hue, not once per render. */
const tints = new Map();

/** One 0–255 channel as two lowercase hex digits, clamped. */
const channel = (n) =>
	Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0");

const to_hex = (r, g, b) =>
	[r, g, b].every(Number.isFinite)
		? `#${channel(r)}${channel(g)}${channel(b)}`
		: null;

/**
 * The engine's colour answer as a lowercase `#rrggbb`, or `null` when it is
 * not one this module recognises. Exported — and free of any DOM — so the
 * parse (the only arithmetic in the handoff) is tested in node.
 *
 * Two shapes are recognised, Chromium's two answers for the same probe:
 * `rgb(r, g, b)` with 0–255 channels, and the float form `color(srgb r g b)`
 * with 0–1 ones. Either case is accepted; anything else is `null`.
 */
export const hex_of = (text) => {
	if (typeof text !== "string") return null;
	const s = text.trim();
	const rgb = /^rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)/i.exec(s);
	if (rgb) return to_hex(+rgb[1], +rgb[2], +rgb[3]);
	const srgb =
		/^color\(\s*srgb\s+([\d.eE+-]+)\s+([\d.eE+-]+)\s+([\d.eE+-]+)\s*\)$/i.exec(s);
	if (srgb)
		return to_hex(+srgb[1] * 255, +srgb[2] * 255, +srgb[3] * 255);
	return null;
};

/**
 * The engine's own fold of `oklch(TINT_L TINT_C <hue>)` into sRGB, or `null`
 * where no engine can answer.
 *
 * The probe is written as **relative colour syntax** —
 * `rgb(from oklch(…) r g b)` — because Chromium serialises a plain
 * `color: oklch(…)` straight back as `oklch(…)`, which is no sRGB at all;
 * `r g b` makes it hand back the folded channels. It is feature-detected
 * before it is trusted (an engine without relative syntax would leave the
 * probe at its inherited colour and hand back a *wrong* hex, so a missing or
 * unrecognised answer sends us to the canvas instead).
 */
const resolved = (hue) => {
	if (typeof document === "undefined") return null;
	const paint = `rgb(from oklch(${TINT_L} ${TINT_C} ${hue}) r g b)`;
	try {
		const root = document.body ?? document.documentElement;
		const supported = !globalThis.CSS?.supports || globalThis.CSS.supports("color", paint);
		if (root && typeof getComputedStyle === "function" && supported) {
			const probe = document.createElement("span");
			probe.style.color = paint;
			// An engine that dropped the declaration leaves `color` empty and the
			// probe unknowable — take the canvas door rather than a guessed hue.
			if (probe.style.color) {
				root.appendChild(probe);
				const hex = hex_of(getComputedStyle(probe).color);
				probe.remove();
				if (hex) return hex;
			}
		}
	} catch {}
	// …and where the probe can't, a 1×1 canvas is the same engine, another door.
	try {
		const canvas = document.createElement("canvas");
		canvas.width = canvas.height = 1;
		const ctx = canvas.getContext?.("2d");
		if (ctx) {
			ctx.fillStyle = `oklch(${TINT_L} ${TINT_C} ${hue})`;
			ctx.fillRect(0, 0, 1, 1);
			const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
			return to_hex(r, g, b);
		}
	} catch {}
	return null;
};

/**
 * **A name's hue as the browser's own sRGB** — the one number the webview
 * hands the shell, so a phone notification can paint the same disc
 * `UserImg.svelte` draws. Lowercase `#rrggbb`, or `null` where no engine could
 * fold the hue (node, a test): the honest answer, never a guess.
 *
 * Memoised per hue: the disc asks this once and the answer never moves.
 * `document` is touched only inside — this module is imported by node tests,
 * so an import-time DOM read would break the suite.
 */
export const tint_of = (name) => {
	const hue = hue_of(name);
	if (tints.has(hue)) return tints.get(hue);
	const hex = resolved(hue);
	if (hex) tints.set(hue, hex);
	return hex;
};
