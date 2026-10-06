/**
 * **A queued patch is what the editor reopens on** (`docs/offline.md`): a
 * note's edit queues as a **patch** at `chunks/<id>/patch` while the editor
 * reads a **view** at `chunks/<id>`. Offline the view is answered from what
 * the page holds, so a read that answered with the view alone would open the
 * editor on pre-edit words — and a save from there coalesces onto the same
 * resource (newest wins) and silently replaces the queued edit. So a read of
 * a view folds the patch's fields over it, and **the base stays the node's**:
 * `value_hash` names the version of record, not a hash of the patched text.
 *
 * These pin the read: the patch's fields, the node's base, a re-save that is
 * byte for byte what is queued, and a note with nothing queued untouched.
 *
 * `store.js` is browser-shaped — Parcel's aliases, `window`, a socket — so
 * importing it here needs the two seams node doesn't have: the aliases,
 * pointed at the files Parcel points them at, and the globals a browser
 * supplies. Nothing in this file dials: the socket is a dead one.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { registerHooks } from "node:module"
import { existsSync, readFileSync } from "node:fs"
import { get } from "svelte/store"
import { fields_of, patch_of, seed_of } from "./pages/fields.js"
import { debounce_clear } from "../../common/utils/timeout.js"
import { status } from "../../common/stores/status.ts"
// The real table, by its own path: a bare `@stores/…` here would be resolved
// before the alias hook below is registered.
import { CHUNK } from "../../common/stores/resources/chunk.ts"

class DeadSocket {
	constructor(url) {
		this.url = url
		this.readyState = 0 // CONNECTING, and it stays there: nobody dials
		this.listeners = {}
	}
	addEventListener(type, fn) {
		;(this.listeners[type] ??= []).push(fn)
	}
	removeEventListener() {}
	send() {}
	close() {
		this.readyState = 3
	}
}

globalThis.WebSocket = DeadSocket
globalThis.window = {
	location: { protocol: "http:", host: "test" },
	// `is_touch$` listens for the query to change (a mouse plugged into a
	// tablet), so the double has to answer the way a `MediaQueryList` does.
	matchMedia: () => ({ matches: false, addEventListener() {} }),
	addEventListener() {},
}
globalThis.addEventListener = () => {}
globalThis.localStorage = { getItem: () => null, setItem() {}, removeItem() {} }

const root = new URL("../../", import.meta.url) // web/
const aliases = {
	"@stores/": "common/stores/",
	"@utils/": "common/utils/",
	"@comps/": "common/comps/",
	"@pages/": "common/pages/",
}
/** What Parcel resolves that node doesn't: aliases, and the extensions they drop */
const alias_of = (spec) => {
	if (spec.startsWith("/common/")) return new URL(spec.slice(1), root)
	for (const [alias, dir] of Object.entries(aliases)) {
		if (spec.startsWith(alias)) return new URL(dir + spec.slice(alias.length), root)
	}
	return undefined
}
const with_extension = (href) => {
	for (const ext of [".js", ".ts", "/index.js"]) {
		const file = new URL(href + ext)
		if (existsSync(file)) return file
	}
	return undefined
}
registerHooks({
	resolve(spec, ctx, next) {
		// `notifications.ts` imports a *type* by value, which node's type
		// stripping can't erase — a recording stand-in, so a test can read what
		// the app announced.
		if (/notifications(\.ts)?$/.test(spec))
			return next(
				"data:text/javascript,export const said = [];" +
					"export default { said, add(v) { said.push(['add', v]) }, addError(v) { said.push(['error', v]) } }",
				ctx,
			)
		const aliased = alias_of(spec)
		if (aliased) return next((with_extension(aliased.href) ?? aliased).href, ctx)
		// An extensionless relative import (Parcel's, and every module here
		// omits it). A dependency's own `require("./dec/decode")` is its own
		// business — CJS resolves that itself, and a `file:` URL handed back to
		// it is not a resolution at all.
		if (
			spec.startsWith(".") &&
			!/\.[a-z]+$/.test(spec) &&
			!ctx.parentURL.includes("/node_modules/")
		) {
			const file = with_extension(new URL(spec, ctx.parentURL).href)
			if (file) return next(file.href, ctx)
		}
		return next(spec, ctx)
	},
})

