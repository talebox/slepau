/**
 * The librarian's corner of the media island — the pure bits: what its
 * search hits mean to a view query, and the words the inspector's date row
 * and look block say. Days are UTC on both sides (shown and saved), so the
 * day you pick is the day the record keeps, wherever you are.
 */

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

/** "looks like the 1990s" / "looks like 1994" — mid-sentence; nothing for no guess. */
export const when_label = (guess) =>
	!guess ? "" : /s$/.test(guess) ? `looks like the ${guess}` : `looks like ${guess}`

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
 * The one line the island says about the librarian's progress, or `null`
 * for "say nothing".
 *
 * What a person wants to know after handing the box a folder is not how
 * many webp derivations are queued — that is the machine's business, and
 * it churns once per photo. It is **when the thing they just added can be
 * found**. Searchable means the librarian holds facts for it (`GET
 * /lanli/stats`, `facts`): search is a token match over the name, the
 * caption, tags, read text, labels and what people told it
 * (`slepau/lanli/src/search.rs`), so a content with a facts row is
 * findable and one without it is not.
 *
 * `null` on a box with no librarian at all — lanli is optional, and a box
 * without one must not grow a strip about a service it doesn't run. `null`
 * too when it holds nothing yet: "0 filed" is noise, not news.
 */
export const filing_line = (stats, { settled = false } = {}) => {
	const filed = stats?.facts
	if (filed == null || filed === 0) return null
	return settled
		? `Librarian: ${count(filed)} filed. Everything's searchable.`
		: `Librarian: ${count(filed)} filed so far…`
}
