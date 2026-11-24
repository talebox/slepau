/**
 * **The playlists tab's pure half** (`docs/rilti.md` §1, slice 4).
 *
 * The box folds the lists (`slepau/rilti/src/playlist.rs`): LWW by
 * `(counter, author, op_id)`, one winner per id, newest first. This file is
 * only what the screen needs on top of that answer — the ordering mirror, the
 * one change shape the door takes, the reorder/edit arithmetic, and the
 * resolution of a playlist's stored ids against the audio rows kurji still
 * lists.
 *
 * Dependency-free on purpose, like `@stores/queue` and `suggest.js`: `node --test`
 * holds the rules without a DOM, and the component owns the socket and the
 * shell's one element.
 */
import { album_by_track, time_said } from "./browse.js";
import { count_said, lists_said } from "./drill.js";

/** Ordering by `a` then `b`, as a number — locale-independent on purpose. */
const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

/**
 * Newest version first: `rev` descending, then the author and the id — the
 * box's own order (`Playlists::fold`). The door already answers this order;
 * re-sorting here keeps the tab from re-ordering itself if an answer ever
 * arrives differently, which is the same determinism the fold exists for.
 */
export const sort_lists = (lists) =>
	[...lists].sort(
		(a, b) =>
			(b.rev ?? 0) - (a.rev ?? 0) ||
			cmp(String(a.author ?? ""), String(b.author ?? "")) ||
			cmp(String(a.id ?? ""), String(b.id ?? "")),
	);

/** `GET /rilti/playlists`' answer → the tab's list; a torn answer is an empty tab. */
export const lists_of = (answer) =>
	sort_lists(Array.isArray(answer?.playlists) ? answer.playlists : []);

/** A new playlist's id: the owner's name and a token, so two members' lists
 *  never collide. The fact's author stays the session's (`docs/rilti.md` §1). */
export const id_of = (owner, token) => `${owner}/${token}`;

/**
 * **A playlist from an album**: the album's tracks, in the album's own order
 * (the shelf's filename order), under a new id. `owner`, `at` and `token` are
 * handed in so the rule stays pure and the test owns them.
 */
export const playlist_of = (album, { owner, at, token }) => ({
	id: id_of(owner, token),
	name: album.title || "Untitled",
	tracks: album.tracks.map((track) => track.id),
	at,
});

/** The door body for a change: the list as it stands, at the second the hand
 *  made it, with whatever this edit moves. */
export const change_of = (list, at, patch = {}) => ({
	id: list.id,
	name: list.name,
	tracks: [...list.tracks],
	at,
	...patch,
});

/**
 * **A named, empty list** — the box's own create (`playlist.rs::Change`: an
 * `id`, a `name`, `tracks: []` and an `at`; only a tombstone may leave the
 * name empty, `ends.rs::playlist`). The owner's first gap: *can't make my own
 * named empty playlist*. `null` for a blank name, because the box would refuse
 * it and a form is not a place to find that out.
 *
 * **`tracks` is what the press was about** (`docs/ui/rilti.md` §2.2 #16): the
 * picker's *New list…* names a list for a track or an album, and the sheet's
 * own sentence — *Name one and this track starts it* — is only true if the
 * create carries the subject's ids. Absent, it is the empty list §3.5 draws.
 *
 * The id, the owner and the token are handed in the way [`playlist_of`] takes
 * them, so the rule stays pure and the test owns the clock.
 */
export const new_list = (name, { owner, at, token, tracks = [] }) => {
	const said = String(name ?? "").trim();
	if (!said) return null;
	return { id: id_of(owner, token), name: said, tracks: [...tracks], at };
};

/**
 * **A list renamed** — the box's one change shape with another name, the same id
 * and the same tracks (`docs/ui/rilti.md` §4.4's *rename it*). `null` for a
 * blank name for [`new_list`]'s reason: a form does not discover the box's
 * refusal.
 */
