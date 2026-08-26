<script>
	/**
	 * The home island (`docs/ui/plan.md`, "The front door"): the machine, and
	 * then the things a member actually asks when they land.
	 *
	 *   the machine        — hero-sized and alive. The launcher.
	 *   you                — who you're signed in as, and the way out.
	 *   safety             — one line; for a super it's the door into vreji,
	 *                        where the verdict table lives now.
	 *   conflicts          — copies waiting for a human. Zero shows nothing.
	 *   the family         — people, nodes, and anyone waiting to join.
	 *   download my data   — the exit hatch is a right, one tap from home.
	 *
	 * **The machine is no longer here.** It is the shell's, and it never
	 * unmounts (docs/ui/chrome.md, "one machine, four poses"). This island
	 * begins *below* it — `--machine-h`, set in `shell.scss`, is the one number
	 * both agree on — and the machine is the ground it stands on: the sheet is
	 * a *sheet*, and scrolling pulls it up over the machine until it covers it.
	 * The machine itself never moves. Home is the one island that doesn't wear
	 * the chrome, because home *is* the machine and a chrome there would be a
	 * second slice of a thing already on screen.
	 *
	 * The guest door below (`door`) still mounts its own: that page is served
	 * without the shell, so there is no machine to belong to.
	 *
	 * Every strip below the machine is **capability-gated and silent when
	 * refused** (rule 2): the fetch fails, the strip isn't there, and nothing
	 * anywhere says "log in to see more". A guest never gets here — they get
	 * the guest door — but a member without `status:read` sees exactly the
	 * strips they have answers for.
	 *
	 * **Refused and unreachable are not the same thing**, and this screen must
	 * not confuse them. A 4xx is "none of your business", and the answer to
	 * that is silence. A 502 is "nobody is home" — and staying silent about
	 * *that* means an absent safety strip reads as a safe one, which is the one
	 * lie this page cannot tell. Unknown says so, in one line.
	 *
	 * The safety payload is fetched **once, here**, and shared with the
	 * conflicts strip: both are `GET /vreji/safety`, and one screen asking
	 * twice for one truth is two truths waiting to disagree.
	 *
	 * Two requests, total, in a browser. That is a budget, not an accident:
	 * auth rate-limits 2/s per IP and the shell has already spent one of those
	 * on whoami, so a home screen that asked auth three questions answered the
	 * third with 429. The family line's counts ride on the doc view for
	 * exactly that reason. In-app there is a third — `/release/latest`, the
	 * update strip — which is the node's own door, not auth's, so the budget
	 * holds.
	 */
	import { onMount, onDestroy } from "svelte";
	import { fetchE } from "@utils/network";
	import { plural } from "@utils/utils";
	import { app_href, HOME, SIZES } from "@stores/registry";
	import { in_app, app_info } from "@stores/bridge";
	import Gears from "@comps/Gears.svelte";
	import Identity from "@comps/Identity.svelte";
	import Safety from "./Safety.svelte";

	/** true on the guest door: the train snaps to the top and fades below */
	export let door = false;

	let safety = undefined;
	/** A build newer (or deliberately older) than this shell, if the node
	 * published one: `{version, running, href?, name?}`. In-app only. */
	let update = undefined;
	/**
	 * The placement doc, plus the people and waiting counts it carries.
	 * Admin-gated — and rightly: the line links to auth's panel, which is
	 * admin-only, so a link a member can't follow is a link they shouldn't see.
	 */
	let doc = undefined;

	/** The service is there, it just won't say. See the header. */
	const UNREACHABLE = Symbol("unreachable");

	/**
	 * Every strip's fetch: the answer, silence when refused, or `UNREACHABLE`
	 * when there was nobody to refuse it. `fetchE` rejects with `"<status>
	 * <body>"`, so the status is the first thing in the string; a network error
	 * or a timeout has no status at all, and is unreachable by the same token.
	 */
	const quiet = (path) =>
		fetchE(path)
			.then((r) => r.json())
			.catch((e) => (/^4\d\d/.test(String(e)) ? undefined : UNREACHABLE));

	onMount(() => {
		if (door) return;
		quiet("/vreji/safety").then((v) => (safety = v));
		quiet("/auth/fed").then((v) => (doc = v));
		// The app updating itself, half one: *knowing*. In a browser the UI is
		// whatever the node serves, so there is nothing to compare — but an
		// installed shell goes stale, and `/release/latest` is the same signed
		// document run.html and the node's own updater read. One quiet line,
		// no nagging — and it stays silent when nothing was ever published.
		if (in_app)
			Promise.all([app_info(), quiet("/release/latest")]).then(
				([me, rel]) => {
					if (!me || !rel || rel === UNREACHABLE) return;
					if (rel.version === me.version) return;
					// The artifact that is ours to take: the family's APK on a
					// phone, the bundle built for this exact triple on a desktop.
					// No match — the release doesn't carry our platform — still
					// says so, it just has nothing to hand over.
					const mine = me.target.includes("android")
						? rel.artifacts.find((a) => a.kind === "apk")
							? { href: "/release/apk", name: "talebox.apk" }
							: undefined
						: rel.artifacts
								.filter((a) => a.kind === "desktop" && a.target === me.target)
								.map((a) => ({
									href: `/release/artifact/desktop/${a.target}`,
									name: a.name,
								}))[0];
					update = { version: rel.version, running: me.version, ...mine };
				},
			);
	});

	// ── the sheet over the machine ──
	let scroller;
	let covered = false;
	/**
	 * Past zero the sheet is over the machine, and the shell flips the layers
	 * for it (`shell.scss`, `body.sheet-up`): the strips paint over the gears
	 * instead of sliding behind them. At rest the layers sit the way every
	 * pose expects — machine above — so the entrance, the handoff glide and
	 * the dive all play over the sheet exactly as they always did. The swap
	 * happens at one pixel of overlap, where there is nothing to see it by,
	 * and it toggles at the boundary so scrolling costs no style work.
	 */
	function on_scroll() {
		const c = scroller.scrollTop > 0;
		if (c === covered) return;
		covered = c;
		document.body.classList.toggle("sheet-up", c);
	}
	// the flag is home's; a crossing must not strand it on the next island
	onDestroy(() => document.body.classList.remove("sheet-up"));

	/**
	 * Scrolling anywhere on home scrolls home. The band background already
	 * reaches the scroller on its own (the machine's layer is transparent to
	 * the pointer), but the gears are real anchors in the *shell's* layer — a
	 * wheel turned over one lands there and dies. This hands it to the sheet.
	 * Ctrl+wheel is the browser's zoom, and anything that already reached the
	 * scroller natively is left alone.
	 */
	function on_wheel(e) {
		if (door || !scroller || e.ctrlKey) return;
		if (e.target instanceof Node && scroller.contains(e.target)) return;
		const k =
			e.deltaMode === 1 ? 32 : e.deltaMode === 2 ? scroller.clientHeight : 1;
		scroller.scrollTop += e.deltaY * k;
	}

	/**
	 * …and the finger's version of the same courtesy. Only a drag that *begins*
	 * on the machine's anchors is taken — anything that begins in the scroller
	 * scrolls natively, momentum and all. A tap never moves, so a gear's tap
	 * still lands; a real drag is movement enough that the browser drops the
	 * click on its own.
	 */
	let touch_y = null;
	function on_touchstart(e) {
		touch_y = null;
		if (door || !scroller || e.touches.length !== 1) return;
		if (e.target instanceof Node && scroller.contains(e.target)) return;
		touch_y = e.touches[0].clientY;
	}
	function on_touchmove(e) {
		if (touch_y == null || e.touches.length !== 1) return;
		const y = e.touches[0].clientY;
		scroller.scrollTop += touch_y - y;
		touch_y = y;
	}
	const on_touchend = () => (touch_y = null);

	/**
	 * While the sheet is up the machine is scenery — its gears don't take taps
	 * (the sheet's layer is above them), so the see-through band takes one
	 * instead: a tap brings the machine back. At rest this is a click on
	 * nothing and does nothing.
	 */
	const to_top = () =>
		scroller?.scrollTo({
			top: 0,
			behavior: matchMedia("(prefers-reduced-motion: reduce)").matches
				? "auto"
				: "smooth",
		});

	$: safety_down = safety === UNREACHABLE;
	$: conflicts = safety_down ? 0 : (safety?.conflicts?.copies ?? 0);
	// One sentence out of one payload. A box on its own says so — that is the
	// moment the federation question is live, and the panel is where it's asked.
	$: family = !doc
		? undefined
		: [
				// a doc seen from outside a session may not carry the count — an
				// unknown is left unsaid, not printed as "undefined people"
				doc.people != null ? plural(doc.people, "person", "people") : undefined,
				doc.nodes?.length
					? plural(doc.nodes.length, "box", "boxes")
					: "one box, on its own",
				doc.waiting ? `${doc.waiting} waiting` : undefined,
		  ]
				.filter(Boolean)
				.join(" · ");
