/**
 * The pure half of `@comps/Resolve.svelte`: a universal link's id, the kind
 * that id's shape names, the island the registry says renders it, the bound
 * the whole resolution lives under, and the sweep that dresses a note's
 * links. `config/regex.toml` goes in first, the way Parcel bakes it in (see
 * formatting.test.js).
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { existsSync, readFileSync, readdirSync } from "node:fs"
import { join } from "node:path"
import { fileURLToPath } from "node:url"

const toml = readFileSync(new URL("../../../config/regex.toml", import.meta.url), "utf8")
for (const [, name, value] of toml.matchAll(/^(\w+) = ['"](.*)['"]$/gm))
	process.env[`REGEX_${name}`] ??= value

const {
	parse_x,
	x_href,
	split_id,
	kinds_of,
	island_of,
	landing_of,
	row_landing,
	caption_of,
	bounded,
	outcome,
	resolvable,
	resolve_links,
	RESOLVE_MS,
	INLINE,
	provide_inline,
} = await import("./resolve.js")

/** The shape of `@stores/registry`'s entries, as far as this cares. */
const REGISTRY = [
	{ name: "talebox" },
	{ name: "chunk", prefix: "/app/chunk", inline: ["note"] },
	{ name: "kurji", prefix: "/app/kurji", inline: ["media"] },
	{ name: "tavla", prefix: "/app/tavla", inline: ["conversation", "message"] },
	{ name: "vreji", prefix: "/app/vreji" },
]

const NOTE = "babab_dabab"
const PHOTO = "babab_babab_babab_babab"

test("a universal link's id is what comes after /x/, and only that", () => {
	assert.equal(parse_x(`/x/${NOTE}`), NOTE)
	assert.equal(parse_x(NOTE), NOTE, "a bare id is one too")
	assert.equal(parse_x(`/x/north-${NOTE}`), `north-${NOTE}`)
	for (const bad of [
		"/x/",
		`/x/${NOTE}/`,
		`/x/${NOTE}?v=1`,
		`/x/${NOTE}#top`,
		`/chunk/page/${NOTE}`,
		"/x/../etc/passwd",
		"/x/BABAB_DABAB",
		"/x/babab-dabab-dabab",
		"",
		undefined,
	])
		assert.equal(parse_x(bad), undefined, String(bad))
})

test("an absolute link resolves only when it is this box's", () => {
	const origin = "https://north.example"
	assert.equal(parse_x(`https://north.example/x/${NOTE}`, origin), NOTE)
	// Another box's is phase 2's 307-following, not this one's: a link
	assert.equal(parse_x(`https://south.example/x/${NOTE}`, origin), undefined)
	assert.equal(parse_x(`https://north.example/x/${NOTE}`), undefined, "no origin known")
	assert.equal(parse_x(`//north.example/x/${NOTE}`, origin), undefined, "no scheme, no answer")
	assert.equal(x_href(NOTE), `/x/${NOTE}`)
})

test("a node prefix is one quint before a dash, and the rest is the id", () => {
	assert.deepEqual(split_id(`north-${NOTE}`), { node: "north", id: NOTE })
	assert.deepEqual(split_id(NOTE), { node: undefined, id: NOTE })
	assert.equal(split_id(`nor-${NOTE}`), undefined)
	assert.equal(split_id(`north-south-${NOTE}`), undefined)
	assert.equal(split_id("babab-"), undefined)
	assert.equal(split_id(`-${NOTE}`), undefined)
})

