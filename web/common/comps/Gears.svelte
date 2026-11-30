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
	 * Three poses, and `solve_machine` picks between them:
	 *   - wide   → the planetary ring: app gears mesh *inside* the talebox
	 *              ring, all turning the same way (internal meshing).
	 *   - narrow → the ring unrolled: two vertical racks with the app gears
	 *              chained between them — one serpentine, so nothing is
	 *              disjoint. The solver picks the rack spacing and fold that
	 *              draw the biggest gears in the box it is given.
	 *   - curve  → the overlay's: one rack, and the chain hung off it along a
	 *              drawn shape. Either edge (`curve` / `curve-inv`) — same
	 *              solver, mirrored, so it is one pose and not two.
	 *
	 * All three speak the same units (the gear module), render in the one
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
	 * It is also why the parts below take numbers and not durations: nothing
	 * in `gears/` may own a timeline, so nothing in there can drift.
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
	 *
	 * This file is the assembly: props, the clock, the entrance, and what the
	 * three poses have in common. The parts are one room each, in `gears/`, on
	 * the seam where a thing is made of one material — so its tones live with
	 * its geometry and neither can be retuned without the other:
	 *
	 *   - `gears/Frame.svelte`    — the machine's body as a target.
	 *   - `gears/Rack.svelte`     — one rack; the train has two, the curve one.
	 *   - `gears/Conveyor.svelte` — the loop anything written on a rack rides.
	 * `gears/Grain.svelte`    — the finish, scattered over the metal.
	 *   - `gears/Rim.svelte`      — the frame's word, turning or travelling.
	 */
	import { onMount, onDestroy, createEventDispatcher } from "svelte";
	import { geared, BASE_TEETH } from "@stores/registry";
	import {
		solve_machine,
		stalled,
		clutch,
		lag,
		landed,
		SLIP,
		STEP,
		TEXT_DY,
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
	import { plate_size, draw_plate, draw_word } from "@utils/plate";
	import { BOLD } from "@utils/news";
	import Frame from "./gears/Frame.svelte";
	import Rack from "./gears/Rack.svelte";
	import Grain from "./gears/Grain.svelte";
	import Rim from "./gears/Rim.svelte";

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
	 *
	 * A wish, not an order — `solve_machine` asks the curve first and falls
	 * through to the train when the chain won't sit on it.
	 */
	export let curve = false;
	/**
	 * Whose gear leads — the island you are in. Only the curve reorders, and
	 * why is `head_first`'s to say (`gears/machine.js`).
	 */
	export let lead = null;
	/**
	 * Force a layout: "ring" | "train" | "curve" | "curve-inv", or null to ask
	 * the viewport, which is what every real caller does. The playground sets
	 * it, because comparing the poses by resizing the window is not comparing
	 * them. `curve-inv` is the curve with its rack up the *left* edge; `pose`
	 * still comes back "curve", so everything below draws it unchanged.
	 */
	export let layout = null;
	/**
	 * Whether the svg clips to its viewBox. An svg clips by default, and that
	 * is right whenever the box is a band — home's hero height, where the
	 * racks are drawn past both ends so the slide never shows a gap, and
	 * clipping is what keeps that over-extend off the island below. The
	 * overlay is full-bleed (the box is the screen), so it passes `clip={false}`:
	 * the entrance rolls gears in from off the left of a right-anchored stage,
	 * and the teeth have to draw past the viewBox to read as arriving rather
	 * than being sliced at the edge. At rest the over-extend spills past the
	 * viewport, which the page's own `overflow: hidden` keeps off the screen. */
	export let clip = true;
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
	 * The islands with something to say, by name — home's news (`@utils/news`,
	 * the owner's ask: *each island with something to say, with a bolded
	 * gear*). A name in here is drawn **bold**: the same outline at `BOLD`
	 * times the ink, because a gear's ink *is* its outline and nothing here
	 * invents a second mark to sit beside it. Mostly this is tavla's, off the
	 * box's own per-room `unread` — the shell reads it and hands the names
	 * down; a gear nobody named is drawn exactly as it always was.
	 */
	export let says = [];
	/**
	 * The other reading of the same fact, for comparison: in a real mesh one
	 * jammed gear stops everything. Honest, dramatic, and possibly far too
	 * alarming for one unsaved draft — which is why both are here.
	 *
	 * It stops the *clock*, not the frame: the machine coasts down over `SPIN`
	 * and coasts back up, and while it is stopped its clock is stopped too — so
	 * releasing it starts the machine where it stood rather than wherever the
	 * wall clock had got to meanwhile. See the rAF loop.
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
	 * The word cut into the frame — "Talebox" by default, the active family's
	 * spoken name (`losab_badub`) when the shell passes one, so home's machine
	 * says which family it belongs to (docs/family_client.md, F6). Only the two
	 * poses that carry a word — ring and train — draw it; the curve never has.
	 */
	export let word = "Talebox";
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
	 * how long they are as a fraction of the band's width. 0 for a plain rim,
	 * and `gears/Grain.svelte` for why they are scattered rather than turned.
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
	/**
	 * Where the gears already are — name → `{x, y, k, R, op}` in **client px**
	 * (the launcher's parting gift, `Machine.svelte`'s `depart`). Consumed with
	 * the entrance nonce: instead of rolling in fresh, each gear *glides* from
	 * this pose to its own seat — the same machine refolding into this box, not
	 * a new one arriving. Client px, because the giver's frame and this box
	 * share nothing else; the screen CTM converts each frame, so a resize
	 * mid-glide stays honest. Null is the ordinary entrance.
	 */
	export let from = null;

	/**
	 * Hold a handed-over glide at its first frame instead of starting it.
	 *
	 * The caller's, because only the caller knows what is covering the screen.
	 * A handoff arrives on the shell's worst frame — the same tap that hands
	 * over the picture also destroys an island and builds another one — and
	 * gliding from the frame after that animates straight through the browser
	 * paying for it. So `Shell.svelte` drops a slab, swaps behind it, waits for
	 * the frames to come back (`@utils/calm`) and lifts this.
	 *
	 * Held is not frozen: `u` stays 0, and at 0 every pose is *exactly* the
	 * giver's, so the machine sits where the launcher had it and keeps turning
	 * on the clock. A caller with nothing to hide behind should leave this false
	 * and take the stutter — a visibly paused machine over a visibly changing
	 * page is worse than a rough glide.
	 */
	export let hold = false;

	/**
	 * Intercept gear clicks and dispatch a `dive` event (with the gear's
	 * client-px pose) instead of navigating. The shell wires this to
	 * `Machine`'s `dive_from`, which grows the gear to cover the screen, swaps
	 * the island behind it, and parks it in the new corner. Off by default;
	 * the shell turns it on for the home hero only.
	 */
	export let dive = false;

	const dispatch = createEventDispatcher();
	/** the gear handed to `Machine` for a dive — hidden here so the one node
	 *  doesn't double up while `Machine`'s traveler takes over. */
	let diverging = null;

	// BASE_TEETH (a size-1 gear) is the registry's: the chrome draws one of
	// these gears on its own and has to arrive at the same tooth count.
	//
	// Seconds per cycle — one cycle is STEP teeth. It lives in the entrance's
	// knobs because the entrance is the one thing that needs it as a *number*:
	// a gear rolling in over a crest has to know how fast that crest is
	// turning, or it skids (see `entrance/roll.js`). One clock, one place.
	const DUR = ENT.cycle;
	/**
	 * Seconds the whole machine takes to come to a stop, or to come back up to
	 * speed — the very window the clutch gives one gear (two teeth of coasting,
	 * about one tooth travelled), in the machine's seconds rather than its
	 * phase, because a machine slowing down cannot be timed by its own turning.
	 * One mass, one answer: the whole thing stops like the part does.
	 */
	const SPIN = SLIP * DUR;

	/**
	 * Which islands this box carries, from the registry — names, hues, doors and
	 * all. Read once per instance and not at module load, because `hosts.js`
	 * fills `HOSTS` in as the page comes up.
	 *
	 * **The wall is every room, not only the open doors** (`geared`'s header,
	 * `@stores/registry`): a gear that vanished because the caller's claims
	 * don't reach its island read as a lost island, not as a closed door
	 * (owner, 2026-11-20). The island's own `Gate.svelte` is where a refusal
	 * belongs, and it is one tap away instead of nowhere.
	 */
	let carry = geared();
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

	// ── the one clock (see header). It is the machine's *own* time now — a
	// number this loop adds to, not a reading of the wall clock — because
	// `stop` has to be able to stop it: a machine paused against the world's
	// clock is a machine being wound on while it stands there, and it lands
	// wherever the world got to the moment it is let go. Frozen outright for
	// reduced motion, which leaves a readable, still-meshed frame at phi = 0.
	// Rotations run on the *unbounded* number (--phiu): a gear's cycle is a
	// whole number of teeth so the wrap is invisible either way, but the rim's
	// name only comes back around after a full revolution — wrapping it per
	// machine cycle would snap it home mid-spin.
	//
	// Path-dependent, and knowingly (docs/ui/chrome.md, "Not a physics
	// engine"): what that section refuses is an *integrated picture*, where a
	// gear's place depends on how it got there and no two runs agree. Here
	// there is still exactly one number, every position is still a pure
	// function of it, and the only thing history decides is what o'clock the
	// machine thinks it is.
	let svg;
	let raf;
	let reduce;
	let conv_dur = 1;
	// Nothing is under the pointer or the eye without one of these, and the
	// tick is pure JS + style writes — worth skipping outright rather than
	// discovering it's cheap. Both are just gates on the same clock, so
	// pausing/resuming can never desync it (see the header).
	let visible = true;
	/**
	 * How much of its speed the machine is turning at, 0…1 — all `stop` does,
	 * and the one thing between the world's seconds and the machine's. It walks
	 * straight and is *read* through a smoothstep, so the coast has no kink at
	 * either end: the machine leans off the throttle rather than dropping it.
	 */
	let spin = 1;
	onMount(() => {
		reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
		const io = new IntersectionObserver(([e]) => (visible = e.isIntersecting));
		io.observe(svg);

		let last = performance.now();
		/** **A frame that throws is a bad frame, not the end of the clock** —
		 *  `Machine.svelte:433`'s shape: the frame's work in a `try`, the next frame
		 *  owed by the `finally`, and the burn said with its stack and then throttled.
		 *  The room's/guest's gears used to re-arm after the work, so one throw ended
		 *  every gear until a reload. */
		let burnt = 0;
		const BURN_QUIET_MS = 5000;
		let said = -Infinity;
		const work = (t) => {
			// A frame the main thread sat on for a second is not a second of
			// machine: the cap is what keeps a long stall (or a tab coming back
			// before the visibility event lands) a pause rather than a jump.
			const dt = Math.min((t - last) / 1000, 0.1);
			last = t;
			// One clock, one reading. The entrance is *slaved* to the machine's
			// own seconds rather than fed a private delta: its every phase was
			// priced against where the teeth are drawn (`start`'s phi0), and a
			// delta of its own — capped, paused differently, rounded differently
			// — is a second epoch, drifting a walk out of the very gaps it paid
			// for. Both freeze together and both resume together, and now both
			// coast down together too — the header's rule, holding for the roll.
			// `document.hidden` read per frame, never latched from the event —
			// Android's WebView drops the "visible again" edge (Machine.svelte).
			if (!reduce.matches && visible && !document.hidden) {
				spin = Math.max(0, Math.min(1, spin + (stop ? -dt : dt) / SPIN));
				const rate = spin * spin * (3 - 2 * spin);
				// stopped is stopped: nothing to advance, nothing to write
				if (rate) {
					phiu += (dt * rate) / DUR;
					const s = phiu * DUR;
					svg.style.setProperty("--phi", phiu % 1);
					svg.style.setProperty("--phiu", phiu);
					svg.style.setProperty("--phi2", (s / conv_dur) % 1);
					slipping(phiu);
					if (ent) ent = ent_advance(ent, s - ent_s0 - ent.t, false);
					if (fly && fly.s0 == null) {
						// held by the caller (see `hold`). Nothing is reassigned while it
						// waits: a frame that changes no pose must not re-run `fly_poses`
						// and rewrite every gear's transform — a hold is only worth having
						// if holding is free, and the frame it is protecting is the one
						// frame in the shell that can least afford company.
						if (!hold) fly = { ...fly, s0: s };
						// …with one reason to spend a frame anyway: the conversion needs
						// the svg's CTM, and on the frame this box was built there isn't
						// one. `veiled` hides the machine until there is, so retry rather
						// than hold a blank stage for the length of the wait.
						else if (!fposes) fly = { ...fly };
					} else if (fly) {
						const u = Math.min(1, (s - fly.s0) / fly.T);
						// u = 1 *is* the seat — every lerp lands there exactly — and it is
						// *written* before the glide is dropped: ending on the crossing frame
						// leaves `.place` a hair short on the frame `.entering` lifts, and
						// `.glide`'s 0.6s transition wakes to walk that hair — half a second
						// of svg repaints for a sub-pixel move. Seat first, then let go.
						fly = fly.u >= 1 ? null : { ...fly, u };
					}
				}
			} else if (reduce.matches) {
				if (ent) ent = ent_advance(ent, 0, true); // the cut
				if (fly) fly = null; // …and the glide's is the same cut
			}
			// …and then it is simply gone, which is what puts every gear back on
			// the solved frame: `pose` at t = dur *is* the seat, exactly.
			if (ent && ent_done(ent)) ent = null;
		};
		const tick = (t) => {
			try {
				work(t);
				burnt = 0;
			} catch (e) {
				if (t - said >= BURN_QUIET_MS) {
					said = t;
					console.error(`a gear's frame threw (${++burnt} in a row); still turning`, e);
				} else burnt++;
			} finally {
				raf = requestAnimationFrame(tick);
			}
		};
		raf = requestAnimationFrame(tick);

		return () => io.disconnect();
	});
	onDestroy(() => cancelAnimationFrame(raf));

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
	/** the machine's own second the roll set off at — `t = 0` of the entrance,
	 * on the one clock. Read inside `begin` rather than named in the reactive
	 * statement, or the statement would rerun every frame. */
	let ent_s0 = 0;
	/** …and which solve the roll in flight was built from */
	let ent_of = null;
	$: begin(entrance, settled, gears, sol, ent_knobs, from);
	function begin(n, ready, gs, s, knobs, hand) {
		// a handed-over glide may not wait for the measure: its first frame is
		// the giver's picture, which owes this box nothing — and holding it the
		// two settle frames is a blink where the whole machine goes missing
		if (!ready && !hand) return;
		if (n !== played) {
			played = n;
			ent_of = gs;
			ent_s0 = phiu * DUR;
			ent = null;
			fly = null;
			// reduced motion cuts: the machine is already at a solved, meshed frame,
			// and the entrance's answer to that is to not happen. `phiu` is where
			// the machine's teeth *are* — every phase the walk buys is priced
			// against it (see `start`).
			if (!n || reduce?.matches) return;
			if (hand) {
				// `taken` is the reading the picture was shot at, `s0` the one the
				// glide starts from — the same instant until the wait in `fly` put
				// the swap's frame between them.
				fly = {
					from: hand,
					taken: phiu * DUR,
					s0: hold ? null : phiu * DUR,
					T: 0.6,
					u: 0,
				};
				return;
			}
			ent = ent_start(
				{ gears: gs, rails: s?.rails, frame: s?.frame, entry: s?.entry },
				knobs ?? ENT,
				phiu,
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
	/**
	 * The glide in flight, or null. Unlike the entrance it owns no phases and
	 * buys no walk: one eased number, and every pose a lerp between the given
	 * picture and the solved seat — which is also why a re-solve mid-glide
	 * needs no dropping, the seats it reads are always this frame's.
	 *
	 * It can also **wait before it starts** — `s0` is null until `hold` lifts,
	 * which is how the shell keeps the glide off the frame the island swap is
	 * being paid for. See `hold`.
	 *
	 * Which is why `taken` and `s0` are two fields: the rotation offset is
	 * solved against the reading the picture was shot at, and the eased number
	 * runs from the reading it was released at. Collapsing them back into one
	 * makes every gear snap by however long the wait was.
	 */
	let fly = null;
	const fsmooth = (u) => u * u * (3 - 2 * u);
	const flerp = (a, b, u) => a + (b - a) * u;
	/**
	 * …and its poses, shaped like the entrance's (`at`, `spin`, `opacity`) plus
	 * a scale, since the giver's px-per-unit is not this box's. The rotation
	 * offset is solved once against the giver's reading and reduced to the
	 * nearest tooth — a gear's picture repeats per tooth, so the first frame is
	 * pixel-identical and the correction spent in flight is a few degrees.
	 */
	$: fposes = fly ? fly_poses(fly, gears) : null;
	function fly_poses(f, gs) {
		const inv = svg?.getScreenCTM?.()?.inverse?.();
		if (!inv) return null;
		const upp = Math.hypot(inv.a, inv.b); // local units per client px
		const e = fsmooth(f.u);
		return gs.map((g) => {
			const p = f.from[g.name];
			if (!p) return null;
			const pt = new DOMPoint(p.x, p.y).matrixTransform(inv);
			const per = 360 / g.teeth;
			let s0 = p.R - (f.taken / DUR) * g.turn;
			s0 -= Math.round(s0 / per) * per;
			return {
				at: [flerp(pt.x, g.at[0], e), flerp(pt.y, g.at[1], e)],
				k: flerp(p.k * upp, 1, e),
				spin: flerp(s0, 0, e),
				opacity: flerp(p.op ?? 1, 1, e),
			};
		});
	}

	// ── the glide's plates ──
	/**
	 * The flying gears, as bitmaps — for the same reason the dive's traveler is
	 * one, and it is the same code (`@utils/plate`).
	 *
	 * Every gear moves, scales *and* turns for the length of a glide, and a
	 * phone re-rasters every one of those paths on every frame of it: measured
	 * on a Pixel, 39 of the 200 frames after the handoff missed, worst 50ms.
	 * Hiding the paths and letting everything else run left 9 — the island's
	 * mount, and nothing the eye can see. So while the glide is up each gear is
	 * a canvas the compositor moves, and the svg's `.gear` stands down.
	 *
	 * The label goes with it, in a plate of its own — two textures a gear, in the
	 * svg's own paint order (metal, then word, then the next gear's metal), so
	 * one gear passing in front of another covers its word exactly as it did.
	 * Leaving the words in the svg was the first try, on two grounds: they are
	 * small, and they are words. Both were wrong. A plate is *filled* with the
	 * page's ground — that is what makes a gear opaque — so it buried every
	 * label under it and the machine flew home anonymous; and putting them back
	 * on top in a second svg cost 15 of the frames the plates had just bought.
	 *
	 * The hit circles do stay in the svg. They are never drawn.
	 */
	/** name → the canvas standing in for that gear, and for its word */
	let plates = {};
	let words = {};
	/** name → the `<text>` the word's paints and font are read from */
	let tags = {};
	/** are the bitmaps the gears on screen right now */
	let plated = false;
	/** which glide, and which solve, the plates were drawn for — a resize under
	 *  a glide re-solves the seats and changes the box's scale, so they are
	 *  redrawn at the size they will actually be shown at */
	let plate_of = null;
	let plate_gears = null;
	/** …and at what box scale, since that is baked into the canvas' own size */
	let plate_ppu = 0;
	/** …and whether the draw took. It usually does; when it doesn't the svg
	 *  keeps the glide, jank and all, which is the one failure the eye forgives
	 *  (`@utils/plate`). */
	let plate_ok = false;
	/**
	 * Local units → box px: the viewBox's own mapping, in numbers rather than
	 * asked of the DOM.
	 *
	 * `getScreenCTM` would answer the same question and be a layout read a
	 * frame; worse, taking it *once* per glide is wrong, and that is how this
	 * was first written. The glide begins while home is still arriving — the
	 * box is measured, the hero re-solves — so a matrix read on the first frame
	 * is a matrix from before the machine had its size, and every plate came out
	 * three quarters of the size it should be and hundreds of pixels off its
	 * seat. Derived from the two numbers the box already publishes, it follows a
	 * re-solve and a resize for free.
	 *
	 * `xMidYMid meet` is `preserveAspectRatio` above: the smaller of the two
	 * ratios, and the slack split evenly — which is the whole of the mapping.
	 */
	$: pmap = plate_map(box_w, box_h, vb);
	function plate_map(w, h, v) {
		const k = Math.min(w / v[0], h / v[1]);
		if (!(k > 0) || !isFinite(k)) return null;
		return { ppu: k, ox: (w - k * v[0]) / 2, oy: (h - k * v[1]) / 2 };
	}
	$: paint_plates(fposes, pmap);

	function paint_plates(ps, map) {
		if (!ps || !fly || !map) {
			if (plated || plate_of) drop_plates();
			return;
		}
		if (plate_of !== fly.from || plate_gears !== gears || plate_ppu !== map.ppu)
			draw_plates(map);
		if (plated !== plate_ok) plated = plate_ok;
		if (!plate_ok) return;
		const { ox, oy, ppu } = map;
		for (let i = 0; i < gears.length; i++) {
			const g = gears[i];
			const cv = plates[g.name];
			const e = ps[i];
			if (!cv) continue;
			if (!e || diverging === g.name) {
				cv.style.opacity = 0;
				continue;
			}
			// the svg's two transforms, multiplied out: `.place`'s translate and
			// scale, then `.gear`'s turn about the gear's own centre — including a
			// slipping gear's own reading of the clock, which is what `.gear` would
			// have been given (`slipping`)
			const s = clutches[g.name];
			const turn = (s ? phiu - lag(s, phiu) : phiu) * g.turn + e.spin;
			const place = `translate(${ox + ppu * e.at[0]}px,${oy + ppu * e.at[1]}px) scale(${e.k})`;
			cv.style.transform = `${place} rotate(${turn}deg)`;
			cv.style.opacity = e.opacity;
			// the word rides the same pose and skips the turn — the cheat the chrome
			// has always played: the teeth turn, the word does not
			const w = words[g.name];
			if (w) {
				w.style.transform = place;
				w.style.opacity = e.opacity;
			}
		}
	}

	/** draw every flying gear, once per glide. All or nothing: a half-plated
	 *  machine is half a machine, so one gear that can't be drawn hands the
	 *  whole glide back to the svg. */
	function draw_plates({ ppu }) {
		if (!fly) return;
		// a canvas is mounted a flush *after* the glide starts (`{#if fly}`), so an
		// unmounted one is not a failure — it is this frame, and the next one has it
		for (const g of gears)
			if (fly.from[g.name] && (!plates[g.name] || !metal[g.name]?.firstElementChild))
				return;
		plate_of = fly.from;
		plate_gears = gears;
		plate_ppu = ppu;
		plate_ok = false;
		for (const g of gears) {
			const from = fly.from[g.name];
			const cv = plates[g.name];
			const node = metal[g.name];
			if (!from || !cv || !node) continue;
			const tip = g.r + ADD;
			// drawn for the biggest it gets on this trip — the giver's size or the
			// seat's, whichever is larger. Anything else hands over a bitmap that
			// spends the first half of the glide being magnified.
			const kmax = Math.max(1, from.k / ppu);
			const ms = getComputedStyle(node);
			const ok = draw_plate(cv, {
				path: g.path,
				tip,
				size: plate_size(2 * tip * ppu * kmax, 64, 512),
				// the plate wears the gear's seated size, and the pose's `k` scales it
				// exactly as it scales the svg's `.place`
				box: tip * ppu,
				fill: getComputedStyle(node.firstElementChild).fill,
				stroke: ms.stroke,
				width: parseFloat(ms.strokeWidth) || 0,
			});
			if (!ok) return;
			// …and the word, denser than the metal: a soft letter reads as a mistake
			// where a soft tooth doesn't. A gear that has none (the bare `mark`) just
			// has an empty plate, which costs one clear.
			const tag = tags[g.name];
			if (!tag || !words[g.name]) continue;
			const ts = getComputedStyle(tag);
			const said = draw_word(words[g.name], {
				text: g.label,
				tip,
				size: plate_size(2 * tip * ppu * kmax, 64, 512, 1),
				box: tip * ppu,
				// the font in the gear's own units, which is how the svg sizes it
				font: `${ts.fontWeight} ${g.font}px ${ts.fontFamily}`,
				fill: ts.fill,
			});
			// a gear whose word wouldn't draw hands the whole glide back too: the
			// svg's label is hidden under a plate, so half a plate is a nameless gear
			if (!said) return;
		}
		plate_ok = true;
	}

	/** the gears are the svg's again — every way out of a glide comes through
	 *  here, because a plate left standing is a `display: none` on the metal and
	 *  nothing on screen to replace it */
	function drop_plates() {
		plated = false;
		plate_ok = false;
		plate_of = null;
		plate_gears = null;
		plate_ppu = 0;
	}

	/** every gear's place and extra turn this frame, or null for "seated" */
	$: eposes = ent ? gears.map((_, i) => ent_pose(ent, i)) : null;
	/** An entrance has been asked for but not yet started — the `settled` gate
	 * in `begin` holds it for the two frames the box needs to measure, and left
	 * to itself the machine would paint its solved frame at rest in that window:
	 * a one-frame flash of every gear in its final place. So while the nonce is
	 * unpaid, hide the machine — both the gears and the frame fade that rides
	 * the same gate. The veil's own fade covers the gap. */
	$: pending = entrance !== played;
	/** a glide whose conversion isn't up yet (one frame, before the svg is
	 * bound) hides the same way `pending` does — anything else is a flash of
	 * every gear in its final place */
	$: veiled = pending || (fly && !fposes);
	$: fin = ent ? frame_in(ent) : fly ? fsmooth(fly.u) : veiled ? 0 : 1;

	/** the clock's reading, in machine cycles — see the rAF loop above */
	let phiu = 0;
	/**
	 * …and the gears that aren't quite on it: name → the slip they are riding
	 * (`gears/clutch.js`). A stopping gear coasts down over two teeth and a
	 * returning one bites back onto a tooth of the machine's phase, so the
	 * disengage reads as metal losing its drive rather than a frame dropping
	 * out of the film.
	 *
	 * Three things this has to get right, and all three were wrong before:
	 *
	 * - **It must not track the clock.** Written as a reactive statement that
	 *   mentions `phiu`, Svelte makes the clock a dependency and re-runs it
	 *   every frame: the "stopped" gear then follows the very clock it is
	 *   supposed to be leaving, and disengages while still turning. Reading
	 *   `phiu` inside a call is what keeps it out of the dependency list — and
	 *   `clutch` returning `prev` untouched is what keeps a re-solve (a resize,
	 *   an island arriving) from restarting a slip already in flight.
	 * - **It is per name, not one number.** A second jam ten seconds later must
	 *   not shunt the first gear forward to catch up with it.
	 * - **It is written to the metal, not through the markup.** The gear's own
	 *   reading of --phiu changes every frame, and a per-frame re-render of
	 *   four style attributes is exactly what the one clock exists to avoid.
	 *   That is what `metal` is for, and why the group's style attribute below
	 *   is written as two plain declarations: Svelte compiles those to one
	 *   `setProperty` each, which leaves anything else on the element alone —
	 *   an attribute it cannot parse becomes a `setAttribute` of the whole
	 *   thing, and would wipe this every time the entrance moved a gear.
	 */
	let clutches = {};
	/** name → the <g> the gear's metal is drawn in */
	let metal = {};
	/**
	 * …and which gears are off their bearing right now: every jammed one, and
	 * every one on its way back that hasn't matched speed yet.
	 *
	 * The return is **ordered**, the way a real one is — match speed, then
	 * engage — and it has to be. The slide home is a 0.6s transition and the
	 * bite is the whole of `SLIP`, so a gear that came home the moment the jam
	 * cleared would ride the last second of it *seated* and a fraction of a
	 * tooth out of phase, which is teeth into teeth. Parked until the clutch
	 * has landed, the catching up happens where it is honest: off the bearing,
	 * in daylight, where nothing it does can be a lie about mesh.
	 */
	let parked = new Set();
	$: engage(stopped, jams);
	function engage(names, out_of_mesh) {
		// Reduced motion is the cut, here as everywhere else: the machine is a
		// still, solved frame and the disengage is carried by the geometry alone,
		// so there is nothing to coast down from and nothing to catch up with. It
		// also has to be said out loud — without it a cleared jam would leave its
		// gear parked forever, waiting on a landing that no clock is coming to.
		if (reduce?.matches) {
			clutches = {};
			parked = new Set(out_of_mesh);
			return;
		}
		for (const name of new Set([...Object.keys(clutches), ...names])) {
			const s = clutch(phiu, clutches[name], names.has(name));
			if (s) clutches[name] = s;
			else delete clutches[name];
		}
		// a jam parks the gear at once — only the clutch may bring it home
		for (const name of out_of_mesh) parked.add(name);
		parked = parked;
	}
	/** every slipping gear's own reading of the one clock, this frame */
	function slipping(phi) {
		for (const name in clutches) {
			const s = clutches[name];
			metal[name]?.style.setProperty("--phiu", phi - lag(s, phi));
			// …and a gear that has finished coming back is a whole number of teeth
			// behind, which is a gear standing exactly where it stands: hand it to
			// the one clock again, and nothing on screen moves by so much as a
			// pixel. Otherwise every jam it ever had would cost it a lag forever.
			if (landed(s, phi)) {
				delete clutches[name];
				metal[name]?.style.removeProperty("--phiu");
				// at speed and on a tooth: now, and only now, it may drop back in
				if (parked.delete(name)) parked = parked;
			}
		}
	}

	// ── the machine, solved. Exactly one pose per pass; which one, and why in
	// that order, is `gears/machine.js`.
	$: machine = solve_machine(apps, {
		w: box_w,
		h: box_h,
		layout,
		curve,
		narrow,
		lead,
		door,
		cut,
		grain,
		grain_len,
		clear,
	});
	$: pose = machine.pose;
	/** the winning solver's whole answer — the parts that *are* this pose */
	$: sol = machine.sol;
	$: vb = machine.vb;
	$: gears = machine.gears;
	// who a jam takes down with it. One run per driven chain — the curve brings
	// exactly one, which is why its answer is the simple one: a jam is a wall
	// and everything past it stops.
	$: runs = machine.runs;

	// Who stops, once something has jammed, is the solver's answer, not this
	// file's: `stalled` walks each run from its drivers and a jam is a wall
	// (see gears/core.js — the ring has no runs, so a planet takes nothing
	// with it; a spanning run is driven at both ends and loses only what is
	// cut off from every driver).
	$: jammed = new Set(jams);
	/** a stopped gear — jammed, or cut off from every rack — coasts down */
	$: stopped = stalled(runs, jams);

	// The loop the train's rim rides: its word and its finish both wrap on
	// `rim.D`, not on the tooth pitch (see gears/Conveyor.svelte). One period,
	// one speed, so the two can never separate. The curve has no word, but its
	// rack's finish rides the same kind of loop for the same reason.
	$: conveyor =
		pose === "train" || pose === "curve"
			? {
					D: sol.rim.D,
					y0: sol.h / 2,
					/** one D per loop, each rack its own way */
					slides: (
						pose === "train"
							? [sol.left_slide, sol.right_slide]
							: [sol.rack_slide]
					).map((s) => Math.sign(s) * sol.rim.D),
				}
			: null;
	$: conv_dur = conveyor ? (DUR * conveyor.D) / (P * STEP) : 1; // the teeth's own speed
	// the door's veil covers one rack column: gutter, backing, tooth tips
	$: veil_w = PAD + DED + BACK + ADD + 0.5;


	/**
	 * A gear click on the hero, when `dive` is on: hand the gear's current
	 * pose to `Machine` (client px) and hide it here, so `Machine`'s traveler
	 * is the one node on screen. Falls through for modified clicks — those
	 * keep the real `<a>` navigation. Returns false if `Machine` can't take
	 * the dive (not settled, already diving); the shell lets the `<a>` navigate.
	 */
	function on_dive(ev, g, i) {
		if (ev.metaKey || ev.ctrlKey || ev.shiftKey || ev.altKey || ev.button !== 0)
			return;
		const ctm = svg?.getScreenCTM?.();
		if (!ctm) return;
		ev.preventDefault();
		const e = eposes?.[i] ?? fposes?.[i];
		const at = e?.at ?? g.at;
		const pt = new DOMPoint(at[0], at[1]).matrixTransform(ctm);
		dispatch("dive", {
			name: g.name,
			href: g.href,
			x: pt.x,
			y: pt.y,
			k: ctm.a, // client px per local unit — the gear path is 1:1
			R: phiu * g.turn + (e?.spin ?? 0),
		});
		diverging = g.name;
	}
</script>

<div
	class="gears-box"
	class:above={!!ent || !!fly}
	bind:clientWidth={box_w}
	bind:clientHeight={box_h}
>
	<svg
		class="gears"
		class:safe={!!safety}
		class:bleed={!clip || !!fly}
		viewBox="0 0 {vb[0]} {vb[1]}"
		preserveAspectRatio="xMidYMid meet"
		stroke-width={vb[0] * 0.0025}
		class:glide={settled}
		class:entering={!!ent || !!fly}
		style="--tone:{safety ? `var(--tone-${safety})` : ''};--rim-h:{safety
			? `var(--tone-${safety}-h)`
			: ''};--graffiti:{graffiti};--bsw:{vb[0] * 0.0025 * BOLD}"
		bind:this={svg}
	>
		{#if pose === "curve"}
			<!-- The overlay's narrow pose: one rack up a side edge — the thumb's, or
			     its mirror (`sol.side`) — with the gears hung off it along a curve
			     that sweeps to the far top corner. One driver, so the shape was drawn
			     rather than solved for (see `solve_curve`); the head is your own
			     gear, at the bottom of the rack. -->
			<Frame href={frame_href} opacity={fin}>
				<!-- the rack and its finish are one part, as on the train: the same
				     `rack_path` (teeth + backing + end line) and the same worked-metal
				     grain riding the conveyor. No rim word is cut into this one. -->
				<g>
					<Rack d={sol.rack} slide={sol.rack_slide} />
					<Grain d={sol.rim.grain[0]} D={conveyor.D} slide={conveyor.slides[0]} />
				</g>
			</Frame>
		{:else if pose === "train"}
			<!-- the ring, unrolled: two racks and the serpentine between them -->
			<defs>
				{#if fly}
					<!-- a glide lifts the svg's clip (`bleed`) so the arriving gears
					     can be seen crossing the band's edge — but the racks are drawn
					     past both ends on purpose, and letting that show for the
					     glide's 0.6s only to snap off with the clip is a pop. The
					     frame keeps its own clip instead, so its picture never
					     changes when the svg's comes back. -->
					<clipPath id="fly-band">
						<rect width={vb[0]} height={vb[1]} />
					</clipPath>
				{/if}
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
					y1={sol.h * 0.8}
					x2="0"
					y2={sol.h * 0.98}
				>
					<stop offset="0" class="veil-out" />
					<stop offset="1" class="veil-in" />
				</linearGradient>
			</defs>
			<!-- …and it arrives the way the other two poses do: the frame fades, and
			     it goes first. The train was the one pose that skipped this — racks,
			     rim and finish were simply *there* on the first frame, so the only
			     thing on screen with an arrival was the gears. -->
			<g style="opacity:{fin}" clip-path={fly ? "url(#fly-band)" : undefined}>
				<Frame href={frame_href}>
					<!-- both racks are drivers: they are the one rim, unrolled, so no
					     break in the chain stops either of them. Each side is grouped
					     with its own finish; the columns never overlap, so the grouping
					     repaints nothing. -->
					{#each [0, 1] as k}
						<g>
							<Rack
								d={k ? sol.right : sol.left}
								slide={k ? sol.right_slide : sol.left_slide}
							/>
							<Grain
								d={sol.rim.grain[k]}
								D={conveyor.D}
								slide={conveyor.slides[k]}
							/>
						</g>
					{/each}
					{#if variant === "hero"}
						<Rim pose="train" {sol} {conveyor} {etch} {cut} {word} />
					{/if}
					<!-- over each rack and its word, under the gears. stroke="none"
					     matters — the svg's default stroke inherits to every child,
					     and a rect would otherwise show it as a frame. -->
					<rect
						width={veil_w}
						height={sol.h + 4}
						fill="url(#rack-fade)"
						stroke="none"
						pointer-events="none"
					/>
					<rect
						x={sol.w - veil_w}
						width={veil_w}
						height={sol.h + 4}
						fill="url(#rack-fade)"
						stroke="none"
						pointer-events="none"
					/>
				</Frame>
			</g>
		{:else}
			<!-- the planetary ring -->
			<g
				class="place"
				style="transform:translate({sol.c[0]}px,{sol.c[1]}px);opacity:{fin}"
			>
				<!-- the rim and its word are one object, so they are one target -->
				<Frame href={frame_href}>
					<g class="gear ring" style="--turn:{sol.turn}deg">
						<path d={sol.path} />
						<!-- the finish, inside the ring's own group so it turns with the
						     metal. Drawn before the rim's words, so they sit on the
						     surface rather than under it. -->
						<Grain d={sol.grain} />
					</g>
					{#if variant === "hero"}
						<Rim pose="ring" {sol} {etch} {cut} {word} />
					{/if}
				</Frame>
			</g>
		{/if}

		{#each gears as g, i (g.name)}
			{@const e = eposes?.[i] ?? fposes?.[i]}
			<!-- `--h` is declared here and not on `.gear`, because the label is
			     `.gear`'s *sibling*: down there the hue is out of scope, and a
			     property only picks up an override if it references var(--h)
			     directly, on an element under the one that redeclared it.

			     And it is the **only** thing this attribute may say. The entrance's
			     opacity used to ride along behind it, `--h:…{e ? ';opacity:…' : ''}`,
			     and it never once reached the screen: a style attribute whose first
			     declaration is a custom property compiles to a single
			     `setProperty('--h', …)` — the compiler cannot know where a custom
			     property's value ends, because they take arbitrary tokens — so the
			     `;opacity:0.4` became part of *--h* and no gear ever faded. The fade
			     lives on `.place` below now, as a presentation attribute, where
			     there is nothing to parse and nothing to swallow it. -->
			<a
				href={variant === "hero" ? g.href : undefined}
				class="app"
				class:jammed={jammed.has(g.name)}
				class:plated={plated && !!fposes?.[i]}
				style="--h:calc(var(--hue) + {g.hue})"
				title={(jammed.has(g.name)
					? `${g.label} has work that isn't saved`
					: up[g.name] === false
						? `${g.label} isn't answering`
						: g.label) + (says.includes(g.name) ? " — has news" : "")}
				on:click={dive ? (ev) => on_dive(ev, g, i) : undefined}
			>
				<!-- a jammed gear is retracted off its bearing, by the solved hop:
				     out of mesh, with daylight, and *still* — but the geometry is
				     what says so, since a still machine is also the reduced-motion
				     machine. It stays there past the jam being cleared, until the
				     clutch has it back at speed and on a tooth (see `parked`). -->
				<!-- …and the whole of the gear — metal, hit target, label — comes up
				     together, since they are one part arriving. See the mark above for
				     why this is an attribute rather than another declaration. -->
				<!-- the glide's scale rides the same transform (an entrance pose has
				     none — `?? 1` — and writing scale(1) changes nothing it drew) -->
				<g
					class="place"
					opacity={diverging === g.name
						? 0
						: e
							? e.opacity
							: veiled
								? 0
								: undefined}
					style="transform:translate({e
						? e.at[0]
						: g.at[0] +
							(parked.has(g.name) ? g.retract.u[0] * g.retract.d : 0)}px,{e
						? e.at[1]
						: g.at[1] +
							(parked.has(g.name) ? g.retract.u[1] * g.retract.d : 0)}px) scale({e?.k ??
						1})"
				>
					<!-- `--spin` is the entrance's, *added* to the machine's own turn:
					     the gear rolled here, so what it owes is a real rotation and not
					     a correction. It is exactly zero the moment it seats.

					     Both declarations are written out plainly, and that is load-
					     bearing rather than tidiness: written so, Svelte compiles them
					     to one `setProperty` each and leaves the rest of the element's
					     style alone — which is what lets the clutch put this gear's own
					     --phiu on the same node every frame (see `clutches`). Fold a
					     conditional chunk back into the attribute and the compiler can
					     no longer read it: it becomes one `setAttribute` of the whole
					     string, wiping the clutch's write every time a gear moves. -->
					<g
						class="gear"
						class:down={up[g.name] === false}
						class:bold={says.includes(g.name)}
						bind:this={metal[g.name]}
						style="--turn:{g.turn}deg;--spin:{e ? e.spin : 0}deg;"
					>
						<path d={g.path} />
					</g>
					{#if variant === "hero"}
						<circle r={g.r} class="hit" />
						<!-- bound because the glide's plate wears this word's own paints
						     and font, asked of it rather than re-derived (`draw_plates`) -->
						<text
							class="tag"
							font-size={g.font}
							dy={TEXT_DY}
							bind:this={tags[g.name]}>{g.label}</text
						>
					{/if}
				</g>
			</a>
		{/each}
	</svg>

	<!-- the glide's plates: one texture per flying gear, over the svg — the
	     metal they stand in for is hidden while they are up (`draw_plates`). -->
	{#if fly}
		<div class="plates" class:on={plated} aria-hidden="true">
			{#each gears as g (g.name)}
				<canvas class="plate" bind:this={plates[g.name]}></canvas>
				<canvas class="plate" bind:this={words[g.name]}></canvas>
			{/each}
		</div>
	{/if}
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
	/* …and above the island's sheet *while the machine is moving* — an entrance,
	   a handed-over glide. The sheet is what covers the machine at rest (the
	   shell's island is z 1), and a gear crossing its edge mid-flight would be
	   sliced by it. Under the machine's raised layer (3), so a dive's disc, the
	   search and the cover all stay in front. **Not on home**: there the sheet
	   covers the machine *by design*, moving or not, and the shell answers this
	   class with `auto` (`shell.scss`) so a gear is never pasted on the strips. */
	.gears-box.above {
		z-index: 2;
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
	/* The svg clips to its viewBox by default (`.gears`), which is right for a
	   band — home's hero height, whose racks are drawn past both ends so the
	   slide never shows a gap, clipped to keep that over-extend off the island.
	   `.bleed` lifts the clip for the overlay, whose full-bleed box is the
	   screen: the entrance rolls gears in from off the left of a
	   right-anchored stage, and the teeth must draw past the viewBox to read
	   as arriving. At rest the over-extend spills past the viewport, which the
	   page's own `overflow: hidden` keeps off the screen. */
	.gears.bleed {
		overflow: visible;
	}
	/* Every word in the machine, wherever it is drawn — the parts in `gears/`
	   have their own scopes, and a scoped `text` rule would not reach them.
	   Written as one global inside `.gears` rather than scoped-and-repeated,
	   *and* deliberately left at one class of specificity: everything that
	   overrides it does so with a single class of its own (.tag, .label),
	   and a scoped `.gears text` would outweigh all of them. */
	:global(.gears text) {
		fill: var(--text-main);
		stroke: none;
		text-anchor: middle;
		pointer-events: none;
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
	.hit {
		fill: transparent;
		stroke: none;
	}
	/* A gear in flight is two bitmaps (`draw_plates`), so the metal and the word
	   both stand down. The hit circle stays: it is never drawn, and it is what
	   the gear still *is* while it flies. An empty subtree is the point — nothing
	   to raster, and nothing to invalidate when the glide moves the node. */
	.app.plated .gear,
	.app.plated .tag {
		display: none;
	}

	/* The plates themselves — sized, centred and transformed from JS, because
	   every number they need is the one the glide already has. `will-change` is
	   not a hint here, it is the fix: it is what buys each one the layer the
	   compositor moves instead of the CPU re-rastering. */
	.plates {
		position: absolute;
		inset: 0;
		pointer-events: none;
	}
	.plate {
		position: absolute;
		left: 0;
		top: 0;
		visibility: hidden;
		will-change: transform;
	}
	.plates.on .plate {
		visibility: visible;
	}

	/* --phi/--phi2: the one clock, advanced by rAF (see header). Everything
	   that moves is a pure function of these — no element has a timeline of
	   its own, so none can fall out of step. Zero until the clock first
	   ticks, which is the solved, meshed frame. Declared here, on the one
	   element every part is under, which is also how the parts get them. */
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
	/* The rim: the machined part, and the one surface the household's state
	   colours. Its unrolled selves are Rack.svelte's, with the same paints for
	   the same reasons. The gears inside it keep the page's own ground, so a
	   gear is always legible *against* the machine. */
	.gear.ring {
		fill: var(--rim);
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
	.gear {
		transform-origin: 0 0;
		transform: rotate(calc(var(--phiu) * var(--turn) + var(--spin)));
		will-change: transform;
		stroke: var(--text-main);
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
	/* A gear with something to say (`says`, `@utils/news::BOLD`): the same
	   outline at twice the ink. Its line is the gear's only ink — the fill is
	   the page's ground — so bolder *is* the machine's word for "there is
	   something here", and the label beside it already wears bold type. The
	   width is a number off the box (`--bsw`, the svg's own stroke-width times
	   `BOLD`), so the mark keeps its proportion at every size and in every
	   pose. */
	.gear.bold {
		stroke-width: var(--bsw);
	}
	/* Safety is the *frame's* channel, everywhere: the ring here, the serration
	   in the chrome. Never a gear — those carry sync, and one element carrying
	   two greens is one green too many. The racks say the same thing in
	   Rack.svelte.

	   …and the metal itself takes the state's hue, at the metal's own lightness
	   and chroma — set on the svg, in the markup, beside --tone. It has to be
	   up there and not on .ring: --rim resolves its var()s where it is
	   *declared*, and the rim's words are .ring's siblings anyway. The rim
	   doesn't turn green; it is the same machined surface at a different
	   temperature, and the word cut into it comes along for free. */
	.safe .ring {
		stroke: var(--tone);
	}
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
	/* …and the ring, when the frame is a link. Same hygiene, same reason; the
	   anchor itself is Frame.svelte's, the metal is ours. */
	:global(.frame) .ring path {
		fill: #ccc;
		fill: var(--rim);
	}
	:global(.frame[href]:hover) .ring path {
		fill: #e0e0e0;
		fill: oklch(
			calc(var(--rim-l) + var(--grain-d)) calc(var(--c-acc) * var(--rim-cm))
				var(--rim-h)
		);
	}
	/* the clock itself is frozen for reduced motion (see the rAF loop), which
	   leaves the solved frame; the glide goes quietly too. Nothing is moving,
	   so the compositor layers above aren't earning their keep — drop them.
	   Each part in `gears/` drops its own for the same reason. */
	@media (prefers-reduced-motion: reduce) {
		/* specific enough to beat `.glide .place` above, which it must */
		.glide .place {
			transition: none;
		}
		.gear {
			will-change: auto;
		}
	}
</style>
