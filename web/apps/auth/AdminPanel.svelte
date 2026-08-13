<script>
	/**
	 * The admin panel — auth's gated routes, split out of `Index.svelte` so the
	 * account page (`Account.svelte`) can sit beside it without inheriting the
	 * admin gate.
	 *
	 * `Index.svelte` is now a thin outer router: `account` → Account (every
	 * member), everything else → here. The gate (`user_assert_admin`) wraps this
	 * whole component, so a non-admin landing on `/app/auth/` still gets the
	 * panel's "you're not an admin" message — same as before the split.
	 *
	 * The panel's shared furniture (the slices, the way back up, the two verdict
	 * buttons) lives in this component's style block scoped to `.panel`, global
	 * because the markup wearing those classes belongs to the pages below.
	 */
	import { Router, Route } from "routing";
	import { BASE } from "./base";
	import Gate from "@comps/Gate.svelte";
	import { user_assert_admin } from "@stores/user";
	import Sites from "./Sites.svelte";
	import Users from "./Users.svelte";
	import Invites from "./Invites.svelte";
	import Admins from "./Admins.svelte";
	import Federation from "./Federation.svelte";
	import NodeInvites from "./NodeInvites.svelte";
	import Flip from "./Flip.svelte";
	import Pins from "./Pins.svelte";
</script>

<Gate assert={user_assert_admin}>
	<div class="panel">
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
	</div>
</Gate>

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
