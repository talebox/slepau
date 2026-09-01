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
 * - `GET /media/tree/{id}` — stat; `{id}` a quint or `root`
 * - `GET /media/tree/{id}/list?after=&limit=` — one page, sorted by name;
 *   `after` is the last name of the previous page
 * - `GET /media/tree/{id}/lookup?name=` — one child
 * - `GET /media/blob/{64hex}` — the original bytes
 * - `GET /media/blob/{64hex}/thumb` — a small look at them, derived on
 *   the first ask and cached; `204` when the kind has no thumb
 *
 * Dependency- and DOM-free, like `file_icons.js`.
 */

/** One page of a listing — a comfortable phone screenful times a few,
 * so a 100k-file folder is a few hundred taps of "Show more", not one
 * DOM-killing swap. The server caps pages at 10k anyway. */
export const PAGE = 500

/** The route's splat → the folder names it walks, root-relative. */
export const segments_of = (splat) => (splat ?? "").split("/").filter(Boolean)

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
 * The breadcrumb trail for a walk: the tool itself, then every folder
 * down to the current one. `path` is app-relative (feed it to `at()`).
 */
export const crumbs_of = (segments = []) => [
	{ name: "Attic", path: attic_path([]) },
	...segments.map((name, i) => ({
		name,
		path: attic_path(segments.slice(0, i + 1)),
	})),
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
 * The corridor rule: a folder holding exactly one subfolder and nothing
 * else is a corridor, not a room — there is no choice to make in it, so
 * the walk never stops there. Returns the lone child's name (descend!)
 * or null (a real room: files, branches, or an unfinished page — a
 * listing with more to come is never judged by its first page).
 */
export const corridor_of = (entries = [], more = false) =>
	!more && entries.length === 1 && entries[0].kind === "dir"
		? entries[0].name
		: null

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

/** The thumb door, by content hash — derived server-side on first ask,
 * cached after; a `204` means "no thumb", and the `<img>`'s error event
 * is the glyph's cue. */
export const thumb_href = (e) => `/media/blob/${e.blake3}/thumb`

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
