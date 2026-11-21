<script>
	/**
	 * **The screen's pose** (`docs/vidni.md` §3, §7.3) — `body[data-vidni]`'s one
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
	 * **The stage has two channels since slice C** (§7.3): a **bed** (the cover,
	 * blurred, and the music) and a **presentation** over it — a note, an image,
	 * a video. The record's own kind decides which, and what the room wears:
	 *
	 * - a **sound** — the cover behind the three controls, as built;
	 * - a **note** — its words over the *dimmed* cover, the music still playing,
	 *   and the transport faded to a **hairline** at the bottom of the room;
	 * - an **image** — full-bleed, held eight seconds by the store, then the
	 *   cover returns by itself;
	 * - a **video** — full-bleed with no cover behind it, wearing its poster
	 *   until frame one, and the bed paused until it ends;
	 * - an **`unknown`** — the record's id and one sentence, **no element at
	 *   all** (§4: an element handed bytes it cannot draw is the crash of
	 *   2026-11-16).
	 *
	 * **The fade is two layers over one stage, on each channel**
	 * (`apps/talebox/vidni.js`): the arriving layer at opacity 0, the leaving one
	 * going to 0, one `opacity 2s ease-in-out`. The cover's `filter: blur(...)`
	 * is on a still element — never on the animating layer — because a filter in
	 * an animating layer is re-evaluated every frame (`gears/Rim.svelte` paid to
	 * learn it). **The dim under a note is a scrim of its own and not a
	 * `brightness()`**, for the same reason: an `opacity` transition on a flat
	 * layer is the compositor's, a filter transition is the GPU's every frame —
	 * and it has to fade, because the cover coming back into the light is the
	 * same 2 s as everything else (§7.3).
	 */
	import { onMount } from "svelte";
	import {
		showing$,
		present$,
		adopt_picture,
		release_picture,
		present_toggle,
		present_step,
	} from "@stores/screens";
	import { sound, toggle, back, forward, adopt, release } from "@stores/sound";
	import { drawn } from "./stage.js";
	import { FADE, next_layers, top_of } from "./vidni.js";
	import { gear, turn } from "@utils/gears/core";

	/** The machine's own solver, at room size. `turn` is its speed convention —
	 *  teeth per cycle — so the idle gear turns the way every gear here does. */
	const TEETH = 17;
	const PATH = gear(TEETH, 0, [0, 0]);
	const SPIN = turn(TEETH, 1);
	/** the path's own reach, with breathing room for the viewBox */
	const REACH = TEETH / 2 + 2;

	/** one entry per drawing; at most one live per channel, plus what is fading */
	let layers = [];
	/** which transport the room wears: "full" | "hairline" | "video" | "none" */
	let transport = "none";
	/** is a note or an image over the cover? then the cover is dimmed under it */
	let dim = false;
	/** the key of the layer the room's centre shows (the presentation, else the
	 *  bed), or `null` for the gear */
	let top_key = null;
	let still = false;
	let phase = 0;
	let gearing;
	let stale;
	/** the transport's strip, bound: the one focusable thing a room has */
	let strip;

	/**
	 * **A television has no pointer, so the room must be drivable without one.**
	 * A remote's D-pad arrives in the page as arrow keys (`KEYCODE_DPAD_LEFT` →
	 * `ArrowLeft`), and Chromium does **not** move focus on an arrow by default —
	 * spatial navigation is off — so without this the three controls were
	 * reachable by nothing at all on the one device this mode exists for
	 * (`docs/vidni.md` §1). One row, both axes: up/left is the one before,
	 * right/down the one after, wrapping at the ends, and a press with nothing
	 * in the strip yet lands on the room's own play.
	 *
	 * `defaultPrevented` is respected so a sheet opened over the stage (the way
	 * out, §7.10) keeps its own keys, and a text field elsewhere would too — the
	 * screen pose has neither today, which is why this is safe here.
	 */
	function remote_key(e) {
		if (!strip || e.defaultPrevented) return;
		const one_of = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };
		const step = one_of[e.key];
		if (step === undefined) return;
		const buttons = [...strip.querySelectorAll("button")];
		if (!buttons.length) return;
		e.preventDefault();
		const at = buttons.indexOf(document.activeElement);
		// nothing in the row yet (a boot, or a hand back from a sheet): the room's
		// own play is where a remote lands
		if (at < 0) {
			(buttons.find((b) => b.classList.contains("go")) ?? buttons[0]).focus();
			return;
		}
		buttons[(at + step + buttons.length) % buttons.length].focus();
	}

	/** A video's layer is the presentation channel's box: its own one element is
	 *  adopted into it (`@stores/screens::adopt_picture`), so a crossing never
	 *  mints a second. */
	function picture(node) {
		adopt_picture(node);
		return { destroy: () => release_picture(node) };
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
		const face = drawn(state);
		transport = face.transport;
		dim = face.note;
		if (next.added.length) {
			// a transition needs the arriving layer drawn at 0 for a frame first
			requestAnimationFrame(() =>
				requestAnimationFrame(() => {
					layers = layers.map((l) =>
						next.added.includes(l.key) && !l.leaving ? { ...l, arrived: true } : l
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
		const stop = showing$.subscribe((s) => {
			sync(s);
			top_key = top_of(layers);
		});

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

<!-- a remote's arrows are the room's Tab (see `remote_key`) -->
<svelte:window on:keydown={remote_key} />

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
			{#each layers as layer (layer.channel + ":" + layer.key)}
				<div
					class="layer"
					class:arrived={layer.arrived}
					class:leaving={layer.leaving}
					data-vidni-layer={layer.leaving
						? "leaving"
						: layer.key === top_key
							? "top"
							: "under"}
					data-vidni-channel={layer.channel}
					data-vidni-mode={layer.mode}
				>
					{#if layer.mode === "sound"}
						<!-- the cover, blurred once, on the back — a still element — and
						     dimmed while a note or a picture stands over it -->
						<img class="cover" src={layer.item.cover} alt="" />
						<div class="scrim" class:on={dim}></div>
					{:else if layer.mode === "video"}
						<!-- the presentation channel's one <video>, adopted here; its
						     own `poster` is the record's rung until frame one lands (§3) -->
						<div class="picture" use:picture></div>
					{:else if layer.mode === "note"}
						<article class="note">
							<h1>{layer.item.title}</h1>
							<p>{layer.item.body}</p>
						</article>
					{:else if layer.mode === "image"}
						<!-- full-bleed: the picture fills the room, and the store takes it
						     down after eight seconds (§7.3) -->
						<img class="image" src={layer.item.cover} alt={layer.item.title || ""} />
					{:else}
						<!-- `unknown`: the id and one sentence, and no element (§4) -->
						<div class="unknown">
							<code>{layer.item.id}</code>
							<p>{layer.item.said}</p>
						</div>
					{/if}
				</div>
			{/each}
		</div>
	{/if}

	{#if transport !== "none"}
		<!-- one transport for the room: the bed's (full, or the hairline it fades
		     to under a note) or the video's own (§7.3) -->
		<div
			class="transport"
			class:hairline={transport === "hairline"}
			class:video={transport === "video"}
			data-vidni-transport={transport}
			bind:this={strip}
		>
			<button
				aria-label="Skip back 10 seconds"
				on:click={() => (transport === "video" ? present_step(-10) : back())}
			>
				<svg viewBox="0 0 24 24" aria-hidden="true">
					<path d="M11 6 5 12l6 6M19 6l-6 6 6 6" />
				</svg>
			</button>
			<button
				class="go"
				aria-label={transport === "video"
					? $present$.playing
						? "Pause"
						: "Play"
					: $sound.playing
						? "Pause"
						: "Play"}
				on:click={() => (transport === "video" ? present_toggle() : toggle())}
			>
				{#if transport === "video" ? $present$.playing : $sound.playing}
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
			<button
				aria-label="Skip forward 10 seconds"
				on:click={() => (transport === "video" ? present_step(10) : forward())}
			>
				<svg viewBox="0 0 24 24" aria-hidden="true">
					<path d="M13 6l6 6-6 6M5 6l6 6-6 6" />
				</svg>
			</button>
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

	/* one drawing on one channel, fading as one layer */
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

	/* a note and a picture are looked at, not pressed: the room's own controls
	   stay the ones a hand sent (`@stores/screens`) */
	.layer[data-vidni-channel="present"] {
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

	/* **dimmed under a note** (§7.3): the words have to be read, and the music is
	   still the thing on the screen. The scrim is `#000` at 0.58 — the same
	   darkening `brightness(0.42)` gave the cover — and it *fades*, so the cover
	   comes back into the light on the same 2 s as the layer leaving it (§5.6) */
	.scrim {
		position: absolute;
		inset: 0;
		background: #000;
		opacity: 0;
		transition: opacity var(--vidni-fade, 2000ms) ease-in-out;
	}

	.scrim.on {
		opacity: 0.58;
	}

	/* the presentation channel's one element, full-bleed in the stage's box */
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

	/* a picture cast to a screen: the whole room, cropped to nothing */
	.image {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: contain;
		background: #000;
	}

	/* a note, at reading size for a room: line 1 is the title and the body sits
	   under it — the props block is the note's tail, and it is never drawn
	   (`docs/notes.md`, `docs/vidni.md` §3). A soft scrim keeps it legible over
	   a bright cover. */
	.note {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		gap: 0.8em;
		justify-content: center;
		padding: clamp(2rem, 8vmin, 6rem);
		overflow: hidden;
		background: linear-gradient(
			100deg,
			rgba(0, 0, 0, 0.62) 0%,
			rgba(0, 0, 0, 0.34) 62%,
			rgba(0, 0, 0, 0.12) 100%
		);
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
		/* the strip is the whole room so the group can sit on its centre; only
		   the controls take a press (`@stores/screens`' hairline is under a note) */
		pointer-events: none;
	}

	.transport button {
		pointer-events: auto;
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

	/* **The focus ring, and it has to be seen from a sofa** (`docs/vidni.md` §1,
	   §7.10): a television's only input is a remote, whose D-pad arrives as the
	   arrow keys `remote_key` answers — and a ring you cannot find is the same as
	   no focus at all. Ours, not the engine's hairline: Chromium's own is a 1px
	   `auto` outline, which at three metres is invisible, so the width and the
	   style here are both deliberate. The dark halo keeps the ring legible over a
	   bright cover, where a bare white outline is not (§7.3's blur can be pale).
	   `:focus-visible` and not `:focus` so a hand on the glass never sees it. */
	.transport button:focus-visible {
		background: rgba(0, 0, 0, 0.72);
		outline: 3px solid #fff;
		outline-offset: 4px;
		box-shadow: 0 0 0 10px rgba(0, 0, 0, 0.55);
	}

	/* the hairline is a tenth of the strip's height, so its ring is drawn close */
	.transport.hairline button:focus-visible {
		outline-width: 2px;
		outline-offset: 2px;
		box-shadow: 0 0 0 6px rgba(0, 0, 0, 0.6);
	}

	.transport .go {
		width: clamp(5.5rem, 14vmin, 9rem);
		height: clamp(5.5rem, 14vmin, 9rem);
	}

	/* **The hairline** (`docs/vidni.md` §7.3, the owner's word): the bed's own
	   ten-foot controls, thinned to a quiet strip along the bottom of the room
	   while a note or a picture has the middle. Still tappable — a hand on the
	   glass can still pause what is playing under the words — so the buttons are
	   small, not absent, and a 1px rule says the strip is there. */
	.transport.hairline {
		inset: auto 0 0 0;
		height: clamp(2.6rem, 5.6vmin, 3.4rem);
		align-items: center;
		gap: clamp(1rem, 3vw, 2rem);
		background: linear-gradient(to top, rgba(0, 0, 0, 0.55), rgba(0, 0, 0, 0));
	}

	.transport.hairline::before {
		content: "";
		position: absolute;
		left: 0;
		right: 0;
		top: 0;
		height: 1px;
		background: rgba(247, 247, 247, 0.22);
	}

	.transport.hairline button,
	.transport.hairline .go {
		width: clamp(1.9rem, 3.6vmin, 2.4rem);
		height: clamp(1.9rem, 3.6vmin, 2.4rem);
		border-width: 1px;
		border-color: rgba(255, 255, 255, 0.34);
		background: rgba(0, 0, 0, 0.3);
		opacity: 0.82;
	}

	.transport.hairline .go {
		width: clamp(2.2rem, 4.2vmin, 2.8rem);
		height: clamp(2.2rem, 4.2vmin, 2.8rem);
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

	.transport.hairline svg {
		width: 54%;
		height: 54%;
		stroke-width: 2.2;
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
		.layer,
		.scrim {
			transition: none;
		}
	}
</style>
