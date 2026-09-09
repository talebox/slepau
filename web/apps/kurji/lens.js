/**
 * The lens — **a strip is a lens before it's a filter**: hovering paints
 * its dimension onto the grid, tapping commits (`docs/kurji.md`'s play
 * room, rule 1). Pure, DOM-free, testable.
 *
 * A lens may only paint what the box actually said. The page of records
 * the grid holds carries its own facts — the clocks, the kind, how it
 * arrived — `POST /lanli/colours` says where each one sits against the
 * fixed anchor basis, and one chip's own records come off the counts
 * door's `ids_for`, collected in the same pass as its number so the
 * paint and the pill cannot disagree.
 *
 * **Everything else paints nothing.** In particular *how strongly* a
 * record answers the question is still not on any page — there is no
 * per-record strength on the paged answer, and deriving one here is
 * exactly the invented number this design refuses. No tint beats a fake
 * one; that is item 10's rule applied to the whole rail.
 */
import { kind_of, probe_of } from "../../common/utils/media.js"
import { MIXED_CSS, anchor_css } from "./anchors.js"

/** The eight kinds' hues — one ramp, so the grid reads as one scale. */
export const KIND_HUE = {
	image: 205,
	video: 250,
	audio: 300,
	document: 35,
	text: 145,
	archive: 85,
	code: 20,
	other: 0,
}
const KIND_SAT = { other: 0 }

const EXT_KIND = {
	image: "jpg jpeg png gif webp heic heif avif tif tiff bmp svg cr2 nef dng arw",
	video: "mp4 mkv mov avi webm m4v mts 3gp wmv flv",
	audio: "mp3 flac wav ogg m4a opus aac wma aiff",
	document: "pdf doc docx odt xls xlsx ods ppt pptx odp rtf epub",
	text: "txt md markdown csv json toml yaml yml log ini",
	archive: "zip tar gz tgz bz2 xz 7z rar iso dmg",
	code: "rs py js ts jsx tsx c h cpp hpp java go rb php sh nu swift kt cs css html svelte",
}
const BY_EXT = Object.fromEntries(
	Object.entries(EXT_KIND).flatMap(([kind, exts]) => exts.split(" ").map((e) => [e, kind])),
)

const DOC_MIME =
	/^application\/(pdf|epub\+zip|msword|vnd\.openxmlformats|vnd\.oasis\.opendocument)/
const ARCHIVE_MIME =
	/^application\/(zip|x-tar|gzip|x-bzip2|x-xz|x-7z-compressed|vnd\.rar|x-rar-compressed|x-iso9660-image)$/

/**
 * Which of the eight a record is — the same ladder the box walks
 * (`smuni::rules::kind_of_parts`: probe, then mime, then the name's
 * extension, which is the honest third leg because a magic-byte sniffer
 * sees no mime at all on plain text and code). Mirrored here so the kind
 * lens costs nothing; the *filter* still asks the box.
 */
export function facet_of(media) {
	const probe = probe_of(media)?.kind
	if (probe === "raster" || probe === "raw" || probe === "vector") return "image"
	if (probe === "video" || probe === "audio" || probe === "document") return probe
	const mime = (media?.meta?.type ?? "").toLowerCase()
	if (mime) {
		if (DOC_MIME.test(mime)) return "document"
		if (ARCHIVE_MIME.test(mime)) return "archive"
		const family = mime.split("/")[0]
		if (["image", "video", "audio", "text"].includes(family)) return family
	}
	const name = media?.name ?? ""
	const dot = name.lastIndexOf(".")
	const ext = dot > 0 ? name.slice(dot + 1).toLowerCase() : ""
	if (ext && ext.length <= 9 && BY_EXT[ext]) return BY_EXT[ext]
	// `kind_of` still knows a raster from a vector where the probe spoke
	// and the name didn't; everything it can't place is *other*, never
	// *unclassified*.
	const known = kind_of(media)
	if (known === "raster" || known === "vector") return "image"
	if (["video", "audio", "document"].includes(known)) return known
	return "other"
}

