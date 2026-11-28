/**
 * **The page-session upgrade list's cell** (`@stores/upgrade`): one key per
 * record URL, one pin per key, and a driver that asks the door before it ever
 * waits.
 *
 * The bug it exists for is the browser's own: a same-document image is reused by
 * URL whatever the cache headers say, so a rung served as a stand-in
 * (`no-store` + `x-upgrade-eta`, `slepau/kurji/src/ends.rs:493-511`) paints that
 * URL for the page session. These cells pin the two halves of the answer — the
 * key an ask is filed under, and the fact that a *different* URL (a `blob:`) is
 * what gets recorded, never a second look at the same one.
 *
 * No server: `globalThis.fetch` is a stub whose answers are written by hand, so
 * the `HEAD` verdict, the wait and the recording can be exercised without a
 * network. Each test uses its own record URL — the store's map is the page
 * session's, exactly as it is in a browser — and none of them leaves a timer
 * pending (the one that waits out an eta asks for the shortest one the clamp
 * allows, a second).
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { get } from "svelte/store";

const { key_of, record_upgrade, upgrade_of, upgrade_when_ready, upgraded$ } = await import("./upgrade.js");

/** The loopback media origin, as the shell injects it (`@utils/origin`). */
const LOOP = "http://127.0.0.1:51234/m/0123456789abcdef0123456789abcdef";

/** The bridge while the core's listener is up; a plain browser has none. */
const with_origin = () => {
	globalThis.__talebox__ = { media_origin: LOOP };
};
const no_bridge = () => {
	delete globalThis.__talebox__;
};

/** A Response-shaped answer; `headers` only carries what the door sends. */
const answer = (status, headers = {}, body = "bytes") => ({
	status,
	ok: status >= 200 && status < 300,
	headers: {
		get: (k) => headers[k] ?? null,
		has: (k) => k in headers,
	},
	blob: async () => new Blob([body]),
});

/** Stand-in for the door: `routes` maps a URL to a queue of answers. */
function door(routes) {
	const asked = [];
	globalThis.fetch = async (url, init = {}) => {
		asked.push(init.method === "HEAD" ? `HEAD ${url}` : url);
		const queue = routes[url] ?? routes["*"];
		const next = Array.isArray(queue) ? queue.shift() ?? queue[queue.length - 1] : queue;
		return next ?? answer(404);
	};
	return asked;
}

test("a mapped URL and the door's own path are one key", () => {
	with_origin();
	globalThis.location = { origin: "http://localhost:4000" };
	try {
		const path = "/kurji/kurji/abc?type=image/webp&max=500_2";
		assert.equal(key_of(path), path, "a door path is its own key");
		// **The key is the path the door serves**, so the loopback origin
		// (`@utils/origin::media_url`) comes off first — an element reports
		// `currentSrc` as that mapped URL, and the door that answers
		// "building, come back" is the one behind the path.
		assert.equal(key_of(LOOP + path), path, "the loopback origin is a coat, not a second record");
		assert.equal(key_of("http://localhost:4000" + path), path, "nor is the page's own");
	} finally {
		delete globalThis.location;
		no_bridge();
	}
});

test("an upgrade is found by the src, or by any candidate of a srcset", () => {
	with_origin();
	const url = "/kurji/kurji/find?type=image/webp&max=500_2";
	try {
		record_upgrade(url, new Blob(["the real rung"]));
		const map = get(upgraded$);
		const held = map.get(key_of(url));
		assert.ok(held?.startsWith("blob:"), "the pin is an object URL, not the canonical one");
		assert.equal(upgrade_of(map, url), held, "the ask it was recorded for");
		assert.equal(upgrade_of(map, LOOP + url), held, "…and the same ask over the loopback origin");
		// **The element's pick is `currentSrc`**, whichever candidate loaded — so
		// an upgrade matches if *any* candidate has one, and a rung that was never
		// pinned is no match at all.
		const srcset =
			"/kurji/kurji/find?type=image/webp&max=125_2 125w, " +
			"/kurji/kurji/find?type=image/webp&max=500_2 500w";
		assert.equal(
			upgrade_of(map, "/kurji/kurji/find?type=image/webp&max=125_2", srcset),
			held,
			"a smaller rung on stage still wears the rung that was pinned"
		);
		assert.equal(
			upgrade_of(map, "/kurji/kurji/other", "/kurji/kurji/other?max=125_2 125w"),
			undefined,
			"another record is not this one's"
		);
	} finally {
		no_bridge();
	}
});

test("a re-pin replaces one key's object URL, and revokes the one it replaced", () => {
	with_origin();
	// **No one else revokes**: the pin lives as long as the page does, and the
	// only thing that ever frees an object URL here is the next write to the same
	// key — a re-pin must not leak the bytes it supplanted.
	const real_revoke = URL.revokeObjectURL;
	const revoked = [];
	try {
		record_upgrade("/kurji/kurji/repin?type=image/webp&max=500_2", new Blob(["the stand-in"]));
		const first = get(upgraded$).get(key_of("/kurji/kurji/repin?type=image/webp&max=500_2"));
		URL.revokeObjectURL = (url) => {
			revoked.push(url);
			real_revoke(url);
		};
		// the same record, spelled the other way: one key, one pin
		record_upgrade(LOOP + "/kurji/kurji/repin?type=image/webp&max=500_2", new Blob(["the real rung"]));
		const second = get(upgraded$).get(key_of("/kurji/kurji/repin?type=image/webp&max=500_2"));
		assert.notEqual(second, first, "the newer bytes win the key");
		assert.deepEqual(revoked, [first], "and the URL they replaced is revoked, exactly once");
	} finally {
		URL.revokeObjectURL = real_revoke;
		no_bridge();
	}
});

test("a blob: URL or a final answer pins nothing", async () => {
	with_origin();
	const url = "/kurji/kurji/final?type=image/webp&max=500_2";
	// A rung served as itself: `200`, no `x-upgrade-eta` — the answer is final
	// and these *are* the real bytes, so there is nothing to wait for or pin.
	const asked = door({ [url]: answer(200) });
	try {
		await upgrade_when_ready(url);
		assert.deepEqual(asked, [`HEAD ${url}`], "one ask: the door's own verdict, and no second fetch");
		assert.equal(get(upgraded$).has(key_of(url)), false, "final bytes need no pin");
	} finally {
		no_bridge();
	}
	// Bytes the page already holds ask nothing, and so does a row with no sleeve
	asked.length = 0;
	await upgrade_when_ready("blob:http://localhost:4000/9f2c");
	await upgrade_when_ready("");
	assert.deepEqual(asked, [], "a `blob:` is the pin itself; nothing to ask about, nothing asked");
});

test("a stand-in is waited out, fetched again, and pinned as a different URL", async () => {
	with_origin();
	const url = "/kurji/kurji/standin?type=image/webp&max=500_2";
	// The shortest eta the clamp allows (`@utils/network::upgrade_eta` keeps it
	// in 1..60 s), so this cell costs a second and not a minute: the `HEAD` says
	// stand-in, and the fetch after the wait is the real rung.
	const asked = door({ [url]: [answer(200, { "x-upgrade-eta": "1" }), answer(200)] });
	try {
		await upgrade_when_ready(url);
		assert.deepEqual(asked, [`HEAD ${url}`, url], "the wait is followed by one fetch of the same ask");
		const held = get(upgraded$).get(key_of(url));
		assert.ok(held?.startsWith("blob:"), "the real bytes land under a URL of their own — the antidote");
		assert.equal(upgrade_of(get(upgraded$), url), held, "and the sleeve's own lookup finds them");
	} finally {
		no_bridge();
	}
});
