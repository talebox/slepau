<script>
	/**
	 * The third line: *is the house alive?* — the story sentence and its
	 * inline spark.
	 *
	 * Every number in it is window-honest, straight out of `/query` over the
	 * window the control surface is set to. Every name in it is a chip-adder.
	 *
	 * The empty box plays the dialect once (`loop=false`): *"Nobody's been by
	 * yet."* is atoms not-yet-traced, and the empty state is the identity
	 * animation — the one place a working screen gets motion, because it isn't
	 * working yet.
	 */
	import Atoms from "@comps/Atoms.svelte";
	import Spark from "@comps/paint/Spark.svelte";
	import Chip from "./Chip.svelte";
	import { room$ } from "./store";

	$: d = $room$.data;
</script>

{#if d}
	<p class="line story">
		{#if d.story}
			{d.story.pre}{d.story.people}, {d.story.visits}{#if d.story.top_app}, mostly
				<Chip kind="key" value="{d.story.top_app}_%">{d.story.top_app}</Chip
				>{/if}{#if d.story.top_user}
				; <Chip kind="user" value={d.story.top_user} /> was busiest{/if}.
			{#if d.spark?.length > 1}
				<span class="story-spark">
					<Spark buckets={d.spark} width={160} height={24} />
				</span>
			{/if}
		{:else}
			{d.story_zero}
			<span class="story-spark"><Atoms loop={false} width={160} /></span>
		{/if}
	</p>
{/if}
