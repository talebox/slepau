import test from "node:test"
import assert from "node:assert"
import {
	open_count,
	group_title,
	strip_line,
	shrug,
	run_ops,
	KIND_GLYPH,
	PEEK_BYTES,
	glyph_of,
	thumb_src,
	raw_href,
	peek_init,
	has_thumb,
	can_peek,
	opens_in,
	looks_binary,
	peek_of,
	size_label,
	sure_label,
	rows_of,
	hidden_count,
	left_of,
	left_label,
	is_question,
	is_receipt,
	places_of,
	places_line,
	split_count,
	count_line,
	names_line,
	lead_of,
	hint_of,
	place_in,
	place_shown,
	place_answer,
	reply_body,
	targets_in,
	targets_line,
	ext_of,
	when_of,
	batch_answer,
	dated_line,
	WHEN_HINT,
} from "./filing.js"

/** The contract's batch: 27 polaroid scans, one question. */
const batch = {
	batch: "batch/babab_dabab",
	kind: "question",
	question: "What are these, and when?",
	count: 27,
	when_guess: "1990s",
	why: "27 scans came in together — a lake, a goose, sushi; most look like the 1990s.",
	rows: [{ id: "r1", media: "m1", name: "scan01.jpg", kind: "image" }],
	answer: { type: "date" },
}

test("a question group counts its rows, and a strip splits wants from asks", () => {
	assert.ok(is_question(batch) && !is_question(groups[0]) && !is_question(undefined))
	assert.equal(open_count([batch]), 27)
	assert.equal(open_count([...groups, batch]), 3053)
	assert.equal(
		open_count([{ kind: "question", rows: [{}, {}] }]),
		2,
		"a batch without a count is as big as its rows",
	)
	assert.deepEqual(split_count([...groups, batch]), { files: 3026, asks: 27, filed: 0 })
	assert.deepEqual(split_count(undefined), { files: 0, asks: 0, filed: 0 })
	assert.equal(group_title(batch), "What are these, and when?")
	assert.equal(group_title({ kind: "question" }), "What are these, and when?")
})

test("the strip asks, wants, or both", () => {
	assert.equal(
		strip_line([batch]),
		"The librarian has a question about 27 files — look?",
	)
	assert.equal(
		strip_line([{ kind: "question", count: 1 }]),
		"The librarian has a question about 1 file — look?",
	)
	assert.match(
		strip_line([...groups, batch]),
		/^The librarian wants to file 3.026 files and has a question — look\?$/u,
	)
})

test("a receipt says what it did and where, and counts as filed until it's seen", () => {
	const receipt = {
		group: "dates",
		batch: "dates",
		kind: "receipt",
		count: 3,
		what: "Filed 3 by the day they were taken.",
		receipt: { text: "Filed 3 by the day they were taken.", when: 1, undo: true },
		to: "tree/photos/2019/07",
		rows: [
			{ id: "r1", media: "m1", name: "b.jpg", kind: "image", to: "tree/photos/2019/07/b.jpg" },
			{ id: "r2", media: "m2", name: "a.jpg", kind: "image", to: "tree/photos/2019/07/a.jpg" },
			{ id: "r3", media: "m3", name: "c.jpg", kind: "image", to: "tree/photos/2021/12/c.jpg" },
		],
	}
	assert.ok(is_receipt(receipt) && !is_receipt(batch) && !is_receipt(undefined))
	assert.equal(open_count([receipt]), 0, "a receipt isn't waiting on anyone")
	assert.deepEqual(split_count([receipt]), { files: 0, asks: 0, filed: 3 })
	assert.equal(
		strip_line([receipt]),
		"The librarian filed 3 files by the day they were taken — look?",
	)
	assert.equal(strip_line([]), "", "seen, or nothing: the strip says nothing")
	assert.equal(group_title(receipt), "Filed 3 by the day they were taken.")
	assert.deepEqual(places_of(receipt), ["photos/2019/07", "photos/2021/12"])
	assert.equal(places_line(receipt), "photos/2019/07 and 1 more folder")
	assert.equal(places_line({ ...receipt, rows: receipt.rows.slice(0, 2) }), "photos/2019/07")
	assert.equal(
		places_line({ kind: "receipt", to: "tree/photos/2019/07" }),
		"photos/2019/07",
		"no rows yet: the card's own folder",
	)
	assert.deepEqual(lead_of(receipt), {
		n: "3",
		noun: "pictures",
		to: "photos/2019/07 and 1 more folder",
		from: "",
	})
})

