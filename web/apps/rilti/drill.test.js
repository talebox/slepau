/**
 * **Where the drill is standing** — `drill.js`'s cells, with no DOM and no box.
 *
 * The three words (`tab`, `artist`, `album_key`) are the island's own; these
 * tests hold the transitions between them and the words the heading, the lede
 * and the back chip wear, because a split that moved them out of the page is a
 * split that can move their meaning too.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
	ALBUM_NOTE,
	LIST_NOTE,
	LISTS_NOTE,
	artist_facts,
	at_rest,
	blurb_of,
	can_go_up,
	count_said,
	identity_said,
	into_album,
	into_artist,
	into_kind,
	KINDS,
	kind_of,
	kind_word,
	level_of,
	library_said,
	lists_said,
	mine_of,
	move_of,
	offset_of,
	open_album,
	PLACE_KEY,
	screen_level,
	same_snapshot,
	snapshot_of,
	standing_of,
	stamp_of,
	tab_of,
	TABS,
	to_tab,
	title_of,
	up_of,
	up_standing,
	up_word_of,
} from "./drill.js";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");

const BAND = {
	name: "Mira Vane",
	albums: [{ key: "nf" }, { key: "ps" }],
	tracks: 3,
	seconds: 209.4,
};
const ALBUM = { key: "nf", title: "Night Ferry", artist: "Mira Vane", tracks: [{}, {}, {}] };

/** A place, written the way the page writes it (`snapshot_of`) — so a cell
 *  reads as the press it is. */
const S = (place, list = null, query = "") => snapshot_of(place, list, query);

test("a fresh page stands on Play, at the root, in a new object", () => {
	const a = at_rest();
	const b = at_rest();
	assert.deepEqual(a, { tab: "play", artist: null, album_key: null, kind: "artists" });
	assert.notEqual(a, b, "a page's place is never shared");
});

test("a tab press is a press on its first level", () => {
	const deep = { tab: "artists", artist: "Mira Vane", album_key: "nf", kind: "albums" };
	assert.deepEqual(to_tab(deep, "playlists"), {
		tab: "playlists",
		artist: null,
		album_key: null,
		kind: "artists",
	});
	// **the lens is the artists' root**, not the kind a hand left it in (§3.2:
	// the switch is not a second tab strip, so it cannot outlive the tab press)
	assert.deepEqual(to_tab(deep, "artists"), {
		tab: "artists",
		artist: null,
		album_key: null,
		kind: "artists",
	});
});

test("a tap opens one level; a back press drops one word", () => {
	const root = at_rest();
	const band = into_artist(root, { artist: "Mira Vane" });
	assert.deepEqual(band, { tab: "play", artist: "Mira Vane", album_key: null, kind: "artists" });
	const album = into_album(band, ALBUM);
	assert.deepEqual(album, { tab: "play", artist: "Mira Vane", album_key: "nf", kind: "artists" });
	assert.equal(level_of(ALBUM, BAND), "tracks");
	assert.deepEqual(up_of(album, "tracks"), band, "an album goes back to its artist's albums");
	assert.deepEqual(up_of(band, "albums"), root, "an artist goes back to the root");
	// …and a tag the reloaded shelf no longer names falls back a level rather
	// than drawing a stale row
	assert.equal(level_of(undefined, undefined), "artists");
});

test("the heading and the lede say where you are", () => {
	assert.equal(title_of("play", "artists", null, null), "Play");
	assert.equal(title_of("playlists", "artists", null, null), "Playlists");
	assert.equal(title_of("artists", "artists", null, null), "Artists");
	assert.equal(title_of("artists", "albums", null, BAND), "Mira Vane");
	assert.equal(title_of("artists", "tracks", ALBUM, BAND), "Night Ferry");
	// **the root's h1 is the kind it is showing** (`docs/ui/rilti.md` §3.2's
	// *its h1 is the kind*): three counted words, three headings
	assert.equal(title_of("artists", "artists", null, null, "albums"), "Albums");
	assert.equal(title_of("artists", "artists", null, null, "tracks"), "Tracks");
	// the lede never reads like a manual: one line, the level's own words
	assert.equal(blurb_of("play", "artists", null, null), "Next, from what you've been listening to.");
	// …and Play's line is the only one with two states: a member whose log is
	// empty is told where the offers came from instead of where they did not.
	assert.equal(
		blurb_of("play", "artists", null, null, true),
		"Hardly anything played yet — so these come from the shape of your library.",
	);
	assert.equal(blurb_of("play", "artists", null, null, false), blurb_of("play", "artists", null, null));
	assert.equal(
		blurb_of("artists", "tracks", ALBUM, BAND),
		"Mira Vane · 3 tracks",
		"whose album, which album's tracks and how many",
	);
	// **the artist level wears its facts** (`docs/ui/rilti.md` §3.3, §5.1; audit
	// row 17): `8 albums · 44 tracks · 5 h 12 min`, not a sentence about taps.
	assert.equal(blurb_of("artists", "albums", null, BAND), "2 albums · 3 tracks · 3 min");
});

