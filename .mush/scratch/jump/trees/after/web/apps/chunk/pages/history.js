/**
 * Chunk's undo window, the logic — the trash, a note's steps back, and the
 * receipt a delete leaves behind — kept out of the components so
 * `node --test` can hold it without a DOM (like `autosave.js`).
 *
 * The backend is `slepau/chunk/src/db/history.rs`: every write replaces a
 * record, and the note keeps the last KEEP it replaced, none older than
 * WINDOW_DAYS. A delete is one more replacing — the newest step of a note
 * that is gone — which is what a trash row is: the trash lists step 0 of
 * every note you deleted. A restore is a new version through the ordinary
 * edit door, never a rewrite of what came before, so undo an undo and you
 * are where you were.
 *
 * The doors: `views/trash` and `chunks/<id>/history` over the socket (the
 * two listings, live), `GET /chunk/history/{id}/{n}` for one step's text and
 * `POST /chunk/history/{id}/{n}` to restore it. dacru speaks the same verbs
 * on the CLI (`dacru/src/history.rs`).
 *
 * No `title_of` lives here any more: a title is a *field* — the row's
 * `title`, or the view's `props.title` — and a note's text is nobody's here
 * to read (`docs/notes.md`). What the page diffs is text, and a diff is a
 * repair tool that shows the whole truth, block included.
 */

/** Steps back kept per note — history.rs `KEEP` */
export const KEEP = 32
/** How far back a step may reach — history.rs `WINDOW_SECS`, in days */
export const WINDOW_DAYS = 30
/** The window, said once: the history page's one line about it */
export const WINDOW_LINE = `The last ${KEEP} versions, up to ${WINDOW_DAYS} days back.`
/** The trash's one line about it */
export const TRASH_LINE = `Deleted notes stay ${WINDOW_DAYS} days.`

/**
 * The step a listing row restores by. A trash row is a note's step 0 — the
 * delete itself — and a history row carries its own `n`.
 */
export const step_of = (row) => (Number.isInteger(row?.n) && row.n >= 0 ? row.n : 0)

/** The restore door for one step */
export const restore_path = (id, n = 0) => `/chunk/history/${id}/${n}`

/** What to call a row: its title, else the id you'd restore it by */
export const name_of = (row) => String(row?.title ?? "").trim() || String(row?.id ?? "")

/** A row's name as a sentence says it: a title in quotes, a bare id as is */
export const quoted = (row) => {
	const title = String(row?.title ?? "").trim()
	return title ? `"${title}"` : String(row?.id ?? "")
}

// ── the history page ───────────────────────────────────────────────────

/**
 * How a step reads on the history page: a version is "the note before
 * <who>'s edit"; step 0 of a deleted note is "before <who> deleted it".
 * `me` turns the writer into "you"/"your".
 */
export const step_line = (step, me, deleted = false) => {
	const who = step?.by
	const mine = !!who && who === me
	if (deleted && step_of(step) === 0) return `Before ${mine ? "you" : who} deleted it`
	if (mine) return "Before your edit"
	return who ? `Before ${who}'s edit` : "Before an edit"
}

/** Who the "what changed" panel names */
export const changer = (step, me) => (step?.by && step.by === me ? "you" : step?.by || "someone")

/**
 * The value a step's write produced — what the panel diffs *against*: the
 * next-newer step's text, or the live note for step 0. `undefined` means
 * it isn't known yet (still fetching); a deleted note's step 0 has no
 * successor, and `null` says so.
 */
export const newer_of = (n, values, live, deleted = false) => {
	if (n === 0) return deleted ? null : live
	return values?.[n - 1]
}

/**
 * The lines that changed from `a` to `b`, for "what changed" — `[" ", line]`
 * kept, `["-", line]` gone, `["+", line]` new. The common head and tail go
 * first (an edit is usually one place in a long note); the middle is a
 * longest-common-subsequence, capped so a huge rewrite shows as one block
 * out and one block in rather than freezing the page.
 */
