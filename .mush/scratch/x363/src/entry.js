/**
 * **The harness page: the real editor, mounted on the takeover door.**
 *
 * `<Edit>` is mounted with **no `id` prop** — that is the door the owner's X
 * lives behind (`{#if !id}` in `pages/Edit.svelte`; the `/edit/{id}` route has
 * no X at all). The note it opens on is the fake store's own world
 * (`store.chunk.js`), so `$editing_id$` is set and `may_write` is true, which
 * is what makes the emoji, media and history buttons render in the first
 * place.
 *
 * Everything real is imported by `Edit.svelte` itself — the two pickers
 * (`common/comps/Emojis.svelte`, `comps/MediaPicker.svelte`), `Modal`,
 * `Takeover`, `pages/History.svelte` — and the tree copy only replaces the
 * children that are not under test (`harness.mjs`).
 *
 * The surfaces are opened by **really clicking the editor's own buttons**
 * (`window.__open`), and the numbers are read back through the small readers
 * below. Nothing here reaches into a component's internals.
 */
import "@styles/water.css"
import "@styles/index.css"
import { tick } from "svelte"
import Edit from "../pages/Edit.svelte"

// chunk's own tilt (`apps/chunk/page.scss`): the island sets only this, and
// the pickers' rings read off it — the same hue the picker harness shot with.
const hue = document.createElement("style")
hue.textContent = ":root { --hue-offset: -15; }"
document.head.append(hue)

document.body.innerHTML = ""
const host = document.createElement("div")
host.id = "edit-host"
document.body.append(host)

const app = new Edit({ target: host })

// ── the readers ─────────────────────────────────────────────────────────
const rd = (n) => Math.round(n * 100) / 100
const box = (el) => {
	if (!el) return null
	const b = el.getBoundingClientRect()
	return {
		x: rd(b.x),
		y: rd(b.y),
		w: rd(b.width),
		h: rd(b.height),
		top: rd(b.top),
		right: rd(b.right),
		bottom: rd(b.bottom),
		left: rd(b.left),
		cx: rd(b.x + b.width / 2),
		cy: rd(b.y + b.height / 2),
	}
}
const style_of = (el) => {
	if (!el) return null
	const cs = getComputedStyle(el)
	return {
		padding: cs.padding,
		paddingTop: cs.paddingTop,
		paddingRight: cs.paddingRight,
		paddingBottom: cs.paddingBottom,
		paddingLeft: cs.paddingLeft,
		display: cs.display,
		zIndex: cs.zIndex,
		position: cs.position,
	}
}
const name_of = (el) => {
	if (!el) return null
	const cls = typeof el.className === "string" && el.className.trim()
		? "." + el.className.trim().split(/\s+/).join(".")
		: ""
	const title = el.getAttribute?.("title")
	return `${el.tagName.toLowerCase()}${cls}${title ? `[title="${title}"]` : ""}`
}
/** Every child of `el` that is really drawn (a box with area), with its box. */
const kids_of = (el) =>
	el
		? [...el.children]
				.map((c) => ({ name: name_of(c), ...box(c), hidden: c.hasAttribute("hidden") }))
				.filter((c) => c.w > 1 && c.h > 1)
		: []

/** The four surfaces' own selectors, in one place. */
const SURFACE = {
	media: { panel: ".modal", box: ".modal .tiles", head: ".modal > .picker > .head" },
	emoji: { panel: ".modal", box: ".modal .grid", head: ".modal .picker > .bar" },
	history: { panel: ".modal", box: ".modal .history", head: ".modal .history > .head" },
}

/** The element at a point, named with its ancestors — so "what the tap would
 *  have landed on" is a chain and not a guess. */
const chain_of = (el) => {
	const out = []
	for (let n = el; n && n !== document.body && out.length < 6; n = n.parentElement)
		out.push(name_of(n))
	return out
}

window.__box = (sel) => box(document.querySelector(sel))
window.__cs = (sel) => style_of(document.querySelector(sel))
window.__hit = (x, y) => name_of(document.elementFromPoint(x, y))
window.__hit_chain = (x, y) => chain_of(document.elementFromPoint(x, y))
/** **What the editor's X stands over.** The X is hidden for one measurement
 *  (visibility only — no layout moves), so the control underneath it is named
 *  rather than inferred from the X's own hit test. */
