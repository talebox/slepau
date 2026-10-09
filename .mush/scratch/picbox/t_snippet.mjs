/** Paste the snippet into the repro page over CDP and read the console back:
 *  the same columns `probe.mjs` writes into `report.md`, from the browser's own
 *  console. */
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
import { resolve } from "node:path"
import { SNIPPET } from "./snippet.mjs"

const HERE = new URL(".", import.meta.url).pathname
const browser = await launch({ profile: resolve(HERE, "profile") })
const page = await open_page(browser)
await page.set_viewport({ width: 1200, height: 900 })

const logged = []
browser.conn.on("Runtime.consoleAPICalled", (p, s) => {
	if (s !== page.sessionId) return
	if (p.args?.[0]?.value !== "#picbox") return
	logged.push(p.args.slice(1).map((a) => (a.value !== undefined ? a.value : a.description)).join(" "))})

await page.goto(`file://${HERE}repro.html`)
await page.eval(
	`window.__arm(${JSON.stringify({ img: "img/portrait-wide.png", w: 1125, h: 2436, mode: "a", drop: true, tag: "snippet" })})`
)
await page.eval(SNIPPET)
for (let f = 0; f < 4; f++) await page.eval("window.__step()")
await new Promise((r) => setTimeout(r, 400))
console.log(`${logged.length} console rows:`)
for (const l of logged) console.log(" ", l)
console.log("errors:", await page.eval("window.__errors"))
await browser.close()
