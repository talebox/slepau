import test from "node:test"
import assert from "node:assert"
import { reads_label,
	hit_ids,
	taken_label,
	taken_note,
	day_of,
	ts_of_day,
	when_label,
	when_of,
	by_label,
	heard_excerpt,
	heard_rows,
	HEARD_EXCERPT,
	filed_delta,
	filing_line,
	Filing,
	era_bands,
	guess_targets,
	with_guesses,
} from "./librarian.js"

test("the librarian's hits become a unique id list, rank kept", () => {
	assert.deepEqual(
		hit_ids([
			{ media: "babab_dabab", score: 9 },
			{ media: "fofof_gogog", score: 5 },
			{ media: "babab_dabab", score: 1 },
			{ score: 1 },
		]),
		["babab_dabab", "fofof_gogog"]
	)
	assert.deepEqual(hit_ids(undefined), [])
	assert.deepEqual(hit_ids("nope"), [])
})

test("the date row says the day, and under it where it came from", () => {
	// 2019-07-12 12:00 UTC
	const ts = Date.UTC(2019, 6, 12, 12) / 1000
	assert.equal(taken_label({ ts, confidence: "exif" }, "en-GB"), "12 Jul 2019")
	assert.equal(taken_label(undefined), "No date yet")
	assert.equal(taken_label(null), "No date yet")
	assert.equal(taken_note({ ts, confidence: "exif" }), "from the camera")
	assert.equal(taken_note({ ts, confidence: "name" }), "from the name")
	assert.equal(taken_note({ ts, confidence: "told" }), "your word")
	assert.equal(taken_note({ ts }), "")
	// A guess only stands in for a date that isn't there
	assert.equal(taken_note(null, "1990s"), "looks like the 1990s")
	assert.equal(taken_note({ ts, confidence: "exif" }, "1990s"), "from the camera")
	assert.equal(taken_note(null), "")
})

test("a picked day round-trips through noon UTC", () => {
	const ts = ts_of_day("2019-07-12")
	assert.equal(ts, Date.UTC(2019, 6, 12, 12) / 1000)
	assert.equal(day_of(ts), "2019-07-12")
	// Late in the day on either side of the globe, it's still that day
	assert.equal(day_of(ts + 11 * 3600), "2019-07-12")
	assert.equal(day_of(ts - 11 * 3600), "2019-07-12")
	assert.equal(ts_of_day(""), undefined)
	assert.equal(ts_of_day(undefined), undefined)
	assert.equal(ts_of_day("12/07/2019"), undefined)
})

test("the guess and the byline read like a person", () => {
	assert.equal(when_label("1990s"), "looks like the 1990s")
	assert.equal(when_label("1994"), "looks like 1994")
	assert.equal(when_label(""), "")
	assert.equal(when_label(undefined), "")
	assert.equal(by_label("anna", "anna"), "you")
	assert.equal(by_label("bob", "anna"), "bob")
	assert.equal(by_label(undefined, "anna"), "someone")
})

test("reads_label drops the model's spoken nulls", () => {
	assert.equal(reads_label("None"), "")
	assert.equal(reads_label(" null "), "")
	assert.equal(reads_label(null), "")
	assert.equal(reads_label("Grazing, Chicken"), "Grazing, Chicken")
})

test("a transcript's excerpt ends at a word and the whole fits when short", () => {
	assert.equal(heard_excerpt("Our next case is Google."), "Our next case is Google.")
	const long = "word ".repeat(100).trim()
	const cut = heard_excerpt(long)
	assert.ok(cut.length <= HEARD_EXCERPT + 1, cut.length)
	assert.ok(cut.endsWith("word…"), cut)
	assert.equal(heard_excerpt("a,b,c,d,e,f,g,h,i,j,k,l", 8), "a,b,c,d…")
	assert.equal(heard_rows(""), 4)
	assert.equal(heard_rows("x".repeat(600)), 10)
	assert.equal(heard_rows("x".repeat(6000)), 14)
})

