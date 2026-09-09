<script>
	/**
	 * Where a view is born (`docs/kurji.md`, "Where views are born, and
	 * live") and where reviewing lives — **and nowhere else**
	 * (`docs/kurji.md`, "Honesty"). Composing and editing are the same
	 * screen: `Views.svelte` mints a blank view up front, so this always
	 * has a real id to work against — a keystroke edits the same record a
	 * "New view" tap already created, autosaved.
	 *
	 * **Built 2026-09-09 — the rail.** The builder used to probe one
	 * candidate at a time by PATCHing the real view (eight spine writes to
	 * read seven counts) and then hand you a `<select>`. It is now a rail
	 * of strips, off the door that answers a whole rail in one read
	 * (`POST /kurji/views/counts`, item 6):
	 *
	 * - **Every chip is scoped to every other one, per dimension** — each
	 *   one says what the *rest* of the question left standing, and a pill
	 *   beside a chosen one says what tapping it would **add**.
	 * - **A strip is a lens before it's a filter.** Hovering paints its
	 *   dimension onto the grid; tapping commits. A lens only ever paints
	 *   what the box actually said (`lens.js`) — no tint beats a fake one.
	 * - **Pills never move.** Every slot is a fixed height, a chosen chip
	 *   that falls out of the top-N is pinned back in, and one worth
	 *   nothing goes quiet rather than vanishing under a reaching finger.
	 * - **Three detents, named by outcome** (certain · likely · maybe),
	 *   with the counts they'd add. Never the number behind them.
	 * - **The window rolls and the clock is named** (items 1 and 2), with
	 *   what each clock *costs* readable before one is picked.
	 * - **The near-misses** — one tap in, one tap out, each a fence told —
	 *   off `GET /kurji/views/{id}/edge`. The only room they ever show in.
	 *
	 * **Built 2026-09-09 — the last three the rail couldn't have.** The
	 * doors that were missing landed, so:
	 *
	 * - **A chip paints** (item 7). Hovering one lights the records it
	 *   would bring, off the counts door's `ids_for` — collected in the
	 *   same pass as the chip's own number, so the paint and the pill can
	 *   never disagree. A list the box couldn't get paints **nothing**:
	 *   an empty set drawn as a paint reads as "none of these".
	 * - **The Places slabs wear the basis** (item 10's second half).
	 *   `POST /lanli/colours` places a bare word now, so a label's slab
	 *   is the hue its records wear. People keeps its distinguisher — a
	 *   person is not a topic, and every name in a household would land
	 *   on `family` and lose the one thing that bar is for.
	 * - **Tree is on the layout picker** (item 5), because the page can
	 *   say where a record lives at last (`ViewGrid.svelte`, `tree.js`).
	 */
	import { onDestroy } from "svelte";
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import LensBar from "./LensBar.svelte";
	import ViewGrid from "./ViewGrid.svelte";
	import Media from "./Media.svelte";
	import Chip from "./Chip.svelte";
	import Bar from "./Bar.svelte";
	import Detents from "./Detents.svelte";
	import Loading from "@comps/Loading.svelte";
	import {
		ANCHOR_HUE,
		anchor_css,
		anchors_list,
		colours_of,
		name_hue,
		word_colours,
		word_css,
	} from "./anchors";
	import { LENSES, cell_style, span_of } from "./lens";
	import {
		BUCKETS,
		axis_ticks,
		clock_gaps,
		frac_at,
		has_span,
		plan_rail,
		read_rail,
		sentence_of,
		slab_bar,
		t_at,
	} from "./rail";
	import {
		VIEWS_PATH,
		view_path,
		CLOCKS,
		ORDERS,
		SHELF_WHY,
		can_order_closest,
		clock_of,
		count_label,
		count_word,
		counts_gap,
		date_filter_of,
		debounce_trailing,
		delete_view,
		edge_line,
		edge_of,
		fence_refusals,
		fence_view,
		filter_key,
		filter_label,
		filter_min,
		find_filter,
		get_view,
		group_of,
		ids_painted,
		is_blank_membership,
		is_fresh_untouched,
		layout_wire,
		machines as ask_machines,
		make_filter,
		patch_view,
		refusal_sentence,
		remove_folder,
		set_date_filter,
		set_filter_min,
		SHAPES,
		shape_of,
		toggle_filter,
		undated_line,
		view_counts,
		vocabulary as ask_vocabulary,
	} from "./views";

	export let id;

	let name = "";
	let membership = { all_of: [], any_of: [], none_of: [], folders: [] };
	let shape = "flat";
	let group_label = "";
	let order = "newest";
	let loaded = false;
	let gone = false;
	let saving = false;
	let last_error = "";

	let preview; // bound ViewGrid — refreshed after every save

	$: layout = layout_wire(shape, group_label);

	let stamp = 0;
	async function load(view_id) {
		const s = ++stamp;
		loaded = false;
		gone = false;
		// `?count=0`: the record only. Every number on this screen comes
		// off the counts door, which answers the whole rail in one read.
		const v = await get_view(view_id, { count: false }).catch(() => null);
		if (s !== stamp) return;
		if (!v) {
			gone = true;
			return;
		}
		name = v.name;
		membership = v.membership;
		shape = shape_of(v.layout);
		group_label = group_of(v.layout);
		order = v.order ?? "newest";
		clock = clock_of(v.membership);
		// Another view's numbers are not this one's: the rail goes back to
		// "not asked yet" rather than showing a moment of somebody else's
		// counts.
		counts = undefined;
		tuned = {};
		lens = undefined;
		hover_chip = undefined;
		paint_ids = undefined;
		page = [];
		colours = new Map();
		loaded = true;
		refresh_edge();
	}
	$: load(id);

	// ── the two writes, debounced apart ──────────────────────────────────
	// The rail is a *read* and never touches the record, so it can run
	// often; the record's own save is slower and drags the preview and the
	// near-misses along behind it. A keystroke must never become a request
	// (the ask field only commits on Enter), and neither must a drag.

	const save = debounce_trailing(async () => {
		saving = true;
		try {
			await patch_view(id, { name, membership, layout, order });
			last_error = "";
		} catch (e) {
			last_error = refusal_sentence(e);
		} finally {
			saving = false;
			preview?.refresh();
			refresh_edge();
		}
	}, 900);

	/** Anything that changes the question: re-read the rail now, save the
	 * record shortly. */
	function commit() {
		save();
	}

	function set_name(v) {
		name = v;
		commit();
	}
	function set_shape(v) {
		shape = v;
		commit();
	}
	function set_group_label(v) {
		group_label = v;
		commit();
	}
	function set_order(v) {
		order = v;
		commit();
	}

	// ── the offer: the corpus's own words, asked once ────────────────────
	let vocabulary = [];
	let machines = [];
	let anchors = [];
	Promise.all([ask_vocabulary(), ask_machines(), anchors_list()]).then(([v, m, a]) => {
		vocabulary = v;
		machines = m;
		anchors = a;
	});

	// ── the rail ─────────────────────────────────────────────────────────
	let q = "";
	/** The typed word the *offer* has been re-read against. A keystroke
	 * must never become a request, so the strips settle a beat after the
	 * typing stops — and Enter is the only thing that reaches the record. */
	let asked_q = "";
	let typing;
	function type_q(v) {
		q = v;
		clearTimeout(typing);
		typing = setTimeout(() => (asked_q = v), 350);
	}
	let clock = "taken";
	/** Which chip of each dimension the detent row is driving. */
	let tuned = {};
	let counts;
	let asking = false;

	$: plan = plan_rail({ membership, vocabulary, machines, q: asked_q, clock, tuned });
	$: rail = read_rail(plan, counts);
	$: strip = Object.fromEntries(rail.strips.map((s) => [s.key, s]));
	$: histogram = counts?.histogram ?? undefined;
	$: gaps = clock_gaps(counts?.undated);
	$: gap_line = counts_gap(counts);
	$: rankable = can_order_closest(membership);
	$: date_filter = date_filter_of(membership)?.filter;
	$: sentence = sentence_of(membership, filter_label);
	$: undated_note = undated_line(counts?.undated, clock);

	/**
	 * One request for the whole rail — the door's own promise, and why a
	 * rail of sixty chips is possible at all. Debounced the way every
	 * filter edit already is; a failure keeps the last good numbers rather
	 * than blanking every chip, and says so.
	 */
	const ask_counts = debounce_trailing(async (candidates, m, c) => {
		asking = true;
		try {
			counts = await view_counts({
				membership: m,
				candidates,
				buckets: { clock: c, n: BUCKETS },
			});
		} catch {
			// Keep whatever was already on the rail: a number that was true
			// a second ago is better than sixty blanks.
		} finally {
			asking = false;
		}
	}, 400);

	$: if (loaded) ask_counts(plan.candidates, membership, clock);

	// ── the commits ──────────────────────────────────────────────────────
	function pick(chip) {
		tuned = { ...tuned, [chip.filter.type]: filter_key(chip.filter) };
		membership = toggle_filter(membership, chip.filter);
		commit();
	}
	function tune(filter, detent) {
		membership = set_filter_min(membership, filter, detent);
		commit();
	}
	function drop(filter) {
		if (!find_filter(membership, filter)) return;
		membership = toggle_filter(membership, filter);
		commit();
	}
	/** Enter crystallizes the typed word: a direction becomes a condition
	 * of its own, with its own detent, so one can be loosened without
	 * retyping another (item 9). */
	function keep_word() {
		const word = q.trim();
		if (!word) return;
		const filter = make_filter("text", word);
		if (!find_filter(membership, filter)) membership = toggle_filter(membership, filter);
		tuned = { ...tuned, text: filter_key(filter) };
		type_q("");
		commit();
	}
	function set_clock(c) {
		clock = c;
		if (date_filter) membership = set_date_filter(membership, { ...date_filter.value, clock: c });
		commit();
	}
	/** The When strip's chips **replace** the date filter rather than
	 * stacking: two spans ANDed is an intersection nobody asked for, and
	 * a view holds one question about when. */
	function set_window(chip) {
		const within = chip.filter.value.within;
		const same = date_filter?.value?.within === within && date_filter.value.clock === clock;
		membership = set_date_filter(membership, same ? undefined : { within, clock });
		commit();
	}
	function drop_folder(path) {
		membership = remove_folder(membership, path);
		commit();
	}
	const clear = () => {
		membership = { all_of: [], any_of: [], none_of: [], folders: [] };
		type_q("");
		tuned = {};
		commit();
	};

	// ── the lens ─────────────────────────────────────────────────────────
	let lens = undefined;
	let page = [];
	let colours = new Map();
	const lens_on = (l) => () => (lens = l);
	const lens_off = () => (lens = undefined);

	$: span = span_of(page, clock);
	// Always a function, so the wash element stays mounted and the paint
	// fades in and out rather than popping. A chip under the pointer wins
	// over its strip's own lens: the finger is on the narrower question.
	$: paint = (media) =>
		lit
			? cell_style(media, "chip", { ids: paint_ids, tint: hover_chip.tint })
			: lens
				? cell_style(media, lens, { span, clock, colours })
				: "";

	/** One request per page for what only the box knows about these ids —
	 * where each sits against the fixed anchor basis. Absent is "not
	 * looked at", and the meaning lens then paints nothing. */
	async function on_page(medias) {
		page = medias;
		const ids = medias.map((m) => m.id);
		colours = await colours_of(ids);
	}

	// ── a chip paints (item 7) ───────────────────────────────────────────
	// The counts door answers the *records* behind one chip's number
	// (`ids_for`), collected in the same pass as the number — so the paint
	// and the pill can never disagree, which is the one way this would
	// have been worse than no paint at all.

	/** The chip a pointer is settled on, and what came back for it. */
	let hover_chip;
	let paint_ids;
	/** Painting only once there is something honest to paint: a list the
	 * box couldn't get paints **nothing and says nothing**, because an
	 * empty set drawn as a paint reads as "none of these". */
	$: lit = !!hover_chip && !!paint_ids;

	/** Per (membership, chip). The membership does not change while a
	 * pointer moves along a rail, so a chip asked about once answers
	 * instantly ever after — and `null` is remembered too, so a box that
	 * couldn't answer isn't asked again on every pass of the finger. */
	let paints = new Map();
	let paints_for;
	$: if (paints_for !== membership) {
		paints_for = membership;
		paints = new Map();
	}

	const ask_paint = debounce_trailing(async (chip, m, of) => {
		try {
			// No candidates: this chip is priced anyway and its row joins
			// the end of `counts`, so one request buys exactly the one
			// answer a hover needs.
			const answer = await view_counts({
				membership: m,
				candidates: [],
				ids_for: { filter: chip.filter, of },
			});
			// The question moved while this was in the air: an answer to the
			// old one is not an answer to this one.
			if (m !== membership) return;
			const ids = ids_painted(answer, chip.filter);
			paints.set(chip.key, ids ?? null);
			// The pointer may have moved on while this was in the air.
			if (hover_chip?.key === chip.key) paint_ids = ids;
		} catch {
			// A door that couldn't answer paints nothing; the chip's own
			// `?` already says so, and a second sentence would be noise.
		}
	}, 400);

	/** `(colour) => (chip) => void` — a strip's own hue, curried, because
	 * every strip hands its chips the same one. */
	const paint_on = (tint) => (chip) => {
		if (!chip?.filter) return;
		hover_chip = { key: chip.key ?? filter_key(chip.filter), filter: chip.filter, tint };
		const seen = paints.get(hover_chip.key);
		paint_ids = seen ?? undefined;
		// `undefined` is "never asked"; `null` is "asked, and the box
		// couldn't say" — only the first is worth a request. With no page
		// on screen there is nothing to paint either way, and an empty
		// `of` would put the door through the whole corpus for it.
		if (seen === undefined && page.length)
			ask_paint(hover_chip, membership, page.map((m) => m.id));
	};
	const paint_off = () => {
		hover_chip = undefined;
		paint_ids = undefined;
	};

	// ── the near-misses — this screen's alone ────────────────────────────
	let edge;
	async function refresh_edge() {
		edge = await edge_of(id).catch(() => undefined);
	}
	async function fence(verb, media_id) {
		try {
			// 200 even on a refusal — the sentence rides `refused`, never a
			// thrown error (`slepau/kurji/src/views.rs`'s `views_fence`).
			const result = await fence_view(id, { [verb]: [media_id] });
			const [why] = fence_refusals(result);
			last_error = why ?? "";
			preview?.refresh();
			refresh_edge();
		} catch (e) {
			last_error = refusal_sentence(e);
		}
	}
	const fence_out = (media_id) => fence("out", media_id);

	// ── the folded strips ────────────────────────────────────────────────
	let open = { people: false, places: false };
	const flip = (k) => (open = { ...open, [k]: !open[k] });
	let hovered = {};
	$: people_bar = slab_bar(strip.people?.chips ?? []);
	$: places_bar = slab_bar(strip.places?.chips ?? []);
	// A person is not a topic: every name in a household lands on or near
	// `family`, so the basis would paint this bar one colour and lose the
	// only thing it is for — telling Mum from Rosa at a glance.
	const person_colour = (s) => `hsl(${name_hue(s.label)} 45% 55%)`;

	/** A label **is** a topic, so the box can place it: one ask for the
	 * whole strip (`POST /lanli/colours {words}`), remembered for the
	 * page's life because an anchor is a pure function of the word and a
	 * basis that never moves. A word it has nothing for keeps the strip's
	 * own colour rather than a guessed hue. */
	let tints = new Map();
	const ask_tints = debounce_trailing(async (words) => {
		tints = await word_colours(words);
	}, 400);
	$: place_words = (strip.places?.chips ?? []).map((c) => c.label);
	$: if (place_words.length) ask_tints(place_words);
	// Reactive, not `const`: the hues land a beat after the strip does,
	// and a plain function would never be re-read when they do.
	$: place_tint = (word) => word_css(tints.get(word)) ?? "var(--links)";
	$: place_colour = (s) => place_tint(s.word);

	// ── the When strip's drag ────────────────────────────────────────────
	let hist_el;
	let dragging;
	const frac_of = (e) => {
		const r = hist_el.getBoundingClientRect();
		return (e.clientX - r.left) / r.width;
	};
	function hist_down(e) {
		if (!has_span(histogram)) return;
		const t = t_at(histogram, frac_of(e));
		// Dragging always means an absolute range — it leaves the rolling
		// window behind, and the sentence says so.
		const from = date_filter?.value?.from ?? histogram.from;
		const to = date_filter?.value?.to ?? histogram.to;
		dragging = Math.abs(t - from) < Math.abs(t - to) ? "from" : "to";
		membership = set_date_filter(membership, { from, to, clock });
		hist_el.setPointerCapture(e.pointerId);
		hist_move(e);
	}
	function hist_move(e) {
		if (!dragging || !has_span(histogram)) return;
		const t = t_at(histogram, frac_of(e));
		const v = date_filter_of(membership)?.filter?.value ?? {};
		const gap = Math.round((histogram.to - histogram.from) * 0.02);
		const next =
			dragging === "from"
				? { ...v, from: Math.min(t, (v.to ?? histogram.to) - gap) }
				: { ...v, to: Math.max(t, (v.from ?? histogram.from) + gap) };
		// The rail is a read and follows the drag live; the record waits
		// for the finger to come off, so the preview and the near-misses
		// aren't re-asked forty times across one gesture.
		membership = set_date_filter(membership, { ...next, within: undefined, clock });
	}
	function hist_up() {
		if (!dragging) return;
		dragging = undefined;
		commit();
	}
	$: sel_from = frac_at(histogram, date_filter?.value?.from) ?? 0;
	$: sel_to = frac_at(histogram, date_filter?.value?.to) ?? 1;
	$: banded = date_filter?.value?.from != null || date_filter?.value?.to != null;
	$: hist_max = Math.max(1, ...(histogram?.buckets ?? [1]));
	$: ticks = axis_ticks(histogram);

	onDestroy(() => {
		save.cancel();
		ask_counts.cancel();
		ask_paint.cancel();
		ask_tints.cancel();
		clearTimeout(typing);
		if (loaded && is_fresh_untouched({ name, membership, layout })) {
			// Never touched — the abandoned-draft courtesy (`views.js`,
			// `is_fresh_untouched`): a "New view" tap and a change of mind
			// leaves nothing on the shelf.
			delete_view(id).catch(() => {});
		}
	});
