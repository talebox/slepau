/**
 * The Attic's walking logic — paths, crumbs, pages — kept out of the
 * component so `node --test` can hold it without a DOM.
 *
 * The Attic (docs/anchor.md, M2b/wave 2d) is the media island's utility
 * room: provenance and recovery. The files brought over from your
 * machines, browsed as the folders they came in — "which machine did
 * this come from", "grep the dead laptop's tree". Read-only —
 * originals, plus on-demand thumbnails.
 *
 * The server side (media's tree doors):
 * - `GET /kurji/tree/{id}` — stat; `{id}` a quint or `root`
 * - `GET /kurji/tree/{id}/list?after=&limit=` — one page, sorted by name;
 *   `after` is the last name of the previous page
 * - `GET /kurji/tree/{id}/lookup?name=` — one child
 * - `GET /kurji/blob/{64hex}` — the original bytes
 * - `GET /kurji/blob/{64hex}/thumb?max=` — a small look at them, derived
 *   on the first ask and cached; `204` when the kind has no thumb.
 *   `max` is how wide the look is wanted — a grid asks for its own size
 *
 * Dependency- and DOM-free, like `file_icons.js` (the failure sentences
 * come from `views.js`, itself plain — the distinction must be spelled
 * once, not here).
 */
import { load_line, load_state } from "./views.js"

/** One page of a listing — a comfortable phone screenful times a few,
 * so a 100k-file folder is a few hundred taps of "Show more", not one
 * DOM-killing swap. The server caps pages at 10k anyway. */
export const PAGE = 500

/** The route's splat → the folder names it walks, root-relative. */
export const segments_of = (splat) => (splat ?? "").split("/").filter(Boolean)

/**
 * The rooms the walk actually opens: the attic's home *is* the hosts
 * room — `hosts/` is mount plumbing, not a place a person stands — so
 * an empty walk lists it, and the home shows machines, not a folder
 * named "hosts".
 */
export const doors_of = (segments = []) =>
	segments.length ? segments : ["hosts"]

/** The tool's route. Every link built here points at it; `/machines`
 * stays alive as an alias for old links (the route defs live in
 * Index.svelte). */
export const ATTIC_PATH = "/attic"

/**
 * The app-relative path for a walk — `at()` wraps it into a real href.
 * Each name is one URI segment, encoded (names are the filesystem's,
 * spaces and `#` included; the router decodes per segment on the way in).
 */
export const attic_path = (segments = []) =>
	ATTIC_PATH + segments.map((s) => "/" + encodeURIComponent(s)).join("")

/**
 * The breadcrumb trail for a walk: the room itself, then every folder
 * down to the current one. `path` is app-relative (feed it to `at()`).
 * The `hosts/` segment never becomes a crumb — it's plumbing, and the
 * Attic's own crumb already lands on the machines (see `doors_of`).
 */
export const crumbs_of = (segments = []) => [
	{ name: "Attic", path: attic_path([]) },
	...segments
		.map((name, i) => ({
			name,
			path: attic_path(segments.slice(0, i + 1)),
		}))
		.filter((_, i) => !(i === 0 && segments[0] === "hosts")),
]

/**
 * The crumb line, folded: a deep walk is mostly corridor, and eight
 * crumbs of `home / rubend / Documents` say nothing worth their width.
 * Past `max` crumbs the middle folds into one `…` (tap it to unfold —
 * the component's affair); the root and the last two always show.
 */
export const crumbs_shown = (crumbs = [], max = 4) =>
	crumbs.length <= max
		? crumbs
		: [crumbs[0], { name: "…", path: "…", gap: true }, ...crumbs.slice(-2)]

/**
 * The corridor rule, folded into the rows: the server names each dir
 * row's lone-subfolder chain up front (`entry.tail`, hops of
 * `{name, id}`), so one row walks straight past the hallways to the
 * first room where a choice exists. These three read that fold.
 */

/** Where a dir row's link walks: through its corridor, to its end. */
export const walk_of = (segments = [], entry) => [
	...segments,
	entry.name,
	...(entry.tail ?? []).map((h) => h.name),
]

/** The corridor as a row shows it: short chains whole, long ones pinched
 * to `… › last` — the full walk stays a hover away (`dir_title`). */
export const tail_shown = (tail = [], max = 2) => {
	const names = tail.map((h) => h.name)
	return names.length <= max ? names : ["…", names[names.length - 1]]
}

/** The whole walk, for those who ask: the row's hover title. */
export const dir_title = (entry) =>
	[entry.name, ...(entry.tail ?? []).map((h) => h.name)].join("/")

/**
 * What a row calls itself. Folders straight under `hosts/` are whole
 * machines, so they say where the files came from — "from anna-laptop" —
 * instead of reading like just another folder.
 */
