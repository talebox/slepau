/**
 * The overlay's two-leg ask, held pure (`search_rows.js`): which ids the
 * librarian's answer hands the page, which field titles a row, and what
 * happens when one of the two doors is missing. `store.js` itself reaches
 * for `@utils/network`, the `.ts` stores and Svelte, so the ask lives
 * outside it — the split `remove_line.js` gave the delete toast — and
 * `store.test.js` holds the store's call site to this module by source.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { named_ids, row_title, merge_rows, rows_for } from "./search_rows.js"
import { holds } from "../../common/utils/match.js"

/** The photo from the report: timestamp-named, and the caption is what the
 * librarian matched — the query that answered "No hits." before this wire. */
const insect = {
	media: "aaaa-bbbb",
	b3: "c1",
	name: "2025-05-30T11:44:04-04:00.png",
	caption: "A close-up of a small, pale insect with long legs and fine hairs, resting on a green leaf.",
	score: 7,
}

test("the household's match: every word a prefix, mid-word finds nothing", () => {
	assert.ok(holds("lake_house.jpg", "lake"), "lake finds lake_house.jpg")
	assert.ok(holds("A paddle boat floats on a lake.", "paddle"))
	assert.ok(holds("A close-up of a small, pale insect…", "small insect"), "words need not be adjacent")
	assert.ok(holds("2025-05-30T11:44:04-04:00.png", "2025-05-30"))
	assert.ok(!holds("lake_house.jpg", "ake"), "a mid-word fragment finds nothing")
	assert.ok(!holds("A close-up of a small, pale insect…", "small paddle"), "every word must land")
	assert.ok(!holds("", "insect"))
	assert.ok(!holds("insect", ""), "nothing asked accounts for nothing")
})

test("a filename that accounts for the query titles itself", () => {
	assert.equal(row_title(insect.name, insect.caption, "2025-05-30"), insect.name)
	assert.equal(row_title(insect.name, insect.caption, "11-44"), insect.name)
})

test("the caption titles the row when it is what matched and the name does not", () => {
	assert.equal(row_title(insect.name, insect.caption, "insect"), insect.caption)
	assert.equal(row_title(insect.name, insect.caption, "pale legs"), insect.caption)
	assert.equal(row_title("", insect.caption, "insect"), insect.caption)
})

test("no caption, or a match in neither field, leaves the name", () => {
	assert.equal(row_title(insect.name, null, "insect"), insect.name)
	assert.equal(row_title(insect.name, "", "insect"), insect.name)
	// The hit was a tag or a told word — a field this row holds no words
	// for — so a caption that doesn't mention the query would explain
	// nothing, and the name is what the row is.
	assert.equal(row_title(insect.name, insect.caption, "holiday"), insect.name)
})

test("named_ids: media only, deduped, in the librarian's best-first order", () => {
	assert.deepEqual(
		named_ids([insect, { b3: "c2", name: "a folder, not a record" }, { media: "cccc-dddd" }, insect]),
		["aaaa-bbbb", "cccc-dddd"],
	)
	assert.deepEqual(named_ids(undefined), [])
	assert.deepEqual(named_ids([{ media: "" }, { media: 7 }]), [], "an id-less fact has nothing to hand on")
})

test("one row per id: the page's order, then a named hit the page's cut dropped", () => {
	const rows = merge_rows(
		[{ id: "cccc-dddd", name: "b.png" }, { id: "cccc-dddd", name: "b.png" }],
		[insect, { media: "cccc-dddd", name: "b.png", caption: "another insect" }],
		"insect",
	)
	assert.deepEqual(rows, [
		{ id: "cccc-dddd", title: "another insect" },
		{ id: "aaaa-bbbb", title: insect.caption },
	])
})

test("a librarian row with no media has no link to give, so it is never a row", () => {
	assert.deepEqual(merge_rows([], [{ b3: "c9", name: "a word, not a record" }], "word"), [])
})

test("the librarian's ids ride into the page's ask, and the page's rows come back titled", async () => {
	const asks = []
	const rows = await rows_for("insect", {
		lanli: async (query) => {
			assert.equal(query, "insect")
			return [insect, { media: "cccc-dddd", b3: "c2", name: "b.png", caption: "another insect" }]
		},
		media: async (query, ids) => {
			asks.push([query, ids])
			return [
				{ id: "cccc-dddd", name: "b.png" },
				{ id: "aaaa-bbbb", name: insect.name },
			]
		},
	})
	assert.deepEqual(asks, [["insect", ["aaaa-bbbb", "cccc-dddd"]]])
	assert.deepEqual(rows, [
		{ id: "cccc-dddd", title: "another insect" },
		{ id: "aaaa-bbbb", title: insect.caption },
	])
})

test("a failing, refusing or absent librarian never blanks the name hits", async () => {
	const asks = []
	const media = async (query, ids) => {
		asks.push(ids)
		return [{ id: "eeee-ffff", name: "insect-party.png" }]
	}
	const doorways = [
		() => Promise.reject("429 librarian holding off (5000ms)"),
		() => {
			throw new Error("offline")
		},
		() => undefined,
		() => ({ nope: "not an array" }),
	]
	for (const lanli of doorways) {
		const rows = await rows_for("insect", { lanli, media })
		assert.deepEqual(rows, [{ id: "eeee-ffff", title: "insect-party.png" }])
	}
	assert.deepEqual(asks, [[], [], [], []], "no ids is exactly the old filename-only ask")
})

test("a blank query answers [] and knocks on neither door", async () => {
	let asked = 0
	const ask = {
		lanli: () => {
			asked++
			return []
		},
		media: () => {
			asked++
			return []
		},
	}
	assert.deepEqual(await rows_for("", ask), [])
	assert.deepEqual(await rows_for("   ", ask), [])
	assert.deepEqual(await rows_for(undefined, ask), [])
	assert.equal(asked, 0)
})

test("the query is cut the way the overlay cuts it, before either door sees it", async () => {
	const seen = []
	await rows_for("  insect ", {
		lanli: (query) => {
			seen.push(["lanli", query])
			return []
		},
		media: (query, ids) => {
			seen.push(["media", query, ids])
			return []
		},
	})
	assert.deepEqual(seen, [
		["lanli", "insect"],
		["media", "insect", []],
	])
})

test("the page's own failure still rejects — the overlay renders a failed source", async () => {
	await assert.rejects(
		rows_for("insect", {
			lanli: async () => [insect],
			media: async () => {
				throw "502 bad gateway"
			},
		}),
		(err) => err === "502 bad gateway",
	)
})