export const renamed = (list, name, at) => {
	const said = String(name ?? "").trim();
	if (!said) return null;
	return change_of(list, at, { name: said });
};

/** **Who made the list** — the fold's `creator` (`playlist.rs::Listed`), the
 *  hand that wrote its first change; a fold from before that field says the
 *  winning change's hand instead, and a torn list says the blank's name
 *  (`browse.js::UNKNOWN` has no say here — a list is not an artist). */
export const who_of = (list) => String(list?.creator || list?.author || "Unknown");

/** **Is every one of these tracks on the list?** The picker's tick: a track's
 *  row says *on it* while this is true, and an album's row asks it of the
 *  whole album (part of an album is not the album). */
export const carries = (tracks, ids) => {
	const have = new Set(tracks);
	return ids.every((id) => have.has(id));
};

/** **The list with these tracks appended**, in the order they are handed in —
 *  a track already on it is not added twice (a list is a list, not a count). */
export const pushed = (tracks, ids) => {
	const have = new Set(tracks);
	const out = [...tracks];
	for (const id of ids) {
		if (have.has(id)) continue;
		have.add(id);
		out.push(id);
	}
	return out;
};

/** **The list without these tracks** — taking one off a list touches nothing
 *  else (a missing id removes nothing). */
export const pulled = (tracks, ids) => {
	const gone = new Set(ids);
	return tracks.filter((id) => !gone.has(id));
};

/** The tombstone: the same verb shape, `deleted: true` saying which way. */
export const deleted_of = (list, at) => ({
	id: list.id,
	name: "",
	tracks: [],
	at,
	deleted: true,
});

/** Move one track by one place; the ends hold. */
export const moved = (tracks, from, by) => {
	const to = from + by;
	if (from < 0 || from >= tracks.length || to < 0 || to >= tracks.length) {
		return [...tracks];
	}
	const out = [...tracks];
	const [track] = out.splice(from, 1);
	out.splice(to, 0, track);
	return out;
};

/** Drop the track at `at`; the rest keep their order. */
export const without = (tracks, at) => tracks.filter((_, i) => i !== at);

/** One audio row as the playlist screen names it — the same tags the shelf
 *  reads, and the filename when a tag is missing (`slepau/rilti/src/shelf.rs`).
 *  The length rides along because the picker's rows and a list's facts say how
 *  long a list runs (`docs/ui/rilti.md` §3.8, §5.1) and it is already in the
 *  row kurji handed us. */
const meta_of = (row) => {
	const probe = row?.meta?.probe ?? {};
	return {
		id: row.id,
		title: probe.title ?? row.name ?? row.id,
		artist: probe.artist ?? "",
		album: probe.album ?? "",
		duration: Number(probe.duration) > 0 ? Number(probe.duration) : null,
	};
};

/**
 * **The stored ids against the rows kurji still lists**: the playlist's order
 * with a title, artist and album for each; an id the library no longer names
 * is kept, marked `missing`, so the screen can say *no longer in the library*
 * rather than silently shortening a hand-made list.
 */
export const resolved = (playlist, rows) => {
	const by_id = new Map();
	for (const row of rows ?? []) by_id.set(row.id, meta_of(row));
	return (playlist?.tracks ?? []).map(
		(id) =>
			by_id.get(id) ?? {
				id,
				title: id,
				artist: "",
				album: "",
				duration: null,
				missing: true,
			},
	);
};

/** **How long a list runs**, in seconds — the lengths kurji measured for the ids
 *  the library still names. A gone id adds nothing: the list's length is what
 *  this phone could play, not a number invented for a record it cannot.
 *  `browse.js::time_said` is how the screen says it (`34 min`). */
export const run_of = (playlist, rows) =>
	resolved(playlist, rows).reduce((n, track) => n + (Number(track.duration) > 0 ? Number(track.duration) : 0), 0);

