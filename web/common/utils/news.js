/**
 * **The mark for an island with something to say** (`docs/ui/chrome.md`,
 * "Home is the machine unfolded"): the owner's ask for home — the gears, each
 * island with something to say, with a bolded gear.
 *
 * One rule and one number. The rule is [`any_unread`], and it makes the mark
 * the member's and not the device's: it reads the box's own `unread` off the
 * list view an island already holds (this slice: tavla's `conversations`,
 * `apps/tavla/store/views.js`), so reading a room on the desktop clears the
 * gear on the phone in the same breath it clears the dot.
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
 * Is there anything here the member has not read? `rows` are an island's own
 * list view — tavla's `conversations`, whose every row carries the box's own
 * `unread` (`slepau/tavla/src/conversation/view.rs::unread`, derived from the
 * member's `Seen` watermark). A view that never arrived, an empty list or
 * junk is nothing to say, never a throw: a gear is not bold because a fetch
 * failed.
 *
 * **Not the drawer's dot's rule** (`apps/tavla/lib/rooms.js::row_unread`),
 * deliberately: that one also drops the room being read *in front*, because a
 * dot stands in that room and its watermark is being advanced as you look. A
 * gear stands on the machine and not in a room — and home is in no room at
 * all — so the gear says what the box says, and may hold its news for the
 * beat between opening the last unread room and the watermark landing.
 */
export function any_unread(rows) {
	return (Array.isArray(rows) ? rows : []).some((r) => !!r?.unread);
}
