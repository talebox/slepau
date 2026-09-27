/**
 * Where a media record lives from the browser's side, and the three keys the
 * transcript asks it for.
 *
 * A record's own route (`types::Attachment::url`, what a view hands us) is the
 * bytes; everything the band shows is a *version* of them, and every version
 * named here is one the box pre-warms (`docs/kurji_planner.md`), so a message
 * that renders never queues a cold build.
 *
 * The kind→key rule itself is `@utils/media`'s `poster_q` and is not restated
 * here: what this file owns is the *box* a picture is drawn in — the tray's
 * 1.9rem chip, an album tile, or the one picture that is the message.
 */

/** The route that serves a record. */
export const media_url = (id) => `/kurji/${id}`

/** The bytes the uploader sent. The one door that still animates: kurji's
 *  derived rasters are frame 0 (`convert.rs`'s ImageMagick selector), so a
 *  gif's animation only exists in the original — and `raw` skips the planner
 *  entirely, which is also why it is the `HEAD` the kind door knocks on. */
export const raw_url = (url) => `${url}?raw=true`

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
