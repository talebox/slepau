<script>
	/**
	 * Samn's root — the same component through either door (docs/ui/plan.md,
	 * step 9). See `chunk/Index.svelte` for the contract.
	 *
	 * **The destroy contract.** The socket lets go on its own: the `commands`
	 * subscription below is this component's, so unmounting the root
	 * unsubscribes it (`@stores/socket`). What outlives a mount is the queued-
	 * commands notification and `editing_id$`, which lives in the module — come
	 * back to samn and it would open the node you were editing an hour ago.
	 *
	 * The gate is here because this is the box's radios, and only a super admin
	 * may touch them. Behind its own door `index.js` asks before mounting; in
	 * the shell there is no such moment.
	 */
	import { onDestroy } from "svelte";
	import { Router, Route, Link, navigate } from "routing";
	import { BASE } from "./base";
	import Gate from "@comps/Gate.svelte";
	import { user_assert_super } from "@stores/user";
	import Status from "@comps/Status.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import NodeDetails from "./NodeDetails.svelte";
	import All from "./All.svelte";
	import notifications from "@stores/notifications";
	import { db, editing_id$ } from "./store";
	import Schedule from "./Schedule.svelte";

	function getProps({ isCurrent }) {
		return {
			style: `font-weight:${isCurrent ? "bold" : "initial"}`,
		};
	}

	const commands$ = db.subscribeTo("commands", { init_with: [] });
	$: commands = $commands$;
	let not_id;
	$: {
		if (commands.length) {
			not_id = notifications.add({
				value: `${commands.length} ${commands.length > 1 ? "commands" : "command"} queued.`,
				id: not_id,
				timeout: commands.length ? 120 * 1000 : 1000,
			});
		} else {
			notifications.remove(not_id);
		}
	}

	onDestroy(() => {
		editing_id$.set(undefined);
		if (not_id) notifications.remove(not_id);
	});
</script>

<Status />
<Notifications />
<Gate assert={user_assert_super} what="This is the sensor room.">
	<Router basepath={BASE}>
		<nav class="nav">
			<Link {getProps} to="./">Dash</Link>
			<Link {getProps} to="schedule">Schedule</Link>
		</nav>

		<Route path="node/:id" component={NodeDetails} />
		<Route path="schedule" component={Schedule} />
		<Route component={All} />
	</Router>
</Gate>

<style>
	.nav {
		display: flex;
		justify-content: space-around;
		margin-bottom: 24px;
	}
</style>