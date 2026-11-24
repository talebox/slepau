/**
 * **The library's search** (`docs/ui/rilti.md` §3.2b, §7 C13/C19) — one rule,
 * two callers: the artists' root filters its artists, albums and tracks in
 * place, and the library sheet (`Library.svelte`) filters the shelf to the
 * tracks a list can take. The matching is the household's own
 * (`@utils/match`'s `holds`: **the start of any word, case folded**, every word
 * of the query landing somewhere), so a query means on this screen what it
 * means in the shell's search. Accents are kept exact, as they are there — the
 * fold is a lowercase, never a normalization.
 *
 * **What it matches.** An artist by its name; an album by its title or its
 * `artist` tag; a track by its own title — or, in the library sheet, by its
 * album's title or artist too (`records_by_album`): a track is never a row
 * without the record it came from, so a person who types an album's name in
 * the *sheet* sees that album's records rather than an unexplained flat list.
 * **The root's *Tracks* group asks the narrow question** (§3.2b, audit row 4):
 * one word on an artist tag used to answer the artist card, their album cards
 * *and* every record of every album under *Tracks* — a whole record collection
 * where the person asked for the records that matched. The albums group has
 * already explained the album; the sheet is the one caller that needs the wide
 * match, because it is a track picker.
 *
 * **How it ranks.** *What you named comes before what merely contains it.*
 * Inside each group a hit on the row's primary name (an artist's name, an
 * album's title, a track's title) sorts above a hit only a second field
 * answered (an album found by its artist, a track found by its album or
 * artist); ties keep the library's own order — artists by tag (`browse.js`'s
 * fold), albums and tracks in the shelf's `(artist, album)` and filename
 * order. **A track's rows stay together under their album**: the album is the
 * unit a person recognises, and a list that scattered one album's records
 * around a record whose title happened to match would be a second fold.
 *
 * Pure and dependency-light on purpose (the household's rule, `browse.js`'s
 * too): `search.test.js` holds every cell without a DOM, and the two surfaces
 * own the field, the clear press and the drawing.
 */
import { holds } from "../../common/utils/match.js";
import { artists_of } from "./browse.js";

/** **Is there something to search for?** Spaces are not a query, and an empty
 *  one is not a search with no matches — it is the shelf, unchanged. */
export const is_query = (query) => String(query ?? "").trim().length > 0;

/** `5 matches`, `1 match` — the count line over the groups (§3.2b), the one
 *  plural, in the one place. */
export const matches_said = (n) => `${n} match${n === 1 ? "" : "es"}`;

/** **Every track the shelf holds, in its own order** — the album's place in
 *  the shelf, then the filename's. The artists' root's *Tracks* kind and the
 *  library sheet's unfiltered list are the same fold, so it is here once. */
export const shelf_tracks = (albums) =>
	(albums ?? []).flatMap((album) =>
		(album?.tracks ?? []).map((track) => ({ album, track })),
	);

/**
 * **A group's rows, ranked**: what the row's primary name answered first, then
 * the order the caller gave (`Array.prototype.sort` is stable, but the index is
 * kept so the rule is the code's and not the engine's).
 */
const ranked = (rows, primary) =>
	rows
		.map((row, i) => ({ row, i, rank: primary(row) ? 0 : 1 }))
		.sort((a, b) => a.rank - b.rank || a.i - b.i)
		.map((one) => one.row);

/**
 * **Does a row hold the query?** — [`holds`]' rule, lifted from one field to
 *  the fields a row is: a row holds the query when **its own texts, together,
 *  hold every word** (`mira ferry` finds *Night Ferry* by its artist and its
 *  title, which is what two words mean). The join is a space, so a word never
 *  begins inside another — the household's own cut.
 */
const holds_row = (texts, q) => holds((texts ?? []).filter(Boolean).join(" "), q);

/**
 * **One query, the whole library.** `{query, count, artists, albums, tracks}`:
 * an empty query is no hits (the caller keeps its shelf); otherwise every
 * row a field answered, ranked as the header says, and `count` is all of
 * them at once — the number the count line says.
 *
 * `tracks` is a flat list of `{album, track}` pairs; [`grouped_of`] is the same
 * rows folded into the album groups a sheet draws.
 *
 * **`records_by_album`** (`docs/ui/rilti.md` §3.2b, §3.8b, audit row 4): the
 * library sheet is a track picker, so a query on an album's title or artist
 * finds its records too; the artists' root leaves it off and the *Tracks* group
 * keeps only the records whose own title answered. The albums group is the
 * same either way — it answers by the album's own fields, and a record's own
 * title never drags an album card in.
 */
export const search_of = (albums, query, { records_by_album = false } = {}) => {
	const q = String(query ?? "");
	if (!is_query(q)) return { query: q, count: 0, artists: [], albums: [], tracks: [] };

	const artists = ranked(
		artists_of(albums).filter((entry) => holds_row([entry.name, entry.artist], q)),
		(entry) => holds(entry.name, q),
	);

	// **every album, in the order the group is drawn in** — a title answers
	// before a tag — and only the ones a field answered are themselves hits
	const ordered = ranked(albums ?? [], (album) => holds(album?.title, q));
	const found = ordered.filter((album) => holds_row([album?.title, album?.artist], q));

	// the records, each album's own kept together and in filename order, a title
	// hit ahead of a tag hit. **The narrow default is the root's** (audit row 4):
	// a record is a hit when its own title answered, not because its album did.
	const holds_track = (track, album) =>
		holds_row(records_by_album ? [track?.title, album?.title, album?.artist] : [track?.title], q);
	const tracks = [];
	for (const album of ordered) {
		const inside = (album?.tracks ?? [])
			.map((track, i) => ({ track, i }))
			.filter(({ track }) => holds_track(track, album))
			.sort(
				(a, b) =>
					(holds(a.track?.title, q) ? 0 : 1) - (holds(b.track?.title, q) ? 0 : 1) ||
					a.i - b.i,
			);
		for (const { track } of inside) tracks.push({ album, track });
	}

	return {
		query: q,
		count: artists.length + found.length + tracks.length,
		artists,
		albums: found,
		tracks,
	};
};

/** **The chosen ids in the shelf's own order** (`docs/ui/rilti.md` §3.8b): the
 *  library sheet appends what was ticked *in the library's order*, not in the
 *  order the ticks were pressed — a hand that pressed the third row before the
 *  first still writes a list that reads like the shelf. An id the shelf does
 *  not name keeps its place at the end rather than vanishing.
 */
export const shelf_order = (ids, albums) => {
	const rank = new Map(shelf_tracks(albums).map(({ track }, i) => [track.id, i]));
	return [...(ids ?? [])].sort((a, b) => (rank.get(a) ?? Infinity) - (rank.get(b) ?? Infinity));
};

/**
 * **The flat rows folded by their album**, in the order they were given — the
 * library sheet's group lines (§3.8b: the album's name over its records), one
 * fold for every list that draws one. Two rows of one album sit together
 * because [`search_of`] never separates them; a caller that hands its own
 * order is drawn in it.
 */
export const grouped_of = (tracks) => {
	const groups = [];
	for (const row of tracks ?? []) {
		const last = groups.at(-1);
		if (last && last.album === row.album) last.tracks.push(row.track);
		else groups.push({ album: row.album, tracks: [row.track] });
	}
	return groups;
};
