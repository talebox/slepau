/**
 * A WebSocket helper class
 */

import { get, writable } from "svelte/store"
import type { Writable } from "svelte/store"
import { setStatus, set_signed_out } from "./status.ts"
import { remote } from "./chrome.js"
import { on_wire_back } from "./bridge.ts"
import { fetchE } from "../utils/network.ts"
import decompress from 'brotli/decompress.js';

interface SocketMessage {
	id?: number
	resource?: string
	type?: "Ok" | "Err"
	value?: string | null
}

/**
 * Every connection currently up on this page. One per app, so this is small —
 * but it is no longer always one, which is the whole reason the honesty below
 * is computed rather than assigned.
 */
const sockets = new Set<SocketDB>()
const page_status = writable<string | undefined>(undefined)

/**
 * `undefined` when every connection the page is *relying on* is fine, a
 * human-readable reason otherwise. The machine's hue (`Shell.svelte`) and the
 * standalone doors' dot (`Status.svelte`) surface this, so that a dead socket
 * doesn't look like loading.
 *
 * This used to be a single writable that every `SocketDB` assigned to, which
 * was true while an app was the page. In the shell it is not: crossing from
 * chunk to kurji leaves chunk's socket up for its grace, so two connections
 * exist at once and the last one to write won the slot — a reconnect on the
 * island you *left* would report the island you are on as offline.
 *
 * So each socket keeps its own status and the page's is derived, over the
 * sockets something actually depends on: a view being watched, or a write
 * still waiting for its reply. A connection nobody is using cannot be lost,
 * because nothing was counting on it — saying so would train the eye to
 * ignore the one time it matters.
 *
 * Read-only on purpose: the page's honesty is the sum of its connections, not
 * something a component may declare.
 */
export const socket_status$ = { subscribe: page_status.subscribe }

function refresh_page_status() {
	let worst: string | undefined
	for (const s of sockets) {
		if (!s.relied_on()) continue
		if (s.status) {
			worst = s.status
			break
		}
	}
	page_status.set(worst)
}

// Coming back to the page is one path for both kinds of socket (`wake`): a
// dropped connection redials now instead of in a minute, and a socket the
// shell carries — which can never see its own wire die — asks every open
// read again. Both events on purpose: Android's WebView is known to drop the
// visibilitychange "visible" edge on resume, but delivers focus, and the
// shell's own resume edge reaches the same call (`on_resume`, bridge.ts,
// wired by each app store). Hearing it twice costs one re-read, which is the
// point.
const on_back = () => {
	if (globalThis.document?.hidden) return
	sockets.forEach((s) => s.wake())
}
globalThis.document?.addEventListener?.("visibilitychange", on_back)
globalThis.addEventListener?.("focus", on_back)

// **And the other half of coming back: the core's wire, once it is really
// there.** The resume edge above fires when the *page* is back, which on a
// phone is before the core has a connection again: a read sent then races the
// dial, is answered from the core's last-known view, and — because a carried
// socket never sees a reconnect and a turn that has ended pings nobody again
// — the page keeps that answer until the app is restarted. The wire's own
// state is the edge that means what a reconnect means to a **carried** socket
// (`refresh`): ask every open read again, now that somebody can answer. A real
// socket needs nothing here — its own close → dial → `on_open` already
// re-requests, and it is not carried.
on_wire_back(() => {
	for (const s of sockets) if (s.carried) s.wake()
})

/** What a socket says when home refused the session (see `probe`) */
const SIGNED_OUT = "Signed out — log in again"

