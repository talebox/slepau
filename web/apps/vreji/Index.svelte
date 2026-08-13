<script>
	/**
	 * Vreji's root — the same component through either door (docs/ui/plan.md,
	 * step 9). See `chunk/Index.svelte` for the contract.
	 *
	 * **The destroy contract.** Nothing to release: vreji holds no socket, and
	 * every fetch it makes belongs to a component under this one. What it does
	 * need that chunk doesn't is a gate — this is the box's activity log, and
	 * only a super admin may read it. The shell has no moment to ask at, so
	 * the root asks (`Gate`).
	 */
	import { Router, Route, Link } from "routing";
	// The island's own furniture (nav, filters, chart tweaks). Imported here —
	// not by a door's html — so it rides the island's lazy bundle through the
	// only door there is.
	import "./island.scss";
	import { BASE } from "./base";
	import Gate from "@comps/Gate.svelte";
	import { user_assert_super } from "@stores/user";
	import Notifications from "@comps/Notifications.svelte";
	import Status from "./Status.svelte";
	import Ips from "./Ips.svelte";
	import Details from "./Details.svelte";
	import Users from "./Users.svelte";
	import Service from "./Service.svelte";
	import Error from "./Error.svelte";
	import { actions, period, refresh, PERIODS } from "./store";

	const services = actions.services();

	function getProps({ isCurrent }) {
		return {
			style: `font-weight:${isCurrent ? "bold" : "initial"}`,
		};
	}
</script>

<Notifications />
<div class="doc">
	<Gate assert={user_assert_super}>
		{#await services then services}
			<Router basepath={BASE}>
				<nav class="nav">
					<Link {getProps} to="./">Dash</Link>
					{#each services as service}
						<Link {getProps} to={service}>{service}</Link>
					{/each}
					<Link {getProps} to="ips">Ips</Link>
					<Link {getProps} to="users">Users</Link>
					<span class="spacer" />
					<label>
						Period
						<select bind:value={$period}>
							{#each PERIODS as [value, name]}
								<option {value}>{name}</option>
							{/each}
						</select>
					</label>
					<button on:click={() => refresh.update((v) => v + 1)}>Refresh</button>
				</nav>

				<Route component={Status} />
				<Route path="details" component={Details} />
				<Route path="ips" component={Ips} />
				<Route path="users" component={Users} />
				{#each services as service}
					<Route path={service}>
						<Service {service} />
					</Route>
				{/each}
			</Router>
		{:catch err}
			<Error {err}>Couldn't load services: </Error>
		{/await}
	</Gate>
</div>