test("the shape narrows the kind — it no longer names one", () => {
	// Two quints are a note's id *and* a conversation's: the shape cannot
	// settle which, so both are candidates, in the order they are asked.
	assert.deepEqual(kinds_of(NOTE, undefined, REGISTRY), ["note", "conversation"])
	assert.deepEqual(kinds_of(`north-${NOTE}`, undefined, REGISTRY), ["note", "conversation"])
	// Four are a media's and a message node's: both sides of that collision
	// are listed now (`@stores/registry`: kurji media, tavla messages), so a
	// four-quint id is a candidate of both kinds.
	assert.deepEqual(kinds_of(PHOTO, undefined, REGISTRY), ["media", "message"])
	assert.deepEqual(kinds_of(`north-${PHOTO}`, undefined, REGISTRY), ["media", "message"])
	// The app a row came from settles it, whichever side of the collision.
	assert.deepEqual(kinds_of(NOTE, "chunk", REGISTRY), ["note"])
	assert.deepEqual(kinds_of(NOTE, "tavla", REGISTRY), ["conversation"])
	assert.deepEqual(kinds_of(PHOTO, "kurji", REGISTRY), ["media"])
	assert.deepEqual(kinds_of(PHOTO, "tavla", REGISTRY), ["message"])
	// …and an app that renders neither candidate settles to *none* rather
	// than to a wrong kind: a media-or-message id on a chunk row is nobody's
	// card.
	assert.deepEqual(kinds_of(PHOTO, "chunk", REGISTRY), [])
	assert.deepEqual(kinds_of(NOTE, "kurji", REGISTRY), [])
	assert.deepEqual(
		kinds_of(NOTE, "vreji", REGISTRY),
		[],
		"an app that renders no kind settles nothing",
	)
	assert.deepEqual(
		kinds_of(NOTE, "nobody", REGISTRY),
		["note", "conversation"],
		"a hint no entry can be read is no hint: the candidates are tried",
	)
	for (const other of [
		"babab",
		"babab_dabab_dabab",
		"babab_dabab_dabab_dabab_dabab",
		"a_b",
		"hello_world",
		"babab_dabab_",
		"_babab_dabab",
		"",
		undefined,
	])
		assert.deepEqual(kinds_of(other, undefined, REGISTRY), [], String(other))
})

test("a kind lands on its island's own page; a kind with no page keeps the link", () => {
	// The base is the registry's `entry.prefix`, handed in, so the door shape
	// is never re-derived here and the function stays import-free.
	assert.equal(landing_of("note", NOTE, "/app/chunk"), `/app/chunk/well/${NOTE}`)
	assert.equal(landing_of("conversation", NOTE, "/app/tavla"), `/app/tavla?c=${NOTE}`)
	// **Media lands on kurji's stage** — one record at its own address, the
	// viewer people already know, never a document of raw bytes (SHELL-4's
	// second half).
	assert.equal(landing_of("media", PHOTO, "/app/kurji"), `/app/kurji/k/${PHOTO}`)
	// A **message** keeps the universal href: the door is what knows the chat
	// that draws the key (`resolve.rs`, tavla's message face), so the link is
	// the address and the door is the resolve.
	assert.equal(landing_of("message", PHOTO, "/app/tavla"), undefined)
	assert.equal(landing_of("conversation", NOTE, undefined), undefined)
})

/**
 * The row's landing, worked out before the row is drawn (`@comps/Search.svelte`,
 * `@utils/search::hit`): the app the hit came from plus the id's shape, no ask
 * — which is what makes a row's click a path the shell owns, whatever row the
 * hand reaches.
 */
test("a row's landing is known before it is drawn, and only where it is real", () => {
	assert.equal(row_landing("tavla", NOTE, REGISTRY), `/app/tavla?c=${NOTE}`)
	assert.equal(row_landing("chunk", NOTE, REGISTRY), `/app/chunk/well/${NOTE}`)
	assert.equal(row_landing("kurji", PHOTO, REGISTRY), `/app/kurji/k/${PHOTO}`)
	// Nothing the row's app cannot draw: a chat id on a media row, a media id
	// on a chunk row, a message (no page of its own), a shape that is no id.
	assert.equal(row_landing("tavla", PHOTO, REGISTRY), undefined, "a message has no page")
	assert.equal(row_landing("kurji", NOTE, REGISTRY), undefined, "kurji draws no note")
	assert.equal(row_landing("chunk", PHOTO, REGISTRY), undefined, "chunk draws no media")
	assert.equal(row_landing("nobody", NOTE, REGISTRY), undefined, "an app no entry can be read")
	assert.equal(row_landing("tavla", "hello_world", REGISTRY), undefined, "not an id at all")
	// A federated id lands the same way — the node prefix rides along.
	assert.equal(row_landing("tavla", `north-${NOTE}`, REGISTRY), `/app/tavla?c=north-${NOTE}`)
})

