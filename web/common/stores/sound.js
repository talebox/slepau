/**
 * **The sound** — one media element, owned by the shell, for the whole session.
 *
 * Before this, every player minted its own `<audio>`/`<video>` and kept its own
 * clock: `@comps/Player.svelte`, kurji's room player, `Attic.svelte`'s bare
 * `<audio controls>`, the play room's hidden audition. An island is a Svelte
 * root that is destroyed when you leave it (`@stores/islands`' `show()`), so
 * the element went with the tree and the sound stopped mid-sentence. The shell
 * is mounted once (`Shell.svelte`), which makes it the only place an element
 * can live and outlast a crossing.
 *
 * So this file owns exactly one detached `<video>` — `playsInline`, because a
 * phone must not take it into its own player — and a single state:
 *
 *     {id, src, kind, title, href, playing, position, duration, waiting, error}
 *
 * `id` is the **record** (`@utils/record::record_id`) and `src` is only which
 * spelling of it was asked for: one record has several (a note's rendition, a
 * viewer's own query, the bare route), and every view that decides "is this
 * mine?" compares the id. Two spellings of one record are one item — the
 * element keeps the body and the clock it already has.
 *
 * A `<video>` plays an audio-only body perfectly well, so **one element serves
 * both kinds** and only the chrome differs (`@comps/Player.svelte` for the
 * audio transport, `apps/kurji/Player.svelte` for the picture). The element is
 * the engine, not a view: it is detached until a view **adopts** it (a video
 * stage), and it is never paused by leaving an island.
 *
 * **A hidden page is the device's call, not the crossing's.** Leaving an
 * island keeps the sound; leaving the *page* — a tab switched away from, an
 * app put in the background — is governed by `@stores/background`, the
 * account page's switch, **on unless this device says no**. Where it says no
 * the element pauses on the way out: the position and the held item stay (the
 * pill is still that record, so one tap resumes), and nothing resumes on the
 * way back — a pause is an interruption the person owns, and restarting the
 * sound by itself is a surprise in a room. The rule is the element's, so a
 * video stage is governed exactly as an audio one is.
 *
 * **The bed never overlaps itself**: this is one element, and `play()`
 * replaces whatever it held. It is not the page's only sound, though — the stage
 * has **two channels** (`docs/vidni.md` §7.3): this is the **bed's** element,
 * and the presentation mints its own (`@stores/screens`'s `picture_element`,
 * `data-vidni-video`). Only one of the two may own the room: a presented film
 * pauses the bed, and the bed is not resumed under a film's tail. What this
 * file does not do is police the other door: a note's strip (`Player`,
 * `@utils/media_html`) calls `play()` without asking the stage, so the bed can
 * be started while a film is presented — and **neither this file nor
 * `@stores/screens` tells `navigator.mediaSession` about the film**, so while a
 * film owns the screen the OS card still names the paused bed. A live
 * `AudioContext` stream (the play room's frames) is not an element and is not
 * this file's; the room pauses this store when its own audition starts
 * (`apps/play/Audio`).
 *
 * The OS half is `navigator.mediaSession`: metadata, a throttled position, and
 * the five transport actions. In a browser that *is* the notification; in the
 * app's Android WebView Chromium has no media-session surface at all, so the
 * same words are carried to the phone's own card (`@stores/bridge`'s
 * `now_playing`/`on_media`, `NowPlaying.kt`) — and the phone's keys come back
 * onto the very same handler table. The in-app half is **the pill**
 * (`@comps/SoundPill`) wherever a sound is drawn — a chat's strip, the shell's
 * launcher under the identity card (`Shell.svelte`), and home's own strips,
 * under the identity strip (`Home.svelte`) — plus the serration's swell along
 * the top edge (`@comps/Serration`), which is how every door says a sound is
 * playing (`docs/ui/chrome.md`, "The sound, once").
 *
 * The API is small on purpose:
 *
 *     play(item)   replace whatever played, and start this — `{src, id?, kind,
 *                  title, href?, poster?, artist?, artwork?, preload?}`. `id`
 *                  is the record when the caller has it; absent, it is read off
 *                  the src. A new item **unmutes**: mute is this device's word
 *                  about the thing held, never a trap a later sound falls into
 *                  silently (nothing in the shell draws a mute control except
 *                  kurji's video chrome).
 *     toggle()     play/pause the current item
 *     pause()
 *     seek(seconds)  absolute, clamped to the item when its length is known
 *     stop()       pause and forget (an app letting go of its own result)
 *     retire(ms)   let a finished item go after `ms`; any press cancels it
 *     adopt(node)  put the element in a view's box; `release(node)` takes it out
 *     measure(src)  load metadata for a length a strip wants before a play
 *     set_volume(v) / toggle_mute()
 */