</script>

<div class="room">
	<div class="toolbar serration-pad">
		<LensBar active="views" on_home={() => navigate(at(VIEWS_PATH))}>
			<Link class="tool" to={at(view_path(id))} title="See the built view">Done</Link>
		</LensBar>
	</div>

	{#if gone}
		<div class="tip fc"><span>This view is gone — it may have been deleted.</span></div>
	{:else if !loaded}
		<div class="hint"><Loading size="48px" /></div>
	{:else}
		<header class="head">
			<input
				class="name"
				value={name}
				on:change={(e) => set_name(e.target.value)}
				placeholder="wedding"
				title="What this view is called"
			/>
			<span class="sentence" title={sentence}>{sentence}</span>
			<span class="count">
				<!-- "not asked yet" and "couldn't be had" are different
				     answers, and only the second one is a sentence -->
				{saving ? "Saving…" : counts ? count_label(counts.total) : "…"}
				{#if undated_note}<span class="where">· {undated_note}</span>{/if}
			</span>
			<span class="grow" />
			<!-- order is a mode, never a side effect: nothing re-sorts
			     because a chip lit, because the grid is the same real estate
			     the layout is and everything would move under a finger -->
			<span class="seg">
				{#each ORDERS as o}
					<button
						class:on={order === o.value && (o.value !== "closest" || rankable)}
						disabled={o.value === "closest" && !rankable}
						title={o.value === "closest" && !rankable
							? "ask for something first — closeness needs something to be close to"
							: o.note}
						on:click={() => set_order(o.value)}>{o.label}</button
					>
				{/each}
			</span>
			<select class="shape" value={shape} on:change={(e) => set_shape(e.target.value)}>
				{#each SHAPES as s}<option value={s.value}>{s.label}</option>{/each}
			</select>
			<button class="quiet" on:click={clear} title="Start the question again">clear</button>
		</header>

		{#if shape === "group-by"}
			<div class="group-by">
				<input
					value={group_label}
					on:change={(e) => set_group_label(e.target.value)}
					placeholder="the label to group by"
				/>
			</div>
		{/if}

		{#if gap_line || last_error}
			<div class="tip fc">
				<span>{last_error || gap_line}</span>
			</div>
		{/if}

		<div class="split">
			<div class="gridwrap">
				{#if is_blank_membership(membership)}
					<p class="hint-line">
						Nothing asked yet — this is everything you have. Every chip on the
						right says what it would leave standing.
					</p>
				{/if}
				<!-- always rendered, always one height: a legend that appeared
				     when a lens lit would shove the grid down under the finger
				     that lit it -->
				<div class="legend" class:lit={!!lens || lit}>
					<span class="what"
						>{lit
							? `${LENSES.chip} — ${filter_label(hover_chip.filter)}`
							: lens
								? LENSES[lens]
								: "hover a strip to paint the grid"}</span
					>
					{#if lens === "meaning" && !lit}
						{#each anchors.length ? anchors.map((a) => a.key) : Object.keys(ANCHOR_HUE) as key}
							{#if ANCHOR_HUE[key] != null}
								<span class="key"
									><i style="background:{anchor_css(key, 1, 55)}" />{key}</span
								>
							{/if}
						{/each}
					{/if}
				</div>
				<ViewGrid
					bind:this={preview}
					{id}
					{layout}
					{paint}
					{on_page}
					on_remove={fence_out}
					empty_title="Nothing matches — loosen a strip, or clear the question."
					empty_emoji="🔍"
				/>

				{#if edge?.near?.length}
					<section class="near">
						<h4>Near misses — {edge_line(edge)}</h4>
						<p class="hint-line">
							One tap in, one tap out. This is the only place these show.
						</p>
						<div class="near-list">
							{#each edge.near as media_id (media_id)}
								<div class="near-item">
									<Media media={{ id: media_id }} query="type=image/webp&max=500_2" grid />
									<div class="near-actions">
										<button on:click={() => fence("in", media_id)}>In</button>
										<button on:click={() => fence("out", media_id)}>Out</button>
									</div>
								</div>
							{/each}
						</div>
					</section>
				{/if}
			</div>

			<aside class="drawer" class:asking>
				<!-- words: the door to the whole thing. Type, and every other
				     strip becomes a readout of what you found. -->
				<section
					class="strip"
					role="group"
					style="--sc:var(--tone-warn)"
					on:mouseenter={lens_on("meaning")}
					on:mouseleave={lens_off}
				>
					<h3>
						<i class="sdot" />Words
						<small>a word is a direction — Enter keeps it</small>
					</h3>
					<div class="ask" class:lit={strip.words?.terms?.length}>
						{#each strip.words?.terms ?? [] as t (t.key)}
							<span class="tok" class:pick={tuned.text === t.key}>
								<button
									class="tw"
									title={`${t.n == null ? "couldn't ask" : count_word(t.n)} · ${filter_min(t.filter) ?? "likely"}`}
									on:click={() => (tuned = { ...tuned, text: t.key })}>{t.label}</button
								>
								<button class="tx" title="drop this word" on:click={() => drop(t.filter)}
									>×</button
								>
							</span>
						{/each}
						<input
							class="qin"
							placeholder={strip.words?.terms?.length ? "and…" : "receipts, iceland, rosa…"}
							value={q}
							on:input={(e) => type_q(e.target.value)}
							on:keydown={(e) => e.key === "Enter" && keep_word()}
						/>
					</div>
					<Detents
						tuning={strip.words?.tuning}
						idle={q ? `press Enter to keep “${q}”` : "type a word to see where it lands"}
						on_tune={tune}
					/>
					<div class="row two vocab">
						{#each strip.words?.chips ?? [] as c (c.key)}
							<Chip
								chip={c}
								colour="var(--tone-warn)"
								title={`${c.type} · ${count_word(c.corpus)} on the box`}
								on_pick={pick}
								on_hover={paint_on("var(--tone-warn)")}
								on_out={paint_off}
							/>
						{/each}
					</div>
				</section>

				<!-- people: told names only — no model ever guesses a face -->
				<section
					class="strip"
					role="group"
					style="--sc:var(--serration)"
					on:mouseenter={lens_on("meaning")}
					on:mouseleave={lens_off}
				>
					<h3>
						<i class="sdot" />People
						<small>{count_word(strip.people?.offer ?? 0)} named</small>
						<button class="fold" class:up={open.people} on:click={() => flip("people")}
							>{open.people ? "fold" : "open"}</button
						>
					</h3>
					{#if open.people}
						<div class="row two">
							{#each strip.people?.chips ?? [] as c (c.key)}
								<Chip
									chip={c}
									colour={`hsl(${name_hue(c.label)} 45% 55%)`}
									on_pick={pick}
									on_hover={paint_on(`hsl(${name_hue(c.label)} 45% 55%)`)}
									on_out={paint_off}
								/>
							{/each}
						</div>
					{:else}
						<Bar
							bar={people_bar}
							colour={person_colour}
							chosen={(s) => !!find_filter(membership, s.filter)}
							on_hover={(s) => {
								hovered = { ...hovered, people: s };
								paint_on(person_colour(s))(s);
							}}
							on_out={() => {
								hovered = { ...hovered, people: undefined };
								paint_off();
							}}
							on_take={(s) => pick({ filter: s.filter })}
						/>
					{/if}
					<Detents
						tuning={strip.people?.tuning}
						hover={hovered.people}
						idle={people_bar.words
							? `${count_word(people_bar.total)} faces someone put a name to`
							: "nobody's named yet — say who's in a photo"}
						on_tune={tune}
					/>
				</section>

				<!-- places: what a folder is *about*, never which one. Paths
				     are output, so nothing here asks for one. -->
				<section
					class="strip"
					role="group"
					style="--sc:var(--links)"
					on:mouseenter={lens_on("meaning")}
					on:mouseleave={lens_off}
				>
					<h3>
						<i class="sdot" />Places
						<small>{count_word(strip.places?.offer ?? 0)} words</small>
						<button class="fold" class:up={open.places} on:click={() => flip("places")}
							>{open.places ? "fold" : "open"}</button
						>
					</h3>
					{#if open.places}
						<div class="row two scroll">
							{#each strip.places?.chips ?? [] as c (c.key)}
								<Chip
									chip={c}
									colour={place_tint(c.label)}
									on_pick={pick}
									on_hover={paint_on(place_tint(c.label))}
									on_out={paint_off}
								/>
							{/each}
						</div>
					{:else}
						<Bar
							bar={places_bar}
							colour={place_colour}
							chosen={(s) => !!find_filter(membership, s.filter)}
							on_hover={(s) => {
								hovered = { ...hovered, places: s };
								paint_on(place_colour(s))(s);
							}}
							on_out={() => {
								hovered = { ...hovered, places: undefined };
								paint_off();
							}}
							on_take={(s) => pick({ filter: s.filter })}
						/>
					{/if}
					<Detents
						tuning={strip.places?.tuning}
						hover={hovered.places}
						idle={`${count_word(places_bar.total)} words on what you're holding`}
						on_tune={tune}
					/>
					{#if membership.folders?.length}
						<!-- A view may hold a real folder whole, by reference — but
						     **paths are output, never input** (item 12): nothing here
						     asks a person to remember what their folders are called,
						     and no picker survives a thousand ingested ones. What is
						     already held shows, and can be let go. -->
						<h4>and these folders, whole</h4>
						<div class="folders">
							{#each membership.folders as path (path)}
								<span class="held">
									<code>{path}</code>
									<button
										class="tx"
										title="Stop including this folder"
										on:click={() => drop_folder(path)}>×</button
									>
								</span>
							{/each}
						</div>
					{/if}
				</section>

				<!-- the shelf: the judgment that keeps a view from filling
				     with build output and app data -->
				<section
					class="strip"
					role="group"
					style="--sc:var(--tone-ok)"
					on:mouseenter={lens_on("meaning")}
					on:mouseleave={lens_off}
				>
					<h3><i class="sdot" />Shelf <small>where the box filed it</small></h3>
					<div class="row three">
						{#each strip.shelf?.chips ?? [] as c (c.key)}
							<Chip
								chip={c}
								colour="var(--tone-ok)"
								title={SHELF_WHY[c.label]}
								on_pick={pick}
								on_hover={paint_on("var(--tone-ok)")}
								on_out={paint_off}
							/>
						{/each}
					</div>
					<Detents
						tuning={strip.shelf?.tuning}
						idle="keep, tuck, or the machine's own"
						on_tune={tune}
					/>
				</section>

				<!-- when: which clock, a rolling window, or a dragged range -->
				<section
					class="strip"
					role="group"
					style="--sc:var(--tone-warn)"
					on:mouseenter={lens_on("date")}
					on:mouseleave={lens_off}
				>
					<h3>
						<i class="sdot" />When
						<small>{date_filter ? filter_label(date_filter) : "any time"}</small>
					</h3>
					<!-- the clock, and what each one costs: a download has no
					     EXIF date, so `taken` simply can't place it -->
					<div
						class="seg clocks"
						role="group"
						on:mouseenter={lens_on("blank")}
						on:mouseleave={lens_on("date")}
					>
						{#each gaps as c (c.key)}
							<button class:on={clock === c.key} title={c.note} on:click={() => set_clock(c.key)}>
								{c.label}
								<b>{c.blank == null ? "" : `${count_word(c.blank)} blank`}</b>
							</button>
						{/each}
					</div>
					{#if has_span(histogram)}
						<div
							class="hist"
							bind:this={hist_el}
							on:pointerdown={hist_down}
							on:pointermove={hist_move}
							on:pointerup={hist_up}
							on:pointercancel={hist_up}
						>
							{#each histogram.buckets as h, i}
								<div
									class="bar"
									class:live={!banded ||
										(i / histogram.buckets.length >= sel_from &&
											(i + 1) / histogram.buckets.length <= sel_to + 0.001)}
									style="height:{Math.max(6, (h / hist_max) * 100)}%"
								/>
							{/each}
							{#if banded}
								<div
									class="sel"
									style="left:{sel_from * 100}%; width:{(sel_to - sel_from) * 100}%"
								/>
								<div class="handle" style="left:{sel_from * 100}%" />
								<div class="handle" style="left:{sel_to * 100}%" />
							{/if}
						</div>
						<div class="ticks">
							{#each ticks as t}<span style="left:{t.at * 100}%">{t.year}</span>{/each}
						</div>
					{:else}
						<p class="hint-line">
							Nothing here carries a {CLOCKS.find((c) => c.key === clock)?.label.toLowerCase()} date.
						</p>
					{/if}
					<!-- relative, rolling — a view is a standing question -->
					<div class="row two">
						{#each strip.when?.chips ?? [] as c (c.key)}
							<Chip
								chip={c}
								colour="var(--tone-warn)"
								on_pick={set_window}
								on_hover={paint_on("var(--tone-warn)")}
								on_out={paint_off}
							/>
						{/each}
					</div>
				</section>

				<section
					class="strip"
					role="group"
					style="--sc:var(--tone-ok)"
					on:mouseenter={lens_on("kind")}
					on:mouseleave={lens_off}
				>
					<h3><i class="sdot" />Kind <small>all eight of them</small></h3>
					<div class="row two">
						{#each strip.kind?.chips ?? [] as c (c.key)}
							<Chip
								chip={c}
								colour="var(--tone-ok)"
								on_pick={pick}
								on_hover={paint_on("var(--tone-ok)")}
								on_out={paint_off}
							/>
						{/each}
					</div>
				</section>

				<section
					class="strip"
					role="group"
					style="--sc:var(--text-muted)"
					on:mouseenter={lens_on("arrival")}
					on:mouseleave={lens_off}
				>
					<h3><i class="sdot" />How it came</h3>
					<div class="row two">
						{#each strip.arrival?.chips ?? [] as c (c.key)}
							<Chip
								chip={c}
								colour="var(--text-muted)"
								on_pick={pick}
								on_hover={paint_on("var(--text-muted)")}
								on_out={paint_off}
							/>
						{/each}
					</div>
					{#if strip.machine?.chips?.length}
						<h4>and off which machine</h4>
						<div class="row two">
							{#each strip.machine.chips as c (c.key)}
								<Chip
									chip={c}
									colour="var(--text-muted)"
									on_pick={pick}
									on_hover={paint_on("var(--text-muted)")}
									on_out={paint_off}
								/>
							{/each}
						</div>
					{/if}
				</section>
			</aside>
		</div>
	{/if}
</div>

<style>
	/* one screen, and the page itself never scrolls: the toolbar, the
	   head, then a body whose two panes scroll independently. A grid you
	   scroll while the drawer slides out from under you is the messy
	   version. */
	/* one screen, and the page itself never scrolls: the chrome takes what
	   it needs and the two panes below share the rest, each scrolling
	   inside itself. A grid you scroll while the rail slides out from
	   under you is the messy version. */
	.room {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		overflow: hidden;
	}
	.room > :global(*) {
		flex: 0 0 auto;
	}
	.toolbar {
		background: var(--background-body);
		padding-bottom: 4px;
		border-bottom: 1px solid var(--border);
	}
	.toolbar :global(.tool) {
		text-decoration: none;
	}
	.hint {
		display: flex;
		justify-content: center;
		padding: 2em 0;
	}
	.hint-line {
		color: var(--text-muted);
		font-size: 0.85em;
		margin: 6px 2px;
	}

	/* the head never wraps: the panes below must not move when the
	   sentence or the counts change */
	.head {
		display: flex;
		flex-wrap: nowrap;
		gap: 0.7em;
		align-items: center;
		padding: 6px 8px;
		overflow: hidden;
	}
	.head > :global(*) {
		white-space: nowrap;
	}
	.grow {
		flex: 1;
	}
	.name {
		width: 9em;
		margin: 0;
		padding: 2px 6px;
		font-weight: bold;
	}
	.sentence {
		font-weight: bold;
		overflow: hidden;
		text-overflow: ellipsis;
		max-width: 34%;
	}
	.count {
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.shape {
		width: auto;
		margin: 0;
		padding: 2px 1.6em 2px 6px;
		font-size: 0.85em;
	}
	.quiet {
		background: none;
		border: none;
		color: var(--text-muted);
		cursor: pointer;
		padding: 0 4px;
		font-size: 0.85em;
	}
	.quiet:hover {
		color: var(--text-bright);
	}
	.group-by {
		padding: 0 8px 6px;
	}
	.group-by input {
		margin: 0;
		max-width: 20em;
	}

	/* segmented pickers — a mode, not a filter */
	.seg {
		display: flex;
		gap: 0;
		flex-shrink: 0;
	}
	.seg button {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 1px;
		margin: 0;
		padding: 3px 8px;
		border: 1px solid var(--border);
		border-radius: 0;
		background: transparent;
		color: inherit;
		font: inherit;
		font-size: 0.8em;
		cursor: pointer;
		line-height: 1.2;
	}
	.seg button:first-child {
		border-radius: 4px 0 0 4px;
	}
	.seg button:last-child {
		border-radius: 0 4px 4px 0;
	}
	.seg button + button {
		border-left: none;
	}
	.seg button.on {
		background: color-mix(in srgb, var(--sc, var(--links)) 22%, transparent);
		border-color: color-mix(in srgb, var(--sc, var(--links)) 60%, var(--border));
	}
	.seg button:disabled {
		opacity: 0.4;
		cursor: default;
	}
	.seg button b {
		font-weight: normal;
		font-size: 0.8em;
		opacity: 0.6;
		font-variant-numeric: tabular-nums;
	}
	.clocks {
		width: 100%;
		margin-bottom: 0.4em;
	}
	.clocks button {
		flex: 1 1 0;
		min-width: 0;
	}

	/* the two panes */
	.room > .split {
		flex: 1 1 auto;
	}
	.split {
		display: grid;
		grid-template-columns: minmax(0, 1fr) clamp(18em, 26vw, 22em);
		gap: 0.8em;
		align-items: stretch;
		min-height: 0;
		padding: 0 8px 8px;
	}
	.gridwrap {
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		scrollbar-width: thin;
	}
	.drawer {
		display: flex;
		flex-direction: column;
		gap: 0.5em;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		scrollbar-width: thin;
		padding-right: 0.2em;
		transition: opacity 150ms ease;
	}
	/* the rail is being re-read: the numbers on it are a moment old, and
	   saying so beats freezing or blanking them */
	.drawer.asking {
		opacity: 0.82;
	}

	/* strips — nothing here may change size or position while the person
	   is tapping: every slot is a fixed height, and any list that can
	   grow scrolls inside itself instead of pushing the strips below it */
	.strip {
		border: 1px solid var(--border);
		border-left: 3px solid var(--sc);
		border-radius: 6px;
		padding: 0.5em 0.7em 0.7em;
		flex-shrink: 0;
	}
	.strip:hover {
		background: color-mix(in srgb, var(--sc) 6%, transparent);
	}
	.strip h3 {
		margin: 0 0 0.45em;
		font-size: 0.85em;
		display: flex;
		align-items: baseline;
		gap: 0.4em;
	}
	.strip h3 small {
		margin-left: auto;
		font-weight: normal;
		color: var(--text-muted);
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		max-width: 60%;
	}
	.strip h4 {
		margin: 0.6em 0 0.35em;
		font-size: 0.72em;
		font-weight: normal;
		color: var(--text-muted);
	}
	.sdot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--sc);
		align-self: center;
		flex-shrink: 0;
	}
	/* a folder the view already holds by reference */
	.folders {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3em;
	}
	.held {
		display: inline-flex;
		align-items: center;
		max-width: 100%;
		border: 1px solid var(--border);
		border-radius: 3px;
		padding: 0 0 0 0.4em;
		font-size: 0.78em;
	}
	.held code {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.fold {
		margin: 0 0 0 0.5em;
		padding: 0 0.5em;
		height: 1.5em;
		border: 1px solid var(--border);
		border-radius: 3px;
		background: transparent;
		color: var(--text-muted);
		font: inherit;
		font-size: 0.85em;
		cursor: pointer;
		flex-shrink: 0;
	}
	.fold:hover,
	.fold.up {
		color: var(--text-bright);
		border-color: color-mix(in srgb, var(--sc) 60%, var(--border));
	}

	/* the ask: words already kept, and the one still being typed. Only
	   Enter reaches the wire — a keystroke must not become a request. */
	.ask {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px;
		min-height: 2.15em;
		padding: 3px 5px;
		border: 1px solid var(--border);
		border-radius: 4px;
		background: var(--background);
	}
	.ask.lit {
		border-color: color-mix(in srgb, var(--sc) 55%, transparent);
	}
	.ask .qin {
		flex: 1;
		min-width: 5em;
		width: auto;
		margin: 0;
		padding: 0;
		border: 0;
		background: transparent;
		color: inherit;
		font: inherit;
		font-size: 0.85em;
	}
	.ask .qin:focus {
		outline: none;
	}
	.tok {
		display: inline-flex;
		align-items: center;
		height: 1.65em;
		border-radius: 3px;
		background: color-mix(in srgb, var(--sc) 20%, transparent);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--sc) 45%, transparent);
	}
	.tok.pick {
		background: color-mix(in srgb, var(--sc) 36%, transparent);
		box-shadow: inset 0 0 0 1px var(--sc);
	}
	.tw,
	.tx {
		height: 100%;
		margin: 0;
		border: 0;
		background: transparent;
		color: inherit;
		font: inherit;
		font-size: 0.8em;
		cursor: pointer;
	}
	.tw {
		padding: 0 0.15em 0 0.5em;
		font-weight: 600;
	}
	.tx {
		padding: 0 0.4em 0 0.25em;
		color: var(--text-muted);
	}
	.tx:hover {
		color: var(--text-bright);
	}

	/* pill rows are a real grid — every pill the same width, aligned */
	.row {
		display: grid;
		gap: 0.3em;
		margin-top: 0.4em;
	}
	.row.two {
		grid-template-columns: 1fr 1fr;
	}
	.row.three {
		grid-template-columns: 1fr 1fr 1fr;
	}
	/* a vocabulary can be thousands of words long; the slot it lives in
	   is always the same height, so nothing below it ever moves */
	.row.vocab {
		grid-auto-rows: 1.85em;
		height: 6.1em;
		align-content: start;
		overflow-y: auto;
		scrollbar-width: thin;
		overscroll-behavior: contain;
	}
	.row.scroll {
		grid-auto-rows: 1.85em;
		max-height: 10.7em;
		align-content: start;
		overflow-y: auto;
		scrollbar-width: thin;
		overscroll-behavior: contain;
	}

	/* the When strip's shape */
	.hist {
		position: relative;
		display: flex;
		align-items: flex-end;
		gap: 1px;
		height: 3.2em;
		cursor: ew-resize;
		touch-action: none;
		user-select: none;
	}
	.bar {
		flex: 1;
		background: var(--text-muted);
		opacity: 0.3;
		border-radius: 1px 1px 0 0;
		pointer-events: none;
	}
	.bar.live {
		background: var(--sc);
		opacity: 0.85;
	}
	.sel {
		position: absolute;
		top: 0;
		bottom: 0;
		background: color-mix(in srgb, var(--sc) 14%, transparent);
		pointer-events: none;
	}
	.handle {
		position: absolute;
		top: -2px;
		bottom: -2px;
		width: 4px;
		margin-left: -2px;
		border-radius: 2px;
		background: var(--sc);
		pointer-events: none;
	}
	.ticks {
		position: relative;
		height: 1.1em;
		font-size: 0.65em;
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	.ticks span {
		position: absolute;
		transform: translateX(-50%);
		top: 0.2em;
	}

	/* the legend: ten anchors, the same colour on every box, so a legend
	   printed once stays true */
	.legend {
		display: flex;
		flex-wrap: nowrap;
		align-items: center;
		gap: 0.8em;
		height: 1.7em;
		padding: 0 2px;
		font-size: 0.72em;
		color: var(--text-muted);
		overflow: hidden;
		opacity: 0.55;
		transition: opacity 150ms ease;
	}
	.legend.lit {
		opacity: 1;
	}
	.legend .what {
		font-weight: 600;
		white-space: nowrap;
	}
	.legend .key {
		display: inline-flex;
		align-items: center;
		gap: 0.3em;
	}
	.legend .key i {
		width: 9px;
		height: 9px;
		border-radius: 2px;
	}

	/* the near-misses — the builder's alone */
	.near {
		border-top: 1px solid var(--border);
		margin-top: 10px;
		padding-top: 8px;
	}
	.near h4 {
		margin: 0;
		font-size: 0.95em;
	}
	.near-list {
		display: flex;
		gap: 10px;
		overflow-x: auto;
	}
	.near-item {
		display: flex;
		flex-direction: column;
		gap: 4px;
		width: 7rem;
		flex: none;
	}
	.near-item :global(img) {
		aspect-ratio: 1;
	}
	.near-actions {
		display: flex;
		gap: 4px;
	}
	.near-actions button {
		flex: 1;
		margin: 0;
		padding: 2px;
		font-size: 0.8em;
	}

	/* a phone: the drawer becomes a sheet on the bottom edge, where a
	   thumb is, and the grid keeps room to scroll past it */
	@media (max-width: 56em) {
		.split {
			grid-template-columns: minmax(0, 1fr);
		}
		.gridwrap {
			padding-bottom: 46vh;
		}
		.drawer {
			position: fixed;
			left: 0;
			right: 0;
			bottom: 0;
			max-height: 44vh;
			background: var(--background-body);
			border-top: 1px solid var(--border);
			padding: 0.6em;
			z-index: 5;
		}
		.sentence {
			max-width: 45%;
		}
		.name {
			width: 6em;
		}
	}
</style>
