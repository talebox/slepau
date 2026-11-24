<script>
	/**
	 * **The screen's pose** (`docs/vidni.md` §3, §7.3) — `body[data-vidni]`'s one
	 * drawing. `Shell.svelte` mounts it and nothing else when the pose is a
	 * screen: no machine, no launcher, no serration, no drawer. The page is a
	 * room's television, and everything here is either watchable from a sofa or
	 * one of the three controls a hand sends.
	 *
	 * **The room's job is the parts that change the room**: the two channels'
	 * layer arithmetic (`vidni.js::next_layers`/`top_of`), the transport's shape
	 * and clock, the keymap (the arrows are the timeline, the vertical axis walks
	 * the strip), the pointer gesture, and **the way out** (§7.10 — a hold on the
	 * ground, a sheet, ten seconds of nothing). It draws the room's own ground and
	 * composes four drawings that each own one thing:
	 *
	 * - `VidniStage.svelte` — the layers: cover, scrim, note, image, video, unknown;
	 * - `VidniGear.svelte` — the machine's outline gear and its own clock;
	 * - `VidniTransport.svelte` — one set of three buttons in all three shapes;
	 * - `VidniSheet.svelte` — the way out's one small sheet.
	 *
	 * **What this file does not own**: how a layer is drawn (the stage), what the
	 * buttons look like (the transport), how the gear turns (its own rAF), or the
	 * sheet's markup (the sheet). It owns the state they read and the acts their
	 * events become. The house's tokens are the `--vidni-*` custom properties and
	 * `--room-dial`; nothing here invents a second vocabulary.
	 *
	 * **The stage has two channels since slice C** (§7.3): a **bed** (the cover,
	 * blurred, and the music) and a **presentation** over it — a note, an image,
	 * a video. The record's own kind decides which (`stage.js::drawn`), and what
	 * the room wears: the **ring** over a bed, a **hairline** under a note or a
	 * picture, a **video's own strip**, or the **gear** for nothing. Each change
	 * is the house's one 2 s fade (`--vidni-fade`); `prefers-reduced-motion`
	 * makes it a cut. The gear is the bed's own "nothing" and is mounted **only**
	 * while it is that (`vidni.js::gear_of`): idle and playing cross-fade in place,
	 * and nothing's subtree sits in the room while something is on it. A **video**
	 * is away by default and comes back on a gesture for `STRIP_MS`
	 * (`stage.js::transport_shown`).
	 */
	import { onMount, tick } from "svelte";
	import {
		showing$,
		present$,
		bed_toggle,
		present_toggle,
		present_step,
		rewind,
		skip,
	} from "@stores/screens";
	import { sound, seek } from "@stores/sound";
	import { peaks_of } from "@stores/peaks";
	import { turn as turn_pose } from "@stores/pose";
	import { drawn, transport_shown, STRIP_MS } from "./stage.js";
	import { FADE, gear_of, next_layers, top_of } from "./vidni.js";
	import { on_ground, press_hold } from "./hold.js";
	import VidniStage from "./VidniStage.svelte";
	import VidniGear from "./VidniGear.svelte";
	import VidniTransport from "./VidniTransport.svelte";
	import VidniSheet from "./VidniSheet.svelte";
	import VidniNowPlaying from "./VidniNowPlaying.svelte";

	/** one entry per drawing; at most one live per channel, plus what is fading */
	let layers = [];
	/** which transport the room wears: "full" | "hairline" | "video" | "none" */
	let transport = "none";
	/** **when a gesture last asked for a video's transport** (`performance.now()`),
	 *  or 0 with none — the strip's whole clock (`stage.js::transport_shown`) */
	let touched = 0;
	/** is the room's transport on the glass? (§7.3 — the bed's always is) */
	let shown = false;
	/** the strip's own timer: `STRIP_MS` of nothing and it is away again */
	let hide_timer = 0;
	$: shown = transport_shown(transport, {
		playing: $present$.playing,
		touched: touched || null,
		now: performance.now(),
	});
	/** **Is the bed on a session?** (§7.9) — an album, a playlist, a reel, against
	 *  a single record cast on its own. The two skips mean the session's items
	 *  when it is, and the strip's ⏮/⏭ say so; with no session they are the only
	 *  two things left (+10 s and the start) and the buttons say *that* instead.
	 *  The fact is published with the stage (`screens.js::publish_stage`), so the
	 *  words cannot disagree with the act. */
	$: songs = !!$showing$.session;
	/** **The bed's own words** (§7.3): the session's item carries the track title
	 *  and artist the hand's queue read from the tags — the bed layer's `item` can
	 *  be the file's own name when the probe had nothing better. A single record
	 *  (no session) falls back to that item and has no artist/album to name. */
	$: now_title = $showing$.track?.title || $showing$.bed?.item?.title || $sound.title || "";
	$: now_artist = $showing$.track?.artist || $showing$.session?.artist || $sound.artist || "";
	$: now_album = $showing$.session?.title || $sound.album || "";
	/** is a note or an image over the cover? then the cover is dimmed under it */
	let dim = false;
	/** the key of the layer the room's centre shows (the presentation, else the
	 *  bed), or `null` for the gear */
	let top_key = null;
	/** the dial's numbers, per record (`@stores/peaks`): `null` until they land,
	 *  which `@comps/Waveform` draws as a flat line, never as a wait */
	let face = null;
	/** the record whose face is on the dial */
	let face_of = null;

	/** **The bed's dial is asked for per record** (`@stores/peaks` — one ask per
	 *  id, and `null` is an answer): the ring's shape is an artifact of the
	 *  record, never of its bytes, so it is asked for as soon as the bed names
	 *  one. The same door `@comps/Player.svelte` opens for the viewer's dial. */
	$: rid = $sound.id || "";
	$: if (rid && rid !== face_of) {
		face_of = rid;
		face = null;
		peaks_of(rid).then((v) => {
			if (face_of === rid) face = v;
		});
	}
	/** the dial's timeline: the buckets' own length when the payload has one,
	 *  else the element's — a face may land after the sound does */
	$: dial_secs = face?.secs > 0 ? face.secs : $sound.duration || 0;

	/** **Is there a bed on the stage at all** — live or on its way out? The
	 *  transport stays mounted through the 2 s return so the ring can fade with
	 *  the cover instead of vanishing under it. */
	$: bed_here = layers.some((l) => l.channel === "bed");
	/** **The gear's own life** (`vidni.js::gear_of`, §7.3) — §7.3's "nothing",
	 *  which is a drawing and not furniture. While it is not the room's face its
	 *  subtree is **gone**, not transparent: a gear at `opacity: 0` keeps its own
	 *  rAF clock turning and its tree in the document for nobody (the owner,
	 *  2026-11-27). `gear_in` is the one frame a *returning* gear spends at 0, so
	 *  its arrival is the room's 2 s fade instead of landing at full ink under
	 *  the bed that is still fading out over it; a gear the room opens on (a
	 *  boot) is simply there. */
	let gear = { up: true, here: true };
	let gear_in = true;
	let gear_tail = 0;
	/** the bed's own room-size transport — the ring — or the hairline / a video's,
	 *  which are drawn exactly as they were */
	$: ring_shape = bed_here && transport !== "hairline" && transport !== "video";
	/** …and it is only *up* once a bed layer has painted its first frame (the
	 *  same two rAFs the layers use), so it fades in rather than landing at 1.
	 *  A record change keeps it up: the leaving bed layer is still `arrived`, and
	 *  the transport never leaves `full` between two tracks. */
	$: ring_up =
		ring_shape &&
		transport === "full" &&
		layers.some((l) => l.channel === "bed" && l.arrived);
	let still = false;
	let stale;
	/** the transport, bound: its element is where a remote's vertical axis walks */
	let transport_el;

	/** **The arrows are the timeline, and the walk is the vertical axis**
	 *  (`docs/vidni.md` §7.3; the owner, 2026-11-25: *pressing right/left on the
	 *  screen should skip a song not just forward 10s or so … right always skips
	 *  forward, left goes to beginning of song except in first 10s in which case it
	 *  goes to the previous song*).
	 *
	 *  On the **bed** a song is the unit: right is the session's next item — the
	 *  same act as a hand's `skip` (`@stores/screens::skip`), and with no session a
	 *  +10 s, which is the only thing left to mean — and left is `stage.js::left_of`'s
	 *  answer: this song's beginning, or the item before it inside its first ten
	 *  seconds.
	 *
	 *  A **video keeps ±10 s**: §7.3's table gives a film its own transport and its
	 *  own unit — a second, not a song — and a presented video is not a session's
	 *  item at all (unless a reel cast it, and then the reel moves on by itself and
	 *  by picture, not by arrow), so there is no "next item" for it to step to.
	 *
	 *  Answering `true` means the key was taken, so the focus walk below only ever
	 *  runs on the vertical axis: `ArrowDown`/`ArrowUp` walk the three controls,
	 *  which keeps every one of them reachable from a sofa — the horizontal arrows
	 *  used to do that walk, and they did it *instead of* being the timeline.
	 *  (`Waveform`'s ring dial keeps its own arrow keys — it is a slider and says so
	 *  — and it stops their propagation, so a dial that has the focus seeks; the
	 *  room's focus starts on the transport, which is where a remote lands.) */
	function timeline_key(e) {
		if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return false;
		if (transport === "none") return false;
		e.preventDefault();
		if (transport === "video") {
			present_step(e.key === "ArrowLeft" ? -10 : 10);
			return true;
		}
		if (e.key === "ArrowRight") skip();
		else rewind();
		return true;
	}

	function remote_key(e) {
		if (e.defaultPrevented) return;
		if (timeline_key(e)) return;
		const one_of = { ArrowDown: 1, ArrowUp: -1 };
		const step = one_of[e.key];
		if (step === undefined) return;
		// **a strip that is away is not a place focus can land** (§7.3): the same
		// arrow brings it back and moves focus once it is drawn — a button under
		// `visibility: hidden` refuses focus, and one that took it would be a ring
		// nobody can see
		if (transport === "video" && !shown) {
			e.preventDefault();
			reveal();
			tick().then(() => transport_el?.walk(step));
			return;
		}
		// the strip only takes the key if it had a row to walk (a room with no
		// transport at all leaves the arrow to the page)
		if (transport_el?.walk(step)) e.preventDefault();
	}

	/**
	 * **The way out** (`docs/vidni.md` §7.10): a hold on the ground opens one
	 * small sheet, and *Switch to hand* writes this device's own pose word. The
	 * rules are `hold.js`'s; this file owns the listeners, the clock and the
	 * sheet's state (`VidniSheet.svelte` draws it).
	 *
	 * **A remote has only arrows and OK**, so the same gesture is read from the
	 * keyboard: a held Enter/Space on the ground is a hold, and with the sheet up
	 * a *fresh* Enter/Space (never a repeat — the key that opened it may still be
	 * down) chooses the one action. Arrows have nothing to aim at and stay
	 * unread: the sheet is one action and a close, not a menu.
	 */
	const SHEET_MS = 10_000;
	const HOLD_KEYS = new Set(["Enter", " ", "Spacebar"]);
	/** the keys a remote has, for the strip's own gesture (§7.3) */
	const REMOTE_KEYS = new Set([
		"ArrowLeft",
		"ArrowRight",
		"ArrowUp",
		"ArrowDown",
		"Enter",
		" ",
		"Spacebar",
	]);
	const gesture = press_hold();
	let sheet = false;
	let sheet_el;
	let hold_timer = 0;
	let sheet_timer = 0;

	function arm() {
		clearTimeout(hold_timer);
		const wait = gesture.wait(performance.now());
		if (wait == null) return;
		hold_timer = setTimeout(() => {
			if (gesture.tick(performance.now())) show_sheet();
			else arm();
		}, wait + 8);
	}

	/** A press began on the ground (or a key did): start the clock, if the sheet
	 *  is not already up and the press is not a control's. */
	function begin(target, at, point = {}) {
		if (sheet) return;
		if (!gesture.down(target, { ...point, at, open: sheet })) return;
		arm();
	}

	function end() {
		clearTimeout(hold_timer);
		hold_timer = 0;
		gesture.up();
	}

	function show_sheet() {
		clearTimeout(hold_timer);
		hold_timer = 0;
		sheet = true;
		clearTimeout(sheet_timer);
		// **ten seconds of nothing** puts it away by itself: a screen left in a
		// room must not keep a control on the glass after the person walked off.
		sheet_timer = setTimeout(dismiss, SHEET_MS);
		// focus the sheet itself, never its action: a reminder *of* the hold may
		// still be under the finger/key, and that is not the second press.
		tick().then(() => sheet_el?.focus?.());
	}

	function dismiss() {
		if (!sheet) return;
		sheet = false;
		clearTimeout(sheet_timer);
		sheet_timer = 0;
		gesture.up();
	}

	/**
	 * **A video's transport is a guest** (`docs/vidni.md` §7.3): a gesture writes
	 * the clock and `STRIP_MS` of nothing takes it away again. The rule is
	 * `stage.js::transport_shown`; this is only the timer it leaves the
	 * component. A **paused picture keeps its controls** — that asymmetry is the
	 * rule's, so `touched` falling back to 0 cannot take them away.
	 */
	function reveal() {
		if (transport !== "video") return;
		touched = performance.now();
		clearTimeout(hide_timer);
		hide_timer = setTimeout(() => {
			touched = 0;
			hide_timer = 0;
		}, STRIP_MS);
	}

	/** **A different thing on the stage puts the strip away at once** (§7.3) —
	 *  not three seconds after it: the arriving thing has its own gesture to
	 *  answer, and a strip left over from the last one is not its. */
	function away() {
		clearTimeout(hide_timer);
		hide_timer = 0;
		touched = 0;
	}

	/** **Switch to hand** — the device writes its own word (§7.1, §7.10). The
	 *  pose is a device fact and this is the device saying so; a hand only ever
	 *  asks (`pose`). A page applies a pose at its load (§1), so the sheet's last
	 *  act is that load: the app's `turn` settles the answer in `device.json` and
	 *  the browser's keeps the word in `localStorage` — either way the shell that
	 *  boots next is the hand's. */
	async function switch_to_hand() {
		if (!sheet) return;
		sheet = false;
		clearTimeout(sheet_timer);
		sheet_timer = 0;
		await turn_pose("hand");
		if (typeof location !== "undefined" && location.reload) location.reload();
	}

	function on_pointerdown(e) {
		if (e.button !== undefined && e.button !== 0) return;
		if (sheet) return;
		reveal();
		begin(e.target, performance.now(), { x: e.clientX, y: e.clientY });
	}

	/** A pointer that moves over the stage is a gesture too (§7.3): a film's
	 *  transport comes back under it. The hold's own reading is untouched — its
	 *  drift is measured from the press, not from this. */
	function on_pointermove(e) {
		reveal();
		if (gesture.press) gesture.move(e.clientX, e.clientY);
	}

	function on_pointerend() {
		end();
	}

	function on_keydown(e) {
		if (sheet) {
			if (e.key === "Escape") {
				e.preventDefault();
				dismiss();
				return;
			}
			// a control in the sheet (its close) answers its own keys
			if (e.target?.closest?.("button")) return;
			if (e.repeat) return;
			if (HOLD_KEYS.has(e.key)) {
				e.preventDefault();
				switch_to_hand();
			}
			return;
		}
		if (e.repeat) return;
		if (!HOLD_KEYS.has(e.key)) return;
		if (!on_ground(e.target)) return;
		e.preventDefault();
		begin(e.target, performance.now());
	}

	function on_keyup(e) {
		if (!HOLD_KEYS.has(e.key)) return;
		// the keyup that ends the press which opened the sheet is not a choice
		if (!sheet) end();
	}

	/** **One keydown, two readers.** The hold (§7.10) speaks first: Enter/Space
	 *  on the ground are its gesture and it preventDefaults them, and with the
	 *  sheet up a fresh Enter/Space is the choice. A remote's arrows are the
	 *  transport's own Tab (`remote_key`), which bows out on a `defaultPrevented`
	 *  event — so the two never fight over a key, and neither needed its own
	 *  listener. */
	function on_keys(e) {
		// **a key is a gesture too** (§7.3): the arrows and the OK are every key a
		// screen has, and any of them brings a video's strip back. The reveal
		// swallows nothing — the hold still sees its own key below, and
		// `remote_key` only bows out on a `defaultPrevented` someone else wrote
		if (!sheet && REMOTE_KEYS.has(e.key)) reveal();
		on_keydown(e);
		remote_key(e);
	}

	/** **How long the house's fade takes here** — the one clock the room's own
	 *  timers run on (`FADE`), or a cut under `prefers-reduced-motion`. Read from
	 *  the media query and not from `still`: its change event can land a frame
	 *  after the record, and a cut must not leave a fading layer behind. */
	function fade_ms() {
		const instant =
			still || globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
		return instant ? 0 : FADE + 80;
	}

	/** Drop a landed leaving layer. Under reduced motion the cut is one frame. */
	function prune() {
		clearTimeout(stale);
		stale = setTimeout(() => (layers = layers.filter((l) => !l.leaving)), fade_ms());
	}

	/** **Does the gear's subtree belong in the room?** (`vidni.js::gear_of`) It is
	 *  mounted while it is the face, stays for the 2 s of its own exit (the
	 *  cross-fade's other end), and comes back a frame *before* it is shown. */
	function settle_gear() {
		const next = gear_of(layers);
		if (next.up) {
			clearTimeout(gear_tail);
			gear_tail = 0;
			const back = !gear.here;
			gear = next;
			if (!back) return;
			// a returning gear: mounted at 0 first, then the room's own fade up
			gear_in = false;
			requestAnimationFrame(() => requestAnimationFrame(() => (gear_in = true)));
			return;
		}
		if (!gear.here) return;
		// it is on its way out: one timer for its own 2 s, armed once
		gear = gear_of(layers, { tail: true });
		if (!gear_tail)
			gear_tail = setTimeout(() => {
				gear_tail = 0;
				gear = { up: false, here: false };
			}, fade_ms());
	}

	function sync(state) {
		const next = next_layers(layers, state);
		layers = next.layers;
		const face = drawn(state);
		// a different thing on the stage — a new layer, or another transport — puts
		// a video's strip away at once, not three seconds later (§7.3)
		if (next.added.length || face.transport !== transport) away();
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
		settle_gear();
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

		return () => {
			stop();
			clearTimeout(stale);
			clearTimeout(gear_tail);
			mq.removeEventListener("change", on_mq);
		};
	});
