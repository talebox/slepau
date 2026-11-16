<script context="module">
	/** how many serrations this page has drawn — the brush ids' one source, so a
	 *  page with a stage and a loupe has two gradients and not one owned twice */
	let brushed = 0;
</script>

<script>
	/**
	 * **The serration** — the top edge's standing rent, and the one thing that
	 * says a sound is playing.
	 *
	 * Every door wears this: `Chrome.svelte` on a standalone app, `Machine.svelte`
	 * in the shell, the playground on `/play`. It is extracted for that reason
	 * (`docs/ui/chrome.md`, "The sound in the corner"): three hand-copies of a
	 * path are three different top edges the moment one of them is tuned, and the
	 * bend has to be the *same* bend in the room where its numbers are turned and
	 * in the lane where they ship.
	 *
	 * **The bend is the record; the mark is the ear.** The edge's depth at every
	 * tooth is the window's level (`bend_at`), and *where the sound is heard* is
	 * said twice — a small **bell** swells the bend at the play head's own place
	 * (`heard_bell`, `bell`/`bell_teeth`, steep and a band deep: owner, 2026-11-02
	 * *it has to be steeper* / *make it bell: 1*), and a half-disc **bead** stands
	 * on the edge at that same place (`hear_bead`, `--text-bright`: white on a dark
	 * door, dark on paper). The record says *how loud*, the bell says *here* in
	 * depth and the bead says *here* in ink; both stand at `lead` by construction.
	 *
	 * **The rack is this component's.** It owns the strip — `rack_h` at `span`
	 * module units, the pitch, tooth width and phase the gear meshes — because a
	 * path that changes every frame cannot be a prop. Flat, it is byte for byte
	 * the `d` `@utils/chrome::parts` solved before, so nothing about the gear's
	 * seat or the travel (`--slide`) moves.
	 *
	 * **And the hue turns along the curve** (`tint_field`): the derivative of the
	 * record is a **field along the edge** (owner's word: *i don't mean the color
	 * of the entire serration but of points along the curve*), so each point of
	 * the curve leans toward **the tone rotated** — the palette's own lightness
	 * and chroma, its hue turned by `turn` (`ink_of`) — in proportion to how hard
	 * the level is changing *there*, the most a hard change may take being the
	 * `hue` knob. Not toward a fixed ink colour: mixed into a blue door's own 195
	 * a fixed 265 is another blue (the owner's "same shit blue"), while a
	 * rotation is a distant colour on every door.
	 *
	 * One path has one stroke colour, so the field is painted as a **gradient
	 * along the edge**: a stop per tooth (owner, 2026-11-02: 2× the resolution it
	 * drew with before, `stops_for`), each mixed toward the ink by its
	 * own derivative. A frame writes the `d` *and* the stops that moved — and
	 * nothing at all on a plateau, where every stop already says the tone. At
	 * rest every stop **is** the tone and the path wears the plain `var(--tone)`
	 * (the gradient is not even referenced), so a door with no sound in it draws
	 * the colour it always drew.
	 *
	 * **Safety is exempt.** `safety` is the household's answer, handed down by the
	 * two components that already know it (`Chrome.svelte`, `Machine.svelte`) and
	 * by the room's tone switch. In warn/bad the ink is not mixed at all: the
	 * edge keeps its alarm colour and only its *shape* tells the sound, because an
	 * amber hairline leaning violet is the one reading the top edge may not make
	 * in trouble. A prop and not a `--tone`-derived test at paint time: the answer
	 * is already a prop of both parents, and asking the DOM what colour something
	 * is would put a style read in the frame loop.
	 *
	 * The loop is per-frame **only while there is something to read** and while
	 * the bend is still settling: no peaks means the resting hairline and no
	 * animation at all, and under `prefers-reduced-motion` that audience gets the
	 * straight rack, not a slower bend (`docs/ui/chrome.md`).
	 */
	import { onDestroy } from "svelte";
	import { get } from "svelte/store";
	import { sound } from "@stores/sound";
	import { id_of, peaks_of } from "@stores/peaks";
	import {
		SWELL,
		bent_rack,
		follow,
		frame_clock,
		hear_bead,
		HEAR_R,
		ink_of,
		normalized,
		peak_of,
		reader,
		shaped,
		smoothed,
		stops_for,
		struck,
		teeth_on_edge,
		tint_field,
		tint_stops,
		tooth_levels,
		window_for,
	} from "@utils/serration";

	/** the edge's length, in module units — the rack is exactly this long, and
	 *  the clip's window is mapped across exactly it */
	export let span = 0;
	/** the bend's numbers — `SWELL`'s shipped set unless the room is turning it */
	export let knobs = SWELL;
	/** the household's answer, and the ink's exemption: "ok" is the only tone
	 *  that takes a sound's ink. This is a prop rather than a read of `--tone`
	 *  because both parents already decide it (`Chrome.svelte`,
	 *  `Machine.svelte`) and a style read in the frame loop would be the second
	 *  place that knows what trouble looks like */
	export let safety = "ok";
	/** where the level comes from: `"sound"` (the shell's one element), `"idle"`
	 *  (nothing — the resting rack), `"envelope"` (the room's synthetic record,
	 *  so the bend can be watched with no sound at all) or `"peaks"` (a record
	 *  that exists, looped — the room's other fake level) */
	export let source = "sound";
	/** force the reduced-motion answer: `undefined` is the OS's, which is the
	 *  only honest default — the room toggles it to see that audience's edge */
	export let reduce = undefined;
	/** a face to read instead of the store's, when `source` is `"peaks"` */
	export let face = null;

	const clock = frame_clock();

	/** what the last frames cost, ms: the room prints these instead of claiming
	 *  a bent rack is cheap (`docs/ui/chrome.md`, "The playground") */
	export function cost() {
		return { mean: clock.mean, max: clock.max, n: clock.n, size: clock.size };
	}

	/** the one path — its `d` is written imperatively while the edge bends, so a
	 *  frame is a string and an attribute, not a component update */
	let strip = null;

	// ── the ink's field ──

	/** a page may hold two serrations (the room draws a stage and a loupe), and a
	 *  gradient is addressed by id — so each instance owns its own brush. The
	 *  counter is the module's, not the instance's: two instances each starting at
	 *  `1` is two brushes with one id, and the second one paints with the first
	 *  one's stops. */
	const uid = `serration-ink-${++brushed}`;

	/** how many stops the field is drawn with — the teeth's count, never the
	 *  screen's (`stops_for`) */
	let zones = 4;
	$: zones = stops_for(teeth_on_edge(span));
	/** the stop nodes themselves (bound in the markup), and the mix each one was
	 *  last written with, in whole percent: a frame writes only what moved.
	 *
	 *  `nodes` is maintained **by the bindings alone** and never reallocated: a
	 *  fresh array on a width change would be filled with `null`s, because
	 *  `bind:this` only fires for the stops being created or destroyed — the
	 *  surviving ones would keep painting their last mix and the ink would freeze
	 *  at whatever the last width left (a door is resized, or the phone turns). So
	 *  a width change resets the *write* cache and leaves the nodes where they
	 *  are; `ink` walks `zones`, not the array's length. */
	let nodes = [];
	let inked = [];
	/** a change of width changes the stop count: the mixes must be written again */
	let made = 0;
	$: if (zones !== made) {
		made = zones;
		// `-1` is "not written yet": a surviving stop still wears the mix the last
		// width gave it, so a zeroed cache would leave it there (`pct === inked[k]`)
		inked = new Array(zones).fill(-1);
	}
	/** is the path wearing the gradient right now — at rest it wears the plain
	 *  `var(--tone)` its stylesheet names, exactly as every door always has */
	let washed = false;

	$: K = { ...SWELL, ...(knobs || {}) };
	/** **The listener's bead** (`hear_bead`): the half disc hanging from the top
	 *  edge at the play head's own place. It is drawn **outside** the travelling
	 *  group — the teeth slide under it and the bead stays where the window leans
	 *  from — and it is a shape, never a control: nothing about where the ear is
	 *  is pressed here (a seek is the record's own, in the player). */
	$: bead = hear_bead(span, K.lead);
	/** **Is the record playing** — the bead's own gate, and **not** the bend's
	 *  (`live`): the bend keeps its last picture and flattens over `settle` (2s),
	 *  which is the *shape's* tail, while the ear leaves at once (owner,
	 *  2026-11-02: *slides up immediately when the song stops*). A store that is
	 *  paused is an ear that is not there. The room's own sources (`envelope`,
	 *  `peaks`) have no player, so there the stage is the record and `live` is the
	 *  answer. */
	$: ear = source === "sound" ? !!$sound.playing && !!$sound.src : live;
	/** the resting rack: the straight one, and the `d` every door has always had */
	$: rest = span > 0 ? bent_rack(span, null) : "";

	let os_reduce = false;
	$: still = reduce ?? os_reduce;
	if (typeof window !== "undefined" && window.matchMedia) {
		const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
		os_reduce = mq.matches;
		mq.addEventListener?.("change", (e) => (os_reduce = e.matches));
	}

	// ── the record ──

	/** the playing body's peaks, asked for once per record */
	let peaks = null;
	let peaks_for = null;
	$: rid = source === "sound" ? id_of($sound.src) : null;
	$: if (rid && rid !== peaks_for) {
		peaks_for = rid;
		peaks = null;
		peaks_of(rid).then((v) => {
			// a later record already replaced this ask
			if (peaks_for === rid) peaks = v;
		});
	}

	/** the room's synthetic record — two periods that never line up (~3.5s and
	 *  ~1.2s), so a ten-second window has a body to bend and not a sine wave */
	const envelope = (t) =>
		Math.max(
			0,
			Math.min(1, 0.5 + 0.3 * Math.sin(t / 0.55) + 0.2 * Math.sin(t / 0.19))
		);

	/** the room's play head over a record it is not playing, looping */
	let head = 0;

	/** The frame's window: a level reader, and the clip's second the edge starts
	 *  at — or `null` when there is nothing measured to bend, which is the
	 *  resting rack and no loop. The head sits `lead` in from the left, so the
	 *  edge leans on what is *coming*.
	 *
	 *  **The window is the teeth's** (`window_for`), so a wider edge shows more of
	 *  the record rather than the same stretch in finer pieces.
	 *
	 *  **And the head is a clock of this loop's own, not the element's.** The
	 *  shell writes `$sound.position` on the element's `timeupdate`, which lands
	 *  about four times a second — a quarter of a second per step is a whole
	 *  bucket of a real recording, so a window that jumped on it shifted the
	 *  entire edge sideways in steps while the synthetic record (read off the
	 *  frame clock) slid smoothly (owner's eye, 2026-11-02: *on a real record
	 *  there's jitter*). The store's number is the truth; this anchors to it
	 *  whenever it moves and counts the seconds in between, so the edge moves
	 *  the way the element actually plays. */
	let anchor = { pos: 0, at: 0 };
	function position_at(ms) {
		const s = get(sound);
		if (s.position !== anchor.pos) anchor = { pos: s.position, at: ms };
		const pos = anchor.pos + (s.playing ? (ms - anchor.at) / 1000 : 0);
		const secs = s.duration || 0;
		return secs > 0 ? Math.min(pos, secs) : pos;
	}

	function window_now(t, dt, ms) {
		const lead = Math.max(0, Math.min(1, Number(K.lead) || 0));
		const w = window_for(teeth_on_edge(span), K);
		if (source === "envelope") return { read: envelope, from: t - lead * w };
		if (source === "idle") return null;
		if (source === "peaks") {
			const secs = face?.secs || 0;
			head = secs > 0 ? (head + dt) % secs : 0;
			const read = reader(face?.peaks, secs);
			return read ? { read, from: head - lead * w } : null;
		}
		const s = get(sound);
		if (!s.playing || !s.src) return null;
		const secs = peaks?.secs || s.duration;
		const read = reader(peaks?.peaks, secs);
		return read ? { read, from: position_at(ms) - lead * w } : null;
	}

	/** the window as one level per tooth, then smoothed over a width **in teeth**
	 *  (`per_tooth` is the whole decision: how much of the clip a tooth shows),
	 *  and the strike blended in on top of it (`struck`: the level alone stands
	 *  still on a steady passage).
	 *
	 *  The smoothed levels are kept beside the struck ones: the hue is the
	 *  derivative's own reading (`tint_field`), and a derivative taken *of the
	 *  strike* would be measuring its own echo. */
	function levels_of(win) {
		const teeth = teeth_on_edge(span);
		const per = Math.max(0, Number(K.per_tooth) || 0);
		const plain = smoothed(tooth_levels(win.read, win.from, per, teeth), K.smooth_teeth);
		return { levels: struck(plain, per, K), plain, per };
	}

	/** one mix string per whole percent, built once — a frame writes a value, not
	 *  a new sentence, for every stop that moved. **oklch**, so the stop is a
	 *  colour on the arc between the tone and its turn at the palette's own
	 *  chroma (oklab would blend along the chord and lose it); the oklch hazard —
	 *  an amber leaning on a fixed ink taking the arc through green — cannot
	 *  happen because warn/bad take no ink at all (`safety`). */
	const MIX = [];
	let mixed_for = null;
	const mix = (pct) => {
		if (mixed_for !== K.turn) {
			MIX.length = 0;
			mixed_for = K.turn;
		}
		return (MIX[pct] ??=
			`color-mix(in oklch, var(--tone) ${100 - pct}%, ${ink_of(K.turn)} ${pct}%)`);
	};

	/** **The ink, as the brush's stops.** Each stop takes the tone *turned*
	 *  (`ink_of`) by the hardest change at the tooth it sits on
	 *  (`tint_stops`), faded in with the bend it belongs to (`lvl / 0.2`: once the
	 *  edge is a fifth deep the ink is at its own magnitude, and below that — on
	 *  the way in, and while a stopped sound settles flat — it leans with it), and
	 *  the tone alone where nothing moves. `0` is a plain `var(--tone)`, the
	 *  resting edge's own colour, so a plateau costs no write at all after the
	 *  first frame that says so. */
	function ink(tints, lvl) {
		const n = Math.min(nodes.length, zones);
		if (!n) return;
		const m = tints?.length ?? 0;
		const live = m ? Math.min(1, Math.max(0, Number(lvl) || 0) / 0.2) : 0;
		for (let k = 0; k < n; k++) {
			const v = m ? Math.max(0, Math.min(1, (tints[k] ?? 0) * live)) : 0;
			const pct = Math.round(v * 100);
			if (pct === inked[k]) continue;
			inked[k] = pct;
			nodes[k]?.style.setProperty("stop-color", pct > 0 ? mix(pct) : "var(--tone)");
		}
	}

	/** One place writes the frame: the `d`, the brush the path wears (the gradient
	 *  while there is a picture, the stylesheet's own tone at rest), and the ink. */
	function draw(levels, depth, tints) {
		const show = !!levels;
		if (strip) {
			strip.setAttribute("d", show ? bent_rack(span, normalized(levels), K, depth) : rest);
			if (show !== washed) {
				washed = show;
				const brush = show ? `url(#${uid})` : "";
				strip.style.stroke = brush;
				strip.style.fill = brush;
			}
		}
		ink(show ? tints : null, show ? depth : 0);
	}

	// ── the loop ──

	let raf = 0;
	let last = 0;
	/** is there a source to read (as opposed to a bend still settling) */
	let on = false;
	/** the meter's depth, `0..1` in the shaped curve's own units */
	let lvl = 0;
	let live = false;
	/** **the last shape a source gave**, held while the meter settles — a sound
	 *  that stops has not un-drawn the window, it has stopped feeding it: the
	 *  edge keeps the picture it had and flattens back over `settle` (owner's
	 *  report, 2026-11-02: *the serration doesn't settle over 2s after the sound
	 *  stops*) */
	let held = null;
	/** the field that came with the held shape — the ink fades with the bend */
	let held_tints = null;

	function frame(t) {
		raf = requestAnimationFrame(frame);
		const dt = last ? Math.min(0.1, (t - last) / 1000) : 1 / 60;
		last = t;
		const t0 = performance.now();
		const win = on && !still ? window_now(t / 1000, dt, t) : null;
		const read = win ? levels_of(win) : null;
		const levels = read?.levels ?? null;
		if (read) {
			held = levels;
			// the ink is the ok tone's alone: in warn/bad the edge keeps its alarm
			// colour and only the shape tells the sound (`safety`)
			held_tints =
				safety === "ok" ? tint_stops(tint_field(read.plain, read.per, K), zones) : null;
		}
		// the depth is the window's loudest tooth, through the curve; the shape is
		// the record's, divided by its own peak (`normalized`) so the two recombine
		const want = levels ? shaped(peak_of(levels), K.curve) : 0;
		const rate = want > lvl ? K.attack : on ? K.release : K.settle;
		lvl = follow(lvl, want, dt, rate, rate);
		// a stopped sound keeps its last picture and flattens it (`settle`); a
		// reduced-motion audience gets the resting rack and nothing else
		const shape = levels ?? (still ? null : held);
		const show = !!shape && lvl > 0.004;
		const tints = levels ? held_tints : show ? held_tints : null;
		draw(show ? shape : null, show ? lvl : 0, show ? tints : null);
		clock.push(performance.now() - t0);
		if (show !== live) live = show;
		// settled, and nothing asked for: stop paying for a frame nobody sees
		if (!on && !show) {
			lvl = 0;
			halt();
		}
	}

	$: want_run =
		!still &&
		(source === "envelope" ||
			(source === "peaks" && !!face) ||
			// a record's peaks that have not landed yet are a bend nobody can see:
			// one ask in flight is not a reason to spin a loop that draws nothing
			(source === "sound" && $sound.playing && !!$sound.src && !!peaks));
	$: control(want_run, still);

	/** One place decides whether a frame is owed. */
	function control(want, reduced) {
		on = want;
		if (reduced) {
			// the straight edge draws no frames at all, so the room must not read a
			// stale cost from the last sound it saw
			clock.clear();
			halt();
		} else if (on || lvl > 0.004) start();
	}

	function start() {
		if (!raf) {
			last = 0;
			raf = requestAnimationFrame(frame);
		}
	}

	/** back to the resting rack at once — reduced motion is the hairline, not a
	 *  bend that happens to be small, and a stopped source's tail is the meter's
	 *  own (it settles), not this */
	function halt() {
		if (raf) cancelAnimationFrame(raf);
		raf = 0;
		last = 0;
		lvl = 0;
		held = null;
		held_tints = null;
		live = false;
		draw(null, 0, null);
	}

	onDestroy(() => {
		if (raf) cancelAnimationFrame(raf);
		raf = 0;
	});