import { get, writable } from "svelte/store";
import { record_id } from "../utils/record.js";
import { poster_at } from "../utils/media.js";
// **The element's spelling, not the item's** (`@utils/origin::media_url`): the
// one `<video>` is where every sound and every picture's *body* is fetched, so
// the loopback origin belongs here and nowhere else in this file — the store's
// own `src` stays the door path, because that is the item's identity
// (`record_id`, the retry's `load_src`) and a mapped URL would be a second
// spelling of one record.
import { media_url } from "../utils/origin.js";
import { background$ } from "./background.js";
import { now_playing, now_playing_clear, on_media } from "./bridge.ts";

/** Nothing playing. `id` — the *record*, when the src names one — is the
 *  identity of the item: one record has several URL spellings (a bare route, a
 *  rendition's query, an absolute URL), and a view asking "is this mine?" has
 *  to compare the record, never the string. `src` is only which *bytes* were
 *  asked for. */
export const EMPTY = {
	id: "",
	src: "",
	kind: "",
	title: "",
	href: null,
	playing: false,
	position: 0,
	duration: 0,
	waiting: false,
	volume: 1,
	muted: false,
	error: null,
	/** did the body play out? the element's own word (`ended` below), which
	 *  `queue.js::finished` reads instead of guessing from the clock */
	ended: false,
};

/** The one state every view reads. */
export const sound = writable(EMPTY);

/**
 * Lengths this device has measured, by **record** (`record_id(src)`, or the
 * `src` itself for a body nothing can name: a `blob:`, a stream) — a strip
 * wants its `0:12` before anyone presses it, and one element can only hold one
 * body at a time. Keyed by record and not by URL so a strip does not re-measure
 * the same bytes under a spelling another view happened to use. A measurement
 * is not playback: it is the element's metadata and nothing else
 * (`preload="metadata"`). It is never household state.
 */
export const measured = writable({});

/** The key a body's length is remembered under — the record when the src names
 *  one, the whole src when it does not. */
const key_of = (src) => record_id(src) || String(src ?? "");

let el = null;
/**
 * **Where the one element lives when no view holds it.** A media element that
 * is *out of the document* is **paused by the browser** at the next stable
 * state (HTML, the media element's own removal step) — so handing it back to
 * nobody, which is what a view's unmount does, used to silence the sound the
 * whole store exists to keep. The roost is a hidden box that stays in the
 * document for exactly that reason: `adopt()` moves the element into a view,
 * and `release()` moves it back here instead of letting it go.
 */
let roost_el = null;
function roost() {
	if (roost_el) return roost_el;
	roost_el = document.createElement("div");
	roost_el.setAttribute("data-sound-roost", "");
	roost_el.setAttribute("aria-hidden", "true");
	roost_el.style.cssText =
		"position:fixed;left:-9999px;top:0;width:1px;height:1px;overflow:hidden;pointer-events:none";
	(document.body ?? document.documentElement)?.appendChild(roost_el);
	return roost_el;
}
/** what the element was last pointed at — not necessarily the current item */
let load_src = "";
/** a measure overtaken by a play/stop throws its late answer away */
let gen = 0;
/** one measure at a time: they share the single element */
let queue = Promise.resolve();
/** mediaSession's position writes are throttled to about once a second */
let last_position = 0;

