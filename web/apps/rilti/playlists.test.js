/**
 * The playlists tab, held without a DOM (`playlists.js` is pure).
 *
 * The box folds the lists (`slepau/rilti/src/playlist.rs`); these cells pin
 * what the screen adds on top: the order it draws, the one change shape it
 * posts, the reorder arithmetic, and a playlist's ids resolved against the
 * audio rows kurji still lists.
 */
import test from "node:test";
import assert from "node:assert/strict";

import {
	album_of,
	carries,
	change_of,
	cover_of,
	deleted_of,
	facts_of,
	family_said,
	id_of,
	lists_of,
	moved,
	new_list,
	playlist_of,
	pulled,
	pushed,
	reason_of,
	renamed,
	resolved,
	rows_of,
	run_of,
	sort_lists,
	who_of,
	without,
} from "./playlists.js";

const album = {
	key: '["Lady Gaga","The Fame"]',
	artist: "Lady Gaga",
	title: "The Fame",
	cover: "babab_dabab",
	tracks: [
		{ id: "babab_dabad", title: "First" },
		{ id: "babab_dabab", title: "Second" },
	],
};

const rows = [
	{
		id: "babab_dabad",
		name: "01. First.flac",
		meta: {
			probe: {
				title: "First",
				artist: "Lady Gaga",
				album: "The Fame",
				duration: 121.4,
			},
		},
	},
	{
		id: "babab_dabab",
		name: "02. Second.flac",
		meta: {
			probe: {
				title: "Second",
				artist: "Lady Gaga",
				album: "The Fame",
				duration: 88,
			},
		},
	},
];

const sunday = {
	id: "anna/sunday",
	name: "Sunday",
	author: "anna",
	tracks: ["babab_dabad", "babab_dabab"],
	at: 1_700_000_000,
	rev: 3,
};

test("a playlist from an album keeps the album's own order", () => {
	const made = playlist_of(album, { owner: "anna", at: 1, token: "t1" });
	assert.deepEqual(made, {
		id: "anna/t1",
		name: "The Fame",
		tracks: ["babab_dabad", "babab_dabab"],
		at: 1,
	});
	assert.equal(id_of("anna", "t1"), "anna/t1");
});

test("the tab draws the box's newest version first, whatever order it answers", () => {
	const answer = {
		playlists: [
			{ id: "anna/old", rev: 1, author: "anna" },
			{ id: "bob/new", rev: 4, author: "bob" },
			{ id: "anna/mid", rev: 2, author: "anna" },
			{ id: "anna/tie", rev: 1, author: "anna" },
		],
	};
	assert.deepEqual(
		lists_of(answer).map((list) => list.id),
		["bob/new", "anna/mid", "anna/old", "anna/tie"],
		"rev first, then author, then id — the box's own order",
	);
	assert.deepEqual(lists_of(undefined), [], "a torn answer is an empty tab");
	assert.deepEqual(
		sort_lists([]),
		[],
		"and an empty answer is an empty tab",
	);
});

test("moving a track holds at both ends, and keeps the rest in order", () => {
	assert.deepEqual(moved(["a", "b", "c"], 0, 1), ["b", "a", "c"]);
	assert.deepEqual(moved(["a", "b", "c"], 2, -1), ["a", "c", "b"]);
	assert.deepEqual(
		moved(["a", "b", "c"], 0, -1),
		["a", "b", "c"],
		"the first track has nowhere up to go",
	);
	assert.deepEqual(
		moved(["a", "b", "c"], 2, 1),
		["a", "b", "c"],
		"the last track has nowhere down to go",
	);
	assert.deepEqual(moved(["a"], 0, 1), ["a"], "a one-track list is not a ring");
});

test("removing a track keeps every other one, in order", () => {
	assert.deepEqual(without(["a", "b", "c"], 1), ["a", "c"]);
	assert.deepEqual(without(["a"], 0), []);
	assert.deepEqual(without(["a", "b"], 9), ["a", "b"], "a gone index removes nothing");
});

