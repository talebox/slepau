<script>
	import { onMount } from "svelte";
	import { actions, db, editing_id$ } from "../store";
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

	// ── Reading is opening, not listing (`docs/notes.md`, "What is new for
	// me") ── This page draws the flat listing, and **listing it does not count
	// as reading it**: a note is read where it is open in front, in
	// `pages/Edit.svelte` (`read.js`). This page marks nothing. The gear itself
	// is the box's (`store.js::unread$`), from the `unread` each row carries.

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

<svelte:window on:resize={onresize} />
<div class="serration-pad"></div>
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
