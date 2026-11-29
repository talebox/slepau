/**
 * **The device's pose word and the row it keeps** (`pose.js`, `docs/vidni.md`
 * §1, §7.10), with no browser: a store in memory, and a box whose whole
 * conversation is the wire's three words (`./wire.js`).
 *
 * What this pins is the bug the owner met in a Firefox tab: *"making a browser
 * tab a screen doesn't stick? a reload briefly makes it a screen and then it
 * comes back as a hand"*. The box held a `pose/{device}` row from an earlier
 * session of that device, and every load obeyed it as if it were news. So:
 *
 *   - a kept `screen` boots as a screen **and stays one** when the box replays
 *     that device's own older row — a word from before the load is state, not
 *     news;
 *   - a browser's `turn` writes this device's own row (`pose/{device}`,
 *     authored by the device, the only author a pose may have) and keeps the
 *     word, so the next load replays what the person chose;
 *   - a word written **after** the load began — this device from another
 *     surface — is still applied the one way this device applies a word: keep
 *     it and load.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { boot, DEVICE_KEY, device$, KEY, pose$, turn, word$ } from "./pose.js"
import { watch } from "./screen.js"
import { back_with } from "./wire.js"

/** The device these cells are. */
const ME = "jokik-tajas"

/** A device's store, in memory: the shape `localStorage` shows. */
function store() {
	const kept = new Map()
	return {
		getItem: (k) => (kept.has(k) ? kept.get(k) : null),
		setItem: (k, v) => kept.set(k, String(v)),
		removeItem: (k) => kept.delete(k),
	}
}

/** Point `pose.js` at this store for one cell, and put the page's back after. */
function device_store(who) {
	const had = Object.getOwnPropertyDescriptor(globalThis, "localStorage")
	Object.defineProperty(globalThis, "localStorage", { configurable: true, get: () => who })
	return () => {
		if (had) Object.defineProperty(globalThis, "localStorage", had)
		else delete globalThis.localStorage
	}
}

/**
 * **A box with one row per resource** — the read answers what is stored (or
 * `undefined`, the socket's "not yet"), a write is kept and answered `null`, and
 * a bare ping is nothing. `deliver` is the box telling a held resource that it
 * moved; `sent` is every act the page wrote, in order.
 */
function wire() {
	const answers = new Map()
	const subs = new Map()
	const sent = []
	const box = {
		subscribeTo(resource) {
			const listeners = new Set()
			subs.set(resource, listeners)
			return {
				subscribe(fn) {
					listeners.add(fn)
					fn(answers.get(resource))
					return () => listeners.delete(fn)
				},
			}
		},
		send(message) {
			sent.push(message)
			return Promise.resolve(null)
		},
		maybe_request_update() {},
	}
	return {
		box,
		sent,
		/** The box's stored answer for a resource — what a later load replays. */
		answer(resource, value) {
			answers.set(resource, value)
		},
		/** A bare ping: the held resource moved, and this is its new value. */
		deliver(resource, value) {
			answers.set(resource, value)
			for (const fn of [...(subs.get(resource) ?? [])]) fn(value)
		},
	}
}

/** Let every promise the page already made settle — one macrotask. */
async function settle() {
	for (let i = 0; i < 25; i++) await Promise.resolve()
	await new Promise((r) => setTimeout(r, 0))
}

/** The page as a browser hand, with a fresh store and a box behind the wire. */
async function page({ word = "hand", box = wire() } = {}) {
	const said = store()
	said.setItem(DEVICE_KEY, ME)
	if (word) said.setItem(KEY, word)
	const restore = device_store(said)
	back_with(box.box)
	await boot()
	return { said, box, restore }
}

