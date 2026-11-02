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

// ── The room with no box (docs/offline.md) ─────────────────────────────
// `store.js`'s gather goes out over HTTP, so the app's socket split never
// covered it: with no box eight of the nine asks rejected and the room said
// "The log isn't answering: 503 Couldn't reach your family's boxes: …" over a
// threshold atom animation that never stopped. Offline is the core's own 503
// (`@utils/network`'s `is_offline`), and it is not the log refusing.

test("the room's first gather failing ends the wait, and offline says so", () => {
	const src = readFileSync(new URL("./store.js", import.meta.url), "utf8");
	assert.match(src, /import \{ fetchE, is_offline \} from "@utils\/network"/);
	// The state carries the distinction, so Room.svelte can pick the words.
	assert.match(src, /offline: false,/);
	assert.match(src, /first: false,\s*stale: false,\s*offline: is_offline\(err\)/);
});

test("the room renders the house's one sentence, not the log's refusal", () => {
	const src = readFileSync(new URL("./Room.svelte", import.meta.url), "utf8");
	assert.match(src, /import Offline from "@comps\/Offline\.svelte"/);
	assert.match(
		src,
		/\{#if \$room\$\.offline\}[\s\S]*?<Offline \/>\s*\{:else if \$room\$\.err\}\s*<Error err=\{\$room\$\.err\}>The log isn't answering: <\/Error>/,
	);
});

test("the threshold spinner keys off `first`, which a failure now clears", () => {
	const head = readFileSync(new URL("./Head.svelte", import.meta.url), "utf8");
	// The atom trace is the room's one loading moment; it may not outlive a
	// gather that ended with no data.
	assert.match(head, /\$: if \(!\$room\$\.first && threshold\)/)
	assert.match(
		readFileSync(new URL("./store.js", import.meta.url), "utf8"),
		/first: false,/,
		"a failed first gather sets it",
	);
});
