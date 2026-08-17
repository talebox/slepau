<script>
	/**
	 * The machine (docs/ui/chrome.md, "The spine: one machine, four poses").
	 *
	 * This used to be a masthead — a ~51px bar carrying a gear mark, an identity
	 * button and an honesty slot. That bar is gone. It charged every island on
	 * every screen for facts a member already knows ("everything is saved" is
	 * the default fact of your life here, and it deserves zero pixels), and the
	 * three tenants each had a truer home:
	 *
	 *   the mark      → the corner hitbox: the gear that keeps appearing there
	 *                   is the thing you learn to tap
	 *   identity      → home's strips. You are one of the members on the family
	 *                   line, not a badge in a corner
	 *   sync / jam    → the gear itself: it visits when work lands and squats
	 *                   on the corner when it doesn't
	 *
	 * What is left is one machine that never leaves the shell, in one of three
	 * poses so far:
	 *
	 *   parked   inside any island — the serration along the top edge, and the
	 *            app's own gear meshing it from off-screen (`Chrome.svelte`)
	 *   overlay  the launcher: the island blurred behind, the machine over it,
	 *            the ring the way home (below)
	 *   home     the machine unfolded, as the island itself (`Gears.svelte`)
	 *
	 * The dive is the fourth and is not built. Until it is, every pose change
	 * here is a **cut with a crossfade** rather than one gear keeping its DOM
	 * node across the change — the serration fades as the ring blooms, which is
	 * the conserved frame in the only currency two components can pay it in.
	 * The roll-out-of-the-corner entrance replaces the crossfade; it wants the
	 * two components to be one first.
	 *
	 * Why this reads `island$` instead of taking a prop: the shell is mounted
	 * once, at boot, and `show()` swaps islands imperatively for the rest of
	 * the page's life. The machine has to hear about that.
	 */
	import { onMount } from "svelte";
	import { fade, scale } from "svelte/transition";
	import { cubicOut } from "svelte/easing";
	import Chrome from "@comps/Chrome.svelte";
	import Gears from "@comps/Gears.svelte";
	import SyncStatus from "@comps/SyncStatus.svelte";
	import { island$ } from "@stores/islands";
	import { HOME, SIZES, teeth_of } from "@stores/registry";
	import { in_app, pending$ } from "@stores/bridge";
	import { socket_status$ } from "@stores/socket";
	import { honesty_status } from "@utils/honesty";

	const cap = (s) => s[0].toUpperCase() + s.slice(1);

	$: entry = $island$ ?? HOME;
	$: home = entry.name === HOME.name;

	/**
	 * The honesty widget is a holdover, and it is here on one condition: it may
	 * only appear when it has news. The gear carries the ordinary case — a
	 * visit when work lands, a jam when it doesn't — but not the offline queue
	 * the Tauri app keeps, so "you have writes that haven't left this box"
	 * would still have nowhere to be said. `honesty_status` is pure, so asking
	 * it here costs nothing; in a plain browser it answers `undefined` anyway.
	 */
	$: news = honesty_status({
		in_app,
		socket_status: $socket_status$,
		pending: $pending$,
		watching_socket: false,
	});
	$: shout = news && news.tone !== "ok";

	// The notch is the parked pose's, and home has no parked pose. Without this
	// the last island's numbers would sit on :root while the machine that
	// justified them is gone, and an island returning to a cached layout would
	// pad around a serration that isn't there.
	$: if (typeof document !== "undefined" && home) {
		for (const v of ["--serration-h", "--gear-notch-w", "--gear-notch-h"])
			document.documentElement.style.setProperty(v, "0px");
	}

	// ── the overlay ──
	/**
	 * The launcher is a **pose, not a place**: same URL, one history entry
	 * deeper. That is the whole of the back-button contract, and it ships with
	 * the overlay rather than after it, because a modal layer retrofitted onto
	 * the back button is the one retrofit everybody regrets — on a phone the
	 * back gesture *is* dismiss, and a launcher that swallows it instead
	 * throws you out of the app you were in.
	 *
	 * Opening pushes; closing goes back. Nothing here writes the URL, so the
	 * islands' routers and `show()` see a same-path pop and no-op, which is
	 * exactly what they should do about a pose.
	 */
	let open = false;
	let veil;

	function open_overlay() {
		if (open) return;
		open = true;
		try {
			history.pushState({ ...history.state, overlay: true }, "", location.href);
		} catch {
			// iOS Safari's pushState cap. The overlay still opens; it just
			// closes by tap and Escape rather than by Back.
		}
	}
	/** the deliberate close: hand the dismissal to history, so Back agrees */
	function close_overlay() {
		if (!open) return;
		if (history.state?.overlay) history.back();
		else open = false;
	}

	function on_click(e) {
		// A gear, or the ring. The launcher's business is done — but history is
		// left alone on purpose: `show()` is about to push the app you picked,
		// so Back from there lands on this entry and brings the launcher back,
		// which is what "back" means from inside something you launched.
		if (e.target?.closest?.("a[href]")) return (open = false);
		// anywhere else on the veil is dismiss
		close_overlay();
	}
	function on_key(e) {
		if (e.key === "Escape" && open) close_overlay();
	}

	/**
	 * The crossfade's duration, and the reduced-motion answer to it (zero —
	 * the doc's cut). Not the machine's clock: nothing here is a tooth, and
	 * the one-clock rule is about things that have to stay meshed.
	 */
	let still = false;
	$: bloom = still ? 0 : 200;

	onMount(() => {
		const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
		still = mq.matches;
		const on_mq = (e) => (still = e.matches);
		mq.addEventListener("change", on_mq);
		// A reload inside the launcher comes back inside the launcher; the
		// entry is still on the stack, so anything else would leave Back
		// closing something that isn't open.
		open = !!history.state?.overlay;
		const on_pop = () => (open = !!history.state?.overlay);
		addEventListener("popstate", on_pop);
		return () => {
			mq.removeEventListener("change", on_mq);
			removeEventListener("popstate", on_pop);
		};
	});

	$: if (open && veil) veil.focus();
