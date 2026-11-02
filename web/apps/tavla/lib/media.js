/**
 * Where a media record lives from the browser's side, and the three keys the
 * transcript asks it for.
 *
 * A record's own route (`types::Attachment::url`, what a view hands us) is the
 * bytes; everything the band shows is a *version* of them, and every version
 * named here is one the box pre-warms (`docs/kurji_planner.md`), so a message
 * that renders never queues a cold build. A *tray* can, though: a chip asks
 * `thumb_url` the moment the upload lands, before the ingest's own background
 * pre-warm (`docs/kurji_planner.md`) has built it — the `202` the chip's wait
 * is for (`@utils/derives`, `FileChips.svelte`).
 *
 * The kind→key rule itself is `@utils/media`'s `poster_q` and is not restated
 * here: what this file owns is the *box* a picture is drawn in — the tray's
 * 1.9rem chip, an album tile, or the one picture that is the message.
 */

import { record_id } from "../../../common/utils/record.js"

/**
 * The route that serves a record. */
export const media_url = (id) => `/kurji/${id}`

/** **The record a picture's src names** — the inverse of `media_url`, and the
 *  rule for *which* pictures kurji's stage can walk (`lib/open_pictures.js`).
 *  A picture is drawn with a *version* of the bytes and opened on the record
 *  itself, so every key above answers the same id: `/kurji/abc`,
 *  `/kurji/abc?type=image/webp&max=500_2` and `/kurji/abc?raw=true` are all
 *  `abc`. Anything kurji does not serve is `null` — a chart the box rendered
 *  into `/tavla/charts/<file>.svg` before charts were records, a foreign
 *  hotlink, a blob still uploading are none of them records, and a stage that
 *  offered to walk them would be offering a black screen. (A chart made since
 *  *is* one — the box keeps it in kurji like a picture, `tools/gen_chart.rs` —
 *  and `chart_svg_url` below is where that shows.)
 *
 *  The parse is `common/utils/record.js`'s — one rule for the whole client, the
 *  same one `@stores/sound` keeps a record's `id` by. (Imported by its path and
 *  not as `@utils/record`, because this file's cells are read by `node --test`,
 *  which knows no aliases.) It was spelled here first, when a picture's route
 *  was the only one and a shared module could not hold it; re-exported so this
 *  file's importers (and its cells) still ask it here. */
export { record_id }

/** The bytes the uploader sent. The one door that still animates: kurji's
 *  derived rasters are frame 0 (`convert.rs`'s ImageMagick selector), so a
 *  gif's animation only exists in the original — and `raw` skips the planner
 *  entirely, which is also why it is the `HEAD` the kind door knocks on. */
export const raw_url = (url) => `${url}?raw=true`

/** **The SVG a chart is showing**, as the url its own bytes live at — or `null`
 *  for every other picture a message draws.
 *
 *  Two homes, because the box has drawn charts in two. A conversation written
 *  before a chart was a record names `/tavla/charts/<file>.svg`, and that route
 *  *is* the SVG (kurji holds nothing of it: `record_id` answers null). A chart
 *  made since is a record like any other, and **nothing about the record can
 *  say it is a drawing**: kurji's own read of an untyped svg is `text/plain`
 *  (it sniffs magic bytes, and an svg is text), so the *call* that drew it is
 *  what says so — `lib/work.js::chart_ids_of`, the `gen_chart` results in the
 *  message, handed in as `ids`.
 *
 *  The bytes wanted are always the **original** (`raw_url`): the bare route
 *  serves the planner's raster, which is the drawing rendered to a picture and
 *  no longer a drawing. */
export function chart_svg_url(src, ids = new Set()) {
	if ((src ?? "").startsWith("/tavla/charts/") && src.endsWith(".svg")) return src
	const id = record_id(src)
	return id && ids.has(id) ? raw_url(media_url(id)) : null
}

/** The tray chip's thumbnail — the gallery's own key, pre-warmed for every
 *  kind kurji builds a poster for. */
export const thumb_url = (url) => `${url}?type=image/webp&max=500_2`

/** What the one picture that *is* a message asks: the ladder's 1000 rung.
 *
 * The chat column is `$column` = 48rem, so a picture's box is ~700 CSS px at
 * its widest — 1400 device px at DPR 2, whose square is the 1000 rung almost
 * exactly (`plan::Max::Area` is an area bound). One rung up or down is the
 * other two pre-warmed rungs: the 500 is the tiles' own (see `thumb_url`),
 * the 2000 is the stage's. */
export const band_url = (url) => `${url}?type=image/webp&max=1000_2`
