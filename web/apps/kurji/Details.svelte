<!--
	The lightbox. What the old details page got wrong is nameable: it opened
	as a form — the file subordinate to its metadata, half the screen a
	developer tool, and *two* viewers showing the same bytes. A viewer owes
	the opposite: the matter is the hero, the facts are on demand, and there
	is exactly one stage.

	So the picture is the room. The stage is black and full-bleed; the bar
	over its top is glass the picture grows under; ←/→ walks the grid you
	came from. The inspector (`Inspector.svelte`) is a black column beside
	it past 900px and, on a phone, a translucent sheet that rides up over the
	picture from wherever the scroll starts — the stage is sticky, the sheet
	is what moves. The whole room keeps its own dark palette whatever the
	page's theme: a viewer is black.

	A walk turns the picture and its facts together. The stage holds its
	old frame until the new one is warm; the inspector holds its old column
	until the new item's facts are gathered whole (`viewer.js`) *and* the
	stage has landed — then both turn in one frame. The grid's neighbours
	are gathered ahead, so the next walk finds its facts on the shelf.
-->
<script>
	import { onMount } from "svelte"
	import { debounce } from "@utils/timeout"
	import { kind_of } from "@utils/media"
	import { fetchE } from "@utils/network"
	import Takeover from "@comps/Takeover.svelte"
	import Media from "./Media.svelte"
	import Inspector from "./Inspector.svelte"
	import { editing_id$, db, actions, view_list$ } from "./store"
	import { Walker, off_picture } from "./viewer"
	import { lanli, paced } from "./lanli"

	/**
	 * **The berth this surface names** (`@comps/Takeover`, `docs/ui/chrome.md`):
	 * a takeover hands the machine a corner of its own, and only the surface
	 * knows which corner it leaves bare.
	 *
	 * On a desk that is the top-right (the owner's ruling, 2026-09-28): the bar
	 * is a full-width strip with nothing on its right but the `✕`, so the gear
	 * lives in that strip, 100px in from the corner — on screen, because renames
	 * and shares land from in here and a save with nothing to show for it is the
	 * thing the berth exists to avoid. On a phone the bar is the same strip with
	 * a thumb's worth of room and a sheet riding under it, and the house default
	 * — the bottom border, centred — is still the corner this screen leaves bare.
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
	}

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
	 * document's cover is a button of its own (`Media.svelte`).
	 */
	function on_stage(e) {
		if (e.target === e.currentTarget) return close()
		if (!(e.target instanceof HTMLImageElement)) return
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
		// Arrows keep their meaning inside a field or a player's controls
		const tag = document.activeElement?.tagName
		if (tag === "INPUT" || tag === "TEXTAREA" || tag === "VIDEO" || tag === "AUDIO") return
		if (!can_walk) return
		if (e.key === "ArrowLeft") go(-1)
		else if (e.key === "ArrowRight") go(1)
	}
	// A swipe across the stage walks too — the phone has no arrow keys.
	// Judged at the lift, not while moving: mostly sideways and far enough.
	// Not from a player's controls or the scrub's bar, whose drags are their
	// own; and a second finger is a pinch, not a swipe.
	let touch
	function on_touch_start(e) {
		const t = e.touches[0]
		touch =
			e.touches.length === 1 && !e.target.closest("video, audio, .bar")
				? { x: t.clientX, y: t.clientY }
				: undefined
	}
	function on_touch_end(e) {
		const from = touch
		touch = undefined
		if (!from || !can_walk) return
		const t = e.changedTouches[0]
		const dx = t.clientX - from.x
		const dy = t.clientY - from.y
		if (Math.abs(dx) < 48 || Math.abs(dx) < Math.abs(dy) * 1.5) return
		go(dx < 0 ? 1 : -1)
	}

	// The name is typed in place. The input isn't bound: while you type, it
	// is the truth — the debounced patch's own reply would otherwise snap the
	// text back mid-word — so it's set by hand when the record changes under
	// an unfocused input.
	// It turns when the stage does — the view is in a beat before the frame
	// is warm, and the name shouldn't lead the picture.
	let name_input
	$: if (media && media.id === landed_id && name_input && document.activeElement !== name_input)
		name_input.value = media.name ?? ""
	function on_name(e) {
		// Not while a walk's new view is in flight — `media` is still the
		// held previous item, and a rename would land on it
		if (media?.id !== _id) return
		const name = e.target.value
		debounce(() => actions.media.patch({ id: _id, name }), 200, _id)
	}
