<script>
	/**
	 * The strips room — the view builder as a drawer of filter strips,
	 * felt against `corpus.js`, which is shaped off the actual
	 * system: kurji's record (`slepau/kurji/src/db/mod.rs`), lanli's
	 * group placards and told words, and dacru's ingest trees.
	 *
	 * The rules under test:
	 * - **Every strip is a lens before it's a filter.** Hovering paints
	 *   its dimension onto the grid; touching commits.
	 * - **The grid only holds what matches.** No ghost cells — the cost
	 *   of a move is the count in the header, and the DOM stays bounded
	 *   by a render limit no matter how big the corpus is.
	 * - **The lens is relative to what appears.** The date ramp spans
	 *   the *visible* items' oldest→newest, not the corpus.
	 * - **Pills never move, and nothing jumps the drawer.** The person
	 *   is tapping and sliding inside it: no strip may grow, shrink,
	 *   appear or reflow while they interact — counts change in place
	 *   (tabular-nums, fixed grid cells), every list that can grow has
	 *   a fixed height and scrolls inside itself, and the resolve list
	 *   is a popover *outside* the drawer's flow.
	 * - **Paths are output, never input.** A person with a thousand
	 *   folders can't pick one, and doesn't want to: they say
	 *   *finances/receipts* (a word a folder's placard carries, which
	 *   its contents inherit) or *camera* (a rule that fires on every
	 *   machine). The chip resolves to real places, and hover shows
	 *   exactly which — with an × to drop one.
	 * - **A dashed pill is a promise the wire can't keep yet.** The
	 *   corpus knows `code`, `archive`, `text` and the four rule labels;
	 *   `Filter::Kind` has five buckets and `/vocabulary` never files a
	 *   rule label — `pass.rs::render_labels` builds `DB::labels` from
	 *   judgments and tolds alone, so `rebuild_index` never files
	 *   `label/download`. Where the data is richer than the API, the pill
	 *   says so instead of pretending.
	 * - **A place is a layout, not a membership hack.** `Tree` renders
	 *   the matches the way a mount would: a directory is a **bigger
	 *   cell with its own cells inside it**, sized by how much it
	 *   holds, and everything that isn't in one sits beside it as an
	 *   ordinary cell. The lens paints the little cells too, so a
	 *   folder shows its own spread as a texture.
	 * - **The tree starts below the ingest root.** Nobody thinks of
	 *   `/home/anna` or `/storage/emulated/0` as a folder — kurji knows
	 *   the root because dacru sent it (`POST /ingest/tree {host,
	 *   root}`), so the walk begins under it. A folder that holds
	 *   nothing and forks nowhere is a corridor, not a place, and is
	 *   skipped too.
	 * - **The tree merges addresses into one thing.** Three machines'
	 *   `Downloads` are one concept, so they render as one `Downloads/`
	 *   holding all of it. The device is a dimension, not a place.
	 * - **Narrowing never flattens.** Asking for a meaning filters the
	 *   cells; it does not throw the shape of the answer away. A view of
	 *   "my research" is still a tree of where the research lives.
	 * - **Every strip is scoped to every other one.** The counts *and*
	 *   the When histogram show what the rest of the question left
	 *   standing — pick a face and the years redraw under it, pick a
	 *   label and the faces do. Scoped *per dimension*, never "scoped to
	 *   no chips at all": one shared count map is the bug that left every
	 *   face frozen at its corpus number while a label was chosen. Only
	 *   the date axis stays put, because an axis that moved while you
	 *   dragged it would be unusable.
	 * - **A pill beside a chosen one shows what it would *add*, with a
	 *   `+`.** Same-type chips are "any of", so tapping one widens; a
	 *   bare number there would read as a narrowing and lie. A pill
	 *   worth nothing right now goes quiet but keeps its slot — one that
	 *   vanished would move its neighbours under a reaching finger.
	 * - **A view is a standing question.** Recency is relative ("last
	 *   30 days", rolling), never a frozen range — and the clock is
	 *   part of the question, because a download has no EXIF date and
	 *   half this corpus has no `taken` at all.
	 *
	 * And what this pass added, once the room had real vectors under it
	 * (`vectors.js`, MiniLM over the corpus's own vocabulary):
	 * - **Every filter is a score, not a yes/no.** lanli's signals come
	 *   with confidence already — a rule fired (certain), a person said
	 *   it (certain), a placard guessed it (0.6–0.93, decaying the
	 *   further up the tree it was inherited from). So the lens ramp
	 *   stops meaning only "how recent" and starts meaning **how strongly
	 *   this answers what you asked**: vivid is surely Mum, faint is
	 *   maybe-Mum.
	 * - **Never show the number.** 0.62 means one thing for a face and
	 *   another for a label, so one float across all of them lies. Three
	 *   detents named by outcome — **certain · likely · maybe** — and the
	 *   counts do the talking, in the same `+N` grammar the pills speak.
	 * - **Min of max.** Within a strip chips are *any of*, so take the
	 *   best; across strips it's *all of*, so take the worst. The weakest
	 *   link is honestly how sure the box is, and it stays explainable.
	 * - **Told beats guessed, always.** A name a person typed is 1.0 and
	 *   no detent can bury it. The slider only ever moves the machine's
	 *   guesses.
	 * - **Typing is a direction, not a chip.** A word rides live in the
	 *   input as a soft token; Enter crystallizes it into a solid pill
	 *   with its own detent. Several words are several tokens (min-of-max
	 *   again), never one phrase — so `mum` can be loosened without
	 *   retyping `family`.
	 * - **Sorting is a mode, never a side effect.** Relevance order and
	 *   the tree are the same real estate; re-sorting the grid every time
	 *   a chip lights would move everything under a finger. Strength
	 *   rides as tint until **Closest** is asked for.
	 * - **Colour by a fixed basis.** Ten anchors, clustered offline over
	 *   the whole corpus and frozen into `vecs.json`, each with a hue for
	 *   good. Not a projection of what's on screen — that would repaint
	 *   the same folder a different colour after the next ingest. Hue is
	 *   the dominant anchor, chroma is how dominant: a junk drawer comes
	 *   out grey, and grey is real information about a place.
	 * - **A strip folded is still a lens.** People and Places open as one
	 *   bar of slabs — the shape of what you're holding — because both
	 *   fall out of typing anyway. Hovering a slab paints exactly as its
	 *   pill would; tapping it commits and opens the strip.
	 */
	import Box from "./Box.svelte";
	import Bar from "./Bar.svelte";
	import {
		make_corpus,
		best_t,
		KINDS,
		KIND_HUE,
		KIND_SAT,
		KIND_GLYPH,
		facet_of,
		PERSON_HUE,
		CLOCKS,
		fmt_size,
		NOW,
		T0,
	} from "./corpus";
	import {
		make_vectors,
		ANCHORS,
		DIMS,
		anchor_of,
		term_vec,
		resolve as resolve_term,
	} from "./vectors";

	const D = 864e5;
	const MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split(" ");
	const BUCKETS = 48; // bars in the When histogram

	// The three kinds the wire can't ask for: `Filter::Kind` has five
	// buckets and these collapse into `other` (`kurji/src/db/view.rs`).
	const KIND_GAP = new Set(KINDS.filter((k) => facet_of(k) === "other" && k !== "other"));
	const SHELF_WHY = {
		keep: "worth keeping",
		tuck: "out of the way",
		system: "the machine's own",
	};

	let n = 8000;
	$: corpus = make_corpus(n);
	$: items = corpus.items;
	$: places = corpus.places;
	// One map for both `it.place` (the folder) and `it.group` (lanli's
	// group, which a dropped record has even when it has no folder).
	$: by_path = new Map(places.map((p) => [p.path, p]));
	// Where each machine's ingest began. Everything at or above one of
	// these is plumbing, not a place a person would name.
	$: above_root = (() => {
		const s = new Set();
		for (const m of corpus.machines)
			for (const r of m.roots) {
				const full = `hosts/${m.host}/${r.replace(/^\//, "")}`;
				let p = full;
				while (p.includes("/")) {
					s.add(p);
					p = p.slice(0, p.lastIndexOf("/"));
				}
				s.add(p);
			}
		return s;
	})();
	// The vocabulary door's answer (`GET /lanli/vocabulary`), split the
	// way it arrives: {filter: {type, value}, count}.
	$: vocab = corpus.vocab;
	$: faces = vocab.person;
	// A folder's placard word, aggregated across machines: one concept,
	// several addresses. Events and people ride in `meanings` too, so
	// take only what a *folder* said.
	$: meanings = corpus.meanings.filter((g) => g.kind === "label");
	$: rules = corpus.rule_labels;
	$: shelves = corpus.shelves;

	// ── the filter (the commits) ─────────────────────────────────────
	const blank = {
		clock: "taken",
		// A relative window is the honest default for "recently": days
		// back from now, re-evaluated forever. `null` = no window.
		days: null,
		// An absolute range, held in real time rather than as a fraction
		// of the axis — the axis moves with the rest of the question, and
		// a selection that slid when it did would be a lie.
		from: null,
		to: null,
		// Every strip reads the same way: nothing chosen means everything,
		// and choosing narrows. Kind and shelf used to start lit and go
		// dark when touched — the same gesture doing the opposite thing
		// two strips apart, which reads as a bug however it's explained.
		kinds: {},
		// Every word, keyed the way the vocabulary door names it:
		// "label:finances/receipts", "person:Anna", "event:Christmas 2019".
		chips: {},
		shelves: {},
		places_out: {},
		// The words typed and kept. Each is its own condition with its own
		// detent — `family mum` is two directions, not one phrase, so one
		// can be loosened without retyping the other.
		terms: [],
		// How sure the box has to be, per chip: certain | likely | maybe.
		// Absent means `likely`, which is the gate the real index uses.
		floors: {},
		// Recency, or how strongly a thing answers the question. A mode,
		// never a side effect of tapping something.
		order: "recent",
		q: "",
	};
	let f = { ...blank };

	// The vectors are bound to this corpus (document frequencies are
	// counted over it); the anchors inside them are not — they were
	// clustered once, offline, and frozen with their hues.
	$: V = make_vectors(items);

	$: clock = CLOCKS.find((c) => c.key === f.clock) ?? CLOCKS[0];
	$: clock_t = clock.get;

	$: kinds_in = KINDS.filter((k) => f.kinds[k]);
	$: shelves_in = Object.keys(f.shelves).filter((s) => f.shelves[s]);
	$: lo_t = f.days != null ? NOW - f.days * D : f.from;
	$: hi_t = f.days != null ? NOW : f.to;
	$: dated = f.days != null || (f.from != null && f.to != null);

	$: chips_in = Object.keys(f.chips)
		.filter((k) => f.chips[k])
		.map((k) => ({ type: k.slice(0, k.indexOf(":")), value: k.slice(k.indexOf(":") + 1) }));
	// Same type is a choice (any of), different types are conditions
	// (all of) — the faceted feel, and what `any_of`/`all_of` do.
	$: chip_types = [...new Set(chips_in.map((c) => c.type))];

	// ── how sure the box is ──────────────────────────────────────────
	// Never a float on screen. 0.62 means one thing for a face and
	// another for a placard's guess, so a single number across all of
	// them would lie; three detents named by outcome, and the counts do
	// the talking.
	const DETENTS = ["certain", "likely", "maybe"];
	const DET_WHY = {
		certain: "a rule fired, or somebody said so",
		likely: "the box is fairly sure",
		maybe: "everything it wondered about",
	};
	// A placard's word is a weaker claim the further up the tree it was
	// inherited from — `finances/receipts` on the folder itself is not
	// the same statement as the same word three folders above you.
	const UP_DECAY = 0.85;
	// 0.6 is the real gate (`LABEL_CONFIDENCE`,
	// `slepau/lanli/src/judge.rs`), so `likely` is
	// exactly what the index will show you and the other two detents are
	// the room either side of it.
	const CHIP_FLOOR = { certain: 0.8, likely: 0.6, maybe: 0.01 };
	// Measured over this corpus rather than guessed: a typed word's
	// cosines sit at p50 ≈ 0.02 with a knee near 0.7 — a tight core and a
	// wide halo. `certain` is that core, plus every literal hit.
	const Q_FLOOR = { certain: 0.7, likely: 0.4, maybe: 0.22 };
	const floor_of = (key) => f.floors[key] || "likely";

	// What a word is worth *on this thing*. A rule fired or a person
	// typed it: certain, and no detent can bury it. A placard guessed
	// it: the placard's own confidence, decayed by the climb.
	$: conf_of = (it, type, value) => {
		for (const m of it.own) if (m.kind === type && m.word === value) return 1;
		let best = 0;
		for (const m of it.inherited) {
			if (m.kind !== type || m.word !== value) continue;
			if (m.source === "told") return 1;
			const c =
				(by_path.get(m.from)?.placard?.confidence ?? 0.6) * UP_DECAY ** (m.up || 0);
			if (c > best) best = c;
		}
		return best;
	};

	// ── the typed direction ──────────────────────────────────────────
	// The tail being typed is a live token, so the grid answers as you
	// type; Enter only makes it durable enough to carry its own detent.
	// A token that lands on no word the box knows has no direction at
	// all — it says so rather than inventing one.
	$: live_word = f.q.trim().toLowerCase();
	$: q = live_word;
	$: tokens = [
		...f.terms,
		...(live_word && !f.terms.some((t) => t.word === live_word)
			? [{ word: live_word, live: true }]
			: []),
	].map((t) => ({
		...t,
		key: `q:${t.word}`,
		term: resolve_term(t.word),
		vec: V.query(t.word),
	}));
	// Literal beats near: a thing whose name carries the word is not a
	// guess about that word, it is that word.
	$: tok_score = (it, tk) =>
		it.hay.includes(tk.word)
			? 1
			: tk.vec
				? Math.max(0, V.cosine(V.vec_of(it), tk.vec))
				: 0;

	// Each dimension answers alone, so facet counts can ask
	// "everything but me" — the standard faceted-search feel.
	const p_date = (it) => {
		if (!dated) return true;
		const t = clock_t(it);
		return t != null && t >= lo_t && t <= hi_t;
	};
	const p_out = (it) => !(it.place != null && f.places_out[it.place]);

	let shelf_of = () => "keep";
	$: shelf_of = (it) => by_path.get(it.group)?.shelf ?? "keep";
	$: p_kind = (it) => !kinds_in.length || !!f.kinds[it.kind];
	$: p_shelf = (it) => !shelves_in.length || !!f.shelves[shelf_of(it)];
	// Chips of one type are a choice (any of); different types are
	// conditions (all of). This answers *one* type alone, so every strip
	// can be counted against all the types but its own — a label narrows
	// the faces, a face narrows the labels, and only the strip you're
	// reading is left out of its own numbers.
	$: p_type = (it, t) =>
		chips_in.some(
			(c) =>
				c.type === t && conf_of(it, t, c.value) >= CHIP_FLOOR[floor_of(`${t}:${c.value}`)]
		);
	// The best any chip of one type can say about a thing — same type is
	// "any of", so the strongest wins.
	$: best_of = (it, t) =>
		chips_in.reduce((m, c) => (c.type === t ? Math.max(m, conf_of(it, t, c.value)) : m), 0);
	$: chip_on = {
		label: chip_types.includes("label"),
		person: chip_types.includes("person"),
		event: chip_types.includes("event"),
	};

	// One reactive sweep: matches, facet counts, and the honest
	// leftovers (how many the clock can't place at all).
	let limit = 400;
	let matched = [];
	let shown = [];
	let kind_n = {};
	// One map per chip type, because each is scoped differently: the
	// label counts hold the faces and events fixed, the face counts hold
	// the labels fixed. One shared map — what this was — could only be
	// scoped to "no chips at all", which is why picking a label used to
	// leave every face frozen at its corpus number.
	let word_n = { label: {}, person: {}, event: {} };
	// And what tapping one *would add*: same-type chips are "any of", so
	// a pill next to a chosen one widens the answer instead of narrowing
	// it. Counting the things it would bring in that aren't already here
	// is the number that actually moves with the rest of the question.
	let word_add = { label: {}, person: {}, event: {} };
	let shelf_n = {};
	// The times the *other* strips left standing, on this clock. The
	// When axis and its bars are both drawn off these, so asking for a
	// face narrows the years to that face's years.
	let when_ts = [];
	// What each clock would cost *here*: how many of the things the rest
	// of the question left standing that clock can't place at all. Scoped
	// like every other facet — a number off the whole corpus never moves,
	// and a number that never moves is furniture.
	let clock_gap = CLOCKS.map(() => 0);
	let undated = 0;
	// Under every chosen chip and every typed word: how many the box is
	// certain of, thinks likely, and merely wonders about. Cumulative
	// — the pill differences them so `likely` reads as what it *adds*.
	let detent_n = {};
	// How strongly each match answers the whole question. The tint reads
	// off this, and so does Closest.
	let strength = new Map();
	let vis_lo = T0;
	let vis_hi = NOW;
	$: {
		f; lo_t; hi_t; tokens; chips_in; chip_types; items; shelf_of; p_kind; p_shelf; p_type; conf_of; V;
		matched = [];
		kind_n = {};
		word_n = { label: {}, person: {}, event: {} };
		word_add = { label: {}, person: {}, event: {} };
		shelf_n = {};
		when_ts = [];
		clock_gap = CLOCKS.map(() => 0);
		undated = 0;
		detent_n = {};
		strength = new Map();
		for (const c of chips_in) detent_n[`${c.type}:${c.value}`] = [0, 0, 0];
		for (const tk of tokens) detent_n[tk.key] = [0, 0, 0];
		const { label: on_l, person: on_p, event: on_e } = chip_on;
		const nt = tokens.length;
		const sc = new Array(nt);
		const q_gate = tokens.map((tk) => Q_FLOOR[floor_of(tk.key)]);
		for (const it of items) {
			const d = p_date(it);
			const k = p_kind(it);
			const ok_l = !on_l || p_type(it, "label");
			const ok_p = !on_p || p_type(it, "person");
			const ok_e = !on_e || p_type(it, "event");
			const c = ok_l && ok_p && ok_e;
			const s = p_shelf(it);
			const o = p_out(it);
			// Every typed word is a condition of its own (all of), so the
			// weakest of them is what the question actually got.
			let w = true;
			let q_str = 1;
			for (let i = 0; i < nt; i++) {
				const v = tok_score(it, tokens[i]);
				sc[i] = v;
				if (v < q_str) q_str = v;
				if (v < q_gate[i]) w = false;
			}
			if (d && k && w && c && s && o) {
				matched.push(it);
				// Min of max: the best each strip can say about it, then the
				// weakest strip. The weakest link is honestly how sure the box
				// is, and it stays explainable — "it's here because it's
				// 0.4-sure Mum".
				let str = nt ? q_str : 1;
				if (on_l) str = Math.min(str, best_of(it, "label"));
				if (on_p) str = Math.min(str, best_of(it, "person"));
				if (on_e) str = Math.min(str, best_of(it, "event"));
				strength.set(it.id, str);
			}
			// A chip's own detents are scoped exactly like its count: every
			// dimension but the one it sits in.
			if (d && k && w && s && o)
				for (const c2 of chips_in) {
					const t = c2.type;
					if (!(t === "label" || ok_l) || !(t === "person" || ok_p) || !(t === "event" || ok_e))
						continue;
					const cf = conf_of(it, t, c2.value);
					const row = detent_n[`${t}:${c2.value}`];
					for (let i = 0; i < 3; i++) if (cf >= CHIP_FLOOR[DETENTS[i]]) row[i]++;
				}
			// A token's are scoped to the other tokens too, because words are
			// conditions of each other, not alternatives.
			if (d && k && c && s && o)
				for (let i = 0; i < nt; i++) {
					let others = true;
					for (let j = 0; j < nt; j++)
						if (j !== i && sc[j] < q_gate[j]) {
							others = false;
							break;
						}
					if (!others) continue;
					const row = detent_n[tokens[i].key];
					for (let x = 0; x < 3; x++) if (sc[i] >= Q_FLOOR[DETENTS[x]]) row[x]++;
				}
			if (dated && clock_t(it) == null && k && w && c && s && o) undated++;
			if (d && w && c && s && o) kind_n[it.kind] = (kind_n[it.kind] || 0) + 1;
			if (d && k && w && s && o) {
				// Labels and events both live in `words`; the two maps differ
				// only in what they hold still. A told name lives in `people`
				// and in `words` both — counting it out of each showed every
				// face at exactly twice its size, so people come from `people`.
				if (ok_p && ok_e)
					for (const word of it.words) {
						word_n.label[word] = (word_n.label[word] || 0) + 1;
						if (on_l && !ok_l) word_add.label[word] = (word_add.label[word] || 0) + 1;
					}
				if (ok_l && ok_p)
					for (const word of it.words) {
						word_n.event[word] = (word_n.event[word] || 0) + 1;
						if (on_e && !ok_e) word_add.event[word] = (word_add.event[word] || 0) + 1;
					}
				if (ok_l && ok_e)
					for (const p of it.people) {
						word_n.person[p] = (word_n.person[p] || 0) + 1;
						if (on_p && !ok_p) word_add.person[p] = (word_add.person[p] || 0) + 1;
					}
			}
			if (d && k && w && c && o) {
				const sh = shelf_of(it);
				shelf_n[sh] = (shelf_n[sh] || 0) + 1;
			}
			// When is a facet too — scoped to everything *but* the date,
			// because scoping it to itself would collapse the axis onto
			// the selection with no way back out.
			if (k && w && c && s && o) {
				const t = clock_t(it);
				if (t != null) when_ts.push(t);
				for (let i = 0; i < CLOCKS.length; i++)
					if (CLOCKS[i].get(it) == null) clock_gap[i]++;
			}
		}
		// With nothing chosen of a type, "what it would add" is just "what
		// it is" — one reference, no second pass paid for nothing.
		if (!on_l) word_add.label = word_n.label;
		if (!on_p) word_add.person = word_n.person;
		if (!on_e) word_add.event = word_n.event;
		// Relevance order and the tree are the same real estate, so nothing
		// re-sorts because a chip lit. Strength rides as tint until Closest
		// is asked for.
		const by_time = (a, b) => (clock_t(b) ?? best_t(b)) - (clock_t(a) ?? best_t(a));
		if (f.order === "close" && (nt || chips_in.length))
			matched.sort(
				(a, b) => (strength.get(b.id) ?? 0) - (strength.get(a.id) ?? 0) || by_time(a, b)
			);
		else matched.sort(by_time);
		shown = matched.slice(0, limit);
		vis_hi = shown.length ? (clock_t(shown[0]) ?? best_t(shown[0])) : NOW;
		vis_lo = shown.length
			? (clock_t(shown[shown.length - 1]) ?? best_t(shown[shown.length - 1]))
			: T0;
	}
	$: count = matched.length;
	// Only worth offering when there's something to be close *to*.
	$: rankable = tokens.length > 0 || chips_in.length > 0;
	// Cumulative counts differenced into what each detent *adds*, which
	// is the grammar the pills already speak.
	$: detents_of = (key) => {
		const r = detent_n[key] || [0, 0, 0];
		return [
			{ name: "certain", n: r[0], add: false },
			{ name: "likely", n: r[1] - r[0], add: true },
			{ name: "maybe", n: r[2] - r[1], add: true },
		];
	};

	// Where the matches live — the honesty line a standing question
	// owes: "in 12 places, 940 added by hand". The device is deliberately
	// not in it: the tree already merges the same folder across machines
	// into one box, and a person asking for their downloads means all of
	// them, so a machine count here is only noise.
	$: spread = (() => {
		const p = new Set();
		let loose = 0;
		for (const it of matched) {
			if (it.place == null) {
				loose++;
				continue;
			}
			p.add(it.place);
		}
		return { places: p.size, loose };
	})();

	function fmt_t(t) {
		if (t == null) return "no date";
		const d = new Date(t);
		return `${MONTHS[d.getUTCMonth()]} '${String(d.getUTCFullYear()).slice(2)}`;
	}
	$: sentence = (() => {
		const parts = [];
		if (q) parts.push(`“${q}”`);
		for (const t of chip_types)
			parts.push(
				chips_in
					.filter((c) => c.type === t)
					.map((c) => c.value)
					.join(" or ")
			);
		if (f.days != null) parts.push(`${clock.label.toLowerCase()} in the last ${f.days} days`);
		else if (dated) parts.push(`${clock.label.toLowerCase()} ${fmt_t(lo_t)} – ${fmt_t(hi_t)}`);
		if (kinds_in.length) parts.push(kinds_in.join(" or "));
		if (shelves_in.length) parts.push(shelves_in.join(" or "));
		return parts.length ? parts.join(" · ") : "everything";
	})();

	// ── the lens (hover paints, never filters) ───────────────────────
	let lens = null;
	const lens_on = (l) => () => (lens = l);
	const lens_off = () => (lens = null);

	const ramp = (t, vlo, vhi) => {
		const a = vhi > vlo ? (t - vlo) / (vhi - vlo) : 0.5;
		return `hsl(${220 - Math.min(1, Math.max(0, a)) * 195} 70% 55%)`;
	};
	const shelf_hue = (s) => (s === "keep" ? 150 : s === "tuck" ? 45 : 0);

	function cell_style(it, lens, vlo, vhi) {
		if (!lens) return "";
		if (lens.type === "date")
			return `--lens: ${ramp(clock_t(it) ?? best_t(it), vlo, vhi)}; --lens-a: var(--tint);`;
		if (lens.type === "kind")
			return `--lens: hsl(${KIND_HUE[it.kind]} ${KIND_SAT[it.kind]}% 55%); --lens-a: var(--tint);`;
		if (lens.type === "person") {
			if (!lens.name)
				return it.people.length
					? `--dot: hsl(${PERSON_HUE[it.people[0]] ?? 0} 60% 55%);`
					: "--dim: 0.5;";
			return it.people.includes(lens.name)
				? `--dot: hsl(${PERSON_HUE[lens.name] ?? 0} 60% 55%); --ring: hsl(${PERSON_HUE[lens.name] ?? 0} 75% 60%);`
				: "--dim: 1;";
		}
		// The whole point of having vectors: a word lens is a gradient, not
		// a yes/no. Vivid is surely this, faint is maybe-this.
		if (lens.type === "token") {
			const s = tok_score(it, lens.tk);
			return s >= 0.999
				? "--ring: hsl(50 90% 60%);"
				: `--lens: ${str_css(s)}; --lens-a: var(--tint);`;
		}
		if (lens.type === "strength")
			return `--lens: ${str_css(strength.get(it.id) ?? 0)}; --lens-a: var(--tint);`;
		if (lens.type === "meaning")
			return `--lens: ${anchor_css(anchor_it(it))}; --lens-a: var(--tint);`;
		if (lens.type === "words" && q)
			return it.hay.includes(q) ? "--ring: hsl(50 90% 60%);" : "--dim: 1;";
		if (lens.type === "shelf") {
			const s = shelf_of(it);
			if (lens.name) return s === lens.name ? `--ring: hsl(${shelf_hue(s)} 60% 55%);` : "--dim: 1;";
			return `--lens: hsl(${shelf_hue(s)} 50% 50%); --lens-a: var(--tint);`;
		}
		// A word lens says whether the thing said it, or a folder above
		// it did — the difference between a told and an inheritance.
		if (lens.type === "word") {
			if (lens.path) return it.place === lens.path ? "--ring: hsl(265 70% 62%);" : "--dim: 1;";
			if (lens.word) {
				const c = word_conf(it, lens);
				if (!c) return "--dim: 1;";
				// A rule fired or a person said it: certain, and it gets the
				// ring. Anything else is the box's guess, drawn at the strength
				// of the guess.
				return c >= 0.999
					? "--ring: hsl(265 70% 62%);"
					: `--lens: hsl(265 ${Math.round(18 + 44 * c)}% ${Math.round(30 + 26 * c)}%); --lens-a: var(--tint);`;
			}
			return "";
		}
		return "";
	}

	// A directory's own lens paint. A word lens rings the dirs that
	// actually carry it — a merged dir counts if any address matches.
	function tile_style(dirs, lens) {
		if (!lens) return "";
		if (lens.type === "word") {
			if (lens.path)
				return dirs.some((p) => p && p.path === lens.path)
					? "--ring: hsl(265 70% 62%);"
					: "--dim: 0.6;";
			if (lens.word)
				return dirs.some((p) => p && (p.label === lens.word || p.event === lens.word))
					? "--ring: hsl(265 70% 62%);"
					: "--dim: 0.6;";
			return "";
		}
		if (lens.type === "shelf" && lens.name)
			return dirs.some((p) => p && p.shelf === lens.name)
				? `--ring: hsl(${shelf_hue(lens.name)} 60% 55%);`
				: "--dim: 0.6;";
		return "";
	}

	// ── commits ──────────────────────────────────────────────────────
	const toggle_kind = (k) => (f = { ...f, kinds: { ...f.kinds, [k]: !f.kinds[k] } });
	const toggle_chip = (type, value) => {
		const k = `${type}:${value}`;
		f = { ...f, chips: { ...f.chips, [k]: !f.chips[k] } };
	};
	const toggle_shelf = (s) => (f = { ...f, shelves: { ...f.shelves, [s]: !f.shelves[s] } });
	const drop_place = (path) =>
		(f = { ...f, places_out: { ...f.places_out, [path]: !f.places_out[path] } });
	const set_clock = (c) => (f = { ...f, clock: c });
	const set_days = (days) =>
		(f = { ...f, days: f.days === days ? null : days, from: null, to: null });
	// A typed word becomes durable on Enter. It filtered already — the
	// only thing a pill adds is a slot of its own to carry a detent, and
	// room for a second word beside it.
	const keep_term = () => {
		const w = live_word;
		if (!w || f.terms.some((t) => t.word === w)) return;
		f = { ...f, terms: [...f.terms, { word: w }], q: "" };
	};
	const drop_term = (word) => (f = { ...f, terms: f.terms.filter((t) => t.word !== word) });
	const set_floor = (key, name) => (f = { ...f, floors: { ...f.floors, [key]: name } });
	const set_order = (o) => (f = { ...f, order: o });
	const reset = () =>
		(f = {
			...blank,
			chips: {},
			kinds: {},
			shelves: {},
			places_out: {},
			terms: [],
			floors: {},
		});

	// ── the fixed basis ─────────────────────────────────────────────
	// Ten anchors, clustered offline over the whole corpus and frozen
	// with their hues. Memoised per corpus — ten dot products over 64
	// dims is cheap, but not 8,000 of them a keystroke.
	let anc = new Map();
	$: {
		V;
		anc = new Map();
	}
	const anchor_it = (it) => {
		let a = anc.get(it.id);
		if (a === undefined) anc.set(it.id, (a = V.anchor_of(V.vec_of(it))));
		return a;
	};
	// Hue is the dominant anchor, chroma is how dominant. Blending two
	// anchor hues would land on a third anchor's: blue paperwork plus
	// yellow code reads as green, which is the music folder. A mixed
	// thing goes grey instead, and grey is real information.
	const anchor_css = (a, l = 55) =>
		a ? `hsl(${a.hue} ${Math.round(6 + a.purity * 64)}% ${l}%)` : `hsl(0 0% ${l}%)`;
	// One hue rising out of the grid's own background, so faint reads as
	// "barely" rather than as another category. Never red→green.
	const str_css = (s) =>
		`hsl(${Math.round(168 - 26 * s)} ${Math.round(10 + 62 * s)}% ${Math.round(26 + 32 * s)}%)`;
	$: word_conf = (it, l) => conf_of(it, l.kind === "rule" ? "label" : l.kind || "label", l.word);

	// ── Words: the vocabulary door, offered as you type ──────────────
	// `/vocabulary` never invents a word — it answers with what the box
	// already holds, and a count. Chosen chips sort first so the slot
	// never reshuffles under a finger. Idle, it offers what no other
	// strip does (events); typing searches the whole vocabulary.
	const VOCAB_SLOTS = 6;
	const chip_key = (r) => `${r.type}:${r.value}`;
	$: suggestions = (() => {
		const rows = vocab.rows.map((r) => ({ ...r.filter, count: r.count }));
		// Ordered by the door's own count and nothing live — a chosen word
		// keeps the slot it was tapped in, so the six hold still while a
		// finger is in them. Only typing reorders, and then you're looking.
		const shown = rows
			.filter((r) => (q ? r.value.toLowerCase().includes(q) : r.type === "event"))
			.sort((a, b) => b.count - a.count);
		// A chosen word has to stay tappable somewhere. An event lives here
		// or nowhere, so one that fell out of view gets pinned back in; a
		// label or a face is already lit in its own strip, and pinning
		// those here too is what shuffled this slot every time another
		// strip was touched.
		const seen = new Set(shown.slice(0, VOCAB_SLOTS).map(chip_key));
		const pin = rows.filter(
			(r) => r.type === "event" && f.chips[chip_key(r)] && !seen.has(chip_key(r))
		);
		const pinned = new Set(pin.map(chip_key));
		return [...pin, ...shown.filter((r) => !pinned.has(chip_key(r)))].slice(0, VOCAB_SLOTS);
	})();
	// What a pill is worth right now, given everything else being asked.
	// One already chosen shows its own share of the answer; the rest of
	// its strip shows what tapping it would *add* — same-type chips are
	// "any of", so the honest number widens, and `adds` puts a `+` on it
	// so nobody reads a widening as a narrowing.
	// Zero doesn't hide a pill — one that vanished would move its
	// neighbours under a finger — it goes quiet (`none`) and stays put.
	$: live = (type, value) =>
		(f.chips[`${type}:${value}`] ? word_n[type][value] : word_add[type][value]) ?? 0;
	$: adds = (type, value) => chip_on[type] && !f.chips[`${type}:${value}`];
	const TYPE_HUE = { label: 265, person: 330, event: 190 };
	// lanli's labels are namespaced (`finances/receipts`). The tail is
	// the word; the shelf it hangs on rides in front of it, quieter, so
	// a pill eight characters wide still says the useful half.
	// The slash rides on the tail, which never truncates — so a squeezed
	// pill reads `finan…/receipts`, not `finan…receipts`.
	const ns_of = (w) => (w.includes("/") ? w.slice(0, w.lastIndexOf("/")) : "");
	const tail_of = (w) => (w.includes("/") ? w.slice(w.lastIndexOf("/")) : w);

	// ── the folded strips ────────────────────────────────────────────
	// People and Places both fall out of typing, so neither earns a grid
	// of pills at rest. Folded, a strip is the *shape* of what you're
	// holding — slabs sized by share of the mentions this question left
	// standing, coloured by the fixed basis. Widths move with the
	// question; hues never do, so a slab is the same colour in every
	// view and the legend printed once stays true. Same object either
	// way: expanding just explodes the bar into the pills.
	const SLABS = 8;
	const tone_cache = new Map();
	const word_tone = (w) => {
		let t = tone_cache.get(w);
		if (t === undefined) tone_cache.set(w, (t = anchor_css(anchor_of(term_vec(w)), 58)));
		return t;
	};
	const slab_bar = (rows, count_of, css_of) => {
		const all = rows
			.map((r) => ({
				word: r.word,
				// The pills keep the slash on the tail so a squeezed one reads
				// `finan…/receipts`; a slab has no namespace beside it, so a
				// leading slash there is just a smudge.
				label: tail_of(r.word).replace(/^\//, ""),
				n: count_of(r.word) || 0,
				css: css_of(r),
			}))
			.filter((r) => r.n > 0)
			.sort((a, b) => b.n - a.n);
		// Summed as it stands, never `|| 1`: an empty bar is an empty slot,
		// not a bar with a one-wide tail (`rest: 0`), and the shared drawing's
		// `fits` guards the divide by nothing itself.
		const total = all.reduce((s, r) => s + r.n, 0);
		const slabs = all.slice(0, SLABS);
		return {
			slabs,
			rest: total - slabs.reduce((s, r) => s + r.n, 0),
			total,
			words: all.length,
		};
	};
	$: people_bar = slab_bar(
		faces,
		(w) => word_n.person[w],
		(r) => `hsl(${PERSON_HUE[r.word] ?? 0} 58% 56%)`
	);
	$: places_bar = slab_bar(
		[...meanings, ...rules],
		(w) => word_n.label[w],
		(r) => word_tone(r.word)
	);
	let open = { people: false, places: false };
	const flip = (k) => (open = { ...open, [k]: !open[k] });
	// At a drawer's width a slab is ~35px, so most names don't fit — and
	// a clipped name is litter. The strip's own detent row doubles as
	// the readout instead: it's already there, already a fixed height,
	// and it's where your eye is anyway.
	let hov = { people: null, places: null };
	const slab_in = (k, type) => (w) => {
		hov = { ...hov, [k]: w };
		lens = type === "person" ? { type: "person", name: w } : { type: "word", word: w, kind: "label" };
	};
	const slab_out = (k, back) => () => {
		hov = { ...hov, [k]: null };
		lens = back;
	};

	// Which chip each strip's detent row is driving. One row per strip,
	// always rendered at a fixed height — a control that appeared when
	// you chose something would shove every strip under it down the
	// drawer, which is the one thing this room may not do.
	let sel = { label: null, person: null, event: null, q: null };
	$: sel_key = {
		label: f.chips[`label:${sel.label}`] ? `label:${sel.label}` : chosen_of("label"),
		person: f.chips[`person:${sel.person}`] ? `person:${sel.person}` : chosen_of("person"),
		event: f.chips[`event:${sel.event}`] ? `event:${sel.event}` : chosen_of("event"),
		q: tokens.some((t) => t.key === sel.q) ? sel.q : (tokens[tokens.length - 1]?.key ?? null),
	};
	$: chosen_of = (t) => {
		const c = chips_in.find((x) => x.type === t);
		return c ? `${c.type}:${c.value}` : null;
	};
	const pick_chip = (type, value) => {
		sel = { ...sel, [type]: value };
		toggle_chip(type, value);
	};
	// A slab commits and opens the strip — you should see what you just
	// did land in the pills it came from.
	const take_slab = (k, type, word) => {
		pick_chip(type, word);
		open = { ...open, [k]: true };
	};
	const key_word = (key) => (key ? key.slice(key.indexOf(":") + 1) : "");
	$: sel_tok = tokens.find((t) => t.key === sel_key.q) ?? null;

	// ── When: what the other strips left standing, on this clock ─────
	// The axis is the narrowed set's own span, not the corpus's: ask for
	// Anna and the years become Anna's years. It doesn't need freezing
	// while you drag, because dragging only moves the date — and the
	// date is the one thing this set is *not* scoped by.
	$: axis = (() => {
		let lo = Infinity;
		let hi = -Infinity;
		for (const t of when_ts) {
			if (t < lo) lo = t;
			if (t > hi) hi = t;
		}
		return lo < hi ? { lo, hi } : { lo: T0, hi: NOW };
	})();
	$: axis_span = axis.hi - axis.lo;
	$: hist = (() => {
		const h = Array.from({ length: BUCKETS }, () => 0);
		if (!axis_span) return h;
		for (const t of when_ts)
			h[Math.min(BUCKETS - 1, Math.floor(((t - axis.lo) / axis_span) * BUCKETS))]++;
		return h;
	})();
	$: hist_max = Math.max(...hist, 1);
	// Year marks under the bars, so a span of decades reads at a glance
	// instead of being a smear. They follow the axis, so they're the
	// years of whatever is being asked about.
	$: ticks = Array.from({ length: 4 }, (_, i) => {
		const at = (i + 0.5) / 4;
		return { at, year: new Date(axis.lo + at * axis_span).getUTCFullYear() };
	});
	const clamp01 = (x) => Math.min(1, Math.max(0, x));
	$: sel_lo = dated && axis_span ? clamp01((lo_t - axis.lo) / axis_span) : 0;
	$: sel_hi = dated && axis_span ? clamp01((hi_t - axis.lo) / axis_span) : 1;


	const WINDOWS = [
		["7 days", 7],
		["30 days", 30],
		["3 months", 91],
		["a year", 365],
	];

	let hist_el;
	let dragging = null;
	function t_of(e) {
		const r = hist_el.getBoundingClientRect();
		return axis.lo + clamp01((e.clientX - r.left) / r.width) * axis_span;
	}
	function hist_down(e) {
		const t = t_of(e);
		// Dragging always means an absolute range — it leaves the rolling
		// window behind, and the sentence says so.
		let from = f.from;
		let to = f.to;
		if (f.days != null) {
			from = NOW - f.days * D;
			to = NOW;
		} else if (from == null || to == null) {
			from = axis.lo;
			to = axis.hi;
		}
		dragging = Math.abs(t - from) < Math.abs(t - to) ? "lo" : "hi";
		f = { ...f, days: null, from, to };
		hist_el.setPointerCapture(e.pointerId);
		hist_move(e);
	}
	function hist_move(e) {
		if (!dragging) return;
		const t = t_of(e);
		const gap = axis_span * 0.02;
		if (dragging === "lo") f = { ...f, from: Math.min(t, f.to - gap) };
		else f = { ...f, to: Math.max(t, f.from + gap) };
	}
	const hist_up = () => (dragging = null);

	// ── layout: flat, or the tree ────────────────────────────────────
	let layout = "tree";
	const DIR_LIMIT = 12;
	const STRAY = 6; // fewer matches than this and it isn't worth a box
	const MAX_DEPTH = 3; // deeper than this and a box has nothing to show
	// A box wants `span * 3` cells across, so a little cell is the same
	// size in every box and the whole tree reads as one texture. This cap
	// breaks that for the biggest box on the widest screen — on purpose:
	// without it a 20-track box alone would be 3,600 cells. With it the
	// tree is ~4–5k nodes at 30,000 items at any width, built in one pass.
	const MAX_ACROSS = 12;
	const TAG_PX = 84; // narrower than this and a folder name is litter

	// The grid's column count is measured, not guessed — a box spans
	// whole tracks, so at a phone's width a five-track box would run off
	// the side. Everything below sizes itself against `cols`.
	let gw = 0;
	$: cell_px = gw < 480 ? 34 : gw < 900 ? 40 : 46;
	$: cols = Math.max(6, Math.floor((gw || 900) / (cell_px + 3)));
	// The row height is the column width, to the pixel — a grid that
	// lets rows size themselves puts a rectangle where a square was as
	// soon as a row holds only boxes.
	$: row_px = Math.max(16, ((gw || 900) - (cols - 1) * 3) / cols);

	// A place's identity in the tree: its own name, lowercased. Same
	// name, same box — which is how three machines' `Downloads` become
	// one. Meaning is the *filter's* job, never the tree's.
	const identity = (pl) => pl.name.toLowerCase();
	const dir_name = (id) => id.charAt(0).toUpperCase() + id.slice(1);

	// The tree is built off the *matches*, and it is a real tree: a box
	// per folder, boxes inside boxes for its subfolders, loose cells for
	// what lives in no folder at all. The walk starts below the ingest
	// root and skips corridors — folders that hold nothing and fork
	// nowhere. Asking for a meaning never flattens it: narrowing the
	// question is not the same as losing the shape of the answer.
	$: tree = (() => {
		if (layout !== "tree") return { dirs: [], strays: [], inside: "" };
		let root = { key: "", children: new Map(), own: [], places: new Set() };
		const strays = [];
		const corridor = (pl) => pl.count === 0 && pl.children.length <= 1;
		for (const it of matched) {
			// Dropped in by hand: no folder above it, so it *is* a stray.
			const pl = it.place == null ? null : by_path.get(it.place);
			if (!pl) {
				strays.push(it);
				continue;
			}
			let ids = [];
			for (const path of pl.chain) {
				const a = by_path.get(path);
				if (!a || above_root.has(a.path) || corridor(a)) continue;
				const id = identity(a);
				if (!ids.length || ids[ids.length - 1] !== id) ids.push(id);
			}
			if (!ids.length) {
				// It sits at the ingest root itself — a real thing that
				// belongs to no folder a person would name.
				strays.push(it);
				continue;
			}
			let node = root;
			for (const id of ids.slice(0, MAX_DEPTH)) {
				if (!node.children.has(id))
					node.children.set(id, {
						key: `${node.key}/${id}`,
						name: dir_name(id),
						children: new Map(),
						own: [],
						places: new Set(),
					});
				node = node.children.get(id);
				node.places.add(pl.path);
			}
			node.own.push(it);
		}

		// Totals bottom-up: a box's size is everything under it.
		const total_of = (nd) => {
			nd.kids = [...nd.children.values()];
			nd.total = nd.own.length + nd.kids.reduce((s, c) => s + total_of(c), 0);
			nd.kids.sort((a, b) => b.total - a.total);
			// A folder's colour is the mean of what it holds, read against the
			// fixed basis: its dominant meaning, at the chroma of how dominant
			// that is. A junk drawer comes out grey, which is the truth about
			// a junk drawer. Summed bottom-up, and pruning a small child into
			// its parent can't shift it — the parent's sum already held it.
			const v = new Float32Array(DIMS);
			for (const it of nd.own) {
				const iv = V.vec_of(it);
				for (let i = 0; i < DIMS; i++) v[i] += iv[i];
			}
			for (const c of nd.kids) for (let i = 0; i < DIMS; i++) v[i] += c.sum[i];
			nd.sum = v;
			nd.tone = anchor_css(V.anchor_of(v), 62);
			return nd.total;
		};
		total_of(root);

		// One box at the top says nothing — everything on screen is already
		// inside it, and its name is usually the very word that was asked
		// for. Lift it: its subfolders become the boxes, its own things
		// become loose cells beside them. Repeats, so a folder that holds
		// nothing but one folder opens all the way down to the first fork.
		const inside = [];
		while (root.kids.length === 1 && !root.own.length && !strays.length) {
			root = root.kids[0];
			inside.push(root.name);
		}

		// A folder too small to be worth a box gives its things back to
		// whoever holds it — no boxes of one.
		const prune = (nd) => {
			const keep = [];
			for (const c of nd.kids) {
				prune(c);
				if (c.total < STRAY) nd.own = nd.own.concat(c.own);
				else keep.push(c);
			}
			nd.kids = keep;
		};
		prune(root);

		// Everything under a box, for when it turns out not to fit.
		const gather = (nd) => nd.own.concat(...nd.kids.map(gather));

		// Lay it out: a box's side is its share of the whole, in real grid
		// tracks, so it can never be wider than the grid is; and its
		// children have to *fit* — a box that can't hold a subfolder takes
		// its things instead, because a clipped box is a lie about size.
		const layout_of = (nd, span, px, depth) => {
			nd.span = span;
			nd.across = Math.max(3, Math.min(MAX_ACROSS, Math.round(span * 3)));
			// A name is shown whole or not at all, measured in real pixels
			// — `L 356` is not a folder name. The count goes first when the
			// two compete, and past the second level a box is only texture.
			nd.tag = depth <= 2 && px >= TAG_PX;
			nd.counted = px >= TAG_PX * 2;
			nd.places = [...nd.places];
			const area = nd.across * nd.across;
			let used = 0;
			let own = nd.own;
			const keep = [];
			for (const c of nd.kids) {
				// A folder that *is* almost all of its parent gets to look
				// like it — holding a child to 62% left `Dcim/` a ring of
				// empty slots around a `Camera/` that was 96% of it.
				const side = Math.max(
					2,
					Math.min(
						Math.round(nd.across * 0.8),
						Math.round(nd.across * Math.sqrt(c.total / nd.total))
					)
				);
				if (used + side * side > area - 2) {
					own = own.concat(gather(c));
					continue;
				}
				layout_of(c, side, (px * side) / nd.across, depth + 1);
				used += side * side;
				keep.push(c);
			}
			nd.kids = keep;
			nd.minis = sample(own, Math.max(0, area - used));
		};

		const dirs = root.kids.slice(0, DIR_LIMIT);
		const whole = Math.max(1, dirs.reduce((s, d) => s + d.total, 0) + root.own.length);
		const cap = Math.max(2, Math.floor(cols / 2));
		for (const d of dirs) {
			const span = Math.max(2, Math.min(cap, Math.round(cols * 0.9 * Math.sqrt(d.total / whole))));
			layout_of(d, span, span * row_px + (span - 1) * 3, 1);
		}
		const loose = root.own.concat(strays);
		loose.sort((a, b) => (clock_t(b) ?? best_t(b)) - (clock_t(a) ?? best_t(a)));
		const merged = (nd) => nd.places.length > 1 || nd.kids.some(merged);
		return {
			dirs,
			strays: loose.slice(0, limit),
			merged: dirs.some(merged),
			inside: inside.join("/"),
		};
	})();

	// Evenly spaced samples, so a box's texture shows the whole folder
	// rather than its newest corner.
	function sample(kids, k) {
		if (kids.length <= k) return kids;
		const out = [];
		for (let i = 0; i < k; i++) out.push(kids[Math.floor((i * kids.length) / k)]);
		return out;
	}

	// A little cell inside a box only ever carries lens paint — it's too
	// small for a glyph, so color is all it has to say anything with.
	// Curried for the recursive renderer, which knows nothing of lenses.
	$: paint = (it) => mini_bg(it, lens, vis_lo, vis_hi);
	$: mark = (nd) => tile_style(nd.places.map((p) => by_path.get(p)), lens);

	function mini_bg(it, lens, vlo, vhi) {
		if (!lens) return "";
		// Same mix the big cells use, so a box's texture and the loose
		// cells beside it read on one scale.
		const tinted = (c) => `background: color-mix(in srgb, ${c} calc(var(--tint) * 100%), #29403c)`;
		if (lens.type === "date") return tinted(ramp(clock_t(it) ?? best_t(it), vlo, vhi));
		if (lens.type === "kind") return tinted(`hsl(${KIND_HUE[it.kind]} ${KIND_SAT[it.kind]}% 55%)`);
		if (lens.type === "shelf") {
			const s = shelf_of(it);
			if (lens.name) return s === lens.name ? `background:hsl(${shelf_hue(s)} 60% 55%)` : "opacity:0.15";
			return tinted(`hsl(${shelf_hue(s)} 50% 50%)`);
		}
		if (lens.type === "person") {
			const who = lens.name ? (it.people.includes(lens.name) ? lens.name : null) : it.people[0];
			return who ? `background:hsl(${PERSON_HUE[who] ?? 0} 60% 55%)` : "opacity:0.15";
		}
		if (lens.type === "words")
			return q && it.hay.includes(q) ? "background:hsl(50 90% 60%)" : "opacity:0.15";
		if (lens.type === "token") return tinted(str_css(tok_score(it, lens.tk)));
		if (lens.type === "strength") return tinted(str_css(strength.get(it.id) ?? 0));
		if (lens.type === "meaning") return tinted(anchor_css(anchor_it(it)));
		if (lens.type === "word" && lens.word) {
			const c = word_conf(it, lens);
			if (!c) return "opacity:0.15";
			return c >= 0.999
				? "background:hsl(265 70% 62%)"
				: tinted(`hsl(265 ${Math.round(18 + 44 * c)}% ${Math.round(30 + 26 * c)}%)`);
		}
		return "";
	}

	// ── the knobs under tuning ───────────────────────────────────────
	let tint = 0.4;
	let speed = 200;
	let drawer = true;
	const SIZES = [1000, 8000, 30000];
	const LIMITS = [100, 400, 1000];

	// The resolve popover: which real places a chip found. It floats
	// outside the drawer's flow, so nothing in the rail moves.
	let resolve_for = null;
	const word_lens = (g, why) => () => {
		lens = { type: "word", word: g.word };
		resolve_for = { ...g, why };
	};
	const word_out = () => {
		lens = { type: "word" };
		resolve_for = null;
	};
	const place_of = (p) => (typeof p === "string" ? by_path.get(p) : p);
</script>

<div class="room" style="--tint:{tint}; --speed:{speed}ms">
	<nav class="tabs">
		<!-- the room has the screen to itself (`Index.svelte`'s `WHOLE`), so
		     the way back is its own, and quiet: one link, left of the views,
		     never competing with them -->
		<a class="back" href="/play" title="back to the playground">← Play</a>
		<span class="tab">Library</span>
		<span class="tab on"
			>Research
			<button class="edit" class:lit={drawer} on:click={() => (drawer = !drawer)} title="Edit this view"
				>✎</button
			>
		</span>
		<!-- No `+` beside the views: it was a "New view" that added
		     nothing (no handler, no view to add) — an inert glyph in a tab
		     row still reads as one control too many. The room's tabs are
		     the views it has. -->
	</nav>

	<header class="head">
		<span class="sentence">{sentence}</span>
		<!-- no device clause: which machine a thing came off is noise in a
		     view's own headline, and a person asking for their downloads
		     means all of them -->
		<span class="count">
			{count.toLocaleString()} of {items.length.toLocaleString()}<span class="where"
				>&nbsp;· {spread.places.toLocaleString()} place{spread.places === 1
					? ""
					: "s"}{#if spread.loose}&nbsp;·
					{spread.loose.toLocaleString()} added by hand{/if}{#if undated}&nbsp;·
					{undated.toLocaleString()} with no {clock.label.toLowerCase()} date{/if}</span
			>
		</span>
		<span class="grow" />
		<!-- order is a mode, never a side effect: nothing re-sorts because
		     a chip lit, because the grid is the same real estate the tree
		     is and everything would move under a finger -->
		<span class="seg tiny">
			<button class:on={f.order === "recent"} title="newest first" on:click={() => set_order("recent")}
				>Recent</button
			>
			<button
				class:on={f.order === "close" && rankable}
				disabled={!rankable}
				title={rankable ? "the strongest answers first" : "ask for something first"}
				on:click={() => set_order("close")}>Closest</button
			>
		</span>
		<span class="seg tiny">
			<button class:on={layout === "flat"} on:click={() => (layout = "flat")}>Flat</button>
			<button class:on={layout === "tree"} on:click={() => (layout = "tree")}>Tree</button>
		</span>
		<button class="quiet" on:click={reset}>clear</button>
	</header>

	<div class="split" class:closed={!drawer}>
		<div class="gridwrap" bind:clientWidth={gw}>
			{#if layout === "flat"}
				<div class="grid" style="--cols:{cols}; --row:{row_px}px">
					{#each shown as it (it.id)}
						<div
							class="cell"
							style={cell_style(it, lens, vis_lo, vis_hi)}
							title={`${it.path ?? it.name}\n${fmt_size(it.size)}`}
						>
							<span class="glyph">{KIND_GLYPH[it.kind]}</span>
							{#if lens?.type === "person" && it.people.length}<span class="dot" />{/if}
							{#if lens?.type === "date"}<span class="when">{fmt_t(clock_t(it) ?? best_t(it))}</span>{/if}
						</div>
					{/each}
				</div>
				{#if count > shown.length}
					<div class="more">
						{(count - shown.length).toLocaleString()} more match — narrow it down, or
						<button class="quiet" on:click={() => (limit = Math.min(count, limit * 2))}>show more</button>
					</div>
				{:else if !count}
					<div class="more">
						Nothing matches — loosen a strip, or <button class="quiet" on:click={reset}>clear</button>
					</div>
				{/if}
			{:else}
				<!-- the tree: one grid. A directory is a bigger cell holding
				     its own little cells — the lens paints those too, so a
				     folder reads as a texture, not a paragraph. Whatever
				     isn't in a folder sits beside them at full size. -->
				<div class="grid" style="--cols:{cols}; --row:{row_px}px">
					{#each tree.dirs as d (d.key)}
						<Box node={d} {paint} {mark} />
					{/each}
					{#each tree.strays as it (it.id)}
						<div
							class="cell"
							style={cell_style(it, lens, vis_lo, vis_hi)}
							title={`${it.path ?? it.name}\n${fmt_size(it.size)}`}
						>
							<span class="glyph">{KIND_GLYPH[it.kind]}</span>
							{#if lens?.type === "person" && it.people.length}<span class="dot" />{/if}
							{#if lens?.type === "date"}<span class="when">{fmt_t(clock_t(it) ?? best_t(it))}</span>{/if}
						</div>
					{/each}
				</div>
				{#if !tree.dirs.length && !tree.strays.length}
					<div class="more">
						Nothing matches — loosen a strip, or <button class="quiet" on:click={reset}>clear</button>
					</div>
				{:else if tree.dirs.length || tree.inside}
					<div class="more">
						{#if tree.inside}
							all of it inside <b class="path">{tree.inside}</b>
						{/if}
						{#if tree.dirs.length}
							{tree.inside ? "·" : ""}
							{tree.dirs.length} place{tree.dirs.length === 1 ? "" : "s"}
							{tree.merged ? "— the same folder on several devices is one box" : ""}
						{/if}
					</div>
				{/if}
			{/if}
		</div>

		{#if drawer}
			<aside class="drawer">
				<!-- words: the door to the whole thing. Type, and every other
				     strip becomes a readout of what you found. -->
				<section
					class="strip"
					role="group"
					style="--sc:hsl(50 70% 55%)"
					on:mouseenter={lens_on({ type: rankable ? "strength" : "meaning" })}
					on:mouseleave={lens_off}
				>
					<h3>
						<i class="sdot" />Words
						<small>{rankable ? "how close, not just whether" : "say it and the rest follows"}</small>
					</h3>
					<!-- a kept word is a solid pill; the tail being typed is the
					     soft one still in the field. Both already filter — Enter
					     only buys it a slot of its own and room for a second. -->
					<div class="ask" class:lit={tokens.length}>
						{#each f.terms as t (t.word)}
							<span
								class="tok"
								class:pick={sel_key.q === `q:${t.word}`}
								on:mouseenter={() =>
									(lens = { type: "token", tk: tokens.find((x) => x.word === t.word) })}
								on:mouseleave={lens_on({ type: "strength" })}
								role="group"
								><button class="tw" on:click={() => (sel = { ...sel, q: `q:${t.word}` })}
									>{t.word}</button
								><button class="tx" title="drop this word" on:click={() => drop_term(t.word)}
									>×</button
								></span
							>
						{/each}
						<input
							class="qin"
							placeholder={f.terms.length ? "and…" : "receipts, iceland, rosa…"}
							value={f.q}
							on:input={(e) => (f = { ...f, q: e.target.value })}
							on:keydown={(e) => e.key === "Enter" && keep_term()}
						/>
					</div>
					<div class="sure" class:idle={!sel_tok}>
						{#if sel_tok}
							<span
								class="sw"
								title={sel_tok.vec
									? `“${sel_tok.word}” landed on the word ${sel_tok.term}`
									: "the box doesn't know this word — matching the letters only"}
								>{#if sel_tok.term && sel_tok.term !== sel_tok.word}<i>≈</i
									>{tail_of(sel_tok.term)}{:else}{sel_tok.word}{/if}</span
							>
							{#each detents_of(sel_tok.key) as d}
								<button
									class="det"
									class:on={floor_of(sel_tok.key) === d.name}
									class:none={!d.n}
									title={DET_WHY[d.name]}
									on:click={() => set_floor(sel_tok.key, d.name)}
									>{d.name}<b>{d.add ? "+" : ""}{d.n.toLocaleString()}</b></button
								>
							{/each}
						{:else}
							<span class="sw">everything</span>
							<em>{items.length.toLocaleString()} things, {ANCHORS.length} kinds of meaning</em>
						{/if}
					</div>
					<!-- a fixed slot: the box's own vocabulary, never invented -->
					<div class="row vocab">
						{#each suggestions as s (s.type + s.value)}
							<button
								class="chip"
								class:on={f.chips[`${s.type}:${s.value}`]}
								class:none={!live(s.type, s.value) && !f.chips[`${s.type}:${s.value}`]}
								style="--c:hsl({TYPE_HUE[s.type]} 55% 60%)"
								title={`${s.type} · ${s.count.toLocaleString()} on the box`}
								on:mouseenter={() =>
									(lens =
										s.type === "person"
											? { type: "person", name: s.value }
											: { type: "word", word: s.value, kind: s.type })}
								on:mouseleave={lens_on({ type: rankable ? "strength" : "meaning" })}
								on:click={() => pick_chip(s.type, s.value)}
								><span class="lbl"
									><i class="ns">{ns_of(s.value)}</i><span class="tail">{tail_of(s.value)}</span></span
								>
								<b>{adds(s.type, s.value) ? "+" : ""}{live(s.type, s.value).toLocaleString()}</b></button
							>
						{/each}
					</div>
				</section>

				<!-- people: told names only — no model ever guesses a face.
				     Folded, because typing a name finds it anyway. -->
				<section
					class="strip"
					role="group"
					style="--sc:hsl(330 60% 60%)"
					on:mouseenter={lens_on({ type: "person" })}
					on:mouseleave={lens_off}
				>
					<h3>
						<i class="sdot" />People
						<small>{people_bar.words} named</small>
						<button class="fold" class:up={open.people} on:click={() => flip("people")}
							>{open.people ? "fold" : "open"}</button
						>
					</h3>
					{#if open.people}
						<div class="row people">
							{#each faces.slice(0, 6) as p (p.word)}
								<button
									class="chip"
									class:on={f.chips[`person:${p.word}`]}
									class:none={!live("person", p.word) && !f.chips[`person:${p.word}`]}
									style="--c:hsl({PERSON_HUE[p.word] ?? 0} 60% 55%)"
									on:mouseenter={lens_on({ type: "person", name: p.word })}
									on:mouseleave={lens_on({ type: "person" })}
									on:click={() => pick_chip("person", p.word)}
									><span class="lbl">{p.word}</span>
									<b>{adds("person", p.word) ? "+" : ""}{live("person", p.word).toLocaleString()}</b
									></button
								>
							{/each}
						</div>
					{:else}
						<Bar
							bar={people_bar}
							chosen={(w) => f.chips[`person:${w}`]}
							on_hover={slab_in("people", "person")}
							on_out={slab_out("people", { type: "person" })}
							on_take={(w) => take_slab("people", "person", w)}
						/>
					{/if}
					<div class="sure" class:idle={!sel_key.person && !hov.people}>
						{#if hov.people}
							<span class="sw">{hov.people}</span>
							<em>{(word_n.person[hov.people] ?? 0).toLocaleString()} of these are them</em>
						{:else if sel_key.person}
							<span class="sw">{key_word(sel_key.person)}</span>
							{#each detents_of(sel_key.person) as d}
								<button
									class="det"
									class:on={floor_of(sel_key.person) === d.name}
									class:none={!d.n}
									title={DET_WHY[d.name]}
									on:click={() => set_floor(sel_key.person, d.name)}
									>{d.name}<b>{d.add ? "+" : ""}{d.n.toLocaleString()}</b></button
								>
							{/each}
						{:else}
							<em
								>{people_bar.words
									? `${people_bar.total.toLocaleString()} faces someone put a name to`
									: "nobody's named yet — say who's in a photo"}</em
							>
						{/if}
					</div>
				</section>

				<!-- places: what a folder is, never which one -->
				<section
					class="strip"
					role="group"
					style="--sc:hsl(265 55% 62%)"
					on:mouseenter={lens_on({ type: "meaning" })}
					on:mouseleave={lens_off}
				>
					<h3>
						<i class="sdot" />Places
						<small>{places_bar.words} words</small>
						<button class="fold" class:up={open.places} on:click={() => flip("places")}
							>{open.places ? "fold" : "open"}</button
						>
					</h3>
					{#if !open.places}
						<Bar
							bar={places_bar}
							chosen={(w) => f.chips[`label:${w}`]}
							on_hover={slab_in("places", "label")}
							on_out={slab_out("places", { type: "meaning" })}
							on_take={(w) => take_slab("places", "label", w)}
						/>
					{/if}
					<div class="sure" class:idle={!sel_key.label && !hov.places}>
						{#if hov.places}
							<span class="sw">{hov.places}</span>
							<em>{(word_n.label[hov.places] ?? 0).toLocaleString()} carry it</em>
						{:else if sel_key.label}
							<span class="sw">{tail_of(key_word(sel_key.label))}</span>
							{#each detents_of(sel_key.label) as d}
								<button
									class="det"
									class:on={floor_of(sel_key.label) === d.name}
									class:none={!d.n}
									title={DET_WHY[d.name]}
									on:click={() => set_floor(sel_key.label, d.name)}
									>{d.name}<b>{d.add ? "+" : ""}{d.n.toLocaleString()}</b></button
								>
							{/each}
						{:else}
							<em>{places_bar.total.toLocaleString()} words on {spread.places} folders</em>
						{/if}
					</div>
					{#if !open.places}
						<!-- folded, the shelf stays: three pills, and no bar would
						     say it better than three pills -->
						<div class="row">
							{#each shelves as s (s.word)}
								<button
									class="chip"
									class:on={f.shelves[s.word]}
									class:none={!shelf_n[s.word] && !f.shelves[s.word]}
									style="--c:hsl({shelf_hue(s.word)} 55% 55%)"
									title={SHELF_WHY[s.word]}
									on:mouseenter={lens_on({ type: "shelf", name: s.word })}
									on:mouseleave={lens_on({ type: "meaning" })}
									on:click={() => toggle_shelf(s.word)}
									><span class="lbl">{s.word}</span>
									<b
										>{shelves_in.length && !f.shelves[s.word] ? "+" : ""}{(
											shelf_n[s.word] ?? 0
										).toLocaleString()}</b
									></button
								>
							{/each}
						</div>
					{/if}
					{#if open.places}
					<div class="row wide scroll">
						{#each meanings as g (g.word)}
							<button
								class="chip"
								class:on={f.chips[`label:${g.word}`]}
								class:none={!live("label", g.word) && !f.chips[`label:${g.word}`]}
								style="--c:hsl(265 55% 62%)"
								on:mouseenter={word_lens(g, "meaning")}
								on:mouseleave={word_out}
								title={g.word}
								on:click={() => pick_chip("label", g.word)}
								><span class="lbl"
									><i class="ns">{ns_of(g.word)}</i><span class="tail">{tail_of(g.word)}</span></span
								>
								<b>{adds("label", g.word) ? "+" : ""}{live("label", g.word).toLocaleString()}</b></button
							>
						{/each}
					</div>
					<h4>and what a name gives away</h4>
					<div class="row wide">
						{#each rules as g (g.word)}
							<button
								class="chip soon"
								class:on={f.chips[`label:${g.word}`]}
								class:none={!live("label", g.word) && !f.chips[`label:${g.word}`]}
								style="--c:hsl(240 45% 62%)"
								title="a rule fires on the name, on every machine — lanli doesn't offer these yet"
								on:mouseenter={word_lens(g, "rule")}
								on:mouseleave={word_out}
								on:click={() => pick_chip("label", g.word)}
								><span class="lbl">{g.word}</span>
								<b>{adds("label", g.word) ? "+" : ""}{live("label", g.word).toLocaleString()}</b></button
							>
						{/each}
					</div>
					<h4>and what the box made of them</h4>
					<div class="row">
						{#each shelves as s (s.word)}
							<button
								class="chip"
								class:on={f.shelves[s.word]}
								class:none={!shelf_n[s.word] && !f.shelves[s.word]}
								style="--c:hsl({shelf_hue(s.word)} 55% 55%)"
								title={SHELF_WHY[s.word]}
								on:mouseenter={lens_on({ type: "shelf", name: s.word })}
								on:mouseleave={lens_on({ type: "shelf" })}
								on:click={() => toggle_shelf(s.word)}
								><span class="lbl">{s.word}</span>
								<b>{shelves_in.length && !f.shelves[s.word] ? "+" : ""}{(
									shelf_n[s.word] ?? 0
								).toLocaleString()}</b></button
							>
						{/each}
					</div>
					{/if}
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
						<small
							>{f.days != null
								? `last ${f.days} days`
								: dated
									? `${fmt_t(lo_t)} – ${fmt_t(hi_t)}`
									: "any time"}</small
						>
					</h3>
					<!-- the clock, and what each one costs: a download has no
					     EXIF date, so `taken` simply can't place it -->
					<div class="seg">
						{#each CLOCKS as c, i (c.key)}
							<button class:on={f.clock === c.key} title={c.note} on:click={() => set_clock(c.key)}>
								{c.label}
								<b>{clock_gap[i].toLocaleString()} blank</b>
							</button>
						{/each}
					</div>
					<div
						class="hist"
						bind:this={hist_el}
						on:pointerdown={hist_down}
						on:pointermove={hist_move}
						on:pointerup={hist_up}
					>
						{#each hist as h, i}
							<div
								class="bar"
								class:live={!dated || (i / BUCKETS >= sel_lo && (i + 1) / BUCKETS <= sel_hi + 0.001)}
								style="height:{Math.max(6, (h / hist_max) * 100)}%"
							/>
						{/each}
						{#if dated}
							<div class="sel" style="left:{sel_lo * 100}%; width:{(sel_hi - sel_lo) * 100}%" />
							<div class="handle" style="left:{sel_lo * 100}%" />
							<div class="handle" style="left:{sel_hi * 100}%" />
						{/if}
					</div>
					<div class="ticks">
						{#each ticks as t}
							<span style="left:{t.at * 100}%">{t.year}</span>
						{/each}
					</div>
					<!-- relative, rolling — a view is a standing question -->
					<div class="row presets">
						{#each WINDOWS as [label, days]}
							<button
								class="chip"
								class:on={f.days === days}
								style="--c:hsl(35 80% 55%)"
								on:click={() => set_days(days)}>{label}</button
							>
						{/each}
					</div>
				</section>

				<!-- kind: eight here, five on the wire -->
				<section
					class="strip"
					role="group"
					style="--sc:hsl(205 60% 55%)"
					on:mouseenter={lens_on({ type: "kind" })}
					on:mouseleave={lens_off}
				>
					<h3><i class="sdot" />Kind <small>{kinds_in.length ? "any of" : "anything"}</small></h3>
					<div class="row">
						{#each KINDS as k (k)}
							<button
								class="chip"
								class:on={f.kinds[k]}
								class:none={!kind_n[k] && !f.kinds[k]}
								class:soon={KIND_GAP.has(k)}
								style="--c:hsl({KIND_HUE[k]} {KIND_SAT[k]}% 55%)"
								title={KIND_GAP.has(k) ? `${k} — the box knows it, a view can only say “other” today` : k}
								on:click={() => toggle_kind(k)}
								><span class="lbl">{KIND_GLYPH[k]} {k}</span>
								<b>{kinds_in.length && !f.kinds[k] ? "+" : ""}{(kind_n[k] ?? 0).toLocaleString()}</b
								></button
							>
						{/each}
					</div>
				</section>

				<section class="strip knobs" role="group" style="--sc:var(--text-muted, #888)">
					<h3><i class="sdot" />Knobs</h3>
					<label>tint <input type="range" min="0.1" max="1" step="0.05" bind:value={tint} /> {tint}</label>
					<label>speed <input type="range" min="0" max="800" step="20" bind:value={speed} /> {speed}ms</label>
					<div class="sizes">
						<small>corpus</small>
						{#each SIZES as s}
							<button class="chip" class:on={n === s} style="--c:hsl(0 0% 60%)" on:click={() => (n = s)}
								>{s.toLocaleString()}</button
							>
						{/each}
					</div>
					<div class="sizes">
						<small>limit</small>
						{#each LIMITS as l}
							<button class="chip" class:on={limit === l} style="--c:hsl(0 0% 60%)" on:click={() => (limit = l)}
								>{l.toLocaleString()}</button
							>
						{/each}
					</div>
				</section>
			</aside>
		{/if}
	</div>

	<!-- the resolve list: what a word chip actually found, and the ×
	     that drops one place. Floats outside the drawer's flow, so
	     nothing the person is pointing at moves. -->
	{#if resolve_for}
		<div class="resolve" role="tooltip">
			<div class="resolve-head">
				<b>{resolve_for.word}</b>
				<small
					>{resolve_for.places.length} place{resolve_for.places.length === 1 ? "" : "s"} ·
					{resolve_for.machines.join(", ")} · {resolve_for.n.toLocaleString()} things</small
				>
			</div>
			{#each resolve_for.places.slice(0, 14) as raw}
				{@const p = place_of(raw)}
				{#if p}
					<div class="resolve-row" class:dropped={f.places_out[p.path]}>
						<code>{p.from_line}</code>
						<span class="rn">{p.count.toLocaleString()}</span>
						<button class="x" title="not this one" on:click={() => drop_place(p.path)}
							>{f.places_out[p.path] ? "+" : "×"}</button
						>
					</div>
				{/if}
			{/each}
			{#if resolve_for.places.length > 14}
				<div class="resolve-row">
					<code class="rest">…and {resolve_for.places.length - 14} more</code>
				</div>
			{/if}
			<small class="resolve-foot">
				{resolve_for.why === "rule"
					? "a rule fires on the name — same folder, once per machine"
					: "every folder whose placard says this; their contents inherit it"}
			</small>
		</div>
	{/if}
</div>

<style>
	/* the builder is a grid with a rail beside it, and water.css caps
	   every page at 800px — which crushed the tree to eight tracks and
	   the folder names to one letter each. Step out of that cap without
	   a transform, so the drawer can still be `position: fixed` on a
	   phone. */
	/* The builder is a whole interface, not a panel, so it takes the
	   viewport outright — `position: fixed` rather than a full-bleed
	   margin trick, because the app's own body is `max-width: 800px`
	   and widening past it only bought a horizontal scrollbar.

	   One screen, and the page itself never scrolls: three rows (tabs,
	   header, body) with the body the only flexible one, and the two
	   panes inside it scrolling independently. A grid you scroll while
	   the drawer slides out from under you is the messy version. */
	.room {
		position: fixed;
		inset: 0;
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr);
		padding: 0.3em 0.9em 0.5em;
		box-sizing: border-box;
		overflow: hidden;
		background: var(--bg, #0d1a18);
	}
	.back {
		margin-right: 0.3em;
		padding: 0.2em 0.5em 0.3em 0;
		border-right: 1px solid var(--border, #2a3a38);
		color: var(--text-muted, #8aa);
		text-decoration: none;
		font-size: 0.85em;
		white-space: nowrap;
	}
	.back:hover {
		color: #eafaf6;
	}

	/* tabs */
	.tabs {
		display: flex;
		gap: 1.2em;
		align-items: baseline;
		padding: 0.4em 0;
		border-bottom: 1px solid var(--border, #2a3a38);
	}
	.tab {
		opacity: 0.6;
	}
	.tab.on {
		opacity: 1;
		font-weight: bold;
		border-bottom: 2px solid currentColor;
		padding-bottom: 0.2em;
	}
	.edit {
		background: none;
		border: none;
		color: inherit;
		cursor: pointer;
		opacity: 0.6;
		padding: 0 0.2em;
	}
	.edit.lit {
		opacity: 1;
	}

	/* header — fixed height, never wraps: the panes below must not move
	   when the sentence or the counts change */
	.head {
		display: flex;
		flex-wrap: nowrap;
		gap: 0.8em;
		align-items: baseline;
		height: 2.6em;
		padding: 0.6em 0;
		overflow: hidden;
	}
	.head > * {
		white-space: nowrap;
	}
	.grow {
		flex: 1;
	}
	.sentence {
		font-weight: bold;
		overflow: hidden;
		text-overflow: ellipsis;
		max-width: 40%;
	}
	.count {
		color: var(--text-muted, #8aa);
		font-variant-numeric: tabular-nums;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.quiet {
		background: none;
		border: none;
		color: var(--text-muted, #8aa);
		cursor: pointer;
		text-decoration: underline;
		padding: 0;
	}

	/* segmented controls (the clock, the layout) */
	.seg {
		display: flex;
		gap: 2px;
		margin-bottom: 0.45em;
	}
	.seg button {
		flex: 1;
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.1em;
		border: 1px solid var(--border, #2a3a38);
		background: transparent;
		color: inherit;
		font: inherit;
		font-size: 0.8em;
		padding: 0.2em 0.3em;
		cursor: pointer;
		border-radius: 3px;
		overflow: hidden;
	}
	.seg button b {
		font-weight: normal;
		font-size: 0.75em;
		opacity: 0.5;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.seg button.on {
		background: color-mix(in srgb, var(--sc, #888) 25%, transparent);
		border-color: color-mix(in srgb, var(--sc, #888) 60%, transparent);
	}
	.seg.tiny {
		margin: 0;
	}
	.seg button:disabled {
		opacity: 0.35;
		cursor: default;
	}
	.seg.tiny button {
		--sc: hsl(0 0% 60%);
		flex-direction: row;
	}

	/* the two panes */
	.split {
		display: grid;
		grid-template-columns: minmax(0, 1fr) clamp(18.5em, 23vw, 21em);
		gap: 1em;
		align-items: stretch;
		min-height: 0;
	}
	.split.closed {
		grid-template-columns: minmax(0, 1fr);
	}

	/* the grid pane scrolls inside itself, so the drawer beside it can't
	   slide away while a finger is in it */
	.gridwrap {
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		scrollbar-width: thin;
		padding-right: 0.2em;
	}

	/* the grid's tracks are counted in JS (`cols`), never guessed — a
	   directory spans whole tracks, and a box wider than the grid would
	   run off the side of a phone */
	.grid {
		display: grid;
		grid-template-columns: repeat(var(--cols, 12), minmax(0, 1fr));
		grid-auto-rows: var(--row, 3em);
		grid-auto-flow: row dense;
		gap: 3px;
	}
	.cell {
		position: relative;
		border-radius: 3px;
		background: color-mix(in srgb, var(--lens, #29403c) calc(var(--lens-a, 0) * 100%), #29403c);
		display: grid;
		place-items: center;
		font-size: 0.8em;
		box-shadow: 0 0 0 2px var(--ring, transparent);
		opacity: calc(1 - var(--dim, 0) * 0.7);
		transition:
			opacity var(--speed) ease,
			background var(--speed) ease,
			box-shadow 120ms ease;
	}
	.glyph {
		opacity: 0.7;
	}
	.dot {
		position: absolute;
		top: 3px;
		right: 3px;
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--dot, transparent);
	}
	.when {
		position: absolute;
		bottom: 1px;
		left: 0;
		right: 0;
		text-align: center;
		font-size: 0.6em;
		color: #fff;
		text-shadow: 0 1px 2px #000;
	}
	.more {
		padding: 0.8em 0;
		text-align: center;
		color: var(--text-muted, #8aa);
		font-size: 0.9em;
	}
	.more .path {
		color: #cfe;
		font-weight: 600;
	}

	/* the tree's boxes live in `Box.svelte` — they nest, so they own
	   their own styles and recurse into themselves */

	/* drawer + strips — nothing here may change size or position while
	   the person is tapping/sliding; every dimension a commit could
	   touch is fixed up front, and any list that can grow scrolls
	   inside a fixed height instead of pushing the strips below it */
	.drawer {
		display: flex;
		flex-direction: column;
		gap: 0.5em;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		scrollbar-width: thin;
		padding-right: 0.2em;
	}
	.strip {
		border: 1px solid var(--border, #2a3a38);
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
		color: var(--text-muted, #8aa);
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		max-width: 60%;
	}
	.strip h4 {
		margin: 0.6em 0 0.35em;
		font-size: 0.72em;
		font-weight: normal;
		color: var(--text-muted, #8aa);
	}
	.sdot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--sc);
		align-self: center;
		flex-shrink: 0;
	}
	/* the fold: a strip is a readout at rest and a picker when asked,
	   so neither People nor Places costs a grid of pills for a question
	   that typing already answers */
	.fold {
		margin-left: 0.5em;
		padding: 0 0.5em;
		height: 1.5em;
		border: 1px solid var(--border, #2a3a38);
		border-radius: 3px;
		background: transparent;
		color: var(--text-muted, #8aa);
		font: inherit;
		font-size: 0.85em;
		cursor: pointer;
		flex-shrink: 0;
	}
	.fold:hover,
	.fold.up {
		color: #eafaf6;
		border-color: color-mix(in srgb, var(--sc) 60%, transparent);
	}

	/* the ask: words already kept, and the one still being typed. Both
	   filter; the pill only buys a slot of its own for a detent */
	.ask {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px;
		min-height: 2.15em;
		padding: 3px 5px;
		border: 1px solid var(--border, #2a3a38);
		border-radius: 4px;
		background: #16211f;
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
	/* `pick`, not `sel` — `.sel` is the histogram's absolutely-positioned
	   selection band, and a bare class name in a component this size is
	   a landmine: the token spent an afternoon floating over the h3 */
	.tok.pick {
		background: color-mix(in srgb, var(--sc) 36%, transparent);
		box-shadow: inset 0 0 0 1px var(--sc);
	}
	.tw,
	.tx {
		height: 100%;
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
		color: var(--text-muted, #8aa);
	}
	.tx:hover {
		color: #fff;
	}

	/* how sure the box has to be. One line per strip, always rendered:
	   a control that appeared the moment you chose something would
	   shove every strip under it down the drawer. Never a float on
	   screen — 0.62 means one thing for a face and another for a
	   placard's guess, so the counts talk instead. */
	.sure {
		display: flex;
		align-items: center;
		gap: 2px;
		height: 1.9em;
		margin-top: 0.4em;
		font-size: 0.72em;
	}
	.sure.idle {
		opacity: 0.6;
	}
	.sure em {
		font-style: normal;
		color: var(--text-muted, #8aa);
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.sw {
		flex: 0 1 auto;
		max-width: 26%;
		padding-right: 0.3em;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		font-weight: 600;
		color: #dff;
	}
	/* the word you typed is in the pill above; this says where it
	   landed, which is the only surprising half */
	.sw i {
		margin-right: 0.1em;
		font-style: normal;
		font-weight: normal;
		color: var(--text-muted, #8aa);
	}
	.det {
		flex: 1 1 0;
		min-width: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.25em;
		height: 100%;
		padding: 0 0.2em;
		border: 1px solid transparent;
		border-radius: 3px;
		background: color-mix(in srgb, var(--sc) 8%, transparent);
		color: var(--text-muted, #8aa);
		font: inherit;
		font-size: 1em;
		white-space: nowrap;
		overflow: hidden;
		cursor: pointer;
	}
	.det b {
		font-weight: 600;
		color: #cfe;
		font-variant-numeric: tabular-nums;
	}
	.det.on {
		border-color: color-mix(in srgb, var(--sc) 65%, transparent);
		background: color-mix(in srgb, var(--sc) 20%, transparent);
		color: #eafaf6;
	}
	.det.none {
		opacity: 0.4;
	}

	/* pill rows are a real grid — every pill the same width, aligned */
	.row {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(7.5em, 1fr));
		gap: 0.3em;
	}
	.row.wide {
		grid-template-columns: 1fr 1fr;
	}
	/* a vocabulary can be thousands of words long; the slot it lives in
	   is always the same height, so nothing below it ever moves */
	.row.vocab {
		grid-template-columns: 1fr 1fr;
		grid-auto-rows: 1.85em;
		height: 6.4em;
		align-content: start;
		margin-top: 0.4em;
		overflow: hidden;
	}
	.row.people {
		grid-template-columns: 1fr 1fr;
		grid-auto-rows: 1.85em;
		height: 6.4em;
		align-content: start;
		overflow: hidden;
	}
	.row.scroll {
		grid-auto-rows: 1.85em;
		height: 10.7em;
		align-content: start;
		overflow-y: auto;
		scrollbar-width: thin;
		overscroll-behavior: contain;
	}
	/* two by two, at every drawer width: `3 months` does not fit in a
	   quarter of the rail, and a preset that says `3 month` is litter */
	.presets {
		grid-template-columns: 1fr 1fr;
		margin-top: 0.5em;
	}
	.chip {
		display: flex;
		justify-content: space-between;
		/* not `baseline`: `.lbl` clips its overflow, and an element that
		   does has no baseline — so every count sat on the pill's floor */
		align-items: center;
		gap: 0.4em;
		width: 100%;
		box-sizing: border-box;
		border: 1px solid color-mix(in srgb, var(--c) 30%, transparent);
		background: color-mix(in srgb, var(--c) 8%, transparent);
		color: inherit;
		border-radius: 4px;
		padding: 0.3em 0.45em;
		cursor: pointer;
		font-size: 0.85em;
		text-align: left;
		white-space: nowrap;
		overflow: hidden;
		transition:
			background 120ms ease,
			border-color 120ms ease,
			opacity 120ms ease,
			filter 120ms ease;
	}
	.chip b {
		font-weight: normal;
		opacity: 0.6;
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
		flex-shrink: 0;
	}
	/* the word gives way before the count does — a pill with no number
	   on it can't be compared to the pill beside it */
	.lbl {
		display: flex;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* `finances/receipts` in eight characters: the shelf it hangs on
	   truncates away, the word itself never does. `finances/rece…` told
	   you the half you already knew. */
	.ns {
		font-style: normal;
		opacity: 0.45;
		min-width: 0;
		flex-shrink: 1;
		overflow: hidden;
		white-space: nowrap;
		/* the shelf gives way first, and takes the ellipsis with it */
		text-overflow: ellipsis;
	}
	.tail {
		flex-shrink: 0;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.chip.on {
		background: color-mix(in srgb, var(--c) 30%, transparent);
		border-color: color-mix(in srgb, var(--c) 75%, transparent);
	}

	/* the corpus knows this word; the API can't be asked for it yet */
	.chip.soon {
		border-style: dashed;
	}

	/* nothing left here, given the rest of the question — it goes quiet
	   and keeps its slot, because a pill that vanished would move its
	   neighbours under a finger that's already reaching for one */
	.chip.none {
		opacity: 0.35;
	}

	/* histogram */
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
		background: var(--text-muted, #567);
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
		background: color-mix(in srgb, var(--sc) 12%, transparent);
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
		color: var(--text-muted, #8aa);
		font-variant-numeric: tabular-nums;
	}
	.ticks span {
		position: absolute;
		transform: translateX(-50%);
		top: 0.2em;
	}


	.knobs label {
		display: flex;
		align-items: center;
		gap: 0.5em;
		font-size: 0.8em;
		color: var(--text-muted, #8aa);
	}
	.knobs label input {
		flex: 1;
	}
	.sizes {
		display: flex;
		align-items: baseline;
		gap: 0.35em;
		margin-top: 0.4em;
	}
	.sizes .chip {
		width: auto;
	}
	.sizes small {
		color: var(--text-muted, #8aa);
		width: 3.5em;
		flex-shrink: 0;
	}

	/* the resolve popover — outside the drawer's flow on purpose */
	.resolve {
		position: absolute;
		right: clamp(18em, 24vw, 22.5em);
		bottom: 2em;
		width: min(26em, 40vw);
		max-height: 60vh;
		overflow-y: auto;
		background: var(--bg, #0d1a18);
		border: 1px solid color-mix(in srgb, hsl(265 55% 62%) 45%, transparent);
		border-radius: 6px;
		padding: 0.6em 0.7em;
		box-shadow: 0 8px 24px #0008;
		/* The ladder's menu level (`--z-menu`, `water.css`): a reveal is a
		   tooltip over the panel it names. */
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
		color: var(--text-muted, #8aa);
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
		color: var(--text-muted, #8aa);
		font-variant-numeric: tabular-nums;
	}
	.x {
		background: none;
		border: none;
		color: var(--text-muted, #8aa);
		cursor: pointer;
		padding: 0 0.2em;
		pointer-events: auto;
	}
	.resolve-foot {
		display: block;
		margin-top: 0.5em;
	}

	/* a laptop that isn't wide: the count sheds its clauses before the
	   sentence does, because the sentence is the thing being built */
	@media (max-width: 70em) {
		.where {
			display: none;
		}
	}

	/* a phone: the drawer becomes a sheet on the bottom edge, where a
	   thumb is, and the grid keeps enough room to scroll past it */
	@media (max-width: 56em) {
		.room {
			padding: 0.3em 0.6em 0;
		}
		.split,
		.split.closed {
			grid-template-columns: minmax(0, 1fr);
		}
		.gridwrap {
			padding-bottom: 48vh;
		}
		.drawer {
			position: fixed;
			left: 0;
			right: 0;
			bottom: 0;
			top: auto;
			max-height: 46vh;
			overflow-y: auto;
			overscroll-behavior: contain;
			background: var(--bg, #0d1a18);
			border-top: 1px solid var(--border, #2a3a38);
			padding: 0.6em;
			/* The ladder's furniture (`--z-furniture`, `water.css`): a panel low
			   in the page's own flow, under the reveal that points at it. */
			z-index: var(--z-furniture);
			box-shadow: 0 -8px 24px #0006;
		}
		.resolve {
			right: 0.6em;
			left: 0.6em;
			width: auto;
			bottom: 47vh;
			max-height: 32vh;
		}
		.sentence {
			max-width: 55%;
		}
	}
</style>
