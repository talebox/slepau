/**
 * Acceptance item 8, end to end: *"an airplane-mode photo wears the grey
 * check, lands home on reconnect, and an ambiguous-failure retry creates no
 * duplicate."*
 *
 * Drives `client_headless` against the live kurji from `test_e2e`. The
 * photo never travels inside the journal — it is spooled beside it and the
 * entry points at the file — and the POST that drains it is the same one a
 * browser makes, `by_hash` and all.
 */
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { mkdtempSync, rmSync, writeFileSync, readdirSync, statSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { createInterface } from "node:readline"
// This file predates clients.mjs and keeps its own helpers; the one thing it
// shares is the super's credentials, so pieter's invite is minted by the
// account stack.test.js registered.
import { ADMIN } from "./clients.mjs"

const BASE = process.env.E2E_BASE || "http://chunk.localhost:8123"
const BIN = process.env.E2E_CORE_BIN
/** A node address nothing is listening on: the network being gone, exactly */
const DEAD = "http://127.0.0.1:1"

/**
 * The lane's key-first env: `TALEBOX_ROOT` plus a record file
 * (`TALEBOX_RECORD`), which `test.nu` exports. A case that asks for `DEAD`
 * is asking for an unreachable box on purpose — it gets the same family and
 * root with the lane's dead-addressed record (`E2E_DEAD_RECORD`), so it
 * boots key-first, spools beside the family's own journal, and reports an
 * honest offline instead of the retired address road's `<data>/spool`.
 */
const family_env = (node) => ({
	TALEBOX_ROOT: process.env.TALEBOX_ROOT,
	TALEBOX_RECORD:
		node === DEAD ? process.env.E2E_DEAD_RECORD : process.env.TALEBOX_RECORD,
	TALEBOX_DIRECTORY: "0",
})

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/**
 * A family's own leaves, key-first: the journal, the spool and the caches
 * all live under the root's hex (docs/family_client.md, "What a client
 * stores"). The address road's `<data>/spool` is F7's residue.
 */
const family_dir = (data) => join(data, "families", process.env.TALEBOX_ROOT)

/** Every core we've started, so a failing test can't leave one holding stdio */
const running = new Set()

/** One run of the core. Its data dir survives `stop()`. */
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
	/** SIGKILL: the phone dying mid-upload, no chance to tidy up */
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
const read = async (res) => {
	const text = await res.text()
	let json
	try {
		json = JSON.parse(text)
	} catch {}
	return { status: res.status, text, json }
}

/** A tiny but genuinely distinct PNG-ish blob, so `by_hash` has real work */
const photo = (marker) =>
	Buffer.concat([
		Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
		Buffer.from(marker, "utf8"),
	])

let dir
const USER = "pieter"
const PASS = "pieter-pass-1"

before(async () => {
	assert.ok(BIN, "E2E_CORE_BIN must point at the client_headless binary")
	dir = mkdtempSync(join(tmpdir(), "talebox-media-"))
	const postJson = (path, body) =>
		req(path, {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: JSON.stringify(body),
		})
	// The box already has its people (stack.test.js's alice claimed it), so
	// pieter arrives by invite: alice mints one, pieter redeems it.
	const a = await read(await postJson("/login", ADMIN))
	assert.equal(a.status, 200, `login ${ADMIN.user}: ${a.text}`)
	await sleep(600)
	const mint = await read(await postJson("/auth/invites", { user: USER }))
	assert.equal(mint.status, 200, `invite ${USER}: ${mint.text}`)
	await sleep(600)
	const r = await read(
		await postJson("/auth/invite", {
			id: mint.json.id,
			secret: mint.json.secret,
			user: USER,
			pass: PASS,
		})
	)
	assert.equal(r.status, 200, `redeem: ${r.text}`)
	await sleep(600)
	// A cookie of our own, so the checks below read the photo as its owner:
	// kurji answers a logged-out request for an unshared id with 404, and
	// rightly so — whether an id exists is the owner's business.
	const l = await read(await postJson("/login", { user: USER, pass: PASS }))
	assert.equal(l.status, 200, `login: ${l.text}`)
	assert.ok(jar.auth, "the suite holds a cookie")
	await sleep(600)
})

after(async () => {
	await Promise.all([...running].map((c) => c.kill()))
	if (dir) rmSync(dir, { recursive: true, force: true })
})

test("an airplane-mode photo lands home, and the retry makes no duplicate", async (t) => {
	const data = join(dir, "airplane")
	const file = join(dir, "on-the-train.png")
	const bytes = photo(`on the train ${Date.now()}`)
	writeFileSync(file, bytes)

	// 1. Airplane mode. The photo is picked anyway, and it is saved here.
	let core = new Core(data, DEAD)
	await core.waitFor((e) => e.event === "ready", 8000, "ready")
	await core.waitFor(
		(e) => e.event === "status" && e.state === "offline",
		8000,
		"an honest offline"
	)
	core.send({ cmd: "upload", path: file, mime: "image/png" })
	const queued = await core.waitFor(
		(e) => e.event === "queued" && e.resource?.startsWith("media/uploads/"),
		8000,
		"the photo to be spooled"
	)
	// It wears the grey check, in the same queue and the same count a note
	// typed on the train lands in
	const p = await core.waitFor(
		(e) => e.event === "pending" && e.count === 1,
		8000,
		"one pending"
	)
	assert.deepEqual(p.resources, [queued.resource])

	// The bytes are beside the journal, not inside it
	const spool = join(family_dir(data), "spool")
	const spooled = readdirSync(spool).filter((n) => !n.endsWith(".try"))
	assert.equal(spooled.length, 1, `one spooled photo: ${spooled}`)
	assert.equal(statSync(join(spool, spooled[0])).size, bytes.length)
	const journal = statSync(join(family_dir(data), "journal")).size
	assert.ok(journal < 1024, `the journal only carries a reference: ${journal} bytes`)

	// 2. kill -9 mid-queue: the photo is a real file and so is the entry
	await core.kill()
	core = new Core(data, BASE)
	t.after(() => core.stop())
	const ready = await core.waitFor((e) => e.event === "ready", 8000, "ready")
	assert.equal(ready.pending, 1, "nothing lost")

	// 3. The network returns. No user action: the journal drains itself.
	core.send({ cmd: "login", user: USER, pass: PASS })
	const login = await core.waitFor((e) => e.event === "login", 15000, "login")
	assert.ok(login.ok, `login: ${login.reason}`)

	const acked = await core.waitFor(
		(e) => e.event === "acked",
		20000,
		"the photo to land"
	)
	assert.ok(acked.id, `it landed somewhere nameable: ${JSON.stringify(acked)}`)
	await core.waitFor(
		(e) => e.event === "pending" && e.count === 0,
		8000,
		"an empty queue"
	)

	// The photo is at home, byte for byte, for a browser to read.
	// `raw=true` is kurji's "the original, no conversion": what we posted is
	// exactly what came back, which is the only claim worth making here.
	const got = await req(`/kurji/kurji/${acked.id}?raw=true`)
	assert.equal(got.status, 200, `media get: ${got.status}`)
	assert.deepEqual(Buffer.from(await got.arrayBuffer()), bytes)

	// And the bytes left with the entry
	assert.deepEqual(readdirSync(spool), [], "the spool is empty")

	// 4. The ambiguous failure: the same content, posted again, because a
	// retrying core cannot know its last answer was lost. `by_hash` is what
	// makes that free — one photo, not two.
	core.send({ cmd: "upload", path: file, mime: "image/png" })
	const again = await core.waitFor(
		(e) => e.event === "acked" && e.op !== acked.op,
		20000,
		"the retry to land"
	)
	assert.equal(again.id, acked.id, "the same photo, recognized by its content")
	await core.waitFor(
		(e) => e.event === "pending" && e.count === 0,
		8000,
		"an empty queue again"
	)
	assert.deepEqual(readdirSync(spool), [], "and no bytes left behind")
})

test("a second photo is a second photo", async (t) => {
	// The dedup above must be about content, not about uploads in general
	const data = join(dir, "second")
	const a = join(dir, "a.png")
	const b = join(dir, "b.png")
	const stamp = Date.now()
	writeFileSync(a, photo(`a ${stamp}`))
	writeFileSync(b, photo(`b ${stamp}`))

	const core = new Core(data, BASE)
	t.after(() => core.stop())
	await core.waitFor((e) => e.event === "ready", 8000, "ready")
	core.send({ cmd: "login", user: USER, pass: PASS })
	assert.ok((await core.waitFor((e) => e.event === "login", 15000)).ok)

	core.send({ cmd: "upload", path: a, mime: "image/png" })
	core.send({ cmd: "upload", path: b, mime: "image/png" })
	const until = Date.now() + 20000
	while (
		core.events.filter((e) => e.event === "acked").length < 2 &&
		Date.now() < until
	)
		await sleep(100)
	const acks = core.events.filter((e) => e.event === "acked")
	assert.equal(acks.length, 2, JSON.stringify(acks))
	assert.notEqual(acks[0].id, acks[1].id, "different content, different media")
})