test("every road into an album leaves the drill's artist set (audit row 1)", () => {
	// **the back chip lies** if an album opened from the root's flat *Albums*
	// list leaves `artist` null: the chip still wears the album's artist while
	// `up_of` only clears `album_key`, so the press lands on the root.
	// `open_album` is the one rule every road takes (`Index.svelte`'s
	// `on_album`, `on_find`, `on_go_album`).
	const flat = { tab: "artists", artist: null, album_key: null, kind: "albums" };
	const opened = open_album(flat, ALBUM);
	assert.equal(opened.album_key, "nf");
	assert.equal(opened.artist, "Mira Vane", "the album's own tag is the drill's artist");
	assert.deepEqual(
		up_of(opened, "tracks"),
		{ ...flat, artist: "Mira Vane", album_key: null },
		"the chip's word (the artist) is the level up's own level",
	);
	// …the same from the search road (an album card under the root's matches)
	assert.equal(open_album({ ...flat, tab: "artists" }, ALBUM).artist, "Mira Vane");
	// …and a tagless album lands in the honest blank bucket, not back on the root
	assert.equal(
		open_album(flat, { ...ALBUM, artist: undefined }).artist,
		"",
		"a missing artist tag is the blank bucket, never `null`",
	);
});

test("the Playlists lede is the family's own fact, not a sorting rule (row 12)", () => {
	// §3.5's line: *The family's lists — 3 lists, 27 tracks, 1 h 48 min.*; the
	// counts are the tab's fold and are driven in `playlists.test.js`
	// (`family_said`), and the lede says the line it is handed — the module may
	// not import the lists' rules, because they import this one's `count_said`.
	const family = "The family's lists — 3 lists, 27 tracks, 1 h 48 min.";
	assert.equal(blurb_of("playlists", "artists", null, null, false, { family }), family);
	assert.equal(
		blurb_of("playlists", "artists", null, null),
		"The family's lists.",
		"no fold, no invented counts",
	);
	assert.doesNotMatch(read("./drill.js"), /newest first/);
});

test("an artist's facts are its albums, its tracks and its running time", () => {
	// The header's one line (§3.3): each part dropped when it has nothing to say,
	// and the length summed from the shelf's measured durations (`browse.js::
	// artists_of`'s own `seconds`).
	assert.equal(artist_facts(BAND), "2 albums · 3 tracks · 3 min");
	assert.equal(
		artist_facts({ albums: [{ key: "nf" }], tracks: 1, seconds: 0 }),
		"1 album · 1 track",
		"nothing measured is no clock, never `0 min`",
	);
});

test("the back chip wears the level it goes back to", () => {	assert.equal(up_word_of("tracks", BAND, ALBUM), "Mira Vane");
	// a band the fold no longer names still names the album's own artist
	assert.equal(up_word_of("tracks", undefined, ALBUM), "Mira Vane");
	assert.equal(up_word_of("albums", BAND, ALBUM), "Artists");
	// **a list's page wears the tab it goes back to** (§3.6), whatever level the
	// shelf says the drill is standing on
	assert.equal(up_word_of("artists", null, null, true), "Playlists");
	assert.equal(up_word_of("tracks", BAND, ALBUM, true), "Playlists");
});

