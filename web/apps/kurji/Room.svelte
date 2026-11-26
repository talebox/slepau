<script>
	/**
	 * The room (`docs/room.md` §1) — one place for all of it. Three
	 * addresses, one component: **the room's own view** at the bare route
	 * (the listing's `root` view — `library` at birth, renamed and narrowed
	 * like any other), **a saved question** at `BASE/v/{id}` (the home view
	 * included: `BASE/v/{root_id}` is the same room and the same view), and
	 * **the `+` scratch** at `BASE/new` (nothing loaded, nothing minted —
	 * naming it is the mint). One question (`question$`) swept locally over
	 * the snapshot (`engine.js`), so every keystroke, chip and tap answers
	 * in the same frame. Rail closed is **browse** — All.svelte's justified
	 * flow, ported whole (cells, verbs, view transitions), now sectioned by
	 * the question's own clock; rail open is **build** — the dense field
	 * (`Field.svelte`) beside the rail (`Rail.svelte`), and on a sheet
	 * ≤56em two full-screen poses of that one builder (`phone_field`: the
	 * rail's pane below the toolbar, or the field with a one-line bar) —
	 * never a 296px column in a 44vh sheet over 46vh of grid.
	 *
	 * Three async loops, each on its own debounce, none in the feel path:
	 *
	 * - **settling** (~300 ms): `need_sets` → `ask_sets` → `snap$` — the
	 *   librarian's word-sets fold in when they land; a refusal leaves the
	 *   box's sentence on the keys (`{refused}`), which the room publishes
	 *   so the rail can say it instead of waiting forever.
	 * - **persistence** (800 ms, a loaded view only): membership, layout or
	 *   order drifting from the loaded record PATCHes — etiquette only,
	 *   nothing on screen waits for it. The **`+` scratch persists
	 *   nothing**: naming is the mint (`docs/room.md` §1 — no server mint
	 *   until the person names it; the rail's name field calls `on_save`).
	 * - **edge** (a loaded view + rail open): the near-misses, re-read after
	 *   a save lands; `on_fence` writes the fence and refreshes both.
	 *
	 * The lightbox walks what the room shows: this component is the one
	 * writer of `view_list$` (review §2.9), and keeps it fed on sweeps
	 * while a lightbox is up. Drop-to-fence (`ViewPage`'s semantics)
	 * fires only when a view is loaded — the `+` scratch's drop bubbles to
	 * the island's own body-drop and just uploads.
	 *
	 * Two rules the browse flow lives by (2026-09-23, `docs/room.md` §1):
	 *
	 * - **A cell asks its box's rung, and the browser never paints a
	 *   state.** The attic wing's picture is `Thumb.svelte`'s, asked from
	 *   the cell's own measured box (`attic.js`'s `thumb_max`) against a
	 *   door that queues every cold look (`202`); the states are the cell's
	 *   own form — glyph, arrival sweep, terminal tone — never a word and
	 *   never an `<img>` pointed at the door. The doctrine is the room's
	 *   (`docs/ui/plan.md`): *form carries the meaning; words are for
	 *   what a person must read* — the name lives in the cell's tooltip and
	 *   `Near`'s `aria-label`, which is what assistive tech gets.
	 * - **The flow's render window is bounded.** `shown_count` grows by
	 *   `FLOW_STEP` near the bottom (the feel it always had), and the rows
	 *   that leave the top collapse into the flow's own `padding-top` —
	 *   exactly their measured height, so nothing jumps (`lens.js`'s
	 *   `flow_step`, pure) — mounted again when the hand comes back.
	 */
	import { afterUpdate, onMount, onDestroy, tick } from "svelte";
	import { get } from "svelte/store";
	import { fade, slide } from "svelte/transition";
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import Tabs from "./Tabs.svelte";
	import Rail from "./Rail.svelte";
	import Field from "./Field.svelte";
	import Media from "./Media.svelte";
	import Near from "./Near.svelte";
	import Empty from "./Empty.svelte";
	import ConfirmDelete from "./ConfirmDelete.svelte";
	import Modal from "@comps/Modal.svelte";
	import Loading from "@comps/Loading.svelte";
	import Offline from "@comps/Offline.svelte";
	import SelectedButtons from "@comps/SelectedButtons.svelte";
	import notifications from "@stores/notifications";
	import { covering } from "@stores/cover";
	import { drop_id } from "@stores/media";
	import { bytes_to_pretty } from "@utils/utils";
	import { is_offline } from "@utils/network";
	import { AR_MIN, AR_MAX, poster_q } from "@utils/media";
	import { fence_line, uploaded_ids } from "@utils/uploads";
	import {
		actions,
		db,
		editing_id$,
		view_list$,
		question$,
		view_id$,
		rail_open$,
		snap$,
		pull$,
		blank_question,
		ensure_snapshot,
		own_drops,
		pull_snapshot,
		note_answer,
		note_no_box,
		auto_read,
	} from "./store";
	import { sweep, offer } from "./engine";
	import { need_sets, ask_sets, ask_wake_ms, cached, expire_asks, owed_sets, prime, refresh_marks } from "./snapshot";
	import { lanli } from "./lanli";
	import { KIND_GLYPH, KIND_HUE, FLOW_STEP, band_range, cell_sizes, eager_band, ext_word, fact_label, fact_title, flow_step, flow_window, media_of, poster_cell } from "./lens";
	import { count_line, head_parts, head_text, settling_line } from "./rail";
	import { create_album, album_path, ALBUM_FALLBACK } from "./albums";
	import Thumb from "./Thumb.svelte";
	import { THUMB_GONE } from "./attic";
	import { delete_shape } from "./refs";
	import { drops_from_data_transfer, picked } from "./drop_paths";
	import { NOTICE, read_clipboard, read_pasted } from "/common/clipboard.js";
	import { pasted } from "./paste.js";
	import { read_path } from "@stores/bridge";
	import {
		VIEWS_PATH,
		apply_fence,
		clock_of,
		create_view,
		debounce_trailing,
		edge_of,
		fence_refusals,
		fence_view,
		get_view,
		group_of,
		home_of,
		is_blank_membership,
		layout_notice,
		layout_wire,
		load_line,
		load_state,
		patch_view,
		refusal_line,
		sections_of,
		shape_of,
		view_room_path,
	} from "./views";
	// The write path's pure half — the decisions the autosave makes, pinned
	// without a DOM (`save.js`/`save.test.js`).
	import {
		asked_shape,
		landed,
		listed_record,
		mint_membership,
		moved,
		save_line,
		saved_shape,
		write_plan,
	} from "./save";

	/** The route params: `v/{id}`'s id when there is one, and `new` when
	 * this is the `+` scratch question. Neither — the bare route — is **the
	 * home view's own address** (`docs/room.md` §1). (The Route also hands
	 * `location`; like All, we don't declare it.) */
	export let id = undefined;
	export let scratch = false;

	ensure_snapshot();

	// ── the loaded view — the fence lives on the record ─────────────────
	let view; // the whole record: membership, layout, order, fence
	let gone = false;
	/** The refusal a read ended with — `""` unless the door failed to
	 * answer and the view may still be there. Only a 404 sets `gone`
	 * (`load_state`): a paced or broken door is weather, not a deletion. */
	let load_refused = "";
	/** …and the failure being the core's own "there is no box" 503, which is
	 * not this view's refusal: one sentence, and no retry that can only fail. */
	let load_offline = false;
	let edge;
	let edge_for; // which view the edge on hand belongs to
	let saving = ""; // "" | "saving" | "saved" | "error"
	let stamp = 0;

	/** The question a saved record asks (`docs/room.md` §1). The clock is
	 * a date filter's own when one names it, the record's `clock` field
	 * otherwise (`views.js`'s `clock_of`) — the same reading `save.js`'s
	 * `saved_shape` makes, so "saved" can't mean two things. */
	const question_of = (v) => ({
		membership: v.membership,
		q: "",
		clock: clock_of(v.membership, v.clock ?? "taken"),
		order: v.order ?? "newest",
		layout: shape_of(v.layout),
		group: group_of(v.layout),
	});

	/** Every listing carries exactly one view marked `root` — the room's own
	 * (`views.js`'s `home_of`). The bare route loads it **by id**, so its
	 * edits persist through the same path as any view. A listing that
	 * hasn't got one is not this build's contract: `Tabs.svelte` re-asks,
	 * and nothing here invents or promotes a view. */
	const list$ = db.subscribeTo("views", { request_on: "subscription" });
	$: home_view = home_of(Array.isArray($list$) ? $list$ : undefined);

	let route_id = null;
	/** What this instance has already synced — `v:<id>`, `new` or `home?`
	 * — so a fresh listing (a rename, a ping) never re-loads what is on
	 * screen. */
	let synced = null;
	/** The bare route's own wait: the listing hasn't named the home view
	 * yet. The screen is a spinner meanwhile, never the `+` scratch. */
	let home_pending = false;

	/** **The box is back, and the view on screen was answering "no box".**
	 * A pull that lands again (`store.js`'s `pull$` `ready`) is a box that
	 * answers, so the one sentence stops standing and the record is re-read
	 * — once per landing (`asked_after`), never a loop: a read that fails
	 * again leaves the pull to say so on its own beat. */
	let asked_after = null;
	$: if (load_offline && route_id && $pull$.state === "ready" && asked_after !== $pull$) {
		asked_after = $pull$;
		load_view(route_id);
	}

	$: sync_route(id ?? null, scratch, home_view);
	function sync_route(rid, scr, home_view) {
		flush_patch();
		// The `+` scratch (`BASE/new`): `view_id$ === null` means exactly
		// this and nothing else now (`docs/room.md` §1) — nothing is
		// loaded, the question is blank, the rail is open, and naming is
		// the mint.
		if (scr) {
			if (synced === "new") return;
			synced = "new";
			route_id = null;
			home_pending = false;
			view_id$.set(null);
			reset_room();
			question$.set(blank_question());
			rail_open$.set(true);
			return;
		}
		// The bare route is the home view's own address; a saved id never
		// waits for anything.
		const wanted = rid ?? home_view?.id ?? null;
		if (!wanted) {
			if (synced === "home?") return;
			synced = "home?";
			route_id = null;
			home_pending = true;
			view_id$.set(null);
			reset_room();
			return;
		}
		if (synced === wanted) return;
		synced = wanted;
		home_pending = false;
		route_id = wanted;
		view_id$.set(wanted);
		load_view(wanted);
	}
	/** Back to nothing loaded — the three addresses' shared floor. */
	function reset_room() {
		stamp++;
		view = undefined;
		gone = false;
		load_refused = "";
		edge = undefined;
		saving = "";
	}

	async function load_view(view_id, { by = "auto" } = {}) {
		const s = ++stamp;
		view = undefined;
		gone = false;
		load_refused = "";
		load_offline = false;
		edge = undefined;
		saving = "";
		// **A read that already found no box is not re-asked at the online
		// beat** (`store.js`'s no-box clock): a re-mount, or a listing that
		// arrived again, is not a person opening the view. The screen still
		// says the one honest sentence, and asks again when the clock says a
		// box may be back — or when the person's own Try again does.
		if (by === "auto" && !auto_read()) {
			load_offline = true;
			return;
		}
		let v;
		try {
			v = await get_view(view_id, { count: false });
		} catch (e) {
			// The stamp beats a late answer even when it's a late refusal:
			// the route has moved on, and this failure is not its news.
			if (s !== stamp || route_id !== view_id) return;
			if (load_state(e) === "gone") gone = true;
			else if (is_offline(e)) {
				load_offline = true;
				note_no_box();
			} else load_refused = load_line("this view", e);
			return;
		}
		if (s !== stamp || route_id !== view_id) return;
		// The box answered a view read: whatever the no-box clock was waiting
		// out is over (`store.js`'s `note_answer`).
		note_answer();
		// The question on hand may already be this record's — the mint-on-name
		// walk lands here with the very question it just saved. Re-setting it
		// would only force a spurious scene change.
		const q = get(question$);
		const same = !q.q && asked_shape(q) === saved_shape(v);
		view = v;
		if (same) return;
		vt_wanted = true;
		to_top = true;
		shown_count = FLOW_STEP;
		flow_win = flow_window();
		question$.set(question_of(v));
	}

	// Tabs' own `+` writes `view_id$` without navigating (it is already in
	// the room) — the URL follows it to the scratch's own address, so the
	// front door keeps meaning the home view and a reload of `+` is a fresh
	// question, not the library (`docs/room.md` §1).
	$: if ($view_id$ === null && route_id) leave_view();
	function leave_view() {
		flush_patch();
		synced = "new";
		route_id = null;
		reset_room();
		vt_wanted = true;
		to_top = true;
		shown_count = FLOW_STEP;
		flow_win = flow_window();
		navigate(at("/new"));
	}

	// ── the reactive graph (docs/room.md §3 — synchronous, every change) ─
	$: snap = $snap$;
	$: question = $question$;
	// The view's own subtraction is folded into the sweep (`fence.out`):
	// the grid, the head and the rail's count line all read this one held
	// set. `fence.in` is not a union — a dropped-in record is here because
	// its told made the question true, and the drop-in paths re-read the
	// marks before the next sweep (`do_fence`/`drop` below), never because
	// it is exempt from the filters.
	$: swept = snap ? sweep(snap, question, view?.fence?.out) : null;
	$: ids = apply_fence(swept?.ids, view?.fence) ?? [];
	$: offer_r = snap ? offer(snap) : { vocabulary: [], machines: [], people: [] };
	$: settling = swept?.settling ?? [];

	/** Build mode, or a tree layout — either way `Field` owns the grid. */
	$: build = $rail_open$;
	$: field_mode = build || question.layout === "tree";

	/**
	 * Small-screen build is **two full-screen poses, not one squeezed
	 * split** (`docs/room.md` §1/§4). At <= 56em the rail stops being a
	 * 296px column in a 44vh bottom sheet — the shape the owner rejected —
	 * and takes the whole sheet below the toolbar; the field keeps the
	 * whole sheet when it's up, with a one-line bar at its foot (the
	 * room's own head line, and the way back). `false` = the rail is up.
	 * One state, two buttons: ▤ in the rail's head, the bar in the field.
	 * Reset when build is left, so the next ✎ lands on the strips.
	 */
	let phone_field = false;
	$: if (!build) phone_field = false;
	const field_pose = () => (phone_field = true);
	const strips_pose = () => (phone_field = false);

	// The rail's lens and paint land here and pass through to the field.
	let lens = null;
	let paint = null;
	$: if (!build && (lens || paint)) {
		lens = null;
		paint = null;
	}
	/** The rail's chip hover (`{ids, tint}`) as the field's per-cell
	 * override: members wear the chip's own tint, the rest step back —
	 * play's chip lens, "what this pill would bring". `null` payload
	 * (nothing to say honestly) paints nothing at all. */
	const chip_paint = (p) =>
		p?.ids
			? (id) => (p.ids.has(id) ? `--lens:${p.tint ?? "var(--links)"};--lens-a:0.85;` : "--dim:1;")
			: null;

	// ── loop 1: settling (~300 ms, views.js's own debounce) ──────────────
	// One pass: expire what outlived its deadline — the wait becomes a
	// definite answer with the box's sentence, so nothing says `…` forever
	// (`snapshot.js`'s `expire_asks`) — then ask what the question hasn't
	// asked, and arm the loop's own wake. The one re-ask a timed-out set is
	// owed fires from that wake **only**, never off the keystroke that
	// changed the question (`owed_sets`), and only with the island's bucket
	// open: `lanli.wait_ms()` is the hold `paced` would otherwise spend on a
	// refusal, and the settling loop rides it instead of cutting in front of
	// a closed door (`ask_wake_ms`).
	let ask_timer = null;
	const ask_settling = debounce_trailing(() => settle_asks(), 300);
	$: if (snap && question) ask_settling();
	function on_ask_wake() {
		settle_asks(true);
	}
	async function settle_asks(owed_ok = false) {
		// The module cache carries the in-flight `null` marks `snap$`
		// hasn't seen — reading it keeps a burst from asking twice.
		let s = cached() ?? get(snap$);
		if (!s) return;
		const expired = expire_asks(s);
		if (expired !== s) {
			s = expired;
			snap$.set(prime(s));
		}
		const wanted = need_sets(s, get(question$));
		if (wanted.length) {
			try {
				snap$.set(await ask_sets(s, wanted));
			} catch {
				// The refusal is a state on the keys (`{refused: <sentence>}`),
				// not a revert to ask again: publish the snap it landed on, so
				// the rail can say the box's sentence instead of pretending to
				// wait (`docs/room.md` §2). A later pull, or a word asked again,
				// clears it.
				const live = cached();
				if (live) snap$.set(live);
			}
		}
		if (owed_ok) {
			const owed = owed_sets(s, get(question$));
			if (owed.length && lanli.open()) {
				try {
					snap$.set(await ask_sets(s, owed));
				} catch {
					const live = cached();
					if (live) snap$.set(live);
				}
			}
		}
		arm_asks();
	}
	/** The loop's next wake: the earliest in-flight deadline, or the
	 * bucket's own hold while a re-ask is owed (`ask_wake_ms` says which).
	 * Nothing to wake for is no timer. */
	function arm_asks() {
		clearTimeout(ask_timer);
		const s = cached() ?? get(snap$);
		if (!s) return;
		const ms = ask_wake_ms(s, get(question$), lanli.wait_ms());
		if (ms == null) return;
		ask_timer = setTimeout(on_ask_wake, Math.max(20, ms + 20));
	}

	// ── loop 2: persistence (800 ms, saved view only) ───────────────────
	// The decisions are `save.js`'s, pure and pinned: one write at a time,
	// each carrying the record version the question was written from (`at`),
	// so a stale PATCH is refused with `409` instead of replacing a newer
	// question. A refusal says why (its line is what Rail's error word and
	// the notification carry) and leaves the person's question pending
	// ("narrowed — not saved") — a `409` re-reads, says the door's sentence
	// and never re-sends (the plan goes `stale` until the next edit re-bases
	// it), while weather (429/5xx) is retried **once** by this loop, on its
	// own beat, never by a keystroke.
	// (`store.js`'s `pending_q` is the exact question that scheduled it: the
	// island's unmount — and Tabs' `+`, which nulls `view_id$` and blanks
	// `question$` together — can blank the store *before* this room's
	// teardown, and a flush that re-read it would save a blank membership
	// over the view.)
	let pending_q = null; // the question this loop owes a write
	let in_flight = false; // one PATCH at a time (a second would 409 itself)
	let sent = null; // the generation the owed question is written from
	let retry_owed = false; // the loop's one retry, spent on this refusal
	let refused_for = null; // the question a refusal was answered for
	let save_notice; // one notification slot: replaced, never stacked
	const persist = debounce_trailing(() => save_now(), 800);
	// `$view_id$ === view.id` guards the same-flush race with Tabs' `+`
	// tap: it blanks the question *and* nulls `view_id$` together (the
	// route then follows to `BASE/new`), and this must never read that
	// blank as an edit to save.
	$: if (view && !gone && $view_id$ === view.id && asked_shape(question) !== saved_shape(view)) {
		if (pending_q !== question) {
			// A fresh edit is a fresh write: written from the record this
			// room holds, and owing its own retry.
			retry_owed = false;
			refused_for = null;
			sent = view.edits ?? 0;
		}
		pending_q = question;
		persist();
	}
	/** The loop's body: at most one write in the air, written from the
	 * version this room holds, skipped when the record already says it. */
	async function save_now(keepalive = false) {
		const v = view;
		const q = pending_q;
		if (!v || !q || gone || $view_id$ !== v.id) return;
		if (refused_for === q && retry_owed) return; // given up: pending, and said why
		const plan = write_plan({ view: v, question: q, sent: { at: sent, in_flight } });
		if (plan.skip) return; // unchanged, in the air, or the record moved past the question
		if (refused_for === q) retry_owed = true; // the one retry, and this is it
		pending_q = null;
		in_flight = true;
		saving = "saving";
		try {
			const answer = await patch_view(v.id, plan.patch, { keepalive });
			if (view?.id !== v.id) return;
			view = landed(view, answer);
			// What is on screen is now written from the record we hold,
			// whether or not it was this PATCH's own question.
			sent = view.edits ?? sent;
			refused_for = null;
			retry_owed = false;
			saving = "saved";
			load_edge();
		} catch (e) {
			const line = save_line(e);
			// The reason reaches the screen even with the rail closed — the
			// head's "narrowed — not saved" says *that*, this says *why* — and
			// even when the person has moved to another view meanwhile (the
			// audit's item 2: a switched view used to swallow the refusal).
			save_notice = notifications.add({ id: save_notice, value: line, timeout: 6000 });
			if (view?.id !== v.id) return;
			refused_for = q;
			saving = `error:${line}`;
			if (moved(e)) {
				// The record moved under the question: re-read, and **never
				// re-send** — the plan goes `stale` and the question stays
				// pending, visibly, until the person's next edit re-bases it.
				// The door's sentence is the "try again"; answering it with a
				// PATCH would replace the newer question.
				await refresh_record(v.id);
			} else if (!retry_owed) {
				// Weather (a 429, a 5xx, a transport): the write is still
				// written from what we hold, and the loop owes it one retry
				// on its own beat — never a keystroke.
				pending_q = pending_q ?? get(question$);
				persist();
			}
		} finally {
			in_flight = false;
		}
	}
	/** Re-read the loaded record after a refusal that moved it (`409`), so
	 * the room holds what is newer than the question's base — the plan goes
	 * `stale`, nothing is re-sent, and the person's next edit writes from
	 * this record. A failed read changes nothing: the question stays
	 * pending, and the sentence already said why. */
	async function refresh_record(id) {
		const fresh = await get_view(id, { count: false }).catch(() => null);
		if (fresh && view?.id === id) view = landed(view, fresh);
		return fresh;
	}
	/** A trailing PATCH must not be lost with the room — or with the page:
	 * fire it now, with the question it was scheduled for. `keepalive` is
	 * the `pagehide` half, so a close mid-debounce still leaves the write
	 * on the wire. */
	function flush_patch({ keepalive = false } = {}) {
		const q = pending_q;
		pending_q = null;
		persist.cancel();
		if (q && view && !gone && asked_shape(q) !== saved_shape(view)) {
			pending_q = q;
			save_now(keepalive);
		}
	}

	// ── loop 3: the edge (saved view + rail open only) ──────────────────
	$: if (view && build && edge_for !== view.id) load_edge();
	async function load_edge() {
		const v = view;
		if (!v || !get(rail_open$)) return;
		edge_for = v.id;
		const e = await edge_of(v.id).catch(() => undefined);
		if (view?.id === v.id) edge = e;
	}

	async function do_fence(verb, mid) {
		const v = view;
		if (!v) return;
		let landed = false;
		try {
			const result = await fence_view(v.id, { [verb]: [mid] });
			landed = true;
			// One folded sentence, not one toast per id: `do_fence`'s verbs are
			// `in` and `out` (the rail's buttons, `take_out`), so the act reads
			// in the room's own words — and a landed majority is never buried
			// under a pile of refusals.
			const folded = fence_line(
				1,
				fence_refusals(result),
				verb === "out" ? "be taken out of this view" : "be put in this view",
			);
			if (folded) notifications.add({ value: folded, timeout: 6000 });
		} catch (e) {
			notifications.add({ value: refusal_line("Couldn't change the fence", e), timeout: 6000 });
		}
		if (view?.id !== v.id) return;
		// A drop-in is a told (`docs/kurji.md`, “the fence”): the sweep reads
		// it off the marks, and the snapshot's own copy may be older than the
		// fence call — re-read them before the fresh record re-sweeps, or the
		// file lands server-side and stays invisible here.
		if (landed && verb === "in") snap$.set(await refresh_marks());
		// The fence changed under the sweep — fresh record, fresh edge.
		const fresh = await get_view(v.id, { count: false }).catch(() => null);
		if (fresh && view?.id === v.id) view = fresh;
		load_edge();
	}

	// ── loop 4: a second tab's record (the `views` listing) ─────────────
	// A view write pings `views` and the listing this room already holds
	// (`list$`, the home route's own) follows with the moved record. This is
	// where the room adopts what another tab did instead of only hearing
	// about it when its own write is refused. `owed` is the very question
	// the head calls unsaved — an edit not yet written, a write in the air,
	// a question left pending by a `409` — so an un-edited room follows the
	// record **question included** (a record adopted without its question
	// would itself read as a narrowing nothing saved, and the loop would
	// write the old question straight back over the other tab's), while a
	// dirty one keeps its own and lets the existing “narrowed — not saved”
	// line stand (`save.js`'s `listed_record`).
	//
	// **A subscription, not a `$:`**. `svelte`'s scheduler runs a component's
	// `$$.update()` and sets `$$.dirty = [-1]` on the very next line, while
	// `make_dirty` only *queues* a component whose dirty array is still `[-1]`: a store
	// written from the update pass is invisible to the component that wrote
	// it, and nothing heals it. `question$` is written below and read by the
	// mirror `$: question = $question$` *above* this loop, so on a `$:` the
	// adoption moved `view` but not `question` — the sweep drew the old list
	// under the new fence, the head said “narrowed — not saved” over an
	// unchanged record, and the autosave re-offered the old question: on a
	// fresh room that PATCHed straight back over the other tab's edit.
	//
	// `dirty`/`in_flight` read fine from this closure (they are this
	// surface's own, asked when the listing fires), and their own edges owe
	// the adoption nothing: this room's write lands through `landed()`, the
	// door's answer, never through the listing it is about to be handed.
	const stop_adopt = list$.subscribe((list) => {
		const fresh = listed_record(view, list, dirty || in_flight);
		if (!fresh || fresh === view) return;
		view = fresh;
		question$.set(question_of(fresh));
	});

	// ── naming is the mint (docs/room.md §1) ────────────────────────────
	async function save_name(name) {
		const q = get(question$);
		if (view) {
			try {
				// The rename travels with the version the record is at, the
				// same guard the question's writes carry: a rename written
				// from a record another tab has moved past is refused, never
				// laid over the newer question.
				view = landed(view, await patch_view(view.id, { at: view.edits ?? 0, name }));
			} catch (e) {
				notifications.add({ value: refusal_line("Couldn't save the name", e), timeout: 6000 });
				if (moved(e)) await refresh_record(view.id);
			}
			return;
		}
		try {
			// **Naming mints what the head counted**: the typed tail
			// crystallized into the librarian's own words (`mint_membership`)
			// and the clock the question reads — a mint that dropped either
			// would make the count jump at the naming gesture, or reset the
			// reading on reload (the audit's item 4).
			const made = await create_view({
				name,
				membership: mint_membership(q),
				layout: layout_wire(q.layout, q.group),
				order: q.order ?? "newest",
				clock: q.clock ?? "taken",
			});
			view_id$.set(made.id);
			navigate(at(view_room_path(made.id)));
		} catch (e) {
			notifications.add({ value: refusal_line("Couldn't make this view", e), timeout: 6000 });
		}
	}

	/** Home within the room: a loaded view reloads its *stored* question
	 * (dropping the transient narrowing and the tail) — the home view
	 * included, which is how "everything" comes back after a narrowing
	 * (`docs/room.md` §1). The gesture writes nothing. */
	function home() {
		vt_wanted = true;
		to_top = true;
		shown_count = FLOW_STEP;
		flow_win = flow_window();
		question$.set(view ? question_of(view) : blank_question());
	}
	/** Field's own "clear this" — home without touching the rail. */
	function clear_question() {
		vt_wanted = true;
		question$.set(view ? question_of(view) : blank_question());
	}

	// ── the display order, and the lightbox behind it ───────────────────
	// The engine's newest is `created` desc; the browse sections tell the
	// question's own clock, so the walk re-orders to match — the ported
	// timeline told `taken` in `taken` order, and this is that, grown a
	// grammar. `closest` is its own narration: no dates.
	const fact_ts = (snap, fact, clock) => {
		if (!fact) return null;
		if (clock === "created") return fact.created ?? null;
		if (clock === "mtime")
			return snap.places ? (snap.places.get(fact.id)?.mtime ?? null) : null;
		const t = fact.taken;
		return t != null && t.ts >= 0 ? t.ts : null;
	};

	function order_for_display(mids, snap, question) {
		if (GROUPED.has(question.layout))
			return grouped_sections(mids, snap, question)
				.filter((i) => i.media)
				.map((i) => i.media.id);
		if (question.order === "closest") return mids;
		const ts = (mid) => fact_ts(snap, snap.facts.get(mid), question.clock);
		const dated = mids.filter((m) => ts(m) != null).sort((a, b) => ts(b) - ts(a));
		const undated = mids.filter((m) => ts(m) == null);
		return undated.length ? [...dated, ...undated] : dated;
	}

	// ── the grouped shapes are `views.js`'s, not this file's ────────────
	// One sectioning for the screen and the mount both (`docs/kurji.md`,
	// "Two renderers, one spec"): the room used to group inline, which is
	// how it came to claim `Not “x”` for a label the librarian never
	// answered for, and to file a photo under a person off a 0.02 hunch.
	// `sections_of` reads at the view's own floor and says *Ungrouped*
	// where there's no answer to stand on, with `layout_notice` saying
	// why. `by-date` stays this file's: the room sections on the
	// *question's* clock and cuts a day header under each month, neither
	// of which a bare list section knows. `tree` is the field's branch.
	const GROUPED = new Set(["by-person", "by-kind", "group-by"]);
	/** ids → the snapshot's own rows, which are what `sections_of` calls a
	 * media: each carries its `id`, its `kind` and its clocks. */
	const facts_of = (mids, snap) => mids.map((mid) => snap.facts.get(mid)).filter(Boolean);
	const grouped_sections = (mids, snap, question) =>
		sections_of(
			layout_wire(question.layout, question.group ?? ""),
			facts_of(mids, snap),
			snap.marks,
		);

	// ── the browse flow, windowed (review §4.1: local ids, windowed render) ─
	// The render window grows by `FLOW_STEP` when the scroller nears its
	// bottom (`maybe_grow`) — the feel the flow always had — and the rows that
	// leave the top collapse into the flow's own padding (`lens.js`'s
	// `flow_step`, pure): a 1,085-tile view mounts a window, not the library.
	let shown_count = FLOW_STEP;
	let flow_win = flow_window();
	/** Which mounted cells are inside the ask's band (`lens.js`'s
	 * `eager_band`), as `[lo, hi)` indices into `items_r`: the cells a screen
	 * above and below the box, whose pictures the hand is about to reach. */
	let eager = { lo: 0, hi: 0 };
	/** True while a collapse/restore re-render is in flight: a window move is
	 * the same scene, so it takes no view transition (`schedule_items`). */
	let windowing = false;
	$: ordered_ids = snap ? order_for_display(ids, snap, question) : [];
	// Another question, another snapshot: the window starts over at the top
	// (`ids` is the reactive dependency; the window is the scene's, and this
	// scene is gone).
	$: reset_flow_window(ordered_ids);
	function reset_flow_window(ids) {
		if (!ids || flow_win.lo || flow_win.head || flow_win.blocks.length)
			flow_win = flow_window();
	}
	// **The list the window cuts into is built from the *head* of the
	// question, and the window's index is into that same list.** `flow_win.lo`
	// counts *items* (`lens.js`'s `flow_window`, and `recycle_flow` measures
	// them off the flow's own children) — and the flow's items **include its
	// section headers**, one per line. Cutting that index into `ordered_ids`
	// (media only) was two vocabularies in one number: every header the window
	// had dropped made the slice start that many media too late, so media
	// vanished — never mounted, never missed — and a list rebuilt from a slice
	// grows a fresh month+day at the seam, because `date_items` reads the item
	// before it. A by-date view therefore rearranged itself under the hand:
	// pictures gone, rows re-justified, the scroll jumping (the owner's report,
	// 2026-10-04). Built from the head and sliced by item, the window hides
	// exactly the rows `recycle_flow` measured into `head` and nothing else.
	//
	// It is also cheaper: `items_all` depends on the question, the snapshot and
	// the render limit — never on the window — so a window move is one `slice`
	// and no re-derivation of headers per scroll.
	$: items_all =
		field_mode || !snap
			? []
			: make_items(ordered_ids.slice(0, shown_count), snap, question);
	$: browse_items = items_all.slice(flow_win.lo);
	$: more_left = field_mode ? 0 : Math.max(0, ordered_ids.length - shown_count);

	/** What the lightbox walks with ←/→ — the display's own order, kept
	 * fed on every sweep while a lightbox is up (the one writer). */
	$: display_ids = field_mode ? ids : ordered_ids;
	$: if ($editing_id$) view_list$.set(display_ids);
	function open_media(mid) {
		view_list$.set(display_ids);
		editing_id$.set(mid);
	}

	/** One flat, keyed list — headers included — into one grid, so a swap
	 * *moves* shared cells instead of tearing them down (All's own move). */
	function make_items(slice, snap, question) {
		if (!snap) return [];
		// A section's header is `{key, month}` — the shared list's own
		// field name — and its cells come back as `{key, media}`, which
		// here is the snapshot row this grid draws.
		if (GROUPED.has(question.layout))
			return grouped_sections(slice, snap, question).map((i) =>
				i.media ? { key: i.key, fact: i.media } : i,
			);
		if (question.order !== "closest") return date_items(slice, snap, question.clock);
		// Closest is its own narration — no date story.
		return slice
			.map((mid) => ({ key: mid, fact: snap.facts.get(mid) }))
			.filter((i) => i.fact);
	}
	/** Month + day headers off the question's clock; the undated land in
	 * one honest "Sometime" tail (the ordering put them last already). */
	function date_items(slice, snap, clock) {
		const out = [];
		let last_day, last_month;
		for (const mid of slice) {
			const fact = snap.facts.get(mid);
			if (!fact) continue;
			const ts = fact_ts(snap, fact, clock);
			if (ts == null) {
				if (last_month !== "Sometime") {
					out.push({ key: "m:sometime", month: "Sometime" });
					last_month = "Sometime";
					last_day = undefined;
				}
			} else {
				const d = new Date(ts * 1000);
				const day = d.toDateString();
				if (day !== last_day) {
					const month = d.toLocaleDateString(undefined, {
						month: "long",
						year: "numeric",
					});
					if (month !== last_month) {
						out.push({ key: `m:${month}`, month });
						last_month = month;
					}
					out.push({
						key: `d:${day}`,
						day: d.toLocaleDateString(undefined, {
							weekday: "short",
							month: "short",
							day: "numeric",
						}),
					});
					last_day = day;
				}
			}
			out.push({ key: mid, fact });
		}
		return out;
	}

	$: schedule_items(browse_items);

	// ── view transitions — All's swap machinery, ported ─────────────────
	// Scene changes (a view loading, home, a delete's re-sweep)
	// walk through one browser View Transition; the feel path (typing,
	// chip taps) lands plain, in the same frame it was asked.
	let items_r = [];
	let vt_wanted = false;
	let to_top = false;
	let loaded_once = false;
	let appending = false;
	let transitioning = false;
	let vt_current;
	let scroller;
	let flow_el;

	function schedule_items(next) {
		if (next === items_r) return;
		if (field_mode) {
			// Field repaints itself — no VT there (docs/room.md §4).
			items_r = next;
			vt_wanted = false;
			return;
		}
		if (windowing) {
			// A window move (`recycle_flow`) is the same scene: the cells
			// that stay mounted must not morph through a transition.
			items_r = next;
			return;
		}
		if (!loaded_once) {
			// The first answer isn't a scene *change* — cut straight to it.
			items_r = next;
			vt_wanted = false;
			if (snap) loaded_once = true;
			return;
		}
		if (vt_wanted) {
			vt_wanted = false;
			swap(() => (items_r = next));
		} else items_r = next;
	}

	async function swap(mutate) {
		const settle = async () => {
			mutate();
			await tick();
			if (to_top && scroller) scroller.scrollTop = 0;
			to_top = false;
		};
		// No capture while the shell's cover or the lightbox is up, and
		// none without support or with reduced motion — All's own refusals.
		if (
			!loaded_once ||
			covering() ||
			$editing_id$ ||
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
		vt_current = vt;
		const done = () => {
			// A swap that interrupted this one owns the flag now
			if (vt_current !== vt) return;
			transitioning = false;
			maybe_grow();
		};
		vt.finished.then(done, done);
	}
	/** Only cells a page appends fade on their own — a swap's arrivals
	 * are already faded in by the view transition (All's `cell_in`). */
	const cell_in = (node) => (appending ? fade(node, { duration: 180 }) : { duration: 0 });
	/** Names are capture cost — only cells within reach of the viewport
	 * carry one into the snapshot (All's `name_cells`). */
	function name_cells() {
		if (!flow_el || !scroller) return;
		const h = scroller.clientHeight;
		const top = scroller.scrollTop;
		for (const el of flow_el.children) {
			const near =
				el.offsetTop + el.offsetHeight > top - h / 2 && el.offsetTop < top + h * 1.5;
			el.style.viewTransitionName = near ? el.dataset.vt : "none";
		}
	}
	// Stable across swaps and a valid CSS custom-ident
	const vt_name = (key) => "vt-" + key.replace(/[^a-zA-Z0-9_-]/g, "_");

	/** Near the bottom (or a window that never filled the scroller):
	 * widen the render window — the data is already in hand. */
	function maybe_grow() {
		if (transitioning || field_mode || !scroller || !more_left) return;
		if (scroller.scrollTop + scroller.clientHeight + 30 <= scroller.scrollHeight) return;
		appending = true;
		shown_count += FLOW_STEP;
		tick().then(() => (appending = false));
	}
	/** The browse flow's window, moved on scroll: the rows that leave the top
	 * collapse into the flow's own head (`lens.js`'s `flow_step`, pure) and
	 * the pictures go with them — observers, decodes, DOM alike. The move is
	 * size-neutral (a spacer of exactly the rows' height), so the scroll
	 * position is an unwindowed flow's, and a row that stays mounted never
	 * moves. */
	function recycle_flow() {
		if (field_mode || transitioning || !flow_el || !scroller) return;
		const s_top = scroller.getBoundingClientRect().top;
		const top = scroller.scrollTop;
		const line = top - scroller.clientHeight * 2;
		// The mounted rows, as the flow lays them out: consecutive cells with
		// the same top are one row (a header spans its own line). Only the
		// rows near the collapse line are measured — once a row is below it
		// the pure rule has all it reads.
		const rows = [];
		for (const el of flow_el.children) {
			const r = el.getBoundingClientRect();
			const y = r.top - s_top + top;
			const bottom = r.bottom - s_top + top;
			const last = rows[rows.length - 1];
			if (last && Math.abs(y - last.top) < 1) {
				last.count++;
				last.bottom = bottom;
				continue;
			}
			rows.push({ count: 1, top: y, bottom });
			// One row past the collapse line is all the rule reads; the rest
			// of the window is neither collapsed nor measured.
			if (bottom > line) break;
		}
		const next = flow_step(flow_win, { rows, top, view: scroller.clientHeight });
		if (next.lo === flow_win.lo && next.head === flow_win.head) return;
		windowing = true;
		flow_win = next;
		tick().then(() => (windowing = false));
	}
	/** **The ask's band, laid over the flow's mounted cells.** The observer
	 * cannot carry a screen of lead here (the pane clips its expanded root,
	 * `lens.js`'s `ASK_MARGIN` note), so the host works the distance out itself:
	 * `eager_band` from the scroller's own numbers, and two binary searches
	 * (`band_range`) to name the cells inside it — O(log cells), never a walk
	 * of the slice. */
	function move_eager() {
		if (field_mode || !flow_el || !scroller) return;
		const band = eager_band(scroller.scrollTop, scroller.clientHeight, scroller.scrollHeight);
		const base = scroller.getBoundingClientRect().top - scroller.scrollTop;
		const [lo, hi] = band_range(flow_el.children, band, base);
		if (lo === eager.lo && hi === eager.hi) return;
		eager = { lo, hi };
	}
	// Scroll events are frame-aligned in the browser (`on:scroll` already here
	// for the sticky chrome), so the band is one computation a frame; the
	// other caller is the render itself, whose cells have just moved.
	const on_scroll = () => {
		maybe_grow();
		recycle_flow();
		move_eager();
	};
	afterUpdate(maybe_grow);
	afterUpdate(move_eager);
	let ro;
	onMount(() => {
		ro = new ResizeObserver(maybe_grow);
		if (scroller) ro.observe(scroller);
		// The debounce's tail must not die with the page: a close, a reload
		// or a phone's app-switch flushes the pending question now, and
		// `keepalive` lets the write outlive the document (the audit's item
		// 3 — a close inside the 800 ms window used to lose the tail).
		const bye = () => flush_patch({ keepalive: true });
		addEventListener("pagehide", bye);
		return () => removeEventListener("pagehide", bye);
	});
	onDestroy(() => {
		ro?.disconnect();
		stop_adopt();
		ask_settling.cancel();
		clearTimeout(ask_timer);
		flush_patch();
	});

	// ── the head — one quiet line saying the narrowing, and the count ───
	// The rule is `rail.js`'s `head_parts`/`head_text` (pure, pinned by
	// `rail.test.js`), and `dirty` is the very comparison the persistence
	// loop makes: the head can never call a question saved that the PATCH
	// hasn't written, nor the other way round. This is
	// K1 of `docs/ui/plan.md` §Owed closed by construction — the home view
	// is an ordinary view now, with a record to compare against, so it says
	// "narrowed — not saved" like any other (it used to be unreachable for
	// the Library). The split keeps the count its own element: while the
	// sweep settles it is a `…` that pulses (`.count.pulse`), and a pure
	// wait owes no sentence at all (`settling_line`).
	$: dirty = !!view && (!!question.q || asked_shape(question) !== saved_shape(view));
	// `swept.excluded` is the question-matching records `fence.out` kept
	// back — the head says them beside the count rather than calling the
	// held set "everything" (rail.js's own clause). A settling sweep's held
	// set is a superset, so the count is handed in as `null` and the line
	// reads `…` (`rail.js`'s `head_parts` says the same). `snap.arriving` is
	// the box's own count of records still crossing — a member of no view
	// yet (`docs/room.md` §2) — so the head says it beside the count too:
	// the box's number, not the sweep's, and it prints beside a settling
	// `…`.
	$: head_parts_r = head_parts(
		view,
		question,
		settling.length ? null : ordered_ids.length,
		dirty,
		swept?.excluded ?? 0,
		snap?.arriving,
	);
	$: head_line = head_text(head_parts_r);
	/** The second quiet line: the box's own sentence when the sweep isn't a
	 * pure wait — a refusal, or a clause that can't be read — and `""`
	 * while it is one (`rail.js`'s `settling_line`; the count's `…` is the
	 * wait's carrier, so a sentence would be words over a thing already
	 * said). */
	$: settling_sentence = settling_line(settling, swept?.why);
	/** What the phone's field bar wears when `head_line` is empty — the
	 * untouched `+` scratch, the one question the room says nothing above
	 * the grid about. `rail.js`'s own `count_line`, so the two heads can't
	 * drift. */
	$: blank_line = count_line({
		sweep: swept,
		snap,
		offer: offer_r,
		blank: !question.q && is_blank_membership(question.membership),
	});
	/** The library's one retry (K2): the pull, and the listing the bare
	 * route waits on — one button, both doors. */
	function retry_room() {
		pull_snapshot({ by: "person" });
		db.maybe_request_views();
	}
	/** The second quiet line: what the shape on the picker isn't doing —
	 * a layout that degrades has to say so (`views.js`'s `layout_notice`,
	 * the same honesty as a count we couldn't get). `tree` is the one
	 * shape this screen really draws, in the field below, so its "a list
	 * can't draw a tree" apology would be a lie here.
	 *
	 * Both splits say it. Browse renders it as a head line here; the
	 * build split has no head lines, so the same sentence goes down to
	 * the field's own head (`Field.svelte`'s `layout_note`, beside
	 * `treeless`) — the field draws flat-or-tree by its own toggle, so
	 * every grouping shape is flat there and has to admit it. */
	$: layout_line =
		question.layout === "tree"
			? ""
			: layout_notice(layout_wire(question.layout, question.group), snap?.marks);
	$: narrowed = !!question.q || !is_blank_membership(question.membership);

	// ── selection, upload, album, delete — All's verbs, ported whole ────
	let selected;
	$: if (field_mode && selected) selected = undefined;

	function add_media() {
		const drops = picked(this.files);
		// Reset so picking the same file(s) again re-fires `change`
		this.value = "";
		land_drops(drops);
	}
	let file_input;
	function on_add() {
		file_input?.click();
	}
	/** A selection becomes an album — same island, so `navigate` is fine
	 * here (the cross-island rule is about links).
	 *
	 * There is no name to rename in place yet, so this is the room's one
	 * dialog that has to ask for words: `Modal`'s own shape, a field that
	 * opens focused with the default whole (a native prompt's manners), and
	 * Enter/Esc/Cancel — the last `prompt()` in `web/` was K17's. */
	let naming = null;
	function on_album() {
		if (!selected?.length) return;
		naming = { name: ALBUM_FALLBACK };
	}
	/** The field opens focused, its default selected, so typing replaces it. */
	const name_focus = (node) => {
		node.focus();
		node.select();
	};
	async function name_album() {
		const asked = naming;
		naming = null;
		if (!asked || !selected?.length) return;
		try {
			const ids = selected;
			// An empty field still makes an album: `build_album`'s own
			// fallback is the name the field opened with.
			const aid = await create_album(asked.name, ids);
			// An act of curation warms its members quietly (docs/kurji.md).
			Promise.resolve(actions.media.warm_many(ids)).then(() => pull_snapshot());
			selected = undefined;
			navigate(at(album_path(aid)));
		} catch {
			notifications.addError("Couldn't make the album.");
		}
	}

	/** The delete dialog's ask, once the conscience answers: `{ids, claims}`. */
	let deleting;
	async function on_remove() {
		if (!selected?.length) return;
		const ids = selected;
		// Ask who still uses these before anything goes. Quietly — and if
		// the question itself fails, the dialog just asks plain.
		let claims;
		try {
			const shape = delete_shape(ids, await actions.media.refs_many(ids));
			if (shape.claimed)
				claims = {
					claimed: shape.claimed,
					titles: await Promise.all(
						shape.named.map((cid) => actions.media.note_title(cid)),
					),
					more: shape.more,
				};
		} catch {}
		deleting = { ids, claims };
	}
	function confirm_remove() {
		vt_wanted = true;
		Promise.resolve(actions.media.remove_many(deleting.ids)).then(() => pull_snapshot());
		selected = undefined;
		deleting = undefined;
	}

	function on_click(fact) {
		if (selected) {
			if (selected.includes(fact.id)) selected = selected.filter((x) => x !== fact.id);
			else selected = [...selected, fact.id];
		} else open_media(fact.id);
	}

	/** The web's drag-out — a saved view's fence `out` verb on the cell. */
	const take_out = (mid) => do_fence("out", mid);

	// ── the cells — All's two kinds, one per wing ───────────────────────
	// A record whose picture is its own poster (the counter, and every
	// recording — `lens.js`'s `poster_cell`) has pre-warmed derives: the
	// gallery's Media cell. The attic wing renders the machines' thumb door
	// by content hash, with the glyph when there's no thumb to have
	// (All :746–759).
	/** What each picture's ask last said, by content hash (`Thumb`
	 * dispatches the transitions — a handful a second, never per frame). The
	 * cell's own classes and its label read it; nothing here is per-frame. */
	let thumb_said = new Map();
	const said_of = (b3) => thumb_said.get(b3);
	/** Arriving: the door said `202` (or the wait outlasted a beat). The
	 * cell's sweep is the claim; "none" is silence and the terminal states
	 * are tone (`docs/ui/plan.md`). */
	const thumb_coming = (b3) => {
		const s = said_of(b3);
		return s === "deriving" || s === "waiting";
	};
	function on_thumb_state(event) {
		const { b3, said } = event.detail;
		if (thumb_said.get(b3) === said) return;
		thumb_said = new Map(thumb_said).set(b3, said);
	}
	/** What assistive tech hears about this cell's picture — the state, said
	 * deliberately (`Near`'s `said`), never the browser's fallback to the
	 * file's name. */
	function picture_said(fact) {
		if (!fact?.b3) return "";
		switch (said_of(fact.b3)) {
			case "ready":
				return `Preview of ${fact_label(fact)}`;
			case "none":
				return "No preview for this file";
			case "gone":
				return THUMB_GONE;
			case "failed":
				return "The preview couldn't be loaded";
			default:
				return "A preview is being derived";
		}
	}
	/** The cell's shape off the fact's own w/h — `aspect_of`'s clamps,
	 * read from the snapshot instead of the probe. */
	function ar_of(fact) {
		if (fact.kind === "audio") return AR_MAX;
		const w = fact.w;
		const h = fact.h;
		if (!(w > 0 && h > 0)) return fact.kind === "document" ? AR_MIN : 1;
		return Math.min(AR_MAX, Math.max(AR_MIN, w / h));
	}

	// ── drop-to-fence (ViewPage's semantics, saved view only) ───────────
	let dragging = 0;
	function dragenter(ev) {
		if (!view) return; // the `+` scratch: the island's body-drop uploads
		if (ev.dataTransfer?.types?.includes("Files")) {
			ev.stopPropagation();
			dragging++;
		}
	}
	function dragleave(ev) {
		if (!view) return;
		ev.stopPropagation();
		if (dragging > 0) dragging--;
	}
	function dragover(ev) {
		if (!view) return;
		ev.preventDefault();
		ev.stopPropagation();
	}
	/**
	 * One batch of files into the corpus, and into this view — the whole
	 * tail the OS drop and the file picker share, one tail and not two:
	 *
	 * - the upload is **one batch** (`post_many`: one `drop_…` id,
	 *   `X-Batch` on every file, folder paths kept), registered as this
	 *   page's own before it starts, so the upload card narrates it and the
	 *   ingest run card leaves it alone (`ingest.js`'s `is_own_drop`,
	 *   `docs/ingest_status.md` §4 — one arrival, one voice);
	 * - the ids that landed fence into this view in **one** call — the door
	 *   takes a list, and its refusals fold into **one** sentence (`fence_line`)
	 *   that names a landed majority against the whole, never a silent no-op;
	 * - a drop-in is a told (`docs/kurji.md`, “the fence”), so the marks are
	 *   re-read: the sweep holds the file through the question's own marks,
	 *   and the pull that carries the new facts may have read them before
	 *   the told landed.
	 *
	 * With no view loaded (the `+` scratch) it is an upload and a pull, the
	 * same as the island's own body-drop — nothing to fence into.
	 */
	async function land_drops(drops) {
		if (!drops?.length) return;
		const v = view;
		const batch = drop_id();
		own_drops.add(batch);
		let results;
		try {
			results = await actions.media.post_many(drops, batch);
		} catch (e) {
			// The card counts per-file failures itself; this is the whole call
			// failing, which still owes a sentence.
			notifications.add({
				value: refusal_line("Couldn't drop those files into this view", e),
				timeout: 6000,
			});
		}
		// The fence door answers 200 even on a refusal — the refused ids fold
		// into one sentence that still says what landed.
		const ids = uploaded_ids(results);
		let landed = false;
		if (v && ids.length) {
			try {
				const result = await fence_view(v.id, { in: ids });
				landed = true;
				const folded = fence_line(ids.length, fence_refusals(result));
				if (folded) notifications.add({ value: folded, timeout: 6000 });
			} catch (e) {
				notifications.add({
					value: refusal_line("Couldn't drop those files into this view", e),
					timeout: 6000,
				});
			}
		}
		if (view?.id !== v?.id) return;
		// A drop-in is a told (`docs/kurji.md`, “the fence”): the sweep holds
		// the file through the question's own marks, and the pull that carries
		// the new facts may have read them before the told landed — re-read
		// them here, past the pull's latch, so the next sweep already sees what
		// the fence said.
		if (landed) snap$.set(await refresh_marks());
		// The fence changed under the sweep — fresh record, fresh edge.
		const fresh = v && (await get_view(v.id, { count: false }).catch(() => null));
		if (fresh && view?.id === v.id) view = fresh;
		pull_snapshot();
		load_edge();
	}

	/**
	 * A dropped file or folder — the dropzone's own reader, then the one
	 * tail both doors share (`land_drops`). Two separate honesties, as
	 * before: a file that can't be fenced here still lands in the corpus,
	 * and says so.
	 */
	async function drop(ev) {
		if (!view) return;
		ev.preventDefault();
		ev.stopPropagation(); // this view's dropzone, not the library's
		dragging = 0;
		let drops;
		try {
			drops = await drops_from_data_transfer(ev.dataTransfer);
		} catch {
			notifications.add({ value: "Couldn't read that folder.", timeout: 5000 });
			return;
		}
		await land_drops(drops);
	}

	/**
	 * **A paste into the library** — the same tail a drop takes
	 * (`land_drops`), through the household rule (`common/clipboard.js`). The
	 * file-manager copy that used to do nothing at all is the leg this adds:
	 * the shell reads the paths (`@stores/bridge`'s `read_path`; a browser
	 * page has no such power, and the rule says so once — never the island's
	 * old silence).
	 *
	 * Nothing fences a paste that no view asked for: the `+` scratch is an
	 * upload and a pull, exactly as a drop there is. What a paste *is* is
	 * `./paste.js`'s rule (this screen refines the household one: words have no
	 * home in a library, so they are **said** rather than swallowed) and this is
	 * only the router — a notice, or the one ingest tail. A field's own paste is
	 * never touched, because that paste is the person typing.
	 *
	 * **It is heard on the window, not on the plate.** A `paste` is dispatched
	 * at the *focused* element, so with nothing focused in the room it lands on
	 * `document.body` and never travels down to a listener on `.main` — the
	 * file-manager copy this leg adds was exactly that silence. A chat's
	 * composer can hang its own reader on its textarea (always focused); a
	 * library has no focusable tile, so the window is where the event lands.
	 * The field guard above is what keeps a field's paste the person's.
	 */
	async function paste(ev) {
		if (ev.target?.closest?.("input, textarea, [contenteditable]")) return;
		const call = pasted({
			clip: read_clipboard(ev.clipboardData),
			can_read_paths: !!read_path,
		});
		if (!call) return;
		ev.preventDefault();
		if (call.action === "words" || call.action === "insert")
			return notifications.add({ value: NOTICE.words_no_home, timeout: 5000 });
		if (call.action === "say")
			return notifications.add({ value: NOTICE[call.why], timeout: 5000 });
		if (call.paths.length) {
			const { files, said } = await read_pasted(call.paths, read_path);
			if (said) notifications.addError(said);
			if (!files.length) return;
			return land_drops(files.map((file) => ({ file, path: "" })));
		}
		await land_drops([...call.files].map((file) => ({ file, path: "" })));
	}
</script>

<svelte:window on:paste={paste} />

<input
	bind:this={file_input}
	on:change={add_media}
	type="file"
	style="display:none;"
	multiple
/>

<div
	class="main"
	class:build
	bind:this={scroller}
	on:scroll={on_scroll}
	on:drop={drop}
	on:dragover={dragover}
	on:dragenter={dragenter}
	on:dragleave={dragleave}
>
	<div class="toolbar serration-pad">
		<!-- The tabs ARE the views (docs/room.md §1) — the same bar Albums
		     and the Attic wear. Tapping the active tab's name goes home
		     within the room; the ✎ toggles the rail. -->
		<Tabs room="room" on_home={home} loaded={view} />
	</div>

	{#if gone}
		<div class="tip fc">
			<span>This view is gone — it may have been deleted.</span>
		</div>
	{:else if load_offline}
		<!-- The box isn't there: one sentence, no retry (there is nothing to
		     retry against until a box answers). -->
		<Offline />
	{:else if load_refused}
		<!-- K1: the read failed, the view didn't. Only the door's own 404
		     may say "gone" (`load_state`); anything else — a paced door, a
		     5xx, a transport failure — says the view is still there, and
		     offers the one retry that can prove it. -->
		<div class="tip fc">
			<span>{load_refused}</span>
			<button on:click={() => route_id && load_view(route_id, { by: "person" })}>Try again</button>
		</div>
	{:else if route_id && !view}
		<div class="scroll-hint"><Loading size="48px" /></div>
	{:else if home_pending || !snap}
		<!-- K2: the library's own pull — and the bare route's own wait for
		     the listing that names the home view. While either is out the
		     spinner is honest; when a pull ends with nothing to show it says
		     so — a wordless spinner was the session, once. -->
		{#if $pull$.state === "failed"}
			<div class="tip fc">
				{#if $pull$.offline}
					<Offline />
				{:else}
					<span>{$pull$.err}</span>
					<button on:click={() => retry_room()}>Try again</button>
				{/if}
			</div>
		{:else}
			<div class="scroll-hint"><Loading size="48px" /></div>
		{/if}
	{:else if build}
		<!-- Build: the dense measured field beside the rail. The container
		     is the room's; the panes' insides are their own. -->
		<div class="split" class:phone-field={phone_field}>
			<div class="gridwrap">
				<Field
					{snap}
					ids={ids}
					total={ids.length}
					{question}
					{lens}
					{paint}
					strength={swept?.strength}
					{settling}
					why={swept?.why ?? {}}
					layout_note={layout_line}
					on_open={open_media}
					on_clear={clear_question}
				/>
			</div>
			<div class="drawer">
				<Rail
					{question}
					sweep={swept}
					offer={offer_r}
					{snap}
					{view}
					{saving}
					{edge}
					on_change={(q) => question$.set(q)}
					on_save={save_name}
					on_lens={(l) => (lens = l)}
					on_paint={(p) => (paint = chip_paint(p))}
					on_fence={do_fence}
					on_close={() => rail_open$.set(false)}
					on_field={field_pose}
				/>
			</div>
			{#if phone_field}
				<!-- The field pose's own bar: the room's head line (the sentence
				     and the count, the same words the browse split shows) and
				     the way back to the strips. A thumb target, not a label. -->
				<button class="field-bar" on:click={strips_pose} title="Back to the strips">
					<span class="fb-line">{head_line || blank_line}</span>
					<span class="fb-go">strips ▴</span>
				</button>
			{/if}
		</div>
	{:else}
		<!-- The three head lines are the grid's first row, and the band they
		     sit in is the shell's parked gear's — so they clear it together,
		     as one `.notch-clear` block (the notch discipline,
		     docs/ui/chrome.md). Not the class on each line: Svelte scopes
		     `.quiet-line` to two classes (`.quiet-line.svelte-xyz`), so its
		     own `margin: 6px 4px 2px` shorthand would beat `.notch-clear`'s
		     one-class rule and every line would keep starting at 4px, under
		     the gear. Only these lines move — the cells below stay
		     full-bleed, and a standalone door (no machine, so no vars) sees
		     the class as the no-op it is. -->
		{#if head_parts_r.said || layout_line || settling_sentence}
			<div class="head-lines notch-clear">
				{#if head_parts_r.said}
					<!-- The count is its own element so a settling sweep's `…` can
					     pulse — the wait's carrier, no sentence owed (`rail.js`'s
					     `head_parts`, `settling_line`); the box's own crossing
					     count follows the fence's clause, settling or not. -->
					<p class="quiet-line head-line">
						<span class="head-said">{head_parts_r.said} · <span class="count" class:pulse={settling.length}>{head_parts_r.n}</span>{head_parts_r.kept_out}{head_parts_r.crossing}</span>
						<!-- The shelf's own door (`docs/room.md` §1): the room shows one
						     question; the shelf is where every view is renamed or deleted.
						     A quiet link on the head line, never a tab in the bar —
						     `Tabs.svelte` is only the tabs. -->
						<Link class="shelf-link" to={at(VIEWS_PATH)} title="Every view — rename or delete one">views</Link>
					</p>
				{/if}
				{#if layout_line}
					<p class="quiet-line">{layout_line}</p>
				{/if}
				{#if settling_sentence}
					<!-- Waiting and failed must not read alike: while every reason
					     is a wait the line is silent (the count's `…` pulses in
					     its place — `rail.js`'s `settling_line`), and where the box
					     refused (or a clause can't be read) this is the box's own
					     sentence, verbatim. -->
					<p class="quiet-line" transition:slide={{ duration: 150 }}>
						{settling_sentence}
					</p>
				{/if}
			</div>
		{/if}
		{#if question.layout === "tree"}
			<!-- The tree is the field's own branch, browse or build. -->
			<Field
				{snap}
				ids={ids}
				total={ids.length}
				{question}
				{lens}
				{paint}
				strength={swept?.strength}
				{settling}
				why={swept?.why ?? {}}
				on_open={open_media}
				on_clear={clear_question}
			/>
		{:else if !ordered_ids.length}
			{#if view}
				<!-- The card's furniture carries the invitation — its dashed
				     drop-zone and its plus already say *add*, so the sentence
				     and the folder glyph would only repeat them. The
				     refusal-shaped empties below keep their words: a card
				     cannot draw "no results". -->
				<Empty drag={true} {on_add} />
			{:else if question.q}
				<div class="scroll-hint">No results for "{question.q}".</div>
			{:else if narrowed}
				<Empty title="Nothing matches this question — loosen it a little." emoji="🗂️" />
			{:else}
				<Empty title="No media yet" emoji="🌱" drag={true} {on_add} />
			{/if}
		{:else}
			<!-- Justified rows: each cell's width is its aspect ratio × the
			     row height, one scale factor per row (All's flow, ported).
			     `data-vt` is the cell's identity across a swap. The inline
			     `padding-top` is the window's head: the rows that scrolled
			     out of the top, as exactly their own height, so every cell
			     below keeps its y (`recycle_flow`). -->
			<div class="flow" bind:this={flow_el} style="padding-top: {flow_win.head}px">
				{#each items_r as item, i (item.key)}
					<div
						style={item.fact
							? `--ar: ${ar_of(item.fact)}; --kh: ${KIND_HUE[item.fact.kind] ?? KIND_HUE.other}`
							: ""}
						data-vt={vt_name(item.key)}
						in:cell_in
						class:head={!item.fact}
						class:element={item.fact}
						class:clickable={item.fact && !selected}
						class:selected={item.fact && selected?.includes(item.fact.id)}
						class:selectable={item.fact &&
							selected &&
							!selected.includes(item.fact.id)}
						class:thumb-coming={item.fact && thumb_coming(item.fact.b3)}
						class:thumb-gone={item.fact && said_of(item.fact.b3) === "gone"}
						class:thumb-failed={item.fact && said_of(item.fact.b3) === "failed"}
						title={item.fact ? fact_title(item.fact, bytes_to_pretty) : undefined}
						on:click={() => item.fact && on_click(item.fact)}
					>
						{#if item.month}
							<h2 class="month-h">{item.month}</h2>
						{:else if item.day}
							<h3 class="day-h">{item.day}</h3>
						{:else}
							<!-- The member's own tile, always underneath: the kind's
							     glyph, or the name's extension when the kind has no
							     glyph of its own, on the kind's own quiet ground. A
							     picture lands on top of it; a cell whose picture is
							     late wears `deriving…` over it (`Media`, FEEL-2) — and a
							     cell whose picture has not been asked for yet (it is not
							     near the viewport, `Near`) is simply itself. -->
							{#if item.fact.kind !== "other"}
								<span class="own" aria-hidden="true">
									{KIND_GLYPH[item.fact.kind] ?? KIND_GLYPH.other}
								</span>
							{:else}
								<span class="own own-ext" aria-hidden="true">
									{ext_word(item.fact.name) || "file"}
								</span>
							{/if}
							{#if poster_cell(item.fact)}
								<!-- The counter wing: pre-warmed derives, an honest
								     srcset (sizes ≈ the cell's real width). The ask waits
								     until the cell is near the box — its own observer, or the
								     band the flow computes over the scroller (`eager`) — so
								     one open asks for the screens around it, not the slice's. -->
								<Near eager={i >= eager.lo && i < eager.hi}>
									<Media
										media={media_of(item.fact)}
										query={poster_q(media_of(item.fact))}
										sizes={cell_sizes(ar_of(item.fact))}
										grid
									/>
								</Near>
							{:else if item.fact.b3 && item.fact.kind !== "audio"}
								<!-- The attic wing: the machines' thumb door by content
								     hash, asked for when the cell comes near — and asked *by
								     `Thumb`*, from the cell's own box, so a cold look is
								     queued (`202`) and says so with a sweep, never with
								     the browser's torn glyph or its alt. A real `204`
								     is the still glyph (the door has nothing for this
								     kind); a `404` dims the cell. -->
								<Near said={picture_said(item.fact)} eager={i >= eager.lo && i < eager.hi} let:box>
									<Thumb {box} b3={item.fact.b3} on:state={on_thumb_state} />
								</Near>
							{:else}
								<span
									class="t-name"
									class:t-unnamed={!item.fact.name}
									title={fact_title(item.fact, bytes_to_pretty)}
									>{fact_label(item.fact)}</span
								>
							{/if}
						{/if}
					</div>
				{/each}
			</div>
			{#if more_left > 0}
				<!-- Nothing is fetching here: the extra items are already in
				     hand and `maybe_grow` widens the render window as the
				     scroller nears the bottom — so a spinner would be a lie.
				     The soft foot fade does the work instead: it softens the
				     half-visible row at the fold, static, no words. -->
				<div class="foot-fade" aria-hidden="true"></div>
			{/if}
		{/if}
	{/if}
</div>

{#if !field_mode}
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
{/if}

{#if naming}
	<!-- The album's name, asked in the room rather than by a browser
	     dialog: a field with the default whole, Enter makes it, Esc or
	     Cancel keeps the selection (K17 — the last `prompt()` in `web/`). -->
	<Modal on_close={() => (naming = null)}>
		<form class="album-ask" on:submit|preventDefault={name_album}>
			<label>
				<span>Album name</span>
				<input bind:value={naming.name} use:name_focus autocomplete="off" />
			</label>
			<div class="actions">
				<button type="button" on:click={() => (naming = null)}>Cancel</button>
				<button type="submit">Make it</button>
			</div>
		</form>
	</Modal>
{/if}

{#if deleting}
	<ConfirmDelete
		count={deleting.ids.length}
		claims={deleting.claims}
		on_delete={confirm_remove}
		on_keep={() => (deleting = undefined)}
	/>
{/if}

{#if dragging}
	<div class="drop-overlay">Drop to add to “{view?.name}” 📥</div>
{/if}

<style>
	.main {
		position: absolute;
		inset: 0;
		overflow: auto;
	}
	/* Build mode: the panes scroll, the room doesn't (ViewBuilder's own
	   two-pane shape). */
	.main.build {
		display: flex;
		flex-direction: column;
		overflow: hidden;
	}
	.toolbar {
		position: sticky;
		top: 0;
		/* The ladder's furniture (`--z-furniture`, `water.css`): a row that
		   stands over the pane's own scroll. */
		z-index: var(--z-furniture);
		background: var(--background-body);
		/* The notch discipline (docs/ui/chrome.md): `.serration-pad` owns
		   the top, so only the bottom is ours to set — and it is 0: the
		   active tab's underline is a segment of this border, not a line
		   floating 4px above it. */
		padding-bottom: 0;
		border-bottom: 1px solid var(--border);
	}
	.quiet-line {
		margin: 6px 4px 2px;
		font-size: 0.85em;
		color: var(--text-muted);
	}
	/* The head line's own door to the shelf (`docs/room.md` §1): the room
	   shows one question, the shelf is where every view is renamed or
	   deleted. Quiet, pinned right, never a tab in the bar. */
	.head-line {
		display: flex;
		align-items: baseline;
		gap: 0.5em;
	}
	.head-said {
		min-width: 0;
	}
	.head-line :global(a.shelf-link) {
		flex: none;
		margin-left: auto;
		color: var(--text-muted);
		text-decoration: none;
	}
	.head-line :global(a.shelf-link:hover) {
		color: var(--text-bright);
	}
	/* A settling count's `…` pulses: the wait's carrier, so no sentence is
	   owed (`rail.js`'s `settling_line`). The grid wave's own reduced-motion
	   refusal — the `…` still sits there, it just doesn't move. */
	.count.pulse {
		animation: count-pulse 1.4s ease-in-out infinite;
	}
	@keyframes count-pulse {
		50% {
			opacity: 0.3;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.count.pulse {
			animation: none;
		}
	}

	/* ── build: the field and the rail, two panes ─────────────────────── */
	.split {
		flex: 1 1 auto;
		display: grid;
		grid-template-columns: minmax(0, 1fr) clamp(18.5em, 23vw, 21em);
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
		/* no padding of its own: the rail already keeps 0.2em for its
		   scrollbar, and the second copy was 3.2px of dead air on the right
		   edge of every strip */
	}
	/* A sheet narrower than 56em: **two full-screen poses, not one squeezed
	   split** (`docs/room.md` §1/§4). The rail takes the whole area below
	   the toolbar (390px wide, not a 296px column), the field takes it when
	   `phone_field` says so, and neither sacrifices its height to the
	   other — the old shape reserved 46vh of grid under a 44vh sheet. */
	@media (max-width: 56em) {
		.split {
			grid-template-columns: minmax(0, 1fr);
			position: relative;
		}
		.gridwrap {
			padding-bottom: 0;
		}
		/* The rail's pose covers the sheet, so the field is not *shown* — and
		   a box with no layout is a cell `Near` never sees, so it asks for no
		   pictures until the ▤ brings it on screen. (The pane is opaque; the
		   field used to render a full screen of pictures behind it.) */
		.split:not(.phone-field) .gridwrap {
			display: none;
		}
		.drawer {
			position: absolute;
			inset: 0;
			background: var(--background-body);
			/* The shell's gear owns the island's top-left corner — 40 x 128.2px
			   at 390 (`--gear-notch-w` / `--gear-notch-h`, `Machine.svelte`'s
			   `notch()`) — and the pane starts *below the toolbar*, which eats
			   93.9 of those 128.2. Only the head reaches into what is left of
			   that band, and it pays there: `Rail.svelte` pads it left by the
			   notch's width on this sheet. The first row that spans the full
			   width is the Words section, 111.7px below the gear's bottom edge
			   (measured 2026-09-22, 390x844) — so the pane owes the corner
			   nothing at its top. It used to pay `--gear-notch-h` here anyway:
			   128.2px of dead air over the head (its first row's top 231.7 ->
			   103.5). The pane's ground still covers the sheet; only its
			   content moves. */
			padding: 0.6em;
			/* A sheet over the field (`--z-sheet`, `water.css`): a panel that
			   covers part of the island and holds its own surface. */
			z-index: var(--z-sheet);
		}
		.split.phone-field .drawer {
			display: none;
		}
		/* the bar's own height, so the last cells scroll clear of it */
		.split.phone-field .gridwrap {
			padding-bottom: 2.6em;
		}
	}

	/* The field pose's one-line bar: what the room is showing, and the way
	   back to the strips. Fixed to the split's foot, where a thumb is. */
	.field-bar {
		display: none;
	}
	@media (max-width: 56em) {
		.field-bar {
			position: absolute;
			left: 0;
			right: 0;
			bottom: 0;
			/* The ladder's furniture (`--z-furniture`, `water.css`): the bar
			   stands over the field's own grid, under the drawer it opens. */
			z-index: var(--z-furniture);
			display: flex;
			align-items: center;
			gap: 0.6em;
			width: 100%;
			margin: 0;
			padding: 0.5em 0.7em;
			border: none;
			border-top: 1px solid var(--border);
			border-radius: 0;
			background: var(--background-body);
			color: var(--text-muted);
			font: inherit;
			font-size: 0.85em;
			line-height: 1.2;
			text-align: left;
			cursor: pointer;
		}
		.fb-line {
			flex: 1;
			min-width: 0;
			overflow: hidden;
			text-overflow: ellipsis;
			white-space: nowrap;
		}
		.fb-go {
			flex: none;
			color: var(--text-bright);
			font-weight: bold;
		}
	}

	/* ── browse: All's justified flow, ported ─────────────────────────── */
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
	/* The last row keeps its natural size instead of ballooning to fill. */
	.flow::after {
		content: "";
		flex-grow: 1e4;
	}
	/* Headers live *in* the flow, spanning it — one container keeps every
	   cell's identity across a swap (see `make_items`) */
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
	}
	/* The browse foot's soft fade, when the render window has rows left to
	   grow into (`more_left`). Nothing is fetching — the items are in hand
	   and `maybe_grow` widens the window as the scroller nears the bottom —
	   so the half-visible row at the fold is softened by the page's own
	   ground rather than told to scroll. Static, so nothing to gate on
	   reduced motion. */
	.foot-fade {
		position: sticky;
		bottom: 0;
		height: 3.5em;
		margin-top: -3.5em;
		pointer-events: none;
		background: linear-gradient(to bottom, transparent, var(--background));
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
		/* Skip layout/paint/style for off-screen cells — safe, the box
		   size is fully determined by aspect-ratio + flex-basis; view
		   transitions only name near-viewport cells (All's own notes). */
		content-visibility: auto;
		contain-intrinsic-size: calc(var(--ar, 1) * var(--row-h)) var(--row-h);
		/* A sparse line must not justify into a monster (All's cap). */
		max-width: calc(var(--ar, 1) * var(--row-h) * 1.3);
		transition: transform 0.15s;
	}
	/* A picked cell steps back a touch — "in the basket". */
	.element.selected {
		transform: scale(0.94);
		border-radius: 8px;
	}
	/* Attic-wing cells draw through `Thumb.svelte` — the picture lands there
	   from the bytes the probe fetched, never from an `<img src>` of its
	   own. */
	/* ── the picture's own states, painted by the cell it already has ─────
	   Form carries the meaning; words are for what a person must read
	   (`docs/ui/plan.md`) — a grid cell buys no wrapper, no `<svg>`, no
	   text node for its state. The arrival sweep and the terminal veils are
	   the near wrapper's pseudo-elements (`Thumb` dispatches the state), and
	   only a cell the observer has actually asked (`Near`'s `.ask`) wears
	   them: a cell outside the near window is a static glyph, and the sweep
	   animates `transform` alone (compositor-only, never width/height/filter,
	   never style recalc). */
	.thumb-coming :global(.near.ask)::before {
		content: "";
		position: absolute;
		inset: 0;
		color: var(--text-muted);
		background: linear-gradient(
			105deg,
			transparent 30%,
			currentColor 50%,
			transparent 70%
		);
		opacity: 0.18;
		transform: translateX(-100%);
		animation: sweep 1.6s ease-in-out infinite;
	}
	/* Terminal is tone, not motion: a `204` is the glyph *still* (nothing
	   here — silence is the claim), a `404` empties the cell, a refusal
	   shades it without claiming the file is gone. */
	.thumb-gone :global(.near.ask)::after,
	.thumb-failed :global(.near.ask)::after {
		content: "";
		position: absolute;
		inset: 0;
		background: var(--background);
	}
	.thumb-gone :global(.near.ask)::after {
		opacity: 0.72;
	}
	.thumb-failed :global(.near.ask)::after {
		opacity: 0.45;
	}
	@keyframes sweep {
		to {
			transform: translateX(100%);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.thumb-coming :global(.near.ask)::before {
			animation: none;
			opacity: 0;
		}
	}
	/* The member's own tile — every fact cell carries it, underneath
	   whatever picture is (or isn't) there: the kind's own hue, faintly,
	   and its glyph (or, for `other`, the name's extension). A cell that
	   hasn't asked yet is this and nothing more; so is a cell whose picture
	   is still being derived (`Media`'s `deriving…` sits over it). */
	.own {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		font-size: 2.2em;
		background: hsl(var(--kh, 220) 30% 45% / 0.25);
	}
	/* …but a picture that has **landed** is the cell, so the ground goes.
	   A photo or a video frame covers the cell (`Media`'s `cover`), which is
	   why this was never noticed: the tile below only showed through a
	   picture with a hole in it — a chart or a logo on a transparent ground,
	   where the kind's glyph read as a default icon stuck *inside* the
	   picture rather than as the placeholder it is. `img.shown` is the
	   latch both roads already keep (`Media`'s grid `<img>`, `Thumb`'s
	   `.look`), so nothing new has to be told to the cell. `:global`
	   because the selector has to reach *through* `:has()` into another
	   component's element — Svelte hashes every compound it can see, and
	   a hashed `img.shown` would never match `Media`'s. */
	:global(.element:has(img.shown) .own) {
		visibility: hidden;
	}
	/* the extension in the glyph's slot — a word, so it speaks quieter */
	.own-ext {
		font-size: 1em;
		letter-spacing: 0.04em;
		color: var(--text-muted);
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
	}
	/* A record nothing has filed yet says so, quietly — it is a moment in
	   an ingest, not an error to shout about. */
	.t-unnamed {
		opacity: 0.5;
		font-style: italic;
	}
	.tip {
		gap: 0.8em;
	}
	/* Only the named cells animate; the page underneath stays live (All's
	   view-transition notes, kept whole). */
	:global(:root) {
		view-transition-name: none;
	}
	/* One beat for everything: the morph and both fades end together */
	:global(::view-transition-group(*)),
	:global(::view-transition-old(*)),
	:global(::view-transition-new(*)) {
		animation-duration: 300ms;
	}
	/* The fixed buttons stay visible through a swap as groups of their own. */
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
	/* The naming dialog wears ConfirmDelete's own shape, with a field. */
	.album-ask {
		display: flex;
		flex-flow: column;
		gap: 0.6em;
	}
	.album-ask label {
		display: flex;
		flex-flow: column;
		gap: 0.35em;
	}
	.album-ask .actions {
		display: flex;
		gap: 12px;
		justify-content: flex-end;
		margin-top: 0.8em;
	}
	/* The shell's machine stands above the flying cells, live, unanimated
	   (All's notes; inert on the standalone door). */
	:global(::view-transition-group(machine)) {
		z-index: 20;
		animation: none;
	}
	:global(::view-transition-old(machine)) {
		display: none;
	}
	:global(::view-transition-new(machine)) {
		animation: none;
	}
	.drop-overlay {
		position: fixed;
		inset: 0;
		/* A drag's veil, on the ladder (`--z-veil`, `water.css`). */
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
		color: #fff;
	}
</style>
