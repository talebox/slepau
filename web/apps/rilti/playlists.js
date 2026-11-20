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
 *  reads, and the filename when a tag is missing (`slepau/rilti/src/shelf.rs`). */
const meta_of = (row) => {
	const probe = row?.meta?.probe ?? {};
	return {
		id: row.id,
		title: probe.title ?? row.name ?? row.id,
		artist: probe.artist ?? "",
		album: probe.album ?? "",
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
				missing: true,
			},
	);
};

/**
 * The playlist as slice 1's queue wants an album (`@stores/queue`): the tracks the
 * library still has, in the playlist's order. A gone id is drawn by the list
 * but never handed to the player — it has no bytes to ask kurji for.
 */
export const album_of = (playlist, rows) => ({
	key: `playlist:${playlist.id}`,
	artist: playlist.author ?? "",
	title: playlist.name,
	cover: null,
	tracks: resolved(playlist, rows)
		.filter((track) => !track.missing)
		.map(({ id, title }) => ({ id, title })),
});
