/**
 * **The mark for an island with something to say** (`docs/ui/chrome.md`,
 * "Home is the machine unfolded"): the owner's ask for home — the gears, each
 * island with something to say, with a bolded gear.
 *
 * One rule and one number. The rule is [`any_unread`], and it makes the mark
 * the member's and not the device's: it reads the news off the list view an
 * island already holds (this slice: tavla's `conversations`,
 * `apps/tavla/store/views.js`, and chunk's `views/notes`,
 * `apps/chunk/store.js`), so reading a room on the desktop clears the gear on
 * the phone in the same breath it clears the dot.
 *
 * **One question, two box shapes.** Tavla's box folds the member's watermark
 * into a per-row `unread` (`slepau/tavla/src/conversation/view.rs::unread`),
 * so a row answers for itself. Chunk's notes carry a `modified` second, and
 * the member's **own place** rides beside them (`views/mark`,
 * `apps/chunk/store.js`), so the client compares — a note that moved past the
 * place is unread. Both roads leave one notion of "has news" in one function,
 * and the shell hands the one answer to home's hero and the machine's corner
 * gear alike.
 *
 * The number is [`BOLD`], and it is what "bold" means on a gear. A gear's ink
 * is its outline — `Gears.svelte`'s `.gear` and `Machine.svelte`'s `.metal`
 * fill with the background and stroke with the island's own hue — so bold is
 * *more of that one line*, never a second mark drawn beside it. Nothing new
 * is invented: the machine's labels are already `font-weight: bold`, and this
 * is the same word said about the metal.
 */

/** How much heavier a gear with something to say is drawn: twice the outline,
 *  on home's hero, on the island's parked corner gear and on the launcher's
 *  own rack alike. One number, because two surfaces drawing one fact at two
 *  weights is two facts. */
export const BOLD = 2;

/**
 * **Is there anything here the member has not read?** `rows` are an island's
 * own list view; `place` is the member's own mark, when the island's rows do
 * not carry a flag of their own.
 *
 *   - **no `place`** — the rows answer for themselves (tavla's
 *     `conversations`, whose every row carries the box's own `unread`,
 *     `slepau/tavla/src/conversation/view.rs::unread`, derived from the
 *     member's `Seen` watermark);
 *   - **`place` is `null`** — the member has never marked, so everything is
 *     new (`slepau/chunk/src/db/mark.rs::DB::since` reads the same);
 *   - **`place` is a second** — a note whose `modified` is **past** it is
 *     unread (chunk's `views/notes`).
 *
 * A view that never arrived, an empty list or junk is nothing to say, never a
 * throw: a gear is not bold because a fetch failed.
 *
 * **Past, not at-or-after.** The place names the newest second the member has
 * been shown — an exclusive upper bound, "everything stamped at or before it
 * is shown" — so a note stamped in that very second is one they have already
 * seen. The box reads the same number the same way
 * (`slepau/chunk/src/db/mark.rs::DB::since` compares strictly past, as does
 * tavla's own `unread`, strictly after the watermark's node on the head
 * path): one number, one meaning, so the box and the gear give the same
 * answer for the same note at the same second. The price, pinned rather than
 * papered over (`docs/notes.md`, "What is new for me"): a note stamped in the
 * mark's own second, landing *after* the mark was taken, does not bold the
 * gear — the mirror of the inclusive reading, which over-reports a catch-up
 * member's gear for ever, and a permanently bold gear is no gear at all.
 *
 * **Not the drawer's dot's rule** (`apps/tavla/lib/rooms.js::row_unread`),
 * deliberately: that one also drops the room being read *in front*, because a
 * dot stands in that room and its watermark is being advanced as you look. A
 * gear stands on the machine and not in a room — and home is in no room at
 * all — so the gear says what the box says, and may hold its news for the
 * beat between opening the last unread room and the watermark landing.
 */
export function any_unread(rows, place) {
	const list = Array.isArray(rows) ? rows : [];
	// Tavla: every row carries the box's own flag.
	if (place === undefined) return list.some((r) => !!r?.unread);
	// Chunk: the member's own place judges the notes it rides beside. `null` is
	// a mark never written — everything is new. A place that is no number
	// (junk) is read the same way rather than thrown over.
	if (place === null) return list.length > 0;
	const at = Number(place);
	return Number.isFinite(at)
		? list.some((r) => Number(r?.modified) > at)
		: list.length > 0;
}
