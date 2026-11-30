/**
 * `store.js`'s pure splinters, held by its own source: the delete toast's
 * progress line, and the chrome overlay's two-leg search. `store.js`
 * itself reaches for `@utils/network`, the `.ts` stores and Svelte at the
 * top, so plain `node --test` cannot import it — the sentences live in
 * `remove_line.js` (the split `uploads.js` gave `uploaded_line`) and
 * `search_rows.js` (under `search_rows.test.js`), and the call sites below
 * are held to them by the store's own source.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { removed_line } from "./remove_line.js"

const STORE = readFileSync(new URL("./store.js", import.meta.url), "utf8")

test("the delete toast's total is the batch's own count, never a shrinking sum", () => {
	// The denominator is what the delete set out to remove — the batch's
	// own count — never a sum of the callback's counters, which a second
	// drop joining the queue would run past the plan.
	assert.equal(removed_line(0, 3), "Removed 0 of 3.")
	assert.equal(removed_line(1, 3), "Removed 1 of 3.")
	assert.equal(removed_line(3, 3), "Removed 3 of 3.")
})

test("a failure rides its own clause, never a recomputed denominator", () => {
	assert.equal(removed_line(1, 3, 1), "Removed 1 of 3. 1 failed.")
	assert.equal(removed_line(2, 3, 2), "Removed 2 of 3. 2 failed.")
	// No failure, no clause — the plain line, exactly as it always read.
	assert.equal(removed_line(2, 3, 0), "Removed 2 of 3.")
})

test("remove_many wears the batch's own length, and keeps its goodbye", () => {
	assert.match(STORE, /removed_line\(done, v_array\.length, failed\)/)
	assert.doesNotMatch(STORE, /done \+ left \+ failed/)
	// The final notification's wording is untouched: a whole batch says
	// the success line, a partial one names the failures.
	assert.match(STORE, /Removed \$\{results\.length\} item\(s\), \$\{failed\.length\} failed\./)
	assert.match(STORE, /Removed \$\{results\.length\} items successfully!/)
})

test("the overlay's search asks the library first, then the view's own page with its ids", () => {
	// kurji's own door (`/kurji/search`, the reads moved there —
	// `docs/kurji.md`), through the island's one bucket
	// (`lanli.js`), so a walk's `/kurji/about` and this ask draw on the
	// same per-IP budget.
	assert.match(STORE, /paced\(lanli, \(query\) =>/)
	assert.match(STORE, /\/kurji\/search/)
	assert.match(STORE, /q: query, limit: SEARCH_LIMIT/)
	// …and the page's ask carries those ids to a view's own door — the room's
	// loaded view, else the home view (`home_of`) — with the same one-screenful
	// limit. There is no second listing to ask.
	assert.match(STORE, /resource: `views\/\$\{view\}\/paged`/)
	assert.match(STORE, /JSON\.stringify\(\{ search: query, ids, limit: SEARCH_LIMIT \}\)/)
	assert.match(STORE, /const SEARCH_LIMIT = 20/)
	assert.match(STORE, /const loaded = get\(view_id\$\)/)
	assert.match(STORE, /home_of\(Array\.isArray\(list\) \? list : \[\]\)\?\.id/)
})

test("the store's search is the pure two-leg ask, never a second implementation", () => {
	assert.match(STORE, /import \{ rows_for \} from "\.\/search_rows"/)
	assert.match(STORE, /rows_for\(text, \{ lanli: lanli_search, media: paged_search \}\)/)
	// One listing road: the killed counter-only resource is gone from the
	// store, and nothing here subscribes to a view's page — the ask is a
	// one-off request, so no subscription can hold it (`listing_door.test.js`).
	assert.doesNotMatch(STORE, /views\/all/)
	assert.doesNotMatch(STORE, /subscribeTo\(`views\//)
})

test("the snapshot road is the one predicate's: a value-less reply is no ping", () => {
	const at = STORE.indexOf("on_message(text)")
	const open = STORE.indexOf("{", at)
	const body = STORE.slice(open, STORE.indexOf("\n\t}\n", open))
	// A write's ack — `{id, type: "Ok", resource}`, no value at all — is a
	// reply (`app/src-tauri/src/commands.rs:148`), and the looser
	// `m.resource && typeof m.value === "undefined"` read it as news: every
	// ack would have fired a whole snapshot re-pull. The gate is `is_ping`'s.
	assert.match(body, /if \(is_ping\(m\)\) \{/)
	assert.doesNotMatch(body, /typeof|!m\.value/)
	assert.match(STORE, /import \{ is_ping, SocketDB \} from "\.\.\/\.\.\/common\/stores\/socket"/)
})
