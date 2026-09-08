/**
 * The conflicts inbox's own logic: how copies gather, and how one goes
 * back onto the note it forked from.
 *
 * A copy is a real note carrying `conflict_of: <original>`, built by
 * chunk's `conflict_value` out of the write that lost the race — the
 * writer's text verbatim, with line 1 rewritten to carry the op id and
 * the original as a parent, and the marker appended. Nothing here merges
 * anything, ever; it decides which whole text stands.
 *
 * The inbox groups by original because that is the shape trouble actually
 * arrives in. A base that goes stale stays stale until something puts it
 * right, so one note collects copies at the rate its owner types — a real
 * box made fourteen of one note in twenty-seven seconds. Fourteen rows
 * asking fourteen times is not an inbox, it is the same question again.
 */

/** The marker chunk appends, and the line the inbox keys off */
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
 * A copy's title without the bookkeeping chunk added: `# Trip (lujip_ziziv)
 * -> niloj_muruz` is a copy of a note the writer was calling "Trip".
 *
 * The op id is what tells two copies of one note apart, so it earns its
 * place on the copy — but it is not a word anybody typed, and the inbox is
 * where you read what you wrote.
 */
export const copy_title = (title) => {
	const said = String(title ?? "").trim()
	return said.replace(OP_SUFFIX, "").trim() || said
}

/**
 * **The text that puts a copy back on its original.** Line 1 is the
 * original's, whole — it carries where the note lives and what it is
 * called, and neither of those is what the copy forked over. Everything
 * below is the copy's, minus the marker.
 *
 * The one thing the copy's line 1 does carry is a title the writer may
 * have typed themselves, so when the two differ, theirs wins the words
 * while the original keeps its parents. A copy is somebody's writing; the
 * point of keeping it is to keep what they wrote.
 *
 * `undefined` when there is nothing to put back — an empty copy, or a
 * copy we hold no original for, both of which are questions for a human
 * rather than a write to send.
 */
export const keep_value = (copy_value, original_value) => {
	if (typeof copy_value !== "string" || !copy_value.length) return undefined
	if (typeof original_value !== "string" || !original_value.length) return undefined
	const copy = split_first_line(copy_value)
	const original = split_first_line(original_value)
	const body = copy.rest
		.split("\n")
		.filter((line) => !line.startsWith(`${CONFLICT_OF}:`))
		.join("\n")
	return `${line_one(copy.first, original.first)}\n${body}`
}

/** `[line 1, everything after it]` — a value with no newline is all line 1 */
const split_first_line = (value) => {
	const cut = value.indexOf("\n")
	return cut < 0
		? { first: value, rest: "" }
		: { first: value.slice(0, cut), rest: value.slice(cut + 1) }
}

/**
 * The original's line 1, wearing the copy's title when the writer changed
 * it. Parents and arrow are the original's either way: where a note sits
 * in somebody's tree is not what a conflict was about.
 */
const line_one = (copy_first, original_first) => {
	const copied = title_part(copy_first)
	const kept = title_part(original_first)
	if (!copied.title || !kept.title || copy_title(copied.title) === kept.title) {
		return original_first
	}
	return `# ${copy_title(copied.title)}${kept.tail}`
}

/** A heading split into its words and whatever `-> parents` followed */
const title_part = (first) => {
	const m = /^#\s+(.*?)\s*([-=]?>\s*.*)?$/.exec(String(first ?? ""))
	if (!m) return { title: "", tail: "" }
	return { title: m[1].trim(), tail: m[2] ? ` ${m[2].trim()}` : "" }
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
