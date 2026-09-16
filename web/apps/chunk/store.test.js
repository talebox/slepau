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
import { existsSync } from "node:fs"
import { get } from "svelte/store"
import { fields_of, patch_of } from "./pages/fields.js"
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
	matchMedia: () => ({ matches: false }),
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
		// stripping can't erase — and nothing in this file announces anything,
		// so a quiet stand-in is enough.
		if (/notifications(\.ts)?$/.test(spec))
			return next("data:text/javascript,export default { add(){}, addError(){} }", ctx)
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
/** A save the socket hasn't carried yet: what `SocketDB.messages` holds offline */
const queued = JSON.stringify({
	title: "THINGS TO DO!",
	body: "- contact paper\n- milk\n",
	parents: ["losab_badub", "kajad_dokot"],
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
		for (const k in db.subs) clearTimeout(db.subs[k].retry_timer)
		for (const id in db.callbacks) clearTimeout(db.callbacks[id][2])
	})

test("a read answers the patch's fields, and the base stays the node's", () => {
	const read = view_with_patch(view(), queued_patch(waiting(), ID))
	assert.deepEqual(fields_of(read), {
		title: "THINGS TO DO!",
		body: "- contact paper\n- milk\n",
		parents: ["losab_badub", "kajad_dokot"],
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
		body: "- contact paper\n- milk\n",
		parents: ["losab_badub", "kajad_dokot"],
	})
	assert.equal(note().value_hash, NODE_HASH)
	assert.equal(JSON.stringify(patch_of(fields_of(note()), note().value_hash)), queued)
})