test("the filing line says this run's delta, never the box's total", () => {
	// A run starts from the count its first answer held (1,027), and by the
	// end three more contents hold facts.
	assert.equal(filing_line({ facts: 1027 }, { from: 1027 }), null)
	assert.equal(
		filing_line({ facts: 1030 }, { from: 1027 }),
		"Librarian: 3 filed so far…",
	)
	const closing = filing_line({ facts: 1030 }, { from: 1027, settled: true })
	assert.equal(closing, "Librarian: 3 filed. Everything's searchable.")
	// The count is the delta — 1,030 is the shelf, and it is not news
	assert.ok(!closing.includes("1,030"), closing)

	// Thousands are grouped — this is the one number a person reads.
	assert.equal(filed_delta({ facts: 1027 }, 0), 1027)
	assert.equal(
		filing_line({ facts: 1027 }, { from: 0, settled: true }),
		"Librarian: 1,027 filed. Everything's searchable.",
	)
})

test("a digest that filed nothing says nothing at all", () => {
	// The queue was busy — webp work, a retry, a drop already filed — and
	// the librarian's count never moved: no line, then no closing line.
	assert.equal(filing_line({ facts: 900 }, { from: 900 }), null)
	assert.equal(filing_line({ facts: 900 }, { from: 900, settled: true }), null)
	// A sweep that pruned is not a filing either
	assert.equal(filed_delta({ facts: 899 }, 900), null)
	assert.equal(filing_line({ facts: 899 }, { from: 900, settled: true }), null)
	// An empty librarian and a full one look the same to a run
	assert.equal(filing_line({ facts: 0 }, { from: 0 }), null)
})

test("no baseline, no line — the shelf's total is never announced as news", () => {
	// The bug this rule replaces: `filing_line({facts})` read the cumulative
	// count off any busy window and re-announced it, whether or not the
	// window filed anything.
	assert.equal(filing_line({ facts: 1027 }), null)
	assert.equal(filing_line({ facts: 1027 }, { settled: true }), null)
})

test("the running line and the closing line never say the same number twice", () => {
	// The run already said "3 filed so far…": the close completes the
	// sentence instead of repeating the count.
	assert.equal(filing_line({ facts: 1030 }, { from: 1027, said: 3 }), null)
	assert.equal(
		filing_line({ facts: 1030 }, { from: 1027, said: 3, settled: true }),
		"Librarian: Everything's searchable.",
	)
	// A delta that moved past what was said is news, and closes with it
	assert.equal(
		filing_line({ facts: 1032 }, { from: 1027, said: 3 }),
		"Librarian: 5 filed so far…",
	)
	assert.equal(
		filing_line({ facts: 1032 }, { from: 1027, said: 3, settled: true }),
		"Librarian: 5 filed. Everything's searchable.",
	)
})

test("a run: the running line moves and the closing line doesn't repeat it", () => {
	const run = new Filing()
	// The first answer is history, whatever the box held: no line
	assert.equal(run.answer({ facts: 1027 }), null)
	assert.equal(run.answer({ facts: 1027 }), null)
	// Two moved, then one more: the sticky line follows the number
	assert.equal(run.answer({ facts: 1029 }), "Librarian: 2 filed so far…")
	assert.equal(run.answer({ facts: 1029 }), null)
	assert.equal(run.answer({ facts: 1030 }), "Librarian: 3 filed so far…")
	// Nothing moved after that, so the close promises without the count
	assert.equal(run.close({ facts: 1030 }), "Librarian: Everything's searchable.")
})

