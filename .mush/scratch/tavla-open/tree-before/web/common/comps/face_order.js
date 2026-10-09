/**
 * **Whose face leads a stack** — the order rule `FaceStack.svelte` draws with,
 * held pure so it has a cell without a browser and can stand wherever the
 * stack stands (`common/comps/` imports no app).
 *
 * The stack reads newest-first: the face of whoever just said something leads
 * it, and the rest stand as the box has them. `last_author` is the newest
 * message's own author (`Summary.last.author`, §3) — a **name**, so the box's
 * own answers leave the order alone: an assistant node is the box's
 * (`ConversationNode::author`), and hers is not a face in the room. The same
 * goes for an empty stack, a name no face wears, and a name already leading —
 * nobody spoke, so nobody moves.
 *
 * Tavla's own rule reads it back through `apps/tavla/lib/rooms.js`, which
 * re-exports this function so its cells and readers are unchanged.
 */
export function spoken_last(faces = [], last_author = "") {
	const who = String(last_author ?? "").trim()
	const at = (Array.isArray(faces) ? faces : []).findIndex((face) => face?.user === who)
	if (!who || at <= 0) return faces
	return [faces[at], ...faces.slice(0, at), ...faces.slice(at + 1)]
}