const { db, queued_patch, view_id, view_with_patch } = await import("./store.js")
const { actions, draft$, editing_id$, draft_answered } = await import("./store.js")
/** The recording notifications stand-in: `['error', {id, value}]` per call */
const { said } = await import("@stores/notifications")

const ID = "babab_dabab"
/** The version of record: the hash the box sent, which a patch is measured against */
const NODE_HASH = "8811"
const view = () => ({
	id: ID,
	modified: 7,
	props: { title: "THINGS TO DO", ref: "things-to-do", parents: ["losab_badub"] },
	body: "- contact paper\n",
	value_hash: NODE_HASH,
})
/**
 * A save the socket hasn't carried yet: what `SocketDB.messages` holds offline.
 * The body is the writer's own text — the field editor holds it with the
 * frame's terminator off (`pages/fields.js`'s `fields_of`), and the server
 * puts that terminator back where the bytes are.
 */
const queued = JSON.stringify({
	title: "THINGS TO DO!",
	body: "- contact paper\n- milk",
	parents: ["losab_badub", "kajad_dokot"],
	access: [],
	base: NODE_HASH,
})
const waiting = (id = ID) => [
	{ id: 1, text: JSON.stringify({ resource: CHUNK.patch(id), value: queued, id: 1 }) },
]
/** Nothing may outlive a test: a grace or reply timer would hold the file open */
const quiet = (t) =>
	t.after(() => {
		clearTimeout(db.timeout)
		clearTimeout(db.grace_timer)
		debounce_clear("status")
		for (const k in db.subs) clearTimeout(db.subs[k].retry_timer)
		for (const id in db.callbacks) clearTimeout(db.callbacks[id][2])
	})

test("a read answers the patch's fields, and the base stays the node's", () => {
	const read = view_with_patch(view(), queued_patch(waiting(), ID))
	assert.deepEqual(fields_of(read), {
		title: "THINGS TO DO!",
		body: "- contact paper\n- milk",
		parents: ["losab_badub", "kajad_dokot"],
		access: [],
	})
	// **Never a hash of the patched text**: the version of record is what the
	// next save is measured against, and the patch has not landed
	assert.equal(read.value_hash, NODE_HASH)
	// What the box said that a patch doesn't name is the box's still
	assert.equal(read.props.ref, "things-to-do")
	assert.equal(read.modified, 7)

	// …so a save made from what was read is exactly what is queued: nothing is
	// lost by the two coalescing onto one resource (`Log::push_at`)
	assert.equal(JSON.stringify(patch_of(fields_of(read), read.value_hash)), queued)
})

test("a note with no queued patch is untouched", () => {
	const box = view()
	assert.equal(view_with_patch(box, queued_patch([], ID)), box)
	// Someone else's patch is not this note's read
	assert.equal(view_with_patch(box, queued_patch(waiting("kajad_dokot"), ID)), box)
	// …and neither is a message that isn't a patch at all
	const noise = [
		{ id: 1, text: JSON.stringify({ resource: CHUNK.value(ID), value: "text", id: 1 }) },
	]
	assert.equal(queued_patch(noise, ID), undefined)
	assert.equal(view_with_patch(box, undefined), box)
})

test("a queued share change is what the editor reopens on", () => {
	const box = {
		...view(),
		props: {
			...view().props,
			access: [
				{ user: "nina", access: "Admin" },
				{ user: "nina", access: "Write" },
				{ user: "nina", access: "Read" },
			],
		},
	}
	const access = [
		{ user: "nina", access: "Read" },
		{ user: "poca", access: "Read" },
	]
	const search = JSON.stringify({
		resource: CHUNK.patch(ID),
		value: JSON.stringify({ access }),
		id: 1,
	})
	const read = view_with_patch(box, queued_patch([{ id: 1, text: search }], ID))
	assert.deepEqual(fields_of(read).access, access)
	// The version of record is still the node's, not a hash of the patched text
	assert.equal(read.value_hash, NODE_HASH)
})

