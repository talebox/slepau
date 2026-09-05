/**
 * The filing room's logic — the librarian's proposals, kept out of the
 * component so `node --test` can hold it without a DOM (like `attic.js`).
 *
 * The flow (the M5 contract, docs/lanli.md "Proposals" — lanli never
 * executes; provenance stays the human's):
 *
 * 1. `GET /lanli/proposals` — open groups for the caller: sure rows as a
 *    count + sample, the unsure tail whole.
 * 2. Accept: `POST /lanli/proposals/accept {batch}|{ids}` → the op list.
 * 3. THIS code runs the ops against `/media/tree/{door}` with the user's
 *    own session — the human moved it, on this device, says vreji.
 * 4. Every door answers the journal seqs it wrote; those are the undo:
 *    `POST /media/tree/undo {seqs}`, then `POST /lanli/proposals/undone`
 *    so the librarian remembers it was wrong.
 *
 * A group can also be a QUESTION (`kind: "question"`): a batch — files
 * that came in together with no date — where the librarian asks one
 * thing ("When was this?") instead of proposing a place. The answer is
 * a date (`YYYY`, `YYYY-MM` or `YYYY-MM-DD`) and maybe a word; the ops
 * that come back are `taken` doors (`PATCH /media/media/{id}`), and the
 * undo is the `undo_ops` the same reply carries — no journal seqs.
 */

/** Whether a group asks instead of proposing. */
import { parseDate, parse, casual } from "chrono-node"

export const is_question = (group) => group?.kind === "question"

/** The rows one group holds: the sure count plus the unsure tail. */
const group_rows = (g) =>
	(g?.count ?? (is_question(g) ? (g?.rows?.length ?? 0) : 0)) +
	(g?.unsure?.length ?? 0)

/** Open rows across groups — the strip's badge count. */
export const open_count = (groups = []) =>
	(Array.isArray(groups) ? groups : []).reduce((n, g) => n + group_rows(g), 0)

/** Open rows split by what the librarian wants: `files` to file, `asks` about. */
export const split_count = (groups = []) => {
	const list = Array.isArray(groups) ? groups : []
	return {
		files: open_count(list.filter((g) => !is_question(g))),
		asks: open_count(list.filter(is_question)),
	}
}

/** What a group calls itself — the place it files to, or the question it asks. */
export const group_title = (group) => {
	if (is_question(group)) return String(group.question ?? "When was this?")
	if (group?.to) return String(group.to)
	const b = group?.batch ?? ""
	if (b === "dates") return "by the day they were taken"
	if (b.startsWith("label/")) return b.slice("label/".length)
	return b
}

/**
 * The home strip's one line; empty string when there's nothing to say.
 * Filing alone wants; a question alone asks; both, it wants and asks.
 */
export const strip_line = (groups) => {
	const { files, asks } = split_count(groups)
	if (!files && !asks) return ""
	const plural = (n) => (n === 1 ? "file" : "files")
	if (!files)
		return `The librarian has a question about ${asks.toLocaleString()} ${plural(asks)} — look?`
	const want = `The librarian wants to file ${files.toLocaleString()} ${plural(files)}`
	return asks ? `${want} and has a question — look?` : `${want} — look?`
}

/**
 * A batch's headline, out of the librarian's `why`: it opens with
 * "27 scans came in together — …", so the page bolds the count and its
 * noun and keeps the rest, instead of saying the sentence twice. A `why`
 * shaped any other way keeps the group's count, "files", and all of it.
 */
export const batch_lead = (group) => {
	const why = String(group?.why ?? "")
	const m = why.match(/^\s*(\d[\d,.]*)\s+(\S+)\s+came in together\s*(?:[—–\-;:,]\s*)?/u)
	if (m) return { n: m[1], noun: m[2], rest: why.slice(m[0].length) }
	const n = group?.count ?? group?.rows?.length ?? 0
	return { n: n.toLocaleString(), noun: n === 1 ? "file" : "files", rest: why }
}