test("a card counts the way a person does: PDFs, pictures, files", () => {
	const pdfs = {
		count: 2,
		rows: [
			{ id: "a", name: "2025-Form-5498.pdf", kind: "document" },
			{ id: "b", name: "2022-Form-5498.pdf", kind: "document" },
		],
	}
	assert.deepEqual(count_line(pdfs), { n: "2", noun: "PDFs" })
	assert.deepEqual(count_line({ count: 1, rows: [{ id: "a", name: "cv.pdf", kind: "document" }] }), {
		n: "1",
		noun: "PDF",
	})
	assert.deepEqual(count_line(batch), { n: "27", noun: "pictures" }, "pictures over JPGs")
	assert.deepEqual(count_line({ count: 1, rows: [{ id: "a", name: "x.jpg", kind: "image" }] }), {
		n: "1",
		noun: "picture",
	})
	assert.deepEqual(
		count_line({ count: 2, rows: [{ id: "a", name: "x.pdf", kind: "document" }, { id: "b", name: "y.docx", kind: "document" }] }),
		{ n: "2", noun: "documents" },
		"mixed extensions, one kind",
	)
	assert.deepEqual(
		count_line({ count: 3, rows: [{ id: "a", name: "x.pdf", kind: "document" }, { id: "b", name: "y.mp3", kind: "audio" }] }),
		{ n: "3", noun: "files" },
	)
	assert.deepEqual(count_line({ count: 1 }), { n: "1", noun: "file" })
	assert.deepEqual(count_line({ rows: [{}, {}] }), { n: "2", noun: "files" })
	assert.equal(ext_of("IMG_9664.CR2"), "CR2")
	assert.equal(ext_of("notes"), "")
})

test("the names line shows a few and counts the rest", () => {
	assert.equal(
		names_line({ count: 5, rows: [{ name: "a.pdf" }, { name: "b.pdf" }, { name: "c.pdf" }, { name: "d.pdf" }] }),
		"a.pdf · b.pdf · c.pdf +2 more",
	)
	assert.equal(names_line({ count: 1, rows: [{ name: "cv.pdf" }] }), "cv.pdf")
	assert.equal(names_line({ count: 0, rows: [] }), "")
})

test("a lead says how many, where to, and where from — never 'came in together'", () => {
	assert.deepEqual(lead_of({ ...groups[1], rows: [{ id: "a", name: "x.jpg", kind: "image" }], from: "laptop · flat" }), {
		n: "12",
		noun: "pictures",
		to: "home/apartment-2021",
		from: "laptop · flat",
	})
	const q = lead_of({ ...batch, from: "dropped by hand, Sep 4 2026" })
	assert.equal(q.to, "", "a question proposes no place")
	assert.equal(q.from, "dropped by hand, Sep 4 2026")
	assert.doesNotMatch(JSON.stringify(q), /came in together/)
})

test("the field's hint follows what the card asks for", () => {
	assert.match(hint_of({ kind: "action" }), /^Not there\?/)
	assert.match(hint_of({ kind: "question", answer: { type: "date" } }), /^When was this\?/)
	assert.match(hint_of({ kind: "question", answer: { type: "label" } }), /^Where should it go\?/)
	assert.match(hint_of({ kind: "question", answer: { type: "name" } }), /say where it goes/)
})

