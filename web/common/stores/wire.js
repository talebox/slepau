/**
 * **One door to the box** (`docs/vidni.md` §7.1, §7.2) — the three words the
 * room's two halves say to a socket, and nothing else about it.
 *
 * The room is *state* on `stage/{device}`: a half **reads** a row
 * (`subscribeTo`), **writes** an act and is answered with the row that stands
 * (`send`), and **asks again** when a ping says the answer moved
 * (`maybe_request_update`). That is all either half knows about the wire — no
 * `db`, no socket, no resource table of its own — so the two halves can be run
 * against a box the test keeps in a plain object, with no socket, no port and
 * no page: the room's whole conversation is three calls.
 *
 * **The app backs it** (`apps/chunk/store.js`, the module that owns the chunk
 * socket) with that `db`; a page that imports `@stores/screens` gets that
 * backing through the façade, exactly as it used to get the import. A test
 * backs it with a fake before it drives either half. There is no default: a
 * wire nobody backed throws where it is used, rather than pretending a room
 * that no box is behind — a silent no-op here would be a screen that never
 * echoes and a hand whose presses vanish, and both of those are the bugs this
 * module exists to make *visible*.
 */
let box = null

/** Stand a box behind the wire — the app's `db`, or a test's fake. */
export function back_with(next) {
	box = next ?? null
}

/** The box behind the wire, or a sentence saying nobody is there. */
function door() {
	if (!box) throw new Error("the wire has no box behind it — the app backs it with chunk's db (`apps/chunk/store.js`), a test with its own fake")
	return box
}

/** **A reading** — the subscription store for one resource, in the shape the
 *  socket store hands back (`svelte/store`'s `subscribe`, with the start hook
 *  that asks the box and keeps the answer). */
export const subscribeTo = (resource, opts) => door().subscribeTo(resource, opts)

/** **An act** — write it, and answer with the row that stands (or say why not). */
export const send = (message, on_ok, on_err) => door().send(message, on_ok, on_err)

/** **Ask again** — a ping says this resource moved; the writer of the ping is
 *  the box, so this is not a read anybody may skip. */
export const maybe_request_update = (resource) => door().maybe_request_update(resource)
