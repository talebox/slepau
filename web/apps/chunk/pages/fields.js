/**
 * The touch editor's logic, minus the pixels (`docs/notes.md`, "The touch
 * editor"): what an editor opens on, what a save sends, and which notes the
 * parent picker may offer.
 *
 * **Nothing here assembles a note.** A save is the fields the editor holds —
 * title, body, parents, access — plus the base they were read at, and the
 * server splices them into the note that is there. That is the whole reason
 * the editor can hide a block: `id:`, `conflict_of:`, the shares and every
 * prop nobody edited are the server's to keep, because the editor never had
 * them.
 */

import { is_transient } from "./autosave.js"

/** The parents a view carries, as a list of ids (`props.parents`) */
export const parents_of = (view) =>
	Array.isArray(view?.props?.parents)
		? view.props.parents.filter((v) => typeof v === "string" && v)
		: []

/**
 * The rights a note can be shared at, lowest first. A `share:` line can
 * grant any of them, and [`access_of`] picks the highest a user holds.
 */
export const LEVELS = ["Read", "Write", "Admin"]

/** Where a level sits in `LEVELS`, so two levels compare. `Owner` is above
 *  them all — never on a line, but the box's enum carries it. */
const rank = (access) => {
	const at = LEVELS.indexOf(access)
	return at === -1 ? (access === "Owner" ? LEVELS.length : -1) : at
}

/**
 * **The access a view carries, collapsed to one entry per user.** The box's
 * `props.access` is *expanded* — `extract_access` reads `w` as `w` and `r`,
 * and `a` as all three — because that is what the block's one line means as
 * rights. The editor wants one row per person, and sends exactly that
 * ([`patch_of`]); ordering here is by user so the chip row is stable.
 */
export const access_of = (view) => {
	const by_user = new Map()
	for (const entry of Array.isArray(view?.props?.access) ? view.props.access : []) {
		const user = entry?.user
		if (typeof user !== "string" || !user) continue
		const held = by_user.get(user)
		if (held === undefined || rank(entry.access) > rank(held))
			by_user.set(user, entry.access)
	}
	return [...by_user.entries()]
		.map(([user, access]) => ({ user, access }))
		.sort((a, b) => (a.user < b.user ? -1 : a.user > b.user ? 1 : 0))
}

/**
 * **The shares in the row's own order** — `public` last, whatever the box's
 * alphabetical `access_of` does with it (owner, 2026-10-06: *public if shared
 * with is always the rightmost*). It is the one share the row may not hide
 * ([`fit_run`]'s `pinned`), so it stands at the far end and the `+N` chip's
 * cut falls before it. Everything else keeps `access_of`'s order, which is by
 * user, so a chip does not move under a finger.
 */
export const shares_in_order = (access) => {
	const list = Array.isArray(access) ? access : []
	return [
		...list.filter((entry) => entry?.user !== "public"),
		...list.filter((entry) => entry?.user === "public"),
	]
}

/**
 * **How many of a collapsible run of chips fit on the row's one line** — the
 * fitting arithmetic behind the row's collapse (`FieldEditor.svelte`; owner,
 * 2026-10-06: *I think for the question we do option 3 collapse*). The row no
 * longer wraps to answer a narrow screen: what does not fit hides behind one
 * `+N` chip at the cut, and this is the pure rule that says where the cut
 * falls. No layout, no DOM — a cell pins it with fake widths.
 *
 *   widths    the collapsible chips' widths, in the row's order, outer last
 *   budget    the room the run may take, in the same units (px)
 *   gap       the row's gap between two chips
 *   stand_in  the `+N` chip's own width
 *   pinned    room already taken by chips that never hide — the `public`
 *             chip and the gap that sets it off
 *
 * Returns `{ visible, hidden }`: the leading chips that show and the tail that
 * hides. `hidden === 0` exactly when the whole run fits, and then no stand-in
 * is drawn. `pinned` is spent first, so a pinned chip is never hidden.
 *
 * **Nothing is drawn that the row cannot afford.** A chip the row cannot fit
 * is not a chip that overflows: the row is `flex-wrap`, so the chip it cannot
 * afford is the chip that starts a **second line** — the one thing this
 * collapse exists to prevent (owner, 2026-10-06: *wasn't the point of the wrap
 * and + to NOT make another row?*). So when the first chip does not fit beside
 * the stand-in that stands in its place, the stand-in stands **alone**
 * (`visible === 0`) and a tap brings the names back. The rule this replaces
 * showed that first name anyway, on the old reasoning that the row "overflows
 * by the stand-in" — but with `wrap` that overflow is another row, and when a
 * `pinned` chip waits at the far end it is *that* chip which is pushed off the
 * line, rightmost where the owner asked it to be.
 */
