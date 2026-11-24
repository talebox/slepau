<script>
	/**
	 * The home island (`docs/ui/plan.md`, "The front door"): the machine, and
	 * then the things a member actually asks when they land.
	 *
	 *   the machine        — hero-sized and alive. The launcher.
	 *   you                — who you're signed in as, with Settings and the
	 *                        search on the card. Sign out lives on the account
	 *                        page now, with the rest of what is yours
	 *                        (`Account.svelte`).
	 *   the sound          — the family's one pill, under *you*, while an item is
	 *                        held — playing or paused, the shell's rule. It is a
	 *                        *strip* here, not chrome: the machine, the corner
	 *                        and the serration still have no business on home.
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
	 * **The reach line left too.** Which road reaches this box is a fact about
	 * the box, not about arriving: it says itself on your account page now
	 * (`Account.svelte`), and the families this install holds moved with it.
	 *
	 * **The machine is no longer here.** It is the shell's, and it never
	 * unmounts (docs/ui/chrome.md, "one machine, four poses"). This island
	 * begins *below* it — `--machine-h`, set in `shell.scss`, is the one number
	 * both agree on — and the machine is the ground it stands on: the sheet is
	 * a *sheet*, and scrolling pulls it up over the machine until it covers it.
	 * The machine itself never moves — the page does, and only home's
	 * (`shell.scss`). Home is the one island that doesn't wear the chrome,
	 * because home *is* the machine and a chrome there would be a second slice
	 * of a thing already on screen — that still holds. The sound's pill is the
	 * one card that sounds like chrome and isn't: it is an island strip, in the
	 * same column as Safety's and the family's, because a screen a sound is
	 * still on has to draw its own transport (`SoundPill.svelte`).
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
	 * **Refused, unreachable and offline are three different things**, and this
	 * screen must not confuse them. A 4xx is "none of your business", and the
	 * answer to that is silence. A 502 is "nobody is home" — and staying silent
	 * about *that* means an absent safety strip reads as a safe one, which is
	 * the one lie this page cannot tell. Unknown says so, in one line.
	 * **Offline** is not unknown: the core answered the core's own 503
	 * (`@utils/network`'s `is_offline`), the machine's hue already wears it
	 * (docs/offline.md), and no strip is owed a word — the capability-gating
	 * rule above applies to an absent box exactly as it does to an absent
	 * grant.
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
	import { onMount } from "svelte";
	import { fetchE, is_offline } from "@utils/network";
	import { plural } from "@utils/utils";
	import { app_href, HOME, SIZES } from "@stores/registry";
	import { user_promise } from "@stores/user";
	import { is_admin as admin_of } from "@utils/standing";
	import { in_app } from "@stores/bridge";
	import { check_update, linux_desktop, pacman_snippet } from "@utils/updates";
	import { share_origin } from "@utils/origin";
	import Gears from "@comps/Gears.svelte";
	import Identity from "@comps/Identity.svelte";
	import SoundPill from "@comps/SoundPill.svelte";
	import { bar$ as bar } from "@stores/bar";
	import { bar_skip, bar_seek, bar_toggle, cast, screens$ } from "@stores/screens";
	import { screen_door } from "@stores/screen_door";
	import { attach_row } from "./cue.js";
	import { toggle_card } from "./cast.js";
	import UserImg from "@comps/UserImg.svelte";
	import Safety from "./Safety.svelte";
	import { sound, retire as sound_retire } from "@stores/sound";
	import { attached$, finished as played_out } from "@stores/queue";

	/** true on the guest door: the train snaps to the top and fades below */
	export let door = false;

	let safety = undefined;
	/** Chunk's `{copies, last_at}` — the caller's own live conflict count. */
	let inbox = undefined;
	/** A build newer (or deliberately older) than this shell, if the node
	 * published one: `{version, running, href?, name?, how?, label?}`. In-app
	 * only. */
	let update = undefined;
	/**
	 * The record, plus the people and waiting counts it carries.
	 * Member-tier: the doc itself is public at `/auth/fed/doc`, and belonging to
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
			is_admin = admin_of(u.claims);
			me = u.claims.user ?? "";
		})
		.catch(() => {});

	/** The service is there, it just won't say. See the header. */
	const UNREACHABLE = Symbol("unreachable");
	/**
	 * The core's own "there is no box" (`is_offline`) — not the service's
	 * refusal and not a state of our knowledge about the family's data. It is
	 * the machine's standing state (docs/offline.md, "The honesty state is the
	 * machine's"), so a strip answers silence and nothing is *fabricated* from
	 * it: no record means no family line, no safety line, no household.
	 */
	const OFFLINE = Symbol("offline");

	/**
	 * Every strip's fetch: the answer, silence when refused, or `UNREACHABLE`
	 * when there was nobody to refuse it — and `OFFLINE` when the core said so
	 * (there is no box at all). `fetchE` rejects with `"<status> <body>"`, so
	 * the status is the first thing in the string; a network error or a
	 * timeout has no status at all, and is unreachable by the same token.
	 */
	const quiet = (path) =>
		fetchE(path)
			.then((r) => r.json())
			.catch((e) =>
				is_offline(e) ? OFFLINE : /^4\d\d/.test(String(e)) ? undefined : UNREACHABLE,
			);

	onMount(() => {
		if (door) return;
		quiet("/vreji/safety").then((v) => (safety = v));
		quiet("/chunk/conflicts").then((v) => (inbox = v));
		quiet("/auth/fed").then((v) => (doc = v));
		// The app updating itself, half one: *knowing*. In a browser the UI is
		// whatever the node serves, so there is nothing to compare — but an
		// installed shell goes stale. `check_update` (@utils/updates) is the
		// same comparison the account page's button runs; here it's passive —
		// one quiet line, no nagging, silent when nothing was ever published.
		if (in_app) check_update().then((u) => (update = u && !u.current ? u : undefined));
	});

	/**
	 * **The sound, once** — the store is the shell's (`@stores/sound`, one
	 * detached element for the whole session), and home is where a crossing
	 * lands with it still playing, so home draws the pill too. The owner
	 * overruled the old "never on home" clause: it stands **under the identity
	 * strip**, the launcher's order (who you are, then what is playing), and
	 * only while an item is **held — playing or paused**: a pause is an
	 * interruption, not a dismissal, and hiding it would strand the position.
	 *
	 * **The pill is the cast card's door** (`docs/vidni.md` §7.13): a press
	 * anywhere but the wave and the play button opens the card in the machine's
	 * corner (`Shell.svelte`'s `.corner-stack`), under the identity card the
	 * launcher mounts. Home's strip and the launcher's slot are the same door
	 * because they are the same component with the same props (`sound_pill.test.js`).
	 */
	$: held = !!$bar.remote || !!$bar.src;
	/**
	 * **The attach row, under *you*** (the owner, on this page: *"when there's a
	 * screen available shouldn't the player in rilti have a button to attach to
	 * it, or … a row under the identity here that allows me to attach?"* — and
	 * then *"only IF there's something actually playing on any of those
	 * devices"*). A screen that is playing is a thing this page can put the sound
	 * on, and until this row nothing here said so: the pill's slot is the cast
	 * card's door, and an invisible door is not an affordance (§7.13).
	 *
	 * **Active, not merely up** (`cue.js::active_of`): a screen making a sound gets
	 * the row; a passive one — paused, or showing a still — keeps the quieter door
	 * every screen already has (the pill, then the card), so the row is worth
	 * reading when it is there. The words are `cue.js::attach_row`'s, and the list
	 * is the picker's own (`@stores/screens::screens$` — already the screens whose
	 * row is inside `STAGE_FRESH_MS`, `cue.js::fresh_rows`, so nothing here
	 * re-spells a window). One active screen is one press; two or more open the
	 * card, because *which* screen is a question a one-line row may not answer and
	 * the card is the one picker this house has.
	 *
	 * **Where it sits, and why.** A strip like its neighbours, directly under the
	 * identity card and above the sound's — it is a fact about the player below it,
	 * and the row it must not disturb is that player's: one line, never wrapped,
	 * `min-height: 44px` (`kurji/Player`, `kurji/Scrub`), so it appears and
	 * disappears as a screen starts and stops playing and the strips under it move
	 * by one row and a gap — the same order of move the pill's own strip makes.
	 *
	 * **Subscribed in `onMount`, and never on the guest door.** `door` is a page
	 * served without the shell (`home.js`): no card to open, and `@utils/base`'s
	 * rule that a guest door drags no socket along with it.
	 */
	let screens_up = [];
	/** the device this hand is attached to, `""` while it is not */
	let on_screen = "";
	/** **The one hold on a screen** (`@stores/screen_door`): the claim and the
	 *  attach are one press's two halves, and the module owns them for this page,
	 *  rilti's bar and the card alike — it asks the box for its list again first.
	 */
	const hold = screen_door();

	/**
	 * **One press** — the row's own. `attach` alone is only half of §7.2 on a page
	 * that draws a bar: the bar becomes the screen's through `@stores/screens::
	 * claim`, which is what writes `remote$` off the screen's row (the card's pick
	 * claims too, that is why its press is whole). Attached without a claim, this
	 * page's pill would keep drawing the hand's own paused song and its play
	 * button would play *here*, while the row said *On …* — two surfaces in one
	 * page disagreeing about where the sound is.
	 *
	 * So: claim, then attach. **Nothing is cast** — the screen keeps whatever it was
	 * playing, this page's element goes quiet (that is `attach`'s own act), and a
	 * press of the pill's play is a `play` written at the screen (`bar_toggle` reads
	 * the bar, which is now the screen's).
	 */
	function attach_here() {
		if (!attach_door) return;
		// **the row's one press undoes itself** (`cue.js::attach_row`): attached, the
		// same row is the detach — §7.2's let-go, in the place the holding happened
		if (attach_door.act !== "attach" && attach_door.act !== "detach") return toggle_card();
		hold.press(attach_door.act, attach_door.device);
	}

	/**
	 * **The row's other press: pause what that screen is playing, without
	 * attaching** (the owner: *"there should be some form of control over the
	 * screens outside of actively attaching, say I want to pause music playing
	 * upstairs without attaching"*). The act is `cue.js::control_of`'s — a film's
	 * own toggle, else the bed's pause — and it goes to that device with the row it
	 * was read off (`{ row }`, `@stores/screens::press`), so a pause lands at the
	 * second the screen was at and not at zero. Nothing is claimed, nothing is
	 * attached: this hand's bar stays its own.
	 */
	function attach_control() {
		const ctl = attach_door?.control;
		if (!ctl) return;
		const row = screens_up.find((one) => String(one?.device) === String(attach_door.device));
		const press =
			ctl.act === "film"
				? cast(attach_door.device, "present_toggle", { row })
				: cast(attach_door.device, "pause", { row });
		// a refused transport press is not news the house says (`@stores/screens::
		// bar_toggle` swallows the same write): the screen's own row is where the
		// truth of it is read
		return press.catch(() => {});
	}

	onMount(() => {
		if (door) return;
		const stop_screens = screens$.subscribe((rows) => (screens_up = rows));
		const stop_attached = attached$.subscribe((device) => (on_screen = device || ""));
		return () => {
			stop_screens();
			stop_attached();
			hold.let_go();
		};
	});

	$: attach_door = attach_row(screens_up, on_screen);
	/**
	 * **The pill's three presses are the store's** (§7.2, §7.3): which truth a
	 * press goes to — a film's own clock, the screen's echo, or this page's own
	 * element — is a rule about the bar, and it lives where a press is translated
	 * (`@stores/screens::bar_toggle`/`bar_seek`/`bar_skip`, the same three the
	 * launcher's corner reads).
	 *
	 * **…and so is its end**: `@stores/queue::finished` is the one answer to
	 * "played out" (the element's own `ended`, never a clock that cannot tell a
	 * seek from an ending), and `@stores/sound`'s `retire` is the one timer — a
	 * page cannot own it, because home is an island and a crossing destroys it
	 * while a `setTimeout` it armed outlived it (`home.test.js`'s cell says the
	 * story).
	 */
	$: finished = !$bar.remote && played_out($sound);
	$: if (finished) sound_retire();
	else sound_retire(0);
	$: safety_down = safety === UNREACHABLE;
	// Offline is not a verdict on the data: the strip is silent for it, the
	// same as a refusal, because the machine's hue is already saying it.
	$: safety_answer =
		safety && safety !== UNREACHABLE && safety !== OFFLINE ? safety : undefined;
	// Unreachable stays silent here (unlike safety): a chunk that isn't
	// answering has already broken every screen that matters more than a
	// badge, and "can't count your conflicts" is not a line anybody needs.
	$: conflicts =
		inbox === UNREACHABLE || inbox === OFFLINE ? 0 : (inbox?.copies ?? 0);
	// The family, out of one payload — **shown, not spelled**. "2 people · one
	// box" is a sentence about people you could just look at, so the strip is
	// their faces and their names, and the boxes are the marks the federation
	// map already draws. The sentence survives as the row's label: it is what
	// a screen reader hears and what a hover says, because a picture that
	// can't be read aloud has told half the family nothing.
	// A stripped answer is only spoken for when it is a real payload. Offline
	// (`OFFLINE`) and unreachable (`UNREACHABLE`) are symbols, not docs — and a
	// symbol read as a doc fabricated a household ("one box, on its own",
	// "Just you, so far") out of a box that never answered.
	$: family =
		!doc || typeof doc !== "object"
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
	// `members` is auth's list (name + photo, one request); a screen whose
	// `/auth/fed` hasn't answered still has a strip — the faces are simply
	// absent, and the marks and the label carry it. Never a placeholder person.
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
	 * The boxes, in the map's language (`FedMap`, docs/ui/plan.md): a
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

