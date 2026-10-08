/**
 * The paste rule, held without a browser: `common/clipboard.js` is what a
 * clipboard carries and what a paste becomes. One cell per clipboard leg
 * (files, a `text/uri-list`, a plain path list, words), the guard's own edges,
 * the refinement an island makes of it, and the honest refusals.
 */

import { test } from "node:test"
import assert from "node:assert/strict"

import {
	GUARD,
	NOTICE,
	PASTED,
	byte_count,
	decide,
	fits_text,
	line_count,
	read_clipboard,
	read_pasted,
	refine,
} from "./clipboard.js"

/** A `DataTransfer` as a browser hands one over: files, and the flavours it
 *  will answer for. */
const clipboard = ({ files = [], flavors = {} } = {}) => ({
	files,
	types: Object.keys(flavors),
	getData: (type) => flavors[type] ?? "",
})

const FILE = { name: "cat.png", type: "image/png" }

test("the guard is the owner's three numbers, in one place", () => {
	assert.deepEqual(GUARD, { lines: 40, columns: 6, bytes: 5000 })
})

test("a refinement turns only what it is given, and never the base", () => {
	const chat = refine({ lines: 12, bytes: 1000 })
	assert.deepEqual(chat, { lines: 12, columns: 6, bytes: 1000 })
	assert.deepEqual(GUARD, { lines: 40, columns: 6, bytes: 5000 })
	chat.lines = 1
	assert.equal(GUARD.lines, 40, "a refinement is a fresh object")
	assert.deepEqual(refine(), GUARD, "no refinement is the base itself")
})

// ── what a clipboard carries ───────────────────────────────────────────────

test("a picture off a page is a file", () => {
	const clip = read_clipboard(clipboard({ files: [FILE] }))
	assert.deepEqual(clip.files, [FILE])
	assert.deepEqual(clip.paths, [])
})

test("a file manager's copy is a uri list of file URLs", () => {
	const clip = read_clipboard(
		clipboard({
			flavors: {
				"text/uri-list":
					"# copied from Files\nfile:///home/me/one.png\r\nfile:///home/me/two.pdf\n",
				"text/plain": "/home/me/one.png\n/home/me/two.pdf",
			},
		}),
	)
	assert.deepEqual(clip.paths, ["file:///home/me/one.png", "file:///home/me/two.pdf"])
})

test("a uri list of links is not a path list", () => {
	// Dragging a link out of a page: it is a URI list, and it is words.
	const clip = read_clipboard(
		clipboard({ flavors: { "text/uri-list": "https://talebox.dev/x\n" } }),
	)
	assert.deepEqual(clip.paths, [], "a link is not a place to read")
})

test("plain text that is all paths is a path list", () => {
	const clip = read_clipboard(
		clipboard({ flavors: { "text/plain": "/home/me/one.png\n~/two.pdf\n" } }),
	)
	assert.deepEqual(clip.paths, ["/home/me/one.png", "~/two.pdf"])
})

test("one plain line is words — `/usr/bin/env is the tool` is not a path", () => {
	const clip = read_clipboard(
		clipboard({ flavors: { "text/plain": "/usr/bin/env is the tool" } }),
	)
	assert.deepEqual(clip.paths, [])
	assert.equal(clip.text, "/usr/bin/env is the tool")
})

test("one `file://` line is a path: no prose has that prefix", () => {
	const clip = read_clipboard(
		clipboard({ flavors: { "text/plain": "file:///home/me/one.png" } }),
	)
	assert.deepEqual(clip.paths, ["file:///home/me/one.png"])
})

test("a table pasted as words is words, never a path list", () => {
	const clip = read_clipboard(
		clipboard({ flavors: { "text/plain": "a,b\n1,2\n" } }),
	)
	assert.deepEqual(clip.paths, [])
	assert.equal(clip.text, "a,b\n1,2\n")
})

test("a paste with nothing in it carries nothing", () => {
	assert.deepEqual(read_clipboard(clipboard()), { files: [], paths: [], text: "" })
	assert.deepEqual(read_clipboard(undefined), { files: [], paths: [], text: "" })
})

// ── the guard's teeth ──────────────────────────────────────────────────────

