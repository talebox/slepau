/**
 * Marking the notes read, held without a browser (`read.js`): the in-front
 * question (`docs/notes.md`, "What is new for me" — the app's own
 * visible-and-focused notion), **what a drawn list marks** (`read_place`: the
 * newest note drawn, never the box's newest), and the debounced single place
 * the scene writes. The clock is hand-wound, so a test says exactly what
 * happened when.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readdirSync, readFileSync } from "node:fs"
import { fileURLToPath, pathToFileURL } from "node:url"

import { create_marks, in_front, MARK_DELAY, read_place } from "./read.js"

/** Let the write promise (and its failure path) settle. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0))

/** A hand-wound clock: `set` collects the callback, `wind()` runs whatever is
 *  waiting, `waiting()` says how many timers there are. */
function clock() {
	let next = 0
	const timers = new Map()
	return {
		set: (fn) => {
			timers.set(++next, fn)
			return next
		},
		clear: (id) => timers.delete(id),
		wind: () => {
			const all = [...timers]
			timers.clear()
			for (const [, fn] of all) fn()
		},
		waiting: () => timers.size,
	}
}

/** A fake `/chunk/mark`: what was written, and whether it lands. */
function box({ fails = false } = {}) {
	const written = []
	return {
		written,
		post: (place) => {
			if (fails) return Promise.reject("offline")
			written.push(place)
			return Promise.resolve()
		},
	}
}

/** One note as `views/notes` draws it. */
const note = (id, modified) => ({ id, modified })

// ── In front is visible and focused ────────────────────────────────────
test("in front is the app's own notion: the window is visible and focused", () => {
	const page = (hidden, focus) => ({ hidden, hasFocus: () => focus })
	assert.ok(in_front(page(false, true)))
	assert.ok(!in_front(page(true, true)), "a hidden tab is not in front")
	assert.ok(!in_front(page(false, false)), "an unfocused window is not in front")
	assert.ok(!in_front(page(true, false)))
	// A page that cannot answer about focus (a test, an ancient browser) is
	// judged by visibility alone.
	assert.ok(in_front({ hidden: false }))
	assert.ok(!in_front({ hidden: true }))
	// No page at all: nothing is in front.
	assert.ok(!in_front(null))
})

// ── What a read is a read of ───────────────────────────────────────────
test("the mark is the newest note drawn, and nothing when nothing was drawn", () => {
	// The list is newest-first, so the newest row drawn is the newest second
	// the member has seen — the high-water `place` the box's `since` names.
	assert.equal(read_place([note("c", 300), note("b", 200)]), 300)
	assert.equal(read_place([note("b", 200)]), 200, "a shorter slice is a shorter place")
	assert.equal(read_place([]), null, "nothing drawn, nothing marked")
	assert.equal(read_place(null), null)
	assert.equal(read_place("nope"), null)
	// A place nobody can read is not a place this device writes.
	assert.equal(read_place([{ id: "a" }, note("b", 5)]), 5)
	assert.equal(read_place([{ id: "a", modified: "nope" }]), null)
	// The newest wins wherever it stands (the list is the box's order, not
	// this function's trust).
	assert.equal(read_place([note("a", 1), note("c", 900), note("b", 2)]), 900)
})

// ── The place: debounced, highest wins, flushed on the way out ─────────
test("a place waits, and writes once — a scroll that draws a page costs one write", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark(100)
	marks.mark(200)
	marks.mark(300)
	assert.equal(c.waiting(), 1, "one timer, however many draws")
	assert.deepEqual(b.written, [], "nothing yet")
	c.wind()
	await settle()
	assert.deepEqual(b.written, [300], "the newest place, once")
	assert.equal(marks.pending(), null, "and nothing left held")
})

test("the way out writes what is owed, and a flush with nothing owed writes nothing", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	// A list drawn and left before the debounce fired: its place goes now.
	marks.mark(100)
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [100])
	assert.equal(c.waiting(), 0, "the timer went with the write")
	// Nothing owed: no write, and not an empty POST either.
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [100])
})

