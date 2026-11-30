/**
 * **The queue** — one album or one playlist, played through, and it is the
 * **shell's**, not an island's.
 *
 * It used to live in `apps/rilti/Index.svelte`, which meant it lived exactly as
 * long as the island did. The element was already the shell's (`@stores/sound`,
 * one detached `<video>`, never paused by a crossing); the queue was not, so
 * the moment you left rilti the track kept playing and **nothing advanced it**,
 * and coming back re-mounted a fresh island with no idea what was on — the
 * owner's report, 2026-11-21: *"album doesn't continue playing in the
 * background (once the song playing stops that's it) and going back into rilti
 * doesn't stay in sync"*.
 *
 * So the queue is here, beside the sound, and for the same reason: an island is
 * a Svelte root that is destroyed when you leave it, and the shell is the only
 * thing that outlives a crossing.
 *
 * **Still the device's, never a fact** (`docs/rilti.md` §1): what is loaded and
 * which track of it is on is this page session's memory and replicates to
 * nobody. What *does* leave the device is the play fact (`report.js`,
 * `POST /rilti/played`) — and that now posts from here too, so a track heard
 * out with chunk on screen is recorded exactly like one heard in rilti.
 *
 * The shape of a queue is flat, because the bar reads it that way:
 *
 *     {kind: "album" | "playlist", key, title, artist, cover, tracks, index, after}
 *
 * `key` is still the shelf's album key (or a playlist's `playlist:<id>`, the
 * same spelling `playlists.js`'s `album_of` hands the queue), so the island can
 * still mark the card or the row that is on. `index` is `null` for a queue with
 * no tracks — a shelf of zero tracks, which is not a queue at all.
 *
 * **The hand's tail** (`after`, `docs/ui/rilti.md` §4.3, §4.5, §7 C12): the
 * records a hand put *after* the album, in the order it put them. The album is
 * still the queue — `tracks` is its records and the bar's place is its place —
 * and the tail is a tail: the queue steps into it when the album's last record
 * is left, and never before. **Nothing appends to it by itself**: an album with
 * nothing after it ends where it ends, which is the fact the pixel lane's
 * `through` checkpoint pins. `index` counts through both segments, so `next`
 * walks the album's records and then the tail, `track_of` answers whichever
 * segment it stands in, and `place_of` stays the album's own place (the
 * session's rule clamps a tail place to the album's last).
 *
 * Two halves, and the seam between them is [`departure`]:
 *
 *   pure      `item_of`, `queue_of`, `queue_at`, `next`, `previous`, `track_of`,
 *             `place_of`, `finished`, `departure`, `queue_after`,
 *             `after_dropped`, `waiting_of` — no socket, no element, no store
 *             (`queue.test.js`, which drives the store half too, on a
 *             stand-in element)
 *   the store `queue$` — what is loaded and where in it, plus **one**
 *             subscription below that makes a track heard out advance it
 *             wherever the person happens to be.
 */
import { get, writable } from "svelte/store";
import { fetchJson } from "../utils/network.ts";
import { media_url } from "../utils/origin.js";
import { facts_of } from "./facts.js";
import { peaks_of } from "./peaks.js";
import { pause, play as sound_play, route_own, seek, sound } from "./sound.js";
import { plays } from "../../apps/rilti/report.js";
import { place_of as session_place_of } from "../../apps/talebox/session.js";

/**
 * A shelf track → the shell's `play(item)` shape (`@stores/sound`).
 *
 * The bytes are kurji's: a record plays at `/kurji/kurji/{id}`, the same bare
 * route the library's own stage asks for it. The shelf keeps ids and never a
 * URL — the door is kurji's to move (`docs/rilti.md` §2).
 */