</script>

<svelte:window
	on:keydown={on_keys}
	on:keyup={on_keyup}
	on:pointerup={on_pointerend}
	on:pointercancel={on_pointerend}
/>

<!-- svelte-ignore a11y-no-static-element-interactions -->
<section
	class="vidni"
	on:pointerdown={on_pointerdown}
	on:pointermove={on_pointermove}
>
	<VidniStage {layers} {top_key} {dim} {transport} {still} />

	<!-- the machine's own gear: the room's "nothing", **mounted only while it is
	     the room's nothing** — something on the stage unmounts it (its clock and
	     its subtree have nothing to turn for), and it is mounted for the 2 s of
	     its own exit so the cross-fade into the ring still has two ends (§7.3). -->
	{#if gear.here}
		<VidniGear up={gear.up && gear_in} {still} />
	{/if}

	<!-- **One transport for the room** (§7.3): the bed's own is the ring,
	     `Waveform`'s dial at the gear's own diameter, the three controls in its
	     hollow; the *same* three buttons are the hairline's under a note or a
	     picture and the video's own. -->
	{#if transport !== "none" || bed_here}
		<VidniTransport
			bind:this={transport_el}
			{transport}
			{shown}
			{ring_shape}
			{ring_up}
			{songs}
			sound_playing={$sound.playing}
			present_playing={$present$.playing}
			position={$sound.position}
			peaks={face?.peaks ?? null}
			secs={dial_secs}
			present_position={$present$.position}
			present_duration={$present$.duration}
			present_title={$showing$.show?.item?.title ?? ""}
			on:seek={(e) => seek(e.detail)}
			on:toggle={() => (transport === "video" ? present_toggle() : bed_toggle())}
			on:back={() => (transport === "video" ? present_step(-10) : rewind())}
			on:forward={() => (transport === "video" ? present_step(10) : skip())}
		/>
	{/if}

	<!-- **The music's name** (§7.3): the bed is the room's subject, so it says
	     what it is — under the ring, or in the corner while a note or a picture
	     holds the middle. Never over a video: a film has no bed behind it. -->
	{#if bed_here && transport !== "video"}
		<VidniNowPlaying
			title={now_title}
			artist={now_artist}
			album={now_album}
			position={$sound.position}
			duration={$sound.duration}
			shape={transport === "full" ? "ring" : "corner"}
		/>
	{/if}

	<!-- **The way out** (§7.10): one small sheet on the ground a hold found. A tap
	     elsewhere puts it away (on `pointerdown`, so the press that opened it —
	     whose pointer is still down — cannot dismiss it on the way out), as do
	     Escape and its own close; ten seconds of nothing does the same by itself.
	     `prefers-reduced-motion` makes it a cut. -->
	{#if sheet}
		<VidniSheet
			bind:this={sheet_el}
			{still}
			on:switch={switch_to_hand}
			on:dismiss={dismiss}
		/>
	{/if}
</section>

<style>
	/* The house's darkroom, pinned: a room that keeps its lights down in both
	   themes (`common/optics/styles/water.css`'s `.darkroom`). **Pinned to black
	   and not to the theme's own ground** — a screen stands in a room, not in a
	   member's chosen colours, and the transport is white on purpose: read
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
		/* **the room's one diameter** (§7.3): the gear's own box, and the ring's,
		   so idle → playing is a cross-fade *in place* and not a resize. The ring
		   lands its rim where the gear's teeth were. Inherited by the gear and the
		   transport, which draw inside it. */
		--room-dial: min(56vmin, 42rem);
		/* **The room takes the pointer** (`#chrome` is transparent to it by
		   decree): the ground is where §7.10's hold begins, and the transport
		   inside it opts its own buttons back in from `.transport`'s `none`. */
		pointer-events: auto;
		/* the cover's scale(1.12) is deliberate (no blur edge); paint containment
		   keeps that overflow out of the page's own scrollable width */
		contain: paint;
	}
</style>
