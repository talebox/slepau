// scratch (uncommitted): reset the stack's home view to a blank question, so a
// run starts where the last one did.
//   node web/e2e/pixels/feel_reset.mjs http://chunk.localhost:8123 [view_id]
import { login } from "./feel_seed.mjs"

const BASE = process.argv[2] ?? "http://chunk.localhost:8123"
let id = process.argv[3]
const token = await login(BASE, "alice", "alice-pass-1")
const get = (path, opts) =>
	fetch(BASE + path, { headers: { cookie: `auth=${token}`, ...(opts?.body ? { "content-type": "application/json" } : {}) }, ...opts })

if (!id) {
	// find the home view: the room's boot pulls the db; the view list is a
	// subscription, so ask the views door for the id the route names
	const r = await fetch(BASE + "/app/kurji", { headers: { cookie: `auth=${token}` } })
	const html = await r.text()
	const m = /kurji\/views\/([a-z_]+)/.exec(html)
	id = m?.[1]
}
if (!id) throw new Error("no home view id found — pass one")
const before = await get(`/kurji/views/${id}`).then((r) => r.json())
console.log("home view", id, JSON.stringify({ name: before.name, membership: before.membership, layout: before.layout, order: before.order }))
const patch = {
	membership: { all_of: [], any_of: [], none_of: [], folders: [], folders_out: [] },
	layout: { shape: "flat", name: before.layout?.name },
	order: "newest",
}
const out = await get(`/kurji/views/${id}`, { method: "PATCH", body: JSON.stringify(patch) })
console.log("patched:", out.status, (await out.text()).slice(0, 200))
