/**
 * The after page: the panel as `Edit.svelte` mounts it now — the real `Modal`
 * (`full={$is_touch$} left={!$is_touch$}`) around the real `History`
 * (`embedded`), over a copy of the editor frame. Served and shot by
 * `shoot.mjs`; never committed.
 */
import "@styles/water.css"
import "@styles/index.css"
import Panel from "./Panel.svelte"
import { ID } from "./fixture.js"
import { FRAME_CSS, measure } from "./frame.js"

const hue = document.createElement("style")
hue.textContent = ":root { --hue-offset: -15; }"
document.head.append(hue)
const frame = document.createElement("style")
frame.textContent = FRAME_CSS
document.head.append(frame)

const host = document.createElement("div")
document.querySelector(".container").append(host)
window.__closed = 0
new Panel({ target: host, props: { id: ID, on_close: () => (window.__closed += 1) } })

window.__measure = measure
window.__ready = true
