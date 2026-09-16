/**
 * Promise 6, *"no machine merges your words — conflicts return as named
 * copies in an inbox a human empties"* (docs/talebox_plan.md, "The promises",
 * and the front door's conflicts inbox: *"copies that only sit beside their
 * originals rot unseen"*).
 *
 * `core.test.js` proves a stale base comes back as a copy beside the
 * original. This proves the copy is *surfaced*: it is named after the write
 * that lost the race, the in-place view nests it out of sight, the inbox
 * listing (`views/conflicts`, chunk/src/socket.rs) carries it at the top
 * level, and the count stays up until a human deletes it.
 *
 * The listing is what's asserted, not the render — `Conflicts.svelte` reads
 * exactly this, and there is no DOM here.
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
	SocketClient,
	delJson,
	device,
	hash,
	kill_all,
	putJson,
	quint,
	read,
	register,
	req,
	note,
} from "./clients.mjs"

const USER = "gustav"
const PASS = "gustav-pass-1"

let dir
let jar

before(async () => {
	dir = mkdtempSync(join(tmpdir(), "talebox-inbox-"))
	await register(new CookieJar(), USER, PASS)
	jar = await device(USER, PASS)
})

after(async () => {
	await kill_all()
	if (dir) rmSync(dir, { recursive: true, force: true })
})

/** The inbox exactly as the page asks for it */
const inbox = (s) => s.ask("views/conflicts")
/** The marker the server lifts out of `props` so a flat view can badge too */
const conflict_of = (v) => v.conflict_of ?? v.props?.conflict_of

test("a conflict copy is named, listed, and stays listed until a human clears it", async (t) => {
	const s = await new SocketClient("/chunk/stream", jar).opened
	t.after(() => s.close())

	// Nothing to resolve yet: the count has to start at zero or "nonzero
	// until resolved" proves nothing
	assert.deepEqual(await inbox(s), [])

	const core = new Core(join(dir, "conflict"), BASE)
	t.after(() => core.stop())
	await core.ready()
	await core.signIn(USER, PASS)

	// The note exists and both sides know it
	const id = quint()
	const original = note(id, "Groceries", "milk\n")
	core.send({ cmd: "write", resource: `chunks/${id}/value`, value: original })
	assert.equal(
		(await core.waitFor((e) => e.event === "acked", 20000, "the create")).outcome,
		"created"
	)

	// Meanwhile someone edited it at home
	const home = note(id, "Groceries", "milk, eggs\n")
	const edited = await read(await putJson(jar, "/chunk/chunks", { id, value: home }))
	assert.equal(edited.status, 200, `home edit: ${edited.text}`)

	// The offline edit was made against the version before that
	core.forget()
	const mine = note(id, "Groceries", "milk, bread\n")
	core.send({
		cmd: "write",
		resource: `chunks/${id}/value`,
		value: mine,
		base: hash(original),
	})
	const acked = await core.waitFor(
		(e) => e.event === "acked" && e.outcome === "conflict",
		20000,
		"a conflict copy"
	)
	const copy_id = acked.conflict_id
	assert.ok(copy_id, "the copy has an id")

	// 1. The copy is real, carries the words verbatim, and points home
	const copy = await read(await req(jar, `/chunk/chunks/${copy_id}`))
	assert.equal(copy.status, 200, `copy: ${copy.text}`)
	assert.match(copy.json.value, /milk, bread/)
	assert.match(copy.json.value, new RegExp(`^parents: ${id}$`, "m"))
	assert.match(copy.json.value, new RegExp(`^conflict_of: ${id}$`, "m"))
	assert.match(copy.json.value, new RegExp(`^id: ${copy_id}$`, "m"), "and names itself")
	// …and the original is untouched: nothing merged, nothing lost
	assert.equal((await read(await req(jar, `/chunk/chunks/${id}`))).json.value, home)

	// 2. Named after the write that lost the race, so two copies of one note
	// are told apart by a human reading the title. The plan writes the shape
	// `Groceries (babab_dabab)`; a minted op id joins its quints with `_`, so
	// assert the op the client actually minted. Under v2 this is `props.title`
	// — line 1's words with the op — and the original is a *block* line.
	assert.ok(acked.op, "the ack names the write that lost the race")
	const listed = await inbox(s)
	const entry = listed.find((v) => v.id === copy_id)
	assert.ok(entry, `the copy is not in the inbox: ${JSON.stringify(listed)}`)
	assert.match(entry.props.title, new RegExp(`^Groceries \\(${acked.op}\\)\\s*$`))
	assert.equal(conflict_of(entry), id)
	assert.ok(entry.modified, "the inbox sorts and stamps by modified")

	// 3. The reason the inbox exists: in place, the copy is a child of its
	// original — `views/well`'s top level (GraphView: [root, [children]])
	// doesn't carry it, so a human scanning their notes never meets it
	const well = await s.ask("views/well")
	const roots = (well[1] ?? []).map((v) => v[0])
	assert.ok(
		roots.some((v) => v.id === id),
		"the original should be a note in its own right"
	)
	assert.equal(
		roots.some((v) => v.id === copy_id),
		false,
		"the copy is beside its original, which is exactly why it needs an inbox"
	)

	// 4. Nonzero until a human resolves it. Re-asking doesn't clear it, and
	// neither does reading the copy.
	assert.equal((await inbox(s)).length, listed.length)
	assert.ok(listed.length > 0)

	// The human empties it: edit the original, delete the copy (Conflicts.svelte)
	s.forget()
	const gone = await read(await delJson(jar, "/chunk/chunks", [copy_id]))
	assert.equal(gone.status, 200, `delete the copy: ${gone.text}`)
	await s.waitFor((m) => m.resource === "chunks", 8000, "'chunks' ping after the delete")

	const emptied = await inbox(s)
	assert.equal(
		emptied.some((v) => v.id === copy_id),
		false,
		`the copy outlived its resolution: ${JSON.stringify(emptied)}`
	)
	assert.equal(emptied.length, listed.length - 1)
	// …and clearing the inbox didn't touch the note it was about
	assert.equal((await read(await req(jar, `/chunk/chunks/${id}`))).json.value, home)
})
