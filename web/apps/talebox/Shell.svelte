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
	import Atoms from "@comps/Atoms.svelte";
	import Search from "@comps/Search.svelte";
	import Identity from "@comps/Identity.svelte";
	import SoundPill from "@comps/SoundPill.svelte";
	import { bar$ as bar } from "@stores/bar";
	import { cast as cast_at, present_step, present_toggle } from "@stores/screens";
	import Vidni from "./Vidni.svelte";
	import Pair from "./Pair.svelte";
	import Cast from "./Cast.svelte";
	import { toggle_card } from "./cast.js";
	import { pose$ } from "@stores/pose";
	import { watch as watch_screen } from "@stores/screens";
	import { DIALECTS } from "@utils/atoms";
	import { island$, search_sources } from "@stores/islands";
	import { berth$, search$, open_search } from "@stores/chrome";
	import { sound, toggle as sound_toggle, seek as sound_seek, stop as sound_stop } from "@stores/sound";
	import { cover$, leaving$, leaving_dark$, arriving$, raised, UP, DOWN } from "@stores/cover";
	import { CALM } from "@utils/calm";
	import { HOME, SIZES } from "@stores/registry";
	import { in_app, pending$, family_info } from "@stores/bridge";
	import { socket_status$ } from "@stores/socket";
	import { signed_out$, logged_in$ } from "@stores/user";
	import { honesty_status } from "@utils/honesty";
	import { login } from "@utils/utils";
	import { unread } from "../tavla/store/views.js";
	import { unread$ as chunk_unread } from "../chunk/store.js";

	$: entry = $island$ ?? HOME;
	$: home = entry.name === HOME.name;

	/**
	 * **The pose is the shell's, not an island's** (`docs/vidni.md` §3). A screen
	 * is `body[data-vidni]` — written here the way the dive writes
	 * `data-dive` — and the whole body of this component is `Vidni.svelte`, so
	 * the machine's chrome, the launcher, the search and the drawer are not
	 * rendered at all. The pose is read before this mounts (`shell.js` waits for
	 * `@stores/pose::boot`), so a television never draws the hand's shell first.
	 */
	$: screen = $pose$ === "screen";
	$: if (typeof document !== "undefined") {
		document.body.toggleAttribute("data-vidni", screen);
		// A screen is the house's darkroom in both themes (§3): its ground is the
		// darkroom's, and no island is mounted to ask for the class itself.
		document.body.classList.toggle("darkroom", screen);
	}

	/**
	 * **The sound, once** — `@stores/sound` holds the family's one element, and
	 * this is the chrome that shows it. The pill is `@comps/SoundPill`, the same
	 * component a chat's strip is, and it lives **under the identity card** in
	 * the launcher (`docs/ui/chrome.md`, "The sound, once"): the two things the
	 * launcher's corner is for are *who you are* and *what is playing*, in that
	 * order.
	 *
	 * It appears while an item is **held — playing or paused**, because a pause
	 * is an interruption and not a dismissal: hiding it on pause would strand the
	 * position with no control able to resume it. It goes when the item is **let
	 * go** (`stop()`, above) or when it **finishes** — a finished item is nobody's
	 * six seconds later, and the machine's old corner pill was the thing that
	 * said so. **Home draws its own copy** of this pill as an island strip, under
	 * its identity strip (`Home.svelte`, and docs/ui/chrome.md "The sound,
	 * once"): the owner put it there, and what home still has none of is the
	 * *chrome* — the machine's corner, the serration, the launcher.
	 */
	$: held = !!$bar.remote || !!$bar.src;
	/** **A transport press goes where the bar's truth is** (§7.2, §7.3): the
	 *  screen's echo takes `play`/`pause` and `seek` as cues while attached, and
	 *  only a detached hand's pill moves its own element. **The top channel wins**
	 *  (the surface audit, 2026-11-27): while a **film** owns the screen its own
	 *  clock is the bar's, so the pill's play/pause and seek are the film's acts —
	 *  the bed's `play`/`pause` cannot act under a film, which was the phone and
	 *  the TV disagreeing. A still keeps the bed's transport: the music is still
	 *  playing under it. */
	const bar_toggle = () =>
		$bar.film
			? Promise.resolve(present_toggle($bar.device)).catch(() => {})
			: $bar.remote
				? cast_at($bar.device, $bar.playing ? "pause" : "play").catch(() => {})
				: sound_toggle();
	const bar_seek = (detail) =>
		$bar.film
			? Promise.resolve(present_step(Number(detail) - $bar.position, $bar.device)).catch(() => {})
			: $bar.remote
				? cast_at($bar.device, "seek", { position: detail }).catch(() => {})
				: sound_seek(detail, true);
	/** **Skip** is the session's next item (§7.3), and a session exists only while
	 *  the hand is attached to one — a detached palm has no next, and a film has
	 *  no next item at all (its own ±10 s are the card's row 1). */
	const bar_skip = () =>
		$bar.remote && !$bar.film
			? cast_at($bar.device, "skip").catch(() => {})
			: Promise.resolve();
	$: finished =
		!$bar.remote &&
		held &&
		!$bar.playing &&
		$bar.duration > 0 &&
		$bar.position >= $bar.duration - 0.25;
	let retiring;
	$: if (finished) {
		clearTimeout(retiring);
		retiring = setTimeout(() => sound_stop(), 6000);
	} else clearTimeout(retiring);

	/**
	 * **The islands with something to say** — home's news, and the whole of
	 * the bold gear (`@utils/news`, `docs/ui/chrome.md` "Home is the machine
	 * unfolded": the owner's ask, *each island with something to say, with a
	 * bolded gear*). Tavla's own view answers it — `store/views.js::unread`,
	 * read off the same `conversations` list the drawer draws — so the mark is
	 * the member's and not the device's: the box derives `unread` from their
	 * `Seen` watermark, and reading a room on the desktop clears the gear on
	 * the phone.
	 *
	 * One name so far: chunk's own mark is its box half's work, and an island
	 * that has said nothing yet is simply not in the list. Knowing costs a
	 * connection — this dials `/tavla/stream` for as long as the page lives
	 * (the shell only; the guest door never loads this file) — and there is no
	 * cheaper honest road: no door of tavla's answers the question, and a
	 * second reading of the rooms would be a second notion of unread. It is
	 * taken at the store's own `store/views.js` seam and not through the app's
	 * facade: the facade is the island's front (rooms, turns, trays), and this
	 * is one view.
	 *
	 * **Chunk joined the same way** (`apps/chunk/store.js::unread$`): its notes
	 * listing now answers for itself too — every row carries the box's own
	 * `unread`, folded by `@utils/news::any_unread` — so one function and one
	 * notion of "has news" serve both islands, and home's gear and chunk's own
	 * page cannot disagree. Reading a note anywhere clears the gear everywhere
	 * (the box's own read, never a local cache), because reading is opening a
	 * note in front (`apps/chunk/pages/Edit.svelte`), not listing it. One
	 * connection more, for the same reason tavla's costs one.
	 */
	$: says = [
		...($unread ? ["tavla"] : []),
		...($chunk_unread ? ["chunk"] : []),
	];

	/**
	 * The family this screen belongs to, by its spoken name — the record's
	 * (`FamilyInfo.name`), never a URL. One read at boot, because a switch is
	 * a full page load and the shell is mounted once: `Gears`'s frame says it
	 * on home, `Machine`'s parked gear everywhere else.
	 */
	let family = null;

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
	 * The honesty state is the machine's (docs/offline.md; docs/ui/chrome.md,
	 * "The gear is the status"): a dropped socket, offline and signed-out are
	 * standing facts, so they ride the hue channel — `safety` on the
	 * serration, the berthed pip, home's ring — never a pill painted over the
	 * island (the old corner pill sat exactly on the editor's close button),
	 * and never words that only the launcher shows (robustness 2026-09-06,
	 * WEB-1: the launcher's line was the *only* place a plain browser's dead
	 * socket appeared, so it appeared nowhere). Hue, not the jam: a lost
	 * connection is a standing state, and the jam is a write that failed —
	 * which the next landed write clears, a thing no connection does.
	 *
	 * The shell holds no socket of its own, but `socket_status$` is the
	 * page's — every island's socket lands there — so it is watching whatever
	 * the island is. `honesty_status` is pure, so asking it here costs
	 * nothing. The one state that needs a person, signed out, gets the one
	 * act (`.way-in` below); everything else is a colour.
	 */
	/**
	 * The crossing's atoms: while the slab is up, the island being *arrived at*
	 * plays its dialect (`@utils/atoms`, tuned in /play/atoms) in its own hue —
	 * the destination speaking over the departed ground. Only islands with a
	 * dialect get one; a crossing home keeps the plain slab (home's ceremony is
	 * the machine's entrance, which is already waiting under the fade).
	 *
	 * The clock is the crossing's, not the grammar's 2s: fade up plus the calm
	 * hold at 60Hz — the *opaque* window, the same knobs that time the cover.
	 * Deliberately not the fade-down too: auth banks its whole payoff on the
	 * last quarter of the cycle (the ring closes after `meet`), so a clock that
	 * runs into the fade has auth drawing its circle exactly while the stage
	 * disappears. Ending at the drop means every dialect is finished when the
	 * reveal starts, and the fade plays over a completed picture. The hold is
	 * measured rather than timed, so on a slow box the crossing runs longer
	 * than this — `loop={false}` holds the finished picture there instead of
	 * restarting the choreography.
	 */
	const CROSSING_DUR = UP / 1000 + CALM.n / 60;
	$: crossing = $arriving$ && $arriving$.name in DIALECTS ? $arriving$ : null;

	$: news = honesty_status({
		in_app,
		socket_status: $socket_status$,
		pending: $pending$,
		signed_out: $signed_out$,
	});
	// "busy" is a drain in progress, which motion already reports (every
	// save turns the gear — motion is sync, hue is safety, two channels).
	// The frame only takes a colour for the standing states.
	$: safety =
		news?.tone === "bad" ? "bad" : news?.tone === "warn" ? "warn" : "ok";

	// The notch is the parked pose's, and home has no parked pose. Without this
	// the last island's numbers would sit on :root while the machine that
	// justified them is gone, and an island returning to a cached layout would
	// pad around a serration that isn't there.
	$: if (typeof document !== "undefined" && home) {
		for (const v of ["--serration-h", "--gear-notch-w", "--gear-notch-h"])
			document.documentElement.style.setProperty(v, "0px");
	}

	/**
	 * …and the other direction: an island surface that owns the whole screen
	 * says where the machine may stand while it does (`berth$`,
	 * `@stores/chrome`). The shell only relays it — the pose, and the trip to
	 * and from it, are `Machine.svelte`'s, like every other pose here.
	 *
	 * There is nothing for the shell to trade places about, which is the point
	 * of the berth: a machine that has moved off the surface does not need to be
	 * hidden behind it, and so it can go on ticking for the surface that is
	 * usually the one saving.
	 */

	/**
	 * Which edge the overlay's rack stands on — an alternative being judged by
	 * eye, not a setting, so it is read once at boot and there is no UI for it.
	 * Left won the first round and is the default; the runner-up stays a reload
	 * away until one of the two wins outright:
	 *
	 *     localStorage.machine_side = "right"   // then reload
	 *
	 * Read once, deliberately: a live flip mid-flight would leave a gear halfway
	 * along a path solved for the other edge. When one of the two wins this
	 * collapses to a constant; until then a reload is the honest way to compare.
	 */
	const machine_side =
		(typeof localStorage !== "undefined" && localStorage.getItem("machine_side")) ===
		"right"
			? "right"
			: "left";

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
	 *  new corner. If `Machine` can't take it (not settled, already diving) the
	 *  trip still happens — as an ordinary crossing, behind the shell's cover,
	 *  because the thing that would have covered it is the gear it just
	 *  declined to fly. */
	function on_dive_from_home(e) {
		// the pose is the shell's, and only a dive that really started takes it:
		// a refusal is just the crossing (the gear it would have flown is the very
		// thing it declined), and home's paper must not blink out for it.
		if (machine?.dive_from?.(e.detail)) diving = true;
		else dispatchEvent(new CustomEvent("shell:cross", { detail: e.detail.href }));
	}

	/**
	 * **A dive is the shell's pose**, so the shell owns the state (`shell.scss`,
	 * `body[data-dive]`): home's sheet is *in front* of the machine by design
	 * there (the ground and the paper), and a dive is the one moment that is
	 * wrong — the machine is taking the screen, and the strips, the cards and
	 * the sheet's top edge would sit over the part of the growing gear that had
	 * reached them, at whatever offset the paper happened to be. So the paper
	 * is withdrawn for the length of the trip and put back the moment it ends.
	 *
	 * Three ends, and all three are here because a paper that never came back
	 * is a sheet-less home:
	 *
	 *   arrival   the island changed (`!home` below) — the swap is the end
	 *   landing   `Machine`'s `dived`, when the gear is on its seat — the road
	 *             for a dive whose island never announced (a mount that was lost
	 *             recedes anyway, and home is still home)
	 *   refusal   never set: `dive_from` answering false leaves the pose alone,
	 *             so the ordinary crossing behind the shell's cover runs over a
	 *             home that never lost its paper
	 *
	 * Not a hack inside `Home.svelte`: the sheet is home's, but the dive is not
	 * — it starts in this file, ends in `Machine.svelte`, and the one element
	 * both roots can agree on is <body> (`@stores/islands` writes `data-island`
	 * there for the same reason).
	 */
	let diving = false;
	$: if (typeof document !== "undefined") document.body.toggleAttribute("data-dive", diving);
	$: if (!home) diving = false;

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
		// **Ctrl-K / ⌘K is the search, everywhere in the shell. Ctrl-F is not
		// ours.** The browser's find asks the question a person actually has in
		// front of them — "where is the word on this screen" — and answering
		// that is not the chrome's job; the overlay answers a different one
		// ("which record was it"), and it has its own key. Nothing here
		// preventDefaults Ctrl-F, so the browser's find opens as it does on any
		// page. Chunk's old private binding came here rather than to Ctrl-F, so
		// one key means the chrome's search and the other is never taken.
		if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key?.toLowerCase() === "k") {
			e.preventDefault();
			e.stopPropagation();
			open_search();
		}
	}

	// ── the search ──
	/**
	 * The chrome's search (`@comps/Search.svelte`, docs/ui/plan.md "Search"):
	 * **Ctrl-K anywhere, or the identity card's magnifier** — and ⌘K for the
	 * same chord on a Mac, since `metaKey` is read beside `ctrlKey`. Ctrl-F is
	 * the browser's and stays the browser's (`on_key`). It takes the screen, so
	 * the launcher stands down when it opens — two takeovers over one island is
	 * one too many, and Escape has one thing to close.
	 *
	 * The flag is **not** local (`@stores/chrome::search$`): the card that opens
	 * it is worn by every island, and an island is its own root, so a local
	 * `searching` was a door only the shell's own tree could knock on. One
	 * store, bound here, and the overlay's close writes it back.
	 */
	$: if ($search$) close_overlay();

	/**
	 * While a takeover owns the screen the island behind it is out of the tree:
	 * `inert` takes it out of the tab order and off the screen reader's map in
	 * one attribute (docs/ui/plan.md §Owed, SHELL-7). The shell has two
	 * takeovers — the launcher and the search — so this rides both; an island's
	 * own modal keeps its own books.
	 */
	$: if (typeof document !== "undefined")
		document.getElementById("island")?.toggleAttribute("inert", open || $search$);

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
		family_info().then(
			(v) => (family = v?.name ?? null),
			() => {}
		);
		/**
		 * **This device's own cue row** (`docs/vidni.md` §2): the shell holds it
		 * for both poses — a screen obeys it, and a *hand* is the device that
		 * answers `refused`, because the pose replicates to nobody and the box
		 * cannot check a fact it does not hold. One subscription, mounted with
		 * the shell and released with it.
		 */
		const unwatch = watch_screen();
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
		/**
		 * …and the other way a page changes under the launcher: a door taken from
		 * inside it (`shell.js`'s `move` announces every forward move). The pose
		 * belongs to the page it was opened over, so it closes with the move —
		 * this is the half that was missing, and a Settings tap used to carry the
		 * launcher across the crossing and stand it open over the settings island.
		 * `close_overlay` and never a pop: the entry that carries the flag stays
		 * on the stack, so Back from there reopens the launcher.
		 */
		const on_moved = () => close_overlay();
		addEventListener("shell:moved", on_moved);
		return () => {
			unwatch();
			mq.removeEventListener("change", on_mq);
			removeEventListener("popstate", on_pop);
			removeEventListener("shell:moved", on_moved);
		};
	});

	$: if (open && veil) veil.focus();
