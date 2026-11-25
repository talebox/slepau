/**
 * **The bar's three questions, answered in one place** (`docs/vidni.md` §7.2,
 * §7.3, §7.13) — driven, not read: `@stores/bar` is a pure derivation over
 * `remote$` (the attached screen's echo), `@stores/sound` (this hand's own
 * element) and the pair that says *which screen* (`@stores/queue::attached$`
 * for the truth, `attach$` for the reading's own facts), so a cell can set them
 * and read the bar.
 *
 * The three, and why they are not one:
 *
 * - **`id`/`title`** — which record the bar *names*: a film, else a still, else
 *   the bed's own body. A screen's *name* is never a track's title.
 * - **`transport`** — is there anything a play/pause or a seek could act on: a
 *   film's own clock, or a **bed that names a body**. A still is words, not a
 *   clock: the only thing under it is the bed.
 * - **the clock** — the seconds the bar draws, and **only while `transport`**.
 *
 * Both bugs the owner reported on 2026-11-27 are one shape — a bar inheriting a
 * clock it had no right to: an idle attached screen drew `4:54` and a playhead
 * (*"it says its in the gear and after attaching it still lets me seek?"*), and a
 * picture over a stopped room drew the same (*"i've only just put a picture on
 * the screen"*).
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { get } from "svelte/store";

import { artist_lit, attach$, bar$, bar_acts, lit_key_of, mark_of, on_bar_of, remote$, route_bar } from "./bar.js";
// the roster's fold, through the module's own namespace: a cell about a name
// `bar.js` does not yet export fails as *that* cell ("not a function"), never
// as the file's import.
import * as bar_all from "./bar.js";
import { attached$ } from "./queue.js";
import { back_shelf, forget_list } from "./lists.js";
import { sound } from "./sound.js";
import { attach_row } from "../../apps/talebox/cue.js";

/** the bar as it stands, without touching what stands — the new shape has two
 *  writers (`attached$` for *which screen*, `attach$` for the reading's facts),
 *  and a case about the pair cannot set them with a helper that erases both */
const bar_now = () => {
	let seen = null;
	const stop = bar$.subscribe((v) => (seen = v));
	stop();
	return seen;
};

/** the bar, once, for one echo, one attachment and one truth for which screen */
const bar_of = (echo, attach = {}) => {
	// **two writes, the way life makes them** (`@stores/screens::attach`): the
	// screen first (`attached$`, `bar.js` clears the facts when it empties), then
	// the reading's facts about it
	attached$.set(attach.attached || null);
	attach$.set({ attached: "", name: "", quiet: false, taken_at: 0, held_by: "", held_at: 0, ...attach });
	remote$.set(echo);
	return bar_now();
};

/** an attached screen's echo, with only what a case cares about */
const echo = (patch = {}) => ({
	device: "tv",
	name: "TV",
	id: "",
	kind: "",
	title: "",
	place: "",
	position: 0,
	duration: 0,
	playing: false,
	present: null,
	home: "gear",
	error: "",
	...patch,
});

test("a screen holding nothing: no body, no transport, and the stale clock is not the bar's", () => {
	// the row the screen stopped writing: a last second it never cleared
	const bar = bar_of(echo({ position: 294, duration: 294 }));
	assert.equal(bar.id, "", "nothing is named");
	assert.equal(bar.blank, true, "the bar knows it is a screen's nothing");
	assert.equal(bar.transport, false, "nothing to press");
	assert.equal(bar.position, 0, "4:54 was a sample of a screen that went quiet");
	assert.equal(bar.duration, 0);
	assert.equal(bar.playing, false);
	assert.equal(bar.title, "", "a screen's name is not a track's title");
	assert.equal(bar.under, "");
	assert.equal(bar.name, "TV", "…the screen is still named, as *where*");
	assert.equal(bar.place, "");
	assert.equal(bar.cover, "", "nothing to draw a sleeve of");
	// **the two channels** (§12.4.10): the loud line is the screen's name and the
	// faint line is where it rests — never the other way round
	assert.equal(bar.loud.name, "TV");
	assert.equal(bar.faint.said, "home: the gear");
	assert.equal(bar.faint.act, "", "nothing is up, nothing to take down");
});

test("a picture over a stopped room: words, no clock, no seek", () => {
	const bar = bar_of(echo({ present: { record: "pic_1", kind: "raster", at: Date.now(), position: 0 } }));
	// **a still is never the bar's `id`** (§12.1, B1): the id is the transport's
	// record, and a picture has no clock — nothing is numbered, nothing is marked
	assert.equal(bar.id, "", "a still with no bed under it names no transport's record");
	assert.equal(bar.blank, false, "there *is* something up — it is just not a clock");
	assert.equal(bar.transport, false, "a still has no transport of its own");
	assert.equal(bar.position, 0);
	assert.equal(bar.duration, 0);
	assert.equal(bar.film, false);
	// **the loud line is the phrase** (§12.4.6): shown, not named — the uploaded
	// file name is nowhere, and the bed's channel is empty
	assert.equal(bar.loud.name, "a picture on the screen");
	assert.equal(bar.faint.said, "nothing playing");
	assert.equal(bar.faint.kind, "raster", "what the sleeve is drawn of");
	assert.equal(bar.faint.act, "Take the picture down", "one act where a dismiss can act");
	// **the picture itself, at kurji's own rung** — a sleeve identifies a record
	// faster than its name ever did (the owner: *"can't we just pull the cover/image
	// whatever from kurji"*)
	assert.match(bar.cover, /^\/kurji\/kurji\/pic_1\?type=image\/webp&max=/);
});

test("a picture over a playing bed: the words are the song's, the picture is the faint line", () => {
	const bar = bar_of(
		echo({
			id: "song_1",
			kind: "audio",
			title: "Breakwater",
			playing: true,
			position: 12,
			duration: 200,
			present: { record: "pic_1", kind: "raster", at: Date.now() },
		}),
	);
	// **the song is loud** (§12.2, Q8): the transport and the clock are its, so the
	// loudest word is the one the buttons act on — the owner's screenshot, honest
	assert.equal(bar.id, "song_1", "the bar's id is the transport's record, never the picture's");
	assert.equal(bar.title, "Breakwater", "the song's own word is the loud line");
	assert.equal(bar.loud.clock.position, 12);
	assert.equal(bar.loud.clock.duration, 200);
	assert.equal(bar.loud.playing, true);
	assert.equal(bar.transport, true, "the music under it is still the bed's to pause");
	// **the picture is shown, said, never named** (Q10): the phrase is the faint
	// line, the sleeve is the picture's, and the act is one ✕
	assert.equal(bar.faint.said, "a picture over the music");
	assert.equal(bar.faint.kind, "raster");
	assert.equal(bar.faint.act, "Take the picture down");
	assert.match(bar.cover, /^\/kurji\/kurji\/pic_1\?/);
});