const finite = (n) => Number.isFinite(n) && n > 0;

/** write a patch into the one state */
function set(patch) {
	sound.update((s) => ({ ...s, ...patch }));
}

/** the refusal shape every player already speaks (`@utils/network`'s words) */
function refuse(code, message) {
	set({ error: { status: 0, code, message } });
}

/** **The element's own refusal, in the element's own words** — one spelling, for
 *  the `error` event and for a `play()` that rejected because of it. An element
 *  that carries an `error` has a load failure (a `404` body, a codec this
 *  browser lacks, a truncated file), and calling that an *autoplay* refusal
 *  invents a cause: the browser's play policy is about a gesture, not bytes. */
function refuse_element(e) {
	refuse("media", `${load_src} — ${e.error?.message || "the element would not play it"}`);
	// A body that will not load is not a sound: the phone's card goes too.
	now_playing_clear();
}

/** The element, born on first use. Detached: a view adopts it when it has a
 *  picture to show, and audio plays from nowhere just as well. */
function element() {
	if (el) return el;
	el = document.createElement("video");
	el.playsInline = true;
	el.setAttribute("playsinline", "");
	el.setAttribute("webkit-playsinline", "");
	el.preload = "metadata";
	el.className = "sound";
	el.setAttribute("data-sound", "");
	// In the document from the first breath, and back here whenever a view lets
	// go (`roost`): an element nobody holds must still *be* somewhere.
	roost().appendChild(el);

	el.addEventListener("play", () => {
		set({ playing: true, waiting: false });
		// The phone's own card says the same thing (`@stores/bridge`'s
		// `now_playing`): one sound, two surfaces, and neither can drift.
		media_update();
	});
	el.addEventListener("pause", () => {
		set({ playing: false, waiting: false, position: el.currentTime });
		media_update();
	});
	el.addEventListener("ended", () => {
		set({ playing: false, waiting: false, position: el.duration || 0, ended: true });
		// Played to its end is *over*: the card comes down with the sound
		// (`NowPlaying.kt`'s `clear`), the way `stop()` takes it down.
		now_playing_clear();
	});
	el.addEventListener("waiting", () => set({ waiting: true }));
	el.addEventListener("playing", () => set({ waiting: false }));
	el.addEventListener("canplay", () => set({ waiting: false }));
	el.addEventListener("timeupdate", () => {
		set({ position: el.currentTime });
		session_position();
		// The tick is also the re-read of `document.hidden` (`gate` below): it
		// only fires while the element is playing, so it costs nothing when the
		// page is idle, and it is what catches a hide whose event never came.
		gate();
	});
	el.addEventListener("seeked", () => set({ position: el.currentTime }));
	el.addEventListener("volumechange", () =>
		set({ volume: el.volume, muted: !!el.muted }),
	);
	el.addEventListener("loadedmetadata", () => {
		const length = finite(el.duration) ? el.duration : 0;
		if (load_src) remember(load_src, length);
		if (get(sound).src === load_src) set({ duration: length });
		session_position();
		// The length is the card's scrubber: said now, not at the next tick — a
		// sound paused before its first second would otherwise have no length at
		// all.
		media_update();
	});
	el.addEventListener("error", () => {
		// Clearing the src is the store's own doing, not a refusal.
		if (!get(sound).src || !el.error) return;
		refuse_element(el);
	});

	session_wire();
	// …and the phone's own transport onto the very same table
	media_wire();
	// The hide itself, for the engines that do report it: an event is a pause
	// within a frame rather than at the next tick.
	globalThis.document?.addEventListener?.("visibilitychange", gate);
	return el;
}

