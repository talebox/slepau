<script>
	/**
	 * The rail — play's drawer, faithfully, on the engine
	 * (`docs/room.md` §4). It owns **no grid and no network**: `Room`
	 * hands it a `question` and the engine's synchronous `sweep`, and
	 * every tap, drag and keystroke here builds a new question and calls
	 * `on_change` once — the whole room repaints in the same frame.
	 *
	 * The rules it keeps, all of them ported from `play/Strips.svelte`:
	 * - **Colour is navigation.** Every strip wears its own hue (`--sc`),
	 *   pushed down into the chips: kinds with their glyphs, the shelf's
	 *   traffic light, the vocabulary's type hues, people on evenly
	 *   spaced hues (`anchors.js`'s `person_hues`), places on the fixed
	 *   basis (`word_colours`, session-cached — a slab's first hover
	 *   paints instantly, and the ask itself rides the island's one
	 *   lanli bucket so a tone can't spend what a walk needs).
	 * - **Stillness.** Every slot is a fixed height; quiet pills keep
	 *   their slots; the histogram is always 48 bars; the Machines strip
	 *   keeps blank slots until the tree answers; the tip line is a
	 *   fixed-height slot that is simply empty when quiet. Nothing may
	 *   appear, grow or reflow under a finger — so a slot's prose wraps
	 *   to the room it has rather than being cut at the rail's floor, the
	 *   ask row never wraps at all (the kept words give way to the input),
	 *   and a vocabulary row scrolls inside its own fixed box (FEEL-6,
	 *   FEEL-8).
	 * - **A strip is a lens before it's a filter.** Hovering says so
	 *   through `on_lens` (the Field paints from the same snapshot);
	 *   hovering a chip also names its exact records through `on_paint`
	 *   (`rail.js`'s `chip_ids` — the paint and the pill read one join).
	 * - **A chosen pill selects; its × removes** — so with two labels
	 *   chosen, either can drive the detent row (play `:820–834`).
	 * - **The resolve readout**: hovering a Places word shows which real
	 *   folders carry it, each with an × that writes `folders_out` — a
	 *   readout with an escape hatch, never a folder picker. It floats
	 *   outside the drawer's flow, so nothing under the pointer moves.
	 * - **On a sheet ≤56em the rail is a pose, not a column.** `Room` gives
	 *   it the whole area below the toolbar (a fixed, opaque pane over the
	 *   grid — 390px of pills and histogram, not a 296px column in a 44vh
	 *   sheet) and the ▤ box in this head puts the field back, full-sheet.
	 *   Every rule above holds there too: fixed slots, one scrollbar inside
	 *   the rail, nothing reflows under a finger.
	 */
	import { onDestroy } from "svelte";
	import Bar from "./Bar.svelte";
	import Chip from "./Chip.svelte";
	import Correlation from "./Correlation.svelte";
	import Detents from "./Detents.svelte";
	import Media from "./Media.svelte";
	import { person_hues, word_colours, word_css } from "./anchors";
	import { poster_q } from "@utils/media";
	import { source_refusal } from "./snapshot";
	import {
		BUCKETS,
		KIND_HUE,
		KIND_SAT,
		SHELF_HUE,
		TYPE_HUE,
		axis_ticks,
		chip_ids,
		clock_gaps,
		count_line,
		frac_at,
		has_span,
		resolve_rows,
		sentence_of,
		strips_from,
		t_at,
	} from "./rail";
	import {
		ORDERS,
		SHAPES,
		SHELF_WHY,
		add_folder_out,
		count_word,
		date_filter_of,
		edge_line,
		empty_membership,
		filter_key,
		filter_label,
		filter_name,
		filters_of,
		find_filter,
		inventory_line,
		is_blank_membership,
		is_word_filter,
		make_filter,
		near_word,
		remove_folder,
		remove_folder_out,
		set_date_filter,
		set_filter_min,
		swap_filter,
		toggle_filter,
		with_min,
		with_near_cut,
		word_of,
	} from "./views";

	/** `{membership, q, clock, order, layout}` — `engine.js`'s shape. */
	export let question;
	/** The engine's sweep, or `null` while the snapshot loads. */
	export let sweep = null;
	/** `engine.js`'s `offer(snap)`: `{vocabulary, machines, people}`. */
	export let offer = { vocabulary: [], machines: [], people: [] };
	/** The snapshot itself — chip paints, tints, the resolve readout. */
	export let snap = null;
	/** The loaded saved view, or `null` — the `+` scratch (`BASE/new`),
	 * nothing loaded and nothing minted. The home view is an ordinary
	 * loaded view here, renamed and fenced like any other. */
	export let view = null;
	/** `"idle" | "saving" | "saved" | "error:<msg>"` — one quiet word. */
	export let saving = "idle";
	/** `{in, close, near: [id]}` — only rendered when a view is loaded. */
	export let edge = null;
	/** Every question edit goes through this one door. */
	export let on_change = () => {};
	/** The name field's commit: a mint when the `+` scratch is what's
	 * loaded, a rename when a view is — the home view included. */
	export let on_save = () => {};
	export let on_lens = () => {};
	export let on_paint = () => {};
	export let on_fence = () => {};
	export let on_close = () => {};

	/** Optional: the small-screen pose switch (`Room.svelte`'s build split)
	 * — put the rail away and give the sheet to the field. Rendered as a
	 * glyph box, and only ever visible at <= 56em (the CSS decides). */
	export let on_field = undefined;

	/** The builder's pencil, drawn rather than typed — the ✎ dingbat
	 * (U+270E) falls back to whatever the reader's system has (`Tabs.svelte`'s
	 * own note), and this head and that bar must show the same control. */
	const PENCIL =
		"M12.146.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1 0 .708l-10 10a.5.5 0 0 1-.168.11l-5 2a.5.5 0 0 1-.65-.65l2-5a.5.5 0 0 1 .11-.168l10-10zM11.207 2.5 13.5 4.793 14.793 3.5 12.5 1.207 11.207 2.5zm1.586 3L10.5 3.207 4 9.707V10h.5a.5.5 0 0 1 .5.5v.5h.5a.5.5 0 0 1 .5.5v.5h.293l6.5-6.5zm-9.761 5.175-.106.106-1.528 3.821 3.821-1.528.106-.106A.5.5 0 0 1 5 12.5V12h-.5a.5.5 0 0 1-.5-.5V11h-.5a.5.5 0 0 1-.468-.325z";

	// ── local state: selection, folds, hovers — never the question ───────
	/** Which chosen chip each dimension's detent row drives (play's
	 * `sel`): `{text, person, label, shelf, event}` → `filter_key`. */
	let sel = {};
	let open = { people: false, places: false };
	let hovered = {};
	/** The resolve readout: `{word, rows}` — rows `null` until the tree
	 * answers, with the door's own sentence beside an answer that never
	 * came (`resolve_for_note`). Floats outside the drawer's flow. */
	let resolve_for = null;
	let resolve_for_note = "";

	$: membership = question?.membership ?? empty_membership();
	$: q = question?.q ?? "";
	$: clock = question?.clock ?? "taken";
	$: order = question?.order ?? "newest";
	// The question speaks shape *words* (`store.js`'s `blank_question`,
	// Room's `question_of`) — the wire's `{shape, name}` object exists
	// only at the PATCH edge (`layout_wire`, Room's). Reading the word
	// through `shape_of` here was the bug that pinned every question to
	// "Group by a label".
	$: shape = question?.layout ?? "flat";
	$: group_label = question?.group ?? "";
	$: strips = strips_from(sweep, offer, question, sel, snap);
	$: strip = Object.fromEntries(strips.map((s) => [s.key, s]));
	$: sentence = sentence_of(membership, filter_label);
	$: date_filter = date_filter_of(membership)?.filter;
	$: blank = is_blank_membership(membership) && !String(q).trim();
	$: rankable = !!sweep?.strength;
	$: err = typeof saving === "string" && saving.startsWith("error:") ? saving.slice(6).trim() : "";
	$: saving_word = saving === "saving" ? "saving…" : saving === "saved" ? "saved" : err ? "error" : "";

	// The head's count line — `rail.js`'s own rule (`count_line`), read on
	// two screens: this head, and the phone's field bar (`Room.svelte`).
	$: head_count = count_line({ sweep, snap, offer, blank });

	// ── colour: local tones, no round trip inside the feel loop ──────────
	$: hues = person_hues(offer?.people ?? []);
	const person_css = (name) => `hsl(${hues.get(name) ?? 0} 60% 55%)`;
	const kind_css = (c) =>
		`hsl(${KIND_HUE[c.filter?.value] ?? 0} ${KIND_SAT[c.filter?.value] ?? 60}% 55%)`;
	const shelf_css = (c) => `hsl(${SHELF_HUE[c.label] ?? 0} 55% 55%)`;
	const type_css = (c) => `hsl(${TYPE_HUE[c.type] ?? 265} 55% 60%)`;
	/** The Words strip's vocabulary chips — **hidden for now** (owner,
	 * 2026-09-23): the row holds the *librarian's* vocabulary (labels, faces,
	 * occasions — `rail.js`'s `offer`), and beside the box it read as a
	 * library the box did not have. The fold and its slots stay (`SLOTS.words`,
	 * FEEL-8), and so does `.row.vocab`'s fixed-height CSS; the paint is one
	 * flag away. */
	const SHOW_VOCAB = false;

	/** The basis's word tones (`POST /kurji/colours`, session-cached in
	 * `anchors.js`) — asked once per new word, painted from the cache
	 * ever after. A word the box said nothing about keeps the strip's
	 * own colour rather than a guessed one. The ask rides the island's
	 * one bucket (`anchors.js` → `lanli.js`): while the door is refusing
	 * it never leaves the client, so a slab's tone cannot spend what a
	 * walk's `/kurji/about` needs. */
	let tints = new Map();
	let tint_timer;
	$: place_words = [
		...new Set([
			...(strip.places?.chips ?? []).map((c) => c.label),
			...(strip.places?.bar?.slabs ?? []).map((s) => s.word),
		]),
	];
	$: ask_tints(place_words);
	function ask_tints(words) {
		if (!words.length) return;
		clearTimeout(tint_timer);
		tint_timer = setTimeout(async () => {
			tints = await word_colours(words);
		}, 300);
	}
	$: place_css = (word) => word_css(tints.get(word)) ?? "hsl(265 55% 62%)";

	// ── the commits: one new question, one on_change ─────────────────────
	const change = (m, extra = {}) => on_change({ ...question, membership: m, ...extra });
	const type_q = (v) => on_change({ ...question, q: v });

	/** Enter crystallizes the tail: a direction becomes a condition of
	 * its own, with its own row, so one can be loosened without retyping
	 * another. A word already in the question — on either side of the
	 * `words | bar` choice — is one condition already: Enter clears the
	 * tail and selects it rather than ANDing a second copy. */
	/** **The box's text is the question's words.** Every *finished* token of
	 * it is a word filter — a token followed by a comma or a space, and the
	 * tail once Enter commits it — so a half-typed word is never a question:
	 * lanli's bucket is per word, and a word per keystroke is nine asks in
	 * four seconds, the ninth refused (FEEL-9's incident). The tail in
	 * flight still searches the vocabulary below, so typing narrows the
	 * words on offer without asking the box for anything.
	 *
	 * Nothing appears as a tag: the text is the whole of it, and dropping a
	 * word is editing the text. A word that changes case keeps its filter —
	 * and with it its mode, its cut and its detent — because the match is
	 * `word_of`, lower-cased. The last token is what the bar reads: the word
	 * you are typing is the one you are talking about. */
	function type_words(text, { commit_tail = false } = {}) {
		const raw = String(text).split(/[,\s]+/);
		const ended = /[,\s]$/.test(String(text));
		const said = raw.filter(Boolean);
		const words = commit_tail || ended ? said : said.slice(0, -1);
		const held = new Map(
			filters_of(membership)
				.filter(({ filter }) => is_word_filter(filter))
				.map(({ filter }) => [word_of(filter).toLowerCase(), filter]),
		);
		const wanted = new Set(words.map((w) => w.toLowerCase()));
		let m = membership;
		for (const [word, filter] of held) if (!wanted.has(word)) m = toggle_filter(m, filter);
		for (const word of words)
			if (!held.has(word.toLowerCase())) m = toggle_filter(m, make_filter("text", word));
		const last = words[words.length - 1] ?? said[said.length - 1];
		if (last)
			sel = {
				...sel,
				text: filter_key(held.get(last.toLowerCase()) ?? make_filter("text", last)),
			};
		if (m === membership && text === q) return;
		change(m, { q: text });
	}

	/** A word arriving from anywhere but the box (a view opened, a pill
	 * taken below) shows up in the box too. Only words the box does not
	 * already say are added, so the caret and the tail being typed are
	 * never touched. */
	$: held_words = filters_of(membership)
		.filter(({ filter }) => is_word_filter(filter))
		.map(({ filter }) => word_of(filter));
	$: if (held_words.length) {
		const said = String(q)
			.split(/[,\s]+/)
			.filter(Boolean);
		const missing = held_words.filter(
			(w) => !said.some((s) => s.toLowerCase() === w.toLowerCase()),
		);
		const next = [...said, ...missing].join(", ");
		if (missing.length && next !== q) change(membership, { q: next });
	}

	/** The words row's own removal (a suggestion's ×): the filter goes *and*
	 * so does the word in the box — the text says the question, both ways. */
	function drop_word(chip) {
		if (!chip?.filter) return;
		const word = is_word_filter(chip.filter) ? word_of(chip.filter).toLowerCase() : null;
		const text = word
			? String(q)
					.split(/[,\s]+/)
					.filter(Boolean)
					.filter((w) => w.toLowerCase() !== word)
					.join(", ")
			: q;
		change(toggle_filter(membership, chip.filter), { q: text });
	}

	/** A chosen pill selects for the detent row; an unchosen one commits
	 * (and selects — you tune what you just asked for). */
	function pick(chip) {
		if (!chip?.filter) return;
		sel = { ...sel, [chip.filter.type]: filter_key(chip.filter) };
		if (chip.chosen) return;
		change(toggle_filter(membership, chip.filter));
	}
	const drop = (chip) => chip?.filter && change(toggle_filter(membership, chip.filter));

	/** A detent tap. On the live tail — not yet in the question — it
	 * crystallizes at that floor: tuning a direction makes it durable. */
	function tune(filter, min) {
		if (find_filter(membership, filter))
			return change(set_filter_min(membership, filter, min));
		if (filter?.type === "text") {
			sel = { ...sel, text: filter_key(filter) };
			change(toggle_filter(membership, with_min(filter, min)), { q: "" });
		}
	}

	/** The word's two filters (`docs/room.md` §4): the librarian's own words
	 * (`text`), or the correlation bar (`near` word seed). A mode chosen on
	 * a live tail crystallizes it — `tune`'s own rule, a direction made
	 * durable — and a pill already in the question is swapped in place,
	 * same group, same index, so the question never reshuffles under the
	 * finger. A swap is also the one edit `set_filter_min` cannot do:
	 * `filter_key` names the *type*, so the address is the stable name. */
	function set_word_mode(word, mode) {
		const at = filters_of(membership).find(
			({ filter }) => is_word_filter(filter) && word_of(filter) === word,
		);
		const next = mode === "bar" ? near_word(word) : make_filter("text", word);
		sel = { ...sel, text: filter_key(next) };
		if (!at) return change(toggle_filter(membership, next), { q: "" });
		if (at.filter.type === next.type) return;
		change(swap_filter(membership, at, next));
	}

	/** A dragged cut: the word's `near` clause at another cosine. Every
	 * move is a new question (`Correlation.svelte` throttles to a frame),
	 * and the landed set is untouched — the ask went out at the widest
	 * cut, so the floor slides locally with no new ask. */
	function set_word_cut(word, cut) {
		const at = filters_of(membership).find(
			({ filter }) => filter.type === "near" && word_of(filter) === word,
		);
		if (!at) return;
		change(swap_filter(membership, at, with_near_cut(at.filter, cut)));
	}

	/** The clock lives on the date filter when one exists AND on
	 * `question.clock` — kept in sync, `ViewBuilder`'s own way. */
	function set_clock(c) {
		const m = date_filter
			? set_date_filter(membership, { ...date_filter.value, clock: c })
			: membership;
		on_change({ ...question, clock: c, membership: m });
	}

	/** The When presets **replace** the date filter rather than stacking:
	 * a view holds one question about when. Same window twice = off. */
	function set_window(chip) {
		const within = chip.filter.value.within;
		const same =
			date_filter?.value?.within === within &&
			(date_filter.value.clock ?? "taken") === clock;
		change(set_date_filter(membership, same ? undefined : { within, clock }));
	}

	const drop_folder = (path) => change(remove_folder(membership, path));
	const restore_folder = (path) => change(remove_folder_out(membership, path));
	const toggle_out = (path) =>
		change(
			(membership.folders_out ?? []).includes(path)
				? remove_folder_out(membership, path)
				: add_folder_out(membership, path),
		);

	function clear() {
		sel = {};
		resolve_for = null;
		on_change({ ...question, membership: empty_membership(), q: "" });
	}
	const set_order = (v) => on_change({ ...question, order: v });
	// Shape words in, shape words out — leaving group-by lets go of the
	// label, so a saved flat view and the question it asks stay one shape.
	const set_shape = (v) =>
		on_change({ ...question, layout: v, group: v === "group-by" ? group_label : "" });
	const set_group = (v) => on_change({ ...question, layout: "group-by", group: v });

	// ── the lens and the paint ───────────────────────────────────────────
	$: words_lens = { type: rankable ? "strength" : "meaning" };
	const lens_on = (l) => () => on_lens(l);
	const lens_off = () => {
		on_lens(null);
		on_paint(null);
		resolve_for = null;
	};

	/** A chip's own lens, where the grammar has one — the rest keep the
	 * strip's. */
	const chip_lens = (chip) => {
		const t = chip?.filter?.type;
		if (t === "person") return { type: "person", name: filter_name(chip.filter) };
		if (t === "shelf") return { type: "shelf", name: filter_name(chip.filter) };
		if (t === "counted") return { type: "counted" };
		if (t === "label" || t === "event")
			return { type: "word", kind: t, word: filter_name(chip.filter) };
		return null;
	};
	/** Hovering a chip paints its exact records — a local join, no round
	 * trip — and, for a Places word, opens the resolve readout. */
	function chip_hover(chip, tint, resolve = false) {
		if (!chip?.filter) return;
		const l = chip_lens(chip);
		if (l) on_lens(l);
		const ids = chip_ids(snap, chip.filter);
		on_paint(ids ? { ids, tint } : null);
		if (resolve) {
			const word = filter_name(chip.filter);
			resolve_for = { word, rows: resolve_rows(snap, word) };
			resolve_for_note = source_refusal(snap, "places");
		}
	}
	const chip_leave = (back) => () => {
		on_lens(back ?? null);
		on_paint(null);
		resolve_for = null;
	};

	const tok_in = (t) => () => on_lens({ type: "token", filter: t.filter });

	/** A slab reads out in the strip's own detent row and paints through
	 * the lens — the tones are local, so the first hover answers. */
	const slab_in = (k, lens_of) => (s) => {
		hovered = { ...hovered, [k]: s };
		on_lens(lens_of(s));
		if (k === "places") {
			resolve_for = { word: s.word, rows: resolve_rows(snap, s.word) };
			resolve_for_note = source_refusal(snap, "places");
		}
	};
	const slab_out = (k, back) => () => {
		hovered = { ...hovered, [k]: undefined };
		on_lens(back);
		resolve_for = null;
	};
	/** A slab commits and opens the strip — you should see what you just
	 * did land in the pills it came from. */
	const take_slab = (k) => (s) => {
		pick({ filter: s.filter, chosen: !!find_filter(membership, s.filter) });
		open = { ...open, [k]: true };
	};
	const flip = (k) => (open = { ...open, [k]: !open[k] });

	// ── the When strip's drag: live, throttled with rAF ──────────────────
	const FLAT = Array(BUCKETS).fill(0);
	$: hist = sweep?.hist ?? null;
	$: bars = hist?.buckets ?? FLAT;
	$: hist_max = Math.max(1, ...bars);
	$: sel_from = frac_at(hist, date_filter?.value?.from) ?? 0;
	$: sel_to = frac_at(hist, date_filter?.value?.to) ?? 1;
	$: banded = date_filter?.value?.from != null || date_filter?.value?.to != null;
	$: ticks = axis_ticks(hist);
	$: gaps = clock_gaps(sweep?.undated);

	let hist_el;
	let dragging;
	let raf = 0;
	const frac_of = (e) => {
		const r = hist_el.getBoundingClientRect();
		return (e.clientX - r.left) / r.width;
	};
	const span_gap = (h) => Math.round((h.to - h.from) * 0.02);
	function hist_down(e) {
		if (!has_span(hist)) return;
		const t = t_at(hist, frac_of(e));
		// Dragging always means an absolute range — it leaves the rolling
		// window behind, and the sentence says so.
		const from = date_filter?.value?.from ?? hist.from;
		const to = date_filter?.value?.to ?? hist.to;
		dragging = Math.abs(t - from) < Math.abs(t - to) ? "from" : "to";
		const v =
			dragging === "from"
				? { from: Math.min(t, to - span_gap(hist)), to }
				: { from, to: Math.max(t, from + span_gap(hist)) };
		change(set_date_filter(membership, { ...v, clock }));
		hist_el.setPointerCapture(e.pointerId);
	}
	function hist_move(e) {
		if (!dragging || !has_span(hist)) return;
		const f = frac_of(e);
		if (raf) return;
		// Local sweeps are free, but one per frame is plenty.
		raf = requestAnimationFrame(() => {
			raf = 0;
			drag_to(f);
		});
	}
	function drag_to(f) {
		if (!dragging || !has_span(hist)) return;
		const t = t_at(hist, f);
		const v = date_filter?.value ?? {};
		const next =
			dragging === "from"
				? { ...v, from: Math.min(t, (v.to ?? hist.to) - span_gap(hist)) }
				: { ...v, to: Math.max(t, (v.from ?? hist.from) + span_gap(hist)) };
		change(set_date_filter(membership, { ...next, within: undefined, clock }));
	}
	function hist_up() {
		dragging = undefined;
		if (raf) cancelAnimationFrame(raf);
		raf = 0;
	}

	onDestroy(() => {
		clearTimeout(tint_timer);
		if (raf) cancelAnimationFrame(raf);
	});