{#if door}
	<!-- The guest door: the machine is the whole pitch, and the page around it
	     is static HTML. Nothing below belongs to a guest. The outer talebox
	     frame is the one part with nowhere to go on home (you're already in
	     it) — out here it's the way into the app itself, the same `HOME.prefix`
	     the shell's machine points its frame at. -->
	<Gears variant="hero" {door} sizes={SIZES} frame_href={HOME.prefix} />
{:else}
	<!-- The sheet, and the whole of the island's content. The band above it —
	     one `--machine-h` of margin — belongs to the machine: it is #chrome's
	     fixed layer, the document scrolls under it, and the island is
	     transparent to the pointer there (shell.scss), so a tap or a wheel up
	     there is a gear's and nothing else. -->
	<div class="sheet">
		<div class="pill" aria-hidden="true"></div>
		<div class="strips">
			<!-- Who you are, where the bar used to keep it. Identity through
			     belonging: you are one of the members of this household, and
			     the line below says how many there are. Settings and Sign out
			     are inside it — the same card the launcher mounts beside its
			     search field and the standalone doors mount in a drawer, so
			     there is exactly one answer to "how do I get out". -->
			<div class="strip"><Identity /></div>

			<!-- **A screen that is playing, and the two presses it earns**
			     (`cue.js::attach_row`,`cue.js::active_of`): under *you*, above the
			     pill, because it is a fact about the player below it. The row's own
			     press attaches; the transport beside it pauses what that screen is
			     already playing *without* attaching (the owner: *"say I want to pause
			     music playing upstairs without attaching"*). Several screens playing
			     are one row and the card's list — home does not grow into a list.
			     Nothing at all for no active screen: a passive one keeps the pill's
			     quieter door. -->
			{#if attach_door}
				<div
					class="strip line attach"
					data-home-attach={attach_door.act}
					data-home-attach-device={attach_door.device}
				>
					<button class="attach-say" on:click={attach_here} title={attach_door.say}>
						<span class="say">{attach_door.say}</span>
					</button>
					{#if attach_door.control}
						<button
							class="attach-control"
							data-home-control={attach_door.control.act}
							title={`${attach_door.control.say} it without attaching`}
							on:click={attach_control}>{attach_door.control.say}</button
						>
					{:else}
						<span class="go" aria-hidden="true">→</span>
					{/if}
				</div>
			{/if}

			<!-- The sound, directly under *you* — the same order and the same
			     component as the launcher's corner, mounted here as an island
			     strip because home is a screen the sound is still on while you
			     stand here. The slot is the cast card's door: `open` is the one
			     press anywhere but the wave and the play button (§7.13). -->
			{#if held}
				<div class="strip sound">
					<SoundPill
						src={$bar.src}
						id={$bar.id}
						under={$bar.under}
						playing={$bar.playing}
						position={$bar.position}
						length={$bar.duration}
						refused={$bar.refused}
						screen={$bar.remote ? $bar.name || $bar.device : ""}
						place={$bar.remote ? $bar.place : ""}
						skip={$bar.remote && !$bar.film && !!$bar.place}
						open="Cast on a screen"
						on:toggle={bar_toggle}
						on:seek={(e) => bar_seek(e.detail)}
						on:skip={bar_skip}
						on:open={toggle_card}
					/>
				</div>
			{/if}

			{#if safety_down}
				<div class="strip"><Safety down /></div>
			{:else if safety_answer}
				<div class="strip"><Safety safety={safety_answer} /></div>
			{/if}

			<!-- The app updating itself, half two: *acting*. A desktop's bundle
			     rides the bridge's save sheet (`a[download]` on a node path); a
			     phone's is the APK off `/release/apk`, absolute at the node's
			     origin and with no `download`, so the system browser takes the
			     file and names it (`update_offer`). Installing what lands is the
			     one step still the member's. -->
			{#if update}
				{#if update.href}
					<a class="strip line" href={update.href} download={update.name}>
						<span>
							Talebox {update.version} is out — you have {update.running}
						</span>
						<div class="grow" />
						<span class="go">{update.label}</span>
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

			<!-- The librarian's strip used to live here (M5's want-counts,
			     retired at lanli seam 4 — docs/lanli.md). Left empty on
			     purpose: seam 7 gives this spot one quiet settle line off
			     `GET /arrivals`, and that door doesn't exist yet — a
			     placeholder here would be a promise this screen can't keep. -->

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
{/if}

<style>
	/* The sheet — an edge, a handle, a shadow — so what slides over the machine
	   reads as a surface being pulled up rather than strips floating in the
	   ground. The margin above it is the band the machine stands in
	   (`--machine-h`, the one number the shell and this island share), and the
	   screen of min-height is the gesture's other half: the sheet is what the
	   *document* scrolls, so it must be at least a viewport tall or there is no
	   range long enough to pull it all the way up and cover the machine,
	   however few strips there are to read. */
	.sheet {
		box-sizing: border-box;
		margin-top: var(--machine-h, 0);
		min-height: 100dvh;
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
	/* The sound is a capsule *in* a strip card, so the card gives back most of
	   the padding the text strips want: the capsule is already its own shape,
	   and the row's width is the column's — 44em on a desk, `100%` of the
	   strips on a 390px phone — so the wave and the clock get the room that is
	   left rather than a guessed one.

	   **…and the card is the only surface here** (owner, 2026-11-02): the
	   capsule's own fill would be a box inside this box, so home is the caller
	   that gives it up (`--pill-fill`, `SoundPill`'s own "the fill is the
	   caller's" rule). The pill stays one shape everywhere; only what it is
	   painted with is this screen's. */
	.strip.sound {
		padding: 0.45em;
		--pill-fill: none;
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
	/* **The attach row** — a door and a transport in one strip card, wearing the
	   strip's own clothes rather than a second vocabulary. One line, always: the
	   name takes an ellipsis, so no screen's name can wrap the row into two and
	   move the sound's strip below it further than one row and a gap. `44px` is
	   the tap target the house's own transports use (`kurji/Player`,
	   `kurji/Scrub`), and it is the row's whole height at 390 — for the row and for
	   each of its two presses. No fill of its own: the card is the surface (the
	   same rule the sound strip's capsule follows). */
	.strip.attach {
		padding: 0;
		gap: 0;
		min-height: 44px;
	}
	.strip.attach button {
		display: flex;
		align-items: center;
		gap: 0.4em;
		min-height: 44px;
		padding: 0.7em 1em;
		border: none;
		background: none;
		font: inherit;
		color: var(--text-main);
		text-align: left;
		cursor: pointer;
	}
	.strip.attach .attach-say {
		flex: 1 1 auto;
		min-width: 0;
	}
	.strip.attach .say {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.strip.attach .attach-control {
		flex: 0 0 auto;
		font-size: 0.9em;
		opacity: 0.8;
	}
	.strip.attach button:hover {
		background: var(--background-alt);
	}
	.strip.attach .go {
		padding-right: 1em;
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
