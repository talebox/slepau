/**
 * **Every stream the page dials is a route the table renders** — the JS half of
 * the route audit.
 *
 * `config/routes.toml` is the one routing table: `scripts/nginx.nu` renders
 * every lane from it, and talebox's `build.rs` generates the binary's own front
 * door from it (`slepau/talebox/src/web.rs`). `slepau/talebox/tests/it/route_audit.rs:147`
 * audits the callers that dial those paths — and stops at `.rs`: "Only Rust
 * callers are checked here; the JS ones ride `web/common/utils/*` helpers with
 * their own tests." Nothing in that file watches the islands' stream literals,
 * so the one string that decides whether a socket lands is the one nothing
 * reads.
 *
 * Three facts make a stream literal land, and the table spells all three:
 * `[slepau.<svc>].stream` (the file's own key table: "the service carries a
 * websocket at /stream"), and `[front].slepau` — the list `scripts/nginx.nu`
 * walks to write `location /<svc>/`, and that `build.rs` turns into `FRONT`.
 * Without the first, the service answers no socket; without the second, no lane
 * renders the prefix and the dial 404s on every deployment with a door in
 * front, however green dev is.
 *
 * The parse is by shape, not substring: a `stream = true` counts only under the
 * section it was written in, and the literals below are held by hand — a table
 * that lost a section must not also edit the page's strings out of this list.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const ROUTES = "config/routes.toml"
const toml = readFileSync(new URL(`../../../${ROUTES}`, import.meta.url), "utf8")

/**
 * The four socket literals the page dials, as `<svc>/stream`. Held explicitly,
 * never generated from the table: the page's string is the fact under test.
 *
 * All three services here (`chunk`, `kurji`, `tavla`) are in the table today, so
 * no row carries an exception. A literal that legitimately were not would have
 * to say why on its row, the way a caller in `tests/dialed.toml` says `why`.
 * (samn's `"/stream"` — `web/apps/samn/store.js:13` — is the subdomain shape
 * on its own door, not a `<svc>/stream` dial at a front door, so it is not one
 * of these.)
 */
const DIALED = [
	{ file: "web/apps/chunk/store.js", literal: "/chunk/stream" },
	{ file: "web/apps/kurji/store.js", literal: "/kurji/stream" },
	{ file: "web/apps/tavla/lib/library.js", literal: "/kurji/stream" },
	{ file: "web/apps/kurji/chats.js", literal: "/tavla/stream" },
]

/**
 * The routing table, parsed rather than grepped: blank and `#` comment lines
 * dropped, `[section]` headers owning the keys beneath them, `key = value`
 * lines kept with their raw value (scalars, arrays and inline tables alike —
 * only the two keys below are decoded). A `stream = true` under
 * `[slepau.tavla2]` is therefore a different fact from the one under
 * `[slepau.tavla]`, which is the whole reason for the pass.
 */
function routes(text) {
	const sections = new Map()
	let at = null
	for (const raw of text.split("\n")) {
		const line = uncommented(raw).trim()
		if (!line) continue
		const header = /^\[([^[\]]+)\]$/.exec(line)
		if (header) {
			at = header[1]
			if (!sections.has(at)) sections.set(at, new Map())
			continue
		}
		const cut = line.indexOf("=")
		if (cut < 0) throw new Error(`${ROUTES}: cannot parse \`${raw}\``)
		if (at === null) throw new Error(`${ROUTES}: \`${raw}\` sits outside a [section]`)
		sections.get(at).set(line.slice(0, cut).trim(), line.slice(cut + 1).trim())
	}
	return sections
}

/** A `#` outside quotes starts a comment; `pages`' values are quoted (`"= /"`)
 *  and a comment must not eat a key. */
function uncommented(line) {
	let quote = null
	for (let i = 0; i < line.length; i++) {
		const char = line[i]
		if (quote) {
			if (char === quote) quote = null
		} else if (char === '"' || char === "'") quote = char
		else if (char === "#") return line.slice(0, i)
	}
	return line
}

const table = routes(toml)

/** One section's keys, refusing loudly rather than passing green on a section
 *  that moved or was renamed, and naming the page route that dials it. */
function section(name, why) {
	const keys = table.get(name)
	assert.ok(keys, `${ROUTES}: no [${name}] section — ${why}, and nothing else would notice it gone`)
	return keys
}

/** `"/kurji/stream"` -> `"kurji"`: the name the table and the door know a
 *  service by. */
function service(literal) {
	const found = /^\/([a-z]+)\/stream$/.exec(literal)
	assert.ok(
		found,
		`"${literal}" is not <svc>/stream — the socket shape moved, so this cell can't say which table section it belongs to`,
	)
	return found[1]
}

/** The quoted strings of a TOML array (`[front].slepau = ["auth", …]`), naming
 *  the key when it never made it through the parse. */
function words(value, key, why) {
	assert.ok(value !== undefined, `${ROUTES}: no ${key} — ${why}, and nothing else would notice it gone`)
	const found = [...value.matchAll(/"([^"]*)"/g)].map((match) => match[1])
	assert.ok(found.length > 0, `${ROUTES}: ${key} = ${value} — an array with no quoted service names`)
	return found
}

test("every stream literal still sits in the file that dials it", () => {
	for (const { file, literal } of DIALED) {
		const source = readFileSync(new URL(`../../../${file}`, import.meta.url), "utf8")
		assert.ok(
			source.includes(`"${literal}"`),
			`${file} no longer dials "${literal}" — the page's route moved, and ${ROUTES} (whose route audit ` +
				"slepau/talebox/tests/it/route_audit.rs skips JS callers) now has no caller to answer for: " +
				"update this row and the table together",
		)
	}
})

test("[slepau.<svc>] carries a websocket at /stream for every service a page dials", () => {
	for (const { file, literal } of DIALED) {
		const svc = service(literal)
		const keys = section(`slepau.${svc}`, `${file} dials "${literal}" at it`)
		assert.equal(
			keys.get("stream"),
			"true",
			`${ROUTES}: [slepau.${svc}] says \`stream = ${keys.get("stream") ?? "<nothing>"}\`, but ${file} dials ` +
				`"${literal}" — \`stream\` is the table's own "the service carries a websocket at /stream", ` +
				"and without it the island's socket has no one to answer it",
		)
	}
})

test("[front].slepau routes every service whose socket a page dials", () => {
	const front = section("front", "the door the page's path routes ride in front of")
	const listed = words(front.get("slepau"), "[front].slepau", "the door has no route list for the page's paths")
	for (const { file, literal } of DIALED) {
		const svc = service(literal)
		assert.ok(
			listed.includes(svc),
			`${ROUTES}: [front].slepau doesn't list "${svc}", but ${file} dials "${literal}" — no nginx lane renders ` +
				`\`location /${svc}/\` and the node's own front door doesn't carry the prefix ` +
				`(slepau/talebox/src/web.rs's FRONT), so the dial 404s wherever a door stands in front`,
		)
	}
})
