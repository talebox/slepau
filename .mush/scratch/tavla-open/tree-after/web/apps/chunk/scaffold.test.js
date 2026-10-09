/**
 * The two card zones' own retirement (`scaffold.js`, owner's ask 2026-10-06):
 * the curve that dims them, the tallies' home in the device settings, and the
 * source shape they must keep — dimmed icons, no material wash. The static
 * cells are `socket_use.test.js`'s idiom: read the source as text and pin the
 * call site, because there is no DOM in node (`docs/app_testing.md`, lane 3).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readdirSync, readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"

import { SCAFFOLD_INK, SCAFFOLD_USES, scaffold_ink } from "./scaffold.js"

const web = fileURLToPath(new URL("../../", import.meta.url)) // web/, trailing slash and all
const rel = (file) => file.slice(web.length).replace(/^\/+/, "")
const src_of = (f) => readFileSync(new URL(f, import.meta.url), "utf8")

/** Every file under `dir`, recursively */
const walk = (dir) => {
	const out = []
	for (const entry of readdirSync(dir, { withFileTypes: true })) {
		const path = `${dir}/${entry.name}`
		if (entry.isDirectory()) out.push(...walk(path))
		else out.push(path)
	}
	return out
}

// ── The curve: ease-in, legible most of the way, gone at ten ─────────────

test("the ink starts full-ish, is little moved at three, and is gone at ten", () => {
	// A fresh zone — or a device that never used it — draws the full ink.
	assert.equal(scaffold_ink(0), SCAFFOLD_INK)
	assert.equal(scaffold_ink(undefined), SCAFFOLD_INK)
	assert.equal(scaffold_ink(null), SCAFFOLD_INK)
	assert.equal(scaffold_ink("nope"), SCAFFOLD_INK)
	// **Ease-in, the owner's ask**: most of the ink is still there a third of
	// the way in, and half way it is still legible.
	assert.ok(scaffold_ink(3) > SCAFFOLD_INK * 0.8, `3 uses: ${scaffold_ink(3)}`)
	assert.ok(scaffold_ink(5) > SCAFFOLD_INK * 0.6, `5 uses: ${scaffold_ink(5)}`)
	// …and the last uses are what take it away.
	assert.ok(scaffold_ink(9) < SCAFFOLD_INK * 0.25, `9 uses: ${scaffold_ink(9)}`)
	assert.equal(scaffold_ink(SCAFFOLD_USES), 0, "the tenth use is the last")
	assert.equal(scaffold_ink(99), 0)
	// Monotone, and never negative, over and past the life of the zone.
	let last = Infinity
	for (let n = 0; n <= SCAFFOLD_USES + 5; n++) {
		const ink = scaffold_ink(n)
		assert.ok(ink <= last, `${n} uses: ${ink} rose above ${last}`)
		assert.ok(ink >= 0, `${n} uses: ${ink} went negative`)
		last = ink
	}
	assert.equal(SCAFFOLD_INK, 0.45)
	assert.equal(SCAFFOLD_USES, 10)
})

// ── The counter's home: the device settings, and nowhere a server sees ───

test("the tallies are settings defaults, and no file outside chunk names them", () => {
	const store = src_of("./store.js")
	const defaults = store.slice(
		store.indexOf("const _default = {"),
		store.indexOf("function get_settings()")
	)
	assert.match(defaults, /scaffold_edit: 0/, "the edit tally is a settings default")
	assert.match(defaults, /scaffold_children: 0/, "the walk tally is too")

	// **Device-local**: a tally is kept where the settings are kept and is
	// never sent. It is named only in chunk's own files — no resource, no
	// store under `common/stores`, no view handler reads it.
	const named = []
	for (const top of ["apps", "common"])
		for (const file of walk(web + top))
			if (/scaffold_(edit|children)/.test(readFileSync(file, "utf8")))
				named.push(rel(file))
	assert.deepEqual(
		named.filter((f) => !f.startsWith("apps/chunk/")),
		[],
		"a tally named outside chunk — a server or a view can see it"
	)
	// …and the scan sees the homes it is for.
	assert.ok(named.includes("apps/chunk/store.js"), "the scan read the settings")
	assert.ok(
		named.includes("apps/chunk/pages/Well.svelte"),
		"the scan read the zones' page"
	)
})

test("the wiring: the zones read the tally off the settings and bump it on use", () => {
	const well = src_of("./pages/Well.svelte")
	assert.match(well, /import \{ scaffold_ink \} from "\.\.\/scaffold"/)
	assert.match(well, /\$: edit_ink = scaffold_ink\(\$local_settings\$\.scaffold_edit\)/)
	assert.match(
		well,
		/\$: children_ink = scaffold_ink\(\$local_settings\$\.scaffold_children\)/
	)
	assert.match(well, /local_settings\$\.update\(/, "written through the settings store")
	for (const key of ["scaffold_edit", "scaffold_children"])
		assert.match(
			well,
			new RegExp(`use_zone\\("${key}"\\)`),
			`the ${key} click bumps its tally`
		)
})

// ── The shape: no material wash is left, both zones draw an icon ─────────

test("no material wash is left in chunk's styles, and both zones render an icon", () => {
	const MATERIAL = /#f44336|#2196f3/i
	const styles = walk(web + "apps/chunk").filter((f) => /\.(scss|css)$/.test(f))
	for (const file of styles)
		assert.ok(
			!MATERIAL.test(readFileSync(file, "utf8")),
			`${rel(file)} still wears a material wash`
		)
	// …and the scan sees the styles it is for, or a rename would pass it by.
	assert.ok(styles.length >= 4, `the scan read ${styles.length} style files`)
	assert.ok(
		styles.map(rel).includes("apps/chunk/pages/Well.module.scss"),
		"the module the zones are painted by"
	)

	const well = src_of("./pages/Well.svelte")
	const zone = (side) => {
		const at = well.indexOf(`class={s.${side}}`)
		assert.ok(at !== -1, `Well.svelte renders the ${side} zone`)
		return well.slice(at, well.indexOf("</div>", at))
	}
	for (const side of ["left", "right"]) {
		const icon = zone(side)
		assert.match(icon, /<svg/, `the ${side} zone draws an icon`)
		assert.match(icon, /aria-hidden="true"/, `${side}: the icon is decoration`)
		assert.match(icon, /fill="currentColor"/, `${side}: it draws currentColor`)
	}
	// The module's anchors are real too: it still names both halves, and sizes
	// the icons the page puts in them.
	const css = src_of("./pages/Well.module.scss")
	assert.match(css, /\.left,/, "the module still defines .left")
	assert.match(css, /\.right \{/, "and .right")
	assert.match(css, /\.left svg,\s*\n\s*\.right svg \{/, "and sizes the icons")
	assert.match(css, /color: var\(--text-muted\)/, "the icons' ink is the palette's")
	assert.match(css, /@media \(hover: hover\) and \(pointer: fine\)/, "the hover road")
})