export const line_diff = (a, b, cap = 4_000_000) => {
	const A = split_lines(a)
	const B = split_lines(b)
	let head = 0
	while (head < A.length && head < B.length && A[head] === B[head]) head++
	let tail = 0
	while (
		tail < A.length - head &&
		tail < B.length - head &&
		A[A.length - 1 - tail] === B[B.length - 1 - tail]
	)
		tail++
	const out = A.slice(0, head).map((l) => [" ", l])
	const midA = A.slice(head, A.length - tail)
	const midB = B.slice(head, B.length - tail)
	if (midA.length * midB.length > cap) {
		for (const l of midA) out.push(["-", l])
		for (const l of midB) out.push(["+", l])
	} else {
		out.push(...lcs_diff(midA, midB))
	}
	for (const l of A.slice(A.length - tail)) out.push([" ", l])
	return out
}

/** "" is zero lines, like the server's `diff::lines` */
const split_lines = (s) => (typeof s === "string" && s.length ? s.split("\n") : [])

const lcs_diff = (A, B) => {
	const n = A.length
	const m = B.length
	if (!n) return B.map((l) => ["+", l])
	if (!m) return A.map((l) => ["-", l])
	// L[i][j]: the longest common run of A[i..] and B[j..]
	const w = m + 1
	const L = new Uint32Array((n + 1) * w)
	for (let i = n - 1; i >= 0; i--)
		for (let j = m - 1; j >= 0; j--)
			L[i * w + j] =
				A[i] === B[j] ? L[(i + 1) * w + j + 1] + 1 : Math.max(L[(i + 1) * w + j], L[i * w + j + 1])
	const out = []
	let i = 0
	let j = 0
	while (i < n && j < m) {
		if (A[i] === B[j]) {
			out.push([" ", A[i]])
			i++
			j++
		} else if (L[(i + 1) * w + j] >= L[i * w + j + 1]) {
			out.push(["-", A[i]])
			i++
		} else {
			out.push(["+", B[j]])
			j++
		}
	}
	while (i < n) out.push(["-", A[i++]])
	while (j < m) out.push(["+", B[j++]])
	return out
}

/**
 * A diff folded to its changes and `ctx` kept lines around each; a run of
 * hidden lines becomes one `["…", count]` row. Nothing changed: nothing.
 */
export const fold_diff = (diff, ctx = 2) => {
	const keep = new Array(diff.length).fill(false)
	let any = false
	diff.forEach(([op], i) => {
		if (op === " ") return
		any = true
		for (let k = Math.max(0, i - ctx); k <= Math.min(diff.length - 1, i + ctx); k++) keep[k] = true
	})
	if (!any) return []
	const out = []
	let hidden = 0
	diff.forEach((row, i) => {
		if (keep[i]) {
			if (hidden) out.push(["…", hidden])
			hidden = 0
			out.push(row)
		} else hidden++
	})
	if (hidden) out.push(["…", hidden])
	return out
}

// ── the listing moves under the page ──────────────────────────────────

/**
 * Do two rows name the same step? Steps are numbered from the newest, so
 * a write that lands while the page is open renumbers every one of them —
 * what was step n is step n+1 now — and a number alone says nothing
 * across that. The stamps do: when the version was written, when it was
 * replaced, by whom, how big it was.
 */
export const same_step = (a, b) =>
	!!a && !!b && a.at === b.at && a.modified === b.modified && a.by === b.by && a.bytes === b.bytes

/**
 * What a cache keyed by step number may keep once the listing changed
 * from `before` to `after`: the entries whose number still names the same
 * step. A text fetched under a number that now means another version
 * would show under that version's label — with "Restore this" aimed at
 * it. Nothing dropped: the very same object, so nothing re-renders.
 */
export const rekeyed = (by_n, before, after) => {
	const was = new Map((before ?? []).map((s) => [s.n, s]))
	const now = new Map((after ?? []).map((s) => [s.n, s]))
	const kept = Object.entries(by_n ?? {}).filter(([n]) =>
		same_step(was.get(Number(n)), now.get(Number(n))),
	)
	return kept.length === Object.keys(by_n ?? {}).length ? by_n : Object.fromEntries(kept)
}

