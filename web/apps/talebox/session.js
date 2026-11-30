/**
 * **The list a bed names, and the queue it came from** (`docs/vidni.md` §7.2,
 * §7.7 B) — the pure half of slice B, so a resolved list, the queue behind it
 * and the arithmetic of a clock read off a *sample* are cells with no browser
 * and no box in the room.
 *
 * **The row names a list; the list's owner says what is in it.** The wire's bed
 * is `{kind, source}` (an album's shelf key, a playlist's `playlist:<id>`) or a
 * lone `record` — it carries **no items and no words**. A device resolves it
 * against the list's owner ([`list_of`]'s answer: `{kind, key, title, items}`),
 * and this file is the shape of that resolution: [`session_of`] folds a queue
 * into it, [`queue_of`] folds it back, and [`next_of`]/[`prev_of`] are what a
 * `skip` and the room's left arrow mean — the next item, `null` at the end,
 * never a wrap.
 *
 * **There is no mirror.** The row is state, written by whoever owns the fact
 * (a hand its intent, the device its clock), so a hand reads the row and
 * extrapolates ([`bar_at`]) — the drift corrector this file used to hold was a
 * second clock reconciling with the first, and §7.2 has one.
 */

/** **A session's identity** — `kind:key`, the one spelling a bar compares a
 *  hand's queue with a screen's list by (`docs/vidni.md` §7.2, §7.7 B). Three
 *  places used to build the string themselves (`session_of`'s `id`, the hand's
 *  `remote$`, rilti's bar); a drift there made the bar believe the hand was not
 *  on the album it was on. */
export const session_key = (kind, key) => `${String(kind ?? "")}:${String(key ?? "")}`

/** The most items a resolved list carries — the box's own old bound
 *  (`db/cue.rs::SESSION_ITEMS_MAX`), kept as a ceiling on what one resolution
 *  draws: a list longer than this is clipped, never carried whole. */
export const ITEMS_MAX = 100

/** **The kinds a queue may be** (§7.2) — an album, a playlist, and a **reel**: a
 *  slideshow is not a *bed* kind (the row's `bed.kind` is `album` or
 *  `playlist`), but a hand still plays one as a queue, and the act a load of one
 *  becomes is `show.list` (`cue.js::act_of`). */
export const KINDS = ["album", "playlist", "reel"]

/** The kinds a session item may name, when the hand knows one. A hint like the
 *  cue's (`docs/vidni.md` §4): the screen gates it against the record's probe, so
 *  a track that lies draws nothing rather than the wrong drawer. */
export const ITEM_KINDS = ["audio", "note", "raster", "raw", "vector", "video"]

const item_id = (track) => String(track?.id ?? "")

/**
 * **A queue, as the wire's session** — what rilti is playing, when the hand
 * casts it. `null` for a queue with no tracks (there is nothing to play).
 *
 * `items` carry the display fields a bar needs (`title`, `artist`, and
 * `duration` when the shelf knew it), because the screen must not have to
 * re-resolve a catalogue to say `2 of 9 · Night Ferry`. The session's `id` is
 * derived from the kind and the queue's key, so two hands casting the same
 * album cast the same session.
 */
export function session_of(queue) {
	const tracks = Array.isArray(queue?.tracks) ? queue.tracks : []
	const items = tracks
		.slice(0, ITEMS_MAX)
		.filter((t) => item_id(t))
		.map((t) => {
			const item = { id: item_id(t), title: String(t.title ?? ""), artist: String(t.artist ?? queue.artist ?? "") }
			// **the item's own kind rides the wire** (§7.3, C): a reel's picture
			// is drawn as a picture and its track as a sound, and the screen
			// needs the word before it fetches a catalogue row
			const kind = String(t.kind ?? "")
			if (ITEM_KINDS.includes(kind)) item.kind = kind
			const duration = Number(t.duration)
			if (Number.isFinite(duration) && duration > 0) item.duration = duration
			return item
		})
	if (!items.length) return null
	const kind = KINDS.includes(queue?.kind) ? queue.kind : "album"
	const key = String(queue?.key ?? "")
	const title = String(queue?.title ?? "")
	return {
		id: key ? session_key(kind, key) : session_key(kind, title),
		kind,
		key,
		title,
		items,
		index: place_in(queue?.index, items.length),
	}
}

