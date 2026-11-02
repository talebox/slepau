/**
 * **A search answer, turned into the rows the chrome's overlay reads** — the
 * pure half of `search.js`, held by `search_rows.test.js` without a socket.
 *
 * The box's index (`POST /chunk/search` while it can be asked) answers Well
 * views: `props.title` as the title and a `snippet` when the match was in the
 * body — absent on a title-only hit, because the title is the where then.
 *
 * With no box the core answers over the mirror instead
 * (`app/src-tauri/src/http.rs::local_search` → `core::search_cached`): the
 * same title, but no `snippet` — the words it has are the field's ten-line
 * preview, carried as `value`/`body` — and the reply is marked
 * `x-talebox-cached` (`store.js` puts that on the rows as `cached`). So a
 * cached hit gets that preview as its where, and says `from this device`:
 * the row is here because this device kept the note, not because the box's
 * index ranked it (`docs/offline.md`, "Search — the box's index, then ours").
 *
 * Nothing here reads a note's text: the preview is the same field excerpt
 * every card shows (`docs/notes.md`).
 */

/** Raw search rows → the overlay's hits. Never throws on a non-array. */
export const rows_of = (rows) =>
	(Array.isArray(rows) ? rows : []).map((c) => ({
		id: c.id,
		// `props.title` is the field; `hit()` shows the id when there is none.
		title: c.props?.title,
		// The server's excerpt when it framed one. A cached row has none, and
		// the preview it does carry is the words it has — but only the cached
		// row gets that fallback: online a title-only hit is still a title.
		where: c.snippet ?? (c.cached ? c.value ?? c.body : undefined),
		// The answer's own provenance, in the row's second line: the one the
		// person can act on is "this device has it", not a status header.
		when: c.cached ? "from this device" : "",
	}));
