/**
 * Marking a note read, held without a browser (`read.js`): the in-front
 * question (`docs/notes.md`, "What is new for me" — the app's own
 * visible-and-focused notion) and the debounced per-note mark the editor
 * writes. **Opening a note writes one read; drawing a listing writes none** —
 * opening a parent no longer raises the mark past every child. The clock is
 * hand-wound, so a test says exactly what happened when.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readdirSync, readFileSync } from "node:fs"
import { fileURLToPath, pathToFileURL } from "node:url"

import { build_compiler } from "./test_compilers.js"

import { create_marks, in_front, MARK_DELAY } from "./read.js"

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

/** A fake `/chunk/read`: what was written, and whether it lands. */
function box({ fails = false } = {}) {
	const written = []
	return {
		written,
		post: (read) => {
			if (fails) return Promise.reject("offline")
			written.push(read)
			return Promise.resolve()
		},
	}
}

/** The note the editor has open in front, as `pages/Edit.svelte` names it. */
const read = (chunk, modified) => ({ chunk, modified })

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

// ── The read: one note, debounced, flushed on the way out ──────────────
test("a read waits for the beat, and the note open in front writes once", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark(read("babab_dabab", 300))
	marks.mark(read("babab_dabab", 300)) // a re-render of the same note
	assert.equal(c.waiting(), 1, "one timer, however many renders")
	assert.deepEqual(b.written, [], "nothing yet — a read waits ~1 s")
	c.wind()
	await settle()
	assert.deepEqual(b.written, [read("babab_dabab", 300)], "the read, once")
	assert.equal(marks.pending().size, 0, "and nothing left held")
})

test("each note keeps its own read, and the newest modified for it wins", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark(read("a", 100))
	marks.mark(read("b", 250))
	// An edit while the note is still open moves its `modified`: the newest is
	// what the member has actually seen.
	marks.mark(read("a", 500))
	c.wind()
	await settle()
	assert.deepEqual(b.written, [read("a", 500), read("b", 250)], "one read per note")
})

test("the way out writes what is owed, and a flush with nothing owed writes nothing", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	// A note opened and left before the debounce fired: its read goes now.
	marks.mark(read("a", 100))
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [read("a", 100)])
	assert.equal(c.waiting(), 0, "the timer went with the write")
	// Nothing owed: no write, and not an empty POST either.
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [read("a", 100)])
})

test("a write that failed keeps its read, and the next open tries again", async () => {
	const c = clock()
	let ok = false
	const written = []
	const marks = create_marks({
		post: (r) => {
			if (!ok) return Promise.reject("offline")
			written.push(r)
			return Promise.resolve()
		},
		set: c.set,
		clear: c.clear,
	})
	marks.mark(read("a", 100))
	c.wind()
	await settle()
	assert.deepEqual(written, [], "it did not land")
	assert.equal(marks.pending().get("a"), 100, "a mark that stays is honest")
	// The next open (or the way out) writes what is owed.
	ok = true
	marks.mark(read("a", 200))
	c.wind()
	await settle()
	assert.deepEqual(written, [read("a", 200)])
	assert.equal(marks.pending().size, 0)
})

test("a read already taken is not written twice, and a lower one cannot pull it back", async () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	marks.mark(read("a", 300))
	c.wind()
	await settle()
	assert.deepEqual(b.written, [read("a", 300)])
	// The same read again — a re-render, a resize, a resume — is nothing to
	// say, and not even a timer.
	marks.mark(read("a", 300))
	assert.equal(c.waiting(), 0)
	// A note whose view lags must not pull the read backwards.
	marks.mark(read("a", 100))
	assert.equal(c.waiting(), 0)
	marks.flush()
	await settle()
	assert.deepEqual(b.written, [read("a", 300)])
	// A higher `modified` for the same note is a new read.
	marks.mark(read("a", 400))
	c.wind()
	await settle()
	assert.deepEqual(b.written, [read("a", 300), read("a", 400)])
})

test("nothing to mark is no timer, and the delay is the second the doc names", () => {
	const c = clock()
	const b = box()
	const marks = create_marks({ post: b.post, set: c.set, clear: c.clear })
	// A boot with no view, a note with no id, a `modified` nobody can read: no
	// read this device may claim.
	marks.mark(undefined)
	marks.mark({})
	marks.mark({ chunk: "", modified: 5 })
	marks.mark({ chunk: null, modified: 5 })
	marks.mark({ chunk: "a", modified: "nope" })
	assert.equal(c.waiting(), 0)
	assert.equal(MARK_DELAY, 1000)
})

