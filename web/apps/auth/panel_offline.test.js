/**
 * **Auth's panel with no box** (docs/offline.md): the front desk's siblings.
 *
 * Every one of these pages is a read over HTTP — `/auth/fed`, `/auth/invites`,
 * `/auth/settings`, `/auth/users` — so the app's socket-vs-HTTP split never
 * helped them: with no box they used to toast the core's fabricated
 * `503 Couldn't reach your family's boxes: …`, and People spun forever at the
 * foot of an empty roster. Each gets one branch, the same shared line
 * (`@comps/Offline.svelte`), and no spinner under it.
 *
 * Read as text and compiled, like `desk.test.js` — these pages reach Svelte,
 * `@stores` and the shell's aliases at module scope, so `node --test` can't
 * import them.
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const read = (name) => readFileSync(new URL(`./${name}`, import.meta.url), "utf8")

for (const page of ["Federation.svelte", "Invites.svelte", "Settings.svelte", "Users.svelte"]) {
	test(`${page} says "no box" once, and never a status code`, () => {
		const src = read(page)
		assert.match(src, /import Offline from "@comps\/Offline\.svelte"/, "the one shared line")
		assert.match(src, /import \{ is_offline \} from "@utils\/network"/, "the one marker")
		// The read's own catch tells the two failures apart: offline becomes
		// the line; everything else is still said as the door said it.
		assert.match(src, /if \(is_offline\(e\)\) offline = true;/, "classified, not toasted")
		// The branch itself is the component, in place of the page's first words.
		assert.match(src, /\{#if offline\}\s*<Offline \/>\s*\{\/if\}/)
		// Compiles clean — no undefined store, no dead `let`.
		const { warnings } = compile(src, { generate: "dom", filename: `./${page}` })
		assert.ok(
			!warnings.some((w) => w.code === "unused-export-let"),
			warnings.map((w) => `${w.code}: ${w.message}`).join("; "),
		)
	})
}

test("People's foot stops spinning when the box never answered", () => {
	const src = read("Users.svelte")
	// `done` is only ever set by a landed page; with none, the spinner used to
	// be the last word of the page. Offline is not a wait.
	assert.match(src, /\{#if !done && !offline\}/)
	assert.match(src, /\{#if offline\}\s*<Offline \/>\s*\{\/if\}/)
})

test("Settings' address row does not toast over the page's line", () => {
	const src = read("Address.svelte")
	assert.match(src, /if \(!is_offline\(e\)\) notifications\.addError/)
})