test("the change shape is the door's one verb shape", () => {
	assert.deepEqual(change_of(sunday, 42, { tracks: ["babab_dabab"] }), {
		id: "anna/sunday",
		name: "Sunday",
		tracks: ["babab_dabab"],
		at: 42,
	});
	// `change_of` never mutates the list it is handed.
	assert.deepEqual(sunday.tracks, ["babab_dabad", "babab_dabab"]);

	assert.deepEqual(deleted_of(sunday, 43), {
		id: "anna/sunday",
		name: "",
		tracks: [],
		at: 43,
		deleted: true,
	});
});

test("a named, empty list is a create, and a blank name is no list at all", () => {
	// **The owner's first named gap** (`docs/ui/rilti.md` §7 C4): a list can be
	// made without an album, and the box has always taken it — an empty
	// `tracks` with a name is a valid change (`playlist.rs`, `ends.rs::playlist`
	// refuses only a blank name).
	assert.deepEqual(new_list("  Night Ferry  ", { owner: "anna", at: 7, token: "t1" }), {
		id: "anna/t1",
		name: "Night Ferry",
		tracks: [],
		at: 7,
	});
	assert.equal(new_list("   ", { owner: "anna", at: 7, token: "t1" }), null, "a blank name is refused here");
	assert.equal(new_list(undefined, { owner: "anna", at: 7, token: "t1" }), null);
});

test("a list made from a press holds what the press was about", () => {
	// **The picker's *New list…*** (`docs/ui/rilti.md` §2.2 #16, §7 C3): the
	// sheet's own sentence is *Name one and this track starts it*, so a list
	// created from a subject's press is made **with** that subject, and its tick
	// comes from the fold (`carries`) rather than a local guess.
	const made = new_list("Sunday", { owner: "anna", at: 8, token: "t2", tracks: ["a", "b"] });
	assert.deepEqual(made.tracks, ["a", "b"], "the create carries the ids it was made for");
	assert.deepEqual(
		new_list("Sunday", { owner: "anna", at: 8, token: "t2" }).tracks,
		[],
		"and naming one with nothing to put on it is still a list",
	);
});

test("the picker's tick asks whether the whole subject is on the list", () => {
	assert.equal(carries(["a", "b"], ["a"]), true);
	assert.equal(carries(["a", "b"], ["b", "a"]), true, "the order is the list's, not the ask's");
	assert.equal(carries(["a"], ["a", "b"]), false, "part of an album is not the album");
	assert.equal(carries([], []), true, "nothing asked, nothing missing");
});

test("adding appends the missing tracks in the order they were handed in", () => {
	assert.deepEqual(pushed(["a"], ["b", "a", "c"]), ["a", "b", "c"], "a track already on it is not added twice");
	assert.deepEqual(pushed([], ["b", "c"]), ["b", "c"]);
	assert.deepEqual(pushed(["a"], []), ["a"], "nothing chosen, nothing written");
});

test("taking tracks off touches nothing else", () => {
	assert.deepEqual(pulled(["a", "b", "c"], ["b"]), ["a", "c"]);
	assert.deepEqual(pulled(["a"], ["gone"]), ["a"], "a missing id removes nothing");
	assert.deepEqual(pulled(["a"], ["a"]), []);
});

test("the picker's write is the box's one change shape, with the tracks appended", () => {
	// **The owner's second named gap** (§7 C3): one `Change`, the whole
	// `tracks` array in order — never a second door into `playlist.rs`.
	const written = change_of(sunday, 42, { tracks: pushed(sunday.tracks, ["new"]) });
	assert.deepEqual(written, {
		id: "anna/sunday",
		name: "Sunday",
		tracks: ["babab_dabad", "babab_dabab", "new"],
		at: 42,
	});
	// …and the ticked-off press is the same shape, with them gone
	assert.deepEqual(change_of(sunday, 43, { tracks: pulled(sunday.tracks, ["babab_dabad"]) }), {
		id: "anna/sunday",
		name: "Sunday",
		tracks: ["babab_dabab"],
		at: 43,
	});
});

