/**
 * The touch editor's logic, minus the pixels (`docs/notes.md`, "The touch
 * editor"): what an editor opens on, what a save sends, and which notes the
 * parent picker may offer.
 *
 * **Nothing here assembles a note.** A save is the fields the editor holds —
 * title, body, parents — plus the base they were read at, and the server
 * splices them into the note that is there. That is the whole reason the
 * editor can hide a block: `id:`, `conflict_of:`, the shares and every prop
 * nobody edited are the server's to keep, because the editor never had them.
 */

import { is_transient } from "./autosave.js"

/** The parents a view carries, as a list of ids (`props.parents`) */
export const parents_of = (view) =>
	Array.isArray(view?.props?.parents)
		? view.props.parents.filter((v) => typeof v === "string" && v)
		: []

/**
 * The fields a view carries, as an editor holds them.
 *
 * **The body's frame newline comes off, exactly one of them.** A view's `body`
 * is the value's body *region*, and `notci/src/note.rs`'s `layout` ends that
 * region at the blank line that sets the block off — the last body line's own
 * terminator included. `config/note_vectors.json`'s `plain_note` is
 * `"# Trip\n\nPack socks\n"` and its body reads back as `"Pack socks\n"`;
 * the writer typed `Pack socks`. That newline is the frame's, not the words':
 * `build` and `set_body` write it back for a body whose last line has none
 * ("a body whose last line has no terminator gets one"), so a save handed the
 * stripped body changes **no byte of the value**. What it does change is the
 * editor: a control holding `"Pack socks\n"` while the writer's text is
 * `Pack socks` is handed a real value change by the echo of every save, and a
 * real change moves a caret to the end — down one line, on the engine the
 * owner writes on (2026-09-25). Exactly one comes off, so a deliberate blank
 * line at the body's end survives (`"Pack socks\n\n"` opens on
 * `"Pack socks\n"`), and a body with no terminator is untouched.
 *
 * A value with **no block** ends at its body (`body_end = value.len()`), so
 * there is no frame newline for `layout` to include — and no view of one
 * either: every note the box holds carries its own `id:` claim, so every note
 * a view can be is one with a block (`slepau/chunk`'s `claim_error`).
 */
export const fields_of = (view) => {
	const body = typeof view?.body === "string" ? view.body : ""
	return {
		title: String(view?.props?.title ?? ""),
		body: body.endsWith("\n") ? body.slice(0, -1) : body,
		parents: parents_of(view),
	}
}

/**
 * **A copy of the fields, for the one thing that must never move.** The
 * editor's title is `bind:value`, which Svelte compiles into an *in-place*
 * write (`fields.title = this.value`) — so the object the editor holds is the
 * live one, and "what the server last confirmed" has to be a value of its
 * own. A confirmation that aliased the fields would mutate with the next
 * keystroke, and `dirty()` — a value comparison — would read the typing and
 * the confirmation as the same fields and send nothing at all (2026-09-24:
 * an in-place binding landed over snapshots that assumed the whole object was
 * assigned, and no save reached the door).
 *
 * The three keys and their normalization mirror `fields_of`, with one
 * difference that is the whole point: `parents` is *copied*, never filtered
 * or sorted. A snapshot that dropped an entry the live fields hold would
 * leave `same_fields` false for good — an editor permanently dirty, saving
 * on every keystroke.
 */
export const snapshot_of = (fields) => ({
	title: String(fields?.title ?? ""),
	body: typeof fields?.body === "string" ? fields.body : "",
	parents: [...(Array.isArray(fields?.parents) ? fields.parents : [])],
})

/** Are these the same fields, in the same order? (Parents are text order.) */
export const same_fields = (a, b) =>
	!!a &&
	!!b &&
	a.title === b.title &&
	a.body === b.body &&
	a.parents.length === b.parents.length &&
	a.parents.every((v, i) => v === b.parents[i])

/**
 * The patch a save sends: **every field the editor holds**, plus the base
 * when it has one.
 *
 * All three and never a delta, and that is not laziness: a queued run of
 * saves coalesces on the resource alone (`client/src/journal.rs`,
 * `Log::push_at` — newest value wins), so a patch naming only what changed
 * would drop the field an earlier save named. The base is what makes the
 * write an *edit*: without one it is a create (`slepau/chunk`'s `Patch`),
 * which is exactly right for a note the box has not answered for yet.
 */
export const patch_of = (fields, base) => {
	const patch = {
		title: fields.title,
		body: fields.body,
		parents: [...fields.parents],
	}
	if (typeof base === "string" && base) patch.base = base
	return patch
}

