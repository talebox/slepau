<script>
	/**
	 * **The screen's pose** (`docs/vidni.md` §3) — `body[data-vidni]`'s one
	 * drawing. `Shell.svelte` mounts it and nothing else when the pose is a
	 * screen: no machine, no launcher, no serration, no drawer. The page is a
	 * room's television, and everything here is either watchable from a sofa or
	 * one of the three controls a hand sends.
	 *
	 * **Nothing playing** is the machine's own gear (`@utils/gears/core::gear`)
	 * — the solver's path, not a logo file — white on black, turning on the
	 * machine's clock (`--phi`, transform only; `Gears.svelte` and
	 * `gears/Rack.svelte` say why nothing in `gears/` owns a timeline). A still
	 * white shape left on a television for hours is a burn-in, so it turns;
	 * `prefers-reduced-motion` stands it still, which is the lane's second shot.
	 *
	 * **A sound** is the shell's one sound (`@stores/sound`), never a second
	 * element: the cover blurred on the back, and the phone's own three
	 * controls in the middle — `toggle()` and the ±10 s steps the phone's card
	 * and `session_wire()` press (`@stores/sound::back`/`forward`).
	 *
	 * **The fade is two layers over one stage** (`vidni.js`): the arriving layer
	 * at opacity 0, the leaving one going to 0, one `opacity 2s ease-in-out`.
	 * The cover's `filter: blur(...)` is on a still element — never on the
	 * animating layer — because a filter in an animating layer is re-evaluated
	 * every frame (`gears/Rim.svelte` paid to learn it).
	 */
	import { onMount } from "svelte";
	import { sound, toggle, back, forward } from "@stores/sound";
	import { FADE, next_layers, state_of } from "./vidni.js";
	import { gear, turn } from "@utils/gears/core";

	/** The machine's own solver, at room size. `turn` is its speed convention —
	 *  teeth per cycle — so the idle gear turns the way every gear here does. */
	const TEETH = 17;
	const PATH = gear(TEETH, 0, [0, 0]);
	const SPIN = turn(TEETH, 1);
	/** the path's own reach, with breathing room for the viewBox */
	const REACH = TEETH / 2 + 2;

	/** one entry per "what is playing"; at most two, the leaving one fading */
	let layers = [];
	let still = false;
	let phase = 0;
	let gearing;
	let stale;

	/** Drop a landed leaving layer. Under reduced motion the cut is one frame. */
	function prune() {
		// read the live answer: the media query's change event can land a frame
		// after the record, and a cut must not leave a fading layer behind
		const instant =
			still || globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
		clearTimeout(stale);
		stale = setTimeout(
			() => (layers = layers.filter((l) => !l.leaving)),
			instant ? 0 : FADE + 80
		);
	}

	function sync(state) {
		const next = next_layers(layers, state);
		layers = next.layers;
		if (next.added) {
			// a transition needs the arriving layer drawn at 0 for a frame first
			requestAnimationFrame(() =>
				requestAnimationFrame(() => {
					layers = layers.map((l) =>
						l.key === next.added && !l.leaving ? { ...l, arrived: true } : l
					);
				})
			);
		}
		prune();
	}

	onMount(() => {
		const mq = matchMedia("(prefers-reduced-motion: reduce)");
		still = mq.matches;
		const on_mq = () => (still = mq.matches);
		mq.addEventListener("change", on_mq);
		const stop = sound.subscribe((s) => sync(state_of(s)));

		let last = performance.now();
		let raf = requestAnimationFrame(function tick(now) {
			const dt = now - last;
			last = now;
			if (!still) {
				phase = (phase + dt / 9000) % 1;
				// the machine's own idiom: one property, written on the node
				gearing?.style.setProperty("--phi", String(phase));
			}
			raf = requestAnimationFrame(tick);
		});

		return () => {
			stop();
			cancelAnimationFrame(raf);
			clearTimeout(stale);
			mq.removeEventListener("change", on_mq);
		};
	});
</script>

