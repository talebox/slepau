/**
 * **A record that lands after the room has drawn must reach the room that is
 * already open.** The room's grid is drawn locally off the snapshot
 * (`engine.js`, `docs/room.md` §2): it reads the facts pages and answers every
 * question without a round trip, so a record the snapshot does not hold cannot
 * be a tile no matter how fresh the box is. This walk is the door's own edge:
 * open the room, let the grid draw, land one picture **through the real upload
 * door** (`seed.mjs`'s `upload`, `POST /kurji/kurji` — what a person's drop and
 * Lyra's `gen_image` both take), and ask the open page for the tile, with no
 * reload in between.
 *
 * **The upload goes out while the room's one pull is still on the wire**, on
 * purpose. The grid paints on the first facts page, and the pull's tail — the
 * marks and runs reads, then the whole places walk — follows it
 * (`snapshot.js`'s `load_snapshot`). A record arriving in that window is the
 * ordinary case: a person opens Kurji and asks Lyra straight after, or a room
 * re-mounts while a batch is being made. The window is made a fact of the
 * walk rather than a race: CDP's Fetch domain **holds the places request**
 * open (`hold_places`), so the pull cannot land until the upload's ping has
 * crossed the socket. That is the honest shape of a box slow enough for an
 * arrival to land mid-pull — a whole-corpus places walk is not milliseconds
 * on a box with a library in it — and it makes red and green the same run.
 *
 * The bound is small on purpose: the tile's *place* is a fact the arrival
 * itself settles (a drop is never `still_arriving`), so the probe and the
 * converts that follow — the tile's *face* — must not be what the place waits
 * on. Five seconds is several times the store's own coalescing window
 * (`store.js`'s `SNAP_COALESCE_MS`), so a room that re-asks when the box says
 * "media" passes comfortably and a room that throws the ask away cannot.
 *
 * The pictures are the evidence: `before` is the room with its corpus,
 * `after` is the same room once the tile has landed. **The upload is the box's
 * own call, not a browser's** — `tavla_<id>_<n>.png` in the
 * `Content-Disposition`, `X-Taken`, and `x-real-ip: 127.0.0.1`, exactly what
 * `slepau/tavla/src/tools/kurji.rs::keep` sends when `gen_image` has drawn
 * something (`docs/tavla.md`, the generated picture) — so the walk proves the
 * arrival the owner's eleven were about, not a person's drop that shares the
 * door. The numbers a picture
 * cannot carry — the cell count either side, the new record's own id, the
 * milliseconds between the door's answer and the tile, and the frames and
 * doors of the exchange in between — ride `measurements.json`, written even
 * when the walk fails.
 */
import { sample_png, upload } from "./seed.mjs"

export const ARRIVAL_FLOWS = ["kurji-arrival"]

/** Both checkpoints' subjects: the grid and its member cells. */
export const ARRIVAL_NAMED = [".flow", ".flow .element"]

/** The room's member cells, in the page's own order. */
const CELLS = `[...document.querySelectorAll(".flow .element")]`

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** Wait until the expression holds, polling every 10 ms — the harness's
 * `waitFor` sleeps 100 ms a turn, and this walk's whole point is the window
 * before a pull's tail lands. Bounded, with the harness's own sentence. */
async function soon(page, expression, what, timeout = 20_000) {
	const until = Date.now() + timeout
	let last
	while (Date.now() < until) {
		last = await page.eval(expression)
		if (last) return last
		await sleep(10)
	}
	throw new Error(`waited ${timeout}ms for ${what} (last: ${JSON.stringify(last)})`)
}

/**
 * **Hold the room's places walk at the browser's own network layer.** CDP's
 * Fetch domain pauses the matching request and answers nothing until it is
 * continued, so the room's pull is *provably* still out — not "probably slow
 * enough". `wait()` resolves when that request is the one being held (the
 * facts page has landed and the grid is drawn; the pull's tail is this
 * request), and `release()` lets it go. A request that arrives after the
 * release is continued at once, so the room's own re-ask (the fix) is never
 * held.
 */
async function hold_places(page) {
	let held = null
	let armed = false
	let released = false
	const waiters = []
	page.conn.on("Fetch.requestPaused", (p, sessionId) => {
		if (sessionId !== page.sessionId) return
		const url = p.request?.url ?? ""
		if (released || !armed || !/\/kurji\/facts\/places/.test(url)) {
			page.conn.send("Fetch.continueRequest", { requestId: p.requestId }, sessionId).catch(() => {})
			return
		}
		held = { requestId: p.requestId, sessionId }
		waiters.splice(0).forEach((fn) => fn(held))
	})
	await page.cmd("Fetch.enable", { patterns: [{ urlPattern: "*kurji/facts/places*" }] })
	return {
		/** From now on the held request is the one that counts — the walk arms
		 *  this on the line before the reload that starts the pull it means to
		 *  hold, so a straggler from the page being left cannot be mistaken for
		 *  it. */
		arm: () => {
			armed = true
		},
		/** The places walk is on the wire and paused. */
		wait: (timeout = 8000) =>
			new Promise((resolve, reject) => {
				if (held) return resolve(held)
				const timer = setTimeout(
					() => reject(new Error(`the room's places walk was not on the wire within ${timeout}ms`)),
					timeout
				)
				waiters.push((v) => {
					clearTimeout(timer)
					resolve(v)
				})
			}),
		release: async () => {
			const p = held
			held = null
			released = true
			if (p) await page.conn.send("Fetch.continueRequest", { requestId: p.requestId }, p.sessionId).catch(() => {})
			await page.cmd("Fetch.disable").catch(() => {})
		},
	}
}

