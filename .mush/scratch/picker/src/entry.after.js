/**
 * **The after page**: the REAL `web/apps/chunk/comps/MediaPicker.svelte` — the
 * whole picker, one component (surface, listing, selection, the two roads into
 * a note) — mounted on a note that looks like the editor it opens over. Real
 * `picker.js` rules, real kurji `Media.svelte` in `grid` mode, real `Modal`
 * (`full`) and `Takeover`.
 *
 * **The pose is CSS, not a prop**: the picker is `Modal full`, and
 * `@media (pointer: coarse)` is what makes that the screen instead of a plate
 * (`Modal.svelte`). So the shoot sets the emulated pointer — `coarse`/`none`
 * for the phone, `fine`/`hover` for the desk — through CDP, and logs what the
 * page itself thinks (`matchMedia`) so a pose that did not take is visible in
 * the shot *and* in the log.
 *
 * The bytes come over CDP (`shoot.mjs`): the page asks `/kurji/kurji/<id>` at
 * the rung `poster_q_box` names, exactly as the app does.
 */
import "@styles/water.css"
import "@styles/index.css"
import MediaPicker from "../comps/MediaPicker.svelte"

// chunk's own tilt (`apps/chunk/page.scss`): the island sets only this, and the
// picker's rings read off it. The harness page owes the shot the same hue.
const hue = document.createElement("style")
hue.textContent = ":root { --hue-offset: -15; }"
document.head.append(hue)

// The note the picker opens over: the scrim on a desk needs something to dim,
// and the phone's full-bleed sheet needs something to cover.
document.body.innerHTML = `
	<main class="note">
		<h1>A note about the lake house</h1>
		<p>We drove up on the Friday and the water was still half frozen. I want
		to put the photograph here, and the little clip Milo took of the ice
		going out, and the scan of the old map he found in the drawer.</p>
		<p>Everything below is the harness's own prose — a box for the picker to
		stand over, so a scrim reads as a scrim and a full sheet reads as one.</p>
	</main>`

const host = document.createElement("div")
host.id = "picker-host"
document.body.append(host)

window.__inserted = null
window.__closed = 0
new MediaPicker({
	target: host,
	props: {
		on_insert: (items) => (window.__inserted = items),
		on_upload: () => {},
		on_close: () => (window.__closed += 1),
	},
})

// ── what the shoot reads ────────────────────────────────────────────────
/** Every tile's drawn box — the reservation check. */
window.__boxes = (sel) =>
	[...document.querySelectorAll(sel)].map((el) => {
		const r = el.getBoundingClientRect()
		return {
			w: Math.round(r.width * 100) / 100,
			h: Math.round(r.height * 100) / 100,
			top: Math.round(r.top * 100) / 100,
			name: el.getAttribute("title") ?? "",
		}
	})
/** How many tiles have a picture up (the reservation check's own clock). */
window.__landed = () =>
	[...document.querySelectorAll(".tile img")].filter((i) => i.complete && i.naturalWidth > 0).length
window.__tiles = () => document.querySelectorAll(".tile").length
window.__hint = () => document.querySelector(".acts .hint")?.textContent?.trim() ?? null
/** The grid's floor — what the hand reaching the end of the list does. */
window.__scroll_bottom = () => {
	const el = document.querySelector(".tiles")
	el.scrollTop = el.scrollHeight
	return [el.scrollTop, el.scrollHeight, el.clientHeight]
}
window.__chip = (name) => {
	const b = [...document.querySelectorAll(".views .lens")].find((e) => e.textContent.trim() === name)
	if (b) b.click()
	return !!b
}
window.__coarse = () => !!globalThis.matchMedia?.("(pointer: coarse)")?.matches
window.__ready = true
