/**
 * The woken-devices section, pinned where it can be.
 *
 * `Federation.svelte` is browser-shaped — `routing`, the notification store,
 * two fetches — so `node --test` cannot render it (`docs/app_testing.md`,
 * lane 3). What it can do is read the source and prove what it says and
 * where, the same source-guard shape `address.test.js` and `store.test.js`
 * next door use, with `strip_comments` so a commented-out sentence is not
 * mistaken for a live one.
 *
 * What is pinned is a decision, not a mechanism: **an empty registry and a
 * failed fetch are two different sentences.** A silent phone is exactly what
 * this section exists to diagnose, and a fetch that failed drawing as
 * "nothing registered" is the one lie the screen may not tell. The endpoint
 * a wake dials is a capability URL (`slepau/auth/src/push.rs`) and must not
 * reach the page at all, so that too is asserted.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { compile } from "svelte/compiler";
import { strip_comments } from "../../lint_islands.js";

const read = (name) =>
	strip_comments(readFileSync(new URL(name, import.meta.url), "utf8"));
const page = read("./Federation.svelte");
const store = read("./store.js");

/** The wake `<details>` block, from its opening tag to its close. */
const section = (() => {
	const start = page.indexOf('<details class="slice" open={wake_failed}>');
	assert.ok(start > -1, "the page has the wake section");
	return page.slice(start, page.indexOf("</details>", start));
})();

test("the keeper's page reads the wake registry", () => {
	assert.match(store, /get_wake: \(\) => fetchE\(`\/auth\/fed\/wake`\)/);
	assert.match(page, /actions\s*\.\s*get_wake\(\)/);
	assert.match(section, /<b>Woken devices<\/b>/);
	// One row per registration, rendered with the page's existing time widget.
	assert.match(section, /<PassedSince epoch_seconds=\{r\.at\} \/>/);
	assert.match(section, /<PassedSince epoch_seconds=\{r\.seen\} \/>/);
	// The empty state names the door that is missing, not just the absence.
	assert.match(section, /UnifiedPush distributor/);
});

test("an empty registry and a failed fetch are two different sentences", () => {
	// The body's two branches, after the summary's own use of the same pair.
	const failed_at = section.lastIndexOf("{#if wake_failed}");
	const failed_body = section.slice(
		failed_at,
		section.indexOf("{:else if wake}", failed_at),
	);
	const empty_body = section.slice(
		section.indexOf("{:else if wake}", failed_at),
		section.lastIndexOf("{/if}"),
	);

	assert.match(failed_body, /couldn't be read/);
	assert.match(failed_body, /not\s+the\s+same\s+as\s+none/);
	assert.match(empty_body, /No device is registered to be woken/);
	// Neither branch draws the other's sentence: a failure never reads as
	// none, and an empty answer is never dressed as a failure.
	assert.ok(
		!/No device is registered/.test(failed_body),
		"a failed fetch never says nothing is registered",
	);
	assert.ok(
		!/couldn't be read/.test(empty_body),
		"an empty registry is not a failure",
	);
});

test("no endpoint reaches the page", () => {
	// The row carries who, never where: the capability URL stays in the box's
	// home and off every screen (`slepau/auth/src/push.rs`).
	assert.ok(!/endpoint/i.test(page), "the page never names an endpoint");
	assert.ok(!/endpoint/i.test(store), "and the store carries none either");
});

test("the page still compiles", () => {
	const { warnings } = compile(
		readFileSync(new URL("./Federation.svelte", import.meta.url), "utf8"),
		{ generate: "dom", filename: "./Federation.svelte" },
	);
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => `${w.code}: ${w.message}`).join("; "),
	);
});
