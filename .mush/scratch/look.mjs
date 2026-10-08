/**
 * The looks pass for `/play/audio` — desk and phone, plus the three states a
 * person acts through: one wav uttered, one refusal, one live SSE stream.
 * Scratch, not shipped: it mounts `Audio.svelte` alone into a built page
 * (`.mush/scratch/audio-dist`) and drives it over CDP like a hand would.
 */
import { writeFileSync } from "node:fs"
import { launch, open_page, png_size } from "../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url).pathname
const PAGE = `file://${HERE}audio-dist/index.html`
const shot = (n, png) => {
	writeFileSync(`${HERE}${n}`, png)
	console.log(n, JSON.stringify(png_size(png)))
}

/** Set a Svelte `bind:value` field by its label's own words, the way a person
 *  would type into it (Svelte reads the `input` event's target). */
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

/** Click a radio by a piece of its label. */
const PICK_RADIO = (text) => `(() => {
	const r = [...document.querySelectorAll("input[type=radio]")]
		.find((r) => r.closest("label").textContent.includes(${JSON.stringify(text)}));
	if (!r) return false;
	r.click();
	return true;
})()`

const browser = await launch({ profile: `${HERE}chrome-profile` })
try {
	const page = await open_page(browser)
	const errors = () => page.eval("window.__errors")
	const text = () => page.eval("document.body.innerText")

	// Desk, the form as it opens — voices asked for on mount.
	await page.set_viewport({ width: 1280, height: 900 })
	await page.goto(PAGE)
	await page.waitFor("document.querySelector('button.go')", "the Speak button")
	await page.settle(900)
	shot("audio-desk.png", await page.screenshot())
	console.log("desk mistakes:", JSON.stringify(await errors()))
	console.log(
		"voices note:",
		(await text()).split("\n").find((l) => l.includes("voices")) ?? "(none)"
	)

	// Phone.
	await page.set_viewport({ width: 390, height: 844, touch: true })
	await page.settle(400)
	shot("audio-phone.png", await page.screenshot())

	// One utterance: wav + audio, the defaults, a real request to tarak:4040.
	await page.set_viewport({ width: 1280, height: 900 })
	await page.click("button.go")
	await page.waitFor(
		"document.querySelector('audio') && document.querySelector('audio').readyState >= 1",
		"a playable wav",
		90000
	)
	await page.settle(300)
	shot("audio-result.png", await page.screenshot())
	console.log("result:", (await text()).match(/[\d,]+ bytes[^\n]*/)?.[0] ?? "(no readout)")
	console.log(
		"audio duration:",
		await page.eval("document.querySelector('audio').duration")
	)

	// One refusal: cfg_scale off 1.0 with no instructions — the endpoint's own
	// `cfg_requires_instructions`, shown as status + code + message.
	await page.eval(SET_FIELD("cfg_scale", "1.5"))
	await page.click("button.go")
	await page.waitFor("document.querySelector('.refusal')", "the refusal line", 60000)
	await page.settle(200)
	shot("audio-refusal.png", await page.screenshot())
	console.log("refusal:", (await text()).match(/\d+\s+\S+\s+cfg[^\n]*/)?.[0] ?? "(none)")

	// One live stream: sse, frames counted as they land. `sse` is only
	// offered for `pcm` — a wav body has no total to head — so pick that first.
	await page.eval(SET_FIELD("cfg_scale", "1.0"))
	console.log("pcm picked:", await page.eval(PICK_RADIO("pcm")))
	console.log("sse picked:", await page.eval(PICK_RADIO("sse")))
	await page.click("button.go")
	await page.waitFor("document.body.innerText.includes('Streaming')", "the stream to start", 60000)
	await page.waitFor("document.querySelector('audio')", "the finished stream", 60000)
	await page.settle(300)
	shot("audio-sse.png", await page.screenshot())
	console.log("sse:", (await text()).match(/Streaming[^\n]*/)?.[0] ?? "(no counter)")

	// The result's own readout and download, scrolled into view.
	await page.eval("document.querySelector('a[download]').scrollIntoView({ block: 'center' })")
	await page.settle(200)
	shot("audio-result-detail.png", await page.screenshot())
	console.log("detail:", (await text()).match(/[\d,]+ bytes as a playable WAV[^\n]*/)?.[0] ?? "(none)")
	console.log("download:", await page.eval("document.querySelector('a[download]').getAttribute('download')"))

	console.log("page errors:", JSON.stringify(await errors()))
} finally {
	await browser.close()
}
