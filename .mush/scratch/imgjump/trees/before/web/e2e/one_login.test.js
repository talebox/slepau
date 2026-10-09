/**
 * Promise 11, *"one install, one login, every slepau — and one URL scheme
 * that resolves at any node"* (docs/talebox_plan.md, "The promises", and
 * "Universal links — one scheme, any node").
 *
 * One POST to `/login`, one cookie, and then nothing logs in again: auth,
 * chunk and kurji are asked in turn at the same front door, and the token is
 * checked afterwards to prove none of them quietly issued a new one.
 */
import { test, before } from "node:test"
import assert from "node:assert/strict"
import {
	BASE,
	CookieJar,
	SocketClient,
	device,
	quint,
	read,
	register,
	req,
	note,
} from "./clients.mjs"

const USER = "helena"
const PASS = "helena-pass-1"

/**
 * `/x/` is proxied to the node's own door ([web].port), not to a slepau: the
 * record decides where an id resolves, and runtime state can't be
 * rendered into an nginx config. `stack up` only spawns that door in the
 * one-binary lane, so on the default lane the proxy has nobody to talk to.
 */
const x_door = await (async () => {
	try {
		const res = await read(await fetch(`${BASE}/x/babab_dabab`, { redirect: "manual" }))
		return ![502, 504].includes(res.status)
	} catch {
		return false
	}
})()

let jar
let token

before(async () => {
	await register(new CookieJar(), USER, PASS)
	// The one login. Everything below reuses this cookie and nothing else.
	jar = await device(USER, PASS)
	token = jar.token()
})

/** A note of our own to ask the doors about — v2 bytes, its claim and all */
const write_note = async (s, title, body) => {
	const id = quint()
	// A journaled write with a client-minted id and no base is a create, so
	// the id is known here without hunting for it in a view
	const r = await s.request({
		resource: `chunks/${id}/value`,
		value: note(id, title, body),
		op: quint(),
	})
	assert.notEqual(r.type, "Err", `create: ${r.value}`)
	assert.equal(JSON.parse(r.value).outcome, "created")
	return id
}

test("one login is honoured by auth, chunk and kurji at the same door", async (t) => {
	// auth
	const me = await read(await req(jar, "/auth/user"))
	assert.equal(me.status, 200, `auth: ${me.text}`)
	assert.equal(me.json.user, USER)

	// chunk, over its socket…
	const s = await new SocketClient("/chunk/stream", jar).opened
	t.after(() => s.close())
	assert.equal((await s.ask("user")).user, USER)
	// …and over its http door, on the same cookie
	const id = await write_note(s, "Helena's note", `one login ${Date.now()}\n`)
	const got = await read(await req(jar, `/chunk/chunks/${id}`))
	assert.equal(got.status, 200, `chunk: ${got.text}`)

	// kurji. `/stats` is behind `auth_required`, so it answers a token and
	// refuses the absence of one — which is the whole claim being made here.
	const stats = await read(await req(jar, "/kurji/stats"))
	assert.equal(stats.status, 200, `kurji: ${stats.text}`)
	const logged_out = new CookieJar()
	assert.notEqual((await read(await req(logged_out, "/kurji/stats"))).status, 200)
	assert.equal((await read(await req(logged_out, "/auth/user"))).json.user, "public")

	// Three slepau, still one login: nobody handed out a fresh token on the
	// way past, so the session outlives the request that used it
	assert.equal(jar.token(), token)
})

test(
	"a universal link resolves for a client that only ever logged in once",
	{
		skip: x_door
			? false
			: "`/x/` is proxied to the node's own front door ([web].port + the lane " +
				"offset) and this lane answered 502/504 there: `stack up` spawns " +
				"auth/chunk/kurji directly and only the one-binary lane runs the door " +
				"that decides where an id resolves. Reachable now with `test e2e " +
				"--one-binary`, and everywhere once the lane can start the talebox " +
				"binary alongside the services.",
	},
	async (t) => {
		const s = await new SocketClient("/chunk/stream", jar).opened
		t.after(() => s.close())
		const title = `Universal ${Date.now()}`
		const id = await write_note(s, title, "resolved by id alone\n")

		// No second login, no api path, no service name: the id *is* the route
		const page = await read(await req(jar, `/x/${id}`))
		assert.equal(page.status, 200, `/x/${id} answered ${page.status}: ${page.text}`)
		assert.match(page.text, new RegExp(title))

		// …and it resolves *as us*. The same link logged out is chunk's
		// not-found page offering a login, never somebody else's note.
		const stranger = await read(await req(new CookieJar(), `/x/${id}`))
		assert.notEqual(stranger.status, 200)
		assert.equal(stranger.text.includes(title), false)
		assert.match(stranger.text, /login/i)

		// The link didn't cost us the login either
		assert.equal(jar.token(), token)
	}
)
