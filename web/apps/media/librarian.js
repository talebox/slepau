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

/** "Taken 12 Jul 2019 · from the camera", or "No date yet". */
export const taken_label = (taken, locale) => {
	if (!taken?.ts) return "No date yet"
	const day = new Date(taken.ts * 1000).toLocaleDateString(locale, {
		day: "numeric",
		month: "short",
		year: "numeric",
		timeZone: "UTC",
	})
	const source = SOURCE[taken.confidence]
	return `Taken ${day}` + (source ? ` · ${source}` : "")
}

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

/** "Looks like the 1990s" / "Looks like 1994"; nothing for no guess. */
export const when_label = (guess) =>
	!guess ? "" : /s$/.test(guess) ? `Looks like the ${guess}` : `Looks like ${guess}`

/**
 * What the picture says, or nothing: a small model answers "None" or
 * "null" as words when it saw no text, and those are not text.
 */
export const reads_label = (text) => {
	const t = (text ?? "").trim()
	return /^(none|null|n\/a|nothing|no text|-)$/i.test(t) ? "" : t
}

/** Who said it, from where you stand: "you", or their name. */
export const by_label = (by, me) => (by && by === me ? "you" : by || "someone")