test("only a view read folds: a value, a patch and a diff name themselves", () => {
	assert.equal(view_id(CHUNK.note(ID)), ID)
	for (const resource of [
		CHUNK.value(ID),
		CHUNK.patch(ID),
		CHUNK.value_diff(ID),
		CHUNK.view_notes,
		"chunks",
		"chunks/",
		"",
	])
		assert.equal(view_id(resource), undefined, resource)
})

test("the read path itself: re-opening the editor answers with the queued patch", (t) => {
	quiet(t)
	// The box's view arrived, and the page holds it
	db.subscribeTo(CHUNK.note(ID))
	db.on_message(
		JSON.stringify({ resource: CHUNK.note(ID), value: JSON.stringify(view()) }),
	)
	const note = () => get(db.subs[CHUNK.note(ID)])
	assert.deepEqual(fields_of(note()), fields_of(view()))

	// The member types, offline: the save waits in the socket's queue
	db.send({ resource: CHUNK.patch(ID), value: queued })
	assert.equal(queued_patch(db.messages, ID).title, "THINGS TO DO!")

	// The editor reopens the note — a read, and the queued patch is the answer
	db.subscribeTo(CHUNK.note(ID))
	assert.deepEqual(fields_of(note()), {
		title: "THINGS TO DO!",
		body: "- contact paper\n- milk",
		parents: ["losab_badub", "kajad_dokot"],
		access: [],
	})
	assert.equal(note().value_hash, NODE_HASH)
	assert.equal(JSON.stringify(patch_of(fields_of(note()), note().value_hash)), queued)
})

test("a create opens the editor before the box answers (audit C4)", (t) => {
	quiet(t)
	db.messages = []
	const before = said.length
	const p = actions.chunks.new({ title: "Airplane note" })
	p.catch(() => {})
	const draft = get(draft$)
	// **The editor is already here.** `Edit.svelte`'s gate is
	// `value || view || seed`, and this draft is the seed: `editing_id$` names
	// the note before the write has even been sent.
	assert.ok(draft?.id, "the create minted an id")
	assert.equal(get(editing_id$), draft.id)
	assert.deepEqual(seed_of(draft, get(editing_id$)), {
		title: "Airplane note",
		body: "",
		parents: [],
		access: [],
	})
	// …and the write waits in the socket's queue as a birth (no base) under
	// the same id the editor is on
	const queued = db.messages.at(-1)
	const m = JSON.parse(queued.text)
	assert.equal(m.resource, CHUNK.patch(draft.id))
	assert.deepEqual(JSON.parse(m.value), { title: "Airplane note", body: "", parents: [] })

	// The box answers: where the editor is does not move
	db.on_message(JSON.stringify({ id: queued.id, type: "Ok", resource: m.resource }))
	return p.then((id) => {
		assert.equal(id, draft.id)
		assert.equal(get(editing_id$), draft.id)
		assert.equal(said.length, before, "a create that landed announces nothing")
	})
})

test("a create the socket gave up on keeps the words and says so", async (t) => {
	quiet(t)
	db.messages = []
	const reply_timeout = db.reply_timeout_ms
	db.reply_timeout_ms = 5
	t.after(() => (db.reply_timeout_ms = reply_timeout))
	const p = actions.chunks.new({ title: "Airplane note" })
	const draft = get(draft$)
	const cards = said.length
	// The socket is up enough to try — and the box never answers
	db.socket.readyState = 1
	db.tick_messages()
	const rejection = await p.then(
		() => undefined,
		(reason) => reason,
	)
	assert.equal(rejection, "Request timed out")
	// The editor is still on the note and the fields are still in it: the field
	// editor's own save is the retry (a patch with no base is a birth)
	assert.equal(get(editing_id$), draft.id)
	assert.deepEqual(get(draft$), draft)
	assert.deepEqual(said.slice(cards), [
		["error", { id: "create", value: "Not saved — Request timed out" }],
	])
})

