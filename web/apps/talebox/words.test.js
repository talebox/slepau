/**
 * **The two words, as one door** (`docs/ui/rilti.md` §12.1, §12.8;
 * `docs/vidni.md` §7.13) — `cue.js::words_of` holds the ladder rilti's bar, the
 * room's head and rows, and the sound pill each spelled for themselves, and the
 * owner's complaint is the reason it exists: *why isn't this title logic also
 * the same one used in rilti's player? … so many things that have different
 * answers for the same godamn thing.*
 *
 * The cells are driven, not read: the door is pure, so every rung has a case
 * with facts and the expected `{strong, faint}` — a change in the ladder is a
 * failure here and not only in the owner's eye.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

import { WORDS_SEP, words_line, words_of } from "./cue.js";
import { poster_at } from "../../common/utils/media.js";

/** a bar's channels, as `@stores/bar::bar$` folds them (only the fields here) */
const bar = (patch = {}) => ({
	device: "tv",
	name: "Kitchen",
	transport: false,
	blank: false,
	kind: "",
	still: "",
	artist: "",
	place: "",
	remote: true,
	present: null,
	loud: { name: "" },
	faint: { said: "" },
	...patch,
});

/** a screen's row, as `stage/{device}` carries it */
const row = (patch = {}) => ({ device: "tv", name: "Kitchen", bed: null, show: null, ...patch });

test("the join has one spelling, and the joined line is the door's", () => {
	assert.equal(WORDS_SEP, " · ");
	assert.equal(words_line({ strong: "Sour Candy", faint: "a picture over the music" }), "Sour Candy · a picture over the music");
	assert.equal(words_line({ strong: "Sour Candy", faint: "" }), "Sour Candy", "one word is not a join");
	assert.equal(words_line(null), "");
});

test("strong: the record's own name, then the bar's title, then the kind word", () => {
	// **the page's own tag for the record** is the first rung (the hand's queue
	// entry), and it beats the room's word and the facts door's file name
	assert.deepEqual(
		words_of({
			bar: bar({ id: "song_1", transport: true, loud: { name: "Sour Candy" } }),
			entry: { title: "Sour Candy (tag)", album: "ARTPOP", artist: "Lady Gaga" },
			name: "07 Take My Pain Away.flac",
		}).strong,
		"Sour Candy (tag)",
	);
	// then the bar's loud word (a screen's record, named by the list owner)
	assert.equal(words_of({ bar: bar({ id: "song_1", transport: true, loud: { name: "Sour Candy" } }) }).strong, "Sour Candy");
	// then the facts door's name for a record the bar could not name
	assert.equal(
		words_of({ bar: bar({ id: "song_1", transport: true }), name: "morning_song.wav" }).strong,
		"morning_song.wav",
	);
	// then the kind word — a record nothing else can name is still *something*
	assert.equal(words_of({ bar: bar({ id: "song_1", transport: true, kind: "audio" }) }).strong, "a sound");
	assert.equal(words_of({}).strong, "", "nothing to name is no word");
});

test("strong: an id is a handle, never glass", () => {
	// a record id handed in as a "name" falls through to the next rung
	assert.equal(words_of({ bar: bar({ id: "song_1", transport: true, loud: { name: "song_1" }, kind: "audio" }) }).strong, "a sound");
	assert.equal(words_of({ bar: bar({ id: "song_1", transport: true }), name: "song_1", kind: "audio" }).strong, "a sound");
	assert.equal(words_of({ title: "ganud_navuv_nohok_fosug", id: "ganud_navuv_nohok_fosug", kind: "audio" }).strong, "a sound");
	// a device id is a handle too: the landing bar's name is the device until a
	// hand gives the screen one (`docs/vidni.md` §7.13)
	assert.equal(
		words_of({ bar: bar({ id: "", name: "babab-dabab", device: "babab-dabab", pose: "landing" }), pose: "landing" }).strong,
		"",
		"a screen with no given name is never its device id",
	);
	// …and a name a hand *did* give is glass
	assert.equal(words_of({ bar: bar({ id: "", name: "Kitchen", device: "babab-dabab" }) }).strong, "Kitchen");
});