/** What the date field suggests — a year is enough, a month is nicer. */
export const WHEN_HINT = "1999, July 1999, summer 1999, or July 4th 1999"

const MONTHS = {
	jan: 1, january: 1, feb: 2, february: 2, mar: 3, march: 3, apr: 4, april: 4,
	may: 5, jun: 6, june: 6, jul: 7, july: 7, aug: 8, august: 8, sep: 9, sept: 9,
	september: 9, oct: 10, october: 10, nov: 11, november: 11, dec: 12, december: 12,
}
/** A season is a month, near enough: the middle of it. */
const SEASONS = { spring: 4, summer: 7, autumn: 10, fall: 10, winter: 1 }

/**
 * A date the way a person writes it, tidied to the three shapes the accept
 * door takes: `1999`, `1999-07`, `1999-07-04`. Years, `1999-7`,
 * `1999/07/04`, "July 1999", "summer 1999" keep their own precision; any
 * other phrase ("July 4th 1999", "last Christmas") goes through chrono,
 * the same parser the account page reads a birthday with, and comes back
 * as a day. `null` when it isn't a date (a word, a 13th month, a February
 * 30th).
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
 * the librarian is asked.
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

/** The accept body for a batch: the date, and the note only when there is one. */
export const batch_answer = (batch, when, text = "") => {
	const date = when_of(when)
	if (!date) return null
	const note = String(text ?? "").trim()
	return { batch, answer: note ? { date, text: note } : { date } }
}

/** What the page says once a batch is dated. */
export const dated_line = ({ dated = 0, skipped = [] } = {}) =>
	`Dated ${dated} — they're on the timeline now.` +
	(skipped.length ? ` ${skipped.length} wouldn't take it.` : "")

/** A mkdir hitting an existing folder is the goal, not a failure. */
export const shrug = (op, error) =>
	op?.door === "mkdir" && String(error).includes("already there")

/**
 * Runs an accept's ops in order: a `tree/*` door through `post(path,
 * body)` (a fetchJson-ish promise of the parsed answer), a `taken` door
 * through `patch(path, body)` — `PATCH /media/media/{id}`, the date
 * itself. Answers `{filed, dated, skipped, seqs}`: how many entries
 * gained a name, how many a date, what refused (with the server's own
 * sentence), and the journal seqs — a filing's undo handle (a batch's
 * undo is its own op list, run through here again).
 */
export async function run_ops(ops = [], post, patch) {
	let filed = 0
	let dated = 0
	const skipped = []
	let seqs = []
	for (const op of ops) {
		try {
			if (op.door === "taken") {
				if (!patch) throw new Error("no way to date it from here")
				await patch(`/media/media/${op.media}`, op.body)
				dated++
				continue
			}
			const done = await post(`/media/tree/${op.door}`, op.body)
			if (op.door === "link") filed++
			seqs = seqs.concat(done?.seqs ?? [])
		} catch (e) {
			if (!shrug(op, e)) skipped.push({ op, said: String(e) })
		}
	}
	return { filed, dated, skipped, seqs }
}

/**
 * The evidence — what lets a person decide at a glance instead of on
 * faith. Nothing here fetches; the component asks the doors and hands
 * the answers through these.
 */

/** Every kind lanli names, with the glyph a row without a thumb wears. */
export const KIND_GLYPH = {
	image: "🖼️",
	video: "🎬",
	audio: "🎵",
	document: "📄",
	text: "📝",
	archive: "📦",
	code: "🧩",
	other: "📎",
}

/** A row's glyph — the kind's, or `other`'s for one it doesn't know. */
export const glyph_of = (kind) => KIND_GLYPH[kind] ?? KIND_GLYPH.other

/**
 * The thumb: the grid's own pre-warmed rung (All.svelte's cells ask for
 * the same key), so this page never costs a build — and for video it is
 * the stage's poster, which media builds under that key too.
 */
export const thumb_src = (media) => `/media/media/${media}?type=image/webp&max=500_2`

/** The original bytes, exactly as they sit — Open and Peek both read here. */
export const raw_href = (media) => `/media/media/${media}?raw=true`

