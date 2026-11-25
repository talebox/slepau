/**
 * The Artists tab, held without a DOM (`browse.js` is pure).
 *
 * The shelf is the box's (`slepau/rilti/src/shelf.rs`); these cells pin what
 * the screen folds on top of it: artists out of albums, one artist's albums in
 * title order, an artist's own sleeve, and an album's tracks numbered from
 * one with the length kurji measured.
 *
 * **The red proof this file was built with** is the fold it exists to refuse:
 * grouping by album title alone (or by the first tag that is not the artist)
 * merges “Night Ferry” and “Paper Sun” — two albums of one artist — into one
 * artist with both sleeves, and `an_artist_is_its_albums_own_tag` fails by
 * name.
 */
import test from "node:test";
import assert from "node:assert/strict";

import {
	UNKNOWN,
	album_by_track,
	album_of,
	albums_said,
	artist_name,
	artist_of,
	artists_of,
	artists_said,
	length_of,
	length_said,
	at_of,
	time_said,
	tracks_of,
} from "./browse.js";

const night = {
	key: '["Mira Vane","Night Ferry"]',
	artist: "Mira Vane",
	title: "Night Ferry",
	cover: "babab_dabab",
	tracks: [
		{ id: "babab_dabab", title: "Windward", duration: 121.4 },
		{ id: "babab_dabad", title: "Slack Tide", duration: 88 },
	],
};

const paper = {
	key: '["Mira Vane","Paper Sun"]',
	artist: "Mira Vane",
	title: "Paper Sun",
	cover: null,
	tracks: [{ id: "losab_barub", title: "Tin Roof" }],
};

const fame = {
	key: '["","The Fame"]',
	artist: "",
	title: "The Fame",
	cover: "todag_hasil",
	tracks: [{ id: "todag_hasil", title: "First" }],
};

const shelf = [night, paper, fame];

test("an artist is its albums' own tag, and the artists are in name order", () => {
	const artists = artists_of(shelf);
	assert.deepEqual(
		artists.map((entry) => entry.artist),
		["", "Mira Vane"],
		"the blank tag is its own bucket, and the order is the tags'",
	);
	assert.equal(artists[0].name, UNKNOWN, "the blank bucket says what it is");
	assert.equal(artist_name("Mira Vane"), "Mira Vane");
	assert.equal(artists[1].name, "Mira Vane");
	assert.deepEqual(
		artists[1].albums.map((album) => album.title),
		["Night Ferry", "Paper Sun"],
		"one artist with two albums is two albums, not one",
	);
	assert.deepEqual(artists[0].albums.map((album) => album.title), ["The Fame"]);
	assert.equal(artists[1].tracks, 3, "the artist's own track count");
});

test("an artist's sleeve is one of its own albums'", () => {
	const [, mira] = artists_of(shelf);
	assert.equal(mira.cover, "babab_dabab", "the first album by title that has a picture");
	// The first album by title that has *no* picture is skipped, not the
	// whole artist refused a sleeve.
	const [blank] = artists_of([
		{ ...paper, title: "A Paper Sun" },
		{ ...night, title: "Z Night Ferry" },
	]);
	assert.equal(blank.cover, "babab_dabab");
	assert.equal(artists_of([paper])[0].cover, null, "no picture anywhere, no sleeve");
});

test("the album-title order is the fold's, not the answer's", () => {
	const shuffled = [paper, night, fame];
	assert.deepEqual(
		artists_of(shuffled)
			.find((entry) => entry.artist === "Mira Vane")
			.albums.map((a) => a.title),
		["Night Ferry", "Paper Sun"],
		"the same albums, handed over backwards, are the same artist",
	);
	assert.deepEqual(artists_of([]), [], "an empty shelf is no artists");
	assert.deepEqual(artists_of(undefined), [], "a torn shelf is no artists");
});

test("the drill asks for the tag it tapped, and a gone tag answers nothing", () => {
	assert.equal(artist_of(shelf, "Mira Vane").albums.length, 2);
	assert.equal(artist_of(shelf, "").name, UNKNOWN);
	assert.equal(artist_of(shelf, "Nobody"), undefined);
	assert.equal(artist_of(shelf, undefined), undefined, "no tag tapped, no artist");
	assert.equal(album_of(shelf, night.key).title, "Night Ferry");
	assert.equal(album_of(shelf, '["Mira Vane","Gone"]'), undefined);
});

