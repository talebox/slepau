<script>
	import { Router, Route, Link } from "@deps/routing";
	import { BASE } from "./base";
	import Status from "@comps/Status.svelte";

	import Notifications from "@comps/Notifications.svelte";
	import All from "./All.svelte";
	import { actions, db } from "./store";
	import Details from "./Details.svelte";
	import notifications from "@stores/notifications";
	import Drawer from "./Drawer.svelte";

	const tasks$ = db.subscribeTo("tasks", { init_with: 0 });
	$: tasks = $tasks$;
	let not_id;
	let had_tasks = false;
	$: {
		// Only notify on transitions; the initial 0 isn't a "done" event
		if (tasks) {
			had_tasks = true;
			not_id = notifications.add({
				value: `Tasks queued ${tasks}.`,
				id: not_id,
				timeout: 0,
			});
		} else if (had_tasks) {
			had_tasks = false;
			not_id = notifications.add({
				value: "Tasks done!",
				id: not_id,
				timeout: 3000,
			});
		}
	}

	let dragging = 0;
	function dragenter(ev) {
		if (ev.dataTransfer?.types?.includes("Files")) dragging++;
	}
	function dragleave() {
		if (dragging > 0) dragging--;
	}
	function dragover(ev) {
		// Prevent default behavior (Prevent file from being opened)
		ev.preventDefault();
	}
	function drop(ev) {
		// Prevent default behavior (Prevent file from being opened)
		ev.preventDefault();
		dragging = 0;

		let files = [];

		if (ev.dataTransfer.items) {
			// Use DataTransferItemList interface to access the file(s)
			files = [...ev.dataTransfer.items]
				.filter((v) => v.kind === "file")
				.map((v) => v.getAsFile());
		} else {
			// Use DataTransfer interface to access the file(s)
			files = [...ev.dataTransfer.files];
		}
		actions.media.post_many(files);
	}
</script>

<svelte:body
	on:drop={drop}
	on:dragover={dragover}
	on:dragenter={dragenter}
	on:dragleave={dragleave}
/>

<Notifications />
<Status />
<Drawer />

<Router basepath={BASE}>
	<Route component={All} />
</Router>

<Details />

{#if dragging}
	<div class="drop-overlay">Drop files to upload 📤</div>
{/if}

<style>
	.drop-overlay {
		position: fixed;
		inset: 0;
		z-index: 10;
		display: flex;
		align-items: center;
		justify-content: center;
		font-size: 2em;
		font-weight: bold;
		background: #0008;
		outline: 4px dashed var(--selection);
		outline-offset: -12px;
		pointer-events: none;
	}
</style>