// ── The wiring: where the read is written, and why ─────────────────────
test("the note open in front is the only read written: the editor, not a listing", () => {
	// The editor is where a note is actually open in front, so it is the
	// writer: this note, at the `modified` its view carries, gated by `front`.
	const edit = readFileSync(new URL("./pages/Edit.svelte", import.meta.url), "utf8")
	assert.match(edit, /let front = in_front\(\)/, "front is read, never assumed")
	assert.match(edit, /on:focus=\{sync_front\}\s+on:blur=\{sync_front\}/, "focus and blur")
	assert.match(
		edit,
		/<svelte:document on:visibilitychange=\{sync_front\} \/>/,
		"the tab going away"
	)
	assert.match(edit, /onDestroy\(\(\) => \{\s*marks\.flush\(\);/, "spends the read on the way out")
	assert.match(
		edit,
		/\$: if \(front && view\) marks\.mark\(\{ chunk: view\.id, modified: view\.modified \}\)/,
		"Edit.svelte: the note open in front, gated by front"
	)

	// **Listing is not reading.** The bug the owner ruled on: the well fed the
	// mark the children it drew, so visiting a parent raised the mark past
	// every child. Neither listing writes a read, nor even asks whether it is
	// in front — the question only the editor's mark needs.
	for (const page of ["Well.svelte", "Notes.svelte"]) {
		const src = readFileSync(new URL(`./pages/${page}`, import.meta.url), "utf8")
		assert.ok(!src.includes("marks.mark("), `${page} writes no read`)
		assert.ok(!/read_place|in_front/.test(src), `${page} does not consult in front`)
		assert.ok(
			!/import \{[^}]*\bmarks\b[^}]*\} from "\.\.\/store"/.test(src),
			`${page} does not import the mark`
		)
	}
})

// ── The signal: a bold item for news at or below it ────────────────────
test("a card or crumb with news below it is drawn bold, in the house's one word", () => {
	// The owner asked it plainly: *will the parents shown in the well be bolded
	// … if there's any unseen children?* — yes, now that opening the parent no
	// longer clears it. **Bold is the same word the gear uses for new**
	// (`@utils/news`): the item's own title, a heavier line, never a dot or a
	// badge beside it. `BOLD` itself is the gear's stroke number; in text the
	// word is `font-weight`, and an item without news is not raised at all.
	const well = readFileSync(new URL("./pages/Well.svelte", import.meta.url), "utf8")
	assert.match(well, /import \{ has_news \} from "@utils\/news"/, "the one reading")
	assert.match(well, /class:unread=\{has_news\(parent\)\}/, "the crumb item")
	assert.match(well, /\.breadcrumb \.unread \{\s*font-weight: bold;?\s*\}/);
	const card = readFileSync(new URL("./comps/ChunkCard.svelte", import.meta.url), "utf8")
	assert.match(card, /import \{ has_news \} from "@utils\/news"/, "the one reading")
	assert.match(card, /class:unread=\{has_news\(chunk\)\}/, "the card")
	assert.match(card, /\.chunk\.unread \.title \{\s*font-weight: bold;?\s*\}/);
})

