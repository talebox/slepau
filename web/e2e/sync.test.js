/**
 * Promise 1, the other half: *"a note made on your phone, anywhere, lands
 * home **and syncs everywhere**"* (docs/talebox_plan.md, "The promises").
 *
 * `core.test.js` proves the landing — queue offline, drain on reunion. This
 * proves the *everywhere*: a second client, its own login and its own
 * connection, sees what the first one wrote without being asked, and a share
 * carries it to a second account.
 *
 * Client A is the phone (`client_headless`, the real journal). Client B is a
 * second device on the same account: a separate login, a separate socket.
 */
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import {
	BASE,
	CookieJar,
	Core,
	DEAD,
	SocketClient,
	device,
	hash,
	kill_all,
	quint,
	read,
	register,
	req,
} from "./clients.mjs"

const USER = "dana"
const PASS = "dana-pass-1"
/** The second account a share has to reach */
const OTHER = "erik"
const OTHER_PASS = "erik-pass-1"

let dir
/** A's cookie, for reading back what the phone wrote (never for writing) */
let phone
/** B: the same account, a second login — a second device, not a second tab */
let laptop

/**
 * A core with the lane's key-first env in place, when there is one:
 * `clients.mjs`'s `Core` spreads `process.env`, so the root and the record
 * file only have to be in it for the spawn. `DEAD` is an address-road case
 * (an unreachable box on purpose), so it runs with the family env removed;
 * F5 folds this into `clients.mjs` once `test.nu` exports
 * `TALEBOX_ROOT`/`TALEBOX_RECORD`.
 */
function core_at(data, node) {
	const keys = ["TALEBOX_ROOT", "TALEBOX_RECORD", "TALEBOX_DIRECTORY"]
	const saved = keys.map((key) => [key, process.env[key]])
	if (node === DEAD) for (const key of keys) delete process.env[key]
	const core = new Core(data, node)
	for (const [key, value] of saved) {
		if (value === undefined) delete process.env[key]
		else process.env[key] = value
	}
	return core
}

before(async () => {
	dir = mkdtempSync(join(tmpdir(), "talebox-sync-"))
	await register(new CookieJar(), USER, PASS)
	// Two logins, two jars — B never borrows A's state, only its account
	phone = await device(USER, PASS)
	laptop = await device(USER, PASS)
	assert.ok(phone.token() && laptop.token())
})

after(async () => {
	await kill_all()
	if (dir) rmSync(dir, { recursive: true, force: true })
})

test("a note written in airplane mode reaches a second device", async (t) => {
	const b = await new SocketClient("/chunk/stream", laptop).opened
	t.after(() => b.close())
	// Same account, its own connection
	assert.equal((await b.ask("user")).user, USER)

	const data = join(dir, "airplane")
	const id = quint()
	const note = `# On the train\n\nwritten in airplane mode ${Date.now()}\n`

	let core = core_at(data, DEAD)
	await core.ready()
	await core.waitFor(
		(e) => e.event === "status" && e.state === "offline",
		8000,
		"an honest offline"
	)
	core.send({ cmd: "write", resource: `chunks/${id}/value`, value: note })
	await core.waitFor(
		(e) => e.event === "pending" && e.count === 1,
		8000,
		"the write to be queued"
	)
	// Nobody has been told yet, so B must not pretend to know
	assert.equal(
		(await b.request({ resource: `chunks/${id}/value` })).type,
		"Err",
		"B saw a note that never left the phone"
	)
	await core.stop()

	// The network returns. No user action on either device.
	b.forget()
	core = core_at(data, BASE)
	t.after(() => core.stop())
	await core.ready()
	await core.signIn(USER, PASS)
	const acked = await core.waitFor(
		(e) => e.event === "acked",
		20000,
		"the queued write to land"
	)
	assert.equal(acked.outcome, "created")
	assert.equal(acked.id, id)

	// B's access changed, so B is told to re-ask — the ping is what makes
	// "syncs everywhere" happen without a reload
	await b.waitFor((m) => m.resource === "chunks", 8000, "'chunks' ping on B")
	const notes = await b.ask("views/notes")
	assert.ok(
		notes.some((n) => n.id === id),
		`the note is not in B's list: ${JSON.stringify(notes)}`
	)
	assert.equal(await b.ask(`chunks/${id}/value`), note)
})