test("the two channels: one row per state §12.4 draws", () => {
	// **The rule** (§12.1): the loud line is the channel the clock and the
	// transport belong to; the faint line is the other channel. One named table,
	// so a state the design drew and the fold does not is a red cell here rather
	// than a hole in a surface (`common/stores/bar.test.js`'s house shape).
	const at = Date.now();
	const rows = [
		{
			what: "a bed, playing",
			echo: { id: "song_1", kind: "audio", title: "Sour Candy", playing: true, position: 47, duration: 158, place: "1 of 6", session: "album:k" },
			want: { loud: "Sour Candy", said: "", transport: true, id: "song_1", act: "", film: false, place: "1 of 6" },
		},
		{
			what: "a bed, paused",
			echo: { id: "song_1", kind: "audio", title: "Sour Candy", playing: false, position: 47, duration: 158 },
			want: { loud: "Sour Candy", said: "", transport: true, id: "song_1", act: "" },
		},
		{
			what: "a picture over a playing bed",
			echo: { id: "song_1", kind: "audio", title: "Sour Candy", playing: true, position: 12, duration: 200, place: "1 of 6", present: { record: "pic_1", kind: "raster", at } },
			want: { loud: "Sour Candy", said: "a picture over the music", transport: true, id: "song_1", act: "Take the picture down", kind: "raster", place: "1 of 6" },
		},
		{
			what: "a note over a playing bed",
			echo: { id: "song_1", kind: "audio", title: "Sour Candy", playing: true, position: 12, duration: 200, present: { record: "note_1", kind: "note", at } },
			want: { loud: "Sour Candy", said: "a note over the music", act: "Take the note down", kind: "note" },
		},
		{
			what: "a slideshow presented over a playing bed",
			echo: { id: "song_1", kind: "audio", title: "Sour Candy", playing: true, present: { record: "reel_1", kind: "reel", at } },
			want: { loud: "Sour Candy", said: "a slideshow over the music", act: "Take the slideshow down", kind: "reel" },
		},
		{
			what: "a film over a bed",
			echo: { id: "song_1", kind: "audio", playing: false, position: 40, present: { record: "film_1", kind: "video", playing: true, position: 7, duration: 90, at } },
			want: { loud: "", id: "film_1", said: "the music, paused", film: true, transport: true, act: "Take the video down", place: "" },
		},
		{
			what: "a film over nothing",
			echo: { present: { record: "film_1", kind: "video", playing: true, position: 7, duration: 90, at } },
			want: { loud: "", id: "film_1", said: "nothing playing", film: true, transport: true },
		},
		{
			what: "a still over nothing (a cast over a stopped or empty bed)",
			echo: { present: { record: "pic_1", kind: "raster", at } },
			want: { loud: "a picture on the screen", id: "", said: "nothing playing", transport: false, act: "Take the picture down", blank: false },
		},
		{
			what: "a pinned picture (the show is the idle)",
			echo: { home: { record: "pic_1", kind: "raster" }, present: { record: "pic_1", kind: "raster", at } },
			want: { loud: "a picture on the screen", act: "", said: "nothing playing" },
		},
		{
			what: "a screen at its gear",
			echo: {},
			want: { loud: "TV", id: "", said: "home: the gear", blank: true, transport: false, act: "" },
		},
		{
			what: "a slideshow as the bed (a reel: a list whose kind has no clock)",
			echo: { id: "pic_9", kind: "raster", title: "Hall", place: "2 of 5", session: "reel:album:x", playing: true },
			want: { loud: "Hall", said: "a slideshow", transport: false, id: "pic_9", place: "2 of 5", act: "", blank: false },
		},
	];
	for (const row of rows) {
		const bar = bar_of(echo(row.echo), { attached: "tv", name: "TV" });
		const got = {
			loud: bar.loud.name,
			said: bar.faint.said,
			kind: bar.faint.kind,
			act: bar.faint.act,
			transport: bar.transport,
			id: bar.id,
			film: bar.film,
			place: bar.place,
			blank: bar.blank,
		};
		for (const [key, want] of Object.entries(row.want))
			assert.deepEqual(got[key], want, `${row.what}: ${key}`);
	}
});

test("a film owns the clock and the transport whatever the bed is doing", () => {
	const bar = bar_of(
		echo({
			id: "song_1",
			kind: "audio",
			playing: false,
			position: 40,
			duration: 200,
			present: { record: "film_1", kind: "video", playing: true, position: 7, duration: 90 },
		}),
	);
	assert.equal(bar.film, true);
	assert.equal(bar.id, "film_1");
	assert.equal(bar.transport, true);
	assert.equal(bar.position, 7, "the film's own second, not the paused bed's 40");
	assert.equal(bar.place, "", "a film has no album place — the bed is paused under it");
	assert.equal(bar.duration, 90);
	assert.equal(bar.playing, true);
});

test("a film paused on the screen is still its own transport", () => {
	const bar = bar_of(
		echo({ present: { record: "film_1", kind: "video", playing: false, position: 30, duration: 90 } }),
	);
	assert.equal(bar.film, true);
	assert.equal(bar.transport, true, "a paused film is one press from playing");
	assert.equal(bar.playing, false);
	assert.equal(bar.position, 30);
});

test("the bed alone: a record names itself and the row's own title rides it", () => {
	const bar = bar_of(echo({ id: "song_1", kind: "audio", title: "Breakwater", playing: true, position: 64 }));
	assert.equal(bar.id, "song_1");
	assert.equal(bar.transport, true);
	assert.equal(bar.title, "Breakwater", "the caller's title, when the echo has one");
	assert.equal(bar.playing, true);
	assert.equal(bar.position, 64);
	assert.match(bar.cover, /^\/kurji\/kurji\/song_1\?/);
});

