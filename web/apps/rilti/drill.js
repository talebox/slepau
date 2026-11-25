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
import { albums_said, artist_name, artists_said, length_said, time_said } from "./browse.js";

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
export const at_rest = () => ({ tab: "play", artist: null, album_key: null, kind: "artists" });

/** **A tap on the tab is a tap on its first level** — the tab is the screen's,
 *  so asking for it again asks for the artists, whatever kind of the root it
 *  was showing (`docs/ui/rilti.md` §3.2: the kind switch is not a second tab
 *  strip, so the lens resets it). */
export const to_tab = (place, tab) => ({ tab, artist: null, album_key: null, kind: "artists" });

/** **One level up**: an album back to its artist's albums, an artist back to
 *  the root. */
export const up_of = (place, level) =>
	level === "tracks" ? { ...place, album_key: null } : { ...place, artist: null };

/** A tap on an artist opens their albums; a tap on an album opens its tracks.
 *  Neither plays anything — the ▶ on the sleeve and a row's own tap do that, so
 *  browsing never starts a sound by surprise. */
export const into_artist = (place, entry) => ({ ...place, artist: entry.artist, album_key: null });
export const into_album = (place, album) => ({ ...place, album_key: album.key });

/**
 * **An album opens, and the drill knows whose it is** (`docs/ui/rilti.md` §2.2
 *  #8/#10, §9's as-built): every road into an album — the artist's card, the
 *  root's flat *Albums* list, a search's album card, the rail's *Go to the
 *  album* — leaves `artist` set to the album's own tag, so the back chip's
 *  word and the level it goes to are one place. The flat roads used to leave
 *  it `null`, and the chip named the album's artist while the press landed on
 *  the root.
 */
export const open_album = (place, album) =>
	into_album({ ...place, artist: album?.artist ?? "" }, album);

/** **Which of the drill's three levels is open** — an album, else an artist,
 *  else the root. A tag or a key the reloaded shelf no longer names falls back
 *  a level rather than drawing a stale row. */
export const level_of = (opened, band) => (opened ? "tracks" : band ? "albums" : "artists");

/**
 * **The artists' root's three kinds** (`docs/ui/rilti.md` §3.2, §7 C13): the
 * switch is three counted words, not a second tab strip. Each is a level of its
 * own for anything that reads `data-level` — `artists`, `all-albums`,
 * `all-tracks` — and **never** `albums`/`tracks`, which are the drill's two
 * levels (§9): a lane that cannot tell the library's flat list from one
 * artist's shelf would be reading two screens as one.
 */
export const KINDS = [
	{ kind: "artists", word: "Artists", level: "artists", said: artists_said },
	{ kind: "albums", word: "Albums", level: "all-albums", said: albums_said },
	{ kind: "tracks", word: "Tracks", level: "all-tracks", said: count_said },
];

/** The kind a place is standing in — a word nobody named is the artists, so a
 *  reloaded page never draws an empty root it cannot name. */
export const kind_of = (place) =>
	KINDS.some((one) => one.kind === place?.kind) ? place.kind : "artists";

/** A press on the kind switch: the root in that kind, its drill words cleared
 *  (the switch is the root's, and the root is one level). */
export const into_kind = (place, kind) => ({ ...place, kind: kind_of({ kind }) });

/** The word a kind wears as the page's h1 (§3.2: *its h1 is the kind*). */
export const kind_word = (kind) => KINDS.find((one) => one.kind === kind_of({ kind })).word;

/** **The level the page says it is on** — the drill's own, and the root's kind
 *  spelled as `all-albums` / `all-tracks` (`docs/ui/rilti.md` §3.2, §9). A
 *  tab that is not the artists' is its own word and has no kinds. */
export const screen_level = (tab, level, kind) => {
	const at = kind_of({ kind });
	return tab !== "artists" || level !== "artists"
		? level
		: at === "albums"
			? "all-albums"
			: at === "tracks"
				? "all-tracks"
				: "artists";
};

/** …and the word the back chip wears: the level it goes back to. A list's
 *  page's is the Playlists tab (§3.6), whatever the shelf says the drill is
 *  standing on. */
export const up_word_of = (level, band, opened, list = false) =>
	list
		? "Playlists"
		: level === "tracks"
			? (band?.name ?? artist_name(opened?.artist))
			: "Artists";

