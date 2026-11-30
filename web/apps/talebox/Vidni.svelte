<script>
	/**
	 * **The screen's pose** (`docs/vidni.md` §3, §7.3) — `body[data-vidni]`'s one
	 * drawing. `Shell.svelte` mounts it and nothing else when the pose is a
	 * screen: no machine, no launcher, no serration, no drawer. The page is a
	 * room's television, and everything here is either watchable from a sofa or
	 * one of the three controls a hand sends.
	 *
	 * **The room's job is the parts that change the room**: the three channels'
	 * layer arithmetic (`vidni.js::next_layers`/`top_of`), the transport's shape
	 * and clock, the keymap (`vidni.js::remote_act`: the arrows are the timeline,
	 * the centre is the transport's, the vertical pair is nothing), the pointer
	 * gesture, and **the way out** (§7.10 — a hold on the ground, a sheet, ten
	 * seconds of nothing). It draws the room's own ground and composes three
	 * drawings that each own one thing:
	 *
	 * - `VidniStage.svelte` — the layers: the floor's gear, cover, scrim, note,
	 *   image, video, unknown;
	 * - `VidniTransport.svelte` — one set of three buttons in all three shapes;
	 * - `VidniSheet.svelte` — the way out's one small sheet.
	 *
	 * **What this file does not own**: how a layer is drawn (the stage, the gear's
	 * own clock included), what the buttons look like (the transport), or the
	 * sheet's markup (the sheet). It owns the state they read and the acts their
	 * events become. The house's tokens are the `--vidni-*` custom properties and
	 * `--room-dial`; nothing here invents a second vocabulary.
	 *
	 * **The stage has three channels** (§7.3, §7.5): the **idle** (the floor
	 * — a pin's picture, note or film, or the gear where nothing is pinned), a
	 * **bed** (the cover, blurred, and the music) and a **presentation** over it —
	 * a note, an image, a video. The record's own kind decides which
	 * (`stage.js::drawn`), and what the room wears: the **ring** over a bed on an
	 * empty floor, a **hairline** under a note or a picture *or over a pin* (a pin
	 * is wallpaper, and the player belongs to the screen with nothing pinned —
	 * the owner, 2026-12-06), a **video's own strip**, or the **gear** for
	 * nothing. Each change is the house's one 2 s fade (`--vidni-fade`);
	 * `prefers-reduced-motion` makes it a cut. The gear is the idle channel's
	 * empty value and is drawn **by the stage's floor layer**, so idle and playing
	 * cross-fade in place and nothing's subtree sits in the room while something is
	 * on it. A **video** is away by default and comes back on a gesture for
	 * `STRIP_MS` (`stage.js::transport_shown`).
	 */
	import { onMount, tick } from "svelte";
	import { get } from "svelte/store";
	import { showing$, present$, screen_press } from "@stores/screens";
	import { sound } from "@stores/sound";
	import { peaks_of } from "@stores/peaks";
	import { turn as turn_pose } from "@stores/pose";
	import { drawn, transport_shown, STRIP_MS } from "./stage.js";
	import { FADE, next_layers, remote_act, top_of } from "./vidni.js";
	import { on_ground, press_hold } from "./hold.js";
	import VidniStage from "./VidniStage.svelte";
	import VidniTransport from "./VidniTransport.svelte";
	import VidniSheet from "./VidniSheet.svelte";
	import VidniNowPlaying from "./VidniNowPlaying.svelte";

	/** one entry per drawing; at most one live per channel, plus what is fading.
	 *  **The room opens on its floor** (§7.5): `showing$`'s first value is drawn
	 *  on the first frame and is simply *there* — a gear that faded up from black
	 *  was never the old room's behaviour, and a pin is wallpaper, not an
	 *  entrance. Every layer after it arrives on the house's fade. */
	let layers = next_layers([], get(showing$)).layers.map((one) => ({ ...one, arrived: true }));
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
	/** **The key of the layer the room's centre shows** (`top_of`: the presentation
	 *  else the bed else the floor), or `null` for no layer at all. `"idle:gear"`
	 *  is the room's face: the gear is the idle channel's *empty* value and the
	 *  stage draws it on the floor layer — `top_key` is what tells that layer
	 *  whether it is seen, and its own rAF clock is the only thing that stands
	 *  still behind a cover (the owner, 2026-11-27: *shouldn't the screen hide the
	 *  gear so its not eating DOM and rendering when it doesn't have to?*). */
	let top_key = top_of(layers);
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

	/** **Is the bed on the stage at all** — live as a layer, or on its way out? The
	 *  transport stays mounted through the 2 s return so the ring can fade with
	 *  the cover instead of vanishing under it — and the **state** counts too:
	 *  over a drawn floor the bed draws no layer (its cover would hide the pin),
	 *  and it is still the room's music (`stage.js::drawn`) */
	$: bed_here = !!$showing$.bed?.item || layers.some((l) => l.channel === "bed");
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

	/** **The room's remote** (`docs/vidni.md` §7.3) — `vidni.js::remote_act`'s
	 *  table and one reader. The arrows are the timeline (the owner, 2026-11-25:
	 *  *pressing right/left on the screen should skip a song not just forward 10s
	 *  or so …*), and **the centre is the transport's play/pause** (the owner,
	 *  2026-11-30: *can we make the center button play/pause and top/bottom
	 *  buttons not do anything for now*).
	 *
	 *  The room used to walk its three controls with `ArrowUp`/`ArrowDown`, which
	 *  was the WebView's focus walk wearing the room's clothes: a ring read from
	 *  three metres, and a centre press that landed on whichever control the walk
	 *  had found — a remote's OK pressed a ⏮. No control is focusable any more
	 *  (`VidniTransport.svelte`'s `tabindex="-1"`), nothing walks, and the centre
	 *  means one thing wherever it is pressed.
	 *
	 *  **Both arrows are the room's one fold** (`@stores/screens::screen_press` →
	 *  `@stores/press`): right is the session's next item — the same act a hand's
	 *  `bar_skip` makes, and with no session the +10 s the strip's own label names —
	 *  and left is `stage.js::left_of`'s answer: this song's beginning, or the item
	 *  before it inside its first ten seconds. A **film keeps ±10 s** (§7.3's
	 *  table gives a film its own transport and its own unit — a second, not a
	 *  song), and a room with no transport takes no key at all. This file spells no
	 *  branch of its own: it hands the verb over and asks whether the press was
	 *  made.
	 *
	 *  **A held `Enter`/`' '` is not read here**: it is §7.10's way out, and a
	 *  *short* press of it is the toggle, read at `keyup` — the hold speaks first
	 *  (`on_keydown`), and one key must not be two presses. */
	function remote_key(e) {
		if (e.defaultPrevented) return;
		if (HOLD_KEYS.has(e.key)) return;
		const act = remote_act(e.key);
		if (!act) return;
		// **nothing to press is no key taken**: a still over a stopped room, a list's
		// last item and a film at its own end ask for nothing (`press.js`)
		if (screen_press(act)) e.preventDefault();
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
		"MediaPlayPause",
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
		if (sheet) return;
		// **a short centre press is the transport's play/pause** (the owner,
		// 2026-11-30) and a held one is §7.10's way out: `hold_timer` is armed by
		// `on_keydown` and cleared the moment the hold fires, so a timer still on
		// is exactly "this press was never a hold"
		const short = hold_timer !== 0;
		end();
		if (short && screen_press("toggle")) e.preventDefault();
	}

	/** **One keydown, two readers.** The hold (§7.10) speaks first: Enter/Space
	 *  on the ground are its gesture and it preventDefaults them, and with the
	 *  sheet up a fresh Enter/Space is the choice. The room's own keys are
	 *  `remote_key`, which bows out on a `defaultPrevented` event — so the two
	 *  never fight over a key, and neither needed its own listener. */
	function on_keys(e) {
		// **a key is a gesture too** (§7.3): the arrows and the OK are every key a
		// screen has, and any of them brings a video's strip back. The reveal
		// swallows nothing — the hold still sees its own key below, and
		// `remote_key` only bows out on a `defaultPrevented` someone else wrote
		if (!sheet && REMOTE_KEYS.has(e.key)) reveal();
		on_keydown(e);
		// **the vertical axis is nothing, for now** (the owner, 2026-11-30):
		// swallowed here so neither the WebView's focus walk nor the page can
		// answer a key the room does not use
		if (!e.defaultPrevented && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
			e.preventDefault();
			return;
		}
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

	function sync(state) {
		const next = next_layers(layers, state);
		// **the next item's picture is drawn while the old one is still on screen**
		// (§7.3): a cover the browser has not decoded yet is an empty frame under the
		// new layer's scrim while its 2 s fade climbs — so the bytes are asked for the
		// moment the item is named (a cache hit is free; a miss is paid under the
		// fade, never on the glass)
		if (typeof Image !== "undefined")
			for (const l of next.layers)
				if (next.added.includes(l.key) && l.item?.cover) new Image().src = l.item.cover;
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
			// **every clock this pose owns dies with the pose** — the hold's (`:215`),
			// the sheet's ten seconds (`:242`), the transport's three (`:267`) and the
			// layer prune's (`:387`). A room is torn down with a sheet or a strip up
			// whenever the shell leaves the screen pose, and a `setTimeout` outlives
			// the component that armed it: the pose that left would fire into the pose
			// that arrived. `stale` was the only one that died here.
			clearTimeout(hold_timer);
			clearTimeout(sheet_timer);
			clearTimeout(hide_timer);
			clearTimeout(stale);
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

	<!-- **One transport for the room** (§7.3): the bed's own is the ring,
	     `Waveform`'s dial at the gear's own diameter, the three controls in its
	     hollow; the *same* three buttons are the hairline's under a note or a
	     picture and the video's own. -->
	{#if transport !== "none" || bed_here}
		<VidniTransport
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
			present_title={$showing$.show?.item?.title ?? $showing$.idle?.item?.title ?? ""}
			on:seek={(e) => screen_press("seek", { seconds: e.detail })}
			on:toggle={() => screen_press("toggle")}
			on:back={() => screen_press("prev")}
			on:forward={() => screen_press("skip")}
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

	/* **The room shows no focus ring** (the owner, 2026-11-30: the focus look
	   was *"ugly"*). Nothing on the glass is reachable by a focus walk — the
	   transport's controls are `tabindex="-1"` and the remote's keys are the
	   page's own (`remote_key`, `vidni.js::remote_act`) — so a ring here can only
	   be a browser's leftover, and a press is the one state a control has
	   (`VidniTransport.svelte`'s `:active`). `:global` because the ring's dial is
	   `@comps/Waveform`'s, drawn for a hand's page and not this one. */
	.vidni :global(:focus-visible) {
		outline: none;
	}
</style>