test("a place is read out of what a person types, and only a place", () => {
	assert.deepEqual(place_in("put it in resumes"), { place: "resumes", words: "put it in resumes" })
	assert.deepEqual(place_in("Put them under finances/taxes please."), {
		place: "finances/taxes",
		words: "Put them under finances/taxes please",
	})
	assert.equal(place_in("this goes in the insurance folder")?.place, "insurance")
	assert.equal(place_in("move to resumes")?.place, "resumes")
	assert.equal(place_in("home/finances/taxes")?.place, "home/finances/taxes", "a slashed path is a place")
	assert.equal(place_in("tree/home/x/")?.place, "home/x")
	assert.equal(place_in("-> home/x")?.place, "home/x")
	assert.equal(place_in("in resumes")?.place, "resumes")
	assert.equal(
		place_in("these are Diego's, put them in home/photos/2019 :)")?.place,
		undefined,
		"a trailing smiley is not part of a path, and the sentence isn't only a place",
	)
	assert.equal(place_in("these are Diego's, put them in home/photos/2019")?.place, "home/photos/2019")
	assert.equal(place_in("resumes"), null, "one word is not a place unless asked where")
	assert.equal(place_in("resumes", true)?.place, "resumes")
	assert.equal(place_in("1999", true), null, "a year is never a place")
	assert.equal(place_in("Diego sleeping lol"), null)
	assert.equal(place_in("I put these in 2019 in the attic"), null, "a when inside a story")
	assert.equal(place_in("yes"), null)
	assert.equal(place_in(""), null)
	assert.equal(place_shown("resumes"), "home/resumes")
	assert.equal(place_shown("tree/home/x/"), "home/x")
	assert.equal(place_shown("photos/2019"), "photos/2019", "a root stays a root")
	assert.equal(place_shown(""), "")
	assert.deepEqual(place_answer("part/x", "resumes"), {
		group: "part/x",
		batch: "part/x",
		answer: { to: "resumes" },
	})
	assert.deepEqual(place_answer("part/x", "resumes", " mine "), {
		group: "part/x",
		batch: "part/x",
		answer: { to: "resumes", text: "mine" },
	})
	assert.deepEqual(reply_body("part/x", " not taxes "), { group: "part/x", batch: "part/x", text: "not taxes" })
	assert.deepEqual(place_answer("part/x", "work/dls", "", ["r2"]), {
		ids: ["r2"],
		answer: { to: "work/dls" },
	})
})

test("a reply that names a file moves that file, not the card", () => {
	const rows = [
		{ id: "r1", name: "png_1_keyboard.png" },
		{ id: "r2", name: "webm_1_robot_baile_vuelta_pulgar_1782786703247.webm" },
	]
	const found = place_in("put robot under work/dls")
	assert.equal(found.place, "work/dls")
	assert.deepEqual(
		targets_in("put robot under work/dls", rows, found).map((r) => r.id),
		["r2"],
	)
	assert.deepEqual(targets_in("put it in resumes", rows, place_in("put it in resumes")), [], "nothing named: the card")
	assert.deepEqual(
		targets_in("the keyboard and the robot go in home/toys", rows, place_in("the keyboard and the robot go in home/toys")).map((r) => r.id),
		["r1", "r2"],
	)
	assert.deepEqual(targets_in("work/dls", rows, place_in("work/dls")), [], "the place's own words name no file")
	assert.deepEqual(targets_in("", rows), [])
	assert.equal(targets_line([rows[1]]), rows[1].name)
	assert.equal(targets_line(rows), "png_1_keyboard.png and webm_1_robot_baile_vuelta_pulgar_1782786703247.webm")
	assert.equal(targets_line([{ name: "a" }, { name: "b" }, { name: "c" }]), "3 files")
	assert.equal(targets_line([]), "them")
})

test("a date is a year, a month or a day — tidied, or refused", () => {
	assert.equal(when_of("1999"), "1999")
	assert.equal(when_of(" 1999 "), "1999")
	assert.equal(when_of("1999-07"), "1999-07")
	assert.equal(when_of("1999-7"), "1999-07", "a month gets its zero")
	assert.equal(when_of("1999/07/04"), "1999-07-04", "slashes are dashes")
	assert.equal(when_of("1999.7.4"), "1999-07-04")
	assert.equal(when_of("2000-02-29"), "2000-02-29", "a leap day exists")
	assert.equal(when_of("1999-02-29"), null, "…only in a leap year")
	assert.equal(when_of("1999-13"), null)
	assert.equal(when_of("1999-00"), null)
	assert.equal(when_of("1999-04-31"), null)
	assert.equal(when_of("99"), null, "two digits is not a year")
	assert.equal(when_of("the 90s"), null)
	assert.equal(when_of(""), null)
	assert.equal(when_of(undefined), null)
	assert.equal(when_of("1999-07-04T10:00"), "1999-07-04", "a timestamp reads as its day")
	assert.equal(WHEN_HINT, "1999, July 1999, or July 4th 1999")
})

