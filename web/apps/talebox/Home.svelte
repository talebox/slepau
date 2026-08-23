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
	 * both agree on — and scrolls within what's left. Home is the one island
	 * that doesn't wear the chrome, because home *is* the machine and a chrome
	 * there would be a second slice of a thing already on screen.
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
	 * Two requests, total. That is a budget, not an accident: auth rate-limits
	 * 2/s per IP and the shell has already spent one of those on whoami, so a
	 * home screen that asked auth three questions answered the third with 429.
	 * The family line's counts ride on the doc view for exactly that reason.
	 */
	import { onMount } from "svelte";
	import { fetchE } from "@utils/network";
	import { app_href, SIZES } from "@stores/registry";
	import Gears from "@comps/Gears.svelte";
	import Identity from "@comps/Identity.svelte";
	import Safety from "./Safety.svelte";

	/** true on the guest door: the train snaps to the top and fades below */
	export let door = false;

	let safety = undefined;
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
	});

	const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;

	$: safety_down = safety === UNREACHABLE;
	$: conflicts = safety_down ? 0 : (safety?.conflicts?.copies ?? 0);
	// One sentence out of one payload. A box on its own says so — that is the
	// moment the federation question is live, and the panel is where it's asked.
	$: family = !doc
		? undefined
		: [
				plural(doc.people, "person", "people"),
				doc.nodes?.length
					? plural(doc.nodes.length, "box", "boxes")
					: "one box, on its own",
				doc.waiting ? `${doc.waiting} waiting` : undefined,
		  ]
				.filter(Boolean)
				.join(" · ");
</script>

{#if door}
	<!-- The guest door: the machine is the whole pitch, and the page around it
	     is static HTML. Nothing below belongs to a guest. -->
	<Gears variant="hero" {door} sizes={SIZES} />
{:else}
	<div class="home">
		<div class="sheet">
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
			</div>
		</div>
	</div>
{/if}

<style>
	/* The island is a positioned box (see shell.scss) and this takes what the
	   machine leaves of it, scrolling. Inset rather than a spacer at the top:
	   the machine is a fixed layer above this one, so content that scrolled
	   *under* it would be read through a set of turning gears. */
	.home {
		position: absolute;
		inset: var(--machine-h, 0) 0 0 0;
		overflow-y: auto;
		display: flex;
		flex-direction: column;
	}
	/* One sheet, so the strips are a surface the machine stands on rather than
	   cards floating in the island's ground, and so scrolling to the end doesn't
	   run out of surface halfway down. */
	.sheet {
		background: var(--background-body);
		flex: 1 0 auto;
	}
	.strips {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		width: 100%;
		max-width: 44em;
		margin-inline: auto;
		padding: 1em;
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