/**
 * **May the sound keep going now that this page is in the background?**
 *
 * `@stores/background` is this device's wish, and it is **on** unless the
 * person turned it off. Where it is off and `document.hidden` is true while
 * the element plays, the element pauses — the item and its position stay, so
 * the pill is still that record and one tap resumes it. **Nothing resumes on
 * the way back**: a pause is an interruption the person owns, and a sound
 * coming back by itself is a surprise in a room. This is the element's rule,
 * so a video stage follows it too.
 *
 * **`document.hidden` is read, never latched.** Android's WebView drops
 * visibility events in both directions (`Chrome.svelte`, `Machine.svelte`,
 * `Gears.svelte` all note it), so the event above is only the fast path: the
 * state is asked again on the element's own `timeupdate` — which
 * only ticks while playing, so nothing runs on a quiet page — and a hide that
 * never announced itself is caught there. Because the value is read rather
 * than remembered, a dropped *visible-again* event cannot strand the element
 * believing it is hidden either.
 */
function gate() {
	if (!el || el.paused || get(background$)) return;
	if (globalThis.document?.hidden !== true) return;
	el.pause();
}

/** Remember a measured length once (a second measurement of the same body
 *  says nothing new). */
function remember(src, length) {
	if (!src || !finite(length)) return;
	const key = key_of(src);
	measured.update((m) => (m[key] === length ? m : { ...m, [key]: length }));
}

// ── the OS's half ──────────────────────────────────────────────────────
/** **The transport's five keys, written once.** `navigator.mediaSession` is the
 *  browser's version of this and the app's Android notification is the phone's
 *  (`@stores/bridge`'s `on_media`), and both must press the *same* table: two
 *  transports that seeked their own way would be two players by the end of the
 *  week. The details are the session's own shape (`seekOffset`, `seekTime`);
 *  the shell sends `{action, position}`, which the two `??`s below read. */
function handlers() {
	return {
		play: () => resume(),
		pause: () => pause(),
		seekbackward: (d) => back(d?.seekOffset || 10),
		seekforward: (d) => forward(d?.seekOffset || 10),
		seekto: (d) => {
			const to = d?.seekTime ?? d?.position ?? 0;
			if (d?.fastSeek && el?.fastSeek) el.fastSeek(to);
			else seek(to, true);
		},
	};
}

/** One set of handlers for the session; `navigator.mediaSession` is the phone's
 *  lock screen and the desktop's media key target. Guarded everywhere: a
 *  sandboxed frame may have no session at all. */
function session_wire() {
	const session = globalThis.navigator?.mediaSession;
	if (!session) return;
	for (const [action, fn] of Object.entries(handlers())) {
		try {
			session.setActionHandler(action, fn);
		} catch {
			/* an action this engine does not know */
		}
	}
}

/** **The phone's own transport, pressed on that same table.** A shell's media
 *  notification (`NowPlaying.kt`) sends the session's five words back over
 *  `talebox://media`; a plain browser hears nothing at all (`on_media` is a
 *  no-op where no shell hosts the page). */
function media_wire() {
	on_media((cmd) => {
		const table = handlers();
		const action = typeof cmd === "string" ? cmd : cmd?.action;
		if (typeof action !== "string") return;
		if (!Object.prototype.hasOwnProperty.call(table, action)) return;
		table[action](cmd);
	});
}

/** **The sound as the phone's media card draws it** (`@stores/bridge`'s
 *  `NowPlaying`): the item's own words, the element's clock, and `playing` read
 *  off the element — it is the one thing that knows, since a `play()` promise
 *  may still be in flight. */
function media_state() {
	const s = get(sound);
	return {
		key: s.id || s.src,
		title: s.title || "",
		artist: s.artist || "",
		album: s.album || "",
		artwork: s.artwork || "",
		playing: !!el && !el.paused,
		position: el ? el.currentTime : s.position,
		duration: el && finite(el.duration) ? el.duration : 0,
	};
}

