/**
 * **The cue trace's two promises** (`docs/vidni.md` §8): it is off unless it is
 * asked for, and off it prints nothing at all. Everything else about it is a
 * console line a person reads, so there is nothing else to hold.
 *
 * The switch is read once at import (`ON`), so each cell imports its own copy —
 * the query string is the module cache's key, and the page's `location` and
 * `localStorage` are the cell's to stand up and put back.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

/** One line per `console.log` while `fn` runs, and the console put back. */
async function printed(fn) {
	const was = console.log
	const lines = []
	console.log = (...said) => lines.push(said.join(" "))
	try {
		await fn()
	} finally {
		console.log = was
	}
	return lines
}

let copies = 0
/** A fresh instance of the module — `ON` is read at its import, once, so the
 *  page is stood up until the import has really run (a module body is a
 *  microtask away, and putting `location` back first would test nothing). */
const copy = async (page) => {
	const had = globalThis.location
	const had_storage = globalThis.localStorage
	if (page === undefined) delete globalThis.location
	else globalThis.location = page
	try {
		return await import(`./cue_trace.js?cell=${++copies}`)
	} finally {
		globalThis.location = had
		globalThis.localStorage = had_storage
	}
}

test("off, it prints nothing — the switch is the page's, and the default is down", async () => {
	const was = globalThis.location
	delete globalThis.location
	const trace = await copy(undefined)
	globalThis.location = was
	assert.equal(trace.ON, false, "no location is no switch, and no switch is off")

	assert.deepEqual(
		await printed(() => {
			trace.begin("press", "cast play → nunup")
			trace.mark("act sent", "stage/nunup")
			trace.mark("act acked", "stage/nunup")
			trace.done("first frame", "media")
			trace.watch({ addEventListener: () => assert.fail("off attaches no listener") })
		}),
		[],
		"a page that never asked for the trace gets no line and no listener",
	)
})

test("on, one press is one chain, and the round trip is the trace's own arithmetic", async () => {
	const trace = await copy({ search: "?cue_trace=1", href: "http://box/web/rilti" })
	assert.equal(trace.ON, true)

	const lines = await printed(() => {
		trace.begin("press", "cast", "play", "kama_tulip", "→ nunup")
		trace.mark("act sent", "stage/nunup")
		trace.mark("act acked", "stage/nunup", "bed.at=42")
		trace.done("first frame", "media", "/kurji/kurji/kama_tulip")
		// **a finished chain is silent** — `first frame` is the picture, and a
		// `mark` after it belongs to no press
		trace.mark("heard hand", "by=nunup")
	})
	assert.equal(lines.length, 4, "press, act sent, act acked, first frame — and nothing after")
	assert.match(lines[0], /\[cue #1 \+ +[\d.]+ms\] press +t0=/)
	assert.match(lines[1], /act sent +stage\/nunup/)
	assert.match(lines[2], /act acked +stage\/nunup bed\.at=42 rtt=[\d.]+ms/, "the ack carries the box's stamp and the rtt")
	assert.match(lines[3], /first frame +media \/kurji\/kama_tulip|\/kurji\/kurji\/kama_tulip/)
	// **a second press is a second chain**
	const again = await printed(() => trace.begin("heard screen", "by=babab"))
	assert.match(again[0], /\[cue #2 /)
})

test("the page can be talked out of it, and a bad switch is not a page error", async () => {
	const stored = globalThis.localStorage
	const trace = await copy({ search: "?cue_trace=0" })
	globalThis.localStorage = stored
	assert.equal(trace.ON, false, "a query that says no wins")

	globalThis.localStorage = { getItem: () => "1" }
	const kept = await copy({ search: "" })
	globalThis.localStorage = stored
	assert.equal(kept.ON, true, "a television with no query is switched by its storage")

	globalThis.localStorage = {
		getItem: () => {
			throw new Error("storage is not always reachable")
		},
	}
	const thrown = await copy({ search: "" })
	globalThis.localStorage = stored
	assert.equal(thrown.ON, false, "a storage that throws is off, never a page that cannot draw")
})
