/**
 * **The before page**: the OLD media popup, as it stood in
 * `web/apps/chunk/pages/Edit.svelte` at `bc312ef9`. This is a **fixture of
 * that markup**, not the app: the wrapper `<div class="media">`, its hidden
 * `<input type=file>`, its upload / `Select` / `Close` buttons and the CSS
 * below are copied verbatim out of that file, and the real
 * `common/comps/AllSelectable.svelte` (and through it the real kurji
 * `Media.svelte`) is mounted inside them. Only these mechanical translations
 * were made, and they change nothing a browser draws:
 *
 * - the child component's tag became an empty host `<div id="all-basic">`
 *   (html has no place for Svelte's `bind:` props);
 * - the two self-closing `<div style="flex-grow: 1;" />` spacers became
 *   `<div style="flex-grow: 1;"></div>` (an unclosed `<div/>` in HTML swallows
 *   its siblings);
 * - the directive attributes (`on:scroll={media_scroll}`, `bind:this={fileInput}`,
 *   `on:change={add_media}`, the three `on:click={() => …}`) were **blanked to
 *   their bare names** — HTML cannot run a Svelte directive, and a raw `>`
 *   inside their values derails the parser — and the same handlers are wired by
 *   hand below (`media_scroll`, the upload button, `Select`, `Close`);
 * - the Svelte control flow around the popup (`{#if showing_media}` … `{/if}`)
 *   became comments; the popup it guards is what the harness is shooting.
 */
import "@styles/water.css"
import "@styles/index.css"
import AllBasic from "../../../common/comps/AllSelectable.svelte"

// chunk's own tilt (`apps/chunk/page.scss`): the island sets only this, and the
// popup's `Select`/`Close` buttons read off it. The harness page owes the shot
// the same hue.

const hue = document.createElement("style")
hue.textContent = ":root { --hue-offset: -15; }"
document.head.append(hue)

document.body.innerHTML = `
	<main class="note">
		<h1>A note about the lake house</h1>
		<p>We drove up on the Friday and the water was still half frozen. I want
		to put the photograph here, and the little clip Milo took of the ice
		going out, and the scan of the old map he found in the drawer.</p>
		<p>Everything below is the harness's own prose — a box for the popup to
		stand over.</p>
	</main>`

// The old popup's own CSS, verbatim from `Edit.svelte` at `bc312ef9` (the
// `.emojis,` half of the shared rule kept, so the rule reads as it did).
const css = `
	.emojis,
	.media {
		left: calc(50vw - (min(400px, 100vw) / 2));
		top: calc(50vh - 200px);
		position: fixed;
		width: calc(min(400px, 100vw));
		height: 370px;
		padding: 8px;
		background: var(--background-body);
		border-radius: 8px;
		border: 1px solid currentColor;
		overflow-y: auto;
	}
	.media {
		left: 50vw;
		top: 50vh;
		width: calc(min(640px, 100vw));
		height: calc(min(640px, 100vw));
		transform: translate(-50%, -50%);
	}
`
const style = document.createElement("style")
style.textContent = css
document.head.append(style)

// ── the verbatim markup, `Edit.svelte` 1225–1271 at bc312ef9 ─────────────
const root = document.createElement("div")
root.innerHTML = `
		<!-- {#if showing_media} -->
			<div
				class="media"
				style="display: flex;flex-flow:column"
				on:scroll
			>
				<input
					bind:this
					on:change
					type="file"
					style="display:none;"
					multiple
				/>
				<div style="display: flex;justify-content:center">
					<div style="flex-grow: 1;"></div>
					<button
						style="display: block;"
						title="Upload"
						on:click
					>
						<svg fill="currentColor" viewBox="0 0 16 16">
							<path
								d="M.5 9.9a.5.5 0 0 1 .5.5v2.5a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-2.5a.5.5 0 0 1 1 0v2.5a2 2 0 0 1-2 2H2a2 2 0 0 1-2-2v-2.5a.5.5 0 0 1 .5-.5z"
							/>
							<path
								d="M7.646 1.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1-.708.708L8.5 2.707V11.5a.5.5 0 0 1-1 0V2.707L5.354 4.854a.5.5 0 1 1-.708-.708l3-3z"
							/>
						</svg>
					</button>
					<button
						on:click
					>
						Select
					</button>
					<div style="flex-grow: 1;"></div>
					<button on:click>Close</button>
				</div>

				<div id="all-basic"></div>
			</div>
		<!-- {/if} -->
`
document.body.append(root)

const popup = root.querySelector(".media")
const file_input = popup.querySelector("input[type=file]")
const [upload_btn, select_btn, close_btn] = popup.querySelectorAll("button")

// `media_scroll` — Edit.svelte's own, verbatim.
function media_scroll(e) {
	e = e.target
	const height = e.scrollTop + e.clientHeight + 10
	const total = e.scrollHeight
	if (height >= total) {
		media_trigger?.()
	}
}
const all_basic = new AllBasic({ target: popup.querySelector("#all-basic"), props: { selected: [] } })
const media_trigger = () => all_basic.trigger_new_items()

popup.addEventListener("scroll", media_scroll)
upload_btn.addEventListener("click", () => file_input.click())
select_btn.addEventListener("click", () => {
	window.__inserted = popup.querySelectorAll(".element.selected").length
	popup.remove()
})
close_btn.addEventListener("click", () => {
	window.__closed += 1
	popup.remove()
})

// ── what the shoot reads (the same names as the after page) ─────────────
window.__inserted = null
window.__closed = 0
window.__boxes = (sel) =>
	[...document.querySelectorAll(sel)].map((el) => {
		const r = el.getBoundingClientRect()
		const img = el.querySelector("img")
		return {
			w: Math.round(r.width * 100) / 100,
			h: Math.round(r.height * 100) / 100,
			top: Math.round(r.top * 100) / 100,
			name: img?.getAttribute("alt") ?? "",
		}
	})
window.__landed = () =>
	[...document.querySelectorAll(".element img")].filter((i) => i.complete && i.naturalWidth > 0).length
window.__tiles = () => document.querySelectorAll(".element").length
window.__hint = () => document.querySelector(".scroll-hint")?.textContent?.trim() ?? null
window.__chip = () => false
window.__ready = true
