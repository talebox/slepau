/**
 * The librarian's corner of the media island — the pure bits: what its
 * search hits mean to a view query, and the words the inspector's date row
 * and look block say. Days are UTC on both sides (shown and saved), so the
 * day you pick is the day the record keeps, wherever you are.
 */
import { parseDate, parse, casual } from "chrono-node"

/** Which media ids the librarian's hits name — unique, in rank order. */
export const hit_ids = (rows) => [
	...new Set((Array.isArray(rows) ? rows : []).map((r) => r?.media).filter(Boolean)),
]

/** Where a date came from, in the person's terms. */
const SOURCE = {
	exif: "from the camera",
	name: "from the name",
	told: "your word",
}

/** The When row's fact: "12 Jul 2019", or "No date yet". */
export const taken_label = (taken, locale) =>
	!taken?.ts
		? "No date yet"
		: new Date(taken.ts * 1000).toLocaleDateString(locale, {
				day: "numeric",
				month: "short",
				year: "numeric",
				timeZone: "UTC",
			})

/**
 * The muted line under it: where the date came from ("from the camera",
 * "your word") — or, with no date, the librarian's guess of an era.
 */
export const taken_note = (taken, guess) =>
	taken?.ts ? (SOURCE[taken.confidence] ?? "") : when_label(guess)

/** The `<input type="date">` value for a ts — its UTC day. */
export const day_of = (ts) => new Date(ts * 1000).toISOString().slice(0, 10)

/** Noon UTC of a "YYYY-MM-DD", in seconds; `undefined` when it isn't a day. */
export const ts_of_day = (day) => {
	const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day ?? "")
	if (!m) return undefined
	const ts = Date.UTC(+m[1], +m[2] - 1, +m[3], 12) / 1000
	return Number.isFinite(ts) ? ts : undefined
}

/**
 * Noon UTC of a tidied "YYYY", "YYYY-MM" or "YYYY-MM-DD" (the 1st for a
 * month or a year), in seconds; `undefined` when it isn't one.
 */
export const ts_of_when = (when) => {
	const m = /^(\d{4})(?:-(\d{2})(?:-(\d{2}))?)?$/.exec(when ?? "")
	if (!m) return undefined
	const ts = Date.UTC(+m[1], m[2] ? +m[2] - 1 : 0, m[3] ? +m[3] : 1, 12) / 1000
	return Number.isFinite(ts) ? ts : undefined
}

/** What the date field suggests — a year is enough, a month is nicer. */
export const WHEN_HINT = "1999, July 1999, or July 4th 1999"

const MONTHS = {
	jan: 1, january: 1, feb: 2, february: 2, mar: 3, march: 3, apr: 4, april: 4,
	may: 5, jun: 6, june: 6, jul: 7, july: 7, aug: 8, august: 8, sep: 9, sept: 9,
	september: 9, oct: 10, october: 10, nov: 11, november: 11, dec: 12, december: 12,
}
/** A season is a month, near enough: the middle of it. */
const SEASONS = { spring: 4, summer: 7, autumn: 10, fall: 10, winter: 1 }

/**
 * A date the way a person writes it, tidied to the three shapes the Inspector's
 * date field takes: `1999`, `1999-07`, `1999-07-04`. Years, `1999-7`,
 * `1999/07/04`, "July 1999", "summer 1999" keep their own precision; any
 * other phrase ("July 4th 1999", "last Christmas") goes through chrono, the
 * same parser the account page reads a birthday with, and comes back as a
 * day. `null` when it isn't a date (a word, a 13th month, a February 30th).
 */