test("a card's answer carries the date, and the note only when there is one", () => {
	assert.deepEqual(batch_answer("drop/x", "1999-7"), {
		group: "drop/x",
		batch: "drop/x",
		answer: { date: "1999-07" },
	})
	assert.deepEqual(batch_answer("drop/x", "1999", "  Lake week with Ana  "), {
		group: "drop/x",
		batch: "drop/x",
		answer: { date: "1999", text: "Lake week with Ana" },
	})
	assert.deepEqual(batch_answer("drop/x", "1999", "   "), {
		group: "drop/x",
		batch: "drop/x",
		answer: { date: "1999" },
	})
	assert.equal(batch_answer("drop/x", "soon"), null)
})

test("taken ops are PATCHes on media, counted as dated, undone the same way", async () => {
	const ops = [
		{ door: "taken", media: "m1", body: { taken: { ts: 931132800 } } },
		{ door: "taken", media: "m2", body: { taken: { ts: 931132800 } } },
		{ door: "taken", media: "m3", body: { taken: { ts: 931132800 } } },
	]
	const posts = []
	const patches = []
	const post = async (path, body) => void posts.push([path, body])
	const patch = async (path, body) => {
		patches.push([path, body])
		if (path.endsWith("/m2")) throw new Error("404 no such media")
		return ""
	}
	const done = await run_ops(ops, post, patch)
	assert.deepEqual(posts, [], "nothing knocked on the tree")
	assert.deepEqual(
		patches.map(([p]) => p),
		["/media/media/m1", "/media/media/m2", "/media/media/m3"],
	)
	assert.deepEqual(patches[0][1], { taken: { ts: 931132800 } })
	assert.deepEqual(
		{ filed: done.filed, dated: done.dated, seqs: done.seqs },
		{ filed: 0, dated: 2, seqs: [] },
	)
	assert.equal(done.skipped.length, 1)
	assert.match(done.skipped[0].said, /no such media/)

	const undo = await run_ops(
		[{ door: "taken", media: "m1", body: { taken: null } }],
		post,
		patch,
	)
	assert.deepEqual(patches.at(-1), ["/media/media/m1", { taken: null }])
	assert.equal(undo.dated, 1)

	const stuck = await run_ops(ops.slice(0, 1), post)
	assert.equal(stuck.dated, 0, "no patch door, no date")
	assert.equal(stuck.skipped.length, 1)
	assert.equal(dated_line(done), "Dated 2 — they're on the timeline now. 1 wouldn't take it.")
	assert.equal(dated_line({ dated: 27 }), "Dated 27 — they're on the timeline now.")
})

