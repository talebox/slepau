/**
 * Tavla's source for the chrome's overlay (`@utils/search`, loaded through
 * `island.js`): the box's own answer about the caller's conversations,
 * turned into the rows the overlay reads (`lib/rows.js`, pure).
 *
 * **The box does the finding, and the box is the fence.** The ask is the
 * socket one the drawer's own search already makes (`search_chats`,
 * `store.js`) — a value in on the member's socket, `{id, title, snippet,
 * at}` back — and it is member-scoped at the door
 * (`slepau/tavla/src/conversation/view.rs::search` reads
 * `conversations/<member>/` and nothing beside it). So a conversation the
 * caller is not in is not a slow answer; it is not in the answer. One door
 * for both the chrome's search and the drawer's means one matching rule
 * (`common/src/search.rs`) and one count.
 *
 * A socket that never answered is `{ok:false}` (`search_chats`) and so
 * answers `[]` — the overlay renders that as an empty group, the honest
 * thing for a source that is down (`@utils/search::ask`).
 */
import { search_chats } from "./store.js"
import { rows_from } from "./lib/rows.js"

export const search = (query) => search_chats(query).then(({ hits }) => rows_from(hits))