/** Tell the shell what the one sound is now. Nothing held is nothing to draw:
 *  `clear` rather than a card about silence. */
function media_update() {
	if (!get(sound).src) return now_playing_clear();
	now_playing(media_state());
}

function session_metadata(item) {
	const session = globalThis.navigator?.mediaSession;
	if (!session || typeof MediaMetadata === "undefined") return;
	// The OS fetches this one, on its own clock and over its own socket — which
	// makes it the kind of URL the loopback origin exists for (`media_url`): a
	// lock screen's cover is a body, and the scheme door would hand the whole
	// of it over in one buffer.
	const artwork = item.artwork ? [{ src: media_url(item.artwork) }] : [];
	try {
		session.metadata = new MediaMetadata({
			title: item.title || "",
			artist: item.artist || "",
			album: item.album || "",
			artwork,
		});
	} catch {
		/* metadata is a convenience; the transport still works */
	}
}

/** About once a second, and only with a length to speak of — `setPositionState`
 *  throws on `duration: 0`, so a live/unknown body simply says nothing. **The
 *  one throttle is also the notification's**: its position tick is this tick,
 *  never a second timer. */
function session_position() {
	if (!el || !finite(el.duration)) return;
	const now = Date.now();
	if (now - last_position < 1000) return;
	last_position = now;
	media_update();
	const session = globalThis.navigator?.mediaSession;
	if (!session) return;
	try {
		session.setPositionState({
			duration: el.duration,
			position: Math.min(Math.max(el.currentTime, 0), el.duration),
			playbackRate: el.playbackRate,
		});
	} catch {
		/* the engine refused the state; not a reason to stop the sound */
	}
}

// ── playback ──────────────────────────────────────────────────────────
/**
 * **Ask a body from the top** — the one spelling of it, and the reason it is a
 * function: re-assigning a `src` the element already holds is not a re-ask
 * browsers agree on, and an element that carries an `error` has given up on
 * that URL altogether. `load()` is the element's own way of starting resource
 * selection over, so a retry is that — not a second `play()` offered a src that
 * already failed.
 */
function re_ask(src, item) {
	const e = element();
	const same = load_src === src;
	load_src = src;
	// the old refusal was about the old ask; the new one will say its own word
	set({ error: null });
	if (item) {
		e.preload = item.preload;
		// The cover is fetched by the element too, so it wears the same origin
		// the body does (`media_url` — idempotent, so a caller that already
		// mapped its poster is left alone).
		e.poster = media_url(item.poster || "");
	}
	if (same) {
		try {
			e.load();
		} catch {
			/* nothing loaded to unload */
		}
	} else {
		// **The body is asked over the loopback origin** (`@utils/origin`): the
		// webview's scheme door buffers a whole file and caps a range at 4 MiB,
		// which is why a sound could not be scrubbed and a video could not seek.
		// Everything upstream of this line stays on the door path.
		e.src = media_url(src);
	}
	return e;
}

/** **Ask the held body again** — a tile's retry, for the kinds whose bytes are
 *  this one element (`apps/kurji/Media.svelte`). A view calling it is saying
 *  "the same item, fetched again": the item is not replaced, so the clock and
 *  the title stay, and the refusal goes with the ask that produced it. */
export function reload() {
	const s = get(sound);
	if (!el || !s.src) return;
	re_ask(s.src);
}

/**
 * **Where a hand's own play rides while a screen is attached** (§7.2) — the seam
 * `@stores/queue` already keeps for a list (`route_music`): `@stores/screens`
 * installs the cast once at boot, and this file stays importable without it (a
 * cycle would be two stores each waiting on the other's top level). The answer
 * is **"taken"**: `true` means the intent is the screen's, so the palm's element
 * is never pointed at it.
 */
let ride_to_screen = null;
export const route_sound = (send) => {
	return (ride_to_screen = send);
};

