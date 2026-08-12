<script>
	/**
	 * Chunk's root — the same component through either door.
	 *
	 * Standalone it is mounted by `index.js` after the login gate; in the
	 * shell the registry mounts it into `#island` (docs/ui/plan.md, step 4).
	 * Nothing here knows which: `BASE` answers where its routes live, and the
	 * chrome above it is either the page's or the shell's.
	 *
	 * **The destroy contract.** Nothing here releases a socket, because
	 * nothing here holds one: chunk's connection is open exactly as long as
	 * something is watching a view, which Svelte's own store contract already
	 * tracks (see `@stores/socket`). Unmounting this root unsubscribes every
	 * view under it, and the socket lets go on its own after a grace.
	 *
	 * The one subscription that isn't a view's is conflicts, watched app-wide
	 * so a copy landing announces itself whatever page you're on. It belongs
	 * to the island's life, so it starts here and ends with it.
	 */
	import { onDestroy } from "svelte";
	import { Router, Route } from "@deps/routing";

	import { BASE } from "./base";
	import { watch_conflicts } from "./store";
	import Views from "./pages/Views.svelte";
	import Edit from "./pages/Edit.svelte";
	import Settings from "./pages/Settings.svelte";
	import Notifications from "@comps/Notifications.svelte";

	onDestroy(watch_conflicts());
</script>

<Notifications />
<div class="main">
	<Router basepath={BASE}>
		<Route component={Views} />
		<Route path="settings/*" component={Settings} />

		<!-- Edit URL -->
		<Route path="edit/:id" component={Edit} />
		<!-- Public Previews -->
		<!-- <Route path="preview/:id" component={Preview} /> -->
	</Router>
</div>

<style>
	.main {
		position: relative;
	}
</style>