test("one plural, in one place", () => {
	assert.equal(count_said(1), "1 track");
	assert.equal(count_said(0), "0 tracks");
	assert.equal(count_said(9), "9 tracks");
	// …and the lists' own, for the places row's count (§3.0, §7 C14)
	assert.equal(lists_said(1), "1 list");
	assert.equal(lists_said(3), "3 lists");
	// the tooltips are the page's one long truth, and they live here too
	assert.match(ALBUM_NOTE, /a tap opens its tracks, ▶ plays it through/);
});

test("the lists' tooltips say what a press does now (C11)", () => {
	// **F10**: the tab's rows have no arrows any more, so its note must not
	// promise them (the old one said *the arrows reorder it*); a list's page
	// says the row menu is where a record moves, and the row's tap plays.
	assert.doesNotMatch(LISTS_NOTE, /arrows/);
	assert.match(LISTS_NOTE, /sleeve opens it/);
	assert.match(LIST_NOTE, /⋯/);
	assert.match(LIST_NOTE, /starts the list at that record/);
});

test("an album's identity is its artist, its records and its length", () => {
	// **F2's fix** (`docs/ui/rilti.md` §3.1, §7 C1): two albums of one artist
	// must be tellable apart on a rail, so every row says all three.
	const timed = { ...ALBUM, tracks: [{ duration: 120 }, { duration: 90 }, { duration: 30 }] };
	assert.equal(identity_said(timed), "Mira Vane · 3 tracks · 4 min");
	// an album nothing measured says its two facts rather than *0 min*
	assert.equal(identity_said(ALBUM), "Mira Vane · 3 tracks");
	// the blank artist tag has a name, and a torn album is not a crash
	assert.equal(identity_said({ artist: "", tracks: [] }), "Unknown artist · 0 tracks");
	assert.equal(identity_said(undefined), "Unknown artist · 0 tracks");
	// …and the album page's lede is the same sentence (`blurb_of` reuses it)
	assert.equal(blurb_of("artists", "tracks", timed, BAND), identity_said(timed));
});

test("the artists' root's kinds are three counted words, and their own levels (C13)", () => {
	// **`docs/ui/rilti.md` §3.2**: *Artists 2 · Albums 10 · Tracks 44* — a switch,
	// not a second tab strip. Its `data-level` words are `artists` / `all-albums`
	// / `all-tracks` — **never** `albums`/`tracks`, which are the drill's two
	// levels (§9): a lane that read one as the other would see an artist's shelf
	// and the library's flat list as one screen.
	assert.deepEqual(
		KINDS.map((one) => [one.kind, one.word, one.level]),
		[
			["artists", "Artists", "artists"],
			["albums", "Albums", "all-albums"],
			["tracks", "Tracks", "all-tracks"],
		],
	);
	assert.equal(kind_word("albums"), "Albums");
	assert.equal(kind_word("tracks"), "Tracks");
	// a kind nobody named is the artists — a torn place still draws a root
	assert.equal(kind_of({}), "artists");
	assert.equal(kind_of({ kind: "ebooks" }), "artists");
	assert.equal(kind_of({ kind: "tracks" }), "tracks");

	// the screen's level: the drill's own words off the root, the kinds on it
	assert.equal(screen_level("artists", "artists", "artists"), "artists");
	assert.equal(screen_level("artists", "artists", "albums"), "all-albums");
	assert.equal(screen_level("artists", "artists", "tracks"), "all-tracks");
	assert.equal(screen_level("artists", "albums", "tracks"), "albums", "a drilled level is not a kind");
	assert.equal(screen_level("artists", "tracks", "albums"), "tracks");
	assert.equal(screen_level("play", "artists", "albums"), "artists", "another tab has no kinds");

	// a press on the switch moves the root's kind and nothing else
	const at = into_kind(at_rest(), "tracks");
	assert.equal(at.kind, "tracks");
	assert.equal(at.tab, "play");
	assert.equal(into_kind(at_rest(), "nonsense").kind, "artists");
});

