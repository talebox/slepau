import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"
import {
	in_app,
	is_pending,
	make_pending_store,
	make_resume_listener,
	make_wire_back_listener,
	on_resume,
	on_wire_back,
	normalize_pending,
	pending$,
	pending_default,
	make_socket,
	make_path_reader,
	read_path,
	make_media_listener,
	now_playing,
	now_playing_clear,
	on_media,
	fetch as bridge_fetch,
	family_info,
	families,
	switch_family,
} from "./bridge.ts"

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

test("without a bridge, the wire coming back is heard by nobody", () => {
	// A plain browser has no core and no wire of the core's to come back.
	// Every browser socket's own close → dial → `on_open` re-requests its
	// reads, so there is nothing for this edge to stand in for.
	let heard = 0
	const off = on_wire_back(() => heard++)
	assert.equal(typeof off, "function")
	off()
	assert.equal(heard, 0)
})

/**
 * **The edge that means a reconnect** (`bridge.ts::make_wire_back_listener`):
 * the core's wire leaves the phase where every read is answered from its
 * last-known view. The resume edge cannot say this — it fires before the dial
 * — so a carried socket that asked only then re-holds the view it had before
 * the freeze and never asks again (`common/stores/socket.ts`,
 * `wire_back.test.js` for the whole road).
 *
 * A bridge whose one-shot says `offline`, then the states a come-back passes
 * through: the queue draining afterwards is not a wire that came back, and
 * neither is a session that went signed out instead.
 */
