/**
 * `parse_bytes` — what a keeper may type into `Size.svelte`'s box — and
 * `forget_device`, the per-person keys a sign-out takes with it.
 *
 * `utils.js` reaches for the browser at the top of the file (`./network`, and
 * the regexes it re-exports); the parsers at the bottom of it don't. So the
 * imports come off and the rest evaluates in Node, the same trick the other
 * pure-half tests use to get at a module without its shell.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const src = readFileSync(new URL("./utils.js", import.meta.url), "utf8")
	// **the units table's home is `seconds.js`** (`@utils/seconds`, dependency-free) —
	// keep that one import, as a file URL the data-URL module can resolve, so
	// `parse_seconds` reads the one table instead of a copy this test would have to
	// keep in step.
	.replace(/^import .*$/gm, (line) =>
		line.includes('"./seconds.js"')
			? line.replace('"./seconds.js"', JSON.stringify(new URL("./seconds.js", import.meta.url).href))
			: "",
	)
	.replace(/^export \* from .*$/gm, "")
	.replace(/^export \{[^}]*\} from .*$/gm, "")

const { parse_bytes, parse_seconds, bytes_to_pretty, forget_device } = await import(
	"data:text/javascript;base64," + Buffer.from(src).toString("base64")
)

const GB = 2 ** 30

test("a size is typed the way it is read", () => {
	assert.equal(parse_bytes("12gb"), 12 * GB)
	assert.equal(parse_bytes("12 GB"), 12 * GB)
	assert.equal(parse_bytes("  12Gb  "), 12 * GB)
	assert.equal(parse_bytes("12G"), 12 * GB)
	assert.equal(parse_bytes("12GiB"), 12 * GB)
	assert.equal(parse_bytes("1.5gb"), 1.5 * GB)
	assert.equal(parse_bytes("500mb"), 500 * 2 ** 20)
	assert.equal(parse_bytes("64k"), 64 * 1024)
	assert.equal(parse_bytes("2tb"), 2 * 2 ** 40)
	assert.equal(parse_bytes("900b"), 900)
})

test("a bare number is already bytes", () => {
	assert.equal(parse_bytes("0"), 0)
	assert.equal(parse_bytes("4096"), 4096)
	// Rounds, like parse_seconds — the box stores a whole count of bytes.
	assert.equal(parse_bytes("4096.6"), 4097)
})

test("what is already a number comes straight back", () => {
	assert.equal(parse_bytes(0), 0)
	assert.equal(parse_bytes(12 * GB), 12 * GB)
	assert.equal(parse_bytes(undefined), undefined)
})

test("nonsense hands back the default, and says so by keeping it", () => {
	assert.equal(parse_bytes("", 7), 7)
	assert.equal(parse_bytes("   ", 7), 7)
	assert.equal(parse_bytes("lots", 7), 7)
	assert.equal(parse_bytes("12 parsecs", 7), 7)
	assert.equal(parse_bytes("gb", 7), 7)
	// No default given: nonsense comes back as itself, like parse_seconds.
	assert.equal(parse_bytes("lots"), "lots")
})

test("what Size shows, Size takes back", () => {
	for (const bytes of [1 * GB, 5 * GB, 20 * GB, 100 * GB, 512 * 2 ** 20])
		assert.equal(parse_bytes(bytes_to_pretty(bytes)), bytes)
})

test("seconds are unmoved by any of this", () => {
	assert.equal(parse_seconds("30d"), 60 * 60 * 24 * 30)
	assert.equal(parse_seconds("3600"), 3600)
	assert.equal(parse_seconds("nope", 5), 5)
})

// ── the per-person keys a sign-out forgets ────────────────────────────
test("signing out forgets what one person's session cached, and nothing else", () => {
	const store = new Map()
	globalThis.localStorage = {
		getItem: (k) => (store.has(k) ? store.get(k) : null),
		setItem: (k, v) => void store.set(k, String(v)),
		removeItem: (k) => void store.delete(k),
		clear: () => store.clear(),
	}
	localStorage.setItem("tavla:cache", '{"user":"rubend","conversations":[{"id":"babab"}]}')
	// A device preference, not a person's: `samn`'s period stays.
	localStorage.setItem("period", "3600")
	forget_device()
	assert.equal(localStorage.getItem("tavla:cache"), null)
	assert.equal(localStorage.getItem("period"), "3600")
})

test("a browser with no storage is a device with no cache, not a throw", () => {
	globalThis.localStorage = {
		removeItem: () => {
			throw new Error("no storage here")
		},
	}
	assert.doesNotThrow(() => forget_device())
})
