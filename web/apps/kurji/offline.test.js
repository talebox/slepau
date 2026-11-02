/**
 * **The library with no box** (docs/offline.md): kurji's two screens — the
 * shelf (`Views.svelte`) and the room (`Room.svelte`) — and the pull state
 * they both read (`store.js`).
 *
 * The library already had one honest failure state (`$pull$`: failed, with
 * the door's sentence and a retry). Offline is not that state: there is no
 * box to retry against, and its sentence is the core's wire wording, not the
 * room's. So the same branch says the one house sentence instead, and no
 * spinner stands under it. Read as text, like `store.test.js`, because the
 * store reaches Svelte and the shell's aliases at module scope.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const read = (name) => readFileSync(new URL(`./${name}`, import.meta.url), "utf8")

test("the pull's state learns which failures are 'there is no box'", () => {
	const src = read("store.js")
	assert.match(src, /import \{ fetchE, is_offline \} from "@utils\/network"/)
	// The marker rides the state beside the sentence, so the screens can tell
	// a failed pull from an absent box without re-parsing the wire.
	assert.match(src, /pull\$ = writable\(\{ state: "idle", err: "", offline: false \}\)/)
	assert.match(src, /pull_offline = absent/)
	assert.match(src, /const absent = is_offline\(err\)/)
	assert.match(src, /offline: pull_offline/)
})

for (const page of ["Views.svelte", "Room.svelte"]) {
	test(`${page}'s offline branch is one sentence, and no spinner`, () => {
		const src = read(page)
		assert.match(src, /import Offline from "@comps\/Offline\.svelte"/)
		assert.match(src, /\{#if \$pull\$\.offline\}\s*<Offline \/>/, "the shared line")
		// A retry only makes sense when a box is there to answer it.
		assert.match(
			src,
			/\{#if \$pull\$\.offline\}\s*<Offline \/>\s*\{:else\}\s*<span>\{\$pull\$\.err\}<\/span>\s*<button/,
		)
		assert.doesNotThrow(() =>
			compile(src, { generate: "dom", filename: `./${page}` }),
		)
	})
}

test("the shelf's spinner is not the page's last word offline", () => {
	const src = read("Views.svelte")
	// A pull that ended with nothing to show is not a wait any more.
	assert.match(src, /\{#if !shelf\}\s*\{#if !pull_failed\}<div class="hint"><Loading/)
})

test("a view read with no box is not the view's refusal", () => {
	const src = read("Room.svelte")
	assert.match(src, /else if \(is_offline\(e\)\) \{\s*load_offline = true;/)
	// …and it is the no-box clock's news too (`store.js`): a re-mount is not
	// a person opening the view, so it waits with the poll.
	assert.match(src, /load_offline = true;\s*\n\s*note_no_box\(\);/)
	assert.match(src, /\{:else if load_offline\}\s*<!--[\s\S]*?-->\s*<Offline \/>/)
})