test("a missing librarian is silence — run and all", () => {
	// A box that was never asked to have a librarian answers nothing, and a
	// door that answered without a count has nothing to compare.
	assert.equal(filed_delta(undefined, 0), null)
	assert.equal(filed_delta({}, 0), null)
	assert.equal(filing_line(undefined, { from: 0 }), null)
	assert.equal(filing_line(undefined, { from: 0, settled: true }), null)
	assert.equal(filing_line({}, { from: 0, settled: true }), null)
	const run = new Filing()
	assert.equal(run.answer(undefined), null)
	assert.equal(run.close(undefined), null)
	// A run whose only answer is the closing one has no delta to claim —
	// the close must not fall back on the box's total
	const late = new Filing()
	assert.equal(late.close({ facts: 640 }), null)
	assert.equal(late.close({ facts: 0 }), null)
})

test("when_of reads a date the way a person writes it", () => {
	assert.equal(when_of("1999"), "1999")
	assert.equal(when_of("1999-7"), "1999-07")
	assert.equal(when_of("1999/07/04"), "1999-07-04")
	assert.equal(when_of("July 1999"), "1999-07")
	assert.equal(when_of("jul 1999"), "1999-07")
	assert.equal(when_of("1999 october"), "1999-10")
	assert.equal(when_of("summer 1999"), "1999-07")
	assert.equal(when_of("Fall 2003"), "2003-10")
	assert.equal(when_of("July 4th 1999"), "1999-07-04")
	assert.equal(when_of("4 july 1999"), "1999-07-04")
	assert.equal(when_of("nonsense"), null)
	assert.equal(when_of("1999-13"), null)
	assert.equal(when_of(""), null)
})

test("era_bands bands a run of the same guess, and never counts anything", () => {
	const e = (id, when_guess) => ({ id, when_guess })
	const out = era_bands([
		e(1, "1990s"),
		e(2, "1990s"),
		e(3, undefined),
		e(4, "1990s"),
		e(5, "1994"),
	])
	// A run collapses to one band head; a gap re-opens the same guess as a
	// fresh band instead of silently re-joining it; a plain entry between
	// two guessed ones carries no guess of its own.
	assert.deepEqual(
		out.map((v) => v.guess ?? `#${v.entry.id}`),
		["1990s", "#1", "#2", "#3", "1990s", "#4", "1994", "#5"],
	)
	// No band, no count, anywhere in the shape — just heads and entries
	for (const v of out) assert.ok(("guess" in v) !== ("entry" in v))
	assert.deepEqual(era_bands([]), [])
	assert.deepEqual(
		era_bands([e(1, undefined)]).map((v) => v.guess ?? `#${v.entry.id}`),
		["#1"],
	)
})

test("guess_targets asks for a hash once — present, undecided, and not already asked", () => {
	const entries = [
		{ id: 1, blake3: "aaa" },
		{ id: 2, blake3: "bbb", when_guess: "1990s" }, // already carries a guess
		{ id: 3 }, // no hash at all — not a candidate
		{ id: 4, blake3: "aaa" }, // same hash as #1, asked once
	]
	assert.deepEqual(guess_targets(entries), ["aaa"])
	// A hash this session already asked about doesn't come back, even
	// though it still carries no guess — absence is an answer, not a gap
	assert.deepEqual(guess_targets(entries, new Set(["aaa"])), [])
	assert.deepEqual(guess_targets([]), [])
	assert.deepEqual(guess_targets(undefined), [])
})

test("with_guesses folds a batch in without inventing or overwriting a guess", () => {
	const entries = [
		{ id: 1, blake3: "aaa" },
		{ id: 2, blake3: "bbb", when_guess: "1970s" },
		{ id: 3, blake3: "ccc" }, // the reply says nothing about this one
		{ id: 4 },
	]
	const out = with_guesses(entries, { aaa: "1990s", bbb: "2000s" })
	assert.deepEqual(
		out.map((v) => v.when_guess),
		["1990s", "1970s", undefined, undefined],
	)
	// Untouched entries are the same objects — no needless churn
	assert.equal(out[1], entries[1])
	assert.equal(out[3], entries[3])
	assert.deepEqual(with_guesses(entries, {}), entries)
	assert.deepEqual(with_guesses([], { aaa: "1990s" }), [])
})
