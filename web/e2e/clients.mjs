/**
 * Client construction for the e2e suite: a Domain-respecting cookie jar, an
 * http helper that reads a body once, the id'd request/reply socket, and the
 * headless core.
 *
 * `stack.test.js`, `core.test.js` and `kurji_offline.test.js` predate this
 * module and keep their own copies of these; anything new imports from here.
 *
 * The stack behind all of it is the *front door* nginx renders from
 * config/routes.toml (scripts/nginx.nu, `stack` flavor) — the same shape the
 * app and the guest door get. So an api path is `/chunk/…`, not `/…`.
 */
import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { createInterface } from "node:readline"
import { brotliDecompressSync } from "node:zlib"
import { fnv1a } from "../common/utils/diff.js"

export const BASE = process.env.E2E_BASE || "http://chunk.localhost:8123"
export const BASE_WS = process.env.E2E_BASE_WS || "ws://chunk.localhost:8123"
export const CORE_BIN = process.env.E2E_CORE_BIN
/** A node address nothing is listening on: the network being gone, exactly */
export const DEAD = "http://127.0.0.1:1"

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
/** auth is rate-limited per ip; space the login/register calls out */
export const pace = () => sleep(400)

/**
 * A proquint-encoded u32 — the id space every client mints into.
 * 16 consonants (4 bits) alternating with 4 vowels (2 bits): `cvcvc`
 * per quint, two quints per u32.
 */
const CONSONANTS = "bdfghjklmnprstvz"
const VOWELS = "aiou"
const pick = (s) => s[(Math.random() * s.length) | 0]
export const quint = () =>
	[0, 1]
		.map(() =>
			[0, 1, 2, 3, 4].map((j) => pick(j % 2 ? VOWELS : CONSONANTS)).join("")
		)
		.join("_")

/**
 * The `base` a journaled write is measured against: FNV-1a of the value the
 * writer had. A string, because u64 loses precision as a JS number.
 */
export const hash = (value) => fnv1a(value).toString()

/**
 * **A v2 note, in bytes** (`docs/notes.md`): line 1 is the title, and the
 * block at the tail carries the claim every stored note makes plus whatever
 * else the caller needs (`share: nina r`, a parent…). These lanes hand the
 * core whole values on purpose — the mount, the raw editor and every diff
 * are text clients, and a value that names no id is refused now
 * (`dbchunk::claim_error`), so this is the shape they type.
 */
export const note = (id, title, body = "", ...props) => {
	const rest = String(body).replace(/\n+$/, "")
	const tail = [`id: ${id}`, ...props].map((line) => `${line}\n`).join("")
	return rest ? `# ${title}\n\n${rest}\n\n${tail}` : `# ${title}\n\n${tail}`
}

/**
 * A body can only be read once, and an assertion message is built
 * eagerly — so read it once, up front, and assert on that.
 */
export const read = async (res) => {
	const text = await res.text()
	let json
	try {
		json = JSON.parse(text)
	} catch {}
	return { status: res.status, text, json }
}

/**
 * Cookie jar that respects Domain (Node's fetch doesn't enforce it,
 * so a leak here would hide real cookie-scoping bugs).
 */
export class CookieJar {
	constructor() {
		this.cookies = new Map()
	}
	store(setCookies, url) {
		for (const sc of setCookies) {
			const [pair, ...attrs] = sc.split(/;\s*/)
			const eq = pair.indexOf("=")
			const cookie = {
				name: pair.slice(0, eq),
				value: pair.slice(eq + 1),
				domain: new URL(url).hostname,
				path: "/",
			}
			for (const attr of attrs) {
				const eq = attr.indexOf("=")
				const k = attr.slice(0, eq).trim().toLowerCase()
				const v = attr.slice(eq + 1)
				if (k === "domain") cookie.domain = v.replace(/^\./, "")
				if (k === "path") cookie.path = v
			}
			this.cookies.set(cookie.name, cookie)
		}
	}
	header(url) {
		const { hostname, pathname } = new URL(url)
		return [...this.cookies.values()]
			.filter((c) => hostname === c.domain || hostname.endsWith(`.${c.domain}`))
			.filter((c) => pathname.startsWith(c.path))
			.map((c) => `${c.name}=${c.value}`)
			.join("; ")
	}
	/** The token itself, to prove a later request didn't get a fresh one */
	token() {
		return this.cookies.get("auth")?.value
	}
}

export const req = async (jar, path, opts = {}) => {
	const url = BASE + path
	const headers = { ...opts.headers }
	const cookie = jar.header(url)
	if (cookie) headers.cookie = cookie
	const res = await fetch(url, { ...opts, headers, redirect: "manual" })
	jar.store(res.headers.getSetCookie(), url)
	return res
}
const withJson = (method) => (jar, path, body) =>
	req(jar, path, {
		method,
		headers: { "content-type": "application/json" },
		body: JSON.stringify(body),
	})
export const postJson = withJson("POST")
export const putJson = withJson("PUT")
export const delJson = withJson("DELETE")

/**
 * The super. `/auth/register` only works on an empty box, and the first file
 * to run (`stack.test.js`) spends that one register on alice — so she is the
 * admin every later member's invite is minted by.
 */
export const ADMIN = { user: "alice", pass: "alice-pass-1" }

/** The admin's jar, logged in once and shared by every `register` below */
let admin_jar
export const admin = async () => {
	if (!admin_jar) admin_jar = await login(new CookieJar(), ADMIN.user, ADMIN.pass)
	return admin_jar
}

/**
 * A member. The box already has its people (alice claimed it in
 * `stack.test.js`, which runs first), so `/auth/register` refuses everyone
 * else — a member arrives the way real ones do: the admin mints a
 * single-use invite, the invitee redeems it and picks their password.
 * The redeem also logs `jar` in, same cookie `/login` writes.
 */