test("the guard's lines and bytes count the box's way", () => {
	assert.equal(line_count(""), 0)
	assert.equal(line_count("a"), 1)
	assert.equal(line_count("a\n"), 1)
	assert.equal(line_count("a\nb"), 2)
	assert.equal(line_count("a\nb\n"), 2)
	assert.equal(byte_count("é"), 2, "the guard's number is bytes, not units")
	assert.equal(byte_count(""), 0)
})

test("the edges fit exactly and not one over", () => {
	assert.equal(fits_text("\n".repeat(39) + "a", GUARD), true, "40 lines fit")
	assert.equal(fits_text("\n".repeat(40) + "a", GUARD), false, "41 do not")
	assert.equal(fits_text("a".repeat(5000), GUARD), true, "5000 bytes fit")
	assert.equal(fits_text("a".repeat(5001), GUARD), false, "5001 do not")
})

test("a refinement changes the answer for the same paste", () => {
	const words = "a\n".repeat(20)
	assert.equal(decide({ clip: { files: [], paths: [], text: words }, budget: GUARD }).action, "words")
	const chat = refine({ lines: 12 })
	assert.equal(
		decide({ clip: { files: [], paths: [], text: words }, budget: chat }).action,
		"insert",
		"a chat is not a note with a page-sized textarea",
	)
})

// ── the decision, per leg ──────────────────────────────────────────────────

test("files go to the upload door", () => {
	const call = decide({ clip: read_clipboard(clipboard({ files: [FILE] })) })
	assert.equal(call.action, "attach")
	assert.deepEqual(call.files, [FILE])
	assert.deepEqual(call.paths, [], "nothing to read: the bytes are already here")
})

test("paths are an attach where a shell can read them", () => {
	const clip = read_clipboard(
		clipboard({ flavors: { "text/uri-list": "file:///home/me/a.png\n" } }),
	)
	const call = decide({ clip, can_read_paths: true })
	assert.equal(call.action, "attach")
	assert.deepEqual(call.paths, ["file:///home/me/a.png"])
	assert.deepEqual(call.files, [])
})

test("a path paste in a browser says so, once, and says nothing else", () => {
	const clip = read_clipboard(
		clipboard({
			flavors: {
				"text/uri-list": "file:///home/me/a.png\n",
				"text/plain": "file:///home/me/a.png",
			},
		}),
	)
	const call = decide({ clip, can_read_paths: false })
	assert.equal(call.action, "say")
	assert.equal(call.why, "paths_no_shell")
	assert.equal(NOTICE[call.why], NOTICE.paths_no_shell)
	assert.match(NOTICE.paths_no_shell, /drop the files/)
})

test("words under the guard are the person's, left to the browser", () => {
	const call = decide({ clip: read_clipboard(clipboard({ flavors: { "text/plain": "hi there" } })) })
	assert.deepEqual(call, { action: "words", text: "hi there" })
})

test("words over the guard become a record, and the file is named", () => {
	const long = "x".repeat(5001)
	const call = decide({ clip: read_clipboard(clipboard({ flavors: { "text/plain": long } })) })
	assert.equal(call.action, "insert")
	assert.equal(call.text, long)
	assert.deepEqual(call.file, { name: "pasted.txt", type: "text/plain" })
	assert.deepEqual(call.file, PASTED)
})

test("a paste with nothing to take is null, not a notice", () => {
	assert.equal(decide({ clip: read_clipboard(clipboard()) }), null)
	assert.equal(decide({ clip: read_clipboard(clipboard({ flavors: { "text/plain": "  " } })) }), null)
	assert.equal(decide({}), null)
})

// ── the shell's half of a path paste ───────────────────────────────────────

test("a refused path is said, and the paths that landed still land", async () => {
	const asked = []
	const files = await read_pasted(["/a.png", "/gone.png", "/b.png"], async (path) => {
		asked.push(path)
		if (path === "/gone.png") throw new Error("Couldn't read /gone.png: no such file")
		return { name: path.slice(1) }
	})
	assert.deepEqual(asked, ["/a.png", "/gone.png", "/b.png"], "in the order pasted")
	assert.deepEqual(
		files.files.map((f) => f.name),
		["a.png", "b.png"],
	)
	assert.deepEqual(files.refused, ["Couldn't read /gone.png: no such file"])
	assert.equal(files.said, "Couldn't read /gone.png: no such file")
})

test("a door that answers nothing says nothing", async () => {
	const out = await read_pasted([], async () => {
		throw new Error("never asked")
	})
	assert.deepEqual(out, { files: [], refused: [], said: "" })
})
