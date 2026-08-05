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

	// ── the socket ──────────────────────────────────────────────────────────
	/** Every live bridge socket, so one IPC listener feeds them all */
	const sockets = new Set()
	listen("talebox://socket", (text) => {
		for (const s of sockets) s._deliver(text)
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
		constructor(url) {
			this.url = url
			this.binaryType = "arraybuffer"
			this.readyState = 0 // CONNECTING
			this._listeners = { open: [], close: [], message: [], error: [] }
			sockets.add(this)
			// A microtask, so listeners added right after `new` are there
			Promise.resolve().then(() => {
				if (this.readyState !== 0) return
				this.readyState = 1 // OPEN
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
			invoke("socket_send", { text: String(text) }).catch((reason) =>
				console.warn("[talebox] the core refused a message:", reason)
			)
		}
		close() {
			if (this.readyState === 3) return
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

	// ── the transport ───────────────────────────────────────────────────────
	/**
	 * Paths the *node* serves, in the layout `config/nginx/sites/monolithic.conf`
	 * defines — and their exceptions, which are pages this shell serves
	 * itself (`/chunk/app`, `/chunk/`, …). Anything else is an app asset and
	 * belongs to Tauri's own protocol.
	 */
	const NODE_PATH = /^\/(auth|chunk|media|vreji|zarci|samn)\//
	const APP_PATH = /^\/(auth|chunk|media)\/(app|$)/
	const is_node_path = (path) => NODE_PATH.test(path) && !APP_PATH.test(path)

	const path_of = (input) => {
		const url = String(input)
		if (url.startsWith("/")) return url.split(/[?#]/)[0]
		try {
			return new URL(url, globalThis.location?.href).pathname
		} catch {
			return url
		}
	}

	/**
	 * fetch-shaped. Text bodies only: JSON APIs and form posts, which is
	 * everything `fetchE`/`fetchJson` send. Uploads go through
	 * `post_progress` (XHR) and media bytes are still a browser-only story —
	 * a known gap, written down rather than papered over.
	 */
	const bridge_fetch = async (input, init = {}) => {
		const body = init.body
		if (body != null && typeof body !== "string") {
			throw new TypeError(
				"The shell's transport carries text bodies only (this one isn't)"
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
		const request = {
			method: (init.method ?? "GET").toUpperCase(),
			url: String(input),
			headers,
			body: body ?? null,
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
	 * bare global `fetch`, which in here would hit Tauri's asset protocol and
	 * get index.html back with a cheerful 200. So the global is patched for
	 * node paths only; assets keep the real one.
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
		make_socket: (url) => new CoreSocket(url),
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
})()
