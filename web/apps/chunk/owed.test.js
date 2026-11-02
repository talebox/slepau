/**
 * **The local echo every card is drawn from** (`owed.js`).
 *
 * The owner, offline on the phone: *"it didn't even update on the cards back
 * in Well"*. A note's own read already folds the queued patch over it (the
 * app's core, `store.js`'s `view_with_patch`) — the **lists** do not: a card
 * is a row of `views/well/<id>` or `views/notes`, the box's own words,
 * repainted by a socket that offline is dead air. So the editor records what
 * it saved (`owe`) and every view this page hands out is folded over those
 * fields (`with_owed`, applied in `store.js`'s `subscribeTo`), until the box
 * names a version that holds them (`settle`).
 *
 * Pure, so it needs no socket and no DOM: `owed.test.js` pins the fold, the
 * two ways the echo retires, and the one way it must not.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { forget, owe, owed_of, settle, with_owed } from "./owed.js"

const ID = "babab_dabab"
const OTHER = "kajad_dokot"
const BASE = "8811"

/** What the box's own row says, before any of this device's typing */
const row = () => ({
	id: ID,
	modified: 7,
	props: { title: "THINGS TO DO", ref: "things-to-do", unread: true },
	body: "- contact paper\n",
	value_hash: BASE,
	owner: "john",
})

/** The well's shape: `[this note, its children]`, each child a `[view, children]` pair */
const well = () => [
	row(),
	[[{ ...row(), id: OTHER, props: { title: "Groceries" }, body: "milk\n" }, []]],
]

/** What the editor holds — the frame's terminator off (`pages/fields.js`'s `fields_of`) */
const typed = () => ({ title: "THINGS TO DO!", body: "- contact paper\n- milk", parents: [], access: [] })

test("a card shows what this device typed, with no box anywhere", () => {
	owed_reset()
	const box = well()
	// Nothing typed: the view is handed over as it came
	assert.equal(with_owed(box), box, "a view nobody edited allocates nothing")

	owe(ID, typed(), BASE)
	const folded = with_owed(box)
	assert.equal(folded[0].props.title, "THINGS TO DO!", "the card's title is the typed one")
	assert.equal(folded[0].body, "- contact paper\n- milk", "and its words are the typed ones")
	// **Only words move.** The version of record is what the next save is
	// measured against, and a card's other facts are the box's
	assert.equal(folded[0].value_hash, BASE)
	assert.equal(folded[0].modified, 7)
	assert.equal(folded[0].props.unread, true)
	assert.equal(folded[0].props.ref, "things-to-do")
	assert.equal(folded[0].owner, "john")
	// The rows this device owes nothing for are the box's, untouched
	assert.equal(folded[1][0][0].props.title, "Groceries")
	owed_reset()
})

test("the box's own answer retires the echo", () => {
	owed_reset()
	owe(ID, typed(), BASE)
	// A version the box made, holding the words that were saved
	settle(ID, {
		...row(),
		props: { ...row().props, title: "THINGS TO DO!" },
		body: "- contact paper\n- milk\n",
		value_hash: "h2",
	})
	assert.equal(owed_of(ID), undefined, "the box has these words; nothing is owed")
	assert.equal(with_owed(well())[0].props.title, "THINGS TO DO")
	owed_reset()
})

test("a read that folded the patch back is not the box's answer", () => {
	owed_reset()
	owe(ID, typed(), BASE)
	// The app's core answers `chunks/<id>` with the queued patch folded over the
	// node's view — words that match, and **the version of record** under them.
	// That is the fold, not a version the box made: settling on it would drop
	// the echo the cards are drawn from, one read later.
	settle(ID, {
		...row(),
		props: { ...row().props, title: "THINGS TO DO!" },
		body: "- contact paper\n- milk\n",
		value_hash: BASE,
	})
	assert.ok(owed_of(ID), "the words are still only here, so the echo stands")
	assert.equal(with_owed(well())[0].props.title, "THINGS TO DO!")
	owed_reset()
})

test("a version without our words does not retire them", () => {
	owed_reset()
	owe(ID, typed(), BASE)
	// Somebody else's edit landed. Our patch is still queued, so the words are
	// still this device's promise — a card that showed the other writer's would
	// be a card that lost them.
	settle(ID, { ...row(), props: { ...row().props, title: "THINGS TO DO" }, value_hash: "h3" })
	assert.ok(owed_of(ID))
	owed_reset()
})

test("a row is folded wherever a view keeps it", () => {
	owed_reset()
	owe(ID, typed(), BASE)
	// A bare note view, and a list of rows (`views/notes`): the same rule, and
	// the reason `store.js` can fold one way for every view an island draws
	const note = with_owed(row())
	assert.equal(note.props.title, "THINGS TO DO!")
	assert.equal(note.body, "- contact paper\n- milk")
	const list = with_owed([row(), { ...row(), id: OTHER }])
	assert.equal(list[0].props.title, "THINGS TO DO!")
	assert.equal(list[1].props.title, "THINGS TO DO", "another row is the box's")
	owed_reset()
})

test("forgetting one note takes its echo with it", () => {
	owed_reset()
	owe(ID, typed(), BASE)
	assert.ok(owed_of(ID))
	forget(ID)
	assert.equal(owed_of(ID), undefined)
	assert.equal(with_owed(well())[0].props.title, "THINGS TO DO")
})

/** The echo is a module's own memory: no cell may inherit another's typing */
const owed_reset = () => {
	forget(ID)
	forget(OTHER)
}
