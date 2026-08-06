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
		if (name.startsWith("login/")) continue // no prefix of its own; see below
		const rhs = src.match(/globalThis\.PREFIX\s*=([^;\n]*)/)?.[1] ?? ""
		assert.match(
			rhs,
			/location\.pathname/,
			`${name}: only the path distinguishes the layouts`
		)
	}
})

test("/login is told, because its own path carries no prefix", () => {
	const [, src] = templates.find(([name]) => name.startsWith("login/")) ?? []
	assert.ok(src, "login has a template")
	const rhs = src.match(/globalThis\.PREFIX\s*=([^;\n]*)/)?.[1] ?? ""
	assert.match(rhs, /localStorage\.getItem\("PREFIX"\)/)
})

test("whoever knows its prefix leaves it for /login", () => {
	const writers = templates.filter(([, src]) =>
		src.includes('localStorage.setItem("PREFIX"')
	)
	assert.ok(
		writers.some(([name]) => name.startsWith("chunk/")),
		"chunk's app must store it: the shell's login redirect depends on it"
	)
})
