import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
const H = new URL("./", import.meta.url).pathname
const b = await launch({ profile: H + "chrome-profile" })
const p = await open_page(b)
try {
	await p.goto("file://" + H + process.argv[2])
	await p.set_viewport({ width: 412, height: 915 })
	const out = await p.eval(`(() => {
		const m = [...document.querySelectorAll(".msg")].at(-1)
		const bub = m.querySelector(".bubble")
		const mo = m.querySelector(".clamp-more")
		const r = (e) => { const q = e.getBoundingClientRect(); return { top: Math.round(q.top), bottom: Math.round(q.bottom), left: Math.round(q.left), right: Math.round(q.right) } }
		return { bubble: r(bub), mark: r(mo), markInsideBubble: mo.getBoundingClientRect().bottom <= bub.getBoundingClientRect().bottom + 0.5 }
	})()`)
	console.log(process.argv[2], JSON.stringify(out))
} finally { await b.close() }
