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
	deleted_of,
	id_of,
	lists_of,
	moved,
	new_list,
	playlist_of,
	pulled,
	pushed,
	resolved,
	sort_lists,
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

	// An id the library no longer names is kept, and says so — a hand-made
	// list is never silently shortened.
	const gone = resolved({ ...sunday, tracks: [...sunday.tracks, "gone"] }, rows);
	assert.equal(gone.length, 3);
	assert.equal(gone[2].id, "gone");
	assert.equal(gone[2].missing, true);
});

test("a playlist queues as slice 1's album, without the tracks that are gone", () => {
	const queueable = album_of({ ...sunday, tracks: [...sunday.tracks, "gone"] }, rows);
	assert.equal(queueable.key, "playlist:anna/sunday");
	assert.equal(queueable.title, "Sunday");
	assert.equal(queueable.artist, "anna");
	assert.deepEqual(queueable.tracks, [
		{ id: "babab_dabad", title: "First" },
		{ id: "babab_dabab", title: "Second" },
	]);
	assert.deepEqual(album_of(sunday, []).tracks, [], "no rows, nothing to play");
});