export const item_of = (album, track) => ({
	id: track.id,
	src: `/kurji/kurji/${track.id}`,
	// **the track's own kind, when a queue carries one** (`docs/vidni.md` §7.3): a
	// reel's items are pictures and notes as well as tracks, and a hand that
	// mirrors one into its element should at least tell the element the truth.
	// Absent is a track — every shelf row is one.
	kind: String(track.kind || "audio"),
	title: track.title,
	// **a tail entry knows the record it came from** (`after`, §7 C12): it was
	// queued from an album that is not the one on the bar, so its own two names
	// win. An album's own track carries neither and is the queue's — unchanged.
	artist: track.artist ?? album.artist,
	album: track.album ?? album.title,
});

/**
 * The queue a tap on an album (or a playlist) opens: its tracks, in the order
 * the hand or the shelf gave them, on the first one (`null` when it has none).
 *
 * The `kind` is read off the key: a playlist's key is `playlist:<id>`
 * (`playlists.js`'s `album_of`, the one place a list becomes a queue), an
 * album's is the shelf's `(artist, album)` pair. The app has no second spelling
 * for either, so the queue derives rather than asking every caller to say it.
 */
export const queue_of = (album) => ({
	kind: String(album?.key ?? "").startsWith("playlist:") ? "playlist" : "album",
	key: album?.key ?? "",
	title: album?.title ?? "",
	artist: album?.artist ?? "",
	cover: album?.cover ?? null,
	tracks: album?.tracks ?? [],
	// **opening the album's own page again keeps its tail** (§7 C12): a What's on
	// row calls `begin_at($queue$, i)`, and the records a hand put after the
	// album are still after it. A *different* album is a new queue and no tail.
	after: Array.isArray(album?.after) ? [...album.after] : [],
	index: album?.tracks?.length ? 0 : null,
});

/**
 * **The same album, opened on a chosen track** — a tap on track *n* starts the
 * album there and the rest of it follows, which is the whole of the owner's
 * "open an album to play a specific track" (2026-11-22).
 *
 * `index` is clamped to the album it is asked of: a queue's place is one of its
 * tracks, and a caller that hands over -1 or 99 gets the first or last one
 * rather than a queue that is nowhere. An album with no tracks has no place to
 * be (`null`), whatever index is asked for.
 */
export const queue_at = (album, index) => {
	const queue = queue_of(album);
	if (queue.index === null) return queue;
	const at = Math.min(Math.max(0, Math.trunc(index) || 0), queue.tracks.length - 1);
	return { ...queue, index: at };
};

/** **The line a queue plays through**: the album's records, then the hand's
 *  tail — the order [`next`], [`previous`] and [`track_of`] walk. */
const line_of = (queue) => {
	const tracks = queue?.tracks ?? [];
	const after = queue?.after ?? [];
	return after.length ? [...tracks, ...after] : tracks;
};

/** One step, or `null` when it would leave the queue — the album's last record
 *  steps into the tail, and the tail's last item is the end. */
function step_of(queue, by) {
	if (queue?.index == null) return null;
	const at = queue.index + by;
	return at >= 0 && at < line_of(queue).length ? { ...queue, index: at } : null;
}

/** The queue on the next track, or `null` when the album is over. */
export const next = (queue) => step_of(queue, 1);

/** The queue on the track before, or `null` at the first one — no wrap: an
 *  album is an album, not a ring. */
export const previous = (queue) => step_of(queue, -1);

/** The track the queue is on — the album's, or the hand's tail's (`after`) —
 *  and `undefined` for an empty/torn queue. */
export const track_of = (queue) =>
	queue?.index == null ? undefined : line_of(queue)[queue.index];

/** `2 of 9` — the album or playlist's place, said beside the clock and never
 *  instead of it (the two numbers were one, and that was the owner's report).
 *  `""` for a queue with no tracks, which has no place to be.
 *
 *  **The rule is `session.js::place_of`'s**, never a second spelling of it: a
 *  queue is a list and a session is a list, and this one counted the place
 *  itself (and unclamped) until a bar could read two places for one album. A
 *  queue only names its items `tracks`, which is the whole of the difference;
 *  `index: null` is a queue with nothing to be in, answered before the rule is
 *  asked.
 *
 *  **The tail is not a second album** (§7 C12): while the queue stands in
 *  `after`, `index` counts past `tracks`, and the session's clamp answers the
 *  album's own last place — the bar's place word stays the album's, which is
 *  exactly what the design asks for. */
