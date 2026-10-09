/**
 * **The notification stack's card registry.** A notification names the view
 * that draws it — `{card: "upload"}` — never the view itself: a shared store
 * that imported a component is what took lane 2 down (`beba0b6d`:
 * `stores/media.ts` → `comps/Upload.svelte`, an unknown extension to the
 * lane's loader), and the same import from `Notifications.svelte` would drag
 * the owning island's whole closure into every island that mounts the stack.
 * The name is resolved here, at render time, against the cards the stacks and
 * islands themselves put in:
 *
 * - a *common* card is registered by the stack that draws it
 *   (`Notifications.svelte`'s own `upload`);
 * - an *island's* card is registered by that island
 *   (`apps/kurji/Index.svelte`'s `ingest`).
 *
 * Nothing serializes a notification (the 2026-09-23 chunk audit, §6), so a
 * name is all the seam needs.
 */
const cards = new Map()

/** Name a renderer: `register_card("upload", Upload)` */
export const register_card = (name, component) => cards.set(name, component)

/** The renderer a notification named, or `undefined` — the plain sentence */
export const card_of = (name) => cards.get(name)
