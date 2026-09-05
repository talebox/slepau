import test from "node:test"
import assert from "node:assert"
import { drop_dir, picked } from "./drop_paths.js"

test("a file in a dropped folder knows its directory, folder name first", () => {
	assert.equal(drop_dir("/Photos 2019/june/x.jpg"), "Photos 2019/june")
	assert.equal(drop_dir("/Photos 2019/x.jpg"), "Photos 2019")
	// A picker's `webkitRelativePath` has no leading slash — same answer
	assert.equal(drop_dir("Photos 2019/june/x.jpg"), "Photos 2019/june")
})

test("a file dropped bare has no path", () => {
	assert.equal(drop_dir("/x.jpg"), "")
	assert.equal(drop_dir("x.jpg"), "")
	assert.equal(drop_dir(""), "")
	assert.equal(drop_dir(undefined), "")
})

test("slashes are tidied and dots dropped", () => {
	assert.equal(drop_dir("//Photos//june/x.jpg"), "Photos/june")
	assert.equal(drop_dir("/Photos/./june/../x.jpg"), "Photos/june")
	assert.equal(drop_dir("/Photos/june//x.jpg"), "Photos/june")
	// Names keep what is theirs: spaces, unicode, a backslash on Linux
	assert.equal(drop_dir("/Été 2019/día 1/x.jpg"), "Été 2019/día 1")
	assert.equal(drop_dir("/odd\\name/x.jpg"), "odd\\name")
})

test("a picker's files become drops, bare unless the picker was a folder", () => {
	const a = { name: "a.jpg", webkitRelativePath: "" }
	const b = { name: "b.jpg", webkitRelativePath: "Trip/day 2/b.jpg" }
	assert.deepEqual(picked([a, b]), [
		{ file: a, path: "" },
		{ file: b, path: "Trip/day 2" },
	])
	assert.deepEqual(picked([]), [])
})
