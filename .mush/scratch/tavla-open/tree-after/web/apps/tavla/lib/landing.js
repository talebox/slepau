/**
 * **A link's landing** — the one message a boot owes the address bar.
 *
 * A message's universal link resolves through the door to
 * `/app/tavla?c=<chat>&n=<key>` (`slepau/talebox/src/web/resolve.rs`,
 * `ends.rs::get_message`), and the shell opens on that chat with the key
 * riding the bar. This is the read that turns it into a jump:
 * `lib/link.js::node_in` reads the `n=` leg and `room_in` the `c=` leg — the
 * same rule a room is read by — and `lib/jump.js::to_node` is *the* seam that
 * lands the eye on a node key, the reply bar's own call and never a second
 * jump.
 *
 * **The key rides its room.** A message belongs to one chat, so a landing
 * needs both legs: an `n=` with no `c=` — another island's query that means
 * something else by `n`, or a bare key — opens no chat and so jumps nowhere.
 * `node_in`'s own shape refusal is the other half: a value the box never
 * mints is nobody's message either way.
 *
 * **Once.** A boot owes one landing, and a landing is an instant, not a state
 * the log re-asks for on every redraw: the caller keeps the guard (`jumped`)
 * and this only ever asks `jump` the first time there is something to land
 * on.
 *
 * **The chat has to be open first** (`drawn`: the log has drawn a first row).
 * The target may not be in the tail it opened on, and `to_node`'s `open`
 * (`store/views.js::open_window`) asks the box for the page around the key —
 * but that ask needs a room and a socket, so the landing waits for the room
 * to draw. A key nothing draws still does nothing and says nothing: that is
 * `to_node`'s own rule, and a refusal is the store's own sentence
 * (`store/errors.js`), never a jump to a wrong message to look responsive.
 *
 * Pure and DOM-free (`landing.test.js`): the search, the jump, the opener and
 * the expander are all handed in.
 */
import { node_in, room_in } from "./link.js"

export function land_link({ search = "", drawn = 0, jumped = false, jump, open, expand } = {}) {
	if (jumped || !drawn) return false
	const key = node_in(search)
	if (!key || !room_in(search)) return false
	jump(key, { open, expand })
	return true
}
