import {  writable } from "svelte/store"
import { debounce } from "../utils/timeout.js"

export const status = writable<Promise<any> | undefined>(undefined)

export const setStatus = (v: Promise<any>, options?: { timeout?: number, on_resolve?: string, on_reject?: string }) => {
	options = { timeout: 3000, ...options }
	let s = v
	if (options.on_resolve) s = s.then(() => options?.on_resolve)
	if (options.on_reject) s = s.catch(() => options?.on_reject)

	status.set(s)

	// Reset status to green
	debounce(() => status.set(Promise.resolve()), options.timeout, 'status')

	return v
}

/**
 * Home refused the session mid-use.
 *
 * `@stores/user` asks `/auth/user` once per page load, so on its own a page
 * never re-learns that it was signed out: the socket just closed and redialed
 * forever, indistinguishable from a box that is down (robustness 2026-09-06,
 * WEB-4). Now a socket that keeps being refused before it ever opens asks
 * home once, and a 401 lands here — page-wide, because there is one session
 * — until any socket opens again (signed in elsewhere, the page woke, the
 * dial went through). Read it through `@stores/user`, where "who am I" lives.
 *
 * Read-only on purpose, like `socket_status$`: the fact is the connection's
 * to report, not a component's to declare.
 */
const session = writable(false)
export const signed_out$ = { subscribe: session.subscribe }
export const set_signed_out = (v: boolean) => session.set(v)
