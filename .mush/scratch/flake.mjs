import { launch, open_page } from "../../web/e2e/pixels/cdp.mjs"
import { resolve, dirname } from "node:path"
import { fileURLToPath } from "node:url"
const here = dirname(fileURLToPath(import.meta.url))
const n = Number(process.argv[2] ?? 4)
let fails = 0
for (let i = 0; i < n; i++) {
  const b = await launch({ profile: `${here}/fl-${process.pid}-${i}` })
  try {
    const page = await open_page(b)
    await page.set_viewport({ width: 1280, height: 800 })
    const fails_net = []
    page.conn.on("Network.loadingFailed", (p, sid) => { if (sid === page.sessionId) fails_net.push(p.errorText) })
    await page.goto(`file://${resolve(here,"dist-after")}/probe.html`)
    await page.settle(2500)
    const r = await page.eval(`(() => { const f = document.querySelector(".from"); return f ? f.textContent.trim() : "?" })()`)
    if (r.includes("!") || r === "…") { fails++; console.log(i, "FAIL", r, fails_net.join("|")) } else console.log(i, "ok", r)
  } finally { await b.close() }
}
console.log("fails", fails, "of", n)
