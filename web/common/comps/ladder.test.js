/**
 * **The ladder, and the one surface that is not on it.**
 *
 * This house had no layering contract: 87 `z-index` declarations in
 * `apps/` + `common/`, every one of them a local guess about every other
 * file. The pair that finally showed was a message's menu (40) painted over
 * tavla's media picker (no level at all, and mounted inside a stacking
 * context of the composer's), the owner's *the … from messages is showing
 * in media picker* — and the fix could not be "a bigger number", because a
 * number is only comparable among siblings of one stacking context.
 *
 * So there are two rules and these pins hold them:
 *
 * 1. **One ladder, published once** (`water.css`, because it is the one
 *    stylesheet every door links) and read everywhere by name. A file that
 *    declares its own level is a second ladder growing.
 * 2. **A modal is not a level**: it is the browser's top layer
 *    (`showModal()`), which is above every stacking context, so no menu,
 *    tooltip or `z-index: 9999` can land on it. `--z-modal` is only the
 *    fallback for a browser without `showModal()`.
 *
 * `docs/ui/chrome.md` §The ladder is the prose these read; a level that
 * moves must move there too, so the sections' numbers are pinned as well.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync, readdirSync, statSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { join } from "node:path"

const web = fileURLToPath(new URL("../../", import.meta.url))
const repo = join(web, "..")

const read = (rel) => readFileSync(join(web, rel), "utf8")

/** Every text file the island's styles could live in, `dist` excluded. */
function sources(dir, out = []) {
	for (const name of readdirSync(dir)) {
		if (name === "node_modules" || name.startsWith("dist") || name === ".parcel-cache") continue
		const path = join(dir, name)
		if (statSync(path).isDirectory()) sources(path, out)
		else if (/\.(svelte|scss|css|js)$/.test(name)) out.push(path)
	}
	return out
}

const island_files = [
	...sources(join(web, "apps")),
	...sources(join(web, "common")),
].filter((p) => !p.includes(join("common", "optics", "gen")))

const LADDER = [
	"--z-lift",
	"--z-furniture",
	"--z-toast",
	"--z-veil",
	"--z-menu",
	"--z-room",
	"--z-sheet",
	"--z-drawer",
	"--z-modal",
]

const ladder_css = read("common/optics/styles/water.css")

function levels() {
	const found = {}
	for (const m of ladder_css.matchAll(/(--z-[a-z]+):\s*(\d+)\s*;/g)) found[m[1]] = Number(m[2])
	return found
}

test("the ladder is published once, whole, and in the sheet every door links", () => {
	const found = levels()
	for (const token of LADDER) {
		assert.equal(typeof found[token], "number", `${token} is on the ladder`)
	}
	assert.deepEqual(Object.keys(found).sort(), [...LADDER].sort(), "…and nothing else is")

	// `water.css` and not the utility layer: a standalone island page
	// (`kurji/home.html`, `tavla/index.html`, `emojis/index.html`) links the
	// base sheet alone, so a token declared in `index.css` would be missing
	// exactly where a component's `<style>` still asks for it.
	for (const file of island_files) {
		if (file.endsWith(join("optics", "styles", "water.css"))) continue
		const src = readFileSync(file, "utf8")
		const declared = [...src.matchAll(/(--z-[a-z]+)\s*:/g)].map((m) => m[1])
		assert.deepEqual(declared, [], `${file.slice(web.length)} must not declare a ladder level`)
	}
})

test("the order is the contract: furniture < veil < menu < room < sheet < drawer < modal", () => {
	const z = levels()
	const order = [
		"--z-lift",
		"--z-furniture",
		"--z-toast",
		"--z-veil",
		"--z-menu",
		"--z-room",
		"--z-sheet",
		"--z-drawer",
		"--z-modal",
	]
	for (let i = 1; i < order.length; i++) {
		assert.ok(
			z[order[i - 1]] < z[order[i]],
			`${order[i - 1]} (${z[order[i - 1]]}) must lose to ${order[i]} (${z[order[i]]})`,
		)
	}
	// The pair the owner reported, said the short way: a menu is under the
	// sheet level, and the sheet level is under the modal's fallback.
	assert.ok(z["--z-menu"] < z["--z-sheet"], "a menu is below a sheet")
	assert.ok(z["--z-sheet"] < z["--z-modal"], "a sheet is below the modal")
})

