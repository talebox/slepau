<script>
	/**
	 * The chrome: a serrated hairline and a gear that visits (docs/ui/chrome.md).
	 *
	 * The entire permanent furniture of every island is the serration — four to
	 * eight pixels of tooth along the top edge, in the household's hue. That is
	 * the whole rent. Everything else here is *transient*: the app's own gear
	 * lives off-screen past its corner — the top-left by default, the top-right
	 * for an island whose registry entry asks for one (`corner`) — meshed with
	 * the serration, and rolls in when there is something to say.
	 *
	 *   rest     a tooth-sliver at the corner, merging with the serration's end.
	 *            All is well. It also seeds the launcher's hitbox — the thing
	 *            that keeps appearing there is the thing you learn to tap.
	 *   visit    a save landed (yours, or another member's): it rolls in along
	 *            the serration, turns a whole number of pitches, waits a beat
	 *            and rolls back out. Presence is the signal.
	 *   jam      something broke: it rolls in, drops out of mesh, and squats on
	 *            the corner with a visible gap until it is dealt with. An alarm
	 *            is *supposed* to cost pixels.
	 *
	 * Two channels, and they are never the same element: **motion is sync**
	 * (this app's work, on the gear) and **hue is safety** (the household, on
	 * the frame). A green that means two things means nothing.
	 *
	 * Nothing here is drawn by hand and nothing is tuned by eye: `@utils/chrome`
	 * solves the shape from the gear's tooth count and the schedule from the
	 * events, and `gears.test.js` proves the teeth never touch through the whole
	 * roll. This file decides what to paint.
	 *
	 * **One clock.** A single rAF loop advances the schedule and writes four
	 * numbers as custom properties; everything that moves is a function of
	 * those. No element has a timeline of its own, because two epochs that
	 * disagree by a quarter tooth is a machine that grinds — the same rule, and
	 * the same reason, as `Gears.svelte`.
	 *
	 * **The cheat family.** Teeth are periodic and text is not, so wherever the
	 * two meet the teeth move and the text doesn't. Here that is the axle cap:
	 * the tooth ring turns around a stationary disc carrying the app's name.
	 * Otherwise 13.8° per tick leaves the word tilted essentially always.
	 *
	 * The contract for the box, as with the machine: **put it in a positioned
	 * box** and it insets itself into the top of it. It declares its own
	 * intrusion as `--serration-h` and `--gear-notch-w/h` for the island to lay
	 * out around, camera-notch style; in the shell those want lifting to the
	 * document element, since islands are their own Svelte roots.
	 */
	import { onMount, onDestroy } from "svelte";
	import { work$ } from "@stores/chrome";
	import Serration from "./Serration.svelte";
	import { TEXT_DY } from "@utils/gears";
	import {
		KNOBS,
		parts,
		px,
		mu,
		seat,
		start,
		advance,
		pose,
		tick,
		jam,
		unjam,
		x_drop,
		spin,
		travel,
	} from "@utils/chrome";

	/** the current app's gear — the same tooth count it has on the machine */
	export let teeth = 26;
	/** what the axle cap says */
	export let label = "";
	/** this app's tilt of the one hue, for the gear */
	export let hue = 0;
	/** the household, on the frame: "ok" | "warn" | "bad" */
	export let safety = "ok";
	/** where the corner goes. The launcher; null leaves it a plain button. */
	export let href = null;
	/**
	 * Which corner the gear parks in: "left" (the default, and every island's
	 * until one's registry entry asks otherwise) or "right" — tavla's, whose
	 * drawer owns the left edge and cannot share it with a crescent
	 * (docs/ui/chrome.md, "the notch discipline").
	 *
	 * The side mirrors the *pixels*, never the rotation: `now.x` is the gear's
	 * distance from its own corner, so the placement becomes `box − now.x`
	 * while `spin` keeps reading the absolute x — which is the only way a roll
	 * into the screen from the right turns the way rolling does, and the only
	 * way one tick stays one tooth of the app's own spin.
	 */
	export let corner = "left";
	/** overrides of `KNOBS` — the shell should pass none of these */
	export let knobs = {};
	/** the app gears' labels walk towards loud, and loud is reserved for state */
	export let graffiti = 0.5;
	/** null = ask the browser. The playground overrides it. */
	export let reduce = null;
	/**
	 * Publish the intrusion on the document element as well as here.
	 *
	 * The shell wants this on: islands are their own Svelte roots and can't be
	 * descendants of this one, so `--serration-h` and `--gear-notch-w/h` would
	 * never reach the elements that have to lay out around them. It is off by
	 * default because two of these fighting over `:root` is worse than neither,
	 * and there is exactly one machine.
	 */
	export let expose = false;

	$: k = { ...KNOBS, ...knobs };

	// ── the box, measured, and the same box in the units the solver speaks ──
	let box_w = 0;
	$: w_mu = mu(box_w || 800, k);
	$: p = parts(teeth, w_mu);
	// deep enough for the gear at full drop and not a pixel deeper: this box is
	// transparent and ignores the pointer, but it is still sitting over the
	// island and the island's own scroll bar would like to be reachable
	$: h_mu = p.y + p.r + x_drop(k) + p.tip;
	$: h_px = px(h_mu, k);
	// the cap is the stationary layer the name rides — big enough to carry a
	// word, small enough to leave a ring of teeth turning around it
	$: cap_r = p.r * 0.62;
	$: font = Math.min(cap_r * 0.62, (cap_r * 1.7) / Math.max(label.length, 1));

	// ── the one clock ──
	let host;
	let st = start();
	let raf;
	let sys_reduce = false;
	/** what we had already heard about, so a frame we missed coalesces */
	let heard = null;

	$: still = reduce ?? sys_reduce;

	onMount(() => {
		const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
		sys_reduce = mq.matches;
		const on_mq = (e) => (sys_reduce = e.matches);
		mq.addEventListener("change", on_mq);

		let last = performance.now();
		// **An unmounted landmine.** `Machine.svelte` replaced this drawing and
		// nothing mounts `Chrome` any more — but its loop is the old shape: re-armed
		// *after* the frame's work, so one throw would end the clock for the life of
		// the page (`Machine.svelte:433` is the bug and the fix). If this is ever
		// mounted again, its loop owes Machine's shape: the work in a `try`,
		// `raf = requestAnimationFrame(loop)` in a `finally`, and a `catch` that
		// counts `burnt`, logs the first throw with its stack and then at most one
		// line per `BURN_QUIET_MS = 5000`, reset on a good frame.
		const loop = (t) => {
			// Clamped, and that is the whole of the background-tab story: a tab
			// that slept for a minute resumes one frame later rather than
			// fast-forwarding a minute of visits nobody saw. The counters in
			// `news` coalesce what happened while it slept into one visit.
			const dt = Math.min(0.05, Math.max(0, (t - last) / 1000));
			last = t;
			// Read per frame, never latched from visibilitychange — Android's
			// WebView drops the "visible again" edge on resume (Machine.svelte).
			if (!document.hidden && host) {
				st = advance(news(st), dt, p, k, still);
				paint(pose(st, p, k));
			}
			raf = requestAnimationFrame(loop);
		};
		raf = requestAnimationFrame(loop);

		return () => mq.removeEventListener("change", on_mq);
	});
	onDestroy(() => cancelAnimationFrame(raf));

	/**
	 * What the islands said since the last frame. Differences of monotonic
	 * counters, so nothing is lost to a frame we didn't get — and a remote
	 * member's save is the same forward pitch as your own, because the gear
	 * doesn't care whose hand turned the machine.
	 */
	function news(s) {
		const w = $work$;
		if (!heard) {
			heard = { ...w };
			return s;
		}
		const n = w.ticks - heard.ticks + (k.remote ? w.remotes - heard.remotes : 0);
		heard = { ...w };
		if (n > 0) s = tick(s, k, n);
		if (w.jams > 0 && !s.stuck) return jam(s);
		if (w.jams === 0 && s.stuck) return unjam(s);
		return s;
	}

	/**
	 * The frame, as four numbers. Written straight onto the element rather than
	 * through the template: the whole tree is static once the knobs settle, so
	 * a tick moves a compositor layer's matrix instead of re-rendering an SVG.
	 */
	function paint(now) {
		const s = host.style;
		// the corner's mirror: the placement flips, the turn does not — the roll
		// is the one the gear's absolute seat demands, and one tick is one tooth
		// whichever corner it came from (see `corner`)
		const x = seat(now.x, w_mu, corner);
		s.setProperty("--slide", travel(now.turns));
		s.setProperty("--gx", x);
		s.setProperty("--gy", p.y + p.r + now.sunk * x_drop(k));
		s.setProperty("--turn", spin(p, x, now.turns));
		// what the gear is covering, for the island to lay out around — the
		// camera-notch answer to a shell that intrudes (docs/ui/chrome.md)
		notch(s, now);
		if (expose) notch(document.documentElement.style, now);
	}
	function notch(s, now) {
		s.setProperty("--serration-h", `${px(p.h, k)}px`);
		s.setProperty("--gear-notch-w", `${Math.max(0, px(now.x + p.tip, k))}px`);
		s.setProperty("--gear-notch-h", `${px(p.r + now.sunk * x_drop(k) + p.tip, k)}px`);
	}
