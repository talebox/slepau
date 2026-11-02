/**
 * The librarian's corner of the media island — the pure bits: what its
 * search hits mean to a view query, and the words the inspector's date row
 * and look block say.
 *
 * **A day is UTC on both sides** (shown and saved), so the day you pick is the
 * day the record keeps, wherever you are — every date a *record* carries is a
 * wall-clock one: a camera's `DateTimeOriginal`, a name's date, a day somebody
 * said. The one **moment** in here is the maker's own clock (`X-Taken`, a
 * picture that was *made*) — see `is_moment`, and why it is the exception.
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

/** The When row's fact: "12 Jul 2019", or "No date yet". **A day is read
 *  where it was written** — UTC, the clock every *recorded* date in here came
 *  from (a camera's wall time, `probe.rs::exif_taken`; a name's date; a day
 *  somebody picked) — while an `is_moment` is read in the reader's own day.
 *  `zone` is the device's unless a test hands one in, the way
 *  `tavla/lib/time.js::time_of` takes its `locale`. */
export const taken_label = (taken, locale, zone) =>
	!taken?.ts
		? "No date yet"
		: new Date(taken.ts * 1000).toLocaleDateString(locale, {
				day: "numeric",
				month: "short",
				year: "numeric",
				timeZone: is_moment(taken) ? zone : "UTC",
			})

/**
 * The muted line under it: where the date came from ("from the camera",
 * "your word") — or, with no date, the librarian's guess of an era.
 */
export const taken_note = (taken, guess) =>
	taken?.ts ? (SOURCE[taken.confidence] ?? "") : when_label(guess)

/**
 * Is this ts a **day** as this library writes one? A day somebody *says* is
 * written at **noon UTC** — `ts_of_day`, `ts_of_when`, and the box's own
 * `tell_librarian` — because a day has no clock, and noon is the hour that
 * survives every timezone. `told` is the one rung where both kinds live.
 */
const NOON = 12 * 3600
export const is_day = (taken) =>
	!!taken?.ts && taken.confidence === "told" && taken.ts % 86400 === NOON

/**
 * **…and a *moment* is the other kind**: a real instant at the rung a person's
 * word writes. The only writer of one is the **maker** — `X-Taken` on the upload
 * of a picture that was *made* rather than taken (`gen_image` →
 * `taken::from_headers`) — which is why such a picture had no date at all
 * before it.
 *
 * A moment is read in the reader's own day, the one they were living in when it
 * happened: the box's clock is UTC, so a duck drawn at 9pm on the 3rd carries
 * `00:2x` on the 4th, and reading *that* as a UTC day said the 4th to somebody
 * still in the 3rd (the owner's report, 2026-10-04). The chat cuts days the same
 * way (`tavla/lib/time.js::day_of`: the local midnight a moment belongs to), so
 * the two surfaces agree about one picture.
 */
export const is_moment = (taken) =>
	!!taken?.ts && taken.confidence === "told" && !is_day(taken)

/** The date field's own text for a date (`Inspector.svelte`'s Edit) — **the same
 *  day the row above is showing**, so the field and the label can never disagree:
 *  a day's own day in UTC, a moment's in the reader's. Saving it writes a day
 *  again (`ts_of_when`), which is what overruling a moment means. `zone` is the
 *  device's unless a test hands one in, the way `taken_label` takes one. */