test("a place is written down whole, and a Back lands on no half-place", () => {
	// **the owner, 2026-12-03**: *Browser Back doesn't go up a level at all.* A
	// level is an entry now (`Index.svelte`'s `go`): the six words a press can
	// change are all in it — the tab, the drill's two, the root's kind, the open
	// list and the search — and a word the tab it belongs to cannot use is
	// dropped rather than carried.
	assert.deepEqual(snapshot_of(at_rest()), {
		tab: "play",
		artist: null,
		album_key: null,
		kind: "artists",
		list: null,
		query: "",
	});
	// the artists' root carries the search and the kind (§3.2b)
	assert.deepEqual(
		snapshot_of({ tab: "artists", artist: null, album_key: null, kind: "albums" }, null, "mira"),
		{ tab: "artists", artist: null, album_key: null, kind: "albums", list: null, query: "mira" },
	);
	// a drilled level never carries the search (the field is the root's, §3.2b)
	assert.deepEqual(
		snapshot_of({ tab: "artists", artist: "Mira Vane", album_key: "nf", kind: "albums" }, null, "mira"),
		{ tab: "artists", artist: "Mira Vane", album_key: "nf", kind: "albums", list: null, query: "" },
	);
	// **a list's page is a place of its own** (§3.6), and the drill's words do
	// not ride under the Playlists tab — the tab cannot use them
	assert.deepEqual(
		snapshot_of({ tab: "playlists", artist: "Mira Vane", album_key: "nf", kind: "tracks" }, "l1", "mira"),
		{ tab: "playlists", artist: null, album_key: null, kind: "artists", list: "l1", query: "" },
	);
	// a list id is not a word off the Playlists tab
	assert.equal(snapshot_of({ tab: "artists", artist: "Mira Vane" }, "l1").list, null);
	// the blank artist tag is a level, not the root (`browse.js::artist_of`)
	assert.equal(snapshot_of({ tab: "artists", artist: "" }).artist, "");
	// a torn state lands on a screen the page can draw
	assert.deepEqual(snapshot_of(null), snapshot_of(at_rest()));
	assert.equal(snapshot_of({ tab: "ebooks" }).tab, "play");
	assert.deepEqual(TABS, ["play", "artists", "playlists"]);
	assert.equal(tab_of({}), "play");

	// …and the same six words come back as the three the page stands on
	assert.deepEqual(standing_of(null), { place: at_rest(), list: null, query: "" });
	for (const [place, list, query] of [
		[at_rest(), null, ""],
		[{ tab: "artists", artist: "Mira Vane", album_key: null, kind: "artists" }, null, ""],
		[{ tab: "artists", artist: "Mira Vane", album_key: "nf", kind: "artists" }, null, ""],
		[{ tab: "playlists", artist: null, album_key: null, kind: "artists" }, "l1", ""],
	]) {
		const back = standing_of(snapshot_of(place, list, query));
		assert.deepEqual(back, { place, list, query }, `round trip ${JSON.stringify(place)}`);
	}
	// a state an older build wrote is adopted whole, never half
	assert.deepEqual(standing_of({ tab: "artists", artist: 7, album_key: null }), {
		place: { tab: "artists", artist: null, album_key: null, kind: "artists" },
		list: null,
		query: "",
	});
});

test("an entry is ours only when it wears our key, and the shell's flag rides along", () => {
	// **the shell's launcher keeps `overlay` in the same state object**
	// (`apps/talebox/Shell.svelte`): its pop must not move the place, and ours
	// must not erase its flag. The key is the whole difference.
	const snap = snapshot_of(at_rest());
	assert.equal(mine_of(null), null, "the first entry of a tab has no state at all");
	assert.equal(mine_of({}), null);
	assert.equal(mine_of({ overlay: true }), null, "the launcher's own entry is not ours");
	assert.equal(mine_of("rilti"), null);
	assert.deepEqual(mine_of({ overlay: true, [PLACE_KEY]: snap }), snap);
	assert.equal(PLACE_KEY, "rilti", "the key the shell's spread could ever carry");

	// one entry's state: what it already carried, and our place + offset
	assert.deepEqual(stamp_of({ overlay: true }, snap, 120), {
		overlay: true,
		[PLACE_KEY]: { ...snap, at: 120 },
	});
	assert.deepEqual(stamp_of(null, snap), { [PLACE_KEY]: { ...snap, at: 0 } }, "no state is an empty entry");
	// a number that is not an offset is 0, never `NaN` in a state
	assert.equal(stamp_of(undefined, snap, -4).rilti.at, 0);
	assert.equal(offset_of({ at: 120 }), 120);
	for (const bad of [null, {}, { at: -3 }, { at: "9" }, { at: Infinity }]) {
		assert.equal(offset_of(bad), 0, `offset of ${JSON.stringify(bad)}`);
	}
});

