#!/usr/bin/env node
/**
 * **The undo witness** — the typing hacks' own claim, proved in a browser.
 *
 * The owner's report: Ctrl+Z is cleared whenever one of the editor's typing
 * hacks rewrites the textarea. The cause is structural — the browser's undo
 * stack belongs to the text field's editing history, and the old road wrote a
 * whole new value with `el.value = next`. This lane drives real chromium over
 * the pixels lane's own CDP client (`cdp.mjs`) and asserts the claim the fix
 * is *about*, which is not "the hack is one undo step" but **the person's own
 * typing is still there to undo**: type words, run a hack (Enter in a list),
 * press Ctrl+Z with `Input.dispatchKeyEvent`, and read the value back.
 *
 * It loads the **real** rules — `apps/chunk/pages/keys.js` (and the
 * `editor.js` it borrows `indent_selection` from) and the real helper,
 * `apps/chunk/pages/type_edit.js` — over a tiny in-process server, wired to a
 * bare `<textarea>` exactly as `Edit.svelte`'s raw door wires it: the rule
 * reads the control, the helper lands the answer. So the page under test is
 * the helper and the rule, not a copy of them.
 *
 * Two textareas: `#new` applies the rule's answer through the pipeline
 * (`type_edit`), `#old` through the pre-fix road (`el.value = next`). The
 * `#old` run is the red proof — a scripted replacement leaves Ctrl+Z nothing
 * to do — and the `#new` run is the green one, whose middle assertion (the
 * second Ctrl+Z empties the field) is what "the history survived" means: not
 * merely the hack undone, but the typing under it still undoable.
 *
 * It also answers the engine questions by running them: whether
 * `insertText` carries an embedded newline in a `textarea`, whether an empty
 * insertion deletes a selection, and whether consecutive inserts coalesce into
 * one undo step.
 *
 * Run it by hand from the repo root:
 *
 *   node web/e2e/pixels/undo.mjs
 *   node web/e2e/pixels/undo.mjs --chrome /usr/bin/chromium
 *
 * It raises **no stack**: the page is this script's own (an `<http>` server
 * on a loopback port) and chromium is the whole machine it needs. That is
 * deliberate — the app's own editor needs the Rust stack and a login, which
 * is a cost this one claim does not ask for; `--flow`-ing it into `shoot.mjs`
 * is the later step (named in the report), not this file's.
 */
