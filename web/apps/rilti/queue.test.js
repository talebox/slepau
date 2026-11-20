/**
 * The album queue, held without a DOM (`queue.js` is pure).
 *
 * One album, in the order the shelf gave it, played through and then over —
 * the shell's one element is a separate fact (`@stores/sound`), and this file
 * only decides which track it is handed next.
 */
import test from "node:test";
import assert from "node:assert/strict";

import {
	finished,
	item_of,
	next,
	previous,
	queue_of,
	track_of,
} from "./queue.js";

const album = {
	key: '["Lady Gaga","The Fame"]',
	artist: "Lady Gaga",
	title: "The Fame",
	cover: "babab_dabab",
	tracks: [
		{ id: "babab_dabad", title: "First" },
		{ id: "babab_dabab", title: "Second" },
		{ id: "babab_dabaf", title: "Tenth" },
	],
};

test("an album opens on its first track and plays through in order", () => {
	const first = queue_of(album);
	assert.equal(track_of(first).title, "First");

	const second = next(first);
	assert.equal(track_of(second).title, "Second");

	const third = next(second);
	assert.equal(track_of(third).title, "Tenth");

	assert.equal(next(third), null, "the album ends; it is not a station");
});

test("previous walks back and stops at the first track", () => {
	const first = queue_of(album);
	const third = next(next(first));

	assert.equal(track_of(previous(third)).title, "Second");
	assert.equal(previous(first), null, "no wrap: an album is not a ring");
});

test("a queue hands the shell one item, with kurji's bytes", () => {
	assert.deepEqual(item_of(album, album.tracks[1]), {
		id: "babab_dabab",
		src: "/kurji/kurji/babab_dabab",
		kind: "audio",
		title: "Second",
		artist: "Lady Gaga",
		album: "The Fame",
	});
});

test("played out is not merely paused", () => {
	// the element's `ended` listener leaves the clock at the duration
	assert.equal(finished({ playing: false, duration: 200, position: 200 }), true);
	// a pause mid-track keeps its place
	assert.equal(finished({ playing: false, duration: 200, position: 20 }), false);
	// still going
	assert.equal(finished({ playing: true, duration: 200, position: 3 }), false);
	// no length known yet is never "finished"
	assert.equal(finished({ playing: false, duration: 0, position: 0 }), false);
	assert.equal(finished(undefined), false);
});

test("an album with no tracks opens on nothing", () => {
	const empty = queue_of({ ...album, tracks: [] });
	assert.equal(empty.index, null);
	assert.equal(track_of(empty), undefined);
	assert.equal(next(empty), null);
	assert.equal(previous(empty), null);
});