test("strong: a film's own name, never the paused bed's word", () => {
	// `bar.title` under a film is the bed's (the echo carries the bed's item), so
	// the door skips it: the film's name is the facts door's (`§12.4.5`)
	const film = bar({
		id: "film_1",
		film: true,
		over_kind: "video",
		transport: true,
		loud: { name: "Sour Candy" },
		faint: { said: "the music, paused" },
	});
	assert.equal(words_of({ bar: film }).strong, "a video", "a film the page cannot name is a video, never the song under it");
	assert.equal(words_of({ bar: film, name: "Aurora" }).strong, "Aurora");
	assert.equal(words_of({ bar: film, name: "Aurora" }).faint, "the music, paused", "and the faint line is the other channel's");
});

test("strong: a row names what it holds, and a still is shown by its phrase", () => {
	// **a bed**: the item's resolved word (the list owner's)
	assert.equal(
		words_of({
			row: row({ bed: { kind: "album", source: "kurji:x", index: 1 } }),
			words: { title: "Sour Candy", by: "Lady Gaga", place: "2 of 9" },
		}).strong,
		"Sour Candy",
	);
	// **a still over a stopped room** is *shown*, never named (§12.4.6): its
	// uploaded file name is not a title, and the phrase carries the whole of it —
	// the same word rilti's bar and the cast card say
	assert.equal(
		words_of({ row: row({ show: { record: "pic_1", kind: "raster" } }), words: { title: "tavla_f953e2a2.png" } }).strong,
		"a picture on the screen",
	);
	assert.equal(
		words_of({ row: row({ show: { record: "note_1", kind: "note" } }), words: { title: "tavla_f953e2a2.png" } }).strong,
		"a note on the screen",
	);
	// **a still over a playing bed** keeps the bed's name: the bed is loud
	assert.equal(
		words_of({
			row: row({ bed: { record: "song_1", kind: "audio", playing: true }, show: { record: "pic_1", kind: "raster" } }),
			words: { title: "Sour Candy" },
		}).strong,
		"Sour Candy",
	);
	// **a reel's item is named by its list** (§12.8), not by its kind
	assert.equal(
		words_of({ row: row({ show: { record: "pic_1", kind: "raster", list: { kind: "reel", source: "album:x" } } }), words: { title: "Hall" } }).strong,
		"Hall",
	);
	// …and a row with nothing to name falls to the kind word
	assert.equal(words_of({ row: row({ bed: { record: "song_1", kind: "audio" } }) }).strong, "a sound");
});

test("faint: the screen's name, the other channel's phrase, then the facts", () => {
	// **what is happening, then what is it, then who** — the room's order, the
	// door's one join: a picture over the music is the row's news, the list says
	// who it is by, the place says where in it
	assert.deepEqual(
		words_of({
			row: row({ bed: { kind: "album", source: "kurji:x", index: 1 }, show: { record: "pic_1", kind: "raster" } }),
			words: { title: "Sour Candy", by: "Night Ferry", place: "2 of 9" },
			screen: "Kitchen",
			held: "held by ruben",
		}).faint,
		"Kitchen · a picture over the music · Night Ferry · 2 of 9 · held by ruben",
	);
	// a bar draws the same other-channel phrase, and its own `faint.said` is the
	// state word when nothing is up (§12.4.13)
	assert.equal(
		words_of({ bar: bar({ transport: true, id: "song_1", loud: { name: "Sour Candy" }, faint: { said: "a picture over the music" } }) }).faint,
		"a picture over the music",
	);
	assert.equal(
		words_of({ bar: bar({ transport: false, loud: { name: "a picture on the screen" }, faint: { said: "nothing playing" } }) }).faint,
		"nothing playing",
	);
	// a still over a stopped room says both words the design gives it
	const still = words_of({ row: row({ show: { record: "pic_1", kind: "raster" } }), screen: "Kitchen" });
	assert.equal(still.strong, "a picture on the screen");
	assert.equal(still.faint, "Kitchen · nothing playing");
	// **and its sleeve is the picture's** (the owner, 2026-11-29: *"for the picture
	// its correct for the cover to show the picture"*, §12.2): a presentation leads,
	// the bed's record is the rung after it, and a note is chunk's — blank, never the
	// bed's sleeve (`poster_of`'s own gate)
	assert.equal(still.cover, poster_at("pic_1"), "a still wears its own image");
	assert.equal(
		words_of({ row: row({ bed: { record: "song_1" }, show: { record: "pic_1", kind: "raster" } }) }).cover,
		poster_at("pic_1"),
		"a picture over music wears the picture, not the music",
	);
	assert.equal(words_of({ row: row({ bed: { record: "song_1" } }) }).cover, poster_at("song_1"), "a bed alone wears its record");
	assert.equal(words_of({ row: row({ show: { record: "note_1", kind: "note" } }) }).cover, "", "a note has no poster");
	assert.equal(words_of({ row: row() }).cover, "", "nothing to picture is no sleeve");
});