test("a press that changes nothing is `none`", () => {
	// **one entry per move, never one per press**: the same place twice stacks
	// nothing and rewrites nothing — the entry's `at` is beside the place, not
	// one of its words.
	const root = at_rest();
	assert.equal(move_of(S(root), S(at_rest())), "none", "the same root twice");
	assert.equal(move_of(S(root), S(to_tab(root, "play"))), "none", "the tab you are on");
	const album = open_album({ tab: "artists", artist: "Mira Vane" }, ALBUM);
	assert.equal(move_of(S(album), S(album)), "none", "a re-press of the same album");
	// **where the hand was is not where the hand is**: the entry's offset rides
	// beside the words (`stamp_of`) and two snapshots of one place are one place
	const stamped = { ...S(album), at: 480 };
	assert.equal(same_snapshot(stamped, S(album)), true);
	assert.equal(move_of(stamped, S(album)), "none");
	assert.equal(same_snapshot(null, S(root)), false);
});

test("a drill pushes exactly one entry — an artist in, an album in, a list's page", () => {
	// the owner, 2026-12-05: *the only things that drill down are the things like
	// showing a track in its album or going down into the artists or anything
	// else that drills through (going to playlist etc…)*. `push` is exactly those
	// and nothing else: each opens one concrete level below where the hand was.
	const artists = to_tab(at_rest(), "artists");
	const band = { tab: "artists", artist: "Mira Vane", album_key: null, kind: "artists" };
	const album = open_album(band, ALBUM);
	// an artist in
	assert.equal(move_of(S(artists), S(band)), "push");
	// an album in, from the artist's card
	assert.equal(move_of(S(band), S(album)), "push");
	// …from the root's flat *Albums* kind / a search's album card
	assert.equal(
		move_of(S({ ...artists, kind: "albums" }), S({ ...open_album({ ...artists, kind: "albums" }, ALBUM) })),
		"push",
	);
	// …from the root's flat *Tracks* kind — a track row's *Show “X” in “Y”* reveal
	// opens the album page with the row marked: the same place, the same push
	assert.equal(
		move_of(S({ ...artists, kind: "tracks" }), S({ ...open_album({ ...artists, kind: "tracks" }, ALBUM) })),
		"push",
	);
	// …and from a search at the root (the query goes: the page it opens is the answer)
	assert.equal(move_of(S(artists, null, "mira"), S(album)), "push");
	// …from the rail's *Go to the album* on Play
	assert.equal(
		move_of(S({ tab: "play", artist: null, album_key: null, kind: "artists" }), S(album)),
		"push",
	);
	// …and from a list's *Go to the album* on its page
	const list0 = { tab: "playlists", artist: null, album_key: null, kind: "artists" };
	assert.equal(move_of(S(list0, "l1"), S(album)), "push");
	// a family list's page open — the sleeve, *Your lists* (the Play tab's desk),
	// a newly created list: one push from the tab that holds it
	assert.equal(move_of(S(list0), S(list0, "l1")), "push");
	assert.equal(
		move_of(S({ tab: "play", artist: null, album_key: null, kind: "artists" }), S(list0, "l1")),
		"push",
		"*Your lists* opens the same page from Play",
	);
	// …and a *search* typed at the root is a place written in the entry, never a
	// level: it is a replace (`go`'s save), not a push
	assert.equal(
		move_of(S({ ...artists, kind: "albums" }), S({ ...artists, kind: "albums" }, null, "mira")),
		"replace",
		"a search is a place, not a level",
	);
});