/* ── the place, as a browser's entry remembers it ─────────────────────────
 *
 * **Back is the drill's now** (the owner, 2026-12-03: *Browser Back doesn't go
 * up a level at all*). `docs/ui/rilti.md` §2.3 said a level was not an address
 * and that Back left Rilti; the owner asked for Back to walk the levels, and
 * the honest half of that is an **entry**, not a URL — the four words the page
 * keeps in `place`, plus the two it keeps beside it (the open list and the
 * search), written into `history.state` under this page's own key so the
 * shell's launcher (`overlay`) and another island's entries are never mistaken
 * for ours.
 *
 * Pure: the page's `go` asks `snapshot_of` / `move_of` what a press does and
 * `up_standing` where a chip goes; `drill.test.js` holds every cell.
 */

/** **The key our entries wear** — `history.state.rilti`. The shell's overlay
 *  flag lives beside it in the same object (`apps/talebox/Shell.svelte`), and
 *  a pop that does not wear this key is not ours (`mine_of`): the launcher
 *  closing must not move the place, and our Back must not close the launcher. */
export const PLACE_KEY = "rilti";

/** The screen's three tabs. A word nobody named is Play — a torn or older
 *  entry still lands on a screen the page can draw. */
export const TABS = ["play", "artists", "playlists"];
export const tab_of = (place) => (TABS.includes(place?.tab) ? place.tab : "play");

/** **The artists' root**, the one place the search field lives (§3.2b). The
 *  blank artist tag (`""`) is a level of its own (`browse.js::artist_of` names
 *  its bucket), so only `null`/`undefined` is the root. */
const at_shelf_root = (place) =>
	tab_of(place) === "artists" && place?.artist == null && place?.album_key == null;

/** A state is JSON a page can write; a field that is not a string is not one of
 *  the page's own words. */
const word_or_null = (value) => (typeof value === "string" ? value : null);

/**
 * **A place, written down** — the six words a press can change:
 *
 * - `tab` — Play, Artists, Playlists;
 * - `artist` — the artist tag tapped, `""` for the blank bucket, `null` at the
 *   root;
 * - `album_key` — the album opened below it, else `null`;
 * - `kind` — the artists' root's kind (`artists` / `albums` / `tracks`);
 * - `list` — the family list whose page is open (the Playlists tab's one level
 *   down), else `null`;
 * - `query` — the artists' root's search words, else `""`.
 *
 * A word the tab it belongs to cannot use is dropped rather than carried
 * (`artist`/`album_key` off the artists' tab, `list` off the Playlists tab, a
 * query below the root): a Back must not land on a half-place. **`at` is not
 * here** — where the hand was in an entry is the entry's, not the place's
 * (`stamp_of`): two snapshots of one place are the same place whatever the
 * scroll.
 */
export const snapshot_of = (place, list = null, query = "") => {
	const tab = tab_of(place);
	const drilled = tab === "artists";
	return {
		tab,
		artist: drilled ? word_or_null(place?.artist) : null,
		album_key: drilled ? word_or_null(place?.album_key) : null,
		kind: drilled ? kind_of(place) : "artists",
		list: tab === "playlists" ? word_or_null(list) : null,
		query: at_shelf_root(place) ? (word_or_null(query) ?? "") : "",
	};
};

/** **…and read back out**, as the three words the page stands on: the drill's
 *  place, the open list and the search. The same drops as `snapshot_of`, so a
 *  state written by an older build still lands whole. */
export const standing_of = (snapshot) => {
	const tab = tab_of(snapshot);
	const drilled = tab === "artists";
	const place = {
		tab,
		artist: drilled ? word_or_null(snapshot?.artist) : null,
		album_key: drilled ? word_or_null(snapshot?.album_key) : null,
		kind: drilled ? kind_of(snapshot) : "artists",
	};
	return {
		place,
		list: tab === "playlists" ? word_or_null(snapshot?.list) : null,
		query: at_shelf_root(place) ? (word_or_null(snapshot?.query) ?? "") : "",
	};
};

/** The six words a place is, in one order. */
const PLACE_WORDS = ["tab", "artist", "album_key", "kind", "list", "query"];

/** **Are these two the same place?** — the entry's `at` is beside the words,
 *  not one of them. */
export const same_snapshot = (a, b) =>
	PLACE_WORDS.every((word) => (a?.[word] ?? null) === (b?.[word] ?? null));

/** The six words, normalised — a state written by an older build lands whole
 *  (`standing_of`), and a press can never move a half-place. */
const words_of = (snapshot) => {
	const standing = standing_of(snapshot);
	return snapshot_of(standing.place, standing.list, standing.query);
};

