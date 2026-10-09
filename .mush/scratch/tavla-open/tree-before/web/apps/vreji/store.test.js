/**
 * The questions `store.js` asks the log, read as text.
 *
 * `store.js` can't be imported under `node --test` — `window`, svelte stores
 * and the shell's aliases (`@utils/…`) all sit at its module scope — so this
 * reads it the way `apps/auth/desk.test.js` reads `Desk.svelte`. The two
 * questions worth holding down are the **family** ones: a per-dataset record's
 * key carries its dataset (`pool_seal:<dataset>`,
 * `common/src/init/backup.rs::dataset_key`), so a reader asking for the bare
 * record gets no rows at all — and a piece that gets no rows falls off the
 * caretaker's screen without a word.
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("./store.js", import.meta.url), "utf8");

/** The options of the one `actions.series({…})` call whose `key` is `key`. */
function series_options(key) {
	const calls = [...src.matchAll(/actions\.series\(\{([^}]*)\}/g)].map((m) => m[1]);
	const hits = calls.filter((c) => c.includes(`key: "${key}"`));
	assert.equal(hits.length, 1, `exactly one series call asks for ${key}`);
	return hits[0];
}

test("the growth question is the seal family", () => {
	const call = series_options("pool_seal%");
	// The bare key is one nothing is written under, and it answers zero rows.
	assert.ok(
		!/key:\s*"pool_seal"/.test(src),
		"no reader asks for the bare pool_seal",
	);
	// With no `group` the server folds every lane into one `all` group, which
	// is the series `shape_growth` reads (`history.js`).
	assert.ok(!call.includes("group:"), "the family lands as one series");
	assert.ok(call.includes('agg: "sum"'), "the bytes are summed");
	assert.ok(call.includes("col: 3"), "…and they are the bytes column");
});

test("the marks question comes back keyed by record", () => {
	const call = series_options("%");
	// `group: "key"` is why a family key arrives with its dataset on it — and
	// therefore why the marking side has to strip it (`history.js::mark_of`).
	assert.ok(call.includes('group: "key"'), "one group per record key");
	assert.ok(call.includes('agg: "count"'), "a mark is a count of records");
});
