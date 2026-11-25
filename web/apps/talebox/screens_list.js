/**
 * **The screens under *you*** — one `stage` row, read as the line a hand sees
 * (`docs/vidni.md` §7.1, §7.13): *which screen*, *what it is playing*, and
 * *where in it*.
 *
 * This is the hand's half of the room's list, and it is deliberately thin: the
 * row is a **sample** (`bed`/`show` carry `position` + `at`), never a stream, so
 * the clock here is `session.js::bar_at`'s arithmetic on the page's own tick.
 * The words are the **list's owner's** — `@stores/screens::items_of` resolves an
 * album or a playlist to its items, `@stores/facts` names a lone record — and
 * nothing here is a second catalogue (§7.2).
 *
 * The row's own questions are `cue.js`'s — `active_of` (*is a sound coming out
 * of it*), `holds_of` (*is there something on it at all*, which decides whether
 * the row is a wave and a transport or a name), `channel_of` (*which group names
 * it*) and `press_of` (*which act its one glyph sends*). This file is only the
 * **words**: a title, who it is by, the place in the list.
 */
import { facts_of } from "@stores/facts";
import { items_of } from "@stores/screens";
import { chunk_owned } from "./stage.js";
import { channel_of, listed, named_of } from "./cue.js";
import { item_of, place_of } from "./session.js";

/**
 * **What one row says**, resolved into words: the title of what is on it, who it
 * is by (a list's own title for a record on a list; a lone record has none —
 * the facts door carries no artist), the place in the list (`2 of 9`), the record
 * a face is asked of, and the length. A row
 * that names a list asks its owner **once** — `items_of` caches per list for the
 * page's life — and a lone record asks `@stores/facts` once per id, exactly as a
 * pill does. **The clock is not here**: a row is a sample, so where it stands is
 * `session.js::bar_at`'s arithmetic at render, on the page's own tick.
 *
 * `{title, by, place, of, record, kind, duration}`; every field is `""`/`0`
 * rather than missing, so a caller can draw before anything lands, and `of` is
 * the resolved list's length (the press fold's own input: a list this page has
 * not read names no next item, `press.js::press_act`). The row's own
 * questions — *is there something on it*, *which channel*, *which press* — are
 * `cue.js`'s (`holds_of`, `channel_of`, `press_of`), because they are readings of
 * a row and not of a catalogue.
 */
export async function row_words(row) {
	const chan = named_of(row);
	const duration = Number(chan.duration) || 0;
	const out = { title: "", by: "", place: "", of: 0, record: "", kind: "", duration: 0 };
	if (listed(chan)) {
		const list = await items_of({ kind: chan.kind, source: chan.source });
		const item = list ? item_of({ ...list, index: chan.index }) : null;
		return {
			...out,
			title: String(item?.title ?? ""),
			by: String(list?.title ?? item?.artist ?? ""),
			place: list ? place_of({ ...list, index: chan.index }) : "",
			// **the length the press fold steps within** (`press_act`'s `of`): a list
			// this page has not read is `0`, and then it names no next item
			of: list?.items?.length ?? 0,
			record: String(item?.id ?? chan.record ?? ""),
			kind: String(item?.kind ?? ""),
		};
	}
	const record = String(chan.record ?? "");
	// **a note is chunk's record** (`stage.js::chunk_owned`): kurji's facts door can
	// only answer "no such record" to its id, so the ask is skipped and the kind the
	// row already carries is the whole of what a row can say (`@stores/bar`'s rule,
	// said here for the same reason).
	const facts = record && !chunk_owned(chan.kind) ? await facts_of(record) : null;
	return {
		...out,
		title: String(facts?.name ?? ""),
		// **no `by` for a lone record, and that is the honest column**: the facts
		// door's `Facts` has never carried an `artist` (or an `album`) — it is
		// `name`, kind, mime, bytes, duration, width, height, pages, poster,
		// peaks, transcript, public — and the roster's own row vocabulary carries
		// no artist either (a bed names `{kind, source, record}`, never a name).
		// The field was read but permanently empty; adding one is a wire change
		// this screen does not get to make, so the column is deleted and `by`
		// stays the shape's empty string (a caller can draw before the list
		// lands). A record that is *on a list* still says who it is by, from the
		// list's own title/artist above.
		record,
		// the record's own kind when its facts answered (a lone record's bed carries
		// none), else the cue's word — never an empty one that reads *something*
		kind: String(facts?.kind || chan.kind || ""),
	};
}
