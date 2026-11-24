/**
 * **The library's search, held without a DOM** — `search.js`'s cells
 * (`docs/ui/rilti.md` §3.2b, §7 C13/C19).
 *
 * The rule is the household's (`@utils/match`: the start of any word, case
 * folded, every word landing), and these cells pin what the screen's own fold
 * *does* with it: which rows a query finds, how they rank, and the count the
 * line over the groups says. The two callers — the artists' root's field and
 * the library sheet's — are the same rule, so the cells are the one place the
 * answer is decided.
 *
 * **The red proof this file was built with**: the tree had no `search.js` at
 * all — the artists' root could only be walked, never typed at, and the
 * library sheet was the whole shelf with no field. Every cell here fails on
 * that tree by import.
 */
import test from "node:test";
import assert from "node:assert/strict";

import {
	grouped_of,
	is_query,
	matches_said,
	search_of,
	shelf_order,
	shelf_tracks,
} from "./search.js";

const night = {
	key: '["Mira Vane","Night Ferry"]',
	artist: "Mira Vane",
	title: "Night Ferry",
	cover: "babab_dabab",
	tracks: [
		{ id: "t1", title: "Windward" },
		{ id: "t2", title: "Slack Tide" },
		{ id: "t3", title: "Bell Buoy" },
	],
};

const paper = {
	key: '["Mira Vane","Paper Sun"]',
	artist: "Mira Vane",
	title: "Paper Sun",
	cover: null,
	tracks: [{ id: "t4", title: "Tin Roof" }],
};

const fame = {
	key: '["","The Fame"]',
	artist: "",
	title: "The Fame",
	cover: null,
	tracks: [{ id: "t5", title: "Born This Way" }],
};

const shelf = [night, paper, fame];

test("an empty query is no search at all", () => {
	// a field holding spaces is not a question, and an empty answer is not an
	// empty *list* — the caller keeps its shelf (§3.2b)
	assert.equal(is_query(""), false);
	assert.equal(is_query("   "), false);
	assert.equal(is_query(null), false);
	assert.equal(is_query("x"), true);
	const none = search_of(shelf, "");
	assert.deepEqual(none, { query: "", count: 0, artists: [], albums: [], tracks: [] });
});

test("a query finds an artist by name, an album by title or tag, a track by its own title", () => {
	// the artist's name
	const mira = search_of(shelf, "mira");
	assert.deepEqual(mira.artists.map((entry) => entry.name), ["Mira Vane"]);
	// …the album's title
	assert.deepEqual(search_of(shelf, "paper").albums.map((album) => album.title), ["Paper Sun"]);
	// …its artist tag, which the album wears
	assert.deepEqual(
		search_of(shelf, "vane").albums.map((album) => album.title),
		["Night Ferry", "Paper Sun"],
		"the albums a tag answered, in the shelf's own order",
	);
	// a track by its own title — the root's question (audit row 4)
	assert.deepEqual(search_of(shelf, "buoy").tracks.map((row) => row.track.title), ["Bell Buoy"]);
	assert.deepEqual(search_of(shelf, "mira").tracks, [], "the artist tag does not answer for records");
	// the sheet asks the wide question: an album's name finds its records
	assert.deepEqual(
		search_of(shelf, "sun", { records_by_album: true }).tracks.map((row) => row.track.title),
		["Tin Roof"],
		"a record of the album the query named",
	);
	assert.equal(
		search_of(shelf, "mira", { records_by_album: true }).tracks.length,
		4,
		"the artist's records, all of them, in the sheet",
	);
	// the blank tag has a name in the fold (`browse.js::UNKNOWN`), and it is
	// searchable like any other
	assert.deepEqual(search_of(shelf, "unknown").artists.map((entry) => entry.name), ["Unknown artist"]);
});

test("the root's Tracks group keeps only the records the query itself named (row 4)", () => {
	// §3.2b's *Tracks* group: one word on an artist tag used to answer the
	// artist card, the album cards **and** every record of every album — a whole
	// record collection where the person asked for the records that matched.
	const root = search_of(shelf, "vane");
	assert.deepEqual(root.tracks, [], "no record's own title answered");
	assert.deepEqual(
		root.albums.map((album) => album.title),
		["Night Ferry", "Paper Sun"],
		"the albums still answer by their tag",
	);
	assert.equal(root.count, 3, "1 artist + 2 albums, no records");
	// …and the sheet asks the wide question, because it is a track picker
	assert.equal(
		search_of(shelf, "vane", { records_by_album: true }).tracks.length,
		4,
		"the sheet's rows are the albums' records",
	);
	// a record's own title answers in both
	assert.deepEqual(
		search_of(shelf, "buoy", { records_by_album: true }).tracks.map((row) => row.track.title),
		["Bell Buoy"],
	);
});

test("the sheet writes the shelf's order, not the tick order (§3.8b)", () => {
	// **Audit row 16c**: the sheet appended chosen records in the order they
	// were ticked; §3.8b says *the library's order*.
	assert.deepEqual(shelf_order(["t4", "t1", "t5"], shelf), ["t1", "t4", "t5"]);
	assert.deepEqual(shelf_order([], shelf), []);
	assert.deepEqual(
		shelf_order(["gone", "t1"], shelf),
		["t1", "gone"],
		"an id the shelf does not name keeps its place at the end",
	);
});