</script>

<svelte:window on:keydown={on_key} />

{#if media}
	<!-- This is the screen while it is up, so the machine takes a berth
	     (docs/ui/chrome.md) — the bar is a name you type in and a close
	     button you have to hit, and neither can share a corner with a gear.
	     It stays on screen there: renames and shares land from in here, and a
	     save with nothing to show for it is the thing the berth exists to
	     avoid. Where it stands is `berth`, above. -->
	<Takeover {...berth} />
	<div class="lightbox">
		<div
			class="stage"
			on:click={on_stage}
			on:touchstart|passive={on_touch_start}
			on:touchend={on_touch_end}
			on:touchcancel={() => (touch = undefined)}
		>
			<div class="stage-media">
				<!-- Scrub previews only here: minting a storyboard sheet is a
				     transform, so it needs an account — the owner builds it by
				     watching, exactly like a crop. `sizes` mirrors the layout
				     (the inspector takes 340px past 900px): it's what lets the
				     browser take the 1000 rung off the stage's srcset when that's
				     all this screen actually needs. -->
				<Media
					{media}
					{query}
					sizes="(min-width: 900px) calc(100vw - 340px), 100vw"
					scrub
					grid={kind === "unknown"}
					on:land={on_land}
				/>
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
		</div>

		<!-- Fresh per item, turned in step with the stage -->
		{#key shown?.id}
			{#if shown}
				<Inspector
					item={shown}
					id={_id}
					{stale}
					bind:query
					bind:pending
					{relook}
					on:close={close}
				/>
			{/if}
		{/key}

		<!-- Last, so it paints over the sheet as it rises -->
		<header class="bar">
			<input
				class="name"
				placeholder="A name"
				title="Rename"
				bind:this={name_input}
				on:input={on_name}
			/>
			<button class="close" title="Close (Esc)" on:click={close}>✕</button>
		</header>
	</div>
{/if}

<style>
	/* The room: black, with its own dark palette so the house's controls
	   read on it in either theme. The two numbers the parts share. */
	.lightbox {
		position: fixed;
		inset: 0;
		z-index: 2;
		--bar-h: 52px;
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
	/* The bar: glass over the top of everything, faded out at its foot so
	   the picture grows into it instead of ending at it */
	.bar {
		position: fixed;
		top: 0;
		left: 0;
		right: 0;
		z-index: 3;
		display: flex;
		align-items: center;
		gap: 8px;
		height: var(--bar-h);
		padding: 0 10px 0 18px;
		box-sizing: border-box;
		background: #0008;
		-webkit-backdrop-filter: blur(18px) saturate(1.3);
		backdrop-filter: blur(18px) saturate(1.3);
		/*-webkit-mask-image: linear-gradient(#000 90%, transparent);
		mask-image: linear-gradient(#000 90%, transparent);*/
	}
	.name {
		flex: 1;
		min-width: 0;
		margin: 0;
		padding: 4px 0;
		font-size: 1em;
		font-weight: 600;
		color: #fff;
		background: none;
		border: none;
		border-bottom: 1px dashed transparent;
		border-radius: 0;
		text-overflow: ellipsis;
	}
	.name:hover,
	.name:focus {
		border-bottom-color: #ffffff59;
	}
	.name::placeholder {
		color: #ffffff80;
	}
	.close {
		flex: none;
		width: 36px;
		height: 36px;
		margin: 0;
		padding: 0;
		font-size: 1.2em;
		line-height: 1;
		color: #fff;
		background: none;
		border: none;
		border-radius: 50%;
		cursor: pointer;
	}
	.close:hover {
		background: #ffffff26;
	}

	.walk {
		position: absolute;
		top: 50%;
		transform: translateY(-50%);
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
	.walk svg {
		width: 24px;
		height: 24px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2.2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.walk:hover:not(:disabled) {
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
