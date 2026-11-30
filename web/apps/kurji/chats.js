/**
 * **Kurji's own read of tavla's conversation list** — the lightbox's one
 * question for another app: what a chat is called.
 *
 * A tavla claim's id is a conversation id (`slepau/tavla/src/claims.rs` — the
 * sets are per conversation), and the name a chat goes by is the row tavla's
 * drawer draws: `Summary.title`, the viewer-aware one
 * (`conversation::view::list_conversations`). That list rides **tavla's own
 * socket** — `GET /tavla/conversations/{id}` is a 307 to the shell, not a
 * name — so this is the smallest client that opens the one read: a socket of
 * kurji's own against tavla's stream, one subscription to `conversations`,
 * and nothing else. Not tavla's store, which carries a transcript, a turn
 * queue, a composer and a cache no inspector wants (the same ruling as
 * `apps/tavla/lib/library.js`, read the other way round — the owner,
 * 2026-10-09: one app does not drag another's store into its island).
 *
 * **The client is `@stores/one_read`'s** (`one_read.js`): the same machine
 * `library.js` uses against kurji's stream. This file names tavla's resources
 * (`/tavla/stream`, `conversations`) and the row's verdict words.
 *
 * The subscription is **lazy**: the ask goes out when the first "Used by"
 * row needs a name, not when the kurji page boots. A chat that isn't in the
 * member's own list — somebody else's conversation, one deleted since the
 * claim was stated — is `null`, and the row says "a chat you can't see" while
 * keeping its door.
 */
import { one_read, read_row } from "@stores/one_read"
// the row's own patience, the one `place_name` gives every name door
import { NAME_WAIT_MS } from "./viewer.js"

/** The name door's socket: tavla's stream, the one read `conversations`. */
const { rows$ } = one_read({ stream: "/tavla/stream", resource: "conversations" })

/** The row's name for `id`: the string, `null` for a chat that isn't in the
 *  list, `undefined` while the list has not answered. */
function name_in(rows, id) {
	if (!Array.isArray(rows)) return undefined
	const row = rows.find((r) => r?.id === id)
	return row?.title || null
}

/**
 * A chat's name, as the drawer draws it — or `null` when it isn't yours to
 * see. Never a rejection: the lightbox's row must keep its door either way
 * (`viewer.js::place_name` gives the wait).
 *
 * The list this page holds is asked again whenever the chat isn't in it — a
 * chat born after the first read (another tab, another device) is in the
 * box's answer, not in this page's copy, and "a chat you can't see" is a lie
 * about a chat that is yours. That re-ask, its patience and every way out of
 * it are `@stores/one_read::read_row`'s: the shared client is where the
 * unsubscribe-on-timeout fix lives (`one_read.js`), so a name door the tree
 * grows tomorrow gets it too.
 */
export const chat_title = (id) =>
	read_row(rows$, (rows) => name_in(rows, id), { wait_ms: NAME_WAIT_MS, none: null })
