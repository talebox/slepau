/**
 * The app shell, headless, behind a *bad* door (docs/net_testing.md,
 * instrument 2's app lane — the weather variants of docs/app_testing.md's
 * offline scenarios).
 *
 * shell.test.js owns the signal: the door refuses (SIGTERM) or the whole
 * proxy freezes (SIGSTOP). This file owns the *weather* — what a signal
 * can't express: a door that answers slowly and lossily (storm), a door
 * that accepts and delivers nothing (silent, at the TCP shim so new
 * connects still complete), and a door that comes and goes on a cadence
 * (flap). The shell here lives behind the tcima shim (`stack up
 * --weather`); the direct door stays clear for a second pair of eyes.
 *
 * One walkthrough, in order: sign in and prime online under clear skies;
 * storm — reads answer before the UI gives up; silent — a create's frame
 * is swallowed and still queues; the sky clears — the swallowed write
 * drains home; flap — a burst of creates mid-flap lands at the node
 * exactly once each.
 */
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { createInterface } from "node:readline"
import { CookieJar, SocketClient, read, req, login, quint, sleep, note } from "./clients.mjs"
import { weather_both, weather_clear, weather_set } from "./weather.mjs"

/** The weathered door: the same nginx, behind the shim */
const BASE = process.env.E2E_WEATHER_BASE
const BIN = process.env.E2E_APP_BIN
// The lane's family root. The record names the *direct* door, so the weather
// shell boots key-first from the root and takes the shim's road as the
// invite's `at` (docs/family_client.md — the invite's road is the first road
// even when the record names others).
const ROOT = process.env.TALEBOX_ROOT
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
 * One run of the app shell — shell.test.js's driver, kept as its own copy
 * the way that file and clients.mjs each keep theirs (a test file exports
 * nothing). Trimmed to the moves this walkthrough makes.
 */
