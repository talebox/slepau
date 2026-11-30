/**
 * **The shelf's page size is the listing door's own cap** — `shelf.js`'s
 * `PAGE` is the `limit` it asks `views/{id}/paged` for, and the door clamps
 * anything above `slepau/kurji/src/socket.rs::MAX_PAGE_LIMIT` silently
 * (`query.limit.min(MAX_PAGE_LIMIT)`, socket.rs:425). A page that asked past
 * it would believe it read a page the door never sent.
 *
 * The number is read out of the Rust, and `shelf.js` is held as its source:
 * it imports Parcel's `@utils/network` alias and the kurji socket store,
 * neither of which plain `node --test` can load — so the cell reads the
 * export instead of importing it.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { rust_const } from "../../common/utils/rust_source.js";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");

test("the shelf's page is the listing door's own cap", () => {
	const where = "slepau/kurji/src/socket.rs";
	const cap = rust_const(read(`../../../${where}`), "MAX_PAGE_LIMIT", where);
	const page = /^export const PAGE = (\d+)/m.exec(read("./shelf.js"));
	assert.ok(page, "shelf.js's PAGE moved or was renamed — this cell is its witness");
	assert.equal(
		Number(page[1]),
		cap,
		`shelf.js asks ${page[1]} rows a page; socket.rs clamps at ${cap}`,
	);
});
