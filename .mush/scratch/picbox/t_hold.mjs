/** A throwaway: does CDP's Fetch domain see a `file://` subresource at all, and
 *  how long is an image "pending" (no intrinsic size) on this disk? The answer
 *  decides whether probe.mjs can hold the bytes still or must race them. */
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
import { resolve } from "node:path"

const here = new URL(".", import.meta.url).pathname
const img = `file://${here}img/portrait-wide.png`
const page_url = `file://${here}t_hold.html`

const browser = await launch({ profile: resolve(here, "profile") })
const page = await open_page(browser)
await page.set_viewport({ width: 1200, height: 900 })

// Does Fetch.requestPaused fire for a file:// image?
const seen = []
browser.conn.on("Fetch.requestPaused", (p, s) => {
	if (s !== page.sessionId) return
	seen.push(p.request.url)
	// hold it for 600ms, then let it go
	setTimeout(() => page.cmd("Fetch.continueRequest", { requestId: p.requestId }), 600)
})
await page.cmd("Fetch.enable", { patterns: [{ urlPattern: "*" }] })

await page.goto(page_url)
const t0 = Date.now()
await page.eval(`window.__go(${JSON.stringify(img)})`)
await new Promise((r) => setTimeout(r, 1200))
const states = await page.eval(`window.__states`)
const resps = page.responses.map((r) => ({ url: r.url.split("/").pop(), status: r.status, disk: r.fromDiskCache, mime: r.mimeType }))
console.log("paused:", seen)
console.log("responses:", resps)
console.log("first 12 frames [ms, w, h, nat_w, complete]:")
for (const s of states.slice(0, 12)) console.log(" ", s.join("\t"))
console.log("elapsed", Date.now() - t0)

// Cold vs warm in the same document: reload the page and run again.
await page.goto(page_url)
await page.eval(`window.__go(${JSON.stringify(img)})`)
await new Promise((r) => setTimeout(r, 1200))
const states2 = await page.eval(`window.__states`)
console.log("after reload, first 12 frames:")
for (const s of states2.slice(0, 12)) console.log(" ", s.join("\t"))
console.log("responses:", page.responses.map((r) => ({ url: r.url.split("/").pop(), status: r.status, disk: r.fromDiskCache })))
console.log("errors:", await page.eval(`window.__errors`))
browser.close()
