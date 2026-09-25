/**
 * The overlay's rows (`store.js`'s `search`): the librarian's hits and the
 * paged view's joined by id, and the one thing the two sources see
 * differently — what a row is *called*. Pure, so `node --test` can hold it
 * without a store, a socket or Svelte (`store.js` reaches for all three) —
 * the split `remove_line.js` gave the delete toast.
 *
 * **Two sources, one page.** `GET /lanli/search` answers
 * `[{media, b3, name, caption, score}]`, weighted over everything a record
 * *is* — told, caption, tags, seen text, labels, then name
 * (`slepau/lanli/src/search.rs`, the six weights) — scoped to the asker.
 * Kurji's paged view is handed those `media` ids and unions them into its
 * sieve (`CursorQuery.ids`, `slepau/kurji/src/db/view.rs`): a named, owned
 * id answers even for an attic record, which a plain search never lists
 * (`views_all_paged_search_unions_the_given_ids`). The page is what the
 * rows are cut from — it holds the record and its name, while the librarian
 * only says which records the question reached, and names them.
 *
 * **A title is a field the source holds**, never text parsed client-side
 * (`docs/ui/plan.md`, Search). For media the name and the librarian's
 * caption are both real fields, so the choice between them is a rule: the
 * name when the name accounts for the query — a person who typed part of a
 * filename should see the filename — and the caption when *it* accounts
 * and the name does not. `insect` on `2025-05-30T11:44:04-04:00.png` titles
 * the row "A close-up of a small, pale insect…", which is the hit made
 * legible. "Accounts" is the librarian's own match — every query word a
 * word-prefix of some word of the field (`search.rs`'s `hits`) — so the
 * title is chosen by the rule that put the row in the answer.
 */
import { clean } from "../../common/utils/search.js"

/** The query's words, as the librarian cuts them: lowercased, split on
 * anything that is not a letter or a digit, deduped, in order
 * (`slepau/lanli/src/search.rs`'s `tokens`). */
export const tokens = (query) => [
	...new Set(
		String(query ?? "")
			.toLowerCase()
			.split(/[^\p{L}\p{N}]+/u)
			.filter(Boolean),
	),
]

/**
 * Does `field` account for the query, as the librarian counts a hit: every
 * query word a prefix of some word of the field (`search.rs`'s `hits` —
 * `lake` finds `lake_house.jpg` and `lakes`, `ake` finds nothing). Every
 * word must land somewhere, exactly as it must for a record to answer at
 * all; an empty query accounts for nothing, because nothing was asked.
 */
export const accounts = (field, query) => {
	const asked = tokens(query)
	if (!asked.length) return false
	const held = String(field ?? "")
		.toLowerCase()
		.split(/[^\p{L}\p{N}]+/u)
	return asked.every((word) => held.some((w) => w.startsWith(word)))
}

/** The librarian's `media` ids in its own (best-first) order, deduped — the
 * paged view's `ids`. A row with no `media` names a fact that is not a
 * record here (a folder, a word), so it has no id to hand on and is
 * skipped. */
export const named_ids = (lanli_rows) => {
	const seen = new Set()
	const ids = []
	for (const row of lanli_rows ?? []) {
		const id = row?.media
		if (typeof id !== "string" || !id || seen.has(id)) continue
		seen.add(id)
		ids.push(id)
	}
	return ids
}

/** One row's title — the field that answered, held as it came: the name
 * when it accounts, else the caption when that is what accounted, else the
 * name again (the hit was in a tag, a told word, a label — none of which is
 * a field this row holds, and a caption that doesn't mention the query
 * would explain nothing). An empty title falls back to the id in the
 * overlay's own `hit` (`@utils/search`). */
export const row_title = (name, caption, query) => {
	const held = name ?? ""
	if (!caption || accounts(held, query) || !accounts(caption, query)) return held
	return caption
}

/**
 * The overlay's rows: `{id, title}` exactly, the page's order first, then
 * any id the librarian named that the page did not answer — its `limit`
 * cuts named rows behind name hits, and a hit already in hand beats one the
 * cut dropped. One row per id: the page's record (and its name) wins when
 * both sources name it, and a repeat is dropped rather than listed twice.
 */
export const merge_rows = (media_rows, lanli_rows, query) => {
	// First wins, so a record the librarian answered under two b3s keeps its
	// strongest row (lanli answers best first).
	const named = new Map()
	for (const row of lanli_rows ?? [])
		if (row?.media && !named.has(row.media)) named.set(row.media, row)
	const seen = new Set()
	const rows = []
	for (const m of media_rows ?? []) {
		if (!m?.id || seen.has(m.id)) continue
		seen.add(m.id)
		rows.push({ id: m.id, title: row_title(m.name, named.get(m.id)?.caption, query) })
	}
	for (const [id, row] of named) {
		if (seen.has(id)) continue
		seen.add(id)
		rows.push({ id, title: row_title(row.name, row.caption, query) })
	}
	return rows
}

/**
 * The whole ask, so a test can hold both legs: the librarian first, then
 * the page with the ids it named. A librarian that failed, refused
 * (`lanli.js`'s shared bucket) or is not there at all is `[]`, and the page
 * is asked with no ids — exactly the ask that was made before there was a
 * librarian, because a partial answer beats none. A blank query is nothing
 * to search for: `[]`, and neither door is knocked on.
 *
 * `ask.lanli(query)` → `/lanli/search`'s rows; `ask.media(query, ids)` →
 * the paged view's `data`. The page's own failure still rejects — it is the
 * one leg that holds the record and its name, and the overlay already
 * renders a failed source as an empty group — while the librarian's never
 * does.
 */
export const rows_for = async (text, ask) => {
	const query = clean(text)
	if (!query) return []
	const lanli_rows = await Promise.resolve()
		.then(() => ask.lanli(query))
		.catch(() => [])
		.then((rows) => (Array.isArray(rows) ? rows : []))
	const media_rows = await ask.media(query, named_ids(lanli_rows))
	return merge_rows(media_rows, lanli_rows, query)
}