test("a note over a stopped room is words: chunk's id is no bar's body, and the phrase is the loud line", () => {
	const bar = bar_of(echo({ present: { record: "note_1", kind: "note", at: Date.now() } }));
	assert.equal(bar.id, "", "a note's words are drawn by the screen, not by this bar");
	assert.equal(bar.transport, false);
	assert.equal(bar.blank, false, "a note *is* something up — it is just not a clock");
	assert.equal(bar.loud.name, "a note on the screen");
	assert.equal(bar.faint.said, "nothing playing");
	assert.equal(bar.faint.act, "Take the note down");
	assert.equal(bar.cover, "", "a note is chunk's record: no picture at kurji's door, so the blank");
});

test("detached, the bar is this hand's own element and always a transport", () => {
	remote$.set(null);
	sound.set({ id: "own_1", src: "/kurji/kurji/own_1", title: "Own", playing: true, position: 3, duration: 30 });
	let seen = null;
	const stop = bar$.subscribe((v) => (seen = v));
	stop();
	assert.equal(seen.remote, false);
	assert.equal(seen.id, "own_1");
	assert.equal(seen.transport, true);
	assert.equal(seen.blank, false);
	assert.equal(seen.position, 3);
	assert.equal(seen.playing, true);
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
});

test("the bar knows the attachment's own pose — and never lends the palm's song while attached", () => {
	// **`landing`**: a screen picked a beat ago, its first echo not landed. The
	// bar is about the screen — its name, no body of the palm's — and it says so
	// (the owner: the room drew its own last track under a screen it had just
	// been sent to)
	const landing = bar_of(null, { attached: "kitchen", name: "Kitchen" });
	assert.equal(landing.pose, "landing");
	assert.equal(landing.remote, false);
	assert.equal(landing.device, "kitchen", "the screen is named…");
	assert.equal(landing.name, "Kitchen");
	assert.equal(landing.id, "", "…and no record of the palm's is lent to it");
	assert.equal(landing.src, "");
	assert.equal(landing.transport, false, "nothing to press at a screen with no reading");
	// **`quiet`**: the screen went under the hand — the same nothing, and the only
	// sentence is the claim's (`cue.js::QUIET_SAID`, drawn by the surface)
	const quiet = bar_of(null, { attached: "kitchen", name: "Kitchen", quiet: true });
	assert.equal(quiet.pose, "quiet");
	assert.equal(quiet.transport, false);
	// **`bar`**: the echo stands, and the pose is the reading's
	const read = bar_of(echo({ id: "song_1", kind: "audio", playing: true }), {
		attached: "kitchen",
		name: "Kitchen",
	});
	assert.equal(read.pose, "bar");
	// **`own`**: detached, this hand's element — and now the *palm's* own body is
	// named, which is what a quiet screen's one press resumes
	sound.set({ id: "own_1", src: "/kurji/kurji/own_1", title: "Own", playing: false, position: 0, duration: 30 });
	const own = bar_of(null, {});
	assert.equal(own.pose, "own");
	assert.equal(own.palm, true, "the hand's own element is still there to play");
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
	// **the two sentences that outlive the reading** (§7.4): a takeover and a hold
	// are clocks, and they expire with authority — no timer, one comparison
	const took = bar_of(null, { taken_at: Date.now() });
	assert.equal(took.taken, true);
	assert.equal(bar_of(null, { taken_at: Date.now() - 31 * 60_000 }).taken, false, "a day-old take is not news");
	const held = bar_of(null, { held_by: "tablet", held_at: Date.now() });
	assert.equal(held.held_by, "tablet");
	assert.equal(bar_of(null, { held_by: "tablet", held_at: Date.now() - 31 * 60_000 }).held_by, "");
});

test("one truth for which screen: a bar cannot outlive it, and the door row agrees", () => {
	// **the owner's report, 2026-11-28**: *take it with me* let go of the screen
	// (`attached$` → `null`) and the room and home drew *detached* while rilti's
	// bar still read the screen — pose `landing` (*"waiting for the screen…"* and
	// the screen's name) and a door row that said *Attach*. One truth for which
	// screen: `attached$` alone, `attach$` the reading's facts — driven here the
	// way `@stores/queue::take` drives it, with the facts written behind
	// `attach$`'s back and no wire in the path at all.
	const row = {
		device: "kitchen",
		name: "Kitchen",
		at: Date.now(),
		bed: { kind: "album", source: "k", index: 0, playing: true, at: Date.now() },
	};
	// attached, as `@stores/screens::attach` writes the pair (facts first, then
	// the truth — the order `attach` makes them in)
	attach$.set({ attached: "kitchen", name: "Kitchen", quiet: false, taken_at: 0, held_by: "", held_at: 0 });
	attached$.set("kitchen");
	remote$.set(null);
	assert.equal(bar_now().pose, "landing");
	assert.equal(bar_now().name, "Kitchen");
	assert.equal(attach_row([row], String(get(attached$) ?? "")).act, "detach", "the row is the let-go while the hand is on it");

	// **the let-go**: the truth, alone — and the bar, the facts and the row go
	// with it or they do not agree about one screen
	attached$.set(null);
	const gone = bar_now();
	assert.equal(gone.pose, "own", "the bar is the hand's own again — never `landing` for a screen it left");
	assert.equal(gone.name, "", "…and no screen's name is left on it");
	assert.equal(gone.device, "");
	assert.equal(get(attach$).attached, "", "the reading's facts name no screen either");
	const door = attach_row([row], String(get(attached$) ?? ""));
	assert.equal(door.act, "attach", "the row says attach to the screen that is still playing");
	assert.equal(door.say, "Attach to Kitchen");

	// **the reverse**: the facts cannot lend a screen the truth does not name (a
	// half-applied pair — the reading of another screen entirely)
	attached$.set("kitchen");
	attach$.set({ attached: "tv", name: "Tv", quiet: false, taken_at: 0, held_by: "", held_at: 0 });
	remote$.set(null);
	assert.equal(bar_now().pose, "landing", "attached, with no reading that is this screen's");
	assert.equal(bar_now().name, "kitchen", "the device id, not the other screen's name");
	assert.notEqual(bar_now().name, "Tv", "a stale name from another screen is not this attachment's");
	// …and the reading that *does* name it is the bar's
	remote$.set(echo({ device: "kitchen", name: "Kitchen" }));
	assert.equal(bar_now().pose, "bar");
	assert.equal(bar_now().name, "Kitchen");
	remote$.set(null);
	attached$.set(null);
});

// ── the record the bar is on, and the name it says ─────────────────────────

/** the hand's queue, in the shape `@stores/queue` documents — a playlist whose
 *  records carry their own tags (`playlists.js::album_of`, after the defect that
 *  left them `{id, title}`) */
