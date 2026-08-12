/**
 * A WebSocket helper class
 */

import { get, writable } from "svelte/store"
import type { Writable } from "svelte/store"
import { setStatus } from "./status.ts"
import decompress from 'brotli/decompress.js';

interface SocketMessage {
	id?: number
	resource?: string
	type?: "Ok" | "Err"
	value?: string | null
}

/**
 * `undefined` when connected, a human-readable reason otherwise.
 * Status.svelte surfaces this so a dead socket doesn't look like loading.
 */
export const socket_status$ = writable<string | undefined>(undefined)

/**
 * Resource Subscriber
 *
 * Ideally views say, I want 'x' resource.
 * Thus DB creates a (Subscriber + Store) with that resource
 * and handles the fetching/updating of the store data.
 */

type Subscription = {
	/**
	 * What resource are we watching?
	 */
	resource: string
	/**
	 * Anyone subscribed to us?
	 */
	listening: boolean
	/**
	 * Used internally to reset all values to their initial value
	 */
	reset: () => void
	/**
	 * When should we automatically request this value?
	 * - `subscription` -> on_subscription always (default)
	 * - `undefined` -> on_subscription **if** value is undefined
	 * - `false` -> never
	 */
	request_on: "undefined" | "subscription" | false
} & Writable<any>


type Subscriptions = Record<string, Subscription>


/**
 * Create a RAM/Browser tiny state.
 *
 * Creates a socket context so views can subscribe to data.
 *
 * Say a view needs 'chunks', we'll send a Req message when WebSocket connection is Open.
 * And we also reconnect on connection Close as well as request the resource again if this is the case.
 */
export class SocketDB {
	url
	timeout
	timeout_ms = 10000
	/** Callback'd requests give up waiting for a reply after this long */
	reply_timeout_ms = 15000
	/** Has this socket ever connected? (no = likely an auth/server problem) */
	ever_opened = false
	subs: Subscriptions = {}
	socket: WebSocket
	/** Injectable so tests can swap in a fake socket (defaults to the real WebSocket) */
	make_socket: (url: string) => WebSocket
	/**
	 * A message store, in case we try sending messages before a connection is established.
	 *
	 * We need this because a message contains more info than a subscription does.
	 * Because a message can have callbacks, and id's,
	 * and subscriptions really don't care about that.
	 */
	messages = [] as string[]
	callbacks = {} as {
		[k: number]: [
			((v: any) => any) | undefined,
			((v?: string | null) => any) | undefined,
			ReturnType<typeof setTimeout>?
		]
	}
	next_id = 1

	/**
	 * ── Lifecycle (docs/ui/plan.md, step 4) ──
	 *
	 * **A socket is open exactly when a subscription is being listened to**,
	 * which is what a socket is for. Nothing acquires it, nothing releases it,
	 * and no component has a lifecycle call to forget: Svelte's own store
	 * contract already tracks this. `subscribeTo` builds a `writable(init,
	 * start)`, so the browser tells us when a view's subscriber count goes 0→1
	 * and 1→0 — `$store` auto-unsubscribes on destroy, and that *is* the
	 * release.
	 *
	 * This used to be "open from the moment the module is imported", which was
	 * honest when an app was the page: you had loaded chunk, chunk wanted its
	 * socket. In the shell a module can be in the bundle for reasons that have
	 * nothing to do with the member — the registry names every island's root,
	 * so merely *knowing chunk exists* dialled /chunk/stream from the home
	 * screen, and media's too, because chunk's editor can reach a picker.
	 *
	 * The last listener leaving starts a **grace** rather than closing:
	 * crossing to another island and back is the common move, and tearing a
	 * connection down to rebuild it two seconds later is worse than holding
	 * it. Coming back inside the grace costs nothing and shows nothing.
	 */
	/** How long an unwatched socket stays up before letting go. */
	grace_ms = 30000
	grace_timer
	/** True while there is no connection: before the first one, and after a
	 * grace expires. */
	detached = true

