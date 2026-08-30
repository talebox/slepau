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

/** What a group calls itself — places have names, causes don't show. */
export const group_title = (group) => {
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
