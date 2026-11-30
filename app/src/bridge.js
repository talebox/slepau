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
 *     offline-honesty widget and the grey checks;
 *   - `read_path(path)` -> the bytes of one file the person pasted, as
 *     `{name, type, size, bytes}` — a power only the shell has, running as
 *     them (`src-tauri/src/commands.rs`'s `read_path`);
 *   - `download(href, name)` -> save a download the WebView started and no
 *     click explains, through the core's own fetch and the member's sheet
 *     (the Android listener is the only caller; `Downloads.kt`);
 *   - `on_resume(cb)` -> the page came back after the shell froze it, which a
 *     socket the core carries can hear from nowhere else (see below);
 *   - `now_playing(state)` / `now_playing_clear()` / `on_media(cb)` -> the
 *     phone's media notification, both ways: one sound as the shade draws it,
 *     and the keys it presses back (`NowPlaying.kt`, `commands::now_playing`).
 *   - the screen's remote (`talebox://key`) -> the page's own `keydown`/`keyup`
 *     (`Vidni.kt`, `MainActivity.dispatchKeyEvent`): a television's D-pad is the
 *     room's keymap (`Vidni.svelte`) and never the WebView's focus walk.
 *
 * …and the family seam — `family()`, `families()`, `switch_family(root)`,
 * and `nearby()` (the boxes in this house, for an install that knows no
 * family: one UDP probe, `docs/vidni.md` §7.9) — where `origin.js` and the
 * identity card's switcher read and move between the families this install
 * holds, and the first-run screen finds an address nobody told it.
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
			// Fast for the first ~2s (the API is normally one tick away), then
			// slow, indefinitely. A timer that never stops is its own bug — but
			// this one stops the moment it succeeds and dies with the page, and
			// the alternative is a bridge that went permanently, silently deaf.
			let tries = 0
			const poll = () => {
				const l = tauri()?.event?.listen
				if (l) {
					if (tries >= 100)
						console.info("[talebox] the event API showed up; the bridge hears")
					return resolve(deliver(l))
				}
				if (++tries === 100)
					console.error(
						"[talebox] no event API after 2s; the bridge retries every 1s"
					)
				setTimeout(poll, tries < 100 ? 20 : 1000)
			}
			setTimeout(poll, 20)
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
	 * The streams the core carries — `STREAM` and `SECONDARY_STREAMS`
	 * (kurji's and tavla's) in `src-tauri/src/core.rs`.
	 *
	 * A page holds more than one `SocketDB`: chunk's editor pulls in
	 * `MediaPicker.svelte`, which brings kurji's store and its
	 * `/kurji/stream`. They can't simply share one channel — every core
	 * message reaches every bridge socket, and two `SocketDB`s each
	 * numbering their ids from 1 would answer each other's requests. So
	 * every message names its **stream**, in both directions: `socket_send`
	 * routes it to that service's connection, and a reply is delivered only
	 * to the socket that stream belongs to.
	 *
	 * A stream we still don't carry (vreji, samn, zarci) gets a socket that
	 * refuses (see `_refuse`) rather than one that lies in either direction.
	 */
	const CARRIED = ["/chunk/stream", "/kurji/stream", "/tavla/stream"]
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
				(reason) => {
					console.warn("[talebox] the core refused a message:", reason)
					// …and the caller hears it now, in the core's own words. A
					// refusal that was only a log left `SocketDB` waiting out its
					// generic 15s timeout with the one sentence that said why
					// sitting in the console (robustness 2026-09-06, WEB-8c).
					this._refuse(String(text), String(reason?.message ?? reason))
				}
			)
		}
		/**
		 * A message the core won't carry — a stream it doesn't hold, or a
		 * `socket_send` it refused — answered in the node's own error shape.
		 * Anything expecting a reply gets a sentence it can show; a
		 * fire-and-forget subscription request simply stays empty, which is what
		 * "the app doesn't do this yet" honestly looks like. Silence would strand
		 * `SocketDB`'s callback until its 15s timeout, and a fake `Ok` would be
		 * us inventing data.
		 */
		_refuse(text, why) {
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
				value: JSON.stringify(why ?? `The app doesn't carry ${service} yet`),
			}
			// A microtask, so the answer never lands before `send` returns
			Promise.resolve().then(() => this._deliver(JSON.stringify(out)))
		}
		close() {
			if (this.readyState === 3) return
			// Nothing in the core ever closes this; only the app can. Today
			// that's mostly the socket store's idle grace churning a free socket
			// (being fixed in parallel to not release injected sockets at all),
			// so it's debug, not a warning. A close with no bridge line above it
			// still means the app never got a bridge socket in the first place.
			console.debug("[talebox] the app closed the bridge socket")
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
	const NODE_PATH = /^\/(auth|chunk|kurji|tavla|vreji|samn|zarci|progra)\//
	const GUEST_PATH = /^\/(chunk)\/$/
	// The node's own lanes ([front].release in the table): not a slepau, but
	// the node answers — the update strip reads `/release/latest` and saves
	// `/release/apk` / `/release/artifact/…` through here.
	const NODE_OWN = /^\/(release)\//
	const is_node_path = (path) =>
		NODE_OWN.test(path) || (NODE_PATH.test(path) && !GUEST_PATH.test(path))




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
	/** The reverse — `charCodeAt` is per character, so no chunk to blow */
	const from_base64 = (b64) => {
		const s = atob(b64)
		const bytes = new Uint8Array(s.length)
		for (let i = 0; i < s.length; i++) bytes[i] = s.charCodeAt(i)
		return bytes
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
		// Statuses a Response never carries a body on — the constructor
		// throws if handed one
		const empty = [101, 103, 204, 205, 304].includes(reply.status)
		// `body_base64` is `http.rs` saying the body wasn't text: an image, a
		// download — the bytes ride exactly as the node sent them
		const body = empty
			? null
			: typeof reply.body_base64 === "string"
			? from_base64(reply.body_base64)
			: reply.body
		// A Response, not a throw, here either: `new Response` refuses any
		// status outside 200..599 (101/103 above included — losing the body
		// wouldn't have saved them), and "502 upstream said 101" is a far
		// better sentence than a RangeError
		if (reply.status < 200 || reply.status > 599)
			return new Response(body, {
				status: 502,
				statusText: `upstream said ${reply.status}`,
				headers: reply.headers,
			})
		return new Response(body, {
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
	/**
	 * The family's box origin, so an absolute URL on it is still ours to
	 * carry. `family_get` reports the base the core is standing on (the box
	 * that answered, else the first road its record offers); resolved once at
	 * boot and re-resolved on the pending events that already flow — no new
	 * machinery, and an origin stale for a beat just means the real fetch
	 * carries a request the core would have. Rare, and honest either way.
	 * (Share links from `last_good`'s base are F6's `origin.js`.)
	 */
	let family_origin
	const resolve_family_origin = () =>
		invoke("family_get").then(
			(info) => {
				if (info?.at) family_origin = new URL(info.at).origin
			},
			() => {}
		)
	resolve_family_origin()
	/**
	 * Is this url ours to route at all? Relative, the page's own origin, or
	 * the family's box. `fetch("https://example.com/kurji/x")` matches
	 * NODE_PATH by path alone, and over the core it would come back a
	 * fabricated 503 — a foreign origin belongs to the real fetch, untouched.
	 */
	const ours = (input) => {
		const url = String(input)
		if (url.startsWith("/")) return true
		try {
			const origin = new URL(url, globalThis.location?.href).origin
			return (
				origin === globalThis.location?.origin ||
				(!!family_origin && origin === family_origin)
			)
		} catch {
			return false
		}
	}
	const real_fetch = globalThis.fetch?.bind(globalThis)
	if (real_fetch) {
		globalThis.fetch = (input, init) => {
			// A `Request` object keeps the real path: nothing in these bundles
			// builds one for a node path, and guessing at its body would be worse
			// than leaving it alone
			if (typeof input !== "string" && !(input instanceof URL))
				return real_fetch(input, init)
			return ours(input) && is_node_path(path_of(input))
				? bridge_fetch(String(input), init ?? {})
				: real_fetch(input, init)
		}
	}

	// ── downloads ────────────────────────────────────────────────
	/**
	 * The one way a download is saved: the core fetches the bytes with its
	 * own cookie and the member's own sheet (`commands::download`) writes
	 * them where they choose. Everything else is a lie about the network —
	 * wry ships no download behaviour at all, and Chrome has none of the
	 * family's keys.
	 *
	 * An `<a download>` is not a `fetch` — it never reaches the patch above —
	 * so the click is carried here instead (capture phase, so a bundle's own
	 * handling can't navigate first): Home's "Download my data", kurji's
	 * `?raw=true` links, the strip's bundles. On a phone the WebView's own
	 * listener talks to this same function for the downloads *no click
	 * explains* — a navigation a node answers with `Content-Disposition:
	 * attachment` above all (`Downloads.kt`, the Android half wry never had).
	 *
	 * Ours only, and a node path only: a URL off our origin, or a path the
	 * bundle owns, is not the core's to carry and is left to the webview's
	 * own road (`lib.rs::external` calls the same split for a navigation).
	 * Answers whether it took the download.
	 */
	const download = (href, name) => {
		const url = new URL(String(href), globalThis.location?.href)
		if (!ours(url.href) || !is_node_path(path_of(url.href))) return false
		invoke("download", {
			url: url.pathname + url.search,
			name: name || null,
		}).catch((err) =>
			console.error(`[talebox] couldn't save ${href}:`, err)
		)
		return true
	}
	globalThis.document?.addEventListener(
		"click",
		(e) => {
			const a = e.target?.closest?.("a[download]")
			if (a?.href && download(a.href, a.download)) e.preventDefault()
		},
		true
	)

	// ── a notice, clicked ───────────────────────────────────────────────────
	/**
	 * Someone clicked a notification. The core says *where* (it builds the
	 * shell's own paths in `notify.rs`, because an init script can't import
	 * `app_href`); this decides *how*, and the how matters: the shell swaps
	 * islands in `show()`, which only the document's `<a>`-click delegator
	 * calls alongside `navigate()`. A `history.pushState` here would move
	 * the URL and leave the old island mounted, rendering nothing — the one
	 * routing footgun this codebase has (AGENTS.md, "Shell & island
	 * navigation"). So: click a real anchor and let the shell do its job.
	 *
	 * On a page with no delegator — the first-run screen — the same click
	 * is an ordinary navigation, which is also right.
	 *
	 * **A cold start is the other half, and it is why the core stores as well
	 * as emits.** A tap that launched the app lands in `MainActivity.onCreate`,
	 * before this script — let alone this listener — is up, and Tauri does not
	 * replay an event to a listener that was not registered yet: the emit goes
	 * into the void and the shell lands on the place it remembered instead
	 * (`shell.js`'s `open_notes`). So the core keeps the last path beside a seq
	 * (`notify::open`) and this is the read that takes it once, below
	 * (`open_current`). The seq is what makes the warm emit and the queued read
	 * of the same tap apply exactly once between them.
	 */
	let opened_seq = 0
	const open_path = (m) => {
		const seq = Number(m?.seq) || 0
		const path = typeof m === "string" ? m : m?.path
		// The same tap, already acted on: the cold-start read and the emit are
		// one path and one stamp, whichever of them arrives first
		if (seq && seq <= opened_seq) return
		// Ours, absolute, and not a protocol-relative `//host` in disguise
		if (typeof path !== "string" || !path.startsWith("/") || path.startsWith("//"))
			return
		opened_seq = Math.max(opened_seq, seq)
		// The tap is where this app is going, so the place it remembers is that
		// place: the shell hands over to `talebox:last_path` a moment later
		// (`shell.js`'s `open_notes`), and without this it would hand over to
		// the *old* place — overwriting the tap, which is the very failure a
		// cold start had.
		remember(path)
		const doc = globalThis.document
		// A page that is up has a body to click in, and the shell's own
		// delegator does the island swap (`show()` as well as `navigate()`).
		// An init script runs before the document has a body, and a cold
		// start's tap is exactly that early: there is no island mounted to
		// keep, so the ordinary navigation is the whole of it — and issuing it
		// now is what beats the shell's own hand-over.
		if (!doc?.body) {
			globalThis.location.href = path
			return
		}
		const a = doc.createElement("a")
		a.href = path
		// **An outside landing**, marked for the shell: the page the person is on
		// (or a cold start's first URL) is not the target's ancestor, so the shell
		// keeps the island's own front beneath it (`apps/talebox/shell.js`,
		// `land_outside`) before the target. A click that is not marked is the
		// shell's own internal navigation and owes nothing.
		a.dataset.landing = "outside"
		doc.body.appendChild(a)
		// Synchronous: the delegator sees the anchor before it's gone
		a.click()
		a.remove()
	}
	listen("talebox://open", open_path)
	// A cold start's tap arrived before this listener existed; the core kept
	// it, and this is the read that takes it. Takes, never peeks: a page
	// reload re-opens nothing.
	invoke("open_current").then(open_path, () => {})

	// ── the queue ───────────────────────────────────────────────────────────
	const pending_listeners = new Set()
	let last_pending
	listen("talebox://pending", (state) => {
		last_pending = state
		// The shell may have switched families (`family_set`); this event
		// fires often and costs one invoke — enough to keep `family_origin`
		// honest
		resolve_family_origin()
		for (const cb of [...pending_listeners]) {
			try {
				cb(state)
			} catch (err) {
				console.error("[talebox] pending listener threw:", err)
			}
		}
	})

	// ── the page is back ───────────────────────────────────────────────────
	/**
	 * The shell resumed the webview after freezing it (`src-tauri/src/lib.rs`'s
	 * mobile `WindowEvent::Resumed` arm, `talebox://resumed`). On Android the
	 * WebView delivers `focus` but drops `visibilitychange`'s "visible" edge,
	 * so this is the reliable one.
	 *
	 * It has to exist because a socket the core carries never closes
	 * (`CoreSocket` above): the page can be told a wire lapsed in no other way,
	 * and a ping that went out while it was frozen was dropped. This says "ask
	 * again" — `SocketDB.refresh` does the asking, and the browser's own edge
	 * (`visibilitychange`/`focus`, `stores/socket.ts`) is the same call.
	 */
	const resume_listeners = new Set()
	listen("talebox://resumed", () => {
		for (const cb of [...resume_listeners]) {
			try {
				cb()
			} catch (err) {
				console.error("[talebox] resume listener threw:", err)
			}
		}
	})

	// ── the sound's own transport ───────────────────────────────────────────
	/**
	 * **The phone's media notification, both ways** (`NowPlaying.kt`).
	 *
	 * `now_playing(state)` is one sound as the system's card draws it: the page
	 * already says all of it to `navigator.mediaSession` (`stores/sound.js`),
	 * which a browser turns into a lock screen by itself and the Android WebView
	 * cannot hear at all. `now_playing_clear()` is the sound being over.
	 *
	 * The keys come back on `talebox://media` — `Playing.report` (JNI) →
	 * `commands::media` → `core::emit` — because the page is the only thing that
	 * can press its own transport: `stores/sound.js` registers its handler table
	 * here, so the shade's play is the page's play.
	 *
	 * A notification is an ornament on the sound: a rejected invoke is logged and
	 * never a reason for the page to stop.
	 */
	const now_playing = (state) =>
		invoke("now_playing", { args: state }).catch((err) =>
			console.warn("[talebox] no media notification:", err)
		)
	const now_playing_clear = () =>
		invoke("now_playing_clear").catch(() => {})
	const media_listeners = new Set()
	listen("talebox://media", (cmd) => {
		for (const cb of [...media_listeners]) {
			try {
				cb(cmd)
			} catch (err) {
				console.error("[talebox] media listener threw:", err)
			}
		}
	})

	// ── the room's remote ───────────────────────────────────────────────────
	/**
	 * **A screen's remote key, replayed as the page's own** (`docs/vidni.md`
	 * §7.3, `MainActivity.dispatchKeyEvent`): a television's centre and its
	 * vertical pair never reach the WebView, because the WebView's own answer to
	 * them is the browser's — centre raises a click on whatever has the focus, and
	 * up/down walk it. The room has exactly **one** key handler (`Vidni.svelte`'s
	 * `on_keys`), so the key is replayed here as the `keydown`/`keyup` a keyboard
	 * would send and the page's own table decides what it means; a second road
	 * that pressed an act directly would be a second keymap, and the two would
	 * drift.
	 *
	 * **The Android event is consumed**, which is what keeps one press from being
	 * answered twice: Kotlin returns `true` from `dispatchKeyEvent` and only then
	 * calls `Remote.key`, so the WebView never delivers its own copy — this replay
	 * is the only one the page hears.
	 */
	const key_event = (cmd) => {
		// outside a webview (a test, a shell with no DOM) there is nothing to send
		// a key to
		if (typeof KeyboardEvent !== "function") return
		const target = globalThis.document
		if (typeof target?.dispatchEvent !== "function") return
		target.dispatchEvent(
			new KeyboardEvent(cmd?.phase === "up" ? "keyup" : "keydown", {
				key: String(cmd?.key ?? ""),
				repeat: !!cmd?.repeat,
				bubbles: true,
				cancelable: true,
			})
		)
	}
	listen("talebox://key", key_event)

	globalThis.__talebox__ = {
		version: 1,
		// A download the WebView started and no click explains, handed back
		// by the Android listener (`Downloads.kt`). Not part of the page
		// contract store-side; the file's own click delegator is the other
		// caller, and both end in `commands::download`.
		download,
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
		// One path the person pasted — a `file://` URL or an absolute path.
		// Plumbing, no logic: the core refuses in its own sentence, and the
		// page turns the answer into the `File` the upload door takes
		// (`common/stores/bridge.ts`'s `file_of`).
		read_path: (path) => invoke("read_path", { path }),
		// What this install holds: the family the core is standing in, the
		// list the identity card's switcher shows, and the quiet sibling of
		// `family_set` that moves between them. A switch is the same boot
		// ladder as a first run, from the key alone — the cached record is
		// the road, so it works with nothing answering.
		family: () => invoke("family_get"),
		families: () => invoke("families"),
		switch_family: (root) => invoke("family_switch", { root }),
		// **The boxes in this house** (`docs/vidni.md` §7.9) — the one question
		// an install that knows no family can ask. One probe out, a list back;
		// it grants nothing, and picking a row is a `family_set` like any paste.
		// A browser has no UDP and so no such seam: the paste stays its road.
		nearby: () => invoke("nearby"),
		// What build is running and for which machine — the home island's
		// update strip compares this against the node's `/release/latest` —
		// beside the pose (`docs/vidni.md` §1): the resolved answer, the word
		// saved behind it, and whether a hand could drive a screen here. The
		// page draws `pose` and decides nothing.
		app_info: () =>
			invoke("shell_state").then((s) => ({
				version: s.version,
				target: s.target,
				pose: s.pose,
				word: s.word,
				touch: s.touch,
				// This device's own name — the id a cue is addressed to
				// (`docs/vidni.md` §7.1: `stage/{device}` and `cue/{device}`), never
				// a credential.
				device: s.device,
			})),
		// The account page's row writes the member's word back, and the answer
		// comes with it so the pose changes without a second read.
		device_word: (word) => invoke("device_word", { word }),
		// **The pose said to this window** (`commands::screen_awake`): a screen
		// keeps its display lit, a hand clears the flag and sleeps. A dumb setter —
		// the page and `resolve` already decided the pose.
		screen_awake: (awake) => invoke("screen_awake", { awake }),
		on_pending(cb) {
			pending_listeners.add(cb)
			// Whatever we already know, so a late subscriber isn't blank
			if (last_pending) Promise.resolve().then(() => cb(last_pending))
			return () => pending_listeners.delete(cb)
		},
		/** The shell came back; no payload, and nothing to hand a late subscriber */
		on_resume(cb) {
			resume_listeners.add(cb)
			return () => resume_listeners.delete(cb)
		},
		// One sound, as the system's media card draws it, and the sound being
		// over: `commands::now_playing` / `now_playing_clear` → Kotlin
		// `Playing`. Silence on every platform whose browser already draws one.
		now_playing,
		now_playing_clear,
		/** The card's own transport keys; no payload to hand a late subscriber */
		on_media(cb) {
			media_listeners.add(cb)
			return () => media_listeners.delete(cb)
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
	/**
	 * Where the member is, remembered across a process death. Android kills
	 * a cached app without ceremony, and reopening is a cold boot to `/`;
	 * the shell (app/src/shell.js) reads this back and lands where they left
	 * off. Only the SPA shell's paths are places worth going back to —
	 * `/login`/`/logout` mid-flow isn't one, and neither is the first-run
	 * screen. Storage is behind a try/catch: an init script can run where
	 * touching localStorage throws.
	 */
	const LAST_PATH = "talebox:last_path"
	const is_place = (path) =>
		(path === "/app" || path.startsWith("/app/")) &&
		!/^\/log(in|out)(\/|$)/.test(path)
	const remember = (url) => {
		try {
			const u = new URL(url ?? "", globalThis.location?.href)
			if (!is_place(u.pathname)) return
			localStorage.setItem(LAST_PATH, u.pathname + u.search + u.hash)
		} catch {}
	}
	addEventListener("popstate", () => remember(globalThis.location?.href))

	for (const name of ["pushState", "replaceState"]) {
		const real = globalThis.history?.[name]?.bind(globalThis.history)
		if (!real) continue
		globalThis.history[name] = (state, title, url) => {
			console.debug(`[talebox] history.${name} -> ${url}`)
			try {
				const out = real(state, title, url)
				remember(url ?? globalThis.location?.href)
				return out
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