test("faint: the album·artist provenance only when nothing else is up", () => {
	// a bed alone has no other channel, so its own tags take the line — the
	// hand's queue entry first (`on_bar_of`'s local), then the element's own
	const bed = bar({ id: "song_1", transport: true, loud: { name: "Sour Candy" }, artist: "Lady Gaga" });
	assert.equal(words_of({ bar: bed }).faint, "Lady Gaga", "the bar carries the artist, never its album");
	assert.equal(
		words_of({ bar: bed, entry: { title: "Sour Candy", album: "ARTPOP", artist: "Lady Gaga" } }).faint,
		"ARTPOP · Lady Gaga",
	);
	// …and a phrase or a `by` yields the provenance: the sleeve keeps the album
	assert.equal(
		words_of({ bar: { ...bed, faint: { said: "a picture over the music" } }, entry: { title: "Sour Candy", album: "ARTPOP", artist: "Lady Gaga" } }).faint,
		"a picture over the music",
	);
	assert.equal(
		words_of({ bar: bed, entry: { album: "ARTPOP", artist: "Lady Gaga" }, by: "Night Ferry" }).faint,
		"Night Ferry",
	);
	// **a palm sound's element is its provenance only while it holds this record**
	const sound = { id: "song_1", album: "ARTPOP", artist: "Lady Gaga" };
	assert.equal(words_of({ bar: bar({ id: "song_1", transport: true, pose: "own" }), sound }).faint, "ARTPOP · Lady Gaga");
	assert.equal(
		words_of({ bar: bar({ id: "song_2", transport: true, pose: "bar" }), sound }).faint,
		"",
		"another record's tags are not this line's",
	);
});

test("faint: quiet and landing are one sentence, not a set of facts", () => {
	assert.equal(
		words_of({ bar: bar({ id: "", name: "Kitchen", pose: "quiet", blank: true, faint: { said: "home: the gear" } }), pose: "quiet" }).faint,
		"The screen went quiet.",
	);
	assert.equal(
		words_of({ bar: bar({ id: "", name: "Kitchen", pose: "landing", blank: true, faint: { said: "home: the gear" } }), pose: "landing" }).faint,
		"waiting for the screen…",
	);
	// the strong word is still the screen's given name (the sentence is the faint)
	assert.equal(
		words_of({ bar: bar({ id: "", name: "Kitchen", device: "babab-dabab", pose: "landing" }), pose: "landing" }).strong,
		"Kitchen",
	);
});

test("the door is pure: one answer twice, and no fact is rewritten", () => {
	const facts = {
		row: row({ bed: { kind: "album", source: "kurji:x", index: 1 }, show: { record: "pic_1", kind: "raster" } }),
		words: { title: "Sour Candy", by: "Night Ferry", place: "2 of 9" },
		screen: "Kitchen",
		held: "held by ruben",
	};
	const before = JSON.stringify(facts);
	const one = words_of(facts);
	const two = words_of(facts);
	assert.deepEqual(one, two, "pure: same facts, same words");
	assert.equal(JSON.stringify(facts), before, "the facts are read, never rewritten");
});