test("a playlist's tracks resolve against the rows kurji still lists", () => {
	const found = resolved(sunday, rows);
	assert.deepEqual(
		found.map((track) => track.title),
		["First", "Second"],
	);
	assert.deepEqual(
		found.map((track) => track.duration),
		[121.4, 88],
		"each row keeps the length kurji measured, so a list can say how long it runs",
	);

	// An id the library no longer names is kept, and says so — a hand-made
	// list is never silently shortened.
	const gone = resolved({ ...sunday, tracks: [...sunday.tracks, "gone"] }, rows);
	assert.equal(gone.length, 3);
	assert.equal(gone[2].id, "gone");
	assert.equal(gone[2].missing, true);
});

test("a list says how long it runs, and a gone id adds nothing", () => {
	// **§3.8's picker rows and §5.1's facts** (`alice · 9 tracks · 34 min`): the
	// length is resolved off the same rows the titles are, and a record the
	// library no longer names is drawn but never counted — it has no length this
	// phone can play.
	assert.equal(run_of(sunday, rows), 209.4, "121.4 + 88 s, the rows' own durations");
	assert.equal(run_of({ ...sunday, tracks: [...sunday.tracks, "gone"] }, rows), 209.4);
	assert.equal(run_of(sunday, []), 0, "no rows, nothing measured");
});

test("who made a list is the fold's creator, not the last hand to touch it", () => {
	// **§4.4's *who made it*** (audit row 16): the read shape carries the winning
	// change's hand (`author`) *and* the hand that created the list (`creator`);
	// a list bob reordered is still anna's list, and a fold that predates the
	// field still says whose hand is on it.
	assert.equal(who_of({ creator: "anna", author: "bob" }), "anna");
	assert.equal(who_of({ author: "bob" }), "bob");
	assert.equal(who_of({}), "Unknown");
});

test("a rename is one change with the same id and tracks", () => {
	// **§4.4's *rename it*** (audit row 5): the page's or the row's name field is
	// the box's one change shape with another name — and a blank name is refused
	// here, because the box refuses it there and a form is not the place to find
	// that out.
	assert.deepEqual(renamed(sunday, "  Sunday best  ", 44), {
		id: "anna/sunday",
		name: "Sunday best",
		tracks: ["babab_dabad", "babab_dabab"],
		at: 44,
	});
	assert.equal(renamed(sunday, "   ", 44), null, "a blank name is no rename");
});

test("a refusal is a reason, not an HTTP status line", () => {
	// **§5.3's refused write** (audit row 9): the door's errors arrive as
	// `400 A playlist needs a name (…)`, and a status code is not a sentence a
	// person reads. The status goes; the reason stays for the wrapper to say.
	assert.equal(
		reason_of("400 A playlist needs a name (only a delete may leave it empty)."),
		"A playlist needs a name (only a delete may leave it empty)",
	);
	assert.equal(reason_of("The playlists didn't answer."), "The playlists didn't answer");
	assert.equal(reason_of(""), "");
});

