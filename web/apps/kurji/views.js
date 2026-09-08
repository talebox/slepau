/**
 * Views (`docs/kurji.md`, "Views — membership, layout, fence"; the ratified
 * contract at the phase 7 brief's `CONTRACT-views.md`): the pure shapes and
 * the doors, kept out of the components so `node --test` can hold them
 * without a DOM — the repo's own precedent (`filing.js`, `drop_paths.js`,
 * `albums.js`).
 *
 * **Reviewing lives in the builder and nowhere else** (`docs/kurji.md`,
 * "Honesty"): this module is what both the builder and the built view's
 * page share — membership editing, the wire shapes, the honesty-line
 * wording, and the debounce that keeps a keystroke from becoming a
 * request. Nothing here decides *when* to show a near-miss; that's the
 * component's job (the builder asks `/edge`, the view page never does).
 */
// The network layer, loaded only when a door is actually called: this
// module runs under plain `node --test` too (`albums.js`'s own precedent),
// where the `@utils` alias doesn't resolve.
const net = () => import("@utils/network")

export const VIEWS_PATH = "/views"
export const view_path = (id) => `${VIEWS_PATH}/${id}`
export const view_edit_path = (id) => `${VIEWS_PATH}/${id}/edit`

/** What "+ New view" mints before the person has said a word (`Views.svelte`).
 * Composing is editing a freshly-minted view — there's no separate draft
 * state server-side — so a person who opens the builder and immediately
 * leaves without changing anything should not find an "Untitled view" on
 * their shelf next time (`docs/kurji.md`: the starter set is a worked
 * example, not furniture — the same courtesy applies to an accidental one). */
export const FRESH_NAME = "Untitled view"
export const is_fresh_untouched = (view) =>
	view?.name === FRESH_NAME &&
	is_blank_membership(view.membership) &&
	shape_of(view.layout) === "flat"

// ── the record's shapes, in the corpus's own vocabulary ──────────────────

/** The filter groups, one level of nesting, three words each
 * (`docs/kurji.md`: "small enough to render as three words in a UI"). */
export const GROUPS = ["all_of", "any_of", "none_of"]
export const GROUP_WORD = { all_of: "all of", any_of: "any of", none_of: "none of" }

export const KIND_FACETS = ["image", "video", "audio", "document", "other"]
export const ARRIVALS = ["drop", "ingest"]

/** Meaning filters are lanli's (`docs/kurji.md`: "the division that keeps
 * lanli a placard-writer") — media can't judge these alone, and a builder
 * asking for one needs the same honesty a `count: null` already carries. */
export const MEANING_TYPES = ["label", "person", "event", "text"]
export const is_meaning_type = (type) => MEANING_TYPES.includes(type)

/** Every filter kind the builder offers, in the order it offers them. */
export const FILTER_TYPES = [
	{ type: "kind", label: "Kind", input: "choice", options: KIND_FACETS },
	{ type: "date_range", label: "Date range", input: "range" },
	{ type: "arrival", label: "How it arrived", input: "choice", options: ARRIVALS },
	{ type: "batch", label: "Batch", input: "text" },
	{ type: "label", label: "Label", input: "text" },
	{ type: "person", label: "Person", input: "text" },
	{ type: "event", label: "Event", input: "text" },
	{ type: "text", label: "Words", input: "text" },
]

/** The wire shape kurji/lanli read: `{type, value}`
 * (`slepau/kurji/src/db/views.rs`'s `Filter`, `#[serde(tag = "type",
 * content = "value")]`). `date_range`'s value is `{from, to}` in seconds;
 * everything else is a bare value (a string, or the arrival/kind word). */
export const make_filter = (type, value) =>
	type === "date_range"
		? { type, value: { from: value?.from ?? null, to: value?.to ?? null } }
		: { type, value }

const date_label = (ts) =>
	ts == null
		? undefined
		: new Date(ts * 1000).toLocaleDateString(undefined, {
				day: "numeric",
				month: "short",
				year: "numeric",
			})

const ARRIVAL_WORD = { drop: "Added by hand", ingest: "Ingested" }

/** A filter, in the person's own words — the builder's chip label. */
export const filter_label = (f) => {
	switch (f?.type) {
		case "kind":
			return `Kind: ${f.value}`
		case "arrival":
			return ARRIVAL_WORD[f.value] ?? `Arrival: ${f.value}`
		case "batch":
			return `Batch "${f.value}"`
		case "label":
			return `Label "${f.value}"`
		case "person":
			return `Person "${f.value}"`
		case "event":
			return `Event "${f.value}"`
		case "text":
			return `Says "${f.value}"`
		case "date_range": {
			const from = date_label(f.value?.from)
			const to = date_label(f.value?.to)
			if (from && to) return `Between ${from} and ${to}`
			if (from) return `Since ${from}`
			if (to) return `Before ${to}`
			return "Any date"
		}
		default:
			return "Filter"
	}
}