export const place_of = (queue) =>
	queue?.index == null ? "" : session_place_of({ items: queue?.tracks, index: queue.index });

/**
 * Did the sound **play out**, or merely pause?
 *
 * The answer is the element's own word: `@stores/sound`'s `ended` listener sets
 * `ended: true` (and `play`/`seek`/`stop`/`resume` clear it), so a body that
 * really ran to its end says so — and a body that was *put* at its end does
 * not. This used to be inferred from the clock (`position >= duration - 0.25`),
 * which cannot tell the two apart: `seek` sets `position` to the duration with
 * `playing` untouched, so pressing `End` on a paused track's wave (or a strip's
 * right edge) advanced the album by itself and posted a `done` fact for a
 * track nobody heard out.
 *
 * A duration of `0` is still "no length known yet", never "finished" — a track
 * whose length never arrived stops the album rather than skipping it, because
 * skipping on no evidence is the worse miss. And an item that is playing is not
 * over, whichever event said what.
 */
export const finished = (sound) =>
	!!sound && sound.ended === true && sound.playing === false && sound.duration > 0;

/**
 * **What a `sound` state means for `queue`**: `"advance"` when the queue's own
 * track played out and there is another, `"done"` when it played out and there
 * is not, and `null` for everything else.
 *
 * The id is the guard that makes this safe to run wherever the shell is: one
 * element plays a chat's voice note as readily as an album's track, and a voice
 * note that reached its end must not skip past an album's next song. Two
 * spellings of one record are one item (`@stores/sound` says so), and the queue
 * hands `play()` the id it holds, so equality is the whole question.
 */
export const departure = (queue, sound) => {
	if (!finished(sound)) return null;
	const track = track_of(queue);
	if (!track || track.id !== sound.id) return null;
	return next(queue) ? "advance" : "done";
};

/**
 * **What the hand put after the album** (`docs/ui/rilti.md` §4.3, §7 C12) — the
 * queue with the entry appended. *Play next* pressed twice puts two records
 * after the album, in the order they were pressed; nothing here sorts, folds
 * or dedupes, because a tail is a list a person built.
 *
 * The entry is the record and the names a row says (`menu.js::queued`), never
 * a second queue: the album is still the queue and this rides behind it.
 */
export const queue_after = (queue, entry) =>
	!queue || !entry?.id ? queue : { ...queue, after: [...(queue.after ?? []), entry] };

/**
 * **The tail with the entry at `at` gone** — the panel's ✕ (§4.5). A tail is a
 * list a person built, and *Play next* does not dedupe, so the same record can
 * stand in it twice: **the row's own place identifies it, never its id**, or
 * pressing the ✕ on the past copy would drop the copy that is playing. An
 * entry the queue has already stepped past sits *behind* the cursor, so the
 * place comes down with it; otherwise the bar would point one place too far
 * into a list that shrank under it. A place the queue does not hold is the
 * same queue, not a copy of it.
 */
export const after_dropped = (queue, at) => {
	const after = queue?.after ?? [];
	if (!Number.isInteger(at) || at < 0 || at >= after.length) return queue;
	const cut = { ...queue, after: after.filter((_, i) => i !== at) };
	const line = (queue.tracks?.length ?? 0) + at;
	if (queue.index > line) cut.index = queue.index - 1;
	return cut;
};

/**
 * **How many tail entries still wait** — the bar's `+ 2` (`docs/ui/rilti.md`
 * §3.9), which is the whole of the number: the entry the queue is standing on
 * is *on*, not waiting, and an entry it has left is behind it.
 */
export const waiting_of = (queue) => {
	const after = queue?.after ?? [];
	const tracks = queue?.tracks?.length ?? 0;
	const on = Math.max(0, (queue?.index ?? 0) - tracks + 1);
	return after.length - Math.min(after.length, on);
};

// ── the store ──────────────────────────────────────────────────────────

