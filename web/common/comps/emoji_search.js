/**
 * The picker's query rule, out of the component so it can be held bare
 * (`emoji_search.test.js`) — the trie, the DOM and the clipboard all live
 * elsewhere.
 */

/**
 * Characters before the trie is asked. Below it there is no answer to show:
 * `Emojis.svelte` used to leave the last answer on screen, so backspacing to
 * a deleted query kept its results (docs/ui/audit_apps.md, E1).
 */
export const MIN_QUERY = 3;

/**
 * What one query shows: `{ rows, more }`.
 *
 * A query below the floor — or a trie that has not loaded — shows nothing,
 * never the previous query's answer. `more` says the trie had more than
 * `max` hits; `rows` is capped to them (the picker's "…" after the list).
 */
export function results(filter, search, max = 100) {
	const query = filter ?? "";
	if (!search || query.length < MIN_QUERY) return { rows: [], more: false };
	const hits = search(query);
	const more = hits.length > max;
	return { rows: more ? hits.slice(0, max) : hits, more };
}