/** How much a Peek asks for: enough to know what a file is, never all of it. */
export const PEEK_BYTES = 2048

/** The fetch init for a peek — a Range for the first `PEEK_BYTES`. */
export const peek_init = () => ({ headers: { Range: `bytes=0-${PEEK_BYTES - 1}` } })

/** Which kinds a thumb is worth asking for. */
export const has_thumb = (kind) => kind === "image" || kind === "video"

/** Which kinds a Peek could show as text. */
export const can_peek = (kind) =>
	kind === "text" || kind === "code" || kind === "document"

/** Where Open goes: the lightbox for what the stage shows, the file otherwise. */
export const opens_in = (kind) => (has_thumb(kind) ? "lightbox" : "file")

/**
 * Whether a peek's text is really bytes in disguise (a pdf, say): a NUL,
 * or a run of control characters / replacement marks in the first half KB.
 */
export const looks_binary = (text = "") => {
	let odd = 0
	for (const ch of String(text).slice(0, 512)) {
		const c = ch.codePointAt(0)
		if (c === 0) return true
		if ((c < 32 && c !== 9 && c !== 10 && c !== 13) || c === 0xfffd) odd++
	}
	return odd > 8
}

/**
 * What the `<pre>` shows for a peek's answer: the text (trimmed to
 * `PEEK_BYTES`, in case the door ignored the Range), whether it was
 * bytes rather than text, and whether the file goes on past it (a 206).
 */
export const peek_of = (text = "", status = 200) => {
	const s = String(text)
	const binary = looks_binary(s)
	return {
		text: binary ? "" : s.slice(0, PEEK_BYTES),
		binary,
		more: status === 206 || s.length > PEEK_BYTES,
	}
}

/** A size for a row, through the caller's formatter (`bytes_to_pretty`). */
export const size_label = (size, pretty) =>
	typeof size === "number" && size >= 0 ? (pretty(size) ?? `${size} B`) : ""

/** How sure the librarian is, as a person reads it: `82% sure`, or its own word. */
export const sure_label = (confidence) => {
	if (typeof confidence === "number" && Number.isFinite(confidence)) {
		const pct = confidence <= 1 ? confidence * 100 : confidence
		return `${Math.round(Math.min(100, Math.max(0, pct)))}% sure`
	}
	return typeof confidence === "string" ? confidence : ""
}

const by_name = (a, b) =>
	String(a?.name ?? a?.from ?? "").localeCompare(
		String(b?.name ?? b?.from ?? ""),
		undefined,
		{ numeric: true, sensitivity: "base" },
	)

/**
 * A group's rows in one list: the sure ones first, then the tail it's not
 * so sure about — each set by name, every row saying which it is.
 */
export const rows_of = (group) => [
	...[...(group?.rows ?? [])].sort(by_name).map((r) => ({ ...r, unsure: false })),
	...[...(group?.unsure ?? [])].sort(by_name).map((r) => ({ ...r, unsure: true })),
]

/** Sure rows the listing leaves out (the door caps it) — File them takes those too. */
export const hidden_count = (group) =>
	group?.more ? Math.max(0, (group.count ?? 0) - (group.rows?.length ?? 0)) : 0

/**
 * What the librarian passed on (`GET /lanli/left`), as listed: folders
 * first, then by path; anything that isn't a list is nothing to show.
 */
export const left_of = (v) =>
	(Array.isArray(v) ? v.filter((i) => i && (i.path || i.name)) : []).sort(
		(a, b) =>
			(a.what === "dir" ? 0 : 1) - (b.what === "dir" ? 0 : 1) ||
			String(a.path ?? "").localeCompare(String(b.path ?? ""), undefined, {
				numeric: true,
			}),
	)

/** One left item's fact line: `folder · 12 files`, `file`. */
export const left_label = (item) => {
	const what = item?.what === "dir" ? "folder" : "file"
	const n = item?.count
	return typeof n === "number" && n > 0
		? `${what} · ${n.toLocaleString()} ${n === 1 ? "file" : "files"}`
		: what
}
