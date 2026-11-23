<!--
	The lightbox. What the old details page got wrong is nameable: it opened
	as a form — the file subordinate to its metadata, half the screen a
	developer tool, and *two* viewers showing the same bytes. A viewer owes
	the opposite: the matter is the hero, the facts are on demand, and there
	is exactly one stage.

	So the picture is the room. The stage is black and full-bleed; the way
	out is one disc in its own corner, over the picture; ←/→ walks the grid
	you came from. The inspector (`Inspector.svelte`) is a black column
	beside it past 900px and, on a phone, a translucent sheet that rides up
	over the picture from wherever the scroll starts — the stage is sticky,
	the sheet is what moves. The whole room keeps its own dark palette
	whatever the page's theme: a viewer is black.

	A walk turns the picture and its facts together. The stage holds its
	old frame until the new one is warm; the inspector holds its old column
	until the new item's facts are gathered whole (`viewer.js`) *and* the
	stage has landed — then both turn in one frame. The grid's neighbours
	are gathered ahead, so the next walk finds its facts on the shelf.
-->
<script>
	import { onMount, onDestroy } from "svelte"
	import { kind_of } from "@utils/media"
	import { fetchE } from "@utils/network"
	import Takeover from "@comps/Takeover.svelte"
	import Media from "./Media.svelte"
	import Inspector from "./Inspector.svelte"
	import { drop_subject, publish_subject } from "@stores/subject"
	import { zoomable } from "./lens"
	import { editing_id$, db, actions, view_list$ } from "./store"
	import { Walker, off_picture, place_name } from "./viewer"
	import { chat_title } from "./chats"
	import { lanli, paced } from "./lanli"
	import {
		DOUBLE_MS,
		FIT,
		TAP_SLOP,
		clamp_view,
		key_view,
		pan_view,
		pinch_at,
		same,
		spread,
		toggle_view,
		wheel_view,
		zoom_at,
	} from "./zoom"

	/**
	 * **The berth this surface names** (`@comps/Takeover`, `docs/ui/chrome.md`):
	 * a takeover hands the machine a corner of its own, and only the surface
	 * knows which corner it leaves bare.
	 *
	 * On a desk that is the top-right (the owner's ruling, 2026-09-28), and it
	 * has to be said in two halves: the stage keeps one control in its own
	 * corner — the `✕` you have to hit — so the gear does not stand there. It
	 * stands 100px in from the window's corner, which is the inspector's black
	 * column beside the picture: a half-disc down from the top border, with the
	 * column's first line clear of it. On a phone the `✕` rides with the picture
	 * at the top and the sheet comes up from the bottom, so the house default —
	 * the bottom border, centred — is still the corner this screen leaves bare.
	 */
	const DESK = "(min-width: 900px)"
	let desk = globalThis.matchMedia?.(DESK).matches ?? false
	onMount(() => {
		const mq = globalThis.matchMedia?.(DESK)
		if (!mq) return
		// The berth is reactive, so a window dragged across the breakpoint moves
		// the machine with the layout it belongs to — never leaving it berthed on
		// a border the shape under it no longer has.
		const on_mq = (e) => (desk = e.matches)
		mq.addEventListener("change", on_mq)
		return () => mq.removeEventListener("change", on_mq)
	})
	$: berth = desk
		? { edge: "top", align: "end", off: 100 }
		: { edge: "bottom", align: "center" }

	/** A fixed id means someone embedded us; otherwise it's the grid's pick */
	export let id = undefined
	/** A hosted walk's own order — the ids the surface that opened us shows
	 *  (a chat message's media, `tavla`'s band). Absent: the grid's, which is
	 *  `$view_list$`. */
	export let list = undefined
	/** A hosted walk moved: the surface that opened us says which id is on by
	 *  handing us a new `id`. Absent: the grid's own pick moves. */
	export let on_walk = undefined
	/** A hosted close: the surface that opened us decides where that goes.
	 *  Absent: closing clears the grid's pick. */
	export let on_close = undefined
	$: _id = id || $editing_id$

	// Hold the last view while the next is in flight: a fresh subscription
	// starts undefined for a round-trip, and letting that unmount the whole
	// lightbox flickers every walk to a not-yet-fetched item. The stage
	// (Media's own gate) swaps only once the new view *and* its first paint
	// are ready; closing still clears. But not forever: an id that never
	// answers (just deleted, not yours) would pin the old item on stage for
	// good — give the reply a fair wait, then let go, and the lightbox closes.
	$: media$ = _id && db.subscribeTo(`media/${_id}`)
	$: view = media$ && $media$
	let media
	$: if (view) media = view
	$: if (!_id) media = undefined
	let hold
	$: {
		clearTimeout(hold)
		if (_id && media && media.id !== _id)
			hold = setTimeout(() => {
				if (media && media.id !== _id) media = undefined
			}, 5000)
	}
	$: kind = kind_of(media)

	// The doors the facts come through (`viewer.js`). The view is a
	// one-shot ask on the socket — the subscription above is what keeps the
	// one on show fresh; this is for gathering, and for the neighbours
	// ahead of a walk. The librarian's door goes through the one bucket
	// every view of that service shares (`lanli.js`): while it is refusing,
	// the ask isn't made at all, and the bundle says so.
	const doors = {
		view: (id) => db.send_promise({ resource: `media/${id}` }).then(([v]) => v),
		about: paced(lanli, (b3) =>
			fetchE("/kurji/about", { query: { b3 } }).then((r) => r.json())
		),
		spots: actions.media.spots_of,
		refs: actions.media.refs_of,
		title: actions.media.note_title,
		// A tavla claim's id is a conversation's, and its name is the drawer's
		// own row (`chats.js`, one lazy list read on tavla's socket).
		chat: chat_title,
	}
	/** A placed ref's name, for the row's fold — the same door `gather` used
	 *  for the four it names up front, and only asked when the fold opens. */
	const name_of = (place) => place_name(doors, place)

	// The walks — which item, which ask, the shelf, the neighbours ahead,
	// and the pacing a refusal buys — live in `viewer.js`'s `Walker`, so a
	// test can count them (`viewer.test.js`). The stage stays here.
	let shown
	const walker = new Walker(doors, { bucket: lanli, changed: () => (shown = walker.shown) })
	let landed_id
	let query = ""
	let pending = false
	let walk_id
	$: if (_id !== walk_id) walk(_id)
	function walk(id) {
		walk_id = id
		// The transform is the inspector's; a walk starts clean
		query = ""
		pending = false
		// …and so does the zoom: the view belongs to the picture on the stage,
		// and the next one arrives at fit
		zoom = FIT
		let_go()
		walker.walk(id)
	}
	function on_land(e) {
		landed_id = e.detail.id
		walker.land(e.detail.id)
	}
	// The picture has turned and its facts aren't in: the old column says
	// nothing about this picture, so it fades until they are. Rare — a cold
	// walk over a slow link; the shelf usually has them.
	$: stale = !!shown && landed_id === _id && shown.id !== _id

	// The one on show stays live: a `media/{id}` ping's fresh view lands in
	// place (a rename, a date, a share flip), and the librarian is asked
	// again so a told word lands without a reload. In place — never a turn.
	// The same object arriving again is not a change (`Walker.live` reads
	// identity), which is what keeps one walk to one `/kurji/about`.
	const live = (v) => walker.live(v)
	// The inspector's retry — and what a walked-to item's own asks use
	const relook = () => walker.relook()
	$: if (view) live(view)

	// **The viewer's subject while it is on show** (`docs/vidni.md` §7.12): kurji's
	// one stage is what the hand is looking at, so the shell's corner act presents
	// *this* picture — a video, a sound, a document, or a file the box cannot
	// read. A closed viewer withdraws its claim, and the page under it is the
	// subject again.
	$: if (shown)
		publish_subject("kurji-view", {
			record: media?.id ?? shown.id,
			kind,
			title: media?.name ?? shown.name ?? "",
		})
	$: if (!shown) drop_subject("kurji-view")

	// Walk without going back to the grid: a hosted `list` (a chat's album) is
	// the surface's own order, and its walk is told back to it; with no list
	// this is the grid, and a fixed `id` prop means someone embedded a single
	// record with nothing to walk.
	$: walk_list = list ?? $view_list$
	$: walker.list = walk_list
	$: idx = walk_list.indexOf(_id)
	$: can_walk = idx >= 0 && walk_list.length > 1 && (!!list || !id)
	function go(d) {
		const next = walk_list[idx + d]
		if (!next) return
		if (on_walk) on_walk(next)
		else $editing_id$ = next
	}
	const close = () => (on_close ? on_close() : ($editing_id$ = undefined))
	/**
	 * A click on the stage: the stage's own black, and the black *inside* the
	 * picture's box, are the frame — and the frame closes.
	 *
	 * The picture is `object-fit: contain`, so its element's box is the whole
	 * stage and the picture is painted smaller inside it: the letterbox an eye
	 * reads as the frame is the picture element's own hit area, and the
	 * `e.target === e.currentTarget` test alone leaves it dead — the one part
	 * of a lightbox a person clicks to dismiss it. `off_picture` asks where
	 * the picture really is (`viewer.js`).
	 *
	 * Only a picture gets that reading: a video's own controls live in the
	 * bottom of *its* box, so its whole box belongs to the player, and a
	 * document's cover is a button of its own (`Media.svelte`). Nor is every
	 * `<img>` on the stage the picture — an audio's waveform is one, sitting
	 * behind its transport — so the kind decides first (`lens.js::zoomable`).
	 */
	function on_stage(e) {
		// A click that follows a gesture is the gesture's own — a pan, a pinch, a
		// double tap — and never a press on the frame. A click on anything else
		// (the walk arrows, the `✕`) is still that control's own: the swallow is
		// consumed here either way, so a stale one can never eat a real press.
		if (swallow) {
			const on_picture = !!e.target.closest?.(".stage-media")
			swallow = false
			if (on_picture) return
		}
		if (e.target === e.currentTarget) return close()
		if (!zoomable(kind) || !(e.target instanceof HTMLImageElement)) return
		const box = e.target.getBoundingClientRect()
		if (off_picture(box, [e.target.naturalWidth, e.target.naturalHeight], { x: e.clientX, y: e.clientY }))
			close()
	}
	function on_key(e) {
		if (e.key === "Escape") {
			close()
			e.stopPropagation()
			return
		}
		// Arrows keep their meaning inside a field or a player's controls — and
		// a field is where a `+`, a `-` and a `0` are being *typed*
		const tag = document.activeElement?.tagName
		if (tag === "INPUT" || tag === "TEXTAREA" || tag === "VIDEO" || tag === "AUDIO") return
		// The picture takes a key before the walk does: `+`/`-` step, `0` is
		// fit, and an arrow *pans* a picture that is zoomed in. A key that
		// changes nothing is not claimed, so ←/→ at fit still turn the page.
		if (surface && can_zoom()) {
			const next = key_view(zoom, box_of(), natural_of(), e.key)
			if (next && !same(next, zoom)) {
				zoom = next
				e.preventDefault()
				e.stopPropagation()
				return
			}
		}
		if (!can_walk) return
		if (e.key === "ArrowLeft") go(-1)
		else if (e.key === "ArrowRight") go(1)
	}
	/**
	 * **A press that lands on a control is that control's** — one spelling for
	 * both gestures, because two lists drift and did: the swipe-to-walk road
	 * refused only `video, audio, button`, so a sideways drag on the video's
	 * scrub (`[role="slider"]`) or on the volume field both scrubbed and walked
	 * to the next record. `zoom.test.js` pins that both handlers read this one
	 * constant and neither carries a list of its own.
	 */
	const CONTROL = 'button, a, input, select, textarea, video, audio, [role="slider"]'
	// A swipe across the stage walks too — the phone has no arrow keys.
	// Judged at the lift, not while moving: mostly sideways and far enough.
	// Not starting on a control (`CONTROL`) — because a finger that lands on
	// one of those is pressing it, and a press must not also walk the page out
	// from under itself; and a second finger is a pinch, not a swipe.
	let touch
	function on_touch_start(e) {
		const t = e.touches[0]
		touch =
			e.touches.length === 1 && !e.target.closest?.(CONTROL)
				? { x: t.clientX, y: t.clientY }
				: undefined
	}
	function on_touch_end(e) {
		const from = touch
		touch = undefined
		// Zoomed in, a finger drag is a pan (the pointer road below), so it is
		// not a walk: the two gestures would otherwise both answer one drag
		if (!from || !can_walk || zoom.scale > 1) return
		const t = e.changedTouches[0]
		const dx = t.clientX - from.x
		const dy = t.clientY - from.y
		if (Math.abs(dx) < 48 || Math.abs(dx) < Math.abs(dy) * 1.5) return
		go(dx < 0 ? 1 : -1)
	}

	// ── the zoom ──────────────────────────────────────────────────────────
	// One state, owned here, with all of its arithmetic in `zoom.js`: a view
	// is `{scale, x, y}` where `scale: 1` is *fit* — the contain-fit
	// `off_picture` reads — and `x`/`y` is the picture's centre offset from
	// the stage's own centre in screen pixels. The element's whole transform is
	// therefore `translate(x, y) scale(scale)` about its middle, and every road
	// below (a point's zoom, a pinch, a wheel, a double tap, a key) is one call
	// into the module. Nothing else in this file knows the maths.
	let zoom = FIT
	/** The box the picture is painted into — the surface every gesture is
	 *  anchored on and clamped to (`box_of`, a `getBoundingClientRect`). An
	 *  empty one when there is no surface: every road into `zoom.js` is then a
	 *  no-op (`clamp_view` answers fit) instead of a throw in an event handler. */
	let surface
	const box_of = () => surface?.getBoundingClientRect() ?? { x: 0, y: 0, width: 0, height: 0 }
	const natural_of = () => {
		// An audio's waveform, a document's cover and an unknown's tile are
		// `<img>`s too, but they are not the picture: no natural size, so
		// `can_zoom` is false and every road into `zoom.js` (a pinch, a drag, a
		// wheel, a double tap, a key, a resize) is stillborn rather than
		// dragging a transport around (`lens.js::zoomable`).
		if (!zoomable(kind)) return [0, 0]
		const im = surface?.querySelector("img")
		return [im?.naturalWidth ?? 0, im?.naturalHeight ?? 0]
	}
	/** Only a *picture* zooms: its kind is one the stage paints as a picture,
	 *  and its pixels have landed (a record still in flight has no geometry to
	 *  zoom into at all). */
	const can_zoom = () => {
		const [w, h] = natural_of()
		return !!(w && h)
	}
	const r3 = (n) => Math.round(n * 1000) / 1000
	const set_zoom = (next) => {
		if (!next || same(next, zoom)) return
		// **The first frame that actually rescales** is the one that needs the
		// held raster: a pan paints the same pixels at the same size, so a hold
		// there would only cost the copy.
		if (gesturing && next.scale !== zoom.scale) hold_raster()
		zoom = next
	}
	$: zoom_style =
		zoom.scale === 1 && zoom.x === 0 && zoom.y === 0
			? undefined
			: `transform: translate(${r3(zoom.x)}px, ${r3(zoom.y)}px) scale(${r3(zoom.scale)})`
	/** The stage's box, in the `sizes` language: the layout's own width (the
	 *  inspector takes 340px past 900px) **times a rung**, and the browser
	 *  derives its source from that number × the screen's density.
	 *
	 *  **`ask_scale` is a high-water mark, not the live zoom — and that is the
	 *  whole trick.** `sizes` is not a hint the browser can take or leave: a
	 *  change to it re-selects the source, and re-selecting re-*decodes* the
	 *  picture even when the bytes are cached (measured on this record: a
	 *  75 ms frame, on the main thread). Driving it off `zoom.scale` directly
	 *  meant a rewrite on every integer crossing, an ask that fell back to a
	 *  smaller rung as you zoomed *out* (fetch + decode again for pixels already
	 *  on screen), and a stall in the middle of a pinch. So: it only ever
	 *  climbs, it **never climbs while a gesture is live** (`gesturing` below),
	 *  and the climb waits for the hand to let go. Zooming out changes nothing
	 *  at all; `IMAGE_LADDER`'s 4000 is the top of the climb. */
	let ask_scale = 1
	let ask_timer
	/** **A gesture is live** — fingers on the surface, or a wheel/gesture change
	 *  less than `HOLD_MS` old. Two readers: the ladder's climb below, which
	 *  must not re-select a source under a hand, and the raster hold (the block
	 *  after the pointers). */
	let gesturing = false
	const ask = (scale) => {
		if (gesturing) return
		const want = Math.ceil(scale)
		if (want <= ask_scale) return
		clearTimeout(ask_timer)
		ask_timer = setTimeout(() => (ask_scale = want), 250)
	}
	onDestroy(() => {
		clearTimeout(ask_timer)
		clearTimeout(hold_timer)
		// the stage is closed; it is not what the corner act knows any more
		drop_subject("kurji-view")
	})
	$: ask(zoom.scale)
	// A new picture starts the climb again: the last one's high-water mark is
	// its own, and carrying it over would ask the 4000 rung for a fresh, cold
	// record every time you walk away from a zoomed one
	let ask_for = null
	$: if (landed_id !== ask_for) (ask_for = landed_id), (ask_scale = 1)
	$: sizes_attr = `(min-width: 900px) calc((100vw - 340px) * ${ask_scale}), calc(100vw * ${ask_scale})`

	// **The pointers on the surface, and the two gestures they make.** One
	// pointer pans (`drag` remembers where it was let in and in which view),
	// two pinch (`pinch` remembers where the fingers were at the last frame —
	// the ratio is this frame's distance over that one's). The grip is
	// `setPointerCapture`, so a drag that leaves the surface keeps its pointer
	// instead of dropping it at the edge; `pointercancel`/`lostpointercapture`
	// end the gesture cleanly rather than leaving one stuck to the next lift.
	let pointers = new Map()
	let drag
	let pinch
	/** This gesture has *done* something — it is not a tap */
	let pulled = false
	/** The click that follows a gesture is the gesture's own: `on_stage` reads
	 *  this before it decides the frame was clicked to close */
	let swallow = false
	/** The last tap, for the double tap (`zoom.js`'s `DOUBLE_MS`) */
	let tap
	const fingers = () => spread(...[...pointers.values()])
	const let_go = () => {
		pointers.clear()
		drag = pinch = tap = undefined
		pulled = swallow = false
		end()
	}

	// ── the raster a gesture holds ──────────────────────────────────────────
	// **Why the picture is a canvas while the hand is on it.** An `<img>` under
	// a growing transform is re-rasterised by the engine at each new painted
	// size, and Gecko does it *synchronously inside the paint*: measured on
	// this record (3072×4080, the 2000 rung, a 940×814 stage), `Image Paint`
	// held the main thread for 100–120 ms the moment the painted size crossed
	// one of the engine's resample steps — the ×2 crossing is the owner's
	// 1.9–2.2 band, and it is symmetric, because the step is a property of the
	// painted size and not of the direction. A `will-change`/`translateZ(0)`
	// layer of the picture's own changes nothing: the decode is demanded by the
	// display list, not by the layer.
	//
	// A **canvas copy** is a texture: the same transform scales it for free.
	// One `drawImage` at the rung's own pixel size is a copy (~8 ms on the 2000
	// rung), not a resample — measured, the resample is what costs (drawing at
	// the *painted* size is the same 100 ms the engine spends). So a gesture
	// draws the canvas, the picture's own layer is hidden, and the engine's
	// sharp pass runs once, when the hand lets go — the trade a map makes.
	let held
	let holding = false
	/** A wheel burst has no `pointerup`: it ends this long after its last notch */
	const HOLD_MS = 250
	let hold_timer

	/** The picture's `<img>`, or `undefined` when nothing is zoomable */
	const raster = () => (can_zoom() ? surface?.querySelector("img") : undefined)

	/** The candidate's own pixel width: its `w` descriptor (`srcset` spells
	 *  relative URLs, `currentSrc` an absolute one), else the bitmap's own. */
	const rung_px = (im) => {
		const src = im.currentSrc
		const hit = (im.getAttribute("srcset") || "")
			.split(",")
			.map((part) => part.trim().split(/\s+/))
			.find(([url]) => url && new URL(url, location.href).href === src)
		return Number((hit?.[1] ?? "").replace("w", "")) || im.naturalWidth
	}

	/** Copy the picture into the canvas at the rung's own pixels, and hide the
	 *  `<img>` behind it. A hold that is already up is left alone: the picture
	 *  cannot move under a gesture except by the transform. */
	const hold_raster = () => {
		const im = raster()
		if (!im?.naturalWidth || holding || !held) return
		const w = rung_px(im)
		const h = Math.round(w * (im.naturalHeight / im.naturalWidth))
		if (held.width !== w || held.height !== h) {
			held.width = w
			held.height = h
		}
		held.getContext("2d")?.drawImage(im, 0, 0, w, h)
		im.style.visibility = "hidden"
		holding = true
	}

	const drop_raster = () => {
		clearTimeout(hold_timer)
		if (!holding) return
		holding = false
		raster()?.style.removeProperty("visibility")
		// The pixels belong to the gesture that asked for them: at rest the
		// `<img>` is the picture again, and 16–50 MB is not worth keeping for
		// a pinch nobody has started.
		held.width = 1
		held.height = 1
	}

	const begin = () => {
		gesturing = true
	}
	const end = () => {
		if (!gesturing) return
		gesturing = false
		drop_raster()
		ask(zoom.scale)
	}
	/** A wheel's own end: no `pointerup` will come for a trackpad pinch */
	const end_later = () => {
		begin()
		clearTimeout(hold_timer)
		hold_timer = setTimeout(end, HOLD_MS)
	}

	function on_pointer_down(e) {
		// A right-click is a context menu's, and a control inside the picture
		// keeps its own hand (a player's bar, a document's cover button, the
		// video's scrub): the same `CONTROL` the swipe road reads
		if (e.pointerType === "mouse" && e.button !== 0) return
		if (e.target.closest?.(CONTROL)) return
		if (!can_zoom()) return
		swallow = false
		begin()
		pointers.set(e.pointerId, { x: e.clientX, y: e.clientY })
		try {
			surface.setPointerCapture(e.pointerId)
		} catch {}
		if (pointers.size === 1) {
			pulled = false
			drag = { view: zoom, x: e.clientX, y: e.clientY }
			pinch = undefined
		} else if (pointers.size === 2) {
			// The second finger: this is a pinch from here, and its first
			// frame is where the two of them are now
			pinch = fingers()
			drag = undefined
		}
	}

	function on_pointer_move(e) {
		if (!pointers.has(e.pointerId)) return
		pointers.set(e.pointerId, { x: e.clientX, y: e.clientY })
		const box = box_of()
		const natural = natural_of()
		if (pointers.size > 1) {
			const now = fingers()
			if (!pinch) return void (pinch = now)
			set_zoom(pinch_at(zoom, box, natural, pinch, now))
			pinch = now
			pulled = true
			swallow = true
			e.preventDefault()
			return
		}
		if (!drag) return
		const far = Math.hypot(e.clientX - drag.x, e.clientY - drag.y)
		// A hand that has not wandered is still a tap, and a tap is a double
		// tap's first half — the pan starts only once it means it
		if (far <= TAP_SLOP && !pulled) return
		pulled = true
		swallow = true
		e.preventDefault()
		set_zoom(pan_view(drag.view, box, natural, e.clientX - drag.x, e.clientY - drag.y))
	}

	/** This pointer is gone — a lift, a `pointercancel`, a lost grip. The
	 *  gesture ends, or the finger left keeps its grip as a pan from here. */
	function drop_pointer(id) {
		pointers.delete(id)
		if (!pointers.size) {
			drag = pinch = undefined
			end()
			return pulled
		}
		pinch = undefined
		const [only] = pointers.keys()
		const p = pointers.get(only)
		drag = { view: zoom, x: p.x, y: p.y }
		return true
	}

	function on_pointer_up(e) {
		if (!pointers.has(e.pointerId)) return
		const gesture = drop_pointer(e.pointerId)
		if (gesture) return void (swallow = true)
		if (!swallow) on_tap(e)
	}

	/** A cancelled gesture is never a press: it ends, and the click the engine
	 *  may still send behind it is swallowed. */
	function on_pointer_cancel(e) {
		if (!pointers.has(e.pointerId)) return
		if (drop_pointer(e.pointerId)) swallow = true
	}

	/** Two taps in the same place: fit ↔ the ceiling, anchored where the finger
	 *  went down (`zoom.js`). Two *clicks* are the same two taps — a mouse's
	 *  double-click and a thumb's double-tap are one road, judged by timing. */
	function on_tap(e) {
		const at = { x: e.clientX, y: e.clientY }
		const now = e.timeStamp || Date.now()
		const near = tap && now - tap.t <= DOUBLE_MS && Math.hypot(at.x - tap.x, at.y - tap.y) <= 2 * TAP_SLOP
		if (!near) {
			tap = { ...at, t: now }
			return
		}
		tap = undefined
		// The toggle moves the picture under the point: the click that follows
		// belongs to the double tap, never to the frame
		swallow = true
		set_zoom(toggle_view(zoom, box_of(), natural_of(), at))
	}

	/**
	 * **A press on a picture is the picture's, not the browser's.** An `<img>`
	 * is draggable by default, and a mouse press that moves ~5px starts the
	 * engine's own native drag: the pointer road then hears nothing more (the
	 * pointer is cancelled out from under it) and a pan stalls a few pixels in
	 * — measured, not guessed: the pixels lane's `kurji-zoom` drag moved the
	 * picture 20px of the 100 it drove. Cancelling the drag is the one road
	 * every engine answers.
	 */
	function on_drag(e) {
		e.preventDefault()
	}

	/** **The wheel.** Non-passive, so the page never scrolls under a zoom, and
	 *  `preventDefault` is what makes that true. A plain wheel is a notch at a
	 *  time; a trackpad's own pinch arrives here as `ctrlKey: true` on a Mac or
	 *  a Windows precision touchpad and is finer (`zoom.js`). */
	function on_wheel(e) {
		if (!can_zoom()) return
		e.preventDefault()
		end_later()
		set_zoom(wheel_view(zoom, box_of(), natural_of(), e))
	}

	/** **The belt to `touch-action`'s braces.** iOS Safari (and engines older
	 *  than `touch-action`) will take a two-finger gesture for the *page* — its
	 *  own pinch zoom — unless a `touchmove` says otherwise, and a listener
	 *  that must say so has to be registered **non-passive** to be allowed to.
	 *  One finger only matters once the picture is zoomed in, where the drag
	 *  is the pan and not the lightbox's scroll. */
	function on_touch_move(e) {
		if (e.touches.length > 1 || zoom.scale > 1) e.preventDefault()
	}

	onMount(() => {
		// A stage that changes size under a zoom — a window dragged, a phone
		// turned, the lightbox closing — re-clamps: `zoom.js` decides what is
		// legal, and a resize is one more road into a view nobody proposed.
		const on_resize = () => set_zoom(clamp_view(zoom, box_of(), natural_of()))
		addEventListener("resize", on_resize)
		return () => removeEventListener("resize", on_resize)
	})

	onMount(() => {
		// **Safari desktop's own pinch**: `gesturestart`/`gesturechange`/
		// `gestureend`, non-standard and fired by no other engine (some
		// trackpads speak these and never a `ctrl+wheel`). Feature-detected, so
		// a browser that does not know them pays nothing and a handler that
		// never fires reads as no handler. `gesturechange`'s `scale` is
		// cumulative from the gesture's start, so the view it multiplies is the
		// one saved at `gesturestart`.
		if (!("ongesturestart" in globalThis)) return
		let from
		const start = (e) => {
			if (!can_zoom()) return
			begin()
			from = { view: zoom, x: e.clientX, y: e.clientY }
		}
		const change = (e) => {
			// A gesture whose surface went away under it (the lightbox closed
			// mid-pinch) has nothing to zoom: it ends rather than throwing
			if (!from || !can_zoom()) return
			e.preventDefault()
			set_zoom(zoom_at(from.view, box_of(), natural_of(), { x: e.clientX, y: e.clientY }, e.scale))
		}
		const finish = () => {
			from = undefined
			end()
		}
		addEventListener("gesturestart", start)
		addEventListener("gesturechange", change)
		addEventListener("gestureend", finish)
		return () => {
			removeEventListener("gesturestart", start)
			removeEventListener("gesturechange", change)
			removeEventListener("gestureend", finish)
		}
	})
