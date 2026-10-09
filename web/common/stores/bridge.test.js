import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"
import {
	in_app,
	is_pending,
	make_pending_store,
	make_resume_listener,
	on_resume,
	normalize_pending,
	pending$,
	pending_default,
	make_socket,
	make_path_reader,
	read_path,
	fetch as bridge_fetch,
	family_info,
	families,
	switch_family,
	hand_marks,
	make_marks_sender,
} from "./bridge.ts"
import { mark_of, tint_of } from "../utils/identity.js"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

test("without a bridge nothing is in-app, nothing is pending", () => {
	assert.equal(in_app, false)
	assert.equal(make_socket, undefined)
	assert.equal(bridge_fetch, undefined)

	let latest
	const unsub = pending$.subscribe((v) => (latest = v))
	unsub()
	assert.deepEqual(latest, { count: 0, resources: [], state: "ok" })
	assert.deepEqual(get(pending$), pending_default())
})

test("a browser holds no family, and no switch to make", async () => {
	// The account page's family section hangs off the list being non-empty;
	// in a browser it must stay away, and `origin.js` must fall back to the
	// page's own origin rather than a box it could never reach.
	assert.equal(await family_info(), undefined)
	assert.deepEqual(await families(), [])
	assert.equal(await switch_family("aa"), undefined)
})

test("a bridge's one-shot state, then its updates, reach the store", async () => {
	let cb
	let unsubscribed = false
	const bridge = {
		version: 1,
		pending: async () => ({ count: 1, resources: ["chunks/a/value"], state: "syncing" }),
		on_pending: (f) => {
			cb = f
			return () => (unsubscribed = true)
		},
	}
	const store = make_pending_store(bridge)

	let latest
	const unsub = store.subscribe((v) => (latest = v))
	await sleep(0)
	assert.deepEqual(latest, {
		count: 1,
		resources: ["chunks/a/value"],
		state: "syncing",
	})

	cb({ count: 0, resources: [], state: "ok", synced_at: 42 })
	assert.deepEqual(latest, {
		count: 0,
		resources: [],
		state: "ok",
		synced_at: 42,
	})

	unsub()
	assert.equal(unsubscribed, true, "the store must release the bridge")
})

test("a bridge that throws or answers garbage leaves the default", async () => {
	const store = make_pending_store({
		pending: () => Promise.reject("nope"),
		on_pending: () => () => {},
	})
	let latest
	const unsub = store.subscribe((v) => (latest = v))
	await sleep(0)
	assert.deepEqual(latest, pending_default())
	unsub()
})

test("without a bridge, coming back is heard by nobody", () => {
	// A plain browser has no shell to freeze and resume it; the caller still
	// gets something to release, so a wiring site never has to branch
	let heard = 0
	const off = on_resume(() => heard++)
	assert.equal(typeof off, "function")
	off()
	assert.equal(heard, 0)
})

test("a bridge's resume edge reaches whoever asked, and releasing releases the bridge's own", () => {
	let fire
	let released = false
	const listener = make_resume_listener({
		on_resume: (f) => {
			fire = f
			return () => (released = true)
		},
	})
	let heard = 0
	const off = listener(() => heard++)
	fire()
	assert.equal(heard, 1)
	off()
	assert.equal(released, true)
})

test("normalize_pending keeps only what it recognizes", () => {
	assert.deepEqual(normalize_pending(undefined), pending_default())
	assert.deepEqual(normalize_pending({ state: "wat", resources: "no" }), {
		count: 0,
		resources: [],
		state: "ok",
	})
	// count falls back to the resource list, negatives never survive
	assert.deepEqual(normalize_pending({ resources: ["a", 2, "b"] }), {
		count: 2,
		resources: ["a", "b"],
		state: "ok",
	})
	assert.equal(normalize_pending({ count: -3 }).count, 0)
	assert.equal(normalize_pending({ count: 2.7 }).count, 2)
	assert.equal(normalize_pending({ synced_at: "soon" }).synced_at, undefined)
	assert.equal(normalize_pending({ synced_at: 10 }).synced_at, 10)
})

	test("is_pending matches a resource and anything under it", () => {
	const state = normalize_pending({
		resources: ["chunks/babab_dabab/value", "chunks/kabab_dabab"],
	})
	assert.equal(is_pending(state, "chunks/babab_dabab"), true, "parent of a pending write")
	assert.equal(is_pending(state, "chunks/babab_dabab/value"), true, "exact match")
	assert.equal(is_pending(state, "chunks/kabab_dabab"), true)
	assert.equal(is_pending(state, "chunks/babab"), false, "not a path boundary")
	assert.equal(is_pending(state, ""), false)
	assert.equal(is_pending(undefined, "chunks/babab_dabab"), false)
})

test("a browser is offered no read-a-path door — that power is the shell's", async () => {
	// A page that could read a path on this machine would be a hole, not a
	// feature: `read_path` is `undefined` here so a caller can tell, and never
	// a stub that resolves nothing.
	assert.equal(read_path, undefined)
	// The injectable seam refuses too, in a sentence, so a wiring site that
	// skipped the check still gets told
	await assert.rejects(make_path_reader()("/tmp/a.txt"), (e) => e instanceof Error)
})