test("a modal is the browser's top layer, and `--z-modal` is only its fallback", () => {
	const modal = read("common/comps/Modal.svelte")
	assert.match(modal, /showModal\(\)/, "the dialog enters the top layer")
	assert.match(
		modal,
		/open/,
		"…with `open` in the markup, so a picker's own onMount can measure and focus first",
	)
	assert.match(modal, /::backdrop/, "the dim is the browser's backdrop, in the top layer too")
	assert.match(modal, /var\(--z-modal\)|--z-modal/, "the no-showModal fallback is named")
	// Nothing in the dialog's own rules is a number: the level is the top
	// layer's, and a number here would be a second way to say it.
	const styles = modal.slice(modal.indexOf("<style>"))
	for (const m of styles.matchAll(/z-index:\s*([^;]+);/g)) {
		assert.match(m[1], /var\(--z-/, `a bare level in Modal.svelte: ${m[0]}`)
	}
})

test("every overlay asks the ladder by name", () => {
	/** file → the level it must carry (the selector's own declaration). */
	const pins = [
		["apps/tavla/MsgMenu.svelte", ".msg-menu {", "--z-menu"],
		["apps/tavla/Header.svelte", "header .menu {", "--z-menu"],
		["apps/tavla/Effort.svelte", ".menu {", "--z-menu"],
		["apps/tavla/Gallery.svelte", ".viewer {", "--z-room"],
		["apps/tavla/index.scss", ".drop-veil {", "--z-veil"],
		["apps/tavla/index.scss", ".log .day-sticky {", "--z-furniture"],
		["apps/tavla/index.scss", ".msg .gutter-act {", "--z-furniture"],
		["apps/kurji/Details.svelte", ".lightbox {", "--z-room"],
		["apps/kurji/Rail.svelte", ".resolve {", "--z-menu"],
		["apps/kurji/Index.svelte", ".drop-overlay {", "--z-veil"],
		["apps/kurji/Room.svelte", ".toolbar {", "--z-furniture"],
		["apps/kurji/Room.svelte", ".drop-overlay {", "--z-veil"],
		["apps/play/Strips.svelte", ".resolve {", "--z-menu"],
		["apps/chunk/comps/FieldEditor.svelte", ".menu {", "--z-menu"],
		["common/comps/Drawer.svelte", ".back,\n\t.container {", "--z-sheet"],
		["common/comps/Notifications.svelte", ".container {", "--z-toast"],
		["common/comps/Status.svelte", ".container {", "--z-furniture"],
		["common/optics/styles/preload.css", "#loading {", "--z-room"],
	]
	for (const [file, selector, token] of pins) {
		const src = read(file)
		const at = src.indexOf(selector)
		assert.ok(at >= 0, `${file}: ${selector} is still there`)
		const block = src.slice(at, src.indexOf("}", at) + 1)
		assert.match(
			block,
			new RegExp(`z-index:\\s*var\\(${token.replace(/-/g, "\\-")}\\)`),
			`${file}: ${selector} takes ${token}`,
		)
	}
})

test("tavla's drawer is the island's screen, and the stage loses to it", () => {
	const z = levels()
	assert.ok(z["--z-room"] < z["--z-drawer"], "the phone's whole-screen list is above a room")
	assert.match(
		read("apps/tavla/index.scss"),
		/z-index:\s*var\(--z-drawer\)/,
		"and tavla's phone drawer is on it",
	)
})

test("the ad-hoc ladder numbers are gone: 40, 50 and 100 belong to nobody", () => {
	// 40 was `MsgMenu`'s (above everything in the pane, including a room),
	// 50 was the header's and `Effort`'s menus, 100 the phone drawer's. None
	// of them meant what the next file reading them would guess.
	for (const file of island_files) {
		const src = readFileSync(file, "utf8")
		for (const m of src.matchAll(/z-index:\s*(40|50|100)\s*;/g)) {
			assert.fail(`${file.slice(web.length)} still hardcodes ${m[1]}`)
		}
	}
})

test("the prose says the ladder, in the chrome's own document", () => {
	const doc = readFileSync(join(repo, "docs", "ui", "chrome.md"), "utf8")
	const start = doc.indexOf("## The ladder")
	assert.ok(start > 0, "docs/ui/chrome.md has §The ladder")
	const section = doc.slice(start)
	for (const token of LADDER) assert.match(section, new RegExp(token), `the table names ${token}`)
	assert.match(section, /top layer/, "…and says why the modal is not a number")
	assert.match(section, /inert/, "…and what that costs")
})
