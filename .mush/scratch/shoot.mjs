// The house's own shot plumbing (`web/e2e/pixels/cdp.mjs`), no dependencies
// and no port: a scratch profile under this directory, `--remote-debugging-port=0`.
// Shoots the two fixtures at a phone and a desk size. Never part of the tree.
import { mkdirSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

import { launch, open_page, png_size } from "../../web/e2e/pixels/cdp.mjs"

const here = dirname(fileURLToPath(import.meta.url))
const profile = join(here, ".chrome-profile")
mkdirSync(profile, { recursive: true })

const sizes = [
	{ width: 412, height: 915 },
	{ width: 1280, height: 900 },
]

const browser = await launch({ profile })
try {
	const page = await open_page(browser)
	for (const name of ["tray", "card"]) {
		for (const size of sizes) {
			await page.set_viewport(size)
			await page.goto("file://" + join(here, `${name}.html`))
			await page.settle(300)
			const png = await page.screenshot()
			const got = png_size(png)
			const out = join(here, `${name}-${size.width}x${size.height}.png`)
			writeFileSync(out, png)
			console.log(`${out}  ${got.width}x${got.height}`)
		}
	}
} finally {
	await browser.close()
}
