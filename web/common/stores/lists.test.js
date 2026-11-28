/**
 * **The list's sleeve** (`@stores/lists`): one record id per list, one URL per
 * list per page, and a blank that is an answer.
 *
 * The room's row wears a list's picture (`Screens.svelte`'s `rest_cover`), and a
 * row repaints on every turn of the room's one-second clock — so the two things
 * this file is about are *the field survives the read* (`album_items` used to
 * drop the shelf's `cover`) and *the cache never asks twice*, a MISS included.
 *
 * No server: the shelf is the seam the app backs at boot (`back_shelf`), so each
 * cell hands it one album and counts the reads; the playlist's own door is
 * `globalThis.fetch`, stubbed the way `facts.test.js` stubs it. Each cell names
 * its own list — the store's cache is the page session's, exactly as it is in a
 * browser.
 *
 * **A reel is not here**: its items come from a chunk *note* over the socket
 * (`note_of`), and a test that dials is not a test. Its sleeve is the note's own
 * first slide (`albums.js::parse_album`'s `cover`), which the album and playlist
 * cells below cover as far as the cache is concerned.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { get } from "svelte/store";

const { back_shelf, forget_list, items_of, list_cover_of, list_covers$ } = await import(
	"./lists.js"
);

/** **The room's own URL, spelled out**: a list's sleeve is kurji's rung for a
 *  record id and nothing else (`@utils/media::poster_at`), and pinning the
 *  literal here is what keeps a client's key and the box's rung together. */
const poster = (id) => `/kurji/kurji/${id}?type=image/webp&max=500_2&ss=1`;

const album = (name, cover, id) => ({
	key: `Mira Vane/${name}`,
	title: name,
	artist: "Mira Vane",
	cover,
	tracks: [{ id, title: `${name} one`, duration: 180 }],
});

/** one album with a picture, one without, and the rows a playlist resolves
 *  against (`playlists.js::cover_of`'s third argument) */
const NIGHT = album("Night Ferry", "cover_night", "n1");
const PAPER = album("Paper", null, "p1");
/** the two later cells' own albums — the shelf's answer is the whole list, so a
 *  cell's album has to be on it before the cell asks */
const ODD = album("Odd", "cover_odd", "o1");
const AGAIN = album("Again", "cover_again", "a1");
const SHELF = [NIGHT, PAPER, ODD, AGAIN];

/** the shelf as the app backs it (`@stores/screens`): albums and the library
 *  rows — counted, because *one ask per list* is half of what this file holds */
let reads = 0;
let broken = false;
back_shelf(async (read) => {
	reads += 1;
	if (broken) throw "The box didn't answer.";
	return { albums: SHELF, rows: [{ id: "n1" }] };
});

/** the page's own turn: the list's read is a promise, and the fold is a
 *  synchronous read of what landed (two turns — the read, then the sleeve) */
const settle = async () => {
	for (let i = 0; i < 4; i++) await new Promise((yes) => setTimeout(yes, 0));
};

const ask = (list) => list_cover_of(list);

test("an album's items keep the shelf's own cover", async () => {
	// **the owner's defect**: `album_items` mapped the shelf's album down to the
	// four fields a bed needed, so `Album::cover` (`slepau/rilti/src/shelf.rs:59-71`,
	// the first track by filename that carries a picture) was dropped on the floor
	// and every sleeve downstream had to guess the album's art from its tracks.
	const list = await items_of({ kind: "album", source: NIGHT.key });
	assert.equal(list.cover, "cover_night", "the album's picture, as the shelf named it");
	assert.equal(list.title, "Night Ferry");
	assert.equal(list.artist, "Mira Vane");
	assert.deepEqual(list.items, [{ id: "n1", title: "Night Ferry one", artist: "Mira Vane", duration: 180 }]);
});