// ── membership editing — the builder's one job ────────────────────────────

export const empty_membership = () => ({ all_of: [], any_of: [], none_of: [], folders: [] })

/** The totally-empty shape means "everything" (`docs/kurji.md`'s settled
 * rule) — the same test the server uses to tell "nothing said yet" from
 * "folders only" apart, so the builder can show the same honest label. */
export const is_blank_membership = (m) =>
	GROUPS.every((g) => !(m?.[g]?.length)) && !m?.folders?.length

export const add_filter = (membership, group, filter) => ({
	...membership,
	[group]: [...(membership[group] || []), filter],
})

export const remove_filter = (membership, group, index) => ({
	...membership,
	[group]: (membership[group] || []).filter((_, i) => i !== index),
})

export const add_folder = (membership, path) =>
	!path || membership.folders?.includes(path)
		? membership
		: { ...membership, folders: [...(membership.folders || []), path] }

export const remove_folder = (membership, path) => ({
	...membership,
	folders: (membership.folders || []).filter((p) => p !== path),
})

// ── layout — a spec, not a place ──────────────────────────────────────────

export const SHAPES = [
	{ value: "flat", label: "Flat" },
	{ value: "by-date", label: "By date" },
	{ value: "by-person", label: "By person" },
	{ value: "by-kind", label: "By kind" },
	{ value: "group-by", label: "Group by a label" },
]

/** `shape` is `"flat" | "by-date" | "by-person" | "by-kind" | "group-by"`
 * off `SHAPES` above; `group` only matters for `"group-by"`. Mirrors
 * `Shape`'s externally-tagged wire: unit variants are a bare kebab word,
 * `GroupBy(String)` is `{"group-by": "<label>"}`. */
export const layout_wire = (shape, group, name = "given") => ({
	shape: shape === "group-by" ? { "group-by": group || "" } : shape,
	name,
})

export const shape_of = (layout) =>
	typeof layout?.shape === "string" ? layout.shape : "group-by"
export const group_of = (layout) =>
	typeof layout?.shape === "object" ? (layout.shape["group-by"] ?? "") : ""

// ── honesty — a view that can't lie about its edges ───────────────────────

const count_word = (n) => Number(n ?? 0).toLocaleString()

const KIND_PLURAL = {
	image: "images",
	video: "videos",
	audio: "audio files",
	document: "documents",
	other: "other files",
}
const ARRIVAL_PLURAL = { drop: "added by hand", ingest: "ingested" }

/**
 * One inventory row, in the corpus's own words — the builder's
 * "before any filter is chosen" line (`docs/kurji.md`'s worked example:
 * "3 people named, 14 events guessed, 61 things that look like
 * invoices"). `kind`/`arrival` rows are probed one at a time against the
 * record under edit (media resolves both alone, no lanli round trip);
 * `label`/`person`/`event` rows ride in pre-counted off `GET
 * /lanli/vocabulary` (`ViewBuilder.svelte`'s `load_inventory`) — same
 * `{filter, count}` shape, same rendering, one fewer round trip each.
 */
export const inventory_line = (filter, count) => {
	const n = count_word(count)
	if (filter?.type === "kind") return `${n} ${KIND_PLURAL[filter.value] ?? filter.value}`
	if (filter?.type === "arrival") return `${n} ${ARRIVAL_PLURAL[filter.value] ?? filter.value}`
	return `${n} — ${filter_label(filter)}`
}

/** `GET /kurji/views/{id}`'s `count`: `null`, not `0`, when a meaning
 * filter couldn't be resolved — never rendered as a zero
 * (`docs/kurji.md`, "What must not happen"). */
export const count_label = (count) =>
	count == null
		? "Can't count this one yet — it needs the librarian, and it isn't answering."
		: `${count_word(count)} ${count === 1 ? "thing" : "things"}`

/** The one quiet line a built view carries: `{in, close}` →
 * "212 in, 9 more look close." (`docs/kurji.md`, "Honesty"). `in: null`
 * is the same honest-absent as a null count; `close` of 0 drops its own
 * clause rather than saying "0 more". */
export const edge_line = (edge) => {
	if (!edge || edge.in == null) return "Can't tell what's close yet."
	const close = edge.close ?? 0
	return close > 0
		? `${count_word(edge.in)} in, ${count_word(close)} more look close.`
		: `${count_word(edge.in)} in.`
}

/** A fence refusal's own sentence, as given — never translated into a
 * dialog (`docs/kurji.md`'s brief: "show that sentence as it is given").
 * `fetchE` rejects with `"<status> <body>"`; this drops the leading code,
 * the one thing about the wire that isn't the sentence itself. Covers the
 * rare "the view itself is gone" rejection — the ordinary per-id refusal
 * comes back as a 200, see `fence_refusals` below. */
