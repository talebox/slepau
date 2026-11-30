<script>
	/**
	 * **The composer's tray, as the media** — a strip of square tiles that owns
	 * the composer's own width, one tap from the thing it shows.
	 *
	 * The owner's report of the old chip row (2026-11-03) is this file's rule:
	 * *there's a LOT of wasted space to the left AND literally the names are
	 * taking up MORE space than the media itself, the media isn't speaking the
	 * names are*. A chip said `Mudvayne - Dig.flac` in a pill and spent the row
	 * on the word; it could not show what it held, and six of them were a right-
	 * aligned column of text with a dead half-row to their left. So the **tile
	 * is the media and the name is its whisper** (`chip_label`, small and
	 * ellipsised over the tile's foot, the raw name in the tile's `title`), and
	 * the strip starts at the composer's own left edge:
	 *
	 *   - **a picture is its thumbnail, a video its `ss=1` poster** (kurji's
	 *     gallery key and `@utils/media::poster_at`) — nothing drawn over either:
	 *   - **a sound is its waveform** — `@stores/peaks` + `@comps/Waveform`,
	 *     drawn as the tile's own face over the sound's family hue
	 *     (`apps/kurji/file_icons.js`, audio 265), not a square with a name in
	 *     it. A cold record draws the flat hairline `Waveform` promises (a face
	 *     with no numbers is still a face);
	 *   - **anything else is its family's glyph and hue** (`doc_face`), the same
	 *     pair kurji's library tiles and the band's cards wear.
	 *
	 * **The tile is a door**, and the door is the chat's own: `lib/gallery.js`
	 * opens kurji's stage over the chat with **the tray itself as the walk** —
	 * every record it holds, in tray order, whatever the kind (a picture, a
	 * video, a sound's ring, a document's first page, a file's card) — grown out
	 * of the tile by `@utils/expand` except where there is no picture to carry: a
	 * sound opens plainly, the owner's own ruling for the band's strip.
	 *
	 * **No control is drawn on a tile** (owner, 2026-11-02: *lets not have any
	 * kind of play button in the draft media section*). The tray had a play disc
	 * in the corner of a sound so the take could be heard without opening it,
	 * and a play mark over a video's poster; two meanings on one box — a corner
	 * that plays, a face that opens — read as a target too small to find and a
	 * tile that does two things. What a sound gets is its face: the wave is the
	 * picture, a tap opens the record in the stage and the stage plays it. Only
	 * the ✕ is a control, and only where the tray is editable.
	 *
	 * **A tile whose picture the box can't serve drops the picture and keeps its
	 * name.** A *cold* thumbnail is answered `202` while the box builds it, and
	 * an `<img>` sees that as a plain failure — the same `error` as "there is no
	 * such thumbnail". So the tile asks the door *why* (`@utils/derives`): while
	 * it builds, the tile keeps its shape with the tray's own spinner; a real
	 * `204` drops the picture; and only the bytes landing put one back. **The
	 * spinner is not the upload** — the batch's own `Upload` card in the
	 * notification stack carries that, count and byte lanes and all
	 * (`common/comps/Upload.svelte`); it is only the box building a thumbnail
	 * after a landing. A file still going up has no record: it is a dimmed tile
	 * with its family's glyph, no door, and no spinner, because the card is
	 * already saying what it is doing.
	 *
	 * **Order is the message's.** Attachments carry an order (`create_tray`'s
	 * list is the order the files go out in), so a drag re-orders the tray
	 * itself — pointer and touch, lifted under the hand with a gap opened where
	 * it will land — and a focused tile moves with **←/→**, which also brings the
	 * tile back into view. The store's change is what the composer saves a draft
	 * from (`lib/draft.js`), so a re-order survives a chat switch and a reload
	 * like the rest of the tray. Removing stays one tap: the ✕ on the tile's own
	 * corner.
	 *
	 * **A drag and a scroll share one row** (owner, 2026-11-05, after the tray
	 * became a single scrolling strip: *drag and drop now are compromised … do it
	 * properly*). The one-row tray broke three things about the drag, and each of
	 * them is a rule here:
	 *
	 *   - **The boxes are read live.** The old drag kept every other tile's
	 *     `getBoundingClientRect` from the `pointerdown` and scanned that. In a
	 *     strip that scrolls under the hand the snapshot goes stale the moment the
	 *     row moves — by the end of a long drag, most of a strip away — so `boxes`
	 *     is asked again on every move and every frame, and the gap is
	 *     `drop_slot`'s answer against the tiles where they *are*.
	 *   - **The row runs at its edges.** A hand inside `TRAY_EDGE` px of the row's
	 *     left or right edge scrolls it, ramped by `autoscroll_dx` (a px inside the
	 *     band is a crawl, the edge is `TRAY_SCROLL` per frame), frame by frame
	 *     against the frame's own `dt`, re-deciding the gap under the hand as the
	 *     tiles pass. A lifted tile is `position: fixed`, so it stays under the
	 *     hand while the rope of tiles runs beneath it: that is how the first
	 *     attachment is carried to the twenty-first, which no hand can see.
	 *   - **A finger sweeps, a hold carries.** Both of a thumb's sideways gestures
	 *     on this row are the same gesture until something divides them, and the
	 *     division is the *hold* (`TRAY_HOLD`): a sweep of a tile scrolls the row —
	 *     in this component, 1:1 under the finger, with the sweep's own momentum on
	 *     release — and a finger that holds the tile still for a moment has picked
	 *     it up. `touch-action: pan-y` leaves the horizontal axis to the tray and
	 *     the vertical one to the page, so a swipe up or down on a tile is still the
	 *     chat's. A mouse needs neither: its press-and-move is the drag at
	 *     `TRAY_GRAB` px and its scroll is the wheel.
	 *
	 * **Every way a press ends settles everything** — `pointerup`, `pointercancel`
	 * (a committed move is refused: the browser took the gesture), and the
	 * component going away (`onDestroy`) all come through `settle`, which clears the
	 * hold's timer, gives the pointer back and stops the frame loop. Nothing here
	 * is on a clock while the tray is idle.
	 *
	 * **The hand's own numbers, and why the drag was broken.** The owner's
	 * report of 2026-11-04 — *it isn't really letting me move images around, the
	 * play and remove buttons are too tiny* — was two bugs. The controls were a
	 * 1.15rem and a 1.7rem disc that were also their own hit areas
	 * (`lib/attach.js::TRAY_HIT` is the answer: a 44 px box with a smaller disc
	 * drawn inside it). And the drag never started in Firefox, because an
	 * `<img>` is **natively draggable in Gecko**: a mousedown-and-move on the
	 * tile began the browser's own image drag — `dragstart`, then
	 * `pointercancel` — and the pointer stream the tile was riding was gone
	 * (measured in Firefox 157 on the harness page; the `pointermove`s stop
	 * dead). So the picture says `draggable="false"`, the tile refuses a
	 * `dragstart` outright, and the pointer is captured only once `TRAY_GRAB` px
	 * of travel have made the press a drag — a tap (and a finger's wobble) still
	 * opens the tile or plays the sound. (The fix is *not* a `user-select`
	 * blanket: this house keeps the browser's selection, `acts.test.js`.)
	 *
	 * **What the strip took from WhatsApp's preview** (the owner's reference):
	 * the big round controls with room around them, the ✕ standing off the
	 * picture's corner at the clip's own top-left, and a number on each item —
	 * the picker's counted selections, borrowed for the one thing this tray has
	 * that a picker does not: a **sequence a drag can change**. The number is the
	 * tile's place in the order, and while a tile is held it reads the order the
	 * strip *would* have if the hand let go (`placement`), so the gap is said in
	 * numbers too. What was refused: the clip's full-screen single-preview (a
	 * chat footer is not a picker — the conversation stays on screen and the
	 * picture's own stage is one tap away through kurji), its editor toolbar
	 * (this tray has no crop, no doodle and no caption of its own), and its
	 * chrome. *One attachment owns a big surface* survives here as the tile
	 * under the hand: it leaves the flow, grows and casts the only shadow on the
	 * row.
	 *
	 * **One row, always** (owner, 2026-11-02, a phone holding twenty-one files:
	 * the tray wrapped to seven rows and pushed the conversation and the input
	 * off the screen — *a very simple to catch bug … shameful really*). The
	 * strip scrolls sideways instead of wrapping, so its height is one tile
	 * whatever the tray holds; tiles grow into a row that has room and never
	 * shrink out of one (a shrinking tile is what turned the wrap into a grid of
	 * stamps).
	 *
	 * **No frame around a tile, and the corner is where a tile's marks live**
	 * (owner, 2026-11-05: *remove those borders around the items* and *make the X
	 * button part of the corner not a separate floating circle inside* … *same
	 * with the sequence number … part of the corner itself*). The hairline that
	 * boxed every tile went — a picture already has an edge — and the ✕ became an
	 * ink ear cut from the tile's top-left corner (44 px of target, unchanged,
	 * `--tray-hit`) with the sequence number's own fainter ear in the top-right,
	 * the digit smaller than the ✕ because a reading is quieter than a control.
	 *
	 * **Both wearers are this one component.** The composer's tray (`editable`:
	 * ✕ and re-order) and the edit box, where the files stay with the message
	 * being edited — the same tiles, the same door, no ✕ and no drag, because a
	 * message's attachment order was sent and is not the editor's to re-spell.
	 * A message view carries `{id, name, url}` and no mime
	 * (`slepau/tavla/src/types.rs`), so the edit box's face falls back to the
	 * uploader's extension (`tray_face`) where a tray chip always has the
	 * record's own type.
	 *
	 * **Motion, and the still version.** A tile flies in, a taken-off tile flies
	 * off, a hovered or focused tile lifts, and a dragged one rides the pointer
	 * with a shadow — all of it from `tray_motion()`, which is **zero under
	 * `prefers-reduced-motion: reduce`**: that audience gets the still tray, not
	 * a slower one. Nothing here is on a clock while the tray is idle, and
	 * nothing re-flows the message box on a keystroke — the strip is its own
	 * block above the words.
	 */
	import { onDestroy, onMount, tick } from "svelte"
	import { fly } from "svelte/transition"

	import Waveform from "@comps/Waveform.svelte"
	import { peaks_of } from "@stores/peaks"
	import { poster_at } from "@utils/media"
	// The chip's face is an `<img>`, so its thumbnail rides the core's loopback
	// origin (`@utils/origin`) — the same path, fetched as HTTP. Aliased: this
	// app already has a `media_url` (below), and it builds the record route.
	import { media_url as media_at } from "@utils/origin"
	import { ask_derive } from "@utils/derives"
	import { bytes_to_pretty } from "@utils/utils"
	import { OUTLINE } from "../kurji/file_icons.js"
	import { can, mark, run } from "../../common/utils/expand.js"
	import {
		autoscroll_dx,
		chip_label,
		doc_face,
		drop_slot,
		fling_next,
		fling_of,
		more_sides,
		move_to,
		record_of,
		reveal_scroll,
		tray_face,
		tray_motion,
		tray_walk,
		TRAY_GRAB,
		TRAY_HIT,
		TRAY_HOLD,
	} from "./lib/attach.js"
	import { load_stage, open_stage } from "./lib/gallery.js"
	import { media_url, thumb_url } from "./lib/media.js"

	/** `{key?, id, name, type?, size?, duration?, url?, image?, state?, error?}`
	 *  — tray or view shape; the whisper is `chip_label(file, bytes_to_pretty)`
	 *  and the raw `name` is the whole tile's `title`. */
	export let files = []
	/** The composer's tray: re-order by hand, and one tap to take a file back. */
	export let editable = false
	/** Called with the taken-off tile's raw key (`editable` tiles only). */
	export let on_remove = undefined
	/** Called as `(key, at)` once a drag or an arrow key lands: `at` is the
	 *  position among the *other* files (`lib/attach.js::move_to`). */
	export let on_move = undefined

	/** Keyed by whatever a tile is keyed by: ids repeat across messages, keys don't. */
	const of = (file) => (file.key != null ? `k${file.key}` : file.id)
	const url_of = (file) => file.url || (file.id ? media_url(file.id) : "")
	const id_of = record_of
	/** One `{peaks, secs}` ask per record for the session (`@stores/peaks`) —
	 *  the sound's face. `asked` is not reactive on purpose: the answer arriving
	 *  must not re-run the asking. */
	let peaks = {}
	const asked = new Set()
	$: {
		for (const file of files || []) {
			if (tray_face(file) !== "audio") continue
			const id = id_of(file)
			if (!id || asked.has(id)) continue
			asked.add(id)
			peaks_of(id).then((v) => (peaks = { ...peaks, [id]: v }))
		}
	}

	/** The tile whose bytes the box could not serve. **Read in the template,
	 *  never behind a function**: Svelte works a `{#if}`'s dependencies out from
	 *  the identifiers it can see, and it cannot see inside a call — spelled
	 *  `is_broken(file)` the block never re-ran when a picture failed, so the
	 *  browser's torn-image glyph stood where this file promises a name
	 *  (`attach.test.js` holds that read to the compiled block). */
	let broken = []
	/** The tiles being asked *why* their picture didn't come: the element is
	 *  taken out for that moment, so the browser's torn-image mark never shows. */
	let asking = []
	/** The tiles the box said it is *building*: the wait, drawn as the tray's
	 *  own spinner, until the ask lands or gives up. */
	let waiting = []
	/** What a finished ask brought, keyed like `broken` — a blob url, so the
	 *  element paints the bytes the ask already fetched instead of asking twice. */
	let shown = {}

	const no_picture = (e) => {
		const href = e.currentTarget.src
		const key = e.currentTarget.dataset.file
		if (broken.includes(key) || shown[key] || asking.includes(key)) return
		asking = [...asking, key]
		ask_derive(href, {
			on_state: () => {
				if (!waiting.includes(key)) waiting = [...waiting, key]
			},
			// The tile left the tray: nobody to paint for, and a fresh mount
			// asks again (`ask_derive`'s `stop`).
			stop: () => !files.some((f) => of(f) === key),
		}).then(({ said, blob }) => {
			asking = asking.filter((k) => k !== key)
			waiting = waiting.filter((k) => k !== key)
			if (said === "ready" && blob) shown = { ...shown, [key]: URL.createObjectURL(blob) }
			else if (said !== "stopped") broken = [...broken, key]
		})
	}

	// ── the still version, and the moving one (`tray_motion`) ───────────
	/** Read before the first paint, so a tile that arrives under a reduced-motion
	 *  setting never flies in; the listener keeps it true if the setting moves. */
	let reduced = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ?? false
	let motion = tray_motion(reduced)
	$: motion = tray_motion(reduced)

	onMount(() => {
		const mq = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)")
		if (!mq) return
		const on = (e) => (reduced = e.matches)
		mq.addEventListener("change", on)
		return () => mq.removeEventListener("change", on)
	})

	// ── the door: kurji's stage, over the chat (`lib/gallery.js`) ───────
	/** **The tray's walk is the tray**, in its own order and whatever the
	 *  kinds (`lib/attach.js::tray_walk`): a picture, a video, a sound, a
	 *  document and a file are all stops the stage already has a face for, so
	 *  ←/→ and the stage's own filmstrip carry a person from a picture onto the
	 *  sounds beside it and back (the owner's second report, 2026-11-04). */
	const walk_of = (file) => tray_walk(files, file)

	function open(file, el, from_pointer = false) {
		if (from_pointer && dragged) return
		const id = id_of(file)
		if (!id) return
		const list = walk_of(file)
		// **A sound opens plainly; a picture grows** — the band's own ruling
		// (`MediaBand.svelte`): a tile has a picture to carry into the stage, a
		// strip has nothing the stage's box has in common with it. The walk is
		// the same list either way, so a sound's stop is one ←/→ from a picture.
		if (tray_face(file) === "audio" || !can()) return open_stage(list, id)
		mark(el)
		run(async () => {
			await load_stage()
			open_stage(list, id)
		})
	}

	// ── order, by hand ─────────────────────────────────────────────────
	/** **The strip itself** — the row that scrolls, and so the ground every
	 *  measurement in here is taken on (`boxes`, the edge's own band, a reveal). */
	let row = null

	// ── the row's own edges ─────────────────────────────────────────────
	/** **Which side is hiding tiles** (`lib/attach.js::more_sides`) — read off the
	 *  scroller's own three numbers, and the only thing the sheet's edge shadows
	 *  answer to. A strip of tiles that stops at the pane's edge looks finished;
	 *  a shadow at the edge is what says *there is more this way* (owner,
	 *  2026-11-02). Re-read on a scroll, on a resize, and whenever the list itself
	 *  changes — a tile landing in the row changes what the row hides. */
	let sides = { left: false, right: false }
	let row_seen = null
	const read_sides = () => {
		if (!row) return
		const next = more_sides({
			scroll: row.scrollLeft,
			width: row.clientWidth,
			span: row.scrollWidth,
		})
		if (next.left !== sides.left || next.right !== sides.right) sides = next
	}
	$: if (row && files) {
		// after the list has been drawn, never before: `scrollWidth` is the tiles'
		void files.length
		tick().then(read_sides)
	}
	// …and the pane itself can change under a row that has not scrolled (a turn,
	// a keyboard, a wider window): the same reading, from the element's own box
	$: if (row) observe_row(row)
	function observe_row(el) {
		if (row_seen === el || typeof ResizeObserver === "undefined") return
		row_seen?.disconnect?.()
		row_seen = new ResizeObserver(read_sides)
		row_seen.observe(el)
	}
	onDestroy(() => row_seen?.disconnect?.())
	/** What a pointer is doing before it becomes a drag: which tile, where the
	 *  hand took it, how far the digit has carried its sweep, and (on a finger)
	 *  the hold's own timer. */
	let armed = null
	/** The tile under the hand: it leaves the flow (`position: fixed`), rides the
	 *  pointer by the corner the hand took it by, and a gap opens at `to`
	 *  (`ghost_at`) — re-measured every frame. */
	let lift = null
	/** A real drag is not a tap: the click the browser fires after a pointerup
	 *  must not also open the record. */
	let dragged = false
	/** **The one loop a strip ever runs** — the edge's autoscroll while a tile is
	 *  up, a sweep's momentum once it is down — and `null` whenever the tray is
	 *  idle. Every way a press can end goes through `settle`, which stops it. */
	let frame = null
	let last_t = 0
	let flung = 0
	/** the frame's burn (`Machine.svelte:433`): one quiet interval between lines */
	let burnt = 0
	let said = -Infinity
	const BURN_QUIET_MS = 5000
	/** Where the gap stands in the *array* — the lifted tile is still in it, out
	 * of flow, so everything after the hole it came from sits one place later. */
	$: ghost_at = lift ? (lift.to <= lift.from ? lift.to : lift.to + 1) : -1
	/** **The order the strip would read if the hand let go now** — the same list
	 * `move_to` writes on the drop, so a tile's number is the place it would
	 * hold: the held tile says where it is going and its neighbours close up
	 * around it, which is the gap (`.ghost`) said in numbers. */
	$: placement = lift ? move_to(files, lift.raw, lift.to) : null
	$: lift_style = lift
		? `left:${lift.x}px;top:${lift.y}px;width:${lift.w}px;height:${lift.h}px;` +
			`transform:${motion.lift ? "scale(1.1)" : "none"}`
		: ""

	/** **The tiles' boxes, as they stand now** — asked afresh every time and
	 *  never kept. This is the fix for what the one-row tray broke: the strip
	 *  scrolls under the hand (its own edge, a sweep's coast, the browser moving
	 *  it), and a set of boxes read once at `pointerdown` puts the gap where the
	 *  row *was* — by the end of a long drag, most of a strip away. */
	const boxes = () => {
		const out = []
		for (const n of row?.querySelectorAll(".file") ?? []) {
			if (n.dataset.key === armed?.key) continue
			const r = n.getBoundingClientRect()
			out.push({ key: n.dataset.key, x: r.x, y: r.y, w: r.width, h: r.height })
		}
		return out
	}

	function on_down(e, file) {
		if (!editable || e.button !== 0 || e.target.closest(".drop")) return
		const el = e.currentTarget
		const r = el.getBoundingClientRect()
		const key = of(file)
		armed = {
			raw: file.key,
			key,
			el,
			pointer: e.pointerId,
			// A finger and a pen can sweep a row; a mouse scrolls with its wheel.
			touch: e.pointerType !== "mouse",
			sx: e.clientX,
			sy: e.clientY,
			// the hand, and the x the sweep is measured from
			hx: e.clientX,
			hy: e.clientY,
			ax: e.clientX,
			vx: 0,
			// a sweep is not a hold: once the row has moved, the tile stays put
			panning: false,
			// **The corner the hand took the tile by**: the lifted copy keeps this
			// point under the pointer, so a tile does not jump when it leaves the
			// flow, and a finger on glass is never asked to re-aim.
			ox: e.clientX - r.left,
			oy: e.clientY - r.top,
			w: r.width,
			h: r.height,
			from: [...(row ?? el.parentElement).querySelectorAll(".file")].findIndex(
				(n) => n.dataset.key === key
			),
		}
		dragged = false
		// a sweep's coast ends where a new press begins
		stop_frame()
		window.addEventListener("pointermove", on_drag)
		window.addEventListener("pointerup", on_up)
		window.addEventListener("pointercancel", on_cancel)
		// **A finger holds to lift** (`lib/attach.js::TRAY_HOLD`): the strip keeps
		// the sideways sweep — that is how a thumb crosses twenty-one attachments —
		// so a tile is picked up by holding it still, and let go where it is put
		// down. The page keeps the vertical axis (`touch-action: pan-y` in the
		// sheet), so a swipe up or down is still the chat's, and every horizontal
		// `pointermove` stays this component's.
		if (armed.touch) armed.hold = setTimeout(pick_up, TRAY_HOLD)
	}

	/** **The tile leaves the row**: the capture, the lift, and the first gap. */
	function pick_up() {
		if (!armed || lift || armed.panning) return
		if (armed.hold) armed.hold = null
		// **The hand keeps the pointer** once the tile is up: without capture a
		// fast drag can hand it to whatever is under it (another window, an
		// iframe, the edge of the screen) and the release is never heard. Only
		// after the grab — a tap must still click the face's own button.
		try {
			armed.el.setPointerCapture(armed.pointer)
		} catch {}
		dragged = true
		lift = {
			// **The attachment's own key rides with the lift** (`file.key`, the
			// store's identity), beside the DOM key the tiles are drawn by.
			raw: armed.raw,
			key: armed.key,
			from: armed.from,
			to: drop_slot(boxes(), armed.hx, armed.hy),
			hx: armed.hx,
			hy: armed.hy,
			x: armed.hx - armed.ox,
			y: armed.hy - armed.oy,
			w: armed.w,
			h: armed.h,
		}
		wake()
	}

	/** The lifted copy follows the hand, and the gap is measured again under it. */
	function carry(x, y) {
		if (!armed || !lift) return
		armed.hx = x
		armed.hy = y
		lift = { ...lift, hx: x, hy: y, x: x - armed.ox, y: y - armed.oy, to: drop_slot(boxes(), x, y) }
		wake()
	}

	function on_drag(e) {
		if (!armed) return
		if (lift) return carry(e.clientX, e.clientY)
		armed.hx = e.clientX
		armed.hy = e.clientY
		// **A press is not yet a drag**: `TRAY_GRAB` px of travel is what turns one
		// into the other, so a tap (and the wobble of a finger on glass) still
		// opens the tile.
		if (Math.hypot(e.clientX - armed.sx, e.clientY - armed.sy) < TRAY_GRAB) return
		// A mouse's press-and-move *is* the drag (its scroll is the wheel); a
		// finger's is a sweep of the row until the hold has picked the tile up.
		if (!armed.touch) return pick_up()
		// **A sweep is not a hold**: once the digit has carried the row the tile is
		// no longer being picked up, so the hold's timer goes — a thumb scrolling
		// slowly down a strip must not have a tile jump into its hand at 300 ms.
		if (!armed.panning) {
			armed.panning = true
			if (armed.hold) {
				clearTimeout(armed.hold)
				armed.hold = null
			}
		}
		const dx = armed.ax - e.clientX
		armed.ax = e.clientX
		// a light smoothing, because one move's `dx` can be jitter and not a throw
		armed.vx = armed.vx * 0.75 + dx * 0.25
		// **The row yields to the thumb**: 1:1 under the finger, the same distance
		// a native scroll of this row would have travelled.
		if (row) row.scrollLeft += dx
	}

	function on_up() {
		settle(true)
	}

	function on_cancel() {
		// **A cancelled gesture commits nothing**: the browser has taken the
		// pointer for its own (a page pan, the window losing it), so where the hand
		// had got to is not where the person meant to put the tile.
		settle(false)
	}

	/** **Every way a press ends comes through here** — a release, a cancel, the
	 *  component going away (`onDestroy`) — so the hold's timer, the capture and
	 *  the frame loop never outlive the gesture. */
	function settle(commit = false) {
		window.removeEventListener("pointermove", on_drag)
		window.removeEventListener("pointerup", on_up)
		window.removeEventListener("pointercancel", on_cancel)
		const was = lift
		const moved = dragged
		// a swept row keeps its own momentum — never after a tile was carried
		const sweep = armed && !was && armed.touch ? fling_of(armed.vx) : 0
		if (armed) {
			if (armed.hold) clearTimeout(armed.hold)
			if (armed.el?.hasPointerCapture?.(armed.pointer))
				try {
					armed.el.releasePointerCapture(armed.pointer)
				} catch {}
		}
		armed = null
		lift = null
		stop_frame()
		if (moved && commit && was && was.to !== was.from) on_move?.(was.raw, was.to)
		// **A swept row keeps going** (`lib/attach.js::fling_next`): a pan that
		// stopped dead under the finger reads as the tray resisting, and the thing
		// that should still be moving is the row.
		if (sweep) {
			flung = sweep
			wake()
		}
		// **`dragged` outlives the pointerup on purpose**: a touch's click arrives
		// in a later task than the release, so a flag cleared on a timer would let
		// the drag's own click open the record. It is cleared by the *next*
		// pointerdown (`on_down`) instead, and a click a keyboard made
		// (`detail === 0`) never asks it at all.
	}

	/** Start the strip's one loop, if it is not already running. */
	function wake() {
		if (frame != null) return
		last_t = 0
		frame = requestAnimationFrame(step)
	}

	function stop_frame() {
		if (frame != null) cancelAnimationFrame(frame)
		frame = null
		flung = 0
		last_t = 0
	}

	/** **The row yields at its edge** (owner, 2026-11-05: *drag and drop now are
	 *  compromised … do it properly*). While a tile is up and the hand is inside
	 *  the row's edge band the strip scrolls itself — at `autoscroll_dx`'s ramp,
	 *  frame by frame and against the frame's own `dt`, so a slow machine moves the
	 *  row as far per second as a fast one — and the gap is measured again each
	 *  frame, because the tiles under the hand are new ones. That is how the hand
	 *  carries a tile to a place it cannot see. Released, the loop is the sweep's
	 *  coast instead; with neither, it is not running at all. */
	function step(t) {
		frame = null
		try {
			const dt = last_t ? Math.min(t - last_t, 34) : 16.7
			last_t = t
			const k = dt / 16.7
			if (lift && row) {
				const r = row.getBoundingClientRect()
				const dx = autoscroll_dx({ x: lift.hx, left: r.left, right: r.right }) * k
				if (dx) {
					const was = row.scrollLeft
					row.scrollLeft = was + dx
					// the row moved under the hand: the place under it is a new place
					if (row.scrollLeft !== was) lift = { ...lift, to: drop_slot(boxes(), lift.hx, lift.hy) }
				}
				// a landed frame closes the burn, a drag's frame included
				burnt = 0
				return
			}
			if (flung && row) {
				row.scrollLeft += flung * k
				flung = fling_next(flung)
			}
			burnt = 0
		} catch (e) {
			// **a thrown frame is a bad frame, not the end of the strip** —
			// `Machine.svelte:433`'s shape: the work is guarded, the next frame is owed
			// by the `finally`, and the burn is said with its stack and then throttled.
			if (t - said >= BURN_QUIET_MS) {
				said = t
				console.error(`the tray's frame threw (${++burnt} in a row); still moving`, e)
			} else burnt++
		} finally {
			// work left: a hand's autoscroll, or a row still coasting
			if (row && (lift || flung)) wake()
		}
	}

	/** **A keyboard is a hand too**: the focused tile moves with ←/→ (no
	 * modifiers), which is the whole re-order a keyboard needs — and the row then
	 * **shows** the tile it moved, because a move that lands past the edge of the
	 * strip is a tile the keyboard just lost. Enter/Space on the same button is
	 * the door (the button's own click). */
	async function on_key(e, file, i) {
		if (!editable) return
		const at = e.key === "ArrowLeft" ? i - 1 : e.key === "ArrowRight" ? i + 1 : null
		if (at == null || at < 0 || at >= (files?.length ?? 0)) return
		e.preventDefault()
		on_move?.(file.key, at)
		// the store's write is not this component's to await: one tick is enough
		// for the tile to be drawn in its new place
		await tick()
		const el = row?.querySelector(`.file[data-key="${of(file)}"]`)
		if (!el || !row) return
		const tile = el.getBoundingClientRect()
		const view = row.getBoundingClientRect()
		row.scrollLeft = reveal_scroll({
			left: tile.left,
			right: tile.right,
			view_left: view.left,
			view_right: view.right,
			scroll_left: row.scrollLeft,
		})
	}

	function take_off(file, button) {
		on_remove?.(file.key)
	}

	onDestroy(() => settle(false))
