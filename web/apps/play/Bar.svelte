<script>
	/**
	 * **The playground's bar** — the stage's own door onto the drawing the
	 * app really ships (`@comps/SlabBar.svelte`). It exists so a tuning made
	 * in play (`Strips.svelte` here) lands in the bar kurji draws instead of
	 * in a copy of it (the two were identical markup, CSS and `fits` until
	 * the audit that made this file a caller).
	 *
	 * The contract stays the playground's, word-shaped: a slab is
	 * `{word, label, n, css}` and every hook is handed the word. The shared
	 * drawing takes the slab; the unwrapping is all this file does.
	 */
	import SlabBar from "@comps/SlabBar.svelte";

	/** `{ slabs: [{word, label, n, css}], rest, total, words }` */
	export let bar;
	/** `(word) => boolean` */
	export let chosen = () => false;
	export let on_hover = () => {};
	export let on_out = () => {};
	export let on_take = () => {};

	const by_word = (fn) => (s) => fn(s.word);
</script>

<SlabBar
	{bar}
	colour={(s) => s.css ?? "var(--text-muted)"}
	chosen={by_word(chosen)}
	on_hover={by_word(on_hover)}
	{on_out}
	on_take={by_word(on_take)}
/>
