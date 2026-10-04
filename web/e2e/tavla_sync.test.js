/**
 * The room's sync on the real stack (`docs/tavla.md` §2/§4, `docs/tavla_sync.md`):
 * two members, one room, two sockets — and the box answering one of them.
 *
 * Two things this file exists for, both from a live lane where a room's
 * message was `202` and never appeared and a membership change did not reach
 * the other device:
 *
 * 1. **A message that lands while the box answers is visible at once.** The
 *    turn's own words above its anchor ride `pending`; a person's message
 *    does not — the transcript cuts *only* for the turn's own run. The box's
 *    model is a slow mock here (`PUT /auth/settings`, the `models` group), so
 *    "while the box answers" is a place the test can stand still in.
 * 2. **The save pings every member of the room on both resources**, and the
 *    sidebar row the header chips read carries the room. `seq` stepping by
 *    two on a plain save is one fact for the message and one for the head
 *    register that names it — the log saying where the words sit, not a
 *    message written twice.
 *
 * What a *device* does with those pings is the web island's (a page that has
 * picked a room holds its own word until the box's row says the same —
 * `web/apps/tavla/lib/rooms.js`); this suite pins the box's half: the ping
 * goes out, and the views it answers carry the truth.
 */
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { createServer } from "node:http"
import {
	CookieJar,
	SocketClient,
	admin,
	device,
	postJson,
	putJson,
	quint,
	read,
	register,
	req,
	sleep,
} from "./clients.mjs"

const RUB = "tavla_a"
const MILO = "tavla_b"
const PASS = "tavla-pass-1"

/** A jar and a socket for each member, and a model the test can hold open. */
let rub
let milo
let model

/**
 * A model that says one word and then waits: `release()` sends the answer and
 * `[DONE]`. One request per `hold`, so a test can stand in the middle of one
 * turn — the place the human's messages vanished from.
 */
async function slow_model() {
	const held = []
	let asked
	const asked_once = new Promise((resolve) => (asked = resolve))
	const server = createServer((req, res) => {
		let body = ""
		req.on("data", (b) => (body += b))
		req.on("end", () => {
			res.writeHead(200, {
				"content-type": "text/event-stream",
				"cache-control": "no-cache",
			})
			res.write(
				`data: ${JSON.stringify({ choices: [{ delta: { content: "thinking… " } }] })}\n\n`
			)
			held.push(() => {
				res.write(
					`data: ${JSON.stringify({ choices: [{ delta: { content: "done." } }] })}\n\n`
				)
				res.write("data: [DONE]\n\n")
				res.end()
			})
			asked()
		})
	})
	await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve))
	return {
		url: `http://127.0.0.1:${server.address().port}`,
		asked: asked_once,
		release: () => held.shift()?.(),
		close: () => server.close(),
	}
}

/** Fail instead of hanging when a promise the box owes us never comes. */
function within(promise, ms, what) {
	return Promise.race([
		promise,
		sleep(ms).then(() => assert.fail(`${what} within ${ms}ms`)),
	])
}

/** Poll a socket's view until it says `pred` — a device refetching on a ping. */
async function view_when(socket, id, what, pred, ms = 15000) {
	const until = Date.now() + ms
	let v
	while (Date.now() < until) {
		v = await socket.ask(`conversations/${id}`)
		if (pred(v)) return v
		await sleep(150)
	}
	assert.fail(`${what} never showed: ${JSON.stringify(v)}`)
}

const plain = async (jar, id, text, body = {}) =>
	read(
		await postJson(jar, `/tavla/conversations/${id}/messages`, {
			text,
			client_id: quint(),
			...body,
		})
	)
const turn = async (jar, id, text) =>
	read(
		await postJson(jar, `/tavla/v1/chat/completions`, {
			messages: [{ role: "user", content: text }],
			conversation: id,
			detach: true,
			client_id: quint(),
		})
	)
const patch = async (jar, id, body) =>
	read(
		await req(jar, `/tavla/conversations/${id}`, {
			method: "PATCH",
			headers: { "content-type": "application/json" },
			body: JSON.stringify(body),
		})
	)
const row_of = async (socket, id) =>
	(await socket.ask("conversations")).find((c) => c.id === id)

before(async () => {
	// A member arrives the way real ones do: the admin mints an invite
	// (`clients.mjs`, stacked on `stack.test.js`'s alice).
	for (const user of [RUB, MILO]) await register(new CookieJar(), user, PASS)
	rub = await device(RUB, PASS)
	milo = await device(MILO, PASS)
	assert.ok(rub.token() && milo.token())

	// The room's model, and nothing else, is the slow one — a catalogue row the
	// `thinking` binding names (`common::models::ask`). There is no model env any
	// more: the old `models.big` left the table.
	model = await slow_model()
	const set = await read(
		await putJson(await admin(), "/auth/settings", {
			group: "models",
			values: {
				"models.catalogue": [{ name: "slow", url: model.url, caps: ["text>text"] }],
				"models.thinking": "slow",
			},
		})
	)
	assert.equal(set.status, 200, `the Models list: ${set.text}`)
})

after(async () => {
	const reset = await read(
		await putJson(await admin(), "/auth/settings", {
			group: "models",
			values: { "models.catalogue": null, "models.thinking": null },
		})
	)
	assert.equal(reset.status, 200, `the Models list back to none: ${reset.text}`)
	model?.close()
})

