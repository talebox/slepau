/**
 * **A `null` answer is an answer, never a ping** — the rule, and every store
 * that decides by it.
 *
 * The box speaks two frames that look one character apart
 * (`common/src/socket.rs`):
 *
 * - a **ping** `{resource}` — no `value` key at all, "something moved, go and
 *   re-read it";
 * - an **answer** `{resource, value}` — and for a resource with nothing there
 *   the value is `null` (`Chunk::Cue`: *"the row, or `null` for a screen
 *   nobody has spoken to"*).
 *
 * A store that reads the second as the first makes the answer its next
 * question, and the box answers as fast as the wire allows. That is what the
 * owner's box did on every page of the shell, twice reported (2026-11-25:
 * *"nope, chunk websocket is still going crazy"*): the shell asks for this
 * device's own `cue/{device}` row on every page (`@stores/screens::watch`), the
 * box answered `null`, `apps/chunk/store.js` read it with `!m.value` as a ping,
 * and re-asked — 5 087 asks and 5 087 answers in two idle minutes on the shell's
 * home, 4 362 in two on a note's editor (measured on the lane, no page touched).
 *
 * Two facts, and the second is the one the class of bug needs: the predicate
 * itself, and that **no store in the tree spells it its own way**. `is_ping`
 * is the one home (`@stores/socket`): a store that reacts to a ping imports it,
 * and the scan below fails a hand-spelled absence check — the truthiness one
 * (`!m.value`), and its cousins that read a value-less *reply* or a `null` as
 * news.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readdirSync, readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { is_ping } from "./socket.ts"

test("a ping is the absence of a value; `null` is the box's answer", () => {
	assert.equal(is_ping({ resource: "cue/babab_dabab" }), true, "a bare `{resource}` is a ping")
	assert.equal(
		is_ping({ resource: "cue/babab_dabab", value: "null" }),
		false,
		"the wire's `\"null\"` is a value — the box holding nothing, not a change",
	)
	assert.equal(
		is_ping({ resource: "cue/babab_dabab", value: null }),
		false,
		"…and parsed, it is still an answer",
	)
	assert.equal(
		is_ping({ resource: "cue/babab_dabab", value: "" }),
		false,
		"an empty value is a value too",
	)
	assert.equal(
		is_ping({ resource: "cue/babab_dabab", id: 3, type: "Ok" }),
		false,
		"a reply carries no ping, even one with no value of its own",
	)
	// The shape a write's ack travels in (`app/src-tauri/src/commands.rs:148`:
	// Ok, the resource echoed, no value at all) — the loosest copy read this as
	// a ping and fired the re-read behind every write
	assert.equal(
		is_ping({ id: 8, type: "Ok", resource: "chunks/babab_dabab/value" }),
		false,
		"a value-less reply is still a reply",
	)
	assert.equal(is_ping({}), false, "and a frame naming no resource pings nobody")
})
const web = fileURLToPath(new URL("../../", import.meta.url)) // web/

const walk = (dir) => {
	const out = []
	for (const entry of readdirSync(dir, { withFileTypes: true })) {
		const path = `${dir}/${entry.name}`
		if (entry.isDirectory()) out.push(...walk(path))
		else if (/\.(js|ts)$/.test(entry.name) && !/\.test\.js$/.test(entry.name)) out.push(path)
	}
	return out
}

/** Every class that overrides the socket's `on_message`, with its body. */
const overrides = () => {
	const found = []
	// **Both roots**: a store that overrides the socket lives in `apps/`, and one
	// that several apps share lives in `common/stores/` (`one_read.js` is app-shaped
	// by nature — it decides with `is_ping` like any app store, even though two apps
	// now use the same one). Scanning only `apps/` made a collapse of two overrides
	// into one look like a missing store (2026-12-06).
	for (const file of [...walk(`${web}apps`), ...walk(`${web}common/stores`)]) {
		// The base that *defines* the predicate is not a store re-spelling it, and
		// its `on_message` is the one body this scan's brace rule cannot read.
		if (file.endsWith("common/stores/socket.ts")) continue
		const source = readFileSync(file, "utf8")
		const at = source.indexOf("on_message(text)")
		if (at < 0) continue
		const open = source.indexOf("{", at)
		const end = source.indexOf("\n\t}\n", open)
		assert.ok(open > 0 && end > open, `${file}: on_message has a body this can read`)
		found.push({
			file: file.slice(web.length),
			// **The code, not the prose about it**: these stores explain the rule
			// they follow, and a comment that names the mistake is not the mistake.
			body: source
				.slice(open, end)
				.split("\n")
				.filter((line) => !/^\s*(\/\/|\*|\/\*)/.test(line))
				.join("\n"),
			source,
		})
	}
	return found
}

/** Hand-spelled ways of saying "no value": each is `is_ping` re-invented, and
 *  the looser ones read a `null` answer or a value-less reply as news. */
const SPELLINGS = [
	[/!\s*m\.value\b/, "a truthiness test"],
	[/\.value\s*===?\s*(?:undefined|null)\b/, "an equality test"],
	[/typeof\s+\w+\.value\s*[!=]==?\s*["']undefined["']/, "a typeof test"],
	[/["']value["']\s+in\s+m/, "an `in` test"],
]

test("no store spells a ping its own way; every one decides with is_ping", () => {
	const stores = overrides()
	assert.ok(stores.length >= 5, `the scan found the stores (${stores.length})`)
	const names = stores.map((s) => s.file)
	for (const must of [
		"apps/chunk/store.js",
		"apps/samn/store.js",
		"apps/kurji/store.js",
		"common/stores/one_read.js",
	])
		assert.ok(names.includes(must), `${must} still overrides on_message`)

	for (const { file, body } of stores) {
		for (const [bad, what] of SPELLINGS)
			assert.doesNotMatch(
				body,
				bad,
				`${file}: ${what} is is_ping spelled a second time — import it instead`,
			)
		// …and the decision itself is the one predicate: a hand-spelled copy
		// that happens to reject today's frames can still drift from this one
		assert.match(
			body,
			/is_ping\(m\)/,
			`${file}: a store that listens for pings decides with is_ping(m)`,
		)
	}
})

test("chunk's store reads the answer as an answer, in the place the loop was", () => {
	const chunk = overrides().find((s) => s.file === "apps/chunk/store.js")
	assert.match(chunk.body, /if \(is_ping\(m\)\) \{/, "chunk decides with the one predicate")
	assert.match(
		chunk.source,
		/import \{[^}]*is_ping[^}]*\} from "@stores\/socket"/,
		"…imported from its one home, not spelled a second time",
	)
})
