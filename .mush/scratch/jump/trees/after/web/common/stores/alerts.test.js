/**
 * **The chat-alerts ask** (`alerts.js`, `@stores/alerts`), held without a browser: the switch
 * the person reads, the one time the browser is asked, and the device-local
 * wish that keeps the answer. The `Notification` API and the store are both
 * handed in, so every rule here is a plain function of a fake.
 *
 * What this pins is the ask's whole contract (`docs/tavla.md` §6): **asked
 * once** (a hand's tap, never on load, never twice), **remembered** (the wish
 * outlives the page), and **a denial is said** rather than pretended — the
 * switch reads the browser, and the browser is the truth.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	DENIED,
	DEFAULT,
	GRANTED,
	OFF,
	ON,
	UNSUPPORTED,
	allowed,
	held,
	speaks,
	shown,
	turn_off,
	turn_on,
} from "./alerts.js"

/** A device's store, in memory: two methods, the shape `localStorage` shows. */
function store() {
	const held = new Map()
	return {
		getItem: (k) => (held.has(k) ? held.get(k) : null),
		setItem: (k, v) => held.set(k, String(v)),
		removeItem: (k) => held.delete(k),
	}
}

/** A browser whose permission may be set, and which counts the sheets it was
 *  asked to show. `answer` is what the sheet would leave behind. */
function browser(permission = DEFAULT, answer = GRANTED) {
	return {
		permission,
		asked: 0,
		requestPermission() {
			this.asked += 1
			this.permission = answer
			return Promise.resolve(answer)
		},
	}
}

test("no Notification at all is no switch and no answer", () => {
	const said = store()
	assert.equal(allowed(undefined), null, "there is no browser permission to read")
	assert.equal(shown(undefined, said), UNSUPPORTED)
	assert.equal(speaks(undefined, said), false, "and no voice to speak with")
})

test("off until asked: the ask is one tap, and it is remembered", async () => {
	const Note = browser(DEFAULT)
	const said = store()
	assert.equal(shown(Note, said), OFF, "a browser that was never asked is off, not on")
	assert.equal(speaks(Note, said), false, "and the tab says nothing")
	assert.equal(await turn_on(Note, said), ON, "the tap asks, and the browser says yes")
	assert.equal(Note.asked, 1, "one sheet, from the hand")
	assert.equal(speaks(Note, said), true, "and now the tab may speak")
	// **Never twice**: the permission is granted, so turning it back on reads
	// the browser rather than asking again.
	assert.equal(turn_off(said), OFF)
	assert.equal(speaks(Note, said), false, "the wish went; the permission stayed")
	assert.equal(await turn_on(Note, said), ON)
	assert.equal(Note.asked, 1, "still one sheet")
})

test("a prompt dismissed is not asked twice", async () => {
	const Note = browser(DEFAULT, DEFAULT)
	const said = store()
	assert.equal(await turn_on(Note, said), OFF, "nothing granted, so nothing on")
	assert.equal(Note.asked, 1, "asked once")
	assert.equal(await turn_on(Note, said), OFF, "a second tap does not pester")
	assert.equal(Note.asked, 1)
	assert.equal(speaks(Note, said), false)
})

test("a denial is said, never pretended", async () => {
	const Note = browser(DENIED)
	const said = store()
	assert.equal(shown(Note, said), DENIED, "the switch reads the real answer")
	assert.equal(await turn_on(Note, said), DENIED, "and a tap cannot turn it on")
	assert.equal(Note.asked, 0, "a browser that already said no is not asked again")
	assert.equal(speaks(Note, said), false)
})

test("granted already: turning on is the wish alone, and asks nothing", async () => {
	const Note = browser(GRANTED)
	const said = store()
	assert.equal(shown(Note, said), OFF, "granted but never wanted: off")
	assert.equal(await turn_on(Note, said), ON)
	assert.equal(Note.asked, 0, "the browser needed no second answer")
	assert.equal(speaks(Note, said), true)
})

test("the wish is device-local: it survives a reload", async () => {
	const Note = browser(GRANTED)
	const said = store()
	await turn_on(Note, said)
	// A new page, the same device store: the wish is read, not re-asked.
	assert.deepEqual(held(said), { on: true, asked: false }, "granted alone never asked")
	assert.equal(shown(Note, said), ON, "and the switch comes back on")
})

test("a store that refuses even to be read does not throw out of the voice", () => {
	// `lib/tab.js::show` calls `speaks` from inside a derived store, so a page
	// where touching `localStorage` throws (a sandboxed frame) must degrade to
	// the honest empty, not break the app.
	const had = Object.getOwnPropertyDescriptor(globalThis, "localStorage")
	try {
		Object.defineProperty(globalThis, "localStorage", {
			configurable: true,
			get() {
				throw new Error("storage is off")
			},
		})
		assert.deepEqual(held(), { on: false, asked: false }, "the honest empty")
		assert.equal(shown(browser(GRANTED)), OFF, "granted but nothing remembered: off")
		assert.equal(speaks(browser(GRANTED)), false, "and it says nothing")
	} finally {
		if (had) Object.defineProperty(globalThis, "localStorage", had)
		else delete globalThis.localStorage
	}
})