window.__under_x = () => {
	const x = x_el()
	if (!x) return null
	const was = x.style.visibility
	x.style.visibility = "hidden"
	const b = x.getBoundingClientRect()
	const chain = chain_of(document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2))
	x.style.visibility = was
	return chain
}
window.__world = () => globalThis.__edit_world

/** The editor's own X — the *only* `button.close` that is a child of
 *  `.container` (the emoji picker's × is a nested `.close`). */
const x_el = () => document.querySelector(".container > button.close")

window.__x = () => ({ box: box(x_el()), hit: name_of(x_el()) })

/** Is the surface named by `which` up? (its own drawn box is the test) */
window.__overlay = (which) => !!document.querySelector(SURFACE[which]?.box)
/** The three surfaces' own presence, plus the editor's. */
window.__state = () => {
	const c = document.querySelector(".container")
	return {
		editor: !!c,
		editor_display: c ? getComputedStyle(c).display : null,
		text: !!document.querySelector(".container .textarea"),
		media: !!document.querySelector(".modal .tiles"),
		emoji: !!document.querySelector(".modal .grid"),
		history: !!document.querySelector(".modal .history"),
		modal: !!document.querySelector(".modal"),
	}
}

/** Open a surface by **clicking the editor's own button** for it. */
window.__open = (which) => {
	const title = { media: "Insert media", emoji: "Insert Emoji", history: "History" }[which]
	const b = [...document.querySelectorAll(".side-actions button")].find(
		(e) => e.getAttribute("title") === title,
	)
	if (!b) throw new Error(`no editor button titled ${title}`)
	b.click()
	return b.getAttribute("title")
}

/** The berth the house's own floor gives a takeover with no corner of its
 *  own: `Chrome.svelte`'s `.corner` is `max(44px, var(--gear-notch-w|h, 0px))`
 *  and `Takeover`'s default is the bottom edge, centred. No `Machine` stands
 *  in this harness, so neither notch var is ever written and the floor is
 *  44×44 — read here, not guessed. */
window.__berth = () => {
	const root = getComputedStyle(document.documentElement)
	const px = (v) => {
		const n = parseFloat(v)
		return Number.isFinite(n) ? n : 0
	}
	const w = Math.max(44, px(root.getPropertyValue("--gear-notch-w")))
	const h = Math.max(44, px(root.getPropertyValue("--gear-notch-h")))
	const bw = Math.min(w, innerWidth)
	const bh = Math.min(h, innerHeight)
	return {
		derivation: "Chrome.svelte .corner: max(44px, var(--gear-notch-w|h, 0px)); Takeover default = bottom edge, centred",
		notch: {
			w_var: root.getPropertyValue("--gear-notch-w").trim() || null,
			h_var: root.getPropertyValue("--gear-notch-h").trim() || null,
		},
		rect: {
			left: rd((innerWidth - bw) / 2),
			right: rd((innerWidth + bw) / 2),
			top: rd(innerHeight - bh),
			bottom: rd(innerHeight),
			w: rd(bw),
			h: rd(bh),
		},
	}
}

/** The grid's own floor: scrolled to its end, where its last tile sits. */
window.__grid_end = () => {
	const el = document.querySelector(".modal .tiles")
	if (!el) return null
	el.scrollTop = el.scrollHeight
	const tiles = [...el.querySelectorAll(".tile")]
	const last = tiles[tiles.length - 1]
	return {
		tiles: box(el),
		tiles_style: style_of(el),
		scrollTop: rd(el.scrollTop),
		scrollHeight: rd(el.scrollHeight),
		clientHeight: rd(el.clientHeight),
		count: tiles.length,
		last: box(last),
		last_name: last?.getAttribute("title") ?? null,
		rows: (() => {
			const tops = new Set(tiles.map((t) => Math.round(t.getBoundingClientRect().top)))
			return tops.size
		})(),
	}
}