/**
 * The landing a row is drawn with and the route the island actually serves
 * are two files: `resolve.js` names `/k/{id}`, `kurji/Index.svelte` routes it.
 * A sibling branch builds links from the registry, so the string is pinned
 * here rather than left to whoever reads it next.
 */
test("kurji routes the media landing it is given", () => {
	const index = readFileSync(new URL("../../apps/kurji/Index.svelte", import.meta.url), "utf8")
	assert.match(index, /<Route path="k\/:id" component=\{Record\} \/>/, "kurji serves /k/{id}")
})

test("the registry says who renders a kind; nobody means a plain link", () => {
	assert.equal(island_of("note", REGISTRY)?.name, "chunk")
	assert.equal(island_of("media", REGISTRY)?.name, "kurji")
	assert.equal(island_of("conversation", REGISTRY)?.name, "tavla")
	// A message node is tavla's too — the reply bar's own shape, in place
	// (`Inline.svelte`). A kind no entry lists is what keeps a link plain.
	assert.equal(island_of("message", REGISTRY)?.name, "tavla")
	assert.equal(island_of("undefined-kind", REGISTRY), undefined)
	assert.equal(island_of(undefined, REGISTRY), undefined)
	assert.equal(island_of("note", []), undefined)
})

test("a caption is the link's own words, never the id said twice", () => {
	assert.equal(caption_of("the kitchen, before", PHOTO), "the kitchen, before")
	assert.equal(caption_of(" the kitchen ", PHOTO), "the kitchen")
	assert.equal(caption_of(PHOTO, PHOTO), undefined)
	assert.equal(caption_of(`/x/${PHOTO}`, PHOTO), undefined)
	assert.equal(caption_of(`https://north.example/x/north-${PHOTO}`, `north-${PHOTO}`), undefined)
	assert.equal(caption_of(PHOTO, `north-${PHOTO}`), undefined, "the bare id under a node prefix")
	assert.equal(caption_of("  ", NOTE), undefined)
	assert.equal(caption_of(undefined, NOTE), undefined)
})

/** Fake timers: `set` records, `fire()` runs what is still due. */
const timers = () => {
	const due = []
	return {
		set: (fn, ms) => due.push({ fn, ms, live: true }) - 1,
		clear: (t) => {
			if (due[t]) due[t].live = false
		},
		fire: () => due.filter((t) => t.live).forEach((t) => t.fn()),
		due,
	}
}

test("a resolution that lands in time is its value, and the bound is let go", async () => {
	const t = timers()
	assert.deepEqual(await bounded(Promise.resolve("ready"), 100, t), { value: "ready" })
	assert.equal(t.due[0].ms, 100)
	assert.equal(t.due[0].live, false, "the bound is cleared")
})

test("a resolution that doesn't is a timeout, a rejection an error — never a throw", async () => {
	const t = timers()
	let settle
	const p = bounded(new Promise((r) => (settle = r)), RESOLVE_MS, t)
	assert.equal(t.due[0].ms, RESOLVE_MS)
	t.fire()
	assert.deepEqual(await p, { timeout: true })
	settle("late")
	assert.deepEqual(await p, { timeout: true }, "a late answer changes nothing")
	const e = await bounded(Promise.reject(new Error("no")), 10, timers())
	assert.equal(e.error.message, "no")
	assert.ok(RESOLVE_MS >= 3000 && RESOLVE_MS <= 15000, "short, but a slow box gets its say")
})

