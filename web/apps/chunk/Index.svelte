<script>
	/**
	 * Chunk's root — an island. The shell mounts it into `#island`
	 * (docs/ui/plan.md, step 4); there is no other member door
	 * (config/routes.toml `app = true`). `BASE` answers where its routes live.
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
	 *
	 * It also tells the chrome what only chunk knows about you — how much you
	 * can see, own and have made public — for the identity popover, and clears
	 * it on the way out. Same contract, other direction.
	 *
	 * **The gate.** Members only, for now (docs/ui/auth.md, "The doors that
	 * were open by accident"): a guest used to land in an empty well that 403s
	 * on the first write, and read that as a broken app rather than a locked
	 * one. Chunk does have a guest story coming — public chunks are already in
	 * the data model, and the Preview route below is a comment waiting on it —
	 * so this is deferred, not denied. When that story lands the gate softens;
	 * until then it says so out loud.
	 *
	 * **The box that scrolls.** `.main` is the island's one scroller, and it
	 * outlives the page under it — so it is also where a route change is
	 * answered: a page opens at its top (`./route.js`, `watch_scroller`).
	 */
	import { onDestroy, onMount } from "svelte";
	import { Router, Route, globalHistory } from "routing";

	import { BASE } from "./base";
	import { watch_scroller } from "./route";
	import { db, watch_conflicts } from "./store";
	import { identity$ } from "@stores/chrome";
	import Gate from "@comps/Gate.svelte";
	import { user_assert_logged_in } from "@stores/user";
	import Views from "./pages/Views.svelte";
	import Edit from "./pages/Edit.svelte";
	import Notifications from "@comps/Notifications.svelte";

	onDestroy(watch_conflicts());

	let main;
	onMount(() => watch_scroller(globalHistory, () => main));

	const user$ = db.subscribeToUser();
	$: identity$.set({
		lines: [
			["Visible", $user$?.notes_visible],
			["Owned", $user$?.notes_owned],
			["Public", $user$?.notes_owned_public],
		],
	});
	onDestroy(() => identity$.set(null));
</script>

<Notifications />
<Gate assert={user_assert_logged_in} what="This is your well.">
	<div class="main" bind:this={main}>
		<Router basepath={BASE}>
			<Route component={Views} />

			<!-- Edit URL -->
			<Route path="edit/:id" component={Edit} />
			<!-- Public Previews -->
			<!-- <Route path="preview/:id" component={Preview} /> -->
		</Router>
	</div>
</Gate>

<style>
	.main {
		position: absolute;
		inset: 0;
		overflow: auto;
	}
</style>
