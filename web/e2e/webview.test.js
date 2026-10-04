/**
 * Lane 2, the webview seam: the real `bridge.js` and the real stores on top
 * of a real `app_headless` (docs/app_testing.md).
 *
 * Where `shell.test.js` speaks the bin's protocol directly, this loads
 * `app/src/bridge.js` the way `app/src/bridge.test.js` does — eval'd with
 * the globals a webview provides — but with `__TAURI__` proxied to a live
 * bin: `event.listen("talebox://socket")` subscribes to its stdout events,
 * `invoke("socket_send")` writes a line. Above the bridge run the real
 * `@stores/bridge.ts`, `SocketDB` and chunk's `store.js`.
 *
 * The member-facing claims: a note made with the door dark shows up in the
 * store's own views (not merely in a protocol reply), and when the door
 * returns the queue drains and the node really holds the note. Reads are
 * asserted where the member looks — the store's value — and the node is
 * asked again by an independent client.
 *
 * Run with the alias resolve hook (`web/e2e/aliases.mjs`), which is what
 * lets Node import the bundles' spelling: `node --test --import
 * ./web/e2e/aliases.mjs web/e2e/webview.test.js` (`test app`, lane 2).
 *
 * Not covered here, by design: webview-engine differences — the asset
 * protocol, `tauri://localhost` as a storage origin, pushState under wry.
 * That gap stays lane 3 / manual (`app run --bundled`); this lane runs
 * Node, not a browser.
 */
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { mkdtempSync, readFileSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { createInterface } from "node:readline"
import { get } from "svelte/store"
import { CookieJar, read } from "./clients.mjs"
import { door_dark, door_returns } from "./door.mjs"

const BIN = process.env.E2E_APP_BIN
// The lane seeds the box's first (super) user; the store signs in as them.
const USER = process.env.E2E_USER || "ada"
const PASS = process.env.E2E_PASS || "ada-pass-1"
const BASE = process.env.E2E_BASE || "http://chunk.localhost:8123"
const BRIDGE = new URL("../../app/src/bridge.js", import.meta.url)
/** `SocketDB.timeout_ms`: an answer slower than this is a hang to the UI */
const SOCKET_TIMEOUT = 15000
/** Node's own fetch, saved before the bridge patches the global out from under it */
const node_fetch = globalThis.fetch.bind(globalThis)

// A create is a *field* write now (`docs/notes.md`): the store mints an id,
// the fields ride a patch, and the box assembles the note — claim and all —
// where the bytes are. So what is asserted of the node is the fields it
// assembled, never a text this harness typed.
const noteA = { title: "At home", body: "made through the real store\n", parents: [] }
const noteB = { title: "On the train", body: "made with the door dark\n", parents: [] }

/** Every shell we've started, so a failing test can't leave one holding stdio */
const running = new Set()

/**
 * `app_headless`, plus the two seams a webview gets from Tauri: `invoke`
 * becomes a command line, `listen` a subscription to the forwarded events.
 */
class WebviewShell {
	constructor(data) {
		this.events = []
		this.waiters = []
		/** Tauri event name -> callbacks, the shape `event.listen` promises */
		this.listeners = new Map()
		/** `socket_send`s still waiting for an error line, oldest first */
		this.sends = []
		this.errors = []
		this.tags = 0
		running.add(this)
		const env = { ...process.env }
		for (const key of ["TALEBOX_ROOT", "TALEBOX_RECORD", "TALEBOX_DIRECTORY"])
			delete env[key]
		env.TALEBOX_ROOT = process.env.TALEBOX_ROOT
		env.TALEBOX_RECORD = process.env.TALEBOX_RECORD
		env.TALEBOX_DIRECTORY = process.env.TALEBOX_DIRECTORY
		env.TALEBOX_DATA = data
		env.LOG_LEVEL = process.env.LOG_LEVEL || "info"
		this.proc = spawn(BIN, [], { env, stdio: ["pipe", "pipe", "pipe"] })
		this.stderr = ""
		this.proc.stderr.on("data", (b) => (this.stderr += b))
		createInterface({ input: this.proc.stdout }).on("line", (line) => {
			let ev
			try {
				ev = JSON.parse(line)
			} catch {
				return
			}
			this.events.push(ev)
			this.dispatch(ev)
			this.waiters = this.waiters.filter((w) => {
				if (this.events.length > w.since && w.pred(ev)) {
					clearTimeout(w.timer)
					w.resolve(ev)
					return false
				}
				return true
			})
		})
	}
	/**
	 * What Tauri would do with one stdout line: a tagged line is a command
	 * reply and belongs to `invoke`; everything else is an event, delivered
	 * to whoever asked for its `talebox://` name.
	 */
	dispatch(ev) {
		if (ev.tag != null) return
		if (ev.event === "error") {
			const send = this.sends.shift()
			if (send) send.reject(ev.reason ?? "the core refused")
			else this.errors.push(ev.reason)
			return
		}
		for (const cb of this.listeners.get(`talebox://${ev.event}`) ?? []) {
			try {
				cb({ payload: ev })
			} catch (err) {
				console.error("[webview] an event listener threw:", err)
			}
		}
	}
	send(cmd) {
		if (this.proc.stdin.writable) this.proc.stdin.write(JSON.stringify(cmd) + "\n")
	}
	mark() {
		return this.events.length
	}
	waitFor(pred, { since = 0, ms = 20000, what = "event" } = {}) {
		const found = this.events.slice(since).find(pred)
		if (found) return Promise.resolve(found)
		return new Promise((resolve, reject) => {
			const timer = setTimeout(
				() =>
					reject(
						new Error(
							`timed out waiting for ${what}; events since ${since}: ${JSON.stringify(
								this.events.slice(since)
							)}\nstderr: ${this.stderr.slice(-4000)}`
						)
					),
				ms
			)
			this.waiters.push({ pred, resolve, timer, since })
		})
	}
	/** One tagged command, its reply event — the bin's own correlation */
	command(cmd, pred, what, ms = 30000) {
		const tag = `w${++this.tags}`
		const reply = this.waitFor((e) => e.tag === tag && pred(e), { ms, what })
		this.send({ ...cmd, tag })
		return reply
	}
	/** `__TAURI__.core.invoke`, in the commands the bridge actually calls */
	invoke(cmd, args = {}) {
		switch (cmd) {
			case "socket_send": {
				// `commands::socket_send` answers nothing tagged — an error line
				// is the only refusal, and `dispatch` hands it to the oldest send
				const reply = new Promise((resolve, reject) =>
					this.sends.push({ resolve, reject })
				)
				this.send({ cmd: "socket_send", stream: args.stream, text: args.text })
				return reply
			}
			case "http_fetch": {
				const request = args.request ?? {}
				return this.command(
					{ cmd: "http_fetch", ...request },
					(e) => e.event === "http",
					`http_fetch ${request.method} ${request.url}`
				).then((e) =>
					e.error
						? Promise.reject(e.error)
						: {
							status: e.status,
							status_text: e.status_text,
							headers: e.headers,
							body: e.body,
							body_base64: e.body_base64,
						}
				)
			}
			case "pending":
				return this.command(
					{ cmd: "pending" },
					(e) => e.event === "pending",
					"the pending state"
				).then(({ event, tag, ...state }) => state)
			case "family_get":
				return this.command(
					{ cmd: "family_get" },
					(e) => e.event === "family",
					"family_get"
				).then((e) => (e.error ? Promise.reject(e.error) : e.family))
			case "families":
				return this.command(
					{ cmd: "families" },
					(e) => e.event === "families",
					"families"
				).then((e) => (e.error ? Promise.reject(e.error) : e.families))
			case "family_switch":
				return this.command(
					{ cmd: "family_switch", root: args.root },
					(e) => e.event === "family",
					`family_switch ${args.root}`
				).then((e) => (e.error ? Promise.reject(e.error) : e.family))
			// The console bridge and anything else this lane doesn't drive: no
			// command behind it, and nothing under test reads the answer.
			default:
				return Promise.resolve(undefined)
		}
	}
	/** `__TAURI__.event.listen`, promise-of-unlisten and all */
	listen(event, cb) {
		const list = this.listeners.get(event) ?? []
		list.push(cb)
		this.listeners.set(event, list)
		return Promise.resolve(() =>
			this.listeners.set(
				event,
				(this.listeners.get(event) ?? []).filter((f) => f !== cb)
			)
		)
	}
	/** SIGKILL: the phone dying, no chance to tidy up */
	kill() {
		running.delete(this)
		this.proc.kill("SIGKILL")
		return new Promise((r) => this.proc.on("exit", r))
	}
	async stop() {
		running.delete(this)
		if (this.proc.exitCode !== null || this.proc.signalCode) return
		const exited = new Promise((r) => this.proc.on("exit", r))
		const axe = setTimeout(() => this.proc.kill("SIGKILL"), 3000)
		this.send({ cmd: "quit" })
		await exited
		clearTimeout(axe)
	}
}

let dir
/** @type {WebviewShell} */
let shell
/** chunk's real store, and the bridge's own honesty store */
let db
let actions
let notes$
let pending$
let pending_unsub
/** The offline note, for the reunion to look for */
let offline_id
let online_id
/** A second pair of eyes on the node, over Node's own fetch */
let jar

/** What the member's notes view currently holds */
const notes_now = () => get(notes$)

/** Poll a store's value until it is what the member would see */
const until = async (fn, ms, what) => {
	const deadline = Date.now() + ms
	while (Date.now() < deadline) {
		const got = fn()
		if (got) return got
		await new Promise((r) => setTimeout(r, 100))
	}
	throw new Error(
		`timed out waiting for ${what}; notes: ${JSON.stringify(notes_now())}\n` +
			`pending: ${JSON.stringify(get(pending$))}\n` +
			`events: ${JSON.stringify(shell.events.slice(-20))}\n` +
			`stderr: ${shell.stderr.slice(-4000)}`
	)
}

/**
 * The node, asked by an *independent* client. Node's real fetch is called
 * deliberately: the bridge patched the global one, and a request the core
 * carried would not be a second pair of eyes.
 */
const node_req = async (path, opts = {}) => {
	const url = BASE + path
	const headers = { ...opts.headers }
	const cookie = jar.header(url)
	if (cookie) headers.cookie = cookie
	const res = await node_fetch(url, { ...opts, headers, redirect: "manual" })
	jar.store(res.headers.getSetCookie(), url)
	return res
}

before(async () => {
	assert.ok(BIN, "E2E_APP_BIN must point at the app_headless binary")
	assert.ok(process.env.E2E_STACK_DIR, "E2E_STACK_DIR must point at the stack")
	dir = mkdtempSync(join(tmpdir(), "talebox-webview-"))
	shell = new WebviewShell(join(dir, "phone"))
	const ready = await shell.waitFor((e) => e.event === "ready", { what: "ready" })
	assert.equal(
		ready.family?.root?.toLowerCase(),
		process.env.TALEBOX_ROOT?.toLowerCase(),
		`the booted family is the lane's: ${JSON.stringify(ready)}`
	)

	// The globals a webview has, and only what the modules on the way in touch
	globalThis.addEventListener = () => {}
	globalThis.window = globalThis
	globalThis.location = new URL("http://tauri.localhost/app/chunk")
	globalThis.matchMedia = () => ({ matches: false })
	globalThis.localStorage = {
		getItem: () => null,
		setItem: () => {},
		removeItem: () => {},
	}
	globalThis.document = {
		addEventListener: () => {},
		body: { appendChild: () => {} },
		createElement: () => ({ href: "", click() {}, remove() {} }),
	}
	globalThis.history = { pushState() {}, replaceState() {} }
	globalThis.__TAURI__ = {
		core: { invoke: (cmd, args) => shell.invoke(cmd, args) },
		event: { listen: (event, cb) => shell.listen(event, cb) },
	}

	// The real init script, eval'd the way app/src/bridge.test.js does it
	new Function(readFileSync(BRIDGE, "utf8"))()
	assert.equal(globalThis.__talebox__?.version, 1, "the bridge came up")

	// The real stores, imported *after* the bridge exists: `bridge.ts` reads
	// `globalThis.__talebox__` when it is evaluated
	pending$ = (await import("@stores/bridge.ts")).pending$
	pending_unsub = pending$.subscribe(() => {})
	const chunk = await import("../apps/chunk/store.js")
	db = chunk.db
	actions = chunk.actions

	// Sign in through the bridge's own fetch — `fetchE`, the one door every
	// island's writes already take (the cookie is captured by the core)
	const mark = shell.mark()
	const { fetchE } = await import("@utils/network.ts")
	const login = await fetchE("/login", {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify({ user: USER, pass: PASS }),
	})
	assert.equal(login.status, 200, `login through the bridge: ${login.status}`)
	await shell.waitFor((e) => e.event === "status" && e.state === "online", {
		since: mark,
		what: "the wire to come up signed in",
	})

	// The second pair of eyes gets its own session, over Node's own fetch
	jar = new CookieJar()
	const second = await node_req("/login", {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify({ user: USER, pass: PASS }),
	})
	assert.equal(second.status, 200, `the node client's login: ${second.status}`)

	// The list the member reads, subscribed before anything is written
	notes$ = db.subscribeTo("views/notes")
	await until(
		() => Array.isArray(notes_now()),
		20000,
		"views/notes to answer through the bridge"
	)
})

test("online: a note the real store makes lands in its views", async () => {
	const id = await actions.chunks.new(noteA)
	assert.ok(id, "the store minted an id")
	// The write is at home before the node's truth is asked — an ack only
	// ever comes from the node
	await shell.waitFor((e) => e.event === "acked" && e.id === id, {
		ms: 20000,
		what: `the online create ${id} to land`,
	})
	const rows = await until(
		() => {
			const rows = notes_now()
			return Array.isArray(rows) && rows.some((r) => r.id === id) ? rows : undefined
		},
		20000,
		`views/notes to list ${id}`
	)
	assert.ok(rows.some((r) => r.id === id), `the store's list carries ${id}`)

	const at_node = await read(await node_req(`/chunk/chunks/${id}`))
	assert.equal(at_node.status, 200, `the node holds ${id}: ${at_node.text}`)
	assert.match(at_node.json.value, /^# At home$/m)
	assert.match(at_node.json.value, /made through the real store/)
	assert.match(at_node.json.value, new RegExp(`^id: ${id}$`, "m"), "and names itself")
	online_id = id
})

test("door dark: a note the real store makes is in its views, without a hang", async () => {
	await door_dark()
	// The honesty store is the member-facing read of the wire: offline is a
	// fact it says, not one this harness asserts on its behalf
	await until(
		() => get(pending$)?.state === "offline",
		60000,
		"the store to see the dark door"
	)

	const t0 = Date.now()
	const id = await actions.chunks.new(noteB)
	assert.ok(id, "the store mints an id offline")
	const rows = await until(
		() => {
			const rows = notes_now()
			return Array.isArray(rows) && rows.some((r) => r.id === id) ? rows : undefined
		},
		45000,
		`views/notes to carry the offline create ${id}`
	)
	const elapsed = Date.now() - t0
	assert.ok(
		elapsed < SOCKET_TIMEOUT,
		`the view answered in ${elapsed}ms — the UI gives up at ${SOCKET_TIMEOUT}`
	)
	// The row a create's patch makes: the box assembles the note from the
	// fields, so the title is a prop and the body is the body's excerpt —
	// never a title glued into the text (core/mod.rs::cached_notes).
	const row = rows.find((r) => r.id === id)
	assert.match(
		String(row.props?.title),
		/On the train/,
		"with the title the create was made with"
	)
	assert.match(
		String(row.body ?? row.value),
		/made with the door dark/,
		"and the body's preview"
	)
	assert.ok(
		rows.some((r) => r.id === online_id),
		"the online note is still listed beside it"
	)
	offline_id = id
})

test("the door returns: the queue drains, and the node holds the note", async () => {
	await door_returns()
	// The real honesty store reports the drain: nothing waiting, online, dated
	await until(
		() => {
			const p = get(pending$)
			return p?.state === "ok" && p.count === 0 && p.synced_at ? p : undefined
		},
		90000,
		"the queue to drain"
	)

	// The store re-asks the way a `chunks` ping makes it: a `chunks/<id>`
	// ping sends every *watched* view back for its answer, so the page has to
	// be watching the list the way a notes screen does. The queue is empty
	// now, so the answer can only be the core's post-drain answer — and it
	// still holds the note.
	const before = notes_now()
	const unwatch = notes$.subscribe(() => {})
	db.maybe_request_views()
	await until(
		() => {
			const rows = notes_now()
			return rows !== before && rows.some((r) => r.id === offline_id)
				? rows
				: undefined
		},
		20000,
		"views/notes to re-read with the landed note"
	)
	unwatch()

	// The node's truth, independently asked: the queued fields really landed
	const kept = await read(await node_req(`/chunk/chunks/${offline_id}`))
	assert.equal(kept.status, 200, `the node holds ${offline_id}: ${kept.text}`)
	assert.match(kept.json.value, /^# On the train$/m)
	assert.match(kept.json.value, /made with the door dark/)
	assert.match(kept.json.value, new RegExp(`^id: ${offline_id}$`, "m"))
})

after(async () => {
	// Whatever happened, the door comes back for whatever runs next…
	try {
		await door_returns()
	} catch {}
	try {
		db?.detach()
	} catch {}
	pending_unsub?.()
	try {
		await shell?.stop()
	} catch {}
	// …and no child outlives its test run
	await Promise.all([...running].map((s) => s.kill()))
	if (dir) rmSync(dir, { recursive: true, force: true })
})
