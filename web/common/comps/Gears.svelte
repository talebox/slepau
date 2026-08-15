<script>
	/**
	 * The one gear component (docs/ui/plan.md, "The gears").
	 *
	 * One gear per slepau this box carries, meshed as one machine. Nothing is
	 * drawn by hand: `@utils/gears` solves every position, phase and speed
	 * from one number per gear — its tooth count — so the picture stays true
	 * when an island is added, removed, or grown. The math is proved in
	 * `gears.test.js`; this file only decides what to show.
	 *
	 * Two layouts, picked by viewport:
	 *   - wide   → the planetary ring: app gears mesh *inside* the talebox
	 *              ring, all turning the same way (internal meshing).
	 *   - narrow → the ring unrolled: two vertical racks with the app gears
	 *              chained between them — one serpentine, so nothing is
	 *              disjoint. The solver picks the rack spacing and fold that
	 *              draw the biggest gears in the box it is given.
	 *
	 * Both layouts speak the same units (the gear module), render in the one
	 * <svg> below, and place every gear by a transform of a path centred on
	 * its own origin — so a gear's size is identical across layouts by
	 * construction, its DOM node survives a layout switch (the {#each} is
	 * keyed by name), and any re-solve glides there via `transition` while
	 * everything keeps turning. That is the groundwork for the full morph;
	 * what remains of it is tweening the viewBox between the two shapes.
	 *
	 * There is exactly one clock. Every turn and slide is a pure function of
	 * --phi, the machine-cycle fraction a rAF loop advances — never a CSS
	 * animation. An element with its own timeline gets its own epoch, and two
	 * epochs that disagree by a quarter tooth is a machine that grinds: it
	 * happened on layout switches, when recreated racks restarted at t=0
	 * against gears that had been turning since page load. One clock makes
	 * desync unrepresentable — re-solves, branch swaps and background tabs
	 * all stay meshed, because the solver's guarantee holds at *every* phi.
	 *
	 * The machine measures its box to choose a fold, so it needs a real one.
	 * The contract is one line: **put it in a positioned box of the size you
	 * want** — it insets itself into that and takes all of it. `#app` on the
	 * guest door and `#island` in the shell are both exactly that.
	 *
	 * `variant`:
	 *   - "hero" — labelled, tappable. The launcher: the home island, the
	 *              overlay and the guest door.
	 *   - "mark" — unlabelled, non-navigating.
	 *
	 * The planets are always the anchors; the *frame* is one too wherever it
	 * has somewhere to go (`frame_href`), which is the overlay's answer to the
	 * old crux — see docs/ui/chrome.md, "The overlay".
	 *
	 * Liveness: every slepau answers `GET /health` — grafted on in
	 * `Slepau::bind`, so it exists by construction and sits outside every
	 * service's rate limiter, authenticator and timeout. It carries
	 * `access-control-allow-origin: *` because in the subdomain shape the
	 * chrome asking is a different origin from the box answering.
	 *
	 * What we read is the *absence* of an answer: a 502 from the proxy, a
	 * refused connection or a timeout all mean that gear is down. Only a 200
	 * says up. A gear we haven't heard about yet is drawn as up — the machine
	 * must not flash a dead box on every load.
	 *
	 * A down gear dims; it does not stop. Stopping one gear of a mesh draws a
	 * jam — a claim about the whole machine — when what happened is that one
	 * service isn't answering.
	 */
	import { onMount, onDestroy } from "svelte";
	import { app_href, BASE_TEETH } from "@stores/registry";
	import {
		solve_ring,
		solve_train,
		solve_curve,
		STEP,
		P,
		PAD,
		ADD,
		DED,
		BACK,
	} from "@utils/gears";
	import {
		KNOBS as ENT,
		start as ent_start,
		advance as ent_advance,
		pose as ent_pose,
		done as ent_done,
		frame_in,
	} from "@utils/entrance";

	/** "hero" (labelled, tappable) or "mark" (bare) */
	export let variant = "hero";
	/**
	 * The guest door's pose: the train snaps up under the top edge and its
	 * racks fade out at the bottom, running into the pitch below instead of
	 * ending at a frame. Off in the shell, where the machine owns its box.
	 */
	export let door = false;
	/**
	 * name → relative gear size, 1 = default. The one knob: later this comes
	 * from how much each island actually holds, and the machine re-solves.
	 */
	export let sizes = {};
	/** Below this width the ring unrolls into the train. */
	export let narrow_at = 800;
	/**
	 * Narrow, hang the gears off **one** rack along a curve instead of running
	 * them between two — the overlay's pose (docs/ui/chrome.md, "The overlay").
	 *
	 * Not a third layout on a whim: the overlay's frame is the *serration*,
	 * conserved, and a serration is one rack. One rack is one driver, one
	 * driver is one free phase, and a chain with one free phase can be laid
	 * along any shape at all — which is what lets the curve be drawn rather
	 * than solved for. The two-rack train can't take a drawn shape, because its
	 * second rack is a second equation and the layout is what pays it.
	 *
	 * Off everywhere else, and deliberately not on home: two racks running
	 * opposite ways is what unrolling a ring *means*, and home is the ring.
	 */
	export let curve = false;
	/**
	 * Whose gear leads — the island you are in. On the curve it takes the head:
	 * the seat on the rack at the bottom-right, which is the corner a thumb is
	 * already in and the one the entrance comes from.
	 *
	 * Only the curve reorders. The ring and the train keep registry order on
	 * purpose: a launcher whose items move is a launcher you can't learn, and
	 * the shortcut to the app you're in is that you're already in it. The curve
	 * is the exception because its head isn't a position, it is a *seat* — the
	 * one gear that meshes the driver — and the nearest thing to hand should be
	 * the thing you came from.
	 */
	export let lead = null;
	/**
	 * Force a layout: "ring" | "train", or null to ask the viewport, which is
	 * what every real caller does. The playground sets it, because comparing the
	 * two poses by resizing the window is not comparing them.
	 */
	export let layout = null;
	/**
	 * Islands whose work isn't saved (docs/ui/chrome.md, "Home is the machine
	 * unfolded"). Their gear *drops out of mesh* — retracted off its bearing,
	 * off-pitch, still — while the rest turn, so "is everything saved,
	 * everywhere" is answered at a glance with no new vocabulary.
	 *
	 * Where it goes and how far is `gears.js`'s answer, not a guess: the
	 * shortest hop that leaves every partner a visible gap. In the train that
	 * hop is sideways, off the line of the chain, and the gears downstream of
	 * it honestly stop — a half-stopped train reads "something upstream is
	 * stuck", which is exactly what happened.
	 *
	 * The trap this is built around: the reduced-motion frame is *already* a
	 * frozen machine, so stillness alone can never be the signal. The geometry
	 * carries it; stillness only reinforces.
	 */
	export let jams = [];
	/**
	 * The other reading of the same fact, for comparison: in a real mesh one
	 * jammed gear stops everything. Honest, dramatic, and possibly far too
	 * alarming for one unsaved draft — which is why both are here.
	 */
	export let stop = false;
	/**
	 * The household, on the frame: "ok" | "warn" | "bad", or null to leave the
	 * frame in the page's own ink. Hue is the safety channel and it lives on the
	 * frame — the ring here, the serration in the chrome — never on a gear,
	 * which carries sync. Different elements, so the two greens can't be
	 * confused.
	 */
	export let safety = null;
	/**
	 * The frame's word, etched: an inverted bevel by geometry, never a filter.
	 *
	 * Off by default. It is a real cut — three copies riding three arcs — and it
	 * works, but at this type size the tradeoff it demands (see the tones in
	 * water.css) never settled into something both convincingly cut *and*
	 * comfortably readable. Kept, because the geometry is right and the day the
	 * rim carries bigger type it will simply be correct.
	 */
	export let etch = false;
	/**
	 * How deep that cut is, as a fraction of the word's cap height: how far the
	 * groove's two walls sit either side of its floor.
	 *
	 * Geometry, not CSS — a `<text>` on a `<textPath>` ignores its own x/y, so
	 * each wall rides its own arc. Exposed because it and the etch's tones
	 * (--etch-d &co) only make sense turned together: loud tones on a hairline
	 * offset reads as ink, quiet tones on a wide one reads as a blur, and only
	 * seeing both move at once tells you which you have. /web/hue turns it.
	 */
	export let cut = 0.1;
	/**
	 * The rim's finish: how many short notches are scattered over its band, and
	 * how long they are as a fraction of the band's width.
	 *
	 * Concentric turning marks were the first try and were wrong: perfectly
	 * rotationally symmetric, so they held dead still while the ring turned and
	 * read as a drawn diagram rather than a worked surface. Scattered marks
	 * turn *with* the metal, which is the whole difference. 0 for a plain rim.
	 */
	export let grain = 100;
	export let grain_len = 0.18;
	/**
	 * …and how much room the rim's words get: the share of each word arc the
	 * finish stays off, so no notch ever sits behind a letter. The words turn
	 * with the rim, so this is a fixed wedge in the metal's own frame.
	 */
	export let clear = 0.2;
	/** and the gears' labels, graffiti: how far towards loud they go (0…1) */
	export let graffiti = 0.5;
	/**
	 * Where the frame goes — the ring, or the racks it unrolls into. Null
	 * leaves it what it has always been: the machine's own body, not a link.
	 *
	 * This is the overlay's crux, reversed (docs/ui/chrome.md, "The overlay").
	 * The old rule was that the ring is talebox and the *chrome's* mark is the
	 * way to it — which stops being true the moment the chrome's mark is what
	 * opened the launcher. So inside the overlay the ring is the anchor: it is
	 * already labelled and already state-truthful, and the metaphor flattening
	 * a little ("talebox is one of the things you can tap") is paid knowingly.
	 *
	 * On home it stays null — you are already standing in it.
	 */
	export let frame_href = null;
	/**
	 * Roll the machine in (docs/ui/chrome.md, "The entrance").
	 *
	 * A **nonce**, not a flag, and that is the whole of the doc's "motion on the
	 * first solve is a bug": a boolean would make the entrance a property of
	 * *being open*, and every re-solve — a resize, a size arriving, a layout
	 * switch — would be indistinguishable from intent. A number the caller bumps
	 * can only mean somebody did something. Zero never plays, so home doesn't.
	 */
	export let entrance = 0;
	/**
	 * …and what to roll it in with. Null takes the settled ones; `/play` passes
	 * its sliders. Same split as the chrome's `knobs`, for the same reason — the
	 * shell should end up passing none of them.
	 */
	export let ent_knobs = null;

	// BASE_TEETH (a size-1 gear) is the registry's: the chrome draws one of
	// these gears on its own and has to arrive at the same tooth count.
	const DUR = STEP * 0.85; // seconds per cycle — one cycle is STEP teeth

	// Hue offsets per app (docs/ui/plan.md, "Color"). Talebox sits on the
	// main hue; each island fans ±15.
	const HUE = {
		talebox: 0,
		auth: 15,
		chunk: -15,
		media: 30,
		vreji: -30,
		samn: 45,
		zarci: -45,
	};

	const cap = (s) => s[0].toUpperCase() + s.slice(1);
	/** An app's door with no trailing slash, in whichever shape we're served. */
	const door_of = (n) =>
		(globalThis.HOSTS?.[n]?.href ?? `/${n}/`).replace(/\/$/, "");
	const host = globalThis.location?.host ?? "";

	// ── which islands this box carries ──
	const carry = (() => {
		const hosts = globalThis.HOSTS ?? {};
		return ["auth", "chunk", "media", "vreji"]
			.filter((n) => hosts[n])
			.map((n) => ({
				name: n,
				label: cap(n),
				// Straight to the app, never the app's front door: a gear is a
				// member's way into the thing, and `/` is the guest pitch they'd
				// only be bounced off.
				//
				// Through the registry, so that inside the shell a gear for an
				// app that has *become* an island stays in the shell. Otherwise
				// the most obvious way to reach chunk is the one way that
				// guarantees a cross-origin page load — new document, new
				// bundle, new socket — and the island machinery never gets
				// asked. Apps that haven't adopted still get their own door.
				href: app_href(n, "/app"),
				// The probe is always the real door: it asks whether *that*
				// service is answering, not whether this page can render it.
				health: door_of(n) + "/health",
				hue: HUE[n] ?? 0,
			}));
	})();
	/** name → true/false. Missing means "not asked yet", which draws as up. */
	let up = {};

	/**
	 * One round of probes. Cheap (a tiny no-store GET each), but not free, so
	 * it runs on mount, on a slow interval, and when the tab comes back —
	 * never while hidden, where the answer can't be seen anyway.
	 */
	const PROBE_EVERY = 30000;
	let probe_timer;
	async function probe() {
		if (globalThis.document?.hidden) return;
		await Promise.all(
			carry.map((a) =>
				fetch(a.health, { cache: "no-store" })
					.then((r) => (up[a.name] = r.ok))
					.catch(() => (up[a.name] = false)),
			),
		);
		up = up;
	}

	$: apps = carry.map((a) => ({
		...a,
		teeth: Math.max(10, Math.min(64, Math.round(BASE_TEETH * (sizes[a.name] ?? 1)))),
	}));

	// ── viewport ──
	let narrow = false;
	let mq;
	let on_mq;
	let box_w = 0;
	let box_h = 0;
	/**
	 * Whether a re-solve should *glide*.
	 *
	 * The train is solved from the measured box, and a box is only measured
	 * after the first paint — so the very first train is solved against 0×0
	 * and lands somewhere degenerate. With the glide on from the start, the
	 * arrival of the real size read as a re-solve and the gears flew in from
	 * off-screen on every load. The ring never showed it because it doesn't
	 * depend on the box at all, which is why this only ever happened narrow.
	 *
	 * So: the first placement is a cut, every one after it is a glide. Two
	 * frames, because the truthful position has to be painted before the
	 * transition is allowed to have an opinion about leaving it.
	 */
	let settled = false;
	$: if (box_w && box_h && !settled) {
		requestAnimationFrame(() => requestAnimationFrame(() => (settled = true)));
	}
	onMount(() => {
		mq = window.matchMedia(`(max-width: ${narrow_at}px)`);
		narrow = mq.matches;
		on_mq = (e) => (narrow = e.matches);
		mq.addEventListener("change", on_mq);

		probe();
		probe_timer = setInterval(probe, PROBE_EVERY);
		document.addEventListener("visibilitychange", probe);
	});
	onDestroy(() => {
		mq?.removeEventListener?.("change", on_mq);
		clearInterval(probe_timer);
		globalThis.document?.removeEventListener?.("visibilitychange", probe);
	});

	// ── the one clock (see header). Time-based fractions, so a paused tab
	// resumes ahead but never apart; frozen outright for reduced motion,
	// which leaves a readable, still-meshed frame at phi = 0. Rotations run
	// on the *unbounded* fraction (--phiu): a gear's cycle is a whole number
	// of teeth so the wrap is invisible either way, but the rim's name only
	// comes back around after a full revolution — wrapping it per machine
	// cycle would snap it home mid-spin.
	let svg;
	let raf;
	let reduce;
	let conv_dur = 1;
	// Nothing is under the pointer or the eye without one of these, and the
	// tick is pure JS + style writes — worth skipping outright rather than
	// discovering it's cheap. Both are just gates on the same clock, so
	// pausing/resuming can never desync it (see the header).
	let visible = true;
	let hidden = false;
	onMount(() => {
		reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
		const io = new IntersectionObserver(([e]) => (visible = e.isIntersecting));
		io.observe(svg);
		const on_vis = () => (hidden = document.hidden);
		document.addEventListener("visibilitychange", on_vis);

		const t0 = performance.now();
		let prev = t0;
		const tick = (t) => {
			// the same clock's *step*. The turning wants a reading and the entrance
			// wants a delta, but there is still only one of them — which is the
			// point: a schedule advanced by its own timer is the second epoch the
			// header is about. Capped, so a backgrounded tab doesn't return and
			// land the whole entrance in one frame.
			const dt = Math.min(0.05, (t - prev) / 1000);
			prev = t;
			if (!reduce.matches && visible && !hidden && !stop) {
				const s = (t - t0) / 1000;
				phiu = s / DUR;
				svg.style.setProperty("--phi", phiu % 1);
				svg.style.setProperty("--phiu", phiu);
				svg.style.setProperty("--phi2", (s / conv_dur) % 1);
			}
			if (ent) {
				ent = ent_advance(ent, dt, reduce.matches);
				// …and then it is simply gone, which is what puts every gear back on
				// the solved frame: `pose` at t = dur *is* the seat, exactly.
				if (ent_done(ent)) ent = null;
			}
			raf = requestAnimationFrame(tick);
		};
		raf = requestAnimationFrame(tick);

		return () => {
			io.disconnect();
			document.removeEventListener("visibilitychange", on_vis);
		};
	});
	onDestroy(() => cancelAnimationFrame(raf));

	/**
	 * The clock's last reading, and the reading each stopped thing is held at.
	 *
	 * A gear that stops has to stop *where it was*, not snap back to the solved
	 * frame — so it gets a frozen sample of the one clock rather than a clock of
	 * its own. Same rule as the header's: nothing here has an epoch, and a
	 * stopped thing is still described in the running thing's time.
	 *
	 * Two things this has to get right, and both were wrong:
	 *
	 * - **The sample must not track the clock.** Written as `$: held = phiu`,
	 *   Svelte makes the clock a dependency and re-runs it every frame: the
	 *   "stopped" gear then follows the very clock it is supposed to have left,
	 *   and disengages while still turning. Reading `phiu` inside a call is what
	 *   keeps it out of the dependency list.
	 * - **It is per name, not one number.** A second jam ten seconds later must
	 *   not shunt the first gear forward to catch up with it.
	 */
	/**
	 * The entrance in flight, or null when the machine is simply sitting there.
	 *
	 * **The solve is passed in, and that is load-bearing.** Svelte orders
	 * reactive statements by what they *reference*, so a version of this that
	 * only mentioned the nonce had no reason to run after `gears` was
	 * recomputed — and didn't. Switching layout bumps the nonce and re-solves in
	 * the same flush, so the roll was built from the layout you just left and
	 * every gear flew to a seat that no longer existed. Naming `gears` here is
	 * what puts this downstream of the solve; the nonce is what stops it
	 * restarting on one.
	 */
	let ent = null;
	let played = 0;
	/** …and which solve the roll in flight was built from */
	let ent_of = null;
	$: begin(entrance, settled, gears, sol, ent_knobs);
	function begin(n, ready, gs, s, knobs) {
		if (!ready) return;
		if (n !== played) {
			played = n;
			ent_of = gs;
			// reduced motion cuts: the machine is already at a solved, meshed frame,
			// and the entrance's answer to that is to not happen
			ent =
				!n || reduce?.matches
					? null
					: ent_start(
							{ gears: gs, rails: s?.rails, frame: s?.frame, entry: s?.entry },
							knobs ?? ENT,
						);
		} else if (ent && gs !== ent_of) {
			// The machine re-solved under a roll already in flight — a resize, an
			// island arriving. What that roll describes is gone, and finishing it
			// would walk every gear to a seat from the old picture, so drop it and
			// let them land. A placement nobody asked for is a cut, which is the
			// same rule `settled` keeps.
			ent_of = gs;
			ent = null;
		}
	}
	/** every gear's place and extra turn this frame, or null for "seated" */
	$: eposes = ent ? gears.map((_, i) => ent_pose(ent, i)) : null;
	/** the frame fades in, and goes first. Racks never fly. */
	$: fin = ent ? frame_in(ent) : 1;

	let phiu = 0;
	let held = {};
	$: held = stopped_at(stopped);
	function stopped_at(stopped) {
		const out = {};
		stopped.forEach((n) => (out[n] = held[n] ?? phiu));
		return out;
	}

	$: ring = solve_ring(apps, cut, grain, grain_len, clear);
	$: train = solve_train(
		apps,
		box_w,
		box_h,
		door ? "top" : "center",
		grain,
		grain_len,
		clear
	);

	/**
	 * Who stops, once something has jammed.
	 *
	 * The ring drives its planets one by one, so a planet that leaves takes
	 * nothing with it.
	 *
	 * The train is a chain — but a chain with a driver at **each** end, because
	 * the two racks are the ring's own rim unrolled: one band, driven as one
	 * thing. So a break does not simply orphan everything to its right. Each
	 * side of the break keeps whichever rack it can still reach, and only a
	 * stretch cut off from *both* stops. A run that hangs off one rack only
	 * (`both: false`) has one end to lose, and loses it.
	 *
	 * The racks themselves never stop for a jam, for the same reason: nothing in
	 * the machine drives them. The rim does.
	 */
	$: jammed = new Set(jams);
	$: stopped = (() => {
		const out = new Set(jams);
		if (!runs.length || !jams.length) return out;
		for (const run of runs) {
			const n = run.gears.length;
			// where the run touches a rack: its head always, and the appointed
			// rider too when it reaches across
			const driven = [0, ...(run.both ? [run.rider ?? n - 1] : [])];
			const live = new Set();
			const walk = (from, step) => {
				for (let i = from; i >= 0 && i < n; i += step) {
					if (jammed.has(run.gears[i].name)) return; // a jam is a wall
					live.add(i);
				}
			};
			driven.forEach((d) => (walk(d, 1), walk(d, -1)));
			run.gears.forEach((g, i) => live.has(i) || out.add(g.name));
		}
		return out;
	})();
	/** a stopped gear — jammed, or cut off from every rack — is held */
	const frozen = (name, held) => (name in held ? `--phiu:${held[name]};` : "");
	$: host_font = Math.min(ring.size * 0.06, (ring.size * 0.55) / Math.max(host.length, 1));

	// the active layout, in the shared units all three solvers speak.
	//
	// The curve is asked *first* and answers null when the chain won't sit on
	// it — there is no search to widen, on purpose (one rack, one shape) — so
	// `curved` is the solver's answer and not the caller's wish, and a decline
	// falls through to the train exactly as it would have without the knob.
	$: want_curve = layout ? layout === "curve" : curve && narrow;
	// `solve_curve` seats apps[0] on the rack, so the order it is handed is the
	// design: your gear first, the rest climbing away from your hand.
	$: chain_apps = (() => {
		const i = lead ? apps.findIndex((a) => a.name === lead) : -1;
		return i > 0 ? [apps[i], ...apps.filter((_, j) => j !== i)] : apps;
	})();
	$: crv = want_curve ? solve_curve(chain_apps, box_w, box_h) : null;
	$: curved = !!crv;
	$: unrolled = curved ? false : layout ? layout !== "ring" : narrow;
	$: vb = curved ? crv.vb : unrolled ? train.vb : [ring.size, ring.size];
	$: gears = curved ? crv.gears : unrolled ? train.gears : ring.planets;
	// …and the solve behind them, for the one thing that needs more than the
	// gears: the entrance, which has to know what rails it may roll them in on.
	// The ring has none — its planets are inside their driver already.
	$: sol = curved ? crv : unrolled ? train : ring;
	// who a jam takes down with it. One run per driven chain — the curve brings
	// exactly one, which is why its answer is the simple one: a jam is a wall
	// and everything past it stops.
	$: runs = curved ? crv.runs : unrolled ? train.runs : [];

	// The rim names ride the machine. On the ring they turn with it (on the
	// unbounded fraction — see the clock). On the train each rack carries its
	// word the way the ring carries its own: one copy, travelling the rack's
	// whole length and wrapping around the end. The spacing D is the wrap
	// period — longer than the visible rack plus the word itself, so there is
	// never more than one on screen; slid by exactly D per loop, seamlessly.
	$: conveyor = (() => {
		const D = train.rim.D;
		return {
			D,
			y0: train.h / 2,
			dur: (DUR * D) / (P * STEP), // the teeth's own speed
		};
	})();
	$: conv_dur = conveyor.dur;
	// the door's veil covers one rack column: gutter, backing, tooth tips
	$: veil_w = PAD + DED + BACK + ADD + 0.5;

	// The train's instance badge, sized off the frame rather than a hole
	// (see the ring's host_font) — shrinks for a long hostname, capped so a
	// short one doesn't loom.
	$: train_host_font = unrolled
		? Math.min(
				Math.min(train.w, train.h) * 0.06,
				(Math.min(train.w, train.h) * 0.55) / Math.max(host.length, 1)
			)
		: 0;
