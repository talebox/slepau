/**
 * **The screen's stage** (`docs/vidni.md` §3, §7.3, §7.5) — the pure half of
 * `Vidni.svelte`, so the layers are testable with no browser in the room.
 *
 * The stage draws **three channels**: the **idle** (the floor — a screen's pin,
 * or the gear where nothing is pinned), a **bed** (the cover, blurred, and the
 * music) and a **presentation** (a note, an image, a video) over them. This file
 * is only the fading: at most one live layer per channel, plus at most one of
 * each fading out.
 *
 * **The idle is a channel and not a fallback** (the owner, 2026-12-06: *the
 * existence of a pin/idle value should have the same importance as a cast from
 * the client and not be treated as just a rotated gear*). A pin has the
 * standing of a cast, so its layer is painted **first** and everything else is a
 * widget over it; the gear is the idle channel's *empty* value, never an
 * overlay that appears when the room is quiet.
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
 * §5.6. A **film on the floor** is the same rule from the other side: it takes
 * the cover and the floor's own picture with it.
 *
 * **What the layer is comes from the record's kind, not from the verb**
 * (`web/apps/talebox/cue.js::shown_of`, `stage.js::channel_of`,
 * `@stores/screens`): a sound, a video, a note, an image, or an `unknown` that
 * draws the record's id and one sentence. A screen never invents a media
 * element; the bed is the shell's one sound (§3), and a note is text.
 *
 * **A bed over a floor draws no layer** (the owner, 2026-12-06: a pin is
 * wallpaper, and playing music from a hand must not bring the fullscreen audio
 * player to a screen with an idle value set): the cover would hide the pin, so
 * the bed keeps its element and its **strip** (`stage.js::drawn`) and the stage
 * keeps the floor. That is the one place this file knows a thing the drawing of
 * a layer does not: where a floor is, a bed is a widget.
 */

import { exclusive_of } from "./stage.js"
import { POSTER_Q, poster_at, same_cover } from "../../common/utils/media.js"

/** The one clock the fade runs on (`docs/vidni.md` §3, §5.6). */
export const FADE = 2000

/** The modes that are one layer of a stage — the **gear** included (§7.5): it is
 *  the idle channel's empty value, and an empty floor is still a layer. */
export const LAYERED = ["gear", "sound", "note", "image", "video", "unknown"]

/** The three channels (`docs/vidni.md` §7.3, §7.5), in paint order — the floor
 *  first, then the bed, then what is over them. */
export const CHANNELS = ["idle", "bed", "present"]

/**
 * **The stage's next layers**, given the three channels (`{idle, bed, show}` as
 * `@stores/screens::showing$` holds them). Pure: the caller owns the DOM tick
 * that flips a new layer from `opacity: 0` to `1`.
 *
 * - **the floor is the first layer, always** (§7.5): the pin's drawing when the
 *   pin names a record a screen can draw, or the **gear** when nothing is
 *   pinned — never an overlay that appears when the room is quiet.
 * - a layer whose channel and key are already live → the same layer, its item
 *   refreshed (a pause, a title); `added` does not name it.
 * - a new bed, or a new presentation → the old one leaves, the new one arrives.
 * - **a bed over a drawn floor is no layer** (the owner, 2026-12-06): the cover
 *   would hide the pin, and the pin is wallpaper with the music as a widget. The
 *   bed's element keeps playing and its strip is `stage.js::drawn`'s answer.
 * - **a video live on the presentation channel → no bed layer** (no cover
 *   behind a video), and a **film on the floor** takes the cover the same way.
 * - nothing on any channel but the gear → the gear layer is the room, and what
 *   was up is leaving on the same clock.
 *
 * The layers are in paint order — the floor, the bed, the presentation, and
 * inside a channel the leaving one under the arriving one — so the last live one
 * is what the room's centre shows (`data-vidni-layer="top"`).
 */
