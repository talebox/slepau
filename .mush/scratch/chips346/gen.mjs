// Fixture for judging the chip's waiting state beside a pictured one.
//
// The **real** stylesheet (`apps/tavla/index.scss`) through the build's own
// dart-sass; the chip's markup as `FileChips.svelte` draws it — the picture
// hidden (`visibility: hidden`) while the door is asked a `202`, the spinner
// over it, and the picture itself once the ask lands. What it does not do:
// mount Svelte, run the ask, or reach a server.
import { readFileSync, writeFileSync } from "node:fs"
import { createRequire } from "node:module"

const HERE = new URL("./", import.meta.url)
const WEB = new URL("../../../web/", HERE)
const require = createRequire(new URL("../../../web/package.json", HERE))
const { compileString } = require("sass")

const css = compileString(readFileSync(new URL("apps/tavla/index.scss", WEB), "utf8")).css

const NAME = "sunset-over-the-lake.png"
const chip = ({ image = false, spinner = false }) => `
			<span class="file">
				<a href="#" target="_blank" rel="noreferrer">
					${image ? '<img src="./thumb.svg" alt="">' : ""}
					<span class="file-name">${NAME}</span>
				</a>
				${spinner ? '<span class="spinner"></span>' : ""}
				<button title="Remove">✕</button>
			</span>`

writeFileSync(
	new URL("./thumb.svg", HERE),
	`<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120" viewBox="0 0 120 120">
		<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">
			<stop offset="0" stop-color="#f6b26b"/><stop offset=".55" stop-color="#cc6b4a"/>
			<stop offset="1" stop-color="#3d4a63"/></linearGradient></defs>
		<rect width="120" height="120" fill="url(#g)"/>
		<circle cx="86" cy="30" r="13" fill="#fff2c9"/>
	</svg>`
)

const page = (inner) => `<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<style>
:root{--background-body:#10181f;--background-alt:#1a242f;--border:#526980;--text-main:#dfe8f0;--text-bright:#fff;--tone-bad:#c0392b}
html,body{margin:0;background:var(--background-body);color:var(--text-main);
	font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif}
.page{max-width:48rem;margin:0 auto;padding:1.2rem 1rem}
.label{font-size:.72rem;letter-spacing:.02em;color:#8fa3b8;margin:1.3rem 0 .4rem}
.files{display:flex;gap:.35rem;flex-wrap:wrap;justify-content:flex-start}
</style>
<style>${css}</style></head>
<body><main class="tavla"><div class="page">${inner}</div></main></body></html>`

const row = (label, chip_html) => `<div class="label">${label}</div>
		<div class="files">${chip_html}</div>`

writeFileSync(
	new URL("./chips.html", HERE),
	page(
		[
			row("waiting — the box is building this version (202): a name and a spinner", chip({ spinner: true })),
			row("with a picture — the ask landed (200) and painted the bytes", chip({ image: true })),
			row("today's drop — a real 204: no picture, name only, no spinner", chip({})),
		].join("\n\t\t")
	)
)

console.log("wrote chips.html + thumb.svg")
