<script>
	/**
	 * **The screen's pose** (`docs/vidni.md` §3, §7.3) — `body[data-vidni]`'s one
	 * drawing. `Shell.svelte` mounts it and nothing else when the pose is a
	 * screen: no machine, no launcher, no serration, no drawer. The page is a
	 * room's television, and everything here is either watchable from a sofa or
	 * one of the three controls a hand sends.
	 *
	 * **Nothing playing** is the machine's own gear (`@utils/gears/core::gear`)
	 * — the solver's path, not a logo file — an **outline** in white on black
	 * (a stroke, never a filled disc: the room's ink is a line, and a filled
	 * gear is a white plate on a television in a dark room), turning on the
	 * machine's clock (`--phi`, transform only; `Gears.svelte` and
	 * `gears/Rack.svelte` say why nothing in `gears/` owns a timeline). A still
	 * white shape left on a television for hours is a burn-in, so it turns;
	 * `prefers-reduced-motion` stands it still, which is the lane's second shot.
	 *
	 * **A bed and the gear are one shape, cross-faded** (§7.3): the same centre
	 * and the same diameter, the gear's silhouette going to 0 while the ring
	 * player comes up at the same rate on the house's one clock
	 * (`--vidni-fade`, 2 s, 0 under `prefers-reduced-motion`). The gear keeps
	 * turning while it goes — its `--phi` clock is the page's rAF and does not
	 * stop for a fade — and the ring it becomes does not turn, because the dial's
	 * angle *is* the seek position: a turning dial would move the playhead.
	 *
	 * **The stage has two channels since slice C** (§7.3): a **bed** (the cover,
	 * blurred, and the music) and a **presentation** over it — a note, an image,
	 * a video. The record's own kind decides which, and what the room wears:
	 *
	 * - a **sound** — the ring player at the room's centre (`@comps/Waveform`'s
	 *   dial, the transport in its hollow) over the blurred cover, which wears a
	 *   **50% black scrim** whenever it is the bed's own face (§7.3);
	 * - a **note** — its words over the *dimmed* cover, the music still playing,
	 *   and the transport faded to a **hairline** at the bottom of the room;
	 * - an **image** — full-bleed, held eight seconds by the store, then the
	 *   cover returns by itself;
	 * - a **video** — full-bleed with no cover behind it, wearing its poster
	 *   until frame one, and the bed paused until it ends; its own transport is
	 *   a strip at the bottom of the room, away while it plays and back on a
	 *   gesture (`stage.js::transport_shown`, §7.3);
	 * - an **`unknown`** — the record's id and one sentence, **no element at
	 *   all** (§4: an element handed bytes it cannot draw is the crash of
	 *   2026-11-16).
	 *
	 * **The fade is two layers over one stage, on each channel**
	 * (`apps/talebox/vidni.js`) — and the gear is the bed's own "nothing", so idle
	 * and playing cross-fade in place: the arriving layer at opacity 0, the leaving one
	 * going to 0, one `opacity 2s ease-in-out`. The cover's `filter: blur(...)`
	 * is on a still element — never on the animating layer — because a filter in
	 * an animating layer is re-evaluated every frame (`gears/Rim.svelte` paid to
	 * learn it). **The dim under a note is a scrim of its own and not a
	 * `brightness()`**, for the same reason: an `opacity` transition on a flat
	 * layer is the compositor's, a filter transition is the GPU's every frame —
	 * and it has to fade, because the cover coming back into the light is the
	 * same 2 s as everything else (§7.3).
	 */
	import { onMount, tick } from "svelte";
	import { fade } from "svelte/transition";
	import {
		showing$,
		present$,
		adopt_picture,
		release_picture,
		present_toggle,
		present_step,
		rewind,
		skip,
	} from "@stores/screens";
	import { sound, toggle, back, forward, seek, adopt, release } from "@stores/sound";
	import { peaks_of } from "@stores/peaks";
	import Waveform from "@comps/Waveform.svelte";
	import { turn as turn_pose } from "@stores/pose";
	import { drawn, transport_shown, STRIP_MS } from "./stage.js";
	import { FADE, next_layers, top_of } from "./vidni.js";
	import { on_ground, press_hold } from "./hold.js";
	import { gear, turn } from "@utils/gears/core";

	/** The machine's own solver, at room size. `turn` is its speed convention —
	 *  teeth per cycle — so the idle gear turns the way every gear here does. */
	const TEETH = 17;
	const PATH = gear(TEETH, 0, [0, 0]);
	const SPIN = turn(TEETH, 1);
	/** the path's own reach, with breathing room for the viewBox */
	const REACH = TEETH / 2 + 2;
	/** **The gear's line, in the path's own units** — 0.3 of a module unit is
	 *  ~8 px on the 1600x1000 room's 560 px gear (a hair under 1% of the
	 *  room's height: ~5 mm on a 55-inch set, read from three metres) and ~3 px
	 *  on the phone's 218 px one. Proportional, so the shape is the same drawing
	 *  at every size; not `non-scaling-stroke`, which would be a thread on a
	 *  television. */
	const INK = 0.3;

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
	// **nothing invisible keeps the focus** (§7.3): the moment the strip goes, a
	// ring left on one of its buttons is a focus nobody can see or find again
	$: if (!shown && strip && strip.contains(document.activeElement)) document.activeElement.blur();
	/** is a note or an image over the cover? then the cover is dimmed under it */
	let dim = false;
	/** the key of the layer the room's centre shows (the presentation, else the
	 *  bed), or `null` for the gear */
	let top_key = null;
	/** the dial's numbers, per record (`@stores/peaks`): `null` until they land,
	 *  which `@comps/Waveform` draws as a flat line, never as a wait */
	let face = null;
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
	/** **The gear is the room's "nothing"** (§7.3): it is up whenever no layer is
	 *  live, so idle → bed and bed → idle are one cross-fade in place, at the
	 *  same centre and the same diameter. */
	$: gear_up = !layers.some((l) => !l.leaving);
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
	let phase = 0;
	let gearing;
	let stale;
	/** the transport's strip, bound: the one focusable thing a room has */
	let strip;

	/**
	 * **A television has no pointer, so the room must be drivable without one.**
	 * A remote's D-pad arrives in the page as arrow keys (`KEYCODE_DPAD_LEFT` →
	 * `ArrowLeft`), and Chromium does **not** move focus on an arrow by default —
	 * spatial navigation is off — so without this the three controls were
	 * reachable by nothing at all on the one device this mode exists for
	 * (`docs/vidni.md` §1). One row, both axes: up/left is the one before,
	 * right/down the one after, wrapping at the ends, and a press with nothing
	 * in the strip yet lands on the room's own play.
	 *
	 * `defaultPrevented` is respected so a sheet opened over the stage (the way
	 * out, §7.10) keeps its own keys, and a text field elsewhere would too — the
	 * screen pose has neither today, which is why this is safe here.
	 */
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
		const buttons = strip ? [...strip.querySelectorAll("button")] : [];
		if (!buttons.length) return;
		e.preventDefault();
		const land = () => {
			const at = buttons.indexOf(document.activeElement);
			// nothing in the row yet (a boot, or a hand back from a sheet): the
			// room's own play is where a remote lands
			if (at < 0) {
				(buttons.find((b) => b.classList.contains("go")) ?? buttons[0]).focus();
				return;
			}
			buttons[(at + step + buttons.length) % buttons.length].focus();
		};
		// **a strip that is away is not a place focus can land** (§7.3): the same
		// arrow brings it back and moves focus once it is drawn — a button under
		// `visibility: hidden` refuses focus, and one that took it would be a ring
		// nobody can see
		if (transport === "video" && !shown) {
			reveal();
			tick().then(land);
			return;
		}
		land();
	}

	/**
	 * **The way out** (`docs/vidni.md` §7.10): a hold on the ground opens one
	 * small sheet, and *Switch to hand* writes this device's own pose word. The
	 * rules are `hold.js`'s; this file owns the listeners, the clock and the
	 * sheet.
	 *
	 * **A remote has only arrows and OK**, so the same gesture is read from the
	 * keyboard: a held Enter/Space on the ground is a hold, and with the sheet up
	 * a *fresh* Enter/Space (never a repeat — the key that opened it may still be
	 * down) chooses the one action. Arrows have nothing to aim at and stay
	 * unread: the sheet is one action and a close, not a menu.
	 */
	const SHEET_MS = 10_000;
	/** the sheet's own fade — not the stage's 2 s; a sheet is chrome, and it
	 *  arrives quickly. `prefers-reduced-motion` makes it zero (§7.10). */
	const QUICK = 180;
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


	/** A video's layer is the presentation channel's box: its own one element is
	 *  adopted into it (`@stores/screens::adopt_picture`), so a crossing never
	 *  mints a second. */
	function picture(node) {
		adopt_picture(node);
		return { destroy: () => release_picture(node) };
	}

	/** Drop a landed leaving layer. Under reduced motion the cut is one frame. */
	function prune() {
		// read the live answer: the media query's change event can land a frame
		// after the record, and a cut must not leave a fading layer behind
		const instant =
			still || globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
		clearTimeout(stale);
		stale = setTimeout(
			() => (layers = layers.filter((l) => !l.leaving)),
			instant ? 0 : FADE + 80
		);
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

		let last = performance.now();
		let raf = requestAnimationFrame(function tick(now) {
			const dt = now - last;
			last = now;
			if (!still) {
				phase = (phase + dt / 9000) % 1;
				// the machine's own idiom: one property, written on the node
				gearing?.style.setProperty("--phi", String(phase));
			}
			raf = requestAnimationFrame(tick);
		});

		return () => {
			stop();
			cancelAnimationFrame(raf);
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
	{#if layers.length}
		<div class="stage">
			{#each layers as layer (layer.channel + ":" + layer.key)}
				<div
					class="layer"
					class:arrived={layer.arrived}
					class:leaving={layer.leaving}
					data-vidni-layer={layer.leaving
						? "leaving"
						: layer.key === top_key
							? "top"
							: "under"}
					data-vidni-channel={layer.channel}
					data-vidni-mode={layer.mode}
				>
					{#if layer.mode === "sound"}
						<!-- the cover, blurred once, on the back — a still element — and
						     dimmed while a note or a picture stands over it -->
						<img class="cover" src={layer.item.cover} alt="" />
						<!-- **the cover's own scrim** (§7.3): 50% black while the ring is
						     the bed's face — the owner's "slight darker tint" behind the
						     player — and 58% under a note or a picture, which is the
						     note's own scrim and not this one. One element, one
						     `opacity` transition, so both levels fade on the house's 2 s
						     (a `brightness()` filter would darken the room's white ink too,
						     and re-run every frame while it faded). -->
						<div class="scrim" class:on={dim} class:tint={!dim && transport === "full"}></div>
					{:else if layer.mode === "video"}
						<!-- the presentation channel's one <video>, adopted here; its
						     own `poster` is the record's rung until frame one lands (§3) -->
						<div class="picture" use:picture></div>
					{:else if layer.mode === "note"}
						<article class="note">
							<h1>{layer.item.title}</h1>
							<p>{layer.item.body}</p>
						</article>
					{:else if layer.mode === "image"}
						<!-- full-bleed: the picture fills the room, and the store takes it
						     down after eight seconds (§7.3) -->
						<img class="image" src={layer.item.cover} alt={layer.item.title || ""} />
					{:else}
						<!-- `unknown`: the id and one sentence, and no element (§4) -->
						<div class="unknown">
							<code>{layer.item.id}</code>
							<p>{layer.item.said}</p>
						</div>
					{/if}
				</div>
			{/each}
		</div>
	{/if}

	<!-- the machine's own gear: **an outline**, white, centred, on black, and the
	     room's "nothing" — it fades out under the ring when a bed arrives and back
	     in when the bed stops (§7.3), one 2 s cross-fade in place. It stays
	     mounted at 0 so its clock never restarts: a gear that jumped back to its
	     first tooth every pause would be a second kind of motion. -->
	<svg
		class="gear"
		class:up={gear_up}
		bind:this={gearing}
		viewBox={`${-REACH} ${-REACH} ${REACH * 2} ${REACH * 2}`}
		style={`--turn:${SPIN}deg; --ink:${INK}`}
		aria-hidden="true"
		data-vidni-gear={gear_up ? "up" : "down"}
	>
		<path d={PATH} />
	</svg>
	<!-- **One transport for the room** (§7.3): the bed's own is the **ring** —
	     `@comps/Waveform`'s dial at the gear's own diameter, the three controls in
	     its hollow, play/pause where the gear's centre was — and the *same* three
	     buttons are the hairline's under a note and the video's own. One
	     transport, never two: this strip is what a hand presses and what
	     `remote_key` walks, whichever shape it wears.

	     **A video's is away by default** (#154): a gesture brings it back for
	     `STRIP_MS`, and a paused picture keeps it (`stage.js::transport_shown`).
	     Hidden means hidden: `inert`/`aria-hidden`, `tabindex="-1"` and no
	     pointer, so a tap, a D-pad and a focus ring all miss it. -->
	{#if transport !== "none" || bed_here}
		<div
			class="transport"
			class:hairline={transport === "hairline"}
			class:video={transport === "video"}
			class:ring={ring_shape}
			class:up={ring_up}
			class:away={!shown}
			data-vidni-transport={transport}
			aria-hidden={shown ? undefined : "true"}
			inert={shown ? undefined : true}
			bind:this={strip}
		>
			{#if ring_shape}
				<!-- **the ring**: the family's own dial (`pose="ring"` — the same
				     drawing the viewer's player wears), in the gear's own box, so the
				     cross-fade is in place and the rim lands where the teeth were. The
				     dial's angle *is* the seek position (its arc and head are the
				     progress), which is why the ring does not turn: a turning dial
				     would move the playhead. -->
				<div class="dial" data-vidni-ring={ring_up ? "up" : "down"}>
					<Waveform
						pose="ring"
						peaks={face?.peaks ?? null}
						secs={dial_secs}
						position={$sound.position}
						playing={$sound.playing}
						on:seek={(e) => seek(e.detail)}
					/>
				</div>
			{/if}
			<div class="row">
				<button
					tabindex={shown ? 0 : -1}
					aria-label="Skip back 10 seconds"
					on:click={() => (transport === "video" ? present_step(-10) : back())}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true">
						<path d="M11 6 5 12l6 6M19 6l-6 6 6 6" />
					</svg>
				</button>
				<button
					class="go"
					tabindex={shown ? 0 : -1}
					aria-label={transport === "video"
						? $present$.playing
							? "Pause"
							: "Play"
						: $sound.playing
							? "Pause"
							: "Play"}
					on:click={() => (transport === "video" ? present_toggle() : toggle())}
				>
					{#if transport === "video" ? $present$.playing : $sound.playing}
						<!-- Two bars, **stroked**: this path has no area, so a filled
						     one is an invisible button (seen on WebKitGTK 2026-11-21) —
						     `.bars` turns the fill off and the stroke on. -->
						<svg class="bars" viewBox="0 0 24 24" aria-hidden="true">
							<path d="M8 5v14M16 5v14" />
						</svg>
					{:else}
						<svg viewBox="0 0 24 24" aria-hidden="true">
							<path d="M7 4l13 8-13 8z" />
						</svg>
					{/if}
				</button>
				<button
					tabindex={shown ? 0 : -1}
					aria-label="Skip forward 10 seconds"
					on:click={() => (transport === "video" ? present_step(10) : forward())}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true">
						<path d="M13 6l6 6-6 6M5 6l6 6-6 6" />
					</svg>
				</button>
			</div>
		</div>
	{/if}
	{#if sheet}
		<!-- **The way out** (§7.10): one small sheet on the ground a hold found.
		     A tap elsewhere puts it away (on `pointerdown`, so the press that
		     opened it — whose pointer is still down — cannot dismiss it on the
		     way out), as do Escape and its own close; ten seconds of nothing does
		     the same by itself. `prefers-reduced-motion` makes it a cut. -->
		<!-- svelte-ignore a11y-no-static-element-interactions -->
		<div
			class="veil"
			transition:fade={{ duration: still ? 0 : QUICK }}
			on:pointerdown|stopPropagation={dismiss}
		></div>
		<div
			class="sheet"
			role="dialog"
			aria-modal="true"
			aria-label="This device is a screen"
			tabindex="-1"
			bind:this={sheet_el}
			data-vidni-sheet
			transition:fade={{ duration: still ? 0 : QUICK }}
		>
			<p class="said" data-vidni-said>This device is a screen</p>
			<div class="row">
				<button class="switch" data-vidni-switch on:click={switch_to_hand}>
					Switch to hand
				</button>
				<button class="close" aria-label="Close" on:click={dismiss}>Close</button>
			</div>
		</div>
	{/if}
</section>

<style>
	/* The house's darkroom, pinned: a room that keeps its lights down in both
	   themes (`common/optics/styles/water.css`'s `.darkroom`). **Pinned to black
	   and not to the theme's own ground** — a screen stands in a room, not in a
	   member's chosen colours, and the transport below is white on purpose: read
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
		   lands its rim where the gear's teeth were. */
		--room-dial: min(56vmin, 42rem);
		/* **The room takes the pointer** (`#chrome` is transparent to it by
		   decree): the ground is where §7.10's hold begins, and the transport
		   inside it opts its own buttons back in from `.transport`'s `none`. */
		pointer-events: auto;
		/* the cover's scale(1.12) is deliberate (no blur edge); paint containment
		   keeps that overflow out of the page's own scrollable width */
		contain: paint;
	}

	/* **The gear is an outline** — a stroke on the solver's own silhouette, never
	   a fill: a filled white gear is a white plate on a dark-room television.
	   `--ink` is 0.3 of the path's units (the number and why, `INK` in the
	   script): ~8 px at 1600x1000, ~3 px on the phone, proportional because it is
	   the drawing's own weight. It turns on the page's `--phi` clock and fades
	   on the house's one duration like every other layer; `prefers-reduced-motion`
	   stands it still and makes the fade a cut (the block at the bottom). */
	.gear {
		width: var(--room-dial);
		height: var(--room-dial);
		fill: none;
		stroke: currentColor;
		stroke-width: var(--ink, 0.3);
		stroke-linejoin: round;
		stroke-linecap: round;
		opacity: 0;
		transition: opacity var(--vidni-fade, 2000ms) ease-in-out;
		transform: rotate(calc(var(--phi) * var(--turn)));
	}

	.gear.up {
		opacity: 1;
	}

	.stage {
		position: absolute;
		inset: 0;
	}

	/* one drawing on one channel, fading as one layer */
	.layer {
		position: absolute;
		inset: 0;
		opacity: 0;
		transition: opacity var(--vidni-fade, 2000ms) ease-in-out;
	}

	.layer.arrived {
		opacity: 1;
	}

	.layer.leaving {
		opacity: 0;
		pointer-events: none;
	}

	/* a note and a picture are looked at, not pressed: the room's own controls
	   stay the ones a hand sent (`@stores/screens`) */
	.layer[data-vidni-channel="present"] {
		pointer-events: none;
	}

	/* the cover's blur lives on a still element — the fade is the layer's */
	.cover {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: cover;
		filter: blur(48px);
		transform: scale(1.12);
	}

	/* **the cover's scrim, at two levels** (§7.3): 50% over the cover while the
	   ring is the bed's face (the owner's darker tint behind the player, which is
	   what keeps white ink legible on a pale cover) and 58% under a note — the
	   note's own scrim, not this one. Black at an `opacity`, so the *compositor*
	   fades it: a `brightness()` filter would darken the room's white ink as well
	   and re-evaluate every frame of the 2 s. */
	.scrim {
		position: absolute;
		inset: 0;
		background: #000;
		opacity: 0;
		transition: opacity var(--vidni-fade, 2000ms) ease-in-out;
	}

	.scrim.on {
		opacity: 0.58;
	}

	.scrim.tint {
		opacity: 0.5;
	}

	/* the presentation channel's one element, full-bleed in the stage's box */
	.picture {
		position: absolute;
		inset: 0;
	}

	.picture :global(video) {
		width: 100%;
		height: 100%;
		object-fit: contain;
		background: #000;
	}

	/* a picture cast to a screen: the whole room, cropped to nothing */
	.image {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: contain;
		background: #000;
	}

	/* a note, at reading size for a room: line 1 is the title and the body sits
	   under it — the props block is the note's tail, and it is never drawn
	   (`docs/notes.md`, `docs/vidni.md` §3). A soft scrim keeps it legible over
	   a bright cover. */
	.note {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		gap: 0.8em;
		justify-content: center;
		padding: clamp(2rem, 8vmin, 6rem);
		overflow: hidden;
		background: linear-gradient(
			100deg,
			rgba(0, 0, 0, 0.62) 0%,
			rgba(0, 0, 0, 0.34) 62%,
			rgba(0, 0, 0, 0.12) 100%
		);
	}

	.note h1 {
		margin: 0;
		font-size: clamp(2.4rem, 5.2vmin, 5rem);
		line-height: 1.15;
		font-weight: 600;
	}

	.note p {
		margin: 0;
		font-size: clamp(1.4rem, 2.6vmin, 2.4rem);
		line-height: 1.45;
		color: rgba(247, 247, 247, 0.86);
		white-space: pre-wrap;
		overflow: hidden;
	}

	/* what a screen says about a record it must not draw (§4) */
	.unknown {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		gap: 1em;
		align-items: center;
		justify-content: center;
		padding: clamp(2rem, 8vmin, 6rem);
		text-align: center;
	}

	.unknown code {
		font-size: clamp(1.1rem, 2vmin, 1.8rem);
		opacity: 0.6;
	}

	.unknown p {
		margin: 0;
		font-size: clamp(1.3rem, 2.4vmin, 2.2rem);
		max-width: 40ch;
	}

	.transport {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: clamp(1.5rem, 5vw, 3.5rem);
		/* the strip is the whole room so the group can sit on its centre; only
		   the controls take a press (`@stores/screens`' hairline is under a note) */
		pointer-events: none;
	}

	/* **The row is the same three buttons in every shape** — `display: contents`
	   leaves them the strip's own flex items, so the hairline, the video's strip
	   and the ring's hollow lay out from the rules below and never from a second
	   copy of the markup. */
	.transport .row {
		display: contents;
	}

	/* **The ring** (§7.3): the dial fills the gear's own box, and the transport
	   sits in its hollow — the skips just outside the rim, the way the house puts
	   them either side of the middle. It fades on the same 2 s as the gear it
	   replaces, and its hidden state must not be pressable (an invisible button
	   is the worst of both). */
	.transport.ring {
		--go: clamp(5rem, 11vmin, 7rem);
		--skip: clamp(2.2rem, 7vmin, 4rem);
		/* the rim's own half, less the control's: the row is centred on the room, so
		   each gap places a skip just past the band (measured: the four-fifths bound
		   the lane holds is met at both sizes) */
		gap: calc(var(--room-dial) / 2 - var(--go) / 2 - 8px);
		opacity: 0;
		transition: opacity var(--vidni-fade, 2000ms) ease-in-out;
	}

	.transport.ring.up {
		opacity: 1;
	}

	.transport.ring:not(.up) button {
		pointer-events: none;
	}

	.transport .dial {
		position: absolute;
		inset: 0;
		margin: auto;
		width: var(--room-dial);
		height: var(--room-dial);
		/* the dial's *band* is a scrub surface of its own (its grip opts back in);
		   the black around it stays the room's ground */
		pointer-events: none;
	}

	.transport.ring button {
		width: var(--skip);
		height: var(--skip);
	}

	.transport.ring .go {
		width: var(--go);
		height: var(--go);
	}

	.transport button {
		pointer-events: auto;
		display: grid;
		place-items: center;
		width: clamp(4rem, 10vmin, 7rem);
		height: clamp(4rem, 10vmin, 7rem);
		padding: 0;
		border-radius: 999px;
		border: 2px solid rgba(255, 255, 255, 0.65);
		background: rgba(0, 0, 0, 0.38);
		color: #fff;
		cursor: pointer;
	}

	.transport button:hover,
	.transport button:focus-visible {
		background: rgba(0, 0, 0, 0.6);
	}

	/* **The focus ring, and it has to be seen from a sofa** (`docs/vidni.md` §1,
	   §7.10): a television's only input is a remote, whose D-pad arrives as the
	   arrow keys `remote_key` answers — and a ring you cannot find is the same as
	   no focus at all. Ours, not the engine's hairline: Chromium's own is a 1px
	   `auto` outline, which at three metres is invisible, so the width and the
	   style here are both deliberate. The dark halo keeps the ring legible over a
	   bright cover, where a bare white outline is not (§7.3's blur can be pale).
	   `:focus-visible` and not `:focus` so a hand on the glass never sees it. */
	.transport button:focus-visible {
		background: rgba(0, 0, 0, 0.72);
		outline: 3px solid #fff;
		outline-offset: 4px;
		box-shadow: 0 0 0 10px rgba(0, 0, 0, 0.55);
	}

	/* the hairline is a tenth of the strip's height, so its ring is drawn close */
	.transport.hairline button:focus-visible {
		outline-width: 2px;
		outline-offset: 2px;
		box-shadow: 0 0 0 6px rgba(0, 0, 0, 0.6);
	}

	.transport .go {
		width: clamp(5.5rem, 14vmin, 9rem);
		height: clamp(5.5rem, 14vmin, 9rem);
	}

	/* **The hairline** (`docs/vidni.md` §7.3, the owner's word): the bed's own
	   ten-foot controls, thinned to a quiet strip along the bottom of the room
	   while a note or a picture has the middle. Still tappable — a hand on the
	   glass can still pause what is playing under the words — so the buttons are
	   small, not absent, and a 1px rule says the strip is there. */
	.transport.hairline {
		inset: auto 0 0 0;
		height: clamp(2.6rem, 5.6vmin, 3.4rem);
		align-items: center;
		gap: clamp(1rem, 3vw, 2rem);
		background: linear-gradient(to top, rgba(0, 0, 0, 0.55), rgba(0, 0, 0, 0));
	}

	.transport.hairline::before {
		content: "";
		position: absolute;
		left: 0;
		right: 0;
		top: 0;
		height: 1px;
		background: rgba(247, 247, 247, 0.22);
	}

	.transport.hairline button,
	.transport.hairline .go {
		width: clamp(1.9rem, 3.6vmin, 2.4rem);
		height: clamp(1.9rem, 3.6vmin, 2.4rem);
		border-width: 1px;
		border-color: rgba(255, 255, 255, 0.34);
		background: rgba(0, 0, 0, 0.3);
		opacity: 0.82;
	}

	.transport.hairline .go {
		width: clamp(2.2rem, 4.2vmin, 2.8rem);
		height: clamp(2.2rem, 4.2vmin, 2.8rem);
	}

	/* **The video's own transport** (`docs/vidni.md` §7.3): the same three
	   controls, on a strip along the bottom of the room — sofa-sized, not the
	   hairline's thinned ten-foot row, because this is the film's only chrome.
	   Its scrim is a gradient to black and it has **no 1px rule**: a rule is the
	   hairline's word for "the bed is under a note or a picture", and a video has
	   nothing under it. */
	.transport.video {
		inset: auto 0 0 0;
		height: clamp(6.5rem, 16vmin, 9.5rem);
		align-items: center;
		gap: clamp(2rem, 6vw, 4.5rem);
		background: linear-gradient(to top, rgba(0, 0, 0, 0.78), rgba(0, 0, 0, 0));
		transition: opacity 200ms ease-in-out, visibility 0s;
	}

	/* **Away** (§7.3): not drawn, not pressed, not focused and not read. An
	   `opacity: 0` alone is a button a tap still finds and a D-pad still walks
	   — the owner's bug has a second half — so the strip goes
	   `visibility: hidden` once its fade has run (`transition` holds it for the
	   200ms), its buttons are `tabindex="-1"` and it carries
	   `aria-hidden`/`inert` (`Vidni.svelte`). */
	.transport.video.away {
		opacity: 0;
		visibility: hidden;
		transition: opacity 200ms ease-in-out, visibility 0s 200ms;
	}

	/* **And not pressed.** `shell.scss` lets every control under #chrome opt back
	   into the pointer with an ID (`#chrome :is(a[href], button)`), which no
	   class-only rule can outrank — so this one names the chrome it is under, or
	   an invisible strip would still take the tap. */
	#chrome .transport.video.away button {
		pointer-events: none;
	}

	.transport svg {
		width: 46%;
		height: 46%;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.transport.hairline svg {
		width: 54%;
		height: 54%;
		stroke-width: 2.2;
	}

	.transport .go svg {
		fill: currentColor;
		stroke: none;
	}

	/* The pause mark is two strokes, not a shape: filled, it draws nothing. */
	.transport .go svg.bars {
		fill: none;
		stroke: currentColor;
		stroke-width: 3;
		stroke-linecap: round;
	}

	/* **The way out** (§7.10): a small sheet on the room's own black, wearing the
	   same ink and hairline as the transport. Not a browser `dialog`: the app's
	   font, the app's rounding, the app's one strong action. It is the only
	   piece of chrome a screen ever draws, and only after a deliberate hold. */
	.veil {
		position: absolute;
		inset: 0;
		z-index: 2;
		background: rgba(0, 0, 0, 0.58);
	}

	.sheet {
		position: absolute;
		z-index: 3;
		left: 50%;
		bottom: clamp(2rem, 9vmin, 7rem);
		transform: translateX(-50%);
		display: flex;
		flex-direction: column;
		gap: clamp(0.9rem, 2.4vmin, 1.4rem);
		align-items: stretch;
		width: min(26rem, 82vw);
		padding: clamp(1.2rem, 3.2vmin, 2rem) clamp(1.4rem, 4vmin, 2.6rem);
		border-radius: 1rem;
		border: 1px solid rgba(247, 247, 247, 0.22);
		background: #141414;
		color: #f7f7f7;
		box-shadow: 0 18px 60px rgba(0, 0, 0, 0.62);
		outline: none;
	}

	.sheet .said {
		margin: 0;
		font-size: clamp(1.2rem, 2.6vmin, 1.9rem);
		line-height: 1.3;
		opacity: 0.86;
	}

	.sheet .row {
		display: flex;
		align-items: center;
		gap: 0.8rem;
	}

	.sheet .switch,
	.sheet .close {
		font: inherit;
		cursor: pointer;
		border-radius: 999px;
		padding: 0.65em 1.3em;
		color: #fff;
		white-space: nowrap;
	}

	.sheet .switch {
		flex: 1;
		border: 2px solid rgba(255, 255, 255, 0.72);
		background: rgba(255, 255, 255, 0.14);
		font-size: clamp(1rem, 2.1vmin, 1.35rem);
		font-weight: 600;
	}

	.sheet .switch:hover,
	.sheet .switch:focus-visible {
		background: rgba(255, 255, 255, 0.26);
	}

	.sheet .close {
		border: 1px solid rgba(255, 255, 255, 0.3);
		background: transparent;
		font-size: clamp(0.85rem, 1.7vmin, 1.05rem);
		opacity: 0.8;
	}

	/* the cut: the fade is the only motion this cut removes — the layer, the
	   gear and the ring it becomes, and the cover's scrim */
	@media (prefers-reduced-motion: reduce) {
		.layer,
		.scrim,
		.gear,
		.transport.ring,
		.transport.video,
		.transport.video.away {
			transition: none;
		}
	}
</style>
