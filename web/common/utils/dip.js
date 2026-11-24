/**
 * **The face's in and out** — one short gesture for a sound's drawing, so a
 * strip that arrives (a note played, a cast attached, a row that learns what a
 * screen holds) and a ring that leaves (the bed stopped, the room went back to
 * its gear) read as a deliberate breath rather than a pop.
 *
 * **It is the ink's own gesture, not a new colour**: opacity on a drawing that
 * is already `currentColor`, and a hair of scale from the middle — both
 * composited properties, both cheap on a face that is running a drawing clock
 * underneath. Nothing here is decoration *of* the sound; it is the sound's
 * face coming and going.
 *
 * **One spelling, so the two poses cannot drift**: every `in:` in
 * `@comps/Waveform` and every `out:` on the box a caller gives it is this
 * function. (Svelte 4 refuses `out:` on a *component*, and a component's own
 * destruction is immediate — so an outro can only ever be the caller's, on the
 * element that holds the face. That is why `in:` lives inside the drawing and
 * `out:` at its host.)
 *
 * **`prefers-reduced-motion` is a cut, not a different drawing.** The query is
 * asked when the transition starts, so an emulated reduce (the pixel lane does
 * this) needs no cooperation from any caller: `duration: 0` and the face is
 * simply there, or simply gone. What is *not* suppressed is the played ink's
 * advance (`@utils/ink`): that is the sound's own data, not an entrance.
 */

/** how long a face takes to come or go, ms — small and quick; a drawing that
 *  lingers makes a person wait for a sound that is already playing */
export const DIP_MS = 170;

const QUERY = "(prefers-reduced-motion: reduce)";
const ease = (t) => 1 - (1 - t) ** 3;

/** Is the person asking motion to be spared? Read at the transition's start. */
export function still() {
	try {
		return !!globalThis.matchMedia?.(QUERY)?.matches;
	} catch {
		return false;
	}
}

/**
 * A Svelte transition: `in:dip` on the drawing's own root, `out:dip` on the box
 * that holds it. Svelte hands the same function the reverse run for an outro
 * (its keyframes are generated from the progress it asks for), so one function
 * is both directions.
 */
export function dip(node, { ms = DIP_MS } = {}) {
	return {
		duration: still() ? 0 : ms,
		easing: ease,
		// the ink comes up from nothing and a hair from the middle — never a
		// slide, which would read as the drawing *moving* rather than arriving
		css: (t) => `opacity:${t};transform:scale(${(0.972 + 0.028 * t).toFixed(4)})`,
	};
}
