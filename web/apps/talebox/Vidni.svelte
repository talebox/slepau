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
	 * **What a layer is comes from the cue** (`@stores/screens::showing$`, and
	 * `apps/talebox/cue.js` before it): a sound (the cover blurred on the back,
	 * the phone's own three controls in the middle), a video (the shell's one
	 * element, full-bleed, wearing the record's poster until its first frame),
	 * a note (line 1 as the title, the body under it, nothing to press), or an
	 * `unknown` — the record's id and one sentence, **no element at all**
	 * (§4: an element handed bytes it cannot draw is the crash of 2026-11-16).
	 *
	 * **The fade is two layers over one stage** (`apps/talebox/vidni.js`): the
	 * arriving layer at opacity 0, the leaving one going to 0, one `opacity 2s
	 * ease-in-out`. The cover's `filter: blur(...)` is on a still element —
	 * never on the animating layer — because a filter in an animating layer is
	 * re-evaluated every frame (`gears/Rim.svelte` paid to learn it).
	 */
	import { onMount } from "svelte";
	import { showing$ } from "@stores/screens";
	import { sound, toggle, back, forward, adopt, release } from "@stores/sound";
	import { FADE, next_layers } from "./vidni.js";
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

	/** A video's layer is the stage's box: the shell's one element is adopted
	 *  into it (`@stores/sound::adopt`), so a crossing never mints a second. */
	function picture(node) {
		adopt(node);
		return { destroy: () => release(node) };
	}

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
		const stop = showing$.subscribe((s) => sync(s));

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
					data-vidni-mode={layer.mode}
				>
					{#if layer.mode === "sound"}
						<!-- the cover, blurred once, on the back — a still element -->
						<img class="cover" src={layer.item.cover} alt="" />
					{:else if layer.mode === "video"}
						<!-- the shell's one <video>, adopted here; its own `poster` is
						     the record's rung until frame one lands (§3) -->
						<div class="picture" use:picture></div>
					{:else if layer.mode === "note"}
						<article class="note">
							<h1>{layer.item.title}</h1>
							<p>{layer.item.body}</p>
						</article>
					{:else}
						<!-- `unknown`: the id and one sentence, and no element (§4) -->
						<div class="unknown">
							<code>{layer.item.id}</code>
							<p>{layer.item.said}</p>
						</div>
					{/if}
					{#if !layer.leaving && (layer.mode === "sound" || layer.mode === "video")}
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
									<!-- Two bars, **stroked**: this path has no area, so a filled
									     one is an invisible button (seen on WebKitGTK 2026-11-21) —
									     `.bars` turns the fill off and the stroke on. -->
									<svg class="bars" viewBox="0 0 24 24" aria-hidden="true">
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

	/* one "what is playing": its drawing and its transport, fading as one layer */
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

	/* the shell's one element, full-bleed in the stage's box */
	.picture {
		position: absolute;
		inset: 0;
	}

	.picture :global(video) {
		width: 100%;
		height: 100%;
		object-fit: contain;
		background: #000;
	}

	/* a note, at reading size for a room: line 1 is the title and the body sits
	   under it — the props block is the note's tail, and it is never drawn
	   (`docs/notes.md`, `docs/vidni.md` §3) */
	.note {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		gap: 0.8em;
		justify-content: center;
		padding: clamp(2rem, 8vmin, 6rem);
		overflow: hidden;
	}

	.note h1 {
		margin: 0;
		font-size: clamp(2.4rem, 5.2vmin, 5rem);
		line-height: 1.15;
		font-weight: 600;
	}

	.note p {
		margin: 0;
		font-size: clamp(1.4rem, 2.6vmin, 2.4rem);
		line-height: 1.45;
		color: rgba(247, 247, 247, 0.86);
		white-space: pre-wrap;
		overflow: hidden;
	}

	/* what a screen says about a record it must not draw (§4) */
	.unknown {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		gap: 1em;
		align-items: center;
		justify-content: center;
		padding: clamp(2rem, 8vmin, 6rem);
		text-align: center;
	}

	.unknown code {
		font-size: clamp(1.1rem, 2vmin, 1.8rem);
		opacity: 0.6;
	}

	.unknown p {
		margin: 0;
		font-size: clamp(1.3rem, 2.4vmin, 2.2rem);
		max-width: 40ch;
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

	/* The pause mark is two strokes, not a shape: filled, it draws nothing. */
	.transport .go svg.bars {
		fill: none;
		stroke: currentColor;
		stroke-width: 3;
		stroke-linecap: round;
	}

	/* the cut: the fade is the only motion this cut removes */
	@media (prefers-reduced-motion: reduce) {
		.layer {
			transition: none;
		}
	}
</style>
