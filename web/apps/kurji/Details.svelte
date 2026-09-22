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
	import { debounce } from "@utils/timeout"
	import { kind_of } from "@utils/media"
	import { fetchE } from "@utils/network"
	import Takeover from "@comps/Takeover.svelte"
	import Media from "./Media.svelte"
	import Inspector from "./Inspector.svelte"
	import { editing_id$, db, actions, view_list$ } from "./store"
	import { gather, neighbors_of, Kept, with_live } from "./viewer"

	/** A fixed id means someone embedded us; otherwise it's the grid's pick */
	export let id = undefined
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
	// ahead of a walk.
	const doors = {
		view: (id) => db.send_promise({ resource: `media/${id}` }).then(([v]) => v),
		about: (b3) => fetchE("/lanli/about", { query: { b3 } }).then((r) => r.json()),
		spots: actions.media.spots_of,
		refs: actions.media.refs_of,
		title: actions.media.note_title,
	}
	// The shelf outlives an open: coming back to an item is instant
	const kept = new Kept()

	// What the inspector shows — whole, and turned once. It holds its old
	// column until the new item's facts are in *and* the stage has landed
	// its frame, so the picture and its facts turn together. A walk the
	// shelf saw coming turns as the picture does; a cold one gathers
	// through the doors, capped so a slow librarian can't pin stale facts.
	let shown
	let bundle // gathered for `_id`, waiting on the stage — or already shown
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
		bundle = undefined
		if (!id) return (shown = undefined)
		const hit = kept.get(id)
		if (hit) {
			bundle = hit
			return turn()
		}
		gather_once(id).then((b) => {
			// A walk that moved on, or nothing answered (the hold above closes)
			if (b.id !== _id || !b.media) return
			bundle = b
			turn()
		})
	}
	function turn() {
		if (!bundle || bundle.id !== _id || landed_id !== _id) return
		// The subscription's view of this item is the state the walk's own
		// gather just asked the librarian with — a fresh object, not a change.
		// The refresh below reads identity, so adopting the live view here is
		// what keeps one walk to one `/lanli/about`; the door answers one view
		// per 5 s, and a second identical ask per walk is how a few presses of
		// → became 429s (nginx log, 2026-09-21: 240 asks, 122 refused).
		shown = with_live(bundle, view)
		ahead()
	}
	function on_land(e) {
		landed_id = e.detail.id
		turn()
	}
	// The picture has turned and its facts aren't in: the old column says
	// nothing about this picture, so it fades until they are. Rare — a cold
	// walk over a slow link; the shelf usually has them.
	$: stale = !!shown && landed_id === _id && shown.id !== _id
	// One gather per id at a time: a walk onto a neighbour still being
	// gathered joins it instead of asking everything twice
	const gathering = new Map()
	function gather_once(id) {
		let g = gathering.get(id)
		if (!g) {
			g = gather(id, doors).then((b) => {
				gathering.delete(id)
				if (b.whole && b.media) kept.set(id, b)
				return b
			})
			gathering.set(id, g)
		}
		return g
	}
	// The neighbours, gathered ahead of the walk
	function ahead() {
		for (const n of neighbors_of(list, _id)) if (!kept.has(n)) gather_once(n)
	}

	// The one on show stays live: a `media/{id}` ping's fresh view lands in
	// place (a rename, a date, a share flip), and the librarian is asked
	// again so a told word lands without a reload. In place — never a turn.
	$: if (view && shown && view.id === shown.id && view !== shown.media) refresh(view)
	function refresh(v) {
		shown = { ...shown, media: v }
		if (shown.whole) kept.set(shown.id, shown)
		relook()
	}
	let relook_n = 0
	function relook() {
		const b3 = shown?.media?.meta?.b3
		const sid = shown?.id
		if (!b3) return Promise.resolve()
		const n = ++relook_n
		return doors.about(b3).then(
			(look) => {
				if (n !== relook_n || shown?.id !== sid) return
				shown = { ...shown, look: look?.b3 === b3 ? look : undefined }
				if (shown.whole) kept.set(sid, shown)
			},
			() => {}
		)
	}

	// Walk the grid without going back to it — only when opened *from* the
	// grid; a fixed `id` prop means someone embedded us.
	$: list = $view_list$
	$: idx = list.indexOf(_id)
	$: can_walk = !id && idx >= 0 && list.length > 1
	function go(d) {
		const next = list[idx + d]
		if (next) $editing_id$ = next
	}
	const close = () => ($editing_id$ = undefined)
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
	     button you have to hit, and neither can share the corner with a gear.
	     It stays on screen there: renames and shares land from in here, and a
	     save with nothing to show for it is the thing the berth exists to
	     avoid. The house default until this lightbox names its own bare corner. -->
	<Takeover />
	<div class="lightbox">
		<div
			class="stage"
			on:click={(e) => e.target === e.currentTarget && close()}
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
					disabled={idx >= list.length - 1}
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
