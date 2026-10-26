/**
 * The overlay's rules, held without a DOM — and the one drift worth guarding
 * across files: an island that declares a search source in the manifest
 * must export one from its seam, or the chrome asks a module that answers
 * nothing (docs/ui/plan.md, "Search — one overlay, scoped by island").
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync, readdirSync, existsSync } from "node:fs"
import { join } from "node:path"
import { fileURLToPath } from "node:url"
import {
	x_href,
	HERE,
	ALL,
	has_here,
	default_scope,
	scoped,
	flip,
	ask,
	hit,
	group,
	flatten,
	step,
	latest,
	clean,
	PER_GROUP,
} from "./search.js"

const chunk = { name: "chunk", label: "Notes", search: async () => [{ id: "babab_dabab", title: "Plumbing" }] }
const kurji = {
	name: "kurji",
	label: "Media",
	search: async () => [{ id: "fufuf_gugug", title: "cat.jpg" }, { id: "hihih_jijij", title: "dog.png" }],
}
const broken = { name: "vreji", label: "Logs", search: async () => { throw new Error("502") } }

test("a hit with no landing is the universal link, and says so", () => {
	assert.equal(x_href("babab_dabab"), "/x/babab_dabab")
	const h = hit("chunk", { id: "babab_dabab", title: "Plumbing" })
	assert.deepEqual(h, {
		app: "chunk",
		id: "babab_dabab",
		title: "Plumbing",
		href: "/x/babab_dabab",
		lands: false,
		where: "",
		when: "",
	})
})

/**
 * **The row's href is where it lands, before it is drawn** — the whole of the
 * reload fix: `land` is `@utils/resolve::row_landing`, and a row it settles is
 * a path the shell's delegator owns (`/app/tavla?c=…`), so no click can load a
 * document whichever row the hand reaches and however fast. `lands` is the
 * same fact said out loud, for the rows it cannot settle.
 */
test("a hit is drawn with its own landing, or with the universal link and a mark", () => {
	// The stub is `row_landing`'s shape: (app, id) → an in-shell path or nothing.
	const land = (app, id) =>
		app === "tavla" && id.split("_").length === 2 ? `/app/tavla?c=${id}` : undefined
	const chat = hit("tavla", { id: "babab_dabab", title: "the lake" }, land)
	assert.equal(chat.href, "/app/tavla?c=babab_dabab")
	assert.equal(chat.lands, true, "a row that can land knows it")
	// A message (four quints, on tavla's shape list but with no page) keeps the
	// universal link and is marked as leaving the app.
	const message = hit("tavla", { id: "babab_babab_babab_babab", title: "a message" }, land)
	assert.equal(message.href, "/x/babab_babab_babab_babab")
	assert.equal(message.lands, false)
	// No lander at all (a caller that has no registry) is the universal link.
	assert.equal(hit("chunk", { id: "babab_dabab" }).href, "/x/babab_dabab")
})

test("a hit keeps the source's own where and stamp, and the app it belongs to", () => {
	const h = hit("tavla", {
		id: "babab_dabab",
		title: "the lake photo",
		where: "…the lake photo please…",
		when: "Yesterday",
	})
	assert.equal(h.where, "…the lake photo please…")
	assert.equal(h.when, "Yesterday")
	assert.equal(h.app, "tavla")
	// A source that framed nothing leaves the row with its title alone.
	const bare = hit("tavla", { id: "babab_dabab", title: "the lake photo" })
	assert.equal(bare.where, "")
	assert.equal(bare.when, "")
})

test("a hit with nothing to call it shows its id", () => {
	assert.equal(hit("kurji", { id: "fufuf_gugug" }).title, "fufuf_gugug")
	assert.equal(hit("kurji", { id: "fufuf_gugug", title: "" }).title, "fufuf_gugug")
})

test("the overlay opens scoped to the island when it can be searched", () => {
	assert.equal(default_scope([chunk, kurji], "chunk"), HERE)
	assert.equal(default_scope([chunk, kurji], "kurji"), HERE)
	assert.ok(has_here([chunk, kurji], "chunk"))
})

test("…and to everything where there is nothing to scope to", () => {
	assert.equal(default_scope([chunk, kurji], "talebox"), ALL)
	assert.equal(default_scope([chunk, kurji], "auth"), ALL)
	assert.equal(default_scope([], "chunk"), ALL)
	assert.ok(!has_here([chunk, kurji], "auth"))
})

test("Here asks only the island you stand on; Everything asks them all", () => {
	assert.deepEqual(scoped([chunk, kurji], "kurji", HERE).map((s) => s.name), ["kurji"])
	assert.deepEqual(scoped([chunk, kurji], "kurji", ALL).map((s) => s.name), ["chunk", "kurji"])
	assert.deepEqual(scoped([chunk, kurji], "auth", HERE), [])
})

test("the toggle flips between the two scopes and nothing else", () => {
	assert.equal(flip(HERE), ALL)
	assert.equal(flip(ALL), HERE)
	assert.equal(flip(flip(HERE)), HERE)
})

