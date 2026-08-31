<script>
	/**
	 * Media's root — the same component through either door (docs/ui/plan.md,
	 * step 5). See `chunk/Index.svelte`: the contract is the same one.
	 *
	 * **The destroy contract.** No socket is released here because none is
	 * held: the `tasks` subscription below is this component's, so unmounting
	 * it lets the connection go on its own (`@stores/socket`). What does need
	 * saying goodbye is the state that outlives a mount — `editing_id$`,
	 * `lens$`, `search$`, `kind$` and `sort$` live in the module, so coming
	 * back to media would otherwise reopen the lightbox on whatever you were
	 * last looking at and filter the grid by a lens, search or facet you can
	 * no longer see — and the queued-tasks notification, which has `timeout: 0` and
	 * would sit in the chrome forever with no island left to take it down.
	 *
	 * **The gate.** Members only, like chunk (docs/ui/auth.md, "The doors that
	 * were open by accident"): a guest used to land in an empty library that
	 * 403s the moment they drop a file on it, and read that as a broken app
	 * rather than a locked one.
	 */
	import { onDestroy } from "svelte";
	import { Router, Route, Link } from "routing";
	import { BASE } from "./base";
	import Status from "@comps/Status.svelte";

	import Gate from "@comps/Gate.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import All from "./All.svelte";
	import Albums from "./Albums.svelte";
	import Attic from "./Attic.svelte";
	import Filing from "./Filing.svelte";
	import { actions, db, editing_id$, lens$, search$, kind$, sort$, view_list$ } from "./store";
	import Details from "./Details.svelte";
	import notifications from "@stores/notifications";
	import Drawer from "./Drawer.svelte";
	import { identity$ } from "@stores/chrome";
	import { user_assert_logged_in, user_claims } from "@stores/user";
	import { bytes_to_pretty } from "@utils/utils";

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

	// What only media knows about you, for the chrome's identity popover: the
	// quota card that used to be a drawer of its own (plan.md, step 5).
	const user$ = db.subscribeToUser();
	$: identity$.set({
		lines: [
			[
				"Media",
				$user$?.size == null
					? undefined
					: `${bytes_to_pretty($user$.size)} / ${
							user_claims.media_limit
								? bytes_to_pretty(user_claims.media_limit)
								: "\u221e"
						}`,
			],
		],
		// The raw stats ride along for the popover's "your gallery / stowed"
		// line (Identity.svelte reads `stats.gallery`/`stats.stowed` when the
		// server sends the grown shape; the old plain `{size}` stays quiet).
		stats: $user$,
	});

	onDestroy(() => {
		identity$.set(null);
		editing_id$.set(undefined);
		lens$.set("timeline");
		search$.set("");
		kind$.set("");
		sort$.set("created");
		view_list$.set([]);
		if (not_id) notifications.remove(not_id);
	});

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

<!-- Notifications stay outside: a refusal is still a page that may have
     something to say. -->
<Notifications />
<Gate assert={user_assert_logged_in} what="This is your library.">
	<Status />
	<Drawer />

	<Router basepath={BASE}>
		<!-- Machines (docs/anchor.md, M2b): your machines' files, read-only.
		     The splat is the walk — folder names from the root. -->
		<Route path="machines/*rest" component={Attic} />
		<!-- The old name still answers: links minted before the rename (and
		     the browser's own internal `/attic/…` walk links) must not break. -->
		<Route path="attic/*rest" component={Attic} />
		<!-- Albums (anchor wave 2c): notes surfaced as galleries — the shelf,
		     and one album open at `/albums/<note id>`. -->
		<Route path="albums/*rest" component={Albums} />
		<!-- Filing (M5): the librarian's suggestions — the inbox's media room.
		     Home's strip lands here; accept runs with your session, undo is
		     one tap. -->
		<Route path="filing" component={Filing} />
		<Route component={All} />
	</Router>

	<Details />

	{#if dragging}
		<div class="drop-overlay">Drop files to upload 📤</div>
	{/if}
</Gate>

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
