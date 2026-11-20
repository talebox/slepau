/**
 * **The screen's stage** (`docs/vidni.md` §3) — the pure half of
 * `Vidni.svelte`, so the layers are testable with no browser in the room.
 *
 * The stage holds **one "what is playing" per layer**, and at most two: the
 * arriving one at `opacity: 0` fading up, the leaving one fading to `0` on the
 * same 2 s clock. Nothing re-mounts at the end; the leaving layer is dropped
 * once its transition has landed. A change of *record* is a change of layer; a
 * pause, a seek or a title arriving for the record already on top is the same
 * layer with its item refreshed (that is what makes the transport stable while
 * it is pressed).
 *
 * **What the layer is comes from the cue, not from a sound**
 * (`web/apps/talebox/cue.js::shown_of`, `@stores/screens`): a sound, a video,
 * a note, or an `unknown` that draws the record's id and one sentence. A
 * screen never invents a second element; an audio and a video are the shell's
 * one sound (§3), and a note is text.
 */

/** The one clock the fade runs on (`docs/vidni.md` §3, §5.6). */
export const FADE = 2000

/** The modes that are one layer of a stage. `idle` is the gear and no layer. */
export const LAYERED = ["sound", "video", "note", "unknown"]

/**
 * The stage's next layers, given the state (`{mode, item}` as
 * `cue.js::shown_of` builds it). Pure: the caller owns the DOM tick that flips
 * a new layer from `opacity: 0` to `1`.
 *
 * - idle → no layers.
 * - the record already on top → the same layer, item refreshed (`added: null`).
 * - a new record → the top layer becomes the leaving one (dropped if an older
 *   one was still fading), and the new one arrives (`added: key`).
 */
export function next_layers(layers, state) {
	if (!LAYERED.includes(state?.mode) || !state.item) return { layers: [], added: null }
	const item = state.item
	const top = layers.find((l) => !l.leaving)
	if (top?.key === item.key) {
		return {
			layers: layers.map((l) => (l === top ? { ...l, item, mode: state.mode } : l)),
			added: null,
		}
	}
	const leaving = layers
		.filter((l) => !l.leaving)
		.slice(-1)
		.map((l) => ({ ...l, leaving: true }))
	return {
		layers: [...leaving, { key: item.key, item, mode: state.mode, leaving: false }],
		added: item.key,
	}
}
