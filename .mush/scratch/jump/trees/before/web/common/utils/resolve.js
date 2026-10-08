/**
 * Universal links, resolved on the client — the pure half of
 * `@comps/Resolve.svelte` (docs/ui/plan.md, "Resolve"): what a `/x/{id}`
 * href is, which kind of resource the id's *shape* names, which island the
 * registry says renders that kind, the one bound the whole resolution lives
 * under, and the sweep that dresses the links in a rendered note.
 *
 * The kind is the id's shape and nothing else, because that is the one
 * thing every door agrees on without asking: chunk mints `Proquint<u32>`
 * (two quints, `babab_dabab`) and media `Proquint<u64>` (four), and a
 * federated id carries its node's one quint before a dash
 * (`north-babab_dabab`, `talebox/src/web/plane.rs`). Phase 1 is local:
 * the fetch is this box's, and another box's absolute link stays a link —
 * prefix routing and page 307s retired with C4, so the only 307 a door
 * sends is a blob's, to one of its holders.
 *
 * Dependency-free on purpose, like `regex.js`: the proquint alphabet comes
 * from the env the way Parcel bakes it in (`config/regex.toml`), so
 * `node --test` reads the same file first (resolve.test.js). The one DOM
 * user, `resolve_links`, takes the component to mount as a parameter so
 * this file never imports svelte.
 */

/** Where universal links live, on every door (`config/routes.toml` [front]). */
export const X = "/x/"

/**
 * How long a link may be "resolving" before it is left as the link — the
 * island's bundle and the view's own ask together. Long enough that a slow
 * box gets its say, short enough that nothing reads as a spinner forever.
 */
export const RESOLVE_MS = 8000

/** `(?:_?[alphabet]{5})+` — one or more quints; the node's name is one. */
const PROQUINT = new RegExp(`^${process.env.REGEX_PROQUINT}$`)
/** A note is chunk's `Proquint<u32>`, a media is media's `Proquint<u64>`. */
const KINDS = { 2: "note", 4: "media" }

/** `/x/{id}` for an id. */
export const x_href = (id) => `${X}${id}`

/**
 * `north-babab_dabab` → `{ node: "north", id: "babab_dabab" }`; an id with
 * no prefix has `node: undefined`. Anything that isn't one optional quint,
 * a dash, then quints is not an id at all.
 */
export function split_id(full) {
	if (typeof full !== "string" || !full) return undefined
	const dash = full.indexOf("-")
	const node = dash < 0 ? undefined : full.slice(0, dash)
	const id = dash < 0 ? full : full.slice(dash + 1)
	if (node !== undefined && !(PROQUINT.test(node) && !node.includes("_"))) return undefined
	if (!PROQUINT.test(id)) return undefined
	return { node, id }
}

/**
 * The id a universal link names, or `undefined` when `href` isn't one:
 * `/x/{id}`, a bare id, or an absolute link *to this origin* — another
 * origin's is left alone (phase 2). No query, no hash, no trailing slash:
 * the id is the whole rest of the path, as the door reads it.
 */
export function parse_x(href, origin) {
	if (typeof href !== "string" || !href) return undefined
	let path = href
	if (/^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith("//")) {
		let url
		try {
			url = new URL(href)
		} catch {
			return undefined
		}
		if (!origin || url.origin !== origin) return undefined
		if (url.search || url.hash) return undefined
		path = url.pathname
	}
	if (path.startsWith(X)) path = path.slice(X.length)
	else if (path.includes("/")) return undefined
	return split_id(path) ? path : undefined
}

/** The kind an id's shape names — `note`, `media` — or nothing. */
export function kind_of(full) {
	const parts = split_id(full)
	if (!parts) return undefined
	return KINDS[parts.id.split("_").length]
}

/** The registry entry whose `inline` lists `kind`, or nothing (a plain link). */
export const island_of = (kind, registry) =>
	kind ? registry.find((e) => e.inline?.includes(kind)) : undefined

