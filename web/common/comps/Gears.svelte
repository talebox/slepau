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
	 *   - "hero" — labelled, tappable. The launcher: the home island and the
	 *              guest door. Note that only the *planets* are anchors — the
	 *              ring is talebox, and the way to it is the chrome's mark.
	 *   - "mark" — unlabelled, non-navigating.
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
	import { app_href } from "@stores/registry";
	import { solve_ring, solve_train, STEP, P, PAD, ADD, DED, BACK } from "@utils/gears";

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

	const BASE_TEETH = 26; // a size-1 gear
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
		const tick = (t) => {
			if (!reduce.matches && visible && !hidden) {
				const s = (t - t0) / 1000;
				svg.style.setProperty("--phi", (s / DUR) % 1);
				svg.style.setProperty("--phiu", s / DUR);
				svg.style.setProperty("--phi2", (s / conv_dur) % 1);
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

	$: ring = solve_ring(apps);
	$: train = solve_train(apps, box_w, box_h, door ? "top" : "center");
	$: host_font = Math.min(3, (3.2 * ring.hole) / Math.max(host.length, 1));

	// the active layout, in the shared units both solvers speak
	$: vb = narrow ? train.vb : [ring.size, ring.size];
	$: gears = narrow ? train.gears : ring.planets;

	// The rim names ride the machine. On the ring they turn with it (on the
	// unbounded fraction — see the clock). On the train each rack carries its
	// word the way the ring carries its own: one copy, travelling the rack's
	// whole length and wrapping around the end. The spacing D is the wrap
	// period — longer than the visible rack plus the word itself, so there is
	// never more than one on screen; slid by exactly D per loop, seamlessly.
	$: conveyor = (() => {
		const D = train.h + train.rim.font * 14;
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
	$: train_host_font = narrow
		? Math.min(
				Math.min(train.w, train.h) * 0.06,
				(Math.min(train.w, train.h) * 0.55) / Math.max(host.length, 1)
			)
		: 0;
</script>

<div class="gears-box" bind:clientWidth={box_w} bind:clientHeight={box_h}>
	<svg
		class="gears"
		viewBox="0 0 {vb[0]} {vb[1]}"
		preserveAspectRatio="xMidYMid meet"
		stroke-width={vb[0] * 0.0025}
		class:glide={settled}
		bind:this={svg}
	>
		{#if narrow}
			<!-- the ring, unrolled: two racks and the serpentine between them -->
			<defs>
				{#if door}
					<!-- the fade is *painted*, not masked — a mask makes the browser
					     re-rasterise the sliding racks into an offscreen tile every
					     frame, and leaves a one-pixel seam at that tile's edge. And it
					     is painted in the *page's* background — the door's backdrop is
					     --background-body, not the machine's own --background fill —
					     and only over the rack columns, so the middle of the box is
					     left alone. -->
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
				{/if}
			</defs>
			<!-- the racks are drawn past both ends so the slide never shows a gap;
			     no explicit clip needed — the outer <svg>'s own viewBox is that
			     frame already (train.vb *is* [train.w, train.h]), and stacking a
			     second clip on the exact same edge is what left Firefox a
			     wobbling seam: two independent float roundings of one boundary. -->
			<g>
				<g class="rack" style="--slide:{train.left_slide}px">
					<path d={train.left} />
				</g>
				<g class="rack" style="--slide:{train.right_slide}px">
					<path d={train.right} />
				</g>
				{#if variant === "hero"}
					<!-- the rim's name, moving with the rim it is written on:
					     down the gutter each rack's own way, at the teeth's
					     own speed -->
					<g
						class="conveyor"
						style="--slide:{Math.sign(train.left_slide) *
							conveyor.D}px;--cdur:{conveyor.dur}s"
					>
						{#each [-1, 0, 1] as i}
							<text
								class="rim-name"
								font-size={train.rim.font}
								dominant-baseline="central"
								transform="rotate(-90 {train.rim.x[0]} {conveyor.y0 +
									i * conveyor.D})"
								x={train.rim.x[0]}
								y={conveyor.y0 + i * conveyor.D}>Talebox</text
							>
						{/each}
					</g>
					<g
						class="conveyor"
						style="--slide:{Math.sign(train.right_slide) *
							conveyor.D}px;--cdur:{conveyor.dur}s"
					>
						{#each [-1, 0, 1] as i}
							<text
								class="rim-sub"
								font-size={train.rim.font}
								dominant-baseline="central"
								transform="rotate(90 {train.rim.x[1]} {conveyor.y0 +
									i * conveyor.D})"
								x={train.rim.x[1]}
								y={conveyor.y0 + i * conveyor.D}>your story</text
							>
						{/each}
					</g>
				{/if}
				{#if door}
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
				{/if}
			</g>
		{:else}
			<!-- the planetary ring -->
			<g class="place" style="transform:translate({ring.c[0]}px,{ring.c[1]}px)">
				<g class="gear ring" style="--turn:{ring.turn}deg">
					<path d={ring.path} />
				</g>

				{#if variant === "hero"}
					<!-- the rim's name turns with the rim — one full revolution
					     per loop, the only period at which letters come back
					     around seamlessly — at the teeth's angular speed, which
					     is what the ring's own --turn already is -->
					<g class="rim-spin" style="--turn:{ring.turn}deg">
						<path id="rim-top" d={ring.top} class="pin" />
						<path id="rim-bottom" d={ring.bottom} class="pin" />
						<text font-size={ring.font} class="rim-name" dominant-baseline="central">
							<textPath href="#rim-top" startOffset="50%">Talebox</textPath>
						</text>
						<text font-size={ring.font} class="rim-sub" dominant-baseline="central">
							<textPath href="#rim-bottom" startOffset="50%">your story</textPath>
						</text>
					</g>
					{#if host}
						<text y={-host_font * 0.5} font-size={host_font * 0.85} class="label">
							Instance at
						</text>
						<text y={host_font} font-size={host_font} class="host">{host}</text>
					{/if}
				{/if}
			</g>
		{/if}

		{#if narrow && variant === "hero" && host}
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

		{#each gears as g (g.name)}
			<a
				href={variant === "hero" ? g.href : undefined}
				class="app"
				title={up[g.name] === false ? `${g.label} isn't answering` : g.label}
			>
				<g class="place" style="transform:translate({g.at[0]}px,{g.at[1]}px)">
					<g
						class="gear"
						class:down={up[g.name] === false}
						style="--h:calc(var(--hue) + {g.hue});--turn:{g.turn}deg"
					>
						<path d={g.path} />
					</g>
					{#if variant === "hero"}
						<circle r={g.r} class="hit" />
						<text font-size={g.font} dominant-baseline="central">{g.label}</text>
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
	/* the door's veil, in the page's own background — classes, not inline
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
	}
	/* Placement is a transform of an origin-centred path, so a re-solve —
	   resize, an island growing — glides instead of jumping, while the spin
	   below keeps turning. Layout *switches* also reuse these nodes (the
	   keyed each), morphing gear positions; the viewBox tween is the part
	   still to come. */
	.glide .place {
		transition: transform 0.6s ease;
	}
	/* every path is centred on its own origin, so the turn is about 0 0 —
	   which must be said, since CSS's default origin is the box's middle.
	   will-change promotes each to its own compositor layer, so the clock's
	   per-frame write only moves a layer's matrix instead of repainting the
	   gear's (often large) path on the main thread every tick. */
	.gear,
	.rim-spin {
		transform-origin: 0 0;
		transform: rotate(calc(var(--phiu) * var(--turn)));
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
	.app:hover .gear {
		fill: oklch(var(--sel-l, 0.85) calc(var(--c-acc) * var(--sel-cm, 0.5)) var(--h));
	}
	/* mirrors --selection's own dark-mode retune (water.css) */
	@media (prefers-color-scheme: dark) {
		.gears {
			--sel-l: 0.5;
			--sel-cm: 0.7;
		}
	}
	.gear.down {
		opacity: 0.4;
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
