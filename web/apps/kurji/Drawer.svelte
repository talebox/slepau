<script>
	/**
	 * Media's drawer. Like chunk's, it used to carry a user card and a Logout
	 * that were the system's, not media's — those are `@comps/Identity.svelte`
	 * now, in the chrome, and behind a standalone door the chrome's drawer
	 * mounts that card itself.
	 *
	 * What's left is nothing yet: the lenses ride the lens bar, not a drawer.
	 * It stays because the drawer is where media's views will hang, and
	 * because a standalone door still needs a way out — the card is that.
	 * Inside the shell there is nothing to open, so there is no toggle.
	 */
	import { IN_SHELL } from "@utils/base";
	import Drawer from "@comps/Drawer.svelte";
</script>

{#if !IN_SHELL}
	<Drawer />
{/if}
