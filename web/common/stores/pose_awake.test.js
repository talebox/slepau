/**
 * **The screen's window** (`pose.js::keep_awake`, `commands::screen_awake`):
 * when the pose settles as a screen the page asks the shell to hold the
 * display awake, and when it settles as a hand it asks for sleep again — a
 * phone that was a screen for a minute must not stay lit in a pocket.
 *
 * Its own file, beside the pose's own, because *which* boot a page takes is
 * decided once at import (`bridge.ts::in_app`), and this cell needs a shell
 * there. `pose.test.js` is the browser's story and must import with none; it
 * keeps the other half (a tab asks nobody). Same shape as `sound.test.js`,
 * which installs its fake shell before importing too.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

/** Every word the window was told, in order. */
const asked = []

/** What this boot answers — `commands::shell_state` / `device_word`. */
let said = { word: "auto", pose: "screen", touch: false }

globalThis.__talebox__ = {
	version: 1,
	app_info: () =>
		Promise.resolve({
			version: "0.0.0",
			target: "test",
			device: "jokik-tajas",
			...said,
		}),
	device_word: (word) => {
		said = { word, pose: word === "screen" ? "screen" : "hand", touch: false }
		return Promise.resolve({ device: "jokik-tajas", ...said })
	},
	screen_awake: (awake) => {
		asked.push(awake)
		return Promise.resolve()
	},
}

const { boot, pose$, turn } = await import("./pose.js")

test("a screen asks the window to stay lit, and a hand asks it to sleep", async () => {
	said = { word: "auto", pose: "screen", touch: false }
	assert.equal(await boot(), "screen")
	assert.deepEqual(asked, [true], "one ask, when the pose settled as a screen")
	assert.equal(get(pose$), "screen")

	await turn("hand")
	assert.deepEqual(
		asked,
		[true, false],
		"a hand clears the flag: a phone in a pocket must sleep"
	)

	await turn("screen")
	assert.deepEqual(asked, [true, false, true], "and a screen again lights it")
})

test("a boot that settles as a hand asks for sleep, not silence", async () => {
	// the page before this one may have been a screen: the flag is per-window and
	// must not outlive the pose, so a hand's first settle says so even when this
	// process never lit anything
	asked.length = 0
	said = { word: "auto", pose: "hand", touch: true }
	assert.equal(await boot(), "hand")
	assert.deepEqual(asked, [false])
})