test("a member's plain message shows while the box is answering", async (t) => {
	const a = await new SocketClient("/tavla/stream", rub).opened
	const b = await new SocketClient("/tavla/stream", milo).opened
	t.after(() => {
		a.close()
		b.close()
	})
	const name = (await a.ask("user")).assistant
	assert.ok(name, "the box has a name to be addressed by")

	const id = quint()
	// The room's first line is a plain one and carries the room.
	const born = await plain(milo, id, "the room opens", {
		members: [MILO, RUB],
		assistant: true,
	})
	assert.equal(born.status, 202, born.text)

	// One member names the box: a turn starts, and the model holds it open.
	const asked = await turn(rub, id, `@${name} are you there?`)
	assert.equal(asked.status, 202, asked.text)
	await within(model.asked, 10000, "the box dialling the model")
	await view_when(a, id, "the turn streaming", (v) => !!v.pending)

	// **The other member speaks while the box answers** — the plain door.
	const sent = await plain(milo, id, "milo while lyra thinks")
	assert.equal(sent.status, 202, sent.text)

	// The view the *other* member's open chat fetches — the ping's answer —
	// must show it, with the turn still riding `pending`.
	const during = await view_when(a, id, "the message beside the running turn", (v) =>
		v.messages.some((m) => m.content === "milo while lyra thinks")
	)
	assert.ok(during.pending, `the turn is still the pending answer: ${JSON.stringify(during)}`)
	assert.equal(during.pending.content, "thinking… ")
	assert.deepEqual(
		during.messages.map((m) => m.content),
		["the room opens", `@${name} are you there?`, "milo while lyra thinks"]
	)

	// The same window, the other half of the report: a membership change
	// offered **while the turn runs** is refused (the turn's tree would write
	// the old room back at its next save, `docs/tavla.md` §2) — so a pick
	// made in that window never reached the other device at all. Offered
	// again once the box is free (below), it lands and the row hears it.
	const refused = await patch(rub, id, { assistant: false })
	assert.equal(refused.status, 409, `the pick is refused mid-answer: ${refused.text}`)

	// The model finishes: the answer lands above the message, and nothing the
	// person said is lost or shown twice.
	model.release()
	const settled = await view_when(
		a,
		id,
		"the settled answer",
		(v) => !v.pending && v.messages.some((m) => m.content.includes("done."))
	)
	assert.deepEqual(
		settled.messages.map((m) => m.content),
		["the room opens", `@${name} are you there?`, "milo while lyra thinks", "thinking… done."]
	)

	// The pick the running turn refused, offered again now that the box is
	// free: it lands, and the other member's row hears it.
	a.forget()
	const changed = await patch(rub, id, { assistant: false })
	assert.equal(changed.status, 200, changed.text)
	await a.waitFor(
		(m) => m.resource === `conversations/${id}` && m.value === undefined,
		8000,
		"the membership change's ping"
	)
	assert.equal((await row_of(a, id)).assistant, false, "the box is out, on the other member's row")
})

test("a plain save pings every member and steps seq by two", async (t) => {
	const a = await new SocketClient("/tavla/stream", rub).opened
	const b = await new SocketClient("/tavla/stream", milo).opened
	t.after(() => {
		a.close()
		b.close()
	})
	const id = quint()
	assert.equal(
		(await plain(milo, id, "the room opens", { members: [MILO, RUB], assistant: true })).status,
		202
	)
	const before = await a.ask(`conversations/${id}`)

	a.forget()
	b.forget()
	const sent = await plain(milo, id, "plain words")
	assert.equal(sent.status, 202, sent.text)
	assert.equal(
		sent.json.seq,
		before.seq + 2,
		`one fact for the message and one for its head: ${sent.text}`
	)

	// The other member's socket hears **both** resources — the sidebar and
	// this transcript — and refetching the transcript holds the message.
	await a.waitFor((m) => m.resource === "conversations" && m.value === undefined, 8000, "the sidebar ping")
	await a.waitFor(
		(m) => m.resource === `conversations/${id}` && m.value === undefined,
		8000,
		"the transcript ping"
	)
	const now = await a.ask(`conversations/${id}`)
	assert.equal(now.seq, sent.json.seq, "the view's version is the receipt's")
	assert.ok(
		now.messages.some((m) => m.content === "plain words"),
		`the message is on the other member's screen: ${JSON.stringify(now)}`
	)
	assert.equal(await row_of(a, id).then((r) => r.last.preview), "plain words")
})

test("a membership change reaches the other member's chat", async (t) => {
	const a = await new SocketClient("/tavla/stream", rub).opened
	const b = await new SocketClient("/tavla/stream", milo).opened
	t.after(() => {
		a.close()
		b.close()
	})
	const id = quint()
	// A people-only room: the box is out, and the other member's row says so.
	const born = await plain(milo, id, "just us", {
		members: [MILO, RUB],
		assistant: false,
	})
	assert.equal(born.status, 202, born.text)
	assert.ok(born.json.seq > 0, "the room is saved")
	assert.equal((await row_of(a, id)).assistant, false)

	// One member changes the room: the box is in it now.
	a.forget()
	const changed = await patch(rub, id, { assistant: true })
	assert.equal(changed.status, 200, changed.text)

	// The other member's socket is pinged on both resources…
	await a.waitFor((m) => m.resource === "conversations" && m.value === undefined, 8000, "the sidebar ping")
	await a.waitFor(
		(m) => m.resource === `conversations/${id}` && m.value === undefined,
		8000,
		"the transcript ping"
	)
	// …and the row the header chips read carries the box's place.
	const row = await row_of(a, id)
	assert.equal(row.assistant, true, `the box is in the room: ${JSON.stringify(row)}`)
	assert.deepEqual(
		[...row.members].sort(),
		[RUB, MILO].sort(),
		`the room's people: ${JSON.stringify(row)}`
	)
})
