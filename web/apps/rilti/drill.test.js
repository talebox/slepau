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
import {
	ALBUM_NOTE,
	LIST_NOTE,
	LISTS_NOTE,
	artist_facts,
	at_rest,
	blurb_of,
	count_said,
	identity_said,
	into_album,
	into_artist,
	level_of,
	lists_said,
	to_tab,
	title_of,
	up_of,
	up_word_of,
} from "./drill.js";

const BAND = {
	name: "Mira Vane",
	albums: [{ key: "nf" }, { key: "ps" }],
	tracks: 3,
	seconds: 209.4,
};
const ALBUM = { key: "nf", title: "Night Ferry", artist: "Mira Vane", tracks: [{}, {}, {}] };

test("a fresh page stands on Play, at the root, in a new object", () => {
	const a = at_rest();
	const b = at_rest();
	assert.deepEqual(a, { tab: "play", artist: null, album_key: null });
	assert.notEqual(a, b, "a page's place is never shared");
});

test("a tab press is a press on its first level", () => {
	const deep = { tab: "artists", artist: "Mira Vane", album_key: "nf" };
	assert.deepEqual(to_tab(deep, "playlists"), { tab: "playlists", artist: null, album_key: null });
	assert.deepEqual(to_tab(deep, "artists"), { tab: "artists", artist: null, album_key: null });
});

test("a tap opens one level; a back press drops one word", () => {
	const root = at_rest();
	const band = into_artist(root, { artist: "Mira Vane" });
	assert.deepEqual(band, { tab: "play", artist: "Mira Vane", album_key: null });
	const album = into_album(band, ALBUM);
	assert.deepEqual(album, { tab: "play", artist: "Mira Vane", album_key: "nf" });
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

test("the back chip wears the level it goes back to", () => {
	assert.equal(up_word_of("tracks", BAND, ALBUM), "Mira Vane");
	// a band the fold no longer names still names the album's own artist
	assert.equal(up_word_of("tracks", undefined, ALBUM), "Mira Vane");
	assert.equal(up_word_of("albums", BAND, ALBUM), "Artists");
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
