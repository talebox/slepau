/**
 * **The chat's one stage** (`../kurji/stage.js`): a tap on a picture opens
 * kurji's own deep screen over the chat, and ←/→ walks the album the tap came
 * from (`docs/tavla.md` §Media — *the deep screen stays kurji's*).
 *
 * A store and one host (`Gallery.svelte`, mounted by `App.svelte`), because a
 * message wears pictures in three places and none of them should know how a
 * lightbox is mounted: **the band** of what was sent (`MediaBand.svelte`), **the
 * pictures she wrote into her words** (a `![creepy duck](/kurji/kohuf_…)`, which
 * is what `gen_image` tells her to do), and **a call's own pictures** in the
 * ledger (`Work.svelte`). All three are one drawing to the hand, so they are one
 * stage here — `lib/open_pictures.js` is the action that reads the message and
 * asks, and this file is only the answer.
 */
import { get, writable } from "svelte/store"

/** `{ list, id }` while a stage is up — the album being walked, and the record
 *  on screen — or `null` for a chat with nothing open. */
export const stage$ = writable(null)

/**
 * **Kurji's lightbox, loaded on the first tap and never before** — a chat that
 * never opens a picture never loads the viewer at all. Shared here (not in
 * `Gallery.svelte`) because the expansion needs it *before* it opens the
 * stage: `document.startViewTransition` captures the new snapshot as soon as
 * the update callback resolves, so the stage has to be a mounted element by
 * then (`@utils/expand::run`, `lib/open_pictures.js`, `MediaBand.svelte`).
 */
export const stage_component$ = writable(null)
let loading = null
export function load_stage() {
	const already = get(stage_component$)
	if (already) return Promise.resolve(already)
	if (!loading)
		loading = import("../../kurji/stage.js")
			.then((m) => {
				stage_component$.set(m.Stage)
				return m.Stage
			})
			.catch(() => {
				loading = null
				return null
			})
	return loading
}

/** **Open the stage on `id`**, with `list` (record ids, in the order the message
 *  draws them) as the walk. An id that is not a record opens nothing: the tap
 *  leaves the chat as it was rather than pretending something happened. */
export function open_stage(list, id) {
	if (id) stage$.set({ list, id })
}

/** A walk (`Details.svelte`'s ←/→ and its filmstrip): the same stage, the next
 *  record — the album stays what it was. */
export function walk_stage(id) {
	stage$.update((s) => (s && id ? { ...s, id } : s))
}

/** The ✕, the Esc, a tap on the black: nothing is open. */
export function close_stage() {
	stage$.set(null)
}
