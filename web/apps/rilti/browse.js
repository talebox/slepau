/**
 * **The Artists tab's pure half** (`docs/rilti.md` §5): the library by artist,
 * an artist's albums, an album's tracks.
 *
 * The shelf (`POST /rilti/shelf`, `slepau/rilti/src/shelf.rs`) is the box's
 * answer to *what is an album*, and this is the screen's answer to *in what
 * order does a person walk it*: artists first, then one artist's albums, then
 * one album's tracks. Nothing here regroups the library — an artist is the
 * `artist` tag its albums already agree on, and a track's order is the
 * shelf's own (the filename's). The fold is the screen's, not a fact: two
 * devices holding the same shelf draw the same three levels, and no box is
 * told where anybody is looking.
 *
 * Dependency-free on purpose, like `@stores/queue`, `suggest.js` and
 * `playlists.js`: `node --test` holds the fold without a DOM, and the
 * component owns the socket, the queue and the drill.
 */

/** Ordering by `a` then `b`, as a number — locale-independent on purpose, the
 *  same comparison `playlists.js` uses: the order is the strings', never the
 *  reader's language. */
const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

/** What the screen calls the artist a row's tags did not name. It is a name,
 *  not a merge: `""` is its own bucket, and every album without an `artist`
 *  tag lands in it together (`shelf.rs` reads a missing artist as an empty
 *  one, and two tagless albums stay two by their titles). */
export const UNKNOWN = "Unknown artist";

/** The word a level wears for an artist tag — the tag itself, or the honest
 *  blank's name. */
export const artist_name = (artist) => artist || UNKNOWN;

/** Albums in album-title order. The shelf already answers its `(artist,
 *  album)` order (`shelf.rs`'s `BTreeMap`), so this is a mirror of a rule and
 *  not a second one: a level drawn from a torn answer still reads. */
const by_title = (a, b) => cmp(a?.title ?? "", b?.title ?? "");

/**
 * **The library by artist**: one entry per `artist` tag, in artist order,
 * each carrying its albums in album-title order, the cover of the first of
 * them that has a picture, and the two counts the level says.
 *
 * A cover is one of the artist's own albums' — the first by title that kurji
 * drew one for — so an artist's sleeve is a real sleeve and never a picture
 * this file invented.
 */
export const artists_of = (albums) => {
	const found = new Map();
	for (const album of albums ?? []) {
		if (!album) continue;
		const key = album.artist ?? "";
		if (!found.has(key)) found.set(key, []);
		found.get(key).push(album);
	}
	return [...found.entries()]
		.sort(([a], [b]) => cmp(a, b))
		.map(([artist, list]) => {
			const ordered = [...list].sort(by_title);
			const cover = ordered.find((album) => album.cover)?.cover;
			return {
				artist,
				name: artist_name(artist),
				albums: ordered,
				cover: cover ?? null,
				tracks: ordered.reduce((n, album) => n + (album.tracks?.length ?? 0), 0),
				/* **how long the artist runs** — the sum of the lengths kurji measured
				   for its albums (`docs/ui/rilti.md` §3.3's `5 h 12 min`), so the
				   artist's header is one fact line and not a second fold */
				seconds: ordered.reduce((n, album) => n + length_of(album), 0),
			};
		});
};

/** **One artist's entry**, or `undefined` when the shelf no longer has one —
 *  the drill hands back the tag it tapped and this says what that artist is
 *  *now*, so a library that changed under the screen falls back rather than
 *  drawing a stale row.
 *
 *  The tag is the tag: `""` is the blank bucket, which is a real artist row
 *  (`UNKNOWN`), while `null`/`undefined` is *no artist tapped at all* and
 *  answers nothing. */
export const artist_of = (albums, artist) =>
	artist === null || artist === undefined
		? undefined
		: artists_of(albums).find((entry) => entry.artist === artist);

/** **One album, by the key the shelf gave it** — `undefined` for a key the
 *  library no longer names, the same fallback as [`artist_of`]. */
export const album_of = (albums, key) => (albums ?? []).find((album) => album.key === key);

/** **The album a record id belongs to** — the shelf's own answer to *where is
 *  this track from*: a list's sleeve (`docs/ui/rilti.md` §3.5) and a list row's
 *  *Go to the album* (§3.6) both hold a stored id and need the album that names
 *  it, and the shelf already carries every track's id under its album
 *  (`shelf.rs::Track::id`). `undefined` for an id no album names — a record the
 *  library no longer has. */
export const album_by_track = (albums, id) =>
	(albums ?? []).find((album) => (album?.tracks ?? []).some((track) => track?.id === id));

/**
 * **An album's tracks as the screen numbers them**: from 1, in the shelf's own
 * order (the filename's), each with the length kurji measured — `null` when
 * the probe carried none, because a track with no measured length says
 * nothing rather than `0:00`.
 */
export const tracks_of = (album) =>
	(album?.tracks ?? []).map((track, i) => ({
		no: i + 1,
		id: track.id,
		title: track.title,
		duration: track.duration ?? null,
	}));

/**
 * **A record's place in its own album** — the index the queue starts at when a
 * flat row (`Drill.svelte`'s *Tracks* list, and a search's track results) is
 * pressed. `begin_at(album, index)` is the album page's road (`Tracks.svelte`
 * uses the same, off its own `no`), and this is where a `(album, track)` pair
 * becomes that place: the record is the id the album names, so the index
 * survives a copy the two folds made. A record the album no longer names is
 * `0` — the album begins — never `-1` into the queue's clamp.
 */
export const at_of = (album, track) =>
	Math.max(
		0,
		(album?.tracks ?? []).findIndex((one) => String(one?.id ?? "") === String(track?.id ?? "")),
	);

/** `2 albums`, `1 album` — the one plural the artists level says. */
export const albums_said = (n) => `${n} album${n === 1 ? "" : "s"}`;

/** `2 artists` — the *Artists* lens's own count, appended to its name for a
 *  screen reader (`docs/ui/rilti.md` §3.0: *Artists, 2 artists*); the visible
 *  number is the same fact drawn under the word. */
export const artists_said = (n) => `${n} artist${n === 1 ? "" : "s"}`;

/**
 * **How long an album runs**, summed from the lengths kurji measured — `0`
 * when the shelf carried none, which is an honest unknown and never a `0:00`.
 * A track whose probe has no length adds nothing rather than lying about it.
 */
export const length_of = (album) =>
	(album?.tracks ?? []).reduce(
		(n, track) => n + (Number(track?.duration) > 0 ? Number(track.duration) : 0),
		0,
	);

/**
 * **A length of time, said the way a sleeve says it** — `34 min`, `1 h 12`,
 *  `<1 min` — and `""` for nothing measured: the card prints no clock at all
 *  rather than `0 min`.
 *
 * Minutes, never seconds: a track's clock is `@utils/media::duration_pretty`'s
 * (`4:21`), and an album's length is a count of records, not a place in one.
 * **Under a minute is a number, not a zero** (audit row 10): the seeded lane's
 * own two-second tracks read `0 min` on the rail and the album header, which is
 * a wrong fact where the honest one is `<1 min`.
 */
export const time_said = (secs) => {
	if (!(secs > 0)) return "";
	const mins = Math.round(secs / 60);
	if (mins < 1) return "<1 min";
	if (mins < 60) return `${mins} min`;
	return `${Math.floor(mins / 60)} h ${String(mins % 60).padStart(2, "0")}`;
};

/**
 * **An album's own running time** — [`time_said`] over the lengths kurji
 * measured for its records; `""` for an album nothing measured.
 */
export const length_said = (album) => time_said(length_of(album));
