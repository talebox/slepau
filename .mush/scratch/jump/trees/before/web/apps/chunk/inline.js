// The guest door's seam to a note as a card inside another note's link
// (`@comps/Resolve.svelte`), registered by `./door.js`. Pure js like
// `island.js`, for the same bundler reason — and its own file, not the
// island's: the shell dials `island.js` for the same view, and a seam two
// targets dial is one bundle whose stylesheet lands in one of their folders.
export { default as Inline } from "./comps/InlineNote.svelte"
