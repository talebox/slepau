/**
 * Two source-level contracts for chunk, because a mounted-component lane is
 * still a plan (`docs/app_testing.md`, lane 3) and there is no DOM in node:
 *
 * 1. **`subscribeTo`'s option keys are the store's.** The API reads
 *    `init_with`, `request_on`, `request_on_reconnect` and `value` — the
 *    last is a read *with an argument*: `@stores/socket::subscribeTo` keeps
 *    it on the subscription and `request_for` sends it back on every ask,
 *    which is how `apps/chunk/comps/MediaPicker.svelte` asks its own page
 *    size. A misspelled key is silent:
 *    `{ init: [] }` left the note editor's `views/notes` store `undefined`,
 *    and the spread in `FieldEditor.svelte`'s `titles` threw inside Svelte's
 *    flush — so tapping a note did nothing (audit C1). Every call site is a
 *    component line, which is why this is a scan and not a store test.
 * 2. **A socket *write* in one of chunk's components reports to the chrome**
 *    (`report`, docs/ui/chrome.md's tick contract). Every HTTP write gets
 *    that inside `fetchE` (`@utils/network`); a socket write has no such
 *    door, so the call site says it by hand.
 *
 * Both pin the call site, not the pixels: they cannot see whether the editor
 * renders — only that it is wired to the API that does.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readdirSync, readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"

const web = fileURLToPath(new URL("../../", import.meta.url)) // web/, trailing slash and all

/** A path the way a person reads it: `apps/chunk/…` */
const rel = (file) => file.slice(web.length).replace(/^\/+/, "")

/** Every `.svelte` under `dir` */
const walk = (dir) => {
	const out = []
	for (const entry of readdirSync(dir, { withFileTypes: true })) {
		const path = `${dir}/${entry.name}`
		if (entry.isDirectory()) out.push(...walk(path))
		else if (entry.name.endsWith(".svelte")) out.push(path)
	}
	return out
}

const PAIRS = { "(": ")", "[": "]", "{": "}" }
const CLOSERS = new Set([")", "]", "}"])

/**
 * The index just past a string or comment starting at `i`, or `i` itself.
 * Enough for these files: no `${…}` nesting that would carry code.
 */
const skip = (text, i) => {
	const c = text[i]
	if (c === '"' || c === "'" || c === "`") {
		for (let j = i + 1; j < text.length; j++) {
			if (text[j] === "\\") j++
			else if (text[j] === c) return j + 1
		}
		return text.length
	}
	if (c === "/" && text[i + 1] === "/") {
		const end = text.indexOf("\n", i)
		return end === -1 ? text.length : end
	}
	if (c === "/" && text[i + 1] === "*") {
		const end = text.indexOf("*/", i)
		return end === -1 ? text.length : end + 2
	}
	return i
}

/** The index of the bracket closing the one at `i`, or -1 */
const matching = (text, i) => {
	let depth = 0
	for (let j = i; j < text.length; j++) {
		const s = skip(text, j)
		if (s !== j) {
			j = s - 1
			continue
		}
		const c = text[j]
		if (PAIRS[c]) depth++
		else if (CLOSERS.has(c) && --depth === 0) return j
	}
	return -1
}

/** `src`, split at the commas that belong to it — not to a nested call */
const split_top = (src) => {
	const out = []
	let depth = 0,
		start = 0
	for (let j = 0; j < src.length; j++) {
		const s = skip(src, j)
		if (s !== j) {
			j = s - 1
			continue
		}
		const c = src[j]
		if (PAIRS[c]) depth++
		else if (CLOSERS.has(c)) depth--
		else if (c === "," && !depth) {
			out.push(src.slice(start, j))
			start = j + 1
		}
	}
	out.push(src.slice(start))
	return out
}

