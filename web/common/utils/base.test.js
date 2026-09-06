/**
 * The route-base rule, and the one lint that keeps it from spreading again.
 *
 * Four things decide where an app's routes live (see `base.js`), and they used
 * to be re-derived at ~20 call sites in 12 components, in 4 different dialects.
 * That is what made adopting an app as an island a hunt through its strings —
 * and it failed silently: a wrong base doesn't throw, the router just matches
 * nothing and the page renders blank.
 *
 * So: one formula, one `BASE` per app, and no component allowed to ask the
 * question itself.
 *
 * The tail of this file guards the **login redirect contract**, which is the
 * same subject from the other side: `?path=` is the *complete* redirect target.
 * The referring app passes its own `location.pathname` (base and all) and login
 * uses it verbatim — nothing prepended, nothing read from localStorage. The old
 * contract (`PREFIX + path`) broke whenever the stale prefix belonged to a
 * different app than the one that passed `?path=`.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readdirSync, readFileSync, statSync } from "node:fs"
import { APP, island_prefix, app_base, app_routes, door_base } from "./base.js"

const APPS = new URL("../../apps/", import.meta.url)

/** Every file under web/apps, recursively, as [path, source]. */
function sources(at = APPS, prefix = "") {
	return readdirSync(at, { withFileTypes: true }).flatMap((e) => {
		if (e.isDirectory()) return sources(new URL(`${e.name}/`, at), `${prefix}${e.name}/`)
		return [[`${prefix}${e.name}`, readFileSync(new URL(e.name, at), "utf8")]]
	})
}

const all = sources()
const svelte = all.filter(([p]) => p.endsWith(".svelte"))
const html = all.filter(([p]) => p.endsWith(".html"))

test("island prefixes hang off one segment", () => {
	assert.equal(APP, "/app")
	assert.equal(island_prefix("chunk"), "/app/chunk")
	// The shell's own island *is* the shell root, not a segment deeper.
	assert.equal(island_prefix("talebox"), "/app")
})

test("behind an app's own door, BASE is the served prefix plus /app", (t) => {
	t.after(() => {
		delete globalThis.PREFIX
		delete globalThis.SHELL
	})
	globalThis.SHELL = undefined
	globalThis.PREFIX = ""
	assert.equal(app_base("chunk"), "/app", "subdomain shape")
	globalThis.PREFIX = "/chunk"
	assert.equal(app_base("chunk"), "/chunk/app", "path shape")
})

test("inside the shell, BASE is the island's prefix", (t) => {
	t.after(() => {
		delete globalThis.PREFIX
		delete globalThis.SHELL
	})
	globalThis.SHELL = true
	globalThis.PREFIX = ""
	// The segments swap order between the two doors — /chunk/app vs /app/chunk —
	// because the front door reserves /chunk/* for the service proxy. This is
	// the whole reason a call site must never concatenate its own path.
	assert.equal(app_base("chunk"), "/app/chunk")
})

test("at() builds app-relative links", (t) => {
	t.after(() => delete globalThis.PREFIX)
	globalThis.PREFIX = "/auth"
	const { BASE, at } = app_routes("auth")
	assert.equal(BASE, "/auth/app")
	assert.equal(at(), "/auth/app")
	assert.equal(at("/fed"), "/auth/app/fed")
})

test("a guest door hangs off the served prefix alone", (t) => {
	t.after(() => delete globalThis.PREFIX)
	globalThis.PREFIX = "/chunk"
	assert.equal(door_base(), "/chunk", "path shape")
	globalThis.PREFIX = ""
	assert.equal(door_base(), "/", "subdomain shape: a router wants a real root")
})

test("no component derives a route base itself", () => {
	const instead = {
		"globalThis.PREFIX": "BASE/at from the app's base.js",
		"globalThis.SHELL": "IN_SHELL from @utils/base",
	}
	for (const [path, src] of svelte) {
		for (const [global, use] of Object.entries(instead)) {
			assert.ok(!src.includes(global), `${path}: use ${use}, not ${global}`)
		}
	}
})

test("links are built with at(), not by splicing BASE into a string", () => {
	// One dialect inside an app too: `at("/well/")` says "a route of mine",
	// where `` `${BASE}/well/` `` invites a call site to start doing arithmetic
	// on the base (a missing slash, a `..`, a second `/app`). `BASE` itself is
	// only for a basepath.
	for (const [path, src] of svelte) {
		assert.doesNotMatch(
			src,
			/\$\{BASE\}/,
			`${path}: use at("/…") instead of interpolating BASE`
		)
	}
})

test("every router basepath comes from a base module", () => {
	// One dialect. There used to be four: `${PREFIX}/app`, `${PREFIX || ''}/app`,
	// "app" (broken in the path shape) and BASE. A guest door's router sits
	// before `/app`, and says so with the base module's DOOR — never PREFIX.
	// The literals are the front door's own fixed pages (config/routes.toml
	// `front.pages`): served at one path on one door, so there is no shape
	// to derive.
	const allowed = /basepath=(\{BASE\}|\{DOOR\}|"\/login"|"\/play"|"emojis")/
	for (const [path, src] of svelte) {
		for (const m of src.matchAll(/basepath=(\S+)/g)) {
			assert.match(
				m[0],
				allowed,
				`${path}: basepath should be {BASE} from the app's base.js`
			)
		}
	}
})

test("PREFIX is set by the identical snippet in every template", () => {
	const setters = html.filter(([, src]) => src.includes("globalThis.PREFIX"))
	// The shell, samn's and zarci's doors, and the guest pages that link into
	// the member side. Fewer than before on purpose: the member doors of
	// auth/chunk/media/vreji are the shell now (config/routes.toml `app`).
	assert.ok(setters.length >= 5, `found ${setters.length} templates setting PREFIX`)
	const lines = new Set(
		setters.map(([, src]) =>
			src.match(/globalThis\.PREFIX\s*=[^\n]*/)[0].trim()
		)
	)
	assert.equal(
		lines.size,
		1,
		`the snippet must be app-agnostic and identical:\n${[...lines].join("\n")}`
	)
})

test("login's redirect target is self-contained", () => {
	for (const [path, src] of html) {
		if (path.startsWith("login/")) {
			assert.ok(
				!src.includes("globalThis.PREFIX"),
				`${path}: the redirect target comes from ?path= verbatim, not PREFIX`
			)
		}
	}
	for (const [path, src] of all) {
		assert.ok(
			!/localStorage\.(get|set)Item\(\s*"PREFIX"/.test(src),
			`${path}: a base is derived, never remembered — a stale one is a wrong app`
		)
	}
})

test("every app with a Router has a base module", () => {
	const dirs = readdirSync(APPS, { withFileTypes: true })
		.filter((e) => e.isDirectory())
		.map((e) => e.name)
	for (const dir of dirs) {
		const src = svelte
			.filter(([p]) => p.startsWith(`${dir}/`))
			.map(([, s]) => s)
			.join("\n")
		if (!src.includes("basepath={BASE}")) continue
		assert.ok(
			statSync(new URL(`${dir}/base.js`, APPS)).isFile(),
			`${dir}: uses BASE but has no base.js`
		)
	}
})