/** One index clamped to a session's own items — a place is always one of them. */
function place_in(index, count) {
	const at = Math.trunc(Number(index ?? 0)) || 0
	return Math.min(Math.max(0, at), Math.max(0, count - 1))
}

/**
 * **A session, as the queue shape** — the inverse of [`session_of`], for
 * "also play here": the hand's element takes the same album, on the same item.
 *
 * **The sleeve is the caller's, when the caller has one.** A *wire* session is
 * ids and display fields and carries no cover, so a fold over one answers
 * `null`; but the same fold is what `hand.js::take_with_me` builds the palm's
 * queue with, out of the **resolved list** (`@stores/lists::items_of`'s answer
 * — `{kind, key, title, artist, cover, items}`, the shelf's or the playlist's
 * own picture), and a queue's cover is data the queue shape has
 * (`@stores/queue::queue_of`). Dropping it here made a taken album draw a
 * blank sleeve in rilti's bar (`Bar.svelte`'s `on_queue`). A caller with no
 * cover still gets `null` — a session off the wire is not given one it never
 * had.
 */
export function queue_of(session) {
	const items = Array.isArray(session?.items) ? session.items : []
	if (!items.length) return null
	const index = place_in(session?.index, items.length)
	const tracks = items.map((item) => {
		const track = { id: String(item?.id ?? ""), title: String(item?.title ?? "") }
		const kind = String(item?.kind ?? "")
		if (ITEM_KINDS.includes(kind)) track.kind = kind
		const duration = Number(item?.duration)
		if (Number.isFinite(duration) && duration > 0) track.duration = duration
		return track
	})
	return {
		kind: KINDS.includes(session?.kind) ? session.kind : "album",
		key: String(session?.key ?? ""),
		title: String(session?.title ?? ""),
		artist: String(items[index]?.artist ?? items[0]?.artist ?? ""),
		// **the list's own picture, when the caller handed one** (a resolved list,
		// never a wire session): a record id — the queue's cover is a record's
		// (`@stores/queue::queue_of`), and a blank is a blank sleeve
		cover: String(session?.cover ?? "") || null,
		tracks,
		index,
	}
}

/** The item a session stands on, or `null` when the index is not one of its
 *  own. */
export function item_of(session, index = session?.index) {
	const items = Array.isArray(session?.items) ? session.items : []
	const at = Math.trunc(Number(index ?? 0)) || 0
	return at >= 0 && at < items.length ? items[at] : null
}

/** **What a `skip` means** (§7.9's answered question): the session on its next
 *  item, or `null` at the end — an album is an album, not a ring. */
export function next_of(session) {
	const items = Array.isArray(session?.items) ? session.items : []
	if (!items.length) return null
	const at = place_in(session.index, items.length) + 1
	return at < items.length ? { ...session, index: at } : null
}

/** **The session's previous item** — the mirror of [`next_of`], and the same
 *  discipline: `null` at the first item, never a wrap (a list is not a ring,
 *  §7.3 — only a *pinned* reel goes round, and that is the screen's rule). It is
 *  what a television's left arrow means inside a song's first ten seconds
 *  (`stage.js::left_of`).
 */
export function prev_of(session) {
	const items = Array.isArray(session?.items) ? session.items : []
	if (!items.length) return null
	const at = place_in(session.index, items.length) - 1
	return at >= 0 ? { ...session, index: at } : null
}

/** `2 of 9` — the session's place, said beside the clock and never instead of
 *  it (`queue.js::place_of`'s rule, for the session the screen echoes). */
export const place_of = (session) =>
	Array.isArray(session?.items) && session.items.length
		? `${place_in(session.index, session.items.length) + 1} of ${session.items.length}`
		: ""

