#!/usr/bin/env node
/**
 * **Regenerate `marks.fixture.json`** — the pin the Rust rule is held against.
 *
 * Run it from the repo root:
 *
 *   node web/common/utils/marks_fixture.mjs
 *
 * Two truths, one file. The hash, the mark and the hue come from the web's own
 * `identity.js` (so the fixture is a snapshot of *that* rule), and the `rgb`
 * comes from **Chromium's own fold** of the disc's `oklch(0.72 0.16 <hue>)` —
 * the relative-colour-syntax probe `rgb(from oklch(…) r g b)`, the very door
 * `identity.js` used, parsed into the same clamped `#rrggbb`. It is the browser
 * that is the colour truth here, never a copy of the formula; the generator
 * writes the engine's answer, not its own.
 *
 * The browser is `web/e2e/pixels/cdp.mjs` — the repo's dependency-free CDP
 * harness, on the system's `/usr/bin/chromium`. Nothing here starts a server or
 * a port: chromium is spawned with `--remote-debugging-port=0`, a scratch
 * profile, and closed again.
 *
 * A command writes the file once; every later run is a diff a person reads.
 * The names are a spread on purpose: ASCII, a combining mark, non-ASCII
 * (`Renée`, `Müller`), and non-BMP ones (`🌊`, `🐱`, `𝕏`, `𐍈`) where the
 * UTF-16 spelling the web hashes parts from a byte-walking one.
 */
import { writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { fileURLToPath } from "node:url"

import { fnv1a, mark_of, hue_of } from "./identity.js"
import { launch, open_page } from "../../e2e/pixels/cdp.mjs"

/** The names the fixture holds — the spread the file's header describes. */
const NAMES = [
	"",
	"rubend",
	"milo",
	"anna",
	"sara",
	"bob",
	"home",
	"Lyra",
	"the cousin's",
	"The Trio",
	"Renée",
	"José",
	"naïve",
	"Müller",
	"éclair",
	"🌊 Sea shanties",
	"🐱 Cat Meow",
	"𝕏 files",
	"𐍈 Woden",
	"🔤 Reversed Hello World",
]

/** The engine's `rgb(from oklch(0.72 0.16 h) r g b)` answer as `#rrggbb`. */
const channel = (n) =>
	Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0")
const parse = (text) => {
	const m = /^color\(\s*srgb\s+(-?[\d.eE+-]+)\s+(-?[\d.eE+-]+)\s+(-?[\d.eE+-]+)\s*\)$/i.exec(
		text.trim()
	)
	if (!m) throw new Error(`the engine answered neither rgb() nor color(srgb): ${text}`)
	return (
		"#" +
		[+m[1] * 255, +m[2] * 255, +m[3] * 255].map(channel).join("")
	)
}

/** The standard CSS Color 4 fold, only to *report* where it and the engine
 *  part — the fixture always carries the engine's own answer. */
const line = (x) => (x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(x, 1 / 2.4) - 0.055)
const formula = (hue) => {
	const h = (hue * Math.PI) / 180
	const a = 0.16 * Math.cos(h), b = 0.16 * Math.sin(h)
	const l_ = 0.72 + 0.3963377773761749 * a + 0.2158037573099136 * b
	const m_ = 0.72 - 0.1055613458156586 * a - 0.0638541728258133 * b
	const s_ = 0.72 - 0.0894841775298119 * a - 1.2914855480194092 * b
	const l = l_ ** 3, m = m_ ** 3, s = s_ ** 3
	const xyz = [
		1.2268798733741557 * l - 0.5578149965554813 * m + 0.28139105017721583 * s,
		-0.04057576262431372 * l + 1.1122868293970594 * m - 0.07171106666151701 * s,
		-0.07637294974672142 * l - 0.4214933239627914 * m + 1.5869240244272418 * s,
	]
	const lin = [
		3.2409699419045226 * xyz[0] - 1.537383177570094 * xyz[1] - 0.4986107602930034 * xyz[2],
		-0.9692436362808796 * xyz[0] + 1.8759675015077202 * xyz[1] + 0.04155505740717559 * xyz[2],
		0.05563007969699366 * xyz[0] - 0.20397695888897652 * xyz[1] + 1.0569715142428786 * xyz[2],
	]
	return "#" + lin.map((x) => channel(line(x) * 255)).join("")
}

const hues = [...new Set(NAMES.map((n) => hue_of(n)))].sort((a, b) => a - b)

const browser = await launch({ profile: join(tmpdir(), "talebox-marks-fixture") })
try {
	const page = await open_page(browser)
	const rgb = {}
	for (const hue of hues) {
		const answer = await page.eval(`(() => {
			const el = document.createElement("span")
			el.style.color = "rgb(from oklch(0.72 0.16 ${hue}) r g b)"
			document.body.appendChild(el)
			const c = getComputedStyle(el).color
			el.remove()
			return c
		})()`)
		rgb[hue] = parse(answer)
		if (rgb[hue] !== formula(hue))
			console.warn(`hue ${hue}: the engine folds to ${rgb[hue]}, the formula to ${formula(hue)} — a rounding boundary`)
	}

	const names = {}
	for (const name of NAMES)
		names[name] = {
			h: fnv1a(name),
			mark: mark_of(name),
			hue: hue_of(name),
			rgb: rgb[hue_of(name)],
		}

	const how = [
		"h/mark/hue: web/common/utils/identity.js (FNV-1a over UTF-16 code units).",
		"rgb: Chromium's own rgb(from oklch(0.72 0.16 <hue>) r g b), clamped to #rrggbb.",
		"regenerate: node web/common/utils/marks_fixture.mjs",
	]
	const out = `{\n\t"how": ${JSON.stringify(how)},\n\t"names": ${JSON.stringify(names, null, "\t").replace(/\n/g, "\n\t")}\n}\n`
	writeFileSync(fileURLToPath(new URL("./marks.fixture.json", import.meta.url)), out)
	console.log(`wrote ${NAMES.length} names over ${hues.length} hues`)
} finally {
	browser.close()
}
