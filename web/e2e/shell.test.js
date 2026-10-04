/**
 * The app shell, headless, over the real stack (docs/app_testing.md, lane 1).
 *
 * Drives `app_headless` — the real Shell: core.rs, commands.rs, http.rs,
 * blob_cache — against the stack lane's nginx + auth/chunk/kurji, with
 * airplane mode as a scenario step: the harness owns the door (door.mjs),
 * so "the box goes dark" happens *mid-session*, against caches the shell
 * already holds.
 *
 * Key first: the lane exports the stack's `TALEBOX_ROOT` (from its
 * `root.pub`) and `TALEBOX_RECORD` (its signed `fed/doc.json`), and the
 * shell boots from those — never from an address. `TALEBOX_DIRECTORY=0`
 * keeps the boot hermetic. One walkthrough, in order: a typed family key
 * boots with no address; sign in and prime online; door dark; the four
 * offline seams (create shows, delete leaves, media view answers, seen
 * bytes serve); door back — journal drains, then deletes, then the mirror;
 * a cold boot from the cached record while the door is dark.
 */
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { createInterface } from "node:readline"
import { CookieJar, read, req, login, quint, note } from "./clients.mjs"
import { door_dark, door_returns, door_stalled, door_wakes } from "./door.mjs"

const BIN = process.env.E2E_APP_BIN
// The lane seeds the box's first (super) user; the shell signs in as them.
const USER = process.env.E2E_USER || "ada"
const PASS = process.env.E2E_PASS || "ada-pass-1"

const CHUNK_STREAM = "/chunk/stream"
const KURJI_STREAM = "/kurji/stream"
/** `SocketDB.timeout_ms`: an answer slower than this is a hang to the UI */
const SOCKET_TIMEOUT = 15000

/** A real 1×1 PNG, so kurji's planner has an image and not just bytes */
const PNG = Buffer.from(
	"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
	"base64"
)

/** Every shell we've started, so a failing test can't leave one holding stdio */
const running = new Set()

/**
 * One run of the app shell. Its data dir survives `stop()`, so a scenario
 * can kill it and start a fresh one over the same journal and caches.
 *
 * The family env defaults to the lane's; a scenario passes `{root: null}`
 * for a genuinely fresh install (no key) or `{record: null}` for a boot
 * that only has the cached record.
 */
