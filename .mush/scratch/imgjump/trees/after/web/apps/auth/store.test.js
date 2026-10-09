/**
 * The mint form's starting tier, pinned where it can be.
 *
 * `store.js` is browser-shaped — Parcel's `@utils/network` alias, a fetch — so
 * `node --test` cannot import it, and this reads the source instead, the same
 * source-guard shape `knob.test.js` and `users.test.js` next door use (with
 * `strip_comments`, so a commented-out default is not mistaken for a live
 * one).
 *
 * What is pinned is a decision, not a mechanism: **the click-through mints a
 * member, not a blind holder.** Blind was the default and it is the useless
 * one — a box that holds ciphertext, opens none of it, and no dial plan
 * counts — while custody is key possession, chosen at invite time
 * (docs/family.md). The choice stays the inviter's; the *default* is the box
 * that can stand in.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { strip_comments } from "../../lint_islands.js";

const store = strip_comments(readFileSync(new URL("./store.js", import.meta.url), "utf8"));
const form = strip_comments(
	readFileSync(new URL("./NodeInvites.svelte", import.meta.url), "utf8"),
);

/** The `new_grant` definition, sliced from its export to its closing brace. */
const grant_of = () => store.match(/export const new_grant[\s\S]*?\n\}\);/)?.[0] ?? "";

test("the mint form starts at member, never blind", () => {
	assert.match(grant_of(), /tier:\s*"member"/, "new_grant defaults to member");
	assert.ok(!/tier:\s*"blind"/.test(grant_of()), "and not to blind");
	// The form takes the one default rather than spelling its own.
	assert.match(form, /let grant = new_grant\(\)/);
	assert.ok(!/tier:\s*"blind"/.test(form), "the form carries no blind default of its own");
});

test("the button carries the consequence of the tier it will mint", () => {
	assert.match(form, /<button class="good mint" on:click=\{mint\}>/);
	assert.match(
		form,
		/\{tier_of\(grant\.tier\)\?\.gets\}/,
		"the chosen tier's consequence rides the button",
	);
	// And blind's consequence says the three things it costs.
	const blind = store.match(/tier:\s*"blind"[\s\S]*?by_link/)?.[0] ?? "";
	assert.match(blind, /opens anything/);
	assert.match(blind, /no device dials it/);
	assert.match(blind, /fresh invite/);
});

test("the household field is offered as a suggestion, and the dialog shows the truth", () => {
	// The joining box names its own house (fed/join.rs::my_household), so the
	// invite's word is a suggestion...
	assert.match(form, /suggestion/);
	// ...and the approval shows the household the record will actually carry,
	// which the queue's `grant.household` already is.
	assert.match(
		form,
		/household\s*<code>\{approving\.grant\.household\}<\/code>/,
		"the click shows the signed household",
	);
});
