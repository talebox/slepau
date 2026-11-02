/**
 * The island lint, pinned: a file that crosses islands the wrong way is
 * reported with its line and the rule, and the real tree is clean. The
 * fixtures are sources in memory — a fixture *file* under apps/ would be a
 * violation the tree lint then has to be taught to skip.
 *
 * The tail pins the other half of the guard (`common/routing/Link.svelte`):
 * it refuses a cross-island `to` at dev time with the *same* sentence, and
 * it still compiles.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"
import {
	ISLANDS,
	RULE,
	island_of,
	lint_source,
	lint_tree,
	missing_exports,
	strip_comments,
	unresolved_imports,
} from "./lint_islands.js"

const only = (findings) => {
	assert.equal(findings.length, 1, JSON.stringify(findings, null, 1))
	return findings[0]
}

test("the registry parses into islands (or this lint watches nothing)", () => {
	assert.ok(ISLANDS.length >= 4, `found ${ISLANDS.length} islands`)
	const by = Object.fromEntries(ISLANDS.map((i) => [i.name, i.prefix]))
	assert.equal(by.talebox, "/app", "the home island is the shell root")
	assert.equal(by.chunk, "/app/chunk")
})

test("a path belongs to the island with the longest prefix, strictly", () => {
	assert.equal(island_of("/app/chunk/edit/x")?.name, "chunk")
	assert.equal(island_of("/app/chunk")?.name, "chunk")
	assert.equal(island_of("/app/chunky")?.name, "talebox", "/app/chunky is not chunk's")
	assert.equal(island_of("/app/calendar/?x=1#y")?.name, "talebox")
	assert.equal(island_of("/app")?.name, "talebox")
	assert.equal(island_of("/chunk/export"), null, "a real endpoint is no island")
	assert.equal(island_of("/login"), null)
})

test("a <Link to> into another island is reported with file:line and the rule", () => {
	const src = `<script>
	import { Link } from "routing";
</script>
<Link class="crumb" to="/app/chunk/edit/{id}">the note</Link>`
	const f = only(lint_source("web/apps/kurji/Albums.svelte", src))
	assert.match(f, /^web\/apps\/kurji\/Albums\.svelte:4: /)
	assert.match(f, /<Link to="\/app\/chunk\/edit\/\{id\}"> reaches chunk from kurji/)
	assert.ok(f.endsWith(RULE), f)
})

test("a multi-line <Link> reports the line its `to` is on", () => {
	const src = `<Link
	class="crumb"
	to={"/app/kurji/filing"}>Filing</Link>`
	const f = only(lint_source("web/apps/chunk/pages/Well.svelte", src))
	assert.match(f, /^web\/apps\/chunk\/pages\/Well\.svelte:3: /)
	assert.match(f, /reaches kurji from chunk/)
})

test("a navigate() into another island is reported", () => {
	const src = `<button on:click={() => navigate("/app/calendar/")}>Calendar</button>`
	const f = only(lint_source("web/apps/chunk/comps/Drawer.svelte", src))
	assert.match(f, /^web\/apps\/chunk\/comps\/Drawer\.svelte:1: navigate\("\/app\/calendar\/"\) reaches talebox from chunk — /)
	assert.ok(f.endsWith(RULE), f)
})

test("navigate(app_href(…)) and <Link to={app_href(…)}> are crossings too", () => {
	// app_href builds a real link for an <a href>; handing it to the island
	// router is the same blank page with the target hidden behind a call.
	const nav = only(
		lint_source("web/apps/talebox/Home.svelte", `const go = () => navigate(app_href("chunk", "/app/conflicts"));`)
	)
	assert.match(nav, /:1: navigate\(app_href\(…\)\) — /)
	const link = only(
		lint_source("web/apps/kurji/Inspector.svelte", `<Link to={app_href("chunk", "/app/edit/x")}>x</Link>`)
	)
	assert.match(link, /:1: <Link to=\{app_href\(…\)\}> — /)
	assert.ok(link.endsWith(RULE), link)
})

test("a literal cross-island href is told to go through app_href", () => {
	const src = `<a class="strip" href="/app/chunk/conflicts">conflicts</a>`
	const f = only(lint_source("web/apps/talebox/Home.svelte", src))
	assert.match(f, /^web\/apps\/talebox\/Home\.svelte:1: href="\/app\/chunk\/conflicts" reaches chunk from talebox — /)
	assert.match(f, /app_href\("chunk", "\/app\/conflicts"\)/, "the fix is spelled out")
	// …and into the home island, whose prefix is /app itself.
	const home = only(lint_source("web/apps/vreji/Watch.svelte", `<a href={"/app/safety"}>safety</a>`))
	assert.match(home, /app_href\("talebox", "\/app\/safety"\)/)
})

test("a template literal resolves by its literal head", () => {
	const src = "<Link to={`/app/chunk/edit/${id}`}>note</Link>"
	const f = only(lint_source("web/apps/kurji/Albums.svelte", src))
	assert.match(f, /reaches chunk from kurji/)
	assert.deepEqual(
		lint_source("web/apps/kurji/Albums.svelte", "<Link to={`${BASE}/well/${id}`}>x</Link>"),
		[],
		"a head that is not a path says nothing"
	)
})

test("a shared component may not link into any island by literal", () => {
	const f = only(lint_source("web/common/comps/Identity.svelte", `<a href="/app/auth/account">Settings</a>`))
	assert.match(f, /reaches auth from a shared component/)
	assert.match(f, /app_href\("auth", "\/app\/account"\)/)
	const door = only(lint_source("web/apps/samn/Index.svelte", `<Link to="/app/chunk/well">notes</Link>`))
	assert.match(door, /reaches chunk from samn, which is no island/)
})

test("a link into the island's own route space is not a crossing", () => {
	const src = `<script>
	import { Link, navigate } from "routing";
	const { at } = app_routes("chunk");
</script>
<button on:click={() => navigate(at("/trash"))}>Trash</button>
<Link to={at("/well/")}>Well</Link>
<Link to="../well">up</Link>
<Link to="cart">cart</Link>
<a href="/app/chunk/well">own, by literal</a>
<a href={app_href("kurji", "/app/filing")}>the blessed shape</a>
<a href="https://example.org/app/chunk">elsewhere</a>
<a href="/chunk/export">a real endpoint</a>
<Link to={"/app/chunk/graph"}>own</Link>`
	assert.deepEqual(lint_source("web/apps/chunk/pages/Well.svelte", src), [])
})

test("a dynamic to is left to the browser half", () => {
	const src = `<Link to={target}>x</Link>
<button on:click={() => navigate(id, { state: id })}>go</button>
<a {href}>y</a>`
	assert.deepEqual(lint_source("web/apps/chunk/pages/Graph.svelte", src), [])
})

test("a commented-out crossing is not a live one", () => {
	const src = `<!-- <button class="menu" on:click={() => navigate("/app/calendar/")}>
		Calendar</button> -->
<script>
	// navigate("/app/notes/");
	/* <Link to="/app/kurji/filing">filing</Link>
	   <a href="/app/auth/account">settings</a> */
	const live = 1;
