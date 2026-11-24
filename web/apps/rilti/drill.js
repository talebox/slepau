/**
 * **Where the three screens are standing, and what they say about it** — the
 * tab, the drill's two words (the artist tag tapped, the album key opened
 * below it), the level those fold to, and the line each level wears. Pure:
 * `drill.test.js` holds every cell, and the page keeps only the three words and
 * the presses that move them, so the markup is layout and nothing else.
 *
 * **None of this is a fact.** Where a person is looking is the island's own —
 * no box is told, and two phones cannot disagree about it because nobody is
 * asked. `browse.js` says what the shelf *is*; this says where a hand walks it.
 */
import { albums_said, artist_name, length_said, time_said } from "./browse.js";

/** `3 tracks`, `1 track` — the screen's one plural, wherever a track count is
 *  said (an album's card, its opened list's lede, a playlist's head). */
export const count_said = (n) => `${n} track${n === 1 ? "" : "s"}`;

/**
 * **An artist's own facts** — `8 albums · 44 tracks · 5 h 12 min`
 *  (`docs/ui/rilti.md` §3.3's artist header, §5.1's *the artist page's facts*),
 *  each dropped when it has nothing to say (`time_said` is `""` for a shelf
 *  nothing measured). The counts and the length are `browse.js::artists_of`'s
 *  fold of the artist's own albums, so the header is one line about what the
 *  page under it holds.
 */
export const artist_facts = (entry) =>
	[albums_said(entry?.albums?.length ?? 0), count_said(entry?.tracks ?? 0), time_said(entry?.seconds)]
		.filter(Boolean)
		.join(" · ");

/** `3 lists`, `1 list` — the places row's count on *Playlists* (`docs/ui/
 *  rilti.md` §3.0: the count is the number of lists the fold holds). */
export const lists_said = (n) => `${n} list${n === 1 ? "" : "s"}`;

/**
 * **An album's identity line** — `Lady Gaga · 9 tracks · 34 min` on every rail
 *  row and under an album's heading (`docs/ui/rilti.md` §3's scale, §7 C1).
 *  The smallest honest answer to *which of these is it* (F2): the artist first,
 *  then the two facts the shelf measured, each dropped when it has nothing to
 *  say (`length_said` is `""` for an album nothing measured).
 */
export const identity_said = (album) =>
	[artist_name(album?.artist), count_said(album?.tracks?.length ?? 0), length_said(album)]
		.filter(Boolean)
		.join(" · ");

/** **At rest**: the Play tab, at its first level. Play first — §5's first
 *  screen — and a fresh object, because a page's own place is never shared. */
export const at_rest = () => ({ tab: "play", artist: null, album_key: null });

/** **A tap on the tab is a tap on its first level** — the tab is the screen's,
 *  so asking for it again asks for the artists. */
export const to_tab = (place, tab) => ({ tab, artist: null, album_key: null });

/** **One level up**: an album back to its artist's albums, an artist back to
 *  the root. */
export const up_of = (place, level) =>
	level === "tracks" ? { ...place, album_key: null } : { ...place, artist: null };

/** A tap on an artist opens their albums; a tap on an album opens its tracks.
 *  Neither plays anything — the ▶ on the sleeve and a row's own tap do that, so
 *  browsing never starts a sound by surprise. */
export const into_artist = (place, entry) => ({ ...place, artist: entry.artist, album_key: null });
export const into_album = (place, album) => ({ ...place, album_key: album.key });

/** **Which of the drill's three levels is open** — an album, else an artist,
 *  else the root. A tag or a key the reloaded shelf no longer names falls back
 *  a level rather than drawing a stale row. */
export const level_of = (opened, band) => (opened ? "tracks" : band ? "albums" : "artists");

/** …and the word the back chip wears: the level it goes back to. */
export const up_word_of = (level, band, opened) =>
	level === "tracks" ? (band?.name ?? artist_name(opened?.artist)) : "Artists";

/** The heading: which of the three screens, or which level of the drill. */
export const title_of = (tab, level, opened, band) =>
	tab === "play"
		? "Play"
		: tab === "playlists"
			? "Playlists"
			: level === "tracks"
				? opened.title
				: level === "albums"
					? band.name
					: "Artists";

/**
 * **One quiet line a tab, never the spec.** The longer truth lives where a
 * person goes looking for it — a `title` on the thing it is about (the shelf,
 * the lists, the tracks) — because the sentence above the albums used to read
 * like a manual: *grouped by the tags kurji read…*. A drilled level says only
 * what it is standing in: whose albums, which album's tracks and how many.
 *
 * **The artist level wears its facts** (`docs/ui/rilti.md` §3.3, §5.1): the
 * sleeve and the name are the header, and this is the one line under them —
 * `8 albums · 44 tracks · 5 h 12 min` — not a sentence about how to press a
 * card. (The card's ▶ and sleeve say that themselves, §3.3's drawing.)
 *
 * **Play's line is the one that depends on the member.** With a thin history —
 * nothing played, or so little that the shelf's shape is still most of the
 * answer (`slepau/rilti/src/suggest.rs::COLD_PLAYS`) — the ranker cannot sound
 * like a memory, and a rail of offers that said *next, from what you've been
 * listening to* over two plays would be the lie the cold-start state exists to
 * refuse.
 */
export const blurb_of = (tab, level, opened, band, cold = false) =>
	tab === "play"
		? cold
			? "Hardly anything played yet — so these come from the shape of your library."
			: "Next, from what you've been listening to."
		: tab === "playlists"
			? "The family's lists, newest first."
			: level === "tracks"
				? identity_said(opened)
				: level === "albums"
					? artist_facts(band)
					: "The library by artist — a tap lists their albums.";

/** The tooltip on the artists' root. */
export const SHELF_NOTE = "An artist is the artist tag kurji read; a tap lists that artist's albums.";
/** …on an artist's albums. */
export const ALBUM_NOTE =
	"An album is the artist and album tag kurji read — a tap opens its tracks, ▶ plays it through.";
/** …on an album's track list: the shelf orders by filename because kurji reads
 *  no track number (`slepau/rilti/src/shelf.rs`), and a row's tap starts the
 *  album *there*. */
export const TRACKS_NOTE =
	"The shelf's order is the filename's — kurji reads no track number. A tap starts the album at that track.";
/** …and on the family's lists. */
export const LISTS_NOTE =
	"A tap on the name plays the list; the sleeve opens it — its records, and the menu that renames or deletes it.";
/** …and on one list's own page: the records are the list's, and a row's tap
 *  starts the list at that record. */
export const LIST_NOTE =
	"A tap starts the list at that record; the row's ⋯ moves it, takes it off, or opens its album.";