test("a refused create says which note was not made, and keeps the fields", async (t) => {
	quiet(t)
	db.messages = []
	// The status store holds rejected promises; keep them observed so node's
	// test runner doesn't read this refusal as an unhandled rejection
	const stop = status.subscribe((s) => Promise.resolve(s).catch(() => {}))
	t.after(stop)
	// Offline again (the test above left the socket up): the write waits in
	// the queue, and the box's refusal comes when it drains
	db.socket.readyState = 0
	const p = actions.chunks.new({ title: "Doomed" })
	const draft = get(draft$)
	const cards = said.length
	const queued = db.messages.at(-1)
	const m = JSON.parse(queued.text)
	db.on_message(
		JSON.stringify({
			id: queued.id,
			type: "Err",
			resource: m.resource,
			value: JSON.stringify("no access"),
		}),
	)
	const rejection = await p.then(
		() => undefined,
		(e) => e,
	)
	assert.equal(rejection, "no access")
	assert.equal(get(editing_id$), draft.id)
	assert.deepEqual(get(draft$), draft)
	assert.deepEqual(said.slice(cards), [
		["error", { id: "create", value: "Couldn't make the note — no access" }],
	])
})

test("a draft retires when the box answers with the note's view (audit CH-5)", (t) => {
	quiet(t)
	// **The answer.** The note's own view has landed (`FieldEditor`'s reactive
	// view), so the fields the create opened on are the note's now — and a
	// seed left standing is how a note that opened empty stayed empty for the
	// page's life. A *refused* create has no view to reach here; that draft
	// keeps its words (the two tests above).
	const fields = { title: "New Chunk", body: "", parents: [] }
	draft$.set({ id: "riguh_habuf", fields })
	draft_answered("riguh_habuf")
	assert.equal(get(draft$), undefined, "the answered draft is no draft")

	// Only its own: another note's answer is not this draft's.
	draft$.set({ id: "riguh_habuf", fields })
	draft_answered("losab_badub")
	assert.equal(get(draft$)?.id, "riguh_habuf", "another note's view retires nothing")

	// …and a view with no draft behind it (the ordinary note) is no error.
	draft$.set(undefined)
	draft_answered("riguh_habuf")
	assert.equal(get(draft$), undefined)
})

// ── the two device questions, kept apart and named for what they ask ─────────

const source = (rel) => readFileSync(new URL(rel, import.meta.url), "utf8")

/**
 * **A width and a pointer are two questions, and a view that asks one must ask
 * the right one** (owner, 2026-10-06: *I actually meant for this `$is_phone$`
 * in well to mean (is touch device, nothing related to viewport size)*).
 * `is_phone$` is the viewport — `Clock.svelte` asks it because its breakpoint
 * really is a width — and `is_touch$` is the pointer question, in tavla's own
 * words (`apps/tavla/lib/env.js::touch`). The bug this pins: the zone ink asked
 * the width, so a narrow desktop window drew the finger's ink while its own
 * stylesheet still revealed on hover *and* the editor stole focus on a tablet
 * (which is a phone to a finger and not to a viewport).
 */
test("the width and the pointer are asked separately", () => {
	const store = source("./store.js")
	assert.match(
		store,
		/is_phone\$[\s\S]*?matchMedia\("\(min-width:768px\)"\)/,
		"the width keeps its own store",
	)
	assert.match(
		store,
		/is_touch\$[\s\S]*?matchMedia\("\(hover: none\) and \(pointer: coarse\)"\)/,
		"the pointer asks tavla's question, in its words",
	)
	assert.match(
		store,
		/is_touch\$[\s\S]*?q\.addEventListener\("change"/,
		"a mouse plugged in is what flips it — a resize never would",
	)
	// A commented-out line asks nothing: the store's own words stand in this
	// file's comments (`Well.svelte` quotes the owner's sentence), so the
	// markup is read with its comments off.
	const bare = (s) => s.replace(/<!--[\s\S]*?-->/g, "")
	const well = bare(source("./pages/Well.svelte"))
	assert.ok(well.includes("$is_touch$"), "the zone ink asks the pointer")
	assert.ok(!well.includes("$is_phone$"), "…and never the width")
	const edit = bare(source("./pages/Edit.svelte"))
	assert.match(edit, /!get\(is_touch\$\)/, "so does the editor's focus")
	assert.ok(!/get\(is_phone\$\)/.test(edit), "…and the width is gone from it")
	assert.match(
		source("./pages/Clock.svelte"),
		/\$is_phone\$/,
		"the width question stays where it really is a width",
	)
})
