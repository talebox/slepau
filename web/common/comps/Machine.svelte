<script>
	/**
	 * The shell's machine: one component for every pose an island's screen has
	 * (docs/ui/chrome.md). It replaces the old pair — `Chrome.svelte` parked at
	 * the top, `Gears.svelte` mounted fresh inside the overlay — because the
	 * poses share a gear, and two components can only hand a gear over as a
	 * crossfade. Here it is **one DOM node**:
	 *
	 *   parked   the serration along the top edge and this island's gear at
	 *            the corner, with the chrome's visit/jam schedule.
	 *		opening  the gear rolls out of the corner *along the frame* — along the
	 *		         serration to the corner point, where it stands still while the
	 *		         serration fades out and the rack fades in and it scales to the
	 *		         rack's pitch, then down the overlay's rack — and lands on the
	 *		         curve's head seat, meshed at both bookends (`@utils/flight`).
	 *		         The rest of the machine enters only after the head has landed
	 *		         (`@utils/entrance`).
	 *   open     the overlay's curve, exactly as `Gears.svelte` drew it.
	 *   closing  the reverse, from wherever the gear is — the others fade out
	 *            where they stand, the head rolls home, the serration returns.
	 *   dive     a gear picked in the overlay grows to cover the screen (an
	 *            opaque disc — the island swaps behind it), then recedes into
	 *            the corner as the *new* island's parked gear. Same node,
	 *            phase-continuous throughout.
	 *   berthed  the machine *detached*: no serration, the gear a half-circle on
	 *            a border the island's takeover named (`berth`). Getting there
	 *            and back is the one road — roll out through the serration until
	 *            the gear is past the corner and nobody can see it, retract the
	 *            serration behind it, and come in through the other edge. What
	 *            crosses in between is invisible, so it costs nothing to be a
	 *            warp rather than a flight.
	 *
	 * The overlay is solved **from your gear**: the flight's landing sets the
	 * machine's phase offset (`dphi`) so the head owes nothing, and everything
	 * else — the rack's slide, the others' turns, the entrance's purchases —
	 * is priced against that offset. The trip home solves the chrome's tick
	 * count the same way, and the serration's travel wraps with it, so neither
	 * handoff can jump a tooth.
	 *
	 * One clock, as everywhere: a single rAF advances the machine's phase, the
	 * chrome's schedule, the flight, the dive and the entrance, and everything
	 * painted is a pure function of those readings.
	 *
	 *		Which edge the *launcher* happens on is `side`, and the machine moves as one
	 *		piece — column and curve. The parked *corner* is the island's own, from its
	 *		registry entry (`corner`), and is only left for every island that does not
	 *		ask (see the prop).
	 *
	 * The geometry may decline: a box the curve won't seat falls back to the
	 * old overlay (`Gears` in a stage anchored to the same edge, a crossfade),
	 * and an island that has no gear on the machine (no seat to fly to) opens as
	 * a crossfade too. Both keep the launcher working where the flight can't.
	 */
	import {
		onMount,
		onDestroy,
		afterUpdate,
		createEventDispatcher,
	} from "svelte";
	import { fade } from "svelte/transition";
	import { work$ } from "@stores/chrome";
	import { sound, toggle as sound_toggle } from "@stores/sound";
	import { teeth_of, label_of, BASE_TEETH, carried } from "@stores/registry";
	import { user_promise } from "@stores/user";
	import {
		solve_machine,
		rack_sigma,
		pitch_r,
		gear,
		seat_h,
		fit,
		TEXT_DY,
		P,
		ADD,
		DED,
		STEP,
	} from "@utils/gears";
	import {
		KNOBS as CK,
		parts,
		px,
		mu,
		start as ch_start,
		advance as ch_advance,
		pose as ch_pose,
		tick as ch_tick,
		jam as ch_jam,
		unjam as ch_unjam,
		x_drop,
		x_rest,
		x_visit,
		travel,
		seat,
	} from "@utils/chrome";
	import {
		KNOBS as ENT,
		start as ent_start,
		advance as ent_advance,
		pose as ent_pose,
		done as ent_done,
		frame_in,
	} from "@utils/entrance";
	import { CALM, calm_start, calm_step } from "@utils/calm";
	import { plate_size, draw_plate as draw_plate_into } from "@utils/plate";
	import {
		flight_path,
		rot_top,
		rot_desc,
		turns_for,
		dphi_for,
		smooth,
		ease_in_out,
		clamp01,
		lerp,
	} from "@utils/flight";
	import Frame from "./gears/Frame.svelte";
	import Rack from "./gears/Rack.svelte";
	import Grain from "./gears/Grain.svelte";
	import Gears from "./Gears.svelte";
	import Atoms from "./Atoms.svelte";
	import { DIALECTS } from "@utils/atoms";
	import { BOLD } from "@utils/news";

	/**
	 * **The sound's corner** — a transport, not a status light.
	 *
	 * `@stores/sound` owns the family's one media element; this is its in-app
	 * half (the OS's is `navigator.mediaSession`). It appears **only while
	 * something is playing**, and only in the two settled poses where the corner
	 * exists at all: parked, and berthed on a takeover's edge. Home has no chrome
	 * by decree, and the launcher's poses are the machine's own.
	 *
	 * One tap is play/pause — the human was explicit: a transport, not a status
	 * light — with the progress hairline under the mark and the title in the
	 * `title` attribute. The second affordance (the `›`) follows `item.href`
	 * when one was given: an in-shell path, so the sound keeps playing while the
	 * island swaps. It sits on the **opposite** end of the top edge from the
	 * parked gear, below the serration (so it never sits on the gear or the
	 * frame), and it is an overlay child of this layer: no island lays anything
	 * out around it (`pointer-events` is the only thing it claims). A berth on
	 * the top edge moves it to the other end, because the detached gear is the
	 * one thing it may not cover.
	 */
	$: progress =
		$sound.duration > 0
			? Math.max(0, Math.min(100, ($sound.position / $sound.duration) * 100))
			: 0;
	$: transport =
		!!$sound.src && $sound.playing && (mode === "parked" || mode === "berthed");
	/** The side opposite this island's gear, unless a top-edge berth is already
	 *  there — then the other end. */
	$: transport_side = (() => {
		let side = entry?.corner === "right" ? "left" : "right";
		if (mode === "berthed" && berth?.edge === "top") {
			const end = berth.align === "end" ? "right" : berth.align === "start" ? "left" : null;
			if ((end ?? side) === side) side = side === "left" ? "right" : "left";
		}
		return side;
	})();

	/** the island this screen is — the registry's entry */
	export let entry = null;
	/** the shell's wish: launcher open. The component owes it a transition. */
	export let open = false;
	/** name → relative gear size, as `Gears` takes it */
	export let sizes = {};
	/** where the frame goes — home */
	export let frame_href = null;
	/** the household, on the serration: "ok" | "warn" | "bad" */
	export let safety = "ok";
	/**
	 * The family this screen belongs to, by its spoken name (`losab_badub`) —
	 * null in a plain browser. The machine
	 * is the one status surface (docs/ui/chrome.md), so the name rides it: the
	 * parked gear's hover title, with the island's own name beside it.
	 */
	export let family = null;
	/** the shell is standing in home — the machine is dormant, its only job here
	 * is to catch a gear clicked in the hero and dive it to another island. */
	export let home = false;
	/**
	 * The islands with something to say, by name (`@utils/news`): a gear named
	 * here is drawn **bold** — the parked corner crescent, and the launcher's
	 * own gears when the rack is out. The shell reads it from whichever island
	 * already holds the fact (tavla's `unread`, the box's own) and hands the
	 * names down. Not `news()` further down, which is the *chrome's* news —
	 * the tick counts this gear pays visits for (`Chrome.svelte`'s verbatim).
	 */
	export let says = [];
	/**
	 * Where a takeover says the machine may stand while it owns the screen —
	 * `{ edge, align }`, or `null` for "stay home" (`berth$`, `@stores/chrome`).
	 *
	 * The island's takeovers write it, because only they know which corner of
	 * their own surface is bare. An entry with no `edge` is a takeover that wants
	 * the machine off the screen; anything else is a border and an end of it,
	 * where the gear lives as a detached crescent — still ticking, which is the
	 * whole reason it is not simply hidden.
	 */
	export let berth = null;
	/**
	 * Which edge the overlay's rack stands on: "left" — the mirror, where the
	 * rack runs up the left edge and the curve climbs to the top-right
	 * (`solve_curve`'s `side`) — or "right", the thumb's edge. "left" is the
	 * shipped default: `Shell.svelte` passes it unless `localStorage` names the
	 * runner-up. (This declaration used to say "right" while the shell shipped
	 * "left" — docs/ui/plan.md §Owed, SHELL-12.)
	 *
	 * **The parked corner is not this prop's.** It follows the island's own
	 * registry entry (`corner`), because it is a fact about the island's layout
	 * and not about the launcher: the decree names the corner the registry asks
	 * for, and only tavla asks for the right — its drawer owns the left edge and
	 * cannot share it with a crescent (docs/ui/chrome.md, "the notch
	 * discipline"). A mirror that relocated the one affordance every island
	 * shows all day would be a different product, not a second pose. So the gear
	 * parks in its island's corner, rolls along the serration to where the rack's
	 * descent line is, and goes down.
	 *
	 * What *does* change is which way the gear rolls along the serration
	 * (towards the left edge or the right) and which way it turns descending
	 * the rack — geometry, not a choice. The two ends of the trip are free to
	 * disagree about sense (a right-edge rack is descended clockwise, a
	 * left-edge one counter-clockwise, and the serration rolls one way for a
	 * given direction), and the corner is where that is settled: the gear
	 * rolls to the corner point (the one place its centre can sit meshed with
	 * the serration at the y the serration demands and the rack at the x the
	 * rack demands), stands still, and the two racks cross-fade under it while
	 * it scales to the rack's pitch — a stationary handover, not a rolling one.
	 * That is how a hand transfers a part between two counter-running surfaces,
	 * and it is a reversal you can *watch* rather than a slip you can't
	 * (`step_flight`, `flight_path`).
	 */
	export let side = "left";

	const dispatch = createEventDispatcher();
	const DUR = ENT.cycle;
	/** how fast the corner flight travels, px of path per second — clamped so
	 * a phone's short trip still reads and a desktop's long one doesn't drag.
	 * The inspection era's 600 is over: the launcher is a door, and the rack —
	 * home's way back — should be under the thumb quickly.
	 *
	 * **2400 was tried and taken back** (the owner, 2026-10-08): the trip is
	 * 1200 again, while `dur_of`'s clamp and `FADE` keep exactly what the halving
	 * (`03ceae7d`) gave them — only this number moved. */
	const SPEED = 1200;
	/** how long a mount that never announces may hold the screen, s */
	const LOST = 4;
	const frac = (x) => ((x % 1) + 1) % 1;
	const modn = (t, n) => ((t % n) + n) % n;

	// ── the box, and the curve solved into it ──
	let W = 0;
	let H = 0;
	/** first placement is a cut — same two-frame gate as `Gears.svelte` */
	let settled = false;
	$: if (W && H && !settled)
		requestAnimationFrame(() => requestAnimationFrame(() => (settled = true)));

	/** once more when the whoami lands: a member's launcher only offers the
	 * gears their claims can open (`carried`'s `requires` filter) */
	let carry = carried();
	user_promise.then(({ claims }) => (carry = carried(claims))).catch(() => {});
	$: apps = carry.map((a) => ({
		...a,
		teeth: Math.max(10, Math.min(64, Math.round(BASE_TEETH * (sizes[a.name] ?? 1)))),
	}));

	/** the mirror, as one boolean — see `side` */
	$: mirror = side === "left";
	/** the overlay column: full-bleed on a phone, an 800px column anchored to the
	 * machine's own edge on a desktop — the same cap, for the same reasons, as
	 * the old `.stage` (the rack stays at the thumb's edge; gears don't loom) */
	$: stage_w = Math.min(W || 390, 800);
	$: machine = solve_machine(apps, {
		w: stage_w,
		h: H || 780,
		layout: mirror ? "curve-inv" : "curve",
		lead: entry?.name,
	});
	$: crv = machine.pose === "curve" ? machine.sol : null;
	$: head = crv?.gears[0];
	/** px per module unit of the overlay, and where its box starts */
	$: s_map = crv ? stage_w / crv.w : 1;
	$: tx = mirror ? 0 : (W || 0) - stage_w;
	/** the island has a seat on the machine to fly to */
	$: seated = !!(crv && entry && head?.name === entry.name);

	// ── the traveler: the one gear with physical presence ──
	/**
	 * Normally this island's gear — the chrome's corner crescent and the
	 * curve's head are its two seats. During a dive it is the *picked* gear,
	 * which is the next island's; it stays the traveler through the island
	 * swap, which is the whole point.
	 */
	let traveler = null;
	const pick = (g) => ({
		name: g.name,
		teeth: g.teeth,
		label: g.label,
		hue: g.hue,
		href: g.href,
		path: g.path,
		phase: g.phase,
		turn: g.turn,
		font: g.font,
		r: g.r,
	});
	/** an island with no gear on the machine still parks one at the corner */
	const synth = (en) => {
		const n = teeth_of(en.name);
		const r = pitch_r(n);
		const label = label_of(en.name);
		return {
			name: en.name,
			teeth: n,
			label,
			hue: en.hue_offset ?? 0,
			href: en.prefix,
			path: gear(n, seat_h(n, 0), [0, 0]),
			phase: seat_h(n, 0),
			turn: (360 * STEP) / n,
			font: fit(r, label),
			r,
		};
	};
	$: sync_traveler(entry, crv, mode);
	function sync_traveler(en, c, m) {
		if (m === "home") {
			// dormant: nothing renders, nothing flies — the hero is `Gears`'s. The
			// traveler stays null so `paint` no-ops, until a dive wakes it.
			traveler = null;
			return;
		}
		if (m === "dive") return; // the dive set it, and owns it
		if (m === "cover" || m === "recede") {
			// follow the re-solve once the island has swapped: same gear, but the
			// new layout re-winds its baked phase
			if (c && c.gears[0]?.name === traveler?.name) traveler = pick(c.gears[0]);
			return;
		}
		if (!en) return;
		traveler =
			c && c.gears[0]?.name === en.name ? pick(c.gears[0]) : synth(en);
	}

	// ── the chrome's own numbers (px per mu, the serration, the schedule) ──
	$: pxmu = CK.pitch / P;
	$: p = traveler ? parts(traveler.teeth, mu(W || 800, CK)) : null;
	/** the baked-phase difference between the traveler's path (wound by the
	 * curve) and the path the chrome's seat equation assumes — degrees */
	$: dbake = traveler
		? ((traveler.phase - seat_h(traveler.teeth, 0)) * 360) / traveler.teeth
		: 0;
	$: top_o = traveler ? { pxmu, N: traveler.teeth, dbake } : null;

	/**
	 * The corner this island's gear parks in, from its registry entry — left for
	 * every island that does not ask, the right for tavla, whose drawer owns the
	 * left edge. Not `side`: that is the rack's edge (see the prop).
	 */
	$: corner_right = entry?.corner === "right";
	/**
	 * The parked seat in absolute px. The schedule's `x` is the gear's own
	 * distance from its corner, so the right corner mirrors the *placement* —
	 * and only the placement. Everything that turns stays `rot_top` of this
	 * absolute x: the roll's own rotation is what the position demands (a gear
	 * rolling into the screen from the right rolls the other way), and the tick
	 * keeps its sign, which is the one thing the app's gear always does the same
	 * way (`spin`, "the tick follows each gear's canonical spin").
	 */
	const seat_x = (x) => seat(px(x, CK), W, corner_right ? "right" : "left");

	let st = ch_start();
	let heard = null;
	/** what the islands said since last frame — `Chrome.svelte`'s, verbatim.
	 * While the launcher is up nothing consumes it, so a burst that lands
	 * mid-overlay is the visit the gear pays when it gets home. */
	function news(s) {
		const w = $work$;
		if (!heard) {
			heard = { ...w };
			return s;
		}
		const n = w.ticks - heard.ticks + (CK.remote ? w.remotes - heard.remotes : 0);
		heard = { ...w };
		if (n > 0) s = ch_tick(s, CK, n);
		if (w.jams > 0 && !s.stuck) return ch_jam(s);
		if (w.jams === 0 && s.stuck) return ch_unjam(s);
		return s;
	}

	// ── the pose machine ──
	/** "home" | "parked" | "opening" | "open" | "closing" | "dive" | "cover" |
	 *  "recede" | "leaving" | "berthed" | "homing".
	 *  Starts dormant on home so the chrome never flashes before the first
	 *  reconcile — the hero is `Gears`'s, `Machine` has nothing to show yet. */
	let mode = home ? "home" : "parked";
	/** the corner flight in… flight. `path` null = the seatless crossfade. */
	let fl = null;
	/** the dive: out, covered, receding */
	let dv = null;
	/** what the others' group opacity was when closing started — 0 if they were
	 *  invisible (mid-flight), 1 if they were on screen. The closing fade rides
	 *  this base so a mid-flight cancel doesn't flash gears that were never seen. */
	let others_base = 1;
	/** the machine's phase offset — the overlay solved *from your gear* */
	let dphi = 0;
	/** the detached trip: a list of legs and which one is running */
	let bt = null;
	/** the berth the machine is serving or on its way to — null is the serration */
	let bt_to = null;
	/** where the detached gear is, and how much serration is left: the pose
	 *  `paint` reads while the machine is off the top edge. It survives between
	 *  trips, so a berth that changes mid-flight turns around from where the eye
	 *  last saw the gear rather than jumping. */
	let dp = null;
	/** the fallback's entrance nonce, when the curve declined the box */
	let fb_open = false;
	let fb_n = 0;
	/** the traveler as last painted, client px — what a frame tap ships */
	let lead_px = null;

	// ── the one clock ──
	let svg;
	let lead_el;
	let lead_metal;
	let pip_el;
	let pip_jam;
	let pip_gap;
	let raf;
	let reduce;
	let phiu = 0;

	// ── the others' entrance, after the head lands ──
	let ent = null;
	let ent_s0 = 0;
	let ent_of = null;
	$: eposes = ent && crv ? crv.gears.map((_, i) => ent_pose(ent, i)) : null;
	// a re-solve under a roll in flight — drop it, the `Gears.svelte` rule
	$: if (ent && crv !== ent_of) ent = null;

	onMount(() => {
		reduce = window.matchMedia("(prefers-reduced-motion: reduce)");

		let last = performance.now();
		const loop = (t) => {
			// two deltas, and the difference matters: the clamped one is the
			// physics' (one stalled frame must not teleport a gear), the raw one is
			// the cover's, which is *measuring* stalled frames (`@utils/calm`).
			const real = (t - last) / 1000;
			const dt = Math.min(real, 0.1);
			last = t;
			// `document.hidden` is read per frame, never latched from the
			// visibilitychange event: Android's WebView drops the "visible again"
			// edge on resume, and a latch that misses it freezes every paint
			// while the loop keeps spinning. The property is always current.
			if (!document.hidden && svg) {
				if (!reduce.matches) phiu += dt / DUR;
				const s = phiu * DUR;
				reconcile(s);
				// A settled berth runs the *same* schedule, and that is the whole claim
				// the pose makes: a takeover is where the news is being made, so the
				// machine that reports it had better still be listening. What differs
				// is only how the readings are drawn — the visit has no corner to roll
				// out of and the jam no mesh to fall out of, so both are projected onto
				// the pip instead (`pip`).
				//
				// Only where there is somebody to tell, though. Mid-trip the gear is
				// crossing the outside of the screen, and a berth with no edge is a
				// takeover that asked the machine to leave — in both, the schedule stays
				// where it is and the news piles up in `work$`, to be paid as one visit
				// at whichever end the gear next becomes visible.
				if ((mode === "parked" || (mode === "berthed" && bt_to?.edge)) && p)
					st = ch_advance(news(st), dt, p, CK, reduce.matches);
				step(s, real);
				paint(s);
			}
			raf = requestAnimationFrame(loop);
		};
		raf = requestAnimationFrame(loop);
	});
	onDestroy(() => cancelAnimationFrame(raf));

	/** the poses where the machine is off the top edge — see "the berth" below */
	const DETACHED = new Set(["leaving", "berthed", "homing"]);

	/** the shell's wish, honoured from whatever pose we're actually in */
	function reconcile(s) {
		if (!settled) return;
		if (home) {
			// dormant on home: no chrome, no flight, no overlay. A dive in progress
			// (dv set) owns the stage until it parks; otherwise go dormant.
			if (!dv && mode !== "home") {
				mode = "home";
				ent = null;
				// a berth belongs to an island's surface, and home has no islands —
				// leave nothing behind for the next arrival to come home *from*
				bt = null;
				bt_to = null;
				dp = null;
			}
			return;
		}
		if (mode === "home") {
			// arrived somewhere new. A dive set its own traveler and pose before
			// the crossing; every other way out of home — a plain <a>, the
			// browser's back/forward — lands here with no traveler at all, so
			// wake one up parked in the corner or the machine deadlocks dormant.
			mode = "parked";
			sync_traveler(entry, crv, mode);
			// a fresh schedule, as a fresh mount would have: `advance` re-seeds
			// the rest pose from *this* gear's parts, not the last island's
			st = ch_start();
		}
		if (!traveler) return;
		if (dv) return; // the dive owns the stage until it parks
		// A takeover's berth outranks the launcher's wish, and is honoured only
		// from the poses that own nothing else: a trip is a trip, and the machine
		// finishes the one it is on. The launcher can't be opened from a berth
		// anyway — there is no corner hitbox while the machine is detached. Above
		// the curve's fallback, too: a box too small for the launcher still has
		// takeovers, and they are the ones that most need the corner cleared.
		if (DETACHED.has(mode) || mode === "parked") {
			if (!same_berth(bt_to, berth)) route(s, berth ?? null);
			if (mode !== "parked") return;
		}
		if (!crv) {
			// no curve fits this box: the old overlay, as a crossfade
			if (open && !fb_open) {
				fb_open = true;
				fb_n++;
			} else if (!open && fb_open) fb_open = false;
			return;
		}
		if (fb_open) fb_open = false;
		if (open && (mode === "parked" || mode === "closing")) start_open(s);
		else if (!open && (mode === "open" || mode === "opening")) start_close(s);
	}

	/** where the traveler's centre is painted right now, px */
	function lead_now() {
		if (mode === "parked") {
			const now = ch_pose(st, p, CK);
			return [seat_x(now.x), px(p.y + p.r + now.sunk * x_drop(CK), CK)];
		}
		return null;
	}

	function start_open(s) {
		// a frozen entrance from a previous open (or a close reversed mid-trip)
		// must not survive into this flight — its poses would show the gears at
		// their stale positions, visible the whole way. The next entrance starts
		// fresh in `land_open`.
		ent = null;
		if (!seated) {
			// no seat to fly to: the machine arrives whole, the old way — every
			// gear in the entrance, the traveler simply yields the corner
			mode = "open";
			ent_of = crv;
			ent_s0 = s;
			ent = reduce.matches
				? null
				: ent_start(
						{ gears: crv.gears, rails: crv.rails, frame: crv.frame, entry: crv.entry },
						ENT,
						phiu + dphi,
					);
			return;
		}
		if (mode === "closing" && fl?.path) {
			// turned around mid-trip: same path, back the other way
			fl.d0 = fl.d;
			fl.d1 = fl.path.L;
			fl.s0 = s;
			tempo(fl);
			mode = "opening";
			return;
		}
		const now = ch_pose(st, p, CK);
		// freeze the schedule where the eye last saw it; the flight owns the
		// gear from here and the visit resumes from `rest` when it is home
		st = { ...st, x: now.x, turns: now.turns, sunk: now.sunk };
		// the gear's own corner's seat, in absolute px — the path is a screen path
		const from = [seat_x(now.x), px(p.y + p.r + now.sunk * x_drop(CK), CK)];
		const path = flight_path({
			from,
			x_desc: tx + s_map * head.at[0],
			y_seat: s_map * head.at[1],
			y_serr: px(DED, CK),
			r_top: px(p.r, CK),
			r_px: s_map * head.r,
		});
		fl = {
			path,
			top: top_o,
			desc: desc_o(),
			turns: now.turns,
			d: 0,
			d0: 0,
			d1: path.L,
			R: rot_top(from[0], now.turns, top_o),
			s0: s,
		};
		tempo(fl);
		mode = "opening";
	}

	function start_close(s) {
		others_base = mode === "opening" ? 0 : 1;
		if (mode === "open" && !seated) {
			// the seatless crossfade, reversed: a timer, not a trip
			fl = { path: null, s0: s, T: reduce.matches ? 0 : 0.25, u: 0 };
			mode = "closing";
			return;
		}
		if (mode === "opening" && fl?.path) {
			fl.d0 = fl.d;
			fl.d1 = 0;
			fl.s0 = s;
			tempo(fl);
			mode = "closing";
			return;
		}
		// from the seat: the return path starts at the parked rest pose
		const path = flight_path({
			from: [seat_x(x_rest(p, CK)), px(p.y + p.r, CK)],
			x_desc: tx + s_map * head.at[0],
			y_seat: s_map * head.at[1],
			y_serr: px(DED, CK),
			r_top: px(p.r, CK),
			r_px: s_map * head.r,
		});
		fl = {
			path,
			top: top_o,
			desc: desc_o(),
			turns: st.turns,
			d: path.L,
			d0: path.L,
			d1: 0,
			R: rot_desc(s_map * head.at[1], phiu + dphi, desc_o()),
			s0: s,
		};
		tempo(fl);
		mode = "closing";
		// the others fade out where they stand — mid-entrance included; the
		// frozen `ent` keeps them there while the group's opacity goes
	}

	const dur_of = (len) => Math.max(0.2, Math.min(0.7, len / SPEED));

	/** the trip's clock: three phases — roll to the corner, standstill
	 *  transform, roll from the corner — each leg eased in-out (zero velocity
	 *  at the standstill, or it would skid into it), the transform a fixed
	 *  `FADE` where the racks cross-fade and the gear scales. A trip that
	 *  doesn't cross the corner (reversed inside one leg) is a single roll,
	 *  no transform.
	 *
	 *  `tr_done` is reset here so every fresh trip — and every mid-flight
	 *  reversal, which re-enters `tempo` — re-runs the transform's handoff
	 *  (`dphi` on open, `plan_fix` on close) exactly once. */
	/** Owner, 2026-10-06: *speed up the animation of the corner gear hiding so
	 *  the inset gear shows up (both those animations)*. This is that beat and
	 *  no other: the corner's gear cross-fading out while the rack's fades in,
	 *  a 0.2s handoff that read as the corner gear standing there waiting for
	 *  the rack's to arrive. `SPEED` — how fast the flight itself travels — is
	 *  his to move too, and is not part of this. */
	const FADE = 0.12;
	function tempo(f) {
		f.tr_done = false;
		if (reduce.matches) {
			f.T = 0;
			return;
		}
		const LA = f.path.LA;
		const crosses =
			Math.min(f.d0, f.d1) <= LA + 1e-9 && Math.max(f.d0, f.d1) >= LA - 1e-9;
		if (!crosses) {
			f.crosses = false;
			f.T = dur_of(Math.abs(f.d1 - f.d0));
			return;
		}
		f.crosses = true;
		f.tBefore = Math.abs(LA - f.d0) > 1e-6 ? dur_of(Math.abs(LA - f.d0)) : 0;
		f.tTR = FADE;
		f.tAfter = Math.abs(f.d1 - LA) > 1e-6 ? dur_of(Math.abs(f.d1 - LA)) : 0;
		f.T = f.tBefore + f.tTR + f.tAfter;
	}

	const desc_o = () => ({
		s: s_map,
		N: head.teeth,
		seat_y: head.at[1],
		slide: crv.rack_slide,
		sigma: rack_sigma(crv.rails[0]),
	});

	/** the corner's serration handoff, for the trip home. Whole teeth into the
	 *  tick count (the serration's travel wraps per pitch, the gear's picture
	 *  repeats per tooth, so those move nothing), sub-tooth left over — spent
	 *  during the stationary transform as a rotation lerp (`step_flight`'s
	 *  phase 2), where nothing is meshed and a few degrees cannot be seen. */
	function plan_fix(f) {
		const x1 = f.path.at(f.path.LA).x;
		f.turns += Math.round(turns_for(f.R, x1, f.top) - f.turns);
		f.fix = { need: rot_top(x1, f.turns, f.top) - f.R };
	}

	/** the trip's clock: three phases (roll to corner, stationary transform,
	 *  roll from corner), each leg eased in-out so it arrives at and departs
	 *  the standstill at zero velocity. The transform is where the two racks
	 *  cross-fade and the gear scales — and, on close, where the sub-tooth
	 *  rotation lerp is spent (`plan_fix`).
	 *
	 *  `fl.tr` is the rack's visibility (0 on the serration, 1 on the rack,
	 *  smoothstepped across the transform) — `paint` reads it for scale and
	 *  fade. The handoffs fire once per transform, gated by `tr_done`: `dphi`
	 *  on open (the rack is phased to the gear, hidden by the fade-in),
	 *  `plan_fix` on close (the serration's whole teeth are folded, sub-tooth
	 *  left for the lerp). */
	function step_flight(f, u, s) {
		const LA = f.path.LA;
		const open = f.d0 < f.d1;
		if (!f.crosses) {
			// a roll within one leg — no corner crossed, no transform
			const d = lerp(f.d0, f.d1, ease_in_out(u));
			f.d = d;
			f.tr = d <= LA ? 0 : 1;
			if (d <= LA) f.R = rot_top(f.path.at(d).x, f.turns, f.top);
			else f.R = rot_desc(f.path.at(d).y, phiu + dphi, f.desc);
			return;
		}
		const t = u * f.T;
		if (t <= f.tBefore) {
			// phase 1: roll to the corner
			const p = ease_in_out(f.tBefore > 0 ? t / f.tBefore : 0);
			f.d = lerp(f.d0, LA, p);
			f.tr = f.d0 <= LA ? 0 : 1;
			if (f.d <= LA) f.R = rot_top(f.path.at(f.d).x, f.turns, f.top);
			else f.R = rot_desc(f.path.at(f.d).y, phiu + dphi, f.desc);
		} else if (t <= f.tBefore + f.tTR) {
			// phase 2: stationary transform at the corner
			const p = f.tTR > 0 ? smooth((t - f.tBefore) / f.tTR) : 1;
			f.d = LA;
			if (open) {
				// serration → rack: phase the rack to the gear (hidden by the
				// fade-in), then track the rack's equation — `phiu` keeps ticking
				// through the standstill, so holding R fixed would snap at the
				// leg-C handoff. The crossfade hides the skid on the serration.
				if (!f.tr_done) {
					const R_A = rot_top(f.path.at(LA).x, f.turns, f.top);
					dphi = dphi_for(R_A, f.path.at(LA).y, phiu, f.desc);
					f.fix = null;
					f.tr_done = true;
				}
				f.tr = p;
				f.R = rot_desc(f.path.at(LA).y, phiu + dphi, f.desc);
			} else {
				// rack → serration: fold the whole teeth, lerp the sub-tooth
				if (!f.tr_done) {
					plan_fix(f);
					f.tr_done = true;
				}
				f.tr = 1 - p;
				const R_C = rot_desc(f.path.at(LA).y, phiu + dphi, f.desc);
				const R_A = rot_top(f.path.at(LA).x, f.turns, f.top);
				f.R = lerp(R_C, R_A, p);
			}
		} else {
			// phase 3: roll from the corner
			const p = ease_in_out(f.tAfter > 0 ? (t - f.tBefore - f.tTR) / f.tAfter : 0);
			f.d = lerp(LA, f.d1, p);
			f.tr = f.d1 <= LA ? 0 : 1;
			f.fix = null;
			if (f.d <= LA) f.R = rot_top(f.path.at(f.d).x, f.turns, f.top);
			else f.R = rot_desc(f.path.at(f.d).y, phiu + dphi, f.desc);
		}
	}

	/** the frame's timers: flight, entrance, dive — all on the machine's seconds,
	 *  except the cover's wait, which is the one thing here measured in raw wall
	 *  seconds (`real`) rather than on a clock that stops (`@utils/calm`). */
	function step(s, real) {
		if ((mode === "opening" || mode === "closing") && fl) {
			const u = fl.T > 0 ? clamp01((s - fl.s0) / fl.T) : 1;
			fl.u = u;
			if (fl.path) step_flight(fl, u, s);
			if (u >= 1) {
				if (fl.path && fl.d1 > fl.d0) land_open(s);
				else land_park();
			}
		} else if ((mode === "leaving" || mode === "homing") && bt) {
			step_berth(s);
		} else if (mode === "open" && ent) {
			ent = reduce.matches
				? ent_advance(ent, 0, true)
				: ent_advance(ent, s - ent_s0 - ent.t, false);
			if (ent_done(ent)) ent = null;
		} else if (dv) {
			if (mode === "dive") {
				dv.u = dv.T > 0 ? clamp01((s - dv.s0) / dv.T) : 1;
				if (dv.u >= 1) cover();
			} else if (mode === "cover") {
				// hold until the island under us is the one we dove into — and then
				// until the browser has stopped paying for it. Being announced only
				// means the tree was built; the frames after that are where the
				// layout, the first paint and the old island's garbage land, and a
				// recede started on top of them is the stutter this cover exists to
				// hide. Waiting costs nothing to look at — see `cover`.
				const quiet = calm_step(dv.calm, real);
				const here = entry?.name === dv.name;
				// No wait at all under reduced motion: the recede is a cut there, so
				// there is nothing to protect and the hold would only be a blank
				// screen. And a mount that never announces shouldn't trap the gear.
				if (here ? quiet || reduce.matches : dv.calm.t > LOST) recede(s);
			} else if (mode === "recede") {
				dv.u = dv.T > 0 ? clamp01((s - dv.s0) / dv.T) : 1;
				if (dv.u >= 1) land_recede();
			}
		}
	}

	function land_open(s) {
		mode = "open";
		fl = null;
		// …and now the rest arrive. The head is already seated — it flew — so
		// it is fixed for the planner, and the others route around it.
		const gs = crv.gears.map((g, i) => (i === 0 ? { ...g, arrive: null } : g));
		ent_of = crv;
		ent_s0 = s;
		ent = reduce.matches
			? null
			: ent_start(
					{ gears: gs, rails: crv.rails, frame: crv.frame, entry: crv.entry },
					ENT,
					phiu + dphi,
				);
	}

	function land_park() {
		// the schedule resumes at rest, with the tick count the trip home
		// folded (`plan_fix`): whole teeth only, so the serration's travel —
		// which wraps per pitch — reads exactly what it read all along
		const turns = fl?.path ? modn(fl.turns, traveler.teeth) : st.turns;
		st = { ...ch_start(), x: x_rest(p, CK), x0: x_rest(p, CK), turns };
		fl = null;
		ent = null;
		bt = null;
		bt_to = null;
		dp = null;
		mode = "parked";
	}

	// ── the berth: the machine, detached ──
	/**
	 * A takeover owns the screen, and the machine gets out of its way — but not
	 * by going dark. The surfaces that take the screen are the ones *making the
	 * news* (chunk's editor is where the autosave lands; kurji's lightbox is
	 * where a rename does), so hiding the machine there would withhold the one
	 * fact it exists to carry for exactly as long as you are producing it.
	 *
	 * Instead the surface names a border and an end of it, and the gear goes and
	 * lives there: no serration, no mesh, a half-circle sitting where the surface
	 * has told us there is nothing.
	 *
	 * **A true half, and always the same one.** The corner crescent is a chord of
	 * whatever size its island's tooth count makes it, because it has to mesh the
	 * serration and the serration's pitch is fixed. A berth meshes nothing, so
	 * neither constraint survives the trip: the centre goes exactly on the border
	 * (half out, half in) and the radius is a flat `BERTH_R` for every island.
	 * This is the one place the gear is a *mark* rather than a part, and a mark
	 * that changed size depending on which room you were in would be a different
	 * mark.
	 *
	 * **And everything drawn on it lives in the mark's own pixels**, for
	 * exactly the same reason carried one step further. The gear is drawn in
	 * module units, where a tooth is a fixed size and a 40-tooth gear is twice a
	 * 20-tooth one; the berth then scales that whole space by `berth_k` to land on
	 * `BERTH_R`. So anything sized as a fraction of the gear — a word, a pip —
	 * comes out a different number of pixels on every island, which is precisely
	 * the variation the flat radius was chosen to kill. The face — pip and word —
	 * sits in one group that undoes `berth_k`, so inside it a px is a px on the
	 * screen and every number below is one a person picked, once.
	 *
	 * The one thing that still follows the tooth count is where the *roots* are,
	 * because that is genuinely where the teeth are: a coarse gear's teeth are a
	 * bigger bite out of the same disc, and a word that ignored that would be set
	 * into them on some islands and not others.
	 */
	/** the berthed gear's tip radius, px — the same for every island */
	const BERTH_R = 40;
	/** module units → berth px, and back: the traveler's own scale while berthed */
	const berth_px = (r) => BERTH_R / (r + ADD);
	/** …and where the teeth start, in berth px */
	const berth_root = (r) => BERTH_R * ((r - DED) / (r + ADD));
	const same_berth = (a, b) =>
		(a?.edge ?? null) === (b?.edge ?? null) &&
		(a?.edge
			? (a?.align ?? "end") === (b?.align ?? "end") && (a?.off ?? 0) === (b?.off ?? 0)
			: true);

	/** where the gear is when it is wholly past the corner it came in through —
	 *  off the serration's own end (left or right, it is the same number: the
	 *  gear's distance from its corner), invisible, which is what makes the rest
	 *  of the trip free */
	$: x_gone = p ? -p.tip - 1 : 0;

	/** the scale that makes this island's gear `BERTH_R` across, whatever its
	 *  tooth count — the traveler's path is drawn in module units */
	$: berth_k = p ? berth_px(p.r) : 1;

	/**
	 * The pip: the whole machine's state, as one disc on the axle.
	 *
	 * Parked, the machine says three things with three different organs — the
	 * serration's colour is the household's, the gear rolling out of the corner is
	 * a save landing, and the daylight opening under it is a save that didn't. A
	 * berth has none of the three: no serration to colour, no corner to come out
	 * of (the gear is already out, permanently, which is what a berth *is*), and
	 * no rack to fall out of mesh with. Presence has stopped being a signal, so
	 * every signal has to be carried by something that isn't presence.
	 *
	 * One disc carries all three, and from the very same numbers — this is a
	 * change of projection, not a second schedule:
	 *
	 *   the colour  is `--tone`, the serration's, which is the household's
	 *   the size    is the visit: the roll's own progress between rest and depth,
	 *               with its glide, its linger and its turn-around-mid-exit
	 *   the daylight is the jam: what the parked gear opens *under* itself, the
	 *               berthed one opens *inside* itself, on the same `sunk` ramp
	 *
	 * The jam stays static, as it is parked — trouble that flashes is trouble you
	 * learn to stop seeing — and it reads even when the household is already in
	 * the bad tone, because a ring is not a disc whatever colour both are.
	 *
	 * Centred, so cut in half by the border like the crescent and the cap above
	 * it. It is the axle, and the axle is on the edge.
	 */
	/** the pip's radius in berth px: resting, and on a visit — the swollen one
	 *  stopping short of the word's inner edge, which is the only other thing
	 *  inside the roots */
	const PIP_QUIET = 5;
	const PIP_FULL = 10.5;
	/** …and how much of it the jam's daylight eats, wide open */
	const PIP_GAP = 0.55;
	function pip(now) {
		const span = x_visit(p, CK) - x_rest(p, CK) || 1;
		const vis = clamp01((now.x - x_rest(p, CK)) / span);
		pip_el?.style.setProperty(
			"transform",
			`scale(${lerp(PIP_QUIET, PIP_FULL, vis)})`,
		);
		pip_jam?.style.setProperty("opacity", now.sunk);
		pip_gap?.style.setProperty("transform", `scale(${now.sunk * PIP_GAP})`);
	}

	/**
	 * The word, on the metal — `Rim.svelte`'s trick, at a hundredth of the size.
	 *
	 * Half the gear is behind the border, so a word written across the centre is
	 * a word cut in half. It rides the visible half instead, on an invisible arc,
	 * read the way you read a seal: over the top, under the bottom, down the
	 * right, up the left. Which of the four is *geometry* — the visible half is
	 * whichever one isn't buried — and so is the sweep: an arc travelled the
	 * other way stands its letters on their heads.
	 *
	 * Outside `.metal`, like the corner pose's tag and for the same reason: teeth
	 * may turn because they are periodic, and a word may not because it isn't.
	 *
	 * **One size for every island**, because the mark is one size for every
	 * island — the flat radius is what bought a flat type, and the island's
	 * labels are all short enough to take it. That leaves nothing to solve but
	 * centring, and one measurement to feed it: the ink's width, once per label,
	 * because only the font knows it. Measured rather than declared —
	 * `textLength`, the attribute for this, is a no-op on a `<textPath>` in
	 * Blink.
	 */
	const arc_id = `mach-berth-arc-${Math.random().toString(36).slice(2, 8)}`;
	/** the type, px — one size for every island, like the mark it sits on */
	const BERTH_FONT = 15;
	/** the space between letters, in ems */
	const BERTH_TRACK = 0.1;
	/** the daylight between the letters' tops and where the teeth start, px */
	const BERTH_GAP = 4;
	const berth_arc = (edge, R) =>
		edge === "top"
			? `M ${-R} 0 A ${R} ${R} 0 0 0 ${R} 0` // buried above: under the belly
			: edge === "bottom"
				? `M ${-R} 0 A ${R} ${R} 0 0 1 ${R} 0` // …below: over the top
				: edge === "left"
					? `M 0 ${-R} A ${R} ${R} 0 0 1 0 ${R}` // …left: down the right
					: `M 0 ${R} A ${R} ${R} 0 0 1 0 ${-R}`; // …right: up the left
	/** the ink's width at rest, px, measured — null until it has been */
	let word_w = null;

	/** the arc and where the word starts on it — px, like everything on the face */
	function berth_word_of(edge, r, label, w) {
		// the letters' centreline: half a cap below their tops, which stop short
		// of the roots by `BERTH_GAP`
		const R = berth_root(r) - BERTH_GAP - BERTH_FONT / 2;
		const track = BERTH_FONT * BERTH_TRACK;
		const ink = w ? w + Math.max(0, label.length - 1) * track : 0;
		// anchored at the start, not the middle: letter-spacing lands *after* the
		// last letter too, so a centred anchor would count that trailing gap and
		// sit the word half a space to one side. Started at half the leftover, the
		// ink is centred on the arc and the trailing space falls off the end.
		return {
			d: berth_arc(edge, R),
			font: BERTH_FONT,
			track,
			start: (Math.PI * R - ink) / 2,
		};
	}
	/**
	 * The berth we are drawing a face for — the word and the pip both belong to a
	 * particular edge (which half shows, which way the letters read), and both
	 * have to outlive it: `bt_to` is null from the first frame of the trip home,
	 * and the gear spends the next third of a second sliding out of a border in
	 * full view. Unmounting them there is a snap; fading them is the point.
	 */
	let face = null;
	$: {
		if (bt_to?.edge) face = bt_to;
		else if (mode === "parked" || mode === "home") face = null;
	}
	$: berth_word =
		traveler && face?.edge
			? berth_word_of(face.edge, traveler.r, traveler.label, word_w)
			: null;

	/** the measurement, once per label. Keyed, because Svelte updates this
	 *  component on every frame the schedule ticks and this answer belongs to
	 *  the font and the word, neither of which is moving. A box rather than a
	 *  `let`: assigning an instance variable from `afterUpdate` invalidates the
	 *  component, and this one is bookkeeping nothing draws. */
	// …and on its own flat, hidden `<text>`, never on the bent one: glyphs that
	// overrun the end of a path aren't drawn, and Blink doesn't count what it
	// doesn't draw — so measuring the `<textPath>` before its offset is right
	// reads the word minus its tail, and centres it on the wrong number. A ruler
	// that only works once the answer is known isn't one. The flat twin is bare
	// (no tracking — the solve adds that back itself, per gap) and laid out
	// whether or not it is visible, which is all `visibility:hidden` means.
	let word_el;
	const word_seen = { label: null };
	function word_measure() {
		if (!word_el || !traveler) return;
		word_seen.label = traveler.label;
		word_w = word_el.getComputedTextLength();
	}
	afterUpdate(() => {
		if (word_seen.label !== traveler?.label) word_measure();
	});
	// …and again when the fonts land: a word mounted before the webfont is
	// measured in the fallback face, whose letters are another width — the ink
	// centres on the wrong number and stays there, but only on a cold cache,
	// which is what made it look haunted. The answer belongs to the font, so
	// when the font changes, ask again.
	onMount(() => {
		document.fonts?.ready?.then(() => {
			word_seen.label = null;
			word_measure();
		});
	});

	/** the berth's two points in client px: on the border, and wholly behind it */
	function berth_pts(b) {
		const hid = -(BERTH_R + 1);
		// how far along from the corner it is measured from — the surface's, or,
		// failing that, just clear of it
		const c = b.off ?? BERTH_R;
		const len = b.edge === "top" || b.edge === "bottom" ? W : H;
		const a =
			b.align === "start" ? c : b.align === "center" ? len / 2 : len - c;
		switch (b.edge) {
			case "top":
				return { at: [a, 0], off: [a, hid] };
			case "bottom":
				return { at: [a, H], off: [a, H - hid] };
			case "left":
				return { at: [0, a], off: [hid, a] };
			default:
				return { at: [W, a], off: [W - hid, a] };
		}
	}

	/** the roll's clock, at the chrome's own speed — the visit's trip in the
	 *  visit's time, so leaving reads as the same gear on the same rack */
	const roll_T = (dx) =>
		reduce.matches
			? 0
			: CK.roll * (Math.abs(dx) / (Math.abs(x_visit(p, CK) - x_rest(p, CK)) || 1));
	const LEG = {
		/** along the serration, meshed — the only leg where the gear turns */
		roll: (x0, x1, y0) => ({ k: "roll", x0, x1, y0, T: roll_T(x1 - x0) }),
		/** the serration itself, arriving or leaving behind the gear */
		fade: (a, b) => ({ k: "fade", a, b, T: reduce.matches ? 0 : 0.22 }),
		/** out of a border, or into one */
		slide: (from, to) => ({ k: "slide", from, to, T: reduce.matches ? 0 : 0.3 }),
		/** across the outside of the screen, where there is nothing to see — and
		 *  so also where the size changes, for free */
		warp: (to, xu, kk) => ({ k: "warp", to, xu, kk, T: 0 }),
	};

	/**
	 * Route the gear from where it is to where the screen now wants it. Three
	 * places it can be — on the serration, off-stage, in a berth — and one road
	 * between any two: leave through the border you came in by, cross while
	 * nobody can see you, come in through the other.
	 *
	 * Built from the *painted* pose, never from the mode, so a berth that
	 * changes mid-trip turns around from where the eye last saw the gear.
	 */
	function route(s, to) {
		// Freeze the schedule where the eye last saw it, as the flight does — and
		// on *every* route, not just the first: the berth runs the schedule too, so
		// leaving one can catch it mid-visit, and a trip is not a place to be
		// halfway out of a corner that isn't there. What a freeze drops is whole
		// teeth still owed, which is the one thing a gear can lose for free.
		const now = ch_pose(st, p, CK);
		st = { ...st, x: now.x, turns: now.turns, sunk: now.sunk };
		if (!dp)
			dp = {
				xu: now.x,
				x: seat_x(now.x),
				y: px(p.y + p.r + now.sunk * x_drop(CK), CK),
				R: rot_top(seat_x(now.x), now.turns, top_o),
				kk: pxmu,
				serr: 1,
			};
		const on_serr = dp.serr > 0.001;
		const steps = [];
		if (!to) {
			if (!on_serr) {
				if (bt_to?.edge) steps.push(LEG.slide([dp.x, dp.y], berth_pts(bt_to).off));
				steps.push(
					LEG.warp([seat_x(x_gone), px(p.y + p.r, CK)], x_gone, pxmu),
				);
			}
			// …and in on the serration. `y0` only when we are still *on* it: the
			// warp above has already put the gear on the mesh line, and handing the
			// berth's y to a leg that starts after it is how the gear once flew
			// diagonally to the corner instead of rolling in from off the edge.
			steps.push(
				LEG.fade(dp.serr, 1),
				on_serr
					? LEG.roll(dp.xu, x_rest(p, CK), dp.y)
					: LEG.roll(x_gone, x_rest(p, CK)),
			);
		} else {
			if (on_serr) steps.push(LEG.roll(dp.xu, x_gone, dp.y), LEG.fade(dp.serr, 0));
			else if (bt_to?.edge)
				steps.push(LEG.slide([dp.x, dp.y], berth_pts(bt_to).off));
			if (to.edge) {
				const pt = berth_pts(to);
				steps.push(LEG.warp(pt.off, undefined, berth_k), LEG.slide(pt.off, pt.at));
			}
		}
		bt = { steps, i: 0, s0: s };
		bt_to = to;
		mode = to ? "leaving" : "homing";
	}

	function leg_at(g, u) {
		if (g.k === "roll") {
			const e = ease_in_out(u);
			dp.xu = lerp(g.x0, g.x1, e);
			dp.x = seat_x(dp.xu);
			// a gear that was sunk out of mesh climbs back into it as it goes; there
			// is nothing to jam against once it is off the rack
			dp.y = lerp(g.y0 ?? px(p.y + p.r, CK), px(p.y + p.r, CK), e);
			dp.R = rot_top(dp.x, st.turns, top_o);
			dp.kk = pxmu; // meshed: the serration's pitch is not negotiable
		} else if (g.k === "fade") {
			dp.serr = lerp(g.a, g.b, u);
		} else if (g.k === "warp") {
			dp.x = g.to[0];
			dp.y = g.to[1];
			if (g.xu !== undefined) dp.xu = g.xu;
			if (g.kk !== undefined) dp.kk = g.kk;
		} else {
			const e = smooth(u);
			dp.x = lerp(g.from[0], g.to[0], e);
			dp.y = lerp(g.from[1], g.to[1], e);
		}
	}

	function step_berth(s) {
		let t = s - bt.s0;
		while (bt.i < bt.steps.length) {
			const g = bt.steps[bt.i];
			const u = g.T > 0 ? clamp01(t / g.T) : 1;
			leg_at(g, u);
			if (u < 1) return;
			t -= g.T;
			bt.s0 += g.T;
			bt.i++;
		}
		bt = null;
		if (mode === "homing") land_park();
		else mode = "berthed";
	}

	// ── the dive ──
	/** Start a dive from a gear on the overlay's curve — the picked gear grows
	 *  to cover the screen, the island swaps behind it, then it recedes into
	 *  the corner as the new island's parked gear. Works mid-entrance: the gear
	 *  is picked up wherever the roll-in has it, spin and opacity included, and
	 *  the entrance is cancelled. */
	function on_gear(e, g, i) {
		if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
		e.preventDefault();
		if (g.name === entry?.name) return dispatch("close");
		if (mode !== "open") return;
		const ep = ent ? eposes?.[i] : null;
		start_dive(
			g,
			tx + s_map * (ep ? ep.at[0] : g.at[0]),
			s_map * (ep ? ep.at[1] : g.at[1]),
			s_map,
			ep ? ep.spin : 0,
			ep ? ep.opacity : 1,
		);
	}
	/** The same dive, started from a pose the hero handed over in client px —
	 *  the gear is already on screen in `Gears`'s SVG; `Machine` takes over the
	 *  one node, the hero hides it, and the cover hides the swap. Returns false
	 *  if the dive can't start (not settled, already diving), so the caller can
	 *  fall through to ordinary navigation. */
	export function dive_from(d) {
		if (!settled || dv || mode === "dive" || mode === "cover" || mode === "recede")
			return false;
		const a = apps.find((x) => x.name === d.name);
		if (!a) return false;
		let g = crv?.gears.find((x) => x.name === d.name);
		if (!g) {
			// no seat on the curve (it declined, or the gear isn't in the solve):
			// build one from the registry, same as `synth` but with the size-scaled
			// teeth `apps` already carries
			const r = pitch_r(a.teeth);
			g = {
				name: a.name, teeth: a.teeth, label: a.label, hue: a.hue, href: a.href,
				path: gear(a.teeth, seat_h(a.teeth, 0), [0, 0]),
				phase: seat_h(a.teeth, 0), turn: (360 * STEP) / a.teeth,
				font: fit(r, a.label), r,
			};
		}
		// match the rotation the hero was showing: `phi * turn = d.R` at the start,
		// so the handoff is a still frame, not a jump. The rack is off-stage for a
		// home dive, so the phase offset this sets is invisible until the next open.
		dphi = d.R / g.turn - phiu;
		start_dive(g, d.x, d.y, d.k);
		return true;
	}
	// ── the plate ──
	/**
	 * The traveler, as a bitmap, for the half of the dive where it is bigger
	 * than the screen. Why a bitmap at all is `@utils/plate`; this is the dive's
	 * half of it.
	 *
	 * Past `plate_from` the gear is drawn once into a canvas and the svg node
	 * stands down *whole* — not just the gear, the label with it. Leaving the
	 * label behind was the first try, on the grounds that a word is small; at
	 * this scale it isn't, and it cost two thirds of what the plate had just
	 * bought back. What that costs in turn is the label's fade, which the plate
	 * can't carry — so the recede re-bases it at the handover (`tag_op`).
	 *
	 * The recede hands back under the same scale, where the path is cheap again.
	 */
	let plate_el = null;
	/** is the bitmap the thing on screen right now */
	let plated = false;
	/** the gear the plate holds, by its path — a mid-dive re-solve re-winds the
	 *  traveler's phase and the bitmap is a tooth out of true, so it is redrawn.
	 *  A re-solve that lands on the same winding hands back the same string, and
	 *  costs nothing. */
	let plate_of = null;
	/** …and at what raster size, so a resize or a screen change redraws */
	let plate_s = 0;
	/** did that draw actually produce something we can show. A canvas the device
	 *  won't allocate, a context it won't hand over, a fill that isn't a colour:
	 *  every one of them ends with a blank plate over a hidden gear, which is a
	 *  blank screen. When the draw can't be trusted the svg keeps the dive — it
	 *  is the slow path, not a broken one. */
	let plate_ok = false;

	/**
	 * The handover: the gear grown to half the screen's shorter edge across.
	 *
	 * Early, deliberately. The first pass handed over at a full screen-width
	 * and measured clean at the top end, but frames were still being dropped on
	 * the *approach* — the raster gets expensive well before the gear is big,
	 * and there is nothing to be gained by waiting. What waiting costs is
	 * sharpness: the plate is drawn at one size, so handing over early means
	 * handing over a bitmap that is still being minified. Half the short edge
	 * is where that stops being visible and the dropped frames stop.
	 */
	const plate_from = () =>
		W && H ? Math.min(W, H) / 4 / Math.max((traveler?.r ?? 0) + ADD, 1) : Infinity;

	/** the raster, for a gear that ends up the size of the screen */
	const plate_px = () => plate_size(Math.min(W, H), 512);

	/**
	 * Draw the gear into the plate: once per dive, and again only if the gear or
	 * the screen changed under it. One size for the whole trip — below the
	 * handover it is minified, and above it what is left on screen is the flat
	 * interior, which upscales for nothing.
	 */
	function draw_plate() {
		const cv = plate_el;
		const metal = lead_metal;
		const path = metal?.firstElementChild;
		// not mounted yet — say nothing, and let the next frame try again
		if (!cv || !path || !traveler) return;
		// …but from here the attempt counts, whether or not it works: a phone that
		// can't give us the bitmap shouldn't be asked sixty times a second
		const S = plate_px();
		plate_of = traveler.path;
		plate_s = S;
		// the colours are the svg's own, asked of it rather than re-derived — the
		// gear wears the island's ground and the traveler's accent, and both are
		// already resolved on the node we are standing in for
		const ms = getComputedStyle(metal);
		const tip = traveler.r + ADD;
		plate_ok = draw_plate_into(cv, {
			path: traveler.path,
			tip,
			size: S,
			// the plate wears the gear's own box, in the units `paint` scales
			box: tip,
			fill: getComputedStyle(path).fill,
			stroke: ms.stroke,
			width: parseFloat(ms.strokeWidth) || 0,
		});
	}
	/** the gear is the svg's again — every way out of a dive comes through here,
	 *  because a plate left standing is a `display: none` on the traveler and
	 *  nothing on screen to replace it */
	function drop_plate() {
		plated = false;
		plate_ok = false;
		plate_of = null;
		plate_s = 0;
	}

	function start_dive(g, x0, y0, k0, spin = 0, op = 1) {
		traveler = pick(g);
		drop_plate();
		const half = Math.hypot(W, H) / 2;
		dv = {
			name: g.name,
			href: g.href,
			turn: g.turn,
			x0,
			y0,
			k0,
			x1: W / 2,
			y1: H / 2,
			// the *body* covers the screen, not the pitch circle: past the roots
			k1: (half + 40) / Math.max(g.r - DED - 0.3, 1),
			s0: phiu * DUR,
			T: reduce.matches ? 0 : 0.4,
			u: 0,
			R: 0,
			// the entrance's spin and opacity at the moment of the click — the gear
			// is picked up mid-roll, so the dive starts where the eye last saw it.
			// Spin is a constant offset through the dive; `recede` folds the seat's
			// sub-tooth into `need` the same way, minus this offset.
			spin,
			op,
		};
		// the entrance is frozen, not nulled — the other gears stay where the
		// roll-in had them, and fade out via `others`. `ent` is cleared when the
		// island swaps (the solve changes) or in `land_recede`.
		mode = "dive";
	}
	/**
	 * The screen is the gear now, and it stays that way until the island under
	 * it has landed *and* gone quiet (`step`'s cover branch).
	 *
	 * This is the one moment in the shell where a wait is free. At this scale
	 * the traveler's root circle is past the screen's corners, so what is on
	 * screen is a solid fill: the teeth are off-stage, the cap and the tag are
	 * at zero, and nothing else is drawn. A frame held here is a frame that
	 * looks identical to the last one — so the swap's expensive frames can be
	 * spent behind it instead of underneath a moving gear.
	 *
	 * Which is also why `paint` stops writing the *svg* traveler's rotation
	 * while we are here: a screen-sized path re-rasterizes on every angle
	 * change, and in this pose the change is invisible. Holding it gives the
	 * mount the whole frame. At this scale the plate is the thing on screen
	 * anyway (`draw_plate`), and it turns on the compositor for nothing.
	 */
	function cover() {
		mode = "cover";
		dv.calm = calm_start();
		// the screen is a disc: swap the island behind it. The shell's document
		// listener can't be asked (there is no real click left), so the shell
		// exposes this one imperative door — see `shell.js`.
		dispatchEvent(new CustomEvent("shell:navigate", { detail: dv.href }));
		dispatch("covered");
	}
	function recede(s) {
		dv.x0 = dv.x1;
		dv.y0 = dv.y1;
		dv.k0 = dv.k1;
		dv.x1 = seat_x(x_rest(p, CK));
		dv.y1 = px(p.y + p.r, CK);
		dv.k1 = pxmu;
		dv.s0 = s;
		dv.T = reduce.matches ? 0 : 0.45;
		dv.u = 0;
		// the label's ramp is re-based at the hand-back (`paint`), which only
		// happens if there is a plate to hand back *from*. With none up — reduced
		// motion, a screen too small to reach the handover, a draw that didn't
		// take — the svg label has been there all along and rides the whole recede.
		dv.tag0 = plated ? null : 0;
		// The landing is the serration's seat, and the serration may not slide
		// to offer it — it is fading in under the gear as it comes down. Same
		// contract as the flight home (`plan_fix`): fold the free spin into
		// whole teeth of tick count, which move nothing, and spend the leftover
		// sub-tooth on the gear across the recede, where nothing is meshed.
		// The trip's end is on the one clock, so the seat is known now. The
		// entrance's spin (if the dive started mid-roll) is a constant offset
		// on top of `phi * turn` — the seat has to absorb it too.
		const R1 = ((dv.s0 + dv.T) / DUR + dphi) * dv.turn + (dv.spin ?? 0);
		dv.turns = st.turns + Math.round(turns_for(R1, dv.x1, top_o) - st.turns);
		dv.need = rot_top(dv.x1, dv.turns, top_o) - R1;
		mode = "recede";
	}
	function land_recede() {
		const turns = modn(dv.turns ?? st.turns, traveler.teeth);
		st = { ...ch_start(), x: x_rest(p, CK), x0: x_rest(p, CK), turns };
		dv = null;
		ent = null;
		drop_plate();
		mode = "parked";
	}

	function on_lead(e) {
		if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
		e.preventDefault();
		if (mode === "open") dispatch("close");
	}

	/**
	 * The rack is home's door, and home is where this machine *unfolds* — so a
	 * frame tap doesn't dismiss the launcher, it hands the gears over: every
	 * pose on screen is captured in client px and shipped up (`depart`), and
	 * home's hero glides them from there to its own seats (`Gears.svelte`,
	 * `from`).
	 *
	 * **The click is not spent here**, and that is deliberate. The frame is an
	 * ordinary `<a href>`, so the shell's delegator takes it and crosses behind
	 * the shell's cover like every other link (`@stores/cover`). This only adds
	 * the handoff — and when it declines to (mid-flight, no curve, a modified
	 * click) the trip still happens, just with home's ordinary entrance instead
	 * of the machine refolding. An earlier version navigated from in here, and
	 * the cost was that a frame tapped while the launcher was still flying open
	 * took a completely different, uncovered road to the same island.
	 */
	function on_frame(e) {
		if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
		if (mode !== "open" || !frame_href || !crv) return;
		const phi = phiu + dphi;
		const poses = {};
		crv.gears.forEach((g, i) => {
			if (g.name === traveler?.name) return;
			const ep = eposes?.[i];
			poses[g.name] = {
				x: tx + s_map * (ep ? ep.at[0] : g.at[0]),
				y: s_map * (ep ? ep.at[1] : g.at[1]),
				k: s_map,
				R: phi * g.turn + (ep ? ep.spin : 0),
				op: ep ? ep.opacity : 1,
			};
		});
		if (traveler && lead_px) poses[traveler.name] = { ...lead_px, op: 1 };
		dispatch("depart", poses);
	}

	// ── what to paint, each frame ──
	//
	// The machine's clock (`--phiu`) drives every `.gear`'s rotation via CSS, so a
	// single `setProperty` invalidates them all. But the curve's other gears are
	// invisible for most of the flight — opacity 0 on opening, group-faded on
	// closing after 0.25s — and `--phiu` is read by *nothing else* (the traveler's
	// rotation is a direct style write, the rack/conveyor ride `--phi`/`--phi2`).
	// So the clock's CSS var is written only when a gear is on screen to read it;
	// the rack/conveyor/serration vars get the same treatment. A dirty-check skips
	// the rest. The opening flight, which used to recalc every gear every frame
	// for nothing, now touches only the traveler.
	let prev_css = {};
	const css_set = (name, val) => {
		const str = String(val);
		if (prev_css[name] !== str) {
			prev_css[name] = str;
			svg.style.setProperty(name, str);
		}
	};
	function paint(s) {
		if (!traveler || !p) return;
		const phi = phiu + dphi;

		// the crossfade between the two frames, and the others' exit — every
		// one a function of where the trip is, so a reversal replays it
		let rack_op = 0;
		let serr_op;
		let others = 1;
		let lead_op = 1;
		let tag_op = 1;
		if (mode === "opening" || mode === "closing") {
			if (fl?.path) {
				rack_op = fl.tr;
				if (mode === "closing") others = others_base * (1 - smooth(clamp01((s - fl.s0) / 0.25)));
			} else {
				// seatless: a timed crossfade, the machine fading whole
				rack_op = mode === "closing" ? 1 - smooth(fl?.u ?? 1) : 1;
				others = rack_op;
				lead_op = 1 - rack_op;
			}
		} else if (mode === "open") {
			// the flight already brought the rack in — the entrance drives the
			// others' roll-in, not the frame. Only the seatless arrival fades
			// the frame from scratch.
			rack_op = ent && !seated ? frame_in(ent) : 1;
			if (!seated) {
				others = rack_op;
				lead_op = 0;
			}
		} else if (mode === "dive") {
			rack_op = 1;
			others = 1 - smooth(dv.u);
			tag_op = 1 - smooth(clamp01(dv.u * 2));
			// ramp from the entrance's opacity (if picked up mid-roll) to 1 — the
			// gear was fading in, and the dive shouldn't snap it fully opaque
			lead_op = lerp(dv.op ?? 1, 1, smooth(dv.u));
		} else if (mode === "cover") {
			tag_op = 0;
		} else if (mode === "recede") {
			// The label rides the part of the trip it is actually drawn for. While
			// the plate is up there is no label in the svg to fade (`draw_plate`),
			// so a ramp started at the top of the recede would hand back already
			// two thirds on — a pop, exactly where the eye is following the gear
			// home. Re-based at the handover, not re-timed: it still lands at 1
			// with the gear on its seat.
			const u0 = dv.tag0;
			tag_op = u0 == null ? 0 : smooth(clamp01((dv.u - u0) / (1 - u0 || 1)));
		}
		const off = DETACHED.has(mode);
		serr_op = off
			? dp.serr
			: mode === "cover"
				? 0
				: mode === "recede"
					? smooth(dv.u)
					: 1 - rack_op;
		if (!crv && !off) {
			// fallback: the old overlay owns the stage; the chrome yields
			serr_op = fb_open ? 0 : 1;
			lead_op = fb_open ? 0 : 1;
		}

		// the clock's vars: written only to elements that are on screen. `--phiu`
		// is the expensive one — every `.gear` inherits it — so it is gated on the
		// gears actually being visible, not just the group. The rack/conveyor vars
		// (`--phi`/`--phi2`) ride the rack's own opacity. The serration's `--slide`
		// is gated below, where the position branch knows it.
		if (rack_op > 0.001) {
			css_set("--phi", frac(phi));
			if (conv_dur) css_set("--phi2", frac((phi * DUR) / conv_dur));
		} else {
			prev_css["--phi"] = prev_css["--phi2"] = undefined;
		}
		const gears_visible =
			mode === "open" || mode === "dive" || (mode === "closing" && others > 0.001);
		if (gears_visible) css_set("--phiu", phi);
		else prev_css["--phiu"] = undefined;

		css_set("--rack-op", rack_op);
		css_set("--serr-op", serr_op);
		// The axle cap is the parked pose's face, and it fades with the serration
		// everywhere except off the top edge — a berthed gear is a crescent like
		// the corner's, so it keeps its face.
		css_set("--cap-op", off ? 1 : serr_op);
		// …but not the flat label: the centre is *on* the border now, so a word
		// written across it is a word cut in half. The berth's own word rides the
		// visible half instead (`berth_arc`), and only once the gear has landed —
		// text bending round a disc that is still moving is a smear.
		css_set("--lead-tag", off ? 0 : tag_op);
		css_set("--berth-tag", mode === "berthed" ? 1 : 0);
		css_set("--others-op", others);
		css_set("--lead-op", lead_op);

		// the traveler, in px: centre, scale, spin — one node, every pose
		let x, y, k, R;
		if (off) {
			// settled in a berth, the pose is *solved*, not stored: a resize moves
			// the border the gear is sitting on, and a stored point wouldn't follow
			if (mode === "berthed") {
				if (bt_to?.edge) {
					const pt = berth_pts(bt_to);
					dp.x = pt.at[0];
					dp.y = pt.at[1];
				}
				// …and the one part of it still moving is the turn. There is no rack
				// out here, so the roll's x stays where it left the serration (`x_gone`,
				// which is what `dp.xu` has held since) and the schedule's teeth are the
				// whole of the difference — continuous with the roll out, and with the
				// roll back in, which resumes from this same pair.
				const now = ch_pose(st, p, CK);
				dp.R = rot_top(seat_x(dp.xu), now.turns, top_o);
				pip(now);
			}
			x = dp.x;
			y = dp.y;
			k = dp.kk ?? pxmu;
			R = dp.R;
			if (serr_op > 0.001) css_set("--slide", travel(st.turns));
			notch(dp.xu, 0);
		} else if (mode === "parked" || (!seated && mode !== "dive" && !dv)) {
			const now = ch_pose(st, p, CK);
			x = seat_x(now.x);
			y = px(p.y + p.r + now.sunk * x_drop(CK), CK);
			k = pxmu;
			R = rot_top(x, now.turns, top_o);
			if (serr_op > 0.001) css_set("--slide", travel(now.turns));
			notch(now.x, now.sunk);
		} else if ((mode === "opening" || mode === "closing") && fl?.path) {
			const at = fl.path.at(fl.d);
			x = at.x;
			y = at.y;
			k = lerp(pxmu, s_map, fl.tr);
			R = fl.R;
			if (serr_op > 0.001) css_set("--slide", travel(fl.turns));
		} else if (mode === "open") {
			x = tx + s_map * head.at[0];
			y = s_map * head.at[1];
			k = s_map;
			R = phi * head.turn;
		} else if (dv) {
			const u = smooth(dv.u ?? 0);
			x = mode === "cover" ? dv.x1 : lerp(dv.x0, dv.x1, u);
			y = mode === "cover" ? dv.y1 : lerp(dv.y0, dv.y1, u);
			k = mode === "cover" ? dv.k1 : lerp(dv.k0, dv.k1, u);
			// …plus the entrance's spin (if the dive started mid-roll) and the
			// recede's sub-tooth spend, so the last frame *is* the seat
			R = phi * dv.turn + (dv.spin ?? 0) + (mode === "recede" ? u * (dv.need ?? 0) : 0);
			dv.R = R;
			if (mode === "recede" && serr_op > 0.001)
				css_set("--slide", travel(dv.turns ?? st.turns));
		} else return;
		lead_px = { x, y, k, R };
		// Past the handover the gear on screen is the plate and the svg node is
		// gone (`draw_plate`). Drawn lazily — on the first frame that wants it —
		// so a dive that never gets big never pays for one, and a mid-dive
		// re-solve or a resize redraws. Reduced motion has no dive to smooth: the
		// trip is instant, and a bitmap of one frame is a waste.
		const want = !!dv && !reduce.matches && k >= plate_from();
		if (want && (plate_of !== traveler.path || plate_s !== plate_px())) draw_plate();
		// …and the plate is only *shown* if the draw took (`plate_ok`). It usually
		// does; when it doesn't the svg keeps the dive, jank and all, which is the
		// one failure the eye can forgive.
		const show = want && plate_ok;
		// where the label's ramp begins — see the recede's `tag_op`
		if (plated && !show && mode === "recede" && dv.tag0 == null) dv.tag0 = dv.u;
		if (plated !== show) plated = show;
		// The whole point: one transform on a composited texture. Scale and spin
		// are the GPU's, so unlike the path this costs the same at every size —
		// which is also why the angle is written here even under the cover.
		if (plated)
			plate_el?.style.setProperty(
				"transform",
				`translate(${x}px, ${y}px) scale(${k}) rotate(${R}deg)`,
			);
		// …and while it is up, the svg node is not written at all: it is
		// `display: none`, and moving a node the compositor still knows about is
		// how the label crept back into the frame budget.
		if (plated) return;
		lead_el?.style.setProperty(
			"transform",
			`translate(${x}px, ${y}px) scale(${k})`,
		);
		// The rotation is the traveler's only moving part, and under the cover it
		// moves nothing you can see (`cover`).
		if (mode !== "cover")
			lead_metal?.style.setProperty("transform", `rotate(${R}deg)`);
		// stroke thins as px-per-unit grows, so the drawn line holds its width
		// — and a gear with something to say wears that line `BOLD` times
		// heavier (`@utils/news`): the same outline, more of it, never a mark
		// beside it.
		const thin = off
			? (0.25 * pxmu) / k
			: lerp(
					0.25,
					crv ? crv.w * 0.0025 : 0.25,
					clamp01((k - pxmu) / ((s_map || 1) - pxmu + 1e-9)),
				);
		lead_el?.style.setProperty(
			"stroke-width",
			thin * (says.includes(traveler.name) ? BOLD : 1),
		);
	}

	/**
	 * `css_set`, one storey up — and the storey is the whole point.
	 *
	 * These three go on the *document* element, because islands are their own
	 * Svelte roots and nothing else reaches them. That makes them unregistered
	 * custom properties on `:root`, which inherit: writing one invalidates the
	 * inherited style of every element in the document, and two of them are laid
	 * out against (`.corner`'s box, `.honesty`'s offset, every island's padding
	 * under the notch discipline), so the invalidation takes layout with it.
	 *
	 * This ran unchecked on every frame of every island's resting pose. Two of
	 * the three don't change between resizes and the third only moves while the
	 * gear is actually out there — so the check is nearly always a skip, and what
	 * it skips is a whole-document restyle.
	 */
	let prev_root = {};
	const root_set = (name, val) => {
		if (prev_root[name] === val) return;
		prev_root[name] = val;
		document.documentElement.style.setProperty(name, val);
	};
	// Home clears all three itself (`Shell.svelte`) — behind this cache's back,
	// necessarily, since it is a different root. Forget what we knew on the way
	// in, or the first parked frame on the way out agrees with a value that is no
	// longer there and the island lays out under a serration it can't see.
	$: if (home) prev_root = {};

	/**
	 * What the parked pose is covering, for the island to lay out around.
	 *
	 * The corner's two follow the gear — out on a visit, and all the way to
	 * nothing when it leaves for a berth, which is the same motion carried on to
	 * its end. The serration's does not: it is a hairline every island budgets
	 * for permanently, and taking eight pixels back for the length of a takeover
	 * would reflow the room *behind* the takeover for a strip nobody can see.
	 */
	function notch(x, sunk) {
		const serr = px(p.h, CK);
		const w = Math.max(0, px(x + p.tip, CK));
		root_set("--serration-h", `${serr}px`);
		root_set("--gear-notch-w", `${w}px`);
		root_set(
			"--gear-notch-h",
			`${w > 0 ? px(p.r + sunk * x_drop(CK) + p.tip, CK) : serr}px`,
		);
	}

	// the finish loop the rack's grain rides — as in `Gears.svelte`
	$: conveyor = crv
		? { D: crv.rim.D, slides: [Math.sign(crv.rack_slide) * crv.rim.D] }
		: null;
	$: conv_dur = conveyor ? (DUR * conveyor.D) / (P * STEP) : 1;

	/** the machine's body is on stage in these poses (the traveler always is).
	 *  A dive from home is solo — the curve is never on stage, only the
	 *  traveler growing to cover the screen. */
	$: staged =
		mode === "opening" ||
		mode === "open" ||
		mode === "closing" ||
		(mode === "dive" && !home);

	/** The dive's stage material (docs/ui/plan.md, "the dialect"): while
	 *  the screen is the gear, the island being entered plays its atoms on the
	 *  face, in its own hue — the same tuned choreography the shell's slab plays
	 *  for plain crossings. Cover only: the grow is too fast to read anything,
	 *  and the recede should land on the island's real first screen, not a
	 *  splash. Skipped under reduced motion, where the cover holds no frames. */
	$: dive_dialect =
		mode === "cover" && dv && dv.name in DIALECTS && !reduce.matches ? dv.name : null;
	/** the dialect's clock is the cover's *hold* — the calm wait at 60Hz — not
	 *  the out-fade too: auth closes its ring in the cycle's last quarter, and a
	 *  clock that runs into the fade has the circle drawing while the face
	 *  dissolves. Ending at the earliest recede means the choreography is done
	 *  before anything starts leaving. A slow box holds longer; `loop={false}`
	 *  keeps the finished picture there instead of starting over. */
	const COVER_DUR = CALM.n / 60;