	constructor(url = "/stream", make_socket?: (url: string) => WebSocket) {
		// Absolute urls skip window so this also constructs outside a browser
		this.url = url.startsWith("ws")
			? url
			: `${window.location.protocol === "https:" ? "wss:" : "ws:"}//${window.location.host
				}${url}`;
		this.make_socket = make_socket ?? ((u) => new WebSocket(u))

		// We bind these because when these events are fired by the socket.
		// The functions need to know what object `this` is referring to.
		this.on_open = this.on_open.bind(this)
		this.on_close = this.on_close.bind(this)
		this._on_message = this._on_message.bind(this)
	}

	/** Socket fires this event when the connection opens */
	on_open() {
		this.timeout_ms = 10000
		this.ever_opened = true
		socket_status$.set(undefined)

		Object.entries(this.subs).forEach(([k, v]) => {
			if (v.listening && !!v.request_on) {
				this.send(this.request_for(v))
			}
		});

		this.tick_messages()
	}
	/** Socket fires this event when the connection closes */
	on_close() {
		socket_status$.set("Connection lost, reconnecting…")
		this.timeout = setTimeout(() => {
			if (process.env.NODE_ENV === "development") {
				console.log(
					`Connection closed, retrying in '${(this.timeout_ms / 1000).toFixed(
						0
					)} sec'`
				)
			}
			this.attach()
		}, this.timeout_ms)
		this.timeout_ms = Math.min(this.timeout_ms * 1.3, 60000)
	}

	/**
	 * Dial, if we aren't already. The one way back from `detach` — whether we
	 * got there by a grace expiring or by never having connected at all.
	 */
	connect() {
		clearTimeout(this.grace_timer)
		if (!this.detached) return
		this.detached = false
		this.attach()
	}
	/** Is anything on this page actually watching a view? */
	watched() {
		return Object.values(this.subs).some((v) => v.listening)
	}
	/**
	 * Called when a subscription's last subscriber goes away. If it was the
	 * last one on the socket, start the grace.
	 */
	maybe_let_go() {
		if (this.watched()) return
		clearTimeout(this.grace_timer)
		this.grace_timer = setTimeout(() => this.detach(), this.grace_ms)
	}
	/**
	 * Actually let the connection go: no listeners, no reconnect timer, no
	 * queued messages, no callbacks left waiting for a reply that can no
	 * longer arrive — those get their error, so nothing awaiting one latches.
	 *
	 * Subscriptions survive: they are the app's shape, not the connection's,
	 * and `on_open` re-requests every listening one. That is the same path a
	 * reconnect already took, which is why this needs no special case.
	 *
	 * Public because a test wants it, and because closing the tab's socket on
	 * purpose is a reasonable thing to be able to say. Nothing in an app
	 * should need to.
	 */
	detach() {
		if (this.detached) return
		this.detached = true
		clearTimeout(this.timeout)
		clearTimeout(this.grace_timer)
		if (this.socket) {
			this.socket.removeEventListener("open", this.on_open)
			this.socket.removeEventListener("close", this.on_close)
			this.socket.removeEventListener("message", this._on_message)
			this.socket.close()
		}
		this.messages = []
		Object.values(this.callbacks).forEach((cbs) => {
			clearTimeout(cbs?.[2])
			cbs?.[1]?.("Connection released")
		})
		this.callbacks = {}
		// Not an error state: nobody is watching, which is why we let go.
		socket_status$.set(undefined)
	}

	/** Clears up last connection/buffers and attemps a new one */
	attach() {
		if (this.detached) return
		// Clear last timeout and close connection
		if (this.socket) {
			clearTimeout(this.timeout)
			this.socket.removeEventListener("close", this.on_close)
			this.socket.close()
		}

		if (process.env.NODE_ENV === "development") {
			console.log("Making new connection")
		}
		// Attempt a connection
		this.socket = this.make_socket(this.url)

		// Add listeners
		this.socket.addEventListener("open", this.on_open)
		this.socket.addEventListener("close", this.on_close)
		this.socket.addEventListener("message", this._on_message)
	}

	tick_messages() {
		if (!this.messages.length) return
		if (this.socket.readyState === 1 /**Open*/) {
			this.messages.forEach(v => this.socket.send(v))
			this.messages = []
		}
	}

