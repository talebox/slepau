<script>
	/**
	 * **The stage's layers** (`docs/vidni.md` §3, §7.3, §7.5) — what the three
	 * channels draw, one layer per channel, plus what is fading out of each: the
	 * **idle** (the floor — a pin's picture, note, film or sentence, or the gear
	 * where nothing is pinned), a **bed** (the blurred cover and its scrim), and a
	 * **presentation** (a note, an image, a video, or an `unknown`).
	 *
	 * **What this file owns**: the drawing of each mode, the cover's blur and
	 * scrim, the gear's own mount (the idle channel's empty value — the room no
	 * longer mounts it as an overlay), and the **picture element's roost**
	 * (`@stores/screens::adopt_picture` / `release_picture`: the store's one
	 * `<video>` is moved into this box, never minted twice). **What it does not
	 * own**: which layers exist, their order or which one is on top — that is
	 * `vidni.js::next_layers`/`top_of` in `Vidni.svelte` — nor the transport or
	 * the room's ground. It is given the finished list and draws it; nothing here
	 * is derived from the stores.
	 */
	import { adopt_picture, release_picture } from "@stores/screens";
	import { exclusive_of } from "./stage.js";
	import Note from "./Note.svelte";
	import VidniGear from "./VidniGear.svelte";

	/** The room's layers, in paint order (`vidni.js::next_layers`). */
	export let layers = [];
	/** The key of the layer the room's centre shows (`top_of`), or `null`. */
	export let top_key = null;
	/** A note or a picture stands over the cover, so the cover is dimmed. */
	export let dim = false;
	/** `"full" | "hairline" | "video" | "none"` — which scrim tint the cover wears. */
	export let transport = "none";
	/** `prefers-reduced-motion: reduce` — the note's crawl becomes a cut. */
	export let still = false;

	/** **An empty note draws no note**: a note with no title and no body still
	 *  counts as a presentation, and drawing its frame would be the scrim, the
	 *  hairline and the corner clock around nothing. Its absence is drawn the
	 *  way `unknown` is drawn — the id and one sentence (`shown_of`'s `said`). */
	const words = (item) =>
		!!String(item?.title ?? "").trim() || !!String(item?.body ?? "").trim();

	/** A video's layer is the presentation channel's box: its own one element is
	 *  adopted into it (`@stores/screens::adopt_picture`), so a crossing never
	 *  mints a second. */
	function picture(node) {
		adopt_picture(node);
		return { destroy: () => release_picture(node) };
	}
</script>

{#if layers.length}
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
				<!-- **the floor's empty value** (§7.5): the gear is the idle channel's
				     own drawing, painted first like every other floor layer (and the very
				     reason the room no longer mounts one). `up` is whether it is *seen* —
				     `top_of` says nothing is live over it — and only its own clock obeys
				     that: a gear behind a cover is still the floor. -->
				{#if layer.mode === "gear"}
					<div class="dial">
						<VidniGear up={layer.key === top_key} {still} />
					</div>
				{:else if layer.mode === "sound"}
					<!-- the cover, blurred once, on the back — a still element — and
					     dimmed while a note or a picture stands over it -->
					<img class="cover" src={layer.item.cover} alt="" />
					<!-- **the cover's own scrim** (§7.3): 50% black while the ring is
					     the bed's face — the owner's "slight darker tint" behind the
					     player — and 58% under a note or a picture, which is the
					     note's own scrim and not this one. One element, one
					     `opacity` transition, so both levels fade on the house's 2 s
					     (a `brightness()` filter would darken the room's white ink too,
					     and re-run every frame while it faded). -->
					<div class="scrim" class:on={dim} class:tint={!dim && transport === "full"}></div>
				{:else if exclusive_of(layer.kind)}
					<!-- the presentation channel's one <video>, adopted here; its
					     own `poster` is the record's rung until frame one lands (§3).
					     **The predicate is `stage.js::exclusive_of`**, not a `mode`
					     literal: a new exclusive kind is one table's edit. -->
					<div class="picture" use:picture></div>
				{:else if layer.mode === "note" && words(layer.item)}
					<!-- **The note, rendered** (`docs/vidni.md` §7.12): the house
					     renderer's own output through `Note.svelte` — the preview's
					     policy, a room's reading size, and a crawl when the body is
					     taller than the room. Its title is pinned and the body moves. -->
					<Note title={layer.item.title} body={layer.item.body} {still} />
				{:else if layer.mode === "image"}
					<!-- full-bleed: the picture fills the room, and a *cast* stays until
					     something replaces it or a hand dismisses it (§7.3's modes; only a
					     reel advances on its own clock) -->
					<img class="image" src={layer.item.cover} alt={layer.item.title || ""} />
				{:else if layer.mode === "note"}
					<!-- **an empty note**: its absence, drawn the way `unknown` draws one —
					     the id and one sentence, never a frame around nothing (§4) -->
					<div class="unknown" data-vidni-empty-note>
						<code>{layer.item.id}</code>
						<p>{layer.item.said || "Nothing is written on this note."}</p>
					</div>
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

<style>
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

	/* **the floor's gear is centred in the room** (§7.5): the idle layer is the
	   room's whole box, so the gear sits in the same place at the same diameter
	   the ring lands in — idle → playing is a cross-fade in place (`Vidni.svelte`)
	   and not a resize */
	.dial {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
	}

	/* a note and a picture are looked at, not pressed: the room's own controls
	   stay the ones a hand sent (`@stores/screens`). The **floor** is one of
	   them, wherever its drawing sits (§7.5) */
	.layer[data-vidni-channel="present"],
	.layer[data-vidni-channel="idle"] {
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

	/* **the cover's scrim, at two levels** (§7.3): 50% over the cover while the
	   ring is the bed's face (the owner's darker tint behind the player, which is
	   what keeps white ink legible on a pale cover) and 58% under a note — the
	   note's own scrim, not this one. Black at an `opacity`, so the *compositor*
	   fades it: a `brightness()` filter would darken the room's white ink as well
	   and re-evaluate every frame of the 2 s. */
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

	.scrim.tint {
		opacity: 0.5;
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

	/* the cut: the fade is the only motion this cut removes — the layer and the
	   cover's scrim */
	@media (prefers-reduced-motion: reduce) {
		.layer,
		.scrim {
			transition: none;
		}
	}
</style>