const queue = {
	kind: "playlist",
	key: "playlist:anna/favorites",
	title: "Favorites",
	artist: "rubend",
	tracks: [
		{ id: "t1", title: "Who Can Save Me Now?", artist: "The Pretty Reckless", album: "Burnout" },
		{ id: "t2", title: "Take My Pain Away", artist: "The Pretty Reckless", album: "Burnout" },
		{ id: "t3", title: "Hate You So Much", artist: "The Pretty Reckless", album: "Burnout" },
	],
	after: [],
	index: 0,
};

/** this hand's element, holding a record of the queue */
const element = (patch = {}) => {
	sound.set({
		id: "t1",
		src: "/kurji/kurji/t1",
		title: "Who Can Save Me Now?",
		playing: false,
		position: 0,
		duration: 200,
		...patch,
	});
	return get(sound);
};

/** one screen's echo, in the session a cast playlist is */
const cast_echo = (id, index, place) =>
	echo({
		id,
		kind: "audio",
		playing: true,
		position: 5,
		duration: 189,
		session: "playlist:playlist:anna/favorites",
		index,
		of: 3,
		place,
	});

/** the bar for an echo, with this hand attached to it */
const cast = (id, index, place) =>
	bar_of(cast_echo(id, index, place), { attached: "tv", name: "TV" });

test("the record the bar is on: the room's while a cast stands, the element's otherwise", () => {
	// **the owner's screenshot, 2026-11-30**: the list page marked row 1, the bar
	// named 7, and the screen played 3 — three currents in one moment. One fold
	// (`on_bar_of`) is what rilti's bar and its pages read now.
	const held = element({ id: "t1" });
	const room = cast("t3", 2, "3 of 3");
	// the hand's element is still on the queue's *first* record (a cast touches
	// nothing in the palm, `@stores/queue::begin_at`): the room wins
	let on = on_bar_of(room, queue, held);
	assert.equal(on.id, "t3", "the room's record, never the queue's index or the palm's stale element");
	assert.equal(on.transport, true);
	assert.equal(on.playing, true);
	assert.equal(on.session, "playlist:playlist:anna/favorites");
	assert.deepEqual(
		on.local,
		{ title: "Hate You So Much", artist: "The Pretty Reckless", album: "Burnout" },
		"the record's own tags, matched by id",
	);

	// **a skip on the screen moves the mark without a local queue change**: the
	// queue still stands on 0 and the element still holds t1
	assert.equal(queue.index, 0);
	on = on_bar_of(cast("t2", 1, "2 of 3"), queue, held);
	assert.equal(on.id, "t2");

	// **let go**: no reading, and the bar is the hand's own element again
	attached$.set(null);
	remote$.set(null);
	const own = bar_now();
	assert.equal(own.pose, "own");
	assert.equal(on_bar_of(own, queue, held).id, "t1", "the element's record, not the queue's place in the room");

	// **the element holding another record is that record**, not the queue's
	const streamed = element({ id: "kurji_1", src: "/kurji/kurji/kurji_1", title: "A stream", playing: true });
	assert.equal(on_bar_of(own, queue, streamed).id, "kurji_1");

	// **a record that played out is nothing to hold** (`@stores/queue::finished`):
	// the element keeps its last id, the bar does not wear it
	const done = element({
		id: "kurji_1",
		src: "/kurji/kurji/kurji_1",
		title: "A stream",
		ended: true,
		playing: false,
	});
	assert.equal(on_bar_of(own, queue, done), null, "the bar has nothing on it");
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
});

test("a still on the screen names no transport's record, and no page's row marks it", () => {
	// a reading is not always a transport (§7.3): a picture is words, and the
	// mark is gated on the room's own `transport` — never on a row being truthy.
	// **The bar's `id` is the transport's** (§12.1, B1), so a still with no bed
	// under it names nothing a row could be.
	const bar = bar_of(echo({ present: { record: "pic_1", kind: "raster", at: Date.now() } }), {
		attached: "tv",
		name: "TV",
	});
	const on = on_bar_of(bar, queue, element());
	assert.equal(on.id, "", "the picture is shown, never named");
	assert.equal(on.transport, false);
	assert.equal(on.local, null);
	assert.equal(on.title, "a picture on the screen", "the loud line is its phrase");
	attached$.set(null);
	remote$.set(null);
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
});

test("the mark a page draws: the room's record while a cast stands, the element's otherwise", () => {
	// **the owner's screenshot**, 2026-11-30: the list page marked row 1 while the
	// bar named another record and the screen played a third. `mark_of` is what the
	// two pages draw their `HEARD` mark off — the bar's own fold, gated on a
	// transport (`on_bar_of`), so a page has no spelling of its own.
	const held = element({ id: "t1" });
	assert.equal(mark_of(cast("t3", 2, "3 of 3"), queue, held), "t3", "a cast of this queue: the room's record");
	attached$.set(null);
	remote$.set(null);
	assert.equal(mark_of(bar_now(), queue, held), "t1", "no cast: this hand's element");

	// **a reading with no transport names no row**: a still is a picture, and a
	// picture's id is no track's — the gate is the room's own `transport`, never a
	// row being truthy
	const still = bar_of(echo({ present: { record: "pic_1", kind: "raster", at: Date.now() } }), {
		attached: "tv",
		name: "TV",
	});
	assert.equal(mark_of(still, queue, held), "");

	// **§12.0's last defect**: `mark_of` used to mark the *picture*, so while a
	// still stood no page's row could mark the song that was playing. The bar's
	// `id` is the transport's now, so a row and the bar agree about which record
	// is on — the bed's row wears the mark under the picture.
	const over = bar_of(
		echo({ id: "t3", kind: "audio", playing: true, session: "playlist:playlist:anna/favorites", present: { record: "pic_1", kind: "raster", at: Date.now() } }),
		{ attached: "tv", name: "TV" },
	);
	assert.equal(mark_of(over, queue, held), "t3", "the song the transport acts on is the marked row");
	assert.equal(on_bar_of(over, queue, held).local?.title, "Hate You So Much", "and its own tags name it");

	// **nothing on the bar, nothing marked**: a record that played out is no hold
	// (the element keeps its last id; the bar does not wear it)
	attached$.set(null);
	remote$.set(null);
	const quiet = element({ id: "kurji_1", src: "/kurji/kurji/kurji_1", title: "A stream", ended: true, playing: false });
	assert.equal(mark_of(bar_now(), queue, quiet), "");
	attached$.set(null);
	remote$.set(null);
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
});