class Shell {
	constructor(data) {
		this.events = []
		this.waiters = []
		this.tags = 0
		this.ids = 0
		running.add(this)
		// Key first: the lane's root and record name the *direct* door, so the
		// shell boots from the record, then `family_set` re-stands it on the
		// shim's road (the invite's `at`) before any scenario runs.
		const env = {
			...process.env,
			TALEBOX_DATA: data,
			LOG_LEVEL: process.env.LOG_LEVEL || "info",
		}
		this.proc = spawn(BIN, [], {
			env,
			stdio: ["pipe", "pipe", "pipe"],
		})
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
	/**
	 * Takes the invite the way the first-run screen does: the family root plus
	 * one road (`at`). The lane's record names the direct door, so the
	 * weathered shell is re-stood on the shim's road here.
	 */
	family_set(at) {
		const reply = this.waitFor(
			(e) => e.event === "family" && e.family && e.family.at === at,
			{ ms: 30000, what: `the family to boot at ${at}` }
		)
		this.send({ cmd: "family_set", spec: JSON.stringify({ root: ROOT, at }) })
		return reply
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
	/** SIGKILL: the phone dying, no chance to tidy up */
	kill() {
		running.delete(this)
		this.proc.kill("SIGKILL")
		return new Promise((r) => this.proc.on("exit", r))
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
/** A second pair of eyes on the node, over the *direct* door (E2E_BASE) */
const jar = new CookieJar()
/** The photo the shell views under clear skies and must still see in weather */
let media_id
/** The home view's own page — the one listing a media read rides
 * (`views/{id}/paged`); named by the `views` list's `root` row, once. */
let media_resource

// The walkthrough's notes: A is created under clear skies, B while the door
// is silent, C/D/E in a burst while it flaps.
const idA = quint()
const idB = quint()
const flock = [quint(), quint(), quint()]
// v2 bytes (`clients.mjs`): line 1 is the title, the claim rides the tail
const noteA = note(idA, "At home", "written under clear skies\n")
const noteB = note(idB, "In the elevator", "written while the door was silent\n")
const note_of = (id) => note(id, "At the edge of the yard", `${id}, written mid-flap\n`)

before(async () => {
	assert.ok(BIN, "E2E_APP_BIN must point at the app_headless binary")
	assert.ok(BASE, "E2E_WEATHER_BASE must point at the weathered door")
	assert.ok(ROOT, "TALEBOX_ROOT must name the lane's family")
	dir = mkdtempSync(join(tmpdir(), "talebox-weather-"))

	// Clear skies before anything breathes — and proof the dial answers
	await weather_clear()

	// The node-side client, through the direct door: the lane seeded USER as
	// the box's first (super) user, so no invite dance is needed.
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
	await shell.waitFor((e) => e.event === "ready", { what: "ready" })
	// Key first — and standing on the shim's road: the invite's `at` becomes
	// the family's first target. Without this the shell dials the record's
	// direct, clear door and no scenario below rehearses any weather.
	await shell.family_set(BASE)
})

after(async () => {
	// Whatever happened, the sky clears for whoever runs next…
	try {
		await weather_clear()
	} catch {}
	// …and no child outlives its test run
	await Promise.all([...running].map((s) => s.kill()))
	if (dir) rmSync(dir, { recursive: true, force: true })
})

test("clear skies: the shell signs in and primes every mirror", async () => {
	const mark = shell.mark()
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

	// The notes list, read once online: the mirror the weather leans on
	const notes = rows_of(await shell.request("views/notes"))
	assert.ok(
		notes.some((row) => row.id === idA),
		`views/notes lists ${idA}: ${JSON.stringify(notes)}`
	)

	// kurji's stream answers the home view's own page once, so its cache
	// holds a last-known list of records — the resource every weather step
	// after this one re-asks (`views` names the floor; `root` is home)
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

// ── act one: storm ────────────────────────────────────────────────────
//
// The campsite hotspot: ~300 ms, 5% loss, both ways. The door answers —
// eventually — and the bug family here is *cache fallback vs the 15 s
// timeout* (docs/net_testing.md): a UI that only falls back on a clean
// "Offline" eats the whole SocketDB timeout on a link that is merely bad.

test("storm: a notes read answers before the UI gives up", async () => {
	await weather_both("storm")
	// No status wait: a slow door is not an offline door — nobody tells the
	// shell anything. The member just taps Notes.
	const t0 = Date.now()
	const reply = await shell.request("views/notes", { ms: 45000 })
	const elapsed = Date.now() - t0
	const notes = rows_of(reply)
	assert.ok(
		elapsed < SOCKET_TIMEOUT,
		`the list answered in ${elapsed}ms — the UI gives up at ${SOCKET_TIMEOUT}`
	)
	// From the node or the mirror, either is honest — the claim is only
	// that the answer beats the timeout
	assert.ok(
		notes.some((row) => row.id === idA),
		`the list still carries ${idA}: ${JSON.stringify(notes)}`
	)
})

test("storm: a media view answers before the UI gives up", async () => {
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
		`the list still shows the photo: ${JSON.stringify(all)}`
	)
})

test("storm: seen photo bytes serve in API time", async () => {
	// An <img> has no timeout of its own; a seen photo must come from the
	// blob cache (or a brisk live answer) — not ride every retransmit.
	const t0 = Date.now()
	const seen = await shell.door("GET", `/kurji/kurji/${media_id}?raw=true`)
	const elapsed = Date.now() - t0
	assert.equal(seen.status, 200, `a seen photo shows in a storm: ${JSON.stringify(seen)}`)
	assert.equal(seen.bytes, PNG.length, "the same bytes it saw in the clear")
	assert.ok(
		elapsed < SOCKET_TIMEOUT,
		`answered in ${elapsed}ms — API time, not storm time`
	)
})

// ── act two: silent, at the shim ──────────────────────────────────────
//
// The half-open router: the shim accepts and reads, delivers nothing,
// never closes. Reads through this silence are shell.test.js's claim
// (it owns the stalled door — a real SIGSTOP) and aren't restated here;
// what only the shim shows is a *write* meeting it: the frame is read
// and gone, not parked in a frozen kernel for a SIGCONT, so the queue
// is the only thing that can save it. The bug family is *stall vs
// offline*: a shell that needs a refused port to notice never notices
// this.

test("silent door: a create is durably queued, not swallowed", async () => {
	await weather_both("silent")
	const mark = shell.mark()
	const t0 = Date.now()
	const created = await shell.request(`chunks/${idB}/value`, {
		value: noteB,
		ms: 90000,
	})
	const elapsed = Date.now() - t0
	assert.equal(
		created.type,
		"Ok",
		`a create against a silent door is still a create: ${JSON.stringify(created)}`
	)
	assert.ok(
		elapsed < SOCKET_TIMEOUT,
		`the Ok came in ${elapsed}ms — the UI gives up at ${SOCKET_TIMEOUT}`
	)
	// Durably: the queue's own broadcast counts it, by name. (Not a `pending`
	// query — the Ok reaches stdout before the core's queue event does, and a
	// query racing that window reads the pre-create state.)
	const pending = await shell.waitFor(
		(e) =>
			e.event === "pending" &&
			!e.tag &&
			(e.resources || []).some((r) => r.includes(idB)),
		{ since: mark, what: "the queue to count the create, named" }
	)
	assert.ok(pending.count >= 1, JSON.stringify(pending))
	// Hold the silence a beat: the op's frame must actually meet the weather.
	// Cleared too soon, the flip races the shim's read and the frame slips
	// through — a lucky wire, not a rehearsed one.
	await sleep(1500)
})

test("the sky clears: the queued create drains home", async () => {
	// The claim is shell.test.js's "signal returns" claim, under weather: a
	// write swallowed by a silence that *ends* must still land, with nobody
	// doing anything. This is the stall-vs-offline seam — a short silence is
	// not an outage to the wire's 45 s cutoff, so recovery can't lean on the
	// reconnect path alone.
	const mark = shell.mark()
	await weather_clear()
	await shell.waitFor(
		(e) => e.event === "acked" && e.id === idB && e.outcome === "created",
		{ since: mark, ms: 90000, what: "the silent-door create to land" }
	)
	// The node's truth, asked through the direct door
	const kept = await read(await req(jar, `/chunk/chunks/${idB}`))
	assert.equal(kept.status, 200, `the node holds ${idB}: ${kept.text}`)
	assert.match(kept.json.value, /^# In the elevator$/m)
	assert.match(kept.json.value, /written while the door was silent/)
	assert.match(kept.json.value, new RegExp(`^id: ${idB}$`, "m"))
})

// ── act three: flap ───────────────────────────────────────────────────
//
// The wifi at the edge of the yard: clear and silent alternating, every
// connection flipping together. The bug family is *drain re-queue
// mid-burst*: a write sent in a clear half whose ack falls in a silent one
// must not land twice when the drain retries it.

test("flapping door: a burst of creates lands exactly once each", async () => {
	const mark = shell.mark()
	// tcima's `flap` profile is a 15 s period; 6 s here (3 s clear, 3 s
	// silent) so a three-create burst straddles several flips
	await weather_set({ both: { flap_period_ms: 6000 } })

	// Mid-flap, one create every ~2.5 s — some hit clear halves, some silent
	for (const id of flock) {
		const t0 = Date.now()
		const created = await shell.request(`chunks/${id}/value`, {
			value: note_of(id),
			ms: 90000,
		})
		const elapsed = Date.now() - t0
		assert.equal(
			created.type,
			"Ok",
			`a mid-flap create is still a create: ${JSON.stringify(created)}`
		)
		assert.ok(
			elapsed < SOCKET_TIMEOUT,
			`the Ok came in ${elapsed}ms — the UI gives up at ${SOCKET_TIMEOUT}`
		)
		await sleep(2500)
	}

	await weather_clear()
	// Every create acks — any outcome: an ack lost in a silent half makes
	// the drain's retry an "edited", and that is fine. Exactly-once is the
	// node's claim, asserted below through the direct door.
	// (No queue-empty wait here: a stranded write from the silent act would
	// hold the count up and blame this scenario for that one's finding.)
	for (const id of flock) {
		await shell.waitFor((e) => e.event === "acked" && e.id === id, {
			since: mark,
			ms: 90000,
			what: `${id} to land at home`,
		})
	}
	for (const id of flock) {
		const acks = shell.events.filter((e) => e.event === "acked" && e.id === id)
		assert.equal(
			acks.length,
			1,
			`${id} landed once, not ${acks.length} times: ${JSON.stringify(acks)}`
		)
	}

	// The node's truth, asked through the *direct* door as a second client:
	// each note is there, byte for byte, and the list carries it once
	for (const id of flock) {
		const kept = await read(await req(jar, `/chunk/chunks/${id}`))
		assert.equal(kept.status, 200, `the node holds ${id}: ${kept.text}`)
		assert.equal(
			kept.json.value,
			note_of(id),
			"the note, not a re-queued mangle"
		)
	}
	const eyes = await new SocketClient(CHUNK_STREAM, jar).opened
	try {
		const notes = await eyes.ask("views/notes")
		for (const id of flock) {
			const rows = notes.filter((row) => row.id === id)
			assert.equal(rows.length, 1, `${id} listed once: ${JSON.stringify(rows)}`)
		}
	} finally {
		eyes.close()
	}
})
