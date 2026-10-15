/**
 * **One listing road.** A listing is a view's own answer
 * (`slepau/kurji/src/socket.rs`'s `views/{id}/paged`): the room's grid
 * renders the home view locally (`engine.js`), the pickers read a view's own
 * page — the home view's, or whichever of the person's own views their row is
 * on — and the chrome's media search (`store.js`) reads the room's loaded
 * view, else the home. The counter-only resource the socket used to answer is
 * gone, and no surface may ask it again.
 *
 * **Two pickers, one door, shared rules** (owner, 2026-10-09): chunk's
 * (`apps/chunk/comps/MediaPicker.svelte`) and tavla's
 * (`apps/tavla/MediaPicker.svelte`) both ask this door and both read the
 * listing rules from their shared home (`common/comps/picker.js`, pure), while
 * each keeps its own surface and its own store — tavla opens the door through
 * its own small socket (`apps/tavla/lib/library.js`), not through kurji's
 * store.
 *
 * A source scan, the shape `socket_use.test.js` and `bindings.test.js` set:
 * these files reach for Svelte, a socket and the DOM, so plain `node --test`
 * reads them instead of importing them.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync, readdirSync } from "node:fs"
import { fileURLToPath } from "node:url"

const web = new URL("../../", import.meta.url) // web/
/** This file, which names the dead resource on purpose. */
const SELF = new URL(import.meta.url)
/** The dead resource, spelled once so the scan can look for it. */
const KILLED = "views/all"

/** Every source file under `web/`, less the trees that aren't ours or are
 * generated (`node_modules`, the e2e/fixture `tests/`, vendored `deps/`,
 * the optics codegen). */
const sources = (dir = web) => {
	const out = []
	for (const e of readdirSync(dir, { withFileTypes: true })) {
		if (["node_modules", "tests", "deps", "assets", "gen"].includes(e.name)) continue
		const url = new URL(e.name + (e.isDirectory() ? "/" : ""), dir)
		if (e.isDirectory()) out.push(...sources(url))
		else if (/\.(js|mjs|ts|svelte)$/.test(e.name)) out.push(url)
	}
	return out
}

test("no surface dials the killed counter-only listing", () => {
	const guilty = sources()
		.filter((url) => url.href !== SELF.href)
		.filter((url) => readFileSync(url, "utf8").includes(KILLED))
		.map((url) => fileURLToPath(url))
	assert.deepEqual(guilty, [], `${KILLED} is a dead resource`)
})

test("the picker and the overlay read a view's own page", () => {
	const picker = readFileSync(new URL("apps/chunk/comps/MediaPicker.svelte", web), "utf8")
	// The home view's page, named by the views list's `root` row — and the
	// listing of views itself, which is what the picker browses
	assert.match(picker, /import \{ db, home_id\$, views\$ \}/)
	assert.match(picker, /views\/\$\{asked\}\/paged/)
	assert.match(picker, /request_on: "subscription"/)
	// A page that carries a search is *this* picker's only when it is the ask
	// the field made: the rule lives in the shared listing module
	// (`common/comps/picker.js::accepts`, pinned by `picker.test.js`) — the
	// component asks it, rather than cutting the answer inline.
	const rules = readFileSync(new URL("common/comps/picker.js", web), "utf8")
	assert.match(rules, /export const accepts = \(page, query\)/)
	assert.match(picker, /if \(!accepts\(page, query\)\) return;/)

	// **Tavla's own surface asks the same door with the same rules** — and
	// opens it through its own socket (`lib/library.js`), never kurji's store
	// (the owner's ruling on the split).
	const tavla = readFileSync(new URL("apps/tavla/MediaPicker.svelte", web), "utf8")
	assert.match(tavla, /from "@comps\/picker.js"/, "tavla reads the shared rules")
	assert.match(tavla, /views\/\$\{asked\}\/paged/, "tavla asks the same listing door")
	assert.match(tavla, /from "\.\/lib\/library.js"/, "…through its own small client")
	assert.ok(!/kurji\/store/.test(tavla), "never kurji's store")

	const store = readFileSync(new URL("apps/kurji/store.js", web), "utf8")
	assert.match(store, /resource: `views\/\$\{view\}\/paged`/)
	// …and the home view's id is the listing's own row, not a name
	assert.match(store, /import \{ empty_membership, home_of, refusal_line \} from "\.\/views"/)
	assert.match(store, /home_of\(list\)\?\.id/)
})
