<script>
	/**
	 * A name in a panel. Tap it and every panel repaints filtered by it —
	 * chips are how you zoom here (docs/ui/vreji.md, "The one screen").
	 */
	import { add_chip } from "./store";

	/** "user" | "ip" | "id" | "key" */
	export let kind;
	export let value;
</script>

<button
	class="chip-add"
	title="Filter by {kind}: {value}"
	on:click={() => add_chip(kind, value)}><slot>{value}</slot></button
>