export const fit_run = ({ widths, budget, gap, stand_in = 0, pinned = 0 }) => {
	const list = Array.isArray(widths) ? widths : []
	const n = list.length
	if (n === 0) return { visible: 0, hidden: 0 }
	const room = budget - pinned
	const total = list.reduce((sum, w) => sum + w, 0) + gap * (n - 1)
	if (total <= room) return { visible: n, hidden: 0 }
	// The run must be cut: the stand-in stands where the cut falls, so its own
	// room and the gap that sets it off come off the budget before a name does.
	const fit = room - stand_in - gap
	let visible = 0
	let used = 0
	for (const w of list) {
		const next = used + (visible ? gap : 0) + w
		if (next > fit) break
		used = next
		visible += 1
	}
	return { visible, hidden: n - visible }
}

/** A level as the `share:` line writes it, and the share chip shows it */
export const level_short = (access) =>
	access === "Write" ? "w" : access === "Admin" || access === "Owner" ? "a" : "r"

/** The next level a tap cycles a share chip to: `r` → `w` → `a` → `r` */
export const next_level = (access) => LEVELS[(rank(access) + 1) % LEVELS.length] ?? "Read"

/**
 * **The level `me` holds on a note, read from the view — the box's own
 * fence, on this side of the wire.**
 *
 * `slepau/chunk/src/db/dbchunk.rs::try_clone_to` is the guard every write
 * passes: the owner may change anything; an `Admin` holder may change
 * anything too (but must stay one); a `Write` holder may change the note's
 * **writing** — its title and its body — and **not** the access or the
 * parents, which the box refuses by name (`"access doesn't match"`,
 * `"parents dont match"`); anyone else — a `Read` holder, `public`, or a
 * member the note never named — may change nothing.
 *
 * The level is read from the view's own facts, in one order: the `owner`
 * first, then the note's expanded `props.access` collapsed one per user
 * ([`access_of`]). **A view with no `access` key at all means nothing about
 * the reader**: the editor's view (`ViewType::Edit`) carries no `ChunkView`
 * `access` badge — that field is stamped on a Well/Notes row and left out of
 * the editor's — so the level comes from `owner` and the fields' own
 * `props.access`. A member who can open a note their name is not on (a
 * `public` note grants everyone `Read`) holds `undefined` here, and that is
 * exactly right: the box's `has_access(Write)` is false for them. Absence is
 * never read as ownership.
 */
export const level_of = (view, me) => {
	if (!me) return undefined
	if (view?.owner === me) return "Owner"
	const held = access_of(view).find((entry) => entry.user === me)
	return held?.access
}

/** May `me` change the note's writing — its title and body? */
export const can_write = (view, me) => rank(level_of(view, me)) >= rank("Write")

/**
 * **May `me` change where the note lives and who sees it — its parents and
 * its shares?** The box's fence names both together (`try_clone_to`), so the
 * editor gates both with this one rule: only an `Admin` holder or the owner.
 */
export const can_edit_structure = (view, me) =>
	rank(level_of(view, me)) >= rank("Admin")

/**
 * **Who may change this note, in the house's voice** — the one sentence a
 * reader who cannot write is owed, instead of discovering it by being
 * refused.
 *
 * **There is no second sentence for the chip row.** A `Write` holder may read
 * that row and not move it, and the row's own dimming is the whole of what
 * they are told (owner, 2026-10-06: *no row lines for write access, just the
 * dimmed*); a sentence beside it said nothing the shade did not.
 */
export const write_denied_sentence = (view) =>
	`Only ${view?.owner ?? "the owner"} can change this note.`