/**
 * What a rejected field save means. `pages/autosave.js` states the rule for
 * the raw textarea; this is the same rule for the fields.
 *
 * - `"resend"` — the socket gave up waiting, not the server saying no. The
 *   fields stay in the editor and the save goes again when the socket can
 *   carry it (`is_transient`).
 * - `"reread"` — a refusal that names the base: a save with no base against
 *   a note that *is* here (`Patch::apply`). To a fresh editor that is its own
 *   create landing between the keystroke and the save; one re-read decides.
 *   Only the first refusal gets it — one race, not a session.
 * - `"refuse"` — the server's sentence stands. Say it; keep the fields.
 *
 * Pure, so `fields.test.js` pins it without a DOM.
 *
 * @param {string|null|undefined} reason what the rejection carried
 * @param {{retried?: boolean}} _ has this save already had its one re-read?
 * @returns {"resend"|"reread"|"refuse"}
 */
export const rejection_of = (reason, { retried = false } = {}) => {
	if (is_transient(reason)) return "resend"
	if (!retried && /base/i.test(String(reason ?? ""))) return "reread"
	return "refuse"
}

/**
 * The fields an editor opens on when the box has not answered for the note
 * yet: the create's draft, when it is *this* note's (`store.js`'s
 * `actions.chunks.new`). `undefined` for any other note — an id is a
 * proquint nobody else has.
 *
 * **Two absences are not a match.** `draft?.id === id` alone was true when
 * the editor had neither a draft nor an id (a fresh editor before the
 * route settles), and it walked straight into `draft.fields` —
 * `TypeError: can't access property "fields", draft is undefined`, thrown
 * out of the editor's own reactive seed (owner, 2026-09-23). A real draft
 * and a real id, or nothing.
 *
 * **The seed is a value of its own** (`snapshot_of`). `FieldEditor` aliases
 * it as the `fields` its title `bind:value` writes *in place*
 * (`fields.title = this.value`), so a seed that were the draft's own object
 * would let a keystroke into a freshly opened editor rewrite `draft$.fields`
 * while the draft stands — the same trap `snapshot_of` closed in the editor
 * (2026-09-24), one layer out. Nothing re-reads the draft today
 * (`store.js`'s `draft_answered` retires it on the first view); the copy is
 * what keeps that true.
 */
export const seed_of = (draft, id) =>
	draft && id != null && draft.id === id ? snapshot_of(draft.fields) : undefined

/** A parent chip's words: the id, and the title when some row has told us one */
export const chip_label = (id, titles) => ({ id, title: titles?.get(id) ?? undefined })

/**
 * What a row is called. The title is a **field** (`props.title`) and is never
 * derived here — a Notes row carries no props, so what stands in is the
 * opening of the body excerpt it does carry, one line of it, or the id; a
 * proquint is a name a person can read back.
 */
export const row_title = (row) => {
	const title = String(row?.props?.title ?? "").trim()
	if (title) return title
	const body = String(row?.body ?? row?.value ?? "").trim()
	const line = body.split("\n")[0].trim()
	return line ? line.slice(0, 60) : String(row?.id ?? "")
}

/** Does a row answer what was typed? Ids answer too — they're names here. */
const matches = (row, q) =>
	!q || row_title(row).toLowerCase().includes(q) || String(row.id).includes(q)

/**
 * **The parents the picker offers**, in the order the design names them
 * (`docs/notes.md`, "The touch editor"): the search's answer first while
 * something is typed (it is the one list that knows what was asked), then
 * `views/notes` — cached, so this works offline — then the graph's "around
 * me". Self and the parents already standing are never offered, ids are
 * offered once, and the list is bounded: a picker that can grow past a screen
 * is a list, and a list is what the picker exists to replace.
 */
export const candidates = ({
	notes = [],
	around = [],
	hits = [],
	query = "",
	exclude = [],
	self = undefined,
	cap = 8,
} = {}) => {
	const seen = new Set([self, ...exclude].filter(Boolean))
	const q = String(query ?? "").trim().toLowerCase()
	const out = []
	for (const row of [...(q ? hits : []), ...notes, ...around]) {
		const id = row?.id
		if (!id || seen.has(id) || !matches(row, q)) continue
		seen.add(id)
		out.push({ id, title: row_title(row) })
	}
	return out.slice(0, cap)
}

/**
 * Every note's children, from the graph of one note — `views/graph/<id>` is
 * `[the note, [child, [grandchildren…]]]` (`Graph.svelte`), and "around me"
 * is what hangs off this one.
 */
export const descendants_of = (view, cap = 24) => {
	const out = []
	const walk = (nodes) => {
		for (const entry of Array.isArray(nodes) ? nodes : []) {
			const [node, children] = Array.isArray(entry) ? entry : [entry, []]
			if (out.length >= cap) return
			if (node?.id) out.push(node)
			walk(children)
		}
	}
	walk(Array.isArray(view) ? view[1] : undefined)
	return out
}

/** Titles we already know, by id, from whatever rows have gone by */
export const titles_of = (rows) => {
	const map = new Map()
	for (const row of rows ?? []) if (row?.id) map.set(row.id, row_title(row))
	return map
}
