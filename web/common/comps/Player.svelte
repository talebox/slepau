<!--
	**Player** — the family's audio player: the chrome, never the element.

	Two islands hand-rolled their own `<audio>` (`kurji/Media.svelte`,
	`tavla/MediaBand.svelte`) and the play room needs the hard case of all: a
	`wav`/`flac`/`pcm` body that lands in one piece, and a stage `sse` stream
	whose 80 ms frames are scheduled into an `AudioContext` the moment they
	land, so the speech plays while later frames are still in flight. This is
	that, once — and the islands call it (`apps/play/*`, `apps/tavla/MediaBand`,
	`apps/kurji/Media`).

	**The element belongs to the shell now** (`@stores/sound`): one detached
	`<video>` for the whole session, so a crossing destroys this view and not
	the sound. This file is a *view* of that store — it reads the item's
	`playing`/`position`/`duration`, drives `play`/`toggle`/`seek` through it,
	and adopts the one element into a hidden engine box so the length can be
	measured and the browser keeps the element alive. For a video body the same
	adoption puts the picture in the box (`kind="video"`); for an audio body the
	box is `display: none` and the sound plays from nowhere at all.

	**…unless a screen is playing its record.** The hand is a remote while it is
	attached (§7.2): an attach pauses this element, so a face that read it froze
	on the last local second under a room that was playing. **The record's own
	player is a drawing of the bar** — while `@stores/bar`'s fold names this
	`id`, its clock and `playing` are the face's, and a press is an act at the
	screen (`bar_acts`). **…and of the roster, when this page is not the hand on
	that screen** (`@stores/bar::playing_on`): the bar exists only while this hand
	is attached to that exact screen, so a page standing beside one drew its own
	paused element — the owner's *still not tracking* (2026-11-29). A screen
	playing this record that this page does not own is followed: its clock and
	`playing` are the face's, its name is the face's words, and a press is inert
	(never a second sound under the screen's). Detached, with no screen playing
	it, this element is the bar's, as it always was. The bug this is for is the
	owner's (2026-11-29: *"the same smoothness isn't true of the normal bar for
	music with peaks … kurji's inspector for music doesn't follow the position of
	the screen"*) — two states for one sound.

	**The API, whole.**

	  props (in)
	    `src`      the whole body — a `blob:` or an `http(s):` URL, or `""`
	    `kind`     `"audio"` (the default) or `"video"` — only the picture differs
	    `id`       which record these bytes are; **the item's identity** — every
	               strip of that record is driven by the one playing element,
	               whichever URL spelling it has — and the peaks door's key.
	               `src` names it too (`/kurji/kurji/{id}`), so this is only for
	               a caller whose URL does not carry a record (`@stores/peaks`)
	    `pose`     the audio's face: `"strip"` — the family's **pill**
	               (`@comps/SoundPill`), for a chat, a note and a tile (the
	               default) — or `"ring"`, the viewer's dial with the transport in
	               its hollow. A video is never either: its face is its picture,
	               so it keeps a timeline
	    `title`    what the OS calls the item, and the pill's small name; the
	               label is the fallback
	    `artist`   the track's own artist (its file's tags, `""` when it says
	               nothing), for the OS's card and the lock screen
	    `album`    …and its album, read the same way
	    `href`     where the title/chevron goes: the record, or the chat it came
	               from — an in-shell path, so following it keeps the sound
	    `artwork`  a small image for `navigator.mediaSession`, when cheap
	    `poster`   **a video's cover**: the poster key it lives at, or a whole
	               URL — `@utils/media::poster_at` joins the key to the record
	               (`id`/`src`), and a caller with neither gets the ladder's own.
	               It is the picture this box draws until the shell's element has
	               it, and the `poster` that element wears when it plays
	    `name`     the filename a save would land as; `""` draws no save chip
	               (only the pill has one — `@comps/SoundPill`, `@comps/Download`)
	    `label`    the element's own name (a voice, a file)
	    `rate`     the sample rate a live frame carries (default 24000)
	    `scale`    the strip's size, in em — a body in a page is drawn bigger
	               (the default); the launcher is `1`
	    `preload`  what the store may fetch before a hand asks — `"auto"`
	               (the default), `"metadata"` where the length is the point, or
	               `"none"` for a body nobody may want yet (kurji's tile)
	    `compact`  transport only — no timeline, no clock, no download
	    `stage`    is this view the picture's stage (the default)? `false` where
	               the *page* holds the picture — a note's inline video — so a
	               crossing leaves the body playing instead of stopping it
	    `on_error` `(refusal) => void`, `{status, code, message}`: a `src` the
	               element will not decode, and a `play()` the browser refused,
	               both come here — a control that silently does nothing is
	               the bug this exists to catch

	  props (out — bind them)
	    `current`  seconds (`0` until metadata lands)
	    `total`    the element's duration in seconds (`0` while unknown)
	    `playing`  the element is not paused
	    `live`     frames are being scheduled (`push`) right now
	    `landed`   s16le bytes heard live

	  methods (bind:this)
	    `play()` / `pause()` / `toggle()`
	    `seek(seconds, absolute = true)` — to a place, or by a step
	    `push(float32)`  one live frame, mono, at `rate`; the first opens the
	                     context and starts scheduling after what is queued
	    `end()`          the stream is over; the frames already scheduled keep
	                     playing out, and `live` goes false
	    `release()`      let go: the live context closes, and the *current*
	                     item stops — a room letting go of its own result. A
	                     crossing does nothing to it.

	**Two roads, one element.** A whole body is the store's element and the
	browser decodes it; the transport, the timeline and the download are ours
	because the injected chrome is not ours to style (kurji's video player's
	ruling, `kurji/Player.svelte`). A live stream is not an element at all — no
	media element can play a body it does not have — so the frames are
	`AudioBuffer`s queued end-to-end on one `AudioContext`; `release()` is what
	closes it, because closing at `end()` would cut the tail the listener is
	mid-way through.

	The room owns the fetch and the refusal vocabulary (`apps/play/speech.js`);
	the shell owns the element and this file owns the chrome.
-->
<script>
	import { onDestroy, onMount } from "svelte";
	import { createEventDispatcher } from "svelte";
	import Waveform from "./Waveform.svelte";
	import SoundPill from "./SoundPill.svelte";
	import { peaks_of } from "@stores/peaks";
	import { record_id } from "@utils/record";
	import { duration_pretty, poster_at } from "@utils/media";
	// The cover is the one thing this strip fetches through an element of its
	// own, so it wears the loopback origin (`@utils/origin::media_url`); the body
	// it covers is the shell's element, mapped there.
	import { media_url } from "@utils/origin";
	import { dip } from "@utils/dip";
	// **Which record the room is on** — `@stores/bar`'s folds: `strip_of_bar` is
	// the bar's (rilti's bar and the room's own strip read it too, so a hand that
	// is attached and a hand that is not cannot name two records); `playing_on`
	// is the **roster's** answer to *is this record playing on a screen, and
	// where*, which the bar cannot give (a bar exists only while this hand is
	// attached to that exact screen).
	import { bar$ as bar, bar_acts, playing_on } from "@stores/bar";
	import { strip_of_bar, CLOCK_TICK_MS } from "../../apps/talebox/cue.js";
	// **The roster** (`@stores/hand::screens$`, the rows the shell's own picker
	// draws) is read **only where a room is loaded**: `bar_acts` is `null` until
	// `@stores/screens` boots, and a page that never did (a chat, a note, the
	// play room) subscribes to nothing — so a common player never drags the
	// room's socket in (the rule `@stores/bar` keeps, `cast.js`'s own).
	import { screens$ } from "@stores/hand";
	import {
		sound,
		measured,
		play as sound_play,
		toggle as sound_toggle,
		pause as sound_pause,
		seek as sound_seek,
		adopt,
		release as unadopt,
		measure,
		stop as sound_stop,
	} from "@stores/sound";

	/** The whole body. `""` is "nothing yet" — not an empty URL. */
	export let src = "";
	/** `"audio"` or `"video"` — the store carries both; only the picture differs. */
	export let kind = "audio";
	/** Which record these bytes are, when the caller knows and `src` does not:
	 *  **the item's identity** (`$sound.id`, so a strip of the record playing
	 *  reads the store's clock whichever URL spelling either view holds) and the
	 *  record the peaks door is asked for. */
	export let id = "";
	/** **A video's cover**: the key it lives at, or a whole URL (`poster_at`
	 *  composes the first against `rid`, and a caller that has only an id may
	 *  leave this empty for the ladder's own key). It is the picture this box
	 *  draws until the shell's element takes it, so a video nobody has pressed
	 *  is its cover rather than a black box. */
	export let poster = "";
	/** The audio's face: `"strip"` (a chat, a note, a tile) or `"ring"` (the viewer). */
	export let pose = "strip";
	/** What the machine and the OS call it. The label is the fallback. */
	export let title = "";
	/** Where the transport's second affordance goes — an in-shell path. */
	export let href = null;
	/** A small image for the OS notification, when one is cheap. */
	export let artwork = null;
	/** **The two lines under the title on the OS's card** — a track's own
	 *  artist and album, when the caller holds them (a media record's probe
	 *  reads its file's tags; `probe_of(m).artist`). The page decides nothing
	 *  (`@stores/card`'s fold carries them whole, off this element when no screen
	 *  stands), and `""` is an honest "this file says nothing" — the card draws
	 *  one line then. */
	export let artist = "";
	export let album = "";
	/** The filename a save would land as — the pill's chip is the one place this
	 *  player draws one, and `""` draws none. */
	export let name = "";
	/** The element's own name, for a reader. */
	export let label = "";
	/** **The pill's door**: the words the whole row opens the record with ("open
	 *  the record"), or `""` for a sound with nowhere to go — a note's inline
	 *  embed has no viewer to open, so it has no door. A press anywhere but the
	 *  wave and the play button dispatches `open` with the pill's own element
	 *  (a caller that grows it into a stage marks that one). */
	export let open = "";
	/** The sample rate a live frame carries. */
	export let rate = 24000;
	/** What the store may fetch before a hand asks (`<audio preload>`). */
	export let preload = "auto";
	/** Transport only: no timeline, no clock, no download. */
	export let compact = false;
	/** **A body standing in a page is drawn at the page's size.** A sound in a
	 *  chat or a note is an object among objects, not furniture in a corner, so
	 *  its default is bigger than the surrounding type — and the same for a memo
	 *  and for a track (a size that changed with a length nobody has measured yet
	 *  would pop when it landed). The machine's own furniture passes `1`: the
	 *  shell's launcher does (`@comps/SoundPill`'s own default). */
	export let scale = 1.5;
	/** **Is this view the picture's stage?** `true` for every viewer and tile —
	 *  the one place its video's picture can be drawn, so leaving it lets the
	 *  body go. `false` where the page holds the picture (a note's inline
	 *  video): the note is the stage and draws the picture wherever it lands, so
	 *  the sound is not this view's to stop — the pill is the handle
	 *  (`docs/ui/chrome.md`, "The sound, once"). An audio body always plays on;
	 *  this is about a picture. */
	export let stage = true;
	/** `(refusal) => void` — see the header. */
	export let on_error = undefined;

	export let current = 0;
	export let total = 0;
	export let playing = false;
	export let live = false;
	export let landed = 0;

	/** the pill's door — `open` carries the box a caller may grow into a stage */
	const dispatch = createEventDispatcher();

	/** the box that adopts the one element — hidden for sound, the picture for video */
	let engine = null;
	/** the live road: one context, and when the next frame is due */
	let ctx = null;
	let at = 0;
	/** a measured length priming this strip, so it is asked for once */
	let primed = null;
	/** the last refusal already handed to `on_error` */
	let told = null;
	/** The numbers behind the *dial* — `{peaks, secs}` once `@stores/peaks`
	 *  answers, `null` until (and `null` is a hairline, not a wait: see the
	 *  component's own note, and `@comps/Waveform` for what it draws then). The
	 *  strip's own face is `@comps/SoundPill`'s to ask for: the pill is one
	 *  component, so it fetches its own numbers wherever it is standing. */
	let face = null;
	/** the record `face` was asked for, so a re-render asks nothing twice */
	let face_of = null;

	/** **Which record these bytes are** — the caller's `id` when it has one, the
	 *  URL's when it does not. Identity for every "is this mine?" below, and the
	 *  key the dial's numbers are asked under. */
	$: rid = id || record_id(src);
	/** **The cover** this box draws until the shell's element takes the picture
	 *  (`kind="video"`): the caller's key or whole URL joined to the record —
	 *  and, when the caller had neither, the ladder's own key, so a video is
	 *  never a black box (the owner's report, 2026-11-02). */
	$: still = kind === "video" ? media_url(poster_at(rid, poster)) : "";
	/** Is this strip's item the one the shell holds? **The record is the item**:
	 *  one record has several spellings (a note's rendition, the URI's own
	 *  query, the bare route), so a strip that compared the string drew a sound
	 *  playing from a conversation as paused `0:00` in the record's own viewer.
	 *  A body nothing can name (a `blob:`, a live stream) is still its own item
	 *  by its `src`. */
	$: mine = !!src && (rid ? $sound.id === rid : $sound.src === src);
	/** **The room's reading, while one stands** (`@stores/bar`'s fold, the same
	 *  one rilti's bar draws) — `null` while this hand is the bar. */
	$: strip = strip_of_bar($bar);
	/** **Is this face the bar's record?** — then the room's clock and `playing`
	 *  are this face's, never this element's. **The owner's report** (2026-11-29:
	 *  *"the same smoothness isn't true of the normal bar for music with peaks …
	 *  kurji's inspector for music doesn't follow the position of the screen"*):
	 *  an attach **pauses the palm** (§7.2 — the hand is a remote while it is
	 *  attached), so a viewer or a tile that read `$sound` drew a frozen strip,
	 *  and a paused dial, under a screen that was playing. One fold, one record:
	 *  the bar's. */
	$: room = !!strip && !!rid && String(strip.id) === rid;

	/** **The room's roster, read only where a room is loaded** — see the import.
	 *  A page with no `@stores/screens` boot has no `bar_acts`, and a roster
	 *  nobody subscribed to is a room nobody asked (`@stores/hand`'s wire throws
	 *  where a page pretends, so a player must not pretend). */
	let rows = [];
	let stop_rows = null;
	if (bar_acts) stop_rows = screens$.subscribe((next) => (rows = next ?? []));
	onDestroy(() => stop_rows?.());
	/** **The page's own clock**, for the roster's rows: a row is a *sample* whose
	 *  age becomes an instant here (`cue.js::row_at`), and the seconds between
	 *  rows are this tick's — one second, the house's (`CLOCK_TICK_MS`), so the
	 *  clock and the drawing agree. The face repaints on it only while a screen
	 *  is **playing** the record: a paused row is its own number. */
	let now = Date.now();
	/** **A screen playing this record, and where it is** — `null` when none is:
	 *  then this element is the bar's, exactly as before. */
	$: follow = playing_on(rows, rid, now);
	/** **Is this face following a screen it does not own?** — a screen plays this
	 *  record, this hand is not attached to it (`room` is the bar's own), and **this
	 *  element does not hold the record**. That last question is `mine`'s, and it is
	 *  about the *body*, never about the word: it read `$sound.playing` here, so the
	 *  second after a press the palm was still holding the record and the face had
	 *  already handed itself to a screen's row — a clock seconds away from the one it
	 *  was drawing. The owner, 2026-11-25: *the backtrack also happens when pausing a
	 *  detached screen* — the head fell 2.7 s and came back, then 2.4 s and came back,
	 *  and `@utils/ink` did the rest (it holds a line it may not walk back, so every
	 *  paused sample it is handed is drawn as a scrub, and the next one as a climb).
	 *  **A record the one element holds is this hand's, playing or paused**; a screen's
	 *  row is the face's only when this hand holds nothing at all — which is the
	 *  viewer a page opens cold, the case this rule was written for. */
	$: following = !room && !!follow && !mine;
	$: current = room ? strip.position : following ? follow.position : mine ? $sound.position : 0;
	// A strip wants its length before anyone presses it: the room's own, the
	// current item's, or the one this device measured for that record earlier.
	$: total = room
		? strip.duration || $measured[rid || src] || 0
		: following
			? follow.duration || $measured[rid || src] || 0
			: mine
				? $sound.duration || $measured[rid || src] || 0
				: $measured[rid || src] || 0;
	$: playing = room ? strip.playing : following ? follow.playing : mine ? $sound.playing : false;

	onMount(() => {
		const beat = setInterval(() => {
			// **only a playing room moves between rows** (`expected_at`): a paused
			// row is the second its element stopped at, and ticking it would invent
			// seconds the room has not played
			if (following?.playing) now = Date.now();
		}, CLOCK_TICK_MS);
		return () => clearInterval(beat);
	});

	/** A refusal is the current item's, and it is said once. */
	$: if (mine && $sound.error && $sound.error !== told) {
		told = $sound.error;
		on_error?.(told);
	}
	/** …and it is said on the strip itself: a transport whose body will not
	 *  load must not go on looking like one waiting for a press. The refusal's
	 *  own words are the title, and `unavailable` is the clock's place — the
	 *  answer this view gives where it used to hand the body back to the
	 *  browser's own bar (owner, 2026-10-27: a served page's private embed
	 *  answered `404` and the strip became a native control mid-press).
	 *
	 *  **A refusal is the held element's own** — while the bar is a screen's, this
	 *  element is not what the face is drawing, so its refusal is not this face's
	 *  fact (the screen's row says its own, `@stores/bar::error`) — and neither is
	 *  it while the face follows a screen playing the record (`following`). */
	$: refused = mine && !room && !following ? $sound.error : null;

	/** Adopt the one element while this strip is the one playing; give it back
	 *  when another item takes it. The box stays when the component is destroyed
	 *  by a crossing — the element is the shell's, not the tree's. */
	let hosted = null;
	$: {
		if (engine && mine) {
			if (hosted !== engine) hosted = engine;
			adopt(engine);
		} else if (hosted) {
			unadopt(hosted);
			hosted = null;
		}
	}

	// A strip whose length is the point asks for metadata, once. `preload="none"`
	// is a body nobody may want yet: it is not fetched here.
	$: if (src && src !== primed) {
		primed = src;
		if (preload !== "none") measure(src);
	}

	// **The dial's numbers.** A sound's shape is not part of its body: it is one
	// artifact the door hands out per record (`@stores/peaks`), so a dial asks for
	// it as soon as it is drawn — not when it is played. Only the ring: the strip
	// is a pill, and the pill asks for itself (`@comps/SoundPill`), which is what
	// lets the shell's launcher draw the same face with no player around it.
	$: if (ring_face && rid && rid !== face_of) {
		face_of = rid;
		face = null;
		peaks_of(rid).then((v) => {
			// a later dial for another record already replaced this one
			if (face_of === rid) face = v;
		});
	}
	/** The length the *buckets* were built at: the shape's own timeline, so the
	 *  head and the wave agree even before the element has measured anything. */
	$: wave_secs = face?.secs > 0 ? face.secs : total;
	/** The length the *dial* says, and the payload's when it has none — a tile
	 *  with `preload="none"` still knows how long its sound is. */
	$: length = total > 0 ? total : face?.secs || 0;
	/** A dial cannot say “0:05 / 4:47” by turning, so the ring keeps both — and a
	 *  video's timeline keeps the pair it has always shown.
	 *
	 *  **The spelling is `@utils/media::duration_pretty`'s** — the house's one
	 *  clock, the same one kurji's badge, rilti's rows and `@comps/SoundPill`
	 *  say. This file spelled `m:ss` of its own, and a local clock is a face that
	 *  drifts a second from the row above it. The *second shown* stays floored,
	 *  though: `duration_pretty` rounds, and a strip that read a second ahead is
	 *  a display nobody asked to change — so the floor stays here, at the call
	 *  site, and only the spelling is shared. A length nobody knows, or one the
	 *  clock refuses, is `—:—` and never a `0:00` that reads as "nothing". */
	$: clock_both = refused
		? "unavailable"
		: `${duration_pretty(Math.floor(current)) ?? "0:00"} / ${duration_pretty(Math.floor(length)) ?? "—:—"}`;
	$: ring_face = kind === "audio" && !compact && pose === "ring";
	/** **The name in the wave** (the owner's sketch: the sound's own word, small
	 *  and faint, woven through the shape — not a heading over it). The pill draws
	 *  it (`@comps/SoundPill`); this is only whose name it is. */
	$: under_name = kind === "audio" && !compact ? label || title : "";

	/** The click ends in sound — **or at the screen**, when the face is the bar's
	 *  record or follows one: the bar's presses go through its own acts
	 *  (`@stores/bar::bar_acts`, the three `@stores/screens` spells once,
	 *  installed at boot). **A screen this page does not own is never played
	 *  over**: while following, a press is inert (`following`) — starting the
	 *  palm's element there would be a second sound under the screen's, and the
	 *  face says whose it is (`data-follow-said`). The store already holds the
	 *  bytes, so one `play()` is the whole second step. A browser that refuses is
	 *  a result to read (`on_error`). */
	export async function play() {
		if (!src) return;
		if (room) {
			if (!strip.playing) bar_acts?.toggle();
			return;
		}
		// **a screen is playing it, and this hand is not**: a press here is a
		// second sound under the room's, so it moves nothing
		if (following) return;
		await sound_play({
			id: rid || "",
			src,
			kind,
			title: title || label || name,
			href,
			artist,
			album,
			artwork,
			poster,
			preload,
		});
	}

	export function pause() {
		if (room) {
			if (strip.playing) bar_acts?.toggle();
			return;
		}
		if (following) return;
		if (mine) sound_pause();
	}

	export function toggle() {
		if (room) return bar_acts?.toggle();
		if (following) return;
		if (mine) sound_toggle();
		else play();
	}

	/** One seek: absolute seconds, or a step from where the head is. Clamped
	 *  to the clip when the length is known, free when it is not (a FLAC body
	 *  carries no sample count, so `total` can stay 0). **A face drawing the
	 *  bar's record seeks the bar** (§7.2: attached, a seek is an act at the
	 *  screen; detached, it is the element's) — the same rule the room's pill
	 *  keeps (`@stores/screens::bar_seek`). */
	export function seek(seconds, absolute = true) {
		if (room) return bar_acts?.seek(absolute ? Number(seconds) : current + Number(seconds));
		if (following) return;
		const from = mine ? current : 0;
		sound_seek(absolute ? Number(seconds) : from + Number(seconds), true);
	}

	/**
	 * **A press on the face of a sound this strip does not hold is "play from
	 * here".** A tile's body is `preload="none"` — a note may name a file
	 * nobody asked for — so the shell's element holds nothing to seek: a face
	 * that only scrubbed would be a control that does nothing on every sound
	 * not yet played, which is the dead-and-wordless thing the range input it
	 * replaced used to be (`disabled` in exactly that state). Starting the body
	 * is the same call the play button makes, so it is the same call.
	 *
	 * `started_for` is what keeps a drag from re-pointing the element on every
	 * frame — and it is deliberately **not** the play promise: a body that is
	 * still buffering leaves `e.play()` pending for as long as it likes, and a
	 * seek awaited behind it is a face that does nothing under the finger
	 * (owner, 2026-10-27: *I also can't scrub at all*). The store takes the
	 * `src` synchronously, and a `currentTime` set before metadata lands is the
	 * element's own start position, so the seek goes now.
	 */
	let started_for = null;
	$: if (!src) started_for = null;
	function face_seek(e) {
		const at = Number(e.detail) || 0;
		if (!src) return;
		if (room) {
			bar_acts?.seek(at);
			return;
		}
		// **a screen's record is not this element's to move** (`face_seek` above):
		// a drag while following scrubs nothing rather than starting a local sound
		if (following) return;
		if (!mine && started_for !== src) {
			started_for = src;
			play();
		}
		seek(at, true);
	}

	/** One live frame: mono floats at `rate`. Queued after what is already
	 *  scheduled — the seam between frames is the stage's own, not the
	 *  browser's — and the first call is what opens the context. */
	export function push(samples) {
		const floats = samples?.length ? samples : null;
		if (!floats) return;
		if (!ctx) {
			const Ctor = window.AudioContext || window.webkitAudioContext;
			try {
				ctx = new Ctor({ sampleRate: rate });
			} catch {
				ctx = new Ctor();
			}
			ctx.resume?.();
			at = ctx.currentTime;
		}
		live = true;
		const buf = ctx.createBuffer(1, floats.length, rate);
		buf.copyToChannel(floats, 0);
		const node = ctx.createBufferSource();
		node.buffer = buf;
		node.connect(ctx.destination);
		// **The start the frame got is what the next one queues behind.** The
		// pointer is seeded from the clock when the context opens and only ever
		// advances by a frame's own duration — but the clock keeps running
		// through the quiet between turns, so by the second turn of a
		// conversation `at` is well behind `currentTime`. Clamping without
		// writing back starts *every* frame at "now": an 80 ms frame arriving
		// every ~30 ms piles three copies of the same speech on top of each
		// other, which is heard as the answer doubled. Written back, the
		// pointer heals on the first frame of the turn and the frames queue
		// end-to-end as they do while a context is young.
		const when = Math.max(at, ctx.currentTime);
		node.start(when);
		at = when + buf.duration;
		landed += floats.length * 2;
	}

	/** The stream is over. The context stays open: the frames already scheduled
	 *  are the ones being heard, and `release()` is what closes it. */
	export function end() {
		live = false;
	}

	/** Let go of the live road and the counters. **The current item stops** —
	 *  this is an app letting go of its own result, not a crossing: a crossing
	 *  destroys this view and leaves an *audio* item playing (a video body stops
	 *  with its stage — unless the page is the stage, `stage={false}`). */
	export function release() {
		live = false;
		landed = 0;
		if (ctx) {
			try {
				ctx.close();
			} catch {}
			ctx = null;
			at = 0;
		}
		if (mine) stop_item();
	}

	function stop_item() {
		sound_stop();
	}

	onDestroy(() => {
		// The sound outlives the tree: close the live road and hand the element
		// back, never pause audio. **A video that this view stages is the
		// exception** — a picture needs a stage, and a viewer is the only one it
		// has; leaving it lets the body go rather than playing on behind a blank
		// box. A note's video is not this view's picture (`stage={false}`): the
		// note is the stage, and the sound belongs to the reader, who asked for it
		// to keep playing.
		if (ctx) {
			try {
				ctx.close();
			} catch {}
			ctx = null;
		}
		if (hosted) unadopt(hosted);
		if (mine && $sound.kind === "video" && stage) sound_stop();
	});
</script>

{#if src || live}
	<div
		class="player"
		class:compact
		class:ring={ring_face}
		class:picture={kind === "video"}
		data-play="player"
		data-follow={following ? follow.device : ""}
		aria-label={following ? `${label || "audio"} — playing on ${follow.name}` : label || "audio"}
	>
		<!-- **The cover, until the element has the picture.** A video's box is a
		     picture before it is a transport: the record's poster is what a
		     person sees of it, and the shell's element only enters this box once
		     the body is the one held — so without this a video nobody had pressed
		     was a black rectangle with a play mark. It goes the moment the
		     element is here (the element paints over it, and two boxes in one row
		     would fight for the height). -->
		{#if still && !(mine && $sound.kind === "video")}
			<img
				class="still"
				src={still}
				alt=""
				on:error={(e) => (e.currentTarget.hidden = true)}
			/>
		{/if}
		<!-- The element is the engine, not the chrome: the store owns it, and
		     this box only adopts it for as long as this strip's item is the one
		     held. Sound is invisible; a picture (`kind="video"`) fills it. -->
		<div
			class="engine"
			class:picture={mine && $sound.kind === "video"}
			bind:this={engine}
		></div>
		<!-- One wrapper so a video's picture can take a row of its own: for sound
		     the wrapper is `display: contents` and the row is the `.player` one. -->
		<div class="controls">
		{#if live}
			<span class="live" data-play="live"><i aria-hidden="true"></i>heard {Math.round(landed / 2 / rate)} s</span>
		{/if}
		{#if src}
			{#if ring_face}
				<!-- **The viewer's face**: the same buckets round a dial, and the
				     transport in its hollow — play, the two clocks and the download
				     are the *drawing's* guests, not a row beside it. It leaves as ink
				     (`@utils/dip`): Svelte 4 cannot outro a component, so the box that
				     holds the dial plays the out. -->
				<div class="wavebox ringbox" out:dip>
					<Waveform
						pose="ring"
						peaks={face?.peaks ?? null}
						secs={wave_secs}
						position={current}
						{playing}
						on:seek={face_seek}
					>
						<div slot="centre" class="ring-transport">
							<button
								class="go"
								type="button"
								on:click={toggle}
								aria-label={playing ? "pause" : "play"}
								title={following ? `on ${follow.name}` : playing ? "pause" : "play"}
							>
								{#if playing}<span class="pause" aria-hidden="true"></span>{:else}<span class="play" aria-hidden="true"></span>{/if}
							</button>
							<span class="clock" class:refused data-play="clock"
								title={refused?.message ?? (following ? `playing on ${follow.name}` : "")}
								>{clock_both}</span
							>
							<!-- **Whose record this is** — a screen's, not this page's: the
							     face says *where* as well as *what* (the owner's *"here is where
							     it is"*), and the press above is inert rather than a second
							     sound under the room's. -->
							{#if following}<span class="where" data-follow-said>on {follow.name}</span>{/if}
						</div>
					</Waveform>
				</div>
			{:else if kind === "audio" && !compact}
				<!-- **The strip is the pill** (`@comps/SoundPill`): play, the sound
				     seamless beside it, the clock at its right, and the name *in the
				     wave* — one component with the shell's launcher, which carries the
				     same pill while a sound is held. A press anywhere but the wave and
				     the play button is the door into the record. -->
				<SoundPill
					{src}
					{id}
					{playing}
					position={current}
					length={total}
					under={under_name}
					place={following ? follow.name : ""}
					{refused}
					{open}
					{name}
					scale={scale}
					on:toggle={toggle}
					on:seek={face_seek}
					on:open={(e) => dispatch("open",e.detail)}
				/>
			{:else}
				<!-- a compact tile is transport only; a video's face is its picture,
				     so its timeline is still a range (there is no second shape of a
				     film to draw) -->
				<button
					class="go"
					type="button"
					on:click={toggle}
					aria-label={playing ? "pause" : "play"}
					title={playing ? "pause" : "play"}
				>
					{#if playing}<span class="pause" aria-hidden="true"></span>{:else}<span class="play" aria-hidden="true"></span>{/if}
				</button>
				{#if !compact}
					<input
						class="strip"
						type="range"
						min="0"
						max={total || 0}
						step="0.01"
						value={current}
						disabled={total <= 0}
						aria-label="seek"
						on:input={(e) => seek(e.currentTarget.value, true)}
					/>
					<span class="clock" class:refused data-play="clock" title={refused?.message ?? ""}
						>{clock_both}</span
					>
				{/if}
			{/if}
		{/if}
		</div>
	</div>
{/if}

<!-- The element is the engine, not the chrome: the store owns it, and the box
     above only adopts it for as long as this strip's item is the one held. -->

<style>
	.player {
		display: flex;
		align-items: center;
		gap: 0.5em;
		min-height: 2.2em;
	}
	.controls {
		display: contents;
	}
	.player.picture .controls {
		display: flex;
		align-items: center;
		gap: 0.5em;
		min-width: 0;
	}
	.go {
		flex: 0 0 auto;
		width: 2em;
		height: 2em;
		display: grid;
		place-items: center;
		padding: 0;
		border-radius: 50%;
	}
	/* **A glyph, not a button-shaped button.** The sketch's transport is a bare
	   ▷ on the pill's ink and a ▷ in the dial's hollow: a filled circle inside a
	   capsule is a second shape competing with the one that means something.
	   The box stays (a thumb needs a target, a keyboard a focus ring), it just
	   stops being *drawn*. */
	.ring .go {
		/* **The hollow is the control's own room** (owner, 2026-11-01: the play
		   button in the circle should be bigger): the dial's middle is where a thumb
		   goes on a stage, so the target is the space it has — not a pill-sized
		   glyph floating in it. */
		width: 3em;
		height: 3em;
		border: 0;
		background: none;
		color: inherit;
	}
	.ring .go:focus-visible {
		outline: 2px solid currentColor;
		outline-offset: 1px;
	}
	/* **The wave is the row's elastic part.** A tile hands the player its whole
	   cell (`width/height: 100%` from the caller) and the pill stays a pill in
	   the middle of it — the shape is the drawing's, never the cell's. */
	.wavebox {
		flex: 1 1 auto;
		min-width: 0;
		display: flex;
	}
	/* **The dial is a dial, not a poster.** The stage hands this box its whole
	   cell; the face inside is the largest *square* that fits — capped, because a
	   716px-tall ring on a phone is a wall, not a transport, and the sketch's
	   circle is a thing you can see all of at once. The transport rides in the
	   hollow (`@comps/Waveform`'s `centre`). */
	.player.ring {
		display: grid;
		place-items: center;
		min-height: 0;
	}
	.player.ring .ringbox {
		width: min(100%, 21rem);
		aspect-ratio: 1;
		min-width: 0;
		min-height: 0;
		justify-content: center;
	}
	.ring-transport {
		display: grid;
		justify-items: center;
		gap: 0.15em;
	}
	/* The pair in the hollow is a *fact*, not a control: small, and the numbers
	   do not shift as they tick. */
	.ring .clock {
		font-size: 0.72em;
		opacity: 0.7;
	}
	/* **Whose record it is** — the screen's name under the pair, in the hollow's
	   own ink: the one word a face following a room it does not own owes a person
	   (`data-follow-said`, `@stores/bar::playing_on`). It is drawn only in that
	   state, so every other face of this dial is the shape it was. */
	.ring .where {
		max-width: 8em;
		font-size: 0.62em;
		opacity: 0.6;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	/* **No save of its own, by design** (owner, 2026-11-01): the viewer never
	   offered the body as a download — the workbench does — so the player's
	   chrome is the sketch's three things and nothing beside them. A note's
	   inline sound is the one place a body has no other door, and that chip lives
	   in `@comps/SoundPill`. */
	/* the two glyphs, drawn rather than typed: one ink, no font to drift */	.play {
		width: 0;
		height: 0;
		border-left: 0.62em solid currentColor;
		border-top: 0.4em solid transparent;
		border-bottom: 0.4em solid transparent;
		margin-left: 0.15em;
	}
	/* the dial's hollow has the room, and the sketch's triangle is the only
	   thing in it — so it is the size the shape can carry, not a button's */
	.ring .play {
		border-left-width: 1.6em;
		border-top-width: 1.05em;
		border-bottom-width: 1.05em;
	}
	.ring .pause {
		width: 1.45em;
		height: 1.8em;
		border-left-width: 0.5em;
		border-right-width: 0.5em;
	}
	.pause {
		width: 0.55em;
		height: 0.7em;
		border-left: 0.2em solid currentColor;
		border-right: 0.2em solid currentColor;
	}
	/* **The bar is ours, not the browser's.** A range input's own chrome is a
	   grey puck on a line you cannot see, which is what it looks like the moment
	   a dark island (tavla's band) inherits it — so the track and the thumb are
	   drawn here, in the element's own ink: a hairline, and a small round thumb.
	   Both engines need their own pseudo-elements; `appearance: none` on the
	   input is what lets them be styled at all. */
	.strip {
		flex: 1 1 auto;
		min-width: 0;
		width: auto;
		display: block;
		height: 0.9em;
		margin: 0;
		appearance: none;
		-webkit-appearance: none;
		background: transparent;
		cursor: pointer;
	}
	.strip::-moz-range-track {
		height: 2px;
		border-radius: 1px;
		background: var(--line, var(--border, #6b7c8c));
	}
	.strip::-moz-range-thumb {
		width: 0.7em;
		height: 0.7em;
		border: none;
		border-radius: 50%;
		background: currentColor;
	}
	.strip::-webkit-slider-runnable-track {
		height: 2px;
		border-radius: 1px;
		background: var(--line, var(--border, #6b7c8c));
	}
	.strip::-webkit-slider-thumb {
		-webkit-appearance: none;
		appearance: none;
		width: 0.7em;
		height: 0.7em;
		/* centred on the 2px track: (2px − 0.7em) / 2 */
		margin-top: -0.35em;
		border: none;
		border-radius: 50%;
		background: currentColor;
	}
	.strip:disabled {
		cursor: default;
		opacity: 0.45;
	}
	.clock {
		flex: 0 0 auto;
		font-size: 0.85em;
		opacity: 0.7;
		font-variant-numeric: tabular-nums;
	}
	/* A refusal is a word, not a number, and it is the one thing on the strip
	   that is not a measurement — so it leans and it does not pretend to a
	   clock (`unavailable`, above). */
	.clock.refused {
		font-style: italic;
		font-variant-numeric: normal;
	}
	/* The download is the *one* thing beyond the sketch's three, and it is here
	   because a sound with no door (a note's inline embed) has no other way to
	   fetch its body — a note cannot open a viewer. Kept quiet and small so the
	   pill still reads as `▶ 〰 3:20` over its name. */
	/* …and the strip pose's own save is gone with the dial's (see the note
	   above): `@comps/SoundPill` is where a sound's chip lives. */
	.live {
		display: inline-flex;
		align-items: center;
		gap: 0.35em;
		font-size: 0.85em;
		opacity: 0.8;
	}
	/* water.css's 6px button margin is a stacked form's rhythm; the transport
	   is one row, so its button centres on the strip. */
	button {
		margin: 0;
	}
	.live i {
		width: 0.5em;
		height: 0.5em;
		border-radius: 50%;
		background: var(--tone-ok, #2a8);
	}
	/* compact is an island's tile: one row, no strip, and a smaller circle */
	.compact .go {
		width: 1.7em;
		height: 1.7em;
	}
	.engine {
		display: none;
	}
	/* **The cover** (`kind="video"`): the record's poster still, until the
	   shell's element has the picture. A note lays a video out by the page, so
	   the still is what gives the box its height — the element fills whatever it
	   is given once it is here. */
	.still {
		display: block;
		width: 100%;
		height: auto;
		min-height: 0;
		object-fit: contain;
		background: #000;
		border-radius: 0.4em;
	}
	/* A video body: the picture takes the box, the transport is the row under
	   it. The height is the caller's (a modal caps it), and the picture fills
	   whatever it is given without ever cropping. */
	.player.picture {
		display: grid;
		grid-template-rows: minmax(0, 1fr) auto;
		gap: 0.4em;
	}
	.engine.picture {
		display: block;
		width: 100%;
		height: 100%;
		min-height: 0;
	}
	.engine :global(video) {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: contain;
		background: #000;
	}
</style>