test("a second device sees the first one's edit without asking for it", async (t) => {
	const b = await new SocketClient("/chunk/stream", laptop).opened
	t.after(() => b.close())

	const core = core_at(join(dir, "edit"), BASE)
	t.after(() => core.stop())
	await core.ready()
	await core.signIn(USER, PASS)

	const id = quint()
	const first = `# Shopping\n\nmilk ${Date.now()}\n`
	core.send({ cmd: "write", resource: `chunks/${id}/value`, value: first })
	assert.equal(
		(await core.waitFor((e) => e.event === "acked", 20000, "the create")).outcome,
		"created"
	)
	await b.waitFor((m) => m.resource === "chunks", 8000, "'chunks' ping on B")

	// The base is what home holds, not what we typed: a journaled edit whose
	// base doesn't match the stored value is a conflict, not an edit
	const stored = await read(await req(phone, `/chunk/chunks/${id}`))
	assert.equal(stored.status, 200, `chunk get: ${stored.text}`)
	assert.equal(stored.json.value, first)

	// Both sides forget: an ack matched against history would be the create's
	b.forget()
	core.forget()
	const second = `${first}eggs\n`
	core.send({
		cmd: "write",
		resource: `chunks/${id}/value`,
		value: second,
		base: hash(stored.json.value),
	})
	assert.equal(
		(await core.waitFor((e) => e.event === "acked", 20000, "the edit")).outcome,
		"applied"
	)

	// The view broadcast is what a second device reacts to
	await b.waitFor((m) => m.resource === `chunks/${id}`, 8000, "the edit's broadcast")
	assert.equal(await b.ask(`chunks/${id}/value`), second)
})

test("a share carries the note to a second account", async (t) => {
	await register(new CookieJar(), OTHER, OTHER_PASS)
	const other = await device(OTHER, OTHER_PASS)
	const c = await new SocketClient("/chunk/stream", other).opened
	t.after(() => c.close())
	assert.equal((await c.ask("user")).user, OTHER)

	const core = core_at(join(dir, "share"), BASE)
	t.after(() => core.stop())
	await core.ready()
	await core.signIn(USER, PASS)

	const id = quint()
	const marker = `dinner at eight ${Date.now()}`
	const mine = `# Plans\n\n${marker}\n`
	core.send({ cmd: "write", resource: `chunks/${id}/value`, value: mine })
	assert.equal(
		(await core.waitFor((e) => e.event === "acked", 20000, "the create")).outcome,
		"created"
	)

	// Unshared, it doesn't exist as far as the other account is concerned
	assert.equal((await c.request({ resource: `chunks/${id}/value` })).type, "Err")

	const stored = await read(await req(phone, `/chunk/chunks/${id}`))
	assert.equal(stored.status, 200, `chunk get: ${stored.text}`)

	c.forget()
	core.forget()
	const shared = `# Plans\nshare: ${OTHER} r\n\n${marker}\n`
	core.send({
		cmd: "write",
		resource: `chunks/${id}/value`,
		value: shared,
		base: hash(stored.json.value),
	})
	assert.equal(
		(await core.waitFor((e) => e.event === "acked", 20000, "the share")).outcome,
		"applied"
	)

	// Their access changed, so they get the ping — the same mechanism a
	// second device of our own gets, which is the point
	await c.waitFor((m) => m.resource === "chunks", 8000, "'chunks' ping on the other account")
	assert.match(await c.ask(`chunks/${id}/value`), new RegExp(marker))
})
