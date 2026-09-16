/**
 * Promise 12, *"offline never lies"* (docs/talebox_plan.md, "The promises" —
 * offline honesty).
 *
 * `web/common/utils/honesty.test.js` proves the widget is a pure function of
 * what it is told, which by construction cannot catch a lie. This one asks
 * the *real* core what it believes and then checks with home: every time the
 * widget would say "Home ✓" the note has to actually be there, and every
 * time a write is still in the journal it must not.
 *
 * "The owner is unreachable" is manufactured from the client side with a
 * killable TCP forwarder in front of the stack — the core dials the gate, and
 * cutting it is the network going away with the box still running. That also
 * makes "recovers without a reload" testable: the gate comes back, the same
 * process drains.
 */
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { createServer, connect } from "node:net"
import { mkdtempSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { honesty_status } from "../common/utils/honesty.ts"
import {
	BASE,
	CookieJar,
	Core,
	DEAD,
	device,
	kill_all,
	quint,
	read,
	register,
	req,
	note,
} from "./clients.mjs"

const USER = "frida"
const PASS = "frida-pass-1"

/**
 * `Status` + queue → `PendingStateKind`, mirroring `Live::kind` in
 * app/src-tauri/src/core.rs: the one seam between the core's events and what
 * the shell hands the widget over the bridge. Pinned on the Rust side by
 * `state_reads_the_queue_against_the_connection`.
 */
const kind = (state, count, signed_in = true) => {
	if (!signed_in || state === "signed_out") return "signed_out"
	// Connecting is offline until proven otherwise: a spinner that might mean
	// "connected" is the lie being avoided. "" is a core that has not said
	// anything yet, which proves even less.
	if (state === "connecting" || state === "offline" || !state) return "offline"
	return count > 0 ? "syncing" : "ok"
}

/** What the app would render, given what the core just said */
const widget = (ev, signed_in = true) =>
	honesty_status({
		in_app: true,
		pending: {
			count: ev.count,
			resources: ev.resources ?? [],
			state: kind(ev.state, ev.count, signed_in),
		},
	})

/** "Home ✓" with a green dot is the only thing that claims a note is home */
const claims_synced = (w) => w.tone === "ok" && !w.busy

let dir
let jar

/** Is the note at home, for a browser to read? */
const at_home = async (id) => {
	const got = await read(await req(jar, `/chunk/chunks/${id}`))
	return got.status === 200 ? got.json?.value : undefined
}

/**
 * A killable forwarder in front of the stack: `cut()` is the box becoming
 * unreachable with the client still running, `heal()` is it coming back on
 * the same address — no restart on either side.
 */
class Gate {
	constructor(target) {
		const u = new URL(target)
		this.host = u.hostname
		this.upstream = Number(u.port || 80)
		this.live = new Set()
		this.port = 0
	}
	get node() {
		return `http://127.0.0.1:${this.port}`
	}
	heal() {
		this.server = createServer((down) => {
			const up = connect(this.upstream, this.host)
			this.live.add(down)
			this.live.add(up)
			const bye = () => {
				this.live.delete(down)
				this.live.delete(up)
				down.destroy()
				up.destroy()
			}
			for (const s of [down, up]) {
				s.on("error", bye)
				s.on("close", bye)
			}
			down.pipe(up)
			up.pipe(down)
		})
		return new Promise((resolve, reject) => {
			this.server.on("error", reject)
			// Port 0 the first time, the same port every time after: a client
			// that had to be re-pointed wouldn't be the same client
			this.server.listen(this.port, "127.0.0.1", () => {
				this.port = this.server.address().port
				resolve(this)
			})
		})
	}
	cut() {
		const closed = new Promise((r) => this.server.close(r))
		// The listener refusing new connections isn't enough: the core is
		// holding an established socket
		for (const s of this.live) s.destroy()
		this.live.clear()
		return closed
	}
}

before(async () => {
	dir = mkdtempSync(join(tmpdir(), "talebox-honesty-"))
	await register(new CookieJar(), USER, PASS)
	jar = await device(USER, PASS)
})

after(async () => {
	await kill_all()
	if (dir) rmSync(dir, { recursive: true, force: true })
})

test("a queued write never reads as a synced write", async (t) => {
	const data = join(dir, "queued")
	const id = quint()

	let core = new Core(data, DEAD)
	await core.ready()
	await core.waitFor(
		(e) => e.event === "status" && e.state === "offline",
		8000,
		"an honest offline"
	)
	core.send({ cmd: "write", resource: `chunks/${id}/value`, value: note(id, "Queued") })
	const queued = await core.waitFor(
		(e) => e.event === "pending" && e.count === 1,
		8000,
		"the write to be queued"
	)

	const w = widget(queued)
	assert.equal(claims_synced(w), false, JSON.stringify(w))
	assert.equal(w.tone, "bad")
	assert.match(w.label, /offline/i)
	assert.match(w.detail, /1 waiting/)
	// The lie the widget is not telling: home genuinely hasn't got it
	assert.equal(await at_home(id), undefined)

	// Killed and reopened: the journal is a real file, so the grey check has
	// to survive the restart too — a fresh process that reads "Home ✓" over a
	// full journal is the same lie with a clean slate
	await core.kill()
	core = new Core(data, DEAD)
	t.after(() => core.stop())
	const ready = await core.ready()
	assert.equal(ready.pending, 1, "the journal is a real file")
	await core.waitFor(
		(e) => e.event === "status" && e.state === "offline",
		8000,
		"an honest offline again"
	)
	const after_restart = await core.pending()
	assert.equal(claims_synced(widget(after_restart)), false)
	assert.equal(after_restart.count, 1)
	assert.equal(await at_home(id), undefined)
})

test("a stale token is a question for a human, and answering it needs no reload", async (t) => {
	const data = join(dir, "signed-out")
	const id = quint()
	const value = note(id, "Signed out", `written anyway ${Date.now()}\n`)

	const core = new Core(data, BASE)
	t.after(() => core.stop())
	await core.ready()
	await core.signIn(USER, PASS)

	// `logout` forgets the token without touching the journal: what a stale
	// token looks like from the outside
	core.send({ cmd: "logout" })
	await core.waitFor(
		(e) => e.event === "status" && e.state === "signed_out",
		8000,
		"the core to say it is signed out"
	)
	core.send({ cmd: "write", resource: `chunks/${id}/value`, value })
	const stuck = await core.waitFor(
		(e) => e.event === "pending" && e.count === 1 && e.state === "signed_out",
		8000,
		"a write waiting on a login"
	)

	const w = widget(stuck)
	assert.equal(claims_synced(w), false, JSON.stringify(w))
	// Nothing is draining, so a spinner would be a lie; the words have to be
	// something a human can act on
	assert.equal(w.busy, false)
	assert.equal(w.actionable, true)
	assert.match(w.label, /signed out/i)
	assert.match(w.detail, /1/)
	assert.equal(await at_home(id), undefined)

	// The human answers, in the same process: no restart, no reload. Forget
	// first, so the drain below is matched against this login and not against
	// the empty queue the first one published.
	core.forget()
	await core.signIn(USER, PASS)
	const acked = await core.waitFor(
		(e) => e.event === "acked",
		20000,
		"the queued write to land"
	)
	assert.equal(acked.outcome, "created")
	const drained = await core.waitFor(
		(e) => e.event === "pending" && e.count === 0 && e.state === "online",
		20000,
		"an empty queue on a live connection"
	)
	// Only now may it say home — and now it is true
	assert.equal(claims_synced(widget(drained)), true, JSON.stringify(widget(drained)))
	assert.equal(await at_home(id), value)
})

test("the owner going away shows up, and coming back needs no reload", async (t) => {
	const gate = await new Gate(BASE).heal()
	t.after(() => gate.cut())
	const data = join(dir, "unreachable")

	const core = new Core(data, gate.node)
	t.after(() => core.stop())
	await core.ready()
	await core.signIn(USER, PASS)

	// Reachable: one write, drained, and the widget is telling the truth
	const first = quint()
	const one = note(first, "Before", `${Date.now()}\n`)
	core.send({ cmd: "write", resource: `chunks/${first}/value`, value: one })
	await core.waitFor(
		(e) => e.event === "acked" && e.outcome === "created",
		20000,
		"the first write to land"
	)
	const drained = await core.waitFor(
		(e) => e.event === "pending" && e.count === 0 && e.state === "online",
		20000,
		"an empty queue"
	)
	assert.equal(claims_synced(widget(drained)), true)
	assert.equal(await at_home(first), one)

	// The box goes away under a running client
	await gate.cut()
	const lost = await core.waitFor(
		(e) => e.event === "status" && e.state === "offline",
		30000,
		"the core to notice the owner is gone"
	)
	assert.ok(lost.reason, "an offline with no reason to show")
	const badged = await core.pending()
	assert.equal(claims_synced(widget(badged)), false, JSON.stringify(widget(badged)))
	assert.equal(widget(badged).tone, "bad")

	// Authorship carries on, and the widget says where the writes are
	const second = quint()
	const two = note(second, "During", `${Date.now()}\n`)
	core.send({ cmd: "write", resource: `chunks/${second}/value`, value: two })
	const waiting = await core.waitFor(
		(e) => e.event === "pending" && e.count === 1,
		8000,
		"the write to be queued"
	)
	assert.equal(claims_synced(widget(waiting)), false)
	assert.match(widget(waiting).detail, /1 waiting/)
	assert.equal(await at_home(second), undefined)

	// The box comes back on the same address. Nobody reloads anything: the
	// reconnect backoff caps at 60s (client/src/conn), so a 60s budget can
	// expire one attempt short of the cap — give it the cap plus a full
	// extra attempt rather than racing the scheduler.
	core.forget()
	await gate.heal()
	await core.waitFor(
		(e) => e.event === "acked" && e.id === second,
		120000,
		"the queue to drain by itself"
	)
	const recovered = await core.waitFor(
		(e) => e.event === "pending" && e.count === 0 && e.state === "online",
		20000,
		"an honest 'Home ✓' again"
	)
	assert.equal(claims_synced(widget(recovered)), true, JSON.stringify(widget(recovered)))
	assert.equal(await at_home(second), two)
})

test(
	"a write held at a stage reads as provisional, never as settled",
	{
		skip:
			"promise 12's 'staleness is badged' half: `stack up` boots chunk with no " +
			"stage (TALEBOX_STAGE unset) and one owner that is always itself, so no " +
			"read can come back badged `staged` and no widget can be caught calling a " +
			"provisional write settled. Reachable once the stack lane can spawn a " +
			"chunk holding a stage journal for an unreachable owner — the same " +
			"missing piece docs/testing.md records for `test fed`'s shared-stage leg.",
	},
	() => {}
)
