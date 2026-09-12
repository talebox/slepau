/**
 * The client core, headless: the Tuesday test without a phone.
 *
 * Drives `client_headless` (JSON lines on stdin/stdout) against the live
 * chunk from `test_e2e`, covering acceptance items 1-5 and 7:
 * queue offline → drain on reunion, a kill mid-queue losing nothing and
 * doubling nothing, a stale-base edit coming back as a copy beside the
 * original, and an op replay applying exactly once.
 */
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { mkdtempSync, rmSync, readFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { createInterface } from "node:readline"
// This file predates clients.mjs and keeps its own helpers; the one thing it
// shares is the super's credentials, so carla's invite is minted by the
// account stack.test.js registered.
import { ADMIN } from "./clients.mjs"

// The stack behind these is the *front door* nginx renders from
// config/routes.toml (scripts/nginx.nu, `stack` flavor) — the same shape the
// app and the guest door get. So an api path is `/chunk/…`, not `/…`.
const BASE = process.env.E2E_BASE || "http://chunk.localhost:8123"
const BASE_WS = process.env.E2E_BASE_WS || "ws://chunk.localhost:8123"
const BIN = process.env.E2E_CORE_BIN
// A node address nothing is listening on: the network being gone, exactly
const DEAD = "http://127.0.0.1:1"

/**
 * The lane's key-first env: `TALEBOX_ROOT` plus a record file
 * (`TALEBOX_RECORD`), which `test.nu` exports. A case that asks for `DEAD`
 * is asking for an unreachable box on purpose — it gets the same family and
 * root with the lane's dead-addressed record (`E2E_DEAD_RECORD`), so it
 * boots key-first, queues under the family's own journal, and reports an
 * honest offline instead of the retired address road's `<data>/journal`.
 */
const family_env = (node) => ({
	TALEBOX_ROOT: process.env.TALEBOX_ROOT,
	TALEBOX_RECORD:
		node === DEAD ? process.env.E2E_DEAD_RECORD : process.env.TALEBOX_RECORD,
	TALEBOX_DIRECTORY: "0",
})

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/**
 * A proquint-encoded u32 — the id space every client mints into.
 * 16 consonants (4 bits) alternating with 4 vowels (2 bits): `cvcvc`
 * per quint, two quints per u32.
 */
const CONSONANTS = "bdfghjklmnprstvz"
const VOWELS = "aiou"
const pick = (s) => s[(Math.random() * s.length) | 0]
const quint = () =>
	[0, 1]
		.map(() =>
			[0, 1, 2, 3, 4].map((j) => pick(j % 2 ? VOWELS : CONSONANTS)).join("")
		)
		.join("_")

/**
 * Every core we've started. A test that fails partway would otherwise
 * leave a child alive holding its stdio pipes open, and node would never
 * exit — a hang instead of a failure.
 */
const running = new Set()

/**
 * One run of the core. Its data dir survives `stop()`, so a test can kill
 * it and start a fresh one over the same journal.
 */
class Core {
	constructor(data, node) {
		this.events = []
		this.waiters = []
		running.add(this)
		this.proc = spawn(BIN, [], {
			env: {
				...process.env,
				...family_env(node),
				TALEBOX_NODE: node,
				TALEBOX_DATA: data,
				TALEBOX_BROTLI: "1",
				RUST_LOG: process.env.RUST_LOG || "warn",
			},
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
				if (w.pred(ev)) {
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
	forget() {
		this.events.length = 0
	}
	waitFor(pred, ms = 8000, what = "event") {
		const found = this.events.find(pred)
		if (found) return Promise.resolve(found)
		return new Promise((resolve, reject) => {
			const timer = setTimeout(
				() =>
					reject(
						new Error(
							`timed out waiting for ${what}; events: ${JSON.stringify(
								this.events
							)}\nstderr: ${this.stderr}`
						)
					),
				ms
			)
			this.waiters.push({ pred, resolve, timer })
		})
	}
	/** Round-trips a command that answers with one event */
	ask(cmd, pred, what) {
		this.forget()
		const reply = this.waitFor(pred, 8000, what)
		this.send(cmd)
		return reply
	}
	pending() {
		return this.ask({ cmd: "pending" }, (e) => e.event === "pending", "pending state")
	}
	/** SIGKILL: the phone dying mid-queue, no chance to tidy up */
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

// A second pair of hands at home, editing the same note over HTTP
const jar = { auth: undefined }
const req = async (path, opts = {}) => {
	const headers = { ...opts.headers }
	if (jar.auth) headers.cookie = `auth=${jar.auth}`
	const res = await fetch(BASE + path, { ...opts, headers, redirect: "manual" })
	for (const sc of res.headers.getSetCookie()) {
		const m = /^auth=([^;]+)/.exec(sc)
		if (m) jar.auth = m[1]
	}
	return res
}
const putJson = (path, body, method = "PUT") =>
	req(path, {
		method,
		headers: { "content-type": "application/json" },
		body: JSON.stringify(body),
	})

/**
 * A body can only be read once, and an assertion message is built
 * eagerly — so read it once, up front, and assert on that.
 */
const read = async (res) => {
	const text = await res.text()
	let json
	try {
		json = JSON.parse(text)
	} catch {}
	return { status: res.status, text, json }
}

let dir
const USER = "carla"
const PASS = "carla-pass-1"

before(async () => {
	assert.ok(BIN, "E2E_CORE_BIN must point at the client_headless binary")
	dir = mkdtempSync(join(tmpdir(), "talebox-core-"))
	// auth is rate-limited (burst 5, 2/s per ip): space these out.
	// The box already has its people (stack.test.js's alice claimed it), so
	// carla arrives by invite: alice mints one, carla redeems it.
	const a = await read(await putJson("/login", ADMIN, "POST"))
	assert.equal(a.status, 200, `login ${ADMIN.user}: ${a.text}`)
	await sleep(600)
	const mint = await read(await putJson("/auth/invites", { user: USER }, "POST"))
	assert.equal(mint.status, 200, `invite ${USER}: ${mint.text}`)
	await sleep(600)
	const r = await read(
		await putJson(
			"/auth/invite",
			{ id: mint.json.id, secret: mint.json.secret, user: USER, pass: PASS },
			"POST"
		)
	)
	assert.equal(r.status, 200, `redeem: ${r.text}`)
	await sleep(600)
	const l = await read(await putJson("/login", { user: USER, pass: PASS }, "POST"))
	assert.equal(l.status, 200, `login: ${l.text}`)
	await sleep(600)
})

after(async () => {
	await Promise.all([...running].map((c) => c.kill()))
	if (dir) rmSync(dir, { recursive: true, force: true })
})

test("offline capture: queue with nobody home, drain on reunion", async (t) => {
	const data = join(dir, "reunion")
	const id = quint()
	const note = "# On the train\n\nwritten in airplane mode\n"

	// 1. Airplane mode: the node is unreachable, the write lands anyway
	let core = new Core(data, DEAD)
	await core.waitFor((e) => e.event === "ready", 8000, "ready")
	// Wait for the core to say out loud that nobody's home, so the state
	// below is the settled one and not "connecting"
	await core.waitFor(
		(e) => e.event === "status" && e.state === "offline",
		8000,
		"an honest offline"
	)
	core.send({ cmd: "write", resource: `chunks/${id}/value`, value: note })
	// The queue is pushed, not polled (`queued` is only the command being
	// accepted; the journal push happens in the core)
	const p = await core.waitFor(
		(e) => e.event === "pending" && e.count === 1,
		8000,
		"the write to be queued"
	)
	// It wears the grey check: pending, and named per resource
	assert.deepEqual(p.resources, [`chunks/${id}/value`])
	assert.equal(p.state, "offline")
	// And the one-shot agrees with the push
	assert.deepEqual(await core.pending(), { ...p })

	// The app killed and reopened: still there, still grey
	await core.stop()
	core = new Core(data, DEAD)
	const ready = await core.waitFor((e) => e.event === "ready", 8000, "ready")
	assert.equal(ready.pending, 1, "the journal is a real file")
	await core.stop()

	// 2. Network returns. No user action: the journal drains itself
	core = new Core(data, BASE)
	t.after(() => core.stop())
	await core.waitFor((e) => e.event === "ready", 8000, "ready")
	core.send({ cmd: "login", user: USER, pass: PASS })
	const login = await core.waitFor((e) => e.event === "login", 15000, "login")
	assert.ok(login.ok, `login: ${login.reason}`)

	const acked = await core.waitFor(
		(e) => e.event === "acked",
		15000,
		"the queued write to land"
	)
	// A create keeps the id the client minted
	assert.equal(acked.outcome, "created")
	assert.equal(acked.id, id)
	await core.waitFor((e) => e.event === "pending" && e.count === 0, 8000, "an empty queue")

	// 3. The note is at home, for a browser to read
	const got = await read(await req(`/chunk/chunks/${id}`))
	assert.equal(got.status, 200, `chunk get: ${got.text}`)
	assert.equal(got.json.value, note)
})

test("a kill mid-queue loses nothing and doubles nothing", async (t) => {
	const data = join(dir, "kill")
	const ids = [quint(), quint(), quint()]

	let core = new Core(data, DEAD)
	await core.waitFor((e) => e.event === "ready", 8000, "ready")
	for (const id of ids) {
		core.send({
			cmd: "write",
			resource: `chunks/${id}/value`,
			value: `# Note ${id}\n`,
		})
	}
	await core.waitFor(
		(e) => e.event === "pending" && e.count === 3,
		8000,
		"three queued writes"
	)
	// kill -9, no shutdown, no flush
	await core.kill()

	core = new Core(data, BASE)
	t.after(() => core.stop())
	const ready = await core.waitFor((e) => e.event === "ready", 8000, "ready")
	assert.equal(ready.pending, 3, "nothing lost")
	core.send({ cmd: "login", user: USER, pass: PASS })
	assert.ok((await core.waitFor((e) => e.event === "login", 15000)).ok)
	await core.waitFor(
		(e) => e.event === "pending" && e.count === 0,
		20000,
		"the queue to drain"
	)

	// Nothing doubled: each op landed once, as a create under its own id
	const acks = core.events.filter((e) => e.event === "acked")
	assert.equal(acks.length, 3, JSON.stringify(acks))
	assert.deepEqual(
		acks.map((a) => a.outcome),
		["created", "created", "created"]
	)
	assert.deepEqual(new Set(acks.map((a) => a.id)), new Set(ids))
})

test("a stale base comes back as a copy beside the original", async (t) => {
	const data = join(dir, "conflict")
	const id = quint()
	const core = new Core(data, BASE)
	t.after(() => core.stop())
	await core.waitFor((e) => e.event === "ready", 8000, "ready")
	core.send({ cmd: "login", user: USER, pass: PASS })
	assert.ok((await core.waitFor((e) => e.event === "login", 15000)).ok)

	// The note exists and both sides know it
	const original = "# Shared\n\nthe original\n"
	core.send({ cmd: "write", resource: `chunks/${id}/value`, value: original })
	assert.equal(
		(await core.waitFor((e) => e.event === "acked", 15000, "the create")).outcome,
		"created"
	)

	// Meanwhile someone edited it at home
	const home = await read(
		await putJson("/chunk/chunks", { id, value: "# Shared\n\nedited at home\n" })
	)
	assert.equal(home.status, 200, `home edit: ${home.text}`)

	// The offline edit was made against the version before that
	core.forget()
	const fnv1a = (s) => {
		let h = 0xcbf29ce484222325n
		for (const b of Buffer.from(s, "utf8"))
			h = ((h ^ BigInt(b)) * 0x100000001b3n) & 0xffffffffffffffffn
		return h.toString()
	}
	core.send({
		cmd: "write",
		resource: `chunks/${id}/value`,
		value: "# Shared\n\nwritten on the train\n",
		base: fnv1a(original),
	})
	const acked = await core.waitFor(
		(e) => e.event === "acked" && e.outcome === "conflict",
		15000,
		"a conflict copy"
	)
	assert.ok(acked.conflict_id, "the copy has an id")
	// The queue cleared: a conflict copy *is* the write landing, as a copy
	await core.waitFor((e) => e.event === "pending" && e.count === 0, 8000, "an empty queue")

	// The original is untouched — nothing merged, nothing lost
	const got = await read(await req(`/chunk/chunks/${id}`))
	assert.equal(got.json?.value, "# Shared\n\nedited at home\n", got.text)

	// The copy is beside it, marked, and a child of the original
	const copy = await read(await req(`/chunk/chunks/${acked.conflict_id}`))
	assert.equal(copy.status, 200, `copy: ${copy.text}`)
	const copy_value = copy.json.value
	assert.match(copy_value, /written on the train/)
	assert.match(copy_value, new RegExp(`^# Shared \\(\\w+\\) -> ${id}$`, "m"))
	assert.match(copy_value, new RegExp(`^conflict_of: ${id}$`, "m"))
})

test("an ambiguous failure mid-drain produces no duplicate", async (t) => {
	// The core can't be made to fail ambiguously on demand, so this drives
	// the wire the way a retrying core does: the same op, twice.
	const id = quint()
	const op = quint()
	const { brotliDecompressSync } = await import("node:zlib")
	const ws = new WebSocket(`${BASE_WS}/chunk/stream`, {
		headers: { cookie: `auth=${jar.auth}` },
	})
	ws.binaryType = "arraybuffer"
	t.after(() => ws.close())
	const replies = []
	ws.onmessage = (ev) => {
		const text =
			typeof ev.data === "string"
				? ev.data
				: brotliDecompressSync(Buffer.from(ev.data)).toString("utf8")
		const m = JSON.parse(text)
		// Only the answers to our two requests; the edit also broadcasts
		if (m.id) replies.push(m)
	}
	await new Promise((resolve, reject) => {
		ws.onopen = resolve
		ws.onerror = () => reject(new Error("socket connection failed"))
	})

	const write = (rid, value) =>
		ws.send(
			JSON.stringify({ id: rid, resource: `chunks/${id}/value`, value, op })
		)
	write(1, "# Sent once\n")
	write(2, "# Sent again, same op\n")
	const until = Date.now() + 8000
	while (replies.length < 2 && Date.now() < until) await sleep(50)
	assert.equal(replies.length, 2, JSON.stringify(replies))

	const [first, second] = replies
		.sort((a, b) => a.id - b.id)
		.map((r) => JSON.parse(r.value))
	assert.equal(first.outcome, "created")
	// The replay is told it changed nothing, and still learns where the
	// write landed
	assert.equal(second.outcome, "duplicate")
	assert.equal(second.id, first.id)

	const got = await read(await req(`/chunk/chunks/${id}`))
	assert.equal(got.json?.value, "# Sent once\n", `applied exactly once: ${got.text}`)
})
