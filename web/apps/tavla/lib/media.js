/**
 * Where a media record lives from the browser's side.
 *
 * Two spellings, both already the system's: a record's own route
 * (`types::Attachment::url`, what a view hands us) and the thumbnail key the
 * gallery asks every record for — `type=image/webp&max=500_2`, pre-warmed
 * for every kind kurji builds a poster for, so a chip never queues a build
 * (`docs/kurji_planner.md`).
 */

/** The route that serves a record. */
export const media_url = (id) => `/kurji/${id}`

/** The thumbnail of a media URL — the gallery's own key. */
export const thumb_url = (url) => `${url}?type=image/webp&max=500_2`
