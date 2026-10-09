/**
 * The address card, pinned where it can be.
 *
 * `Address.svelte` is browser-shaped — `@comps/Confirm`, the notification
 * store, a fetch — so `node --test` cannot render it (`docs/app_testing.md`,
 * lane 3). What it *can* do is import the words (they are pure, `address.js`)
 * and read the card's source to prove they are rendered, and where. The same
 * source-guard shape `knob.test.js` and `store.test.js` next door use, with
 * `strip_comments` so a commented-out sentence is not mistaken for a live one.
 *
 * What is pinned is a decision, not a mechanism: **the click is a signature,
 * not a save**, and a keeper is told so before they click. That sentence is
 * the reason this card may not become a knob row.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { strip_comments } from "../../lint_islands.js";
import { NOT_A_KNOB, CONSEQUENCE, ENV_VS_RECORD, SIGN } from "./address.js";

const read = (name) =>
	strip_comments(readFileSync(new URL(name, import.meta.url), "utf8"));
const card = read("./Address.svelte");
const settings = read("./Settings.svelte");

test("the card is not a knob, and it says so", () => {
	// The address is a line in the record, not a local preference.
	assert.match(NOT_A_KNOB, /Not a preference/i);
	assert.match(NOT_A_KNOB, /root-signed family record/);
	assert.ok(
		!/\bknob\b/i.test(NOT_A_KNOB.replace(/Not a preference/i, "")),
		"it does not dress itself as a knob",
	);

	// It is rendered as its own card, and the settings page mounts it outside
	// the schema-driven group list (`{#if schema}`) — a knob that arrived in
	// the door's answer draws there, not here.
	assert.match(settings, /import Address from "\.\/Address\.svelte"/);
	assert.match(settings, /<Address \/>/);
	const mounted = settings.indexOf("<Address />");
	const groups = settings.indexOf("{#if schema}");
	assert.ok(mounted > -1 && mounted < groups, "the card stands above the knob groups");
});

test("the consequence is said before the click, and the confirm carries it", () => {
	// 'A signature, not a save' is the whole point: a new epoch, and every
	// peer takes it.
	assert.match(CONSEQUENCE, /signature, not a save/);
	assert.match(CONSEQUENCE, /next epoch/);
	assert.match(CONSEQUENCE, /every peer/);

	// On the card, above the button…
	const button_at = card.indexOf("{SIGN}");
	assert.ok(button_at > -1, "the button exists");
	assert.ok(
		card.indexOf("{CONSEQUENCE}") > -1 && card.indexOf("{CONSEQUENCE}") < button_at,
		"the consequence is on the card before the button",
	);

	// …and again in the confirm. `Confirm`'s own buttons say Yes/No, so the
	// consequence has to ride the slot, beside the epoch it will write.
	const confirm_at = card.indexOf("<Confirm");
	assert.ok(confirm_at > -1, "the confirm exists");
	assert.match(
		card.slice(confirm_at),
		/\{CONSEQUENCE\}/,
		"the confirm carries the consequence",
	);
	assert.match(card.slice(confirm_at), /epoch\s*\{plan\.epoch \+ 1\}/);
});

test("the card says which wins when the env and the record disagree", () => {
	assert.match(ENV_VS_RECORD, /TALEBOX_ADDR/);
	assert.match(ENV_VS_RECORD, /record wins/);
	assert.match(ENV_VS_RECORD, /restart/);
	assert.match(card, /\{ENV_VS_RECORD\}/);
});
