/**
 * The claims table, read (docs/auth_super.md, §11).
 *
 * The rows below are `config/claims.toml`'s, trimmed to the options a test
 * can hold in its head — and the last test reads the TOML itself, because the
 * one thing `Claims.svelte` may never learn is a claim's *name*: `empty` is
 * what separates a set that defaults to yes from one that defaults to no, and
 * a row that lost it would silently flip every toggle on the page.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
	all_by_default,
	chosen,
	decode,
	effective,
	for_everyone,
	locked,
	origin,
	strangers,
	summary,
	toggle,
} from "./claims.js";

const LIMIT = {
	name: "media_limit",
	title: "Room for photos and video",
	kind: "bytes",
	who: "admin",
	resting: "no limit",
	sentence: "How much this person's media may take up.",
	options: [],
};
const TOOLS = {
	name: "tools",
	title: "Tools the assistant may use for them",
	kind: "set_of",
	who: "admin",
	everyone: false,
	empty: "all",
	resting: "the box's list",
	sentence: "Within what the box allows.",
	options: [
		{ name: "web_search", sentence: "Searches the web." },
		{ name: "weather", sentence: "Looks up the forecast." },
		{ name: "gen_image", sentence: "Draws a picture." },
	],
};
const CAPS = {
	name: "caps",
	title: "Grants",
	kind: "set_of",
	who: "admin",
	everyone: false,
	empty: "none",
	resting: "none",
	sentence: "A grant opens one door and nothing else.",
	options: [
		{ name: "status:read", sentence: "Sees the safety screen." },
		{ name: "lanli:read", sentence: "Reads the librarian's facts." },
	],
};
const PHOTO = {
	name: "photo",
	title: "Photo",
	kind: "text",
	who: "member",
	resting: "none",
	sentence: "Their face, set on their own Account.",
	options: [],
};
const SHAPE = [LIMIT, TOOLS, CAPS, PHOTO];

const GB = 2 ** 30;
const size = (n) => `${Math.round(n / GB)} GB`;

test("a value reads the same out of both wire shapes", () => {
	// `UserView` JSON-encodes every claim into a string; an invite and the
	// household's defaults carry the real thing.
	assert.equal(decode("text", '"babab_dabab"'), "babab_dabab");
	assert.equal(decode("text", "babab_dabab"), "babab_dabab");
	assert.equal(decode("bytes", "5368709120"), 5 * GB);
	assert.equal(decode("bytes", 5 * GB), 5 * GB);
	assert.deepEqual(decode("set_of", '["weather"]'), ["weather"]);
	assert.deepEqual(decode("set_of", ["weather"]), ["weather"]);
	// Forgiving the way `claims::set_parse` is: a lone string is a list of one.
	assert.deepEqual(decode("set_of", '"weather"'), ["weather"]);
	assert.equal(decode("text", undefined), undefined);
});

test("empty means all of them for tools, and none for grants", () => {
	assert.equal(all_by_default(TOOLS), true);
	assert.equal(all_by_default(CAPS), false);
	assert.deepEqual(chosen(TOOLS, undefined), [
		"web_search",
		"weather",
		"gen_image",
	]);
	assert.deepEqual(chosen(CAPS, undefined), []);
});

test("the box's list is a ceiling over a person's", () => {
	const ceiling = { tools: ["weather", "gen_image"] };
	assert.deepEqual(chosen(TOOLS, undefined, ceiling), ["weather", "gen_image"]);
	// …and turning one off writes the explicit list, still within the ceiling.
	assert.deepEqual(toggle(TOOLS, undefined, "weather", ceiling), ["gen_image"]);
});

test("the first toggle off writes the list, and the last one back on clears it", () => {
	const off_one = toggle(TOOLS, undefined, "web_search");
	assert.deepEqual(off_one, ["weather", "gen_image"]);
	// Back to what the box says, which is the key's absence — not a list of all.
	assert.equal(toggle(TOOLS, off_one, "web_search"), null);
});

test("there is no way to say *none* of the tools, so the last one stays on", () => {
	// An empty list reads as all of them, so a tap that would write one is
	// refused rather than quietly meaning the opposite.
	assert.equal(toggle(TOOLS, ["weather"], "weather"), undefined);
});

test("a grant goes on by itself and takes the claim off the record when it goes", () => {
	assert.deepEqual(toggle(CAPS, undefined, "status:read"), ["status:read"]);
	assert.equal(toggle(CAPS, ["status:read"], "status:read"), null);
});

test("a control says where its value came from", () => {
	const defaults = { media_limit: 5 * GB };
	assert.equal(origin("media_limit", { media_limit: 2 * GB }, defaults), "set");
	assert.equal(origin("media_limit", {}, defaults), "everyone");
	assert.equal(origin("tools", {}, defaults), "resting");
	// …and what the record actually gets is its own, else the household's.
	assert.equal(effective("media_limit", {}, defaults), 5 * GB);
	assert.equal(effective("media_limit", { media_limit: 0 }, defaults), 0);
});

test("the summary is a sentence, never a count", () => {
	// In the table's order, which is the order every screen draws the
	// controls in — §11's own example says the same things starting from
	// the size, and `config/claims.toml` starts from `media_limit`.
	const claims = {
		media_limit: 5 * GB,
		caps: ["status:read"],
		tools: ["weather", "gen_image"],
	};
	assert.equal(
		summary(SHAPE, claims, { bytes: size }),
		"5 GB of media · no web search · status:read"
	);
});

test("nobody's claims say so in words", () => {
	assert.equal(summary(SHAPE, {}, { bytes: size }), "nothing yet");
	assert.equal(summary(SHAPE, {}, { bytes: size, you: true }), "You get what everyone gets.");
});

test("the household's show through a person's", () => {
	const defaults = { media_limit: 5 * GB };
	assert.equal(
		summary(SHAPE, { caps: ["status:read"] }, { bytes: size, defaults }),
		"5 GB of media · status:read"
	);
});

test("a member reads theirs in the second person", () => {
	const claims = {
		media_limit: 5 * GB,
		caps: ["status:read"],
		tools: ["weather"],
	};
	assert.equal(
		summary(SHAPE, claims, { bytes: size, you: true }),
		"You have 5 GB of media · no web search, no gen image · you hold status:read."
	);
});

test("a photo is not an allowance, so it isn't in the sentence", () => {
	assert.equal(summary(SHAPE, { photo: "babab_dabab" }, { bytes: size }), "nothing yet");
});

test("a claim the table never heard of is named, not hidden", () => {
	assert.deepEqual(
		strangers(SHAPE, { groups: ["founder"], media_limit: 5 * GB }),
		["groups"]
	);
	assert.equal(summary(SHAPE, { groups: ["founder"] }, { bytes: size }), "groups");
});

test("the household page offers the media room, not a second tools list", () => {
	// The box's own knob (`assistant.tools`) is the one tools list on the
	// settings page, and a grant is given to somebody — both stay a person's.
	assert.deepEqual(
		for_everyone(SHAPE, {}).map((c) => c.name),
		["media_limit"],
	);
});

test("a leftover household default is still drawn, so it can be taken off", () => {
	assert.deepEqual(
		for_everyone(SHAPE, { tools: ["weather"] }).map((c) => c.name),
		["media_limit", "tools"],
	);
	// …and gone is gone: × it off and the control leaves with it.
	assert.deepEqual(
		for_everyone(SHAPE, {}).map((c) => c.name),
		["media_limit"],
	);
});

test("`empty` is the contract, and every set_of in the table declares it", () => {
	// `Claims.svelte` knows no claim by name: `empty` is the whole difference
	// between a set that defaults to yes and one that defaults to no. A
	// `set_of` row that forgot it would quietly become a grant.
	const toml = readFileSync(
		new URL("../../../config/claims.toml", import.meta.url),
		"utf8"
	);
	assert.match(toml, /name = "tools"[\s\S]*?empty = "all"/);
	assert.match(toml, /name = "caps"[\s\S]*?empty = "none"/);
	// …and both are a person's, never a household default (`for_everyone`).
	assert.match(toml, /name = "tools"[\s\S]*?everyone = false/);
	assert.match(toml, /name = "caps"[\s\S]*?everyone = false/);

	// Every `set_of` says which it is — a row is `[[claim]]`-separated, and a
	// `kind = "set_of"` without an `empty` beside it is the failure this pins.
	for (const row of toml.split("[[claim]]").slice(1)) {
		if (/kind = "set_of"/.test(row))
			assert.match(row, /empty = "(all|none)"/, `a set_of with no empty: ${row.slice(0, 80)}`);
	}

	assert.equal(all_by_default({ empty: "all" }), true);
	assert.equal(all_by_default({ empty: "none" }), false);
	assert.equal(all_by_default({}), false, "anything but all is none");
	assert.equal(
		all_by_default({ resting: "the box's list" }),
		false,
		"prose is not a flag"
	);
});

test("a claim the table marks `super` is locked for anybody else's hand", () => {
	// The door refuses an admin either way (`auth::claims::keeper_only_change`,
	// on a person's record and on an invite), so the page must not offer a
	// switch that cannot move — `keeper` is whether the *viewer* is a super.
	const STYLE = {
		name: "style",
		title: "Picture styles",
		kind: "set_of",
		who: "super",
		everyone: false,
		empty: "none",
		resting: "none",
		options: [{ name: "woman", sentence: "…" }],
	};
	assert.equal(locked(STYLE, false), true);
	assert.equal(locked(STYLE, true), false, "the keeper's own hand is not locked");
	assert.equal(locked(TOOLS, false), false, "an admin claim is an admin's");
	assert.equal(locked(undefined, false), false, "absent is not locked");

	// …and the table says so, in its own words.
	const toml = readFileSync(
		new URL("../../../config/claims.toml", import.meta.url),
		"utf8"
	);
	assert.match(toml, /name = "style"[\s\S]*?who = "super"/);
	assert.match(toml, /name = "style"[\s\S]*?everyone = false/);
});
