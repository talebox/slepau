<script>
	/**
	 * Auth's root — the same component through either door (docs/ui/plan.md,
	 * step 4+). See `chunk/Index.svelte` for the contract.
	 *
	 * **The destroy contract.** Nothing to release: auth holds no socket and
	 * keeps no module-scope state — `store.js` is actions and vocabulary, and
	 * every page below fetches into its own locals. Unmounting this root is the
	 * whole of it.
	 *
	 * The gate is here because this is the panel: sites, people, and the
	 * ceremonies that rewrite the placement doc. Behind its own door `index.js`
	 * asks before mounting; in the shell there is no such moment.
	 *
	 * **The wrapper.** `index.scss` is auth's own door only — the shell links
	 * its own stylesheet — so the panel's shared furniture (the slices, the way
	 * back up, the two verdict buttons) lives in this component's style block
	 * instead, scoped to `.panel`. Global because the markup wearing those
	 * classes belongs to the pages below this one; scoped to the wrapper
	 * because `.bad` and `.good` are words other islands use too, and an
	 * outline leaking onto chunk's dot is not a thing anyone would think to
	 * look for.
	 */
	import { Router, Route } from "@deps/routing";
	import { BASE } from "./base";
	import Gate from "@comps/Gate.svelte";
	import { user_assert_admin } from "@stores/user";
	import Notifications from "@comps/Notifications.svelte";
	import Sites from "./Sites.svelte";
	import Users from "./Users.svelte";
	import Invites from "./Invites.svelte";
	import Admins from "./Admins.svelte";
	import Federation from "./Federation.svelte";
	import NodeInvites from "./NodeInvites.svelte";
	import Flip from "./Flip.svelte";
	import Pins from "./Pins.svelte";
</script>

<Notifications />
<div class="panel">
	<Gate assert={user_assert_admin}>
		<Router basepath={BASE}>
			<Route component={Sites} />
			<Route path="admins" component={Admins} />
			<Route path="sites/:site_id/users" component={Users} />
			<Route path="sites/:site_id/invites" component={Invites} />
			<!-- The ceremonies. Each page rewrites the placement doc and signs
			     the next epoch — see web/apps/auth/store.js. -->
			<Route path="fed" component={Federation} />
			<Route path="fed/invites" component={NodeInvites} />
			<Route path="fed/flip" component={Flip} />
			<Route path="fed/pins" component={Pins} />
		</Router>
	</Gate>
</div>

<style>
	.panel :global(.slices) {
		display: flex;
		flex-flow: column;
		gap: 1em;
		align-items: center;
		width: 100%;
		justify-content: stretch;
	}

	.panel :global(.slice) {
		margin: 0;
		width: 100%;
		padding: 0.5em 1em;
		border-radius: 6px;
		outline: 1px solid grey;
	}

	.panel :global(.slice > summary) {
		width: 100%;
		display: flex;
		flex-flow: row;
		gap: 0.5em;
		align-items: center;
		padding: 0;
		margin: 0;
		background: initial;
	}

	.panel :global(details) {
		margin: 0;
	}

	.panel :global(details[open].slice > summary) {
		margin-bottom: 1em;
	}

	.panel :global(details.slice > summary::before) {
		content: "🔺";
		transform: rotate(90deg);
	}

	.panel :global(details[open].slice > summary::before) {
		transform: rotate(180deg);
	}

	.panel :global(.new) {
		background: initial;
	}

	/* The way back up — every panel page below the root carries one. */
	.panel :global(a.back) {
		display: inline-block;
		margin-bottom: 0.5em;
		font-size: 0.9em;
		opacity: 0.8;
	}

	.panel :global(.bad) {
		outline: 1px solid color-mix(in oklch, var(--tone-bad) 55%, transparent);
	}

	.panel :global(.good) {
		outline: 1px solid color-mix(in oklch, var(--tone-ok) 55%, transparent);
	}
</style>