test("ask waits for every source and decorates their hits", async () => {
	const answers = await ask([chunk, kurji], "a")
	assert.deepEqual(answers.map((a) => a.name), ["chunk", "kurji"])
	assert.equal(answers[0].hits[0].href, "/x/babab_dabab")
	assert.equal(answers[0].hits[0].app, "chunk")
	assert.equal(answers[1].hits.length, 2)
})

test("ask hands the caller's landing rule to every row it decorates", async () => {
	const land = (app, id) => (app === "kurji" ? `/app/kurji/k/${id}` : undefined)
	const [c, k] = await ask([chunk, kurji], "a", land)
	assert.equal(c.hits[0].href, "/x/babab_dabab")
	assert.equal(k.hits[0].href, "/app/kurji/k/fufuf_gugug")
	assert.equal(k.hits[0].lands, true)
})

test("a source that fails is an empty group, never a rejection", async () => {
	const answers = await ask([chunk, broken, kurji], "a")
	assert.equal(answers.length, 3)
	assert.deepEqual(answers[1], { name: "vreji", label: "Logs", hits: [], failed: true })
	assert.equal(answers[0].hits.length, 1)
	assert.equal(answers[2].hits.length, 2)
})

test("a source that throws synchronously is caught the same way", async () => {
	const sync_broken = { name: "x", label: "X", search: () => { throw new Error("boom") } }
	const [a] = await ask([sync_broken], "a")
	assert.equal(a.failed, true)
})

test("a source answering something that is not a list answers nothing", async () => {
	const odd = { name: "x", label: "X", search: async () => ({ error: "nope" }) }
	const [a] = await ask([odd], "a")
	assert.deepEqual(a.hits, [])
	assert.equal(a.failed, undefined)
})

test("groups: the island you stand on first, empty ones dropped", async () => {
	const answers = await ask([chunk, kurji], "a")
	assert.deepEqual(group(answers, "kurji").map((g) => g.name), ["kurji", "chunk"])
	assert.deepEqual(group(answers, "chunk").map((g) => g.name), ["chunk", "kurji"])
	// standing somewhere with no source keeps the asked order
	assert.deepEqual(group(answers, "auth").map((g) => g.name), ["chunk", "kurji"])
	const empty = await ask([chunk, broken], "a")
	assert.deepEqual(group(empty, "vreji").map((g) => g.name), ["chunk"])
})

test("a group shows a screenful and counts the rest", () => {
	const many = Array.from({ length: PER_GROUP + 7 }, (_, i) => hit("chunk", { id: `id_${i}` }))
	const [g] = group([{ name: "chunk", label: "Notes", hits: many }], "chunk")
	assert.equal(g.hits.length, PER_GROUP)
	assert.equal(g.more, 7)
	const [few] = group([{ name: "chunk", label: "Notes", hits: many.slice(0, 3) }], "chunk")
	assert.equal(few.more, 0)
})

test("the cursor walks every shown row in reading order", async () => {
	const rows = flatten(group(await ask([chunk, kurji], "a"), "kurji"))
	assert.deepEqual(rows.map((r) => r.id), ["fufuf_gugug", "hihih_jijij", "babab_dabab"])
})

test("the cursor never leaves the list, and stands on nothing when it is empty", () => {
	assert.equal(step(0, 3, 1), 1)
	assert.equal(step(2, 3, 1), 2)
	assert.equal(step(0, 3, -1), 0)
	assert.equal(step(-1, 3, 1), 0)
	assert.equal(step(5, 3, 0), 2)
	assert.equal(step(0, 0, 1), -1)
	assert.equal(step(-1, 0, -1), -1)
})

test("only the newest ask counts", () => {
	const l = latest()
	const a = l.take()
	const b = l.take()
	assert.ok(!l.current(a))
	assert.ok(l.current(b))
	l.clear()
	assert.ok(!l.current(b))
})

test("whitespace is nothing to search for", () => {
	assert.equal(clean("  cat "), "cat")
	assert.equal(clean("   "), "")
	assert.equal(clean(undefined), "")
})

// ── the manifest and the seams are two files describing one set of sources ──

const here = fileURLToPath(new URL(".", import.meta.url))
const registry = readFileSync(join(here, "../stores/registry.js"), "utf8")
const apps = join(here, "../../apps")

/** name → declared search label, out of the manifest's text. */
const declared = Object.fromEntries(
	[...registry.matchAll(/name:\s*"(\w+)",[\s\S]*?(?=\n\t\},)/g)]
		.map((m) => [m[1], m[0].match(/\n\t\tsearch:\s*"([^"]+)"/)?.[1]])
		.filter(([, label]) => label),
)
/** …and the islands whose seam exports one. */
const seams = readdirSync(apps).filter((app) => {
	const seam = join(apps, app, "island.js")
	return existsSync(seam) && /export\s*\{[^}]*\bsearch\b[^}]*\}/.test(readFileSync(seam, "utf8"))
})

test("the manifest declares the day-one sources (or this test is watching nothing)", () => {
	assert.deepEqual(Object.keys(declared).sort(), ["chunk", "kurji", "tavla"])
})

test("every island that declares a search source exports one from its seam, and no seam is orphaned", () => {
	assert.deepEqual(seams.sort(), Object.keys(declared).sort())
})