export const day_of = (taken, zone) => {
	const d = new Date((taken?.ts ?? 0) * 1000)
	if (!is_moment(taken)) return d.toISOString().slice(0, 10)
	const parts = new Intl.DateTimeFormat("en-US", {
		timeZone: zone,
		year: "numeric",
		month: "2-digit",
		day: "2-digit",
	}).formatToParts(d)
	const at = (t) => parts.find((p) => p.type === t)?.value ?? ""
	return `${at("year")}-${at("month")}-${at("day")}`
}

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
 * the librarian is asked (`POST /kurji/when`).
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
 * (`POST /kurji/guesses`, `store.js`'s `ask_guesses`) — present, not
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

/** Chars of a transcript's head the inspector shows before "more of it". */
export const HEARD_EXCERPT = 220

/**
 * Where the **whole** transcript downloads from, given a record's id.
 *
 * The row's `heard` head is only its first `hear::TEXT_MAX` = 1500 chars
 * (`slepau/lanli/src/hear.rs`) — two spoken minutes of a nine-minute video —
 * while the artifact these two doors serve carries every word: the WebVTT
 * with its timings, and the plain-text projection off that same canonical
 * (never a second model call).
 *
 * `GET /kurji/{id}/transcript.{vtt,txt}` (`slepau/kurji/src/ends.rs`) answer
 * with the **fullest listen the box holds** — the whole recording once that
 * listen has landed whole, the automatic ten-minute excerpt until then — and
 * `404` for a record nobody heard, so a caller needs neither a key nor a
 * flag. `/kurji/` is the front door's service prefix, the spelling
 * `@utils/formatting`'s embeds already use (`config/routes.toml` fronts
 * `/kurji/*` to this island); the app's `BASE` is where its *pages* live,
 * not where the records are.
 */
export const transcript_urls = (id) => ({
	vtt: `/kurji/${id}/transcript.vtt`,
	txt: `/kurji/${id}/transcript.txt`,
})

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
 * `GET /kurji/librarian`'s `facts` is `db.facts.len()`
 * (`slepau/lanli/src/db/data.rs`): the box's cumulative count of contents
 * the librarian holds facts for. Searchable means a facts row — search is
 * a token match over the name, the caption, tags, read text, labels and
 * what people told it (`slepau/lanli/src/search.rs`) — so the count is
 * the right number to watch, but only ever as a difference. The shelf's
 * total is what the line used to announce as news; 1,077 contents sat on
 * the dev box's shelf (`.tmp/dev/lanli.db.json`, 2026-09-21) while a browse's
 * thumbnails churned, and the toast re-said them either way.
 */
export const filed_delta = (stats, from) => {
	const facts = stats?.facts
	if (facts == null || from == null) return null
	const filed = facts - from
	return filed > 0 ? filed : null
}

/**
 * How long the box's own `facts` count must hold still before a drop is
 * "in". A poll every few seconds can watch a count stop; lanli's own
 * arrival window (`slepau/lanli/src/arrivals.rs`'s `SETTLE_SECS`, six
 * hours) gates the arrivals door, not this courtesy line, and nobody
 * asking "can I find it yet" waits six hours.
 */
export const SETTLED_SECS = 10

/** How often the line asks while lanli's own clock is moving — and the
 *  long tick once it has stopped. `lanli.js`'s bucket is shared with every
 *  walk, so a run watching a settled box asks on the slow one. */
export const READ_ASK_MS = 10000
export const IDLE_ASK_MS = 60000
/** A sweep or pass this recent is "moving" — keep the close tick. */
export const ACTIVE_SECS = 30

/** How long a run may watch before it closes quietly: nothing in the
 *  payload has moved for this long, so the line has nothing left to say (a
 *  post that never landed, a librarian that stopped reading). It is a
 *  courtesy, and a courtesy does not squat in the corner. */
export const GIVE_UP_SECS = 600

/** ms until the next ask, from lanli's own clock: close while it is moving,
 *  long once it has stopped. No payload yet is the long tick too — nothing
 *  has been seen moving. */
export const next_ask_ms = (stats, now) =>
	now - Math.max(stats?.last_sweep?.when ?? 0, stats?.last_pass?.when ?? 0) < ACTIVE_SECS
		? READ_ASK_MS
		: IDLE_ASK_MS

/** A duration in seconds the way a person says it: "just now", "3 minutes
 *  ago", "2 hours ago", "4 days ago". */
export const ago = (secs) => {
	const s = Math.max(0, Math.round(secs ?? 0))
	if (s < 60) return "just now"
	if (s < 3600) {
		const m = Math.round(s / 60)
		return m === 1 ? "1 minute ago" : `${m} minutes ago`
	}
	if (s < 86400) {
		const h = Math.round(s / 3600)
		return h === 1 ? "1 hour ago" : `${h} hours ago`
	}
	const d = Math.round(s / 86400)
	return d === 1 ? "1 day ago" : `${d} days ago`
}

/**
 * The moment the run's drop was read, in seconds since the epoch, or
 * `null` while it hasn't been. Three conditions, all of them lanli's own:
 *
 * - a sweep has landed (`last_sweep.when`) — the act that lands facts rows,
 *   which is what search matches (`slepau/lanli/src/search.rs`);
 * - it is not older than the drop (`since`) — the audit's rule: never
 *   "Everything's searchable" before a sweep has run since the drop;
 * - the box's `facts` count has held still for `SETTLED_SECS` (`moved`, the
 *   caller's own clock) — a sweep is not an ending; a count that stays put
 *   is. Without this the line would close on the first sweep of a folder
 *   still arriving, and a conversion's own pings would hold it open for as
 *   long as thumbs render — the librarian's watcher sweeps on any stream
 *   ping (`slepau/kurji/src/derive/sweep.rs`, `nudge`), so that would be the
 *   converter's clock again.
 */
const read_at = (stats, { now, since, moved = since }) => {
	const sweep = stats?.last_sweep?.when
	if (!sweep) return null
	if (since != null && sweep < since) return null
	if (now - moved < SETTLED_SECS) return null
	return Math.max(sweep, stats.last_pass?.when ?? 0)
}

/**
 * The one line the island says about the librarian, or `null` for "say
 * nothing" — the contract `filing_line` had, spoken in lanli's own state
 * instead of the converter queue's (docs/ui/plan.md §Owed, L1;
 * `docs/kurji.md`'s busy-line finding, rewritten 2026-09-22).
 *
 * The states, in the word the docs already give a person
 * (`docs/lanli.md`, "still reading"):
 *
 * - lanli runs but has never swept → "nothing read yet": there are no
 *   facts rows at all, so nothing a drop adds can be found yet;
 * - the drop isn't read yet (`read_at` is null) → "still reading…", or,
 *   when this run's own count has moved past what it has already said,
 *   "N filed so far…" — the delta (`filed_delta`), the only number the
 *   line ever says, and the one it withholds once said, so a poll that
 *   moved nothing is silent;
 * - the drop is read → "read your library <when>", and "Everything's
 *   searchable." only for a run that watched a drop (`since`): the claim
 *   is about an arrival this page saw, never about a box in general.
 *
 * `now`/`since`/`moved` are seconds since the epoch; `from`/`said` are the
 * run's count baseline and largest spoken delta (`Filing` keeps both).
 */
export const progress_line = (stats, { now, since, moved = since, from, said = 0 } = {}) => {
	// A box with no librarian answers nothing. A payload without the one
	// number every `DBStats` carries is not an answer either — silence,
	// never a line invented about a service that didn't speak.
	if (!stats || typeof stats.facts !== "number") return null
	const at = read_at(stats, { now, since, moved })
	if (at != null)
		return since == null
			? `Librarian: read your library ${ago(now - at)}.`
			: `Librarian: read your library ${ago(now - at)}. Everything's searchable.`
	if (!stats.last_sweep?.when) return "Librarian: nothing read yet."
	const filed = filed_delta(stats, from)
	if (filed != null && filed > said) return `Librarian: ${count(filed)} filed so far…`
	return said > 0 ? null : "Librarian: still reading…"
}

/**
 * One read's worth of the librarian's line — the drop that opened it, the
 * count it started from, and when the box's own count last moved. The
 * class of the same name watched the converter queue's edges; the run is
 * still the unit, but it opens at a drop this page witnessed, so a browse
 * that queues thumbs never opens one.
 *
 * `from` is the run's first answer. The other candidate was the count the
 * last run closed on — the number the person last saw — but that baseline
 * only exists in the page that watched it: a reload mid-read would either
 * drop it (and the running line would speak a stranger's filings as this
 * run's news) or have to persist it, and a persisted count is a claim
 * about a box that kept moving — another member's drop, a terminal `dacru
 * ingest`, the night pass. The first answer is the baseline a reload
 * rebuilds without lying, and every number stays bounded by what this page
 * watched. `said` is the largest delta this run has spoken, so a poll that
 * moved nothing is silent.
 */
export class Filing {
	/** A run opened by the drop at `since` (seconds since the epoch). */
	constructor(since) {
		this.since = since
		/** When the box's `facts` count last moved — the arrival's clock. */
		this.moved = since
		/** The run's baseline count, and the last count it has seen. */
		this.from = null
		this.seen = null
		/** The largest delta this run has said, and the last payload. */
		this.said = 0
		this.stats = undefined
		/** Over because the drop was read, or because nothing was moving. */
		this.done = false
		this.gave_up = false
	}
	/**
	 * Another drop before this one was read: the claim waits for the
	 * earliest (a sweep after the *first* drop reads the whole run), and
	 * the quiet clock starts again — the second drop's files are still on
	 * their way.
	 */
	push(since) {
		this.since = this.since == null ? since : Math.min(this.since, since)
		this.moved = Math.max(this.moved ?? 0, since)
	}
	/** Fold one `/kurji/librarian` answer in: the line to say, or null. */
	answer(stats, now) {
		if (typeof stats?.facts === "number" && stats.facts !== this.seen) {
			this.seen = stats.facts
			this.moved = now
		}
		if (this.from == null) this.from = stats?.facts ?? null
		this.stats = stats
		const line = progress_line(stats, {
			now,
			since: this.since,
			moved: this.moved,
			from: this.from,
			said: this.said,
		})
		const filed = filed_delta(stats, this.from)
		if (line && filed != null) this.said = Math.max(this.said, filed)
		if (read_at(stats, { now, since: this.since, moved: this.moved }) != null) {
			this.done = true
		} else if (now - this.moved >= GIVE_UP_SECS) {
			// Nothing moved for ten minutes: a post that never landed, a
			// librarian that stopped. Close without a line — silence is what a
			// courtesy owes a box with nothing to say.
			this.done = true
			this.gave_up = true
			return null
		}
		return line
	}
	/** ms until the next ask, off lanli's own clock (`next_ask_ms`). */
	delay(now) {
		return next_ask_ms(this.stats, now)
	}
}
