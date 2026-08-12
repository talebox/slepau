/**
 * window.__talebox__ — the shell's side of the contract in
 * `web/common/stores/bridge.ts`.
 *
 * Injected as a Tauri init script (see `BRIDGE` in `src-tauri/src/lib.rs`),
 * so it exists before any bundle boots and on every page the webview loads.
 * The bundles we host are the ones nginx serves, byte for byte; we don't get
 * to add a <script> tag to them, and we don't want to.
 *
 * Three seams, and no cleverness beyond them:
 *   - `make_socket(url)` -> a WebSocket-shaped object over Tauri IPC, for
 *     `SocketDB`'s existing `make_socket` parameter;
 *   - `fetch(input, init)` -> the core's HTTP transport (cookie included);
 *   - `pending()` / `on_pending(cb)` -> the journal's state, for the
 *     offline-honesty widget and the grey checks.
 *
 * ---------------------------------------------------------------------------
 * Text, not binary, on the socket
 * ---------------------------------------------------------------------------
 * `SocketDB._on_message` branches on `typeof event.data !== 'string'` and
 * brotli-decompresses anything else. Over IPC that would mean: node ->
 * brotli bytes -> core decompresses (it must, it reads the messages) ->
 * re-compress or ship bytes -> JS decompresses again. So the core hands over
 * the *decoded JSON text* and we deliver `{ data: <string> }`: the string
 * branch of `_on_message` runs, `on_message(text)` is called exactly as
 * before, and chunk's `store.js` override (which only ever sees text) is
 * untouched. The brotli path stays alive and load-bearing for the browser,
 * where the node really does send binary.
 */
