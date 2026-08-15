<script>
	/**
	 * The instance badge: which box this is.
	 *
	 * A fact, not a destination — so it is never inside the frame's anchor. On
	 * the ring it sits in the hole, which is not the rim; the train has no hole,
	 * so it rides the bottom of the frame and is drawn *before* the gears, and
	 * therefore sits behind one rather than papering over it.
	 */
	export let host = "";
	/** cap height, in module units — sized off the frame by the caller */
	export let font = 0;
	/** `[x, y]` to sit at, or null to use the group you are already in */
	export let at = null;
</script>

{#if host && font}
	<g transform={at ? `translate(${at[0]},${at[1]})` : undefined}>
		<text y={-font * 0.5} font-size={font * 0.85} class="label">Instance at</text>
		<text y={font} font-size={font} class="host">{host}</text>
	</g>
{/if}

<style>
	.label {
		fill: var(--text-muted);
	}
	.host {
		fill: var(--code);
	}
</style>