test("a write that failed keeps its place, and the next one tries again", async () => {
	const c = clock()
	let ok = false
	const written = []
	const marks = create_marks({
		post: (place) => {
			if (!ok) return Promise.reject("offline")
			written.push(place)
			return Promise.resolve()
		},
		set: c.set,
		clear: c.clear,
	})
	marks.mark(100)
	c.wind()
	await settle()
	assert.deepEqual(written, [], "it did not land")
	assert.equal(marks.pending(), 100, "a gear that stays bold is honest")
	// The next draw (or the way out) writes the highest place owed.
	ok = true
	marks.mark(200)
	c.wind()
	await settle()
	assert.deepEqual(written, [200])
	assert.equal(marks.pending(), null)
})

test("the place only ever rises, and one already taken is not written twice", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark(300)
	c.wind()
	await settle()
	assert.deepEqual(b.written, [300])
	// The same place again — a re-render, a resize, a resume — is nothing to
	// say, and not even a timer.
	marks.mark(300)
	assert.equal(c.waiting(), 0)
	// A lower place is a no-op: a note deleted under the member must not pull
	// the mark backwards (the box refuses a rewind; this side never sends one).
	marks.mark(100)
	assert.equal(c.waiting(), 0)
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [300])
	// A higher place is a new mark.
	marks.mark(400)
	c.wind()
	await settle()
	assert.deepEqual(b.written, [300, 400])
})

test("nothing to mark is no timer, and the delay is the second the doc names", () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark(null)
	marks.mark(undefined)
	assert.equal(c.waiting(), 0)
	assert.equal(MARK_DELAY, 1000)
})

// ── The wiring: where the mark is written, and why there ───────────────
test("the pages that draw notes mark the newest row drawn, and only while in front", () => {
	// The scene rides the pages that actually draw the notes the member reads:
	// the well (its one level of children) and the editor (the note open in
	// front). `Notes.svelte`, where it used to live, was imported but rendered
	// by no route — the bug this shape guard now stands beside.
	const scene = (page, where) => {
		assert.match(page, /let front = in_front\(\)/, `${where}: front is read, never assumed`)
		assert.match(
			page,
			/on:focus=\{sync_front\}\s+on:blur=\{sync_front\}/,
			`${where}: focus and blur`
		)
		assert.match(
			page,
			/<svelte:document on:visibilitychange=\{sync_front\} \/>/,
			`${where}: the tab going away`
		)
		assert.match(
			page,
			/onDestroy\(\(\) => marks\.flush\(\)\)/,
			`${where}: spends the mark on the way out`
		)
	}
	const well = readFileSync(new URL("./pages/Well.svelte", import.meta.url), "utf8")
	scene(well, "Well.svelte")
	assert.match(
		well,
		/\$: if \(front\) marks\.mark\(read_place\(drawn\)\)/,
		"Well.svelte: the drawn children, gated by front"
	)
	const edit = readFileSync(new URL("./pages/Edit.svelte", import.meta.url), "utf8")
	scene(edit, "Edit.svelte")
	assert.match(
		edit,
		/\$: if \(front\) marks\.mark\(read_place\(view \? \[view\] : \[\]\)\)/,
		"Edit.svelte: the note open in front"
	)
	const notes = readFileSync(new URL("./pages/Notes.svelte", import.meta.url), "utf8")
	scene(notes, "Notes.svelte")
	assert.match(
		notes,
		/\$: if \(front\) marks\.mark\(read_place\(chunks_slice\)\)/,
		"Notes.svelte: the drawn slice, gated by front"
	)
})