/** How many lines went and how many came */
export const diff_counts = (diff) => {
	let gone = 0
	let came = 0
	for (const [op] of diff) {
		if (op === "-") gone++
		else if (op === "+") came++
	}
	return { gone, came }
}

/** The change in a word: `+3 −1 lines`, or that nothing moved */
export const change_line = (diff) => {
	const { gone, came } = diff_counts(diff)
	if (!gone && !came) return "Nothing changed."
	const parts = []
	if (came) parts.push(`+${came}`)
	if (gone) parts.push(`−${gone}`)
	return `${parts.join(" ")} ${came + gone === 1 ? "line" : "lines"}`
}

// ── the receipt a delete leaves ────────────────────────────────────────

/** How many receipts stay on the page — older ones are in the trash anyway */
export const RECEIPTS_MAX = 3

/**
 * The receipt for a delete of `ids`, named by what the trash says landed:
 * a row per id, carrying the step it restores by. An id the trash doesn't
 * list (the note wasn't the caller's to bring back, or the read failed)
 * stays on the receipt as `gone` — it's counted, not offered an Undo.
 */
export const receipt_of = (ids, trash, at = Date.now()) => {
	const by_id = new Map((Array.isArray(trash) ? trash : []).map((r) => [r?.id, r]))
	const rows = [...new Set((ids ?? []).filter(Boolean))].map((id) => {
		const r = by_id.get(id)
		return r ? { id, n: step_of(r), title: r.title } : { id, gone: true }
	})
	return { key: `${at}:${rows.map((r) => r.id).join(",")}`, at, rows }
}

/** The rows an Undo brings back */
export const undo_rows = (receipt) => (receipt?.rows ?? []).filter((r) => !r.gone)

/** The receipt's one sentence: `Deleted "Grocery list"`, `Deleted 3 notes` */
export const deleted_line = (receipt) => {
	const rows = receipt?.rows ?? []
	if (rows.length === 1) return `Deleted ${quoted(rows[0])}`
	return `Deleted ${rows.length} notes`
}

/** What Undo says when it's done */
export const back_line = (rows) => {
	if (!rows?.length) return "Nothing came back."
	if (rows.length === 1) return `${quoted(rows[0])} is back.`
	return `${rows.length} notes are back.`
}

/** Newest first, and never more than RECEIPTS_MAX on the page */
export const receipts_add = (list, receipt, max = RECEIPTS_MAX) =>
	[receipt, ...(list ?? [])].slice(0, max)

/** Got it — the receipt goes away */
export const receipts_drop = (list, key) => (list ?? []).filter((r) => r.key !== key)

/**
 * The trash is the truth about what is still gone. A note restored from
 * there, or by another page, has left it — and its row leaves the receipt
 * too: its step 0 is no longer the delete but the version before whatever
 * was written since, and an Undo aimed at that would walk a live note
 * back and call it "back". A receipt with nothing left to bring back
 * leaves the page; one the trash never listed (its rows `gone`) is not
 * the trash's to judge. `undefined` for a trash not read yet: nothing is
 * known, nothing moves — and an untouched list is the very same object.
 */
export const receipts_prune = (list, trash) => {
	if (!Array.isArray(trash)) return list ?? []
	const still = new Set(trash.map((r) => r?.id))
	let changed = false
	const out = (list ?? []).flatMap((r) => {
		const rows = r.rows.filter((row) => row.gone || still.has(row.id))
		if (rows.length === r.rows.length) return [r]
		changed = true
		return undo_rows({ rows }).length ? [{ ...r, rows }] : []
	})
	return changed ? out : (list ?? [])
}

/**
 * After an Undo: the rows that came back leave the receipt; a receipt with
 * nothing left to bring back leaves the page.
 */
export const receipts_settle = (list, key, back_ids) => {
	const back = new Set(back_ids ?? [])
	return (list ?? [])
		.map((r) => (r.key === key ? { ...r, rows: r.rows.filter((row) => !back.has(row.id)) } : r))
		.filter((r) => r.key !== key || undo_rows(r).length)
}