</script>`
	assert.deepEqual(lint_source("web/apps/chunk/comps/Drawer.svelte", src), [])
	// …and the blanks keep the line count, so a finding after one lands right.
	assert.equal(strip_comments(src).split("\n").length, src.split("\n").length)
	const after = src + `\n<Link to="/app/kurji/filing">now live</Link>`
	assert.match(only(lint_source("web/apps/chunk/comps/Drawer.svelte", after)), /:9: /)
})

test("the real tree is clean", () => {
	const findings = lint_tree()
	assert.deepEqual(findings, [], findings.join("\n"))
})

// The other half of the guard: `<Link>` itself refuses a cross-island `to`
// at dev time, for the `to`s only a browser can resolve. Read as text — a
// .svelte can't be imported here — and compiled, so an edit that breaks it
// fails this file rather than the next `yarn watch`.
const link_svelte = readFileSync(new URL("./common/routing/Link.svelte", import.meta.url), "utf8")

test("Link.svelte refuses a cross-island to at dev time, with the same sentence", () => {
	assert.ok(link_svelte.includes(RULE), "Link.svelte carries lint_islands.js's RULE verbatim")
	assert.match(link_svelte, /process\.env\.NODE_ENV !== "development"/, "development only")
	assert.match(link_svelte, /console\.error\(/)
	assert.match(link_svelte, /from "@stores\/registry"/, "the islands come from the registry, never a list")
})

test("Link.svelte still compiles", () => {
	const { warnings } = compile(link_svelte, { generate: "dom", filename: "Link.svelte" })
	assert.deepEqual(
		warnings.map((w) => w.message),
		[],
		"a warning here is what a dev's watch would print"
	)
})

/**
 * **The bundler's graph, which no other gate sees.** `node --test` resolves
 * nothing, and Svelte compiles a bad *path* happily, so a module that moved
 * broke `parcel watch` while every cell stayed green — twice in one merge on
 * 2026-10-26 (`../kurji/stage.js` from `apps/tavla/lib/`, and
 * `../../../common/…` from `apps/tavla/MediaBand.svelte`). A path that does
 * not land on a file is a build that fails on the human's live lane.
 */
test("every relative import in the bundled trees lands on a file", () => {
	const bad = unresolved_imports()
	assert.deepEqual(bad, [], "a moved module must not break the bundler")
})

/**
 * **The names, not the paths.** `unresolved_imports` asks whether the target
 * exists at all; `missing_exports` asks whether the name asked for is still
 * one it exports. 2026-10-26: `zoom.js` deleted `ceiling`, every pixel flow
 * kept importing it, and nothing in `node --test` — which never resolves the
 * module graph — noticed. The fixtures are sources in memory, so a fixture
 * *file* under apps/ cannot become a violation the tree lint must then skip.
 */
test("a named import the target does not export is reported, and one it does is not", () => {
	const Target = `export const here = 1
	export function also() {}
	export { here as there }
	export default 0
`
	const files = (uses) => ({
		"web/apps/kurji/Target.js": Target,
		"web/apps/kurji/Uses.js": uses,
	})
	assert.deepEqual(
		missing_exports(files(`import { here, also as again, there, default as D } from "./Target.js"\n`)),
		[],
		"every name it asks for is exported (including a default, renamed)"
	)
	assert.match(
		only(missing_exports(files(`import { here, gone } from "./Target.js"\n`))),
		/^web\/apps\/kurji\/Uses\.js:1: "\.\/Target\.js" exports no "gone" /
	)
	// A blind spot is a skip, never a false error: `export * from` hides the
	// names from a text linter, and a component is a different shape
	assert.deepEqual(
		missing_exports({ "web/apps/kurji/S.js": `export * from "./Elsewhere.js"\n`, "web/apps/kurji/U.js": `import { x } from "./S.js"\n` }),
		[]
	)
	assert.deepEqual(missing_exports({ "web/apps/kurji/U.js": `import { x } from "./Thing.svelte"\n` }), [])
})

test("every named import in the bundled trees names something its target exports", () => {
	const bad = missing_exports()
	assert.deepEqual(bad, [], "a deleted export must not be a module that fails to link")
})