/** What is loaded and which track of it is on; `null` when nothing is. */
export const queue$ = writable(null);

/**
 * **The screen this hand's bar is bound to** (`docs/vidni.md` §7.2) — the
 * hand's own state and never a wire field: the device id whose bar the hand's
 * music *is*, or `null` when the bar is the hand's own sound.
 *
 * **Page-session, like the queue and the element.** A reload loses it; a
 * reloaded hand sees the screen in the picker (the screen is still echoing its
 * `stage` row) and re-attaches with one press. It is one value because the
 * relationship is one: a bar cannot be two screens' at once, and a hand
 * without it is simply itself.
 */
export const attached$ = writable(null);

/**
 * **Where a music intent rides while a screen is attached.** `@stores/screens`
 * installs its cast once at boot — a `load` carries the session it builds from
 * the queue, a `step` is the screen's `skip`, `take` sends its `stop` — so this
 * file writes the hand's intent without importing the store that owns cues
 * (`screens.js` imports *this* file, and a cycle would be two stores each
 * waiting on the other's top level). `null` before that install: a test says
 * its own road, and a page that never loaded the screens has no cast to write.
 */
let ride_to_screen = null;
export const route_music = (send) => {
	ride_to_screen = send;
};

/** The track the queue last left, as `{id}` (`null` before the first) — the
 *  ranker's "what just ended" seed (`apps/rilti/suggest.js`'s `ask_of`). A
 *  fresh object each time, so a listener can act on every departure even when
 *  the same track is left twice. */
export const last$ = writable(null);

/**
 * **The play facts, said once each and in the order they were heard.**
 *
 * One fact per track start, sent when the queue leaves it (`report.js`), and
 * best effort by design — a play the box refuses must never stop the album.
 * The spine mints a fact's counter at commit, so two posts in flight can fold
 * in either order: nine two-second tracks stepped quickly used to come back out
 * of order. The chain is what makes "in the order they were heard" true; a
 * refusal is swallowed, so one lost fact never stops the music nor the facts
 * after it.
 */
let reporting = Promise.resolve();
const listening = plays((fact) => {
	reporting = reporting
		.then(() => fetchJson("/rilti/played", { body: fact, quiet: true }))
		.catch(() => {});
});

/** Hand the shell's one element the track the queue is on, and remember that
 *  this listen began now. */
function start(queue) {
	const track = track_of(queue);
	if (!track) return halt();
	// **the item being played is the one that was warmed** — its bytes are on
	// the wire in a scratch element, and that body is let go before the real
	// one asks for the same URL (`warm`; `blob_cache.rs` keeps no in-flight
	// entry, so two elements on one URL are two whole downloads)
	if (warming?.id === String(track.id ?? "")) cold();
	listening.started(track);
	// **A start is a new play, even when the record is the one the element
	// already holds** — `@stores/sound::play`'s `from` is that start. A queue's
	// place is the item: a step onto a record the line carries twice (a
	// playlist, *Play next* of the record already on) moved the queue and left
	// the element, and the wave, at the old second (the owner: *in rilti's own
	// player, prev/next work, but the seeker stays at the old position instead
	// of starting from the beginning*). `play` puts a held body at `0:00`
	// **before** asking it to play; a new body is let go and re-pointed instead,
	// which is also what keeps a finished track from being heard from its start
	// while the next is on the wire (`sound.js::re_ask`).
	sound_play(item_of(queue, track), { from: 0 });
}

/** The same start, awaited — [`take`] wants to seek the element only once the
 *  body it is seeking is the one loaded. */
async function start_and_wait(queue) {
	const track = track_of(queue);
	if (!track) return;
	// the same one-download rule as `start`: the taken item may be the warmed one
	if (warming?.id === String(track.id ?? "")) cold();
	listening.started(track);
	await sound_play(item_of(queue, track));
}