</script>

<div
	class="mach-layer"
	class:raised={staged || mode === "dive" || mode === "cover" || mode === "recede" || fb_open}
	bind:clientWidth={W}
	bind:clientHeight={H}
>
	<svg
		class="machine tone-{safety}"
		class:entering={!!ent}
		class:closing={mode === "closing"}
		class:busy={mode !== "open"}
		viewBox="0 0 {W || 1} {H || 1}"
		preserveAspectRatio="xMidYMid meet"
		aria-hidden={mode === "parked" || mode === "berthed" ? "true" : undefined}
		bind:this={svg}
	>
		<!-- the serration: the parked frame, in the household's hue. Its root
		     line is the top edge, so all that ever shows is a tooth. -->
		<g class="serr-layer" style="opacity:var(--serr-op, 1)">
			<g transform="scale({pxmu})" stroke-width="0.25">
				{#if p}
					<g class="serration"><path d={p.serration} /></g>
				{/if}
			</g>
		</g>

		<!-- the overlay's machine, mapped into its anchored column (`tx`, which
		     follows `side`): the same solve, the same parts, as the old overlay
		     drew — minus its head, which is the traveler below. -->
		{#if crv && staged}
			<g
				transform="translate({tx} 0) scale({s_map})"
				stroke-width={crv.w * 0.0025}
				style="--bsw:{crv.w * 0.0025 * BOLD}"
			>
				<!-- svelte-ignore a11y-click-events-have-key-events a11y-no-static-element-interactions -->
				<g style="opacity:var(--rack-op, 0)" on:click={on_frame}>
					<Frame href={frame_href}>
						<g>
							<Rack d={crv.rack} slide={crv.rack_slide} />
							<Grain
								d={crv.rim.grain[0]}
								D={conveyor.D}
								slide={conveyor.slides[0]}
							/>
						</g>
					</Frame>
				</g>
				<g style="opacity:var(--others-op, 1)">
					{#each crv.gears as g, i (g.name)}
						{#if g.name !== traveler?.name && mode !== "opening"}
							{@const e = eposes?.[i]}
							<a
								href={g.href}
								class="app"
								style="--h:calc(var(--hue) + {g.hue})"
								title={g.label}
								on:click={(ev) => on_gear(ev, g, i)}
							>
								<g
									class="place"
									opacity={e ? e.opacity : mode === "opening" ? 0 : undefined}
									style="transform:translate({e ? e.at[0] : g.at[0]}px,{e
										? e.at[1]
										: g.at[1]}px)"
								>
									<g
										class="gear"
										class:bold={says.includes(g.name)}
										style="--turn:{g.turn}deg;--spin:{e ? e.spin : 0}deg;"
									>
										<path d={g.path} />
									</g>
									<circle r={g.r} class="hit" />
									<text class="tag" font-size={g.font} dy={TEXT_DY}
										>{g.label}</text
									>
								</g>
							</a>
						{/if}
					{/each}
				</g>
			</g>
		{/if}

		<!-- the traveler: this island's gear — the corner crescent, the flight,
		     the curve's head and the dive's disc are all this one node. Its
		     transform is painted, not templated: one style write per frame. -->
		{#if traveler}
			<a
				class="lead"
				class:live={mode === "open" && seated}
				class:plated
				href={traveler.href}
				style="--h:calc(var(--hue) + {traveler.hue});opacity:var(--lead-op, 1)"
				title={(family ? `${traveler.label} — ${family}` : traveler.label) +
					(says.includes(traveler.name) ? " — has news" : "")}
				bind:this={lead_el}
				on:click={on_lead}
			>
				<g class="metal" bind:this={lead_metal}>
					<path d={traveler.path} />
				</g>
				<!-- the chrome's cheat: the teeth turn, the word does not. The cap
				     is the parked pose's and fades with the serration. -->
				<circle
					class="cap"
					r={traveler.r * 0.62}
					style="opacity:var(--cap-op, 1)"
				/>
				<text
					class="tag"
					font-size={traveler.font}
					dy={TEXT_DY}
					style="opacity:var(--lead-tag, 1)">{traveler.label}</text
				>
				<!-- the berth's face — pip and word — in one group that undoes the
				     berth's scale, so everything inside is in the mark's own px -->
				{#if face}
					<g transform="scale({1 / berth_k})">
						<!-- the pip: tone, visit and jam on one disc, painted (`pip`).
						     Cut in half by the border, like the crescent it sits on. -->
						<g class="pip" class:on={mode === "berthed"} bind:this={pip_el}>
							<circle class="pip-tone" r="1" />
							<circle class="pip-jam" r="1" bind:this={pip_jam} />
							<circle class="pip-gap" r="1" bind:this={pip_gap} />
						</g>
						<!-- …and the word, which is the flat one bent onto the half that
						     shows. The guide is drawn for its geometry only: a `<text>` on
						     a `<textPath>` has its own x/y ignored, so the path *is* the
						     position (`Rim.svelte`). -->
						{#if berth_word}
							<path id={arc_id} class="pin" d={berth_word.d} />
							<!-- the ruler: the same word, flat and bare, laid out but never
							     shown — a `<textPath>` can't be trusted to measure itself
							     (`word_measure`) -->
							<text
								class="tag"
								font-size={BERTH_FONT}
								visibility="hidden"
								aria-hidden="true"
								style="letter-spacing:0"
								bind:this={word_el}>{traveler.label}</text
							>
							<!-- centred on the guide with an explicit dy — a `dy` on the
							     text itself doesn't reach into a textPath everywhere, so it
							     rides a tspan inside (see TEXT_DY) -->
							<text
								class="tag berth-tag"
								font-size={berth_word.font}
								style="opacity:var(--berth-tag, 0);letter-spacing:{berth_word.track}px"
							>
								<textPath href="#{arc_id}" startOffset={berth_word.start}
									><tspan dy={TEXT_DY}>{traveler.label}</tspan></textPath
								>
							</text>
						{/if}
					</g>
				{/if}
			</a>
		{/if}
	</svg>

	<!-- the dive's plate: the traveler as a texture while it is bigger than the
	     screen (`draw_plate`). *After* the svg, because in the svg the traveler
	     is painted last — over the serration — and before the atoms, which are
	     the face painted on it. -->
	{#if dv}
		<canvas class="plate" class:on={plated} bind:this={plate_el}></canvas>
	{/if}

	<!-- the dialect on the gear's face: the cover is a solid disc in the
	     island's ground, so the atoms are the only thing moving — the island
	     announcing itself while it mounts behind. The out-fade plays over the
	     recede's first frames, so the face dissolves onto the real screen. -->
	{#if dive_dialect}
		<div
			class="dive-atoms"
			style="--hue-offset: {traveler?.hue ?? 0}"
			in:fade={{ duration: 150 }}
			out:fade={{ duration: 200 }}
		>
			<Atoms
				dialect={dive_dialect}
				loop={false}
				strip={false}
				knobs={{ duration: COVER_DUR }}
			/>
		</div>
	{/if}

	<!-- the corner is reserved for this and nothing else — the launcher's
	     self-teaching hitbox, generous and invisible -->
	{#if mode === "parked" || mode === "closing"}
		<button
			class="corner"
			class:right={corner_right}
			type="button"
			aria-label={family ? `Open the launcher — ${family}` : "Open the launcher"}
			on:click={() => dispatch("open")}
		></button>
	{/if}

	<!-- The sound: a transport while something is playing (`@stores/sound`).
	     One tap is play/pause; the hairline is the position; the `›` follows
	     the item's own home when it has one. It is an overlay, not furniture:
	     the island lays nothing out around it. -->
	{#if transport}
		<div class="transport" class:right={transport_side === "right"} data-play="transport">
			<button
				class="tp-go"
				type="button"
				on:click={() => sound_toggle()}
				aria-label={$sound.playing ? "Pause" : "Play"}
				title={$sound.title || "Playing"}
			>
				{#if $sound.playing}<span class="tp-pause" aria-hidden="true"></span>{:else}<span class="tp-play" aria-hidden="true"></span>{/if}
				<span class="tp-rail" aria-hidden="true"
					><i style={`width:${progress}%`}></i></span
				>
			</button>
			{#if $sound.href}
				<a
					class="tp-open"
					href={$sound.href}
					title={$sound.title ? `Open ${$sound.title}` : "Open"}
					aria-label={$sound.title ? `Open ${$sound.title}` : "Open"}
					><span aria-hidden="true">›</span></a
				>
			{/if}
		</div>
	{/if}

	<!-- the box the curve declined: the old overlay, whole, as a crossfade -->
	{#if !crv && fb_open}
		<div class="stage" class:mirror transition:fade={{ duration: 200 }}>
			<Gears
				variant="hero"
				{sizes}
				{says}
				{frame_href}
				layout={mirror ? "curve-inv" : "curve"}
				lead={entry?.name}
				entrance={fb_n}
				clip={false}
			/>
		</div>
	{/if}
</div>

<style>
	/* One layer for every pose. Fixed and full-bleed: the serration spans the
	   screen, the overlay column anchors to the machine's own edge, and the
	   flight crosses the whole thing. Transparent to the pointer by default —
	   only the corner, the gears and the frame opt in. */
	.mach-layer {
		position: fixed;
		inset: 0;
		z-index: 3;
		pointer-events: none;
		/* An island's view transitions play in the top layer, above every z this
		   document can ask for — so a grid swap (kurji's) would bury the gear for
		   its whole beat, which is exactly when the gear has news: the save that
		   triggered the swap is the save the gear rolls in to report. A name makes
		   this layer a group of its own up there (the SelectedButtons rule); the
		   island that runs the transition stacks and un-fades it (see All.svelte).
		   Inert anywhere no transition runs. */
		view-transition-name: machine;
		/* …and clipped to its box, or the capture isn't. A snapshot includes ink
		   overflow, and the gear paints past the viewport whenever it pokes out
		   of the corner — enormously so mid-cover — so the captured image ran
		   bigger than the group and the browser's default image sizing rescaled
		   it: the screen-filling gear flashed shrunk-to-fit (teeth kissing the
		   edges), the parked one jumped sideways. Everything past the viewport
		   is invisible anyway; clipping costs nothing and makes every capture
		   exactly this box. */
		overflow: clip;
	}
	/* …and over the veil the moment anything is on stage. The veil is the
	   shell's (z 10); the machine plays above it. */
	.raised {
		z-index: 11;
	}
	.machine {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		overflow: visible;
		fill: var(--background);
		stroke: var(--text-main);
		/* the one clock's readings, written by the rAF */
		--phi: 0;
		--phiu: 0;
		--phi2: 0;
		--spin: 0deg;
		--slide: 0;
		/* the machine takes the app's tilt (so the serration and the gears ride
		   the island's hue), and the launcher's rack is the one surface that
		   stays talebox: --rim-h is pinned to --hue, not --h */
		--rim-h: var(--hue);
		--rim: oklch(var(--rim-l) calc(var(--c-acc) * var(--rim-cm)) var(--rim-h));
	}
	:global(.machine text) {
		fill: var(--text-main);
		stroke: none;
		text-anchor: middle;
		pointer-events: none;
	}
	/* The serration carries safety: warn/bad are the household's alarm
	   colours, and ok is themed to the app's own hue (the tilt this island
	   took) — so the colour along the top edge is the colour you're in when
	   all is well, and the one thing that overrides it is trouble. */
	.serration {
		fill: var(--tone);
		fill-opacity: 0.2;
		stroke: var(--tone);
		transform: translateX(calc(var(--slide) * 1px));
		will-change: transform;
	}
	.tone-ok {
		--tone: var(--serration);
	}
	.tone-warn {
		--tone: var(--tone-warn);
	}
	.tone-bad {
		--tone: var(--tone-bad);
	}
	/* the others: `Gears.svelte`'s gears, verbatim — same classes, same
	   clock, same hygiene */
	.place {
		/* positions re-render only on a re-solve; the entrance writes these
		   every frame itself, so no transition may chase it */
		transition: none;
	}
	.gear {
		transform-origin: 0 0;
		transform: rotate(calc(var(--phiu) * var(--turn) + var(--spin)));
		will-change: transform;
		stroke: oklch(var(--sel-l, 0.85) calc(var(--c-acc) * var(--sel-cm, 0.5)) var(--h));
	}
	.hit {
		fill: transparent;
		stroke: none;
	}
	.busy .hit {
		pointer-events: none;
	}
	.tag {
		fill: oklch(
			var(--sel-l, 0.85) calc(var(--c-acc) * var(--graffiti, 0.5)) var(--h, var(--hue))
		);
		font-weight: bold;
	}
	.app,
	.app:visited,
	.lead,
	.lead:visited {
		color: inherit;
		text-decoration: none;
		pointer-events: auto;
	}
	.app .gear path {
		fill: #fff;
		fill: var(--background);
	}
	/* A gear in the rack with something to say (`says`, `@utils/news::BOLD`):
	   the same outline at twice the ink, exactly as home's hero draws it. The
	   width is the box's own stroke-width times `BOLD` (`--bsw`), set on the
	   group that maps the whole overlay, so the mark keeps its proportion. */
	.gear.bold {
		stroke-width: var(--bsw);
	}
	.app:hover .gear path {
		fill: #f2f2f2;
		fill: oklch(var(--hov-l, 0.94) calc(var(--c-acc) * var(--hov-cm, 0.3)) var(--h));
	}
	/* a gear in flight is not a target; neither is anything on its way out —
	   only `mode === "open"` makes the curve interactive, so a click during
	   the flight (or a dive, or the recede) falls through to the veil */
	.busy .app {
		pointer-events: none;
	}
	.busy :global(.frame[href]) {
		pointer-events: none;
	}
	:global(.machine .frame[href]) {
		pointer-events: auto;
	}
	/* the traveler: painted, not templated — see `paint` */
	.lead {
		pointer-events: none;
		will-change: transform;
	}
	.lead.live {
		pointer-events: auto;
		cursor: pointer;
	}
	.metal {
		transform-origin: 0 0;
		will-change: transform;
		stroke: oklch(var(--sel-l, 0.85) calc(var(--c-acc) * var(--sel-cm, 0.5)) var(--h));
	}
	/* While the plate is up the gear *is* the plate, and the svg node stands
	   all the way down — not just the two flat fills. The label was left in at
	   first, on the grounds that a word is small; it isn't, at this scale, and
	   keeping it cost two thirds of what the fix had just bought back. An empty
	   subtree is the point: nothing to raster, and nothing to invalidate when
	   `paint` moves the node. See `draw_plate`. */
	.lead.plated {
		display: none;
	}
	/* The plate itself — sized, centred and transformed from JS, because every
	   number it needs is the one `paint` already has. `will-change` is not a
	   hint here, it is the fix: it is what buys the layer the compositor scales
	   instead of the CPU re-rastering. */
	.plate {
		position: absolute;
		left: 0;
		top: 0;
		visibility: hidden;
		pointer-events: none;
		will-change: transform;
	}
	.plate.on {
		visibility: visible;
	}
	.metal path {
		fill: #fff;
		fill: var(--background);
	}
	.lead.live:hover .metal path {
		fill: #f2f2f2;
		fill: oklch(var(--hov-l, 0.94) calc(var(--c-acc) * var(--hov-cm, 0.3)) var(--h));
	}
	.cap {
		fill: var(--background);
		stroke: none;
	}
	/* The pip — see `pip`. Three discs because it says three things and each is
	   a different ramp: the tone underneath, trouble's colour over it, and the
	   daylight bored out of the middle. All scaled about the axle, which is the
	   local origin, exactly as `.metal` rotates about it.

	   It arrives with the gear and leaves before it, in CSS, for the same reason
	   the word does: nothing here meshes with anything, so nothing here belongs
	   on the machine's clock. */
	.pip {
		transform-origin: 0 0;
		opacity: 0;
		transition: opacity 0.2s linear;
		will-change: transform;
	}
	.pip.on {
		opacity: 1;
	}
	.pip circle {
		stroke: none;
		transform-origin: 0 0;
	}
	.pip-tone {
		fill: var(--tone);
	}
	.pip-jam {
		fill: var(--tone-bad);
		opacity: 0;
	}
	.pip-gap {
		fill: var(--background);
		transform: scale(0);
	}
	/* drawn for its geometry only — a text guide, as on the rim */
	.pin {
		fill: none;
		stroke: none;
	}
	/* The word arrives once the gear has, and leaves before it does: the fade is
	   CSS because it is the one thing here that isn't on the machine's clock —
	   nothing meshes with a word. */
	/* start, not middle: the tracking lands after the last letter too, and a
	   centred anchor would count that trailing gap and sit the word half a space
	   off. The solve centres the ink itself, via `startOffset`. Outranks the
	   global `.machine text` rule on specificity, which is the whole reason that
	   one is left at one class. */
	.berth-tag {
		text-anchor: start;
		transition: opacity 0.2s linear;
	}

	.corner {
		position: absolute;
		top: 0;
		left: 0;
		width: max(44px, var(--gear-notch-w, 0px));
		height: max(44px, var(--gear-notch-h, 0px));
		padding: 0;
		margin: 0;
		border: 0;
		background: none;
		pointer-events: auto;
		cursor: pointer;
		/* **The hitbox is invisible, and stops being drawn at all.** Chrome paints
		   its own tap highlight over a tapped button — a rectangle the size of
		   this box, `max(44px, var(--gear-notch-*))`, which on a dark island
		   reads as a pale plate standing under the gear with nothing in it
		   (owner, 2026-10-06: *even the corner gear shows some kind of artifact
		   in the tap area*). Nothing in this file draws it: the box has no ground
		   and no border, and no sheet sets this property anywhere. The *visible*
		   gears keep the browser's highlight on purpose (`Gears.svelte`) — there
		   the box is the control, and a tap on it should say so. */
		-webkit-tap-highlight-color: transparent;
	}
	/* the island's own corner: the decree follows the registry (see `seat_x`) */
	.corner.right {
		left: auto;
		right: 0;
	}
	/* **The sound's corner** (`@stores/sound`): a pill on the end of the top
	   edge the parked gear does not own, under the serration. It is an overlay
	   — no island pays for it — and its colours are the island's own ground and
	   ink, so it reads on both the light and the darkroom pages. Only its two
	   controls answer the pointer; the wrapper lets taps through. */
	.transport {
		position: absolute;
		top: calc(var(--serration-h, 6px) + 8px);
		left: 10px;
		display: flex;
		align-items: center;
		gap: 4px;
		pointer-events: none;
	}
	.transport.right {
		left: auto;
		right: 10px;
	}
	.transport :is(button, a) {
		pointer-events: auto;
	}
	.tp-go {
		display: flex;
		align-items: center;
		gap: 8px;
		height: 26px;
		padding: 0 10px;
		margin: 0;
		border: 1px solid var(--border);
		border-radius: 999px;
		background: var(--background-transparent, var(--background));
		color: var(--text-main);
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.tp-play {
		width: 0;
		height: 0;
		border-left: 0.5em solid currentColor;
		border-top: 0.32em solid transparent;
		border-bottom: 0.32em solid transparent;
		margin-left: 0.1em;
	}
	.tp-pause {
		width: 0.45em;
		height: 0.6em;
		border-left: 0.17em solid currentColor;
		border-right: 0.17em solid currentColor;
	}
	.tp-rail {
		width: 42px;
		height: 2px;
		border-radius: 1px;
		background: var(--border);
		overflow: hidden;
	}
	.tp-rail i {
		display: block;
		height: 100%;
		background: currentColor;
		opacity: 0.75;
	}
	.tp-open {
		display: grid;
		place-items: center;
		width: 26px;
		height: 26px;
		border: 1px solid var(--border);
		border-radius: 50%;
		background: var(--background-transparent, var(--background));
		color: var(--text-main);
		text-decoration: none;
		font-size: 1rem;
		line-height: 1;
		-webkit-tap-highlight-color: transparent;
	}
	@media (max-width: 360px) {
		.tp-rail {
			width: 28px;
		}
	}
	/* the dive's stage: centered on the covering disc (the gear's center is
	   W/2, H/2 in this pose) — the shell slab's box, on the machine's cover */
	.dive-atoms {
		position: absolute;
		top: 50%;
		left: 50%;
		transform: translate(-50%, -50%);
		width: min(460px, 60vw);
		pointer-events: none;
	}
	/* the fallback's stage: the old overlay's box, verbatim */
	.stage {
		position: absolute;
		top: 0;
		right: 0;
		bottom: 0;
		width: min(100%, 800px);
		pointer-events: auto;
	}
	.stage.mirror {
		right: auto;
		left: 0;
	}
	@media (prefers-reduced-motion: reduce) {
		.serration,
		.gear,
		.metal,
		.lead,
		.pip {
			will-change: auto;
		}
	}
</style>
