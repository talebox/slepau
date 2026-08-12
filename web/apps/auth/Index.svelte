<script>
	import { Router, Route, Link, navigate } from "@deps/routing";
	import { BASE } from "./base";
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
<Router basepath={BASE}>
	<Route component={Sites} />
	<Route path="admins" component={Admins} />
	<Route path="sites/:site_id/users" component={Users} />
	<Route path="sites/:site_id/invites" component={Invites} />
	<!-- The ceremonies. Each page rewrites the placement doc and signs the
	     next epoch — see web/apps/auth/store.js. -->
	<Route path="fed" component={Federation} />
	<Route path="fed/invites" component={NodeInvites} />
	<Route path="fed/flip" component={Flip} />
	<Route path="fed/pins" component={Pins} />
</Router>
