/**
 * **The marks are drawn, never typed.** The transport was `⏮ ⏸ ▶ ⏭ ✕`, which
 * this machine draws as orange emoji blocks, and the `＋` (U+FF0B) beside
 * "playlist" drew as nothing at all — a glyph belongs to the reader's font,
 * not to us (kurji's ✎ learned it first, `apps/kurji/Tabs.svelte`). So every
 * mark here is drawn in `currentColor` and takes its ink, and its box, from
 * the button that holds it.
 *
 * The transport's paths fill their 16×16 box rather than sitting in the middle
 * of it as the bootstrap grid's do: at a strip's size a glyph that uses half
 * the square reads as a speck in a circle, which is the whole reason the first
 * pass of rilti's bar looked like four dots.
 *
 * One file, because the bar's play/pause and a card's ▶ are the same mark (the
 * album's ▶ and the transport's are one press apart), and the sleeve's meter
 * and the track list's meter are one mark too.
 */

/** ▶ — play. */
export const PLAY =
	"M4.3 3.02c0-.79.86-1.28 1.54-.88l8.32 5.03a1.03 1.03 0 0 1 0 1.76l-8.32 5.03c-.68.4-1.54-.09-1.54-.88V3.02z";
/** ⏸ — pause. */
export const PAUSE = "M4.4 3.2h2.7v9.6H4.4zm4.5 0h2.7v9.6H8.9z";
/** ⏮ — previous. */
export const BACK = "M3.2 3.3h2.2v9.4H3.2V3.3zM10.4 3.2 5.7 8l4.7 4.8z";
/** ⏭ — next. */
export const FORWARD = "M12.8 3.3h-2.2v9.4h2.2V3.3zM5.6 3.2 10.3 8l-4.7 4.8z";
/** ⏹ — stop. */
export const STOP =
	"M4.1 4.6c0-.28.22-.5.5-.5h6.8c.28 0 .5.22.5.5v6.8c0 .28-.22.5-.5.5H4.6a.5.5 0 0 1-.5-.5V4.6z";
/** ＋ — make a playlist from this album. */
export const PLUS =
	"M8 2a.5.5 0 0 1 .5.5v5h5a.5.5 0 0 1 0 1h-5v5a.5.5 0 0 1-1 0v-5h-5a.5.5 0 0 1 0-1h5v-5A.5.5 0 0 1 8 2z";
/** ↑ — move a track up a list. */
export const UP =
	"M7.646 2.646a.5.5 0 0 1 .708 0l5 5a.5.5 0 0 1-.708.708L8.5 4.207V13.5a.5.5 0 0 1-1 0V4.207L3.354 8.354a.5.5 0 1 1-.708-.708l5-5z";
/** ↓ — move a track down a list. */
export const DOWN =
	"M8.5 2.5a.5.5 0 0 0-1 0v9.293L3.354 7.646a.5.5 0 1 0-.708.708l5 5a.5.5 0 0 0 .708 0l5-5a.5.5 0 0 0-.708-.708L8.5 11.793V2.5z";
/** ✕ — take it off. */
export const CROSS =
	"M1.293 1.293a1 1 0 0 1 1.414 0L8 5.586l5.293-5.293a1 1 0 0 1 1.414 1.414L9.414 8l5.293 5.293a1 1 0 0 1-1.414 1.414L8 9.414l-5.293 5.293a1 1 0 0 1-1.414-1.414L6.586 8 1.293 2.707a1 1 0 0 1 0-1.414z";
/** ‹ — the drill's way up: a chevron band pointing at the level it goes back
 *  to. `←` and `‹` were never glyphs to trust either, and the first pass of
 *  this one pointed the wrong way, which a picture of the drill said at once. */
export const CHEVRON = "M10.4 1.9 5 8l5.4 6.1L12 12.7 7.7 8 12 3.3z";
/** A record with no picture: the groove, the hole, in a hairline of ink rather
 *  than a disc. An album with no picture is still an album, so it gets a sleeve
 *  that was chosen to be plain, not a broken image box. */