test("the page's tags win by id; the box's word is for a record this page cannot name", () => {
	// **defect 2**: the box names a record by its *file name* (`07 Take My Pain
	// Away.flac`), the shelf by its tag — and a playlist's queue is where the page
	// holds its own names. A record the queue does not hold is a real state: no
	// local tags, and the bar falls back to the box's word.
	const known = on_bar_of(cast("t2", 1, "2 of 3"), queue, element());
	assert.equal(known.local.title, "Take My Pain Away");
	const unknown = on_bar_of(cast("gone_1", 0, "1 of 3"), queue, element());
	assert.equal(unknown.id, "gone_1", "the room's record is still named");
	assert.equal(unknown.local, null, "…and this page cannot say its tags");

	// **an album's queue is the album**: its tracks carry no `album`/`artist`, so
	// the queue's own two words are the record's — a playlist's are not
	// (`playlists.js::album_of` carries each record's own now)
	const album = {
		kind: "album",
		key: '["Lady Gaga","The Fame"]',
		title: "The Fame",
		artist: "Lady Gaga",
		tracks: [{ id: "a1", title: "First" }],
		after: [],
		index: 0,
	};
	const on_album = on_bar_of(bar_of(echo({ id: "a1", kind: "audio", playing: true }), { attached: "tv", name: "TV" }), album, element());
	assert.deepEqual(on_album.local, { title: "First", artist: "Lady Gaga", album: "The Fame" });
	// …and a playlist whose record has no tags says nothing rather than the list's
	const bare = { ...queue, tracks: [{ id: "t1", title: "Who Can Save Me Now?", artist: "", album: "" }] };
	assert.deepEqual(on_bar_of(bar_of(echo({ id: "t1", kind: "audio" }), { attached: "tv", name: "TV" }), bare, element()).local, {
		title: "Who Can Save Me Now?",
		artist: "",
		album: "",
	}, "never `Favorites · rubend`");
	attached$.set(null);
	remote$.set(null);
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
});

// ── the container's ring: the second fold, `lit_key_of` ───────────────────

/** **the shelf the pages already hold** — an album's key is its identity, its
 *  `artist` the tag an artist's card is resolved against (`browse.js`) */
const NIGHT = '["Mira Vane","Night Ferry"]';
const PAPER = '["Mira Vane","Paper Sun"]';
const FAME = '["","The Fame"]';
const shelf = () => [
	{ key: NIGHT, title: "Night Ferry", artist: "Mira Vane", tracks: [], cover: null },
	{ key: PAPER, title: "Paper Sun", artist: "Mira Vane", tracks: [], cover: null },
	{ key: FAME, title: "The Fame", artist: "", tracks: [], cover: null },
];

/** **this hand's own queue**, standing on the album the room is *not* on — what
 *  a cast leaves behind (`begin_at` writes the screen's row and nothing here) */
const paper_queue = () => ({
	kind: "album",
	key: PAPER,
	title: "Paper Sun",
	artist: "Mira Vane",
	tracks: [{ id: "p1", title: "First" }],
	after: [],
	index: 0,
});

/** the room's own album, cast: the echo's `session` is `album:<shelf key>` */
const cast_album = (key = NIGHT) =>
	bar_of(
		echo({ id: "n1", kind: "audio", playing: true, session: `album:${key}`, index: 0, of: 2, place: "1 of 2" }),
		{ attached: "tv", name: "TV" },
	);

/** the hand lets go, and its own element holds nothing — a clean page */
const let_go = () => {
	attached$.set(null);
	remote$.set(null);
	sound.set({ id: "", src: "", title: "", playing: false, position: 0, duration: 0 });
};

test("a container's ring follows the screen: the room's album, never the stale queue's", () => {
	// **the owner's report, 2026-12-01**: *"the playlist play icon doesn't feel to
	// update with the screen when attached … as if they were two different
	// states"*. A record's row is one fold (`mark_of`); a **container** — a list's
	// row, an album's card — is the other one beside it: the reading's own session
	// while it stands, this hand's queue otherwise, and never both at once.
	const hand = paper_queue();
	const room = cast_album();
	assert.equal(lit_key_of(room, hand), NIGHT, "the room's album is lit");
	assert.notEqual(lit_key_of(room, hand), hand.key, "…and the album this hand queued is not");

	// **let go** (§7.2): the reading goes, and the container is this hand's again
	let_go();
	assert.equal(lit_key_of(bar_now(), hand), PAPER, "the hand's own album is lit again");
	assert.notEqual(lit_key_of(bar_now(), hand), NIGHT, "…and the room's is gone");
	assert.equal(lit_key_of(bar_now(), null), "", "no queue, no ring: an empty key lights nothing");
});

test("a cast playlist lights the list's row and no album card", () => {
	const key = lit_key_of(cast("t3", 2, "3 of 3"), queue);
	// the spelling `Lists.svelte` compares its rows by, `playlist:<id>` — the same
	// word the queue carries (`@stores/queue`'s key), never the echo's `kind:key`
	assert.equal(key, "playlist:anna/favorites");
	assert.equal(
		shelf().some((album) => album.key === key),
		false,
		"a list's key is no album's, so no card is lit by it",
	);
	let_go();
});

test("a screen holding a picture — or a film — lights no container", () => {
	// **a still is words** (§7.3): a picture has no album and no list, so the gate
	// is the reading's own transport, never a session string
	const picture = bar_of(echo({ present: { record: "pic_1", kind: "raster" } }), { attached: "tv", name: "TV" });
	assert.equal(lit_key_of(picture, queue), "", "a picture on a screen has nothing to light");
	// a screen at its gear names nothing at all — and **the palm's queue is not a
	// fallback while attached** (§7.2): a cast never writes it, so it is stale
	const gear = bar_of(echo({}), { attached: "tv", name: "TV" });
	assert.equal(lit_key_of(gear, queue), "", "a blank screen lights nothing, and not this hand's queue");
	// **a still over a playing bed keeps the bed's list**: the music is still on
	// under the picture, and the bed is still what the bar names
	const over = bar_of(
		echo({ id: "song_1", kind: "audio", playing: true, session: `album:${NIGHT}`, present: { record: "pic_1", kind: "raster", at: Date.now() } }),
		{ attached: "tv", name: "TV" },
	);
	assert.equal(over.id, "song_1", "the bar's record is the bed the transport acts on…");
	assert.equal(over.faint.said, "a picture over the music", "…and the picture is said");
	assert.equal(lit_key_of(over, queue), NIGHT, "…and the album playing under it is still on");
	// **a film owns the screen and the bed is paused under it** (§7.3) — the same
	// reason its `place` is suppressed: no album is on, so no sleeve is lit
	const film = bar_of(
		echo({ id: "song_1", kind: "audio", session: `album:${NIGHT}`, present: { record: "film_1", kind: "video", playing: true } }),
		{ attached: "tv", name: "TV" },
	);
	assert.equal(film.film, true);
	assert.equal(lit_key_of(film, queue), "", "a film's record is no album's row");
	let_go();
});

