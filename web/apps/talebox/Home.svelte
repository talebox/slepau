<script>
	/**
	 * The machine — the gear mural, now the launcher (docs/ui/plan.md,
	 * "The gears"). One computed component (`Gears.svelte`), used hero-sized
	 * here (the guest door's pitch and the member's home island) and as the
	 * small chrome mark. The old hand-placed three retire.
	 *
	 * Nothing to size here: `Gears` insets itself into its parent, and both
	 * mounts already are a positioned box of the right size — `#app` on the
	 * guest door, `#island` in the shell.
	 */
	import Gears from "@comps/Gears.svelte";

	/** true on the guest door: the train snaps to the top and fades below */
	export let door = false;
</script>

<Gears variant="hero" {door} />
