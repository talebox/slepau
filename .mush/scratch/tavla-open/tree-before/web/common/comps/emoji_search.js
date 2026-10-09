/**
 * The picker's query rule, out of the component so it can be held bare
 * (`emoji_search.test.js`) — the trie, the DOM and the clipboard all live
 * elsewhere.
 *
 * **The matching itself is not here.** The query's *cut* is the household's
 * one rule (`@utils/match::words`, `common/src/search.rs`), and **every word
 * must land**, as a note's must (`emoji_db/parse.js` grew that against the
 * trie) — though the index lands a substring where `holds` wants a word's
 * start, and that file says why. What is left here is emoji-specific and two
 * rules wide: **the floor** below which there is nothing to ask, and **the
 * cap** on what one screen of hits may cost.
 */

/**
 * Characters before the trie is asked. Below it there is no answer to show:
 * `Emojis.svelte` used to leave the last answer on screen, so backspacing to
 * a deleted query kept its results. Emoji-specific, because a two-character
 * emoji query is a word stem every time — `a` is not a question.
 */
export const MIN_QUERY = 3;

/**
 * What one query shows: `{ rows }`.
 *
 * A query below the floor — or a trie that has not loaded — shows nothing,
 * never the previous query's answer. `max` caps one screen of hits; there is
 * no "…" marker, because nothing the old one drew after the list was a way to
 * see the rest (`Emojis.svelte`'s literal `...` div was the bug it looked
 * like).
 */
export function results(filter, search, max = 100) {
	const query = filter ?? "";
	if (!search || query.trim().length < MIN_QUERY) return { rows: [] };
	const hits = search(query);
	return { rows: max != null && hits.length > max ? hits.slice(0, max) : hits };
}
