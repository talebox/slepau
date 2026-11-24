/**
 * **What a row's `⋯` is about, and what the picker says about it** — the pure
 * half of `Menu.svelte` (`docs/ui/rilti.md` §3.7, §3.8), held without a DOM.
 *
 * A `⋯` is one component with two poses and two steps: the menu's rows, then
 * the picker's question. What it needs to know is *what the press is about* —
 * one record with the album it is on, or a whole album with all its ids — and
 * the two sentences that name it. Those are strings and a set of ids, so they
 * are decided here and drawn there: two surfaces (a rail's row and an album's
 * list) open the same picker and it cannot say two different things.
 *
 * Dependency-free on purpose, like `playlists.js` and `drill.js`: `node --test`
 * holds the copy, and the component owns the anchor, the pose and the write.
 */
import { count_said } from "./drill.js";

/**
 * **A track's menu**: the record itself, its album for the subject line, and
 * the one id the picker would put on a list. `album` also gives the surface
 * its way back — the album page's own row says nothing about going there
 * (you are standing on it), a list's row would.
 *
 * **…and the tail's entry** (`after`, `docs/ui/rilti.md` §4.3, §7 C12): *Play
 * next* queues the record itself, built where the album and the track are both
 * in hand — never re-found by id at the press, which would be a second fold of
 * what the shelf already says.
 */
export const track_subject = (album, track) => ({
	kind: "track",
	title: track.title,
	detail: album.title,
	ids: [track.id],
	after: queued(track, album),
});

/**
 * **A record as the hand's tail holds it** (`@stores/queue`'s `after`, §7
 * C12): the id, the kind, and the two names the panel's row says — *Venus ·
 * ARTPOP* — so a row drawn an hour later still knows what it is without the
 * shelf that gave it. The album is passed when the caller has it; a list's
 * row may know only the name its own record carries.
 */
export const queued = (track, album = {}) => ({
	id: track?.id ?? "",
	kind: String(track?.kind || "audio"),
	title: track?.title ?? "",
	artist: album?.artist ?? track?.artist ?? "",
	album: album?.title ?? track?.album ?? "",
});

/** **An album's menu**: the whole record and the count under the subject —
 *  `“Night Ferry” · 9 tracks` (§3.7's album variant) — and every track's id in
 *  the album's own order: *Add 9 tracks from “Night Ferry” to…* is one press on
 *  the picker, not nine. **The artist is the rail's own line**, not repeated in
 *  the subject (audit row 16b). */
export const album_subject = (album) => ({
	kind: "album",
	title: album.title,
	detail: count_said(album.tracks?.length ?? 0),
	ids: (album.tracks ?? []).map((track) => track.id),
});

/** The menu's subject line, quiet over the rows: `“Bell Buoy” · Night Ferry`
 *  (`§3.7`'s `.72em muted, the subject`). */
export const subject_said = (subject) => `“${subject.title}” · ${subject.detail}`;

/** **The picker's head** — what the press would do, in one sentence: a
 *  track's *Add “Bell Buoy” to…*, an album's *Add 9 tracks from “Night Ferry”
 *  to…* (the count is the press's own fact, `count_said`'s one plural). */
export const picker_said = (subject) =>
	subject.kind === "album"
		? `Add ${count_said(subject.ids.length)} from “${subject.title}” to…`
		: `Add “${subject.title}” to…`;

/** **A picker's row already carries it**: the design's one extra line under
 *  the facts, so a filled tick is a sentence and not only a colour. */
export const ON_IT = "on it";