</script>

<svelte:window on:keydown={on_key} />

{#if screen}
	<!-- A screen: the room's television, alone on black. **With no session it
	     draws the pairing pose** (§7.9) — six characters and a QR, and the gear
	     only once a hand has approved it. Nothing is drawn while `/auth/user`
	     is in flight: a flash of the hand's world, or of a gear nobody is
	     signed in behind, is worse than one black frame. -->
	{#if $logged_in$ === false}
		<Pair />
	{:else if $logged_in$}
		<Vidni />
	{/if}
{:else}
{#if home}
	<!-- Home is the machine: the hero fills this layer, the island's strips
	     begin underneath it (`--machine-h`, shared by both), and the page
	     scrolls them up *over* it — the island rides above this layer, so a
	     strip covers a gear the sheet has reached, and the gears the band still
	     shows keep their taps (shell.scss). `dive` turns the gears into
	     handoffs — a click flies the gear to `Machine`, which grows it to
	     cover the screen and swaps the island behind it.

	     `hold` is the other half of the slab: this hero is *built* during the
	     swap, so left to itself it would start gliding on the frame the browser
	     is busiest. It waits, and is released by the same assignment that lifts
	     the cover. -->
	<Gears
		variant="hero"
		sizes={SIZES}
		{says}
		safety={safety === "ok" ? null : safety}
		word={family ?? "Talebox"}
		entrance={arrivals}
		from={handoff}
		hold={!!$cover$}
		dive
		on:dive={on_dive_from_home}
	/>
{/if}

<!-- The machine: always mounted. On home it is dormant (no chrome, no overlay
     — just catching a dive); everywhere else it is the chrome and the launcher,
     and every pose change between them. It owns its transitions; the shell
     owns the wish.

     SHELL-7: the dialog role is the *whole* takeover. The gears are the
     launcher's content and they live in `Machine.svelte`, a sibling of the
     veil — a `role="dialog"` on the backdrop alone announced an empty dialog
     and left the gears outside it. The wrapper carries the role only while the
     launcher is up; at rest it is a box-less parent (every child inside is
     `position: fixed`, so it adds no height and no stacking context). -->
<div
	class="takeover"
	role={open ? "dialog" : undefined}
	aria-modal={open ? "true" : undefined}
	aria-label={open ? "Launcher" : undefined}
>
	{#if !home && open}
		<!-- The island, blurred and tinted, and the tap-anywhere dismiss. The
		     machine plays *above* this layer, so anything that reaches the veil
		     is a tap on nothing — the one gesture a launcher must have and the
		     one there is no element to hang it on. -->
		<!-- svelte-ignore a11y-no-static-element-interactions -->
		<div
			class="veil"
			bind:this={veil}
			tabindex="-1"
			on:click={close_overlay}
			on:keydown={on_key}
			transition:fade={{ duration: $cover$ ? 0 : bloom }}
		></div>
	{/if}

	<Machine
		{entry}
		{open}
		{home}
		{says}
		{safety}
		{family}
		berth={$berth$}
		side={machine_side}
		sizes={SIZES}
		frame_href={HOME.prefix}
		bind:this={machine}
		on:open={open_overlay}
		on:close={close_overlay}
		on:covered={() => (open = false)}
		on:depart={(e) => (handoff = e.detail)}
		on:dived={() => (diving = false)}
	/>

	<!-- **The machine's corner: who you are, what is playing, and the cast card.**
	     The stack is drawn whether the launcher is up or not, because the card has
	     two doors — the launcher's sound slot and a record's own button — and a
	     card that vanished with the launcher would be a page press that opened
	     nothing. The identity card and the pill are the launcher's, so they render
	     only while it is open; the card renders itself (`Cast.svelte`) and hangs
	     under them (§7.12, §7.13). -->
	<div class="corner-stack">
		{#if !home && open}
			<div class="identity"><Identity /></div>
			{#if held}
				<!-- **The sound slot is the card's door** (§7.13): a press anywhere but
				     the wave and the play button opens the cast card right under it —
				     no cast mark bolted onto the pill, and no second control. While
				     attached the slot also says which screen and where in it, and
				     offers the one transport a session has beyond play: skip. -->
				<div class="sound">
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
		{/if}
		<!-- the cast card — the questions a page's own press cannot answer -->
		<Cast />
	</div>

	<!-- The search, over the island and under the cover. Sources are read when
	     it opens, so it sees whichever islands this box turned out to carry;
	     `here` is the island on screen, whose hits come first and whose name
	     "Here" means. Its open flag is the chrome's store, not a local — the
	     identity card's magnifier sets it from outside this tree. -->
	<Search bind:open={$search$} sources={search_sources} here={entry.name} />
</div>

<!-- …and over all of it, the shell's cover (`@stores/cover`), which every
     crossing but the dive swaps behind. Above the machine's raised layer on
     purpose: while this is up there is nothing to see, and that is the point.
     `introend` rather than a timer — the transition's own end is the only
     honest "it is opaque now". -->
{#if $cover$}
	<!-- `.darkroom` pinned the same way as the tilt: <body> drops it at the
	     swap, and this slab must keep leaving from the ground it left. -->
	<div
		class="slab hue-scope"
		class:darkroom={$leaving_dark$}
		style="--hue-offset: {$leaving$}"
		in:fade={{ duration: UP }}
		out:fade={{ duration: DOWN }}
		on:introend={raised}
	>
		<!-- the arrival's atoms, in the arrival's hue — keyed so a second
		     crossing that inherits the cover restarts the choreography for
		     where it is actually going -->
		{#if crossing}
			{#key crossing.name}
				<div class="crossing-atoms" style="--hue-offset: {crossing.hue_offset ?? 0}">
					<Atoms
						dialect={crossing.name}
						loop={false}
						strip={false}
						knobs={{ duration: CROSSING_DUR }}
					/>
				</div>
			{/key}
		{/if}
	</div>
{/if}

{#if news?.actionable}
	<!-- The one state that needs a person. The frame has already gone warn;
	     this is the act, not a status — it exists only while there is
	     something to do, like the stranded island's Reload, and it stands
	     where the cards do, bottom-left. A sign-in is a page load, and
	     `login()` brings you back to this path. -->
	<button class="way-in" on:click={login}>{news.label}</button>
{/if}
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
		/* The launcher takes the tilt of the island you opened it from, so the
		   veil and the machine inside it inherit the app's --h rather than
		   redeclaring it. The one surface that stays talebox is the overlay's
		   right rack — see `Machine.svelte`, where --rim-h is pinned to --hue. */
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
	/* The dialog's box (SHELL-7). Every child inside is `position: fixed`, so
	   this adds no height and creates no containing block — a `transform` or a
	   `fixed` ancestor here would trap Machine's viewport coordinates, and on
	   home the layers must land in the root at the z each asked for. It exists
	   to *contain*: one element that wears the dialog role over veil + gears. */
	.takeover {
		/* a static box with only fixed children: nothing to declare */
	}
	/* The machine's corner: the identity card, the sound under it, and the cast
	   card below that (docs/ui/chrome.md, "The overlay"). Over the veil, above the
	   machine's raised layer, and after `Machine` in the DOM so it wins a tie.
	   `pointer-events: auto` is load-bearing: #chrome is transparent to the
	   pointer by decree (shell.scss) and the card is a div, so without it a tap
	   on the card's own surface would fall through to the veil and close the
	   launcher. The runner-up rack side (`localStorage.machine_side = "right"`)
	   is the one pose this corner does not clear; it is a reload away and judged
	   by eye. */
	.corner-stack {
		position: fixed;
		top: calc(env(safe-area-inset-top, 0px) + 0.75em);
		/* **the stack ends at the bottom edge** (the surface audit, 2026-11-27):
		   a fixed top with no bottom let a tall identity card push the cast
		   card's `More…` row below the fold, where a fixed box cannot be
		   scrolled to. With a real budget each card shrinks into it and its own
		   overflow (the picker's, the identity's) is what scrolls. */
		bottom: calc(env(safe-area-inset-bottom, 0px) + 0.75em);
		right: calc(env(safe-area-inset-right, 0px) + 0.75em);
		z-index: 11;
		/* the card's own width, and the pill's: one column, so the sound hangs
		   off the identity rather than floating in the corner */
		width: min(16em, 62vw);
		display: flex;
		flex-direction: column;
		gap: 0.5em;
		/* #chrome is transparent to the pointer; the card and the pill opt in */
		pointer-events: none;
	}
	.identity {
		pointer-events: auto;
		/* As tall as it has to be, and no taller than the screen it is standing
		   on. It used to cap itself at `min(60vh, 30em)` and scroll inside —
		   which made a card that is nothing but a face, a gear and the facts
		   about you something to *scroll*: the lines below the head row sat
		   behind a scrollbar on any window shorter than the card's content.
		   The corner is the card's to use; the scroll is left as the last
		   resort, for a window with less room than the card's own height. */
		max-height: calc(
			100vh - 9em - env(safe-area-inset-top, 0px) - env(safe-area-inset-bottom, 0px)
		);
		max-height: calc(
			100dvh - 9em - env(safe-area-inset-top, 0px) - env(safe-area-inset-bottom, 0px)
		);
		overflow-y: auto;
		padding: 0.6em;
		background: var(--background);
		border: 1px solid var(--border);
		border-radius: 8px;
		box-shadow: 0 8px 24px #0004;
	}
	/* the sound under the card: the card's full width, and a target */
	.sound {
		pointer-events: auto;
		min-width: 0;
	}
	/* The shell's cover. Above the machine's raised layer (11), which is the
	   only z in this root above the veil — while this is up it is the whole
	   screen, and something painting over it would defeat it.

	   It catches the pointer, which is not decoration: from the click to the
	   swap is a fifth of a second in which the page you are leaving is still on
	   screen and still live, and a second click there is a navigation into a
	   navigation. #chrome is transparent to the pointer by decree, so this opts
	   in.

	   The colour is the ground of the island being **left**, pinned — and that
	   pin is the entire crossfade.

	   Read the crossing from the eye's side. This is opaque from `introend`
	   until the calm wait ends (`@utils/calm`: 36 frames, so ≥600ms at 60Hz and
	   ≥1.2s at 30), and `#island` and <body> both paint `--background-body` with
	   no transition — so the ground *cuts*, in one frame, the moment
	   `mount_island` writes the new offset, behind a cover where nothing can be
	   seen. The only frames in which a ground change is visible at all are this
	   element's fade **out**: an opaque old ground going transparent over an
	   already-new one is a crossfade, exactly one property, on the compositor,
	   the same length every time.

	   Which is why this used to carry `transition: background-color 1s` and no
	   longer does. `.hue-scope` is on <body> and the offset is written there
	   mid-hold, so this element inherited the *arriving* ground and spent the
	   hold sliding toward it — under an opaque cover — and every bit the
	   transition finished was delta subtracted from the reveal. Since the hold is
	   measured rather than timed, how much it finished varied with the island,
	   the machine and the refresh rate: the same crossing faded on one box and
	   cut on another. There is nothing left to time now, so nothing left to
	   drift. `hue-scope` plus an inline offset is the documented way to pin a
	   palette to one element (`@stores/islands`) — the offset alone would do
	   nothing here, since every token was substituted from --h where it was
	   declared.

	   `background-color` and not `background`: a shorthand carrying a var()
	   leaves its longhands as pending-substitution values, and there is no
	   shorthand to want on a flat fill. */
	.slab {
		position: fixed;
		inset: 0;
		z-index: 12;
		pointer-events: auto;
		background-color: var(--background-body);
		display: grid;
		place-items: center;
	}
	/* The dialect's stage — the playground's 240px, capped for a phone. The
	   inline --hue-offset above is the arrival's, so the atoms take their own
	   island's tilt while the slab under them keeps the leaving ground's. */
	.crossing-atoms {
		width: min(460px, 60vw);
		pointer-events: none;
	}
	/* The way back in, and nothing else: rendered only while signed out.
	   Bottom-left, where the island's cards live (`Notifications.svelte`),
	   under the machine's raised layer, above the veil — a sign-in must be
	   reachable with the launcher open too. Warn, like the frame. */
	.way-in {
		position: fixed;
		left: calc(env(safe-area-inset-left, 0px) + 0.75em);
		bottom: calc(env(safe-area-inset-bottom, 0px) + 0.75em);
		z-index: 10;
		pointer-events: auto;
		margin: 0;
		padding: 0.4em 0.8em;
		font-size: 0.8rem;
		white-space: nowrap;
		border: none;
		border-radius: 20px;
		outline: 2px solid var(--tone-warn, #d2b42d);
		color: var(--text-main);
		background: var(--button-base);
		cursor: pointer;
	}
</style>