</script>

<svelte:window
	on:wheel|passive={on_wheel}
	on:touchstart|passive={on_touchstart}
	on:touchmove|passive={on_touchmove}
	on:touchend|passive={on_touchend}
	on:touchcancel|passive={on_touchend}
/>

{#if door}
	<!-- The guest door: the machine is the whole pitch, and the page around it
	     is static HTML. Nothing below belongs to a guest. The outer talebox
	     frame is the one part with nowhere to go on home (you're already in
	     it) — out here it's the way into the app itself, the same `HOME.prefix`
	     the shell's machine points its frame at. -->
	<Gears variant="hero" {door} sizes={SIZES} frame_href={HOME.prefix} />
{:else}
	<div class="home" bind:this={scroller} on:scroll={on_scroll}>
		<!-- the machine, seen through: the scroller's top is a window the exact
		     height of the thing behind it. The click is a courtesy, not a
		     control — with the sheet up it brings the machine back; at rest it
		     is a click on nothing (the gears live above and take their own). -->
		<!-- svelte-ignore a11y-no-static-element-interactions a11y-click-events-have-key-events -->
		<div class="reveal" aria-hidden="true" on:click={to_top}></div>
		<div class="sheet">
			<div class="pill" aria-hidden="true"></div>
			<div class="strips">
				<!-- Who you are, where the bar used to keep it. Identity through
				     belonging: you are one of the members of this household, and
				     the line below says how many there are. Settings and Sign out
				     are inside it — the same component the standalone doors mount,
				     so there is exactly one answer to "how do I get out". -->
				<div class="strip"><Identity variant="panel" /></div>

				{#if safety_down}
					<div class="strip"><Safety down /></div>
				{:else if safety}
					<div class="strip"><Safety {safety} /></div>
				{/if}

				<!-- The app updating itself, half two: *acting*. The download
				     rides the bridge's save sheet (`a[download]` on a node path);
				     installing what lands is the one step still the member's. -->
				{#if update}
					{#if update.href}
						<a class="strip line" href={update.href} download={update.name}>
							<span>
								Talebox {update.version} is out — you have {update.running}
							</span>
							<div class="grow" />
							<span class="go">Get it →</span>
						</a>
					{:else}
						<div class="strip">
							Talebox {update.version} is out — you have {update.running},
							and this release carries no build for your machine.
						</div>
					{/if}
				{/if}

				{#if conflicts}
					<a class="strip line warn" href={app_href("chunk", "/app/conflicts")}>
						<div class="dot bad" />
						<span>{plural(conflicts, "copy", "copies")} waiting for you</span>
						<div class="grow" />
						<span class="go">Resolve →</span>
					</a>
				{/if}

				<!-- One truth, one place: this line *links to* the front desk and
				     never re-renders it. The queue lives in one room (auth's
				     landing), and the counts here ride the doc view so the whole
				     sentence still costs one request. -->
				{#if family}
					<a class="strip line" href={app_href("auth", "/app")}>
						<span>{family}</span>
						<div class="grow" />
						<span class="go">Your family →</span>
					</a>
				{/if}

				<!-- `download` is honoured in the path shape and ignored
				     cross-origin (the subdomain shape), where the browser shows the
				     JSON instead. Either way the bytes are the member's. -->
				<a
					class="strip line quiet"
					href={app_href("chunk", "/export")}
					download="talebox-export.json"
				>
					<span>Download my data</span>
					<div class="grow" />
					<span class="go">Everything you wrote, as one file</span>
				</a>

				<!-- The way back out front. A member used to be bounced off the
				     guest door unconditionally (home.js), which made the pitch
				     unreachable to the very people sharing it; the bounce now
				     yields to a deliberate visit, and this is the deliberate way.
				     Not in-app: the app's `/` is its own first-run screen. -->
				{#if !in_app}
					<a class="strip line quiet" href="/">
						<span>The front page</span>
						<div class="grow" />
						<span class="go">What a guest sees →</span>
					</a>
				{/if}
			</div>
		</div>
	</div>
{/if}

<style>
	/* The island is a positioned box (see shell.scss) and this takes all of it,
	   scrolling. The machine band is inside the scroller as a see-through
	   spacer, so a wheel or a drag *anywhere* on home moves the one thing home
	   has to move — the gears' own anchors are the sole exception, and the
	   window forwarder above covers them. */
	.home {
		position: absolute;
		inset: 0;
		overflow-y: auto;
		overscroll-behavior-y: contain;
	}
	/* what the machine is given, and nothing else */
	.reveal {
		height: var(--machine-h, 0);
	}
	:global(body.sheet-up) .reveal {
		cursor: pointer;
	}
	/* One sheet — an edge, a handle, a shadow — so what slides over the machine
	   reads as a surface being pulled up rather than strips floating in the
	   ground. `min-height: 100%` is the other half of the gesture: the sheet is
	   always at least a screen tall, so it can always be pulled all the way up
	   and cover the machine, however few strips there are to read. */
	.sheet {
		box-sizing: border-box;
		min-height: 100%;
		background: var(--background-body);
		border-top: 1px solid var(--border);
		border-radius: 16px 16px 0 0;
		box-shadow: 0 -14px 36px rgb(0 0 0 / 0.16);
	}
	/* the sheet's handle: the one hint that this surface moves */
	.pill {
		width: 2.6em;
		height: 0.28em;
		border-radius: 99px;
		background: var(--border);
		margin: 0.5em auto 0;
	}
	.strips {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		width: 100%;
		max-width: 44em;
		margin-inline: auto;
		padding: 0.6em 1em 1.25em;
		box-sizing: border-box;
	}
	.strip {
		background: var(--background);
		border: 1px solid var(--border);
		border-radius: 8px;
		padding: 0.7em 1em;
	}
	/* one row, one question, one way out of it */
	a.strip.line {
		display: flex;
		align-items: center;
		gap: 0.6em;
		text-decoration: none;
		color: var(--text-main);
	}
	a.strip.line:hover {
		background: var(--background-alt);
	}
	a.strip.warn {
		border-color: var(--tone-bad, red);
	}
	a.strip.quiet {
		background: none;
		border-style: dashed;
		opacity: 0.75;
	}
	.grow {
		flex: 1;
	}
	.go {
		font-size: 0.85em;
		opacity: 0.7;
		white-space: nowrap;
	}
	.dot {
		width: 0.7em;
		height: 0.7em;
		border-radius: 99px;
		flex-shrink: 0;
	}
	.dot.bad {
		background: var(--tone-bad, red);
	}
</style>