/** Every `name(` call in `text`, with its top-level arguments as raw text */
const calls = (text, name) => {
	const out = []
	const needle = name + "("
	for (let at = text.indexOf(needle); at !== -1; at = text.indexOf(needle, at + 1)) {
		const end = matching(text, at + name.length)
		if (end === -1) continue
		out.push({ at, args: split_top(text.slice(at + needle.length, end)) })
	}
	return out
}

/** `src` without its comments — strings stay, so a `//` inside one isn't a comment */
const decomment = (src) => {
	let out = ""
	for (let j = 0; j < src.length; ) {
		if (src[j] === "/" && (src[j + 1] === "/" || src[j + 1] === "*")) {
			j = skip(src, j)
			out += " " // two words must not fuse across a removed comment
			continue
		}
		const s = skip(src, j)
		if (s === j) {
			out += src[j]
			j++
		} else {
			out += src.slice(j, s)
			j = s
		}
	}
	return out
}

const KEY = /^\s*([A-Za-z_$][\w$]*)\s*:/
const SHORT = /^\s*([A-Za-z_$][\w$]*)\s*$/

/** The keys an object-literal argument names at its own top level, if it is one */
const keys_of = (src) => {
	const t = decomment(src).trim()
	if (!t.startsWith("{") || !t.endsWith("}")) return undefined
	const keys = []
	for (const part of split_top(t.slice(1, -1))) {
		const m = KEY.exec(part) ?? SHORT.exec(part)
		if (m) keys.push(m[1])
	}
	return keys
}

const OPTIONS = new Set(["init_with", "request_on", "request_on_reconnect", "value"])

test("every subscribeTo option key is one the store reads (audit C1)", () => {
	const wrong = []
	const called = new Set()
	const opted = []
	for (const top of ["apps", "common"]) {
		for (const file of walk(web + top)) {
			const text = readFileSync(file, "utf8")
			for (const { args } of calls(text, "subscribeTo")) {
				called.add(rel(file))
				if (args.length < 2) continue
				const keys = keys_of(args[1])
				if (!keys) continue
				opted.push(`${rel(file)} (${keys.join(", ")})`)
				for (const key of keys)
					if (!OPTIONS.has(key))
						wrong.push(`${rel(file)}: subscribeTo({ ${key}: … })`)
			}
		}
	}
	assert.deepEqual(
		wrong,
		[],
		"a key @stores/socket's subscribeTo never reads — its value is silently dropped",
	)
	// The scan must be seeing the call sites it exists for, or a renamed
	// method or an over-eager scanner would let it pass by seeing nothing
	for (const file of [
		"apps/chunk/comps/FieldEditor.svelte",
		"apps/chunk/pages/Notes.svelte",
		"apps/chunk/pages/Edit.svelte",
		"apps/chunk/pages/Well.svelte",
		"apps/chunk/pages/Graph.svelte",
		"apps/samn/Node.svelte",
		"apps/chunk/comps/MediaPicker.svelte",
	])
		assert.ok(called.has(file), `${file} has a subscribeTo call`)
	assert.ok(
		opted.length >= 5,
		`the scan read ${opted.length} option objects — it is for more than that`,
	)
})

test("every socket write in chunk's components reports to the chrome (C3)", () => {
	const writes = []
	for (const file of walk(web + "apps/chunk")) {
		const text = readFileSync(file, "utf8")
		for (const { at, args } of calls(text, "db.send_promise")) {
			const keys = keys_of(args[0])
			if (!keys?.includes("value")) continue // a read names no value
			writes.push({
				file: rel(file),
				reported: text.slice(0, at).trimEnd().endsWith("report("),
			})
		}
	}
	assert.deepEqual(
		writes.filter((w) => !w.reported).map((w) => w.file),
		[],
		"a write over the socket must say report() — docs/ui/chrome.md, the tick contract",
	)
	// …and the scan must still be seeing the ones there are
	for (const file of [
		"apps/chunk/comps/FieldEditor.svelte",
		"apps/chunk/pages/Conflicts.svelte",
	])
		assert.ok(
			writes.some((w) => w.file === file),
			`${file} has a socket write`,
		)
})