test("only 'ready' in time is the view; a timeout, an error or a fallback is the link", () => {
	assert.equal(outcome({ value: "ready" }), "ready")
	assert.equal(outcome({ value: "link" }), "link")
	assert.equal(outcome({ timeout: true }), "link")
	assert.equal(outcome({ error: "404 nope" }), "link")
	assert.equal(outcome(undefined), "link")
})

test("an anchor resolves when its href is a universal link and its content is words", () => {
	assert.equal(resolvable(`/x/${NOTE}`, 0), NOTE)
	assert.equal(resolvable(`/x/${PHOTO}`, 1), undefined, "a picture inside is the author's own")
	assert.equal(resolvable(`/chunk/page/${NOTE}`, 0), undefined)
	assert.equal(resolvable(`https://south.example/x/${NOTE}`, 0, "https://north.example"), undefined)
	assert.equal(resolvable(`https://north.example/x/${NOTE}`, 0, "https://north.example"), NOTE)
})

// ── the sweep, over a page that is just enough of the DOM ─────────────

const anchor = (href, text, children = 0) => {
	// `href` moves: the sweep repoints a resolved anchor (`resolved`, SHELL-4)
	const attrs = { href }
	return {
		isConnected: true,
		childElementCount: children,
		dataset: {},
		attrs,
		textContent: text,
		getAttribute: (k) => (k === "href" ? attrs.href : null),
		setAttribute(k, v) {
			attrs[k] = v
		},
		replaceChildren() {
			this.textContent = ""
		},
	}
}
/** `querySelectorAll("a[href]:not([data-resolve])")`, by hand */
const page = (...anchors) => ({
	querySelectorAll: () => anchors.filter((a) => !("resolve" in a.dataset)),
})
const observers = []
globalThis.MutationObserver = class {
	constructor(cb) {
		this.cb = cb
		this.watching = undefined
	}
	observe(node, options) {
		this.watching = { node, options }
		observers.push(this)
	}
	disconnect() {
		this.watching = undefined
	}
}
class FakeView {
	static mounted = []
	static destroyed = []
	constructor({ target, props }) {
		this.target = target
		this.handlers = {}
		FakeView.mounted.push({ target, props, view: this })
		this.$destroy = () => FakeView.destroyed.push(target)
	}
	$on(name, fn) {
		this.handlers[name] = fn
	}
	emit(name, detail) {
		this.handlers[name]?.({ detail })
	}
}

test("the sweep dresses each universal link once, keeps its words, and lets it go with its anchor", () => {
	FakeView.mounted.length = FakeView.destroyed.length = observers.length = 0
	const a = anchor(`/x/${NOTE}`, "the plan")
	const b = anchor(`/chunk/page/${NOTE}`, "old style")
	const c = anchor(`/x/${PHOTO}`, "", 1)
	const node = page(a, b, c)
	const action = resolve_links(node, FakeView, "https://north.example")

	assert.equal(FakeView.mounted.length, 1, "only the universal link with words")
	assert.equal(FakeView.mounted[0].target, a)
	assert.deepEqual(FakeView.mounted[0].props, {
		id: NOTE,
		text: "the plan",
		wrap: false,
	})
	assert.equal(a.textContent, "", "the anchor's own text made way; the view shows the same words")
	assert.ok("resolve" in a.dataset, "marked, so the next sweep skips it")
	assert.ok(!("resolve" in b.dataset) && !("resolve" in c.dataset))

	// The resolution's landing is reported, and the row is repointed there:
	// that is what keeps a resolved row in the shell (SHELL-4).
	FakeView.mounted[0].view.emit("resolved", { href: `/app/chunk/well/${NOTE}` })
	assert.equal(
		a.getAttribute("href"),
		`/app/chunk/well/${NOTE}`,
		"a resolved link goes to its island's own page, not a document load of /x/",
	)

	// The page is watched for `{@html}` re-renders, subtree and all
	assert.equal(observers.length, 1)
	assert.deepEqual(observers[0].watching.options, { childList: true, subtree: true })

	// A sweep with nothing new mounts nothing twice
	observers[0].cb()
	assert.equal(FakeView.mounted.length, 1)

	// The re-render took the anchor with it: its view goes too
	a.isConnected = false
	observers[0].cb()
	assert.deepEqual(FakeView.destroyed, [a])

	// …and a new anchor in the new html is dressed
	const d = anchor(`/x/${PHOTO}`, "the kitchen")
	node.querySelectorAll = () => [d].filter((x) => !("resolve" in x.dataset))
	observers[0].cb()
	assert.equal(FakeView.mounted.length, 2)
	assert.equal(FakeView.mounted[1].target, d)

	// Leaving the page: watching stops, every view is destroyed
	action.destroy()
	assert.equal(observers[0].watching, undefined)
	assert.deepEqual(FakeView.destroyed, [a, d])
})

