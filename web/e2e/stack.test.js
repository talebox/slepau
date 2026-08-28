import { test, before } from "node:test"
import assert from "node:assert/strict"
import { brotliDecompressSync } from "node:zlib"
import { applyDiff } from "../common/utils/diff.js"
// The one import from the shared module: the super's credentials, so the
// later files' invites are minted by the same account this file registers.
import { ADMIN } from "./clients.mjs"

// The stack behind these is the *front door* nginx renders from
// config/routes.toml (scripts/nginx.nu, `stack` flavor) — the same shape the
// app and the guest door get. So an api path is `/chunk/…`, not `/…`.
const BASE = process.env.E2E_BASE || "http://chunk.localhost:8123"
const BASE_WS = process.env.E2E_BASE_WS || "ws://chunk.localhost:8123"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/**
 * Cookie jar that respects Domain (Node's fetch doesn't enforce it,
 * so a leak here would hide real cookie-scoping bugs).
 */
class CookieJar {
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
}

const req = async (jar, path, opts = {}) => {
	const url = BASE + path
	const headers = { ...opts.headers }
	const cookie = jar.header(url)
	if (cookie) headers.cookie = cookie
	const res = await fetch(url, { ...opts, headers, redirect: "manual" })
	jar.store(res.headers.getSetCookie(), url)
	return res
}
const postJson = (jar, path, body) =>
	req(jar, path, {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify(body),
	})

/**
 * Minimal socket client: id'd request/reply + broadcast inbox.
 * chunk replies are brotli-compressed binary, broadcasts plain text.
 */
