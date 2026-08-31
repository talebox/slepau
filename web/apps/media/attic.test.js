import test from "node:test"
import assert from "node:assert"
import {
	PAGE,
	MACHINES_PATH,
	segments_of,
	attic_path,
	crumbs_of,
	row_label,
	next_query,
	apply_page,
	preview_kind,
	row_emoji,
	pretty_mtime,
	thumb_href,
	wants_thumb,
} from "./attic.js"

test("a splat walks into folder names, and back into an encoded path", () => {
	assert.deepEqual(segments_of(""), [])
	assert.deepEqual(segments_of(undefined), [])
	assert.deepEqual(segments_of("hosts/anna-laptop/home"), [
		"hosts",
		"anna-laptop",
		"home",
	])
	// Stray slashes (a trailing one, a doubled one) never become folders
	assert.deepEqual(segments_of("/hosts//home/"), ["hosts", "home"])

	assert.equal(attic_path([]), "/machines")
	assert.equal(
		attic_path(["hosts", "anna-laptop"]),
		"/machines/hosts/anna-laptop"
	)
	// Names are the filesystem's: spaces, #, ? and % must survive the URL.
	// The router decodes per segment on the way in, so this must round-trip.
	const rough = ["my files", "50% off?.txt", "#1"]
	const path = attic_path(rough)
	assert.deepEqual(
		path
			.split("/")
			.slice(2) // "", "machines"
			.map(decodeURIComponent),
		rough
	)
	// …and a name with a slash-in-disguise can't escape its segment
	assert.ok(!attic_path(["a/b"]).includes("a/b"))
	// Every link this file builds walks through the one constant
	assert.ok(attic_path([]).startsWith(MACHINES_PATH))
})

test("crumbs start at your machines and walk down, each with its own path", () => {
	assert.deepEqual(crumbs_of([]), [
		{ name: "Your machines", path: "/machines" },
	])
	assert.deepEqual(crumbs_of(["hosts", "anna-laptop"]), [
		{ name: "Your machines", path: "/machines" },
		{ name: "hosts", path: "/machines/hosts" },
		{ name: "anna-laptop", path: "/machines/hosts/anna-laptop" },
	])
})

test("machine roots say where the files came from; everything else is its name", () => {
	// Straight under hosts/: a whole machine
	assert.equal(row_label(["hosts"], "anna-laptop"), "from anna-laptop")
	// The top, and anywhere deeper: just the name
	assert.equal(row_label([], "hosts"), "hosts")
	assert.equal(row_label(["hosts", "anna-laptop"], "home"), "home")
	assert.equal(row_label(["tree"], "photos"), "photos")
})

test("paging resumes past the last name shown and folds pages in order", () => {
	assert.deepEqual(next_query([]), { limit: PAGE })
	assert.deepEqual(next_query([{ name: "a" }, { name: "b" }], 10), {
		after: "b",
		limit: 10,
	})
	let shown = { entries: [], more: true }
	shown = apply_page(shown.entries, {
		entries: [{ name: "a" }, { name: "b" }],
		more: true,
	})
	assert.deepEqual(next_query(shown.entries, 2), { after: "b", limit: 2 })
	shown = apply_page(shown.entries, { entries: [{ name: "c" }], more: false })
	assert.deepEqual(
		shown.entries.map((e) => e.name),
		["a", "b", "c"]
	)
	assert.equal(shown.more, false)
	// A server that omits fields never throws a page at the wall
	assert.deepEqual(apply_page(undefined, {}), { entries: [], more: false })
})

test("a file previews as what raw bytes can honestly show", () => {
	assert.equal(preview_kind("IMG_2041.JPG"), "image")
	assert.equal(preview_kind("clip.webm"), "video")
	assert.equal(preview_kind("song.flac"), "audio")
	assert.equal(preview_kind("notes.md"), "text")
	// svg is text on purpose: as an <img> the blob door's octet-stream
	// wouldn't render it, but its source always reads
	assert.equal(preview_kind("logo.svg"), "text")
	// Whatever the browser can't show inline is a download, not a promise
	assert.equal(preview_kind("resume_final_v2.docx"), null)
	assert.equal(preview_kind("scan.pdf"), null)
	assert.equal(preview_kind("backup.tar.gz"), null)
	assert.equal(preview_kind("no_extension"), null)
	assert.equal(preview_kind(undefined), null)
})

test("thumbs ask by content hash, and only for kinds the door will thumb", () => {
	const b3 = "ab".repeat(32)
	assert.equal(thumb_href({ blake3: b3 }), `/media/blob/${b3}/thumb`)

	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "IMG_2041.JPG" }))
	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "clip.MOV" }))
	// The old machines' classics: formats a browser can't show raw still
	// thumb, because the server's converters render them
	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "photo.heic" }))
	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "shot.CR2" }))
	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "logo.svg" }))

	// No bytes yet, or not a file: no request at all
	assert.ok(!wants_thumb({ kind: "file", name: "IMG.jpg" }))
	assert.ok(!wants_thumb({ kind: "dir", blake3: b3, name: "photos" }))
	assert.ok(!wants_thumb({ kind: "symlink", blake3: b3, name: "a.jpg" }))
	// Kinds the door 204s aren't even asked
	assert.ok(!wants_thumb({ kind: "file", blake3: b3, name: "notes.md" }))
	assert.ok(!wants_thumb({ kind: "file", blake3: b3, name: "song.flac" }))
	assert.ok(!wants_thumb({ kind: "file", blake3: b3, name: "no_extension" }))
	assert.ok(!wants_thumb(undefined))
})

test("every row has a glyph, and never throws on a sparse entry", () => {
	assert.equal(row_emoji({ kind: "dir" }), "📁")
	assert.equal(row_emoji({ kind: "symlink", name: "x" }), "🔗")
	assert.equal(row_emoji({ kind: "file", name: "a.png" }), "🖼️")
	assert.equal(row_emoji({ kind: "file", name: "mystery.bin" }), "📦")
	assert.equal(row_emoji({ kind: "file" }), "📦")
})

test("dates are short, and the year appears once it isn't this one", () => {
	const now = new Date("2026-08-29T12:00:00Z")
	// mtime is nanoseconds since epoch
	const june = Date.UTC(2026, 5, 15, 12) * 1e6
	const old = Date.UTC(2021, 2, 3, 12) * 1e6
	assert.equal(pretty_mtime(june, "en-US", now), "Jun 15")
	assert.equal(pretty_mtime(old, "en-US", now), "Mar 3, 2021")
	// No date is no words, not "Jan 1, 1970"
	assert.equal(pretty_mtime(0), "")
	assert.equal(pretty_mtime(undefined), "")
})