test("a kept screen survives the boot, and the box replaying this device's older word", async () => {
	// **the owner's tab**: the word says screen, and the box still holds the
	// `hand` this device wrote in an earlier session (the ghost every load obeyed)
	const box = wire()
	box.answer(`pose/${ME}`, JSON.stringify({ word: "hand", at: Date.now() - 60_000, by: ME }))
	const { said, restore } = await page({ word: "screen", box })
	try {
		assert.equal(get(pose$), "screen", "the load's word is the pose the page booted as")
		assert.equal(get(word$), "screen")
		assert.equal(get(device$), ME, "the device is the name its rows are addressed to")

		// the shell mounts and watches its own row, as `Shell.svelte`'s onMount does
		const release = watch()
		try {
			await settle()
			assert.equal(get(pose$), "screen", "a row from before this load is state, never news")
			assert.equal(get(word$), "screen", "and it does not move the word in force")
			assert.equal(said.getItem(KEY), "screen", "the kept word is the person's, not overwritten")
			assert.deepEqual(box.sent, [], "nothing was written: there was nothing to answer")
		} finally {
			release()
		}
	} finally {
		restore()
	}
})

test("a browser's turn writes this device's own pose row and keeps the word", async () => {
	const { said, box, restore } = await page({ word: "screen" })
	try {
		assert.equal(await turn("hand"), "hand")
		assert.equal(said.getItem(KEY), "hand", "the load's word is kept, as `held` reads it")
		assert.equal(get(word$), "hand", "the row draws `browser_pose($word$)`")
		assert.equal(get(pose$), "screen", "a page that is a screen has no settings row: the seam is the load")

		const [act] = box.sent
		assert.equal(act.resource, `pose/${ME}`, "the row is addressed to this device")
		const row = JSON.parse(act.value)
		assert.equal(row.word, "hand", "the word the person chose")
		assert.equal(row.by, ME, "this device is the row's only author (§1)")
		assert.equal(typeof row.at, "number", "and it carries this device's own clock")

		// the flip back is the same one press
		assert.equal(await turn("screen"), "screen")
		assert.equal(JSON.parse(box.sent[1].value).word, "screen")
		assert.equal(said.getItem(KEY), "screen")
	} finally {
		restore()
	}
})

test("a word written after the load began is this device from another surface, and is applied", async () => {
	const { said, box, restore } = await page({ word: "screen" })
	try {
		const release = watch()
		try {
			await settle()
			// **another tab of this same browser** says hand while this screen is
			// up: its row is newer than this load, so it is news (a millisecond after
			// the boot, so the cell cannot land in the boot's own millisecond)
			box.deliver(`pose/${ME}`, JSON.stringify({ word: "hand", at: Date.now() + 1, by: ME }))
			await settle()
			assert.equal(said.getItem(KEY), "hand", "the device kept the word it heard")
			assert.equal(get(word$), "hand")
			assert.equal(get(pose$), "screen", "the page still boots as it booted; the next load is the hand")
			const wrote = box.sent.filter((m) => m.resource === `pose/${ME}`)
			assert.equal(wrote.length, 1, "the turn wrote this device's own row back")
			assert.equal(JSON.parse(wrote[0].value).by, ME)
		} finally {
			release()
		}
	} finally {
		restore()
	}
})

test("a page with no box behind the wire still keeps the word", async () => {
	// a lone page (a screenshot, a test) has no socket to speak to; the tap must
	// not throw and the word must still be the load's answer
	const { said, restore } = await page({ word: "hand" })
	const warn = console.warn
	try {
		back_with(null)
		console.warn = () => {}
		assert.equal(await turn("screen"), "screen")
		assert.equal(said.getItem(KEY), "screen")
		assert.equal(get(word$), "screen")
	} finally {
		console.warn = warn
		restore()
	}
})

test("a browser asks no window to stay awake: the seam is the shell's", async () => {
	// A tab has no shell, and `in_app` is read once at the bundle's import — so a
	// bridge-shaped object that appears later is still not this page's window, and
	// the pose store must stay silent. (The app's half of this cell is
	// `pose_awake.test.js`, which installs its fake *before* the import, as
	// `sound.test.js` does.)
	const asked = []
	globalThis.__talebox__ = {
		version: 1,
		screen_awake: (awake) => {
			asked.push(awake)
			return Promise.resolve()
		},
	}
	try {
		const { restore } = await page({ word: "screen" })
		try {
			await turn("hand")
			assert.deepEqual(asked, [], "a browser's window is the browser's to dim")
		} finally {
			restore()
		}
	} finally {
		delete globalThis.__talebox__
	}
})
