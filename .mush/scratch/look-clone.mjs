/**
 * The clone states of `/play/audio`, shot: a clip the page refuses in its own
 * words (44.1 kHz), then a good one staged with its transcript and the voice
 * picker stepped aside, then the clone request itself.
 */
import { writeFileSync } from "node:fs"
import { launch, open_page, png_size } from "../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url).pathname
const PAGE = `file://${HERE}audio-dist/index.html`
const shot = (n, png) => {
	writeFileSync(`${HERE}${n}`, png)
	console.log(n, JSON.stringify(png_size(png)))
}
const SET_FIELD = (label, value) => `(() => {
	for (const el of document.querySelectorAll("label")) {
		if (!el.textContent.trim().startsWith(${JSON.stringify(label)})) continue;
		const f = el.querySelector("input,textarea,select");
		if (!f) continue;
		f.value = ${JSON.stringify(value)};
		f.dispatchEvent(new Event("input", { bubbles: true }));
		return true;
	}
	return false;
})()`

const browser = await launch({ profile: `${HERE}chrome-profile-clone` })
try {
	const page = await open_page(browser)
	const text = () => page.eval("document.body.innerText")
	await page.set_viewport({ width: 1280, height: 900 })
	await page.goto(PAGE)
	await page.waitFor("document.querySelector('input[type=file]')", "the file input")
	await page.settle(600)

	// A clip that is not 24 kHz: the page's own words, nothing sent.
	await page.set_files("input[type=file]", [`${HERE}ref-44100.wav`])
	await page.waitFor(
		"document.body.innerText.includes('not 24 kHz')",
		"the page's own clip refusal"
	)
	await page.settle(200)
	shot("audio-clip-bad.png", await page.screenshot())
	console.log("bad clip:", (await text()).match(/That clip[^\n]*/)?.[0] ?? "(none)")

	// A good clip: staged, transcript required, the voice picker disabled.
	await page.set_files("input[type=file]", [`${HERE}ref-24k.wav`])
	await page.waitFor("document.body.innerText.includes('Cloning from')", "the staged clip")
	await page.eval(SET_FIELD("Reference transcript", "beep"))
	await page.settle(200)
	shot("audio-clone.png", await page.screenshot())
	console.log("clone:", (await text()).match(/Cloning from[^\n]*/)?.[0] ?? "(none)")
	console.log(
		"voice picker disabled:",
		await page.eval("document.querySelector('select').disabled")
	)

	// The clone request itself.
	await page.click("button.go")
	try {
		await page.waitFor(
			"document.querySelector('audio') || document.querySelector('.refusal')",
			"the clone answer",
			180000
		)
		await page.settle(300)
		shot("audio-clone-result.png", await page.screenshot())
		console.log(
			"clone answer:",
			(await text()).match(/(400|500|503)[^\n]*/)?.[0] ??
				(await text()).match(/[\d,]+ bytes[^\n]*/)?.[0] ??
				"(none)"
		)
	} catch (e) {
		console.log("clone request:", String(e).split("\n")[0])
	}
	console.log("page errors:", JSON.stringify(await page.eval("window.__errors")))
} finally {
	await browser.close()
}
