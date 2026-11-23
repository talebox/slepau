/**
 * **What this device's bar shows** (`docs/vidni.md` §7.2, §7.7) — one
 * derivation, so the pill in the launcher, home's strip and the ear at the
 * bottom edge cannot say different songs.
 *
 * **Attached (a screen's echo stands): the echo.** The session's item, its
 * place and the screen's own clock — `position`/`duration`/`playing` — exactly
 * as `@stores/screens` reads them off `stage/{device}`. **Detached: the hand's
 * own element**, `@stores/sound`, as it has always been.
 *
 * The bug this exists for (the owner, 2026-11-21: *"the older song is shown for
 * anything that only shows the store values"*): while a hand is attached, its
 * own element holds the last song it played locally — `begin_at` sends a
 * `load` and touches nothing in the palm (`@stores/queue`'s doc) — so every
 * surface that read `$sound` directly kept naming the **older** song while the
 * room was playing another. rilti's bar was right because it already read the
 * echo. One derivation, three call sites, no fourth copy.
 *
 * **This module imports `@stores/sound` and nothing else.** `remote$` lives
 * here rather than in `@stores/screens` so a common component (the serration)
 * can read the bar without pulling chunk's socket store into a login page;
 * `@stores/screens` sets it and re-exports it, so every existing import is
 * unchanged.
 */
import { derived, writable } from "svelte/store"
import { sound } from "./sound.js"

/** **The attached screen's echo, as a bar draws it** — `null` when no cast
 *  stands. Written by `@stores/screens::claim`; re-exported from there as
 *  `remote$` (the name the rest of the tree knows). */
export const remote$ = writable(null)

/** The bar with nothing on it — a store with no sound and no screen. */
export const empty_bar = () => ({
	remote: false,
	device: "",
	name: "",
	id: "",
	src: "",
	title: "",
	under: "",
	playing: false,
	position: 0,
	duration: 0,
	place: "",
	pending: null,
	refused: null,
	present: null,
	home: "gear",
	error: "",
})

/**
 * **The bar, derived.** `remote` says which truth it is: the screen's echo
 * (`true`, with its `device` so a transport press knows where to write) or this
 * device's own element (`false`).
 *
 * A **presentation** over the bed (`echo.present`, §7.3) names *that* record:
 * the words are the record's own (`@comps/SoundPill` asks the facts door with
 * the id) and the clock stays the bed's, because the bed is what is playing.
 */
export const bar$ = derived([remote$, sound], ([$remote, $sound]) => {
	if ($remote) {
		const present = $remote.present?.record ?? ""
		const id = present || $remote.id || ""
		// **An id with no title means "ask the facts door"** — the rule the
		// presentation case already follows. A record the screen is holding on its
		// own has no title on the echo (the row's closed shape carries its id and
		// kind, not a name), so the bar says nothing rather than the screen's name
		// standing in for a title; `@comps/SoundPill` reads the empty word and asks
		// `@stores/facts` with `id`, exactly as it does for a presentation.
		const unnamed = !present && !!$remote.id && !$remote.title
		return {
			remote: true,
			device: $remote.device ?? "",
			// **which screen it is** (§7.13): the slot says it while attached, the
			// same fact rilti's bar and home's strip draw
			name: $remote.name || $remote.device || "",
			id,
			src: id ? `/kurji/kurji/${id}` : "",
			title: present || unnamed ? "" : $remote.title || $remote.name || "",
			under: present || unnamed ? "" : $remote.title || $remote.name || "",
			playing: !!$remote.playing,
			position: Number($remote.position) || 0,
			duration: Number($remote.duration) || 0,
			place: $remote.place ?? "",
			pending: $remote.pending ?? null,
			refused: null,
			present: $remote.present ?? null,
			// **the home and the echo's refusal** (§7.5, §7.6): the card's own
			// lines, read off this one derivation rather than off `stage` again
			home: $remote.home ?? "gear",
			error: $remote.error ?? "",
		}
	}
	return {
		remote: false,
		device: "",
		name: "",
		id: $sound.id || "",
		src: $sound.src || "",
		title: $sound.title || "",
		under: $sound.title || "",
		playing: !!$sound.playing,
		position: Number($sound.position) || 0,
		duration: Number($sound.duration) || 0,
		place: "",
		pending: null,
		refused: $sound.error ?? null,
		present: null,
		home: "gear",
		error: "",
	}
})