test("the chip pops one level — and only with an entry of ours behind it", () => {
	// the owner, 2026-12-05: *make that back button go up a level*. The chip's
	// target is `up_standing`'s place; with an entry of ours behind, that is a
	// `pop` (the browser walks the stack), never a push.
	const artists = to_tab(at_rest(), "artists");
	const band = { tab: "artists", artist: "Mira Vane", album_key: null, kind: "artists" };
	const album = open_album(band, ALBUM);
	const list0 = { tab: "playlists", artist: null, album_key: null, kind: "artists" };
	const up = (place, level, list = null) => {
		const next = up_standing(place, level, list);
		return S(next.place, next.list);
	};
	assert.equal(move_of(S(album), up(album, "tracks"), { pushes: 1 }), "pop", "an album to its artist");
	assert.equal(move_of(S(band), up(band, "albums"), { pushes: 2 }), "pop", "an artist to the root");
	assert.equal(move_of(S(list0, "l1"), up(list0, "artists", "l1"), { pushes: 1 }), "pop", "a list to its tab");
	// **never without an entry behind**: the same press with nothing of ours to
	// walk is a replace (an island mounted deep), and a count that is not one is
	// no entry at all
	for (const pushes of [0, -1, undefined]) {
		assert.equal(move_of(S(album), up(album, "tracks"), { pushes }), "replace", `pushes ${pushes}`);
		assert.equal(move_of(S(band), up(band, "albums"), { pushes }), "replace", `pushes ${pushes}`);
		assert.equal(move_of(S(list0, "l1"), up(list0, "artists", "l1"), { pushes }), "replace", `pushes ${pushes}`);
	}
	// **the property, over every road the chip has**: no level's chip press is
	// ever answered `push`, at any count — the chip must never grow the stack
	for (const [before, level, list] of [
		[band, "albums", null],
		[album, "tracks", null],
		[list0, "artists", "l1"],
	]) {
		for (const pushes of [0, 1, 7]) {
			assert.notEqual(move_of(S(before), up(before, level, list), { pushes }), "push", `chip ${level}/${pushes}`);
		}
	}
});

test("a top-level change and every other jump replace this entry", () => {
	// the owner, 2026-12-05: *things like changes in the top level aren't
	// tracked / just replaced like play/artist/playlists*. A tab press and a kind
	// switch take this entry's place — never a new entry, never a pop.
	const artists = to_tab(at_rest(), "artists");
	const band = { tab: "artists", artist: "Mira Vane", album_key: null, kind: "artists" };
	const album = open_album(band, ALBUM);
	const list0 = { tab: "playlists", artist: null, album_key: null, kind: "artists" };
	// a tab press at a root
	assert.equal(move_of(S(at_rest()), S(artists)), "replace");
	// a tab press from deep — another tab's root, and the drill's own root
	assert.equal(move_of(S(album), S(to_tab(album, "play")), { pushes: 2 }), "replace");
	assert.equal(move_of(S(album), S(to_tab(album, "artists"))), "replace", "the drill's root is two levels up");
	assert.equal(move_of(S(band), S(to_tab(band, "artists"))), "replace", "an artist press is a top-level change");
	// the artists' kind switch — the root's lens, not a level
	assert.equal(move_of(S(artists), S(into_kind(artists, "albums"))), "replace");
	assert.equal(move_of(S(into_kind(artists, "albums")), S(into_kind(artists, "tracks"))), "replace");
	// a jump to another branch: a lateral album, an album page to a list's page,
	// and an album's *keep* landing on the Playlists tab
	const other = open_album({ tab: "artists", artist: "Other", kind: "artists" }, { ...ALBUM, key: "ot", artist: "Other" });
	assert.equal(move_of(S(album), S(other), { pushes: 2 }), "replace", "a lateral album");
	assert.equal(move_of(S(album), S(list0, "l1"), { pushes: 2 }), "replace", "levels of two branches");
	assert.equal(move_of(S(album), S(list0), { pushes: 2 }), "replace", "*keep* lands on the tab");
	// the chip with nothing behind — the island mounted deep
	assert.equal(move_of(S(album), S(up_standing(album, "tracks").place), { pushes: 0 }), "replace");
	// **the list-deletion fallback**: a delete drops the open list from under its
	// page, and there is no level to walk back to — the page falls back to the
	// tab and this entry takes its place (a delete never presses Back; the
	// debounced save rewrites it, `nav.test.js` pins the road). At the count a
	// mount has, the shape is the replace it must be.
	assert.equal(move_of(S(list0, "l1"), S(list0), { pushes: 0 }), "replace");
	// **the one pair a tab press shares with the chip**: the Playlists tab while
	// a list's page is open targets exactly `up_standing`'s place, so `move_of`
	// answers `pop` — it reads places, not presses. The page's rule is that only
	// the chip pops (`go` treats any other `pop` as a replace), which keeps the
	// tab press a top-level change; the wire is `nav.test.js`'s.
	assert.equal(move_of(S(list0, "l1"), S(list0), { pushes: 3 }), "pop");
});