test("a list's sleeve is one ask per list, and a repaint asks nothing", async () => {
	// a `kind:source` nothing has asked yet: the blank is the ask's own reservation
	assert.equal(ask({ kind: "album", source: NIGHT.key }), "", "nothing landed yet, and that is not an error");
	await settle();
	const url = poster("cover_night");
	assert.equal(ask({ kind: "album", source: NIGHT.key }), url, "the record joined into the box's own rung");
	// **the repaint**: five more calls of the same list, on the same page
	const before = reads;
	for (let i = 0; i < 5; i++) assert.equal(ask({ kind: "album", source: NIGHT.key }), url);
	assert.equal(reads, before, "a repaint is a cache read, never a second ask");
	// and the caller's own copy of the cache is the same answer (`$list_covers$`)
	assert.equal(get(list_covers$).get(`album:${NIGHT.key}`), url);
});

test("a list with no picture is a blank, remembered", async () => {
	// `Album::cover` is `null` when no track carries one, and a list is allowed to
	// have no picture — the row then wears nothing rather than a torn glyph
	assert.equal(ask({ kind: "album", source: PAPER.key }), "");
	await settle();
	assert.equal(ask({ kind: "album", source: PAPER.key }), "", "no picture is the answer");
	assert.equal(get(list_covers$).has(`album:${PAPER.key}`), true, "and it is remembered as one");
	const before = reads;
	for (let i = 0; i < 5; i++) ask({ kind: "album", source: PAPER.key });
	assert.equal(reads, before, "a MISS is an answer: the shelf is not asked again");
});

test("a read that failed keeps the blank, and does not ask every second", async () => {
	// **the one place this parts from `items_of`**: a list that could not be read
	// is asked again (a bed nobody can start), while a *sleeve* is decoration — a
	// room with a box offline asking once a second is worse than a row with no
	// picture
	broken = true;
	assert.equal(ask({ kind: "album", source: ODD.key }), "");
	await settle();
	assert.equal(ask({ kind: "album", source: ODD.key }), "", "a failed read is no picture");
	broken = false;
	const before = reads;
	for (let i = 0; i < 5; i++) ask({ kind: "album", source: ODD.key });
	assert.equal(reads, before, "the blank stands in until the list is forgotten");
});

test("a forgotten list's sleeve is a new question", async () => {
	// `forget_list` is the store's one invalidation (`apps/rilti/lists.js::save`, a
	// cast naming the list again), and a sleeve belongs to the list it was drawn
	// for: the key is *deleted*, never blanked, or `list_cover_of` would read the
	// blank as this list's answer for the rest of the page's life
	assert.equal(ask({ kind: "album", source: AGAIN.key }), "");
	await settle();
	assert.equal(ask({ kind: "album", source: AGAIN.key }), poster("cover_again"));
	forget_list({ kind: "album", source: AGAIN.key });
	assert.equal(get(list_covers$).has(`album:${AGAIN.key}`), false, "the sleeve goes with the items");
	const before = reads;
	assert.equal(ask({ kind: "album", source: AGAIN.key }), "", "the next call is a new question");
	await settle();
	assert.equal(ask({ kind: "album", source: AGAIN.key }), poster("cover_again"));
	assert.equal(reads, before + 1, "and the shelf is asked again, once");
});

test("a playlist's sleeve is the album of the first record it names", async () => {
	// **`cover_of`'s fold, not a second one** (`apps/rilti/playlists.js:232-235`):
	// the picture rilti's Playlists tab draws for this list, so the room's row and
	// the rail cannot wear two pictures for one list
	globalThis.fetch = async (url) => {
		assert.match(String(url), /^\/rilti\/playlists/, "the playlist's own door, and no other");
		return {
			ok: true,
			status: 200,
			headers: { get: () => null },
			json: async () => ({ playlists: [{ id: "p9", name: "Sunday", tracks: ["n1"] }] }),
		};
	};
	const list = await items_of({ kind: "playlist", source: "playlist:p9" });
	assert.equal(list.title, "Sunday");
	assert.equal(list.cover, "cover_night", "the first stored record's album, by the shelf");
	assert.equal(ask({ kind: "playlist", source: "playlist:p9" }), "");
	await settle();
	assert.equal(ask({ kind: "playlist", source: "playlist:p9" }), poster("cover_night"));
});
