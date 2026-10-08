import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
const HERE = new URL(".", import.meta.url).pathname
const URL_ = `file://${HERE}dist/harness_audio.html`
const browser = await launch({ profile: `${HERE}chrome-diag` })
const page = await open_page(browser)
const logs = []
page.conn.on("Runtime.exceptionThrown", (p) => logs.push(["EXC", p.exceptionDetails?.exception?.description || p.exceptionDetails?.text]))
page.conn.on("Runtime.consoleAPICalled", (p) => logs.push(["LOG", p.type, (p.args || []).map(a => a.value || a.description).join(" ")]))
page.conn.on("Log.entryAdded", (p) => logs.push(["ENTRY", p.entry?.level, p.entry?.text]))
await page.cmd("Runtime.enable")
await page.cmd("Log.enable")
await page.goto(URL_)
await page.settle(2500)
console.log("app innerHTML length:", await page.eval("document.getElementById('app').innerHTML.length"))
console.log("scripts:", await page.eval("[...document.scripts].map(s=>s.type+':'+s.src)"))
console.log("logs:", JSON.stringify(logs, null, 1))
await browser.close()
