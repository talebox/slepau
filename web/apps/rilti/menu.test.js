/**
 * **What a row's `⋯` is about, and what the picker says** — `menu.js`'s cells,
 * with no DOM and no box (`docs/ui/rilti.md` §3.7–§3.8, §5.1).
 *
 * The subject is a set of track ids and two sentences; the copy is the
 * design's, verbatim, because the picker's head is the one line that says what
 * the next press would do (*Add 9 tracks from “Night Ferry” to…*). The surfaces
 * draw it (`Menu.svelte`, `Picker.svelte`) — `screens.test.js` holds their
 * markup — but the words and the ids are decided here, where a test can read
 * them without a browser.
 *
 * **The red proof this file was built with**: before §7's C2/C3 the app had no
 * `menu.js` at all — a track had exactly one act (play from here) and there
 * was no sentence anywhere that offered to put a record on a list. Every cell
 * here fails on that tree by import.
 */
import test from "node:test";
import assert from "node:assert/strict";

import {
	ON_IT,
	album_subject,
	picker_said,
	queued,
	subject_said,
	track_subject,
} from "./menu.js";

const album = {
	key: '["Mira Vane","Night Ferry"]',
	artist: "Mira Vane",
	title: "Night Ferry",
	tracks: [
		{ id: "babab_dabab", title: "Windward" },
		{ id: "babab_dabad", title: "Slack Tide" },
	],
};

test("a track's subject is the record, its album and the one id", () => {
	assert.deepEqual(track_subject(album, album.tracks[1]), {
		kind: "track",
		title: "Slack Tide",
		detail: "Night Ferry",
		ids: ["babab_dabad"],
		// **the tail's entry** (`docs/ui/rilti.md` §7 C12): *Play next* queues the
		// record itself, with the names the panel's row says — never re-found by id
		after: {
			id: "babab_dabad",
			kind: "audio",
			title: "Slack Tide",
			artist: "Mira Vane",
			album: "Night Ferry",
		},
	});
	// a track's menu has no way to *go to the album*: the rail may hand one in,
	// the album's own page may not (§3.7 — you are standing on it)
	assert.equal(track_subject(album, album.tracks[0]).go, undefined);
	// …and an album has no tail entry: a tail is records, never albums (§7 C12)
	assert.equal(album_subject(album).after, undefined);
});

test("the tail's entry is the record and the two names a row says (C12)", () => {
	// The panel's *After this* row is `Venus · ARTPOP` — the record and the album
	// it came from — and the element needs the id: one shape, built where the
	// album and the track are in hand (`queue.js::item_of` asks the same two
	// fields, one spelling of kurji's url).
	assert.deepEqual(queued({ id: "babab_dabab", title: "Venus" }, album), {
		id: "babab_dabab",
		kind: "audio",
		title: "Venus",
		artist: "Mira Vane",
		album: "Night Ferry",
	});
	// a list's row knows only what its own record carries (the album is not on
	// this page's shelf), and a record with no tags still says something
	assert.deepEqual(queued({ id: "x", title: "Tin Roof", artist: "", album: "Paper Sun" }), {
		id: "x",
		kind: "audio",
		title: "Tin Roof",
		artist: "",
		album: "Paper Sun",
	});
	// a record's own kind rides (`docs/vidni.md` §7.3): a reel's note is not audio
	assert.equal(queued({ id: "n", title: "a note", kind: "note" }).kind, "note");
});

test("an album's subject is every track, in the album's own order", () => {
	assert.deepEqual(album_subject(album), {
		kind: "album",
		title: "Night Ferry",
		detail: "Mira Vane · 2 tracks",
		ids: ["babab_dabab", "babab_dabad"],
	});
	// the blank artist tag has a name for a person (`browse.js::UNKNOWN`)
	assert.equal(album_subject({ ...album, artist: "" }).detail, "Unknown artist · 2 tracks");
	// a torn album is no ids rather than a crash
	assert.deepEqual(album_subject({ title: "Gone" }).ids, []);
});

test("the menu's subject line is the quiet one, the picker's the question", () => {
	assert.equal(subject_said(track_subject(album, album.tracks[0])), "“Windward” · Night Ferry");
	assert.equal(subject_said(album_subject(album)), "“Night Ferry” · Mira Vane · 2 tracks");
	// **the picker's head names the count when it is an album's** — the one
	// plural the screen has (`drill.js::count_said`)
	assert.equal(picker_said(track_subject(album, album.tracks[0])), "Add “Windward” to…");
	assert.equal(picker_said(album_subject(album)), "Add 2 tracks from “Night Ferry” to…");
	assert.equal(
		picker_said(album_subject({ ...album, tracks: [album.tracks[0]] })),
		"Add 1 track from “Night Ferry” to…",
		"one track is not one tracks",
	);
});

test("a list that carries the subject says so in words, not only in colour", () => {
	assert.equal(ON_IT, "on it");
});

test("a list's own ⋯ is about the list, and says whose and how many", () => {
	// **Audit row 5**: the third object C2 gives a `⋯` is a list row, and the
	// surface's subject line is the same one the rail and the album use
	// (`Lists.svelte` builds `{kind:"list", title, detail}`; §3.7's grammar).
	const list = { kind: "list", title: "Night Ferry", detail: "alice · 9 tracks" };
	assert.equal(subject_said(list), "“Night Ferry” · alice · 9 tracks");
});
