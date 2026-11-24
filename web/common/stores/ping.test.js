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
 * itself, and that **no store in the tree spells it its own way and gets it
 * wrong**. `is_ping` is the one home (`@stores/socket`); a store may use it or
 * write the absence check out, but it may never test a value's *truthiness*.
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
	for (const file of walk(`${web}apps`)) {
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

test("no store decides a ping by a value's truthiness", () => {
	const stores = overrides()
	assert.ok(stores.length >= 5, `the scan found the stores (${stores.length})`)
	const names = stores.map((s) => s.file)
	for (const must of ["apps/chunk/store.js", "apps/samn/store.js", "apps/kurji/store.js"])
		assert.ok(names.includes(must), `${must} still overrides on_message`)

	for (const { file, body } of stores) {
		// the mistake: `if (m.resource && !m.value)` — a `null` answer read as news
		assert.doesNotMatch(
			body,
			/!\s*m\.value\b/,
			`${file}: a ping is the absence of a value, never a falsy one — use is_ping(m)`,
		)
		// …and it must still decide *something*: silence here would pass the line above
		assert.match(
			body,
			/is_ping\(m\)|typeof\s+m\.value\s*===\s*["']undefined["']/,
			`${file}: a store that listens for pings tests for the missing value`,
		)
	}
})

test("a screen's row is news about the roster the hand draws", () => {
	const chunk = overrides().find((s) => s.file === "apps/chunk/store.js")
	// **The picker's answer is built from these rows** (`docs/vidni.md` §7.1): a
	// hand drawing a screen it is not attached to holds the roster, and the box
	// re-lists that only for a *choice* — so without this line a screen's seek
	// was a ping about a row nobody on that page reads, and the card kept the
	// second it last heard and counted on from it (the owner, 2026-11-28).
	assert.match(
		chunk.body,
		/startsWith\("stage\/"\)[\s\S]*maybe_request_update\(CHUNK\.stages\)/,
		"a `stage/{device}` ping re-asks the roster too",
	)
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
