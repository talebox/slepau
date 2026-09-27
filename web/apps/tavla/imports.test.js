/**
 * The bare-name lint, pinned (`imports.js` holds the rule and the two
 * incidents that earned it): the fixtures, and the split's own tree.
 */

import { test } from "node:test"
import assert from "node:assert/strict"

import { bare_names, exports_of, lint_imports, strip } from "./imports.js"

/** A hand-made exports map for the fixtures: `{"name": "module"}`. */
const exported = (pairs) => new Map(Object.entries(pairs))

test("a module's exports are its declarations and its re-export lists", () => {
	const image = strip(`export const a = 1
export async function b() {}
export class C {}
export { d, e as f } from "./x.js"
export default 0
`)
	assert.deepEqual(exports_of(image), ["a", "b", "C", "d", "f"], "the exported names, nothing else")
})

test("the current_id case: a store module reads an id it never imported", () => {
	const exports = exported({ transcript: "store/views.js", current_id: "store/views.js" })
	const effort = `import { derived } from "svelte/store"

import { transcript } from "./views.js"

export const thinking = derived([transcript, current_id], () => 0)
`
	assert.deepEqual(bare_names("store/effort.js", effort, exports), [
		"store/effort.js:5: current_id (store/views.js)",
	])
})

test("the selection.js case: the five names App calls, none of them imported", () => {
	const exports = exported({
		chosen: "lib/selection.js",
		key_of: "lib/selection.js",
		leave: "lib/selection.js",
		messages: "store.js",
		selection_acts: "lib/selection.js",
		toggle: "lib/selection.js",
	})
	const app = `<script>
	import { messages } from "./store.js"

	$: picked_msgs = selecting ? chosen($messages, selecting) : []
	$: bar_acts = selecting ? selection_acts(picked_msgs, { busy: false }) : []
	let editing_key = null
	function edit(msg) {
		editing_key = key_of(msg)
	}
	function pick(key) {
		selecting = toggle(selecting, key)
	}
	function out() {
		selecting = leave()
	}
</script>

<button on:click={out}>{bar_acts.length}</button>
`
	assert.deepEqual(bare_names("App.svelte", app, exports), [
		"App.svelte:4: chosen (lib/selection.js)",
		"App.svelte:5: selection_acts (lib/selection.js)",
		"App.svelte:8: key_of (lib/selection.js)",
		"App.svelte:11: toggle (lib/selection.js)",
		"App.svelte:14: leave (lib/selection.js)",
	])
	// …and the import is the whole fix.
	const line = `	import { chosen, key_of, leave, selection_acts, toggle } from "./lib/selection.js"\n`
	const fixed = app.replace(`	import { messages } from "./store.js"\n`, `	import { messages } from "./store.js"\n${line}`)
	assert.deepEqual(bare_names("App.svelte", fixed, exports), [])
})

test("a name in a doc comment, a string or a property key is not a use", () => {
	// The trap: the split's own comments name other modules' calls
	// (`lib/acts.js::acts_of(msg, …)`), and a comment-stripping-only pass
	// reports them. A key (`{ toggle: … }`) and a string are not reads either.
	const source = `/**
 * What one message can be asked for — \`lib/acts.js::acts_of(msg, { busy })\` —
 * and the rule behind \`key_of\`, named here in prose and nowhere else.
 */
import { get } from "svelte/store"

export function one(msg) {
	const { acts_of: local } = get(thing)
	return { key_of: 1, toggle: local, chosen: "selection_acts", leave: \`toggle(\${local})\` }
}
`
	const exports = exported({
		acts_of: "lib/acts.js",
		chosen: "lib/selection.js",
		key_of: "lib/selection.js",
		leave: "lib/selection.js",
		selection_acts: "lib/selection.js",
		toggle: "lib/selection.js",
	})
	assert.deepEqual(bare_names("lib/one.js", source, exports), [])
})

test("a module's own names are no findings: props, params, catch, destructuring", () => {
	const exports = exported({
		busy: "store.js",
		error: "store/errors.js",
		key_of: "lib/selection.js",
		toggle: "lib/selection.js",
	})
	const source = `<script>
	export let toggle = null
	export let picked = []

	$: picked_msgs = picked.map((m) => m)
	function pick({ msg, chosen: local }, ...rest) {
		try {
			return key_of(msg)
		} catch (error) {
			return error
		}
	}
	const busy = pick({ msg: 1, chosen: 2 })
</script>

{#each picked_msgs as toggle, key_of}<b>{toggle}{key_of}</b>{/each}
{$busy}
`
	assert.deepEqual(bare_names("Thing.svelte", source, exports), [])
})

test("a facade's re-export list is the file's own, and markup keeps its names out", () => {
	// `export { x } from "./y.js"` counts as this module's (the audit's own
	// reading of a facade), and a `.svelte` reads only its code: a tag, an
	// attribute name, a `class:` directive and a style rule are not names.
	const exports = exported({ chosen: "lib/selection.js", toggle: "lib/selection.js" })
	const facade = `export { chosen, toggle } from "./lib/selection.js"

export const both = (msgs, keys) => chosen(msgs, toggle(keys, keys[0]))
`
	assert.deepEqual(bare_names("store.js", facade, exports), [])
	const markup = `<script>
	import { chosen } from "./lib/selection.js"
</script>

<div class="chosen" class:toggle-clear={chosen} title="toggle">
	{#if chosen}chosen{/if}
</div>

<style>
	.chosen { position: absolute; transition: all 1s ease; }
</style>
`
	assert.deepEqual(bare_names("A.svelte", markup, exports), [])
})

test("the split's own modules import every first-party name they read", () => {
	const findings = lint_imports()
	assert.deepEqual(
		findings,
		[],
		`these names are exported by a first-party module and read here without an import:\n${findings.join("\n")}`,
	)
})
