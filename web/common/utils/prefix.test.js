/**
 * `globalThis.PREFIX` is set by an inline **classic** script in each app's
 * html, and every router basepath in that app is built from it. Two rules make
 * it correct, and both were broken at once for a long time without anything
 * failing loudly:
 *
 *  1. It cannot be derived from `globalThis.URL_IS_LOCAL`. That's set by
 *     `hosts.js`, which is a *module* — deferred, so it runs *after* the inline
 *     script. The guess always evaluated to `""`, which happened to be right
 *     for the subdomain layouts and silently wrong for every path-prefixed one
 *     (`localhost/chunk/app`, and the Talebox shell, which mirrors it).
 *  2. It must come from the path the page is served under, because the
 *     hostname cannot tell `chunk.local/app` from `localhost/chunk/app`.
 *
 * The symptom of getting this wrong is not an error: the router matches
 * nothing, the app renders its chrome, and the page is blank. So it gets a
 * test that reads the templates.
 *
 * **The login redirect contract:** `?path=` is the *complete* redirect target.
 * The referring app passes its own `location.pathname` (prefix and all), and
 * the login page uses it verbatim. Nothing is prepended, nothing is read from
 * localStorage — the old contract (`PREFIX + path`) broke whenever the stale
 * prefix belonged to a different app than the one that passed `?path=`.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readdirSync, readFileSync } from "node:fs"

const APPS = new URL("../../apps/", import.meta.url)

/** Every `<app>/<page>.html` that assigns PREFIX, with its source */
const templates = readdirSync(APPS, { withFileTypes: true })
	.filter((e) => e.isDirectory())
	.flatMap((dir) => {
		const at = new URL(`${dir.name}/`, APPS)
		return readdirSync(at)
			.filter((f) => f.endsWith(".html"))
			.map((f) => [`${dir.name}/${f}`, readFileSync(new URL(f, at), "utf8")])
	})
	.filter(([, src]) => src.includes("globalThis.PREFIX"))

test("some templates set PREFIX (or this test is watching nothing)", () => {
	assert.ok(templates.length >= 4, `found ${templates.length}`)
})

test("PREFIX is never derived from URL_IS_LOCAL", () => {
	for (const [name, src] of templates) {
		// The assignment's right-hand side, up to the statement's end
		const rhs = src.match(/globalThis\.PREFIX\s*=([^;\n]*)/)?.[1] ?? ""
		assert.doesNotMatch(
			rhs,
			/URL_IS_LOCAL/,
			`${name}: hosts.js is a module, so URL_IS_LOCAL is undefined here`
		)
	}
})

test("an app page reads its prefix off the path", () => {
	for (const [name, src] of templates) {
		const rhs = src.match(/globalThis\.PREFIX\s*=([^;\n]*)/)?.[1] ?? ""
		assert.match(
			rhs,
			/location\.pathname/,
			`${name}: only the path distinguishes the layouts`
		)
	}
})

test("no template reads PREFIX from localStorage", () => {
	for (const [name, src] of templates) {
		assert.ok(
			!src.includes('localStorage.getItem("PREFIX")'),
			`${name}: ?path= is self-contained; localStorage PREFIX is gone`
		)
	}
})

test("no template writes PREFIX to localStorage", () => {
	for (const [name, src] of templates) {
		assert.ok(
			!src.includes('localStorage.setItem("PREFIX"'),
			`${name}: login does not read localStorage PREFIX anymore`
		)
	}
})

test("login/index.html does not set PREFIX at all", () => {
	const login = readdirSync(new URL("login/", APPS))
		.filter((f) => f.endsWith(".html"))
		.map((f) => readFileSync(new URL(`login/${f}`, APPS), "utf8"))
	for (const src of login) {
		assert.ok(
			!src.includes("globalThis.PREFIX"),
			"login's redirect target comes from ?path= verbatim, not PREFIX"
		)
	}
})

test("media/index.html sets PREFIX (its router needs it)", () => {
	const src = readFileSync(new URL("media/index.html", APPS), "utf8")
	assert.ok(
		src.includes("globalThis.PREFIX"),
		"media/Index.svelte builds its Router basepath from PREFIX"
	)
})