export const refusal_sentence = (err) => String(err ?? "").replace(/^\d{3}\s*/, "")

/**
 * `POST /kurji/views/{id}/fence`'s answer is always 200 for a live view —
 * a drop-in that can't be made true is one entry in `refused`, never a
 * thrown error (`slepau/kurji/src/views.rs`'s `views_fence`: "refuses one
 * sentence at a time, never a silent no-op"). This is that sentence,
 * ready for a notification, one per refused id.
 */
export const fence_refusals = (result) => (result?.refused ?? []).map((r) => r.why)

// ── the debounce every stacking filter needs ──────────────────────────────

/**
 * The `store.js` coalescing idiom (`VIEWS_COALESCE_MS`/`maybe_request_views`),
 * generalized: lead with the first call, fold a burst into one trailing
 * call. A keystroke must not become a request (the brief's own words) —
 * every filter edit runs through one of these before it reaches the wire.
 */
export const debounce_trailing = (fn, ms) => {
	let timer
	let pending
	const wrapped = (...args) => {
		if (timer) {
			pending = args
			return
		}
		fn(...args)
		timer = setTimeout(() => {
			timer = undefined
			if (pending) {
				const next = pending
				pending = undefined
				wrapped(...next)
			}
		}, ms)
	}
	wrapped.cancel = () => {
		clearTimeout(timer)
		timer = undefined
		pending = undefined
	}
	return wrapped
}

// ── rendering a built view — the grid's grouping ──────────────────────────

/** `layout.shape` groups its members for section headers; `flat` (and any
 * shape this module doesn't otherwise section) just lists them. Mirrors
 * `All.svelte`'s own timeline grouping (`make_t_items`), off `taken.ts` —
 * a view can hold undated members the timeline never shows, so those land
 * in one "Undated" tail instead of being dropped. */
export const by_date_sections = (medias = []) => {
	const out = []
	let last_month
	const dated = medias.filter((m) => m?.taken?.ts)
	const undated = medias.filter((m) => !m?.taken?.ts)
	for (const media of dated) {
		const month = new Date(media.taken.ts * 1000).toLocaleDateString(undefined, {
			month: "long",
			year: "numeric",
		})
		if (month !== last_month) {
			out.push({ key: `m:${month}`, month })
			last_month = month
		}
		out.push({ key: media.id, media })
	}
	if (undated.length) {
		out.push({ key: "m:undated", month: "Undated" })
		for (const media of undated) out.push({ key: media.id, media })
	}
	return out
}

export const flat_sections = (medias = []) => medias.map((media) => ({ key: media.id, media }))

/** Which sectioning a layout wants — the view page's one branch. */
export const sections_of = (layout, medias) =>
	shape_of(layout) === "by-date" ? by_date_sections(medias) : flat_sections(medias)

// ── the doors (`CONTRACT-views.md`) ───────────────────────────────────────

export const list_views = async () => {
	const { fetchE } = await net()
	return fetchE("/kurji/views").then((v) => v.json())
}
export const get_view = async (id) => {
	const { fetchE } = await net()
	return fetchE(`/kurji/views/${id}`).then((v) => v.json())
}

export const create_view = async ({ name, membership, layout }) => {
	const { fetchJson } = await net()
	return fetchJson("/kurji/views", { body: { name, membership, layout } }).then((v) => v.json())
}

export const patch_view = async (id, patch) => {
	const { fetchJson } = await net()
	return fetchJson(`/kurji/views/${id}`, { method: "PATCH", body: patch }).then((v) => v.json())
}

export const delete_view = async (id) => {
	const { fetchE } = await net()
	return fetchE(`/kurji/views/${id}`, { method: "DELETE" })
}

/**
 * `POST /kurji/views/{id}/fence` `{in?: [id], out?: [id]}` — the two
 * verbs, always available (`CONTRACT-views.md`, "The fence, precisely").
 * Landing from agent C1 the same wave this was built; the shape here is
 * the ratified contract's, not yet read off the running door.
 */
export const fence_view = async (id, { in: in_ids, out: out_ids } = {}) => {
	const { fetchJson } = await net()
	return fetchJson(`/kurji/views/${id}/fence`, {
		body: { ...(in_ids?.length ? { in: in_ids } : {}), ...(out_ids?.length ? { out: out_ids } : {}) },
	}).then((v) => v.json())
}

/**
 * `GET /kurji/views/{id}/edge` — the near-misses, for the builder alone
 * (`docs/kurji.md`: "there is no separate review room"). Same shape as
 * `fence_view` above: ratified, not yet confirmed against a running door.
 */
export const edge_of = async (id) => {
	const { fetchE } = await net()
	return fetchE(`/kurji/views/${id}/edge`).then((v) => v.json())
}
