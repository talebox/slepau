/**
 * The chrome's search, minus the pixels (docs/ui/plan.md, "Search — one
 * overlay, scoped by island"): which sources a scope asks, how their answers
 * group, where the keyboard cursor may go, and what a hit links to. Every
 * rule the overlay (`@comps/Search.svelte`) follows is a function here, so
 * `search.test.js` can hold it without a DOM.
 *
 * A **source** is one island's answer to a query — `{ name, label, search }`,
 * where `search(query)` resolves to raw hits `{ id, title }` — the title a
 * field the source holds (`props.title`), never a line read out of a note's
 * text (`docs/notes.md`: the web never parses a value). The registry
 * declares which islands have one (`search: label`, `@stores/registry`);
 * `@stores/islands` loads each lazily through the island's `island.js` seam.
 * Nothing here knows how a source finds things — chunk greps values on the
 * server, kurji asks its socket view for names, tavla asks the box for the
 * caller's own chats — only how to ask several at once and lay the answers
 * out.
 *
 * The *matching* rule is not here either: a query means the same thing to
 * every source because `@utils/match` says so (`words`/`holds`), and each
 * server that greps the text runs its Rust half (`common/src/search.rs`).
 */

/** The universal link (`config/routes.toml` `[front].x`): resolves at any
 * node — from the replica this box holds, or an honest 404 — so a hit keeps
 * working when the resource's home is another box. */
export const x_href = (id) => `/x/${id}`

/** The two scopes: the island you're standing on, or everything. */
export const HERE = "here"
export const ALL = "all"

/** Can this island be searched on its own? Home, auth, vreji can't — they have
 * no source — so "Here" would be an empty list with a toggle to nowhere. */
export const has_here = (sources, here) => sources.some((s) => s.name === here)

/** Where the overlay opens: scoped to the island when it can be, everything
 * otherwise. */
export const default_scope = (sources, here) => (has_here(sources, here) ? HERE : ALL)

/** The sources a scope asks. `HERE` on an island with no source asks nobody. */
export const scoped = (sources, here, scope) =>
	scope === ALL ? sources : sources.filter((s) => s.name === here)

/** …and the other one, for the toggle. */
export const flip = (scope) => (scope === ALL ? HERE : ALL)

/**
 * Ask every source at once and wait for all of them. A source that throws
 * (a door not carried, a socket refused, a regex the server choked on) is an
 * empty group with `failed` set — never a rejection, because one island
 * being down must not blank the others' answers. Hits come back decorated
 * with the app they belong to and their universal link; a source's raw hit
 * never carries either, so no island can link somewhere private.
 */
export async function ask(sources, query) {
	const answers = await Promise.all(
		sources.map((s) =>
			Promise.resolve()
				.then(() => s.search(query))
				.then(
					(hits) => ({
						name: s.name,
						label: s.label,
						hits: (Array.isArray(hits) ? hits : []).map((h) => hit(s.name, h)),
					}),
					() => ({ name: s.name, label: s.label, hits: [], failed: true }),
				),
		),
	)
	return answers
}

/** One result row: `{ app, id, title, href, where }`. A hit with no title
 * shows its id — a proquint is a name a person can read back. `where` is the
 * source's own one-line reason the row is here — the server that read the
 * text framed it (tavla's snippet, chunk's), never a value the web parsed
 * (`docs/notes.md`) — and is empty when the field the source holds already
 * says it, so a title-only hit needs no second line. The `app` rides along
 * for the row's resolver (`@utils/resolve`); it is a fact about the hit, not
 * something the overlay paints. */
export const hit = (app, raw) => ({
	app,
	id: raw.id,
	title: raw.title || raw.id,
	href: x_href(raw.id),
	where: raw.where ?? "",
})

/** How many rows a group shows before it says "and N more". */
export const PER_GROUP = 20

/**
 * Results grouped by app: the island you're standing on first, the rest in
 * the order they were asked (registry order), empty groups dropped. Each
 * group carries the rows it shows and how many it didn't.
 */
export function group(answers, here, per = PER_GROUP) {
	const groups = answers
		.filter((a) => a.hits.length)
		.map((a) => ({
			name: a.name,
			label: a.label,
			hits: a.hits.slice(0, per),
			more: Math.max(0, a.hits.length - per),
		}))
	return [
		...groups.filter((g) => g.name === here),
		...groups.filter((g) => g.name !== here),
	]
}

/** The rows the cursor walks: every shown hit, in reading order. */
export const flatten = (groups) => groups.flatMap((g) => g.hits)

/** Move the cursor `d` rows. It never leaves the list: no wrap, and `-1` only
 * when there is nothing to stand on. The first row is selected as soon as
 * there is one, so Enter always means "the top hit" until you move. */
export const step = (i, n, d) => (n ? Math.min(n - 1, Math.max(0, i + d)) : -1)

/**
 * "Only the newest ask counts." Every ask takes a ticket; when its answer
 * lands, `current(t)` says whether anyone still wants it — a slow answer for
 * a query you've already typed past is dropped, not painted over the fresh
 * one. `clear()` invalidates everything in flight (a scope change, a close).
 */
export function latest() {
	let n = 0
	return {
		take: () => ++n,
		current: (t) => t === n,
		clear: () => ++n,
	}
}

/** What the person typed, as the sources should see it. A query is never
 * empty: whitespace is nothing to search for, and the sources say so with a
 * 400 rather than answering everything. */
export const clean = (query) => (query ?? "").trim()
