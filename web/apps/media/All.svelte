<script>
	/**
	 * The Library (docs/anchor.md, wave 2a) — one room, two doors.
	 *
	 * Everything you own, by the day it was taken (the capture-date
	 * ladder — EXIF and friends, never upload date), month-sectioned,
	 * newest first, from `GET /media/timeline`. Some asks that door
	 * doesn't speak — search, the Docs/Other facets, "Biggest first" —
	 * and those swing the same grid onto the `views/all` socket view
	 * instead. The person only ever taps chips; which door answers is
	 * plumbing (`sync_door`). Moments is not another room: it's the
	 * Images facet growing day sections.
	 *
	 * What it refuses: tier words. curated/kept is a cost tier the
	 * server runs (docs/anchor.md: "tiers stay underwater") — nothing
	 * here names it, flips it, or marks it; acts of curation (an album,
	 * a share) warm records on their own. And file-manager features: no
	 * folders, no move-into — hierarchy is chunk's job; the room stays
	 * flat with chips.
	 */
	import SelectedButtons from "@comps/SelectedButtons.svelte";
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import { create_album, album_path } from "./albums";
	import notifications from "@stores/notifications";
	import { actions, db, editing_id$, lens$, search$, kind$, sort$, timeline_nudge$, timeline_page, view_list$, view_query, PAGE } from "./store";
	import { thumb_href } from "./attic";
	import { afterUpdate, onMount, onDestroy, tick } from "svelte";
	import { fade, slide } from "svelte/transition";
	import Media from "./Media.svelte";
	import Empty from "./Empty.svelte";
	import ConfirmDelete from "./ConfirmDelete.svelte";
	import { delete_shape } from "./refs";
	import Loading from "@comps/Loading.svelte";
	import { debounce } from "@utils/timeout";
	import { bytes_to_pretty } from "@utils/utils";
	import { aspect_of } from "@utils/media";
	import { covering } from "@stores/cover";

	// The one chip row. The first four kinds the timeline door speaks;
	// Docs and Other only exist behind the socket view — the chip is the
	// same either way, the door is sync_door's business.
	const FACETS = [
		["", "All"],
		["image", "Images"],
		["video", "Video"],
		["audio", "Audio"],
		["document", "Docs"],
		["other", "Other"],
	];
	const EMPTY_BY_FACET = {
		image: { title: "No images yet", emoji: "📷" },
		video: { title: "No video yet", emoji: "🎬" },
		audio: { title: "No audio yet", emoji: "🎵" },
		document: { title: "No docs yet", emoji: "📄" },
		other: { title: "Nothing else here", emoji: "📦" },
	};

	let medias = [],
		done_after = false,
		loaded_once = false;
	/** Does the next fresh slice belong at the top? (a new lens does) */
	let to_top = false;
	let incoming = db.subscribeTo("views/all/paged", {
		request_on: "subscription",
	});

	$: if ($incoming) on_answer($incoming);

	function on_answer(answer) {
		const {
			query: { cursor, limit },
		} = answer;
		// Reuse objects already on screen; fresh server clones would make
		// Media.svelte re-render and churn the grid for no visual gain
		const by_id = new Map(medias.map((v) => [v.id, v]));
		const merged = answer.data.map((v) => by_id.get(v.id) ?? v);
		if (cursor?.after) {
			let i = medias.findIndex((v) => v.id === cursor.after);
			if (i >= 0) {
				// Server data starts at the cursor, so it replaces the list from
				// there on. No transition: a page landing under your scroll isn't
				// a scene change, it's the floor extending. The one thing it does
				// get is a fade, so the next page doesn't appear out of thin air.
				appending = true;
				medias = [...medias.slice(0, i), ...merged];
				if (merged.length < limit) done_after = true;
				tick().then(() => (appending = false));
			}
		} else {
			// A whole-list answer is a scene change — one swap, one transition
			const apply = () => {
				loaded_once = true;
				done_after = merged.length < limit;
				medias = merged;
				// What the rows on screen *actually* follow. The chips and the
				// Moments sections wait for this rather than the buttons: acting
				// on the click re-arranged the old list — a whole spurious layout
				// animating — with the real answer landing on top mid-flight.
				shown_sort = answer.query.sort ?? "created";
				shown_kind = answer.query.kind ?? "";
			};
			// …unless it lands behind the timeline lens: nothing on screen is
			// the gallery's, so apply it quietly and spare the capture.
			if ($lens$ === "gallery") swap(apply);
			else apply();
		}
	}

	/**
	 * Every scene change walks through one door: a browser View Transition.
	 * The browser snapshots the old state, we mutate and settle, it snapshots
	 * the new one — then every *named* cell morphs from its old rect to its
	 * new one (position and size both), leavers fade out, arrivals fade in.
	 * Lens, sort, search, a delete's re-request: same door, same behavior.
	 * A transition started while one runs skips the old one to its end — the
	 * interruption handoff we used to hand-roll. The scroll jump happens
	 * *inside* the mutation, so a lens landing at its top is one continuous
	 * move. No browser support (or reduced motion) degrades to the swap alone.
	 */
	async function swap(mutate) {
		const settle = async () => {
			mutate();
			await tick();
			if (to_top && scroller) scroller.scrollTop = 0;
			to_top = false;
		};
		// The first answer isn't a scene *change* — there is no old scene, just
		// the loading hint. And it lands while the shell's arrival is still
		// playing (the dive's gear covering the screen), so a transition here
		// captures the machine mid-flight and stutters the very animation the
		// person is watching: a stray gear frame in the top layer. Cut straight
		// to the grid; transitions are for the swaps that follow.
		//
		// Same refusal while the shell's slab is up (`covering`) — a second
		// answer often lands during the crossing, and its snapshots paint in the
		// browser's top layer, above the slab's z: the grid flashed *over* the
		// cover for a frame. Nobody can see a scene change behind a cover anyway,
		// and the capture cost only prolongs the calm hold.
		if (
			!loaded_once ||
			covering() ||
			!document.startViewTransition ||
			matchMedia("(prefers-reduced-motion: reduce)").matches
		)
			return settle();
		name_cells();
		transitioning = true;
		const vt = document.startViewTransition(async () => {
			await settle();
			name_cells();
		});
		// A page landing mid-flight re-packs every row underneath the overlay,
		// and the whole re-pack pops into view the moment it lifts. The floor
		// can wait 300ms.
		vt_current = vt;
		const done = () => {
			// A swap that interrupted this one owns the flag now
			if (vt_current !== vt) return;
			transitioning = false;
			maybe_fetch_more();
		};
		vt.finished.then(done, done);
	}
	/**
	 * The only cells that fade in on their own are the ones a page appends —
	 * a swap's arrivals are already being faded in by the view transition,
	 * and two fades over the same pixels is the double-animation that reads
	 * as jank. It shows up exactly where nothing is shared between the two
	 * lenses (audio → docs: every cell is an arrival), and not at all where
	 * most cells survive the change (all → images).
	 */
	let appending = false;
	const cell_in = (node) => (appending ? fade(node, { duration: 180 }) : { duration: 0 });
	/**
	 * A name is capture cost and every named cell is animated whether anyone
	 * can see it or not — so only cells within reach of the viewport carry
	 * one into the snapshot. Named on both sides = a morph; named on one =
	 * an exit or an entrance; unnamed = part of the background crossfade.
	 */
	function name_cells() {
		if (!flow_el || !scroller) return;
		const h = scroller.clientHeight;
		const top = scroller.scrollTop;
		for (const el of flow_el.children) {
			const near =
				el.offsetTop + el.offsetHeight > top - h / 2 &&
				el.offsetTop < top + h * 1.5;
			el.style.viewTransitionName = near ? el.dataset.vt : "none";
		}
	}
	// Stable across swaps (the media id / header text) and a valid CSS
	// custom-ident — keys carry spaces and colons
	const vt_name = (key) => "vt-" + key.replace(/[^a-zA-Z0-9_-]/g, "_");

	// What the lightbox walks with ←/→ — the lens that's showing owns it
	$: view_list$.set(($lens$ === "timeline" ? t_entries : medias).map((v) => v.id));

	/**
	 * Any facet/sort/search change asks the server for the fresh slice. A new
	 * lens is a new list, so it starts at its top — but the jump waits for the
	 * data (see `beforeUpdate`); a delete or an upload refreshing the same
	 * lens leaves you where you are.
	 */
	function refresh() {
		to_top = true;
		db.send({ resource: "views/all/paged", value: view_query() });
	}

	// The kinds the timeline door speaks; anything else needs the view door.
	const MEMORY_KINDS = ["", "image", "video", "audio"];
	/**
	 * One room, two doors: whatever facet just changed, walk the room
	 * through the right door and ask it fresh. The person only ever
	 * picked a chip — the door swap is a view transition like any other.
	 */
	function sync_door() {
		const want =
			$search$ || $sort$ === "size" || !MEMORY_KINDS.includes($kind$)
				? "gallery"
				: "timeline";
		if ($lens$ !== want) set_lens(want);
		if (want === "gallery") refresh();
		else t_refresh({ top: true });
	}
	function set_facet(kind) {
		if ($kind$ === kind) return;
		$kind$ = kind;
		// The two doors keep one idea of "what kind" — a chip tapped behind
		// either speaks for both.
		if (MEMORY_KINDS.includes(kind)) t_kind = kind;
		sync_door();
	}
	function toggle_size_sort() {
		$sort$ = $sort$ === "size" ? "created" : "size";
		sync_door();
	}
	/** Tapping the room's name empties every facet — home in one tap. */
	function reset_room() {
		search = "";
		$search$ = "";
		search_open = false;
		$kind$ = "";
		t_kind = "";
		$sort$ = "created";
		t_undated = false;
		sync_door();
	}
	function set_lens(lens) {
		if ($lens$ === lens) return;
		to_top = true;
		// The other door's list is (usually) already in hand, so the swap is
		// instant; the nudge tracker below re-asks only when it's gone stale.
		swap(() => lens$.set(lens));
	}

	// ─── The timeline lens ───
	// It asks its own door (`GET /media/timeline`) — no socket view — so
	// freshness is a nudge: `media` pings bump `timeline_nudge$` (coalesced
	// in the store) and a *showing* timeline re-asks for what's on screen
	// without moving you. First look, lens switches and stale returns all
	// funnel through the reactive block below.
	// The attic browser's glyphs (`row_emoji`) — a cell with no thumb
	// still says what it is.
	const T_GLYPH = { image: "🖼️", video: "🎬", audio: "🎵" };

	let t_entries = [],
		t_next = null,
		t_loaded = false,
		t_fetching = false,
		t_error = "";
	/** The undated chip's count — the door reports it on every reply. */
	let t_undated_count = 0;
	/** Chips: a kind narrows (a toggle), the undated chip swaps the listing. */
	let t_kind = "";
	let t_undated = false;
	/** What the rows on screen actually follow (same reason as `shown_kind`). */
	let t_shown_undated = false;
	/** Answers landing after another ask started are dropped. */
	let t_stamp = 0;
	/** Hashes whose thumb answered "nothing to show" (a 204, a failed
	 * build): those cells keep their glyph. Reassigned to tell Svelte. */
	let no_thumb = new Set();

	const t_query = (extra = {}) => ({
		...(t_undated ? { undated: true } : {}),
		...(t_kind ? { kind: t_kind } : {}),
		...extra,
	});

	async function t_refresh({ top = true } = {}) {
		const s = ++t_stamp;
		t_fetching = true;
		t_error = "";
		const und = t_undated;
		try {
			// A refresh-in-place replaces what's on screen (like `view_query`);
			// a new listing starts at one page.
			const page = await timeline_page(
				t_query({
					limit: top ? PAGE : Math.min(Math.max(PAGE, t_entries.length), 4 * PAGE),
				}),
			);
			if (s !== t_stamp) return;
			const apply = () => {
				loaded_once = true;
				t_loaded = true;
				t_entries = page.entries;
				t_next = page.next;
				t_undated_count = page.undated_count;
				t_shown_undated = und;
			};
			// The answer may land after a hop to the gallery — apply quietly then
			if ($lens$ === "timeline") {
				to_top = top;
				swap(apply);
			} else apply();
		} catch (e) {
			if (s !== t_stamp) return;
			t_error = String(e);
		} finally {
			if (s === t_stamp) t_fetching = false;
		}
	}
	function t_fetch_more() {
		t_fetching = true;
		const s = t_stamp;
		timeline_page(t_query({ limit: PAGE, before: t_next }))
			.then((page) => {
				if (s !== t_stamp) return;
				// Same as the gallery's pages: the floor extending, not a scene
				appending = true;
				t_entries = [...t_entries, ...page.entries];
				t_next = page.next;
				t_undated_count = page.undated_count;
				tick().then(() => (appending = false));
			})
			.catch((e) => s === t_stamp && (t_error = String(e)))
			.finally(() => s === t_stamp && (t_fetching = false));
	}
	function t_toggle_undated() {
		t_undated = !t_undated;
		t_refresh();
	}
	/** `t_error` gates the bare-load retry, or a failing door would loop —
	 * the "Try again" button is the way back in. */
	let t_nudge_seen = 0;
	$: if (
		$lens$ === "timeline" &&
		($timeline_nudge$ !== t_nudge_seen || (!t_loaded && !t_fetching && !t_error))
	) {
		t_nudge_seen = $timeline_nudge$;
		t_refresh({ top: !t_loaded });
	}

	// Moments: the gallery's Images facet is time-narrated — day sections
	// under month headers. Only there: the mixed grid keeps its flow, and a
	// size sort is its own narration. Derived from what arrived, not from
	// the clicked button (see the incoming block).
	$: sectioned = shown_kind === "image" && shown_sort === "created";
	$: items =
		$lens$ === "timeline"
			? make_t_items(t_entries, t_shown_undated)
			: make_items(medias, sectioned);

	/**
	 * One flat, keyed list — headers included — into one grid. That's what
	 * lets a lens change *move* the cells it shares with the last one
	 * instead of tearing them down: same key, same element, so `flip`
	 * animates it there and its thumb never reloads. Section headers are
	 * grid items that span the row, not containers around a sub-grid.
	 */
	function make_items(medias, sectioned) {
		if (!sectioned) return medias.map((media) => ({ key: media.id, media }));
		const out = [];
		let last_day, last_month;
		for (const media of medias) {
			const d = new Date((media.created ?? 0) * 1000);
			const day = media.created ? d.toDateString() : "unknown";
			if (day !== last_day) {
				const month = media.created
					? d.toLocaleDateString(undefined, { month: "long", year: "numeric" })
					: "Sometime";
				if (month !== last_month) {
					out.push({ key: `m:${month}`, month });
					last_month = month;
				}
				out.push({
					key: `d:${day}`,
					day: media.created
						? d.toLocaleDateString(undefined, {
								weekday: "short",
								month: "short",
								day: "numeric",
							})
						: "Sometime",
				});
				last_day = day;
			}
			out.push({ key: media.id, media });
		}
		return out;
	}

	/**
	 * The timeline's sections: month headers from `taken.ts` — the day it
	 * was taken, never the day it arrived. The undated listing gets no
	 * headers at all: a date we don't have is a date we don't show.
	 */
	function make_t_items(entries, undated) {
		if (undated) return entries.map((entry) => ({ key: entry.id, entry }));
		const out = [];
		let last_month;
		for (const entry of entries) {
			const month = new Date(entry.taken.ts * 1000).toLocaleDateString(undefined, {
				month: "long",
				year: "numeric",
			});
			if (month !== last_month) {
				out.push({ key: `m:${month}`, month });
				last_month = month;
			}
			out.push({ key: entry.id, entry });
		}
		return out;
	}

	/** What the rows on screen actually follow (see `on_answer`) */
	let shown_sort = "created";
	let shown_kind = "";

	let selected;

	function add_media() {
		const files = Array.from(this.files);
		// Reset so picking the same file(s) again re-fires `change`
		this.value = "";
		if (!files.length) return;
		actions.media.post_many(files);
	}

	let file_input;
	function on_add() {
		file_input?.click();
	}
	/** A selection becomes an album: one note, the marker, the embeds
	 * (`albums.js`) — then straight to the shelf's new card. Same island,
	 * so `navigate` is fine here (the cross-island rule is about links). */
	async function on_album() {
		if (!selected?.length) return;
		const title = prompt("Album name:", "New album");
		if (title == null) return;
		try {
			const ids = selected;
			const id = await create_album(title.trim() || "New album", ids);
			// An album is an act of curation — it warms its members quietly
			// (tier is a cost tier; docs/anchor.md keeps it underwater).
			actions.media.warm_many(ids);
			selected = undefined;
			navigate(at(album_path(id)));
		} catch {
			notifications.addError("Couldn't make the album.");
		}
	}

	/** The delete dialog's ask, once the conscience answers: `{ids, claims}`. */
	let deleting;
	async function on_remove() {
		if (!selected?.length) return;
		const ids = selected;
		// Ask who still uses these before anything goes. Quietly — and if the
		// question itself fails, the dialog just asks plain.
		let claims;
		try {
			const shape = delete_shape(ids, await actions.media.refs_many(ids));
			if (shape.claimed)
				claims = {
					claimed: shape.claimed,
					titles: await Promise.all(
						shape.named.map((cid) => actions.media.note_title(cid))
					),
					more: shape.more,
				};
		} catch {}
		deleting = { ids, claims };
	}

	function on_click(media) {
		if (selected) {
			if (selected.includes(media.id)) {
				selected = selected.filter((id) => id !== media.id);
			} else {
				selected = [...selected, media.id];
			}
		} else {
			$editing_id$ = media.id;
		}
	}

	let fetching_after;
	let transitioning = false;
	let vt_current;
	let scroller;
	let flow_el;
	/**
	 * The same condition covers both cases: near the bottom of a long list,
	 * and a list that never filled the scroller at all (scrollTop 0,
	 * clientHeight ≥ scrollHeight). The latter just never fires `scroll`, so
	 * call it after data lands and when the viewport resizes too.
	 */
	function maybe_fetch_more() {
		if (transitioning || !scroller) return;
		if (scroller.scrollTop + scroller.clientHeight + 30 <= scroller.scrollHeight)
			return;
		if ($lens$ === "timeline") {
			// `next: null` is the door saying "that's all of it"
			if (t_next == null || t_fetching || t_error || !t_entries.length) return;
			t_fetch_more();
		} else {
			if (done_after || fetching_after || !medias.length) return;
			fetching_after = true;
			db.send(
				{
					resource: "views/all/paged",
					value: view_query({
						cursor: { after: medias[medias.length - 1].id },
						// One page at a time: the screenful-sized limit is for
						// whole-list swaps, not for every scroll notch
						limit: PAGE,
					}),
				},
				() => (fetching_after = false),
				() => (fetching_after = false),
			);
		}
	}
	function on_scroll() {
		maybe_fetch_more();
	}
	// A page that didn't fill the scroller won't scroll, so it won't ask for
	// the next one on its own — try again once the cells it added are laid out.
	afterUpdate(maybe_fetch_more);
	let ro;
	onMount(() => {
		ro = new ResizeObserver(maybe_fetch_more);
		if (scroller) ro.observe(scroller);
	});
	onDestroy(() => ro?.disconnect());

	// The lenses scroll horizontally when the facet row overflows; a soft
	// shadow cast from the tools' left edge says "there's more this way"
	// while it does. `can_right` is recomputed on scroll and on every resize
	// of the row — a search toggle repacks the nav-row's widths, the viewport
	// changes on rotate/resize, and the fonts settling late can flip it too.
	let lenses_el;
	let can_right = false;
	function measure_lenses() {
		const el = lenses_el;
		if (el) can_right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
	}
	let ro_lens;
	onMount(() => {
		ro_lens = new ResizeObserver(measure_lenses);
		if (lenses_el) ro_lens.observe(lenses_el);
	});
	onDestroy(() => ro_lens?.disconnect());

	// Search folds away: find-by-scanning is the common case at a counter,
	// find-by-name is the occasional one — it costs one tap, not a bar of
	// permanent screen.
	let search = "";
	let search_open = false;
	const focus = (node) => node.focus();
	function toggle_search() {
		search_open = !search_open;
		// Closing hands the room back to whatever the other facets say;
		// opening changes nothing until text lands (see `on_search`) —
		// search only exists behind the view door, and sync_door knows.
		if (!search_open && $search$) {
			search = "";
			$search$ = "";
			sync_door();
		}
	}
	function on_search() {
		debounce(
			() => {
				$search$ = search;
				sync_door();
			},
			400,
			"search",
		);
	}