import { createServer } from "node:http"
import { readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { launch, open_page } from "./cdp.mjs"

const ROOT = fileURLToPath(new URL("../../../", import.meta.url)) // repo/
const chunk = (f) => readFileSync(join(ROOT, "web/apps/chunk/pages", f), "utf8")

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** The page under test: the raw door's own wiring, one textarea per road. */
const PAGE = `<!doctype html>
<html>
<head><meta charset="utf-8"><title>undo</title></head>
<body>
	<textarea id="new" rows="6" cols="40"></textarea>
	<textarea id="old" rows="6" cols="40"></textarea>
	<script type="module">
		import { keypress, tab } from "/keys.js"
		import { type_edit } from "/type_edit.js"
		// Edit.svelte's raw door in miniature: read the control, ask the rule,
		// land the answer. Only the lander differs between the two boxes.
		const wire = (ta, land) => {
			ta.addEventListener("keypress", (e) => {
				const call = keypress(ta.value, [ta.selectionStart, ta.selectionEnd], e.key)
				if (!call) return
				e.preventDefault()
				land(ta, call[0], call[1])
			})
			ta.addEventListener("keydown", (e) => {
				if (e.key !== "Tab") return
				const call = tab(ta.value, [ta.selectionStart, ta.selectionEnd], { outdent: e.shiftKey })
				e.preventDefault()
				land(ta, call[0], call[1])
			})
		}
		wire(document.querySelector("#new"), type_edit)
		// **The pre-fix road**, kept for the red proof: a scripted replacement.
		wire(document.querySelector("#old"), (el, next, caret) => {
			el.value = next
			el.setSelectionRange(caret[0], caret[1])
		})
	</script>
</body>
</html>`

/** A source file served as a module, the two pieces the page imports. */
const serve = {
	"/keys.js": () => chunk("keys.js"),
	"/editor.js": () => chunk("editor.js"),
	"/type_edit.js": () => chunk("type_edit.js"),
}

const listen = () =>
	new Promise((resolve) => {
		const server = createServer((req, res) => {
			const path = req.url.split("?")[0]
			if (path === "/") {
				res.writeHead(200, { "content-type": "text/html; charset=utf-8" })
				return res.end(PAGE)
			}
			const file = serve[path]
			if (!file) {
				res.writeHead(404)
				return res.end("no")
			}
			res.writeHead(200, { "content-type": "text/javascript; charset=utf-8" })
			res.end(file())
		})
		server.listen(0, "127.0.0.1", () => resolve(server))
	})

const port = (server) => server.address().port

/** A real key, modifiers and all (`Input.dispatchKeyEvent`). Ctrl is `2`. */
const press = async (page, { key, code, vk, text, ctrl = false }) => {
	const common = {
		key,
		code,
		modifiers: ctrl ? 2 : 0,
		windowsVirtualKeyCode: vk,
		nativeVirtualKeyCode: vk,
		...(text ? { text } : {}),
	}
	await page.cmd("Input.dispatchKeyEvent", { type: "rawKeyDown", ...common })
	if (text) await page.cmd("Input.dispatchKeyEvent", { type: "char", ...common })
	await page.cmd("Input.dispatchKeyEvent", { type: "keyUp", ...common })
}

const ENTER = { key: "Enter", code: "Enter", vk: 13, text: "\r" }
const CTRL_Z = { key: "z", code: "KeyZ", vk: 90, ctrl: true }

/** Focus a control and put the caret at its end, as a person typing there. */
const focus_end = (page, id) =>
	page.eval(`(() => {
		const ta = document.querySelector(${JSON.stringify(id)})
		ta.value = ""
		ta.focus()
		ta.setSelectionRange(0, 0)
	})()`)

const value = (page, id) =>
	page.eval(`document.querySelector(${JSON.stringify(id)}).value`)

const checks = []
const check = (name, ok, detail) => {
	checks.push({ name, ok: !!ok, detail })
	console.log(`${ok ? "ok  " : "FAIL"} ${name}${detail ? ` — ${detail}` : ""}`)
}

async function main() {
	const server = await listen()
	const profile = join(tmpdir(), `pixels-undo-${process.pid}`)
	const browser = await launch({ profile })
	const page = await open_page(browser)
	// The page's own exceptions, so a wiring mistake fails loudly.
	await page.goto(`http://127.0.0.1:${port(server)}/`)
	const errors = () => page.eval("window.__errors || []")

	// ── the engine questions, asked of the engine ──────────────────────────
	const nl = await page.eval(`(() => {
		const ta = document.querySelector("#new")
		ta.value = ""; ta.focus(); ta.setSelectionRange(0, 0)
		const ok = document.execCommand("insertText", false, "a\\nb")
		return { ok, value: ta.value }
	})()`)
	check(
		"insertText carries an embedded newline in a textarea",
		nl.ok && nl.value === "a\nb",
		JSON.stringify(nl)
	)

	const empt = await page.eval(`(() => {
		const ta = document.querySelector("#new")
		ta.value = "abc"; ta.focus(); ta.setSelectionRange(1, 2)
		const ok = document.execCommand("insertText", false, "")
		return { ok, value: ta.value }
	})()`)
	check(
		"an empty insertText deletes the selection",
		empt.ok && empt.value === "ac",
		JSON.stringify(empt)
	)

	// **Do consecutive inserts coalesce into one undo step?** One control,
	// two programmatic inserts, one Ctrl+Z: what stands is the answer.
	await page.eval(`(() => {
		const ta = document.querySelector("#new")
		ta.value = ""; ta.focus(); ta.setSelectionRange(0, 0)
		document.execCommand("insertText", false, "ab")
		document.execCommand("insertText", false, "cd")
	})()`)
	await press(page, CTRL_Z)
	const coalesced = await value(page, "#new")
	console.log(
		`note two consecutive insertText, one Ctrl+Z -> ${JSON.stringify(coalesced)} ` +
			`(${coalesced === "" ? "coalesced into one step" : "two steps"})`
	)

	// ── the claim: the person's own typing survives the hack ───────────────
	// A list item, so the Enter rule is the one that runs: the continuation
	// is a hack, and what Ctrl+Z must not take with it is "- hello world".
	const WORDS = "- hello world"
	const green = async () => {
		await focus_end(page, "#new")
		await page.cmd("Input.insertText", { text: WORDS })
		await press(page, ENTER)
		return value(page, "#new")
	}
	const after_hack = await green()
	check(
		"the list hack continued the line",
		after_hack === `${WORDS}\n- `,
		JSON.stringify(after_hack)
	)
	await press(page, CTRL_Z)
	const undone = await value(page, "#new")
	check(
		"Ctrl+Z takes the continuation away and leaves the words",
		undone === WORDS,
		`${JSON.stringify(undone)} (coalesced with the typing if this is "")`
	)
	await press(page, CTRL_Z)
	const emptied = await value(page, "#new")
	check(
		"a second Ctrl+Z still undoes the person's own typing",
		emptied === "",
		JSON.stringify(emptied)
	)

	// ── the red proof: the pre-fix road leaves undo nothing ────────────────
	await focus_end(page, "#old")
	await page.cmd("Input.insertText", { text: WORDS })
	await press(page, ENTER)
	const old_hack = await value(page, "#old")
	await press(page, CTRL_Z)
	const old_undone = await value(page, "#old")
	check(
		"the old assignment road clears the history (Ctrl+Z does nothing)",
		old_hack === `${WORDS}\n- ` && old_undone === old_hack,
		`after Ctrl+Z: ${JSON.stringify(old_undone)}`
	)

	// ── Tab's block, through the same pipeline ─────────────────────────────
	await focus_end(page, "#new")
	await page.cmd("Input.insertText", { text: "one\ntwo" })
	await page.eval(`(() => {
		const ta = document.querySelector("#new")
		ta.setSelectionRange(0, ta.value.length)
	})()`)
	await press(page, { key: "Tab", code: "Tab", vk: 9 })
	const tabbed = await value(page, "#new")
	check("Tab indented the block", tabbed === "\tone\n\ttwo", JSON.stringify(tabbed))
	await press(page, CTRL_Z)
	const untabbed = await value(page, "#new")
	check(
		"Ctrl+Z steps the whole block back out in one",
		untabbed === "one\ntwo",
		JSON.stringify(untabbed)
	)

	const errs = await errors()
	check("the page threw nothing", errs.length === 0, JSON.stringify(errs))

	await browser.close()
	server.close()
	const failed = checks.filter((c) => !c.ok)
	console.log(`\n${checks.length - failed.length}/${checks.length} checks passed`)
	process.exit(failed.length ? 1 : 0)
}

main().catch((e) => {
	console.error(e)
	process.exit(2)
})
