/**
 * The household's matching rule — one rule for every source that greps what
 * a person wrote, and the JS half of the Rust the servers run
 * (`common/src/search.rs`: `words`/`holds`, and the span a row's mark is cut
 * by). A neighbour of `search.js`, and pure, so `match.test.js` holds it
 * without a source, a socket or a server — and so every reader of a server's
 * answer makes the same cut the server did.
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

/**
 * A string as search compares it: lowercased a character at a time.
 *
 * Doing the fold ourselves — one character at a time — is what lets a match be
 * cut back out of the original: a character's lowercase can be longer than the
 * character (`İ` folds to two of them), so a byte offset into the fold is not
 * one into the text. The box folds the same way
 * (`slepau/tavla/src/conversation/view.rs::fold`), so a word it matched is a
 * word cut on the same boundary here.
 */
const fold = (s) => [...String(s ?? "")].map((c) => c.toLowerCase()).join("")

/**
 * Where the first of the query's own words sits in `text`, case folded:
 * `{ start, end }` in `text`'s own indices, or `null`. The box frames its
 * excerpt around the first word it matched (`common/src/search.rs`), so a
 * reader highlights that same word — the whole phrase is not a word, and a
 * row holding `stale` and `bread` apart would never show a literal
 * `stale bread`. An empty query is nothing to find.
 *
 * The **other half of [`holds`]**, and one rule for every reader: the drawer's
 * chips and the chrome's overlay highlight with it (`apps/tavla/lib/search.js`
 * re-exports it, so a row's mark is the same cut in both places).
 */
export function find(text, query) {
	const t = String(text ?? "")
	if (!t) return null
	const folded = fold(t)
	const word = words(query).find((w) => folded.includes(w))
	if (!word) return null
	const at = folded.indexOf(word)
	const ends = at + word.length
	// Walk the text and its fold together, one character at a time, so the
	// folded span lands back on what a person reads.
	let f = 0
	let start = null
	let i = 0
	for (const c of t) {
		if (f >= ends) return { start, end: i }
		if (start === null && f >= at) start = i
		f += fold(c).length
		i += c.length
	}
	return start === null ? null : { start, end: t.length }
}

/**
 * A row's text, cut into the three pieces a renderer needs: what came before
 * the match, the match itself, and what follows. No match — a title that does
 * not hold the query, an excerpt the box framed around it but the query has
 * been typed past — is one piece, shown whole.
 */
export function split(text, query) {
	const t = String(text ?? "")
	const at = find(t, query)
	if (!at) return { before: t, hit: "", after: "" }
	return {
		before: t.slice(0, at.start),
		hit: t.slice(at.start, at.end),
		after: t.slice(at.end),
	}
}