test("a path a shell read arrives as the real File the upload door takes", async () => {
	// Bytes, not characters: the base64 is decoded here, once
	const bytes = new TextEncoder().encode("héllo → there")
	let asked
	const fake = {
		read_path: (path) => {
			asked = path
			return Promise.resolve({
				name: "note.txt",
				type: "text/plain",
				size: bytes.length,
				bytes: Buffer.from(bytes).toString("base64"),
			})
		},
	}
	const file = await make_path_reader(fake)("/tmp/note.txt")
	assert.equal(asked, "/tmp/note.txt")
	assert.equal(file.name, "note.txt")
	assert.equal(file.type, "text/plain")
	assert.equal(file.size, bytes.length)
	assert.equal(await file.text(), "héllo → there")
})

test("a shell's refusal is its own sentence, and nothing resolves behind it", async () => {
	const reason = "'/tmp/nope.png' is a folder — paste the files inside it"
	let landed
	await assert.rejects(
		make_path_reader({ read_path: () => Promise.reject(reason) })("/tmp/nope.png").then(
			(f) => (landed = f)
		),
		(e) => e === reason
	)
	assert.equal(landed, undefined, "a refusal must not also produce a File")
})

test("a payload that isn't the promised shape is refused, never built into a File", async () => {
	const garbage = [
		{ name: "a.txt", type: "text/plain", size: 4 }, // no bytes at all
		{ name: 7, bytes: "aGk=" }, // a name that isn't one
		{ name: "", bytes: "aGk=" },
		{ name: "a.txt", bytes: "not base64!!" },
		null,
	]
	for (const bad of garbage) {
		await assert.rejects(
			make_path_reader({ read_path: () => Promise.resolve(bad) })("/tmp/a.txt"),
			(e) =>
				e instanceof Error &&
				/a path read/.test(e.message) &&
				e.message.includes(JSON.stringify(bad ?? null).slice(0, 40)),
			`${JSON.stringify(bad)} must not become a File`
		)
	}
})

// ── the marks handoff ─────────────────────────────────────────────────
/**
 * The shell bakes a face for a notification before any page is up, so it is
 * handed a person's mark and a concrete sRGB tint (`hand_marks`). The hue→sRGB
 * fold is `identity`'s, and with no `document` it answers `null` — so a stub
 * engine stands in here, and these cells are about the *handoff*: what goes
 * over, keyed by whom, and how often. It is a stub, not a DOM dependency.
 */
globalThis.CSS = { supports: () => true }
globalThis.document = {
	createElement: () => ({ style: {}, remove() {} }),
	body: { appendChild: () => {} },
}
globalThis.getComputedStyle = () => ({ color: "rgb(74, 192, 108)" })

test("hand_marks asks mark_of and tint_of about the roster's own name strings", async () => {
	// The whole handoff in one cell: the map's key is the person's `user`
	// string, and the mark and tint are that *exact* string's.
	const calls = []
	const send = make_marks_sender({
		version: 1,
		marks: async (entries) => calls.push(entries),
	})
	await send(["milo"])
	assert.deepEqual(calls, [
		{ milo: { mark: mark_of("milo"), tint: tint_of("milo") } },
	])
	assert.equal(calls[0].milo.tint, "#4ac06c", "the probe engine's own answer")
})

test("the exported hand_marks reaches a bridge set before its module loads", async () => {
	// `bridge.ts` binds `globalThis.__talebox__` at load (the house's pattern,
	// as `network.test.js` relies on), so the fake goes in before the import.
	const calls = []
	globalThis.__talebox__ = {
		version: 1,
		marks: async (entries) => calls.push(entries),
	}
	try {
		const fresh = await import("./bridge.ts?hand_marks")
		assert.equal(fresh.in_app, true)
		await fresh.hand_marks(["milo"])
		assert.deepEqual(calls, [
			{ milo: { mark: mark_of("milo"), tint: tint_of("milo") } },
		])
	} finally {
		delete globalThis.__talebox__
	}
})

test("hand_marks sends only when the map changed, never per render", async () => {
	// The roster is re-read on every sidebar refresh; the shell's disk cache
	// does not want the same bytes written per render.
	const calls = []
	const send = make_marks_sender({
		version: 1,
		marks: async (entries) => calls.push(entries),
	})
	await send(["milo", "sara"])
	await send(["milo", "sara"])
	assert.equal(calls.length, 1, "an unchanged map is not re-sent")
	await send(["milo", "sara", "bob"])
	assert.equal(calls.length, 2, "a name added is a changed map")
	assert.ok("bob" in calls[1], "the added name went out")
	assert.ok(!("bob" in calls[0]))
})

test("hand_marks stays quiet where no shell hosts the page", async () => {
	// The file's own top import ran with no `__talebox__`, so this is the
	// browser's `hand_marks`: it must answer at once and send to nobody.
	assert.equal(in_app, false)
	await hand_marks(["milo"])
	await hand_marks([])
})

test("a bridge that refuses the marks is swallowed, never the caller's problem", async () => {
	// A failing invoke must not reject the roster's read; a synchronous throw
	// is the same nothing.
	await make_marks_sender({
		version: 1,
		marks: () => Promise.reject(new Error("no room on disk")),
	})(["milo"])
	await make_marks_sender({
		version: 1,
		marks: () => {
			throw new Error("boom")
		},
	})(["milo"])
})

test("a name whose hue can't be resolved is skipped, not guessed", async () => {
	// With no `document` there is no engine to fold the hue, so nothing is
	// resolvable — and nothing is sent rather than a made-up colour.
	const calls = []
	const send = make_marks_sender({
		version: 1,
		marks: async (entries) => calls.push(entries),
	})
	const held = globalThis.document
	delete globalThis.document
	try {
		await send(["nobody_stinted_yet"])
	} finally {
		globalThis.document = held
	}
	assert.deepEqual(calls, [])
})