</script>

<aside class="rail">
	<!-- the head: every row a fixed height, nothing may reflow -->
	<header class="head">
		<div class="hrow top">
			<input
				class="name"
				value={view?.name ?? ""}
				placeholder="name it to keep it"
				title={view ? "Rename this view" : "Name it to keep it on the shelf"}
				on:change={(e) => on_save(e.target.value)}
			/>
			<span class="save-word">{saving_word}</span>
			{#if on_field}
				<button
					class="glyph-btn pose"
					title="Put the rail away, show the field"
					on:click={() => on_field()}
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
						<path d="M1 1h6v6H1V1zm8 0h6v6H9V1zM1 9h6v6H1V9zm8 0h6v6H9V9z" />
					</svg>
				</button>
			{/if}
			<button class="glyph-btn edit lit" title="Close the builder" on:click={() => on_close()}>
				<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
					<path d={PENCIL} />
				</svg>
			</button>
		</div>
		<div class="hrow line sentence" title={sentence}>{sentence}</div>
		<div class="hrow line count" title={head_count}>{head_count}</div>
		<div class="hrow modes">
			<span class="seg tiny">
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
				{#each SHAPES as s}<option value={s.value} title={s.note}>{s.label}</option>{/each}
			</select>
			<button class="quiet clear" on:click={clear} title="Start the question again">clear</button>
		</div>
		<!-- a fixed slot: the error, or the group-by label — empty when
		     quiet, never appearing or vanishing -->
		<div class="hrow tipline">
			{#if err}
				<span class="err" title={err}>{err}</span>
			{:else if shape === "group-by"}
				<input
					class="gin"
					value={group_label}
					placeholder="the label to group by"
					on:change={(e) => set_group(e.target.value)}
				/>
			{/if}
		</div>
	</header>

	<!-- words: the door to the whole thing. Type, and every other strip
	     becomes a readout of what you found. -->
	<section
		class="strip"
		role="group"
		style="--sc:hsl(50 70% 55%)"
		on:mouseenter={() => on_lens(words_lens)}
		on:mouseleave={lens_off}
	>
		<h3>
			<i class="sdot" />Words
			<small>{strip.words.legend}</small>
		</h3>
		<div class="ask" class:lit={strip.words.terms.length}>
			<input
				class="qin"
				placeholder="receipts, iceland, rosa…"
				value={q}
				on:input={(e) => type_words(e.target.value)}
				on:keydown={(e) => e.key === "Enter" && type_words(q, { commit_tail: true })}
			/>
		</div>
		<Correlation
			row={strip.words.correlation}
			idle="type a word to see it land"
			on_mode={set_word_mode}
			on_cut={set_word_cut}
		/>
		{#if SHOW_VOCAB}
			<div class="row two vocab">
				{#each strip.words.chips as c (c.key)}
					<Chip
						chip={c}
						colour={type_css(c)}
						title={`${c.type} · ${count_word(c.corpus)} on the box`}
						on_pick={pick}
						on_drop={drop_word}
						on_hover={(ch) => chip_hover(ch, type_css(c))}
						on_out={chip_leave(words_lens)}
					/>
				{/each}
			</div>
		{/if}
	</section>

	<!-- people: told names only — no model ever guesses a face -->
	<section
		class="strip"
		role="group"
		style="--sc:hsl(330 60% 60%)"
		on:mouseenter={lens_on({ type: "person" })}
		on:mouseleave={lens_off}
	>
		<h3>
			<i class="sdot" />People
			<small>{strip.people.legend}</small>
			<button
				class="fold"
				class:up={open.people}
				aria-expanded={open.people}
				aria-label="People"
				on:click={() => flip("people")}
			>
				<svg class="chev" aria-hidden="true" fill="currentColor" viewBox="0 0 16 16">
					<path
						d="M4.646 6.146a.5.5 0 0 1 .708 0L8 8.793l2.646-2.647a.5.5 0 0 1 .708.708l-3 3a.5.5 0 0 1-.708 0l-3-3a.5.5 0 0 1 0-.708z"
					/>
				</svg>
			</button>
		</h3>
		{#if open.people}
			<div class="row two people">
				{#each strip.people.chips as c (c.key)}
					<Chip
						chip={c}
						colour={person_css(c.label)}
						on_pick={pick}
						on_drop={drop}
						on_hover={(ch) => chip_hover(ch, person_css(c.label))}
						on_out={chip_leave({ type: "person" })}
					/>
				{/each}
			</div>
		{:else}
			<Bar
				bar={strip.people.bar}
				colour={(s) => person_css(s.word)}
				chosen={(s) => !!find_filter(membership, s.filter)}
				on_hover={slab_in("people", (s) => ({ type: "person", name: s.word }))}
				on_out={slab_out("people", { type: "person" })}
				on_take={take_slab("people")}
			/>
		{/if}
		<Detents
			tuning={strip.people.tuning}
			hover={hovered.people}
			idle=""
			on_tune={tune}
		/>
	</section>

	<!-- places: what a folder is *about*, never which one. Paths are
	     output — the resolve readout shows them, its × drops one. -->
	<section
		class="strip"
		role="group"
		style="--sc:hsl(265 55% 62%)"
		on:mouseenter={lens_on({ type: "meaning" })}
		on:mouseleave={lens_off}
	>
		<h3>
			<i class="sdot" />Places
			<small>{strip.places.legend}</small>
			<button
				class="fold"
				class:up={open.places}
				aria-expanded={open.places}
				aria-label="Places"
				on:click={() => flip("places")}
			>
				<svg class="chev" aria-hidden="true" fill="currentColor" viewBox="0 0 16 16">
					<path
						d="M4.646 6.146a.5.5 0 0 1 .708 0L8 8.793l2.646-2.647a.5.5 0 0 1 .708.708l-3 3a.5.5 0 0 1-.708 0l-3-3a.5.5 0 0 1 0-.708z"
					/>
				</svg>
			</button>
		</h3>
		{#if open.places}
			<div class="row two scroll">
				{#each strip.places.chips as c (c.key)}
					<Chip
						chip={c}
						colour={place_css(c.label)}
						on_pick={pick}
						on_drop={drop}
						on_hover={(ch) => chip_hover(ch, place_css(c.label), true)}
						on_out={chip_leave({ type: "meaning" })}
					/>
				{/each}
			</div>
		{:else}
			<Bar
				bar={strip.places.bar}
				colour={(s) => place_css(s.word)}
				chosen={(s) => !!find_filter(membership, s.filter)}
				on_hover={slab_in("places", (s) => ({ type: "word", kind: "label", word: s.word }))}
				on_out={slab_out("places", { type: "meaning" })}
				on_take={take_slab("places")}
			/>
		{/if}
		<Detents
			tuning={strip.places.tuning}
			hover={hovered.places}
			idle=""
			on_tune={tune}
		/>
		{#if strip.places.folders.length}
			<!-- a view may hold a real folder whole, by reference — shown,
			     and let go of, never picked here -->
			<h4>and these folders, whole</h4>
			<div class="folders">
				{#each strip.places.folders as path (path)}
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
		{#if strip.places.folders_out.length}
			<h4>and never these</h4>
			<div class="folders">
				{#each strip.places.folders_out as path (path)}
					<span class="held out">
						<code>{path}</code>
						<button class="tx" title="Let this folder back in" on:click={() => restore_folder(path)}
							>×</button
						>
					</span>
				{/each}
			</div>
		{/if}
	</section>

	<!-- the shelf: the judgment that keeps a view from filling with
	     build output and app data -->
	<section
		class="strip"
		role="group"
		style="--sc:hsl(150 55% 55%)"
		on:mouseenter={lens_on({ type: "shelf" })}
		on:mouseleave={lens_off}
	>
		<h3><i class="sdot" />Shelf <small>{strip.shelf.legend}</small></h3>
		<div class="row three">
			{#each strip.shelf.chips as c (c.key)}
				<Chip
					chip={c}
					colour={shelf_css(c)}
					title={SHELF_WHY[c.label]}
					on_pick={pick}
					on_drop={drop}
					on_hover={(ch) => chip_hover(ch, shelf_css(c))}
					on_out={chip_leave({ type: "shelf" })}
				/>
			{/each}
		</div>
		<Detents tuning={strip.shelf.tuning} idle="" on_tune={tune} />
	</section>

	<!-- when: which clock, a rolling window, or a dragged range -->
	<section
		class="strip"
		role="group"
		style="--sc:hsl(35 80% 55%)"
		on:mouseenter={lens_on({ type: "date" })}
		on:mouseleave={lens_off}
	>
		<h3>
			<i class="sdot" />When
			<small>{strip.when.legend}</small>
		</h3>
		<!-- the clock, and what each one costs: a download has no EXIF
		     date, so `taken` simply can't place it. mtime says … until
		     the tree answers. -->
		<div
			class="seg clocks"
			role="group"
			on:mouseenter={lens_on({ type: "blank" })}
			on:mouseleave={lens_on({ type: "date" })}
		>
			{#each gaps as c (c.key)}
				<button class:on={clock === c.key} title={c.note} on:click={() => set_clock(c.key)}>
					{c.label}
					<b>{c.blank == null ? "…" : `${count_word(c.blank)} blank`}</b>
				</button>
			{/each}
		</div>
		<!-- always 48 bars, always 3.2em — an empty clock is an empty
		     strip, never a shorter one -->
		<div
			class="hist"
			class:dead={!has_span(hist)}
			bind:this={hist_el}
			on:pointerdown={hist_down}
			on:pointermove={hist_move}
			on:pointerup={hist_up}
			on:pointercancel={hist_up}
		>
			{#each bars as h, i}
				<div
					class="bar"
					class:live={!banded ||
						(i / bars.length >= sel_from && (i + 1) / bars.length <= sel_to + 0.001)}
					style="height:{Math.max(6, (h / hist_max) * 100)}%"
				/>
			{/each}
			{#if banded && has_span(hist)}
				<div class="sel" style="left:{sel_from * 100}%; width:{(sel_to - sel_from) * 100}%" />
				<div class="handle" style="left:{sel_from * 100}%" />
				<div class="handle" style="left:{sel_to * 100}%" />
			{/if}
		</div>
		<div class="ticks">
			{#each ticks as t}<span style="left:{t.at * 100}%">{t.year}</span>{/each}
		</div>
		<!-- relative, rolling — a view is a standing question -->
		<div class="row presets">
			{#each strip.when.chips as c (c.key)}
				<Chip chip={c} colour="hsl(35 80% 55%)" on_pick={set_window} />
			{/each}
		</div>
	</section>

	<!-- kind: the eight the record knows, each wearing its own hue -->
	<section
		class="strip"
		role="group"
		style="--sc:hsl(205 60% 55%)"
		on:mouseenter={lens_on({ type: "kind" })}
		on:mouseleave={lens_off}
	>
		<h3><i class="sdot" />Kind <small>{strip.kind.legend}</small></h3>
		<div class="row two">
			{#each strip.kind.chips as c (c.key)}
				<Chip
					chip={c}
					colour={kind_css(c)}
					on_pick={pick}
					on_drop={drop}
					on_hover={(ch) => chip_hover(ch, kind_css(c))}
					on_out={chip_leave({ type: "kind" })}
				/>
			{/each}
		</div>
	</section>

	<!-- how it came: the arrival, and the counter's two faces -->
	<section
		class="strip"
		role="group"
		style="--sc:var(--text-muted)"
		on:mouseenter={lens_on({ type: "arrival" })}
		on:mouseleave={lens_off}
	>
		<h3><i class="sdot" />How it came</h3>
		<div class="row two">
			{#each strip.arrival.chips as c (c.key)}
				<Chip
					chip={c}
					colour="var(--text-muted)"
					on_pick={pick}
					on_drop={drop}
					on_hover={(ch) => chip_hover(ch, "var(--text-muted)")}
					on_out={chip_leave({ type: "arrival" })}
				/>
			{/each}
		</div>
	</section>

	<!-- machines: always present — blank slots until the tree answers -->
	<section class="strip" role="group" style="--sc:var(--text-muted)" on:mouseleave={lens_off}>
		<h3><i class="sdot" />Machines <small>{strip.machine.legend}</small></h3>
		<div class="row two machines">
			{#each strip.machine.chips as c (c.key)}
				<Chip chip={c} colour="var(--text-muted)" on_pick={pick} on_drop={drop} />
			{/each}
		</div>
	</section>

	<!-- the near-misses — a saved view's alone, one tap in, one tap out.
	     An edge that couldn't be worked out keeps the head line and drops
	     the list: the door says why it's empty (`edge_line`'s `reason`),
	     and a strip that just vanishes says nothing at all. -->
	{#if view && (edge?.near?.length || edge?.reason)}
		<section class="strip near" role="group" style="--sc:var(--text-muted)">
			<h3><i class="sdot" />Near misses <small>{edge_line(edge)}</small></h3>
			{#if edge?.near?.length}
				<p class="hint-line">One tap in, one tap out. This is the only place these show.</p>
				<div class="near-list">
					{#each edge.near as media_id (media_id)}
						<div class="near-item">
							<!-- The thumb's own box: square, positioned, clipped. Media's
							     placeholder and its binary tile lay themselves over the
							     cell they're given, and without one here they took the
							     whole room. -->
							<div class="near-thumb">
								<Media media={{ id: media_id }} query={poster_q({ id: media_id })} grid />
							</div>
							<div class="near-actions">
								<button on:click={() => on_fence("in", media_id)}>In</button>
								<button on:click={() => on_fence("out", media_id)}>Out</button>
							</div>
						</div>
					{/each}
				</div>
			{/if}
		</section>
	{/if}
</aside>

<!-- the resolve readout: which real folders a word resolved to, and the
     × that drops one. Floats outside the drawer's flow, so nothing the
     person is pointing at moves. -->
{#if resolve_for}
	<div class="resolve" role="tooltip">
		<div class="resolve-head">
			<b>{resolve_for.word}</b>
			{#if resolve_for.rows}
				<small
					>{resolve_for.rows.length} folder{resolve_for.rows.length === 1 ? "" : "s"}</small
				>
			{/if}
		</div>
		{#if !resolve_for.rows}
			<!-- A walk that stopped short says the box's own sentence; a walk
			     that is simply still out says it is waiting (`docs/room.md`
			     §2 — a failure must not read as a wait) -->
			<small class="resolve-foot">{resolve_for_note || "the tree hasn't answered yet"}</small>
		{:else}
			{#each resolve_for.rows.slice(0, 14) as r (r.path)}
				{@const dropped = (membership.folders_out ?? []).includes(r.path)}
				<div class="resolve-row" class:dropped>
					<code>{r.path}</code>
					<span class="rn">{r.n.toLocaleString()}</span>
					<button
						class="x"
						title={dropped ? "let it back in" : "not this one"}
						on:click={() => toggle_out(r.path)}>{dropped ? "+" : "×"}</button
					>
				</div>
			{/each}
			{#if resolve_for.rows.length > 14}
				<div class="resolve-row">
					<code class="rest">…and {resolve_for.rows.length - 14} more</code>
				</div>
			{/if}
			<small class="resolve-foot"
				>every folder whose placard says this; their contents inherit it</small
			>
		{/if}
	</div>
{/if}

<style>
	/* the rail: one column that scrolls inside itself. Room owns the
	   container (the split, the phone sheet); this owns the inside. */
	.rail {
		width: clamp(18.5em, 23vw, 21em);
		max-width: 100%;
		height: 100%;
		box-sizing: border-box;
		display: flex;
		flex-direction: column;
		gap: 0.5em;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		scrollbar-width: thin;
		padding-right: 0.2em;
	}
	/* On a sheet narrower than 56em the rail is not a column in a box any
	   more: Room hands it the whole screen (the builder pose), so it takes
	   the whole width — pills and the histogram get 390px, not 296. */
	@media (max-width: 56em) {
		.rail {
			width: 100%;
			padding-right: 0;
		}
	}

	/* the head — every row a fixed height, so nothing below it ever
	   moves when a count, a word or an error changes */
	.head {
		flex-shrink: 0;
		display: flex;
		flex-direction: column;
	}
	/* On the phone's pane (`Room.svelte`'s ≤56em drawer) the corner is kept
	   off the head's *left*: the head is the block the gear hangs over — its
	   rows run from the pane's top past the gear's bottom edge (128.2px at
	   390) — so the whole head starts past the notch's width and the pane
	   owes the corner no top offset at all. `--gear-notch-w` is 40px at 390,
	   the corridor `docs/ui/chrome.md` gives the gear, and the pane's own
	   0.6em puts the first glyph at 55.6, past the 44px hitbox. A standalone
	   door has no machine: the fallback keeps this a no-op. */
	@media (max-width: 56em) {
		.head {
			padding-left: var(--gear-notch-w, 0px);
		}
	}
	.hrow {
		display: flex;
		align-items: center;
		gap: 0.5em;
		overflow: hidden;
	}
	.hrow > * {
		white-space: nowrap;
	}
	.top {
		height: 2.4em;
		gap: 0.4em;
	}
	.name {
		flex: 1;
		min-width: 0;
		margin: 0;
		padding: 2px 6px;
		font-weight: bold;
	}
	.save-word {
		min-width: 4.5em;
		text-align: right;
		color: var(--text-muted);
		font-size: 0.78em;
	}
	/* ≤40em the bar stacks and the pane starts lowest, so the notch indent
	   above costs this row its full 40px on the narrowest phone: at 320 the
	   name field has 119.2px of text room against the 139.6px "name it to
	   keep it", and the placeholder was cut. An *empty* save-word slot is
	   reserving 55.5px for a word that isn't there: while it has nothing to
	   say it keeps nothing, and takes its room back the moment it does (it
	   speaks only over a typed name, whose text scrolls under the caret like
	   any input's). Narrower than 40em the head also has the width for it:
	   measured 2026-09-22, 320x720. */
	@media (max-width: 40em) {
		.save-word:empty {
			min-width: 0;
		}
	}
	/* A glyph-only control. The same 1.6em box the bar's ✎ wears
	   (`Tabs.svelte`) — a glyph is a control, never a stray character in a
	   row of text. */
	.glyph-btn {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: 1.6em;
		height: 1.6em;
		margin: 0;
		padding: 0;
		border: 1px solid transparent;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
		color: inherit;
		font: inherit;
		font-size: 0.9em;
		line-height: 1;
		opacity: 0.7;
		cursor: pointer;
	}
	.glyph-btn:hover {
		opacity: 1;
	}
	.glyph-btn.lit {
		opacity: 1;
		border-color: color-mix(in srgb, var(--selection) 70%, transparent);
	}
	.glyph-btn svg {
		width: 1em;
		height: 1em;
	}
	/* The pose switch exists only where the split stacks (Room's own 56em
	   query) — rendered always, seen there. */
	.pose {
		display: none;
	}
	@media (max-width: 56em) {
		.pose {
			display: inline-flex;
		}
	}
	.line {
		height: 1.5em;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		display: block;
		line-height: 1.5em;
		font-size: 0.85em;
	}
	.sentence {
		font-weight: bold;
	}
	.count {
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	.modes {
		height: 2em;
		gap: 0.4em;
	}
	/* The shape picker and `clear` share what the order seg leaves. A
	   <select>'s min-content is its *widest option* ("Group by a label"),
	   so with the old `width: auto` the row measured 306px inside a 293px
	   rail and `clear` was clipped off the right edge — the defect. */
	.shape {
		flex: 1 1 auto;
		min-width: 0;
		max-width: 12em;
		height: 1.9em;
		margin: 0;
		padding: 0 1.5em 0 0.45em;
		font-size: 0.8em;
	}
	.clear {
		flex: 0 0 auto;
		height: 1.9em;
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
	/* the tip slot: fixed, and simply empty when there's nothing to say */
	.tipline {
		height: 1.4em;
		font-size: 0.78em;
	}
	.err {
		color: var(--tone-err, #d66);
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.gin {
		flex: 1;
		min-width: 0;
		height: 1.4em;
		margin: 0;
		padding: 0 4px;
		font-size: 0.95em;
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
		overflow: hidden;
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
		white-space: nowrap;
	}
	.seg.tiny button {
		--sc: hsl(0 0% 60%);
		flex-direction: row;
		/* the same 1.9em box as the shape picker beside it — the two sit on
		   one baseline in `.modes` or neither does */
		height: 1.9em;
		padding: 0 0.5em;
	}
	.clocks {
		width: 100%;
		margin-bottom: 0.45em;
	}
	.clocks button {
		flex: 1 1 0;
		min-width: 0;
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
	/* the fold: a strip is a readout at rest and a picker when asked */
	.fold {
		display: inline-flex;
		align-items: center;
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
	/* The state *is* the control: the chevron points down while the strip is
	   open and right while it is folded, and the `h3`'s visible word is the
	   name (`aria-expanded` carries the state). The flip still happens under
	   reduced motion — it just arrives without animating. */
	.fold .chev {
		display: block;
		width: 1em;
		height: 1em;
		transition: transform 0.15s ease;
	}
	.fold:not(.up) .chev {
		transform: rotate(-90deg);
	}
	@media (prefers-reduced-motion: reduce) {
		.fold .chev {
			transition: none;
		}
	}

	/* the ask: one input, and the words it says *are* the words. No kept-word
	   chips (2026-09-22): the text is the question — type to add, backspace
	   to remove — and Enter mints nothing, so nothing here can grow or wrap
	   under the hand (FEEL-6's row, whose `.tok` machinery this retires). */
	.ask {
		display: flex;
		flex-wrap: nowrap;
		align-items: center;
		gap: 4px;
		min-height: 2.15em;
		padding: 3px 5px;
		border: 1px solid var(--border);
		border-radius: 4px;
		background: var(--background);
		overflow: hidden;
	}
	.ask.lit {
		border-color: color-mix(in srgb, var(--sc) 55%, transparent);
	}
	/* The input reads as an input: its own edge and ground inside the ask's,
	   with the whole row to be wide in. */
	.ask .qin {
		flex: 1 1 6em;
		min-width: 6em;
		width: auto;
		height: 1.7em;
		margin: 0;
		padding: 0 0.45em;
		border: 1px solid color-mix(in srgb, var(--text-main) 22%, transparent);
		border-radius: 3px;
		background: color-mix(in srgb, var(--text-main) 6%, transparent);
		color: inherit;
		font: inherit;
		font-size: 0.85em;
	}
	.ask .qin:focus {
		outline: none;
		border-color: color-mix(in srgb, var(--sc) 55%, transparent);
	}
	.ask .qin::placeholder {
		color: var(--text-muted);
		opacity: 0.85;
	}
	/* (the kept-word chips' `.tok`/`.tw`/`.tx` rules went with the chips:
	   the box's text is the question's words now — nothing to style but the
	   input, and nothing to wrap under the hand.) */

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
	   is always the same height, so nothing below it ever moves — and it
	   scrolls inside itself, like Places, because the word a person
	   expected is not always the one the first box holds: the strip hands
	   it two boxes' worth (FEEL-8) */
	.row.vocab {
		grid-auto-rows: 1.85em;
		height: 6.4em;
		align-content: start;
		overflow-y: auto;
		scrollbar-width: thin;
		overscroll-behavior: contain;
	}
	/* the empty slot's one line — same height, quieter voice. The sentence
	   wraps to the room it needs inside the slot: a hint cut at the rail's
	   floor (`…type to search ev…`) reads as a broken room, and the row's
	   6.4em holds two lines of it without moving anything below. */
	.vhint {
		grid-column: 1 / -1;
		align-self: start;
		padding-top: 0.3em;
		text-align: center;
		color: var(--text-muted);
		font-size: 0.78em;
		overflow: hidden;
	}
	.row.people {
		grid-auto-rows: 1.85em;
		height: 6.4em;
		align-content: start;
		overflow-y: auto;
		scrollbar-width: thin;
		overscroll-behavior: contain;
	}
	.row.scroll {
		grid-auto-rows: 1.85em;
		height: 10.7em;
		align-content: start;
		overflow-y: auto;
		scrollbar-width: thin;
		overscroll-behavior: contain;
	}
	/* two by two, at every rail width: `3 months` does not fit in a
	   quarter of the rail, and a preset that says `3 month` is litter */
	.presets {
		grid-template-columns: 1fr 1fr;
		margin-top: 0.5em;
	}
	/* the machine strip keeps one row of height even when the tree
	   answers "no machines" — a strip is a shape, not a hole */
	.machines {
		grid-auto-rows: 1.85em;
		min-height: 1.85em;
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
	.held.out code {
		text-decoration: line-through;
		opacity: 0.6;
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
	.hist.dead {
		cursor: default;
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
	/* year marks: a 28-year span is a smear without them */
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

	/* the near-misses */
	.hint-line {
		color: var(--text-muted);
		font-size: 0.85em;
		margin: 6px 2px;
	}
	.near-list {
		display: flex;
		gap: 10px;
		overflow-x: auto;
		scrollbar-width: thin;
	}
	.near-item {
		display: flex;
		flex-direction: column;
		gap: 4px;
		width: 7rem;
		flex: none;
	}
	.near-thumb {
		position: relative;
		aspect-ratio: 1;
		overflow: hidden;
		border-radius: 4px;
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

	/* the resolve readout — outside the drawer's flow on purpose, and
	   deaf to the pointer except its × buttons */
	.resolve {
		position: fixed;
		right: clamp(19em, 24vw, 22em);
		bottom: 2em;
		width: min(26em, 40vw);
		max-height: 60vh;
		overflow-y: auto;
		background: var(--background-body);
		border: 1px solid color-mix(in srgb, hsl(265 55% 62%) 45%, transparent);
		border-radius: 6px;
		padding: 0.6em 0.7em;
		box-shadow: 0 8px 24px #0008;
		/* The ladder's menu level (`--z-menu`, `water.css`): a reveal is a
		   tooltip, and it must lose to the lightbox it points into. */
		z-index: var(--z-menu);
		pointer-events: none;
	}
	.resolve-head {
		display: flex;
		flex-direction: column;
		margin-bottom: 0.4em;
	}
	.resolve-head small,
	.resolve-foot {
		font-size: 0.72em;
		color: var(--text-muted);
	}
	.resolve-row {
		display: flex;
		align-items: baseline;
		gap: 0.5em;
		padding: 0.12em 0;
	}
	.resolve-row code {
		font-size: 0.75em;
		flex: 1;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.resolve-row code.rest {
		opacity: 0.6;
	}
	.resolve-row.dropped code {
		text-decoration: line-through;
		opacity: 0.5;
	}
	.rn {
		font-size: 0.72em;
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	.x {
		margin: 0;
		background: none;
		border: none;
		color: var(--text-muted);
		cursor: pointer;
		padding: 0 0.2em;
		pointer-events: auto;
	}
	.x:hover {
		color: var(--text-bright);
	}
	.resolve-foot {
		display: block;
		margin-top: 0.5em;
	}
</style>
