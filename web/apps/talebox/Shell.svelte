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
	 * What is left is one machine that never leaves the shell:
	 *
	 *   home     the machine unfolded, as the island itself (`Gears.svelte`) —
	 *            and it rolls in on every arrival, first load included: the
	 *            entrance is fast, and a machine assembling itself is the one
	 *            piece of eye candy this shell allows itself
	 *   the rest `Machine.svelte`: the parked serration, the launcher's curve,
	 *            and every pose change between them as *one gear moving* —
	 *            the corner crescent rolls along the frame to the curve's head
	 *            seat and back, and a picked gear covers the screen while the
	 *            island swaps behind it, then parks as the new corner. The old
	 *            cut-with-a-crossfade is gone; the two components are one now.
	 *
	 * What stays here is what a pose is *for*: the veil, the history contract,
	 * and which island the machine is standing in.
	 *
	 * Why this reads `island$` instead of taking a prop: the shell is mounted
	 * once, at boot, and `show()` swaps islands imperatively for the rest of
	 * the page's life. The machine has to hear about that.
	 */
	import { onMount } from "svelte";
	import { fade } from "svelte/transition";
	import Machine from "@comps/Machine.svelte";
	import Gears from "@comps/Gears.svelte";
	import SyncStatus from "@comps/SyncStatus.svelte";
	import { island$ } from "@stores/islands";
	import { HOME, SIZES } from "@stores/registry";
	import { in_app, pending$ } from "@stores/bridge";
	import { socket_status$ } from "@stores/socket";
	import { honesty_status } from "@utils/honesty";

	$: entry = $island$ ?? HOME;
	$: home = entry.name === HOME.name;

	/**
	 * Home's entrance, on **every** arrival — first page load included. A
	 * nonce, not a flag, exactly as `Gears.svelte` demands: it bumps when the
	 * shell *arrives* at home, so a resize or a re-solve while standing there
	 * can never replay it.
	 */
	let arrivals = 0;
	let was_home = false;
	$: {
		if (home && !was_home) arrivals++;
		// leaving home spends any handoff — the next arrival through an
		// ordinary door gets the ordinary entrance
		if (!home && was_home) handoff = null;
		was_home = home;
	}

	/**
	 * The launcher's parting gift: a frame tap hands home every gear's on-screen
	 * pose (client px, `Machine.svelte`'s `depart`), and the hero glides them to
	 * its own seats instead of rolling in fresh — the same machine, refolding,
	 * rather than a new one arriving. Null is the ordinary entrance.
	 */
	let handoff = null;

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
	 *
	 * The transitions themselves are `Machine.svelte`'s — this file only says
	 * *whether* the launcher is wanted, and the machine owes it a trip.
	 */
	let open = false;
	let veil;
	let machine;

	/** A gear tapped on the home hero: hand its pose to `Machine`, which grows
	 *  it to cover the screen, swaps the island behind it, and parks it in the
	 *  new corner. If `Machine` can't take it (not settled, already diving),
	 *  fall back to the same imperative navigate the overlay dive uses. */
	function on_dive_from_home(e) {
		if (!machine?.dive_from?.(e.detail))
			dispatchEvent(new CustomEvent("shell:navigate", { detail: e.detail.href }));
	}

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
	/**
	 * Close the overlay without navigating — Escape and the veil close it in
	 * place, so the island stays and the closing animation plays. The overlay
	 * flag is cleared from the current history entry (not popped) so a stale
	 * `overlay: true` from a prior dive can't trick `on_pop` into keeping the
	 * overlay open or send `history.back()` to a different island. Back still
	 * works: `popstate` sees no overlay flag and closes on its own.
	 */
	function close_overlay() {
		if (!open) return;
		open = false;
		if (history.state?.overlay) {
			const s = { ...history.state };
			delete s.overlay;
			history.replaceState(s, "", location.href);
		}
	}
	function on_key(e) {
		if (e.key === "Escape" && open) close_overlay();
	}

	// A dive, or a frame-tap home, navigates without closing by history: the
	// launcher entry stays on the stack on purpose, so Back from wherever you
	// landed brings the launcher back — that is what "back" means from inside
	// something you launched. Arriving home is the same fact by another door.
	$: if (home && open) open = false;

	/**
	 * The veil's own fade, and the reduced-motion answer to it (zero — the
	 * doc's cut). Not the machine's clock: nothing here is a tooth, and the
	 * one-clock rule is about things that have to stay meshed.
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
	     begin underneath it (`--machine-h`, shared by both). `dive` turns the
	     gears into handoffs — a click flies the gear to `Machine`, which grows
	     it to cover the screen and swaps the island behind it. -->
	<Gears
		variant="hero"
		sizes={SIZES}
		entrance={arrivals}
		from={handoff}
		dive
		on:dive={on_dive_from_home}
	/>
{:else}
	{#if open}
		<!-- The island, blurred and tinted, and the tap-anywhere dismiss. The
		     machine plays *above* this layer, so anything that reaches the veil
		     is a tap on nothing — the one gesture a launcher must have and the
		     one there is no element to hang it on. -->
		<!-- svelte-ignore a11y-no-noninteractive-element-interactions -->
		<div
			class="veil"
			bind:this={veil}
			role="dialog"
			aria-modal="true"
			aria-label="Launcher"
			tabindex="-1"
			on:click={close_overlay}
			on:keydown={on_key}
			transition:fade={{ duration: bloom }}
		></div>
	{/if}
{/if}
<!-- The machine: always mounted. On home it is dormant (no chrome, no overlay
     — just catching a dive); everywhere else it is the chrome and the launcher,
     and every pose change between them. It owns its transitions; the shell
     owns the wish. -->
<Machine
	{entry}
	{open}
	{home}
	sizes={SIZES}
	frame_href={HOME.prefix}
	bind:this={machine}
	on:open={open_overlay}
	on:close={close_overlay}
	on:covered={() => (open = false)}
	on:depart={(e) => (handoff = e.detail)}
/>

{#if shout && !open}
	<div class="honesty"><SyncStatus watching_socket={false} /></div>
{/if}

<style>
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
		   moving the offset never rejoins that calc(). */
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
	/* Below the serration and out of the reserved corner, which belongs to the
	   gear by decree (docs/ui/chrome.md, "the notch discipline"). */
	.honesty {
		position: absolute;
		top: calc(var(--serration-h, 8px) + 0.5em);
		right: 0.5em;
		pointer-events: auto;
	}
</style>