/**
 * **Take it with me** (`docs/vidni.md` §7.2) — detaching's useful sibling: the
 * hand adopts the session **at the echo's position**, starts its own element
 * there, and leaves the screen behind.
 *
 * **This is not a mirror.** While attached the hand's element is quiet, so
 * taking the music is a *move*: the queue is set on the screen's item, the one
 * element starts on that second, and the screen is sent home. There is one
 * player left playing, which is what walking out of a room with the music is —
 * the old "also play here" had two clocks and read as a mistake.
 *
 * `queue` is the queue shape (`apps/talebox/session.js::queue_of` folds the
 * wire's session into one). **D: replace this `stop` with `release`/home**
 * (§7.5): `stop` is the only verb this build has that puts a screen back to its
 * gear, and the seam is the one line below.
 *
 * **The wire is best effort; the local let-go is not** (§7.2). The `stop` is a
 * cast like any other — a page with no cast installed has no screen to send it
 * to, and a box that refuses it leaves the screen playing, which is the
 * screen's business. What this hand *is* is local, and it is one write:
 * `attached$` is the truth for *which screen*, so the hand's bar, the one open
 * reading (`@stores/screens`) and the reading's own facts (`@stores/bar`) all
 * close on that store's edge — no `stop`, and no `cast`, in the path.
 *
 * The send goes **first**, while the reading is still in hand: a press is
 * translated from the row this hand holds (`cast` → `press`), and letting go
 * first would close the very reading the act is read off.
 */
export async function take(queue, position = 0) {
	if (!queue || !track_of(queue)) return false;
	const screen = get(attached$);
	// **the panel's duplicate press is gone** (2026-11-28): `Empty it` writes
	// `release`, the same groups without the let-go, and this road is the one that
	// still says `stop` — a `stop` also detaches the hand (`hand.js::cast`), which
	// is exactly what taking the music with me means. (The design note this
	// replaced was *"D: replace this stop with release/home"*.)
	if (screen) ride_to_screen?.(screen, "stop");
	// **the local let-go, and it depends on nothing** (§7.2): one truth for which
	// screen, written here exactly as a detach writes it, so *take it with me* has
	// no second copy of "not attached" to keep in step
	attached$.set(null);
	const held = get(queue$);
	if (held && held.key !== queue.key) listening.left(get(sound), "stop");
	queue$.set(queue);
	await start_and_wait(queue);
	const at = Number(position);
	if (Number.isFinite(at) && at > 0) seek(at);
	return true;
}

/** Put the queue down: no bar, no element. The track that was on is the one the
 *  ranker hears about as "what just ended". */
function halt() {
	const track = track_of(get(queue$));
	if (track?.id) last$.set({ id: track.id });
	queue$.set(null);
	pause();
}

/**
 * **Open an album (or a playlist)**: its queue, on its first track, in the
 * shell's element. An album opened over a playing one leaves it as `stop` — a
 * hand left it, not a skip.
 */
export function begin(album) {
	begin_at(album, 0);
}

/**
 * **Open an album on one of its tracks**: the whole album is the queue and the
 * chosen track is where it is standing, so the bar can say `3 of 9` and the
 * rest plays on from there (`queue_at`). This is the row tap's road; the sleeve
 * tap is [`begin`], which is this same road at index 0.
 *
 * **While attached the hand's music is the screen's** (§7.2): a start is a
 * `load` to that screen and **nothing is started in the palm**. That is not a
 * mirror — it is the same player in another body — so the hand's own queue is
 * not touched: its bar is the screen's (`@stores/screens::remote$`), and what
 * it last played locally is what detaching hands back.
 */
export function begin_at(album, index) {
	const queue = queue_at(album, index);
	const screen = get(attached$);
	if (screen) return ride_to_screen?.(screen, "load", queue);
	if (get(queue$)) listening.left(get(sound), "stop");
	queue$.set(queue);
	start(queue);
}

/**
 * Previous/next, and the album's own end — forward past the last track stops;
 * back before the first does nothing.
 *
 * A track left for another is a `skip`, unless it is the one that ran out
 * (then it is `done`, and the fact carries where it was left).
 */
