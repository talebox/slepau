/**
 * **The squares carry exactly `pair.js`'s bytes.**
 *
 * The keeper's family page draws two QR codes: the link a phone's stock
 * camera can open, and the blob the app's own scanner reads. Each is drawn
 * from `pair.js`'s output and nothing else, and these cells bind the picture
 * to the payload with a golden vector — the sha256 of the square drawn for
 * the exact string the contract pins. A drift in the link's shape, in the
 * blob's JSON, or in the encoder's own settings moves the square and so the
 * digest, so what a keeper's code carries can never quietly become a string
 * different from the one the strip hands over to copy.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { pair_blob, pair_link } from "./pair.js";
import { qr_svg } from "./qr.js";

const ROOT = "ab".repeat(32);
const AT = "http://192.168.1.10:4000";

const sha = (svg) => createHash("sha256").update(svg, "utf8").digest("hex");

// The square for `https://192.168.1.10:4000/pair?r=<ROOT>&a=<percent-encoded AT>`
const LINK_SHA = "dada1075a628f4256c4fc3ea8b7cbf420827e55806828972f700900b42e8d327";
// The square for `{"root":"<ROOT>","at":["<AT>"]}`
const BLOB_SHA = "9b7d9de79042a5bccdea943f55420c3b584bf29544addb61513fa9161f5f072f";

test("the link's square is drawn for exactly the string pair.js returns", () => {
	const link = pair_link(ROOT, [AT]);
	// The contract, byte for byte — `pair.test.js` pins it too.
	assert.equal(
		link,
		`https://192.168.1.10:4000/pair?r=${ROOT}&a=http%3A%2F%2F192.168.1.10%3A4000`,
	);
	assert.equal(sha(qr_svg(link)), LINK_SHA);
	// A different family key is a different picture, not the same square.
	assert.notEqual(sha(qr_svg(link)), sha(qr_svg(pair_link("cd".repeat(32), [AT]))));
});

test("the blob's square is drawn for exactly the blob pair.js returns", () => {
	const blob = pair_blob(ROOT, [AT]);
	assert.equal(blob, `{"root":"${ROOT}","at":["http://192.168.1.10:4000"]}`);
	assert.equal(sha(qr_svg(blob)), BLOB_SHA);
	assert.notEqual(sha(qr_svg(blob)), sha(qr_svg(pair_blob("cd".repeat(32), [AT]))));
});