</script>

{#if files?.length}
	<!-- **The row's edges** (`lib/attach.js::more_sides`): a shadow on whichever
	     side still has tiles past the pane, drawn by the sheet as two pinned
	     overlays (`index.scss`'s `.tray`). A strip that ends flush with the pane
	     reads as complete, which is the one thing it is not while there is more. -->
	<div class="tray" class:more-left={sides.left} class:more-right={sides.right}>
	<div class="files" class:editable style="--tray-hit:{TRAY_HIT}px" bind:this={row} on:scroll={read_sides}>
		{#each files as file, i (of(file))}
			{@const id = id_of(file)}
			{@const face = id ? tray_face(file) : "doc"}
			{@const doc = doc_face(file)}
			{@const src =
				face === "image" ? thumb_url(url_of(file)) : face === "video" ? poster_at(id) : ""}
			{#if ghost_at === i}<span class="ghost" aria-hidden="true" />{/if}
			<div
				class="file"
				class:error={file.state === "error"}
				class:plain={!id}
				class:lift={lift?.key === of(file)}
				data-key={of(file)}
				title={file.error || file.name}
				style={lift?.key === of(file) ? lift_style : null}
				on:pointerdown={(e) => on_down(e, file)}
				on:dragstart|preventDefault
				in:fly={{ y: 6, opacity: 0, duration: motion.enter }}
				out:fly={{ y: -6, opacity: 0, duration: motion.exit }}
			>
				<button
					class="face {face}"
					class:muted={face === "doc" && doc.hue == null}
					style={face === "doc" && doc.hue != null ? `--hue:${doc.hue}` : null}
					disabled={!id}
					aria-label={file.name}
					aria-keyshortcuts={editable ? "ArrowLeft ArrowRight" : null}
					on:click={(e) => open(file, e.currentTarget, e.detail > 0)}
					on:keydown={(e) => on_key(e, file, i)}
				>
					{#if face === "image" || face === "video"}
						{#if !asking.includes(of(file)) && !broken.includes(of(file))}
							<!-- **Not a draggable thing**: Gecko's default for an <img> is its
							     own image drag, and a mousedown-and-move on the tile starts it —
							     `dragstart`, then `pointercancel`, and the pointer stream the
							     tile was going to ride is gone (measured in Firefox 157; the
							     owner's *it isn't really letting me move images around*). -->
							<img
								src={media_at(shown[of(file)] ?? src)}
								alt=""
								draggable="false"
								data-file={of(file)}
								on:error={no_picture}
							/>
						{/if}
					{:else if face === "audio"}
						<!-- **The wave is the tile's face, not a control**: a 6rem tile
						     is too small to scrub, and its pointer belongs to the
						     drag and the door. `inert` is what says so to every
						     input at once — no pointer, no focus, no second slider
						     inside a button. -->
						<div class="wave" inert>
							<Waveform peaks={peaks[id]?.peaks ?? null} secs={peaks[id]?.secs ?? file.duration ?? 0} />
						</div>
					{:else}
						<svg
							class="glyph"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="1.5"
							stroke-linecap="round"
							stroke-linejoin="round"
							aria-hidden="true"
						>
							{#each OUTLINE as d}<path {d} />{/each}
							{#each doc.glyph as d}<path {d} />{/each}
						</svg>
					{/if}
					<span class="name">{chip_label(file, bytes_to_pretty)}</span>
				</button>
				{#if waiting.includes(of(file))}
					<span class="spinner" />
				{/if}
				{#if editable}
					<!-- **The order, read off the strip** (borrowed from WhatsApp's
					     picker, `f1`): the row *is* the order the files go out in, so a
					     tile says where it stands — a drag is legible before and after
					     because a number moved. A mark, never a control. -->
					<span class="order" aria-hidden="true"
						>{(placement ?? files).findIndex((f) => f.key === file.key) + 1}</span
					>
				{/if}
				{#if file.state === "error"}
					<!-- **A mark, not a word**: state is shape and colour in this house,
					     never a sentence in the flow (`docs/tavla.md`). The tile stays
					     in the tray — it was not sent, and it was not silently dropped
					     either — and the reason is one hover away in the tile's `title`. -->
					<span
						class="failed"
						role="img"
						aria-label={file.error || "failed to upload"}
						title={file.error}>!</span
					>
				{/if}
				{#if editable}
					<button
						class="drop"
						type="button"
						title="Remove"
						aria-label="Remove {file.name}"
						on:click={(e) => take_off(file, e.currentTarget)}
					>
						<span aria-hidden="true">✕</span>
					</button>
				{/if}
			</div>
		{/each}
		{#if ghost_at === (files?.length ?? 0)}<span class="ghost" aria-hidden="true" />{/if}
	</div>
	</div>
{/if}
