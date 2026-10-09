/**
 * **The mark for an island with something to say** (`docs/ui/chrome.md`,
 * "Home is the machine unfolded"): the owner's ask for home — the gears, each
 * island with something to say, with a bolded gear.
 *
 * One rule and one number. The rule is [`any_unread`], and it makes the mark
 * the member's and not the device's: it reads the news off the list view an
 * island already holds (tavla's `conversations`, `apps/tavla/store/views.js`,
 * and chunk's `views/notes`, `apps/chunk/store.js`), so reading a note on the
 * desktop clears the gear on the phone in the same breath it clears the bold.
 *
 * **One question, one box shape.** Each row answers for itself: the box folds
 * the member's watermark in and hands the row a flag. Tavla's box does it from
 * the member's `Seen` node (`slepau/tavla/src/conversation/view.rs::unread`);
 * chunk's does it from the per-note read the client writes when a note is open
 * in front (`slepau/chunk/src/db/mark.rs`). So the boundary is the row's own
 * id, never a second the client compares by — the client holds no watermark at
 * all, and there is one notion of "has news" in one function for both islands.
 * The shell hands that one answer to home's hero and the machine's corner gear
 * alike.
 *
 * The number is [`BOLD`], and it is what "bold" means on a gear. A gear's ink
 * is its outline — `Gears.svelte`'s `.gear` and `Machine.svelte`'s `.metal`
 * fill with the background and stroke with the island's own hue — so bold is
 * *more of that one line*, never a second mark drawn beside it. Nothing new is
 * invented: the machine's labels are already `font-weight: bold`, and this is
 * the same word said about the metal.
 */

/** How much heavier a gear with something to say is drawn: twice the outline,
 *  on home's hero, on the island's parked corner gear and on the launcher's
 *  own rack alike. One number, because two surfaces drawing one fact at two
 *  weights is two facts. */
export const BOLD = 2;

/**
 * **Does this row carry something the member has not read?** A row's own
 * answer, and the whole of the judgement: the box puts `unread` on the row
 * (`ViewType::Notes | Well | Graph | Edit`, `slepau/chunk/src/db/view.rs`),
 * and this reads it. On a note row it is that note; on a parent row it is that
 * note **or anything below it**, so a bold parent is honest for as long as a
 * child is new. A row with no flag (a view that never arrived, junk) is not
 * news — a gear that bolds because a fetch failed is a gear that lies. The
 * flag is the contract's `true|false|absent`, so only a literal `true` is news.
 */
export const has_news = (row) => row?.unread === true;

/**
 * **Is there anything here the member has not read?** `rows` are an island's
 * own list view, and every row answers for itself ([`has_news`]): tavla's
 * `conversations`, chunk's `views/notes`, and the well's children alike.
 *
 * An empty list or a view that never arrived is nothing to say, never a throw:
 * a gear is not bold because a fetch failed.
 *
 * **Not the drawer's dot's rule** (`apps/tavla/lib/rooms.js::row_unread`),
 * deliberately: that one also drops the room being read *in front*, because a
 * dot stands in that room and its watermark is being advanced as you look. A
 * gear stands on the machine and not in a room — and home is in no room at all
 * — so the gear says what the box says, and may hold its news for the beat
 * between a note opening and the read landing.
 */
export function any_unread(rows) {
	const list = Array.isArray(rows) ? rows : [];
	return list.some(has_news);
}