export const register = async (jar, user, pass) => {
	const mint = await read(await postJson(await admin(), "/auth/invites", { user }))
	assert.equal(mint.status, 200, `invite ${user}: ${mint.text}`)
	await pace()
	const r = await read(
		await postJson(jar, "/auth/invite", {
			id: mint.json.id,
			secret: mint.json.secret,
			user,
			pass,
		})
	)
	assert.equal(r.status, 200, `redeem ${user}: ${r.text}`)
	await pace()
}

export const login = async (jar, user, pass, path = "/login") => {
	const r = await read(await postJson(jar, path, { user, pass }))
	assert.equal(r.status, 200, `login ${user}: ${r.text}`)
	assert.ok(jar.token(), `login ${user} set no cookie`)
	await pace()
	return jar
}

/** A second device: its own jar, its own login, the same account */
export const device = (user, pass) => login(new CookieJar(), user, pass)

/**
 * Minimal socket client: id'd request/reply + broadcast inbox.
 * chunk replies are brotli-compressed binary, broadcasts plain text.
 */
export class SocketClient {
	constructor(path, jar) {
		const url = BASE_WS + path
		const cookie = jar.header(url)
		this.ws = new WebSocket(url, cookie ? { headers: { cookie } } : undefined)
		this.ws.binaryType = "arraybuffer"
		this.inbox = []
		this.waiters = []
		this.next_id = 1
		this.opened = new Promise((resolve, reject) => {
			this.ws.onopen = () => resolve(this)
			this.ws.onerror = () => reject(new Error("socket connection failed"))
		})
		this.ws.onmessage = (ev) => {
			const text =
				typeof ev.data === "string"
					? ev.data
					: brotliDecompressSync(Buffer.from(ev.data)).toString("utf8")
			const m = JSON.parse(text)
			this.inbox.push(m)
			this.waiters = this.waiters.filter((w) => {
				if (w.pred(m)) {
					clearTimeout(w.timer)
					w.resolve(m)
					return false
				}
				return true
			})
		}
	}
	/** Drop inbox history so later waitFor/nothingFor only see new messages */
	forget() {
		this.inbox.length = 0
	}
	waitFor(pred, ms = 3000, what = "message") {
		const found = this.inbox.find(pred)
		if (found) return Promise.resolve(found)
		return new Promise((resolve, reject) => {
			const timer = setTimeout(
				() =>
					reject(
						new Error(
							`timed out waiting for ${what}; inbox: ${JSON.stringify(this.inbox)}`
						)
					),
				ms
			)
			this.waiters.push({ pred, resolve, timer })
		})
	}
	async nothingFor(pred, ms, what) {
		await sleep(ms)
		const got = this.inbox.filter(pred)
		assert.equal(got.length, 0, `expected no ${what}, got: ${JSON.stringify(got)}`)
	}
	send(m) {
		this.ws.send(JSON.stringify(m))
	}
	request(m, ms) {
		const id = this.next_id++
		const reply = this.waitFor((r) => r.id === id, ms, `reply to '${m.resource}'`)
		this.send({ ...m, id })
		return reply
	}
	/** The reply's `value`, parsed. Throws with the reason on an `Err`. */
	async ask(resource, ms) {
		const r = await this.request({ resource }, ms)
		assert.notEqual(r.type, "Err", `'${resource}': ${r.value}`)
		return JSON.parse(r.value)
	}
	close() {
		this.ws.close()
	}
}

/**
 * Every core we've started. A test that fails partway would otherwise leave
 * a child alive holding its stdio pipes open, and node would never exit — a
 * hang instead of a failure. Files using `Core` call `kill_all` in `after`.
 */
export const running = new Set()
export const kill_all = () => Promise.all([...running].map((c) => c.kill()))

/**
 * One run of the client core (`client_headless`). Its data dir survives
 * `stop()`, so a test can kill it and start a fresh one over the same
 * journal — which is how the journal's durability gets tested for real.
 */
export class Core {
	constructor(data, node) {
		assert.ok(CORE_BIN, "E2E_CORE_BIN must point at the client_headless binary")
		this.events = []
		this.waiters = []
		running.add(this)
		// Key first for the lane's own door, and for `DEAD` — the same family
		// with its box at the lane's dead address, so an offline core queues
		// under the family's own journal and reconnects by reading the live
		// record. The one other address is a `Gate` speaking for the stack
		// (honesty.test.js): it answers on a loopback port no record can
		// name, so the core is handed that address directly as `TALEBOX_AT`
		// — the test instrument `client_headless` keeps for exactly this.
		const env = { ...process.env }
		if (node !== BASE && node !== DEAD) {
			for (const key of ["TALEBOX_ROOT", "TALEBOX_RECORD", "TALEBOX_DIRECTORY"])
				delete env[key]
			env.TALEBOX_AT = node
		}
		if (node === DEAD) env.TALEBOX_RECORD = process.env.E2E_DEAD_RECORD
		this.proc = spawn(CORE_BIN, [], {
			env: {
				...env,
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
	askFor(cmd, pred, what) {
		this.forget()
		const reply = this.waitFor(pred, 8000, what)
		this.send(cmd)
		return reply
	}
	pending() {
		return this.askFor({ cmd: "pending" }, (e) => e.event === "pending", "pending state")
	}
	async ready() {
		return this.waitFor((e) => e.event === "ready", 8000, "ready")
	}
	async signIn(user, pass, ms = 15000) {
		this.send({ cmd: "login", user, pass })
		const ev = await this.waitFor((e) => e.event === "login", ms, "login")
		assert.ok(ev.ok, `core login: ${ev.reason}`)
		return ev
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
