import test from "node:test"
import assert from "node:assert"
import { reads_label,
	hit_ids,
	taken_label,
	taken_note,
	day_of,
	is_day,
	is_moment,
	ts_of_day,
	when_label,
	when_of,
	by_label,
	heard_excerpt,
	heard_rows,
	HEARD_EXCERPT,
	transcript_urls,
	filed_delta,
	progress_line,
	ago,
	next_ask_ms,
	READ_ASK_MS,
	IDLE_ASK_MS,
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

test("a picked day round-trips through noon UTC, and a made moment reads as your day", () => {
	// **A day** — a pick, or the box's own `tell_librarian` — is noon UTC, and it
	// reads back as itself, wherever it is read.
	const ts = ts_of_day("2019-07-12")
	assert.equal(ts, Date.UTC(2019, 6, 12, 12) / 1000)
	const day = { ts, confidence: "told" }
	assert.ok(is_day(day), "a said day is a day")
	assert.ok(!is_moment(day))
	assert.equal(day_of(day), "2019-07-12")
	assert.equal(taken_label(day, "en-GB", "Australia/Sydney"), "12 Jul 2019", "the same day there")
	assert.equal(ts_of_day(""), undefined)
	assert.equal(ts_of_day(undefined), undefined)
	assert.equal(ts_of_day("12/07/2019"), undefined)
	// **A moment** — the maker's own clock (`X-Taken`, a picture that was made) —
	// is on no day of its own, and it reads as the day the *reader* was living in:
	// 23:00 UTC on the 12th is the 12th in New York and the 13th in Sydney.
	const moment = { ts: Date.UTC(2019, 6, 12, 23) / 1000, confidence: "told" }
	assert.ok(is_moment(moment), "a moment is not a day")
	assert.equal(taken_label(moment, "en-GB", "America/New_York"), "12 Jul 2019")
	assert.equal(taken_label(moment, "en-GB", "Australia/Sydney"), "13 Jul 2019")
	assert.equal(day_of(moment, "America/New_York"), "2019-07-12")
	assert.equal(day_of(moment, "Australia/Sydney"), "2019-07-13")
	// The two other rungs are wall-clock dates — a camera's own day, a name's —
	// and they are read where they were written, never in the reader's zone.
	const camera = { ts: Date.UTC(2019, 6, 12, 23) / 1000, confidence: "exif" }
	assert.ok(!is_moment(camera))
	assert.equal(taken_label(camera, "en-GB", "Australia/Sydney"), "12 Jul 2019")
	assert.equal(day_of(camera, "Australia/Sydney"), "2019-07-12")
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

test("the whole transcript's downloads sit at the record's own id", () => {
	// The row keeps the head; these two are the rest of the words, at the
	// front door's service prefix — no key, because the door answers with the
	// fullest listen the box holds.
	assert.deepEqual(transcript_urls("abcde_fghij"), {
		vtt: "/kurji/abcde_fghij/transcript.vtt",
		txt: "/kurji/abcde_fghij/transcript.txt",
	})
})

/** A `/kurji/librarian` answer, the way `slepau/lanli/src/db/data.rs` writes
 * one: the shelf's `facts` and the two read rows, `when` in seconds. */
const stats = (facts, sweep, pass = sweep) => ({
	facts,
	last_sweep: sweep == null ? null : { when: sweep },
	last_pass: pass == null ? null : { when: pass },
})

test("the line speaks the run's own count, never the shelf's total", () => {
	// A drop at 1000; the only sweep is older than it, so nothing the drop
	// added has been read yet — and 1,077 is the shelf, not news.
	assert.equal(
		progress_line(stats(1077, 990), { now: 1001, since: 1000, moved: 1000 }),
		"Librarian: still reading…",
	)
	// A sweep lands after the drop and three contents hold facts now: the
	// running line's number is the run's delta (1,080 - 1,077), not 1,080.
	const read = stats(1080, 1005)
	assert.equal(
		progress_line(read, { now: 1006, since: 1000, moved: 1005, from: 1077 }),
		"Librarian: 3 filed so far…",
	)
	// The same shelf said twice is silence — and the total is nowhere in the
	// text.
	assert.equal(
		progress_line(read, { now: 1007, since: 1000, moved: 1005, from: 1077, said: 3 }),
		null,
	)
	// Thousands are grouped — this is the one number a person reads.
	assert.equal(
		progress_line(stats(2027, 1005), { now: 1006, since: 1000, moved: 1005, from: 0 }),
		"Librarian: 2,027 filed so far…",
	)
	// A run with no baseline never speaks a count at all.
	assert.equal(filed_delta(stats(1077, 990), null), null)
	// A delta that isn't one: nothing added, or a prune.
	assert.equal(filed_delta(stats(1077, 990), 1077), null)
	assert.equal(filed_delta(stats(1074, 990), 1077), null)
	assert.equal(filed_delta(undefined, 1077), null)
})

test("never 'Everything's searchable' before a sweep has run since the drop", () => {
	// The count moved to 1,080 and the box has gone quiet, but the only
	// sweep is older than the drop: nothing searchable was landed yet.
	const old = stats(1080, 990)
	const line = progress_line(old, { now: 1030, since: 1000, moved: 1005, from: 1077 })
	assert.equal(line, "Librarian: 3 filed so far…")
	assert.ok(!line.includes("searchable"), line)
	// A sweep in the drop's own second is not older than it: read.
	assert.equal(
		progress_line(stats(1080, 1000), { now: 1030, since: 1000, moved: 1005 }),
		"Librarian: read your library just now. Everything's searchable.",
	)
})

test("a count still moving holds the claim back — a sweep is not an ending", () => {
	const read = stats(1080, 1005)
	// One second after the count last moved, the drop may still be landing.
	assert.equal(
		progress_line(read, { now: 1006, since: 1000, moved: 1005 }),
		"Librarian: still reading…",
	)
	// `SETTLED_SECS` of a count that stays put is the ending.
	assert.equal(
		progress_line(read, { now: 1015, since: 1000, moved: 1005 }),
		"Librarian: read your library just now. Everything's searchable.",
	)
})

test("the close says when the librarian last read", () => {
	assert.equal(ago(0), "just now")
	assert.equal(ago(59), "just now")
	assert.equal(ago(60), "1 minute ago")
	assert.equal(ago(90), "2 minutes ago")
	assert.equal(ago(3599), "60 minutes ago")
	assert.equal(ago(3600), "1 hour ago")
	assert.equal(ago(2 * 3600), "2 hours ago")
	assert.equal(ago(86400), "1 day ago")
	assert.equal(ago(4 * 86400), "4 days ago")
	// The audit's own shape: read twenty minutes before the line speaks.
	const s = stats(1077, 1000)
	assert.equal(
		progress_line(s, { now: 1000 + 1200, since: 900, moved: 1000 }),
		"Librarian: read your library 20 minutes ago. Everything's searchable.",
	)
	// No drop watched, no claim — the reading's age alone.
	assert.equal(
		progress_line(s, { now: 1000 + 1200, moved: 1000 }),
		"Librarian: read your library 20 minutes ago.",
	)
})

test("a librarian that has never read says so", () => {
	assert.equal(
		progress_line({ facts: 0, last_sweep: null, last_pass: null }, { now: 100, since: 90, moved: 90 }),
		"Librarian: nothing read yet.",
	)
	assert.equal(progress_line({ facts: 0 }, { now: 100, since: 90 }), "Librarian: nothing read yet.")
})

test("the ask cadence follows lanli's own clock", () => {
	const fresh = stats(1077, 1000)
	assert.equal(next_ask_ms(fresh, 1010), READ_ASK_MS)
	assert.equal(next_ask_ms(fresh, 1031), IDLE_ASK_MS)
	assert.equal(next_ask_ms(undefined, 1031), IDLE_ASK_MS)
	// A pass newer than the sweep is the newest thing the box did.
	assert.equal(next_ask_ms(stats(1077, 900, 1000), 1010), READ_ASK_MS)
})

test("two drops are one run: the claim waits for the earliest", () => {
	const run = new Filing(1000)
	assert.equal(run.answer(stats(1077, 990), 1001), "Librarian: still reading…")
	run.push(1030)
	assert.equal(run.since, 1000, "the first drop still anchors the claim")
	assert.equal(run.moved, 1030, "the quiet clock starts again")
	// A sweep and a count after the second drop, then the box goes quiet.
	assert.equal(run.answer(stats(1080, 1031), 1042), "Librarian: 3 filed so far…")
	assert.equal(
		run.answer(stats(1080, 1031), 1052),
		"Librarian: read your library just now. Everything's searchable.",
	)
	assert.equal(run.done, true)
})

test("a run nothing moves in ten minutes closes quietly", () => {
	const run = new Filing(1000)
	const still = stats(1077, 990)
	assert.equal(run.answer(still, 1001), "Librarian: still reading…")
	assert.equal(run.done, false)
	// Ten minutes since the count last moved — a post that never landed, a
	// librarian that stopped — and the run gives up with nothing to say.
	assert.equal(run.answer(still, 1601), null)
	assert.equal(run.done, true)
	assert.equal(run.gave_up, true)
	// …but a count that keeps moving is not a stuck box: ten minutes after
	// the run opened, it is still watching and still saying the delta.
	const long = new Filing(1000)
	assert.equal(long.answer(stats(1077, 990), 1001), "Librarian: still reading…")
	assert.equal(long.answer(stats(1080, 1005), 1300), "Librarian: 3 filed so far…")
	assert.equal(long.done, false)
})

test("a run: the line follows the count and closes with the reading's age", () => {
	const run = new Filing(1000)
	// The first answer is the run's baseline count, and the drop is unread.
	assert.equal(run.answer(stats(1077, 990), 1001), "Librarian: still reading…")
	assert.equal(run.from, 1077)
	// A sweep lands after the drop; the count moves and the sticky line says
	// the delta, once per number.
	assert.equal(run.answer(stats(1079, 1004), 1005), "Librarian: 2 filed so far…")
	assert.equal(run.answer(stats(1079, 1004), 1006), null)
	assert.equal(run.answer(stats(1080, 1006), 1007), "Librarian: 3 filed so far…")
	// The settling clock is the count's own: four seconds after the count
	// last moved, the drop is not in yet, and a said count is silent.
	assert.equal(run.answer(stats(1080, 1006), 1011), null)
	assert.equal(run.done, false)
	// The count holds still for `SETTLED_SECS`: the close names the reading,
	// never the number again.
	const close = run.answer(stats(1080, 1016), 1026)
	assert.equal(close, "Librarian: read your library just now. Everything's searchable.")
	assert.ok(!close.includes("3"), close)
	assert.equal(run.done, true)
})

test("a missing librarian is silence — run and all", () => {
	// A box that was never asked to have a librarian answers nothing, and a
	// payload without the one number every `DBStats` carries is not an answer.
	assert.equal(progress_line(undefined, { now: 100, since: 90, moved: 90 }), null)
	assert.equal(progress_line({}, { now: 100, since: 90, moved: 90 }), null)
	assert.equal(progress_line({ last_sweep: { when: 99 } }, { now: 100, since: 90 }), null)
	const run = new Filing(1000)
	assert.equal(run.answer(undefined, 1001), null)
	assert.equal(run.done, false)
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
