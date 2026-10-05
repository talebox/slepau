/**
 * The tab's half of the chat's notifications (`docs/tavla.md` §6): the title's
 * count, a dot on the favicon, and — where the browser allows one, the person
 * has asked, and nobody is looking — a Web Notification. The budget itself —
 * what is worth saying, when, and to whom — is `lib/notices.js`; this is only
 * the voice. Whether the person wants that voice is the one deliberate ask
 * (`@stores/alerts`), reached from the device's own settings.
 *
 * Three deliberate refusals, all of them `docs/notifications.md`'s:
 *
 *   - **No phone.** A phone browser is not the target here: the dev lane
 *     serves this over plain HTTP, where a LAN IP or a hostname is not a
 *     secure context, and Android Chrome's `Notification` constructor throws
 *     outside a service worker. So the tab's voice is a desktop browser's
 *     `new Notification(title, { tag })` and nothing more; on a phone the
 *     voice is the app's (`notify.rs`), and inside the app this tab has no
 *     voice at all (below). A failure says nothing, ever.
 *   - **No icon fetching.** The dot is drawn, not composited over the app's
 *     icon: an `<img>` load is a race the first notification would lose, and
 *     a favicon that arrives late is worse than one that is plain.
 *   - **No bubble in front.** The budget already refuses to speak while the
 *     person is looking (`notices.js`), and this refuses too — a hidden check
 *     in one more place is one fewer way for the two to disagree.
 *
 * It speaks in the *island's* own tab: inside the app there is no tab (and
 * `notify.rs` is the voice), so store.js does not build one at all.
 */
import { speaks } from "../../../common/stores/alerts.js"

/** The size a tab's favicon wants to be. Nothing reads more than 64. */
const DOT_SIZE = 64

/** The palette token the dot wears: the accent, so it tilts with the island
 *  like everything else (`water.css`). Read off the DOM, never a hex here. */
const DOT_COLOR = "--links"

/** A count that did not change writes nothing — one reading of the rule for
 *  both voices: the tab's own `badge` and the budget's injected `speak`. */
export function counted(badge = () => {}) {
	let drawn = null
	return (count) => {
		const n = Number.isFinite(count) ? Math.max(0, Math.trunc(count)) : 0
		if (n === drawn) return
		drawn = n
		badge(n)
	}
}

/**
 * The tab's voice. `open(id)` is what a click does — the store hands in
 * `switch_chat`, so a click on a bubble lands in the room it named; a bubble
 * about several rooms only brings the tab forward.
 */
export function create_tab({
	open = () => {},
	doc = globalThis.document,
	win = globalThis,
} = {}) {
	/** The page's own title, before a count ever touched it. */
	let base = null
	/** Our icon link, while a dot stands. */
	let link = null
	/** The bubble currently up. */
	let bubble = null

	/** A resolved colour for a palette token. Custom properties are not
	 *  substituted by `getPropertyValue` — the token has to be *used* before the
	 *  engine will resolve it into a colour the canvas can take. */
	function colour(token) {
		if (!doc?.body || !win.getComputedStyle) return ""
		const probe = doc.createElement("span")
		probe.style.cssText = `position:absolute;width:0;height:0;color:var(${token})`
		doc.body.appendChild(probe)
		const said = win.getComputedStyle(probe).color || ""
		probe.remove()
		return said
	}

	/** The dot itself: one disc, drawn once per count change. */
	function dot_png() {
		const canvas = doc?.createElement?.("canvas")
		const ctx = canvas?.getContext?.("2d")
		if (!ctx) return ""
		canvas.width = canvas.height = DOT_SIZE
		ctx.fillStyle = colour(DOT_COLOR) || "#526980"
		ctx.beginPath()
		ctx.arc(DOT_SIZE / 2, DOT_SIZE / 2, DOT_SIZE * 0.34, 0, Math.PI * 2)
		ctx.fill()
		return canvas.toDataURL("image/png")
	}

	/** Last in `<head>`, so it wins the "most appropriate icon" pick. */
	function wear(on) {
		if (!doc?.head) return
		// A canvas this page cannot draw on (an ancient webview) is no dot at
		// all — never a link pointing at an empty href, which reads as a broken
		// icon.
		const png = on ? dot_png() : ""
		if (!png) {
			link?.remove?.()
			link = null
			return
		}
		if (!link) {
			link = doc.createElement("link")
			link.rel = "icon"
			link.type = "image/png"
			doc.head.appendChild(link)
		}
		link.href = png
	}

	const badge = counted((n) => {
		if (base === null) base = doc?.title ?? ""
		if (doc) doc.title = n > 0 ? `(${n}) ${base}` : base
		wear(n > 0)
	})

	function show({ tag, title, chat }) {
		// Where the browser allows it, the person asked for it (`@stores/alerts`),
		// and the tab is hidden — the budget said the person is not looking, and
		// this is the other half of the same sentence. A browser that never
		// granted, or a device that never asked, says nothing at all.
		const Note = win?.Notification
		if (!Note || !speaks(Note) || !doc?.hidden) return
		close()
		bubble = new Note(title, { tag })
		bubble.onclick = () => {
			win.focus?.()
			open(chat)
			close()
		}
	}

	function close() {
		bubble?.close?.()
		bubble = null
	}

	return { badge, show, close }
}