/** What asking home about the session can come back with */
type Verdict = "alive" | "signed_out" | "unknown"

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
	/**
	 * Ask for it again on every *re*connect, even with `request_on: false`.
	 * For a view that normally arrives by push: a disconnect can lose a push
	 * nobody will resend, and the next one may never come (a co-edited note
	 * that goes quiet stays wrong — robustness 2026-09-06, WEB-5). The first
	 * open is a connection, not a reconnection, and asks nothing.
	 */
	request_on_reconnect?: boolean
	/**
	 * What **every** request for this resource carries, in the frame's own
	 * `value` (`SocketMessage {resource, value}`): a read that takes an
	 * argument — the history around a node key, the newest page of a chat
	 * (`docs/tavla.md` §3) — asks the same way on its first request, on the
	 * re-request a ping causes (`maybe_request_update`) and on the re-request a
	 * reconnect causes (`on_open` → `request_sub`), because all three go
	 * through `request_for`. That is the whole point: a bounded read stays
	 * bounded for the life of the subscription, instead of a ping quietly
	 * shipping the whole path.
	 *
	 * **One resource has one value.** `subs` is keyed by resource name, so the
	 * value a subscription is *created* with is the value it keeps — exactly as
	 * `request_on` and `init_with` are read only at creation. A second
	 * subscriber asking the same resource for a different value is said on the
	 * console and gets the subscription already standing: it is never silently
	 * handed another read's answer, and the first subscriber's requests never
	 * change under it.
	 *
	 * Absent is the frame this store has always sent (`{resource}`): nothing
	 * changes for a subscription that takes no argument.
	 */
	value?: string
	/**
	 * Handle of the pending re-request timer (see `request_sub`); kept here so
	 * overlapping requests replace it rather than pile up.
	 */
	retry_timer?: ReturnType<typeof setTimeout>
} & Writable<any>


type Subscriptions = Record<string, Subscription>

/**
 * **A ping is a frame with no `value` at all** — `{resource}` and nothing else
 * (`common/src/socket.rs`): the box saying a resource moved, not answering
 * with it. A value of `null` is the *other* thing: an answer, the box holding
 * nothing there — a `stage/{device}` no screen has written yet (`slepau/chunk`'s
 * `Chunk::Stage`: the row, or `null` for a device nobody has acted on,
 * `socket.rs:693-698`), a
 * `views/mark` before the first read.
 *
 * The two are one character apart on the wire and worlds apart in meaning, and
 * **the difference is the absence of the key, never the truthiness of its
 * value**. Reading `null` as a ping makes the answer the next question: the
 * page asked, heard `null`, asked again, and the box answered as fast as the
 * wire allowed — 5 087 asks and 5 087 answers in two idle minutes on the
 * shell's home, and again on a note's editor (measured 2026-11-25, the box's
 * `stage/{device}` row — `cue/{device}` was that day's name and no longer
 * exists, `docs/vidni.md` §7.1). Every store that reacts to a ping decides with this,
 * and no store may decide with `!m.value`.
 */
export const is_ping = (m: SocketMessage) =>
	!!m.resource && !m.id && !m.type && typeof m.value === "undefined"

/**
 * **How long a burst of notices folds into one ask**, ms — the window
 * `maybe_request_update` coalesces by.
 *
 * One write can say the same thing several times in a row: the write's own
 * roster re-list, the screen's echo of the row, a beat behind that echo — and
 * before this window every one of them was a read. One resource has one value,
 * so the second read is a round trip whose answer the first (or the notice
 * that carried the value) already spoke. The window is shorter than a screen's
 * own clock tick (`apps/talebox/cue_age.js::CLOCK_TICK_MS`, 1 s) and far
 * shorter than its beat (`STAGE_BEAT_MS`, 15 s), so folding a burst never
 * holds a second back; 100 ms is longer than a repaint, so two notices one
 * frame apart fold rather than ask.
 *
 * **In flight is the harder half** — see `maybe_request_update`: a
 * subscription has one value, and until the reply lands a second ask has
 * nothing new to hear. Only `request_sub` (a mount, a reconnect, a retry) may
 * ask anyway; those are the page's own edges, not a notice's.
 */
