/**
 * The before page: today's shape — `Edit.svelte` at HEAD's own `div.history-c`
 * around the same real `History` (`embedded`), over the same frame copy. Its
 * CSS is `frame.js`'s `BEFORE_CSS`, verbatim from that file.
 */
import "@styles/water.css"
import "@styles/index.css"
import Panel from "./PanelBefore.svelte"
import { ID } from "./fixture.js"
import { FRAME_CSS, BEFORE_CSS, measure } from "./frame.js"

const hue = document.createElement("style")
hue.textContent = ":root { --hue-offset: -15; }"
document.head.append(hue)
const frame = document.createElement("style")
frame.textContent = FRAME_CSS + BEFORE_CSS
document.head.append(frame)

const host = document.createElement("div")
document.querySelector(".container").append(host)
window.__closed = 0
new Panel({ target: host, props: { id: ID, on_close: () => (window.__closed += 1) } })

window.__measure = measure
window.__ready = true