test("an artist's card is lit by the lit album's own artist, off this page's shelf", () => {
	// **an artist has no key in the echo** (`@stores/screens` publishes a list's
	// `kind:key`, and an artist is not one), so the card is resolved *locally*:
	// the lit album's own `artist` on the shelf the page already holds
	const here = shelf();
	const room = cast_album();
	assert.equal(artist_lit(room, paper_queue(), here, "Mira Vane"), true, "Night Ferry is Mira Vane's");
	assert.equal(artist_lit(room, paper_queue(), here, "Tony Bennett"), false, "…and nobody else is lit");
	// **the same rule detached**: the lit album is the hand's queue's, on the same
	// shelf — and the blank tag is a real artist row (`browse.js::UNKNOWN`)
	let_go();
	const fame_queue = {
		kind: "album",
		key: FAME,
		title: "The Fame",
		artist: "",
		tracks: [{ id: "f1", title: "First" }],
		after: [],
		index: 0,
	};
	assert.equal(artist_lit(bar_now(), fame_queue, here, ""), true, "the blank tag is its own row");
	assert.equal(artist_lit(bar_now(), fame_queue, here, "Mira Vane"), false);
	// **a playlist is nobody's album**: its queue's `artist` is the list's author,
	// and a list must never light an artist's card (the owner's own bug, twice)
	assert.equal(artist_lit(bar_now(), queue, here, "rubend"), false, "a list's author is not an artist's record");
	assert.equal(artist_lit(bar_now(), null, here, "Mira Vane"), false, "nothing on the bar, nothing lit");
});

test("the bar publishes the room's own presses, installed once and null before", () => {
	// **one spelling of "where does a press go"** (§7.2): the acts are
	// `@stores/screens`' (`hand.js`'s `bar_toggle`/`bar_seek`), published here at
	// boot so a *common* surface (a record's own player) can hand a transport press
	// to the bar's truth without importing the room's socket. Before the room is
	// loaded — a cell, a door with no screens — there is no seam at all, and a
	// surface moves its own element, as it always did.
	assert.equal(bar_acts, null, "no room, no seam");
	const acts = { toggle() {}, seek() {} };
	route_bar(acts);
	assert.equal(bar_acts, acts, "the room installs its three acts");
	route_bar(null);
	assert.equal(bar_acts, null, "…and the seam is the room's to give back");
});

// ── the roster's question: *is this record playing on a screen, and where* ─
/** one screen's `stage` row, as `@stores/hand::screens$` hands it over: the raw
 *  row plus this page's `heard_at`, and the device's own `sampled_at` a
 *  **million** — it is never read (the row's age is turned into a page instant,
 *  `docs/vidni.md` §6). */
const screen_row = (patch = {}) => ({
	device: "tv",
	name: "Kitchen",
	at: 50_000,
	age_ms: 0,
	heard_at: 10_000,
	bed: {
		kind: null,
		source: null,
		record: "r1",
		index: 0,
		position: 30,
		duration: 180,
		playing: true,
		sampled_at: 1_000_000,
	},
	show: null,
	idle: "gear",
	...patch,
});
const playing_on = (rows, id, now) => bar_all.playing_on(rows, id, now);

test("a screen playing this record: where it is, on this page's clock", () => {
	// **the owner's "still"** (2026-11-29): the bar is a hand's own while this page
	// is not attached to that exact screen (`remote$` is null), so the record's own
	// player asks the **roster** — and a row's clock is an *age turned into a page
	// instant* (`cue.js::row_at`), never the device's `sampled_at` against this
	// page's clock (the row's anchor here is a million, deliberately)
	const a = playing_on([screen_row()], "r1", 10_000);
	assert.deepEqual(a, { device: "tv", name: "Kitchen", position: 30, duration: 180, playing: true });
	const b = playing_on([screen_row()], "r1", 11_000);
	assert.equal(b.position, 31, "a page second later is a second of sound");
	assert.ok(b.position - a.position === 1, "linear on the page's own clock");
});

test("a paused screen is its own second and does not tick", () => {
	const paused = screen_row({ bed: { ...screen_row().bed, playing: false, position: 42 } });
	const a = playing_on([paused], "r1", 10_000);
	assert.equal(a.playing, false, "paused is the row's word, not a guess from the clock");
	assert.equal(a.position, 42);
	assert.equal(playing_on([paused], "r1", 11_000).position, 42, "a paused row is its own number");
});

test("a playing row wins over a paused one of the same record", () => {
	const paused = screen_row({ device: "phone", name: "Phone", bed: { ...screen_row().bed, playing: false } });
	assert.equal(playing_on([paused, screen_row()], "r1", 10_000).device, "tv");
	assert.equal(playing_on([screen_row(), paused], "r1", 10_000).device, "tv");
});

test("a film follows its own clock, and the bed it paused is not the record", () => {
	const film = screen_row({
		bed: { kind: null, source: null, record: null, index: 0, position: 0, duration: 0, playing: false },
		show: { record: "v1", kind: "video", position: 10, duration: 100, playing: true, sampled_at: 1_000_000 },
	});
	const fact = playing_on([film], "v1", 10_000);
	assert.equal(fact.position, 10, "a film's own clock, not the bed's");
	assert.equal(fact.playing, true);
	assert.equal(playing_on([film], "r1", 10_000), null, "the paused bed names no record of its own");
});

test("a still names a picture, not a clock: nothing is followed", () => {
	// **a photograph over a stopped room** (`cue.js::transport_of`): the row names
	// the picture, and the record's own player must not follow it
	const still = screen_row({
		bed: { kind: null, source: null, record: null, index: 0, position: 0, duration: 0, playing: false },
		show: { record: "p1", kind: "raster", position: 0, duration: 0, playing: false },
	});
	assert.equal(playing_on([still], "p1", 10_000), null, "a still is words, not a clock");
});

