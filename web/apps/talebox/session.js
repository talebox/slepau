/**
 * **The session, and the hand's drift** (`docs/vidni.md` §7.2, §7.7 B) — the
 * pure half of slice B, so the wire's session, the queue it came from and the
 * one correction a drifting hand writes are cells with no browser and no box in
 * the room.
 *
 * **The hand owns intent; the screen owns the clock.** A hand casts a `load`
 * whose `session` is `{id, kind, key, title, items, index}` — display fields
 * included, so a screen (and a second hand) can draw a bar without asking a
 * catalogue who a record is. From then on the hand writes one cue per action
 * (`play`, `pause`, `skip`, `seek`) and the screen echoes
 * `{session, index, position, duration, playing}`; a hand that reads itself
 * more than [`DRIFT_S`] out corrects with exactly one `seek`, no faster than
 * [`DRIFT_MIN_MS`] apart.
 *
 * The queue is the hand's (`@stores/queue`), and this file is the seam:
 * [`session_of`] turns what rilti is playing into the wire's session,
 * [`queue_of`] turns a session back into the same queue shape so "also play
 * here" can mirror it into the hand's own element, and [`next_of`] is what a
 * `skip` means — the session's next item, `null` at the end, never a wrap.
 */

/** The most items a session carries — the box's own bound
 *  (`db/cue.rs::SESSION_ITEMS_MAX`); a queue is clipped to it, and a session
 *  longer than this is not one this build writes. */
export const ITEMS_MAX = 100

/** How far the hand may drift from the screen before it writes one `seek`,
 *  seconds (§7.2's "~1.5 s"). */
export const DRIFT_S = 1.5

/** The floor between two corrections, ms — the codebase's habit for a repeated
 *  write (`sound.js` throttles the media session's position the same way). A
 *  buffering screen echoes the same second twice; it must not cause a storm. */
export const DRIFT_MIN_MS = 5_000

/** **The kinds a session may be** (§7.2) — and **a reel is the one whose items
 *  are not only tracks**: an album is music, a playlist is music, a reel is
 *  pictures, notes and clips too (§7.3). The item's own `kind` (below) is what
 *  the screen draws it as. */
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
		id: key ? `${kind}:${key}` : `${kind}:${title}`,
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
 * The cover is not on the wire (a session is ids and display fields), so it is
 * `null` here and the hand's own queue may still hold the real one.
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
		cover: null,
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

/** The title of the item a stage row names, given the session the hand holds. */
export const title_of = (session, index) => String(item_of(session, index)?.title ?? "")

/**
 * **The hand's expectation**: where it believes the screen is, anchored at an
 * intent. `{session, index, position, at, playing}` — `position` at `at`, and
 * the screen's own clock is `position + the seconds since` while playing.
 */
export const expect_of = ({ session = "", index = 0, position = 0, at = Date.now(), playing = true } = {}) => ({
	session: String(session ?? ""),
	index: Math.max(0, Math.trunc(Number(index) || 0)),
	position: Math.max(0, Number(position) || 0),
	at: Number(at) || Date.now(),
	playing: !!playing,
})

/** Where the expectation says the screen is at `at` — seconds. */
export function expected_at(expect, at = Date.now()) {
	if (!expect) return 0
	const elapsed = expect.playing ? Math.max(0, (Number(at) - expect.at) / 1000) : 0
	return Math.max(0, Number(expect.position) || 0) + elapsed
}

/**
 * **Where the bar is between two echoes** — the one arithmetic of a clock read
 * off a *sample*. An echo is `{position, at, playing}` and says only where the
 * element was at the moment it wrote; a hand's expectation is that same sample,
 * re-anchored by its own intent. While the sample is playing the bar is
 * [`expected_at`] (position + the seconds since its own `at`); a paused sample
 * does not tick, so its bar is the echo's own number.
 *
 * **The wire carries samples for liveness, the page carries the clock**
 * (`docs/vidni.md` §7.1): `@stores/screens::claim` repaints this on a local
 * tick, so a strip moves between pings without a frame being sent — and the
 * echo's cadence is free to be as slow as freshness needs.
 */
export const bar_at = (expect, echo, now = Date.now()) => {
	const sample = expect ?? echo
	if (!sample) return 0
	if (sample.playing) return expected_at(sample, now)
	return Math.max(0, Number(echo?.position ?? sample.position) || 0)
}

/** **Signed drift**, seconds: the echo's position against the expectation at the
 *  echo's own `at` (the screen's clock at the moment it wrote), so a slow
 *  socket is never mistaken for a drifting screen. */
export function drift_of(expect, stage) {
	if (!expect || !stage) return null
	return Number(stage.position) - expected_at(expect, Number(stage.at))
}

/**
 * **One correction, or none** — the rule §7.2 asks for.
 *
 * A correction is owed when the echo is more than [`DRIFT_S`] from the
 * expectation, the echo is of the same session and item, the screen agrees
 * about whether it is playing, and no correction has been written inside
 * [`DRIFT_MIN_MS`]. The correction seeks to where the hand believes the screen
 * should be **now** (`now`, not the echo's `at` — the seek lands at the screen
 * after the round trip).
 */
export function correction_of(expect, stage, { last = 0, now = Date.now() } = {}) {
	if (!expect || !stage) return null
	if (String(stage.session) !== expect.session) return null
	if (Number(stage.index) !== Number(expect.index)) return null
	if (!!stage.playing !== !!expect.playing) return null
	if (Math.abs(drift_of(expect, stage)) <= DRIFT_S) return null
	if (now - last < DRIFT_MIN_MS && last > 0) return null
	return { position: expected_at(expect, now) }
}

/**
 * **Fold the echo back into the expectation** — the hand re-anchors its clock
 * to the screen's own word while the two agree. A drift past the threshold is
 * left standing (so the correction can fire), and an echo of another item
 * re-anchors the hand to what the screen is actually doing (the screen's own
 * end of an album is the screen's to continue).
 */
export function accept(expect, stage) {
	if (!expect || !stage) return expect
	if (String(stage.session) !== expect.session || Number(stage.index) !== Number(expect.index))
		return expect_of({
			session: stage.session,
			index: stage.index,
			position: stage.position,
			at: stage.at,
			playing: stage.playing,
		})
	if (Math.abs(drift_of(expect, stage)) > DRIFT_S) return expect
	return { ...expect, position: Number(stage.position) || 0, at: Number(stage.at) || Date.now(), playing: !!stage.playing }
}
