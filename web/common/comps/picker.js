/**
 * **The media picker's listing** — its rules, pure: no DOM, no store, no
 * socket, so `picker.test.js` (beside this file) holds them under plain
 * `node --test` (`docs/testing.md`).
 *
 * **Shared rules, each island its own surface** (owner, 2026-10-09). These
 * are the *rules* of asking a view's listing and reading its answer; the
 * components that ask them are their islands' own — `apps/chunk/comps/
 * MediaPicker.svelte` (kurji's listing view, kurji's `Media`) and
 * `apps/tavla/MediaPicker.svelte` (the same door, tavla's own `Modal` and
 * tiles). This file stays pure on purpose: a store or a DOM read here would
 * ride into every island that depends on it, which is exactly the coupling
 * the split removes.
 *
 * A listing is a view's own page — `views/{id}/paged`, kurji's **one**
 * listing door (`slepau/kurji/src/socket.rs`, pinned by
 * `apps/kurji/listing_door.test.js`) — and the picker reads the home view's:
 * the row the listing marks `root` (`apps/kurji/views.js::home_of`), which is
 * what `home_id$` already answers. The list scrolls **forward**: the first
 * answer *replaces* it (its own ask carries no cursor), every step after it
 * appends, and a page shorter than the limit it asked for is the end.
 *
 * **One resource carries many askers' answers** (`@stores/socket`: a reply
 * lands on whichever subscription shares its resource string), so the one
 * thing a listing may never do is splice somebody else's page. The chrome's
 * own media search asks this very door (`apps/kurji/store.js::paged_search`),
 * and so does the picker's own field: a page belongs to this list only when
 * the `search` it answers with is the one the field is asking ([`accepts`]).
 *
 * **The query is not cut here.** The box greps the names itself —
 * `slepau/kurji/src/socket.rs::cut_of`, a lowercased *substring* over the
 * record's name and its id — which is **not** `common/src/search.rs`'s word
 * rule the household's other greps run (#348, `@utils/match`). Kurji's view
 * door has not been moved onto it; that is owed there, said here, and no
 * second matching rule is written in this file for it.
 */

/** How many records one page asks for — the picker's own page, for a listing
 *  and for a search alike: one page size, so a step means the same thing
 *  wherever it is taken. It is also the size the subscription's own ask names
 *  (`MediaPicker.svelte::open`), because a bare ask would take the door's
 *  default (`CursorQuery::default`'s 10) and a picker's first screen holds
 *  more than that. */
export const PAGE = 30

/** The question the field is asking, as a page ask: blank words are the plain
 *  listing, and words are the box's own name search over it. There is no
 *  client-side filter and none is wanted — the door covers the whole
 *  membership, where the picker holds one page of it. */
export const first_ask = (query) => {
	const words = String(query ?? "").trim()
	return words ? { search: words, limit: PAGE } : { limit: PAGE }
}

/** The ask for **the next page** of the list in hand, or `null` at its end
 *  (nothing there at all, or the last page was short). A step carries the
 *  question it steps through, so a search pages its own hits. */
export const next_ask = (items, done, query) => {
	if (done || !items?.length) return null
	return {
		...first_ask(query),
		cursor: { after: items[items.length - 1].id },
	}
}

/** Is this answer the list's own? A page answers `query.search` — the words
 *  this picker sent — and a page that answers another question (the chrome's
 *  search for the same view, the listing's own first page landing while a
 *  search is up) is not this list's to splice. */
export const accepts = (page, query) =>
	!!page &&
	(page.query?.search ?? null) === (first_ask(query).search ?? null)

/** The list after a page lands: the first page of a question *replaces* it
 *  (its ask carried no cursor), a step appends to it. */
export const land = (items, page) => {
	const data = Array.isArray(page?.data) ? page.data : []
	return page?.query?.cursor ? [...(items ?? []), ...data] : data
}

/** Is this the last page? A page shorter than the limit **it** asked for is
 *  the end — the limit the answer echoes, never this build's idea of one. */
export const at_end = (page) => (page?.data?.length ?? 0) < (page?.query?.limit ?? PAGE)

/** The selection after a tile is tapped: the record is in or out **by its
 *  id**, and the order it was tapped in is kept (that is the order the words
 *  land in the note). A page replayed later hands over equal records, not the
 *  same objects, so identity is the id and never the object. */