export function step(by) {
	const screen = get(attached$);
	if (screen) {
		// the session's next item is the screen's `skip`; B has no `previous`
		// intent, so back is the hand's own key doing nothing
		if (by > 0) ride_to_screen?.(screen, "skip");
		return;
	}
	const queue = get(queue$);
	if (!queue) return;
	const to = by > 0 ? next(queue) : previous(queue);
	if (!to) {
		if (by > 0) {
			// The album's own end: its last track ran out.
			listening.left(get(sound), "done");
			halt();
		}
		return;
	}
	listening.left(get(sound), finished(get(sound)) ? "done" : "skip");
	queue$.set(to);
	start(to);
}

/** Leave the album where it is: a `stop` fact, the element paused, no bar. */
export function stop() {
	listening.left(get(sound), "stop");
	halt();
}

/**
 * **Play next** (`docs/ui/rilti.md` §4.3, §7 C12): put a record after the album
 * — the tail the panel draws and the bar's place counts (`+ n`, `§3.9`). The
 * album is untouched: its records, its place and its cover are the queue, and
 * this rides behind them. Nothing is started; the record plays when the album
 * runs out, and not a moment before.
 */
export function play_next(entry) {
	const queue = get(queue$);
	if (!queue || !entry?.id) return false;
	queue$.set(queue_after(queue, entry));
	return true;
}

/**
 * **Drop it** — the panel's *After this* ✕ (`§4.5`): the entry at `at` leaves
 * the queue. Dropping the entry that is *on* is a skip with the hand's own
 * word: it is a `stop` fact, and the queue moves to the entry behind it — or
 * the album's end has come and the bar goes. **The place is the row's own**:
 * the same record queued twice is two rows, and pressing the ✕ on the past
 * copy must leave the playing one alone.
 */
export function drop_after(at) {
	const queue = get(queue$);
	if (!queue) return false;
	const cut = after_dropped(queue, at);
	if (cut === queue) return false;
	const was_on = queue.index === (queue.tracks?.length ?? 0) + at;
	if (!was_on) {
		queue$.set(cut);
		return true;
	}
	listening.left(get(sound), "stop");
	queue$.set(cut);
	const to = track_of(cut);
	if (to) start(cut);
	else halt();
	return true;
}

/**
 * **A track that plays out advances the queue — wherever you are.**
 *
 * Subscribed once, here, and not in the island: the island is destroyed on
 * every crossing, the sound is not, and a queue that only moved while rilti was
 * on screen stopped at the end of the song that happened to be playing (the
 * owner's report). `sound` says what happened; `departure` says whether it is
 * the queue's to answer; `step(1)` does the rest — the last track's own end
 * included, which is the `done` fact.
 *
 * **A sound heard in the palm while a screen is attached is not a session**
 * (§7.2): a voice note in a chunk, a clip in a chat, a sound from any other
 * island all play through this same one element, and none of them is a change
 * of what the room is watching. They leave the bed alone — no `load`, no
 * `pause`, no detach — so the gate is the attachment itself, not the record's
 * id: while attached there is no hand's session for an element to advance.
 */
sound.subscribe((s) => {
	if (get(attached$)) return;
	if (departure(get(queue$), s)) step(1);
});

/** **The card's arrows on this hand's own sound are this queue's** (`docs/vidni.md`
 *  §7.3) — `@stores/sound` may not import this store (this file imports it), so
 *  the palm's own pair is installed here: while no screen stands and a queue
 *  does, the OS's ⏮/⏭ are `step`'s own item either way — the same two verbs
 *  rilti's bar presses for that state (`Bar.svelte::go`), never a restart and
 *  never a dead next. `null` is a palm with no queue: a lone sound's ⏮ is its
 *  start and it has no next (`sound.js::arrow`). `prev`/`next` are the arrows a
 *  card may *draw* (`card.js::card_acts`): the ends of a list are not a ring, so
 *  a bar's own glyph is dimmed there and the card's is not drawn. */
route_own(() => {
	const queue = get(queue$);
	if (!queue || get(attached$)) return null;
	return { prev: !!previous(queue), next: !!next(queue), step };
});