</script>

<svelte:window on:keydown={on_key} />

{#if media}
	<!-- This is the screen while it is up, so the machine takes a berth
	     (docs/ui/chrome.md) — a close you have to hit can't share a corner with
	     a gear. It stays on screen there: names are typed in the inspector,
	     shares land from in here, and a save with nothing to show for it is the
	     thing the berth exists to avoid. Where it stands is `berth`, above. -->
	<Takeover {...berth} />
	<div class="lightbox">
		<div
			class="stage"
			on:click={on_stage}
			on:touchstart|passive={on_touch_start}
			on:touchend={on_touch_end}
			on:touchcancel={() => (touch = undefined)}
		>
			<div
				class="stage-media"
				data-vt-stage
				bind:this={surface}
				on:pointerdown={on_pointer_down}
				on:pointermove={on_pointer_move}
				on:pointerup={on_pointer_up}
				on:pointercancel={on_pointer_cancel}
				on:lostpointercapture={on_pointer_cancel}
				on:wheel|nonpassive={on_wheel}
				on:touchmove|nonpassive={on_touch_move}
				on:dragstart={on_drag}
			>
				<!-- The picture's own layer: `zoom.js`'s view as one transform about
				     the middle. The picture *and* whatever sits on it — the badges, a
				     document's cover button — scale together, which is what an eye
				     expects of a frame looked at closely. -->
				<div class="zoom" style={zoom_style}>
					<!-- Scrub previews only here: minting a storyboard sheet is a
					     transform, so it needs an account — the owner builds it by
					     watching, exactly like a crop. `sizes` mirrors the layout
					     (the inspector takes 340px past 900px) times the zoom: it's what lets the
					     browser take the 1000 rung off the stage's srcset when that's
					     all this screen actually needs.

					     **A sound's face here is the ring.** The stage used to give an
					     audio the same baked waveform PNG the tile did; the viewer is the
					     one place a sound has room to be a *shape* — its buckets round a
					     dial, the transport in the hollow (`@comps/Waveform`, and
					     `@comps/Player`'s `pose="ring"`). Only the audio branch reads it. -->
					<Media
						{media}
						{query}
						sizes={sizes_attr}
						scrub
						face="ring"
						grid={kind === "unknown"}
						on:land={on_land}
					/>
					<!-- The gesture's raster: the picture copied at the rung's own
					     pixels, shown only while a hand is on it (see `hold_raster`). -->
					<canvas class="held" class:shown={holding} bind:this={held} aria-hidden="true"
					></canvas>
				</div>
			</div>
			{#if can_walk}
				<button class="walk prev" title="Previous (←)" disabled={idx <= 0} on:click={() => go(-1)}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
				</button>
				<button
					class="walk next"
					title="Next (→)"
					disabled={idx >= walk_list.length - 1}
					on:click={() => go(1)}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 5l7 7-7 7" /></svg>
				</button>
			{/if}
			{#if pending}
				<span class="applying">Applying…</span>
			{/if}

			<!-- **The record's own subject** (`docs/vidni.md` §7.12): this viewer *is*
			     the record's surface, so it publishes what it shows while it is up and
			     the shell's corner act presents it. There is no per-item button any
			     more — the owner's answer 4 (*"yes definitely"*). -->

			<!-- Last, so it paints over the picture — and it outlives the phone's
			     sheet, which rides up over the stage after it -->
			<button class="close" title="Close (Esc)" on:click={close}>✕</button>
		</div>

		<!-- Fresh per item, turned in step with the stage -->
		{#key shown?.id}
			{#if shown}
				<Inspector
					item={shown}
					id={_id}
					{stale}
					{name_of}
					bind:query
					bind:pending
					{relook}
					on:close={close}
				/>
			{/if}
		{/key}

	</div>
{/if}

<style>
	/* The room: black, with its own dark palette so the house's controls
	   read on it in either theme. The two numbers the parts share. */
	.lightbox {
		position: fixed;
		inset: 0;
		/* The ladder's room level (`--z-room`, `water.css`): a takeover that
		   replaces the island. It said 2, which is under a menu and under the
		   reveal tooltip in the room beside it — a stale menu painted on the
		   picture. */
		z-index: var(--z-room);
		--peek: 128px;
		color-scheme: dark;
		--background-body: #000;
		--background: oklch(0.2 var(--c-bg) var(--h));
		--background-alt: oklch(0.17 var(--c-bg) var(--h));
		--text-main: oklch(0.88 calc(var(--c-bg) * 0.5) var(--h));
		--text-bright: #fff;
		--text-muted: oklch(0.66 var(--c-bg) var(--h));
		--links: oklch(0.76 var(--c-acc) var(--h));
		--focus: oklch(0.68 var(--c-acc) var(--h) / 0.67);
		--border: oklch(0.3 var(--c-bg) var(--h));
		--code: oklch(0.8 var(--c-acc) var(--h));
		--button-base: oklch(0.28 var(--c-btn) var(--h));
		--button-hover: oklch(0.35 var(--c-btn) var(--h));
		--form-placeholder: oklch(0.55 var(--c-bg) var(--h));
		--form-text: oklch(0.95 calc(var(--c-bg) * 0.3) var(--h));
		--scrollbar-thumb: oklch(0.3 var(--c-bg) var(--h));
		--tone-ok: oklch(0.72 0.15 150);
		--tone-bad: oklch(0.72 0.15 25);
		color: var(--text-main);
		background: #000;
	}
	/* Beside: the stage takes the width the inspector leaves */
	@media (min-width: 900px) {
		.lightbox {
			display: grid;
			grid-template-columns: minmax(0, 1fr) 340px;
			grid-template-rows: minmax(0, 1fr);
		}
	}
	.stage {
		position: relative;
		display: grid;
		grid-template-rows: minmax(0, 1fr);
		min-height: 0;
		background: #000;
	}
	.stage-media {
		position: relative;
		display: grid;
		grid-template-rows: minmax(0, 1fr);
		min-height: 0;
		/* The stage is black; a placeholder here keys off that, not the page */
		--place-bg: #000;
		--place-fg: #9a9a9a;
		/* **The gesture surface.** `touch-action: none` is what keeps a phone's
		   own browser from taking the gesture for itself — iOS Safari's page
		   zoom, Chrome's double-tap zoom — and what lets the pointer road below
		   see moves instead of a `pointercancel` at the first drag. It is the
		   whole surface on purpose: a finger on the picture is a finger on the
		   picture. The lightbox's own scroll (the inspector sheet riding up
		   over it on a phone) is still reached from the sheet's `--peek`
		   beneath, which is not this element. */
		touch-action: none;
		/* **The picture is clipped to the stage, and that is not decoration.**
		   A panned, zoomed picture is a `transform` on the `.zoom` layer, and a
		   transform still counts toward the scrollable overflow of every
		   ancestor that doesn't clip — so the picture used to push the room's
		   scroll box wider than the screen. The lightbox scrolls itself on a
		   phone (`overflow-y: auto`), and a box with one axis auto computes the
		   other to auto too, so the room became scrollable sideways: a drag on
		   the inspector sheet scrolled the whole lightbox, shoving the stage —
		   and the ✕ in its corner — off to the left. `clip`, not `hidden`: no
		   scroll container, just an edge. */
		overflow: clip;
	}
	/* The picture's own layer: `zoom.js`'s view as one transform about the
	   middle — `translate` then `scale`, so the centre moves by exactly x/y
	   screen pixels, which is the geometry the module's maths is written in. */
	.zoom {
		position: absolute;
		inset: 0;
		transform-origin: 50% 50%;
		will-change: transform;
	}
	/* The gesture's held raster: the picture's own box and fit, so the two are
	   one picture — the canvas is a copy of the `<img>`, not a second layout. */
	.held {
		display: none;
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: contain;
		pointer-events: none;
	}
	.held.shown {
		display: block;
	}

	/* Under: the room scrolls, the stage sticks, the sheet after it rides
	   up over the picture — from a finger on the picture or on the sheet,
	   it's the same scroll */
	@media (max-width: 899px) {
		.lightbox {
			overflow-y: auto;
			overscroll-behavior: contain;
		}
		.stage {
			position: sticky;
			top: 0;
			height: calc(100vh - var(--peek));
			height: calc(100dvh - var(--peek));
		}
	}
	/* The stage's controls — the walk's two arrows and the way out — are one
	   mark: white ink on a dark disc, so a glyph reads over a black picture and
	   a white one alike, quiet until the hand or the focus ring is on it. Never
	   hidden: a thumb has no hover to find a control with. */
	.walk,
	.close {
		position: absolute;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 44px;
		height: 44px;
		margin: 0;
		padding: 0;
		color: #fff;
		background: #0008;
		border: none;
		border-radius: 50%;
		opacity: 0.7;
		cursor: pointer;
	}
	/* The way out sits in the stage's own corner, its inset the walk arrows' own
	   — so it costs no band and moves nothing, and a letterboxed picture leaves
	   the corner black under it (a picture that fills the stage has the disc's
	   own dark scrim to read against). `z-index` keeps it over the sheet that
	   rides up across the stage on a phone, which is what the last-mounted
	   header used to do. */
	.close {
		top: 12px;
		right: 12px;
		/* A local lift, inside the stage (`--z-lift`): over the sheet that
		   rides up across it on a phone, never a level of its own. */
		z-index: var(--z-lift);
		font-size: 1.2em;
		line-height: 1;
	}
	/* **The record's own subject** is `@stores/subject`'s, not a button here:
	   the corner act presents what the viewer shows (`docs/vidni.md` §7.12). */

	.walk {
		top: 50%;
		transform: translateY(-50%);
	}	.walk svg {
		width: 24px;
		height: 24px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2.2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.walk:hover:not(:disabled),
	.close:hover,
	.close:focus-visible {
		opacity: 1;
		background: #000c;
	}
	.walk:disabled {
		opacity: 0.2;
		cursor: default;
	}
	.walk.prev {
		left: 12px;
	}
	.walk.next {
		right: 12px;
	}
	.applying {
		position: absolute;
		left: 50%;
		bottom: 12px;
		transform: translateX(-50%);
		padding: 2px 10px;
		font-size: 0.85em;
		color: #fff;
		background: #000a;
		border-radius: 999px;
		pointer-events: none;
	}
</style>