test("the flat notes page grows its slice from the island's own scroller", () => {
	// The island scrolls inside `Index.svelte`'s `.main` (`overflow: auto`), not
	// the window, so a `svelte:window` scroll never fires here: the draw grows
	// from a **capture-phase** document listener and measures the element that
	// moved. The slice stays a drawing cap over the whole `views/notes` listing;
	// the box is asked for everything (the owner has declined server-side
	// windowing for the well).
	const notes = readFileSync(new URL("./pages/Notes.svelte", import.meta.url), "utf8")
	assert.match(
		notes,
		/\$: chunks_slice = \$chunks\?\.slice\(0, chunks_shown\) \?\? \[\]/,
		"the draw-time slice"
	)
	assert.match(
		notes,
		/document\.addEventListener\("scroll", onscroll, true\)/,
		"the island's scroller, heard in capture"
	)
	assert.match(
		notes,
		/el === document \|\| el === window \? document\.documentElement : el/,
		"the element that actually moved"
	)
	assert.match(
		notes,
		/box\.scrollTop \+ box\.clientHeight < box\.scrollHeight - 30/,
		"the bottom of the scroller"
	)
	assert.ok(
		!/on:scroll/.test(notes),
		"a window scroll handler that can never fire inside the island"
	)
})

test("a ping for the member's own mark re-asks it, and never ticks the gear", () => {
	// The box pings `views/mark` at the member's own devices when their place
	// moves elsewhere (`slepau/chunk/src/ends.rs::mark_post`). The page re-asks
	// the held view — the same road tavla's `on_message` takes for any ping —
	// and the ping is declared quiet, because a read is not a save.
	const store = readFileSync(new URL("./store.js", import.meta.url), "utf8")
	assert.match(store, /this\.maybe_request_update\(m\.resource\)/)
	assert.match(store, /this\.quiet_resources = \["views\/mark"\]/)
})