test("an unread list bed names no record yet, and another screen's record is not this one", () => {
	// **the read is the owner's** (`@stores/bar::bed_at`): a bed that is a *list*
	// carries `{kind, source, index}` and no item ids — those live with kurji's
	// album and rilti's playlist. The fold *asks* the owner here, so a list nobody
	// can resolve names nothing until it lands (the resolved case is the cell
	// below); a read is never a record the caller guessed.
	const list = screen_row({ bed: { kind: "album", source: "artist/album", record: null, index: 3, position: 12, duration: 200, playing: true } });
	assert.equal(playing_on([list], "r1", 10_000), null);
	// **nothing to follow**: no rows, no id, or another record — today's element
	assert.equal(playing_on([], "r1", 10_000), null, "no screen, no follow");
	assert.equal(playing_on([screen_row({ bed: { ...screen_row().bed, record: "r2" } })], "r1", 10_000), null);
	assert.equal(playing_on([screen_row()], "", 10_000), null);
	assert.equal(playing_on(null, "r1", 10_000), null, "a caller with no roster is not an error");
});

// ── the list behind a bed: read at its owner, one word per state ──────────
/** **A shelf this page can answer** (`@stores/lists::back_shelf` is the seam the
 *  app backs at boot): one album, three tracks, so a bed's item is a record with
 *  words and an index. The cache is per page, so each cell names its own album. */
const SHELF = {
	key: "Mira Vane/Night Ferry",
	title: "Night Ferry",
	artist: "Mira Vane",
	tracks: [
		{ id: "n1", title: "First", duration: 180 },
		{ id: "n2", title: "Second", duration: 200 },
		{ id: "n3", title: "Third", duration: 210 },
	],
};
back_shelf(async () => ({ albums: [SHELF] }));

/** the page's own turn: the list's read is a promise (`items_of` is cached), and
 *  the fold is a synchronous read of what landed */
const settle = async () => {
	for (let i = 0; i < 8; i++) await Promise.resolve();
};

/** an attached screen's echo naming that album, at one index */
const list_echo = (index = 0, patch = {}) =>
	echo({ list: { kind: "album", source: SHELF.key }, index, playing: true, position: 12, duration: 200, ...patch });

const attached_tv = (echo) => bar_of(echo, { attached: "tv", name: "TV" });

test("a list bed is never blank: not yet is its own word, at every index", async () => {
	// **the owner's defect**: a hand casts an album, the screen plays a track of it,
	// and the bar drew the screen's name and its `home` row — *nothing at all* —
	// while its item was being read. `blank` is the screen's true nothing now; a bed
	// that names a list is `unresolved` until its item lands.
	const waiting = attached_tv(list_echo(1));
	assert.equal(waiting.blank, false, "the screen holds an album — never nothing at all");
	assert.equal(waiting.unresolved, true, "a bed names a list this page has not read");
	assert.equal(waiting.gone, false);
	assert.equal(waiting.title, "reading the list…", "the loud line says *not yet*, never the screen's name twice");
	assert.equal(waiting.loud.name, "reading the list…");
	assert.equal(waiting.faint.said, "", "there is no other channel to say");
	assert.equal(waiting.place, "", "a place needs the list the read has not given yet");
	assert.equal(waiting.id, "", "no record is named yet — the element must not inherit one");
	assert.equal(waiting.transport, false, "a list this page cannot name lends no press (`press.js`'s own rule)");
	assert.equal(waiting.session, `album:${SHELF.key}`, "the reference is the session's key, so the ring follows at once");
	assert.equal(lit_key_of(waiting, null), SHELF.key, "the list's container is lit (its own shelf key) before its item is read");
	// **the read lands** — the same echo, one page turn later: the bar names the item
	await settle();
	for (const [index, id, title, place] of [
		[0, "n1", "First", "1 of 3"],
		[1, "n2", "Second", "2 of 3"],
		[2, "n3", "Third", "3 of 3"],
	]) {
		const bar = attached_tv(list_echo(index));
		await settle();
		const read = bar_now();
		assert.equal(read.unresolved, false, `index ${index} is resolved`);
		assert.equal(read.blank, false);
		assert.equal(read.id, id, `index ${index}: the item's record`);
		assert.equal(read.title, title, `index ${index}: the item's own word`);
		assert.equal(read.artist, "Mira Vane", "the list's artist rides the item");
		assert.equal(read.place, place, `index ${index}: where in the list`);
		assert.equal(read.of, 3);
		assert.equal(read.transport, true, "a resolved item is a body the bar can press");
		assert.equal(read.loud.name, title, "the loud line is the item the buttons act on");
		assert.equal(read.session, `album:${SHELF.key}`);
	}
});

test("a list that resolves to nothing is a refusal, never a blank", async () => {
	// **the honest other edge** (§7.2): a list its owner has not got. The bed still
	// names a list — the screen is not at its gear — so `blank` may not be the
	// word; the bar says the refusal instead, and asks again after `LIST_RETRY_MS`
	// (a list can be created after the page asked).
	const gone = attached_tv(
		echo({ list: { kind: "album", source: "nobody/no-such-album" }, index: 0, playing: true }),
	);
	await settle();
	const bar = bar_now();
	assert.equal(bar.blank, false, "a bed that names a list is not the screen's nothing");
	assert.equal(bar.gone, true, "the owner answered nothing");
	assert.equal(bar.unresolved, false);
	assert.equal(bar.title, "the list is gone", "a refusal is the word, not `home: the gear`");
	assert.equal(bar.loud.name, "the list is gone");
	assert.equal(bar.faint.said, "");
	assert.equal(bar.id, "", "nothing is named to a reader");
	assert.equal(bar.transport, false, "and nothing can be pressed on a name nobody holds");
});

test("a screen holding nothing is still blank, and neither of the two words", () => {
	// **`blank` keeps its one job**: the gear — no presentation, no record, no list.
	const gear = attached_tv(echo({ position: 294, duration: 294 }));
	assert.equal(gear.blank, true);
	assert.equal(gear.unresolved, false, "nothing was named, so nothing is being read");
	assert.equal(gear.gone, false);
	assert.equal(gear.title, "", "a screen's name is not a track's title");
	assert.equal(gear.loud.name, "TV");
	assert.equal(gear.faint.said, "home: the gear");
	// …and a lone record is neither word either
	const record = attached_tv(echo({ id: "r1", kind: "audio", title: "Paper", playing: true }));
	assert.equal(record.blank, false);
	assert.equal(record.unresolved, false);
	assert.equal(record.gone, false);
});