/**
 * The fields a view carries, as an editor holds them.
 *
 * **The body's frame newline comes off, exactly one of them, and
 * [`body_to_box`] hands it back.** A view's `body` is the value's body
 * *region*, and `notci/src/note.rs`'s `layout` ends that region at the blank
 * line that sets the block off — the last body line's own terminator
 * included. `config/note_vectors.json`'s `plain_note` is
 * `"# Trip\n\nPack socks\n"` and its body reads back as `"Pack socks\n"`;
 * the writer typed `Pack socks`. That newline is the frame's, not the words':
 * a control holding `"Pack socks\n"` while the writer's text is `Pack socks`
 * is handed a real value change by the echo of every save, and a real change
 * moves a caret to the end — down one line, on the engine the owner writes on
 * (2026-09-25). Taking it off is only safe because the write puts it back
 * ([`body_to_box`]): the read and the write are inverse, so a save of what
 * was read changes no byte and its echo lands as the same fields.
 *
 * Exactly one comes off, so a deliberate blank line at the body's end
 * survives: `"Pack socks\n\n"` opens on `"Pack socks\n"`, and the write hands
 * the box `"Pack socks\n\n"` — the writer's newline plus the frame's — so the
 * echo reads back `"Pack socks\n"` and never strips the writer's own (the
 * owner, 2026-10-06: *"inserting 2 consecutive newlines strips one of them
 * back and moves the cursor up"*). A body with no terminator is untouched,
 * and the box adds the frame's as it always did.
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
		access: access_of(view),
	}
}

/**
 * **The body as the box's door takes it: the frame newline [`fields_of`] read
 * off, handed back.**
 *
 * The box's `set_body`/`build` terminate the body's last line — "a body whose
 * last line has no terminator gets one" — so the region a view hands back
 * ends in the frame's newline, and `fields_of` takes exactly that one off. A
 * save must put one back where the bytes are, and this is how: the box adds
 * the terminator itself for a non-empty body that has none, so a body with no
 * final newline is handed over untouched, and a body that already ends in one
 * — the blank line the writer typed at the end — is handed one more. Without
 * that extra, the box's own framing would take the writer's newline for the
 * frame's, the echo would come back one newline short, and the control would
 * be assigned a shorter body with the caret a line up (the owner, 2026-10-06).
 * Read and write are then inverse: `fields_of` of the view the box makes of
 * what this hands it is the body that was handed here.
 */
