/** Shoot the audio room over file:// and measure its scroll.
 *
 *   node .mush/scratch/probe.mjs <dist-dir> <tag>
 *
 * Writes .mush/scratch/shots/<tag>-<desk|phone>-<w>x<h>.png and prints, per
 * size, the document scrollHeight vs clientHeight and every pane that
 * scrolls inside the page. */
import { launch, open_page } from "../../web/e2e/pixels/cdp.mjs"
import { writeFileSync, mkdirSync } from "node:fs"
import { resolve, dirname } from "node:path"
import { fileURLToPath } from "node:url"

const here = dirname(fileURLToPath(import.meta.url))
const out = resolve(here, process.argv[2] ?? "dist-probe")
const tag = process.argv[3] ?? "shot"
const shots = resolve(here, "shots")
mkdirSync(shots, { recursive: true })

const MEASURE = `(() => {
	const se = document.scrollingElement
	const round = (n) => +n.toFixed(1)
	const panes = []
	for (const el of document.querySelectorAll("body *")) {
		if (el.scrollHeight > el.clientHeight + 1 || el.scrollWidth > el.clientWidth + 1) {
			const cs = getComputedStyle(el)
			panes.push({
				t: el.tagName.toLowerCase(),
				c: String(el.className || "").slice(0, 44),
				cy: cs.overflowY, cx: cs.overflowX,
				ch: el.clientHeight, sh: el.scrollHeight,
				cw: el.clientWidth, sw: el.scrollWidth,
			})
		}
	}
	const root = document.querySelector("#app")?.firstElementChild
	const r = root?.getBoundingClientRect()
	return {
		scrollHeight: se.scrollHeight,
		clientHeight: se.clientHeight,
		innerHeight: window.innerHeight,
		doc_overflow: se.scrollHeight - se.clientHeight,
		root: r ? { cls: String(root.className || "").slice(0, 44), h: round(r.height), w: round(r.width) } : null,
		panes,
		errors: window.__errors ?? [],
	}
})()`

const b = await launch({ profile: `${here}/chrome-profile` })
try {
	const page = await open_page(b)
	for (const [w, h, touch, name] of [
		[1280, 800, false, "desk"],
		[412, 900, true, "phone"],
	]) {
		await page.set_viewport({ width: w, height: h, touch })
		await page.goto(`file://${out}/probe.html`)
		// The roster comes off tarak; the first fetch out of a fresh profile
		// can fail, and the header's ↻ is a real retry. Wait, retry, measure.
		const landed = `document.querySelectorAll("ul.roster li").length > 5 || document.querySelectorAll("table tbody tr").length > 5`
		for (let i = 0; i < 4; i++) {
			try {
				await page.waitFor(landed, "roster rows", 8000)
				break
			} catch {
				await page
					.click_expr(
						`document.querySelector(".bar button") || [...document.querySelectorAll("button")].find((b) => /roster/i.test(b.textContent))`
					)
					.catch(() => {})
			}
		}
		await page.settle(500)
		const m = await page.eval(MEASURE)
		writeFileSync(`${shots}/${tag}-${name}-${w}x${h}.png`, await page.screenshot())
		console.log(`\n== ${tag} ${name} ${w}x${h} (touch=${touch})`)
		console.log(JSON.stringify(m, null, 1))
		// Each tab's own pane, top of it — the secondary material's record.
		const tabs = await page.eval(`document.querySelectorAll("button[role=tab]").length`)
		for (const [i, t] of ["Clone", "Advanced"].entries()) {
			if (i + 1 >= tabs) break
			await page.click_expr(`document.querySelectorAll("button[role=tab]")[${i + 1}]`)
			await page.settle(150)
			writeFileSync(`${shots}/${tag}-${name}-${t.toLowerCase()}-${w}x${h}.png`, await page.screenshot())
			console.log(`${t} panel:`, JSON.stringify(await page.eval(MEASURE)).slice(0, 200))
		}
		if (tabs) {
			await page.click_expr(`document.querySelectorAll("button[role=tab]")[0]`)
			await page.settle(100)
		}
	}
} finally {
	await b.close()
}
