<script>
	import { Router, Route, Link } from "@deps/routing";
	import { BASE } from "./base";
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