/** Where a clock sample says the thing is at `at` — seconds. `sample` is
 *  `{position, sampled_at, playing, duration?}`, which is exactly `bed`'s and
 *  `show`'s own clock on the row. **`sampled_at` is the device's own clock**: the
 *  instant the element read `position`, and the only clock the sample's
 *  arithmetic is allowed to use (`docs/vidni.md` §7.1, §7.6). `at` beside it on
 *  the row is the **box's merge stamp** — the order a write landed in, never a
 *  second to extrapolate from — and a sample with no anchor (`sampled_at` `0`, an
 *  intent like a hand's `seek`) does not tick.
 *
 *  A paused sample does not tick, so its bar is its own number. **A playing
 *  sample stops at its own length** (`duration`, when the row knows one): a screen
 *  that went quiet mid-track would otherwise count past the end for as long as
 *  nobody wrote a new row. */
export function expected_at(expect, at = Date.now()) {
	if (!expect) return 0
	const position = Math.max(0, Number(expect.position) || 0)
	if (!expect.playing) return position
	const sampled = Number(expect.sampled_at) || 0
	// **an intent is not a sample**: a second the device never anchored is a seek
	// the element has not reached yet, and ticking it would invent seconds the
	// room has not played
	if (!sampled) return position
	const elapsed = Math.max(0, (Number(at) - sampled) / 1000)
	const expected = position + elapsed
	const duration = Number(expect.duration)
	// a length nobody knows is no clamp, not a zero-length track
	return Number.isFinite(duration) && duration > 0 ? Math.min(expected, duration) : expected
}

/**
 * **Where a bar is between two rows** — the one arithmetic of a clock read off
 * a *sample*. The row's `bed`/`show` group is `{position, sampled_at, playing}`
 * and says only where the element was at the instant the **device** read it; a
 * hand reads that sample and extrapolates on the page's own tick. While it is
 * playing the bar is what [`expected_at`] says (position + the seconds since
 * `sampled_at`, never past the sample's `duration` when it knows one); a paused
 * sample does not tick, so its bar is the row's own number.
 *
 * **The wire carries samples for liveness, the page carries the clock**
 * (`docs/vidni.md` §7.1): `@stores/screens::claim` repaints this on a local
 * tick, so a strip moves between rows without a frame being sent — and the
 * device's cadence is free to be as slow as freshness needs. The row's own `at`
 * and the group's `at` are the **box's** merge stamps and are never read here:
 * extrapolating from a merge stamp is exactly the clock mix the one-clock pass
 * removed.
 */
export const bar_at = (expect, echo, now = Date.now()) => {
	const sample = expect ?? echo
	if (!sample) return 0
	if (sample.playing) return expected_at(sample, now)
	return Math.max(0, Number(echo?.position ?? sample.position) || 0)
}

/**
 * **A published second only stands or climbs while its sample does** — the one
 * rule between two folds of the same bar (`@stores/hand::hold` keeps the memory,
 * per device and clock group).
 *
 * **A pause is a word, not a measurement** (`docs/vidni.md` §7.1: the device
 * writes the clock, the hand writes the intent). The box merges the word onto
 * the screen's **last clock sample**, so the merged row's second is older than
 * the line the hand has already drawn — and drawn as it is, the bar stands
 * back for the one publish before the screen's own echo lands with the real
 * one (measured 2026-11-25 on the bar: `data-position` `127 → 122 → 127` in
 * 40 ms, the head falling 5.35 s: the owner's *cursor jumps back then forward
 * again*).
 *
 * `last` is `{key, at}`: **the box's own sample** the last publish was drawn from
 * (`bed.sampled_at`, or the second itself when the anchor is an intent) and the
 * second this page published for it. `key` is an **identity, never a clock** — two
 * keys are compared for equality and nothing is subtracted — so a merge that leaves
 * `sampled_at` where it stood is the *same* sample, and a device echo that moves it
 * is a new one. **A sample is what may move a bar back**, and a word is not: an act
 * that names a second of its own (a seek, a skip's fresh body) is drawn as it is,
 * behind or ahead, which is what keeps a paused drag following the press
 * (`@stores/hand::hold` releases the hold for exactly those acts).
 */
export const bar_held = (last, key, at) => (key === last?.key && at < Number(last.at) ? Number(last.at) : at)