test("the one way out is the door tavla's own read already takes", () => {
	const store = readFileSync(new URL("./store.js", import.meta.url), "utf8")
	assert.match(
		store,
		/fetchJson\("\/chunk\/mark", \{ body: \{ place \}, quiet: true \}\)/,
		"a read rides `quiet`, so it never ticks the gear"
	)
	// **One reading**: home's gear and the island's surface take chunk's news
	// from `unread$`, folded by the one seam, so they cannot disagree.
	assert.match(store, /export const unread\$ = derived\(\[notes\$, mark\$\]/)
	assert.match(store, /any_unread\(\$notes, \$mark\?\.place \?\? null\)/)
})

// ── The pages the mark may ride on ────────────────────────────────
/** `Name → specifier` for the relative `.svelte` imports in `src`. Aliased
 *  specifiers (`@comps/…`) are left to the bundler, which the chain does not
 *  need: a mounted wrapper is a page's own neighbour. */
const svelte_imports = (src) => {
	const out = new Map()
	for (const m of src.matchAll(/import\s+(\w+)\s+from\s+"(\.[^"]+\.svelte)"/g))
		out.set(m[1], m[2])
	return out
}

/** The component names `src` renders: a `<Name` tag, or `component={Name}` */
const rendered = (src) => {
	const names = new Set()
	const body = src.replace(/<!--[\s\S]*?-->/g, "") // a comment names no component
	for (const m of body.matchAll(/<([A-Z][\w]*)/g)) names.add(m[1])
	for (const m of body.matchAll(/component=\{(\w+)\}/g)) names.add(m[1])
	return names
}

/** Every `.svelte` under `dir`, recursively */
const walk = (dir) => {
	const out = []
	for (const entry of readdirSync(dir, { withFileTypes: true })) {
		const path = `${dir}/${entry.name}`
		if (entry.isDirectory()) out.push(...walk(path))
		else if (entry.name.endsWith(".svelte")) out.push(path)
	}
	return out
}

/**
 * **A mark call is only a read if the island mounts the call site.** The bug
 * this pins: the scene sat in `pages/Notes.svelte`, which `Views.svelte`
 * imported but rendered by no route — so `marks.mark(...)` never ran and the
 * member's place was never written (`views/mark` answered `{place: null}` for
 * ever, and `@utils/news::any_unread` read that as "everything is new"). The
 * pages the island mounts are what `Views.svelte` renders — a
 * `<Route component={X}>` or a `<X />` in its own template — resolved through
 * its `import`s, the chain followed onward one import at a time for a route
 * that mounts a wrapper rather than a page.
 */
test("every page that marks is a page the island mounts", () => {
	const app = fileURLToPath(new URL("./", import.meta.url)) // web/apps/chunk/
	// web/, trailing slash and all
	const web = fileURLToPath(new URL("../../", import.meta.url))
	const rel = (file) => file.slice(web.length).replace(/^\/+/, "")

	const mounted = new Set()
	const queue = [fileURLToPath(new URL("./pages/Views.svelte", import.meta.url))]
	while (queue.length) {
		const file = queue.pop()
		if (mounted.has(file)) continue
		mounted.add(file)
		const src = readFileSync(file, "utf8")
		const imports = svelte_imports(src)
		for (const name of rendered(src)) {
			const spec = imports.get(name)
			if (spec) queue.push(fileURLToPath(new URL(spec, pathToFileURL(file))))
		}
	}

	const marking = walk(`${app}pages`).filter((file) =>
		readFileSync(file, "utf8").includes("marks.mark(")
	)
	// **The cell that would have caught the bug**: no mark call lives in a page
	// the island never mounts.
	assert.deepEqual(
		marking.map(rel).filter((file) => !mounted.has(`${web}${file}`)),
		[],
		"a page that calls marks.mark( but no route mounts — its mark can never run"
	)
	// …and the scan must see the call sites it exists for, or a renamed method
	// would let it pass by seeing nothing.
	for (const file of [
		"apps/chunk/pages/Notes.svelte",
		"apps/chunk/pages/Well.svelte",
		"apps/chunk/pages/Edit.svelte",
	])
		assert.ok(marking.map(rel).includes(file), `${file} calls marks.mark(`)
	assert.ok(marking.length >= 3, `the scan found ${marking.length} marks.mark call sites`)
})

/** The route paths `Views.svelte` declares, relative to the island's BASE */
const views_routes = () => {
	const src = readFileSync(new URL("./pages/Views.svelte", import.meta.url), "utf8")
	return [...src.matchAll(/<Route\s+path="([^"]+)"/g)].map((m) => m[1])
}

/**
 * **A drawer row that navigates at a path no route declares is a button that
 * goes nowhere** — the same class as the mark call on an unmounted page. The
 * drawer is chunk's own nav, so every `navigate(at("…"))` in it must land on a
 * route `Views.svelte` declares. The trailing slashes differ on purpose
 * (`/well/` against `/conflicts`), so the compare is by the path's first
 * segment, which is what the Router matches on the island's BASE.
 */
test("every drawer row names a route the island declares", () => {
	const heads = new Set(views_routes().map((p) => p.split("/")[0]))
	const drawer = readFileSync(new URL("./comps/Drawer.svelte", import.meta.url), "utf8")
		// A commented row renders nothing, so it can navigate nowhere.
		.replace(/<!--[\s\S]*?-->/g, "")
	const targets = [...drawer.matchAll(/navigate\(at\("([^"]*)"\)\)/g)].map((m) => m[1])
	const head = (path) => path.split("/").filter(Boolean)[0]
	assert.deepEqual(
		targets.filter((t) => !heads.has(head(t))),
		[],
		"a drawer row navigates at a path no route declares — a button that goes nowhere"
	)
	// …and the scan must see the rows it exists for, or a renamed call would let
	// it pass by seeing nothing.
	for (const target of [
		"/notes/",
		"/clock/",
		"/table/",
		"/well/",
		"/conflicts",
		"/graph/",
		"/trash",
	])
		assert.ok(targets.includes(target), `the scan saw navigate(at("${target}"))`)
	assert.ok(heads.size >= 9, `the scan read ${heads.size} route heads`)
})