export const DISC_OUT =
	"M8 1.6a6.4 6.4 0 1 0 0 12.8A6.4 6.4 0 0 0 8 1.6zm0 1.1a5.3 5.3 0 1 1 0 10.6A5.3 5.3 0 0 1 8 2.7z";
/** …and the hole in it. */
export const DISC_HOLE = "M8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4z";
/** A screen's own mark: a frame with a stand, the shape `docs/vidni.md` draws. */
export const SCREEN = "M2.2 3.1h11.6v7.2H2.2zM3.4 4.3v4.8h9.2V4.3zm5.9 7.2h1.5l.8 1.4H4.4l.8-1.4h1.5z";
/** **A hand's own mark** — the body you are holding: a tall device, its own
 *  window, a chin below it, on `SCREEN`'s grid and its opposite in shape (a
 *  screen is wide and stands on a foot; a hand is narrow and held). It is
 *  drawn as a ring, not a silhouette, so the window is the same ink as the
 *  frame at a row's size — two subpaths, opposite winding (the outer clockwise,
 *  the window counter-clockwise), because a fill's hole is the winding's.
 *
 *  **The palm it replaced read as a blob.** Five subpaths of fingers and a
 *  thumb melt together at 16 px, and the mark is drawn at 0.32 — the owner,
 *  2026-11-29: *"that hand icon is ugly"*. A device needs one shape at this
 *  size, and the words beside it ("This device") already say whose it is. */
export const HAND =
	"M7 1.6h2a1.6 1.6 0 0 1 1.6 1.6v9.6a1.6 1.6 0 0 1-1.6 1.6H7a1.6 1.6 0 0 1-1.6-1.6V3.2A1.6 1.6 0 0 1 7 1.6zM6.5 3.7v6.6a.5.5 0 0 0 .5.5h2a.5.5 0 0 0 .5-.5V3.7a.5.5 0 0 0-.5-.5H7a.5.5 0 0 0-.5.5z";
/** The mark on the sleeve that is on: three bars, the level meter. */
export const HEARD = "M2.4 7.2h2.2v6.4H2.4V7.2zm5-5h2.2v11.4H7.4V2.2zm5 6.6h2.2v4.8h-2.2V8.8z";
/** ⋯ — a row's own verbs (`Menu.svelte`): three dots on the 16×16 grid,
 *  `r = 1.1`, so the mark reads at a row's size without becoming a texture. */
export const MORE =
	"M3.1 8a1.1 1.1 0 1 1 2.2 0 1.1 1.1 0 0 1-2.2 0zm3.8 0a1.1 1.1 0 1 1 2.2 0 1.1 1.1 0 0 1-2.2 0zm3.8 0a1.1 1.1 0 1 1 2.2 0 1.1 1.1 0 0 1-2.2 0z";
/** ≡ — *Playlists*' own mark (`docs/ui/rilti.md` §3): three 1.6px bars, so the
 *  places row says which room of the three this is without a word doing it. */
export const LIST = "M3 3.4h10v1.6H3zm0 3.8h10v1.6H3zm0 3.8h10v1.6H3z";
/** ✓ — the picker's tick. A glyph the reader's font owns, so it is drawn: a
 *  stroke, round caps, 2px, on the same 16×16 grid as the rest. */
export const TICK = "M3.6 8.4 6.4 11.2 12.4 4.4";
/** ⌕ — the search field's mark (`docs/ui/rilti.md` §3's four): a circle and a
 *  handle, **stroked, not filled** — a lens is a line, and the field draws it
 *  with `fill="none" stroke="currentColor"`. The circle is closed so the
 *  stroke comes back to its own start; the handle is the design's own two
 *  points. */
export const SEARCH = "M8 2.6a4.6 4.6 0 1 0 0 9.2 4.6 4.6 0 0 0 0-9.2zM11 11l3 3";
