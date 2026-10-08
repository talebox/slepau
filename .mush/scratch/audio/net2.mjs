import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
const HERE = new URL(".", import.meta.url).pathname
const browser = await launch({ profile: `${HERE}chrome-net2` })
const page = await open_page(browser)
await page.set_viewport({ width: 1280, height: 900, touch: false })
await page.goto(`file://${HERE}dist/harness_audio.html`)
await page.settle(2500)
console.log("note:", await page.eval("[...document.querySelectorAll('.note')].map(n=>n.textContent.trim()).find(t=>t.includes('roster'))"))
console.log("fetch now:", await page.eval("fetch('http://tarak:4040/v1/audio/voices').then(r=>r.status).catch(e=>'ERR '+e.message)"))
await browser.close()