test("both of the crumb bar's absolute children pay the serration", () => {
	// Owner, 2026-10-06: *the back arrow on the header breadcrumb is misaligned
	// with everything else bc it doesn't take into account the serration*. The
	// bar is fixed under the machine's parked serration and pads it
	// (`padding-top: var(--serration-h)`), so what is **in flow** centers inside
	// `height` minus that band — while a child that is absolute and says
	// `top: 0; height: 100%` centers in the whole bar, half the band too high.
	// So each absolute child must pay the band itself. `.trash` always has;
	// `.back` is the arrow that did not, and the owner saw exactly that.
	const well = readFileSync(new URL("./pages/Well.svelte", import.meta.url), "utf8")
	assert.match(
		well,
		/\.breadcrumb \{[\s\S]*?padding-top: var\(--serration-h, 0px\)/,
		"the bar pads the band"
	)
	for (const child of [".back", ".trash"]) {
		const rule =
			new RegExp(`\\${child} \\{[\\s\\S]*?\n\t\\}`).exec(well)?.[0] ?? `(no ${child} rule)`
		assert.match(rule, /top: var\(--serration-h, 0px\);/, `${child} starts under the band`)
		assert.match(
			rule,
			/height: calc\(100% - var\(--serration-h, 0px\)\);/,
			`${child} centers where the crumb's own contents do`
		)
	}
})

test("the flat notes listing pays the machine's parked band", () => {
	// `/notes` is a route of its own (`Views.svelte`) and nothing above it pays
	// the band: no crumb bar the way the well has one, and chunk's `.main` is
	// `inset: 0` (`Index.svelte`). So the page's own first line is the only one
	// that can, and it wears the house's class for it
	// (`optics/styles/index.css`, `.serration-pad`) the way `Trash`, `History`
	// and `Conflicts` do.
	const notes = readFileSync(new URL("./pages/Notes.svelte", import.meta.url), "utf8")
	assert.match(
		notes,
		/<div class="serration-pad"><\/div>/,
		"the listing starts under the band"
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

test("a ping for the member's own mark re-asks every held view, and never ticks the gear", () => {
	// The box pings `views/mark` at the member's own devices when their read
	// state moves — a note opened here or on the laptop
	// (`slepau/chunk/src/ends.rs::read_post`, `mark_post`). **One ping is all a
	// read sends**, and the client's own rule for it is what makes that enough:
	// every held view is re-asked, so `views/notes` (home's gear, the cards'
	// bolds) and a rooted `views/well/<id>` (the crumb's) land — where a bare
	// `chunks` ping would reach the same views and tick the gear on the device
	// whose hand did the reading. The ping itself is declared quiet, because a
	// read is not a save.
	const store = readFileSync(new URL("./store.js", import.meta.url), "utf8")
	const branch =
		store.match(/else if \(m\.resource === CHUNK\.view_mark\) \{[\s\S]*?\n\t\t\t\}/)?.[0] ??
		"(no branch of its own)"
	assert.match(branch, /this\.maybe_request_views\(\)/, `every held view: ${branch}`)
	assert.match(store, /this\.quiet_resources = \["views\/mark", "stage", "cue"\]/)
})

test("the one way out is the door tavla's own read already takes", () => {
	const store = readFileSync(new URL("./store.js", import.meta.url), "utf8")
	assert.match(
		store,
		/fetchJson\("\/chunk\/read", \{ body: \{ chunk, modified \}, quiet: true \}\)/,
		"a read rides `quiet`, so it never ticks the gear"
	)
	// **One reading**: home's gear and the island's surface take chunk's news
	// from `unread$`, folded from the listing's own per-row `unread` — no mark,
	// no second number, no client-side watermark beside it.
	assert.match(store, /export const unread\$ = derived\(notes\$, \(\$notes\) =>/)
	assert.match(store, /any_unread\(\$notes\)/)
})

// ── The pages the read may ride on ────────────────────────────────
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
 * **A read call is only a read if the island mounts the call site.** The bug
 * this pins, one shape over: the scene once sat in `pages/Notes.svelte`, which
 * `Views.svelte` imported but rendered by no route — so `marks.mark(...)` never
 * ran and no read was ever written. The rule is now sharper still: the only
 * page that writes a read is the editor, and the island mounts it. The pages
 * the island mounts are what `Views.svelte` renders — a `<Route component={X}>`
 * or a `<X />` in its own template — resolved through its `import`s, the chain
 * followed onward one import at a time for a route that mounts a wrapper rather
 * than a page.
 */
test("the one page that writes a read is a page the island mounts", () => {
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
	// The editor, and only the editor.
	assert.deepEqual(
		marking.map(rel),
		["apps/chunk/pages/Edit.svelte"],
		"the note open in front is the only writer"
	)
	// …and the island mounts it, or its read can never run.
	assert.ok(
		mounted.has(`${web}apps/chunk/pages/Edit.svelte`),
		"a page that calls marks.mark( but no route mounts — its read can never run"
	)
})

/** The route paths `Views.svelte` declares, relative to the island's BASE */
const views_routes = () => {
	const src = readFileSync(new URL("./pages/Views.svelte", import.meta.url), "utf8")
	return [...src.matchAll(/<Route\s+path="([^"]+)"/g)].map((m) => m[1])
}

/**
 * **A drawer row that navigates at a path no route declares is a button that
 * goes nowhere** — the same class as the read call on an unmounted page. The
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
	// **Which rows the drawer carries, and how many, is the owner's UI call**
	// (`/clock/` and `/table/` are his to keep or drop, and no cell here names
	// one), so the only thing asserted about the scan is that it can *see*: the
	// island declares routes at all, and every `navigate(at(…)` the drawer
	// writes was read — a row whose target is not a literal path fails loudly
	// instead of passing by being invisible.
	assert.ok(heads.size > 0, "the scan read the island's own routes")
	assert.equal(
		targets.length,
		[...drawer.matchAll(/navigate\(at\(/g)].length,
		"every `navigate(at(…` in the drawer was read"
	)
})

test("the well's three doors are buttons, and the compiler has nothing to say", () => {
	// **A thing you click is a button** — that is where its role, its keyboard
	// and Enter come from, and the face's two halves plus the full-face door
	// were `<div>`s with `on:click` (Svelte's own a11y checks: *"a static
	// element with a click handler is a role-less door"*, and a button inside a
	// button is not a thing a browser can draw — so the halves are the face
	// door's **siblings**, later in the document, and the module's comment says
	// how they get to be the ones a click reaches).
	//
	// Asserted through the compiler that ships (the app is built by
	// `parcel-transformer-svelte-v4`'s nested Svelte 3.59.2, not by the 4.x
	// `svelte/compiler` resolves to here): no a11y warning on this file at all,
	// which is exactly the line the owner's editor was showing.
	const src = readFileSync(new URL("./pages/Well.svelte", import.meta.url), "utf8")
	for (const door of ['class="clickable"', "class={s.left}", "class={s.right}"])
		assert.match(
			src,
			new RegExp(`<button[^>]*\\s${door.replace(/[{}]/g, "\\$&")}`),
			`${door} is a button`,
		)
	assert.ok(
		!/<div[^>]*on:click/.test(src),
		"and no click handler is left on a static element",
	)
	const { compiler } = build_compiler()
	const { warnings } = compiler.compile(src, {
		filename: "Well.svelte",
		generate: "dom",
	})
	const a11y = warnings.filter((w) => String(w.code).startsWith("a11y"))
	assert.deepEqual(
		a11y.map((w) => `${w.code} @${w.start?.line}`),
		[],
		"the compiler is silent about this file",
	)
})
