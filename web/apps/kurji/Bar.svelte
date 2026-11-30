<script>
	/**
	 * **Kurji's bar** — the rail's own door onto the shared drawing
	 * (`@comps/SlabBar.svelte`): the same markup, CSS and `fits` the
	 * playground's stage mounts (`apps/play/Bar.svelte`), so a tuning made
	 * there is a tuning made here.
	 *
	 * The contract stays kurji's, slab-shaped: a slab is
	 * `{key, filter, word, label, n}` and the hooks take the slab, with its
	 * colour asked by the word.
	 */
	import SlabBar from "@comps/SlabBar.svelte";

	/** `slab_bar`'s answer: `{slabs: [{key, filter, word, label, n}], rest, total, words}` */
	export let bar;
	/** `(slab) => string` — the slab's own colour. */
	export let colour = () => "var(--text-muted)";
	/** `(slab) => boolean` */
	export let chosen = () => false;
	export let on_hover = () => {};
	export let on_out = () => {};
	export let on_take = () => {};
</script>

<SlabBar {bar} {colour} {chosen} {on_hover} {on_out} {on_take} />
