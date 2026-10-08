/**
 * The `zone` control, pinned where it can be.
 *
 * web's `node --test` has no DOM lane (`docs/app_testing.md`, lane 3), so this
 * reads the file that owns the rule — the same source-guard shape
 * `users.test.js` next door uses, and `strip_comments` so a commented-out
 * control is not mistaken for a live one.
 *
 * What it cannot prove is what the box answered with: whether the list really
 * arrives, whether a `<select>` with ~440 options behaves. The list itself is
 * `common::household::zones` and is pinned on that side
 * (`household::tests::the_offered_list_is_the_boxes_and_has_no_aliases`); what
 * is pinned here is that this control draws *that* list and nothing of its own.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { strip_comments } from "../../lint_islands.js";

const src = strip_comments(readFileSync(new URL("./Knob.svelte", import.meta.url), "utf8"));

test("a zone row is a select over the box's list, not a field", () => {
	// The branch exists, and it is a `<select>` drawn *before* the `text` arm
	// the kind used to take — a control that has moved must not leave the old
	// one reachable.
	const zone_at = src.indexOf('knob.kind === "zone"');
	const text_at = src.indexOf('knob.kind === "text"');
	assert.ok(zone_at > -1, "no zone arm");
	assert.ok(zone_at < text_at, "the zone arm sits after the text one");

	const arm = src.slice(zone_at, text_at);
	assert.match(arm, /<select\b/, "a select");
	assert.ok(!/<input\b/.test(arm), "…and no field beside it");

	// **The empty row is not nothing**: it is the shipped default, *the
	// machine's own zone* — the one value a person cannot check by reading a
	// list, so the row says it in words.
	assert.match(arm, /<option value="">This machine's own zone<\/option>/);

	// The groups are the option's own name — `America/New_York` is `America`,
	// `New York` — so the page invents no region vocabulary and a name the box
	// adds tomorrow lands under a group by itself.
	assert.match(src, /o\.name\.split\("\/"\)/, "the region is the name's own segment");
	assert.match(arm, /<optgroup label=\{region\}>/);

	// A name in force that the box's list does not carry — an alias set from
	// the installer's env (`US/Eastern`) — keeps an option of its own, or the
	// next Save would silently drop it (the same shape the `binding` control
	// uses for a row that has left the catalogue).
	assert.match(arm, /stray_zone/);
	assert.match(src, /\$: stray_zone = value && !options\.some\(\(o\) => o\.name === value\)/);
});

test("the group's summary line doesn't call an unset zone 'none'", () => {
	// The digest under the group header is the group's own words
	// (`Settings.svelte`'s `said`), and for this kind empty is a fact about the
	// box rather than an absence — `none` is what `catalogue` and `binding`
	// say, and it would read as "this house has no clock".
	const settings = strip_comments(
		readFileSync(new URL("./Settings.svelte", import.meta.url), "utf8")
	);
	assert.match(settings, /case "zone":[\s\S]{0,240}?the machine's own/);
});