/**
 * The walk. `token` is the lane's own session, so the picture lands as the
 * member who owns the open room — the door's ping is scoped to that user's
 * sockets (`slepau/kurji/src/ends.rs::media_post`), which is exactly the
 * household member the assertion is about.
 */
export async function drive_arrival(page, size, shoot, { base, token, evidence }) {
	await page.set_viewport(size)
	await page.goto(`${base}/app/kurji`)
	await page.waitFor(`!!document.querySelector(".flow .element")`, "the room's grid — records, not the empty state")
	await page.settle()
	await shoot("arrival-before", size)
	const before = await page.eval(`${CELLS}.map((el) => el.getAttribute("data-vt"))`)

	// **Hold the pull's tail, so "a pull is out" is this walk's fact and not a
	// race.** The room's one pull is `load_snapshot` (facts, marks, runs) then
	// `load_places`, and it is the places walk that outlasts the grid's first
	// paint. CDP's Fetch domain pauses the browser's own request for it, so the
	// pull cannot land until this walk lets it — the honest shape of a box slow
	// enough for an arrival to land mid-pull (a real one: a whole-corpus places
	// walk is not milliseconds on a box with a library in it).
	const hold = await hold_places(page)
	hold.arm()
	await page.goto(`${base}/app/kurji`)
	const asked_before = page.requests.length
	const heard_before = page.frames.length
	await soon(page, `!!document.querySelector(".flow .element")`, "the re-opened room's grid")
	// The facts page has landed (the grid is drawn) and the pull is still out:
	// the places walk is the request held right now.
	await hold.wait()

	// A name of this run's own, and bytes of this run's own: the box keys a
	// record by its content hash (`media_post`, `id_for_hash`), so re-running
	// the walk against a kept stack must land a new record, not join an old
	// one. `taken` is the maker's own header (`X-Taken`, `slepau/tavla/src/
	// tools/kurji.rs::keep`): the maker knows the moment, and a dated arrival
	// is the top of the room's newest order — where a landing record is asked
	// for by name.
	//
	// **The call is `keep`'s own, header for header** — `tavla_<id>_<n>.png`,
	// `X-Taken`, and `x-real-ip: 127.0.0.1` (the chain is local and tavla
	// speaks for itself). A person's drop can never carry the last one, so a
	// lane that omits it proves an arrival a *browser* makes, not the one a
	// made picture makes; the owner's report was about the latter
	// (`docs/tavla.md`, the generated picture).
	const stamp = Date.now()
	const name = `tavla_${stamp}_1.png`
	const bytes = sample_png(96 + (stamp % 64), 64)
	const landed = await upload(base, token, name, bytes, {
		taken: Math.floor(stamp / 1000),
		ip: "127.0.0.1",
	})
	if (!landed?.id) throw new Error(`the upload door answered no id: ${JSON.stringify(landed).slice(0, 300)}`)

	// **The arrival is the clock's start**: the door's answer is the moment the
	// record exists. The pull on the wire may not land until the next line — the
	// box has already sent its ping for this record, and that ping is what the
	// room must act on once the pull it refused has landed.
	const at = Date.now()
	await sleep(150) // the ping crosses the socket while the pull is still held
	await hold.release()

	const vt = `vt-${String(landed.id).replace(/[^a-zA-Z0-9_-]/g, "_")}`
	const tile = JSON.stringify(`.flow .element[data-vt="${vt}"]`)
	let found = false
	try {
		await soon(
			page,
			`!!document.querySelector(${tile})`,
			`the new tile to appear (${name}, ${landed.id}) within 5000ms of the upload`,
			5000
		)
		found = true
	} catch {
		// The numbers below are the report; the throw after them is the red.
	}
	const elapsed = Date.now() - at
	await shoot("arrival-after", size)

	// **What carried it.** The frames the page heard and the doors it asked
	// between the upload's answer and the tile are the mechanism's own record:
	// a `media` ping, the store's re-request of what that invalidates, and the
	// facts page that holds the new row. A run that passes without them passed
	// on some other timing, and the report says so.
	const asked = page.requests
		.slice(asked_before)
		.filter((r) => r.at >= at)
		.map((r) => ({ at: r.at - at, method: r.method, url: r.url.replace(base, ""), status: r.status }))
	const heard = page.frames
		.slice(heard_before)
		.filter((f) => f.at >= at)
		.map((f) => ({ at: f.at - at, dir: f.dir, json: f.json }))
	const after = await page.eval(`${CELLS}.map((el) => el.getAttribute("data-vt"))`)
	const title = found ? await page.eval(`document.querySelector(${tile})?.getAttribute("title") ?? ""`) : ""

	evidence("arrival", {
		name,
		id: landed.id,
		cells_before: before.length,
		cells_after: after.length,
		ms_to_tile: found ? elapsed : null,
		bound_ms: 5000,
		title,
		heard,
		asked,
		facts_asks_after_upload: asked.filter((r) => /\/kurji\/facts\/mine/.test(r.url)).length,
	})

	if (!found)
		throw new Error(
			`the new tile appeared: ${name} (${landed.id}) was not on the open room's grid ` +
				`5000ms after the upload door answered it. ` +
				`The room drew ${after.length} cells and asked ${asked.length} doors in that window; ` +
				`the box's frames in the same window are in measurements.json's arrival.heard. ` +
				`A room that needs a reload to see a landed record is the bug this walk names.`
		)
	// The tile is the record's own, not a blank cell wearing its id: its title
	// line names the file (`lens.js::fact_title` → `fact_label`).
	if (!title.includes(name))
		throw new Error(`the new cell's title does not name ${name}: ${JSON.stringify(title)}`)

	// Let the picture's own derivers land under the shot's eye; the tile's
	// place was asserted above, its face is not this walk's claim.
	await sleep(1500)
	await shoot("arrival-face", size)
}