class Shell {
	constructor(data, family = {}) {
		this.events = []
		this.waiters = []
		this.tags = 0
		this.ids = 0
		running.add(this)
		const env = { ...process.env }
		for (const key of ["TALEBOX_ROOT", "TALEBOX_RECORD", "TALEBOX_DIRECTORY"])
			delete env[key]
		if (family.root !== null)
			env.TALEBOX_ROOT = family.root ?? process.env.TALEBOX_ROOT
		if (family.record !== null)
			env.TALEBOX_RECORD = family.record ?? process.env.TALEBOX_RECORD
		if (family.directory !== null)
			env.TALEBOX_DIRECTORY = family.directory ?? process.env.TALEBOX_DIRECTORY
		for (const key of Object.keys(env))
			if (env[key] === undefined) delete env[key]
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
	send(cmd) {
		if (this.proc.stdin.writable) this.proc.stdin.write(JSON.stringify(cmd) + "\n")
	}
	/** A bookmark: `waitFor(…, {since: mark})` only matches what comes after */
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
	/** The bridge's `fetch`: answers `{status, headers, body…}` or `{error}` */
	http(request, ms = 30000) {
		const tag = `h${++this.tags}`
		const reply = this.waitFor((e) => e.event === "http" && e.tag === tag, {
			ms,
			what: `http ${request.method} ${request.url}`,
		})
		this.send({ cmd: "http_fetch", tag, ...request })
		return reply
	}
	/** The custom-scheme door: what an `<img src>` would get */
	door(method, path, ms = 30000) {
		const tag = `d${++this.tags}`
		const reply = this.waitFor((e) => e.event === "door" && e.tag === tag, {
			ms,
			what: `door ${method} ${path}`,
		})
		this.send({ cmd: "front_door", tag, method, path })
		return reply
	}
	/**
	 * One id'd request over the socket seam, the way `SocketDB.send` asks:
	 * the reply comes back as a `socket` event wearing the same id.
	 */
	async request(resource, { value, stream = CHUNK_STREAM, ms = 20000 } = {}) {
		const id = ++this.ids
		const msg = { resource, id }
		if (value !== undefined) msg.value = value
		const reply = this.waitFor(
			(e) =>
				e.event === "socket" &&
				e.stream === stream &&
				parse_socket(e)?.id === id,
			{ ms, what: `a reply for ${resource} on ${stream}` }
		)
		this.send({ cmd: "socket_send", stream, text: JSON.stringify(msg) })
		return parse_socket(await reply)
	}
	pending(ms = 10000) {
		const tag = `p${++this.tags}`
		const reply = this.waitFor((e) => e.event === "pending" && e.tag === tag, {
			ms,
			what: "the pending state",
		})
		this.send({ cmd: "pending", tag })
		return reply
	}
	cached(resource, ms = 10000) {
		const since = this.mark()
		const reply = this.waitFor(
			(e) => e.event === "cached" && e.resource === resource,
			{ since, ms, what: `cached ${resource}` }
		)
		this.send({ cmd: "cached", resource })
		return reply.then((e) => e.value)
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

/** The SocketMessage inside a `socket` event, or undefined */
const parse_socket = (ev) => {
	try {
		return JSON.parse(ev.text)
	} catch {
		return undefined
	}
}

/** The rows a view reply carries */
const rows_of = (msg) => {
	assert.equal(msg.type, "Ok", `an Ok reply, got: ${JSON.stringify(msg)}`)
	const rows = JSON.parse(msg.value)
	assert.ok(Array.isArray(rows), `a list, got: ${msg.value}`)
	return rows
}

/** The rows a paged view reply carries (`views/{id}/paged`'s `data`) */
const page_rows_of = (msg) => {
	assert.equal(msg.type, "Ok", `an Ok reply, got: ${JSON.stringify(msg)}`)
	const page = JSON.parse(msg.value)
	assert.ok(Array.isArray(page.data), `a page, got: ${msg.value}`)
	return page.data
}

let dir
/** @type {Shell} */
let shell
/** A second pair of eyes on the node, over plain HTTP */
const jar = new CookieJar()
/** The photo the shell views online and must still see offline */
let media_id
/** The home view's own page — the one listing a media read rides
 * (`views/{id}/paged`); named by the `views` list's `root` row, once. */
let media_resource

// The walkthrough's notes: A is created online and deleted offline,
// B is created offline and drains home.
const idA = quint()
const idB = quint()
// A `clients.mjs` note: v2 bytes — line 1 is the title, and the block at
// the tail carries the claim (`docs/notes.md`). The shell's whole-value
// door is the mount's and the raw editor's, bytes the node takes as they
// stand — online, a create too.
const noteA = note(idA, "At home", "written online\n")
// B is created the way both field clients create a note: **a field patch**
// under a client-minted id, no base (`docs/offline.md`, "Creates —
// client-minted, journaled"), so the box assembles the note where the
// bytes are. A whole value is somebody's bytes and the notes overlay reads
// no row out of those (`app/src-tauri/src/core/mod.rs::cached_notes`).
const fieldsB = {
	title: "On the train",
	body: "written with the door dark\n",
	parents: [],
}

before(async () => {
	assert.ok(BIN, "E2E_APP_BIN must point at the app_headless binary")
	assert.ok(process.env.E2E_STACK_DIR, "E2E_STACK_DIR must point at the stack")
	dir = mkdtempSync(join(tmpdir(), "talebox-shell-"))

	// The node-side client: the lane seeded USER as the box's first (super)
	// user, so no invite dance is needed.
	await login(jar, USER, PASS)
	// A photo at home, for the media scenarios
	const posted = await read(
		await req(jar, "/kurji/kurji", {
			method: "POST",
			headers: { "content-type": "image/png" },
			body: PNG,
		})
	)
	assert.equal(posted.status, 200, `media post: ${posted.text}`)
	media_id = posted.json.id
	assert.ok(media_id, `the photo has an id: ${posted.text}`)

	shell = new Shell(join(dir, "phone"))
	const ready = await shell.waitFor((e) => e.event === "ready", {
		what: "ready",
	})
	// Key first: the lane's root, and a record the shell booted from — no
	// address was ever handed to it.
	assert.equal(
		ready.family?.root?.toLowerCase(),
		process.env.TALEBOX_ROOT?.toLowerCase(),
		`the booted family is the lane's: ${JSON.stringify(ready)}`
	)
	assert.ok(ready.family?.name, "with a spoken name")
})

/**
 * The first-run screen, in the headless shape the harness can drive: no
 * `TALEBOX_ROOT` at all, then the key typed in (`family_set`). The record
 * file is still there — that is the one road a key alone uses when there is
 * no directory (`TALEBOX_DIRECTORY=0`) and no cache yet.
 */
test("first run: a typed family key boots, no address", async () => {
	const fresh = new Shell(join(dir, "fresh"), { root: null })
	try {
		const ready = await fresh.waitFor((e) => e.event === "ready", {
			what: "ready",
		})
		assert.equal(ready.family?.root, null, "a fresh install holds no family")

		fresh.send({ cmd: "family_set", spec: process.env.TALEBOX_ROOT })
		const set = await fresh.waitFor((e) => e.event === "family", {
			what: "the family to boot",
		})
		assert.equal(set.error, undefined, JSON.stringify(set))
		assert.equal(
			set.family.root?.toLowerCase(),
			process.env.TALEBOX_ROOT?.toLowerCase()
		)
		assert.ok(set.family.at, `a box to dial: ${JSON.stringify(set)}`)

		// The key alone was enough: the shell signs in over the record it
		// booted.
		const mark = fresh.mark()
		const r = await fresh.http({
			method: "POST",
			url: "/login",
			headers: [["content-type", "application/json"]],
			body: JSON.stringify({ user: USER, pass: PASS }),
		})
		assert.equal(r.status, 200, `login on the fresh shell: ${JSON.stringify(r)}`)
		await fresh.waitFor((e) => e.event === "status" && e.state === "online", {
			since: mark,
			what: "the fresh shell's wire to come up",
		})
	} finally {
		await fresh.stop()
	}
})

after(async () => {
	// Whatever happened, the door comes back for the next suite…
	try {
		await door_wakes()
	} catch {}
	try {
		await door_returns()
	} catch {}
	// …and no child outlives its test run
	await Promise.all([...running].map((s) => s.kill()))
	if (dir) rmSync(dir, { recursive: true, force: true })
})

test("online: the shell signs in and primes every mirror", async () => {
	const mark = shell.mark()
	// A login through the bridge's fetch logs *the core* in: the Set-Cookie
	// is captured, never handed to a webview.
	const r = await shell.http({
		method: "POST",
		url: "/login",
		headers: [["content-type", "application/json"]],
		body: JSON.stringify({ user: USER, pass: PASS }),
	})
	assert.equal(r.status, 200, `login through the shell: ${JSON.stringify(r)}`)
	await shell.waitFor((e) => e.event === "status" && e.state === "online", {
		since: mark,
		what: "the wire to come up signed in",
	})

	// A note created the way store.js does it: resource + value, no base
	const created = await shell.request(`chunks/${idA}/value`, { value: noteA })
	assert.equal(created.type, "Ok", `the create is taken: ${JSON.stringify(created)}`)
	await shell.waitFor(
		(e) => e.event === "acked" && e.id === idA && e.outcome === "created",
		{ since: mark, what: "the create to land at home" }
	)

	// The notes list, read once online: this is the mirror the dark-door
	// scenarios lean on
	const notes = rows_of(await shell.request("views/notes"))
	assert.ok(
		notes.some((row) => row.id === idA),
		`views/notes lists ${idA}: ${JSON.stringify(notes)}`
	)

	// kurji's stream answers the home view's own page once, so its cache
	// holds a last-known list of records — the resource every step after
	// this one re-asks (`views` names the floor; `root` is the home view)
	const views = rows_of(await shell.request("views", { stream: KURJI_STREAM }))
	const home = views.find((v) => v.root)
	assert.ok(home, `the views list names the home view: ${JSON.stringify(views)}`)
	media_resource = `views/${home.id}/paged`
	const all = page_rows_of(await shell.request(media_resource, { stream: KURJI_STREAM }))
	assert.ok(
		all.some((row) => row.id === media_id),
		`${media_resource} lists ${media_id}: ${JSON.stringify(all)}`
	)

	// The photo's bytes through the front door, as an <img> would get them
	const seen = await shell.door("GET", `/kurji/kurji/${media_id}?raw=true`)
	assert.equal(seen.status, 200, `media bytes: ${JSON.stringify(seen)}`)
	assert.equal(seen.bytes, PNG.length, "the original, byte for byte")
	assert.ok(!seen.cached, "a live answer, not a replay")
})

test("door dark: an offline create still shows in views/notes", async () => {
	const mark = shell.mark()
	await door_dark()
	await shell.waitFor((e) => e.event === "status" && e.state === "offline", {
		since: mark,
		ms: 50000,
		what: "the shell to notice the door is dark",
	})

	// The shell takes the write — and the journal's own word is the `pending`
	// event that follows, the same signal the app's widget reads
	// (`pending$`, `@stores/bridge.ts`). The list's overlay row is built from
	// the journal's resources (`core/mod.rs::cached_notes`), so *that* is
	// what "the create has landed" means before a read may lean on it.
	const mark2 = shell.mark()
	const created = await shell.request(`chunks/${idB}/patch`, {
		value: JSON.stringify(fieldsB),
	})
	assert.equal(
		created.type,
		"Ok",
		`an offline create is still a create: ${JSON.stringify(created)}`
	)
	await shell.waitFor(
		(e) =>
			e.event === "pending" &&
			(e.resources ?? []).includes(`chunks/${idB}/patch`),
		{ since: mark2, what: "the journal to hold the queued create" }
	)

	// …and the next views/notes read is served (not an error, not a hang),
	// with the minted id riding on top of the mirrored list
	const t0 = Date.now()
	const reply = await shell.request("views/notes", { ms: 45000 })
	const elapsed = Date.now() - t0
	const notes = rows_of(reply)
	assert.ok(
		elapsed < SOCKET_TIMEOUT,
		`the list answered in ${elapsed}ms — the UI gives up at ${SOCKET_TIMEOUT}`
	)
	const fresh = notes.find((row) => row.id === idB)
	assert.ok(fresh, `views/notes carries the offline create: ${JSON.stringify(notes)}`)
	assert.match(
		String(fresh.props?.title),
		/On the train/,
		"with the title the create was made with"
	)
	assert.match(
		String(fresh.body ?? fresh.value),
		/with the door dark/,
		"and the body's preview"
	)
	assert.ok(
		notes.some((row) => row.id === idA),
		"the mirrored note is still there"
	)
})

test("door dark: a queued delete leaves the views at once", async () => {
	const mark = shell.mark()
	const del = await shell.http({
		method: "DELETE",
		url: "/chunk/chunks",
		headers: [["content-type", "application/json"]],
		body: JSON.stringify([idA]),
	})
	assert.equal(del.status, 202, `a queued delete: ${JSON.stringify(del)}`)
	assert.equal(JSON.parse(del.body).queued, true, del.body)

	// The ping the node would have sent, so every open view re-requests —
	// store.js only reacts to this
	await shell.waitFor(
		(e) => {
			if (e.event !== "socket" || e.stream !== CHUNK_STREAM) return false
			const m = parse_socket(e)
			return m?.resource === "chunks" && m.value === undefined && m.id === undefined
		},
		{ since: mark, what: "the chunks ping to reach the webview" }
	)

	// …and what they re-request no longer lists the note
	const notes = rows_of(await shell.request("views/notes", { ms: 45000 }))
	assert.ok(
		!notes.some((row) => row.id === idA),
		`the deleted note is gone from the list: ${JSON.stringify(notes)}`
	)
	assert.ok(
		notes.some((row) => row.id === idB),
		"the offline create still rides on top"
	)

	// The honesty widget counts it
	const pending = await shell.pending()
	assert.ok(
		pending.resources.includes(`chunks/${idA}`),
		`the delete waits, named: ${JSON.stringify(pending)}`
	)
	assert.equal(pending.state, "offline")
})

test("door dark: a media view answers last-known, within the timeout", async () => {
	const t0 = Date.now()
	const reply = await shell.request(media_resource, {
		stream: KURJI_STREAM,
		ms: 45000,
	})
	const elapsed = Date.now() - t0
	const all = page_rows_of(reply)
	assert.ok(
		elapsed < SOCKET_TIMEOUT,
		`the media view answered in ${elapsed}ms — the UI gives up at ${SOCKET_TIMEOUT}`
	)
	assert.ok(
		all.some((row) => row.id === media_id),
		`the last-known list still shows the photo: ${JSON.stringify(all)}`
	)
})

test("door dark: seen photo bytes still serve", async () => {
	const seen = await shell.door("GET", `/kurji/kurji/${media_id}?raw=true`)
	assert.equal(seen.status, 200, `a seen photo shows offline: ${JSON.stringify(seen)}`)
	assert.equal(seen.cached, true, "and says it's a replay (x-talebox-cached)")
	assert.equal(seen.bytes, PNG.length, "the same bytes it saw online")
})

test("the door returns: journal drains, then deletes, then the mirror", async () => {
	const mark = shell.mark()
	await door_returns()
	await shell.waitFor((e) => e.event === "status" && e.state === "online", {
		since: mark,
		ms: 90000,
		what: "the shell to reconnect",
	})

	// The queued create lands first…
	await shell.waitFor(
		(e) => e.event === "acked" && e.id === idB && e.outcome === "created",
		{ since: mark, ms: 30000, what: "the offline create to land" }
	)
	// …and only then may the delete queue drain (a queued create must never
	// be deleted before it lands). The first empty queue implies both.
	await shell.waitFor((e) => e.event === "pending" && e.count === 0 && !e.tag, {
		since: mark,
		ms: 30000,
		what: "the whole queue to drain",
	})
	const acked_at = shell.events.findIndex(
		(e, i) => i >= mark && e.event === "acked" && e.id === idB
	)
	const drained_at = shell.events.findIndex(
		(e, i) => i >= mark && e.event === "pending" && e.count === 0 && !e.tag
	)
	assert.ok(
		acked_at < drained_at,
		`the journal (${acked_at}) drains before the deletes (${drained_at})`
	)

	// The node's truth, asked directly: the delete really happened, the
	// create really landed
	const gone = await read(await req(jar, `/chunk/chunks/${idA}`))
	assert.notEqual(gone.status, 200, `the node lost ${idA}: ${gone.text}`)
	const kept = await read(await req(jar, `/chunk/chunks/${idB}`))
	assert.equal(kept.status, 200, `the node holds ${idB}: ${kept.text}`)
	assert.match(kept.json.value, /^# On the train$/m)
	assert.match(kept.json.value, /written with the door dark/)
	assert.match(kept.json.value, new RegExp(`^id: ${idB}$`, "m"))

	// The resync walked the mirror: views/notes is re-cached with the node's
	// own row for the landed create, and without the deleted one
	const until = Date.now() + 20000
	let rows = []
	while (Date.now() < until) {
		const cached = await shell.cached("views/notes")
		rows = cached ? JSON.parse(cached) : []
		if (rows.some((r) => r.id === idB) && !rows.some((r) => r.id === idA)) break
		await new Promise((r) => setTimeout(r, 500))
	}
	assert.ok(
		rows.some((r) => r.id === idB),
		`the mirror holds the landed create: ${JSON.stringify(rows)}`
	)
	assert.ok(
		!rows.some((r) => r.id === idA),
		"and no longer holds the deleted note"
	)

	// The honesty widget goes quiet: nothing pending, nothing hidden
	const pending = await shell.pending()
	assert.equal(pending.count, 0, JSON.stringify(pending))
	assert.equal(pending.state, "ok")
	assert.ok(pending.synced_at, "the drain is dated")
})

// ── act two: the wire goes *silent* ──────────────────────────────────
//
// A phone leaving wifi sends no FIN: the session looks alive and says
// nothing, reconnects hang instead of refusing. This is where "media stuck
// loading" and friends actually live (docs/app_testing.md) — a refused port
// is the *easy* case, answered above.

test("silent wire: a notes read answers from the mirror before the UI gives up", async () => {
	await door_stalled()
	// No status wait: the shell can't know yet — that is the point. The
	// member taps Notes the moment the elevator door closes.
	const t0 = Date.now()
	const reply = await shell.request("views/notes", { ms: 90000 })
	const elapsed = Date.now() - t0
	const notes = rows_of(reply)
	assert.ok(
		elapsed < SOCKET_TIMEOUT,
		`the list answered in ${elapsed}ms — the UI gives up at ${SOCKET_TIMEOUT}`
	)
	assert.ok(
		notes.some((row) => row.id === idB),
		`the mirror still answers: ${JSON.stringify(notes)}`
	)
})

test("silent wire: a media view answers from the mirror before the UI gives up", async () => {
	const t0 = Date.now()
	const reply = await shell.request(media_resource, {
		stream: KURJI_STREAM,
		ms: 90000,
	})
	const elapsed = Date.now() - t0
	const all = page_rows_of(reply)
	assert.ok(
		elapsed < SOCKET_TIMEOUT,
		`the media view answered in ${elapsed}ms — the UI gives up at ${SOCKET_TIMEOUT}`
	)
	assert.ok(
		all.some((row) => row.id === media_id),
		`the last-known list still shows the photo: ${JSON.stringify(all)}`
	)
})

test("silent wire: seen photo bytes still serve, not in five minutes", async () => {
	// An <img> has no timeout of its own — which is exactly how a 300s
	// upload-grade timeout becomes "media stuck loading". A seen photo must
	// come from the blob cache in API time.
	const t0 = Date.now()
	const seen = await shell
		.door("GET", `/kurji/kurji/${media_id}?raw=true`, 30000)
		.catch(() => null)
	const elapsed = Date.now() - t0
	assert.ok(
		seen,
		`the door answered nothing in ${elapsed}ms — a seen photo must not hang`
	)
	assert.equal(seen.status, 200, `a seen photo shows: ${JSON.stringify(seen)}`)
	assert.equal(seen.cached, true, "and says it's a replay")
	assert.equal(seen.bytes, PNG.length)
	assert.ok(elapsed < 25000, `answered in ${elapsed}ms, not in minutes`)
})

test("the signal returns: a write drains without anyone doing anything", async () => {
	// A short freeze may thaw into the *same* session (the buffered pings
	// flush and the wire was never dead from the shell's side) — no status
	// event owed. A long one reconnects. Either way the proof is end to
	// end: an ack only ever comes from the node.
	const mark = shell.mark()
	await door_wakes()
	const idC = quint()
	const created = await shell.request(`chunks/${idC}/value`, {
		value: note(idC, "Back in range"),
	})
	assert.equal(created.type, "Ok", JSON.stringify(created))
	await shell.waitFor(
		(e) => e.event === "acked" && e.id === idC && e.outcome === "created",
		{ since: mark, ms: 90000, what: "the write to land at home" }
	)
	const pending = await shell.pending()
	assert.equal(pending.count, 0, JSON.stringify(pending))
	assert.equal(pending.state, "ok")
})

test("offline boot: the cached record is the key's whole road", async () => {
	// The install was set up by the walkthrough; now it is cold and the
	// door is dark. `TALEBOX_RECORD` is gone, so the boot has exactly what
	// a real reboot has: the key and what it cached.
	await shell.stop()
	await door_dark()
	const reopened = new Shell(join(dir, "phone"), { record: null })
	const ready = await reopened.waitFor((e) => e.event === "ready", {
		what: "ready",
	})
	assert.equal(
		ready.family?.root?.toLowerCase(),
		process.env.TALEBOX_ROOT?.toLowerCase(),
		`the cached record boots: ${JSON.stringify(ready)}`
	)

	// …and the mirror it cached answers with the door dark.
	const reply = await reopened.request("views/notes", { ms: 45000 })
	const notes = rows_of(reply)
	assert.ok(
		notes.some((row) => row.id === idB),
		`the cached mirror answers offline: ${JSON.stringify(notes)}`
	)
})