const REQUEST_COALESCE_MS = 100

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
	/** Callback'd requests give up waiting for a reply after this long — counted from the send, not from the ask (see `send`) */
	reply_timeout_ms = 15000
	/**
	 * Has this socket ever opened? The first open is a connection; every one
	 * after it is a *re*connection, which is when the views that asked to be
	 * healed (`request_on_reconnect`) are asked for again.
	 */
	ever_opened = false
	/** Did the *current* dial open? A close before it did is a refusal. */
	opened = false
	/**
	 * Dials that opened, ever. `discriminate` notes it before asking home and
	 * ignores an answer if a dial went through meanwhile: that verdict is
	 * about a session that has since been let in.
	 */
	opens = 0
	/**
	 * Refusals in a row: dials that closed before they ever opened. A box
	 * that is down and a session that expired look identical from here, so
	 * a run of them is the cue to ask home which (`probe`).
	 */
	refused = 0
	/** What home last said when asked, this run; cleared by an open. */
	asked: Verdict | undefined
	asking = false
	/** Home refused the session: no reconnect loop until a person signs in */
	signed_out = false
	/**
	 * Resource prefixes whose pings are the box doing homework, not news.
	 *
	 * A ping still arrives and still refreshes the views that asked for it —
	 * this only says it must not turn the chrome's gear. The tick contract
	 * calls a remote tick "another member's save… someone editing in another
	 * room" (docs/ui/chrome.md), and a thumbnail finishing is nobody in a
	 * room: ingest a thousand photos and kurji derives a thousand webps,
	 * each one pinging `media/<id>`, and the corner gear turns for eight
	 * minutes about work no person did.
	 *
	 * An app declares its own, the way a read that must be a POST says
	 * `quiet: true` at its call site. Empty by default: a service that only
	 * broadcasts human changes has nothing to declare.
	 */
	quiet_resources: string[] = []
	subs: Subscriptions = {}
	socket: WebSocket
	/** Injectable so tests can swap in a fake socket (defaults to the real WebSocket) */
	make_socket: (url: string) => WebSocket
	/**
	 * Ask home whether the session is still good. Injectable for the same
	 * reason as `make_socket`. The default asks `/auth/user`: a 401, or a
	 * public answer, is a session home no longer honours; anything else that
	 * isn't a member is a box we couldn't reach, which proves nothing.
	 */
	probe: () => Promise<Verdict> = () =>
		fetchE("/auth/user")
			.then((r) => r.json())
			.then(
				(claims) =>
					claims?.user && claims.user !== "public" ? "alive" : "signed_out",
				(why) => (/^401\b/.test(String(why)) ? "signed_out" : "unknown")
			)
	/**
	 * True when `make_socket` was handed in — in the app that's the bridge's
	 * socket, an IPC listener to the core, not a network connection. Holding
	 * one costs nothing, so the idle grace never detaches it (`maybe_let_go`).
	 */
	injected = false
	/**
	 * Does the shell carry this socket's wire? In the app `make_socket` is the
	 * bridge's (`bridge.ts`), an IPC listener to the core that reports open
	 * from birth and is never closed by the core (`app/src/bridge.js`,
	 * `CoreSocket`). A carried socket therefore never sees its wire lapse:
	 * `on_open` — the one place a subscription is re-requested on a reconnect —
	 * runs once per page load, and a ping that went out while the page was
	 * frozen is never asked for again. Coming back to the page asks instead
	 * (`wake` → `refresh`).
	 *
	 * Why it is said rather than derived: `socket.ts` cannot tell a carried
	 * socket from a test's fake, and a real WebSocket must *not* re-ask on
	 * every tab switch — its own close → dial → `on_open` already re-requests.
	 * The constructing store knows which one it built, so it passes it in.
	 */
	carried = false
	/**
	 * Messages waiting for a connection, in order. Each remembers the id of
	 * its callback, if it has one, so a write's two fates can't come apart:
	 * a queued write is *waiting*, not timing out — its reply clock starts
	 * when it is actually sent — and a callback that has already been told
	 * anything is a message that must never leave this queue (robustness
	 * 2026-09-06, WEB-2).
	 *
	 * **A write queues here; a subscription read does not** (`request_sub`):
	 * `on_open` re-asks every listening read and then flushes this queue, so a
	 * queued read would be the same frame twice in one tick.
	 */
	messages = [] as { id?: number; text: string }[]
	callbacks = {} as {
		[k: number]: [
			((v: any) => any) | undefined,
			((v?: string | null) => any) | undefined,
			ReturnType<typeof setTimeout>?
		]
	}
	next_id = 1
	/**
	 * How long a burst of notices folds into one re-ask, ms. Injectable like
	 * `reply_timeout_ms` so a test can read the edge without a wall clock; the
	 * comment on the module's constant says why it is this long.
	 */
	coalesce_ms = REQUEST_COALESCE_MS
	/**
	 * Each listening resource's re-ask state (`maybe_request_update` in flight):
	 * `at` is when a request last left, `in_flight` whether its reply has
	 * landed, and `wanted` whether a notice arrived behind it. `arrived` is the
	 * one that clears it, off the value frame the box answers with.
	 */
	asks: Record<
		string,
		{
			at: number
			in_flight: boolean
			wanted: boolean
			timer?: ReturnType<typeof setTimeout>
		}
	> = {}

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
	 * screen, and kurji's too, because chunk's editor can reach a picker.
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

	/**
	 * This connection's own health: `undefined` when fine, else why not. The
	 * page's is the sum of these (see `socket_status$`); an app that wants to
	 * speak for its own socket alone reads `status$`.
	 */
	status: string | undefined
	status$ = writable<string | undefined>(undefined)

	set_status(v: string | undefined) {
		this.status = v
		this.status$.set(v)
		refresh_page_status()
	}

	/**
	 * Is anything depending on this connection right now? A watched view, or a
	 * write that hasn't been answered yet. Neither means the socket is idle,
	 * and an idle socket has no news worth interrupting anyone with.
	 */
	relied_on() {
		if (this.detached) return false
		return (
			this.watched() ||
			this.messages.length > 0 ||
			Object.keys(this.callbacks).length > 0
		)
	}

	constructor(
		url = "/stream",
		make_socket?: (url: string) => WebSocket,
		{ carried = false }: { carried?: boolean } = {}
	) {
		// Absolute urls skip window so this also constructs outside a browser
		this.url = url.startsWith("ws")
			? url
			: `${window.location.protocol === "https:" ? "wss:" : "ws:"}//${window.location.host
				}${url}`;
		this.make_socket = make_socket ?? ((u) => new WebSocket(u))
		this.injected = !!make_socket
		this.carried = carried

		// We bind these because when these events are fired by the socket.
		// The functions need to know what object `this` is referring to.
		this.on_open = this.on_open.bind(this)
		this.on_close = this.on_close.bind(this)
		this._on_message = this._on_message.bind(this)
	}

	/** Socket fires this event when the connection opens */
	on_open() {
		this.timeout_ms = 10000
		const reconnect = this.ever_opened
		this.ever_opened = true
		this.opened = true
		this.opens++
		this.refused = 0
		this.asked = undefined
		// Whatever home refused before, it just let us in
		if (this.signed_out) {
			this.signed_out = false
			set_signed_out(false)
		}
		this.set_status(undefined)

		Object.entries(this.subs).forEach(([k, v]) => {
			if (v.listening && (!!v.request_on || (reconnect && v.request_on_reconnect))) {
				this.request_sub(v)
			}
		});

		this.tick_messages()
	}
	/**
	 * The page just came back (tab foregrounded, app resumed). Coming back is
	 * the moment a lost connection is most visible — a retry sitting out a
	 * backoff that grew toward 60s while the page slept runs now instead.
	 * A connection that's open or already dialing is left alone, *except* a
	 * carried one: the shell's socket reports open from birth and never
	 * closes, so coming back is the only moment it can hear that something
	 * was missed, and it asks every open read again (`refresh`).
	 *
	 * It is also the way back in from signed out without a click: signed in
	 * again in another tab, the page wakes, the dial opens, `on_open` clears it.
	 */
	wake() {
		if (this.detached) return
		if (this.socket && this.socket.readyState <= 1 /**Connecting|Open*/) {
			if (this.carried) this.refresh()
			return
		}
		clearTimeout(this.timeout)
		this.timeout_ms = 10000
		this.attach()
	}

	/**
	 * Ask every listening read again, now — the `request_sub` path, and nothing
	 * else: no dial, no clearing of held values, no callback touched. With
	 * nothing listening it asks nothing, so it neither sends nor dials.
	 *
	 * This is the page standing in for a reconnect it can never see
	 * (`carried`): `on_open` is the only other place a subscription is
	 * re-requested, and on a carried socket it runs once per page load. A real
	 * WebSocket does not need it — a close → dial → `on_open` re-requests
	 * everything already, and asking here too would be a second read per tab
	 * switch.
	 */
	refresh() {
		// Nothing attached: no wire to have missed anything on, and the next
		// dial's `on_open` re-requests every listening read anyway
		if (this.detached) return
		Object.values(this.subs).forEach((v) => {
			if (v.listening) this.request_sub(v)
		})
	}

	/** Socket fires this event when the connection closes */
	on_close() {
		if (!this.opened) this.refused++
		// The wire is gone: no request is in flight, and the next open re-asks the
		// reads that asked for it (`on_open`). A push-fed read has no such open, so
		// its next ping is a fresh question and must be able to ask.
		this.forget_asks()
		// Home refused the session: a redial (a wake) that was refused again
		// changes nothing, and there is no loop to run until a person acts.
		if (this.signed_out) {
			this.set_status(SIGNED_OUT)
			return
		}
		this.set_status("Connection lost, reconnecting…")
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
		// One refusal is a hiccup. Two in a row on fresh dials is a pattern, and
		// from here a 401'd upgrade looks exactly like a box that is down —
		// so ask home which, once; again only if the answer couldn't be had.
		if (this.refused >= 2 && this.asked !== "alive") this.discriminate()
	}

	/**
	 * Ask home why the dials keep being refused (`probe`). A session home no
	 * longer honours ends the reconnect loop — retrying forever with one
	 * message was how an expired session mid-use had no way back in
	 * (robustness 2026-09-06, WEB-4).
	 */
	async discriminate() {
		if (this.asking) return
		this.asking = true
		const opens = this.opens
		let verdict: Verdict
		try {
			verdict = await this.probe()
		} catch {
			verdict = "unknown"
		}
		this.asking = false
		// Moot if we let go, or a dial went through while asking — even one
		// that has since closed again: a stale 401 must never stop the loop
		// after a dial succeeded
		if (this.detached || this.opened || this.opens !== opens) return
		this.asked = verdict
		if (verdict === "signed_out") this.sign_out()
	}

	/**
	 * Home refused the session. No reconnect loop: the way back is a person
	 * signing in (a page load), or the page waking into a session restored
	 * elsewhere. Queued writes will not be sent by this page either way, so
	 * they are told — with home's sentence, not the generic timeout — and
	 * leave the queue: a write that reported failure never lands (WEB-2).
	 * A write made after this is told the same at the door (`refuse`).
	 *
	 * That sentence is a *refusal*, not one of this store's give-ups: home
	 * said no, and the editor must not keep text this page can never send —
	 * it hands the words back as a copy first (`chunk/pages/autosave.js`).
	 * `autosave.test.js` keeps its transient list equal to the give-up
	 * literals it reads out of this file (the quoted `?.[1]?.(` calls), so
	 * this one is deliberately a constant: it must not join that list.
	 */
	sign_out() {
		this.signed_out = true
		clearTimeout(this.timeout)
		const kept: typeof this.messages = []
		for (const m of this.messages) {
			const cbs = m.id !== undefined ? this.callbacks[m.id] : undefined
			if (!cbs) {
				kept.push(m)
				continue
			}
			delete this.callbacks[m.id]
			clearTimeout(cbs[2])
			cbs[1]?.(SIGNED_OUT)
		}
		this.messages = kept
		this.set_status(SIGNED_OUT)
		set_signed_out(true)
		this.settled()
	}

	/**
	 * A write made while home refuses the session. Nothing this page queues
	 * will ever be sent by it — the way back in is a page load, which would
	 * discard the queue with the words in it — so the caller is told at
	 * once, with the same sentence `sign_out` uses: a refusal, never one of
	 * this store's give-ups, so the editor keeps the typed text as a copy
	 * rather than re-sending it (`chunk/pages/autosave.js`). A
	 * fire-and-forget has nobody to tell and is dropped. On a microtask, so
	 * the answer never lands before `send` returns.
	 */
	refuse(id?: number) {
		if (id === undefined) return
		const cbs = this.callbacks[id]
		delete this.callbacks[id]
		Promise.resolve().then(() => {
			cbs?.[1]?.(SIGNED_OUT)
			this.settled()
		})
	}

	/**
	 * A callback just got its answer — a reply, the timeout, a refusal. If
	 * it was the last thing waiting and nothing is watching a view, the
	 * socket has no reason left to be open: it lets go the way the last
	 * subscriber leaving does (`maybe_let_go`, the same grace), so a one-off
	 * write from a page that subscribes to nothing doesn't hold a connection
	 * forever.
	 */
	settled() {
		refresh_page_status()
		if (!Object.keys(this.callbacks).length) this.maybe_let_go()
	}

	/**
	 * Dial, if we aren't already. The one way back from `detach` — whether we
	 * got there by a grace expiring or by never having connected at all.
	 */
	connect() {
		clearTimeout(this.grace_timer)
		if (this.detached) {
			this.detached = false
			sockets.add(this)
			this.attach()
		}
		// Also for the already-connected case: a new watcher on a socket that was
		// sitting out its grace with bad news makes that news the page's again.
		refresh_page_status()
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
		// An injected (bridge) socket skips the grace entirely: holding IPC is
		// free, while detaching re-dials, re-requests every view and rejects
		// in-flight writes with "Connection released" — churn for no savings.
		// `detach()` itself still works when called on purpose.
		if (!this.injected)
			this.grace_timer = setTimeout(() => this.detach(), this.grace_ms)
		// It stops speaking for the page the moment nothing is watching it, not
		// when the grace runs out: the grace is a courtesy to the *next* view,
		// not a licence to keep reporting on a screen nobody is looking at.
		refresh_page_status()
	}
	/**
	 * Actually let the connection go: no listeners, no reconnect timer, no
	 * queued messages, no callbacks left waiting for a reply that can no
	 * longer arrive — those get their error, so nothing awaiting one latches.
	 * A queued write is among them: told "Connection released", and gone from
	 * the queue in the same breath, which is the one fate it gets.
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
		// Re-request timers too: a request that can no longer be answered has
		// nothing to retry — `on_open` re-requests everything on reconnect.
		Object.values(this.subs).forEach((s) => clearTimeout(s.retry_timer))
		this.forget_asks()
		Object.values(this.callbacks).forEach((cbs) => {
			clearTimeout(cbs?.[2])
			cbs?.[1]?.("Connection released")
		})
		this.callbacks = {}
		// A fresh connection gets to learn the session's state for itself; the
		// page's fact (`signed_out$`) stands until a dial actually opens.
		this.signed_out = false
		this.refused = 0
		this.asked = undefined
		sockets.delete(this)
		// Not an error state: nobody is watching, which is why we let go.
		this.set_status(undefined)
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
		this.opened = false
		this.socket = this.make_socket(this.url)

		// Add listeners
		this.socket.addEventListener("open", this.on_open)
		this.socket.addEventListener("close", this.on_close)
		this.socket.addEventListener("message", this._on_message)
	}

	/** Send what waited for a connection, in order — each one's clock starts now.
	 *  Only a write waits here, and the push-fed read no open will re-ask: a
	 *  subscription read is asked by `on_open` itself (see `request_sub`). */
	tick_messages() {
		if (!this.messages.length) return
		if (this.socket.readyState === 1 /**Open*/) {
			const queued = this.messages
			this.messages = []
			queued.forEach(({ id, text }) => this.transmit(text, id))
		}
	}

	/**
	 * Put a message on the wire, and only now start its reply clock. A
	 * callback that is already gone — told anything, by anyone — is a message
	 * that has had its fate; it is dropped here rather than sent, so nothing
	 * the caller heard "failed" can land behind their back.
	 */
	transmit(text: string, id?: number) {
		if (id !== undefined) {
			const cbs = this.callbacks[id]
			if (!cbs) return
			// A reply that never comes must not latch the caller:
			// fire on_err after a timeout so it can recover
			cbs[2] = setTimeout(() => {
				delete this.callbacks[id]
				cbs?.[1]?.("Request timed out")
				this.settled()
			}, this.reply_timeout_ms)
		}
		this.socket.send(text)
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
		// Set message id if a callback was supplied. No timer yet: a message
		// that is waiting for a connection is *waiting*, and the reply clock
		// starts when it is sent (`transmit`) — "queued, will send" is the
		// honest state, not "failed" (robustness 2026-09-06, WEB-2).
		let id: number | undefined
		if (on_ok || on_err) {
			id = this.next_id++
			message.id = id
			const sub = message.resource ? this.subs[message.resource] : undefined
			this.callbacks[id] = [(v) => on_ok?.(v, sub), (v) => on_err?.(v, sub)]
		}
		const m_str = JSON.stringify(message)
		if (this.socket.readyState === 1 /**Open*/) {
			this.transmit(m_str, id)
		} else if (this.signed_out) {
			// Not queued: this page will never send it (`refuse`)
			this.refuse(id)
		} else {
			this.messages.push({ id, text: m_str })
		}
	}
	send_promise(message: SocketMessage) {
		return new Promise((resolve, reject) => {
			this.send(message, (v, sub) => resolve([v, sub]), (v, sub) => reject([v, sub]))
		})
	}

	/**
	 * What to send when (re)requesting a subscription — the subscription's own
	 * `value` and all, so a read with an argument stays that read for the life
	 * of the subscription (`Subscription.value`). A subscription with no value
	 * is the frame this store has always sent: `{resource}`, nothing else.
	 * Apps with parameterized subscriptions override this.
	 */
	request_for(sub: Subscription): SocketMessage {
		return { resource: sub.resource, value: sub.value }
	}
	/**
	 * (Re)request a subscription's value, with a bounded, quiet retry.
	 *
	 * Subscription requests carry no callback id on purpose — an id would
	 * change the server's reply shape and toast every hiccup. But
	 * fire-and-forget has a failure mode the browser never shows: inside the
	 * app the bridge socket never closes, so a lost request isn't healed by
	 * the close → reconnect → re-request path, and an island sits empty
	 * forever under a healthy status. So if the view still holds nothing
	 * after a reply's worth of waiting, ask again — twice at most.
	 *
	 * The timer is never cleared when a value arrives: the `undefined` check
	 * below makes a stale timer harmless, it fires into a no-op.
	 *
	 * **A read is asked at the open, once.** `on_open` re-asks every listening
	 * sub and *then* flushes the queue (`tick_messages` has no other caller),
	 * so a read that was queued while the wire was still dialing went out twice
	 * in one tick — the owner's devtools, `{"resource":"stage"}` twice in a
	 * millisecond on a page load. So a read the next open will re-ask is not
	 * sent here while the wire is down: waiting for the open is its road. A
	 * write still queues (`send`), and so does the one read no open will ever
	 * ask — a push-fed view (`request_on: false`, `request_on_reconnect` too)
	 * — because the queue is the only road that one has.
	 *
	 * **The ask arms the coalescer's in-flight mark too** (`note_ask`): a notice
	 * that arrives behind a mount's read folds into it (`maybe_request_update`)
	 * instead of asking the same row again.
	 */
	request_sub(sub: Subscription, tries = 0) {
		const reasked_at_open = !!(sub.request_on || sub.request_on_reconnect)
		if (this.socket?.readyState === 1 /**Open*/ || !reasked_at_open) {
			this.send(this.request_for(sub))
			this.note_ask(sub.resource)
		}
		clearTimeout(sub.retry_timer)
		if (tries >= 2) return
		sub.retry_timer = setTimeout(() => {
			if (sub.listening && !this.detached && get(sub) === undefined)
				this.request_sub(sub, tries + 1)
		}, this.reply_timeout_ms)
	}
	/** A request just left: start its reply's patience, and fold what it answered. */
	note_ask(resource: string) {
		const held = (this.asks[resource] ??= {
			at: 0,
			in_flight: false,
			wanted: false,
		})
		held.at = Date.now()
		held.in_flight = true
		held.wanted = false
		clearTimeout(held.timer)
		held.timer = undefined
	}
	/**
	 * Is a request for this resource still waiting on its reply? A reply that
	 * never comes stops being one after `reply_timeout_ms`: `request_sub`'s retry
	 * is the path that heals a lost read, and a coalescer mark that outlived its
	 * patience would swallow every later notice.
	 */
	out(held: { at: number; in_flight: boolean }, now: number) {
		if (!held.in_flight) return false
		if (now - held.at < this.reply_timeout_ms) return true
		held.in_flight = false
		return false
	}
	/** Ask a listening resource now, once — the coalescer's own send. */
	ask_now(resource: string) {
		const view = this.subs[resource]
		if (!view?.listening) return this.drop_ask(resource)
		this.send(this.request_for(view))
		this.note_ask(resource)
	}
	/** A folded ask came due: ask unless a reply is still out (it will owe one). */
	ask_due(resource: string) {
		const held = this.asks[resource]
		if (!held) return
		held.timer = undefined
		const now = Date.now()
		if (this.out(held, now)) {
			held.wanted = true
			return
		}
		const wait = held.at + this.coalesce_ms - now
		if (wait > 0) {
			held.wanted = true
			held.timer ??= setTimeout(() => this.ask_due(resource), wait)
			return
		}
		this.ask_now(resource)
	}
	/** Drop a resource's re-ask state — nothing listening, or the wire is gone. */
	drop_ask(resource: string) {
		const held = this.asks[resource]
		if (!held) return
		clearTimeout(held.timer)
		delete this.asks[resource]
	}
	forget_asks() {
		for (const resource of Object.keys(this.asks)) this.drop_ask(resource)
	}
	/**
	 * A value for this resource landed — the reply to whatever was in flight.
	 * A notice that arrived behind that request may be newer than its answer, so
	 * it is paid with one more ask on the window's edge, never more.
	 */
	arrived(resource: string) {
		const held = this.asks[resource]
		if (!held) return
		held.in_flight = false
		if (!held.wanted) return
		const wait = Math.max(0, held.at + this.coalesce_ms - Date.now())
		held.timer ??= setTimeout(() => this.ask_due(resource), wait)
	}
	/**
	 * Request update for subscribers with at least 1 listener for a specific
	 * resource — the ping path (`TavlaDB.on_message`): the very frame
	 * `request_for` builds, value and all, so the re-ask a ping causes asks for
	 * what the subscription asked for.
	 *
	 * **One ask per burst, one in flight** (the owner's devtools, 2026-11-30: one
	 * pause, four reads for state the notices had already carried). A write's
	 * re-list, a row's echo and a beat can each say "this moved" inside a few
	 * milliseconds, and one resource has one value — so a notice inside the
	 * window folds into one ask on the window's edge (`ask_due`), and a notice
	 * behind a request that is still out is owed the same single ask once its
	 * reply clears the mark (`arrived`). The reply *is* what that ask would have
	 * heard.
	 *
	 * **`request_sub` is the other road** (a mount, a reconnect, a retry): the
	 * page's own edge, not a notice's, and it asks at once — a first paint must
	 * not wait behind a burst that has nothing to do with it.
	 */
	maybe_request_update(resource) {
		const view = this.subs[resource]
		if (!view?.listening) return
		const now = Date.now()
		const held = (this.asks[resource] ??= {
			at: 0,
			in_flight: false,
			wanted: false,
		})
		// the reply is the answer this notice would ask for
		if (this.out(held, now)) {
			held.wanted = true
			return
		}
		const wait = held.at + this.coalesce_ms - now
		if (wait > 0) {
			held.wanted = true
			held.timer ??= setTimeout(() => this.ask_due(resource), wait)
			return
		}
		this.ask_now(resource)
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
			// the answer to whatever ask was in flight; a notice behind it is owed
			// one more (`maybe_request_update`)
			this.arrived(m.resource)
		}

		// A resource ping: a bare `{resource}`, no id and no type, which is the
		// server telling every *other* member's page that something changed
		// (`common/src/socket.rs`). That is somebody else in the household
		// saving something, and the gear turns for it too — the machine doesn't
		// care whose hand turned it (docs/ui/chrome.md, the tick contract).
		//
		// Counted apart from your own saves, so co-editing can be told to be
		// quiet later without touching this. `quiet_resources` is the app's
		// say in it: a derived thumbnail landing is the box's homework, not
		// somebody in another room.
		if (is_ping(m)) {
			const resource = m.resource
			if (!this.quiet_resources.some((p) => resource.startsWith(p))) remote()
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
			// The last thing waiting on this socket just got its answer, which may
			// be the last thing relying on it at all — or keeping it open.
			this.settled()
		}

		return m
	}

	subscribeTo(
		resource: string,
		{
			init_with,
			request_on,
			request_on_reconnect,
			value,
		}: {
			init_with?
			request_on?: "undefined" | "subscription" | false
			request_on_reconnect?: boolean
			value?: string
		} = {}
	) {
		if (request_on === undefined) request_on = "subscription"
		let sub = this.subs[resource]
		if (sub && value !== undefined && value !== sub.value) {
			// One resource has one value (`Subscription.value`): say the conflict
			// rather than hand this caller another read's answer.
			console.error(
				`subscribeTo("${resource}"): the subscription already carries a value, and keeps it`
			)
		}
		if (!sub) {
			//@ts-ignore
			sub = { resource, listening: 0, request_on, request_on_reconnect, value }

			let { subscribe, set, update } = writable(init_with, () => {
				// 0 → 1 subscribers. This is the whole lifecycle: somebody is
				// watching, so there is a reason to be connected.
				sub.listening = true
				this.connect()
				if (request_on === "subscription" || (request_on === 'undefined' && get(sub) === undefined)) {
					this.request_sub(sub)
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