/** **A list's facts** — `alice · 9 tracks · 34 min` on the tab's row, under the
 *  page's name and in the picker's rows (`docs/ui/rilti.md` §4.4's *who made
 *  it, how long*, §5.1's *the list page's facts*): the fold's creator, the
 *  stored count and the length the library still measures, each dropped when it
 *  has nothing to say (`time_said` is `""` for a list nothing measured). */
export const facts_of = (list, rows) =>
	[who_of(list), count_said(list?.tracks?.length ?? 0), time_said(run_of(list, rows))]
		.filter(Boolean)
		.join(" · ");

/**
 * **The Playlists tab's lede — the family's own facts** (`docs/ui/rilti.md`
 *  §3.5): *The family's lists — 3 lists, 27 tracks, 1 h 48 min.* The lists, the
 *  records they hold and the length this phone can actually play (`run_of`
 *  skips an id the library no longer names), each in the one plural the screen
 *  already says; the length drops when nothing was measured. A sorting rule
 *  (`newest first`) was the tab's control label, not a fact about the family.
 */
export const family_said = (lists, rows) => {
	const all = lists ?? [];
	const tracks = all.reduce((n, list) => n + (list?.tracks?.length ?? 0), 0);
	const secs = all.reduce((n, list) => n + run_of(list, rows), 0);
	const time = time_said(secs);
	return `The family's lists — ${lists_said(all.length)}, ${count_said(tracks)}${time ? `, ${time}` : ""}.`;
};

/** **A list's sleeve** — the picture of the first record it still names, and
 *  `null` (the blank sleeve) when that record's album has none (`docs/ui/
 *  rilti.md` §3.5: *the first track's picture, or the DISC blank*). The album is
 *  the shelf's own answer to the id (`browse.js::album_by_track`), never a
 *  second fold. */
export const cover_of = (list, albums, rows) => {
	const first = resolved(list, rows).find((track) => !track.missing);
	return first ? (album_by_track(albums, first.id)?.cover ?? null) : null;
};

/** **The list as its page numbers it** — each stored id with the place it would
 *  play at (`at`, the stored order; `play`, its place in the queue a row press
 *  starts) and `null` for a record the library no longer names. A gone id is
 *  drawn and never played: [`album_of`] hands the player only the records this
 *  phone has, and the row press must land on the same list (`docs/ui/rilti.md`
 *  §3.6). */
export const rows_of = (list, rows) => {
	let play = 0;
	return resolved(list, rows).map((track, at) => {
		const row = { ...track, at, play: track.missing ? null : play };
		if (!track.missing) play += 1;
		return row;
	});
};

/** **A refusal as a reason, not a status line** (`docs/ui/rilti.md` §5.3): the
 *  door's errors arrive as `400 A playlist needs a name (…)`, and an HTTP
 *  status is not a sentence a person reads. The status goes, the reason stays,
 *  and the surface wraps it in its own words. */
export const reason_of = (said) =>
	String(said ?? "")
		.replace(/^\s*\d{3}\s+/, "")
		.replace(/\s*\.\s*$/, "");

/**
 * The playlist as slice 1's queue wants an album (`@stores/queue`): the tracks the
 * library still has, in the playlist's order. A gone id is drawn by the list
 * but never handed to the player — it has no bytes to ask kurji for.
 *
 * **Each record carries its own tags** (`artist`, `album`, `duration` — §3.9's
 * bar says the record's album and artist, never the list's): before this the
 * queue knew only `{id, title}`, so a playlist's bar read `Favorites · rubend`
 * — the list's name and its author — instead of `Burnout · The Pretty
 * Reckless`. The queue's shape is unchanged (`@stores/queue`'s header); only the
 * per-track fields grow.
 */
export const album_of = (playlist, rows) => ({
	key: `playlist:${playlist.id}`,
	artist: playlist.author ?? "",
	title: playlist.name,
	cover: null,
	tracks: resolved(playlist, rows)
		.filter((track) => !track.missing)
		.map(({ id, title, artist, album, duration }) => ({ id, title, artist, album, duration })),
});
