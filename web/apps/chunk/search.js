/**
 * Chunk's search source for the chrome's overlay (`@utils/search`): the
 * server greps every note you can read (`POST /chunk/search`) by the
 * household's matching rule — words, every word a word-prefix, case folded
 * (`common/src/search.rs`, mirrored in `@utils/match`) — over the fields a
 * reader sees: the title and the body, never the block. The Well view it
 * answers with carries the title as a *field* (`props.title`) and, when the
 * match was in the body, a one-line excerpt framed around it (`snippet`). A
 * row with no title is named by its id — a proquint is a name a person can
 * read back — and nothing here reads a note's text (`docs/notes.md`).
 *
 * **With no box the answer comes from the mirror**, and `store.js` marks it
 * `cached` off the core's `x-talebox-cached`: `rows_of` gives such a row the
 * ten-line preview the core sends and says so (`search_rows.js`).
 *
 * Loaded through `island.js` beside the root, so a member searching
 * "Everything" from kurji pays chunk's bundle once, not on every keystroke.
 */
import { actions } from "./store";
import { rows_of } from "./search_rows.js";

export const search = (query) => actions.chunks.search(query).then(rows_of);