test("a word is found at its start, folded, and never inside one", () => {
	// house rule (`@utils/match`): the start of any word, case folded
	assert.equal(search_of(shelf, "night").albums.length, 1);
	assert.equal(search_of(shelf, "NIGHT").albums.length, 1, "case folds");
	assert.equal(search_of(shelf, "ight").albums.length, 0, "a word's middle is not its start");
	assert.equal(search_of(shelf, "ferry").albums.length, 1, "a later word's start is a start");
	// accents are kept exact (the household's own choice: folding `café` onto
	// `cafe` would merge two names)
	assert.equal(search_of([{ ...night, title: "Café" }], "cafe").albums.length, 0);
	assert.equal(search_of([{ ...night, title: "Café" }], "café").albums.length, 1);
	// every word must land, wherever it sits
	assert.equal(search_of(shelf, "mira ferry").albums.length, 1, "two fields, both words");
	assert.equal(search_of(shelf, "mira zzz").albums.length, 0);
	// punctuation cuts, never chokes
	assert.equal(search_of(shelf, "(night)").albums.length, 1);
});

test("what you named comes before what merely contains it", () => {
	// an album whose *title* answers outranks one found by its artist tag
	const first = search_of(shelf, "fame");
	assert.deepEqual(first.albums.map((album) => album.title), ["The Fame"]);
	const both = search_of(shelf, "sun");
	assert.deepEqual(both.albums.map((album) => album.title), ["Paper Sun"]);
	// a title hit beats a tag hit across the group: *The Fame* (title) is ahead
	// of any album whose artist happens to hold the word
	const mixed = [
		{ key: "a", artist: "Sun Ra", title: "Jazz", tracks: [] },
		{ key: "b", artist: "Nobody", title: "Sun Song", tracks: [] },
	];
	assert.deepEqual(
		search_of(mixed, "sun").albums.map((album) => album.title),
		["Sun Song", "Jazz"],
	);
	// ties keep the library's order, which is the shelf's
	assert.deepEqual(
		search_of(shelf, "vane").albums.map((album) => album.title),
		["Night Ferry", "Paper Sun"],
	);
});

test("a track's records stay together under their album, a title hit first", () => {
	// the album answered by title: every record of it, in filename order — the
	// sheet's wide match (`records_by_album`)
	const ferry = search_of(shelf, "ferry", { records_by_album: true });
	assert.deepEqual(ferry.tracks.map((row) => row.track.title), ["Windward", "Slack Tide", "Bell Buoy"]);
	// one record's title answers for an album whose own fields did not: only that
	// record is a hit, and it stands on its own
	const buoy = search_of(shelf, "buoy");
	assert.deepEqual(buoy.tracks.map((row) => row.track.title), ["Bell Buoy"]);
	assert.equal(buoy.albums.length, 0, "the album did not answer; its record did");
	// …and inside an album that *did* answer, a record's own title comes first,
	// its album-mates follow in filename order — one album, one group, never a
	// record scattered away from its sleeve
	const mixed = {
		key: "m",
		artist: "Somebody",
		title: "Night Ferry",
		tracks: [
			{ id: "a", title: "Windward" },
			{ id: "b", title: "Night Bell" },
		],
	};
	const night = search_of([mixed], "night", { records_by_album: true });
	assert.equal(night.albums.length, 1);
	assert.deepEqual(night.tracks.map((row) => row.track.title), ["Night Bell", "Windward"]);
	// …and the tag that answers puts its albums' records after a title's
	const all = search_of(shelf, "vane", { records_by_album: true });
	assert.deepEqual(all.tracks.map((row) => row.album.title), [
		"Night Ferry",
		"Night Ferry",
		"Night Ferry",
		"Paper Sun",
	]);
});

test("the count is every hit, once each — the line over the groups", () => {
	// *Night Ferry*'s three records, plus its album, plus the artist — the
	// sheet's wide match
	const all = search_of(shelf, "vane", { records_by_album: true });
	assert.equal(all.count, all.artists.length + all.albums.length + all.tracks.length);
	assert.equal(all.count, 1 + 2 + 4);
	// …and the root's count is what its own groups hold: two albums, one artist
	assert.equal(search_of(shelf, "vane").count, 1 + 2);
	assert.equal(matches_said(5), "5 matches");
	assert.equal(matches_said(1), "1 match");
	assert.equal(matches_said(0), "0 matches");
});

test("the flat shelf is album order then filename — the sheet's unfiltered list", () => {
	const rows = shelf_tracks(shelf);
	assert.deepEqual(
		rows.map((row) => row.track.title),
		["Windward", "Slack Tide", "Bell Buoy", "Tin Roof", "Born This Way"],
	);
	assert.equal(rows[0].album.title, "Night Ferry");
	assert.deepEqual(shelf_tracks(undefined), [], "a torn shelf is no rows");
});

test("the groups are the flat rows folded by album, in the order given", () => {
	const groups = grouped_of(search_of(shelf, "ferry", { records_by_album: true }).tracks);
	assert.equal(groups.length, 1);
	assert.equal(groups[0].album.title, "Night Ferry");
	assert.deepEqual(groups[0].tracks.map((track) => track.title), ["Windward", "Slack Tide", "Bell Buoy"]);
	// two albums, two groups, in the ranked order — never an album in two
	// groups, because the rows of one album are contiguous
	const two = grouped_of(search_of(shelf, "vane", { records_by_album: true }).tracks);
	assert.deepEqual(two.map((group) => group.album.title), ["Night Ferry", "Paper Sun"]);
	assert.deepEqual(two.map((group) => group.tracks.length), [3, 1]);
	assert.deepEqual(grouped_of([]), []);
});