/** Replace whatever was playing and start this item. **One sound at a time
 *  is structural**: `play()` is the only door, and it owns the one element.
 *
 *  **The identity is the record, not the URL.** `id` is the caller's own answer
 *  when it has one, or `record_id(src)`'s — and when it is the record already
 *  held, this is the *same item*, whichever spelling the caller has: the
 *  element keeps the body it loaded and its clock, and no `src` is written
 *  (that would restart it from zero, and replace the rendition a note started
 *  with the bare route a viewer asks for). The URL only matters for the first
 *  load of a record.
 *
 *  **A picture wears its cover composed** (`@utils/media::poster_at`): a
 *  caller hands a key (the facts door's, a ladder rung) or a whole URL (the
 *  twins' markup), and a caller that has only an id gets the ladder's own —
 *  never a bare key on the element, which resolves as a relative path and is
 *  no cover at all. An audio has no picture to wear one: its image is
 *  `artwork`, the OS's. */
export async function play(item = {}) {
	if (!item.src) return;
	const id = item.id || record_id(item.src) || "";
	const kind = item.kind || "audio";
	// **While a screen is attached the hand's music is the screen's** (§7.2): a
	// lone record's play is a `play` act at that device — the same door a list's
	// start takes through `@stores/queue::begin_at` — and nothing starts in the
	// palm. A page with no screen attached answers `false` and plays here.
	if (ride_to_screen?.({ id, kind, title: item.title || "", src: item.src })) return;
	const next = {
		kind,
		title: item.title || "",
		href: item.href ?? null,
		poster: kind === "video" ? poster_at(id, item.poster) : "",
		artist: item.artist || "",
		album: item.album || "",
		artwork: item.artwork ?? null,
		preload: item.preload ?? "auto",
	};
	const e = element();
	// **This call's own generation.** `play()` is one element, so every call
	// supersedes the one before it: an answer that arrives after another ask is
	// about a body nobody is holding any more, and `refuse_play` below keeps a
	// refusal for the ask that got it (a re-pointed element rejects the older
	// call with `AbortError` and no `e.error` — the *autoplay* branch would then
	// paint "the browser would not start it" over the record that is playing).
	const g = ++gen;
	// a person pressing play cancels any retirement (`retire`)
	retire(0);
	const current = get(sound);
	// A body nothing can name (`blob:`, a live stream) is still an item by its
	// src; anything a record names is that record, however it is spelled.
	const same = id ? current.id === id : current.src === item.src;
	if (!same) {
		// A new record: the element is pointed at this caller's spelling.
		re_ask(item.src, next);
		// **A new item plays out loud.** Mute is a device preference about the
		// thing held, never a trap: a session muted on one video used to silence
		// every later voice note, and neither the strip nor the pill draws a mute
		// to undo it with. The transport still honours a mute (`toggle`/`resume`);
		// a *new* thing starts clean, and the state is told what the element did.
		e.muted = false;
		// Unmuting into a silent slider would be the same bug from the other side.
		if (e.volume === 0) e.volume = get(sound).volume || 0.6;
		sound.set({
			...EMPTY,
			...next,
			id,
			src: item.src,
			duration: get(measured)[id || key_of(item.src)] ?? 0,
			volume: e.volume,
			muted: false,
		});
	} else {
		// **The same record again: adopt the clock, never re-point.** The element
		// already holds a body for this record — whichever spelling started it —
		// so the bytes, the rendition, `currentTime` and the refusal's absence all
		// stay; only the presentation (a viewer's title, its record link) is
		// refreshed. `kind` stays the loaded body's: it says which face the chrome
		// must draw, and the bytes did not change.
		//
		// A body this element already refused is *not* "the same body again": it
		// gave up on that URL, so the ask starts over (`re_ask` — `load()`, never a
		// re-point). Without that, `play()` is offered a src the element will
		// reject, and the refusal below would blame the browser's play policy for
		// a decode or an HTTP failure.
		if (current.error) re_ask(load_src || current.src, next);
		set({ ...next, kind: current.kind, src: current.src, id, error: null, ended: false });
	}
	session_metadata({ ...next, position: undefined });
	// The card's own words change here too (a new title, or the same record
	// under another one); its `playing` follows the element's events.
	media_update();
	try {
		await e.play();
	} catch (err) {
		// Only this ask's refusal: one that arrives after another ask is the
		// interruption the other ask caused.
		if (g === gen) refuse_play(e, err);
	}
}