test("a presentation over a list bed: the picture is the faint line, the item is the song", async () => {
	// **the two channels over a *list*** (§12.1): the song's name is the list's
	// item (not the picture's file name), and the faint line is the phrase — the
	// list being the bed does not move either line.
	const picture = attached_tv(
		list_echo(1, { present: { record: "pic_1", kind: "raster", at: Date.now() } }),
	);
	await settle();
	const bar = bar_now();
	assert.equal(bar.id, "n2", "the transport's record is the item, never the picture");
	assert.equal(bar.title, "Second");
	assert.equal(bar.loud.name, "Second", "the song's name is the list's item");
	assert.equal(bar.faint.said, "a picture over the music");
	assert.equal(bar.faint.kind, "raster");
	assert.equal(bar.faint.act, "Take the picture down");
	assert.equal(bar.place, "2 of 3");
});

test("data-track marks the item under a cast list — and nothing while it is unread", async () => {
	// **one fold for the bar and a page's row** (`@stores/bar::mark_of`, which
	// rilti's bar writes as `data-track={on_bar.id}`): the item the screen is on is
	// the record a grid tile, an album card and the queue's row mark. **A read
	// dropped is a read again**: `forget_list` is the page's word that a list moved
	// (a playlist saved, a re-cast), so the next echo asks — and is unread for a turn.
	forget_list({ kind: "album", source: SHELF.key });
	const waiting = attached_tv(list_echo(1));
	assert.equal(waiting.unresolved, true, "the read was dropped: not yet");
	assert.equal(mark_of(waiting, null, {}), "", "no row is on while the item is being read");
	assert.equal(on_bar_of(waiting, null, {}).id, "", "`data-track` names nothing yet");
	await settle();
	const read = bar_now();
	assert.equal(mark_of(read, null, {}), "n2", "the item under the list is marked");
	assert.equal(on_bar_of(read, null, {}).id, "n2", "and `data-track` is that record");
	// **a different screen's record is not this one**: the mark is by id
	assert.equal(mark_of(read, null, {}), "n2");
	assert.notEqual(mark_of(read, null, {}), "n1", "the item before the screen's own is not marked");
});

test("playing_on follows a list bed's item — by index, and never a different one", async () => {
	// **a record's own player follows a track of a cast album** (§7.2): the roster's
	// row names `{kind, source, index}` and no record, so the fold reads the item at
	// the **row's** index — the same resolution the bar draws with (`bed_at`), one
	// read per list for the whole page.
	const row_at_index = (index, patch = {}) =>
		screen_row({ bed: { kind: "album", source: SHELF.key, record: null, index, position: 12, duration: 200, playing: true }, ...patch });
	for (const [index, id] of [
		[0, "n1"],
		[1, "n2"],
		[2, "n3"],
	]) {
		const rows = [row_at_index(index)];
		assert.equal(playing_on(rows, id, 10_000)?.device, "tv", `index ${index} is ${id}`);
		await settle();
		const fact = playing_on(rows, id, 10_000);
		assert.equal(fact?.device, "tv", `index ${index} follows ${id}`);
		assert.equal(fact?.playing, true);
		assert.equal(fact?.position, 12, "the row's own second, on this page's clock");
		// **not another index's item** — a player for a record the list is not on
		const other = ["n1", "n2", "n3"].find((one) => one !== id);
		assert.equal(playing_on(rows, other, 10_000), null, `index ${index} is not ${other}`);
	}
	// **a paused list row is its own second** — the same preference as any bed
	await settle();
	const paused = row_at_index(1, { bed: { ...row_at_index(1).bed, playing: false, position: 42 } });
	assert.equal(playing_on([paused], "n2", 10_000).position, 42);
	assert.equal(playing_on([paused, row_at_index(1)], "n2", 10_000).playing, true, "a playing row wins over a paused one");
	// **and a list nobody can resolve follows nothing** — until it lands
	const unknown = screen_row({ bed: { kind: "album", source: "nobody/no-such-album", record: null, index: 0, playing: true } });
	assert.equal(playing_on([unknown], "n1", 10_000), null);
});


test("the bar and the roster are two questions: a standing-aside page has one answer each", () => {
	// **the bug in one state**: this hand holds `r1` (its own element, paused) and is
	// attached to nothing, so the bar names the **palm's** record — while the
	// roster says a screen is playing it. The bar cannot answer *where*, and the
	// roster cannot answer *what this hand is on*.
	attached$.set(null);
	remote$.set(null);
	sound.set({ id: "r1", src: "/kurji/kurji/r1", kind: "audio", title: "Paper", playing: false, position: 0, duration: 180 });
	assert.equal(bar_now().remote, false, "no screen is this hand's");
	assert.equal(mark_of(bar_now(), null, get(sound)), "r1", "the bar names the palm's record");
	assert.equal(playing_on([screen_row()], "r1", 10_000).device, "tv", "the roster names the screen playing it");
	sound.set({ id: "", src: "", kind: "", title: "", playing: false, position: 0, duration: 0 });
});

test("the bar's four presses are one fold, and nothing here decides a medium twice", () => {
	// **the dedup round** (the owner, 2026-12-02): the bar's ⏮ always named the
	// item before while the room's ← restarted the song, because each road decided
	// *where a press goes*. Both are `press.js::press_act` now — the hand's bar
	// spells the decision as a cue (`hand.js::bar_act`), the room's page as a local
	// act (`screen.js::screen_press`), and no `bar.film`/`bar.blank` test of its
	// own is left in the press
	const hand = readFileSync(new URL("./hand.js", import.meta.url), "utf8");
	assert.match(hand, /const act = press_act\(bar_state\(bar\), verb, opts\)/);
	for (const verb of ["toggle", "prev", "skip"])
		assert.match(hand, new RegExp(`export const bar_${verb} = \\(\\) => bar_act\\("${verb}"\\)`), `bar_${verb} is the fold's`);
	assert.match(hand, /export const bar_seek = \(detail\) => bar_act\("seek", \{ seconds: detail \}\)/);
	assert.doesNotMatch(hand, /if \(bar\.(film|blank)\) return/, "a medium decided in the bar's press again");
	// **a detached hand's ⏮ is still its own record's start** — the fold's `own`
	// channel, spelled here
	assert.match(hand, /case "start":[\s\S]{0,120}?sound_seek\(0\)/);
})