</script>

<div class="gears-box" bind:clientWidth={box_w} bind:clientHeight={box_h}>
	<svg
		class="gears"
		class:safe={!!safety}
		viewBox="0 0 {vb[0]} {vb[1]}"
		preserveAspectRatio="xMidYMid meet"
		stroke-width={vb[0] * 0.0025}
		class:glide={settled}
		class:entering={!!ent}
		style={safety
			? `--tone:var(--tone-${safety});--rim-h:var(--tone-${safety}-h);--graffiti:${graffiti}`
			: `--graffiti:${graffiti}`}
		bind:this={svg}
	>
		{#if curved}
			<!-- The overlay's narrow pose: one rack up the right edge — the thumb's
			     edge — with the gears hung off it along a curve that sweeps to the
			     top-left. One driver, so the shape was drawn rather than solved for
			     (see `solve_curve`); the head is your own gear, at the bottom. -->
			<a
				class="frame"
				href={frame_href ?? undefined}
				title={frame_href ? "Talebox" : undefined}
				style="opacity:{fin}"
			>
				<g class="rack" style="--slide:{crv.rack_slide}px">
					<path d={crv.rack} />
				</g>
			</a>
		{:else if unrolled}
			<!-- the ring, unrolled: two racks and the serpentine between them -->
			<defs>
				<!-- the fade is *painted*, not masked — a mask makes the browser
				     re-rasterise the sliding racks into an offscreen tile every
				     frame, and leaves a one-pixel seam at that tile's edge. And it
				     is painted in the *page's* background — not the machine's own
				     --background fill — and only over the rack columns, so the
				     middle of the box is left alone. -->
				<linearGradient
					id="rack-fade"
					gradientUnits="userSpaceOnUse"
					x1="0"
					y1={train.h * 0.8}
					x2="0"
					y2={train.h * 0.98}
				>
					<stop offset="0" class="veil-out" />
					<stop offset="1" class="veil-in" />
				</linearGradient>
			</defs>
			<!-- the racks are drawn past both ends so the slide never shows a gap;
			     no explicit clip needed — the outer <svg>'s own viewBox is that
			     frame already (train.vb *is* [train.w, train.h]), and stacking a
			     second clip on the exact same edge is what left Firefox a
			     wobbling seam: two independent float roundings of one boundary. -->
			<!-- an <a> rather than a <g> when the frame has somewhere to go: the
			     racks *are* the rim, so the whole band is the target, and the veils
			     over them are already pointer-transparent. Inert without an href,
			     exactly like a planet's anchor in "mark". -->
			<a class="frame" href={frame_href ?? undefined} title={frame_href ? "Talebox" : undefined}>
				<g class="rack" style="--slide:{train.left_slide}px">
					<path d={train.left} />
				</g>
				<!-- the far rack is a driver too — both of these are the one rim,
				     unrolled — so no break in the chain stops either of them -->
				<g class="rack" style="--slide:{train.right_slide}px">
					<path d={train.right} />
				</g>
				<!-- the racks' finish. It rides the word's conveyor rather than the
				     rack (see solve_train): same speed, but the loop the word comes
				     back around on, which is the one the gaps left for it belong to. -->
				{#each [0, 1] as k}
					{#if train.rim.grain[k]}
						<g
							class="conveyor"
							style="--slide:{Math.sign(
								k ? train.right_slide : train.left_slide
							) * conveyor.D}px"
						>
							{#each [-1, 0, 1] as i}
								<path
									class="grain"
									d={train.rim.grain[k]}
									transform="translate(0 {i * conveyor.D})"
								/>
							{/each}
						</g>
					{/if}
				{/each}
				{#if variant === "hero"}
					<!-- the rim's name, moving with the rim it is written on:
					     down the gutter each rack's own way, at the teeth's
					     own speed -->
					<g
						class="conveyor"
						class:etched={etch}
						style="--slide:{Math.sign(train.left_slide) *
							conveyor.D}px;--cdur:{conveyor.dur}s"
					>
						<!-- same cut as the ring's — the wall above, the wall below, the
						     floor between — and here a plain `y` does carry it: these are
						     not on a path, and the rotation is shared, so the offset lands
						     in the letters' own down either way -->
						{#each [-1, 0, 1] as i}
							{#each etch ? [-1, 1, 0] : [0] as b}
								<text
									class="rim-name"
									class:bevel={b > 0}
									class:wall={b < 0}
									font-size={train.rim.font}
									dominant-baseline="central"
									transform="rotate(-90 {train.rim.x[0]} {conveyor.y0 +
										i * conveyor.D})"
									x={train.rim.x[0]}
									y={conveyor.y0 + i * conveyor.D + b * train.rim.font * cut}
									>Talebox</text
								>
							{/each}
						{/each}
					</g>
					<g
						class="conveyor"
						class:etched={etch}
						style="--slide:{Math.sign(train.right_slide) *
							conveyor.D}px;--cdur:{conveyor.dur}s"
					>
						{#each [-1, 0, 1] as i}
							{#each etch ? [-1, 1, 0] : [0] as b}
								<text
									class="rim-sub"
									class:bevel={b > 0}
									class:wall={b < 0}
									font-size={train.rim.font}
									dominant-baseline="central"
									transform="rotate(90 {train.rim.x[1]} {conveyor.y0 +
										i * conveyor.D})"
									x={train.rim.x[1]}
									y={conveyor.y0 + i * conveyor.D + b * train.rim.font * cut - 0.2}
									>your story</text
								>
							{/each}
						{/each}
					</g>
				{/if}
				<!-- over each rack and its word, under the gears. stroke="none"
				     matters — the svg's default stroke inherits to every child,
				     and a rect would otherwise show it as a frame. -->
				<rect
					width={veil_w}
					height={train.h + 4}
					fill="url(#rack-fade)"
					stroke="none"
					pointer-events="none"
				/>
				<rect
					x={train.w - veil_w}
					width={veil_w}
					height={train.h + 4}
					fill="url(#rack-fade)"
					stroke="none"
					pointer-events="none"
				/>
			</a>
		{:else}
			<!-- the planetary ring -->
			<g
				class="place"
				style="transform:translate({ring.c[0]}px,{ring.c[1]}px);opacity:{fin}"
			>
				<!-- the rim and its word are one object, so they are one target -->
				<a
					class="frame"
					href={frame_href ?? undefined}
					title={frame_href ? "Talebox" : undefined}
				>
					<g class="gear ring" style="--turn:{ring.turn}deg">
						<path d={ring.path} />
						<!-- the finish, inside the ring's own group so it turns with the
						     metal, and one path for the lot of them. Drawn before the rim's
						     words, so they sit on the surface rather than under it. -->
						{#if ring.grain}
							<path class="grain" d={ring.grain} />
						{/if}
					</g>

					{#if variant === "hero"}
					<!-- the rim's name turns with the rim — one full revolution
					     per loop, the only period at which letters come back
					     around seamlessly — at the teeth's angular speed, which
					     is what the ring's own --turn already is -->
					<g class="rim-spin" class:etched={etch} style="--turn:{ring.turn}deg">
						<path id="rim-top" d={ring.top} class="pin" />
						<path id="rim-bottom" d={ring.bottom} class="pin" />
						<!-- Etched: an inverted bevel by *geometry* — and never an SVG
						     filter. This band lives inside a per-frame transformed,
						     will-change promoted layer, and a filter in there
						     re-evaluates every single frame.

						     A cut is not a dark word with a light fringe — that is ink on
						     metal. It is the metal itself, one step down, with the wall the
						     light misses above it and the wall it catches below: three
						     copies, all within a whisker of the rim's own tone, and the
						     word legible from the edges rather than from its colour.

						     The offsets are three arcs and not a `y`, because a `<text>`
						     that carries a `<textPath>` has its own x/y ignored — the
						     path is the position. That is how this managed to look like a
						     knob that did nothing. -->
						{#if etch}
							<!-- <path id="rim-top-lo" d={ring.top_lo} class="pin" />
							<path id="rim-bottom-lo" d={ring.bottom_lo} class="pin" />
							<path id="rim-top-hi" d={ring.top_hi} class="pin" />
							<path id="rim-bottom-hi" d={ring.bottom_hi} class="pin" /> -->
							<!-- <text font-size={ring.font} class="rim-name wall" dominant-baseline="central">
								<textPath href="#rim-top-lo" startOffset="50%">TALEBOX</textPath>
							</text>
							<text font-size={ring.font} class="rim-sub wall" dominant-baseline="central">
								<textPath href="#rim-bottom-lo" startOffset="50%">your story</textPath>
							</text> -->
							<!-- <text font-size={ring.font} class="rim-name bevel" dominant-baseline="central">
								<textPath href="#rim-top-hi" startOffset="50%">TALEBOX</textPath>
							</text>
							<text font-size={ring.font} class="rim-sub bevel" dominant-baseline="central">
								<textPath href="#rim-bottom-hi" startOffset="50%">your story</textPath>
							</text> -->
						{/if}
						<text font-size={ring.font} class="rim-name" dominant-baseline="central">
							<textPath href="#rim-top" startOffset="50%">Talebox</textPath>
						</text>
						<text font-size={ring.font} class="rim-sub" dominant-baseline="central">
							<textPath href="#rim-bottom" startOffset="50%">your story</textPath>
						</text>
					</g>
					{/if}
				</a>
				<!-- outside the anchor: the badge sits in the ring's hole, which is
				     not the rim, and reads as a fact rather than a destination -->
				{#if variant === "hero" && host}
					<text y={-host_font * 0.5} font-size={host_font * 0.85} class="label">
						Instance at
					</text>
					<text y={host_font} font-size={host_font} class="host">{host}</text>
				{/if}
			</g>
		{/if}

		{#if unrolled && variant === "hero" && host}
			<!-- the train has no hole like the ring's to sit in, so this rides the
			     bottom of the frame instead, and — drawn before the gears, not
			     after — sits behind them rather than papering over one. -->
			<g transform="translate({train.w / 2},{train.h - train_host_font * 1.6})">
				<text
					y={-train_host_font * 0.5}
					font-size={train_host_font * 0.85}
					class="label">Instance at</text
				>
				<text y={train_host_font} font-size={train_host_font} class="host">{host}</text>
			</g>
		{/if}

		{#each gears as g, i (g.name)}
			{@const e = eposes?.[i]}
			<!-- `--h` is declared here and not on `.gear`, because the label is
			     `.gear`'s *sibling*: down there the hue is out of scope, and a
			     property only picks up an override if it references var(--h)
			     directly, on an element under the one that redeclared it. -->
			<a
				href={variant === "hero" ? g.href : undefined}
				class="app"
				class:jammed={jammed.has(g.name)}
				style="--h:calc(var(--hue) + {g.hue}){e ? `;opacity:${e.opacity}` : ''}"
				title={jammed.has(g.name)
					? `${g.label} has work that isn't saved`
					: up[g.name] === false
						? `${g.label} isn't answering`
						: g.label}
			>
				<!-- a jammed gear is retracted off its bearing, by the solved hop:
				     out of mesh, with daylight, and *still* — but the geometry is
				     what says so, since a still machine is also the reduced-motion
				     machine -->
				<g
					class="place"
					style="transform:translate({e
						? e.at[0]
						: g.at[0] +
							(jammed.has(g.name) ? g.retract.u[0] * g.retract.d : 0)}px,{e
						? e.at[1]
						: g.at[1] +
							(jammed.has(g.name) ? g.retract.u[1] * g.retract.d : 0)}px)"
				>
					<!-- `--spin` is the entrance's, *added* to the machine's own turn:
					     the gear rolled here, so what it owes is a real rotation and not
					     a correction. It is exactly zero the moment it seats. -->
					<g
						class="gear"
						class:down={up[g.name] === false}
						style="--turn:{g.turn}deg;{e ? `--spin:${e.spin}deg;` : ''}{frozen(
							g.name,
							held
						)}"
					>
						<path d={g.path} />
					</g>
					{#if variant === "hero"}
						<circle r={g.r} class="hit" />
						<text class="tag" font-size={g.font} dominant-baseline="central"
							>{g.label}</text
						>
					{/if}
				</g>
			</a>
		{/each}
	</svg>
</div>

<style>
	/* Take the whole box, by inset. Never by percentage height through the
	   ancestors: that collapses the moment one of them gets its height from
	   flex rather than from `height`, which is how the ring ended up
	   overflowing by exactly the chrome's height. */
	.gears-box {
		position: absolute;
		inset: 0;
	}
	/* …and the svg fills that. An `<svg>` is a *replaced* element, which is
	   fussier than it looks: `display: flex` throws its own sizing away, and
	   `inset: 0` alone does nothing — for an absolutely positioned replaced
	   box `width: auto` resolves to the intrinsic size and `right`/`bottom`
	   are simply dropped. So it takes explicit percentages; they are safe
	   *here* precisely because it is out of flow, which makes the containing
	   block `.gears-box`'s padding box — definite, whatever the ancestors do. */
	.gears {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		fill: var(--background);
		stroke: currentColor;
	}
	text {
		fill: var(--text-main);
		stroke: none;
		text-anchor: middle;
		pointer-events: none;
	}
	.label {
		fill: var(--text-muted);
	}
	.host {
		fill: var(--code);
	}
	.rim-name {
		font-weight: bold;
	}
	.rim-sub {
		fill: var(--text-muted);
	}
	.rim-name,.rim-sub{
		letter-spacing: 0.02em;   /* em, not unitless — unitless is invalid CSS */
		word-spacing: 0.2em;
	}
	/* The cut, in three tones around the rim's own: the floor of the groove,
	   the wall the light misses, and the wall it catches. All three are the
	   *metal*, shaded — see --rim-l in water.css for why the metal had to leave
	   --background to make any of this possible.

	   The one rule everything else follows from: **the body of the letter is
	   the metal.** A groove is not a different material, it is the same rim a
	   little lower down, so the floor keeps the rim's own tone and colour and
	   is only shaded a step by sitting in its own shadow. Give the body a tone
	   of its own and the eye has no choice but to read paint — and then the
	   light wall under it stops being a lit edge and becomes a white drop
	   shadow, which is exactly what it looked like.

	   So the reading comes from the two walls, and the *offset* is what has to
	   stay small: about a pixel. Wide offsets are what turn three copies of a
	   word into a ghost of one. Tight offset, quiet floor, walls that carry the
	   contrast — all three at once, or it is ink, or it is a blur.

	   Every tone here is one number off --rim-l, so the relationship survives
	   any retune of the metal, and /web/hue turns all of them.

	   Both lines take the one fill and the one weight. "your story" as muted,
	   unbolded text was a second-class citizen at ink contrast and simply gone
	   at etch contrast. */
	.etched .rim-name,
	.etched .rim-sub {
		fill: oklch(var(--etch-floor-l) var(--etch-c) var(--rim-h));
		font-weight: bold;
	}
	/* scoped the same way, or the rule above — which the walls also match, they
	   are the same word — would outweigh them and flatten the cut */
	.etched .wall {
		fill: oklch(calc(var(--etch-floor-l) - var(--etch-d)) var(--etch-c) var(--rim-h));
	}
	.etched .bevel {
		fill: oklch(calc(var(--etch-floor-l) + var(--etch-d)) var(--etch-c) var(--rim-h));
	}
	/* the rack veil, in the page's own background — classes, not inline
	   var(), so the stops resolve identically everywhere */
	.veil-out {
		stop-color: var(--background-body);
		stop-opacity: 0;
	}
	.veil-in {
		stop-color: var(--background-body);
	}
	/* drawn for its geometry only — a text guide */
	.pin {
		fill: none;
		stroke: none;
	}
	.hit {
		fill: transparent;
		stroke: none;
	}

	/* --phi/--phi2: the one clock, advanced by rAF (see header). Everything
	   that moves is a pure function of these — no element has a timeline of
	   its own, so none can fall out of step. Zero until the clock first
	   ticks, which is the solved, meshed frame. */
	.gears {
		--phi: 0;
		--phiu: 0;
		--phi2: 0;
		/* the entrance's extra turn, per gear — nothing at rest */
		--spin: 0deg;
		/* the metal's hue: the household's, unless safety has something to say
		   — the frame is where safety lives (see .safe below) */
		--rim-h: var(--h);
		--rim: oklch(var(--rim-l) calc(var(--c-acc) * var(--rim-cm)) var(--rim-h));
		--etch-floor-l: calc(var(--rim-l) + var(--etch-floor-d));
		--etch-c: calc(var(--c-acc) * var(--etch-cm));
	}
	/* The rim, and its unrolled selves. This is the machined part: everything
	   the words are cut into, and the one surface the household's state
	   colours. The gears inside it keep the page's own ground, so a gear is
	   always legible *against* the machine. */
	.gear.ring,
	.rack {
		fill: var(--rim);
	}
	/* fill:none matters twice over — the svg fills everything by default, and
	   .ring above would hand these the metal, so each would come out a disc
	   painted over the ring rather than a line scored into it */
	.grain {
		fill: none;
		stroke: oklch(
			calc(var(--rim-l) + var(--grain-d)) calc(var(--c-acc) * var(--rim-cm))
				var(--rim-h)
		);
		stroke-width: var(--grain-w);
		stroke-linecap: round;
	}
	/* Placement is a transform of an origin-centred path, so a re-solve —
	   resize, an island growing — glides instead of jumping, while the spin
	   below keeps turning. Layout *switches* also reuse these nodes (the
	   keyed each), morphing gear positions; the viewBox tween is the part
	   still to come. */
	.glide .place {
		transition: transform 0.6s ease;
	}
	/* …and the entrance turns it off, because it is already moving these every
	   frame off the one clock. A transition on top would be a second timeline
	   chasing the first, which is the whole thing the header refuses — and it
	   would smear the roll into a lag. Later than `.glide`, so it wins. */
	.entering .place {
		transition: none;
	}
	/* a gear in flight is not a target: it is somewhere it doesn't belong yet,
	   and at the start of its leg it isn't even drawn */
	.entering .app {
		pointer-events: none;
	}
	/* every path is centred on its own origin, so the turn is about 0 0 —
	   which must be said, since CSS's default origin is the box's middle.
	   will-change promotes each to its own compositor layer, so the clock's
	   per-frame write only moves a layer's matrix instead of repainting the
	   gear's (often large) path on the main thread every tick. */
	.gear,
	.rim-spin {
		transform-origin: 0 0;
		transform: rotate(calc(var(--phiu) * var(--turn) + var(--spin)));
		will-change: transform;
	}
	.gear {
		stroke: var(--text-main);
	}
	.rack {
		transform: translateY(calc(var(--phi) * var(--slide)));
		stroke: var(--text-main);
		will-change: transform;
	}

	.conveyor {
		transform: translateY(calc(var(--phi2) * var(--slide)));
		will-change: transform;
	}
	/* each app's own tilt of the one hue (docs/ui/plan.md, "Color") — same
	   look as before (stroke only at rest, filled on hover), just tinted.
	   `--h` is redeclared right on the gear (see the markup) rather than
	   through --selection: --selection is built from --h once, at :root,
	   and inherits as that already-substituted value — a descendant
	   overriding --hue-offset never gets to rejoin that calc(). Only a
	   property that references var(--h) directly, on the same element
	   that redeclares it, actually picks up the override. */
	.app .gear {
		stroke: oklch(var(--sel-l, 0.85) calc(var(--c-acc) * var(--sel-cm, 0.5)) var(--h));
	}
	/* Hover, back where it was: the gear takes a breath of its own hue. It has
	   to be said on the *path*, not on the group — the link-hygiene rule below
	   puts a fill straight on the path, and a direct declaration beats an
	   inherited one however specific the inherited one's selector was. Literal
	   first, for the same visited-link reason as down there. */
	.app:hover .gear path {
		fill: #f2f2f2;
		fill: oklch(var(--hov-l, 0.94) calc(var(--c-acc) * var(--hov-cm, 0.3)) var(--h));
	}
	/* No dark-mode block here any more, on purpose. Every number this file used
	   to retune lives in water.css's two blocks now — one place decides what
	   theme it is, and /web/hue can paint a light *and* a dark machine side by
	   side on one browser, which is the only way either was ever going to be
	   judged honestly. */
	.gear.down {
		opacity: 0.4;
	}
	/* Safety is the *frame's* channel, everywhere: the ring here, the serration
	   in the chrome. Never a gear — those carry sync, and one element carrying
	   two greens is one green too many. */
	.safe .ring,
	.safe .rack {
		stroke: var(--tone);
	}
	/* …and the metal itself takes the state's hue, at the metal's own lightness
	   and chroma — set on the svg, in the markup, beside --tone. It has to be
	   up there and not on .ring: --rim resolves its var()s where it is
	   *declared*, and the rim's words are .ring's siblings anyway. The rim
	   doesn't turn green; it is the same machined surface at a different
	   temperature, and the word cut into it comes along for free. */
	/* Graffiti: higher chroma than the etch, less engrained. It walks towards
	   loud, and loud is reserved for state — so how far is the knob, and the
	   default stops short. */
	.tag {
		fill: oklch(
			var(--sel-l, 0.85) calc(var(--c-acc) * var(--graffiti, 0.5)) var(--h, var(--hue))
		);
		font-weight: bold;
	}
	/* Link hygiene (docs/ui/chrome.md). water.css's unqualified `a` rules reach
	   inside SVG too, and Chromium's visited-link pass drops custom properties
	   — every paint in here goes through var(), so a visited gear loses its
	   fill and falls back to SVG's initial black. A var()-based fix can't work;
	   this is water.css's own literal-then-var pattern. */
	.app,
	.app:visited {
		color: inherit;
		text-decoration: none;
	}
	.app .gear path {
		fill: #fff;
		fill: var(--background);
	}
	/* …and the frame, when it is one. Same hygiene, same reason: the metal is
	   painted through var(--rim), which Chromium's visited-link pass drops, so
	   a visited ring would come out SVG's initial black. Literal first. */
	.frame,
	.frame:visited {
		color: inherit;
		text-decoration: none;
	}
	.frame .ring path,
	.frame .rack path {
		fill: #ccc;
		fill: var(--rim);
	}
	/* only when it actually goes somewhere — on home the frame is where you
	   already are, and a hand cursor over it would be a lie */
	.frame[href] {
		cursor: pointer;
	}
	.frame[href]:hover .ring path,
	.frame[href]:hover .rack path {
		fill: #e0e0e0;
		fill: oklch(
			calc(var(--rim-l) + var(--grain-d)) calc(var(--c-acc) * var(--rim-cm))
				var(--rim-h)
		);
	}
	/* the clock itself is frozen for reduced motion (see the rAF loop), which
	   leaves the solved frame; the glide goes quietly too. Nothing is moving,
	   so the compositor layers above aren't earning their keep — drop them. */
	@media (prefers-reduced-motion: reduce) {
		/* specific enough to beat `.glide .place` above, which it must */
		.glide .place {
			transition: none;
		}
		.gear,
		.rim-spin,
		.rack,
		.conveyor {
			will-change: auto;
		}
	}
</style>
