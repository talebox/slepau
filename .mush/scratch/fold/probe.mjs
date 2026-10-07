import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
const H = new URL("./", import.meta.url).pathname
const b = await launch({ profile: H + "chrome-profile" })
const p = await open_page(b)
try {
	await p.goto("file://" + H + process.argv[2])
	await p.set_viewport({ width: process.argv[3] ? +process.argv[3] : 1280, height: 900 })
	const out = await p.eval(`(() => {
		const cs = (el, props) => { const s = getComputedStyle(el); return Object.fromEntries(props.map(k => [k, s[k]])) }
		return [...document.querySelectorAll(".msg")].map((m, i) => {
			const cl = m.querySelector(".clamp")
			const body = m.querySelector(".clamp-body")
			const more = m.querySelector(".clamp-more")
			return {
				i, kind: cl ? "?" : "none",
				clamp: cl ? cs(cl, ["display","position","flexDirection","height"]) : null,
				body: body ? cs(body, ["maxHeight","height","overflow"]) : null,
				more: more ? cs(more, ["position","bottom","left","right","alignSelf","opacity","background"]) : null,
				rects: { body: body?.getBoundingClientRect(), more: more?.getBoundingClientRect() },
			}
		})
	})()`)
	console.log(JSON.stringify(out, null, 1))
} finally { await b.close() }
