<script>
	import { onMount, onDestroy } from "svelte";
	import { at } from "../base";
	import { Router, Route, navigate, globalHistory } from "routing";
	import Notes from "./Notes.svelte";
	import Edit from "./Edit.svelte";
	import Well from "./Well.svelte";
	import Drawer from "../comps/Drawer.svelte";
	import Status from "@comps/Status.svelte";
	import Graph from "./Graph.svelte";
	import { db, editing_id$ } from "../store";
	import { watch_edit_url } from "./edit_url.js";
	import { get } from "svelte/store";
	import Calendar from "./Calendar.svelte";
	import Alarms from "./Alarms.svelte";
	import Clock from "./Clock.svelte";
    import Table from "../comps/Table.svelte";
    import TableHtml from "../comps/TableHTML.svelte";
    import Conflicts from "./Conflicts.svelte";
	import Trash from "./Trash.svelte";
	import History from "./History.svelte";

	let user$ = db.subscribeToUser();
	let user = get(user$);
	$: {
		user = $user$;
	}

	// Will boot user to login if cookie is false or server said this client is "public"
	// $: if (user?.user === "public") {
	// 	navigate("/login", { replace: true });
	// }
	// The editor's address (`./edit_url.js`): the overlay's open state and the
	// `?edit=<id>` query follow one another for the island's life, so a reload
	// comes back on the note. Mounted here, with the island's other furniture,
	// because this component lives across every screen the overlay does.
	onMount(() => watch_edit_url(globalHistory, editing_id$));
	/** **The landing dies with the island** (`:50`): `navigate` is `routing`'s own,
	 *  not this component's, so a 50 ms `setTimeout` left behind by an island that
	 *  unmounted still moved the page — the reader left, and the new island was
	 *  told to go where the old one's address said. */
	let landing = 0;
	onDestroy(() => clearTimeout(landing));

	export let location;
	$: {
		// The app's root has no view of its own — land on the well.
		//
		// **With its query** (owner, 2026-11-02): `/app/chunk?edit=<id>` is a
		// real address — a served page's edit button is one, and so is any link
		// into a note — and the plain `at("/well/")` threw the query away, so the
		// reader landed on the well with the editor shut. A landing that keeps
		// only the path is a landing that loses what the link said.
		if ([at(), at("/")].includes(location?.pathname)) {
			const query = location?.search ?? "";
			clearTimeout(landing);
			landing = setTimeout(() => navigate(`${at("/well/")}${query}`, { replace: true }), 50);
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
	<!-- The table opens with its row button at 0,0 — not chunk's to indent
	     (it is shared with the editor), so the route drops it below the gear
	     (docs/ui/chrome.md). -->
	<Route path="table">
		<div class="notch-drop"><TableHtml /></div>
	</Route>

	<Route path="conflicts" component={Conflicts} />
	<!-- The undo window (docs/timeline.md Phase 3): what you deleted lately,
	     and a note's steps back — the editor's history door lands here. -->
	<Route path="trash" component={Trash} />
	<Route path="history/:id" component={History} />

	<Route path="well/:?id" component={Well} />
	<Route path="graph/:?id" component={Graph} />
	<!-- The flat, all-visible-notes listing (the drawer's Notes row). Not the
	     island's landing — that is the well — but the one screen that shows
	     every note at once, so it is the one that must page its draw. -->
	<Route path="notes" component={Notes} />
</Router>
<!-- No search key of chunk's own: the chrome's overlay answers Ctrl-K on every
     island, scoped to this one (`@comps/Search.svelte`; chunk's source is
     `../search.js`). Ctrl-F is the browser's find and nothing here takes it. -->

<!-- No SyncStatus header here: in the shell the chrome shouts honesty for
     every island, and on the standalone door the widget has no bridge, so it
     could only repeat what the bottom-centre Status dot already says — two
     indicators for one fact is how they end up disagreeing. -->
