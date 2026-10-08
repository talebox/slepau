// The guest door's seam to a media as a tile inside a note's link
// (`@comps/Resolve.svelte`), dialed by chunk's `door.js`. Pure js like
// `island.js`, for the same bundler reason — and its own file, not the
// island's: the shell dials `island.js` for the same view, and a seam two
// targets dial is one bundle whose stylesheet lands in one of their folders.
export { default as Inline } from "./InlineMedia.svelte"