<section class="vidni">
	{#if !layers.length}
		<!-- the machine's own gear: white, centred, on black -->
		<svg
			class="gear"
			bind:this={gearing}
			viewBox={`${-REACH} ${-REACH} ${REACH * 2} ${REACH * 2}`}
			style={`--turn:${SPIN}deg`}
			aria-hidden="true"
		>
			<path d={PATH} />
		</svg>
	{:else}
		<div class="stage">
			{#each layers as layer (layer.key)}
				<div
					class="layer"
					class:arrived={layer.arrived}
					class:leaving={layer.leaving}
					data-vidni-layer={layer.leaving ? "leaving" : "top"}
				>
					{#if layer.item.cover}
						<!-- the cover, blurred once, on the back — a still element -->
						<img class="cover" src={layer.item.cover} alt="" />
					{/if}
					{#if !layer.leaving}
						<div class="transport">
							<button aria-label="Skip back 10 seconds" on:click={() => back()}>
								<svg viewBox="0 0 24 24" aria-hidden="true">
									<path d="M11 6 5 12l6 6M19 6l-6 6 6 6" />
								</svg>
							</button>
							<button
								class="go"
								aria-label={$sound.playing ? "Pause" : "Play"}
								on:click={() => toggle()}
							>
								{#if $sound.playing}
									<svg viewBox="0 0 24 24" aria-hidden="true">
										<path d="M8 5v14M16 5v14" />
									</svg>
								{:else}
									<svg viewBox="0 0 24 24" aria-hidden="true">
										<path d="M7 4l13 8-13 8z" />
									</svg>
								{/if}
							</button>
							<button aria-label="Skip forward 10 seconds" on:click={() => forward()}>
								<svg viewBox="0 0 24 24" aria-hidden="true">
									<path d="M13 6l6 6-6 6M5 6l6 6-6 6" />
								</svg>
							</button>
						</div>
					{/if}
				</div>
			{/each}
		</div>
	{/if}
</section>

<style>
	/* The house's darkroom, pinned: a room that keeps its lights down in both
	   themes (`common/optics/styles/water.css`'s `.darkroom`). **Pinned to black
	   and not to the theme's own ground** — a screen stands in a room, not in a
	   member's chosen colours, and the transport below is white on purpose: read
	   off `--background-body` it went near-white on a light theme and the
	   controls disappeared into it (the pixel lane's first `fade` shot, 2026-11-16). */
	.vidni {
		position: fixed;
		inset: 0;
		display: grid;
		place-items: center;
		background: #000;
		color: #f7f7f7;
		overflow: hidden;
		/* the cover's scale(1.12) is deliberate (no blur edge); paint containment
		   keeps that overflow out of the page's own scrollable width */
		contain: paint;
	}

	.gear {
		width: min(56vmin, 42rem);
		height: min(56vmin, 42rem);
		fill: currentColor;
		transform: rotate(calc(var(--phi) * var(--turn)));
	}

	.stage {
		position: absolute;
		inset: 0;
	}

	/* one "what is playing": its cover and its transport, fading as one layer */
	.layer {
		position: absolute;
		inset: 0;
		opacity: 0;
		transition: opacity var(--vidni-fade, 2000ms) ease-in-out;
	}

	.layer.arrived {
		opacity: 1;
	}

	.layer.leaving {
		opacity: 0;
		pointer-events: none;
	}

	/* the cover's blur lives on a still element — the fade is the layer's */
	.cover {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		filter: blur(48px);
		transform: scale(1.12);
	}

	.transport {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: clamp(1.5rem, 5vw, 3.5rem);
	}

	.transport button {
		display: grid;
		place-items: center;
		width: clamp(4rem, 10vmin, 7rem);
		height: clamp(4rem, 10vmin, 7rem);
		padding: 0;
		border-radius: 999px;
		border: 2px solid rgba(255, 255, 255, 0.65);
		background: rgba(0, 0, 0, 0.38);
		color: #fff;
		cursor: pointer;
	}

	.transport button:hover,
	.transport button:focus-visible {
		background: rgba(0, 0, 0, 0.6);
	}

	.transport .go {
		width: clamp(5.5rem, 14vmin, 9rem);
		height: clamp(5.5rem, 14vmin, 9rem);
	}

	.transport svg {
		width: 46%;
		height: 46%;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.transport .go svg {
		fill: currentColor;
		stroke: none;
	}

	/* the cut: the fade is the only motion this cut removes */
	@media (prefers-reduced-motion: reduce) {
		.layer {
			transition: none;
		}
	}
</style>