</script>

<!-- One path, and the bend is inside its `d`: the teeth's travel carries it
     along, and a tooth is always the same tooth — the root moves, the tips ride
     with it. The gradient is the ink's field (`ink`): every stop starts at the
     tone, so at rest it is inert, and while a record moves the frame writes the
     stops whose derivative changed. -->
<g class="serration" class:live>
	<defs>
		<linearGradient
			id={uid}
			gradientUnits="userSpaceOnUse"
			x1="0"
			y1="0"
			x2={span > 0 ? span : 1}
			y2="0"
		>
			{#each Array(zones) as _, i}
				<stop
					offset={zones > 1 ? i / (zones - 1) : 0}
					style="stop-color: var(--tone)"
					bind:this={nodes[i]}
				/>
			{/each}
		</linearGradient>
	</defs>
	<path class="strip" d={rest} bind:this={strip} />
</g>

<!-- The bead where the sound is heard (`hear_bead`), one element and no frames:
     its `d` is a function of the span and `lead` alone. It stands outside the
     travelling group (`.serration`'s `--slide`), because the picture slides
     under the ear and the ear does not slide. -->
<g class="hear" class:on={ear} style={`--hear-r:${HEAR_R}`}>
	<path d={bead} />
</g>

<style>
	/* The serration carries safety: warn/bad are the household's alarm colours,
	   and ok is themed to the app's own hue — so the colour along the top edge is
	   the colour you're in when all is well, and the one thing that overrides it
	   is trouble.

	   **A playing sound turns that tone point by point; it never replaces it.**
	   The path wears this stylesheet's `var(--tone)` at rest, and the ink's
	   gradient (`ink`) only while a record is moving — its stops a mix of the
	   tone and *the tone rotated* (`ink_of`), the hardest change of the window
	   taking the `hue` knob's fraction of the turn. In warn/bad no stop is mixed
	   at all: an amber hairline that leaned violet would stop reading as trouble. */
	.serration {
		fill: var(--tone);
		fill-opacity: 0.2;
		stroke: var(--tone);
		/* the parents scale this drawing, so the line's weight is stated here —
		   0.25 module units, the width every rack in the machine wears. The bend
		   is geometry, not a scale, so this stays true everywhere along it. */
		stroke-width: 0.25;
		transform: translateX(calc(var(--slide, 0) * 1px));
		will-change: transform;
	}
	@media (prefers-reduced-motion: reduce) {
		.serration {
			will-change: auto;
		}
	}
	/* **The bead** (owner, 2026-11-02: *a semicircle, radius 4px at that edge,
	   white on dark theme and dark on white theme*). `--text-bright` is exactly
	   that pair — the palette's own strongest ink flips with the theme (near-black
	   on paper, near-white on the dark doors), so the bead reads as a bead on
	   every door without a second token or a scheme test. Filled, not stroked:
	   it is a place, not a length, and the rack's 0.25 hairline is the line's
	   weight, not this one's. */
	.hear {
		fill: var(--text-bright);
		pointer-events: none;
		/* **No fade: the bead slides** (owner, 2026-11-02: *don't make it fade, just
		   make it slide in/out*). Up out of the edge on its own track when the song
		   stops, down into the edge when it plays — one second each way, because a
		   slide shot over in a couple of frames reads as a jump and not as leaving.

		   **And it is *gone* once it has arrived up there**: a drawing's overflow is
		   the host svg's business, and the room's stage is not the window's edge
		   (owner: *not enough… i still see it when hidden*). `visibility` flips the
		   instant the slide ends — a delayed switch, never a fade. */
		transform: translateY(calc(var(--hear-r, 0.84) * -2.4px));
		visibility: hidden;
		transition:
			transform 1s cubic-bezier(0.2, 0.7, 0.3, 1),
			visibility 0s linear 1s;
	}
	.hear.on {
		transform: translateY(0);
		/* in at once, then the slide (no delay on the way in: the bead is already
		   where it *was*, and a late appearance would read as a second bead) */
		visibility: visible;
		transition:
			transform 1s cubic-bezier(0.2, 0.7, 0.3, 1),
			visibility 0s;
	}
	@media (prefers-reduced-motion: reduce) {
		.hear {
			transition: none;
		}
	}
</style>
