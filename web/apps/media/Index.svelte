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
	import Views from "./Views.svelte";
	import { actions, db, editing_id$, lens$, search$, kind$, sort$, view_list$ } from "./store";
	import Details from "./Details.svelte";
	import notifications from "@stores/notifications";
	import Drawer from "./Drawer.svelte";
	import { identity$ } from "@stores/chrome";
	import { user_assert_logged_in, user_claims } from "@stores/user";
	import { bytes_to_pretty } from "@utils/utils";
	import { drop_dir } from "./drop_paths";
	import { filing_line } from "./librarian";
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
	 * how far the librarian has got (`filing_line`, off `GET /lanli/stats`).
	 * A dip to 0 is not an ending — an empty queue that *stays* empty is.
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
	 * one — lanli is optional, and a refusal here is silence, never a red
	 * banner about a service this box was never asked to have.
	 */
	let stats;

	const ask = () =>
		fetchE("/lanli/stats")
			.then((r) => r.json())
			.then((v) => (stats = v))
			.catch(() => {});

	function note(line, timeout) {
		if (!line) return;
		not_id = notifications.add({ value: line, id: not_id, timeout });
	}

	function settle() {
		done_timer = undefined;
		working = false;
		clearInterval(ask_timer);
		ask_timer = undefined;
		// One last ask, so the closing count is the finished one
		ask().then(() => note(filing_line(stats, { settled: true }), 6000));
	}

	$: {
		if (tasks) {
			clearTimeout(done_timer);
			done_timer = undefined;
			if (!working) {
				working = true;
				ask();
				ask_timer = setInterval(ask, ASK_MS);
			}
		} else if (working && !done_timer) {
			done_timer = setTimeout(settle, SETTLED_MS);
		}
	}
	// The line follows whichever number moved last, and is sticky while the
	// box is busy: it is the one thing on screen that says "still going".
	$: if (working) note(filing_line(stats, { settled: false }), 0);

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
		lens$.set("timeline");
		search$.set("");
		kind$.set("");
		sort$.set("created");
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
	 * items must be read before the first `await`: the list empties once the
	 * event is over.
	 */
	async function drop(ev) {
		// Prevent default behavior (Prevent file from being opened)
		ev.preventDefault();
		dragging = 0;

		let drops = [];

		if (ev.dataTransfer.items) {
			// Use DataTransferItemList interface to access the file(s)
			const taken = [...ev.dataTransfer.items]
				.filter((v) => v.kind === "file")
				.map((v) => ({ entry: v.webkitGetAsEntry?.() ?? null, file: v.getAsFile() }));
			try {
				drops = (
					await Promise.all(
						taken.map(({ entry, file }) =>
							entry ? walk(entry) : file ? [{ file, path: "" }] : [],
						),
					)
				).flat();
			} catch {
				notifications.add({ value: "Couldn't read that folder.", timeout: 5000 });
				return;
			}
		} else {
			// Use DataTransfer interface to access the file(s)
			drops = [...ev.dataTransfer.files].map((file) => ({ file, path: "" }));
		}
		if (drops.length) actions.media.post_many(drops);
	}

	/**
	 * Every file under an entry, with where it sat. `readEntries` answers a
	 * batch at a time — it's done when a batch comes back empty.
	 */
	async function walk(entry) {
		if (entry.isFile) {
			const file = await new Promise((res, rej) => entry.file(res, rej));
			return [{ file, path: drop_dir(entry.fullPath) }];
		}
		if (!entry.isDirectory) return [];
		const reader = entry.createReader();
		const out = [];
		for (;;) {
			const batch = await new Promise((res, rej) => reader.readEntries(res, rej));
			if (!batch.length) break;
			for (const child of batch) out.push(...(await walk(child)));
		}
		return out;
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
		<!-- Views (docs/kurji.md): the builder and the built page both live
		     under one splat — a room beside Library/Albums/Attic, not a new
		     island (the phase 7 brief). -->
		<Route path="views/*rest" component={Views} />
		<Route component={All} />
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
