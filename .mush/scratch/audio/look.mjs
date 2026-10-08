/**
 * A looks pass at the real `/play/audio` component: the built room
 * (`harness_audio.html`, the repo's own parcel), loaded in headless chromium
 * over the repo's own `cdp.mjs` — `--remote-debugging-port=0`, a scratch
 * profile, no server, no port.
 *
 *   node .mush/scratch/audio/look.mjs
 *
 * The page dials the live roster on mount (tarak:4040, CORS *), so the shots
 * show real voices. Shots land beside this file.
 */
import { writeFileSync } from "node:fs"
import { launch, open_page, png_size } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL(".", import.meta.url).pathname
const URL_ = `file://${HERE}dist/harness_audio.html`

const MEASURE = `(() => {
	const q = (s) => document.querySelector(s)
	const groups = [...document.querySelectorAll('select optgroup')].map((g) => ({
		label: g.label, n: g.querySelectorAll('option').length,
		first: g.querySelector('option')?.textContent,
	}))
	const rows = [...document.querySelectorAll('table tbody tr')].map((r) => [...r.querySelectorAll('td')].map((td) => td.textContent.trim()))
	const radios = [...document.querySelectorAll('fieldset legend')].map((l) => l.textContent.trim())
	const checkboxes = [...document.querySelectorAll('input[type=checkbox]')].map((c) => c.closest('label')?.textContent.trim().slice(0, 40))
	const doc = document.documentElement
	const table = q('table')
	return {
		title: q('h1')?.textContent,
		sections: [...document.querySelectorAll('h2')].map((h) => h.textContent.trim()),
		h3s: [...document.querySelectorAll('h3')].map((h) => h.textContent.trim()),
		groups,
		rows: rows.length,
		row0: rows[0],
		radios,
		checkboxes,
		flacRadio: [...document.querySelectorAll('input[type=radio]')].some((r) => r.value === 'flac'),
		scrollW: doc.scrollWidth, clientW: doc.clientWidth,
		tableW: table ? table.getBoundingClientRect().width : 0,
		tableScroll: table ? table.scrollWidth > table.clientWidth : null,
		bodyH: document.body.scrollHeight,
		noteText: [...document.querySelectorAll('.note')].map((n) => n.textContent.trim().replace(/\\s+/g, ' ')).slice(0, 6),
	}
})()`

const browser = await launch({ profile: `${HERE}chrome-look` })
try {
	const page = await open_page(browser)
	for (const [w, h, name] of [
		[1280, 900, "desk"],
		[412, 915, "phone"],
	]) {
		await page.set_viewport({ width: w, height: h, touch: w < 600 })
		await page.goto(URL_)
		// The roster fetch is live; wait for it so the shots show real voices.
		await page.waitFor(
			"!document.body.innerText.includes('Asking the roster')",
			"the roster answer",
		)
		await page.settle(300)
		const m = await page.eval(MEASURE)
		// A tall shot so the whole room is visible at once, and a bottom shot
		// for the library's tail (100 rows do not fit any viewport).
		await page.set_viewport({ width: w, height: Math.min(Math.max(m.bodyH + 40, 900), 4200), touch: w < 600 })
		await page.settle(400)
		const shot = await page.screenshot()
		writeFileSync(`${HERE}room-${name}-${w}.png`, shot)
		await page.set_viewport({ width: w, height: h, touch: w < 600 })
		await page.eval("window.scrollTo(0, document.body.scrollHeight)")
		await page.settle(250)
		writeFileSync(`${HERE}room-${name}-${w}-bottom.png`, await page.screenshot())
		console.log(`\n## ${name} @${w} (${png_size(shot).width}x${png_size(shot).height})`)
		console.log(`   h1=${JSON.stringify(m.title)} bodyH=${m.bodyH}`)
		console.log(`   sections: ${JSON.stringify(m.sections)}`)
		console.log(`   h3s: ${JSON.stringify(m.h3s)}`)
		console.log(`   picker groups: ${JSON.stringify(m.groups)}`)
		console.log(`   roster rows: ${m.rows}; row0=${JSON.stringify(m.row0)}`)
		console.log(`   formats/stream legends: ${JSON.stringify(m.radios)}; flac radio=${m.flacRadio}`)
		console.log(`   checkboxes: ${JSON.stringify(m.checkboxes)}`)
		console.log(`   scrollW=${m.scrollW} clientW=${m.clientW} tableW=${m.tableW} tableScroll=${m.tableScroll}`)
		console.log(`   notes: ${JSON.stringify(m.noteText)}`)
	}
	const errs = await page.eval("window.__errs || null")
	console.log("\nconsole errors:", errs)
} finally {
	await browser.close()
}
