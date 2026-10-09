<script>
	/**
	 * The third line: *is the house alive?* — the story sentence.
	 *
	 * Every number in it is window-honest, straight out of `/query` over the
	 * window the control surface is set to. Every name in it is a chip-adder.
	 * No inline spark: the bar chart below carries the window's shape, and a
	 * second copy of it up here said nothing twice.
	 *
	 * The empty box plays the dialect once (`loop=false`): *"Nobody's been by
	 * yet."* is atoms not-yet-traced, and the empty state is the identity
	 * animation — the one place a working screen gets motion, because it isn't
	 * working yet.
	 */
	import Atoms from "@comps/Atoms.svelte";
	import Chip from "./Chip.svelte";
	import { room$ } from "./store";

	$: d = $room$.data;
</script>

{#if d}
	<p class="line story">
		<span class="mark" aria-hidden="true" />
		<span class="text">
			{#if d.story}
				{d.story.pre}{d.story.people}, {d.story.visits}{#if d.story.top_app}, mostly
					<Chip kind="key" value="{d.story.top_app}_%">{d.story.top_app}</Chip
					>{/if}{#if d.story.top_user}
					; <Chip kind="user" value={d.story.top_user} /> was busiest{/if}.
			{:else}
				{d.story_zero}
				<span class="story-atoms"><Atoms loop={false} width={160} /></span>
			{/if}
		</span>
	</p>
{/if}
