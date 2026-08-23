<script>
	import { at } from "../base";
	import { IN_SHELL } from "@utils/base";
	import { Router, Route, navigate } from "routing";
	import Notes from "./Notes.svelte";
	import Edit from "./Edit.svelte";
	import Well from "./Well.svelte";
	import Drawer from "../comps/Drawer.svelte";
	import Status from "@comps/Status.svelte";
	import Graph from "./Graph.svelte";
	import { db } from "../store";
	import Search from "./Search.svelte";
	import { get } from "svelte/store";
	import Calendar from "./Calendar.svelte";
	import Alarms from "./Alarms.svelte";
	import Clock from "./Clock.svelte";
    import Table from "../comps/Table.svelte";
    import Emojis from "@comps/Emojis.svelte";
    import TableHtml from "../comps/TableHTML.svelte";
    import Conflicts from "./Conflicts.svelte";
    import SyncStatus from "@comps/SyncStatus.svelte";

	let user$ = db.subscribeToUser();
	let user = get(user$);
	$: {
		user = $user$;
	}

	// Will boot user to login if cookie is false or server said this client is "public"
	// $: if (user?.user === "public") {
	// 	navigate("/login", { replace: true });
	// }
	export let location;
	$: {
		// The app's root has no view of its own — land on the well.
		if ([at(), at("/")].includes(location?.pathname)) {
			setTimeout(() => navigate(at("/well/"), { replace: true }), 50);
		}
	}
</script>

<Drawer />

<Edit />
<Status />
<Router>
	<Route path="calendar" component={Calendar} />
	<Route path="alarms" component={Alarms} />
	<Route path="clock" component={Clock} />
	<!-- Both of these open with a control at 0,0 — a row button, a search field
	     — and neither is chunk's to indent (one is shared with the editor, one
	     is common), so the route drops them below the gear (docs/ui/chrome.md). -->
	<Route path="table">
		<div class="notch-drop"><TableHtml /></div>
	</Route>
	<Route path="emoji">
		<div class="notch-drop"><Emojis /></div>
	</Route>

	<Route path="conflicts" component={Conflicts} />

	<Route path="well/:?id" component={Well} />
	<Route path="graph/:?id" component={Graph} />
</Router>
<Search />

<!-- Header widget: last in the DOM so it wins over the views' own top bars,
     but under the editor overlay (z-index 2). In the shell the chrome carries
     the honesty slot for every island, so this is the app door's copy only —
     two of them on one screen is the duplication the shell exists to end. -->
{#if !IN_SHELL}
	<div class="sync-header">
		<SyncStatus />
	</div>
{/if}

<style>
	.sync-header {
		position: fixed;
		top: 0;
		right: 0;
		z-index: 1;
		padding: 8px;
	}
</style>
