/**
 * Universal links, resolved on the client — the pure half of
 * `@comps/Resolve.svelte` (docs/ui/plan.md, "Resolve"): what a `/x/{id}`
 * href is, which kinds the id's *shape* allows, which island the registry
 * says renders each, where a kind lands when it is opened, the one bound
 * the whole resolution lives under, and the sweep that dresses the links.
 *
 * **The id's shape narrows the kind; it no longer *is* the kind.** It used
 * to be: chunk minted `Proquint<u32>` (two quints, `babab_dabab`) and media
 * `Proquint<u64>` (four), so the quints were the kind. Tavla mints
 * conversation ids the same two quints (`conversation::u32_to_proquint`) and
 * its message node keys are four, so a two-quint id is a note *or* a chat
 * and a four-quint id a media *or* a message. So [`kinds_of`] returns the
 * kinds a shape allows in the order to try — the one the `app` a row came
 * from lists first when there is one (`@utils/search`'s hit carries it) —
 * and `Resolve.svelte` asks them in turn, keeping the first that says ready.
 * That is the client's half of the door's ask-in-turn
 * (`slepau/talebox/src/web/resolve.rs`), which survives the collision
 * because it asks every kind; a link nothing settles stays a plain
 * `/x/{id}` and the door decides, honestly (the owner's 404 beats a wrong
 * page).
 *
 * A federated id carries its node's one quint before a dash
 * (`north-babab_dabab`, `talebox/src/web/plane.rs`). Phase 1 is local: the
 * fetch is this box's, and another box's absolute link stays a link —
 * prefix routing and page 307s retired with C4, so the 307s a door still
 * sends are kurji's blob (to one of its holders) and tavla's two faces (a
 * room, and now a message's key, both to the shell on `/app/tavla`).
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
/**
 * The kinds an id's *shape* allows, in the order they are tried. Two quints
 * are a note's id and a conversation's; four a media's and a message node's.
 * The shape narrows — only the record's owner (the ask) or the island a row
 * came from (the `app`) settles which. **Both sides of each collision are
 * listed** now that an entry renders each kind (`@stores/registry`: kurji for
 * media, tavla for messages and chats), so a four-quint id is a card when
 * kurji's face refuses it, and a plain link only where no entry lists it.
 */
const CANDIDATES = { 2: ["note", "conversation"], 4: ["media", "message"] }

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

/**
 * The kinds to try for `full`, in order. With an `app` — the island a search
 * row came from — only the kinds that island renders *and* the shape allows,
 * and an island that renders neither candidate settles to none (a chunk row
 * on a four-quint id is a media and a message, neither of which chunk draws,
 * so the link stands). Without one, every candidate some entry lists, in
 * shape order. An id whose shape names nothing, or a kind nobody lists, is
 * no kind at all — a plain link.
 */
export function kinds_of(full, app, registry) {
	const parts = split_id(full)
	const shape = CANDIDATES[parts?.id.split("_").length] ?? []
	const entry = app ? registry.find((e) => e.name === app) : undefined
	if (entry) return shape.filter((kind) => entry.inline?.includes(kind))
	return shape.filter((kind) => island_of(kind, registry))
}

/**
 * Where a kind *lands* when it is opened rather than shown in place: the
 * shell's own route for one record — chunk's well, tavla's room, which
 * `apps/tavla/lib/link.js::room_href` is the one spelling of. `base` is the
 * island's route space in the shell (`@stores/registry`'s `entry.prefix`,
 * `island_prefix`), handed in rather than imported so this file stays
 * module-free — `node --test` reads it (resolve.test.js) and cannot resolve
 * the bundler's aliases. Nothing for a kind no island has a page for:
 * media's bytes are the page (SHELL-4's second half, reported not built), and
 * a **message** has no page either — the door is what knows the chat that
 * draws the key (`slepau/talebox/src/web/resolve.rs`), so both keep the
 * universal href and the door resolves the click. This is what keeps a
 * resolved row
 * *in the shell* (SHELL-4's first half): `/app/chunk/well/{id}` and
 * `/app/tavla?c={id}` are paths the shell's delegator swaps in place instead
 * of loading a document. The *shell's* only, and its caller says so: on a
 * standalone door the same `/x/{id}` is a page a guest may read, where
 * `/app/…` would be a login wall.
 */
