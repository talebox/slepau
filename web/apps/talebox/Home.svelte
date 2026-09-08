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
	 *
	 * **Download my data left.** The exit hatch is still a right; the room it
	 * is a right *in* is your account, where the rest of what is yours lives
	 * (`Account.svelte`, docs/ui/chrome.md "Relocations"). Home is where you
	 * arrive — this is a thing you do once, deliberately, about your account.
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
	 * The conflicts strip asks **chunk** — the service that owns the inbox —
	 * for the caller's own live count (`GET /chunk/conflicts`). It used to
	 * ride the safety payload, which counts vreji's log records: all-time,
	 * node-wide, and admin-gated — three ways to disagree with the inbox the
	 * strip links to, and the member who could actually resolve theirs never
	 * saw a number at all.
	 *
	 * Auth hears exactly one question from this screen: `/auth/fed`. That is
	 * a budget, not an accident — auth rate-limits 2/s per IP and the shell
	 * has already spent one of those on whoami, so a home screen that asked
	 * auth two more questions answered the second with 429. The family line's
	 * counts ride on the doc view for exactly that reason. Safety and
	 * conflicts knock on other services' doors (vreji, chunk), and in-app
	 * there is `/release/latest`, the node's own — the budget holds.
	 */
	import { onMount, onDestroy } from "svelte";
	import { fetchE } from "@utils/network";
	import { plural } from "@utils/utils";
	import { app_href, HOME, SIZES } from "@stores/registry";
	import { user_promise } from "@stores/user";
	import { in_app } from "@stores/bridge";
	import { check_update, linux_desktop, pacman_snippet } from "@utils/updates";
	import { share_origin } from "@utils/origin";
	import Gears from "@comps/Gears.svelte";
	import Identity from "@comps/Identity.svelte";
	import UserImg from "@comps/UserImg.svelte";
	import Safety from "./Safety.svelte";

	/** true on the guest door: the train snaps to the top and fades below */
	export let door = false;

	let safety = undefined;
	/** Chunk's `{copies, last_at}` — the caller's own live conflict count. */
	let inbox = undefined;
	/** lanli's open proposal groups — the librarian's side of the inbox.
	 * Same silence rules as conflicts: no librarian (or none routed yet),
	 * no strip. */
	let filing = undefined;
	/** A build newer (or deliberately older) than this shell, if the node
	 * published one: `{version, running, href?, name?}`. In-app only. */
	let update = undefined;
	/**
	 * The placement doc, plus the people and waiting counts it carries.
	 * Member-tier: the doc itself is public at `/fed/doc`, and belonging to
	 * the family means getting to know its shape. What stays the admin's is
	 * per-caller inside the payload — `waiting` answers 0 for a member — and
	 * the link into auth's panel, which only an admin's strip wears.
	 */
	let doc = undefined;

	// The panel is the admins' desk, so only an admin's family strip is a
	// door. Same promise-shape as Safety.svelte's super check: `user_claims`
	// is a plain object with no moment to subscribe at.
	let is_admin = false;
	/** Your own name, so the family row can leave you out of it. */
	let me = "";
	user_promise
		.then((u) => {
			is_admin = !!u.claims.admin;
			me = u.claims.user ?? "";
		})
		.catch(() => {});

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
		quiet("/chunk/conflicts").then((v) => (inbox = v));
		quiet("/lanli/proposals").then((v) => (filing = v));
		quiet("/auth/fed").then((v) => (doc = v));
		// The app updating itself, half one: *knowing*. In a browser the UI is
		// whatever the node serves, so there is nothing to compare — but an
		// installed shell goes stale. `check_update` (@utils/updates) is the
		// same comparison the account page's button runs; here it's passive —
		// one quiet line, no nagging, silent when nothing was ever published.
		if (in_app) check_update().then((u) => (update = u && !u.current ? u : undefined));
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
	// Unreachable stays silent here (unlike safety): a chunk that isn't
	// answering has already broken every screen that matters more than a
	// badge, and "can't count your conflicts" is not a line anybody needs.
	$: conflicts = inbox === UNREACHABLE ? 0 : (inbox?.copies ?? 0);
	// Open rows across groups: the sure counts plus the unsure tails, split
	// by what the librarian wants — to file them, or (`kind: "question"`,
	// a batch with no date) to ask about them. The wording is the same as
	// media's `strip_line` (`web/apps/media/filing.js`), which is the one
	// that is tested. Like conflicts, unreachable stays silent — a
	// suggestion is never urgent.
	$: filing_split = !Array.isArray(filing)
		? { files: 0, asks: 0, filed: 0 }
		: filing.reduce(
				(s, g) => {
					const n = (g.count ?? g.rows?.length ?? 0) + (g.unsure?.length ?? 0);
					// A receipt is what it did alone (undo waits there), not a want
					if (g.kind === "receipt") s.filed += n;
					else if (g.kind === "question") s.asks += n;
					else s.files += n;
					return s;
				},
				{ files: 0, asks: 0, filed: 0 },
			);
	$: filing_count = filing_split.files + filing_split.asks + filing_split.filed;
	// The family, out of one payload — **shown, not spelled**. "2 people · one
	// box" is a sentence about people you could just look at, so the strip is
	// their faces and their names, and the boxes are the marks the federation
	// map already draws. The sentence survives as the row's label: it is what
	// a screen reader hears and what a hover says, because a picture that
	// can't be read aloud has told half the family nothing.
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

	/** How many faces fit before the row is a crowd rather than a family. */
	const FACES = 6;
	// `members` is auth's list (name + photo, one request); an older box that
	// only knows the count still has a strip — the faces are simply absent,
	// and the marks and the label carry it. Never a placeholder person.
	//
	// **Everyone but you.** The identity strip directly above *is* your face
	// and your name; a family row that repeats them is the same person twice
	// on one sheet, and the question this row answers is "who else lives
	// here". The filter is the client's, not the door's: `members` is the
	// household, and a payload that quietly omitted the caller would be
	// lying to every other reader of it. Same move chunk's sharing row makes
	// (`UserPhotos.svelte`, "Remove ourselves"). The label keeps counting
	// you, because "3 people" is a fact about the house, not about the row.
	$: people = (doc?.members ?? []).filter((m) => m.user !== me);
	$: faces = people.slice(0, FACES);
	$: faces_over = Math.max(0, people.length - faces.length);
	/**
	 * The boxes, in the map's language (`FedMap`, docs/ui/federation.md): a
	 * box is a circle with a window — lit when it can read what it keeps,
	 * dark when it can't — and this box wears a ring. Miniature, so no
	 * labels, no households, no pen: at strip height the window is the only
	 * distinction that survives, and the map itself is one tap away.
	 *
	 * A box on its own isn't in any doc, so there is nothing to iterate —
	 * and "on its own" is exactly the thing worth drawing. One mark, alone.
	 */
	$: boxes = doc?.nodes?.length
		? doc.nodes
		: [{ name: doc?.me || "here", serves: true, is_me: true }];
	// Waiting is the admin's queue (a member is answered 0): boxes knocking,
	// drawn as marks that aren't solid yet.
	$: waiting = Array(Math.min(doc?.waiting ?? 0, 3)).fill(0);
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
					<!-- The box serves an Arch repo at /release/arch — on a Linux
					     desktop, pacman is the nicer half of "Get it". The origin is
					     the node's, never the webview's. -->
					{#if linux_desktop(update.target)}
						<div class="strip repo">
							<span>Or let pacman keep you current — your box is an Arch repo:</span>
							<pre><code>{pacman_snippet(share_origin())}</code></pre>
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

				<!-- The librarian's suggestions (M5). Not a warning — nothing is
				     wrong, somebody just tidied — so no dot, quieter voice. The
				     room is media's filing page; nothing moves until it's
				     answered there. -->
				{#if filing_count}
					<a class="strip line" href={app_href("media", "/app/filing")}>
						<span>
							{#if !filing_split.files && !filing_split.asks}
								The librarian filed {filing_split.filed.toLocaleString()}
								{filing_split.filed === 1 ? "file" : "files"} by the day they were taken
							{:else if !filing_split.files}
								The librarian has a question about {filing_split.asks.toLocaleString()}
								{filing_split.asks === 1 ? "file" : "files"}
							{:else}
								The librarian wants to file {filing_split.files.toLocaleString()}
								{filing_split.files === 1 ? "file" : "files"}{filing_split.asks
									? " and has a question"
									: ""}
							{/if}
						</span>
						<div class="grow" />
						<span class="go">Look →</span>
					</a>
				{/if}

				<!-- One truth, one place: this strip *links to* the front desk and
				     never re-renders it. The queue lives in one room (auth's
				     landing), and the people and the counts here ride the doc
				     view so the whole row still costs one request. The desk is
				     the admins', so only an admin's strip is a door — a member's
				     shows the family and stops.

				     Faces on the left, boxes on the right: who is in this house,
				     and what it runs on. The sentence it used to print is the
				     row's label, so nothing is lost to anyone reading by ear. -->
				{#if family}
					<svelte:element
						this={is_admin ? "a" : "div"}
						class="strip line family"
						href={is_admin ? app_href("auth", "/app") : undefined}
						title={family}
						aria-label={family}
					>
						<span class="faces">
							{#each faces as m (m.user)}
								<span class="face">
									<UserImg user={m.user} photo={m.photo} size={28} />
									<span class="who">{m.user}</span>
								</span>
							{/each}
							{#if faces_over}
								<span class="face over">+{faces_over}</span>
							{/if}
							{#if !people.length}
								<!-- A house of one is the common *first* state, not an edge
								     case — the tale's first boot ends exactly here — and with
								     nobody to show, this is the one moment the row has to use
								     words. So they're an invitation rather than a count. -->
								<span class="alone">Just you, so far</span>
							{/if}
						</span>
						<!-- The marks say it; the label above says it in words. -->
						<span class="boxes" aria-hidden="true">
							{#each boxes as b (b.name)}
								<svg
									class="box"
									class:blind={b.serves === false}
									class:me={b.is_me}
									viewBox="0 0 24 24"
									width="24"
									height="24"
								>
									<circle class="mark" cx="12" cy="12" r="10.2" />
									<rect
										class="window"
										x="8.9"
										y="5.4"
										width="6.2"
										height="5.7"
										rx="1.2"
									/>
								</svg>
							{/each}
							{#each waiting as _, i (i)}
								<svg
									class="box knocking"
									viewBox="0 0 24 24"
									width="24"
									height="24"
								>
									<circle class="mark" cx="12" cy="12" r="10.2" />
								</svg>
							{/each}
						</span>
						{#if is_admin}
							<span class="go">
								{people.length ? "→" : "Invite someone →"}
							</span>
						{/if}
					</svelte:element>
				{/if}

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
	/* one row, one question, one way out of it — `.line` not `a.line`,
	   because a member's family strip is the same row with no door on it */
	.strip.line {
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
	/* The family row: the faces wrap among themselves and the marks hold the
	   right edge, so a phone gets two lines and not three. */
	.faces {
		display: flex;
		flex: 1 1 auto;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.35em 0.7em;
		min-width: 0;
	}
	.face {
		display: flex;
		align-items: center;
		gap: 0.4em;
		min-width: 0;
	}
	/* A name is a label on a face, not a headline — the face is the thing. */
	.who {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		max-width: 9em;
	}
	/* Nobody else yet — said quietly, in the `.go` voice, so an empty family
	   row reads as a house with room in it and not as a strip that failed. */
	.alone {
		opacity: 0.7;
	}
	/* Past a crowd: the rest as a number, on a disc the size of a face. */
	.face.over {
		justify-content: center;
		width: 28px;
		height: 28px;
		border-radius: 999px;
		border: 1px dashed var(--border);
		font-size: 0.8em;
		opacity: 0.75;
	}

	/* The boxes, in the federation map's language (`FedMap`): a circle with a
	   window, lit when the box can read what it keeps. Set just apart — at
	   this size an overlap eats the very window that is doing the talking. */
	.boxes {
		display: flex;
		align-items: center;
		flex: 0 0 auto;
		gap: 0.2em;
	}
	.box .mark {
		fill: color-mix(in oklch, var(--text-main) 14%, var(--background-body));
		stroke: var(--text-main);
		stroke-width: 0.9;
	}
	.box .window {
		fill: oklch(0.85 0.13 90);
		stroke: color-mix(in oklch, var(--text-main) 55%, transparent);
		stroke-width: 0.45;
	}
	.box.blind .window {
		/* Keeps everything, opens none of it: the light is off. */
		fill: color-mix(in oklch, var(--text-main) 25%, var(--background-body));
	}
	/* You are here — a ring outside the mark, never a change to the window. */
	.box.me .mark {
		paint-order: stroke;
		stroke: var(--links);
		stroke-width: 2.2;
	}
	/* A box knocking: in the queue, not in the doc, so not yet solid. */
	.box.knocking .mark {
		fill: none;
		stroke-dasharray: 2.4 2;
		opacity: 0.7;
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
	/* the pacman snippet: one line in, one block to copy */
	.strip.repo {
		display: flex;
		flex-direction: column;
		gap: 0.4em;
		font-size: 0.9em;
	}
	.strip.repo pre {
		margin: 0;
		padding: 0.5em 0.8em;
		overflow-x: auto;
	}
</style>