// ── the next item, on the wire before the bar reaches it ──────────────
/**
 * **One item ahead, warming** — the bytes and the facts of the track the queue
 * will play next, taken while this one plays, so the transition does not wait
 * on the wire (the owner: *sound player should fetch next song and all info
 * needed on the playlist so the transition is as fast as possible*).
 *
 * Three rules, and they are the whole design:
 *
 * - **One item, never the list.** `next(queue)` is the only item warmed: a
 *   list is left wherever a person leaves it, and item nine's bytes are bytes
 *   nobody may hear — so this waits for `sound.playing`, and a pause lets the
 *   body go (`docs/offline.md`: media is not fetched for a track nobody plays).
 * - **Never the palm's element.** The bytes ride a scratch `Audio` minted
 *   here, `preload="auto"` and a `src`, and **`play()` is never called**: a
 *   media session belongs to the element that plays (`sound.js`'s one), so a
 *   prefetch that played would take the phone's card from the track that is
 *   on. It is never in the document, and holds no `src` again after [`cold`].
 * - **Abandonable.** [`cold`] drops the body (`removeAttribute("src")`, then
 *   `load()`): a pause, a stop, a new queue, and the step onto the item being
 *   warmed (which is now the real play — `blob_cache.rs` keeps no in-flight
 *   entry, so two elements on one URL are two whole downloads) all take it.
 *
 * The facts are the stores' own one-per-record caches (`@stores/facts`,
 * `@stores/peaks`): a view drawing the next item asks the same doors and joins
 * this answer, and an answer that lands after [`cold`] is still the cache's —
 * so they are not aborted.
 */
let warming = null

/** let the one item ahead go: its body is dropped, its facts stay cached */
function cold() {
	const was = warming
	warming = null
	if (!was?.el) return
	was.el.removeAttribute("src")
	try {
		was.el.load()
	} catch {
		/* nothing loaded to unload */
	}
}

/** warm the item this queue plays next, unless it is the record already on */
function warm(queue) {
	const after = next(queue)
	const track = after ? track_of(after) : undefined
	const id = String(track?.id ?? "")
	// **the record already on is not warmed**: its bytes are already streaming,
	// and a second element on the same URL is one download too many
	if (!id || id === String(get(sound).id ?? "")) return cold()
	if (warming?.id === id) return
	cold()
	warming = { id, el: null }
	// **its facts** — name, poster, length and the peaks a face draws — through
	// the same one-ask stores its own views use, so the answer is already here
	// when the bar reaches it
	void facts_of(id)
	void peaks_of(id)
	// **its bytes** — a scratch element over the element's own origin, never
	// `play()`ed and never adopted (the media session stays the palm's own)
	const Audio_ = globalThis.Audio
	if (typeof Audio_ !== "function") return
	const el = new Audio_()
	el.preload = "auto"
	el.setAttribute("preload", "auto")
	el.src = media_url(item_of(queue, track).src)
	warming.el = el
}

/** **Is the sound the queue's own item?** — one element plays a chat's note as
 *  readily as a list's track, and a note is not a queue playing: the item after
 *  it is not next, and nothing may be fetched behind it. */
const on_queue = (queue, s) =>
	!!queue && !!s && String(s.id ?? "") === String(track_of(queue)?.id ?? "")

/** **The one item ahead follows the queue and the sound** — warmed while the
 *  queue's item really plays, let go on a pause, a stop, a queue that moved, a
 *  note through the same element, or a screen that took the music. `sound`
 *  ticks four times a second, so this acts on the two edges only (which item,
 *  and whether it plays). */
let warm_edge = ""
sound.subscribe((s) => {
	const edge = `${s.id}:${s.playing}`
	if (edge === warm_edge) return
	warm_edge = edge
	const queue = get(queue$)
	if (!s.playing || get(attached$) || !on_queue(queue, s)) return cold()
	warm(queue)
})
queue$.subscribe((queue) => {
	const s = get(sound)
	if (!s.playing || get(attached$) || !on_queue(queue, s)) return cold()
	warm(queue)
})