/** **Is the after place exactly one concrete level below the before?** — the
 *  drills, and only the drills: an **artist in** (the artists' root → their
 *  albums), an **album in** (→ its tracks, from every road: the artist's card,
 *  the root's flat lists, a search result, the rail's and a list's *Go to the
 *  album*), and a **family list's page** (the Playlists tab → its list). A
 *  re-press of the album already open is not a level below (it is the same
 *  place, `none`), and neither is a lateral move. */
const drills = (before, after) => {
	const artists = after.tab === "artists";
	const same = before.tab === after.tab;
	const artist_in =
		same &&
		artists &&
		before.artist === null &&
		after.artist !== null &&
		before.album_key === null &&
		after.album_key === null &&
		before.kind === after.kind;
	const album_in =
		artists &&
		after.artist !== null &&
		after.album_key !== null &&
		before.album_key === null &&
		(before.tab !== "artists" || before.artist === null || before.artist === after.artist);
	const list_in =
		after.tab === "playlists" &&
		after.list !== null &&
		before.list === null &&
		(before.tab === "play" || before.tab === "playlists");
	return artist_in || album_in || list_in;
};

/** **The place one level up**, as a snapshot — the parent a chip press targets
 *  (`up_standing`), and `null` at a root. A duplicate of the transition, kept
 *  here because `move_of` must recognise the chip's press without being told
 *  who pressed it. */
const parent_of = (snapshot) => {
	if (snapshot.tab === "playlists" && snapshot.list !== null)
		return { ...snapshot, list: null };
	if (snapshot.tab === "artists" && snapshot.album_key !== null)
		return { ...snapshot, album_key: null };
	if (snapshot.tab === "artists" && snapshot.artist !== null)
		return { ...snapshot, artist: null };
	return null;
};

/**
 * **What a press does** — the one question history asks, answered with four
 *  words (the owner, 2026-12-05: *make that back button go up a level, so that
 *  things like changes in the top level aren't tracked / just replaced like
 *  play/artist/playlists*):
 *
 * - `none` — the same place (the entry's `at` is not part of it); nothing is
 *   stacked or rewritten.
 * - `push` — the press **drills**: a new entry, because Back should walk back
 *   out of it. Exactly `drills`: an artist in, an album in, a list's page.
 * - `pop` — the press goes one level **up** (`parent_of`) and this page has an
 *   entry of its own behind it (`pushes > 0`): the chip's road. The page asks
 *   the browser to go back (`history.back()`), and `on_pop` adopts the entry it
 *   lands on — the stack is walked, never grown.
 * - `replace` — every other move: a tab press (from a root or from deep — the
 *   new tab's root takes this entry's place), the artists' kind switch, a jump
 *   to another branch (a list's page → an album, an album → the Playlists
 *   tab), a deletion that drops the open list out from under its page, and the
 *   chip at a place with nothing behind it (`pushes === 0`, an island mounted
 *   deep).
 *
 * **`pushes` is the page's, not the entry's**: a reload cannot know how many
 * entries of ours are behind it, so it mounts at `0` and the chip's first press
 * replaces instead of popping. That is the rule still being right: the worst a
 * wrong count can do is make one chip press rewrite this entry (Back then
 * leaves Rilti) or ask the browser to go back one entry too far — never grow
 * the stack, never corrupt a place, and never touch the snapshot, the scroll or
 * the guards.
 */
export const move_of = (before, after, { pushes = 0 } = {}) => {
	const from = words_of(before);
	const to = words_of(after);
	if (same_snapshot(from, to)) return "none";
	if (drills(from, to)) return "push";
	const up = parent_of(from);
	if (pushes > 0 && up && same_snapshot(to, up)) return "pop";
	return "replace";
};

/** **Is this entry one of ours?** — its snapshot, or `null`. `null` is a
 *  foreign pop: the launcher's own entry, the search's, another island's, or no
 *  state at all (`history.state` is `null` on the first entry of a tab). */
export const mine_of = (state) =>
	state && typeof state === "object" && state[PLACE_KEY] && typeof state[PLACE_KEY] === "object"
		? state[PLACE_KEY]
		: null;

/** **One entry's state** — everything it already carried (the shell's `overlay`
 *  rides in the same object) and, under our key, the place and the offset the
 *  hand had in it. Pure: a `null` state is an entry with nothing on it. */
export const stamp_of = (state, snapshot, at = 0) => ({
	...(state && typeof state === "object" ? state : {}),
	[PLACE_KEY]: { ...snapshot, at: Number.isFinite(at) && at > 0 ? at : 0 },
});

/** **Where the hand was in that entry** — `0` for a place never scrolled, or for
 *  a state from before the offsets existed. The clamp to the height the level
 *  really drew is the DOM's (`Index.svelte`'s restore). */
