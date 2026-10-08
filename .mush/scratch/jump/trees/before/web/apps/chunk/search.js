/**
 * Chunk's search source for the chrome's overlay (`@utils/search`): the
 * server greps every note you can read (`POST /chunk/search`, a regex with
 * `(?im)`) and the well view it answers with carries the title it extracted
 * as a *field* (`props.title`). A row with no title is named by its id — a
 * proquint is a name a person can read back — and nothing here reads a
 * note's text (`docs/notes.md`).
 *
 * Loaded through `island.js` beside the root, so a member searching
 * "Everything" from kurji pays chunk's bundle once, not on every keystroke.
 */
import { actions } from "./store";

export const search = (query) =>
	actions.chunks.search(query).then((rows) =>
		(Array.isArray(rows) ? rows : []).map((c) => ({
			id: c.id,
			// `props.title` is the field; `hit()` shows the id when there is none.
			title: c.props?.title,
		})),
	);