export const row_label = (segments = [], name) =>
	segments.length === 1 && segments[0] === "hosts" ? `from ${name}` : name

/** The list call that continues what's shown: resume past the last name. */
export const next_query = (entries = [], limit = PAGE) => ({
	...(entries.length ? { after: entries[entries.length - 1].name } : {}),
	limit,
})

/** Fold one server page into what's shown. */
export const apply_page = (entries = [], page = {}) => ({
	entries: [...entries, ...(page.entries ?? [])],
	more: !!page.more,
})

// ── a walk that failed ────────────────────────────────────────────────────
// The doors answer a miss with their own bare "Nothing there." (404) —
// whether an entry exists is its owner's business — and a route that names
// no entry will name no entry however often it is asked. That is the one
// refusal with no retry in it: a button that provably cannot change the
// answer is a lie with a button on it (K17, `docs/ui/audit_kurji.md`).
// Everything else is `views.js`'s refused read — a paced door (429 is
// ordinary weather), a 5xx, a transport failure — where the folder is
// still the person's and the retry is the one thing that can prove it.

/** The room's own words where the door's bare 404 used to show: the walk
 * names a folder the tree no longer has (a folder is unlinked or moved,
 * `canon.rs`'s own verbs — the crumb line above still walks home). */
export const WALK_GONE = "This folder is gone — it may have been moved or removed."

/**
 * A failed walk, ready for the screen: `{line, retry}`.
 *
 * `retry` is only true where asking again can change the answer — a
 * refused door, never a 404 (`views.js`'s `load_state` is the one place
 * that distinction is read). `segments` is the route's own walk, so the
 * refusal can name its noun (`attic.js` must not import the component's
 * notion of "home"; an empty walk is the attic itself). Pure, so
 * `attic.test.js` holds it.
 */
export function walk_failure(err, segments = []) {
	if (load_state(err) === "gone") return { line: WALK_GONE, retry: false }
	const what = segments.length ? "this folder" : "the attic"
	return { line: load_line(what, err), retry: true }
}

// What a browser can honestly show from raw bytes. The blob door serves
// `application/octet-stream`, which `<img>`/`<video>`/`<audio>` sniff past —
// but a new tab won't render, so anything not listed here is a download.
// svg sits with text on purpose: as an <img> it would need its real mime.
const PREVIEW_EXT = {
	image: ["jpg", "jpeg", "png", "gif", "webp", "avif", "bmp", "ico"],
	video: ["mp4", "m4v", "webm", "mov", "ogv"],
	audio: ["mp3", "m4a", "aac", "flac", "ogg", "opus", "wav"],
	text: [
		"txt", "md", "log", "csv", "json", "xml", "svg", "yaml", "yml",
		"toml", "ini", "conf", "cfg", "sh", "nu", "py", "rs", "js", "ts",
		"css", "html", "svelte",
	],
}

const ext_of = (name) => /\.([a-z0-9]+)$/i.exec(name ?? "")?.[1]?.toLowerCase()

/** How a file previews inline — "image" | "video" | "audio" | "text" —
 * or `null`: the browser can only download it. */
export function preview_kind(name) {
	const ext = ext_of(name)
	if (!ext) return null
	for (const [kind, list] of Object.entries(PREVIEW_EXT))
		if (list.includes(ext)) return kind
	return null
}

/** The look a dense grid asks for: the planner's bottom rung, ~125px on
 * the long side. A 40px row and a 46px cell were each holding a 500²
 * raster decoded for as long as the grid was on screen — up to 60× the
 * pixels they paint, dozens at a time. Big enough for a retina cell,
 * and the door snaps anything else to a rung anyway (`attic::
 * thumb_version`). */
export const THUMB_SMALL = 125

/** The thumb door, by content hash — derived server-side on first ask,
 * cached after; a `204` means "no thumb", and the `<img>`'s error event
 * is the glyph's cue. `max` is how wide the look is wanted (see
 * [THUMB_SMALL]); without it the door answers the browse flow's own
 * 500², which is what its 170–270px rows actually paint. */
export const thumb_href = (e, max) =>
	`/kurji/blob/${e.blake3}/thumb${max ? `?max=${max}` : ""}`

// What the thumb door will actually try: image and video kinds —
// including svg and the camera formats a browser can't show raw (heic,
// tiff, the raws), which is exactly what an attic holds and the
// server-side converters exist for. Everything else keeps its glyph
// without ever making a request.
const THUMB_EXT = [
	...PREVIEW_EXT.image,
	...PREVIEW_EXT.video,
	"svg", "heic", "heif", "tif", "tiff", "cr2", "nef", "arw", "dng",
]