/** **Why a `play()` did not start** — the element's own error when it has one
 *  (a decode or an HTTP failure is about the body, not about a gesture), and
 *  the browser's play policy only when it does not. */
function refuse_play(e, err) {
	// **An interrupted ask is not a refusal.** A `src` that replaces the one a
	// pending `play()` was waiting on rejects that call with `AbortError` and
	// leaves `e.error` null — the gesture was fine, the answer is just about a
	// body this element no longer holds, so blaming the play policy would be a
	// lie about a record that is playing.
	if (err?.name === "AbortError") return;
	if (e.error) return refuse_element(e);
	refuse(
		"autoplay",
		`${err?.name ?? "the browser"} would not start playback — ${err?.message ?? "no reason given"}`,
	);
}

/** Play/pause the current item — the transport's one tap. */
export function toggle() {
	if (get(sound).playing) pause();
	else resume();
}

/** Start what is already loaded (the current item) — and **pressing play again
 *  is asking again**: an element that carries an `error` would reject at once,
 *  so the body is re-pointed first (`re_ask`) and the refusal it gave is not
 *  reported as a gesture the browser declined. */
export async function resume() {
	const s = get(sound);
	if (!s.src) return;
	const e = element();
	// Asking again is a new ask: this answer is the wanted one, and an older
	// `play()` this call interrupted says nothing (see `play`).
	const g = ++gen;
	retire(0);
	set({ ended: false });
	if (e.error) re_ask(s.src);
	try {
		await e.play();
	} catch (err) {
		if (g === gen) refuse_play(e, err);
	}
}

export function pause() {
	if (!el) return;
	el.pause();
}

/** Absolute seconds, clamped to the item when its length is known; a step
 *  (`absolute = false`) is from the head. */
export function seek(seconds, absolute = true) {
	if (!el || !get(sound).src) return;
	const s = get(sound);
	const top = finite(s.duration) ? s.duration : el.duration || 0;
	const want = absolute ? Number(seconds) : el.currentTime + Number(seconds);
	const to = Math.max(0, top > 0 ? Math.min(want, top) : want);
	el.currentTime = to;
	// A body put somewhere by hand is not a body that played out (`ended`), and
	// a person moving the clock is a person wanting the sound.
	set({ position: to, ended: false });
	retire(0);
	session_position();
}

/** **The two steps, written once.** The media session's table (a phone's card,
 *  `NowPlaying.kt`'s rewind/forward, a browser's media keys) and the screen's
 *  own room-sized transport press these — ±10 s by default — so a screen cannot
 *  seek its own way from the phone that sent it the sound. */
export const back = (seconds = 10) => seek(-Math.abs(Number(seconds) || 10), false);
export const forward = (seconds = 10) => seek(Math.abs(Number(seconds) || 10), false);

/** **A finished item retires itself** — the shell's rule, and the sound's to
 *  keep: `ms` after a body played out the item is let go (`stop`), so a strip
 *  does not stand on a track nobody is listening to. `ms <= 0` disarms.
 *
 *  It lives here because **a page cannot own this timer**. A page (island) is
 *  destroyed by a crossing (`@stores/islands`), and a `setTimeout` a component
 *  armed outlives it: six seconds later its `stop()` landed on whatever the
 *  *next* island had started — a voice note heard out on home, rilti opened,
 *  another record pressed, and its pill vanished mid-track. The sound outlives
 *  the island, so its timer must too.
 *
 *  **Any transport press cancels it** (`play`, `resume`, `seek`, `stop`): a
 *  button someone pressed is the sound being wanted, and a timer must never
 *  take back a thing a person asked for. */