export const when_of = (text) => {
	const t = String(text ?? "").trim()
	if (!t) return null
	// "July 1999", "summer 1999": a month's worth of precision, kept
	const named = t.match(/^([a-z]+)\.?,?\s+(\d{4})$/i) || t.match(/^(\d{4})\s+([a-z]+)$/i)
	if (named) {
		const [word, year] = /^\d/.test(named[1]) ? [named[2], named[1]] : [named[1], named[2]]
		const month = MONTHS[word.toLowerCase()] ?? SEASONS[word.toLowerCase()]
		if (month) return `${year}-${String(month).padStart(2, "0")}`
	}
	const m = t.match(/^(\d{4})(?:[-/.](\d{1,2})(?:[-/.](\d{1,2}))?)?$/)
	if (!m) {
		const d = parseDate(t)
		if (!(d instanceof Date) || Number.isNaN(d.getTime())) return null
		const y = d.getFullYear()
		if (y < 1000) return null
		return `${y}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`
	}
	const [, y, mo, d] = m
	if (mo === undefined) return y
	const month = Number(mo)
	if (month < 1 || month > 12) return null
	const mm = String(month).padStart(2, "0")
	if (d === undefined) return `${y}-${mm}`
	const day = Number(d)
	const days = new Date(Date.UTC(Number(y), month, 0)).getUTCDate()
	if (day < 1 || day > days) return null
	return `${y}-${mm}-${String(day).padStart(2, "0")}`
}

/**
 * A when inside a whole sentence ("Diego's trip in july 1999 :)"), at the
 * precision the words carry: the tidy shapes first, then a month or a
 * season with a year, a year-month-day, a bare year — and chrono's casual
 * reading ("two weeks ago", "yesterday") for the rest. `{date, words}`, or
 * `null` when the sentence names no time the page can read; that's when
 * the librarian is asked (`POST /lanli/when`).
 */
export const when_in = (text) => {
	const t = String(text ?? "").trim()
	if (!t) return null
	const named = t.match(/\b([A-Za-z]+)\.?,?\s+((?:19|20)\d{2})\b/) || t.match(/\b((?:19|20)\d{2})\s+([A-Za-z]+)\b/)
	if (named) {
		const date = when_of(named[0])
		if (date) return { date, words: named[0] }
	}
	const ymd = t.match(/\b((?:19|20)\d{2})[-/.](\d{1,2})(?:[-/.](\d{1,2}))?\b/)
	if (ymd) {
		const date = when_of(ymd[0])
		if (date) return { date, words: ymd[0] }
	}
	// A full day spelled out inside the sentence ("july 4th 1999") beats a
	// bare year
	const spelled = parse(t)[0]
	if (spelled && spelled.start.isCertain("day")) {
		const day = spelled.start.date()
		const date = `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}`
		return { date, words: spelled.text }
	}
	const year = t.match(/\b((?:19|20)\d{2})\b/)
	if (year) return { date: year[1], words: year[0] }
	// The whole sentence as one date ("July 4th 1999"), then chrono's casual
	// reading of a phrase inside it ("two weeks ago")
	const whole = when_of(t)
	if (whole) return { date: whole, words: t }
	const r = casual.parse(t)[0]
	if (r) {
		const d = r.start
		const day = d.date()
		const y = day.getFullYear()
		const mm = String(day.getMonth() + 1).padStart(2, "0")
		const dd = String(day.getDate()).padStart(2, "0")
		const relative = !d.isCertain("year") && !d.isCertain("month") && !d.isCertain("day")
		const date = d.isCertain("day") || relative ? `${y}-${mm}-${dd}` : d.isCertain("month") ? `${y}-${mm}` : `${y}`
		return { date, words: r.text }
	}
	return null
}

/**
 * The sentence without the words that named its date — the note is the
 * what, the date lives where dates live. Tidies the seam it leaves
 * ("trip here last weekend :)" → "trip here :)").
 */
export const without = (sentence, words) => {
	const s = String(sentence ?? "")
	if (!words) return s.trim()
	const i = s.toLowerCase().indexOf(String(words).toLowerCase())
	if (i < 0) return s.trim()
	// The preposition that led into the date goes with it: "in july 1999" → ""
	const left = s.slice(0, i).replace(/\b(in|on|at|from|around|since|during|the)\s*$/i, "")
	let out = left + s.slice(i + words.length)
	out = out
		.replace(/\s{2,}/g, " ")
		.replace(/\s+([,.;!?])/g, "$1")
		.replace(/^[\s,;:.-]+|[\s,;:.-]+$/g, "")
	return out.trim() || s.trim()
}

