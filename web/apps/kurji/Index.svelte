<script>
	/**
	 * Media's root — the same component through either door (docs/ui/plan.md,
	 * step 5). See `chunk/Index.svelte`: the contract is the same one.
	 *
	 * **The destroy contract.** No socket is released here because none is
	 * held: the `user` subscription below is this component's, so unmounting
	 * it lets the connection go on its own (`@stores/socket`). What does need
	 * saying goodbye is the
	 * state that outlives a mount — the room's
	 * `question$`/`view_id$`/`rail_open$` (`docs/room.md` §1), `editing_id$`
	 * and `view_list$` all live in the module, so coming back to media
	 * would otherwise reopen the lightbox on whatever you were last looking
	 * at and narrow the room by a question you can no longer see — and the
	 * librarian's notification, whose running line has `timeout: 0` and would
	 * sit in the chrome forever with no island left to take it down — and the
	 * ingest's run cards, whose 60 s clock is the stack's but whose *run* is
	 * this page's to look at.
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
	import Record from "./Record.svelte";
	import { actions, db, editing_id$, view_list$, question$, view_id$, rail_open$, snap$, blank_question, own_drops, stop_asks } from "./store";
	import Details from "./Details.svelte";
	import Ingest from "./Ingest.svelte";
	import { register_card } from "@comps/cards.js";
	import notifications from "@stores/notifications";
	import { drop_id } from "@stores/media";
	import Drawer from "./Drawer.svelte";
	import { identity$ } from "@stores/chrome";
	import { user_assert_logged_in, user_claims } from "@stores/user";
	import { bytes_to_pretty } from "@utils/utils";
	import { drops_from_data_transfer } from "./drop_paths";
	import { beat_wanted, finished, is_own_drop, run_notice, runs_index, runs_news, shown_call } from "./ingest";
	import { Filing } from "./librarian";
	import { lanli, may_poll, paced, is_refusal, wait_ms_of } from "./lanli";
	import { fetchE } from "@utils/network";

	// The run card is this island's own renderer, registered by name — a card
	// is never carried on the notification (`@comps/cards.js`). This runs at
	// the top of the instance script, before the `$: if ($snap$)
	// card_runs($snap$)` below can add the first notification for it.
	register_card("ingest", Ingest);

	/**
	 * **The line rides the librarian's own state, never the converter queue.**
	 *
	 * This used to watch `tasks` — media's webp derive queue — and speak when
	 * it emptied. A browse of the attic queues hundreds of thumbs
	 * (`slepau/kurji/src/db/task/mod.rs:176`), a thousand-photo ingest ran the
	 * queue 1→0→1 for eight minutes, and either way the line claimed
	 * `Librarian: N filed. Everything's searchable.` at the end of
	 * *conversions* it had nothing to do with (docs/ui/plan.md §Owed,
	 * L1 — the owner's "weirding me out").
	 *
	 * The librarian's state is its own: `GET /kurji/librarian` carries `facts`,
	 * `last_sweep.when` and `last_pass.when` (`slepau/lanli/src/db/data.rs`).
	 * A run opens on the one ingest this page can witness — a drop
	 * (`drop()`, `post_many`) — and closes on lanli's own clock: a sweep
	 * newer than the drop, and the box's `facts` count held still for
	 * `SETTLED_SECS` (`librarian.js`'s `progress_line`).
	 *
	 * `dacru`'s ingests ping `ingest/blobs` and `ingest/tree` bare
	 * (`slepau/kurji/src/ingest.rs:700,1076,1305`), and a bare ping carries no
	 * value, so no `subscribeTo` ever hears it (`web/common/stores/socket.ts`,
	 * `on_message`: only a message with a `value` sets a subscription) — the
	 * one value the server broadcasts is `tasks`
	 * (`slepau/kurji/src/db/task/mod.rs:333-335`), and that is the wrong service's. So a drop
	 * opens a run here; another machine's ingest is the box's own business,
	 * and nothing on screen claims it.
	 *
	 * **Pacing stays `lanli.js`'s**: every ask goes through `paced`, the
	 * lightbox stands the poll down (`may_poll` — browsing has the bucket),
	 * and a refusal holds the whole door. A box with no lanli at all is
	 * silence: the first answer that isn't a payload closes the run without a
	 * word.
	 */

	/** The read in flight, or `undefined` — one drop's run (`Filing`). */
	let filing;
	let ask_timer;
	let not_id;
	/** The lightbox beat: no ask goes out while it is up, but the tick stays
	 *  short so closing the lightbox resumes the read on the next beat. */
	const HOLD_MS = 3000;

	const stats_ask = paced(lanli, () => fetchE("/kurji/librarian").then((r) => r.json()));

	/** Seconds since the epoch — the clock every lanli field uses. */
	const now_secs = () => Math.floor(Date.now() / 1000);

	function note(line, timeout) {
		if (!line) return;
		not_id = notifications.add({ value: line, id: not_id, timeout });
	}

	function schedule(ms) {
		clearTimeout(ask_timer);
		ask_timer = setTimeout(ask, Math.max(ms, 1000));
	}

	/**
	 * One ask, and the beat after it. Nothing goes out while the lightbox is
	 * up (the same `may_poll` rule as before), and a refusal is the door's own
	 * wait — `paced` has already held the bucket for it, so the next beat
	 * waits it out rather than asking into the refusal. Anything else — no
	 * lanli registered, a bridge down — is a box without one: the run closes
	 * without a word.
	 */
	function ask() {
		clearTimeout(ask_timer);
		ask_timer = undefined;
		const f = filing;
		if (!f) return;
		if (!may_poll(lanli, !!$editing_id$))
			return schedule(Math.max($editing_id$ ? HOLD_MS : 0, lanli.wait_ms()));
		stats_ask().then(
			(v) => {
				// A late answer must not speak for a run that replaced this one,
				// nor after this one closed
				if (f !== filing) return;
				const now = now_secs();
				const line = f.answer(v, now);
				if (f.done) {
					// The close: the read's own line, once, then gone on its own
					if (!f.gave_up) note(line, 6000);
					return close_run(f.gave_up);
				}
				// Sticky while the read is on: the one thing on screen that says
				// the librarian is still going, and only when it has something
				// new to say
				note(line, 0);
				schedule(Math.max(f.delay(now), lanli.wait_ms()));
			},
			(e) => {
				if (f !== filing) return;
				if (is_refusal(e)) return schedule(wait_ms_of(e));
				close_run(true);
			}
		);
	}

	function close_run(quiet) {
		clearTimeout(ask_timer);
		ask_timer = undefined;
		filing = undefined;
		// A run that gave up takes its sentence with it: a sticky line about a
		// box that stopped reading would squat in the corner forever.
		if (quiet && not_id) {
			notifications.remove(not_id);
			not_id = undefined;
		}
	}

	/**
	 * The one ingest this page can witness: a drop. Opens the read's run
	 * (`librarian.js`'s `Filing`, `since` = now) and asks at once — the first
	 * answer is the run's baseline count and the line's first word. A second
	 * drop before this one is read joins the same run: the claim waits for
	 * the earliest, and the quiet clock starts again.
	 */
	function read_drop() {
		const now = now_secs();
		if (filing && !filing.done) filing.push(now);
		else filing = new Filing(now);
		ask();
	}

	// ── the ingest's own card (`docs/ingest_status.md` §4b) ──────────────────
	/**
	 * One card per run, off the box's own view. The runs arrive from
	 * `GET /kurji/ingest/runs` and `snapshot.js`'s fold (`fold_runs`) — their
	 * own one-ask door, never a page of `facts/mine` — and this island draws
	 * them: the unit is the run, because a run is the only thing with an
	 * identity and an end.
	 *
	 * The lifecycle is the diff's (`ingest.js`'s `runs_news`): a run the room
	 * has not seen (while it is still live), or one whose numbers moved, is an
	 * **event**. Every event replaces the same notification by the run's own id
	 * and re-arms its 60 s timeout; an ask that repeats the rows is not an
	 * event, so the card does not flicker or outstay 60 s of silence. Nothing
	 * here counts anything — the row is the box's own count, recomputed per
	 * ask, so an ask that missed a ping self-heals on the next one. The
	 * clock the diff measures against is the **box's own** (`snap.now`, the
	 * runs door's answer): a browser clock skew must not invent or erase an
	 * event.
	 *
	 * **A finished run is shown once.** This map dies with the mount, so it
	 * can only say what *this visit* has looked at; the run's **end** is said
	 * back to the box instead (`shown_call`), and every later visit — on this
	 * device or another — finds the row marked and stays quiet. A live run is
	 * never marked: its end is still owed its one card.
	 */
	/** The runs the last look carded, by id — what makes a refresh an event
	 * only when something moved. */
	let runs_seen = new Map();
	/** The run ids this island has in the stack, so its destroy takes them down
	 * with it — a card may outlive its room otherwise. */
	const carded = new Set();

	/**
	 * The slow beat. The news diff only runs when a snap lands, and a snap
	 * lands when something pings — but a live run's last ping may be its
	 * last event: without this, the turn to `sent`/`done`/`stopped` (and
	 * the quiet line's own clock) would never be *seen* in a room that went
	 * otherwise quiet, and the card would just fade on its 60 s timeout
	 * still saying live. While any row is live, ask the run view's own door
	 * again every `RUN_BEAT_MS` — one request, no places walk, no pages
	 * (`snapshot.js`'s `refresh_runs`, coalesced by the store) — and the
	 * next snap re-arms or drops the beat on its own (`beat_wanted`, off the
	 * box's verdict).
	 */
	const RUN_BEAT_MS = 60_000;
	let run_beat;

	function card_runs(snap) {
		const rows = snap.runs;
		// An old box's answer carries no run view at all: fold_runs left the snap
		// where it was, and the picture stays where it is too.
		if (!rows) return;
		const news = runs_news(runs_seen, rows, snap.now ?? null);
		runs_seen = runs_index(rows);
		for (const row of news) {
			if (is_own_drop(row.run, own_drops)) continue;
			carded.add(row.run);
			notifications.add({ ...run_notice(row), card: "ingest" });
			if (finished(row)) tell_shown(row.run);
		}
		clearTimeout(run_beat);
		run_beat = beat_wanted(rows) ? setTimeout(() => db.maybe_refresh_runs(), RUN_BEAT_MS) : undefined;
	}

	$: if ($snap$) card_runs($snap$);

	/** Say the card was shown, at the box's own door (`ingest.js`'s
	 * `shown_call`) — fire and forget, like the drop's goodbye: the card is
	 * already on screen, and a lost word costs one more card on the next
	 * visit, never a run. */
	function tell_shown(run) {
		const [path, init] = shown_call(run);
		fetchE(path, init).catch(() => {});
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
		clearTimeout(ask_timer);
		clearTimeout(run_beat);
		filing = undefined;
		if (not_id) notifications.remove(not_id);
		// The ingest cards are this island's too: 60 s of silence would take them
		// down anyway, but not before another island's page had a card over it.
		for (const run of carded) notifications.remove(run);
		carded.clear();
		runs_seen = new Map();
		own_drops.clear();
		// The offline poll is this island's too: a page nobody is on owes no
		// ask, and the next visit starts from the fast cadence (`store.js`).
		stop_asks();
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
		if (drops.length) {
			read_drop();
			// The batch id this page mints is the run's `arrival.batch`; kept so
			// the ingest card can stay out of the upload card's way
			// (`ingest.js`'s `is_own_drop`).
			const batch = drop_id();
			own_drops.add(batch);
			actions.media.post_many(drops, batch);
		}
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
		     into the room (`new` walks to `BASE/new`, the `+` scratch's own
		     address). -->
		<Route path="views/*rest" component={Views} />
		<!-- The room (docs/room.md §1): one component through three doors —
		     the room's own view at the base (the listing's `root`, loaded by
		     id), a saved question at `v/{id}` (`v/{root_id}` included: the
		     same room, the same view, and nothing redirects), and the `+`
		     scratch at `new` (nothing minted until it is named). -->
		<Route path="new" component={Room} scratch={true} />
		<Route path="v/:id" component={Room} />
		<!-- One record at its own address (`@utils/resolve`'s `landing_of`):
		     `/k/{media id}` — the page a search hit or a pasted `/x/{id}`
		     lands on, which opens the record in the viewer (`Record.svelte`)
		     with the room behind it, never a document of raw bytes. -->
		<Route path="k/:id" component={Record} />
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
		/* A drag's veil, on the ladder (`--z-veil`, `water.css`): over the
		   island's furniture, under anything you can act on. */
		z-index: var(--z-veil);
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