export const toggle = (selected, item) =>
	(selected ?? []).some((m) => m.id === item.id)
		? selected.filter((m) => m.id !== item.id)
		: [...(selected ?? []), item]

/** **An upload is a listing's news too, and the picker takes it as a tap.**
 *
 * A batch that crosses the picker's own Upload door lands in the library
 * (`POST /kurji/kurji` writes a record whose `created` is now and whose
 * `arrival` is the drop); the box files it in **every view whose question
 * admits it**, never in one view of its own — the home view's blank
 * membership is the widest of them, and `added`/`recent` admit a hand's drop
 * by their own filters (`slepau/kurji/src/db/views.rs::birth_set`). So the
 * listing updates the way the stream's own ping would: the page is asked
 * again, and what came back is what the view really holds.
 *
 * The three rules below are that half — what the fresh page does to the
 * selection, and what the picker says when the person's own question (or the
 * view) leaves a landed record out, or when a file never landed at all. They
 * are pure for the same reason every rule here is: both pickers read them,
 * and `node --test` holds them without a DOM.
 */

/** The selection after a batch's page lands: every record **on the page**
 *  that the batch landed is chosen — the tap the person would have made, after
 *  whatever they had already chosen — and a landed record the view or the
 *  field's words leave out is not. Insert may only carry what the person can
 *  see, so a record off-screen is never silently attached. `ids` is the
 *  batch's own answer (`post_many` returns one record per file that crossed;
 *  a refused file returns none). */
export const select_landed = (selected, items, ids) => {
	const chosen = new Set((selected ?? []).map((m) => m.id))
	const landed = new Set(ids ?? [])
	const added = (items ?? []).filter((m) => landed.has(m.id) && !chosen.has(m.id))
	return added.length ? [...(selected ?? []), ...added] : [...(selected ?? [])]
}

/** What the picker says when a batch landed and the listing on screen does
 *  not carry all of it. The person's own question is the reason, and which
 *  one is the whole answer: the field's words, or the view's own membership.
 *  `""` when every landed record is here, and when nothing landed (a refused
 *  file has its own sentence). */
export const unseen_line = (ids, items, query = "") => {
	const here = new Set((items ?? []).map((m) => m.id))
	const missing = (ids ?? []).filter((id) => !here.has(id))
	if (!missing.length) return ""
	const words = String(query ?? "").trim()
	if (words) return `${missing.length} uploaded don't match “${words}”.`
	return `${missing.length} uploaded ${missing.length === 1 ? "isn't" : "aren't"} in this view.`
}

/** A refusal's reason as **one plain line**: a door that answers an HTML page
 *  — nginx's 413, a proxy's 502 — says its sentence in the page's `<title>`,
 *  and a browser's own failure is already a sentence. Tags never reach the
 *  hint line: the grid is a person's, not a debug dump. */
const reason_of = (why) => {
	const text = String(why ?? "")
	const title = /<title[^>]*>([^<]+)<\/title>/i.exec(text)?.[1]
	const line = title ?? (text.split(/[\r\n]+/).find((l) => l.trim()) ?? "")
	const plain = line.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim()
	return plain.length > 90 ? plain.slice(0, 90).trimEnd() + "…" : plain
}

/** What the picker says when a file was refused: the shared upload card says
 *  **how many** landed and failed (`@utils/uploads::uploaded_line`), and the
 *  picker says **which one and why** — the door's own words, never a second
 *  guess at them. `failed` is the per-file report the batch door hands back
 *  (`post_many`'s `on_file(file, result, error)`), read as `{name, why}`.
 *  `""` when every file landed: the card already says so, and the new tiles
 *  are the news. */
export const refused_line = (failed = []) => {
	const list = (failed ?? []).filter(Boolean)
	if (!list.length) return ""
	const why = reason_of(list[0].why)
	const who = list.length === 1
		? `“${list[0].name || "A file"}”`
		: `${list.length} files`
	return `${who} didn't land${why ? ` — ${why}` : "."}`
}

/** What a list with nothing to show says. The door's own refusal is a
 *  sentence and wins, so a refusal is never silence; a search that reached
 *  nothing is not a library with nothing in it. */
export const empty_line = (query, said = "") => {
	if (said) return String(said)
	const words = String(query ?? "").trim()
	return words
		? `Nothing matches “${words}”.`
		: "Nothing here yet — upload something."
}
