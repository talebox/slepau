/**
 * **The screen's stage** (`docs/vidni.md` §3, §7.3) — the pure half of
 * `Vidni.svelte`, so the layers are testable with no browser in the room.
 *
 * Since slice C the stage draws **two channels** (`stage.js`): a **bed** (the
 * cover, blurred, and the music) and a **presentation** (a note, an image, a
 * video) over it, or instead of it. This file is only the fading: at most one
 * layer per channel is live, plus at most one of each fading out.
 *
 * The fade is two layers over one stage: the arriving one at `opacity: 0`
 * fading up, the leaving one fading to `0` on the same 2 s clock. Nothing
 * re-mounts at the end; the leaving layer is dropped once its transition has
 * landed. A change of *record* — or of presentation — is a change of layer; a
 * pause, a seek or a title arriving for the layer already on top is the same
 * layer with its item refreshed (that is what makes the transport stable while
 * it is pressed).
 *
 * **A video takes the cover away with it** (§7.3's "no cover behind it"): no
 * bed layer is live while a video is up, so the room is the video and the
 * video's own transport. When it ends, the cover fades back in — the same 2 s,
 * §5.6.
 *
 * **What the layer is comes from the record's kind, not from the verb**
 * (`web/apps/talebox/cue.js::shown_of`, `stage.js::channel_of`,
 * `@stores/screens`): a sound, a video, a note, an image, or an `unknown` that
 * draws the record's id and one sentence. A screen never invents a media
 * element; the bed is the shell's one sound (§3), and a note is text.
 */

import { exclusive_of } from "./stage.js"

/** The one clock the fade runs on (`docs/vidni.md` §3, §5.6). */
export const FADE = 2000

/** The modes that are one layer of a stage. `idle` is the gear and no layer. */
export const LAYERED = ["sound", "note", "image", "video", "unknown"]

/** The two channels (`docs/vidni.md` §7.3) — the bed and what is over it. */
export const CHANNELS = ["bed", "present"]

/**
 * The stage's next layers, given the two channels (`{bed, show}` as
 * `@stores/screens::showing$` holds them). Pure: the caller owns the DOM tick
 * that flips a new layer from `opacity: 0` to `1`.
 *
 * - nothing on either channel → no layer is *live*: whatever was on the stage
 *   is on its way out on the same 2 s (`leaving: true`), and the gear comes
 *   back underneath it — emptying the room is a fade, never a cut.
 * - a layer whose channel and key are already live → the same layer, its item
 *   refreshed (a pause, a title); `added` does not name it.
 * - a new bed, or a new presentation → the old one leaves, the new one arrives.
 * - **a video live on the presentation channel → no bed layer**: no cover
 *   behind a video, so the bed leaves while the video is up.
 *
 * The layers are in paint order — the bed first, the presentation over it, and
 * inside a channel the leaving one under the arriving one — so the last live one
 * is what the room's centre shows (`data-vidni-layer="top"`).
 */
export function next_layers(layers, state = {}) {
	const bed = state?.bed?.item ? state.bed : null
	const present = state?.show?.item ? state.show : null
	// what this state wants drawn, in paint order
	const wanted = []
	// **the exclusive question is `stage.js::exclusive_of`** (§7.3): a film takes
	// the cover away with it, and a new exclusive kind is that table's edit — not
	// a second `"video"` here. The layer carries its `kind` so the drawing
	// (`VidniStage.svelte`) asks the same predicate.
	if (bed && !exclusive_of(present?.kind))
		wanted.push({ channel: "bed", mode: "sound", item: bed.item, key: `bed:${bed.item.key}` })
	if (present)
		wanted.push({
			channel: "present",
			mode: present.mode,
			kind: String(present.kind ?? ""),
			item: present.item,
			key: `present:${present.item.key}`,
		})
	// **an empty room is a fade too** (§7.3, the owner's correction of 2026-11-21):
	// a `stop`, the album's end, or a `dismiss` that empties the bed takes the last
	// layer to `opacity: 0` on the house's 2 s while the gear comes back under it —
	// the return half of the same cross-fade that brought the ring. The caller
	// drops the faded layer once its transition has landed.
	if (!wanted.length)
		return {
			layers: (layers ?? []).map((l) => (l.leaving ? l : { ...l, leaving: true })),
			added: [],
		}

	const live = (layers ?? []).filter((l) => !l.leaving)
	const kept = new Set()
	const added = []
	const next = wanted.map((want) => {
		const same = live.find((l) => l.channel === want.channel && l.key === want.key)
		if (same) {
			kept.add(same)
			return { ...same, item: want.item, mode: want.mode, kind: want.kind, leaving: false }
		}
		added.push(want.key)
		return { ...want, leaving: false, arrived: false }
	})
	// everything live that this state no longer draws is on its way out; it
	// stays in the room until its own 2 s have passed
	const leaving = live.filter((l) => !kept.has(l)).map((l) => ({ ...l, leaving: true }))
	// **paint order, and it must not move a layer that is already drawn**: the
	// channels in their own order (the bed, then what is over it), and inside a
	// channel the leaving layer stays *under* the arriving one. A reorder is a
	// node moved in the DOM, which chromium treats as re-inserted — the leaving
	// layer would land at `opacity: 0` instead of fading to it
	const rank = (l) => (l.channel === "bed" ? 0 : 2) + (l.leaving ? 0 : 1)
	return { layers: [...next, ...leaving].sort((a, b) => rank(a) - rank(b)), added }
}

/** The key of the layer at the top of the stage — the last one still live (the
 *  presentation if there is one, else the bed) — or `null` for the gear. */
export const top_of = (layers) => {
	const live = (layers ?? []).filter((l) => !l.leaving)
	return live.length ? live[live.length - 1].key : null
}

/**
 * **The room's gear, right now** — the machine's outline at the room's centre,
 * which is what a screen shows when it shows nothing (§7.3).
 *
 * `up` is §7.3's own rule: the gear is the room's face only while **no layer is
 * live**. What is *leaving* does not count, which is the half that matters —
 * a `stop` gives the gear back on the first frame of the 2 s and the bed fades
 * out over it, so emptying the room stays a cross-fade and never a cut.
 *
 * `here` is the extra the DOM needs and the rule above does not say: a gear that
 * has stopped being the face is not *drawn* any more, and **a gear mounted at
 * `opacity: 0` is not nothing** — its own rAF clock turns for a room nobody is
 * looking at, and its subtree sits in the document (the owner, 2026-11-27:
 * *shouldn't the screen hide the gear so its not eating DOM and rendering when
 * it doesn't have to?*). So it leaves the tree. The one extension is the fade
 * itself: `tail` keeps it mounted for the 2 s its exit takes, or the cross-fade
 * into the ring would have one end and become a cut.
 */
export function gear_of(layers, { tail = false } = {}) {
	const up = !(layers ?? []).some((l) => !l.leaving)
	return { up, here: up || tail }
}