</script>

<div
	class="chrome tone-{safety}"
	class:right={corner === "right"}
	class:still
	bind:this={host}
	bind:clientWidth={box_w}
	style="--h:calc(var(--hue) + {hue});--graffiti:{graffiti}"
>
	<svg
		class="mach"
		width={box_w}
		height={h_px}
		viewBox="0 0 {w_mu} {h_mu}"
		preserveAspectRatio="xMinYMin meet"
		stroke-width="0.25"
		aria-hidden="true"
	>
		<!-- the frame, in the household's hue. It is the one surface every screen
		     keeps, so safety is never *absent* — the day it turns amber it turns
		     amber everywhere. Its root line is on the top edge, so all you ever
		     see of it is a tooth, and the bend that says a sound is playing
		     (`@comps/Serration`), whose ink is exempt in warn/bad. -->
		<Serration span={w_mu} {safety} />
		<!-- …and the app's own gear, meshing it. Same tooth count and, in the
		     shell, the same DOM node it has on the machine — which is what makes
		     the dive phase-continuous. -->
		<g class="place">
			<g class="gear">
				<path d={p.gear} />
			</g>
			{#if label}
				<!-- the cheat: the teeth turn, the word does not -->
				<circle class="cap" r={cap_r} />
				<text class="tag" font-size={font} dy={TEXT_DY}>{label}</text>
			{/if}
		</g>
	</svg>

	<!--
		The corner is reserved, by decree, for this and nothing else — whichever
		corner the island's registry asks for (docs/ui/chrome.md, "the notch
		discipline"). A sliver is not a button, so
		the target is generous and invisible, and it teaches itself: the thing
		that keeps appearing here is the thing you learn to tap.

		Two real elements and not one dynamic one: on a standalone door the tap is
		a page load to the front door's launcher, and a link has to be a link —
		middle-click, open-in-new-tab, the status bar.
	-->
	{#if href}
		<a class="corner" {href} aria-label="Open the launcher" on:click>
			<span class="sr">Open the launcher</span>
		</a>
	{:else}
		<button class="corner" type="button" aria-label="Open the launcher" on:click
		></button>
	{/if}
</div>

<style>
	.chrome {
		position: absolute;
		inset: 0 0 auto 0;
		/* over the island, and out of its way: only the corner takes a tap */
		pointer-events: none;
		z-index: 3;
		--slide: 0;
		--gx: 0;
		--gy: 0;
		--turn: 0;
	}
	/* The size is stated *in CSS*, not left to the `width`/`height` attributes
	   this element also carries. Those are presentation attributes, and they
	   lose to any stylesheet rule at all — including `@styles/index.css`'s
	   `svg { width: 1.5em; height: 1.5em }`, an icon rule that every app door
	   loads and that silently shrank the whole machine to 24×16px. A class
	   beats a bare element selector, so this is the fix and `.gears` in
	   `Gears.svelte` is the same fix for the same reason.

	   `height: auto` rather than a number: with a viewBox the aspect ratio is
	   the box's own, so the height that comes out is exactly the `h_px` the
	   solver asked for, and it stays right when the box is re-measured. */
	.mach {
		display: block;
		width: 100%;
		height: auto;
		fill: var(--background);
		stroke: var(--text-main);
	}
	/* The serration carries safety (`@comps/Serration` owns its ink, its travel
	   and its bend). Nothing is left of it here. */
	.tone-ok {
		--tone: var(--serration);
	}
	.tone-warn {
		--tone: var(--tone-warn);
	}
	.tone-bad {
		--tone: var(--tone-bad);
	}
	.place {
		transform: translate(calc(var(--gx) * 1px), calc(var(--gy) * 1px));
	}
	/* every path is centred on its own origin, so the turn is about 0 0 — which
	   has to be said, since CSS's default origin is the box's middle */
	.gear {
		transform-origin: 0 0;
		transform: rotate(calc(var(--turn) * 1deg));
		stroke: oklch(var(--sel-l, 0.85) calc(var(--c-acc) * var(--sel-cm, 0.5)) var(--h));
		will-change: transform;
	}
	.cap {
		fill: var(--background);
		stroke: none;
	}
	/* graffiti, not etching: higher chroma, less engrained — and loud is
	   reserved for state, so how far this goes is the knob */
	.tag {
		fill: oklch(var(--sel-l, 0.85) calc(var(--c-acc) * var(--graffiti, 0.5)) var(--h));
		stroke: none;
		text-anchor: middle;
		pointer-events: none;
		font-weight: bold;
	}
	/* --sel-l/--sel-cm used to be retuned here for dark mode; they live in
	   water.css's two blocks now, with the rest of the machine's scalars, so
	   one place decides what theme it is and /web/hue can turn them. */
	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
	.corner {
		position: absolute;
		top: 0;
		left: 0;
		/* at least a thumb, and more once the gear is actually out there */
		width: max(44px, var(--gear-notch-w, 0px));
		height: max(44px, var(--gear-notch-h, 0px));
		padding: 0;
		margin: 0;
		border: 0;
		background: none;
		pointer-events: auto;
		cursor: pointer;
	}
	/* the gear's own border, whichever one the registry asked for */
	.chrome.right .corner {
		left: auto;
		right: 0;
	}
	/* Reduced motion: the schedule already cuts instead of rolling, so all that
	   is left is to stop paying for compositor layers nothing is moving on. */
	.still .gear {
		will-change: auto;
	}
</style>
