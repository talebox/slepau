/**
 * **What the screen's stage is drawing** (`docs/vidni.md` §3) — the pure half of
 * `Vidni.svelte`, so the rule is testable with no browser in the room.
 *
 * The stage holds **one "what is playing" per layer**, and at most two: the
 * arriving one at `opacity: 0` fading up, the leaving one fading to `0` on the
 * same 2 s clock. Nothing re-mounts at the end; the leaving layer is dropped
 * once its transition has landed. A change of *record* is a change of layer; a
 * pause, a seek or a title arriving for the record already on top is the same
 * layer with its item refreshed (that is what makes the transport stable while
 * it is pressed).
 *
 * **The sound is the shell's one** (`@stores/sound`), never a second element:
 * this module only reads its state and picks the cover off the record's own
 * picture rung.
 */
import { POSTER_Q, poster_at } from "../../common/utils/media.js";

/** The one clock the fade runs on (`docs/vidni.md` §3, §5.6). */
export const FADE = 2000;

/**
 * One sound, as a layer. `key` is the record when the item names one — the
 * store's own identity rule (`@stores/sound`'s `record_id`), so two spellings
 * of one record are one layer — and the `src` when nothing can name it.
 *
 * The cover is `poster_at`'s: the record's own picture rung (`POSTER_Q`), or a
 * whole URL a caller handed over (a twin's markup, the lane's seeded picture)
 * untouched. An audio's `artwork` is its cover where the record has no picture
 * of its own; a video's `poster` is frame one.
 */
export function item_of(sound) {
	const src = String(sound?.src ?? "");
	if (!src) return null;
	const id = String(sound?.id ?? "");
	return {
		key: id || src,
		id,
		src,
		kind: sound?.kind || "audio",
		title: sound?.title || "",
		cover: poster_at(id, sound?.poster || sound?.artwork || POSTER_Q),
		playing: !!sound?.playing,
	};
}

/** Idle when nothing is held; a sound when one is. Nothing else is a state. */
export function state_of(sound) {
	const item = item_of(sound);
	return item ? { mode: "sound", item } : { mode: "idle", item: null };
}

/**
 * The stage's next layers, given the state. Pure: the caller owns the DOM tick
 * that flips a new layer from `opacity: 0` to `1`.
 *
 * - idle → no layers.
 * - the record already on top → the same layer, item refreshed (`added: null`).
 * - a new record → the top layer becomes the leaving one (dropped if an older
 *   one was still fading), and the new one arrives (`added: key`).
 */
export function next_layers(layers, state) {
	if (state?.mode !== "sound" || !state.item) return { layers: [], added: null };
	const item = state.item;
	const top = layers.find((l) => !l.leaving);
	if (top?.key === item.key) {
		return {
			layers: layers.map((l) =>
				l === top ? { ...l, item } : l
			),
			added: null,
		};
	}
	const leaving = layers
		.filter((l) => !l.leaving)
		.slice(-1)
		.map((l) => ({ ...l, leaving: true }));
	return { layers: [...leaving, { key: item.key, item, leaving: false }], added: item.key };
}
