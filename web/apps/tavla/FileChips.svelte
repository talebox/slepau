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
	 *     gallery key and `@utils/media::poster_at`), a video wearing the same
	 *     play mark the transcript's band does;
	 *   - **a sound is its waveform** — `@stores/peaks` + `@comps/Waveform`,
	 *     drawn as the tile's own face over the sound's family hue
	 *     (`apps/kurji/file_icons.js`, audio 265), not a square with a name in
	 *     it. A cold record draws the flat hairline `Waveform` promises (a face
	 *     with no numbers is still a face); a *playing* sound wears the head and
	 *     a pause mark, so the tray answers "is this the take I meant?" without
	 *     opening anything;
	 *   - **anything else is its family's glyph and hue** (`doc_face`), the same
	 *     pair kurji's library tiles and the band's cards wear.
	 *
	 * **The tile is a door**, and the door is the chat's own: `lib/gallery.js`
	 * opens kurji's stage over the chat with the tray's own pictures as the walk
	 * (a mixed tray walks its pictures in tray order; a sound or a document opens
	 * alone, exactly as the band's strip and cards do), grown out of the tile by
	 * `@utils/expand` except where there is no picture to carry — a sound opens
	 * plainly, the owner's own ruling for the band's strip. A *sound* also plays
	 * in place: the tray is where a person checks which of three takes is the one
	 * they meant, and leaving the composer to hear it would be a guess. Tap opens
	 * the record, the play disc plays it — one meaning per control, everywhere.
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
	 * it will land — and a focused tile moves with **←/→**. The store's change
	 * is what the composer saves a draft from (`lib/draft.js`), so a re-order
	 * survives a chat switch and a reload like the rest of the tray. Removing
	 * stays one tap: the ✕ on the tile's own corner.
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
	import { onDestroy, onMount } from "svelte"
	import { fly } from "svelte/transition"

	import Waveform from "@comps/Waveform.svelte"
	import { peaks_of } from "@stores/peaks"
	import { poster_at } from "@utils/media"
	import { ask_derive } from "@utils/derives"
	import { bytes_to_pretty } from "@utils/utils"
	import { OUTLINE } from "../kurji/file_icons.js"
	import { can, mark, run } from "../../common/utils/expand.js"
	import { chip_label, doc_face, drop_slot, tray_face, tray_motion } from "./lib/attach.js"
	import { load_stage, open_stage } from "./lib/gallery.js"
	import { media_url, record_id, thumb_url } from "./lib/media.js"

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
	const id_of = (file) => record_id(file?.url) ?? file?.id ?? null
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
	/** The tray's pictures, in tray order, as the stage's walk — the same rule
	 *  the band's album follows (`lib/open_pictures.js`: the album is the
	 *  message's pictures in the order it draws them). A sound or a document is
	 *  not a picture to walk to; it opens alone, as a card does. */
	const walk_of = (file) => {
		const pictures = (files || [])
			.filter((f) => {
				const face = tray_face(f)
				return (face === "image" || face === "video") && id_of(f)
			})
			.map(id_of)
		const id = id_of(file)
		return pictures.includes(id) ? pictures : [id]
	}

	function open(file, el, from_pointer = false) {
		if (from_pointer && dragged) return
		const id = id_of(file)
		if (!id) return
		const list = walk_of(file)
		// **A sound opens plainly; a picture grows** — the band's own ruling
		// (`MediaBand.svelte`): a tile has a picture to carry into the stage, a
		// strip has nothing the stage's box has in common with it.
		if (tray_face(file) === "audio" || !can()) return open_stage(list, id)
		mark(el)
		run(async () => {
			await load_stage()
			open_stage(list, id)
		})
	}

	// ── the sound, played from the tray ─────────────────────────────────
	/** `{key, position, playing}` of the tile whose own `<audio>` is the sound
	 *  being heard — one at a time, and the tile's face follows it. */
	let heard = null
	const heard_of = (file) => (e) => {
		const a = e.currentTarget
		heard = { key: of(file), position: a.currentTime, playing: !a.paused }
	}
	function play(file, button, from_pointer = false) {
		// A drag that began on the disc is not a press of it (`on_down` opens the
		// drag from anywhere but the ✕).
		if (from_pointer && dragged) return
		const audio = button.parentElement?.querySelector("audio")
		if (!audio) return
		if (!audio.paused) return audio.pause()
		for (const other of document.querySelectorAll(".files audio")) if (other !== audio) other.pause()
		audio.play().catch(() => {})
	}

	// ── order, by hand ─────────────────────────────────────────────────
	/** What a pointer is doing before it becomes a drag: which tile, where it
	 *  started, the other tiles' boxes (the drop scan's ground), and the slot it
	 *  came from. */
	let armed = null
	/** The tile under the hand: it leaves the flow (`position: fixed`), follows
	 *  the pointer, and a gap opens at `to` (`ghost_at`). */
	let lift = null
	/** A real drag is not a tap: the click the browser fires after a pointerup
	 *  must not also open the record. */
	let dragged = false
	/** Where the gap stands in the *array* — the lifted tile is still in it, out
	 *  of flow, so everything after the hole it came from sits one place later. */
	$: ghost_at = lift ? (lift.to <= lift.from ? lift.to : lift.to + 1) : -1
	$: lift_style = lift
		? `left:${lift.x}px;top:${lift.y}px;width:${lift.w}px;height:${lift.h}px;` +
			`transform:translate(-50%,-50%)${motion.lift ? " scale(1.04)" : ""}`
		: ""

	function on_down(e, file) {
		if (!editable || e.button !== 0 || e.target.closest(".drop")) return
		const el = e.currentTarget
		const key = of(file)
		const all = [...el.parentElement.querySelectorAll(".file")]
		const box = (n) => {
			const r = n.getBoundingClientRect()
			return { key: n.dataset.key, x: r.x, y: r.y, w: r.width, h: r.height }
		}
		armed = {
			raw: file.key,
			key,
			sx: e.clientX,
			sy: e.clientY,
			from: all.findIndex((n) => n.dataset.key === key),
			boxes: all.filter((n) => n.dataset.key !== key).map(box),
			w: el.getBoundingClientRect().width,
			h: el.getBoundingClientRect().height,
		}
		dragged = false
		window.addEventListener("pointermove", on_drag)
		window.addEventListener("pointerup", on_up)
		window.addEventListener("pointercancel", on_up)
	}

	function on_drag(e) {
		if (!armed) return
		if (!lift && Math.hypot(e.clientX - armed.sx, e.clientY - armed.sy) < 5) return
		dragged = true
		lift = {
			// **The attachment's own key rides with the lift** (`file.key`, the
			// store's identity), beside the DOM key the tiles are drawn by.
			raw: armed.raw,
			key: armed.key,
			from: armed.from,
			to: drop_slot(armed.boxes, e.clientX, e.clientY),
			x: e.clientX,
			y: e.clientY,
			w: armed.w,
			h: armed.h,
		}
	}

	function on_up() {
		window.removeEventListener("pointermove", on_drag)
		window.removeEventListener("pointerup", on_up)
		window.removeEventListener("pointercancel", on_up)
		const was = lift
		const moved = dragged
		armed = null
		lift = null
		if (was && moved && was.to !== was.from) on_move?.(was.raw, was.to)
		// **`dragged` outlives the pointerup on purpose**: a touch's click arrives
		// in a later task than the release, so a flag cleared on a timer would let
		// the drag's own click open the record or start the sound. It is cleared by
		// the *next* pointerdown (`on_down`) instead, and a click a keyboard made
		// (`detail === 0`) never asks it at all.
	}

	/** **A keyboard is a hand too**: the focused tile moves with ←/→ (no
	 *  modifiers), which is the whole re-order a keyboard needs; Enter/Space on
	 *  the same button is the door (the button's own click). */
	function on_key(e, file, i) {
		if (!editable) return
		if (e.key === "ArrowLeft" && i > 0) {
			e.preventDefault()
			on_move?.(file.key, i - 1)
		} else if (e.key === "ArrowRight" && i < (files?.length ?? 0) - 1) {
			e.preventDefault()
			on_move?.(file.key, i + 1)
		}
	}

	function take_off(file, button) {
		button.closest(".file")?.querySelector("audio")?.pause()
		on_remove?.(file.key)
	}

	onDestroy(() => {
		window.removeEventListener("pointermove", on_drag)
		window.removeEventListener("pointerup", on_up)
		window.removeEventListener("pointercancel", on_up)
	})
</script>

{#if files?.length}
	<div class="files" class:editable>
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
				in:fly={{ y: 6, opacity: 0, duration: motion.enter }}
				out:fly={{ y: -6, opacity: 0, duration: motion.exit }}
			>
				<button
					class="face {face}"
					class:muted={face === "doc" && doc.hue == null}
					class:playing={face === "audio" && heard?.key === of(file) && heard.playing}
					style={face === "doc" && doc.hue != null ? `--hue:${doc.hue}` : null}
					disabled={!id}
					aria-label={file.name}
					aria-keyshortcuts={editable ? "ArrowLeft ArrowRight" : null}
					on:click={(e) => open(file, e.currentTarget, e.detail > 0)}
					on:keydown={(e) => on_key(e, file, i)}
				>
					{#if face === "image" || face === "video"}
						{#if !asking.includes(of(file)) && !broken.includes(of(file))}
							<img
								src={shown[of(file)] ?? src}
								alt=""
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
							<Waveform
								peaks={peaks[id]?.peaks ?? null}
								secs={peaks[id]?.secs ?? file.duration ?? 0}
								position={heard?.key === of(file) ? heard.position : 0}
								playing={heard?.key === of(file) && heard.playing}
							/>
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
					{#if face === "video"}<span class="play" aria-hidden="true" />{/if}
				</button>
				{#if face === "audio" && id}
					<button
						class="go"
						type="button"
						title={heard?.key === of(file) && heard.playing ? "Pause" : "Play"}
						aria-label={heard?.key === of(file) && heard.playing ? "Pause" : "Play"}
						on:click={(e) => play(file, e.currentTarget, e.detail > 0)}
					>
						<svg viewBox="0 0 24 24" aria-hidden="true">
							{#if heard?.key === of(file) && heard.playing}
								<path d="M9 6h2.2v12H9zM12.8 6H15v12h-2.2z" />
							{:else}
								<path d="M8 5.5v13l11-6.5z" />
							{/if}
						</svg>
					</button>
					<audio
						src={url_of(file)}
						preload="metadata"
						on:timeupdate={heard_of(file)}
						on:play={heard_of(file)}
						on:pause={heard_of(file)}
						on:ended={heard_of(file)}
					/>
				{/if}
				{#if waiting.includes(of(file))}
					<span class="spinner" />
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
{/if}