test("a playlist queues as slice 1's album, without the tracks that are gone", () => {
	const queueable = album_of({ ...sunday, tracks: [...sunday.tracks, "gone"] }, rows);
	assert.equal(queueable.key, "playlist:anna/sunday");
	assert.equal(queueable.title, "Sunday");
	assert.equal(queueable.artist, "anna", "the queue's own two words are still the list's");
	assert.deepEqual(
		queueable.tracks.map(({ id, title }) => ({ id, title })),
		[
			{ id: "babab_dabad", title: "First" },
			{ id: "babab_dabab", title: "Second" },
		],
	);
	// **each record carries its own tags** (§3.9): the queue used to know only
	// `{id, title}`, so a playlist's bar read `Sunday · anna` — the list's name and
	// its author — where the record says *The Fame · Lady Gaga*. The shape does not
	// change; the per-track fields grow (`@stores/queue`'s header).
	assert.deepEqual(
		queueable.tracks.map(({ artist, album, duration }) => ({ artist, album, duration })),
		[
			{ artist: "Lady Gaga", album: "The Fame", duration: 121.4 },
			{ artist: "Lady Gaga", album: "The Fame", duration: 88 },
		],
	);
	assert.deepEqual(album_of(sunday, []).tracks, [], "no rows, nothing to play");
});

test("the family's lists are said as facts, not as a sorting rule (row 12)", () => {
	// **§3.5's lede** — the family's three facts from the fold the tab holds:
	// the lists, the records they carry, and the length this phone can play
	// (`run_of` skips an id the library no longer names).
	const monday = { id: "bob/monday", name: "Monday", author: "bob", tracks: ["babab_dabad", "gone"] };
	assert.equal(
		family_said([sunday, monday], rows),
		"The family's lists — 2 lists, 4 tracks, 6 min.",
	);
	// nothing measured drops the clock rather than saying `0 min`; an empty
	// family is a fact too
	assert.equal(family_said([sunday], []), "The family's lists — 1 list, 2 tracks.");
	assert.equal(family_said([], rows), "The family's lists — 0 lists, 0 tracks.");
});

test("a list's facts are whose it is, its count and its running time", () => {
	// **§4.4's *who made it, how long*** — one line on the tab's row, under the
	// page's name, and in the picker's rows.
	assert.equal(
		facts_of({ ...sunday, creator: "alice", author: "bob" }, rows),
		"alice · 2 tracks · 3 min",
		"the creator, the stored count, and the measured length",
	);
	// a list nothing measured says its two facts rather than a `0 min`
	assert.equal(facts_of({ ...sunday, creator: "alice" }, []), "alice · 2 tracks");
	// a torn list is a list and not a crash
	assert.equal(facts_of({}, []), "Unknown · 0 tracks");
});

test("a list's sleeve is its first record's album, and the blank when there is none", () => {
	const shelf = [
		{ ...album, key: "night", cover: "cover_night", tracks: album.tracks },
		{ key: "other", artist: "Other", title: "Other", cover: "cover_other", tracks: [] },
	];
	// the first record of the list resolves to the album that names it
	assert.equal(cover_of(sunday, shelf, rows), "cover_night");
	// …an album with no picture is the blank sleeve, never an invented one
	assert.equal(cover_of(sunday, [{ ...shelf[0], cover: null }], rows), null);
	// …a first record gone from the library is skipped for the next one that is
	const gone_first = { ...sunday, tracks: ["gone", "babab_dabab"] };
	assert.equal(cover_of(gone_first, shelf, rows), "cover_night");
	// …and a list with nothing the library names has no picture at all
	assert.equal(cover_of(sunday, shelf, []), null);
	assert.equal(cover_of({ tracks: [] }, shelf, rows), null);
});

test("a list page numbers its rows and skips a gone record when it plays", () => {
	// **§3.6**: a record the library no longer names is kept and drawn, and the
	// row press starts the queue at the same list `album_of` hands the player —
	// the gone id takes no place in it.
	const page = rows_of({ ...sunday, tracks: ["babab_dabad", "gone", "babab_dabab"] }, rows);
	assert.deepEqual(
		page.map((row) => [row.at, row.play, row.title]),
		[
			[0, 0, "First"],
			[1, null, "gone"],
			[2, 1, "Second"],
		],
		"the stored order, the queue's place, and the missing row in between",
	);
	assert.equal(page[1].missing, true);
	assert.deepEqual(rows_of({ tracks: [] }, rows), []);
});
