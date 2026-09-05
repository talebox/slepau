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
 */

/** Open rows across groups — the strip's badge count. */
export const open_count = (groups = []) =>
	(Array.isArray(groups) ? groups : []).reduce(
		(n, g) => n + (g.count ?? 0) + (g.unsure?.length ?? 0),
		0,
	)

/** What a group calls itself — the place it files to; causes don't show. */
export const group_title = (group) => {
	if (group?.to) return String(group.to)
	const b = group?.batch ?? ""
	if (b === "dates") return "by the day they were taken"
	if (b.startsWith("label/")) return b.slice("label/".length)
	return b
}

/** The home strip's one line; empty string when there's nothing to say. */
export const strip_line = (groups) => {
	const n = open_count(groups)
	if (!n) return ""
	const files = n === 1 ? "file" : "files"
	return `The librarian wants to file ${n.toLocaleString()} ${files} — look?`
}

/** A mkdir hitting an existing folder is the goal, not a failure. */
export const shrug = (op, error) =>
	op?.door === "mkdir" && String(error).includes("already there")

/**
 * Runs an accept's ops in order with `post(path, body)` (a fetchJson-ish
 * promise of the parsed answer). Answers `{filed, skipped, seqs}`: how
 * many entries gained a name, what refused (with the server's own
 * sentence), and the journal seqs — the undo's handle.
 */
export async function run_ops(ops = [], post) {
	let filed = 0
	const skipped = []
	let seqs = []
	for (const op of ops) {
		try {
			const done = await post(`/media/tree/${op.door}`, op.body)
			if (op.door === "link") filed++
			seqs = seqs.concat(done?.seqs ?? [])
		} catch (e) {
			if (!shrug(op, e)) skipped.push({ op, said: String(e) })
		}
	}
	return { filed, skipped, seqs }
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
