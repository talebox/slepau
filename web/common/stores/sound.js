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
 *     {src, kind, title, href, playing, position, duration, waiting, error}
 *
 * A `<video>` plays an audio-only body perfectly well, so **one element serves
 * both kinds** and only the chrome differs (`@comps/Player.svelte` for the
 * audio transport, `apps/kurji/Player.svelte` for the picture). The element is
 * the engine, not a view: it is detached until a view **adopts** it (a video
 * stage), and it is never paused by leaving an island.
 *
 * **One sound at a time is structural**: there is one element, and `play()`
 * replaces whatever it held. Nothing overlaps, ever. A live `AudioContext`
 * stream (the play room's frames) is not an element and is not this file's;
 * the room pauses this store when its own audition starts (`apps/play/Audio`).
 *
 * The OS half is `navigator.mediaSession`: metadata, a throttled position, and
 * the five transport actions. The in-app half is the machine's corner
 * (`@comps/Machine.svelte`), which paints this state and calls back.
 *
 * The API is small on purpose:
 *
 *     play(item)   replace whatever played, and start this — `{src, kind,
 *                  title, href?, poster?, artist?, artwork?, preload?}`
 *     toggle()     play/pause the current item
 *     pause()
 *     seek(seconds)  absolute, clamped to the item when its length is known
 *     stop()       pause and forget (an app letting go of its own result)
 *     adopt(node)  put the element in a view's box; `release(node)` takes it out
 *     measure(src)  load metadata for a length a strip wants before a play
 *     set_volume(v) / toggle_mute()
 */
import { get, writable } from "svelte/store";

/** Nothing playing. `src` is the identity of the item: a new `src` is a new item. */
export const EMPTY = {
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
};

/** The one state every view reads. */
export const sound = writable(EMPTY);

/**
 * Lengths this device has measured, by `src` — a strip wants its `0:12`
 * before anyone presses it, and one element can only hold one body at a time.
 * A measurement is not playback: it is the element's metadata and nothing
 * else (`preload="metadata"`). It is never household state.
 */
export const measured = writable({});

let el = null;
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

	el.addEventListener("play", () => set({ playing: true, waiting: false }));
	el.addEventListener("pause", () =>
		set({ playing: false, waiting: false, position: el.currentTime }),
	);
	el.addEventListener("ended", () =>
		set({ playing: false, waiting: false, position: el.duration || 0 }),
	);
	el.addEventListener("waiting", () => set({ waiting: true }));
	el.addEventListener("playing", () => set({ waiting: false }));
	el.addEventListener("canplay", () => set({ waiting: false }));
	el.addEventListener("timeupdate", () => {
		set({ position: el.currentTime });
		session_position();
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
	});
	el.addEventListener("error", () => {
		// Clearing the src is the store's own doing, not a refusal.
		if (!get(sound).src || !el.error) return;
		refuse("media", `${load_src} — ${el.error.message || "the element would not play it"}`);
	});

	session_wire();
	return el;
}

/** Remember a measured length once (a second measurement of the same body
 *  says nothing new). */
function remember(src, length) {
	if (!src || !finite(length)) return;
	measured.update((m) => (m[src] === length ? m : { ...m, [src]: length }));
}

// ── the OS's half ──────────────────────────────────────────────────────
/** One set of handlers for the session; `navigator.mediaSession` is the phone's
 *  lock screen and the desktop's media key target. Guarded everywhere: a
 *  sandboxed frame may have no session at all. */
function session_wire() {
	const session = globalThis.navigator?.mediaSession;
	if (!session) return;
	const handlers = {
		play: () => resume(),
		pause: () => pause(),
		seekbackward: (d) => seek(-(d?.seekOffset || 10), false),
		seekforward: (d) => seek(d?.seekOffset || 10, false),
		seekto: (d) => {
			if (d?.fastSeek && el?.fastSeek) el.fastSeek(d.seekTime);
			else seek(d?.seekTime || 0, true);
		},
	};
	for (const [action, fn] of Object.entries(handlers)) {
		try {
			session.setActionHandler(action, fn);
		} catch {
			/* an action this engine does not know */
		}
	}
}

function session_metadata(item) {
	const session = globalThis.navigator?.mediaSession;
	if (!session || typeof MediaMetadata === "undefined") return;
	const artwork = item.artwork ? [{ src: item.artwork }] : [];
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
 *  throws on `duration: 0`, so a live/unknown body simply says nothing. */
function session_position() {
	const session = globalThis.navigator?.mediaSession;
	if (!session || !el || !finite(el.duration)) return;
	const now = Date.now();
	if (now - last_position < 1000) return;
	last_position = now;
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
/** Replace whatever was playing and start this item. **One sound at a time
 *  is structural**: `play()` is the only door, and it owns the one element. */
export async function play(item = {}) {
	if (!item.src) return;
	const next = {
		kind: item.kind || "audio",
		title: item.title || "",
		href: item.href ?? null,
		poster: item.poster ?? "",
		artist: item.artist || "",
		album: item.album || "",
		artwork: item.artwork ?? null,
		preload: item.preload ?? "auto",
	};
	const e = element();
	gen += 1;
	const current = get(sound);
	const same = current.src === item.src;
	if (!same || load_src !== item.src || current.error) {
		load_src = item.src;
		e.preload = next.preload;
		e.poster = next.poster || "";
		e.src = item.src;
		sound.set({
			...EMPTY,
			...next,
			src: item.src,
			duration: get(measured)[item.src] ?? 0,
		});
	} else {
		// the same body again: keep the clock where the hand left it
		set({ ...next, error: null });
	}
	session_metadata({ ...next, position: undefined });
	try {
		await e.play();
	} catch (err) {
		refuse(
			"autoplay",
			`${err?.name ?? "the browser"} would not start playback — ${err?.message ?? "no reason given"}`,
		);
	}
}

/** Play/pause the current item — the transport's one tap. */
export function toggle() {
	if (get(sound).playing) pause();
	else resume();
}

/** Start what is already loaded (the current item). */
export async function resume() {
	if (!get(sound).src) return;
	const e = element();
	try {
		await e.play();
	} catch (err) {
		refuse(
			"autoplay",
			`${err?.name ?? "the browser"} would not start playback — ${err?.message ?? "no reason given"}`,
		);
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
	set({ position: to });
	session_position();
}

/** Pause and forget the item. An app that owns its result lets go with this;
 *  a crossing never calls it, which is what lets sound outlive the island. */
export function stop() {
	gen += 1;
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

/** Take the element out of a view's box without touching the sound. */
export function release(node) {
	if (!el) return;
	if (node && el.parentNode === node) node.removeChild(el);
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
	// the volume shown is the volume heard.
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
	if (get(measured)[src] != null) return;
	const e = element();
	const g = ++gen;
	load_src = src;
	e.preload = "metadata";
	e.src = src;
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