let retiring = 0;
export function retire(ms = 6000) {
	clearTimeout(retiring);
	retiring = 0;
	if (!(ms > 0)) return;
	retiring = setTimeout(() => {
		retiring = 0;
		stop();
	}, ms);
}

/** Pause and forget the item. An app that owns its result lets go with this;
 *  a crossing never calls it, which is what lets sound outlive the island. */
export function stop() {
	gen += 1;
	retire(0);
	if (el) {
		el.pause();
		load_src = "";
		el.removeAttribute("src");
		el.removeAttribute("poster");
		try {
			el.load();
		} catch {
			/* nothing to unload */
		}
	}
	sound.set(EMPTY);
	const session = globalThis.navigator?.mediaSession;
	if (session) {
		try {
			session.metadata = null;
			session.playbackState = "none";
		} catch {
			/* no session to clear */
		}
	}
	// Nothing is held any more, so the phone has nothing to draw
	now_playing_clear();
}

// ── the view's half ───────────────────────────────────────────────────
/** Put the one element into a view's box — a video stage, the audio player's
 *  hidden engine — and answer it, so the view can set volume or fullscreen.
 *  Moving a playing element between hosts does not pause it; adoption is free. */
export function adopt(node) {
	if (!node) return element();
	const e = element();
	if (e.parentNode !== node) {
		node.appendChild(e);
		// the element carries no Svelte scope class: a view styles it `:global`
		e.classList.add("adopted");
	}
	return e;
}

/** Take the element out of a view's box without touching the sound: it goes
 *  back to `roost()`, never out of the document — a detached playing element
 *  is a paused one. */
export function release(node) {
	if (!el) return;
	if (node && el.parentNode === node) roost().appendChild(el);
}

/** Volume is a device preference and rides the one element across items. */
export function set_volume(v) {
	const value = Math.max(0, Math.min(1, Number(v)));
	if (!el) element();
	el.volume = value;
	set({ volume: el.volume, muted: !!el.muted });
}

export function toggle_mute() {
	const e = element();
	// Unmuting into a silent slider would be the same bug from the other side:
	// the volume shown is the volume heard. A *new* item clears the mute itself
	// (`play`).
	if (e.muted && e.volume === 0) e.volume = get(sound).volume || 0.6;
	e.muted = !e.muted;
	set({ muted: !!e.muted, volume: e.volume });
}

/** Load a body's metadata only, and remember its length. A strip wants the
 *  `0:12` before a hand presses it; the whole play road would start the sound.
 *  One at a time (the one element), and never while something is playing or
 *  while another item owns the element: that would steal its clock. */
export function measure(src) {
	if (!src) return Promise.resolve();
	queue = queue
		.then(() => measure_one(src))
		.catch(() => {
			/* a body that will not load says so when it is played */
		});
	return queue;
}

async function measure_one(src) {
	const s = get(sound);
	if (s.src || s.playing) return;
	if (get(measured)[key_of(src)] != null) return;
	const e = element();
	const g = ++gen;
	load_src = src;
	e.preload = "metadata";
	// Metadata is a range read like any other — the same origin as a play
	// (`re_ask` says why), so a length is measured off real HTTP.
	e.src = media_url(src);
	await new Promise((resolve) => {
		let timer = 0;
		const done = () => {
			e.removeEventListener("loadedmetadata", done);
			e.removeEventListener("error", done);
			clearTimeout(timer);
			resolve();
		};
		timer = setTimeout(done, 8000);
		e.addEventListener("loadedmetadata", done);
		e.addEventListener("error", done);
	});
	if (g !== gen || get(sound).src) return;
	remember(src, el.duration);
}
