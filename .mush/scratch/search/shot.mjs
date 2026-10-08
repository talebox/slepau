// The overlay's results, shot: the scratch fixture above, through the house's
// dependency-free plumbing (`web/e2e/pixels/cdp.mjs` — not `shoot.mjs`), at
// the two sizes the brief names. Run from the worktree root:
//   node .mush/scratch/search/shot.mjs
import { mkdirSync, writeFileSync } from "node:fs"
import { dirname, resolve } from "node:path"
import { fileURLToPath } from "node:url"
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const here = dirname(fileURLToPath(import.meta.url))
const fixture = "file://" + resolve(here, "index.html")
const profile = resolve(here, "profile")

mkdirSync(profile, { recursive: true })
const browser = await launch({ profile })
try {
	const page = await open_page(browser)
	for (const [w, h, name] of [
		[412, 915, "phone"],
		[1280, 900, "desk"],
	]) {
		await page.set_viewport({ width: w, height: h, touch: name === "phone" })
		await page.goto(fixture)
		await page.settle()
		const png = await page.screenshot()
		const out = resolve(here, `results-${name}-${w}x${h}.png`)
		writeFileSync(out, png)
		console.log(`${out}  ${png.length} bytes`)
	}
} finally {
	await browser.close()
}
