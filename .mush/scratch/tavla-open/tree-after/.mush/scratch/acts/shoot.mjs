/**
 * Scratch judge for the People card's `.acts` row. Writes one HTML per
 * candidate (real compiled sheets from the parent build, real markup classes),
 * screenshots it at 412x915 and 1280x900, and dumps the geometry so the eye
 * and the numbers can be compared.
 *
 *   node .mush/scratch/acts/shoot.mjs [candidate ...]
 *
 * No server, no port: `cdp.mjs` launches chromium with --remote-debugging-port=0
 * and a scratch profile under .mush/scratch/.
 */
import { writeFileSync, mkdirSync, readdirSync, readFileSync } from "node:fs"
import { launch, open_page, png_size } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL(".", import.meta.url).pathname

/** The card, as the real page draws it (Users.svelte + AdminPanel.svelte's
 *  hashes lifted from the compiled island sheet at the base commit). */
const card = (css) => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="stylesheet" href="real-login/login.726483b4.css">
<link rel="stylesheet" href="real-login/login.8c27c1df.css">
<link rel="stylesheet" href="real-island.css">
<style>${css}</style>
</head>
<body>
<!-- The real chain: the shell gives the island a full-bleed fixed frame, and
     index.css's .doc is the centered 760px column and the scroller. -->
<div id="island" style="position:fixed;inset:0;overflow:hidden">
<div class="doc">
<div class="panel svelte-1ormw9i">
	<div class="container svelte-1r7phtg">
		<h1>People</h1>
		<div class="slices">
			<details class="slice" open>
				<summary>
					<code>ruben</code>
					<span class="badge role">super</span>
					<div style="flex-grow:1"></div>
					<span class="said svelte-1r7phtg">runs the box, keeps the keys</span>
					<span class="badge ok">active</span>
					<button class="icon delete svelte-1r7phtg" title="Delete user">&#10005;</button>
				</summary>
				<details open>
					<summary>Active: <b style="color:var(--tone-ok)">yes</b></summary>
					<p>This user <b>can</b> sign in.</p>
					<p>Disabling stops <b>new</b> sign-ins. Tokens already handed out keep working until they expire, unless you revoke them below.</p>
					<button style="color:var(--tone-bad)">Disable</button>
					<p class="hint">Takes effect when you Save below.</p>
				</details>
				<details>
					<summary>Role: <code><b>super</b></code></summary>
					<p>A <b>member</b> uses the apps. An <b>admin</b> runs the people.</p>
				</details>
				<div class="acts">
					<button class="good" title="One-use link, they pick the password">Reset link \u{1F517}</button>
					<button class="bad" title="You type it, so you know it">Set password \u{1F511}</button>
					<button class="bad">Reset changes</button>
					<button class="good">Save</button>
				</div>
			</details>
			<details class="slice">
				<summary><code>ada</code><span class="badge ok">active</span></summary>
				<div class="acts">
					<button class="good">Reset link \u{1F517}</button>
					<button class="bad">Set password \u{1F511}</button>
					<button class="bad">Reset changes</button>
					<button class="good">Save</button>
				</div>
			</details>
			<details class="slice">
				<summary><code>lin</code><span class="badge ok">active</span></summary>
				<div class="acts">
					<button class="good">Reset link \u{1F517}</button>
					<button class="bad">Set password \u{1F511}</button>
					<button class="bad">Reset changes</button>
					<button class="good">Save</button>
				</div>
			</details>
		</div>
	</div>
</div>
</div>
</div>
</body>
</html>
`

/** name -> the exact text that will sit in AdminPanel.svelte's
 *  `.panel :global(.acts)` block (compiles to `.panel.svelte-HASH .acts`).
 *  One file per candidate under cands/; the file name is the candidate. */
const DIR = `${HERE}cands/`
mkdirSync(DIR, { recursive: true })
const CANDIDATES = {}
for (const f of readdirSync(DIR)) {
	if (f.endsWith(".css")) CANDIDATES[f.slice(0, -4)] = readFileSync(DIR + f, "utf8")
}
if (!Object.keys(CANDIDATES).length) CANDIDATES.current = ""

const only = process.argv.slice(2)
const names = Object.keys(CANDIDATES).filter((n) => !only.length || only.includes(n))
mkdirSync(HERE, { recursive: true })

const MEASURE = `(() => {
	const card = document.querySelector('.slice')
	const acts = document.querySelector('.acts')
	const cr = card.getBoundingClientRect()
	const ar = acts.getBoundingClientRect()
	const bs = [...acts.querySelectorAll(':scope > button')].map((b) => {
		const r = b.getBoundingClientRect()
		return { t: b.textContent.trim(), x: +r.x.toFixed(1), y: +r.y.toFixed(1), w: +r.width.toFixed(1), h: +r.height.toFixed(1) }
	})
	// the line each button landed on, by its y
	const lines = [...new Set(bs.map((b) => b.y))]
	return {
		viewport: innerWidth,
		body_w: document.body.clientWidth,
		doc: (() => { const d = document.querySelector('.doc'); return { client: d.clientWidth, offset: d.offsetWidth, scroll: d.scrollHeight > d.clientHeight } })(),
		card: { x: +cr.x.toFixed(1), w: +cr.width.toFixed(1), h: +cr.height.toFixed(1) },
		acts: { x: +ar.x.toFixed(1), w: +ar.width.toFixed(1), h: +ar.height.toFixed(1) },
		buttons: bs,
				lines: lines.map((y) => bs.filter((b) => b.y === y).map((b) => b.t)),
		overflow: acts.scrollWidth > acts.clientWidth,
		doc_scroll: document.documentElement.scrollWidth > document.documentElement.clientWidth,
	}
})()`

const browser = await launch({ profile: `${HERE}chrome-profile` })
try {
	for (const name of names) {
		const css = CANDIDATES[name]
		writeFileSync(`${HERE}${name}.html`, card(css))
		const page = await open_page(browser)
		for (const [w, h] of [
			[360, 800],
			[412, 915],
			[600, 900],
			[1280, 900],
		]) {
			await page.set_viewport({ width: w, height: h, touch: w < 600 })
			await page.goto(`file://${HERE}${name}.html`)
			await page.settle(120)
			const m = await page.eval(MEASURE)
			await page.eval(
				`document.querySelector('.acts').scrollIntoView({ block: 'end' })`
			)
			await page.settle(60)
			const shot = await page.screenshot()
			writeFileSync(`${HERE}${name}-${w}.png`, shot)
			console.log(`\n## ${name} @${w} (${png_size(shot).width}x${png_size(shot).height})`)
			console.log(
				`   card ${m.card.w} wide x ${m.card.h} tall; acts ${m.acts.w} wide, ${m.acts.h} tall` +
					`; body ${m.body_w}; doc ${JSON.stringify(m.doc)}; overflow=${m.overflow} doc=${m.doc_scroll}`
			)
			console.log(`   lines: ${JSON.stringify(m.lines)}`)
			console.log(
				`   widths: ${m.buttons.map((b) => `${b.t}=${b.w}`).join(" ")}`
			)
		}
		await page.cmd("Target.closeTarget", { targetId: page.targetId }).catch(() => {})
	}
} finally {
	await browser.close()
}