const groups = [
	{ batch: "dates", count: 3012, unsure: [] },
	{
		group: "hosts/laptop/flat",
		batch: "hosts/laptop/flat",
		kind: "action",
		to: "tree/home/apartment-2021",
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

test("a group with a destination is named after it", () => {
	assert.equal(
		group_title({ batch: "label/x", to: "home/dev/golang/testdata" }),
		"home/dev/golang/testdata",
	)
})

test("a row's evidence knows its doors: thumb, raw bytes, a 2 KB peek", () => {
	assert.equal(
		thumb_src("babab_dabab"),
		"/media/media/babab_dabab?type=image/webp&max=500_2",
	)
	assert.equal(raw_href("babab_dabab"), "/media/media/babab_dabab?raw=true")
	assert.equal(PEEK_BYTES, 2048)
	assert.deepEqual(peek_init(), { headers: { Range: "bytes=0-2047" } })
})

test("which action fits which kind", () => {
	assert.equal(opens_in("image"), "lightbox")
	assert.equal(opens_in("video"), "lightbox")
	assert.equal(opens_in("document"), "file")
	assert.equal(opens_in(undefined), "file")
	assert.ok(has_thumb("image") && has_thumb("video") && !has_thumb("audio"))
	assert.ok(can_peek("text") && can_peek("code") && can_peek("document"))
	assert.ok(!can_peek("image") && !can_peek("archive") && !can_peek(undefined))
	assert.equal(glyph_of("code"), KIND_GLYPH.code)
	assert.equal(glyph_of("nonsense"), KIND_GLYPH.other)
})

test("a peek keeps text, drops bytes, and says when the file goes on", () => {
	const short = peek_of("package main\n", 200)
	assert.deepEqual(short, { text: "package main\n", binary: false, more: false })
	assert.ok(peek_of("hello", 206).more, "a 206 means there's more")
	const long = peek_of("x".repeat(3000), 200)
	assert.equal(long.text.length, 2048, "trimmed when the door ignored the Range")
	assert.ok(long.more)
	const pdf = peek_of("%PDF-1.4\n binary", 206)
	assert.ok(pdf.binary && pdf.text === "", "a NUL is bytes, not text")
	assert.ok(looks_binary("�".repeat(9)), "a run of replacement marks too")
	assert.ok(!looks_binary("tabs\tand\nnewlines\r\nare fine"))
	assert.ok(!looks_binary(""))
})

test("sizes and confidence read like a person says them", () => {
	const pretty = (n) => (n >= 1024 ? `${(n / 1024).toFixed(1)} KB` : undefined)
	assert.equal(size_label(2048, pretty), "2.0 KB")
	assert.equal(size_label(0, pretty), "0 B", "the formatter's blank falls back")
	assert.equal(size_label(undefined, pretty), "")
	assert.equal(size_label("12", pretty), "")
	assert.equal(sure_label(0.824), "82% sure")
	assert.equal(sure_label(1), "100% sure")
	assert.equal(sure_label(73), "73% sure")
	assert.equal(sure_label("exif"), "exif")
	assert.equal(sure_label(undefined), "")
	assert.equal(sure_label(NaN), "")
})

test("a group opens to its sure rows first, then the tail, each by name", () => {
	const g = {
		batch: "label/x",
		count: 3,
		rows: [{ id: "r2", name: "b10.go" }, { id: "r1", name: "b2.go" }],
		unsure: [{ id: "u1", name: "a.go" }],
	}
	assert.deepEqual(
		rows_of(g).map((r) => [r.id, r.unsure]),
		[
			["r1", false],
			["r2", false],
			["u1", true],
		],
	)
	assert.deepEqual(rows_of(undefined), [])
	assert.deepEqual(rows_of({ batch: "dates" }), [])
})

test("the cap is counted, not hidden", () => {
	assert.equal(hidden_count({ count: 250, rows: new Array(200), more: true }), 50)
	assert.equal(hidden_count({ count: 3, rows: [1, 2, 3] }), 0)
	assert.equal(hidden_count({ count: 3, rows: [1, 2, 3], more: true }), 0)
	assert.equal(hidden_count(undefined), 0)
})

test("what was left lists folders first, and says what each is", () => {
	const left = left_of([
		{ what: "file", path: "home/a/x.o", name: "x.o", reason: "build output" },
		{ what: "dir", path: "home/b/node_modules", name: "node_modules", count: 1 },
		{ what: "dir", path: "home/a/target", name: "target", count: 812 },
		null,
		{ what: "file" },
	])
	assert.deepEqual(
		left.map((i) => i.path),
		["home/a/target", "home/b/node_modules", "home/a/x.o"],
	)
	assert.deepEqual(left_of("nope"), [])
	assert.deepEqual(left_of(undefined), [])
	assert.equal(left_label(left[0]), "folder · 812 files")
	assert.equal(left_label(left[1]), "folder · 1 file")
	assert.equal(left_label(left[2]), "file")
	assert.equal(left_label({ what: "dir" }), "folder")
})

test("a receipt alone says what the librarian did, not what it wants", () => {
	const receipt = { group: "dates", kind: "receipt", count: 38, receipt: { text: "Filed 38 by the day they were taken." } }
	assert.equal(strip_line([receipt]), "The librarian filed 38 files by the day they were taken — look?")
	assert.deepEqual(split_count([receipt]), { files: 0, asks: 0, filed: 38 })
	const wants = { group: "drop/x", kind: "action", count: 2, to: "tree/home/work" }
	assert.equal(strip_line([receipt, wants]), "The librarian wants to file 2 files — look?")
	assert.equal(strip_line([]), "")
})
