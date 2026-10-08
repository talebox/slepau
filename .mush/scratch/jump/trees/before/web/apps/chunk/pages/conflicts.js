/**
 * The conflicts inbox's own logic: how copies gather, and how one goes
 * back onto the note it forked from.
 *
 * A copy is a real note carrying `conflict_of: <original>`, built by
 * chunk's `conflict_value` out of the write that lost the race — the
 * writer's fields, with line 1's words wearing the op id and the original
 * named as a parent in the block. Nothing here merges anything, ever; it
 * decides which fields stand.
 *
 * **Fields, never text** (`docs/notes.md`): what goes back onto the
 * original is a *patch* — title, body, the base it was read from — and the
 * server splices it into the note that is there, so the block (`id:`,
 * `conflict_of:`, shares, unknown props) is never in this file's hands.
 *
 * The inbox groups by original because that is the shape trouble actually
 * arrives in. A base that goes stale stays stale until something puts it
 * right, so one note collects copies at the rate its owner types — a real
 * box made fourteen of one note in twenty-seven seconds. Fourteen rows
 * asking fourteen times is not an inbox, it is the same question again.
 */

/** The prop chunk writes onto a copy, and the field the inbox keys off */
export const CONFLICT_OF = "conflict_of"

/** Which original a copy forked from, wherever the server put it */
export const original_of = (copy) => copy?.conflict_of ?? copy?.props?.conflict_of

/** When a copy was made — `modified`, falling back to `created` */
export const made_at = (copy) => copy?.modified ?? copy?.created ?? 0

/**
 * Copies gathered by the note they forked from, newest group first and
 * newest copy first inside it. A copy with no original named is its own
 * group under `undefined` — it still has to be answerable, and dropping
 * it would be the one loss this whole inbox exists to prevent.
 */
export const group_copies = (conflicts) => {
	const by_original = new Map()
	for (const copy of Array.isArray(conflicts) ? conflicts : []) {
		if (!copy?.id) continue
		const original = original_of(copy)
		// A copy naming no original can't share a card with one that does,
		// and its own id keeps it apart from the next orphan
		const key = original ?? `?${copy.id}`
		if (!by_original.has(key)) by_original.set(key, { key, original, copies: [] })
		by_original.get(key).copies.push(copy)
	}
	const groups = [...by_original.values()]
	for (const group of groups) {
		group.copies.sort((a, b) => made_at(b) - made_at(a))
		group.newest = group.copies[0]
		group.at = made_at(group.newest)
	}
	return groups.sort((a, b) => b.at - a.at)
}

/**
 * One proquint, exactly: consonant-vowel-consonant-vowel-consonant, the
 * shape `mint_op` and `mint_id` both make. Spelled out rather than as a
 * character class because a class matches far too much — "draft" is five
 * proquint letters and is not an id.
 */
const QUINT = "[bdfghjklmnprstvz][aiou][bdfghjklmnprstvz][aiou][bdfghjklmnprstvz]"
const OP_SUFFIX = new RegExp(`\\s*\\(${QUINT}_${QUINT}\\)\\s*$`)

/**
 * A copy's title without the bookkeeping chunk added: `# Trip (lujip_ziziv)`
 * is a copy of a note the writer was calling "Trip".
 *
 * The op id is what tells two copies of one note apart, so it earns its
 * place on the copy — but it is not a word anybody typed, and the inbox is
 * where you read what you wrote. The argument is the *field* the view
 * carries (`props.title`), never a line read out of a text.
 */
export const copy_title = (title) => {
	const said = String(title ?? "").trim()
	return said.replace(OP_SUFFIX, "").trim() || said
}

/**
 * **The patch that puts a copy back on its original** (`docs/notes.md`,
 * "Writes are field-shaped"). The copy's body is somebody's writing, and
 * keeping it is keeping what they wrote; a title the writer changed comes
 * with it, and where the two agree the patch names no title at all, so the
 * original's line 1 stands untouched.
 *
 * What the patch cannot do is what the text splice used to: lose a field.
 * The original's parents, its shares, its claim and every prop nobody
 * edited are *its* block, and the server keeps them — which is also why the
 * copy's `conflict_of:` marker never lands on the original.
 *
 * `base` is the `value_hash` the original was read at: an edit that names
 * no version is an overwrite, and the server refuses it as one. `undefined`
 * when there is nothing to put back — no body read, or no base to write
 * against, both of which are questions for a human rather than a write to
 * send.
 */
export const keep_patch = (copy_view, original_view) => {
	const body = copy_view?.body
	if (typeof body !== "string") return undefined
	const base = original_view?.value_hash
	if (typeof base !== "string" || !base) return undefined
	const said = copy_title(copy_view?.props?.title)
	const had = String(original_view?.props?.title ?? "").trim()
	return said && had && said !== had ? { title: said, body, base } : { body, base }
}

/** How the card counts itself: `14 copies`, `1 copy` */
export const copies_line = (n) => `${n} ${n === 1 ? "copy" : "copies"}`

/**
 * What the card says the decision is. One copy is a question about a
 * version; a pile is a question about a run, and saying so is the
 * difference between an inbox and a list of the same question.
 */
export const group_line = (n) =>
    n === 1
        ? "Two edits met. Nothing was merged — you decide what stays."
        : `${n} copies of one note. They came from one run of saves, so the newest is almost certainly the one you meant.`
