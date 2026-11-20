/**
 * **The album queue** — one album, in filename order, played through.
 *
 * Pure: no socket, no `<audio>`, no store (`docs/rilti.md` §1: the queue is
 * the device's, never a fact), so `node --test` holds it without a DOM
 * (`queue.test.js`).
 *
 * The order is the shelf's (`slepau/rilti/src/shelf.rs` folds it on the box);
 * this file only says which track is next and what the shell's one player is
 * handed. It does not loop and does not shuffle: slice 1 is one album to its
 * end.
 */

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
	kind: "audio",
	title: track.title,
	artist: album.artist,
	album: album.title,
});

/** The queue a tap on an album opens: the album, on its first track (`null`
 *  when the album has none, which is a shelf of zero tracks). */
export const queue_of = (album) => ({
	album,
	index: album?.tracks?.length ? 0 : null,
});

/** One step, or `null` when it would leave the album. */
function step(queue, by) {
	if (queue?.index == null) return null;
	const at = queue.index + by;
	return at >= 0 && at < (queue.album?.tracks?.length ?? 0)
		? { ...queue, index: at }
		: null;
}

/** The queue on the next track, or `null` when the album is over. */
export const next = (queue) => step(queue, 1);

/** The queue on the track before, or `null` at the first one — no wrap: an
 *  album is an album, not a ring. */
export const previous = (queue) => step(queue, -1);

/** The track the queue is on, or `undefined` for an empty/torn queue. */
export const track_of = (queue) => queue?.album?.tracks?.[queue.index];

/**
 * Did the sound **play out**, or merely pause?
 *
 * `@stores/sound` clears nothing on `ended`; it sets `playing: false` and
 * leaves the clock at the duration (`sound.js`'s `ended` listener). So "played
 * out" is the clock at the end of a real body. A duration of `0` is "no length
 * known yet", never "finished" — a track whose length never arrived stops the
 * album rather than skipping it, because skipping on no evidence is the worse
 * miss.
 */
export const finished = (sound) =>
	!!sound &&
	sound.playing === false &&
	sound.duration > 0 &&
	sound.position >= sound.duration - 0.25;
