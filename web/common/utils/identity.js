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
 * **Where the phone's copy lives.** Everything above is a *hue* — a number CSS
 * reads on a disc, a bubble, a pane. The notification shade has no CSS, so the
 * shell now mirrors this very rule in Rust (`app/src-tauri/src/marks.rs`: the
 * same UTF-16 hash, the same wheel, and its own oklch→sRGB fold at the dark
 * `--paint-l`) and bakes a face with no page, no bridge and no cache. The two
 * spellings are held together by a fixture both sides read
 * (`web/common/utils/marks.fixture.json`).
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
