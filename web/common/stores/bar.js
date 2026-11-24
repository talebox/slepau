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
 * **The top channel is the bar's truth** (§7.3, the surface audit 2026-11-27):
 * while a **film** owns the screen (`stage.js::exclusive_of`), its own
 * `show.position`/`playing`/`duration` are the bar's transport and clock, not
 * the bed's — the bed is paused under a film, and a phone that clocked the
 * music while a film played named the wrong thing and could not pause it. A
 * **still** (a note, a picture) keeps the bed's transport and clock: the music
 * is still playing under it, and the still has no clock of its own.
 *
 * **A record's kind says which door has its face** (`apps/talebox/stage.js`):
 * audio, video and the pictures are kurji's, and a presentation of one of them
 * is named by its own `/{id}` and `/{id}/facts`; a **note** is chunk's record
 * ([`chunk_owned`], `cue.js::NOTE`), drawn on the screen by its own words and
 * never by this bar — kurji's record doors can only refuse a note's id. So a
 * note over the bed leaves the bar on the bed, whose record does have a face and
 * whose clock the bar wears anyway (§7.3). The owner's report (2026-11-22): a
 * chunk page asked `/kurji/kurji/tadok_lifap/peaks` and `/facts` every echo —
 * the note's id, at a door that never had it.
 *
 * **This module imports `@stores/sound` and one pure table** — `stage.js`, which
 * holds no store and no socket, so a login page still does not pull chunk's
 * socket in. `remote$` lives here rather than in `@stores/screens` so a common
 * component (the serration) can read the bar without pulling that store;
 * `@stores/screens` sets it and re-exports it, so every existing import is
 * unchanged.
 */
import { derived, writable } from "svelte/store"
import { chunk_owned, exclusive_of } from "../../apps/talebox/stage.js"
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
	// which channel the transport and clock belong to: a film's own, or the bed's
	film: false,
	home: "gear",
	error: "",
})

/**
 * **The bar, derived.** `remote` says which truth it is: the screen's echo
 * (`true`, with its `device` so a transport press knows where to write) or this
 * device's own element (`false`).
 *
 * A **presentation** over the bed (`echo.present`, §7.3) names *that* record
 * when the record is kurji's: the words are its own (`@comps/SoundPill` asks
 * the facts door with the id) and the clock stays the bed's, because the bed is
 * what is playing. A **note** is not kurji's (`stage.js::chunk_owned`), so it
 * names nothing here and the bar keeps the bed.
 */
export const bar$ = derived([remote$, sound], ([$remote, $sound]) => {
	if ($remote) {
		const present = $remote.present?.record ?? ""
		const present_kind = String($remote.present?.kind ?? "")
		// **Only a kind with a kurji face is the bar's to name.** A note is
		// chunk's record: its id belongs to no `/{id}/facts` or `/{id}/peaks`,
		// and its words are drawn on the screen by `Note.svelte`, so the bar
		// falls back to the bed — the record that is playing.
		const presents = !!present && !chunk_owned(present_kind)
		// **the top channel owns the transport while it is exclusive** — a film
		// (§7.3). A still keeps the words (`presents`) but no transport: what it
		// shows has no clock, and the music under it is still the bed's to pause.
		const film = presents && exclusive_of(present_kind)
		const clock = film ? $remote.present : $remote
		const named = presents ? present : String($remote.id ?? "")
		const kind = presents ? present_kind : String($remote.kind ?? "")
		const id = named && !chunk_owned(kind) ? named : ""
		// **The bar's own word for the record it names** — the caller's title when
		// it has one, `""` when `@stores/facts` must name it with `id` (a
		// presentation's own name, or a record the screen holds with no title on
		// the echo). A screen holding nothing says its name only as *where* it
		// plays, never as a title.
		const word = presents
			? ""
			: id
				? String($remote.title ?? "")
				: present
					? ""
					: $remote.title || $remote.name || ""
		return {
			remote: true,
			device: $remote.device ?? "",
			// **which screen it is** (§7.13): the slot says it while attached, the
			// same fact rilti's bar and home's strip draw
			name: $remote.name || $remote.device || "",
			id,
			src: id ? `/kurji/kurji/${id}` : "",
			title: word,
			under: word,
			playing: !!clock.playing,
			position: Number(clock.position) || 0,
			duration: Number(clock.duration) || 0,
			place: $remote.place ?? "",
			pending: $remote.pending ?? null,
			refused: null,
			present: $remote.present ?? null,
			film,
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
		film: false,
		home: "gear",
		error: "",
	}
})