test("the inline loaders are the door's: provided once, read by name, nobody's is a link", () => {
	assert.equal(INLINE.chunk, undefined, "nothing until a door provides")
	const chunk = () => Promise.resolve({ Inline: () => {} })
	provide_inline({ chunk })
	assert.equal(INLINE.chunk, chunk)
	assert.equal(INLINE.kurji, undefined, "an island nobody provided stays a plain link")
})

/**
 * The bundler reason `INLINE` exists: `Resolve.svelte` is in the shell's
 * bundle and the guest doors' both, and one `import()` of an island's seam
 * in it makes that seam one bundle for two targets — in the dev build its
 * stylesheet is then written under one target's folder and asked for beside
 * the other's bundle (a 404; the shell strands the island). The loaders
 * live where one door imports them: `@stores/islands` for the shell,
 * chunk's `door.js` for the guest door.
 */
test("the shared component dials no seam of its own", () => {
	const src = readFileSync(new URL("../comps/Resolve.svelte", import.meta.url), "utf8")
	assert.ok(!/\bimport\s*\(/.test(src), "Resolve.svelte has an import() — move it to the door")
	assert.match(src, /INLINE/, "…and reads the door's loaders instead")
})

// ── the manifest and the seams are two files describing one set of views ──

const here = fileURLToPath(new URL(".", import.meta.url))
const registry = readFileSync(join(here, "../stores/registry.js"), "utf8")
const apps = join(here, "../../apps")

/** name → the kinds it declares inline, out of the manifest's text. */
const declaring = Object.fromEntries(
	[...registry.matchAll(/name:\s*"(\w+)",[\s\S]*?(?=\n\t\},)/g)]
		.map((m) => [m[1], m[0].match(/\n\t\tinline:\s*\[([^\]]*)\]/g)])
		.filter(([, kinds]) => kinds),
)
/** …and the islands whose seam exports an `Inline`. */
const inliners = readdirSync(apps).filter((app) => {
	const seam = join(apps, app, "island.js")
	return existsSync(seam) && /export\s*\{[^}]*\bInline\b[^}]*\}/.test(readFileSync(seam, "utf8"))
})

test("the manifest declares the inline views (or this test is watching nothing)", () => {
	assert.deepEqual(Object.keys(declaring).sort(), ["chunk", "kurji", "tavla"])
})

/**
 * A declared `inline` kind with no `Inline` export is a kind that resolves to
 * a link nobody meant it to: the registry says who renders it and the seam
 * says nothing, so the shape is a plain link with no complaint. The same
 * drift `search.test.js` holds for `search:`.
 */
test("every island that renders a kind inline exports one from its seam", () => {
	assert.deepEqual(inliners.sort(), Object.keys(declaring).sort())
})
