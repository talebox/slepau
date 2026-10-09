/**
 * The household's matching rule — one rule for every source that greps what
 * a person wrote, and the JS half of the Rust the servers run
 * (`common/src/search.rs`: `words`/`holds`). A neighbour of `search.js`, and
 * pure, so `match.test.js` holds it without a source, a socket or a server —
 * and so every reader of a server's answer makes the same cut the server did.
 *
 * **Words, and every word must land.** A query is cut into words —
 * lowercased, split on anything that is not a letter or a digit, deduped, in
 * order — and a field *holds* the query when every word is the beginning of
 * some word of the field: `lake` finds `lakes` and `lake_house.jpg`, `ake`
 * finds nothing, and `stale wrong` finds a note holding both however far
 * apart they sit. This is the librarian's own rule
 * (`slepau/lanli/src/search.rs::tokens`/`hits`), lifted to the household's
 * other greps so a query means the same thing whichever source answers it.
 *
 * **Case folds, accents do not.** Both sides are lowercased a character at a
 * time, so a match can be cut back out of the text a person reads; an accent
 * is kept exact — folding `café` onto `cafe` would silently merge two names,
 * and needs a normalization table no door here carries.
 *
 * The rule replaced two things that were wrong for a person's query: chunk's
 * `(?im)` regex, which a `(` or `[` choked and which read `stale wrong` as
 * one phrase, and tavla's whole-query substring, which missed two words
 * apart. A source's ask is still the query as typed; the *server* that greps
 * the text cuts it by this rule, and a reader that wants to know which field
 * answered calls `holds` on the fields the view carries.
 */

/** The query's words: lowercased, split on anything that is not a letter or
 * a digit, deduped, in first-seen order
 * (`slepau/lanli/src/search.rs::tokens`, `common/src/search.rs::words`). */
export const words = (query) => [
	...new Set(
		String(query ?? "")
			.toLowerCase()
			.split(/[^\p{L}\p{N}]+/u)
			.filter(Boolean),
	),
]

/**
 * Does `field` hold every word of the query? `lake` finds `lake_house.jpg`
 * and `lakes`; `ake` finds nothing; every word must land somewhere, exactly
 * as it must for a row to answer at all. An empty query holds nothing,
 * because nothing was asked — the same cut `slepau/lanli/src/search.rs::hits`
 * makes (`common/src/search.rs::holds`).
 */
export const holds = (field, query) => {
	const asked = words(query)
	if (!asked.length) return false
	const held = String(field ?? "")
		.toLowerCase()
		.split(/[^\p{L}\p{N}]+/u)
	return asked.every((word) => held.some((w) => w.startsWith(word)))
}
