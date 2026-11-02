/**
 * **What this device saved, before the box has answered for it** — the words
 * every view draws until the box says otherwise.
 *
 * An edit queues as a **patch** (`docs/offline.md`), and the *note's* read
 * already folds it: the app's core (`Shell::cached` → `with_queued_patch`) and
 * this page (`store.js`'s `view_with_patch`) both answer `chunks/<id>` with
 * the queued fields over the cached view. **The lists are the hole.** A card
 * is a row of `views/well/<id>` or `views/notes` — computed where the bytes
 * are, and repainted by the socket — so with no box there is nothing to
 * repaint it from, and it kept showing the pre-edit words after the person
 * had typed new ones (the owner, offline on the phone: *"it didn't even
 * update on the cards back in Well"*).
 *
 * So the editor remembers what it saved and has not seen the box answer for,
 * and `store.js` folds those fields over every list view it hands out. Same
 * rule as the note's own read, one level up: **what this device typed is what
 * this device shows**, until the box names a version that holds those words
 * (`settle`) — that is the box's answer, and from then on the row is the
 * box's again.
 *
 * Two facts this is careful about:
 *
 * - **The `value_hash` is never touched.** It names the version of record,
 *   which is what the next save is measured against (`pages/fields.js`'s
 *   `patch_of`); a row is only words, so only words move.
 * - **A read that answers with the version of record is not an answer.** The
 *   app's core folds the queued patch into its own `chunks/<id>` read, so a
 *   view arriving with our fields and *our base* is the fold, not the box —
 *   settling on it would drop the echo the cards are drawn from. Only a
 *   **different** `value_hash` carries our words into a version the box made.
 *
 * In memory, on purpose: this is this session's typing. What survives a
 * restart is the journal, and the core's own fold is what answers from it.
 */
import { writable } from "svelte/store"
import { fields_of, same_fields, snapshot_of } from "./pages/fields.js"

/** id → `{fields, base}`: the last save this device made and the version it was made on */
const owed = new Map()

/**
 * A counter, not the map: `svelte/store` needs a value that changes for a
 * subscriber to re-run, and every read of the map is a fresh walk
 * (`with_owed`) — handing out the map itself would let a reader mutate the
 * one copy.
 */
export const owed$ = writable(0)
const bump = () => owed$.update((n) => n + 1)

/**
 * **A save landed** (the door took it — in the app that is the journal, which
 * is why this works with no box). The fields are what the person typed, and
 * they are what every card shows until `settle`.
 *
 * `base` is the version the save was measured against, kept so `settle` can
 * tell the box's own answer from a read that folded the patch back.
 */
export const owe = (id, fields, base) => {
	if (!id) return
	owed.set(id, { fields: snapshot_of(fields), base })
	bump()
}

/**
 * **The box has answered for these words**: a view naming a version that
 * holds them. Nothing is owed any more, and the row is the box's again.
 */
export const settle = (id, view) => {
	const mine = owed.get(id)
	if (!mine || !view) return
	if (view.value_hash === mine.base) return
	if (!same_fields(mine.fields, fields_of(view))) return
	owed.delete(id)
	bump()
}

/** Forget one note's echo — the words are gone with the editor that made them */
export const forget = (id) => {
	if (owed.delete(id)) bump()
}

/** What this device owes for one note, if anything (`{fields, base}`) */
export const owed_of = (id) => owed.get(id)

/** A row of words, with this device's own fields laid over it */
const fold = (node) => {
	if (Array.isArray(node)) {
		let moved = false
		const out = node.map((v) => {
			const folded = fold(v)
			if (folded !== v) moved = true
			return folded
		})
		return moved ? out : node
	}
	if (!node || typeof node !== "object") return node
	const mine = node.id && typeof node.id === "string" ? owed.get(node.id) : undefined
	if (!mine) return node
	const props = { ...(node.props ?? {}) }
	props.title = mine.fields.title
	return { ...node, props, body: mine.fields.body }
}

/**
 * **Any view, with this device's own words on top.**
 *
 * A view is a tree of rows — a note's view, a list of them (`views/notes`), a
 * well's `[this note, its children]` with each child a `[view, children]`
 * pair — and every row that names an id this device owes is folded in place.
 * Everything else is untouched: the same rule as `view_with_patch`'s "a field
 * the patch doesn't name is the view's", and the reason a card's counts, its
 * unread mark and its owner stay the box's.
 *
 * A node that owes nothing comes back as the same object, so a pass over a
 * view nobody edited allocates nothing.
 */
export const with_owed = (view) => fold(view)
