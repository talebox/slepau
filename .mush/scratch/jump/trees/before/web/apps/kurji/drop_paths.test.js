import test from "node:test"
import assert from "node:assert"
import { drop_dir, picked, walk_entry, drops_from_data_transfer, path_headers } from "./drop_paths.js"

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
	// A plain picker's `File` may carry no `webkitRelativePath` at all
	// (the folder picker is what adds one): it is a bare drop, never a
	// crash or a path spelled `undefined`.
	const bare = { name: "c.jpg" }
	assert.deepEqual(picked([bare]), [{ file: bare, path: "" }])
})

// ── walk_entry / drops_from_data_transfer — mock `FileSystemEntry`s, no DOM ──

const file_entry = (full_path, file = { name: full_path.split("/").pop() }) => ({
	isFile: true,
	isDirectory: false,
	fullPath: full_path,
	file: (res) => res(file),
})

/** A directory whose `readEntries` hands back `children` in one batch, then
 * the empty batch that ends the read — the real API's own contract. */
const dir_entry = (children) => ({
	isFile: false,
	isDirectory: true,
	createReader: () => {
		let batches = [children, []]
		return { readEntries: (res) => res(batches.shift() ?? []) }
	},
})

test("walk_entry reads a plain file by its fullPath", async () => {
	const out = await walk_entry(file_entry("/Photos 2019/june/x.jpg"))
	assert.equal(out.length, 1)
	assert.equal(out[0].path, "Photos 2019/june")
	assert.equal(out[0].file.name, "x.jpg")
})

test("walk_entry recurses into nested folders, batch by batch", async () => {
	const nested = dir_entry([file_entry("/Trip/day 2/b.jpg")])
	const root = dir_entry([file_entry("/Trip/a.jpg"), nested])
	const out = await walk_entry(root)
	assert.deepEqual(out.map((v) => v.path).sort(), ["Trip", "Trip/day 2"])
})

test("walk_entry answers nothing for neither a file nor a directory", async () => {
	assert.deepEqual(await walk_entry({ isFile: false, isDirectory: false }), [])
})

test("drops_from_data_transfer walks folder entries and keeps bare files bare", async () => {
	const items = [
		{
			kind: "file",
			webkitGetAsEntry: () => dir_entry([file_entry("/Trip/a.jpg")]),
			getAsFile: () => ({ name: "a.jpg" }),
		},
		{ kind: "file", webkitGetAsEntry: () => null, getAsFile: () => ({ name: "loose.jpg" }) },
		{ kind: "string" }, // a dragged text snippet, not a file — ignored
	]
	const out = await drops_from_data_transfer({ items })
	assert.deepEqual(
		out.map((v) => ({ name: v.file.name, path: v.path })),
		[
			{ name: "a.jpg", path: "Trip" },
			{ name: "loose.jpg", path: "" },
		],
	)
})

test("drops_from_data_transfer falls back to bare files with no item list", async () => {
	const files = [{ name: "a.jpg" }, { name: "b.jpg" }]
	assert.deepEqual(await drops_from_data_transfer({ files }), [
		{ file: files[0], path: "" },
		{ file: files[1], path: "" },
	])
	assert.deepEqual(await drops_from_data_transfer(undefined), [])
})

test("the X-Path header is percent-encoded UTF-8, absent for a bare drop", () => {
	assert.deepEqual(path_headers("Photos 2019/june"), {
		"X-Path": encodeURIComponent("Photos 2019/june"),
	})
	assert.deepEqual(path_headers("Été 2019"), { "X-Path": encodeURIComponent("Été 2019") })
	assert.deepEqual(path_headers(""), {})
	assert.deepEqual(path_headers(undefined), {})
})
