<script>
	/**
	 * Media's root — the same component through either door (docs/ui/plan.md,
	 * step 5). See `chunk/Index.svelte`: the contract is the same one.
	 *
	 * **The destroy contract.** No socket is released here because none is
	 * held: the `tasks` subscription below is this component's, so unmounting
	 * it lets the connection go on its own (`@stores/socket`). What does need
	 * saying goodbye is the state that outlives a mount — the room's
	 * `question$`/`view_id$`/`rail_open$` (`docs/room.md` §1), `editing_id$`
	 * and `view_list$` all live in the module, so coming back to media
	 * would otherwise reopen the lightbox on whatever you were last looking
	 * at and narrow the room by a question you can no longer see — and the
	 * queued-tasks notification, which has `timeout: 0` and would sit in the
	 * chrome forever with no island left to take it down.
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
	import Room from "./Room.svelte";
	import Albums from "./Albums.svelte";
	import Attic from "./Attic.svelte";
	import Views from "./Views.svelte";
	import { actions, db, editing_id$, view_list$, question$, view_id$, rail_open$, blank_question } from "./store";
	import Details from "./Details.svelte";
	import notifications from "@stores/notifications";
	import Drawer from "./Drawer.svelte";
	import { identity$ } from "@stores/chrome";
	import { user_assert_logged_in, user_claims } from "@stores/user";
	import { bytes_to_pretty } from "@utils/utils";
	import { drops_from_data_transfer } from "./drop_paths";
	import { Filing } from "./librarian";
	import { lanli, may_poll, paced } from "./lanli";
	import { fetchE } from "@utils/network";

	/**
	 * **The queue is the signal, not the message.**
	 *
	 * `tasks` is media's derive queue — one webp per photo, low-level and
	 * loud: a thousand-photo ingest ran it 1→0→1 for eight minutes, and a
	 * notification on that edge alternated "Tasks queued 1."/"Tasks done!"
	 * the whole way. It is also the wrong question. What a person wants to
	 * know after handing the box a folder is *when they can find the thing
	 * again*, which is the librarian's business, not the converter's.
	 *
	 * So the queue only says **whether the box is busy**, and the line says
	 * what this run filed (`Filing`, off `GET /lanli/stats`'s `facts`). A dip
	 * to 0 is not an ending — an empty queue that *stays* empty is.
	 */
	const tasks$ = db.subscribeTo("tasks", { init_with: 0 });
	$: tasks = $tasks$;

	/** How long the queue must stay empty before the work is done. */
	const SETTLED_MS = 4000;
	/** How often to ask the librarian while the box is busy. */
	const ASK_MS = 3000;

	let not_id;
	let working = false;
	let done_timer;
	let ask_timer;
	/**
	 * The librarian's last answer, or `undefined` on a box that doesn't run
	 * one — lanli is optional, and a *missing* one is silence here, never a
	 * red banner about a service this box was never asked to have. A
	 * *refusing* one is a different fact, and the door names its wait: the
	 * poll goes through the one bucket every lanli view shares (`lanli.js`),
	 * so a refusal holds it until the server's own number is out instead of
	 * asking into the bucket a walk needs. Nothing here says "refused" —
	 * the busy line is a courtesy, and a stale count beats a refused walk;
	 * the inspector is where a refusal is owed a line. The number here is
	 * only what a refused *closing* ask falls back on — the baseline and the
	 * spoken count are the `Filing` run's (`librarian.js`).
	 */
	let stats;

	/**
	 * This run's bookkeeping — the count its first answer held, and the delta
	 * it has already said. Replaced the moment the queue goes busy again, so
	 * a run never speaks the last run's number as news.
	 */
	let filing = new Filing();

	const stats_ask = paced(lanli, () => fetchE("/lanli/stats").then((r) => r.json()));

	/** The poll: nothing while the lightbox is up — browsing has the bucket */
	const ask = () => {
		if (!may_poll(lanli, !!$editing_id$)) return Promise.resolve();
		const f = filing;
		return stats_ask()
			.then((v) => {
				// A late answer must not speak for the run that replaced this one,
				// nor after this one has settled and said its closing line
				if (f !== filing || !working) return;
				stats = v;
				// Sticky while busy: the one thing on screen that says the
				// librarian is still going, and only when a count moved
				note(f.answer(v), 0);
			})
			.catch(() => {});
	};

	function note(line, timeout) {
		if (!line) return;
		not_id = notifications.add({ value: line, id: not_id, timeout });
	}

	function settle() {
		done_timer = undefined;
		working = false;
		clearInterval(ask_timer);
		ask_timer = undefined;
		// One last ask, so the closing line has the finished count. It skips
		// the lightbox rule (`ask`'s) — the closing number is the one thing
		// worth one more ask — but not the door's own pacing. A refused last
		// ask closes on the count the run last saw.
		const f = filing;
		const close = (v) => {
			if (f !== filing) return;
			if (v !== undefined) stats = v;
			note(f.close(stats), 6000);
		};
		stats_ask().then(close, () => close());
	}

	$: {
		if (tasks) {
			clearTimeout(done_timer);
			done_timer = undefined;
			if (!working) {
				working = true;
				filing = new Filing();
				ask();
				ask_timer = setInterval(ask, ASK_MS);
			}
		} else if (working && !done_timer) {
			done_timer = setTimeout(settle, SETTLED_MS);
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
		// The raw stats ride along for the popover's "uploads / attic" line
		// (Identity.svelte reads `stats.gallery`/`stats.stowed` when the
		// server sends the grown shape; the old plain `{size}` stays quiet).
		stats: $user$,
	});

	onDestroy(() => {
		identity$.set(null);
		editing_id$.set(undefined);
		question$.set(blank_question());
		view_id$.set(null);
		rail_open$.set(false);
		view_list$.set([]);
		clearTimeout(done_timer);
		clearInterval(ask_timer);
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
	/**
	 * Files or folders. A folder is walked, and each file carries where it
	 * sat — `{file, path}`, path relative to the drop root with the folder's
	 * own name first (`Photos 2019/june`; a file dropped bare is `""`) — so
	 * media can file the folder as one group (docs/lanli.md, Groups). The
	 * walk itself is `drop_paths.js`'s `drops_from_data_transfer`, shared
	 * with a view's own drop (`ViewPage.svelte`) — the items are read
	 * before the first `await` inside it: the list empties once the event
	 * is over.
	 */
	async function drop(ev) {
		// Prevent default behavior (Prevent file from being opened)
		ev.preventDefault();
		dragging = 0;

		let drops;
		try {
			drops = await drops_from_data_transfer(ev.dataTransfer);
		} catch {
			notifications.add({ value: "Couldn't read that folder.", timeout: 5000 });
			return;
		}
		if (drops.length) actions.media.post_many(drops);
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
		<!-- The Attic (docs/anchor.md, M2b): your machines' files, read-only.
		     The splat is the walk — folder names from the root. -->
		<Route path="attic/*rest" component={Attic} />
		<!-- Albums (anchor wave 2c): notes surfaced as galleries — the shelf,
		     and one album open at `/albums/<note id>`. -->
		<Route path="albums/*rest" component={Albums} />
		<!-- The shelf (docs/room.md §1): manage/rename/delete. The splat also
		     carries the old `new`/`{id}`/`{id}/edit` addresses, redirected
		     into the room. -->
		<Route path="views/*rest" component={Views} />
		<!-- The room (docs/room.md §1): one component through both doors —
		     a saved question at `v/{id}`, the Library at the base. -->
		<Route path="v/:id" component={Room} />
		<Route component={Room} />
	</Router>

	<Details />

	{#if dragging}
		<div class="drop-overlay">Drop files or folders to upload 📤</div>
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