test("at a root the chip has nowhere to go and nothing to stack", () => {
	// a second chip press at a root does nothing: there is no level above, so
	// `up_standing` is `null` (the chip is not even drawn — `can_go_up`) and the
	// press returns. Nothing is pushed, nothing is popped.
	for (const tab of TABS) {
		const root = { tab, artist: null, album_key: null, kind: "artists" };
		assert.equal(up_standing(root, "artists"), null, `${tab}'s root`);
		assert.equal(can_go_up(tab, "artists"), false, `${tab} draws no chip`);
	}
});

test("the chip is drawn wherever a press up can land", () => {
	// **the owner, 2026-12-03**: *the only way up is that tiny chip in the
	// corner.* The chip is everywhere a level below a root can be left upward —
	// the drill's albums and tracks, and a list's page — and nowhere a root is,
	// where the tab strip (or the kind switch, §2.2 #8) is the way back.
	assert.equal(can_go_up("artists", "artists"), false, "the artists' root");
	assert.equal(can_go_up("artists", "albums"), true);
	assert.equal(can_go_up("artists", "tracks"), true);
	assert.equal(can_go_up("play", "artists"), false, "Play has no levels");
	assert.equal(can_go_up("playlists", "artists"), false, "the tab's own root");
	assert.equal(can_go_up("playlists", "artists", true), true, "a list's page");
	assert.equal(can_go_up("artists", "tracks", true), true);

	const band = { tab: "artists", artist: "Mira Vane", album_key: null, kind: "artists" };
	const album = { tab: "artists", artist: "Mira Vane", album_key: "nf", kind: "artists" };
	const list = { tab: "playlists", artist: null, album_key: null, kind: "artists" };
	assert.deepEqual(up_standing(album, "tracks"), { place: band, list: null }, "an album to its artist");
	assert.deepEqual(
		up_standing(band, "albums"),
		{ place: { tab: "artists", artist: null, album_key: null, kind: "artists" }, list: null },
		"an artist to the root",
	);
	assert.deepEqual(
		up_standing(list, "artists", "l1"),
		{ place: list, list: null },
		"a list's page to its tab",
	);
	// the list is the level's own: it wins over whatever the shelf says the drill
	// is standing on (a page is a place, not a level of the drill)
	assert.equal(up_standing(album, "tracks", "l1").place.tab, "playlists");
	assert.equal(up_standing(at_rest(), "artists"), null, "nothing above a root");
	// …and the two agree: a chip is drawn exactly where the press has a place
	for (const [tab, level, open] of [
		["artists", "artists", false],
		["artists", "albums", false],
		["artists", "tracks", false],
		["play", "artists", false],
		["playlists", "artists", false],
		["playlists", "artists", true],
	]) {
		assert.equal(
			can_go_up(tab, level, open),
			!!up_standing({ tab, artist: null, album_key: null, kind: "artists" }, level, open ? "l1" : null),
			`${tab}/${level}${open ? "/list" : ""}`,
		);
	}
});

test("the root's lede is a fact about the library, not a sentence about taps (C13)", () => {
	// §3.2's drawing: *The library — 2 artists, 10 albums, 44 tracks.* Under all
	// three kinds of the switch, because the switch's own words are the kinds.
	const shelf = [
		{ artist: "Mira Vane", title: "Night Ferry", tracks: [{}, {}, {}] },
		{ artist: "Mira Vane", title: "Paper Sun", tracks: [{}, {}] },
		{ artist: "", title: "The Fame", tracks: [{}] },
	];
	const artists = [{ artist: "" }, { artist: "Mira Vane" }];
	assert.equal(
		library_said(artists, shelf),
		"The library — 2 artists, 3 albums, 6 tracks.",
	);
	// …and it is the root's line (`blurb_of`'s artists case, given the shelf)
	assert.equal(
		blurb_of("artists", "artists", null, null, false, { artists, albums: shelf }),
		library_said(artists, shelf),
	);
	// a torn shelf says zeroes rather than crashing a header
	assert.equal(library_said(undefined, undefined), "The library — 0 artists, 0 albums, 0 tracks.");
});
