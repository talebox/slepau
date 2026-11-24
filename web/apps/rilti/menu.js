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
import { artist_name } from "./browse.js";
import { count_said } from "./drill.js";

/**
 * **A track's menu**: the record itself, its album for the subject line, and
 * the one id the picker would put on a list. `album` also gives the surface
 * its way back — the album page's own row says nothing about going there
 * (you are standing on it), a list's row would.
 */
export const track_subject = (album, track) => ({
	kind: "track",
	title: track.title,
	detail: album.title,
	ids: [track.id],
});

/** **An album's menu**: the whole record, its artist and count under the
 *  subject, and every track's id in the album's own order — *Add 9 tracks from
 *  “Night Ferry” to…* is one press on the picker, not nine. */
export const album_subject = (album) => ({
	kind: "album",
	title: album.title,
	detail: [artist_name(album.artist), count_said(album.tracks?.length ?? 0)].join(" · "),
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