export const body_to_box = (body) => {
	const text = typeof body === "string" ? body : ""
	return text.endsWith("\n") ? `${text}\n` : text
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
 * The four keys and their normalization mirror `fields_of`, with one
 * difference that is the whole point: `parents` and `access` are *copied*,
 * never filtered or sorted. A snapshot that dropped an entry the live fields
 * hold would leave `same_fields` false for good — an editor permanently
 * dirty, saving on every keystroke.
 */
export const snapshot_of = (fields) => ({
	title: String(fields?.title ?? ""),
	body: typeof fields?.body === "string" ? fields.body : "",
	parents: [...(Array.isArray(fields?.parents) ? fields.parents : [])],
	access: (Array.isArray(fields?.access) ? fields.access : []).map((entry) => ({
		user: entry?.user,
		access: entry?.access,
	})),
})

/** One access pair, as a key a `Set` can compare: order is not a change */
const access_key = (entry) => `${entry?.user}\u0000${entry?.access}`

/**
 * Access is a **set of pairs**: a re-order is not a change, a level is
 * (`docs/notes.md`, "The touch editor"). The box's prop arrives in a
 * `HashSet`'s own order, so a comparison that cared would call every reopen
 * dirty. The queued patch's fold reads the same rule (`store.js`'s
 * `view_with_patch`) — one comparator, not a second spelling that can drift.
 */
export const same_access = (a, b) => {
	const A = new Set((Array.isArray(a) ? a : []).map(access_key))
	const B = new Set((Array.isArray(b) ? b : []).map(access_key))
	return A.size === B.size && [...A].every((key) => B.has(key))
}

/** Are these the same fields, in the same order? (Parents are text order.) */
export const same_fields = (a, b) =>
	!!a &&
	!!b &&
	a.title === b.title &&
	a.body === b.body &&
	a.parents.length === b.parents.length &&
	a.parents.every((v, i) => v === b.parents[i]) &&
	same_access(a.access, b.access)

/**
 * The patch a save sends: **every field the editor holds**, plus the base
 * when it has one.
 *
 * All four and never a delta, and that is not laziness: a queued run of
 * saves coalesces on the resource alone (`client/src/journal.rs`,
 * `Log::push_at` — newest value wins), so a patch naming only what changed
 * would drop the field an earlier save named. The base is what makes the
 * write an *edit*: without one it is a create (`slepau/chunk`'s `Patch`),
 * which is exactly right for a note the box has not answered for yet.
 *
 * `access` names the **collapsed** set ([`access_of`]): one entry per user,
 * and the server writes exactly that. A save that changes nothing splices
 * the same `share:` line back (`dbchunk`'s `shares`), so naming it always
 * costs no bytes.
 *
 * The body goes through [`body_to_box`] — the frame newline [`fields_of`]
 * read off is handed back — so a writer's trailing blank line is not taken
 * for the frame's own terminator and stripped by the echo of their own save.
 */
export const patch_of = (fields, base) => {
	const patch = {
		title: fields.title,
		body: body_to_box(fields.body),
		parents: [...fields.parents],
		access: (Array.isArray(fields.access) ? fields.access : []).map((entry) => ({
			user: entry.user,
			access: entry.access,
		})),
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
 * **Is this save still only a promise here?**
 *
 * A save's reply names no version (only a view does), so after a save the
 * editor has to ask the box where the note is before its next patch — that is
 * `unconfirmed` in `FieldEditor.svelte`, and it is right *when the write left
 * the device*: the box may now hold a version this page doesn't know, and a
 * patch on the old base would be a conflict copy.
 *
 * **Offline it is not.** The write is sitting in this device's own queue
 * (`client/src/journal.rs` inside the app, `SocketDB.messages` in a browser),
 * the box has seen nothing, and the base still names the version of record —
 * which is exactly what `Log::push_at` keeps when the next patch coalesces
 * onto the queued one (oldest base, newest value). Asking a box that isn't
 * there for a version is how a save goes nowhere: the read has no answer, and
 * the words never leave the editor.
 *
 * Two lists, because there are two queues: the shell's journal (`pending`,
 * `@stores/bridge`'s `pending$`, which names the resources it holds) and a
 * real socket's own unsent queue (`messages`). `socket_down` is the browser's
 * edge — a carried socket reports open from birth, so there the journal's
 * state is the one that says whether a box is there.
 *
 * Pure, so `fields.test.js` pins the rule without a store.
 */
export const still_queued = ({ id, pending, messages, socket_down } = {}) => {
	if (!id) return false
	const patch = `chunks/${id}/patch`
	const here =
		(Array.isArray(pending?.resources) && pending.resources.includes(patch)) ||
		(Array.isArray(messages) && messages.some((m) => resource_of(m) === patch))
	const no_box = !!socket_down || (!!pending && pending.state === "offline")
	return here && no_box
}

/** The resource a queued message names, or nothing if it isn't a message */
const resource_of = (message) => {
	try {
		return JSON.parse(message?.text)?.resource
	} catch {
		return undefined
	}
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
 * derived here — a row that carries none (a value whose line 1 is no heading,
 * a row synthesized on this device) is called by the opening of the body
 * excerpt it does carry, one line of it, or the id; a proquint is a name a
 * person can read back.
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

/** The people one row already names: users in its `props.access`, and owner */
const row_people = (row) => {
	const out = []
	if (Array.isArray(row?.props?.access))
		for (const entry of row.props.access)
			if (typeof entry?.user === "string" && entry.user) out.push(entry.user)
	if (typeof row?.owner === "string" && row.owner) out.push(row.owner)
	return out
}

/** The one honest line `public` earns in the share picker: it is the name a
 *  public note answers to at `/page/<id>` (the rail's "Copy Static Page
 *  Link"), and nothing else. */
export const PUBLIC_HINT =
	"Anyone with the link"

/**
 * **The names the share picker offers** (`docs/notes.md`, "The touch
 * editor"): the household's roster — `members`, auth's own `GET /auth/fed`
 * people, handed in as data by `FieldEditor.svelte` when the picker opens —
 * **first**, so a member the notes have never named is still findable; then
 * every distinct user a note's `props.access` names and every owner; then
 * `public`; then what is typed. A name already standing as a chip is ruled
 * out by `exclude`. **No cap**: a household of twenty is offered whole — the
 * picker's menu scrolls (`FieldEditor.svelte`'s `.menu`), so nothing is
 * silently dropped. A name nobody has mentioned is still offerable: it is
 * free text, and the box decides whether it means anyone.
 */
export const share_names = ({
	view,
	notes = [],
	around = [],
	members = [],
	query = "",
	exclude = [],
} = {}) => {
	const seen = new Set(exclude.filter(Boolean))
	const found = []
	const add = (name) => {
		if (!name || name === "public" || seen.has(name)) return
		seen.add(name)
		found.push(name)
	}
	// The roster leads. A member may arrive as auth's own row (`{user, photo}`)
	// or as the name itself.
	for (const member of members) add(member?.user ?? member)
	for (const row of [view, ...notes, ...around])
		for (const name of row_people(row)) add(name)
	const q = String(query ?? "").trim()
	const lower = q.toLowerCase()
	const out = found.filter((name) => !lower || name.toLowerCase().includes(lower))
	if (!lower || "public".includes(lower)) out.push("public")
	// A name nobody has mentioned is a name: the typed text is offered as
	// itself when nothing already answers it
	if (q && out.length === 0 && lower !== "public") out.push(q)
	return out.map((name) => ({
		name,
		hint: name === "public" ? PUBLIC_HINT : undefined,
	}))
}
