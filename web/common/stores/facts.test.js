/**
 * **The facts door's cell** (`@stores/facts`): one ask per record, one answer
 * remembered, everything else a `null` the caller falls back from.
 *
 * No server: `globalThis.fetch` is a stub whose answers are written by hand, so
 * the in-flight promise, the one-ask-per-refused-record rule and the name's own
 * "an id is not a name" can all be exercised without a network. Each test uses
 * its own record id — the store's cache is the page session's, exactly as it is
 * in a browser.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

const { as_named, facts_of, facts_url, id_of } = await import("./facts.js");
const { POSTER_Q, VIDEO_POSTER_Q } = await import("../utils/media.js");

/** A Response-shaped answer; `headers` only carries what the door sends. */
const answer = (status, body, headers = {}) => ({
	status,
	ok: status >= 200 && status < 300,
	headers: { get: (k) => headers[k] ?? null },
	json: async () => body,
});

/** Stand-in for the door: `routes` maps a URL suffix to a queue of answers. */
function door(routes) {
	const asked = [];
	globalThis.fetch = async (url) => {
		asked.push(url);
		const queue = routes[url] ?? routes["*"];
		const next = Array.isArray(queue) ? queue.shift() ?? queue[queue.length - 1] : queue;
		if (!next) return answer(404, null);
		if (next instanceof Error) throw next;
		return typeof next === "function" ? next(url) : next;
	};
	return asked;
}

/** The door's own shape, as `ends.rs::Facts` writes one. */
const facts = (over = {}) => ({
	id: "ganud_navuv_nohok_fosug",
	name: "morning_song.wav",
	kind: "audio",
	mime: "audio/wav",
	bytes: 2_048_145,
	duration: 187.25,
	width: null,
	height: null,
	pages: null,
	poster: POSTER_Q,
	peaks: { built: true },
	transcript: { built: false },
	public: false,
	...over,
});

test("the door is the record route's, and a src names its record", () => {
	assert.equal(facts_url("abc"), "/kurji/kurji/abc/facts");
	assert.equal(facts_url("a b"), "/kurji/kurji/a%20b/facts");
	assert.equal(id_of("/kurji/kurji/abc?type=audio/mpeg&audio"), "abc");
	assert.equal(id_of("blob:http://x/1234"), null);
});

test("an answer is the record's facts, and two callers make one ask", async () => {
	const asked = door({ "*": answer(200, facts()) });
	const [a, b] = await Promise.all([facts_of("song"), facts_of("song")]);
	assert.equal(asked.length, 1, "one record, one ask — two strips, one door");
	assert.equal(a, b, "the second caller joined the first's promise");
	assert.equal(a.name, "morning_song.wav", "the record's own filename, not its id");
	assert.equal(a.kind, "audio");
	assert.equal(a.mime, "audio/wav");
	assert.equal(a.bytes, 2_048_145);
	assert.equal(a.duration, 187.25);
	assert.equal(a.width, null, "a recording has no width");
	assert.deepEqual(a.peaks, { built: true });
	assert.deepEqual(a.transcript, { built: false });
	assert.equal(a.public, false);
	// …and the answer is remembered for the session: a later mount asks nothing
	await facts_of("song");
	assert.equal(asked.length, 1, "the page session's map answers the next mount");
});

// **A refusal is an answer** (`@stores/peaks`'s discipline too): a `404` — a
// record nobody holds, or one a guest may not read — and a `400` (an id this
// door cannot parse) are the record's own verdict, remembered for the page
// session, so a screen echoing every couple of seconds asks once.
test("a 404 is the record's answer, and it is remembered", async () => {
	const asked = door({ "*": answer(404, null) });
	assert.equal(await facts_of("private"), null, "a guest's refusal is `null`, never a throw");
	assert.equal(await facts_of("private"), null, "the session knows it now");
	assert.equal(asked.length, 1, "a refused record is one ask, not one per tick");

	const malformed = door({ "*": answer(400, null) });
	assert.equal(await facts_of("tadok_lifap"), null);
	assert.equal(await facts_of("tadok_lifap"), null);
	assert.equal(malformed.length, 1, "a malformed id is a record that is gone");
});

test("what is not a verdict is not remembered: the next mount asks again", async () => {
	let n = 0;
	const asked = door({ "*": () => (++n === 1 ? new Error("offline") : answer(200, facts())) });
	assert.equal(await facts_of("cold"), null, "an unreachable door is not a verdict");
	assert.equal(
		(await facts_of("cold")).name,
		"morning_song.wav",
		"the door answered now, so the record has a name now"
	);
	assert.equal(asked.length, 2, "a failure is left to be asked again");
});

test("an unreachable door and a payload we cannot read are the same null", async () => {
	door({ "*": new Error("offline") });
	assert.equal(await facts_of("offline"), null, "an unreachable door is not a verdict");

	door({ "*": answer(200, { id: "x" }) });
	assert.equal(await facts_of("nameless"), null, "no name, no kind: not the shape we know");

	door({ "*": answer(200, ["not", "an", "object"]) });
	assert.equal(await facts_of("array"), null);
});

test("the door's poster keys are the client's own, one spelling", () => {
	// `poster_q`/`POSTER_Q` in `@utils/media` and the two constants in
	// `ends.rs::facts` are the same rule twice: a poster key is spelled here
	// and read there, so a drift is a key nothing builds.
	assert.equal(POSTER_Q, "type=image/webp&max=500_2");
	assert.equal(VIDEO_POSTER_Q, "type=image/webp&max=500_2&ss=1");
});

// **The door names the key; a player wears a URL** (`@utils/media::poster_at`).
// A reader that hands this answer's `poster` straight to an element's `poster`
// hands it a bare `type=…&max=…`, which resolves against the page's own route —
// no cover at all, everywhere a video can be played (the owner's report,
// 2026-11-02). The join is the store's, once, where the record's id is in hand.
test("the door's poster key comes back as the record's poster URL", async () => {
	door({
		"*": answer(200, facts({ id: "vid", kind: "video", mime: "video/mp4", poster: VIDEO_POSTER_Q })),
	});
	const clip = await facts_of("a-video");
	assert.equal(clip.poster, `/kurji/kurji/a-video?${VIDEO_POSTER_Q}`);
	assert.ok(clip.poster.startsWith("/kurji/kurji/"), "absolute: an element's poster loads or it does not");

	door({ "*": answer(200, facts({ id: "song", poster: POSTER_Q })) });
	const tune = await facts_of("an-audio");
	assert.equal(tune.poster, `/kurji/kurji/an-audio?${POSTER_Q}`, "the waveform's own rung composes too");
});

test("a name is a name only when it is not the record's id", () => {
	// the caller's own word first — a real filename in a chat's attachment
	assert.equal(as_named("morning_song.wav", "ganud_navuv_nohok_fosug"), "morning_song.wav");
	// …but a note's fallback anchor, and a chat's attachment word, are the id
	assert.equal(as_named("ganud_navuv_nohok_fosug", "ganud_navuv_nohok_fosug"), "");
	assert.equal(as_named("  ", "abc"), "", "whitespace is no name");
	assert.equal(as_named(undefined, "abc"), "");
	assert.equal(as_named("titled", ""), "titled", "no id to mistake it for");
});
