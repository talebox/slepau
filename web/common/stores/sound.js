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
 * be started while a film is presented — **the card is the room's, though**:
 * while a screen stands the OS surface draws `@stores/bar::bar$`'s loud channel
 * (`@stores/card::card_of`), a film and a picture included, and this element's
 * sound is the card only when no screen holds anything. A live `AudioContext`
 * stream (the play room's frames) is not an element and is not this file's; the
 * room pauses this store when its own audition starts (`apps/play/Audio`).
 *
 * The OS half is **the card** (`@stores/card`): the room's fold while a screen
 * stands, this element's own state otherwise, drawn by `navigator.mediaSession`
 * in a browser and carried to the phone's own notification by `@stores/bridge`'s
 * `now_playing`/`on_media` (`NowPlaying.kt`) in the app, whose WebView has no
 * media-session surface at all — and both surfaces' keys come back onto the very
 * same handler table (`handlers` below), so a card's pause casts the cue at an
 * attached screen instead of starting a second body here. The in-app half is
 * **the pill** (`@comps/SoundPill`) wherever a sound is drawn — a chat's strip,
 * the shell's launcher under the identity card (`Shell.svelte`), and home's own
 * strips, under the identity strip (`Home.svelte`) — plus the serration's swell
 * along the top edge (`@comps/Serration`), which is how every door says a sound
 * is playing (`docs/ui/chrome.md`, "The sound, once").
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
 *     route_card(read)  hand the card the room's fold (`bar$` + its presses); a
 *                  page that never does draws its own element and nothing else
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
// **The card's facts** (`@stores/card`): the room's fold while a screen stands,
// this element's own state otherwise. The module is pure, which is what lets it
// be imported here — `@stores/bar` reads `sound` at its own top level, so a
// static import of the bar would be a cycle (`route_card` is the seam).
import { card_face, card_memory, card_of, card_own, card_said } from "./card.js";
// **A record's own name**, for the rung the bar's own pill falls to when the
// bar carries no word (`@stores/card`'s `name_of`): `@comps/SoundPill` asks the
// same door, and it answers from one cache per id, so the card's ask is usually
// already warm (`@stores/facts`).
import { facts_of } from "./facts.js";
import { watch as watch_frames } from "./cue_trace.js";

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

const finite = (n) => Number.isFinite(n) && n > 0;

/** write a patch into the one state */
function set(patch) {
	sound.update((s) => ({ ...s, ...patch }));
}

/** the refusal shape every player already speaks (`@utils/network`'s words) */
function refuse(code, message) {
	// **A refusal is not a playing sound.** An element says `play` and then gives
	// up on the body (a codec it lacks, an HTTP failure) without a `pause` of its
	// own, so a refusal that left `playing` true left every clock that counts
	// while the word says playing counting — the owner's FLAC: *the UI said the
	// sound had stopped, but the scrubber's position kept moving*. The position is
	// deliberately not written: the last `timeupdate` is the last second the
	// element really carried, and a failed load has usually reset `currentTime` to
	// zero (`HTMLMediaElement`'s load algorithm), which would draw a rewind.
	set({ error: { status: 0, code, message }, playing: false, waiting: false });
}

/** **The element's own refusal, in the element's own words** — one spelling, for
 *  the `error` event and for a `play()` that rejected because of it. An element
 *  that carries an `error` has a load failure (a `404` body, a codec this
 *  browser lacks, a truncated file), and calling that an *autoplay* refusal
 *  invents a cause: the browser's play policy is about a gesture, not bytes. */
function refuse_element(e) {
	refuse("media", `${load_src} — ${e.error?.message || "the element would not play it"}`);
	// A body that will not load is not a sound: the card comes down with it
	// (`@stores/card::card_of` draws nothing for an element carrying an error).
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

	el.addEventListener("play", () => set({ playing: true, waiting: false }));
	el.addEventListener("pause", () =>
		set({ playing: false, waiting: false, position: el.currentTime }),
	);
	el.addEventListener("ended", () =>
		// Played to its end is *over*: the card comes down with the sound
		// (`@stores/card::card_of` draws nothing for an ended body), the way
		// `stop()` takes it down.
		set({ playing: false, waiting: false, position: el.duration || 0, ended: true }),
	);
	el.addEventListener("waiting", () => set({ waiting: true }));
	el.addEventListener("playing", () => set({ waiting: false }));
	el.addEventListener("canplay", () => set({ waiting: false }));
	el.addEventListener("timeupdate", () => {
		set({ position: el.currentTime });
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
		// The length is the card's scrubber, and the set above says it now — a
		// sound paused before its first second would otherwise have no length at
		// all.
	});
	el.addEventListener("error", () => {
		// Clearing the src is the store's own doing, not a refusal.
		if (!get(sound).src || !el.error) return;
		refuse_element(el);
	});
	// **the first frame** (`docs/vidni.md` §8): the one element every sound in this
	// tree plays through, wired to the cue trace's clock (a no-op unless asked).
	watch_frames(el);

	// **The card follows the state** — every `set` above is a card's news
	// (`publish_card`), and the element's clock is the detached card's own.
	// The room's echo is `@stores/bar`'s, and that store's own subscription is
	// the wiring module's (`shell.js::route_card`), which is what keeps the two
	// truths on one card without this file importing the bar.
	sound.subscribe(() => publish_card());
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

// ── the card ───────────────────────────────────────────────────────────
/** **The room's fold, handed in** — `@stores/bar::bar$` and its four presses
 *  (`bar_acts`), installed once at the shell's boot (`shell.js`). This file may
 *  not import `@stores/bar`: bar.js reads `sound` at its own top level, so the
 *  cycle would leave one of the two stores unbuilt. The seam is `route_sound`'s
 *  own shape, and the default is the honest one — a page with no room draws its
 *  own element and nothing else. */
let card_read = null
/** **Install the card's fold** — `@stores/screens`' four presses and the bar's
 *  truth, from the one boot that has both (`shell.js`). Re-says the card, so a
 *  screen already standing at boot is drawn before the first press. */
export const route_card = (read) => {
	card_read = read
	publish_card(true)
}

/** **Say the card again** — the room's echo moved (`bar$`'s subscription in
 *  `shell.js`): a new item, a pause, a seek, a screen that went quiet. */
export const card_refresh = () => publish_card()

/** **The hand's own queue, as the card needs it** — `@stores/queue` installs
 *  `{prev, next, step}` (this file may not import that store: it is the one
 *  that imports this), or `null` where no queue stands. **A palm playing a
 *  queue's track has both arrows**, and they are the queue's own two verbs
 *  (`queue.js::step`, the same pair rilti's bar presses for the same state); a
 *  lone sound's ⏮ is still the record's start, and it has no next. The bug the
 *  seam answers (the owner: *in the Android notification's media controls,
 *  neither prev nor next does anything*) — the OS word landed on this file's
 *  hand branch, which knew only the element, while the bar's own arrows for
 *  that state were the queue's. */
let own_queue = null
export const route_own = (read) => (own_queue = read)
const own_facts = () => own_queue?.() ?? null

/** the room's fold and presses — `null` on a page that never loaded them */
const card_facts = () => card_read?.() ?? null

/** **The hand's own sound, as the element tells it** — the element is the one
 *  thing that knows: a `play()` promise may still be in flight (the store says
 *  paused for a frame), and a length remembered from a previous body is not
 *  this element's until its metadata lands (`media_state`'s old rule, kept). */
function own_state() {
	const s = get(sound)
	if (!el) return s
	return {
		...s,
		playing: !el.paused,
		position: el.currentTime,
		duration: finite(el.duration) ? el.duration : 0,
	}
}

/** the last card said, the anchor the OS is counting from, and whether the last
 *  one was the hand's own element (`@stores/card::card_memory`) */
let card_mem = card_memory(null)
/** the face the browser's session was last told, so a clock tick rewrites only
 *  the position — metadata is not a per-second object */
let said_face = ""
/** the session whose action handlers are wired: a browser's session may arrive
 *  with the first play, after this module ran */
let wired = null

/** **The names the facts door has given**, by record — `@stores/card`'s
 *  `name_of` (`bar.title` is `""` while a presentation stands, §7.3, so the
 *  record's own name is the rung the bar's own pill falls to). The fold is pure
 *  and may not ask a store; this file asks, once per id, and says the card again
 *  when the answer lands. */
const card_names = new Map()
const card_asked = new Set()
const name_of = (id) => card_names.get(String(id ?? "")) ?? ""
function ask_name(id) {
	const key = String(id ?? "")
	if (!key || card_asked.has(key)) return
	card_asked.add(key)
	facts_of(key).then((facts) => {
		const name = String(facts?.name ?? "")
		// **an id is not a name** (`@stores/facts::as_named`): a door that answers
		// the id says nothing, and the card keeps the id it already wears
		if (!name || name === key) return
		card_names.set(key, name)
		// the face changed (a title is not the clock), so this is said at once
		publish_card()
	})
}

/**
 * **Say the card, if it is news** (`@stores/card::card_said`): a new face, or
 * the room's second disagreeing with the running anchor by more than
 * `CARD_HYSTERESIS_S` — never a publish per echo beat, which would be a clock
 * that jumps backwards once a second (the room's clock is a beat of seconds,
 * and the OS interpolates a playing card by itself). `force`/`patch` are a
 * press's **optimistic anchor**: a seek from the card anchors at the pressed
 * second and the echo confirms — or corrects — it a beat later.
 */
function publish_card(force = false, patch = null) {
	const now = Date.now()
	const bar = card_facts()?.bar ?? null
	let card = card_of(bar, own_state(), name_of, own_facts())
	if (card && patch) card = { ...card, ...patch }
	// **a card wearing a record's id** — the bar carried no word and the door has
	// not spoken yet: ask, and this file says the card again when it lands
	if (card && bar?.id && String(card.title) === String(bar.id)) ask_name(bar.id)
	if (!force && !card_said(card, card_mem, now)) return card
	card_mem = card_memory(card, now, card_own(bar))
	say(card)
	return card
}

/** **The card, on both surfaces**: the phone's notification (`now_playing`, a
 *  no-op in a browser) and `navigator.mediaSession` (a no-op in the app's
 *  WebView, which has no session at all). An empty card is `clear` on both — a
 *  card about silence is worse than no card. */
function say(card) {
	const session = globalThis.navigator?.mediaSession
	if (!card) {
		now_playing_clear()
		if (session) {
			try {
				session.metadata = null
				session.playbackState = "none"
			} catch {
				/* no session to clear */
			}
		}
		said_face = ""
		return
	}
	now_playing(card)
	if (!session) return
	wire(session)
	if (said_face !== card_face(card) && metadata(session, card)) said_face = card_face(card)
	// **the OS's own play/pause glyph** follows the card's channel, not the
	// element's: an attached screen playing while this hand's element is paused
	// must not draw a paused card
	try {
		session.playbackState = card.playing ? "playing" : "paused"
	} catch {
		/* an engine without the property still draws the position */
	}
	position_state(session, card)
}

/** **One table, two consumers** (`handlers` below): the browser's session and
 *  the phone's own card press the same keys. Wired per session object — a
 *  browser's session may arrive with the first play, after this module ran. */
function wire(session) {
	if (!session || wired === session) return
	wired = session
	for (const [action, fn] of Object.entries(handlers())) {
		try {
			session.setActionHandler(action, fn)
		} catch {
			/* an action this engine does not know */
		}
	}
}

/** The metadata the OS draws — the card's own words, and a picture only where a
 *  fetcher can reach it (`media_url`; the phone's half is `stores/bridge.ts`'s
 *  `artwork_url`). `false` when this engine cannot take metadata, so the face
 *  is tried again rather than believed said. */
function metadata(session, card) {
	if (typeof MediaMetadata === "undefined") return false
	// The OS fetches this one, on its own clock and over its own socket — which
	// makes it the kind of URL the loopback origin exists for (`media_url`): a
	// lock screen's cover is a body, and the scheme door would hand the whole of
	// it over in one buffer.
	const artwork = card.artwork ? [{ src: media_url(card.artwork) }] : []
	try {
		session.metadata = new MediaMetadata({
			title: card.title || "",
			artist: card.artist || "",
			album: card.album || "",
			artwork,
		})
		return true
	} catch {
		return false
	}
}

/** The anchor the OS interpolates from. `duration: 0` (a slide, a body of an
 *  unknown length) says nothing — `setPositionState` throws on it — and a
 *  paused card is anchored at speed 0, so the shade's clock stops where the
 *  room did. */
function position_state(session, card) {
	const duration = Number(card.duration) || 0
	if (!(duration > 0)) return
	try {
		session.setPositionState({
			duration,
			position: Math.min(Math.max(Number(card.position) || 0, 0), duration),
			playbackRate: card.playing ? 1 : 0,
		})
	} catch {
		/* the engine refused the state; not a reason to stop the sound */
	}
}

/** Where the card's clock is *now*, between two echoes — a press reads it so an
 *  optimistic pause does not stop the clock a beat behind the finger. */
function anchor_second() {
	const anchor = card_mem.anchor
	if (!anchor) return Number(card_mem.card?.position) || 0
	return anchor.position + (anchor.playing ? (Date.now() - anchor.at) / 1000 : 0)
}

/**
 * **The transport's seven keys, written once** — `navigator.mediaSession` is the
 * browser's card and `@stores/bridge`'s `on_media` is the phone's
 * (`NowPlaying.kt`'s `ACTIONS`), and both must press the *same* functions: two
 * transports that seeked their own way would be two players by the end of the
 * week. The details are the session's own shape (`seekOffset`, `seekTime`); the
 * shell sends `{action, position}`, which the same reads take.
 *
 * **The card is the room's**: while a screen holds something, every key presses
 * `@stores/screens`' own four (`bar_toggle`, `bar_seek`, `bar_prev`, `bar_skip`,
 * published as `@stores/bar::bar_acts`), so a headset's pause casts the cue at
 * the screen — and a card's ✓/✗ can never start a second body in this palm. A
 * detached hand (or a screen holding nothing) keeps this file's own verbs: the
 * element is the truth, its ⏮ is the record's start, and its ±10 s are its own
 * steps. The OS has four words for two arrows (`previoustrack`/`nexttrack` and
 * a headset's `seekbackward`/`seekforward`); the card has one pair, and they are
 * the bar's (`docs/vidni.md` §7.3).
 */
function handlers() {
	return {
		play: () => want(true),
		pause: () => want(false),
		previoustrack: () => arrow(-1),
		nexttrack: () => arrow(1),
		seekbackward: (d) => rewind(-1, Number(d?.seekOffset) || 10),
		seekforward: (d) => rewind(1, Number(d?.seekOffset) || 10),
		seekto: (d) => jump(Number(d?.seekTime ?? d?.position ?? 0) || 0, !!d?.fastSeek),
	}
}

/** **A play/pause key names a state, it is not a toggle** — a headset's play
 *  while the room already plays must not pause it. Where the state is not the
 *  one asked for, the bar's own press is the act (and a film's is its own). */
function want(play) {
	const read = card_facts()
	const bar = read?.bar ?? null
	if (card_own(bar)) {
		if (!get(sound).src) return
		if (play) {
			if (!el?.paused) return
			resume()
		} else {
			if (el?.paused !== false) return
			pause()
		}
		return
	}
	if (!bar?.transport || !read?.acts) return
	if (!!bar.playing === !!play) return
	const at = anchor_second()
	read.acts.toggle()
	publish_card(true, { playing: !!play, position: at })
}

/** **The card's ⏮/⏭** — the bar's own arrows while the room holds the card (a
 *  session steps an item, a film its own ±10 s, a still has neither), and on a
 *  hand's own sound the hand's own: **the queue's two verbs when a queue stands**
 *  (`route_own` — a palm playing a list's track has an item either way), and the
 *  record's start on a lone sound (a palm's own record has no next). */
function arrow(by) {
	const read = card_facts()
	const bar = read?.bar ?? null
	if (card_own(bar)) {
		if (!get(sound).src) return
		// **a palm playing a queue's track has both arrows** — the queue's own
		// step, which is what rilti's bar presses for the same state
		// (`Bar.svelte::go`); a lone sound has no next, and its ⏮ is its start
		const own = own_facts()
		if (own && (by < 0 ? own.prev : own.next)) return own.step(by)
		if (by < 0) seek(0)
		return
	}
	if (!bar?.transport || !read?.acts) return
	if (by < 0) read.acts.prev()
	else read.acts.skip()
}

/** **A headset's ± seconds** — the same pair of arrows in the room (the bar has
 *  one pair and the film's is the ten seconds), this element's own step on a
 *  hand's own sound. */
function rewind(by, seconds = 10) {
	const read = card_facts()
	const bar = read?.bar ?? null
	if (card_own(bar)) {
		if (!get(sound).src) return
		return by < 0 ? back(seconds) : forward(seconds)
	}
	if (!bar?.transport || !read?.acts) return
	if (by < 0) read.acts.prev()
	else read.acts.skip()
	// a film's arrow moves the second the card is at; the echo confirms it
	if (bar.film) publish_card(true, { position: Math.max(0, bar.position + by * seconds) })
}

/** **An absolute second from a scrubber** — the pressed second is the card's at
 *  once (the echo confirms or corrects it a beat later), so the OS does not
 *  keep counting from the second before the finger. */
function jump(to, fast) {
	const read = card_facts()
	const bar = read?.bar ?? null
	if (card_own(bar)) {
		if (!get(sound).src) return
		if (fast && el?.fastSeek) el.fastSeek(to)
		else seek(to, true)
		return
	}
	if (!bar?.transport || !read?.acts) return
	read.acts.seek(to)
	publish_card(true, { position: Math.max(0, Number(to) || 0) })
}

/** **The phone's own transport, pressed on that same table.** A shell's media
 *  notification (`NowPlaying.kt`) sends the session's words back over
 *  `talebox://media`; a plain browser hears nothing at all (`on_media` is a
 *  no-op where no shell hosts the page). */
function media_wire() {
	on_media((cmd) => {
		const table = handlers()
		const action = typeof cmd === "string" ? cmd : cmd?.action
		if (typeof action !== "string") return
		if (!Object.prototype.hasOwnProperty.call(table, action)) return
		table[action](cmd)
	})
}

/** One set of handlers for the session — the browser's card. Guarded
 *  everywhere: a sandboxed frame may have no session at all, and a real one
 *  arrives whenever the engine feels like it (`say`'s `wire` is the retry). */
function session_wire() {
	wire(globalThis.navigator?.mediaSession)
}

// **The card's keys are wired at boot, not with the element** — a hand that
// attaches to a screen already playing has a card before it ever plays anything
// here, and a notification with no listener behind it is three dead buttons
// (`@stores/screens`' presses are handed in by `route_card`, above). Both wires
// are no-ops where nothing hosts them: a browser has no `on_media`, and the
// app's WebView has no session.
session_wire();
media_wire();

// ── playback ──────────────────────────────────────────────────────────
/**
 * **Ask a body from the top** — the one spelling of it, and the reason it is a
 * function: re-assigning a `src` the element already holds is not a re-ask
 * browsers agree on, and an element that carries an `error` has given up on
 * that URL altogether. `load()` is the element's own way of starting resource
 * selection over, so a retry is that — not a second `play()` offered a src that
 * already failed.
 *
 * **A body being replaced is let go before the next is named.** A `src` write
 * alone leaves the old bytes playable until the new resource's first data
 * arrives, and what a `play()` (HTML restarts an ended body from `0:00`) or the
 * queue's own start-seek does in that window is the *old* track — the wrap the
 * owner heard at a track's end on a lagging network: *"upon finishing keeps
 * playing from start until next song (basically wrapping at start from <1sec)"*.
 * Emptying the source first is what makes the finished track really **end**: an
 * ended element stays silent until the next source is named, whatever the wire
 * is doing.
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
		// **the body being replaced is let go first** (`re_ask`'s doc): a source
		// write alone leaves the old bytes playable for as long as the new
		// resource takes to select, and a `play()` on an ended body restarts it
		// from `0:00` (HTML's own rule) — so the finished track was heard from its
		// start while the next one was on the wire. An empty source cannot play.
		e.removeAttribute("src");
		try {
			e.load();
		} catch {
			/* nothing loaded to unload */
		}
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
 *  no cover at all. An audio has no picture on the element: its image is
 *  `artwork`, the OS's, and **the same rule composes it** — the album queue
 *  hands an id and nothing else (`queue.js:71`), so a card that trusted the
 *  caller's word drew no cover at all on the phone's shade.
 *
 *  **`from` is a list's start, not a transport press.** A queue's place is the
 *  item (`queue.js::start`), so a step onto a record the element already holds
 *  — a playlist with it twice, *Play next* of the record already on — is put at
 *  `0:00` **before** the play is asked, never after: the seek is what a queue
 *  asks of the one element, and a `seek` offered after `play()` would land on
 *  whatever body the element still had (see `re_ask`). A new body is never
 *  seeked — a load starts at zero by itself. */
export async function play(item = {}, opts = {}) {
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
		// **the card's face, composed where the id still is** (`utils/media.js:221`):
		// the caller's own picture, a bare key joined to its record, or the ladder's
		// own when the caller had only an id — and `null` only for a body that names
		// no record at all
		artwork: poster_at(id, item.artwork) || null,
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
		// **a list's own start** (`play`'s doc): the held body and its clock are
		// kept, so the item's top is put by hand — before the play is asked, so
		// the seek cannot land on a body being replaced
		if (Number.isFinite(opts.from)) seek(Number(opts.from));
	}
	// The card's own words change here too (a new title, or the same record under
	// another one) — the `set` above says them (`publish_card`).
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
	// **The press is the word, not only the element's echo** — `@stores/queue::halt`
	// (`queue.js:388`) stops an album with this call, and an element that has
	// stopped itself (a body it could not decode leaves it paused and owes the
	// store no second `pause` event) would otherwise fire nothing, leaving the
	// state saying `playing: true` under a stop and the scrubber still counting.
	// The element's own event still carries the second it stopped at.
	el.pause();
	set({ playing: false, waiting: false });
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
	// Nothing is held any more, so the card comes down with the item — the
	// `set` above says it (`publish_card`'s empty card, `NowPlaying.kt`'s
	// `clear`).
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