/** "looks like the 1990s" / "looks like 1994" — mid-sentence; nothing for no guess. */
export const when_label = (guess) =>
	!guess ? "" : /s$/.test(guess) ? `looks like the ${guess}` : `looks like ${guess}`

/**
 * The timeline's approximate runs (`docs/lanli.md`, `when_guess`): a
 * consecutive stretch of entries sharing one era guess becomes one soft
 * band, the way a real month becomes a heading — except a guess is worn as
 * a guess. An entry with no guess gets no band; two different guesses
 * back to back start a new one; a gap of guess-less entries between two
 * equal guesses starts a new one too, on purpose — a band is a run, not a
 * tally. Nothing here counts anything or asks anything: it only says what
 * a stretch of the pile looks like.
 */
export const era_bands = (entries = []) => {
	const out = []
	let last
	for (const entry of entries) {
		const guess = entry?.when_guess || undefined
		if (guess && guess !== last) out.push({ key: `e:${out.length}:${guess}`, guess })
		out.push({ key: entry.id, entry })
		last = guess
	}
	return out
}

/**
 * Which blake3 hashes among `entries` still need an era guess asked for
 * (`POST /lanli/guesses`, `store.js`'s `ask_guesses`) — present, not
 * already carrying a guess, and not already asked this session (`asked`,
 * a `Set` the caller keeps across pages). Without `asked`, a hash the
 * door answered with silence — unowned, unknown, or just not guessable —
 * would be re-asked forever: absence from a reply means "no guess", not
 * "not yet asked". Unique, order kept.
 */
export const guess_targets = (entries = [], asked = new Set()) => [
	...new Set(
		(Array.isArray(entries) ? entries : [])
			.filter((e) => e?.blake3 && e.when_guess === undefined && !asked.has(e.blake3))
			.map((e) => e.blake3),
	),
]

/**
 * `entries` with a batch of guesses folded in (`ask_guesses`'s reply,
 * `{<b3>: "YYYY"|"YYYYs"}`) — an entry that already carries a date or a
 * guess keeps it untouched; one absent from the reply stays guess-less,
 * exactly as absent as it was. Never invents a guess, never overwrites one.
 */
export const with_guesses = (entries = [], guesses = {}) =>
	(Array.isArray(entries) ? entries : []).map((e) =>
		e?.blake3 && e.when_guess === undefined && guesses?.[e.blake3]
			? { ...e, when_guess: guesses[e.blake3] }
			: e,
	)

/**
 * What the picture says, or nothing: a small model answers "None" or
 * "null" as words when it saw no text, and those are not text.
 */
export const reads_label = (text) => {
	const t = (text ?? "").trim()
	return /^(none|null|n\/a|nothing|no text|-)$/i.test(t) ? "" : t
}

/** Chars of a transcript the inspector shows before "All of it". */
export const HEARD_EXCERPT = 220

/**
 * The first words of a transcript, cut at a word so the ellipsis never
 * lands mid-word — the whole thing when it fits.
 */
export const heard_excerpt = (text, max = HEARD_EXCERPT) => {
	const t = (text ?? "").trim()
	if (t.length <= max) return t
	const cut = t.slice(0, max)
	const at = cut.lastIndexOf(" ")
	return `${(at > max / 2 ? cut.slice(0, at) : cut).replace(/[,;:.!?]$/, "")}…`
}

/** Rows a read-only textarea needs for a transcript: enough, never a wall. */
export const heard_rows = (text) => Math.min(14, Math.max(4, Math.ceil((text ?? "").length / 60)))

/** Who said it, from where you stand: "you", or their name. */
export const by_label = (by, me) => (by && by === me ? "you" : by || "someone")

/** 1027 → "1,027". The counts here are the only numbers a person reads. */
const count = (n) => Number(n ?? 0).toLocaleString()