test("a wire leaving `offline` is the reconnect; the queue and the session are not", async () => {
	let fire
	let released = false
	const bridge = {
		pending: async () => ({ count: 0, resources: [], state: "offline" }),
		on_pending: (f) => {
			fire = f
			return () => (released = true)
		},
	}
	let heard = 0
	const off = make_wire_back_listener(bridge)(() => heard++)
	// The one-shot hasn't landed: a transition needs both ends, so the first
	// event is a state to remember, not an edge to fire on.
	fire({ state: "ok" })
	assert.equal(heard, 0, "one state alone is not a transition")
	await sleep(0) // the one-shot: the wire is down
	fire({ state: "offline" })
	assert.equal(heard, 0, "still down")
	fire({ state: "ok" })
	assert.equal(heard, 1, "the wire is back: ask again")
	fire({ state: "ok" })
	fire({ state: "syncing" })
	fire({ state: "ok" })
	assert.equal(heard, 1, "the queue draining is not a reconnect")
	fire({ state: "offline" })
	fire({ state: "syncing" })
	assert.equal(heard, 2, "and a wire that came back with a queue is one")
	fire({ state: "offline" })
	fire({ state: "signed_out" })
	assert.equal(heard, 2, "nothing to ask a session that is signed out")
	off()
	assert.equal(released, true, "the listener must release the bridge")
	fire({ state: "ok" })
	assert.equal(heard, 2, "and hear nothing after it is released")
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

// ── the sound, on the phone's own surface ──────────────────────────────
// A browser's `navigator.mediaSession` *is* the media notification
// (`stores/sound.js` says all of it). Android's WebView has no such surface, so
// the same words go through the shell — and the card's keys come back. In a
// browser there is no shell at all: nothing may be called, ever.

test("without a shell, a sound is said to nobody", async () => {
	let heard = 0
	assert.equal(now_playing({ key: "abc", title: "note" }), undefined)
	assert.equal(now_playing_clear(), undefined)
	now_playing_clear()
	assert.equal(heard, 0)
	const off = on_media(() => heard++)
	assert.equal(typeof off, "function", "a listener with nobody behind it is still releasable")
	off()
	// …and the injectable seam agrees: a host with no media is silence
	assert.equal(make_media_listener({})(() => heard++)(), undefined)
	assert.equal(heard, 0)
})

test("with a shell, one sound reaches the card — with a picture only where the shell offers an origin", () => {
	const said = []
	const pressed = []
	globalThis.__talebox__ = {
		version: 1,
		// The shell's credential-free loopback origin for the family's media
		// (a node path needs the cookie; this needs nothing).
		media_origin: "http://127.0.0.1:41009/m/s3cret/",
		now_playing: (state) => said.push(state),
		now_playing_clear: () => said.push({ clear: true }),
		on_media: (cb) => {
			pressed.push(cb)
			return () => pressed.splice(pressed.indexOf(cb), 1)
		},
	}
	try {
		const state = { key: "abc", title: "note", artist: "anna", album: "room", playing: true, position: 3, duration: 12 }
		now_playing({ ...state, artwork: "/kurji/kurji/abc?type=image/webp&max=500_2" })
		assert.deepEqual(said.at(-1), {
			...state,
			artwork: "http://127.0.0.1:41009/m/s3cret/kurji/kurji/abc?type=image/webp&max=500_2",
		})
		// No picture: a card without a face, never a broken one
		now_playing({ ...state, artwork: "" })
		assert.equal(said.at(-1).artwork, "")
		// A URL the origin cannot carry is not a picture either
		now_playing({ ...state, artwork: "https://elsewhere.example/x.png" })
		assert.equal(said.at(-1).artwork, "")
		// …and with no origin up, a node path is nothing to fetch
		globalThis.__talebox__.media_origin = ""
		now_playing({ ...state, artwork: "/kurji/kurji/abc" })
		assert.equal(said.at(-1).artwork, "")

		now_playing_clear()
		assert.deepEqual(said.at(-1), { clear: true }, "the sound is over, so is its card")

		// The card's own transport keys, and releasing them
		let stopped = 0
		const off = on_media((cmd) => (stopped += cmd.action === "play" ? 1 : 0))
		assert.equal(pressed.length, 1, "the page is listening")
		pressed[0]({ action: "play" })
		assert.equal(stopped, 1)
		off()
		assert.equal(pressed.length, 0, "released means released")
	} finally {
		delete globalThis.__talebox__
	}
})

// ── the card's own arrows, and its capabilities ────────────────────────
// The notification has four arrow words (`previoustrack`/`nexttrack` and a
// headset's `seekbackward`/`seekforward`) and the bar has one pair
// (`docs/vidni.md` §7.3): whichever word arrives travels unchanged to the
// page's one table (`stores/sound.js::handlers`). A capability is the card's
// own answer to *does that press act* — optional on the wire, so a page older
// than the field and a shell newer than it still draw the same three buttons.
test("the card's arrows arrive as their own words, and a capability is optional", () => {
	const said = []
	const pressed = []
	globalThis.__talebox__ = {
		version: 1,
		now_playing: (state) => said.push(state),
		now_playing_clear: () => {},
		on_media: (cb) => {
			pressed.push(cb)
			return () => pressed.splice(pressed.indexOf(cb), 1)
		},
	}
	try {
		const heard = []
		const off = on_media((cmd) => heard.push(cmd))
		assert.equal(pressed.length, 1, "the page is listening")
		pressed[0]({ action: "previoustrack" })
		pressed[0]({ action: "nexttrack" })
		assert.deepEqual(
			heard,
			[{ action: "previoustrack" }, { action: "nexttrack" }],
			"the two new words travel whole — a previous item is not a ±10 s seek",
		)
		off()

		// **the old shape still goes through**: a card with no capability fields is
		// one sound, and the shell's defaults keep its arrows (an old page, a new
		// shell — `Playing`'s `#[serde(default)]`, `PlayingArgs`'s `= true`)
		const bare = {
			key: "abc",
			title: "note",
			artist: "",
			album: "",
			artwork: "",
			playing: true,
			position: 1,
			duration: 2,
		}
		now_playing(bare)
		assert.deepEqual(said.at(-1), bare, "nothing invented where the page said nothing")

		// …and the fold's answer rides beside it when the page has one
		now_playing({ ...bare, can_prev: false, can_next: true })
		assert.equal(said.at(-1).can_prev, false, "a still draws no ⏮")
		assert.equal(said.at(-1).can_next, true)
	} finally {
		delete globalThis.__talebox__
	}
})
