/**
 * Shoot the message-card fixture at the two sizes a look is read at. A
 * hand-built fixture (`.mush/scratch/card.html`): the card's markup and CSS
 * copied verbatim from `web/apps/tavla/InlineMessage.svelte`, standing in a
 * note body, loaded over `file://` — no server, no port, nothing of the
 * owner's lane touched.
 */
import { mkdirSync, writeFileSync } from "node:fs"
import { dirname, resolve } from "node:path"
import { fileURLToPath } from "node:url"
import { launch, open_page } from "../../web/e2e/pixels/cdp.mjs"

const here = dirname(fileURLToPath(import.meta.url))
const out = resolve(here, "shots")
mkdirSync(out, { recursive: true })

const browser = await launch({ profile: resolve(here, "profile") })
const page = await open_page(browser)
try {
	for (const [name, ready] of [
		["card", `document.querySelector(".inline-message") !== null`],
		["lit", `document.querySelector(".msg.jumped") !== null`],
	]) {
		await page.goto(`file://${resolve(here, `${name}.html`)}`)
		for (const size of [
			{ width: 412, height: 915, touch: true },
			{ width: 1280, height: 900 },
		]) {
			await page.set_viewport(size)
			await page.waitFor(ready, `${name} drew`)
			const png = await page.screenshot()
			const file = resolve(out, `${name}-${size.width}x${size.height}.png`)
			writeFileSync(file, png)
			console.log(file)
		}
	}
} finally {
	await browser.close()
}
