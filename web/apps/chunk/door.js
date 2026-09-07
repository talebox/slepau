/**
 * What the guest door can resolve in place (`@comps/Resolve.svelte`): a
 * note as a card, a media as a tile — through seams only this door dials
 * (`./inline.js`, media's `inline.js`), never the islands' `island.js`,
 * which the shell dials for the same views. Imported by the door's entries
 * (`home.js`, `preview.js`) and nothing the island shares: an `import()`
 * from `store.js` or `base.js` would ride into the shell's bundle too, and a
 * seam two targets dial is one bundle with its stylesheet in one of their
 * folders (`@utils/resolve`, `INLINE`).
 */
import { provide_inline } from "@utils/resolve"

provide_inline({
	chunk: () => import("./inline.js"),
	media: () => import("../media/inline.js"),
})