</script>

<svelte:window on:keydown={on_key} />

{#if home}
	<!-- Home is the machine: the hero fills this layer, and the island's strips
	     begin underneath it (`--machine-h`, shared by both). -->
	<Gears variant="hero" sizes={SIZES} />
{:else}
	<!-- …and everywhere else it is a hairline and a gear that visits. The
	     corner is the launcher, and only that: a button and not a link, since
	     what it opens is a pose of this page. (A standalone door keeps the
	     link — `Chrome` takes an `href` — because there the tap is a real
	     page load to the front door.) -->
	<div class="parked" class:gone={open}>
		<Chrome
			teeth={teeth_of(entry.name)}
			label={cap(entry.name)}
			hue={entry.hue_offset ?? 0}
			on:click={open_overlay}
			expose
		/>
	</div>
{/if}

{#if open && !home}
	<!-- The overlay. `fixed`, not `absolute`: this layer is only as tall as the
	     serration, and the launcher is the whole screen.

	     The listeners on the dialog itself are the *enhancement*, not the way
	     out: Escape is on the window and the ring is a real link, so a keyboard
	     never needs this element to be interactive. What it buys is "tap
	     anywhere that isn't a gear" — the one gesture a launcher must have and
	     the one there is no element to hang it on. -->
	<!-- svelte-ignore a11y-no-noninteractive-element-interactions -->
	<div
		class="veil"
		bind:this={veil}
		role="dialog"
		aria-modal="true"
		aria-label="Launcher"
		tabindex="-1"
		on:click={on_click}
		on:keydown={on_key}
		transition:fade={{ duration: bloom }}
	>
		<!-- No `in:` here any more: the way the machine arrives is the *entrance*
		     (docs/ui/chrome.md), which is the mesh rolling in on the one clock, not
		     a box scaling up. The way out is still a crossfade — leaving is the
		     dive's, and the dive isn't built. -->
		<div
			class="stage"
			out:scale={{ duration: bloom, start: 0.94, opacity: 0, easing: cubicOut }}
		>
			<!-- The ring is the anchor, which reverses the old rule that the ring
			     is talebox and the chrome's mark is the way to it — that rule
			     stops being true the moment the chrome's mark is what *opened*
			     this. It is already labelled and already state-truthful, so it
			     is the one element here that can carry home without inventing a
			     button for it.

			     `layout="curve"` forces the narrow pose — the machine hangs off a single
			     rack up the right edge, whatever the viewport width, and the gear seated
			     on it at the bottom-right — in the thumb's corner — is *this island's*.
			     The rest climb away from your hand towards the top-left. (Forced rather
			     than asked: the overlay is always the curve, with the train as its
			     fallback when the chain won't sit on the shape — never the ring, which
			     is home's.) -->
			<!-- `entrance`: a bare 1 is enough because this mounts fresh every time
			     the launcher opens, and a mount here *is* the intent — you tapped the
			     corner. Home passes nothing, so home never rolls in. -->
			<Gears
				variant="hero"
				sizes={SIZES}
				frame_href={HOME.prefix}
				layout="curve"
				lead={entry.name}
				entrance={1}
				clip={false}
			/>
		</div>
	</div>
{/if}

{#if shout && !open}
	<div class="honesty"><SyncStatus watching_socket={false} /></div>
{/if}

<style>
	/* The parked pose steps aside for the launcher rather than unmounting: its
	   rAF clock, and whatever visit or jam it was in the middle of, survive the
	   trip. `visibility` and not just opacity — an invisible corner hitbox over
	   the veil would eat the first tap. */
	.parked {
		transition: opacity 0.2s ease;
	}
	.gone {
		opacity: 0;
		visibility: hidden;
	}
	/* The island, blurred and tinted (docs/ui/chrome.md, "The overlay"). The
	   blur is the cheap route and the only one that keeps the island *legible
	   as itself* underneath — you can see where you were standing. */
	.veil {
		position: fixed;
		inset: 0;
		z-index: 10;
		/* the layer above is transparent to the pointer by decree; this is the
		   one thing in it that is supposed to catch everything */
		pointer-events: auto;
		background: var(--veil);
		/* The launcher is talebox's, not the island's you opened it from, so it
		   is the one place in the shell that undoes the hue tilt. Redeclaring
		   --h and not --hue-offset, for the reason `Gears.svelte` spells out:
		   --h was already substituted where it was declared, and a descendant
		   moving the offset never rejoins that calc(). This reaches the rim,
		   which is the element that reads as the frame; the near-neutral grounds
		   keep whatever tilt they had, at a chroma nobody can see. */
		--h: var(--hue);
		backdrop-filter: blur(14px) saturate(1.4);
		-webkit-backdrop-filter: blur(14px) saturate(1.4);
		outline: none;
	}
	/* Verified where it actually has to hold: a translucent veil with no blur
	   behind it is a smear of the island, not a background. Where the filter
	   isn't there, the veil is opaque instead — the tint survives, the depth
	   doesn't. (Tauri's asset protocol is the one to watch: `app stack
	   --bundled`.) */
	@supports not ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px))) {
		.veil {
			background: var(--background-body);
		}
	}
	/* The machine wants a positioned box of the size it should fill. The
	   overlay is always the curve (forced via `layout="curve"`, with the train
	   as its fallback), and its rack runs up the right edge — so the box is
	   anchored to the screen's right edge and full-height, the rack always at
	   the thumb's edge. Capped at 800px wide: a gear's pixel size grows with
	   the box width on the curve (the viewBox widens to fit the chain, so each
	   gear keeps its share of the teeth), and uncapped that means the gears
	   loom and the curve stretches all the way to the left on a wide screen.
	   The cap keeps the phone picture on a desktop too; `min(100%, 800px)` is
	   full-bleed on a phone and an 800px column on a desktop, anchored right
	   so the rack stays at the screen's right edge either way. */
	.stage {
		position: absolute;
		top: 0;
		right: 0;
		bottom: 0;
		width: min(100%, 800px);
	}
	/* Below the serration and out of the reserved corner, which belongs to the
	   gear by decree (docs/ui/chrome.md, "the notch discipline"). */
	.honesty {
		position: absolute;
		top: calc(var(--serration-h, 8px) + 0.5em);
		right: 0.5em;
		pointer-events: auto;
	}
	/* the doc's answer for every entrance: a cut. The durations above are
	   already zero here; this is the transition the class swap owns. */
	@media (prefers-reduced-motion: reduce) {
		.parked {
			transition: none;
		}
	}
</style>
