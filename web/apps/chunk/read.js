/**
 * **Marking a note read** (`docs/notes.md`, "What is new for me"): chunk's own
 * words on the shared read machine (`@stores/read`). The machine — in front,
 * debounced, held/taken, the retry, `stop` — is one, so chunk and tavla cannot
 * disagree about when a read is written; this file only says what *chunk*
 * writes: **the note open in front**, `{chunk, modified}` to `POST /chunk/read`
 * (`store.js::marks`).
 *
 * The stance is unchanged: **a read you did not do is worse than a gear you did
 * not clear.** The mark only moves while the note is open in front
 * (`pages/Edit.svelte`), the window visible and focused, debounced about a
 * second, and on the way out. Hidden, backgrounded or another island in front:
 * nothing is marked. The mark itself is the box's (`views/mark`); this side
 * only ever *says which note it opened*. **Listing is not reading**: a parent
 * that draws its children marks none of them, so opening it no longer raises
 * the mark past every child.
 *
 * Chunk's verdict word is `modified`: it only moves forward, per note, like the
 * box's own read (`slepau/chunk/src/db/mark.rs::DB::read_note`) — a view that
 * lags can never pull the mark backwards.
 */
import { create_marks as machine } from "../../common/stores/read.js"

export { in_front, MARK_DELAY } from "../../common/stores/read.js"

/**
 * The debounced mark, in chunk's nouns. `post({chunk, modified})` is the one
 * way out — `store.js` sends it to `/chunk/read`, a test passes a fake box.
 */
export function create_marks({ post, ...rest } = {}) {
	const marks = machine({
		...rest,
		advances: (was, at) => at > was,
		post: (chunk, modified) => post({ chunk, modified }),
	})

	/** This device opened `chunk` at `modified`, in front. */
	function mark({ chunk, modified } = {}) {
		const at = Number(modified)
		if (!chunk || !Number.isFinite(at)) return
		marks.mark(chunk, at)
	}

	return { ...marks, mark }
}
