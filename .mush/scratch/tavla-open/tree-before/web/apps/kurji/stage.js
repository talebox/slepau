// The parlor's door to the lightbox: a chat hosts kurji's own deep screen over
// itself, fed the media ids of the message it tapped in — one stage, never a
// second (`Details.svelte` is that stage, black and full-bleed, and ←/→ walks
// the album the tap came from).
//
// Its own file, like `inline.js`, and for the same bundler reason: the shell
// dials `island.js` for the room and chunk's door dials `inline.js` for a
// note's tile, and a seam two targets dial is one bundle whose stylesheet
// lands in one of their folders (`@utils/resolve`, `INLINE`). Only tavla
// dials this one, so it is its own.
export { default as Stage } from "./Details.svelte"
