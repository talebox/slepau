<script>
	import { onDestroy, onMount } from "svelte";
	import { actions, db, editing_id$, marks } from "../store";
	import { in_front, read_place } from "../read";
	import Chunks from "../comps/Chunks.svelte";
	import SelectedButtons from "@comps/SelectedButtons.svelte";
	import { debounce } from "@utils/timeout";

	let chunks = db.subscribeTo("views/notes", { init_with: [] });
	// $: console.log($chunks);
	let chunks_in_viewport = 3;
	let chunks_shown = 0;

	// Making sure if user resizes, more chunks are loaded
	$: if (chunks_shown < chunks_in_viewport) chunks_shown += chunks_in_viewport;
	$: chunks_slice = $chunks?.slice(0, chunks_shown) ?? [];

	function calc_viewport() {
		const chunk_height = 270,
			gap = 20;
		let rows = Math.ceil(window.innerHeight / (chunk_height + gap));

		let cols = 1;

		if (window.matchMedia("(min-width: 92em)").matches) cols = 5;
		else if (window.matchMedia("(min-width: 76rem)").matches) cols = 4;
		else if (window.matchMedia("(min-width: 56rem)").matches) cols = 3;
		else if (window.matchMedia("(min-width: 36rem)").matches) cols = 2;
		// console.log(`Rows :${rows}, cols: ${cols}`);
		chunks_in_viewport = rows * cols;
	}
	function onresize() {
		debounce(
			() => {
				calc_viewport();
			},
			500,
			"cview"
		);
	}
	calc_viewport();

	let scroll_triggered = false;
	// ── Growing the draw (`Scroll for more…`) ────────────────
	// The island's scroller is **not the window**: chunk lives in `#island`, and
	// what scrolls is `Index.svelte`'s `.main` (`position: absolute; inset: 0;
	// overflow: auto`). A scroll on an element does not reach a `svelte:window`
	// listener, so the old window handler never fired and the slice never grew
	// past the first screen. A **capture-phase** listener on `document` hears a
	// scroll from any descendant — the element that moved is `event.target` — and
	// the document is the same handler's fallback for a full-page door. The
	// slice stays a *drawing cap*: the box is asked for the whole listing
	// (`views/notes`), and this only draws more of it — the owner has declined
	// server-side windowing for the well.
	function onscroll(e) {
		if (scroll_triggered) return;
		const el = e.target;
		const box =
			el === document || el === window ? document.documentElement : el;
		if (box.scrollTop + box.clientHeight < box.scrollHeight - 30) return;
		if (chunks_shown < ($chunks?.length ?? 0)) chunks_shown += chunks_in_viewport;
		scroll_triggered = true;
		setTimeout(() => (scroll_triggered = false), 100);
	}
	onMount(() => {
		document.addEventListener("scroll", onscroll, true);
		return () => document.removeEventListener("scroll", onscroll, true);
	});

	let selected = undefined;

	// ── Marking the notes read (`docs/notes.md`, "What is new for me") ──
	// The scene, and all of it: this page mounted and in front, ~1 s debounced,
	// on every new row drawn while in front, and on the way out. `read.js`
	// says which place a drawn list names; this only decides *when* to say it.
	// **A read you did not do is worse than a gear you did not clear** — a
	// hidden window, an unfocused one, or the notes behind another island
	// marks nothing. The gear itself is the box's (`store.js::unread$`); this
	// side only ever raises the member's place.
	let front = in_front();

	$: if (front) marks.mark(read_place(chunks_slice));

	// In front is "the window is visible and focused", read at the moment it is
	// asked: the page hears about it on the two events below, and a blur or a
	// hidden tab that finds a mark still owed says it now, while it is honestly
	// a place this device drew. Coming back marks nothing new on its own.
	function sync_front() {
		const was = front;
		front = in_front();
		if (was && !front) marks.flush();
	}

	onMount(sync_front);
	// Leaving the notes — the tab, the island, a page load — spends the mark
	// now rather than losing the rows just drawn.
	onDestroy(() => marks.flush());

	const on_remove = () =>
		actions.chunks.del(selected).then(() => (selected = undefined));
	const on_add = () => {
		actions.chunks.new();
	};
	const on_click = (node) => {
		if (!node) return;
		if (selected) {
			if (selected.includes(node.id))
				selected = selected.filter((v) => v !== node.id);
			else {
				selected.push(node.id);
				selected = selected;
			}
		} else {
			$editing_id$ = node.id;
		}
	};
</script>

<svelte:window on:resize={onresize} on:focus={sync_front} on:blur={sync_front} />
<svelte:document on:visibilitychange={sync_front} />
<Chunks chunks={chunks_slice} {selected} let:chunk>
	<div class="clickable" on:click={() => on_click(chunk)} />
	<div slot="footer" style="margin-top: 1em;opacity:0.7;text-align:center;">
		{#if chunks_shown < ($chunks?.length ?? 0)}
			Scroll for more... 🖱️👇
		{:else}
			--- end ---
		{/if}
	</div>
</Chunks>

<SelectedButtons bind:selected {on_add} {on_remove} />

<slot />

<style>
	.clickable {
		position: absolute;
		width: 100%;
		height: 100%;
		top: 0;
		left: 0;
	}
</style>