/**
 * What a run filed: the box's `facts` count now, minus the count the run
 * started from. `null` when there is no count to compare (no librarian, a
 * door that answered without one, no baseline) or the difference isn't a
 * filing — nothing added, or a sweep pruned more than this run put back.
 *
 * `GET /lanli/stats`'s `facts` is `db.facts.len()`
 * (`slepau/lanli/src/db/data.rs`): the box's cumulative count of contents
 * the librarian holds facts for. Searchable means a facts row — search is
 * a token match over the name, the caption, tags, read text, labels and
 * what people told it (`slepau/lanli/src/search.rs`) — so the count is
 * the right number to watch, but only ever as a difference.
 */
export const filed_delta = (stats, from) => {
	const facts = stats?.facts
	if (facts == null || from == null) return null
	const filed = facts - from
	return filed > 0 ? filed : null
}

/**
 * The one line the island says about the librarian's progress, or `null`
 * for "say nothing".
 *
 * What a person wants to know after handing the box a folder is not how
 * many webp derivations are queued — that is the machine's business, and
 * it churns once per photo. It is **when the thing they just added can be
 * found**, and the count that answers it is this run's delta
 * (`filed_delta`), not the shelf's total. The total was what the line used
 * to say — `facts` never resets — so any busy window re-announced it,
 * however little the window itself moved. The dev log measures the noise:
 * 769 asks of `/lanli/stats` in one evening (2026-09-21, 16:49–21:22),
 * 231 refused; 663 of the 768 gaps sat on the poll's own 3 s clock; the
 * 17:14:03 window alone asked 107 times over five minutes — 34 refused,
 * and each of the 73 answers the same 532 bytes. A run that filed nothing
 * must not speak.
 *
 * `from` is the run's baseline (`Filing` below says why it is the run's
 * first answer). `said` is the largest delta the run has already spoken:
 * while busy, a delta that hasn't moved since says nothing; at the close,
 * a delta equal to `said` gets the promise alone, because a number said
 * twice is the bug being fixed, not a second promise.
 *
 * `null` on a box with no librarian at all — lanli is optional, and a box
 * without one must not grow a strip about a service it doesn't run.
 */
export const filing_line = (stats, { from, said = 0, settled = false } = {}) => {
	const filed = filed_delta(stats, from)
	if (settled) {
		if (filed == null && said === 0) return null
		return filed != null && filed > said
			? `Librarian: ${count(filed)} filed. Everything's searchable.`
			: "Librarian: Everything's searchable."
	}
	if (filed == null || filed <= said) return null
	return `Librarian: ${count(filed)} filed so far…`
}

/**
 * One busy window's worth of the busy line — the queue dipping to 0 and
 * back is still one run, and the page may be reloaded mid-run.
 *
 * `from` is the run's first answer. The other candidate was the count the
 * queue last went idle with — the number the person last saw — but that
 * baseline only exists in the page that watched it: a reload mid-run would
 * either drop it (and the line speaks the box's total as news again, the
 * bug) or have to persist it, and a persisted count is a claim about a box
 * that kept moving — another member's drop, a terminal `dacru ingest`, the
 * night pass — so the line would credit a stranger's filings to this run.
 * The first answer is the baseline a reload rebuilds without lying, and
 * every claim stays bounded by what this page watched.
 *
 * `said` is the largest delta this run has spoken, so a poll that moved
 * nothing is silent and the close doesn't repeat the running line's count.
 */
export class Filing {
	constructor() {
		this.from = null
		this.said = 0
	}
	/** Fold in an answer; give the line to say while busy, or null. */
	answer(stats) {
		if (this.from == null) this.from = stats?.facts ?? null
		const line = filing_line(stats, { from: this.from, said: this.said })
		if (line) this.said = filed_delta(stats, this.from)
		return line
	}
	/** The queue has stayed empty: the closing line, or null for silence. */
	close(stats) {
		if (this.from == null) this.from = stats?.facts ?? null
		return filing_line(stats, { from: this.from, said: this.said, settled: true })
	}
}