/**
 * How an island's inline view is reached, by island name — `{name: () =>
 * import(seam)}`, the seam exporting the view as `Inline`. **Filled in by
 * the door, never here**, and never in `Resolve.svelte`: that component is
 * shared by the shell and the guest doors, and an `import()` of an island's
 * seam from a module two Parcel targets share makes one bundle of the seam
 * for both — the dev build then writes its stylesheet under one target's
 * folder while the other asks for it beside its own bundle, a 404 the shell
 * strands as "New version — reload to continue". The shell provides every
 * island it mounts (`@stores/islands`); a standalone door provides the
 * views it carries itself (chunk's `door.js`). An island nobody provided
 * is a plain link, like one without an `Inline`.
 */
export const INLINE = {}

/** A door's loaders, merged in — called once, at the door's entry. */
export const provide_inline = (loaders) => Object.assign(INLINE, loaders)

/**
 * The words a link had, as a caption — unless they are just the id (or the
 * link itself) said again, which a tile already stands for.
 */
export function caption_of(text, full) {
	const words = String(text ?? "").trim()
	if (!words) return undefined
	const bare = split_id(full)?.id
	if (words === full || words === bare) return undefined
	if (words === x_href(full) || words.endsWith(x_href(full))) return undefined
	return words
}

/**
 * `promise`, under `ms`: resolves to `{ value }`, `{ timeout: true }` or
 * `{ error }` — never rejects, since every branch has the same answer
 * (the link) and a throw out of a component's init is a hole.
 */
export const bounded = (promise, ms, { set = setTimeout, clear = clearTimeout } = {}) =>
	new Promise((resolve) => {
		const t = set(() => resolve({ timeout: true }), ms)
		Promise.resolve(promise).then(
			(value) => {
				clear(t)
				resolve({ value })
			},
			(error) => {
				clear(t)
				resolve({ error })
			},
		)
	})

/**
 * The fallback decision, in one place: a view that said `ready` inside the
 * bound is shown; a view that said `fallback`, a bundle that didn't load,
 * a resource refused, or silence past the bound — all the link.
 */
export const outcome = (r) => (r?.value === "ready" ? "ready" : "link")

/**
 * Does this anchor resolve? Its href must be a universal link and its
 * content words — an anchor wrapping a picture (`[![alt](…)](/x/…)`) is
 * the author's own view and is left as written.
 */
export const resolvable = (href, childElementCount, origin) =>
	childElementCount ? undefined : parse_x(href, origin)

/**
 * Svelte action: dress every `/x/{id}` link under `node` with `Component`
 * (`@comps/Resolve.svelte`, passed in so this file stays svelte-free —
 * `use:resolve_links={Resolve}`), also after `{@html}` re-renders: the live
 * preview re-injects the note on every change.
 *
 * The anchor stays — it is the click, the middle-click and the words — and
 * the view is mounted *inside* it, in place of its text: under `{@html}`
 * Svelte owns the nodes it injected, and an anchor swapped out from under
 * it would be left behind on the next render (see `diagrams.js`, which
 * draws in place for the same reason). The words move into the view, which
 * shows them until it has more, and again when it hasn't — so no state of
 * this is ever a hole. An anchor the re-render took with it takes its view
 * along on the next sweep.
 */
export function resolve_links(node, Component, origin = globalThis.location?.origin) {
	const roots = new Map()
	const sweep = () => {
		for (const [a, root] of roots)
			if (!a.isConnected) {
				root.$destroy()
				roots.delete(a)
			}
		for (const a of node.querySelectorAll("a[href]:not([data-resolve])")) {
			const id = resolvable(a.getAttribute("href"), a.childElementCount, origin)
			if (!id) continue
			a.dataset.resolve = ""
			const text = a.textContent
			a.replaceChildren()
			roots.set(a, new Component({ target: a, props: { id, text, wrap: false } }))
		}
	}
	sweep()
	const observer = new MutationObserver(sweep)
	observer.observe(node, { childList: true, subtree: true })
	return {
		destroy() {
			observer.disconnect()
			for (const root of roots.values()) root.$destroy()
			roots.clear()
		},
	}
}
