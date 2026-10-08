/**
 * chunk's store, faked for the pose fixture only — the real `apps/chunk/store.js`
 * opens a socket and asks a server for a box, neither of which a pose reads.
 * What `History.svelte` and the panel actually touch is here: the resource
 * map the first listing and the live listing come through, and `is_touch$`,
 * **copied verbatim** from the real store (matchMedia's own `hover: none and
 * pointer: coarse`, its `change` the signal), because the pose axis must be
 * the app's own and not the fixture's.
 */
import { writable } from "svelte/store"
import { ID, STEPS, VIEW, VALUE } from "./fixture.js"

const seed = {
	[`chunks/${ID}/history`]: STEPS,
	[`chunks/${ID}`]: VIEW,
	[`chunks/${ID}/value`]: VALUE,
	"views/trash": [],
}
const live = new Map()
const store_for = (resource) => ({
	subscribe(fn) {
		fn(seed[resource])
		if (!live.has(resource)) live.set(resource, new Set())
		live.get(resource).add(fn)
		return () => live.get(resource)?.delete(fn)
	},
})

export const db = {
	subscribeTo: (resource) => store_for(resource),
	subscribeToUser: () => store_for("auth/user"),
	send() {},
	send_promise: () => Promise.resolve(["ok"]),
	maybe_request_views() {},
	maybe_request_update() {},
	status: 0,
}
export const editing_id$ = writable(undefined)
export const local_settings$ = writable({})
export const marks = { mark() {}, flush() {} }
export const draft$ = writable(undefined)
export const draft_answered = () => {}
export const actions = { chunks: { restore: async () => {} } }

// verbatim from `apps/chunk/store.js::is_touch$`
export const is_touch$ = (() => {
	const q = window.matchMedia("(hover: none) and (pointer: coarse)")
	const { subscribe, set } = writable(q.matches)
	q.addEventListener("change", (e) => set(e.matches))
	return { subscribe }
})()