export function landing_of(kind, id, base) {
	if (!base) return undefined
	if (kind === "note") return `${base}/well/${id}`
	if (kind === "conversation") return `${base}?c=${id}`
	return undefined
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
 *
 * **A row is the exception** (`row`: the anchor carries the app its hit came
 * from, `@utils/search`'s `hit().app`, put there by the overlay for exactly
 * this ask). A row draws a title and the source's own line of its own, and
 * the view stands for the whole row — so the app on the anchor is the
 * resolver's own marker, and it is the one anchor dressed without the
 * words-only question.
 */
export const resolvable = (href, childElementCount, origin, row = false) =>
	childElementCount && !row ? undefined : parse_x(href, origin)

/**
 * Svelte action: dress every `/x/{id}` link under `node` with `Component`
 * (`@comps/Resolve.svelte`, passed in so this file stays svelte-free —
 * `use:resolve_links={Resolve}`), also after `{@html}` re-renders: the live
 * preview re-injects the note on every change.
 *
 * **The overlay's rows come through here too** (docs/ui/plan.md §Owed,
 * SHELL-4): a search hit is an `<a href="/x/{id}">` carrying the app it came
 * from (`data-app`), and dressing it is the *same* mechanism as dressing a
 * note's links — one rule, not a second resolver. What that buys is the row
 * staying in the shell: the mounted `Resolve` reports where the id lands
 * (`$on("resolved")`) and the anchor is repointed there, so the shell's own
 * delegator swaps the island instead of the browser loading `/x/{id}` as a
 * document. A row whose resolution fell back, or a kind with no page, keeps
 * the universal href *and* the title and `where` it was drawn with — exactly
 * the row it was.
 *
 * The anchor stays — it is the click, the middle-click and the words — and
 * the view is mounted *inside* it, in place of its text: under `{@html}`
 * Svelte owns the nodes it injected, and an anchor swapped out from under
 * it would be left behind on the next render (see `diagrams.js`, which
 * draws in place for the same reason). The words move into the view, which
 * shows them until it has more, and again when it hasn't — so no state of
 * this is ever a hole. An anchor the re-render took with it takes its view
 * along on the next sweep.
 *
 * A row's words do not move: they stand (`bare`) until the view is ready,
 * and only then give way to it.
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
			const row = a.dataset.app !== undefined
			const id = resolvable(a.getAttribute("href"), a.childElementCount, origin, row)
			if (!id) continue
			a.dataset.resolve = ""
			// A row draws its own words — a title and the source's own line
			// under it (`Search.svelte`) — and keeps them until a view stands
			// for them: a row nothing settles is drawn exactly as it was drawn,
			// where a note's plain-text link has nothing to keep. So the words
			// the view is given are the row's title (its caption), and the
			// view is `bare` — it draws no words of its own over the row's.
			const words = row ? [...a.children] : []
			const text = row ? (a.children[0]?.textContent ?? a.textContent) : a.textContent
			if (!row) a.replaceChildren()
			const view = new Component({
				target: a,
				props: { id, text, wrap: false, app: a.dataset.app, bare: row },
			})
			// `resolved` is the resolution's other half (SHELL-4): where the id
			// lands, once a kind won — and the edge the row's own words give way
			// on. Repointing the anchor is what keeps a row — and a link in a
			// note — inside the shell.
			view.$on?.("resolved", (e) => {
				// Only a resolution that *moves* the anchor takes its words:
				// a kind with no page (media, a message) reports the universal
				// href it was drawn with, so the row keeps its title and `where`
				// — exactly the row it was.
				if (e.detail.href === a.getAttribute("href")) return
				for (const el of words) el.remove()
				a.setAttribute("href", e.detail.href)
			})
			roots.set(a, view)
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