	// The function that controls message sending with all THAT^ functionality
	send(
		message: SocketMessage,
		on_ok?: (v?: any, sub?: Subscription) => any,
		on_err?: (v?: string | null, sub?: Subscription) => any
	) {
		// Something to say is something to connect for — a one-off write from a
		// page that watches nothing must not sit in the queue forever.
		this.connect()
		// Set message id if a callback was supplied
		if (on_ok || on_err) {
			const id = this.next_id++
			message.id = id
			const sub = message.resource ? this.subs[message.resource] : undefined
			// A reply that never comes must not latch the caller:
			// fire on_err after a timeout so it can recover
			const timer = setTimeout(() => {
				const cbs = this.callbacks[id]
				delete this.callbacks[id]
				cbs?.[1]?.("Request timed out")
			}, this.reply_timeout_ms)
			this.callbacks[id] = [(v) => on_ok?.(v, sub), (v) => on_err?.(v, sub), timer]
		}
		const m_str = JSON.stringify(message)
		if (this.socket.readyState === 1 /**Open*/) {
			this.socket.send(m_str)
		} else {
			this.messages.push(m_str)
		}
	}
	send_promise(message: SocketMessage) {
		return new Promise((resolve, reject) => {
			this.send(message, (v, sub) => resolve([v, sub]), (v, sub) => reject([v, sub]))
		})
	}

	/**
	 * What to send when (re)requesting a subscription.
	 * Apps with parameterized subscriptions override this.
	 */
	request_for(sub: Subscription): SocketMessage {
		return { resource: sub.resource }
	}
	/**
	 * Request update for subscribers with at least 1 listener for a specific resource
	 */
	maybe_request_update(resource) {
		let view = this.subs[resource]
		if (view?.listening) {
			this.send({ resource })
		}
	}
	text_decoder = new TextDecoder();
	async _on_message(event) {
		if (typeof event.data !== 'string') {
			const r = new Uint8Array(await event.data.arrayBuffer());
			const w = decompress(r)
			const text = this.text_decoder.decode(w)
			this.on_message(text)
		} else {
			this.on_message(event.data)
		}
	}
	/**
	 * React to an incoming websocket message
	 * https://developer.mozilla.org/en-US/docs/Web/API/WebSocket/message_event
	 * @param event WebSocket Message Event
	 */
	on_message(text) {
		let m = JSON.parse(text) as SocketMessage

		if (!['undefined', 'null'].includes(typeof m.value)) {
			// Try parsing as json or abort otherwise
			try {
				m.value = JSON.parse(m.value as string)
			} catch { }
		}

		// Set the value on the subscription
		// `resource + value`
		if (m.resource && m.type != "Err" && typeof m.value !== 'undefined') {
			this.subs[m.resource]?.set(m.value)
		}

		// Execute and remove respective callbacks
		// `id + type`
		if (m.id && m.type) {
			switch (m.type) {
				case "Ok":
					this.callbacks[m.id]?.[0]?.(m.value)
					break
				case "Err":
					this.callbacks[m.id]?.[1]?.(m.value)
					setStatus(Promise.reject(m.value))
					break
			}
			clearTimeout(this.callbacks[m.id]?.[2])
			delete this.callbacks[m.id]
		}

		return m
	}

	subscribeTo(
		resource: string,
		{
			init_with,
			request_on,
		}: { init_with?; request_on?: "undefined" | "subscription" | false } = {}
	) {
		if (request_on === undefined) request_on = "subscription"
		let sub = this.subs[resource]
		if (!sub) {
			//@ts-ignore
			sub = { resource, listening: 0, request_on }

			let { subscribe, set, update } = writable(init_with, () => {
				// 0 → 1 subscribers. This is the whole lifecycle: somebody is
				// watching, so there is a reason to be connected.
				sub.listening = true
				this.connect()
				if (request_on === "subscription" || (request_on === 'undefined' && get(sub) === undefined)) {
					this.send(this.request_for(sub))
				}
				return () => {
					// 1 → 0. Svelte calls this on component destroy, for free.
					sub.listening = false
					this.maybe_let_go()
				}
			})
			Object.assign(sub, {
				subscribe,
				set,
				update,
				reset: () => {
					set(init_with)
				},
			})
			this.subs[resource] = sub
		}

		return {
			subscribe: sub.subscribe,
		}
	}
	subscribeToUser() {
		return this.subscribeTo("user", { request_on: "undefined" })
	}
}