/** Should a row ask for a thumb at all? A file with bytes here, of a
 * kind the door thumbs — never dirs, links or placeholders. */
export const wants_thumb = (entry) =>
	entry?.kind === "file" && !!entry.blake3 && THUMB_EXT.includes(ext_of(entry.name))

/** The row's glyph. Folders and links have their own; files go by what
 * they'd preview as. */
export function row_emoji(entry) {
	if (entry.kind === "dir") return "📁"
	if (entry.kind === "symlink") return "🔗"
	switch (preview_kind(entry.name)) {
		case "image": return "🖼️"
		case "video": return "🎬"
		case "audio": return "🎵"
		case "text": return "📄"
		default: return "📦"
	}
}

/**
 * A file's date, short: month + day, plus the year once it isn't this
 * one. `mtime` is nanoseconds since epoch, as the source machine said.
 */
export function pretty_mtime(ns, locale = undefined, now = new Date()) {
	if (!ns) return ""
	const d = new Date(ns / 1e6)
	const opts =
		d.getFullYear() === now.getFullYear()
			? { month: "short", day: "numeric" }
			: { year: "numeric", month: "short", day: "numeric" }
	return d.toLocaleDateString(locale, opts)
}

/** How many times a cell asks again after a "come back" before it shows
 * its glyph for now — and how long each wait is, our own backoff grown off
 * the door's `Retry-After`: 2s, 4s, 8s … capped at 20s, ~90s of asking in
 * all. The door's eta predicts one build, not the queue in front of it,
 * and the queue is a few cells a second — a two-hundred-cell window can
 * take a minute or two to drain, so a retry or two would strand most of
 * it. Never baked — `no_thumb` stays for a real `204` only: the cell
 * claims nothing about the file, and a fresh mount of the view asks again. */
export const THUMB_PROBES = 8

export const thumb_wait_ms = (header, probe) => {
	const secs = Number(header)
	const door = Number.isFinite(secs) && secs > 0 ? secs * 1000 : 2000
	return Math.min(20_000, Math.max(1000, door * 2 ** (probe - 1)))
}

/**
 * The `<img>` asked for its thumb and got nothing. An `<img>` cannot read a
 * status or a header, so this is the one caller that can: a small `fetch`
 * tells a real `204` ("this file has no thumb") from a `202` ("building,
 * come back in N") — and when the build lands, the same request brings the
 * bytes, so the element paints them from an object URL with no second ask.
 *
 * Never on the warm path: a built thumb arrives as `200` and no `error`
 * fires, so there is no HEAD and no probe per cell (the rule
 * `Media.svelte`'s grid comment states). It does fire for a request the
 * browser cut (scrolled away mid-build): the probe finds the artifact and
 * paints it.
 *
 * `opts` injects `fetch`, `sleep` and `make_url` for tests; the defaults
 * are the browser's own. Returns what the door said, so the caller can
 * mark its cell: `"ready"` (the picture is on its way to the element),
 * `"none"` (a real `204` — bake it into the page session's no-thumb set),
 * `"waiting"` (out of probes: show the glyph *for now*) or `"failed"`
 * (the probe itself couldn't reach the door).
 */
export async function thumb_missed(event, opts = {}) {
	const img = event?.target
	const href = img?.src ?? img?.getAttribute?.("src")
	if (!href) return "failed"
	const fetch_impl = opts.fetch ?? fetch
	const sleep =
		opts.sleep ?? ((ms) => new Promise((yes) => setTimeout(yes, ms)))
	const make_url = opts.make_url ?? ((blob) => URL.createObjectURL(blob))
	// A failed image paints the browser's broken-image mark (or its alt
	// text) — not what "still coming" looks like. Hide while we find out
	// which nothing this is; a `ready` un-hides with the picture on it.
	if (img?.style) img.style.visibility = "hidden"
	for (let probe = 1; probe <= THUMB_PROBES; probe++) {
		// The cell can leave the document between probes (a walk, a facet
		// switch): stop asking — the build is queued anyway and the next
		// visitor gets it free. (Svelte reuses elements by key, so a
		// re-render of the same cell does not detach it.)
		if (img.isConnected === false) return "waiting"
		let r
		try {
			r = await fetch_impl(href)
		} catch {
			return "failed"
		}
		if (r.status === 204) return "none"
		if (r.status === 202) {
			if (probe === THUMB_PROBES) return "waiting"
			await sleep(thumb_wait_ms(r.headers.get("retry-after"), probe))
			continue
		}
		if (!r.ok) return "failed"
		try {
			img.src = make_url(await r.blob())
			if (img.style) img.style.visibility = ""
			return "ready"
		} catch {
			return "failed"
		}
	}
	return "waiting"
}
