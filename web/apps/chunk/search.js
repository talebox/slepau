/**
 * Chunk's search source for the chrome's overlay (`@utils/search`): the
 * server greps every note you can read (`POST /chunk/search`, a regex with
 * `(?im)` — the same call the old private Ctrl-F made) and the well view it
 * answers with carries the title it extracted. A note whose title it didn't
 * extract is named by its first line, and one with nothing to call it by its
 * id — the overlay shows something you can read back either way.
 *
 * Loaded through `island.js` beside the root, so a member searching
 * "Everything" from kurji pays chunk's bundle once, not on every keystroke.
 */
import { actions } from "./store";
import { first_line } from "@utils/search";

export const search = (query) =>
	actions.chunks.search(query).then((rows) =>
		(Array.isArray(rows) ? rows : []).map((c) => ({
			id: c.id,
			title: c.props?.title || first_line(c.value),
		})),
	);