;(() => {
	if (globalThis.__talebox__) return

	const tauri = () => globalThis.__TAURI__
	const invoke = (cmd, args) => {
		const t = tauri()
		// Resolved lazily: Tauri's own init scripts run before ours, but a
		// bundle could still touch us during its first tick
		const fn = t?.core?.invoke ?? globalThis.__TAURI_INTERNALS__?.invoke
		if (!fn) return Promise.reject("The shell isn't ready yet")
		return fn(cmd, args)
	}
	/**
	 * Subscribes to a Tauri event.
	 *
	 * Tauri pushes its own init scripts (including the global API) ahead of
	 * ours, so `__TAURI__.event` is normally right there — but a bridge that
	 * silently heard nothing because it looked one tick too early would be the
	 * worst possible failure, so it waits instead of assuming.
	 */
	const listen = (event, cb) => {
		const deliver = (l) => l(event, (e) => cb(e.payload))
		const now = tauri()?.event?.listen
		if (now) return deliver(now)
		return new Promise((resolve) => {
			let tries = 0
			const timer = setInterval(() => {
				const l = tauri()?.event?.listen
				if (!l && ++tries < 100) return
				clearInterval(timer)
				if (l) resolve(deliver(l))
				else console.error("[talebox] no event API; the bridge is deaf")
			}, 20)
		})
	}

	// ── the console ─────────────────────────────────────────────────────────
	/**
	 * The webview's console, copied into the core's log.
	 *
	 * WebKitGTK keeps console output to itself and a phone has no terminal to
	 * open devtools in, so a bug that only happens in the webview would be
	 * invisible from the one place that prints everything else. The real
	 * console is still called first: devtools loses nothing.
	 */
	const LEVELS = {
		log: "info",
		info: "info",
		warn: "warn",
		error: "error",
		debug: "debug",
	}
	const show = (v) => {
		if (typeof v === "string") return v
		if (v instanceof Error) return `${v}\n${v.stack ?? ""}`.trim()
		try {
			return JSON.stringify(v) ?? String(v)
		} catch {
			// Cyclic, or a Proxy that throws: its own name still beats nothing
			return String(v)
		}
	}
	/** Lines written before Tauri's API existed, flushed as soon as it does */
	const backlog = []
	let sending = false
	let misses = 0
	const flush = () => {
		if (sending || !backlog.length) return
		sending = true
		const [level, message] = backlog[0]
		invoke("log", { level, message }).then(
			() => {
				backlog.shift()
				misses = 0
				sending = false
				flush()
			},
			() => {
				sending = false
				// A retry, but not forever: outside Tauri nobody is listening,
				// and a timer that never stops is its own bug
				if (++misses < 100) setTimeout(flush, 50)
				else backlog.length = 0
			}
		)
	}
	const forward = (level, args) => {
		// A cap, so a log loop can't eat the heap
		if (backlog.length >= 500) backlog.shift()
		backlog.push([level, args.map(show).join(" ")])
		flush()
	}
	const console_ = globalThis.console
	if (console_) {
		for (const [name, level] of Object.entries(LEVELS)) {
			const real = console_[name]?.bind(console_)
			console_[name] = (...args) => {
				real?.(...args)
				forward(level, args)
			}
		}
	}
	// The two the console never hears about, and the two worth waking up for
	addEventListener("error", (e) =>
		forward("error", [
			e.message ?? "Uncaught error",
			`at ${e.filename ?? "?"}:${e.lineno ?? 0}`,
			e.error?.stack ?? "",
		])
	)
	addEventListener("unhandledrejection", (e) =>
		forward("error", ["Unhandled rejection:", e.reason])
	)

	/** The path of anything url-shaped, absolute or relative, ws: or http: */
	const path_of = (input) => {
		const url = String(input)
		if (url.startsWith("/")) return url.split(/[?#]/)[0]
		try {
			return new URL(url, globalThis.location?.href).pathname
		} catch {
			return url
		}
	}

	// ── the socket ──────────────────────────────────────────────────────────
	/**
	 * The streams the core carries — `STREAM` and `MEDIA_STREAM` in
	 * `src-tauri/src/core.rs`.
	 *
	 * A page holds more than one `SocketDB`: chunk's editor pulls in
	 * `AllSelectable.svelte`, which brings media's store and its
	 * `/media/stream`. They can't simply share one channel — every core
	 * message reaches every bridge socket, and two `SocketDB`s each
	 * numbering their ids from 1 would answer each other's requests. So
	 * every message names its **stream**, in both directions: `socket_send`
	 * routes it to that service's connection, and a reply is delivered only
	 * to the socket that stream belongs to.
	 *
	 * A stream we still don't carry (vreji, samn, zarci) gets a socket that
	 * refuses (see `_refuse`) rather than one that lies in either direction.
	 */
	const CARRIED = ["/chunk/stream", "/media/stream"]
	/** Which carried stream a url is, or `undefined` for one we don't hold */
	const stream_of = (url) => {
		const path = path_of(url)
		return CARRIED.find((s) => path.endsWith(s))
	}

	/** Every live *carried* socket, so one IPC listener feeds them all */
	const sockets = new Set()
	listen("talebox://socket", (m) => {
		// `{stream, text}` — see CARRIED on why the stream travels along
		if (typeof m?.text !== "string") return
		for (const s of sockets) if (s.stream === m.stream) s._deliver(m.text)
	})

	/**
	 * WebSocket-shaped, for exactly the surface `SocketDB` touches:
	 * `readyState`, `send`, `close`, `add/removeEventListener("open"|
	 * "close"|"message")` and `binaryType`.
	 *
	 * It reports **open** as soon as it exists, and never closes itself.
	 * That is deliberate: this is a socket to the *core*, not to the
	 * network. The core accepts writes offline (they go to the journal) and
	 * answers reads from its cache, so "closed" would be a lie that also
	 * made `SocketDB` back off for a minute and leave the app blank. What
	 * the network is actually doing is `pending().state`, which the honesty
	 * widget renders and which can say "offline" without anybody spinning.
	 */
	class CoreSocket {
		constructor(url, stream) {
			this.url = url
			this.binaryType = "arraybuffer"
			this.readyState = 0 // CONNECTING
			this._listeners = { open: [], close: [], message: [], error: [] }
			/** Which core connection this socket's messages belong on */
			this.stream = stream
			/** Does the core hold one at all? */
			this.carried = !!stream
			if (this.carried) sockets.add(this)
			// A microtask, so listeners added right after `new` are there
			Promise.resolve().then(() => {
				if (this.readyState !== 0) return
				this.readyState = 1 // OPEN
				console.info(`[talebox] bridge socket open (${url})`)
				this._fire("open", { type: "open" })
			})
		}
		get CONNECTING() { return 0 }
		get OPEN() { return 1 }
		get CLOSING() { return 2 }
		get CLOSED() { return 3 }

		addEventListener(type, cb) {
			this._listeners[type]?.push(cb)
		}
		removeEventListener(type, cb) {
			const l = this._listeners[type]
			if (!l) return
			const i = l.indexOf(cb)
			if (i >= 0) l.splice(i, 1)
		}
		send(text) {
			if (this.readyState !== 1) return
			if (!this.carried) return this._refuse(String(text))
			invoke("socket_send", { text: String(text), stream: this.stream }).catch(
				(reason) =>
					console.warn("[talebox] the core refused a message:", reason)
			)
		}
		/**
		 * A stream the core doesn't carry, answered in the node's own error
		 * shape. Anything expecting a reply gets a sentence it can show; a
		 * fire-and-forget subscription request simply stays empty, which is what
		 * "the app doesn't do this yet" honestly looks like. Silence would strand
		 * `SocketDB`'s callback until its 15s timeout, and a fake `Ok` would be
		 * us inventing data.
		 */
		_refuse(text) {
			let m
			try {
				m = JSON.parse(text)
			} catch {
				return
			}
			if (m?.id == null) return
			const service = path_of(this.url).split("/")[1] || "that service"
			const out = {
				id: m.id,
				type: "Err",
				resource: m.resource,
				// JSON-encoded, the way `common::socket` sends error values
				value: JSON.stringify(`The app doesn't carry ${service} yet`),
			}
			// A microtask, so the answer never lands before `send` returns
			Promise.resolve().then(() => this._deliver(JSON.stringify(out)))
		}
		close() {
			if (this.readyState === 3) return
			// Nothing in the core ever closes this; only the app can, and when it
			// does `SocketDB` will report "Connection lost" and back off. Loud on
			// purpose: that message with no line above it means the app never
			// got a bridge socket in the first place.
			console.warn("[talebox] the app closed the bridge socket")
			this.readyState = 3
			sockets.delete(this)
			this._fire("close", { type: "close", code: 1000, wasClean: true })
		}
		_deliver(text) {
			if (this.readyState !== 1) return
			this._fire("message", { type: "message", data: text })
		}
		_fire(type, event) {
			for (const cb of [...(this._listeners[type] ?? [])]) {
				try {
					cb(event)
				} catch (err) {
					console.error("[talebox] listener threw:", err)
				}
			}
			const on = this[`on${type}`]
			if (typeof on === "function") on.call(this, event)
		}
	}

	/**
	 * A real socket inside the shell can only fail — Tauri's origin serves
	 * assets, not streams — and it fails looking exactly like a dead node.
	 * So anything that opens one says so, loudly, instead of leaving a
	 * "Connection lost, reconnecting…" with no explanation. The constructor
	 * still works: diagnosing is our job, deciding isn't.
	 */
	const RealWebSocket = globalThis.WebSocket
	if (RealWebSocket) {
		const Patched = function (url, protocols) {
			// `cargo tauri dev`'s own live-reload socket is not the app's doing
			if (!path_of(url).startsWith("/__tauri"))
				console.warn(
					`[talebox] a real WebSocket was opened (${url}) — the core owns the` +
						" network here, so this can only fail; something skipped the bridge"
				)
			return new RealWebSocket(url, protocols)
		}
		Patched.prototype = RealWebSocket.prototype
		Object.assign(Patched, {
			CONNECTING: 0,
			OPEN: 1,
			CLOSING: 2,
			CLOSED: 3,
		})
		globalThis.WebSocket = Patched
	}

	// ── the transport ────────────────────────────────────────────────────────────
	/**
	 * Paths the *node* serves, in the front-door layout `scripts/nginx.nu`
	 * renders from `config/routes.toml` — including the old member-door urls
	 * (`/chunk/app…`), which the node answers with a 302 to `/app/<svc>…`
	 * now that the member UI is a shell island. The one exception is the
	 * guest face: `/chunk/` exactly is the home `app_dist` put in the
	 * bundle. Anything else is an app asset.
	 *
	 * Twin of `is_node_path` in `src-tauri/src/protocol.rs`, which routes
	 * `routing::SERVICES`/`routing::PAGES` (generated by its build.rs from
	 * the same table) for everything that isn't a `fetch`. The two must
	 * agree: a path only one of them claims is a request that behaves
	 * differently depending on which element made it. An init script can't
	 * read the table at runtime, so `bridge.test.js` pins these to it.
	 */
	const NODE_PATH = /^\/(auth|chunk|media|vreji|samn|zarci)\//
	const GUEST_PATH = /^\/(chunk)\/$/
	const is_node_path = (path) => NODE_PATH.test(path) && !GUEST_PATH.test(path)




	/**
	 * The bytes of a binary body, or `undefined` when it isn't one.
	 *
	 * An upload is a `File` in the webview and there is no honest way to make
	 * that text, so it rides as base64 (`body_base64` in `http.rs`).
	 * `FormData` is deliberately not handled: encoding multipart by hand here
	 * would be a second implementation of something the platform does, and
	 * nothing in these bundles sends one to a node path.
	 */
	const bytes_of = async (body) => {
		if (body instanceof ArrayBuffer) return new Uint8Array(body)
		if (ArrayBuffer.isView(body))
			return new Uint8Array(body.buffer, body.byteOffset, body.byteLength)
		if (typeof Blob !== "undefined" && body instanceof Blob)
			return new Uint8Array(await body.arrayBuffer())
		return undefined
	}
	/** In chunks: `String.fromCharCode(...bytes)` blows the argument limit */
	const to_base64 = (bytes) => {
		let s = ""
		for (let i = 0; i < bytes.length; i += 0x8000)
			s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000))
		return btoa(s)
	}

	/**
	 * fetch-shaped, over the core's HTTP transport (cookie included).
	 * Text bodies stay text — JSON APIs and form posts, which is everything
	 * `fetchE`/`fetchJson` send — and a `File`/`Blob`/`ArrayBuffer` rides as
	 * base64, so an upload from inside the shell works like one anywhere else.
	 */
	const bridge_fetch = async (input, init = {}) => {
		const raw = init.body
		const text = raw == null || typeof raw === "string"
		const bytes = text ? undefined : await bytes_of(raw)
		if (!text && !bytes) {
			throw new TypeError(
				`The shell's transport carries text and bytes, not ${
					raw?.constructor?.name ?? typeof raw
				}`
			)
		}
		const headers = []
		const h = init.headers
		if (h) {
			if (typeof h.forEach === "function" && !Array.isArray(h))
				h.forEach((v, k) => headers.push([String(k), String(v)]))
			else
				for (const [k, v] of Array.isArray(h) ? h : Object.entries(h))
					headers.push([String(k), String(v)])
		}
		// What the browser's `fetch` would have inferred from the Blob itself
		if (bytes && raw?.type && !headers.some(([k]) => /^content-type$/i.test(k)))
			headers.push(["content-type", raw.type])
		const request = {
			method: (init.method ?? "GET").toUpperCase(),
			url: String(input),
			headers,
			body: bytes ? null : raw ?? null,
			body_base64: bytes ? to_base64(bytes) : null,
		}
		let reply
		try {
			reply = await invoke("http_fetch", { request })
		} catch (reason) {
			// A Response, not a throw: `fetchE` reads `.status` and `.text()`
			// and turns them into a sentence, and "503 nothing answered" is a
			// far better sentence than a TypeError
			return new Response(String(reason), {
				status: 503,
				statusText: "Offline",
			})
		}
		const empty = reply.status === 204 || reply.status === 304
		return new Response(empty ? null : reply.body, {
			status: reply.status,
			statusText: reply.status_text,
			headers: reply.headers,
		})
	}

	/**
	 * `web/common/stores/user.ts` (and anything else we don't own) calls the
	 * bare global `fetch`. The front door (`src-tauri/src/protocol.rs`) would
	 * carry it correctly on its own — but only `http_fetch` keeps the
	 * `Set-Cookie` a login answers with, and only it queues a photo the node
	 * didn't take. So the global stays patched for node paths; assets keep the
	 * real one.
	 */
	const real_fetch = globalThis.fetch?.bind(globalThis)
	if (real_fetch) {
		globalThis.fetch = (input, init) => {
			// A `Request` object keeps the real path: nothing in these bundles
			// builds one for a node path, and guessing at its body would be worse
			// than leaving it alone
			if (typeof input !== "string" && !(input instanceof URL))
				return real_fetch(input, init)
			return is_node_path(path_of(input))
				? bridge_fetch(String(input), init ?? {})
				: real_fetch(input, init)
		}
	}

	// ── the queue ───────────────────────────────────────────────────────────
	const pending_listeners = new Set()
	let last_pending
	listen("talebox://pending", (state) => {
		last_pending = state
		for (const cb of [...pending_listeners]) {
			try {
				cb(state)
			} catch (err) {
				console.error("[talebox] pending listener threw:", err)
			}
		}
	})

	globalThis.__talebox__ = {
		version: 1,
		make_socket: (url) => {
			const stream = stream_of(url)
			console.info(
				`[talebox] the app asked for a socket (${url})` +
					(stream
						? ` — carried on ${stream}`
						: " — a stream the core doesn't carry; it will refuse")
			)
			return new CoreSocket(url, stream)
		},
		fetch: bridge_fetch,
		pending: () => invoke("pending").catch(() => last_pending),
		on_pending(cb) {
			pending_listeners.add(cb)
			// Whatever we already know, so a late subscriber isn't blank
			if (last_pending) Promise.resolve().then(() => cb(last_pending))
			return () => pending_listeners.delete(cb)
		},
		// Not part of the contract, and not needed by it: the shell's own
		// screen (app/src/shell.js) is the only caller.
		invoke,
		listen,
	}

	// Once per page load, at info: an init script that silently failed to run
	// would send every debugging session down the wrong path
	console.info(`[talebox] bridge up on ${globalThis.location?.pathname}`)

	// ── the webview matrix ──────────────────────────────────────────────────
	/**
	 * `history.pushState` is how every SPA route change happens, and a custom
	 * scheme (`tauri://localhost`) is exactly the kind of origin a webview may
	 * refuse it on. Refused silently, the app renders its chrome and no page —
	 * which looks like a data problem and isn't. So it's logged, and a refusal
	 * is loud.
	 */
	for (const name of ["pushState", "replaceState"]) {
		const real = globalThis.history?.[name]?.bind(globalThis.history)
		if (!real) continue
		globalThis.history[name] = (state, title, url) => {
			console.debug(`[talebox] history.${name} -> ${url}`)
			try {
				return real(state, title, url)
			} catch (err) {
				console.error(`[talebox] history.${name}(${url}) was refused:`, err)
				throw err
			}
		}
	}

	/**
	 * What the bundles derive their routing from, in one line, once the page's
	 * own scripts have run. `location.origin` is `null` for a non-special
	 * scheme per the URL spec, `http://tauri.localhost` on Windows/Android, and
	 * whatever each webview decides otherwise — and `web/common/utils/hosts.js`
	 * turns it into `URL_IS_LOCAL`, which decides `PREFIX`, which decides every
	 * router basepath in the app. When a page renders its chrome and no
	 * content, this line is the first thing to read.
	 */
	addEventListener("DOMContentLoaded", () =>
		console.debug(
			`[talebox] env: origin=${globalThis.location?.origin}` +
				` path=${globalThis.location?.pathname}` +
				` PREFIX=${globalThis.PREFIX} URL_IS_LOCAL=${globalThis.URL_IS_LOCAL}`
		)
	)
})()
