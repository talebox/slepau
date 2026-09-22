/**
 * SHELL-10: the notification cards are announced.
 *
 * The card container is the only error channel for login and password change
 * (`Login.svelte`) and for uploads — and it was silent to assistive tech:
 * `{#each}` appends a card, and nothing told a screen reader it had arrived.
 * The whole fix the audit asked for is **one attribute**, `role="status"`: a
 * polite live region. The role implies `aria-live="polite"`, so there is
 * nothing to write twice, and `status` (not `alert`) is the right politeness —
 * a failed login has no second to spare, but it is not an interruption.
 *
 * A source guard, deliberately: web's `node --test` has no DOM lane
 * (`docs/app_testing.md` lane 3 is still a plan), so nothing here can watch the
 * accessibility tree. Checkable as text: that the attribute is on the div that
 * actually holds the cards, and not merely somewhere in the file.
 *
 * The same idiom guards the stack's other seam, the **card**: a notification
 * names its renderer (`{card: "upload"}`), and the view is resolved here at
 * render time against `./cards.js` — never carried on the notification. The
 * shared store that carried a component is what took lane 2 down (`beba0b6d`:
 * `stores/media.ts` → `comps/Upload.svelte`, an unknown extension to the
 * lane's loader; `docs/ui/audit_chunk.md` §6), and the rule that no store may
 * import a view is checked below, over every file in `stores/`.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readdirSync, readFileSync, statSync } from "node:fs"

const src = readFileSync(new URL("./Notifications.svelte", import.meta.url), "utf8")

test("the card container is a polite live region", () => {
	const container = src.match(/<div\b[^>]*class="container[^"]*"[^>]*>/)
	assert.ok(container, "the container div is still there")
	assert.match(container[0], /\brole="status"/, `a card is announced as it appears: ${container[0]}`)
	// …and it is *this* div that holds the cards: an attribute moved to a
	// wrapper, or to a div the cards never land in, announces nothing.
	const after = src.slice(src.indexOf(container[0]) + container[0].length)
	assert.match(after.trimStart(), /^\{#each/, "the cards are the container's children")
})

// ── the card seam: a name, resolved at the stack ────────────────────────

// The renderer is looked up, not carried: the stack owns its own card
// (`register_card("upload", Upload)` in the module script), an island owns
// its own, and a notification only ever holds the name.

test("the stack resolves a card through ./cards.js, and registers its own", () => {
	assert.match(src, /import \{ card_of \} from "\.\/cards\.js"/, "the name is resolved here")
	assert.match(src, /register_card\("upload", Upload\)/, "the common card is the stack's own")
	assert.match(
		src,
		/\{@const card = card_of\(n\.card\)\}/,
		"each notification's name is resolved in the each",
	)
	assert.match(src, /class:card=\{!!card\}/, "the card class follows the resolved view")
})

// The rule `beba0b6d` broke, read off the files: a shared store that imports a
// view is one no plain `node --test` lane can load (and what took lane 2 down).
//
// One file legitimately names a view: `islands.js` is the shell's loader, whose
// eager `Home.svelte` is the home island's own root, and only
// `apps/talebox/shell.js` imports it (its header says so) — never a store an
// island reads. Every *store* keeps its hands off views.
test("no store under stores/ imports a view — `.svelte`", () => {
	const stores_dir = new URL("../stores/", import.meta.url)
	const loader = "islands.js"
	const stores = readdirSync(stores_dir, { recursive: true })
		.filter((name) => statSync(new URL(name, stores_dir)).isFile())
		.filter((name) => name !== loader)
	assert.ok(stores.includes("media.ts"), "the walk found the store that broke")
	const offenders = stores.filter((name) =>
		/\bfrom\s+["'][^"']+\.svelte["']/.test(readFileSync(new URL(name, stores_dir), "utf8")),
	)
	assert.deepEqual(offenders, [], "a shared store names a view and node cannot load it")
})

// Where the two names come from: the shared drop says `"upload"` (the stack's
// card, above), and the ingest run says `"ingest"` — the island's own, which
// the island registers (`apps/kurji/Index.svelte`).
test("the stores and islands name their cards, and the island registers its own", () => {
	const media = readFileSync(new URL("../stores/media.ts", import.meta.url), "utf8")
	assert.match(media, /card: "upload"/, "the running drop names the stack's card")
	const index = readFileSync(new URL("../../apps/kurji/Index.svelte", import.meta.url), "utf8")
	assert.match(index, /register_card\("ingest", Ingest\)/, "the island registers its own view")
	assert.match(index, /card: "ingest"/, "and names it on the run's notification")
})
