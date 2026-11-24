/**
 * **The family's playlists, as one store** — the fold the box answers
 * (`GET /rilti/playlists`) and the one change shape that writes it back
 * (`POST /rilti/playlist`). One owner, because two surfaces read these lists
 * (the tab's rows, and the page's *make a playlist* press on an album card) and
 * a reorder is never presented as saved before the box has said so
 * (`docs/rilti.md` §1, slice 4).
 *
 * The rules are `playlists.js`'s (the ordering mirror, the change shape, the
 * reorder arithmetic); this file is only the door and the store. `refresh` is
 * handed in by the page: a saved list changes what's next, and the ranker is
 * asked again — the playlist door knows nothing else about the Play tab.
 */
import { writable } from "svelte/store";
import { user_claims } from "@stores/user";
import { fetchJson } from "@utils/network";
// **a saved list is not the list a screen resolved** (`docs/vidni.md` §7.2):
// the room's cache is `@stores/lists`, and this page just moved the owner's copy,
// so the next cast to a list asks again instead of drawing the old items.
import { forget_lists } from "../../common/stores/lists.js";
import {
	change_of,
	deleted_of,
	lists_of,
	moved,
	new_list,
	playlist_of,
	pulled,
	pushed,
	reason_of,
	renamed,
	without,
} from "./playlists.js";
import { now_s } from "./suggest.js";

/** The house's errors are strings a view renders; a refusal that is not one is
 *  still a sentence, and never an object on screen. */
const why = (e) => (typeof e === "string" ? e : (e?.message ?? ""));

/**
 * **One page's lists**: `{subscribe}` of `{lists, said}`, and the acts that
 * change them. A page makes one per mount — `lists` starts empty, exactly as
 * the tab did — so a crossing back does not draw a stale family's lists.
 */
export function make_lists({ refresh = () => {} } = {}) {
	const state = writable({ lists: [], said: "", write: false });
	const put = (lists, said = "") => state.set({ lists, said: reason_of(said), write: false });
	/** **The write a refusal is about** (`docs/ui/rilti.md` §5.3): the tab's
	 *  *Try again* must retry the press that was refused, not re-read the fold and
	 *  call that a retry. Only the newest refused write is kept — one surface
	 *  shows the refusal, and its retry is that press. */
	let refused_write = null;

	/**
	 * **The fold, read again** (`GET /rilti/playlists`): one winner per list,
	 * newest first. The tab draws this order and never guesses one locally.
	 */
	async function load() {
		try {
			const answer = await fetchJson("/rilti/playlists", {
				method: "GET",
				quiet: true,
			}).then((r) => r.json());
			put(lists_of(answer));
		} catch (e) {
			put([], why(e) || "The playlists didn't answer.");
		}
	}

	/** One playlist change, then the fold again: the box is the truth, and a
	 *  local reorder is never presented as saved before it is. */
	async function save(body) {
		try {
			await fetchJson("/rilti/playlist", { body });
			refused_write = null;
			// **the write is the page's own event** (`docs/vidni.md` §7.2): every
			// playlist's resolved answer in the room is now a copy of the fold before
			// this press, so they are dropped — a screen already on a list re-reads it
			// on its next cast
			forget_lists("playlist");
			await load();
			refresh();
			return true;
		} catch (e) {
			// a refusal says why, and the lists it could not change stay as drawn
			refused_write = body;
			state.update((s) => ({
				lists: s.lists,
				said: reason_of(why(e) || "The playlist didn't save."),
				write: true,
			}));
			return false;
		}
	}

	/** **A fresh id's token**: the browser's uuid when it has one, the second and
	 *  a random tail otherwise — the same rule `keep` mints its ids by, so two
	 *  members' lists never collide. */
	const token_of = (at) =>
		globalThis.crypto?.randomUUID?.() ?? `${at}-${Math.random().toString(36).slice(2)}`;

	/** Make a playlist from an album: its tracks, in the album's own order. */
	function keep(album) {
		const at = now_s();
		save(playlist_of(album, { owner: user_claims.user || "member", at, token: token_of(at) }));
	}

	/**
	 * **A named list — empty, or holding what the press was about** — the owner's
	 *  first named gap (*can't … make my own named empty playlist*), and the box
	 *  has always taken it (`playlists.js::new_list`): a create is `{id, name,
	 *  tracks, at}`, and an empty `tracks` with a name is a valid list
	 *  (`slepau/rilti/src/ends.rs::playlist` refuses only a blank name). One
	 *  `Change`, then the fold again. **The picker's *New list…* hands in the
	 *  subject's ids** (`docs/ui/rilti.md` §2.2 #16): the sheet says *Name one and
	 *  this track starts it*, so the list starts with it, and the tick is the
	 *  fold's (`carries`) rather than a guess.
	 *
	 * `false` for a blank name: the surface keeps its field open instead of
	 *  writing a list the box would answer with a refusal.
	 *
	 * **A create answers the list it made** (`docs/ui/rilti.md` §2.2 #17): the
	 *  page opens the thing the press made, so the body it wrote is handed back —
	 *  a boolean would leave the caller to find it again.
	 */
	async function create(name, ids = []) {
		const at = now_s();
		const body = new_list(name, {
			owner: user_claims.user || "member",
			at,
			token: token_of(at),
			tracks: pushed([], ids),
		});
		if (!body) return false;
		const saved = await save(body);
		return saved ? body : false;
	}

	/**
	 * **Put tracks on a list** — the owner's second named gap (*can't add a track
	 *  to a playlist*). One `Change` carrying the whole `tracks` array with the
	 *  chosen ids appended, in the order they were handed in: the box's one shape
	 *  (`playlist.rs`), no new door, and nothing is presented as saved before the
	 *  fold answers (`save` reloads it).
	 */
	const add = (list, ids) =>
		save(change_of(list, now_s(), { tracks: pushed(list.tracks, ids) }));

	/** …and **take them off** again: the picker's filled tick is a toggle
	 *  (`docs/ui/rilti.md` §3.8), so the same press means the other way when the
	 *  list already carries the tracks. */
	const take = (list, ids) =>
		save(change_of(list, now_s(), { tracks: pulled(list.tracks, ids) }));

	/** Move one track up or down: a new whole list at a new version. */
	const move = (list, at, by) =>
		save(change_of(list, now_s(), { tracks: moved(list.tracks, at, by) }));

	/** Take one track off the list. */
	const drop = (list, at) => save(change_of(list, now_s(), { tracks: without(list.tracks, at) }));

	/** Delete the whole list: a tombstone fact, never an absence. */
	const forget = (list) => save(deleted_of(list, now_s()));

	/** **Rename the list** (`docs/ui/rilti.md` §4.4): the same id and tracks,
	 *  another name — one `Change`, and a blank name is `renamed`'s `null`, not a
	 *  write the box would refuse. */
	function rename(list, name) {
		const body = renamed(list, name, now_s());
		if (!body) return Promise.resolve(false);
		return save(body);
	}

	/** **Try again** (`docs/ui/rilti.md` §5.3): a refused write re-posts the
	 *  body it refused — the same press, not a re-read of the fold; with no write
	 *  refused, it is the read that failed and the read is what it asks again. */
	const retry = () => (refused_write ? save(refused_write) : load());

	return {
		subscribe: state.subscribe,
		load,
		save,
		keep,
		create,
		add,
		take,
		move,
		drop,
		forget,
		rename,
		retry,
	};
}