/** Everything one surface owes the shoot, in one read. */
window.__probe = (which) => {
	const s = SURFACE[which]
	const panel = document.querySelector(s.panel)
	const head = document.querySelector(s.head)
	const x = x_el()
	const r = {
		which,
		viewport: { w: innerWidth, h: innerHeight, dpr: devicePixelRatio },
		pose: {
			coarse: matchMedia("(pointer: coarse)").matches,
			fine: matchMedia("(pointer: fine)").matches,
			hover: matchMedia("(hover: hover)").matches,
			touch_mq: matchMedia("(hover: none) and (pointer: coarse)").matches,
		},
		x: box(x),
		panel: box(panel),
		panel_style: style_of(panel),
		head: box(head),
		head_style: style_of(head),
		head_kids: kids_of(head),
		/** which element is *really* under the X's centre */
		x_centre_hit: x ? name_of(document.elementFromPoint(x.getBoundingClientRect().x + x.getBoundingClientRect().width / 2, x.getBoundingClientRect().y + x.getBoundingClientRect().height / 2)) : null,
		x_centre_in_panel: (() => {
			if (!x || !panel) return null
			const xb = x.getBoundingClientRect()
			const pb = panel.getBoundingClientRect()
			const cx = xb.x + xb.width / 2
			const cy = xb.y + xb.height / 2
			return cx >= pb.left && cx <= pb.right && cy >= pb.top && cy <= pb.bottom
		})(),
		insert: box(document.querySelector(".modal .insert")),
		acts: box(document.querySelector(".modal .acts")),
		hint: box(document.querySelector(".modal .hint")),
		insert_label: document.querySelector(".modal .insert")?.textContent?.trim() ?? null,
		insert_disabled: document.querySelector(".modal .insert")?.disabled ?? null,
		/** What the surface really drew: cells, tiles or step rows. */
		counts: {
			cells: document.querySelectorAll(".modal .cell").length,
			tiles: document.querySelectorAll(".modal .tile").length,
			views: document.querySelectorAll(".modal .views .lens").length,
			steps: document.querySelectorAll(".modal .step").length,
			emoji_tabs: document.querySelectorAll(".modal .tabs button").length,
			close_buttons: document.querySelectorAll(".close").length,
		},
		history_window_line: document.querySelector(".modal .history .detail")?.textContent?.trim() ?? null,
		cancel: !!document.querySelector(".modal .acts .quiet"),
		// the pickers' own close controls, where the arm still draws one
		emoji_close: box(document.querySelector(".modal .bar .close")),
		media_close: box(document.querySelector(".modal .head button.icon[title=Close]")),
		history_back: box(document.querySelector(".modal .history .back")),
		// the pieces the corner rule is about
		bar: box(document.querySelector(".modal .bar")),
		bar_style: style_of(document.querySelector(".modal .bar")),
		bar_kids: kids_of(document.querySelector(".modal .bar")),
	}
	if (which === "history") {
		const guest = document.querySelector(".modal .history")
		r.guest = box(guest)
		r.guest_style = style_of(guest)
		r.head_kids = kids_of(document.querySelector(".modal .history > .head"))
	}
	return r
}

/** The runtime flip probe: the same page, the pointer flipped under it. */
window.__flip = () => {
	const head = document.querySelector(".modal > .picker > .head")
	return {
		pose: {
			coarse: matchMedia("(pointer: coarse)").matches,
			fine: matchMedia("(pointer: fine)").matches,
			hover: matchMedia("(hover: hover)").matches,
			touch_mq: matchMedia("(hover: none) and (pointer: coarse)").matches,
		},
		head: box(head),
		head_style: style_of(head),
		head_right: rd(head?.getBoundingClientRect().right ?? NaN),
		insert: box(document.querySelector(".modal .insert")),
		insert_right: rd(document.querySelector(".modal .insert")?.getBoundingClientRect().right ?? NaN),
		media_close: box(document.querySelector(".modal .head button.icon[title=Close]")),
		x: box(document.querySelector(".container > button.close")),
		overlay: !!document.querySelector(".modal .tiles"),
	}
}

/** One read of the desk plate's and the guest's own padding, side by side. */
window.__padding = (which) => {
	const panel = document.querySelector(SURFACE[which].panel)
	const guest = document.querySelector(which === "history" ? ".modal .history" : SURFACE[which].box)
	return {
		panel: box(panel),
		panel_style: style_of(panel),
		guest: box(guest),
		guest_style: style_of(guest),
		guest_rect_inside_panel: (() => {
			if (!panel || !guest) return null
			const p = panel.getBoundingClientRect()
			const g = guest.getBoundingClientRect()
			return {
				top: rd(g.top - p.top),
				right: rd(p.right - g.right),
				bottom: rd(p.bottom - g.bottom),
				left: rd(g.left - p.left),
			}
		})(),
		head: box(document.querySelector(SURFACE[which].head)),
		head_style: style_of(document.querySelector(SURFACE[which].head)),
	}
}

window.__errors_seen = () => globalThis.__errors ?? []

tick().then(() => {
	window.__ready = true
})