test("an album is the one that names a record id", () => {
	// **§3.5/§3.6**: a list holds stored ids, and its sleeve and its row's *Go to
	// the album* need the album that names one — the shelf's own answer, never a
	// second fold.
	assert.equal(album_by_track(shelf, "babab_dabab").title, "Night Ferry");
	assert.equal(album_by_track(shelf, "losab_barub").title, "Paper Sun");
	assert.equal(album_by_track(shelf, "gone"), undefined, "a record the library no longer has");
	assert.equal(album_by_track(undefined, "babab_dabab"), undefined, "a torn shelf is no album");
});

test("an album's tracks are numbered from one, in the shelf's order", () => {
	const rows = tracks_of(night);
	assert.deepEqual(
		rows.map((track) => track.no),
		[1, 2],
	);
	assert.deepEqual(
		rows.map((track) => track.title),
		["Windward", "Slack Tide"],
		"the order is the shelf's own — the filename's",
	);
	assert.deepEqual(
		rows.map((track) => track.duration),
		[121.4, 88],
		"the length kurji measured, in seconds",
	);
	// A track the probe never measured says nothing rather than `0:00`.
	assert.equal(tracks_of(paper)[0].duration, null);
	assert.deepEqual(tracks_of({}), [], "an album with no tracks is no rows");
});

test("the artists level says its count in the one plural it has", () => {
	assert.equal(albums_said(0), "0 albums");
	assert.equal(albums_said(1), "1 album");
	assert.equal(albums_said(2), "2 albums");
	// …and the places row's *Artists* lens says the artists (§3.0, §7 C14)
	assert.equal(artists_said(1), "1 artist");
	assert.equal(artists_said(2), "2 artists");
});

test("an album says how long it runs, in the words a sleeve uses", () => {
	// 121.4 + 88 s = 3 min 29 s
	assert.equal(length_of(night), 209.4);
	assert.equal(length_said(night), "3 min");
	// a track kurji never measured adds nothing rather than zero
	assert.equal(length_said(paper), "", "nothing measured, no clock at all");
	assert.equal(length_said({ tracks: [] }), "");
	assert.equal(length_said({}), "");

	// **A short album is not `0 min`** (audit row 10): the seeded lane's own
	// two-second records read *Mira Vane · 9 tracks · 0 min* on the rail and the
	// album header, which is a wrong number; under a minute the honest fact is
	// `<1 min`.
	assert.equal(length_said({ tracks: [{ duration: 2 }] }), "<1 min");
	assert.equal(time_said(29), "<1 min", "a length that rounds to zero is a length");
	assert.equal(time_said(30), "1 min", "…and half a minute is the first minute");

	// …and an album past the hour says both halves of it.
	const long = { tracks: [{ duration: 3_600 }, { duration: 800 }] };
	assert.equal(length_said(long), "1 h 13");
});

test("an artist carries its own running time for the header's facts", () => {
	// **§3.3's `8 albums · 44 tracks · 5 h 12 min`** (audit row 17): the
	// artist's length is the sum of its albums' measured durations, so the header
	// is one line over what the page holds and not a second fold.
	const [blank] = artists_of([
		{ ...night, artist: "", title: "Night Ferry" },
		{ ...night, artist: "", title: "Paper Sun", tracks: [{ id: "x", title: "Tin", duration: 88 }] },
	]);
	assert.equal(blank.seconds, 209.4 + 88, "the two albums' lengths, summed");
	assert.equal(time_said(blank.seconds), "5 min");
	assert.equal(artists_of([paper])[0].seconds, 0, "nothing measured is nothing added");
});

test("a flat row's press starts the queue at that record, not the album's first", () => {
	// **The one arithmetic the flat list needs** (`docs/ui/rilti.md` §3.2b,
	// overturned 2026-12-02: *tap a track, it plays*): the row is a
	// `(album, track)` pair, and `begin_at(album, at_of(album, track))` is the
	// album page's own road. A record in the middle of an album must land on its
	// own index — a press that started the album would be the *first* track, the
	// owner's complaint in one line.
	assert.equal(at_of(night, night.tracks[1]), 1, "Slack Tide is the album's second record");
	assert.equal(at_of(night, night.tracks[0]), 0);
	// the pair survives a copy the search fold made: the record is the id the
	// album names, never the object's identity
	assert.equal(at_of(night, { id: "babab_dabad", title: "Slack Tide" }), 1);
	// …and a record the album no longer names begins the album rather than
	// handing `begin_at` a -1 to clamp
	assert.equal(at_of(night, { id: "gone_gone_gone" }), 0);
	assert.equal(at_of({ tracks: [] }, { id: "x" }), 0);
});