class SocketClient {
	constructor(path, jar) {
		const url = BASE_WS + path
		const cookie = jar.header(url)
		this.ws = new WebSocket(url, cookie ? { headers: { cookie } } : undefined)
		this.ws.binaryType = "arraybuffer"
		this.inbox = []
		this.waiters = []
		this.next_id = 1
		this.opened = new Promise((resolve, reject) => {
			this.ws.onopen = () => resolve()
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
	close() {
		this.ws.close()
	}
}

const alice = new CookieJar()
const bob = new CookieJar()

before(async () => {
	// auth is rate-limited (burst 5, 2/s per ip): space the calls out
	const pace = () => sleep(400)

	// The first register on an empty box claims it: alice is the super
	const r1 = await postJson(alice, "/auth/register", ADMIN)
	assert.equal(r1.status, 200, `register alice: ${await r1.text()}`)
	await pace()
	const l1 = await postJson(alice, "/login", ADMIN)
	assert.equal(l1.status, 200, `login alice: ${await l1.text()}`)
	await pace()

	// Everyone after the first arrives by invite: alice mints one for bob…
	const mint = await postJson(alice, "/auth/invites", { user: "bob" })
	const minted = await mint.text()
	assert.equal(mint.status, 200, `invite bob: ${minted}`)
	const { id, secret } = JSON.parse(minted)
	await pace()
	// …and bob redeems it, picking his password. The redeem already logs
	// him in; the login after proves that password works on the plain door.
	const r2 = await postJson(bob, "/auth/invite", {
		id,
		secret,
		user: "bob",
		pass: "bob-pass-123",
	})
	assert.equal(r2.status, 200, `redeem bob: ${await r2.text()}`)
	await pace()
	const l2 = await postJson(bob, "/login", { user: "bob", pass: "bob-pass-123" })
	assert.equal(l2.status, 200, `login bob: ${await l2.text()}`)
	await pace()
})

test("login sets a Domain-scoped auth cookie", () => {
	const cookie = alice.cookies.get("auth")
	assert.ok(cookie, "no auth cookie stored")
	assert.equal(cookie.domain, "chunk.localhost")
	// v4.public: signed with K_SECRET, verified with K_PUBLIC. A box needs
	// only the public key to verify — the shape blind holders need.
	assert.match(alice.header(`${BASE}/chunk/stream`), /^auth=v4\.public\./)
})

test("login with a bad password sets no cookie", async () => {
	await sleep(400) // auth rate limit
	const jar = new CookieJar()
	const res = await postJson(jar, "/login", { user: "alice", pass: "wrong" })
	assert.notEqual(res.status, 200)
	assert.equal(jar.cookies.size, 0)
})

test("websocket without a cookie opens as 'public'", async (t) => {
	// Unauthenticated access is downgraded to the public user by design
	// (public notes are readable without login), never rejected
	const s = new SocketClient("/chunk/stream", new CookieJar())
	t.after(() => s.close())
	await s.opened
	const me = await s.request({ resource: "user" })
	assert.equal(JSON.parse(me.value).user, "public")
})

test("a tampered cookie is downgraded to 'public', not authenticated", async (t) => {
	const jar = new CookieJar()
	jar.cookies.set("auth", {
		name: "auth",
		value: "v4.public.tampered",
		domain: "chunk.localhost",
		path: "/",
	})
	const s = new SocketClient("/chunk/stream", jar)
	t.after(() => s.close())
	await s.opened
	const me = await s.request({ resource: "user" })
	assert.equal(JSON.parse(me.value).user, "public")
})

test("chunk create, access scoping, share and live diff over the socket", async (t) => {
	const a = new SocketClient("/chunk/stream", alice)
	const b = new SocketClient("/chunk/stream", bob)
	await Promise.all([a.opened, b.opened])
	t.after(() => {
		a.close()
		b.close()
	})

	// Alice creates a note over HTTP PUT
	const put = await req(alice, "/chunk/chunks", {
		method: "PUT",
		headers: { "content-type": "application/json" },
		body: JSON.stringify({ value: "# Secret Note\n\nbody one" }),
	})
	assert.equal(put.status, 200, `put: ${await put.text()}`)

	// Her access changed -> she gets a "chunks" ping; bob must not
	await a.waitFor((m) => m.resource === "chunks", 3000, "'chunks' ping")
	await b.nothingFor((m) => m.resource === "chunks", 500, "'chunks' ping")

	// Find the note's id in her notes view
	const notes = await a.request({ resource: "views/notes" })
	const list = JSON.parse(notes.value)
	const note = list.find((n) => JSON.stringify(n).includes("Secret Note"))
	assert.ok(note, `note not in views/notes: ${notes.value}`)
	const id = note.id
	assert.ok(id, `note has no id: ${JSON.stringify(note)}`)

	// The value is the full chunk text (title + share header + body)
	const val = await a.request({ resource: `chunks/${id}/value` })
	assert.equal(JSON.parse(val.value), "# Secret Note\n\nbody one")

	// Bob has no access; to him it doesn't exist
	const denied = await b.request({ resource: `chunks/${id}/value` })
	assert.equal(denied.type, "Err", `expected Err, got: ${JSON.stringify(denied)}`)

	// Edit over the socket: Ok reply + view broadcast, but no diff echo
	const edited = "# Secret Note\n\nbody one\n\nmore"
	const edit = await a.request({
		resource: `chunks/${id}/value`,
		value: edited,
	})
	assert.equal(edit.type, "Ok", `edit: ${JSON.stringify(edit)}`)
	await a.waitFor((m) => m.resource === `chunks/${id}`, 3000, "view broadcast")
	await a.nothingFor(
		(m) => m.resource === `chunks/${id}/value/diff`,
		300,
		"diff echo (sender must be skipped)"
	)

	// Share with bob -> his access changed, he gets a "chunks" ping
	// (chunk is rate-limited to burst 5 + 2/s per ip; the suite's upgrades
	// and PUTs drain that, so let the bucket refill before this PUT)
	await sleep(1500)
	b.forget()
	const share = await req(alice, "/chunk/chunks", {
		method: "PUT",
		headers: { "content-type": "application/json" },
		body: JSON.stringify({
			id,
			value: "# Secret Note\nshare: bob w\n\nbody one\n\nmore",
		}),
	})
	assert.equal(share.status, 200, `share: ${await share.text()}`)
	await b.waitFor((m) => m.resource === "chunks", 3000, "'chunks' ping after share")

	// Bob sees the note now
	const b_notes = await b.request({ resource: "views/notes" })
	assert.ok(b_notes.value.includes("Secret Note"), b_notes.value)

	// Bob edits; alice heals her copy with the live diff broadcast,
	// applied by the same JS the web app uses
	const shared = "# Secret Note\nshare: bob w\n\nbody one\n\nmore"
	a.forget()
	const b_edit = await b.request({
		resource: `chunks/${id}/value`,
		value: `${shared}\n\nbob was here`,
	})
	assert.equal(b_edit.type, "Ok", `bob edit: ${JSON.stringify(b_edit)}`)
	const diff_msg = await a.waitFor(
		(m) => m.resource === `chunks/${id}/value/diff`,
		3000,
		"diff broadcast"
	)
	const [healed] = applyDiff(shared, JSON.parse(diff_msg.value))
	assert.equal(healed, `${shared}\n\nbob was here`)
})
