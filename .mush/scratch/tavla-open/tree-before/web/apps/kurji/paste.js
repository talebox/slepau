/**
 * **What a paste into the library is** — the household rule
 * (`common/clipboard.js`'s `decide`) as this screen refines it.
 *
 * The library ingests *files*, and that is the whole of it:
 *
 * - a pasted file, or a path list the shell read, is the same ingest a drop
 *   takes (`Room.svelte::land_drops` — one batch, one card, the fence);
 * - **words have no home here**, short or long, so the guard is deliberately
 *   not refined: both `words` and `insert` are one honest `say`
 *   (`docs/notifications.md`'s budget — a sentence, not a silence). A note or
 *   a chat is where words go;
 * - a path list with no shell to read it keeps the rule's own refusal
 *   (`paths_no_shell`: a browser page has no such power).
 *
 * Pure and DOM-free, so `paste.test.js` holds every leg without a browser —
 * `Room.svelte::paste` is then a thin router (notice, or the ingest door).
 */

import { NOTICE, decide } from "../../common/clipboard.js";

/**
 * `clip` is `common/clipboard.js`'s `read_clipboard` answer; `can_read_paths`
 * is whether a shell's read-a-path door is here at all. `null` when there is
 * nothing to do, and then the screen does nothing — not even a notice.
 */
export const pasted = ({ clip, can_read_paths = false } = {}) => {
	const call = decide({ clip, can_read_paths });
	if (!call) return null;
	if (call.action === "words" || call.action === "insert")
		return { action: "say", why: "words_no_home", text: NOTICE.words_no_home };
	return call;
};
