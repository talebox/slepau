<script>
	/**
	 * Media's drawer. Like chunk's, it used to carry a user card and a Logout
	 * that were the system's, not media's — those are `@comps/Identity.svelte`
	 * now, in the chrome, or here when this door is opened on its own.
	 *
	 * What's left is nothing yet: media has one view. It stays because the
	 * drawer is where media's views will hang, and because a standalone door
	 * still needs a way out.
	 */
	import { IN_SHELL } from "@utils/base";
	import Drawer from "@comps/Drawer.svelte";
	import Identity from "@comps/Identity.svelte";
</script>

{#if !IN_SHELL}
	<Drawer>
		<div style="font-size:1rem">
			<Identity variant="panel" />
		</div>
	</Drawer>
{/if}
