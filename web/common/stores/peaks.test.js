/**
 * **The peaks door's cell** (`@stores/peaks`): one ask per record, `202` waited
 * out, everything else a `null` a face can still be drawn over.
 *
 * No server: `globalThis.fetch` is a stub whose answers are written by hand, so
 * the retry budget, the length check and the in-flight promise can all be
 * exercised without a network. Each test uses its own record id — the store's
 * cache is the page session's, exactly as it is in a browser.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

const { ATTEMPTS, id_of, peaks_of, peaks_url } = await import("./peaks.js");

/** A base64 uint8 payload, the way the door writes one */
const b64 = (bytes) => btoa(String.fromCharCode(...bytes));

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

const good = (bytes, secs = 12.5, buckets = bytes.length) =>
	answer(200, { v: 1, buckets, secs, scale: "sqrt-peak", peaks: b64(bytes) });

test("the door is the record route's, and a sound's src names its record", () => {
	assert.equal(peaks_url("abc"), "/kurji/kurji/abc/peaks");
	assert.equal(peaks_url("a b"), "/kurji/kurji/a%20b/peaks");
	// Every shape a body reaches this product by
	assert.equal(id_of("/kurji/kurji/abc?type=audio/mpeg&audio"), "abc");
	assert.equal(id_of("/kurji/kurji/abc"), "abc");
	assert.equal(id_of("/kurji/abc"), "abc");
	assert.equal(id_of("https://x.example/kurji/kurji/abc?audio"), "abc");
	// …and the ones with no record behind them
	assert.equal(id_of("blob:http://x/1234"), null);
	assert.equal(id_of(""), null);
	assert.equal(id_of(undefined), null);
});

test("an answer is its bytes and its length, and a second strip joins the first", async () => {
	const asked = door({ "*": good([0, 128, 255, 1], 30) });
	const [a, b] = await Promise.all([peaks_of("one"), peaks_of("one")]);
	assert.equal(asked.length, 1, "one record, one ask — two faces, one build");
	assert.deepEqual([...a.peaks], [0, 128, 255, 1]);
	assert.equal(a.secs, 30, "the payload's own length is what the face is laid out at");
	assert.equal(a, b, "the second strip joined the first's promise");
	// …and the answer is remembered for the session: a later strip asks nothing
	await peaks_of("one");
	assert.equal(asked.length, 1, "the page session's map answers the next mount");
});

test("a 202 is a wait, not a failure — and the wait it names is honoured", async () => {
	let n = 0;
	const asked = door({
		"*": () => (++n === 1 ? answer(202, null, { "retry-after": "0" }) : good([7, 8])),
	});
	const face = await peaks_of("building");
	assert.deepEqual([...face.peaks], [7, 8]);
	assert.equal(asked.length, 2, "asked again after the wait the door named");
});

test("a build that never lands stops being asked, and the face stays flat", async () => {
	const asked = door({ "*": answer(202, null, { "retry-after": "0" }) });
	assert.equal(await peaks_of("never"), null);
	assert.equal(asked.length, ATTEMPTS, "the budget is the bound, not a loop");
});

test("no record, a refusal, a payload we cannot read — all one flat face", async () => {
	door({ "*": answer(404, null) });
	assert.equal(await peaks_of("gone"), null, "404 is `null`, never a throw");

	door({ "*": answer(200, { v: 2, buckets: 2, secs: 1, scale: "sqrt-peak", peaks: b64([1, 2]) }) });
	assert.equal(await peaks_of("future"), null, "a version this client does not know");

	door({ "*": answer(200, { v: 1, buckets: 3, secs: 1, scale: "sqrt-peak", peaks: b64([1, 2]) }) });
	assert.equal(await peaks_of("short"), null, "bytes that are not the buckets promised");

	door({ "*": answer(200, { v: 1, buckets: 2, secs: 1, scale: "peak", peaks: b64([1, 2]) }) });
	assert.equal(await peaks_of("linear"), null, "a scale this client cannot draw");

	door({ "*": answer(200, { v: 1, buckets: 2, secs: 1, scale: "sqrt-peak" }) });
	assert.equal(await peaks_of("nopeaks"), null);

	door({ "*": new Error("offline") });
	assert.equal(await peaks_of("offline"), null, "an unreachable door is not a verdict");
});

test("a refused record is not remembered: the next mount asks again", async () => {
	let n = 0;
	const asked = door({
		"*": () => (++n === 1 ? answer(404, null) : good([9])),
	});
	assert.equal(await peaks_of("cold"), null);
	assert.deepEqual([...(await peaks_of("cold")).peaks], [9], "the build landed, so the record answers now");
	assert.equal(asked.length, 2, "absence is not cached — only the answer is");
});
