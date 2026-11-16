/**
 * The pair link (`pair.js`) — **the one string a device is handed**.
 *
 * This is the one shape a device's reader is taught, so the cell is exact:
 * a byte of drift here is a device that cannot join. The query is pinned,
 * including that nothing else rides along.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { pair_link } from "./pair.js";

const ROOT = "ab".repeat(32);

test("the link repeats `a`, one per address, percent-encoded", () => {
	assert.equal(
		pair_link(ROOT, ["http://192.168.1.10:4000"]),
		`https://192.168.1.10:4000/pair?r=${ROOT}&a=http%3A%2F%2F192.168.1.10%3A4000`,
	);
	const two = pair_link(ROOT, ["http://192.168.1.10:4000", "https://talebox.example"]);
	assert.match(two, /^https:\/\/192\.168\.1\.10:4000\/pair\?r=/);
	assert.match(two, /&a=http%3A%2F%2F192\.168\.1\.10%3A4000/);
	assert.match(two, /&a=https%3A%2F%2Ftalebox\.example$/);
	// A reader using URLSearchParams gets the addresses back verbatim.
	const q = new URLSearchParams(two.split("?")[1]);
	assert.equal(q.get("r"), ROOT);
	assert.deepEqual(q.getAll("a"), ["http://192.168.1.10:4000", "https://talebox.example"]);
});

test("with no address the link falls back to where the page is served", () => {
	assert.equal(
		pair_link(ROOT, [], "http://192.168.1.10:4000"),
		`https://192.168.1.10:4000/pair?r=${ROOT}`,
	);
});