export const offset_of = (snapshot) => {
	const at = snapshot?.at;
	return Number.isFinite(at) && at > 0 ? at : 0;
};

/**
 * **What one press up changes** — the back chip's own transition, and `null`
 *  where there is no level above (a root). A list's page goes back to its tab
 *  (§3.6: its records are the page's, the tab is the level above); an album
 *  goes up to its artist's albums and an artist to the root (`up_of`).
 */
export const up_standing = (place, level, list = null) => {
	if (list) return { place: { ...place, tab: "playlists" }, list: null };
	if (level === "artists") return null;
	return { place: up_of(place, level), list: null };
};

/** **Is there a level above this one?** — the chip's one question
 *  (`docs/ui/rilti.md` §2.2 #9/#10/#18, §2.3): the drill's two levels and a
 *  list's page. Every root is `false`, and so are the Play tab (it has no
 *  levels) and the flat kinds — a kind *is* the root, and its way back is the
 *  switch still on screen. `true` exactly when `up_standing` has somewhere to
 *  go, which is why the two are celled together. */
export const can_go_up = (tab, level, list = false) =>
	!!list || (tab === "artists" && level !== "artists");

/** The heading: which of the three screens, or which level of the drill — and
 *  at the artists' root, the kind the switch is standing in (§3.2: *its h1 is
 *  the kind*). */
export const title_of = (tab, level, opened, band, kind = "artists") =>
	tab === "play"
		? "Play"
		: tab === "playlists"
			? "Playlists"
			: level === "tracks"
				? opened.title
				: level === "albums"
					? band.name
					: kind_word(kind);

/**
 * **The artists' root's one fact line** (`docs/ui/rilti.md` §3.2's drawing):
 * *The library — 2 artists, 10 albums, 44 tracks.* A fact about what is held,
 * under all three kinds of the switch — never a spec, and never a sentence
 * about taps. The counts are the page's own fold (`browse.js::artists_of` and
 * the shelf), so two phones read the same line from the same answer.
 */
export const library_said = (artists, albums) =>
	`The library — ${artists_said((artists ?? []).length)}, ${albums_said(
		(albums ?? []).length,
	)}, ${count_said(
		(albums ?? []).reduce((n, album) => n + (album?.tracks?.length ?? 0), 0),
	)}.`;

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
 * **The artists' root is the library's fact** (`docs/ui/rilti.md` §3.2, §7
 * C13): the sentence above the switch says what is held, not how to walk it —
 * the switch's own words (*Artists 2*, *Albums 10*, *Tracks 44*) are the
 * kinds, and a line about taps over them would be a second instruction. The
 * caller hands the shelf in because the root is the only level whose fact is
 * about the whole library.
 *
 * **Play's line is the one that depends on the member.** With a thin history —
 * nothing played, or so little that the shelf's shape is still most of the
 * answer (`slepau/rilti/src/suggest.rs::COLD_PLAYS`) — the ranker cannot sound
 * like a memory, and a rail of offers that said *next, from what you've been
 * listening to* over two plays would be the lie the cold-start state exists to
 * refuse.
 *
 * **The Playlists tab says the family's own facts** (§3.5): *The family's
 * lists — 3 lists, 27 tracks, 1 h 48 min.* The line is `shelf.family`, computed
 * by `playlists.js::family_said` from the fold the tab already holds — it is
 * handed in rather than imported because the lists' rules already import this
 * module's `count_said`, and one direction is the whole point.
 */
export const blurb_of = (tab, level, opened, band, cold = false, shelf = null) =>
	tab === "play"
		? cold
			? "Hardly anything played yet — so these come from the shape of your library."
			: "Next, from what you've been listening to."
		: tab === "playlists"
			? shelf?.family || "The family's lists."
			: level === "tracks"
				? identity_said(opened)
				: level === "albums"
					? artist_facts(band)
					: shelf
						? library_said(shelf.artists, shelf.albums)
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
/** …and on the library's flat records (the root's *Tracks* kind, a search's
 *  results): a tap opens the album at that record, marked — browsing never
 *  starts a sound by surprise (`§2.4`). */
export const FIND_NOTE = "A tap opens the album at that record, marked — nothing plays.";
/** …and on the family's lists. */
export const LISTS_NOTE =
	"A tap on the name plays the list; the sleeve opens it — its records, and the menu that renames or deletes it.";
/** …and on one list's own page: the records are the list's, and a row's tap
 *  starts the list at that record. */
export const LIST_NOTE =
	"A tap starts the list at that record; the row's ⋯ moves it, takes it off, or opens its album.";
