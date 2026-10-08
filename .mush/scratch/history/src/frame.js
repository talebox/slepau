/**
 * The editor frame the panel stands over, copied from `apps/chunk/pages/Edit.svelte`'s
 * own `<style>` (the `.container`/`.edit`/`.preview-c` rules — `.history-c` in
 * the before arm, `.fake-editor` prose padding the real editor's own type
 * gives). Enough for the pose to be judged: a full column to dim, and the
 * preview pane a wide screen's plate has to stay clear of.
 */
export const FRAME_CSS = `
	.container {
		position: fixed;
		top: -2px;
		left: -2px;
		height: calc(100% + 4px);
		width: 100%;
		z-index: 2;
		overflow-y: visible;
	}
	.edit,
	.preview-c {
		background: var(--background-body);
		position: absolute;
		top: 0;
		left: 0;
		height: 100%;
		width: 100%;
	}
	.preview-c {
		display: none;
		border-left: 1px solid black;
	}
	.preview-c.showing_preview {
		display: initial;
	}
	.preview {
		padding-inline: 1em;
	}
	.fake-editor {
		padding: 2em;
	}
	@media (min-width: 768px) {
		.container.previewing .edit,
		.preview-c {
			width: 50%;
		}
		.preview-c {
			left: 50%;
		}
	}
`

/** `Edit.svelte` at HEAD: the panel that *was* the shape — an absolute box over
 *  the column, 50% of a wide screen, its own scroller. */
export const BEFORE_CSS = `
	.history-c {
		background: var(--background-body);
		position: absolute;
		top: 0;
		left: 0;
		height: 100%;
		width: 100%;
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	@media (min-width: 768px) {
		.history-c {
			width: 50%;
		}
	}
`

/** The numbers a pose is judged by: the panel's box and its own edges, the
 *  wash, the first row's ground, the preview's edge, and the listing's scroll. */
export const measure = () => {
	const q = (s) => document.querySelector(s)
	const rect = (el) => {
		if (!el) return null
		const r = el.getBoundingClientRect()
		return { x: +r.x.toFixed(1), y: +r.y.toFixed(1), w: +r.width.toFixed(1), h: +r.height.toFixed(1) }
	}
	const style = (el, ...props) => {
		if (!el) return null
		const c = getComputedStyle(el)
		return Object.fromEntries(props.map((p) => [p, c.getPropertyValue(p)]))
	}
	const modal = q(".modal")
	const panel = modal ?? q(".history-c")
	const row = q(".row")
	const history = q(".history")
	const preview = q(".preview-c")
	return {
		coarse: matchMedia("(pointer: coarse)").matches,
		hover: matchMedia("(hover: hover)").matches,
		view: { w: innerWidth, h: innerHeight },
		panel: rect(panel),
		panel_class: modal ? [...modal.classList] : null,
		panel_style: style(
			panel,
			"border-radius",
			"outline-width",
			"outline-style",
			"background-color",
			"padding",
		),
		wash: q(".modal-background")
			? {
					rect: rect(q(".modal-background")),
					background: style(q(".modal-background"), "background-color")["background-color"],
			}
			: null,
		preview: rect(preview),
		first_row: row
			? { rect: rect(row), background: style(row, "background-color")["background-color"] }
			: null,
		history: history
			? {
					rect: rect(history),
					padding: style(history, "padding-top", "padding-bottom", "padding-left"),
					scroll_h: history.scrollHeight,
					client_h: history.clientHeight,
					overflow_y: style(history, "overflow-y")["overflow-y"],
				}
			: null,
		rows: document.querySelectorAll(".row").length,
	}
}
