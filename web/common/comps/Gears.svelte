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
	 * The machine measures its box to choose a fold, so it needs a real one.
	 * The contract is one line: **put it in a positioned box of the size you
	 * want** — it insets itself into that and takes all of it. `#app` on the
	 * guest door and `#island` in the shell are both exactly that.
	 *
	 * `variant`:
	 *   - "hero" — labelled, tappable. The launcher (home, guest door, the
	 *              switcher overlay).
	 *   - "mark" — unlabelled, non-navigating.
	 *
	 * Liveness (turning = up, stopped = unreachable) needs a same-origin
	 * health signal; a cross-origin fetch to an app's door is CORS-blocked.
	 * The probe lands with a real endpoint; until then every gear turns.
	 */
	import { onMount, onDestroy } from "svelte";
	import { solve_ring, solve_train, STEP, P } from "@utils/gears";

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
	const host = globalThis.location?.host ?? "";

	// ── which islands this box carries ──
	const carry = (() => {
		const hosts = globalThis.HOSTS ?? {};
		return ["auth", "chunk", "media", "vreji"]
			.filter((n) => hosts[n] || n === "vreji")
			.map((n) => ({
				name: n,
				label: cap(n),
				href: hosts[n]?.href ?? `/${n}/app`,
				hue: HUE[n] ?? 0,
			}));
	})();
	let up = {};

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
	onMount(() => {
		mq = window.matchMedia(`(max-width: ${narrow_at}px)`);
		narrow = mq.matches;
		on_mq = (e) => (narrow = e.matches);
		mq.addEventListener("change", on_mq);
	});
	onDestroy(() => mq?.removeEventListener?.("change", on_mq));

	$: ring = solve_ring(apps);
	$: train = solve_train(apps, box_w, box_h, door ? "top" : "center");
	$: host_font = Math.min(3, (3.2 * ring.hole) / Math.max(host.length, 1));

	// the active layout, in the shared units both solvers speak
	$: vb = narrow ? train.vb : [ring.size, ring.size];
	$: gears = narrow ? train.gears : ring.planets;

	// The rim names ride the machine. On the ring they turn with it — over a
	// *full* revolution, since letters (unlike teeth) aren't periodic every
	// tooth, so that is the loop that is seamless. On the train they ride the
	// racks: copies at a fixed spacing D, slid by exactly D per loop.
	$: conveyor = (() => {
		const D = train.rim.font * 9;
		return {
			D,
			n: Math.ceil(train.h / D) + 2,
			dur: (DUR * D) / (P * STEP), // same speed as the teeth
		};
	})();
</script>

<div class="gears-box" bind:clientWidth={box_w} bind:clientHeight={box_h}>
	<svg
		class="gears"
		viewBox="0 0 {vb[0]} {vb[1]}"
		preserveAspectRatio="xMidYMid meet"
		stroke-width={vb[0] * 0.0025}
		style="--dur:{DUR}s"
	>
		{#if narrow}
			<!-- the ring, unrolled: two racks and the serpentine between them -->
			{#if door}
				<defs>
					<linearGradient id="rack-fade" x1="0" y1="0" x2="0" y2="1">
						<stop offset="0.55" stop-color="#fff" />
						<stop offset="0.98" stop-color="#fff" stop-opacity="0" />
					</linearGradient>
					<mask id="rack-fade-mask" maskUnits="userSpaceOnUse">
						<rect width={train.w} height={train.h} fill="url(#rack-fade)" />
					</mask>
				</defs>
			{/if}
			<!-- the mask sits on a still wrapper, not the sliding parts —
			     a mask on an animated group would ride along with it -->
			<g mask={door ? "url(#rack-fade-mask)" : undefined}>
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
						{#each Array(conveyor.n) as _, i}
							<text
								class="rim-name"
								font-size={train.rim.font}
								dominant-baseline="central"
								transform="rotate(-90 {train.rim.x[0]} {(i - 1) * conveyor.D})"
								x={train.rim.x[0]}
								y={(i - 1) * conveyor.D}>Talebox</text
							>
						{/each}
					</g>
					<g
						class="conveyor"
						style="--slide:{Math.sign(train.right_slide) *
							conveyor.D}px;--cdur:{conveyor.dur}s"
					>
						{#each Array(conveyor.n) as _, i}
							<text
								class="rim-sub"
								font-size={train.rim.font}
								dominant-baseline="central"
								transform="rotate(90 {train.rim.x[1]} {(i - 1) * conveyor.D})"
								x={train.rim.x[1]}
								y={(i - 1) * conveyor.D}>your story</text
							>
						{/each}
					</g>
				{/if}
			</g>
		{:else}
			<!-- the planetary ring -->
			<g class="place" style="transform:translate({ring.c[0]}px,{ring.c[1]}px)">
				<g class="gear ring" style="--hue-offset:{HUE.talebox};--turn:{ring.turn}deg">
					<path d={ring.path} />
				</g>

				{#if variant === "hero"}
					<!-- the rim's name turns with the rim — one full revolution
					     per loop, the only period at which letters come back
					     around seamlessly — at the teeth's angular speed -->
					<g class="rim-spin" style="--turn:-360deg;--rev:{ring.teeth / STEP}">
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

		{#each gears as g (g.name)}
			<a href={variant === "hero" ? g.href : undefined} class="app">
				<g class="place" style="transform:translate({g.at[0]}px,{g.at[1]}px)">
					<g
						class="gear"
						class:down={up[g.name] === false}
						style="--hue-offset:{g.hue};--turn:{g.turn}deg"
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
	/* drawn for its geometry only — a text guide */
	.pin {
		fill: none;
		stroke: none;
	}
	.hit {
		fill: transparent;
		stroke: none;
	}

	@keyframes gear-spin {
		to {
			transform: rotate(var(--turn));
		}
	}
	@keyframes rack-slide {
		to {
			transform: translateY(var(--slide));
		}
	}
	/* Placement is a transform of an origin-centred path, so a re-solve —
	   resize, an island growing — glides instead of jumping, while the spin
	   below keeps turning. Layout *switches* also reuse these nodes (the
	   keyed each), morphing gear positions; the viewBox tween is the part
	   still to come. */
	.place {
		transition: transform 0.6s ease;
	}
	/* every path is centred on its own origin, so the turn is about 0 0 —
	   which must be said, since CSS's default origin is the box's middle */
	.gear,
	.rim-spin {
		transform-origin: 0 0;
		animation: gear-spin var(--dur) infinite linear;
	}
	.gear {
		stroke: var(--text-main);
	}
	.rim-spin {
		animation-duration: calc(var(--dur) * var(--rev));
	}
	.rack {
		animation: rack-slide var(--dur) infinite linear;
		stroke: var(--text-main);
	}
	.conveyor {
		animation: rack-slide var(--cdur) infinite linear;
	}
	.app .gear {
		stroke: var(--selection);
	}
	.app:hover .gear {
		fill: var(--selection);
	}
	.gear.down {
		opacity: 0.4;
		animation: none;
	}
	/* motion is the liveness signal, not decoration — so it goes quietly */
	@media (prefers-reduced-motion: reduce) {
		.gear,
		.rack,
		.rim-spin,
		.conveyor {
			animation: none;
		}
		.place {
			transition: none;
		}
	}
</style>
