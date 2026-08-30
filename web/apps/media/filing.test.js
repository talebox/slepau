import test from "node:test"
import assert from "node:assert"
import {
	open_count,
	group_title,
	strip_line,
	shrug,
	run_ops,
} from "./filing.js"

const groups = [
	{ batch: "dates", count: 3012, unsure: [] },
	{
		batch: "label/home/apartment-2021",
		count: 12,
		unsure: [{ id: "a" }, { id: "b" }],
	},
]

test("the count sums sure rows and the tail, and shrugs at nonsense", () => {
	assert.equal(open_count(groups), 3026)
	assert.equal(open_count([]), 0)
	assert.equal(open_count(undefined), 0)
	assert.equal(open_count("502 nope"), 0)
})

test("groups wear names, never tiers or batch numbers", () => {
	assert.equal(group_title(groups[0]), "by the day they were taken")
	assert.equal(group_title(groups[1]), "home/apartment-2021")
	assert.equal(group_title(undefined), "")
})

test("the strip says one line, or nothing", () => {
	const line = strip_line(groups)
	assert.match(line, /^The librarian wants to file 3.026 files — look\?$/u)
	assert.equal(strip_line([]), "")
	assert.equal(
		strip_line([{ batch: "dates", count: 1, unsure: [] }]),
		"The librarian wants to file 1 file — look?",
	)
})

test("ops run in order, seqs fold into the undo, a mkdir 409 is a shrug", async () => {
	const ops = [
		{ door: "mkdir", body: { parent: "", name: "photos" } },
		{ door: "mkdir", body: { parent: "photos", name: "2019" } },
		{ door: "link", body: { parent: "photos/2019", name: "a.jpg", blake3: "aa" } },
		{ door: "link", body: { parent: "photos/2019", name: "b.jpg", blake3: "bb" } },
	]
	const calls = []
	let seq = 10
	const post = async (path, body) => {
		calls.push([path, body])
		if (body.name === "photos") throw new Error("409 'photos' is already there.")
		if (body.name === "b.jpg") throw new Error("409 'b.jpg' is already there.")
		return { id: "x", seqs: [seq++] }
	}
	const done = await run_ops(ops, post)
	assert.deepEqual(
		calls.map(([p]) => p),
		[
			"/media/tree/mkdir",
			"/media/tree/mkdir",
			"/media/tree/link",
			"/media/tree/link",
		],
		"every op knocked, in order",
	)
	assert.equal(done.filed, 1, "the refused link didn't count itself")
	assert.deepEqual(done.seqs, [10, 11], "only journaled ops feed the undo")
	assert.equal(done.skipped.length, 1, "the existing folder was a shrug…")
	assert.match(done.skipped[0].said, /b\.jpg/, "…the taken name was not")
})

test("a shrug is exactly a mkdir on an existing folder", () => {
	assert.ok(shrug({ door: "mkdir" }, "409 'x' is already there."))
	assert.ok(!shrug({ door: "link" }, "409 'x' is already there."))
	assert.ok(!shrug({ door: "mkdir" }, "500 disk on fire"))
})