export function next_layers(layers, state = {}) {
	const bed = state?.bed?.item ? state.bed : null
	const present = state?.show?.item ? state.show : null
	// **the floor** (§7.5): the idle channel's drawing. `idle` is `null` where the
	// pin's drawing lives on another channel — a **list** pin's items are this
	// page's, not the wire's (§7.9), and a **sound** pin is the room's one element
	// (§3) — so there is no floor layer for either, and the stage leaves the
	// channel to what draws them.
	const idle = state?.idle ?? null
	const floor = idle?.item ? idle : null
	const gear = !floor && idle?.mode === "gear"
	// what this state wants drawn, in paint order
	const wanted = []
	// **the floor goes first** (§7.5): a pin has the standing of a cast, so it is
	// the layer everything else is painted over. A **film** is the screen (§7.3):
	// no floor is drawn behind it, because its own layer *is* the floor.
	if (floor && !exclusive_of(present?.kind))
		wanted.push({
			channel: "idle",
			mode: floor.mode,
			kind: String(floor.kind ?? ""),
			item: floor.item,
			// **the identity is `home_key_of`'s** (`screen.js::set_idle`), so a pin
			// that does not move is not a redraw
			key: `idle:${floor.key ?? floor.item.key}`,
		})
	else if (gear && !exclusive_of(present?.kind)) wanted.push({ channel: "idle", mode: "gear", key: "idle:gear" })
	// **the exclusive question is `stage.js::exclusive_of`** (§7.3): a film takes
	// the cover away with it, and a new exclusive kind is that table's edit — not
	// a second `"video"` here. The layer carries its `kind` so the drawing
	// (`VidniStage.svelte`) asks the same predicate. A bed over a **drawn floor**
	// draws no layer: the cover would hide the pin, and the pin is wallpaper.
	// **a session is one picture** (the owner, 2026-12-06: *"cover doesn't fade
	// in/out if it's the same cover"*): a list's own sleeve (`lists.js::items_of`'s
	// `cover`, the album's art) dresses every item it walks through, so a track
	// change inside one album draws the *same* URL and the layer below keeps it.
	// `poster_at` is the join from a record id to the URL the browser fetches — a
	// list's cover is an id, and `same_cover` compares URLs (`common/utils/
	// media.js:247`, one cell in `media.test.js`). The rung is the gallery's
	// own (`POSTER_Q`): a list's sleeve is a picture, never a film's poster, and it is
	// the same string a record's own sleeve is drawn at (`shown_of`'s `cover`), so a
	// bed that starts on the cover's own track does not even re-fetch. A lone record
	// cast has no session and wears its own poster, as before.
	const session_cover = String(state?.session?.cover ?? "")
	const cover_of = (item) =>
		session_cover ? poster_at(session_cover, POSTER_Q) : String(item?.cover ?? "")
	if (bed && !floor && !exclusive_of(present?.kind) && !exclusive_of(idle?.kind))
		wanted.push({
			channel: "bed",
			mode: "sound",
			item: { ...bed.item, cover: cover_of(bed.item) },
			key: `bed:${bed.item.key}`,
		})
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
		const same = live.find(
			(l) =>
				l.channel === want.channel &&
				// **the same picture is not a new drawing**: two songs of one album draw
				// the same blurred cover, and a cross-fade between two copies of one
				// picture dips (the two layers' 50% scrims pass through each other) while
				// a *different* cover is the transition this stage owes. The layer keeps
				// the key it was drawn with — the record's own name is not this layer's
				// (the room draws it in `VidniNowPlaying`) — and only its item moves on.
				(l.key === want.key || (want.channel === "bed" && same_cover(l.item?.cover, want.item?.cover))),
		)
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
	// channels in their own order (the floor, the bed, then what is over it), and
	// inside a channel the leaving layer stays *under* the arriving one. A reorder
	// is a node moved in the DOM, which chromium treats as re-inserted — the
	// leaving layer would land at `opacity: 0` instead of fading to it
	const rank = (l) => ({ idle: 0, bed: 2 }[l.channel] ?? 4) + (l.leaving ? 0 : 1)
	return { layers: [...next, ...leaving].sort((a, b) => rank(a) - rank(b)), added }
}

/** The key of the layer at the top of the stage — the last one still live (the
 *  presentation if there is one, else the bed, else the floor) — or `null` for
 *  no layer at all. `"idle:gear"` is the room's face: the gear is the idle
 *  channel's empty value, and it is the top exactly while nothing is over it. */
export const top_of = (layers) => {
	const live = (layers ?? []).filter((l) => !l.leaving)
	return live.length ? live[live.length - 1].key : null
}

/**
 * **The room's remote, as one table** (`docs/vidni.md` §7.3) — what a key a
 * television has *means*, or `null` for one the room lets go. `Vidni.svelte` is
 * the only caller, and it is the only keymap a screen has: the browser's own
 * `keydown` reaches it directly, and Android's D-pad reaches it replayed
 * through the bridge (`MainActivity.dispatchKeyEvent` → `Remote.key` →
 * `app/src/bridge.js`), so a second road cannot mean a second thing.
 *
 * The arrows are the timeline (§7.3). **The centre is the transport's
 * play/pause** (the owner, 2026-11-30: *"could we make the center button
 * play/pause and top/bottom buttons not do anything for now"*) — it used to be
 * the browser's click on whatever had the focus, which is why a remote's OK
 * pressed a ⏮. The vertical pair is **nothing**: it is not in the table, and
 * the page swallows it so the WebView cannot walk a focus ring the room no
 * longer draws.
 *
 * `Enter`/`' '` are also the way out's hold (`Vidni.svelte`'s `HOLD_KEYS`): the
 * hold speaks first, so a *short* press of them is this table's toggle, read at
 * `keyup` — a held one is §7.10's sheet and presses nothing.
 */
export const remote_act = (key) => {
	switch (key) {
		case "ArrowLeft":
			return "prev"
		case "ArrowRight":
			return "skip"
		case "Enter":
		case " ":
		case "Spacebar":
		case "MediaPlayPause":
			return "toggle"
		default:
			return null
	}
}