/**
 * One clock's reading for a record, in seconds — or `undefined`, the
 * honest "I don't know when this is from" (item 2). **`mtime` is the
 * machine's word and the record doesn't carry it**, so this build can
 * never read it here: a date lens on that clock paints nothing rather
 * than quietly falling back to another one.
 */
export const clock_ts = (media, clock = "taken") => {
	if (clock === "taken") return media?.taken?.ts > 0 ? media.taken.ts : undefined
	if (clock === "created") return media?.created > 0 ? media.created : undefined
	return undefined
}

/** The visible page's own span on one clock — the ramp is relative to
 * what appears, not to the corpus, so a narrowed question re-reads its
 * own years. */
export function span_of(medias = [], clock = "taken") {
	let lo
	let hi
	for (const m of medias) {
		const t = clock_ts(m, clock)
		if (t == null) continue
		if (lo == null || t < lo) lo = t
		if (hi == null || t > hi) hi = t
	}
	return lo != null && hi > lo ? { lo, hi } : undefined
}

/** Old to new, blue to warm — never red→green, and never a hue that
 * collides with the anchor legend's own reading. */
export const date_css = (ts, span) => {
	if (ts == null || !span) return undefined
	const a = Math.min(1, Math.max(0, (ts - span.lo) / (span.hi - span.lo)))
	return `hsl(${Math.round(220 - a * 195)} 65% 55%)`
}

/** Every lens this build can paint honestly, and what it means. */
export const LENSES = {
	date: "when — old to new, on the clock you picked",
	blank: "what this clock can't place at all",
	kind: "what these files are",
	arrival: "how they got here",
	meaning: "what they're about, on the fixed basis",
	chip: "what this chip would bring",
}

/**
 * One cell's paint. `ctx` carries what the lens needs and the component
 * already has: `{span, clock, colours}` — the visible span, the clock
 * being asked about, and `POST /lanli/colours`'s answer.
 *
 * Answers `{css, dim}`: `css` the wash, `dim` for "not this one". Both
 * absent means **no paint at all**, which is what a lens with nothing
 * honest to say must draw.
 */
export function cell_paint(media, lens, ctx = {}) {
	if (!lens || !media) return {}
	if (lens === "date") {
		const css = date_css(clock_ts(media, ctx.clock), ctx.span)
		return css ? { css } : { dim: true }
	}
	if (lens === "blank") return clock_ts(media, ctx.clock) == null ? { css: MIXED_CSS } : { dim: true }
	if (lens === "kind") {
		const k = facet_of(media)
		return { css: `hsl(${KIND_HUE[k] ?? 0} ${KIND_SAT[k] ?? 60}% 55%)` }
	}
	if (lens === "arrival") {
		const how = media?.arrival?.how
		if (!how) return { dim: true }
		return { css: how === "drop" ? "hsl(150 55% 50%)" : "hsl(255 55% 58%)" }
	}
	if (lens === "meaning") {
		const p = ctx.colours?.get(media.id)
		if (!p) return {}
		return { css: anchor_css(p.anchor, p.purity) ?? MIXED_CSS }
	}
	// A chip's own paint (item 7): the records behind its number, from
	// `ids_for` — the door collects them in the same pass as the number,
	// so the paint and the pill can never disagree. `ctx.ids` absent is
	// "nobody asked, or nobody could answer" and paints **nothing at
	// all**: an empty set here would read as "none of these", which is a
	// different claim and a false one.
	if (lens === "chip") {
		if (!ctx.ids) return {}
		return ctx.ids.has(media.id) ? { css: ctx.tint ?? MIXED_CSS } : { dim: true }
	}
	return {}
}

/** The paint, as an inline style — `--lens` is the wash's colour and
 * `--dim` takes a cell down when the lens has nothing to say about it. */
export const cell_style = (media, lens, ctx) => {
	const { css, dim } = cell_paint(media, lens, ctx)
	if (css) return `--lens:${css};--lens-a:0.55;`
	return dim ? "--dim:1;" : ""
}