</script>

<input
	bind:this={file_input}
	on:change={add_media}
	type="file"
	style="display:none;"
	multiple
/>

<div class="main" bind:this={scroller} on:scroll={on_scroll}>
	<div class="toolbar serration-pad">
		<div class="nav-row notch-clear">
			<nav
				class="lenses"
				bind:this={lenses_el}
				on:scroll={measure_lenses}
				class:more-right={can_right}
			>
				<!-- The room's name — always home, and tapping it takes you
				     there: every facet cleared, the top of your time. -->
				<button
					class="lens active"
					title="Everything you own, by the day it was taken"
					on:click={reset_room}>Library</button
				>
				<!-- The shelf — its own page, not a listing of this grid, so a
				     Link among the lens buttons (`:global`, like the tools'). -->
				<Link class="lens" to={at("/albums")}>Albums</Link>
			</nav>
			<div class="tools">
				<!-- The Attic — the island's utility room (docs/anchor.md, M2b),
				     not another view of this grid: your machines' files, browsed
				     as the folders they came in. A small tool, not a nav tab —
				     deliberate demotion. Same island, so a Link, not app_href. -->
				<Link
					class="tool"
					to={at("/attic")}
					title="The attic — your machines' files, as they came"
				>
					<svg viewBox="0 0 16 16" fill="currentColor">
						<path
							d="M0 2a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1v7.5A2.5 2.5 0 0 1 12.5 15h-9A2.5 2.5 0 0 1 1 12.5V5a1 1 0 0 1-1-1V2zm2 3v7.5A1.5 1.5 0 0 0 3.5 14h9a1.5 1.5 0 0 0 1.5-1.5V5H2zm13-3H1v2h14V2zM5 7.5a.5.5 0 0 1 .5-.5h5a.5.5 0 0 1 0 1h-5a.5.5 0 0 1-.5-.5z"
						/>
					</svg>
					<span>Attic</span>
				</Link>
				<button
					class="tool"
					class:active={$sort$ === "size"}
					title="What's big?"
					on:click={toggle_size_sort}
				>
					<svg viewBox="0 0 16 16" fill="currentColor">
						<path
							d="M1 13h4v2H1v-2zm0-4h7v2H1V9zm0-4h10v2H1V5zm0-4h14v2H1V1z"
						/>
					</svg>
					<span>Biggest</span>
				</button>
				<button
					class="tool"
					class:active={search_open}
					title="Search by name or id"
					on:click={toggle_search}
				>
					<svg viewBox="0 0 16 16" fill="currentColor">
						<path
							d="M11.742 10.344a6.5 6.5 0 1 0-1.397 1.398h-.001c.03.04.062.078.098.115l3.85 3.85a1 1 0 0 0 1.415-1.414l-3.85-3.85a1.007 1.007 0 0 0-.115-.1zM12 6.5a5.5 5.5 0 1 1-11 0 5.5 5.5 0 0 1 11 0z"
						/>
					</svg>
				</button>
			</div>
		</div>
		<!-- The one chip row — kinds, whatever door answers them. Undated
		     rides along while time is telling the story: never a fake date,
		     what has no day gets its own listing, one tap in, one tap back. -->
		<div class="chips">
			{#each FACETS as [kind, label] (kind)}
				<button
					class="chip"
					class:active={$kind$ === kind}
					on:click={() => set_facet(kind)}>{label}</button
				>
			{/each}
			{#if $lens$ === "timeline" && (t_undated_count || t_undated)}
				<button
					class="chip"
					class:active={t_undated}
					title="Media with no capture date"
					on:click={t_toggle_undated}>Undated {t_undated_count}</button
				>
			{/if}
		</div>
		{#if search_open}
			<input
				class="search"
				type="search"
				placeholder="Name or id…"
				bind:value={search}
				on:input={on_search}
				use:focus
				transition:slide={{ duration: 150 }}
			/>
		{/if}
	</div>

	<!-- Justified rows: each cell's width is its aspect ratio × the row height
	     (flex-basis), and rows fill the container because every cell grows in
	     proportion to that same ratio — one scale factor per row, so the row
	     stays one height. The probe knows every shape up front, which is what
	     makes this deterministic: no reflow when thumbs land. -->
	<div class="flow" bind:this={flow_el}>
		<!-- `data-vt` is the cell's identity across a swap — `name_cells` promotes
		     it to a real view-transition-name for cells near the viewport. -->
		{#each items as item (item.key)}
			{@const cell = item.media ?? item.entry}
			<!-- The fade is for pages landing under your scroll only — during a
			     swap the entrance belongs to the view transition, and layering a
			     second one on top of it is what jank is made of (see `cell_in`).
			     `cell` is either lens's record — same key for the same media, so
			     a photo living in both lenses morphs across the switch. -->
			<div
				style={item.media ? `--ar: ${aspect_of(item.media)}` : ""}
				data-vt={vt_name(item.key)}
				in:cell_in
				class:head={!cell}
				class:element={cell}
				class:clickable={cell && !selected}
				class:selected={cell && selected?.includes(cell.id)}
				class:selectable={cell && selected && !selected.includes(cell.id)}
				on:click={() => cell && on_click(cell)}
			>
				{#if item.month}
					<h2 class="month-h">{item.month}</h2>
				{:else if item.day}
					<h3 class="day-h">{item.day}</h3>
				{:else if item.entry}
					<!-- A timeline cell: the machines' thumb door by content hash
					     (`/media/blob/{hash}/thumb`, built on first look), and the
					     glyph when there's no thumb to have — no bytes yet, audio,
					     or the door's 204. -->
					{#if item.entry.blake3 && item.entry.kind !== "audio" && !no_thumb.has(item.entry.blake3)}
						<img
							class="t-thumb"
							src={thumb_href(item.entry)}
							alt={item.entry.name}
							title={item.entry.name}
							loading="lazy"
							on:error={() =>
								(no_thumb = new Set(no_thumb).add(item.entry.blake3))}
						/>
					{:else}
						<span class="t-glyph" aria-hidden="true">{T_GLYPH[item.entry.kind]}</span>
						<span class="t-name">{item.entry.name}</span>
					{/if}
				{:else}
					<!-- `sizes` is what makes the probe-derived srcset mean anything: without
					     it the browser assumes 100vw and always picks the largest. An estimate
					     of the cell's real width (shape × tallest row, plus typical row growth);
					     every candidate is a pre-warmed key, so no cell ever costs a build —
					     and the 1000 rung is the one a retina cell actually picks, where the
					     jump from 500 straight to 2000 used to cost it 4× the pixels. -->
					<Media
						media={item.media}
						query="type=image/webp&max=500_2"
						sizes="{Math.round(aspect_of(item.media) * 320)}px"
						grid
					/>
					{#if shown_sort === "size"}
						<span class="size-chip">
							{bytes_to_pretty(item.media.meta?.size)}
						</span>
					{/if}
				{/if}
			</div>
		{/each}
	</div>

	{#if $lens$ === "timeline"}
		{#if t_error}
			<div class="scroll-hint err-hint">
				<span>{t_error}</span>
				<button on:click={() => t_refresh({ top: !t_loaded })}>Try again</button>
			</div>
		{:else if !t_loaded}
			<div class="scroll-hint">
				<Loading size="48px" />
			</div>
		{:else if !t_entries.length}
			{#if t_shown_undated}
				<Empty title="Nothing undated — every memory has its day." emoji="✨" />
			{:else}
				<Empty
					title="No dated memories yet — photos land here by the day they were taken."
					emoji="📅"
					drag={true}
					on_add={on_add}
				/>
			{/if}
		{:else if t_next != null}
			{#if t_fetching}
				<div class="scroll-hint">
					<Loading size="48px" />
				</div>
			{:else}
				<div class="scroll-hint">
					---------------------- <br />
					Scroll for more 👇
				</div>
			{/if}
		{/if}
	{:else if !medias.length}
		{#if !loaded_once}
			<div class="scroll-hint">
				<Loading size="48px" />
			</div>
		{:else if $search$}
			<div class="scroll-hint">No results for "{$search$}".</div>
		{:else if $kind$}
			<Empty
				title={EMPTY_BY_FACET[$kind$].title}
				emoji={EMPTY_BY_FACET[$kind$].emoji}
				drag={true}
				on_add={on_add}
			/>
		{:else}
			<Empty title="No media yet" emoji="🌱" drag={true} on_add={on_add} />
		{/if}
	{:else if !done_after}
		{#if fetching_after}
			<div class="scroll-hint">
				<Loading size="48px" />
			</div>
		{:else}
			<div class="scroll-hint">
				---------------------- <br />
				Scroll for more 👇
			</div>
		{/if}
	{/if}
</div>

<SelectedButtons bind:selected {on_add} {on_remove} />
{#if selected?.length}
	<button class="album-new icon fixed" title="New album" in:slide on:click={on_album}>
		<!-- A book and a `+`: the selection becomes a story on the shelf. -->
		<svg fill="currentColor" viewBox="0 0 16 16">
			<path
				transform="translate(0 3.4) scale(0.78)"
				d="M1 2.828c.885-.37 2.154-.769 3.388-.893 1.33-.134 2.458.063 3.112.752v9.746c-.935-.53-2.12-.603-3.213-.493-1.18.12-2.37.461-3.287.811V2.828zm7.5-.141c.654-.689 1.782-.886 3.112-.752 1.234.124 2.503.523 3.388.893v9.923c-.918-.35-2.107-.692-3.287-.81-1.094-.111-2.278-.039-3.213.492V2.687zM8 1.783C7.015.936 5.587.81 4.287.94c-1.514.153-3.042.672-3.994 1.105A.5.5 0 0 0 0 2.5v11a.5.5 0 0 0 .707.455c.882-.4 2.303-.881 3.68-1.02 1.409-.142 2.59.087 3.223.877a.5.5 0 0 0 .78 0c.633-.79 1.814-1.019 3.222-.877 1.378.139 2.8.62 3.681 1.02A.5.5 0 0 0 16 13.5v-11a.5.5 0 0 0-.293-.455c-.952-.433-2.48-.952-3.994-1.105C10.413.809 8.985.936 8 1.783z"
			/>
			<path
				transform="translate(7.8 -2.6) scale(0.65)"
				d="M8 4a.5.5 0 0 1 .5.5v3h3a.5.5 0 0 1 0 1h-3v3a.5.5 0 0 1-1 0v-3h-3a.5.5 0 0 1 0-1h3v-3A.5.5 0 0 1 8 4z"
			/>
		</svg>
	</button>
{/if}

{#if deleting}
	<ConfirmDelete
		count={deleting.ids.length}
		claims={deleting.claims}
		on_delete={() => {
			actions.media.remove_many(deleting.ids);
			selected = undefined;
			deleting = undefined;
		}}
		on_keep={() => (deleting = undefined)}
	/>
{/if}

<style>
	.main {
		position: absolute;
		inset: 0;
		overflow: auto;
		/* This used to reserve a `scrollbar-gutter: stable`: a swap collapses
		   the list to its first page, and if that page didn't overfill the
		   scroller the classic scrollbar blinked out until the next page landed
		   — layout width, so every justified row re-packed twice in a blink.
		   The house hides scrollbars now (`@styles/water.css`), so no scroller
		   has a gutter to lose and the width can't move; the property would be
		   inert anyway, since `scrollbar-gutter` does nothing under
		   `scrollbar-width: none`. Put both back together, or neither. */
	}
	.toolbar {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--background-body);
		/* The notch discipline (docs/ui/chrome.md): `.serration-pad` owns the
		   top — it says the same 4px this bar always kept — so only the bottom
		   is ours to set, or the shorthand would win and eat the clearance. */
		padding-bottom: 4px;
		border-bottom: 1px solid var(--border);
	}
	.nav-row {
		display: flex;
		align-items: stretch;
		gap: 8px;
		/* …and the corner belongs to the gear by decree, so the lenses start
		   past it — `.notch-clear` carries the indent and the follow. This bar
		   sits at the island's left edge, so it owes the whole width. */
	}
	.lenses {
		display: flex;
		align-items: stretch;
		gap: 2px;
		flex: 1;
		overflow-x: auto;
	}
	.lens {
		padding: 10px 14px;
		font-size: 1.05em;
		background: none;
		border: none;
		border-radius: 0;
		border-bottom: 3px solid transparent;
		color: var(--text-muted);
		white-space: nowrap;
		cursor: pointer;
	}
	.lens:hover {
		color: var(--text-bright);
	}
	.lens.active {
		color: var(--text-bright);
		font-weight: bold;
		border-bottom-color: var(--selection);
	}
	/* The Albums door is a `Link`, whose <a> is rendered by the routing
	   component and so misses the scope class — same story as the tools'. */
	.lenses :global(a.lens) {
		display: flex;
		align-items: center;
		padding: 10px 14px;
		font-size: 1.05em;
		border-bottom: 3px solid transparent;
		color: var(--text-muted);
		white-space: nowrap;
		text-decoration: none;
	}
	.lenses :global(a.lens:hover) {
		color: var(--text-bright);
	}
	.tools {
		display: flex;
		align-items: center;
		gap: 4px;
		position: relative;
		z-index: 1;
	}
	/* The right-edge scroll cue: a 0-width caster on the tools' left edge, cast
	   leftward over the lenses' tail while more facets live off-screen right.
	   It's a sibling (`::before` on `.tools`, which doesn't scroll) so the
	   lenses' `overflow-x: auto` can't clip it, and it's stretched out to the
	   toolbar's own top/bottom edges (the nav-row sits inside the toolbar's
	   padding: serration top, 4px + border bottom) so the shadow runs the bar's
	   full height instead of just the row. Gated by `can_right`. */
	.tools::before {
		content: "";
		position: absolute;
		top: calc(-1 * (var(--serration-h, 0px) + var(--serration-gap, 4px)));
		bottom: calc(-4px - 1px);
		left: 0;
		width: 0;
		box-shadow: -8px 0 6px -4px rgba(0, 0, 0, 0.16);
		pointer-events: none;
		opacity: 0;
		transition: opacity 0.15s ease;
	}
	.lenses.more-right + .tools::before {
		opacity: 1;
	}
	@media (prefers-color-scheme: dark) {
		.tools::before {
			box-shadow: -8px 0 6px -4px rgba(0, 0, 0, 0.4);
		}
	}
	/* No press-jump on the facet/tool row: the selected lens already carries the
	   signal (`border-bottom-color`), and the global `button:active` translate
	   reads as the whole bar shifting under a tap. */
	/* `:global` under `.tools`: the attic door is a `Link`, whose <a> is
	   rendered by the routing component and so misses the scope class — one
	   set of rules covers it and the buttons alike. */
	.lens:active,
	.tools :global(.tool:active) {
		transform: none;
	}
	.tools :global(.tool) {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 6px 10px;
		background: none;
		border: 1px solid transparent;
		border-radius: 999px;
		color: var(--text-muted);
		text-decoration: none;
		cursor: pointer;
	}
	.tools :global(.tool svg) {
		width: 16px;
		height: 16px;
	}
	.tools :global(.tool:hover) {
		color: var(--text-bright);
	}
	.tools :global(.tool.active) {
		color: var(--text-bright);
		background: var(--selection);
		border-color: var(--selection);
	}
	/* The chips — one quiet row under the lenses, scrolling sideways when a
	   phone runs out of width. Pills, not tabs: the lens row above carries
	   the nav weight, these only narrow it. */
	.chips {
		display: flex;
		gap: 6px;
		padding: 2px 4px 4px;
		overflow-x: auto;
	}
	.chip {
		padding: 4px 12px;
		font-size: 0.9em;
		background: none;
		border: 1px solid var(--border);
		border-radius: 999px;
		color: var(--text-muted);
		white-space: nowrap;
		cursor: pointer;
	}
	.chip:hover {
		color: var(--text-bright);
	}
	.chip.active {
		color: var(--text-bright);
		background: var(--selection);
		border-color: var(--selection);
	}
	.chip:active {
		transform: none;
	}
	.search {
		width: 100%;
		margin-block: 4px;
	}
	.flow {
		--row-h: 170px;
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
	}
	@media (min-width: 56rem) {
		.flow {
			--row-h: 230px;
		}
	}
	@media (min-width: 92em) {
		.flow {
			--row-h: 270px;
		}
	}
	/* The last row keeps its natural size instead of ballooning to fill:
	   a giant spacer takes the leftover space. */
	.flow::after {
		content: "";
		flex-grow: 1e4;
	}
	/* Headers live *in* the flow, spanning it — one container keeps every
	   cell's identity across a lens change (see `make_items`) */
	.head {
		width: 100%;
	}
	.month-h {
		margin: 0.8em 0 0.2em;
	}
	.day-h {
		margin: 0.4em 0 0.2em;
		font-size: 0.9em;
		color: var(--text-muted);
	}
	.scroll-hint {
		margin-block: 1em;
		padding-block: 20vh;
		padding-top: 1em;
		margin: auto;
		text-align: center;
		font-size: 1.4em;
		font-weight: bold;
		/* height: 30vh; */
	}
	.clickable {
		cursor: pointer;
	}
	.clickable:hover {
		outline: 1px solid var(--selection);
	}
	.element {
		position: relative;
		overflow: hidden;
		aspect-ratio: var(--ar, 1);
		flex-basis: calc(var(--ar, 1) * var(--row-h));
		flex-grow: var(--ar, 1);
		/* Skip layout/paint/style for off-screen cells. Safe here because the
		   box size is fully determined by `aspect-ratio` + `flex-basis` —
		   flex layout never needs the contents to size a cell. The intrinsic
		   hint matches the basis so a skipped cell reserves the same space
		   the grown cell will claim when it scrolls in. View transitions
		   only name near-viewport cells, so nothing named is ever skipped. */
		content-visibility: auto;
		contain-intrinsic-size: calc(var(--ar, 1) * var(--row-h))
			var(--row-h);
		/* A sparse line must not justify into a monster — one portrait wrapping
		   alone on a phone would fill the whole row. Growth stops at 1.3× the
		   target height; every cap in a line corresponds to that same height, so
		   the row stays uniform and just goes ragged instead of giant. Kept
		   close to 1× on purpose: capped (sparse) rows and justified (dense)
		   rows should land in the same height band, or the sparse ones read
		   as inexplicably bigger. */
		max-width: calc(var(--ar, 1) * var(--row-h) * 1.3);
		transition: transform 0.15s;
	}
	/* A picked cell steps back a touch — the green ring (optics' .selected)
	   plus the shrink reads as "in the basket" without hiding a pixel more
	   than it must. */
	.element.selected {
		transform: scale(0.94);
		border-radius: 8px;
	}
	.size-chip {
		position: absolute;
		left: 4px;
		top: 4px;
		padding: 0 4px;
		font-size: 0.8em;
		font-weight: bold;
		color: #fff;
		background: #000a;
		border-radius: 3px;
		pointer-events: none;
	}
	/* Timeline cells: entries carry no probe shape, so they sit square
	   (`--ar` defaults to 1) — a calendar's rhythm, not the gallery's rag. */
	img.t-thumb {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		background: var(--background-alt);
	}
	.t-glyph {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		font-size: 2.2em;
		background: var(--background-alt);
	}
	.t-name {
		position: absolute;
		left: 4px;
		right: 4px;
		bottom: 4px;
		font-size: 0.75em;
		color: var(--text-muted);
		text-align: center;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		pointer-events: none;
	}
	.err-hint {
		font-size: 1em;
		font-weight: normal;
	}
	.err-hint button {
		margin-left: 0.6em;
	}
	/* Only the named cells animate. The root is opted out entirely: letting
	   the browser snapshot the whole page had everything that *wasn't moving*
	   (toolbar included) re-rendered as a bitmap a hair off-scale for the
	   duration, snapping true at teardown. Opted out, the page underneath
	   stays live — pixel-identical — and only the cell groups fly over it. */
	:global(:root) {
		view-transition-name: none;
	}
	/* One beat for everything: the morph and both fades end together */
	:global(::view-transition-group(*)),
	:global(::view-transition-old(*)),
	:global(::view-transition-new(*)) {
		animation-duration: 300ms;
	}
	/* The overlay lives in the top layer, so the *only* way anything stays
	   visible through a swap is to be a group of its own — the fixed buttons
	   are (SelectedButtons names them). Which group paints over which is
	   otherwise left to capture order; say it instead. */
	:global(::view-transition-group(sb-add)),
	:global(::view-transition-group(sb-select)),
	:global(::view-transition-group(sb-del)),
	:global(::view-transition-group(sb-album)) {
		z-index: 10;
	}
	/* The selection's one action continues SelectedButtons' column up the
	   right border: select (0) and del (1×) below, the album above. */
	.album-new {
		right: 0;
		bottom: calc(2 * var(--button-icon-size));
		border-radius: 0;
		opacity: 1;
		transition: opacity 1s;
		view-transition-name: sb-album;
	}
	/* The shell's machine is the other fixed thing a swap must not bury — the
	   save that triggered the swap is the save its gear rolls in to report, so
	   the two always play at once. Its layer carries the name
	   (`Machine.svelte`); here it stands above the flying cells, its old frame
	   is dropped and its new image left unanimated — the "new" image is a live
	   capture, so the gear keeps moving instead of crossfading against a frozen
	   frame of itself. Inert on the standalone door, where there is no machine. */
	:global(::view-transition-group(machine)) {
		z-index: 20;
		/* The layer is fixed, inset 0, in both scenes — there is no geometry to
		   tween, so don't: a group animation would move a live gear for reasons
		   of its own (any capture-rect difference between the two snapshots
		   reads as the gear twitching sideways mid-swap). */
		animation: none;
	}
	:global(::view-transition-old(machine)) {
		display: none;
	}
	:global(::view-transition-new(machine)) {
		animation: none;
	}
</style>
