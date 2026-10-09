/**
 * The write path's pure half — the decisions the room's autosave makes,
 * out of the component and under test (`save.test.js`), the way `rail.js`
 * holds the rail's rules and `engine.js` the sweep's.
 *
 * The invariant is one sentence: **no write may replace a question newer
 * than the one it was written from.** The record carries its own version
 * (`View::edits`, bumped by every write); a question travels with the
 * version it was written from (`at`); the door refuses a stale one with
 * `409` and the fence's own sentence (`VIEW_MOVED`). This module says what
 * the loop does with that:
 *
 * - `write_plan` — what to put on the wire, and the three cases where
 *   nothing goes: the record already says it (`skip`), this loop has a
 *   write in the air (`waiting`: a second PATCH would carry the same `at`
 *   and refuse itself), or the record has moved **past the version the
 *   question was written from** (`stale`: the write would replace a newer
 *   question, so it is refused and the question stays pending — a `409`
 *   has already re-read and said so; the person's next edit re-bases).
 *   "The record already says it" is the **door's own reading**, not a
 *   spelling (`asked_shape`/`saved_shape` below): `Edit::is_identity`
 *   compares *decoded* values, so a group the body doesn't name is that
 *   group empty and a `near` cut is an `f32` — and a guard that compared
 *   the raw objects re-PATCHed a body the door kept answering as an
 *   unchanged record, once a second, forever (2026-09-26).
 * - `landed` — whether a PATCH's answer may become the record on hand. An
 *   answer that is *not* newer than the record (a body that arrived out of
 *   order) is refused; adopting it would set the room's record — and its
 *   "saved" — from an older question.
 * - `moved`/`save_line` — a `409` means the record moved under the
 *   question: re-read, say so, and don't re-send; and every refusal owes a
 *   word that says why, in the door's own words (`refusal_line`, the house
 *   idiom).
 * - `mint_membership` — what naming a `+` scratch keeps. The head counts a
 *   typed tail as a filter the moment it is typed (`docs/room.md` §3), so
 *   the mint crystallizes it into the librarian's own words, deduped the
 *   way the box dedupes (a word already asked — `word_of`'s lower case —
 *   is one condition, not two). Keeping the tail *out* of the count was
 *   the other honest fix; it was rejected because the count the person
 *   watched while typing is the question they meant, and a scratch that
 *   showed 412 and then saved 1,078 is the loss the audit found.
 *
 * The clock is part of the question (`docs/room.md` §3: `{membership, q,
 * clock, order, layout}`) and it rides the record's own `clock` field, so
 * a When-clock pick with no date filter is no longer read as "saved" and
 * reset on reload. A date filter's own clock still wins where one exists —
 * that is the filter's meaning; the record's field is the fallback the
 * question reads when no filter names one.
 */
import {
	clock_of,
	empty_membership,
	filter_sig,
	filters_of,
	folder_list,
	group_list,
	group_of,
	is_word_filter,
	layout_wire,
	make_filter,
	read_filter,
	refusal_line,
	refusal_status,
	shape_of,
	toggle_filter,
	word_of,
} from "./views.js"

/** One condition as the box's own decode reads it — `filter_sig`'s
 * reading (type, word, detent, payload; keys sorted), with the one field
 * the wire stores at its own width: a `near` clause's `threshold` is an
 * **`f32`** (`slepau/kurji/src/db/views.rs`'s `Filter::Near`), so the
 * record answers the cosine a bar drag handed over *rounded*. A
 * comparison on the raw `f64` demands a write the door answers as an
 * unchanged record — forever (`Edit::is_identity` is the door's own
 * reading, and this is the room's side of it). */
const wire_filter = (f) => {
	const read = read_filter(f)
	const cut = read.type === "near" ? read.value?.threshold : null
	if (read.unreadable || cut == null) return filter_sig(f)
	return filter_sig({ ...f, value: { ...read.value, threshold: Math.fround(cut) } })
}

/** The membership as the wire reads it: the three groups and the two
 * folder lists, each always a list — a key the question doesn't carry is
 * that group **empty**, exactly as the door decodes it — and every
 * condition by [`wire_filter`]. */
const wire_membership = (m) => ({
	all_of: group_list(m, "all_of").map(wire_filter),
	any_of: group_list(m, "any_of").map(wire_filter),
	none_of: group_list(m, "none_of").map(wire_filter),
	folders: folder_list(m, "folders"),
	folders_out: folder_list(m, "folders_out"),
})

/** One shape, read the same way on both sides — the guard asks the door's
 * own question ("does the record already say this?", `Edit::is_identity`),
 * so a *spelling* is never a reason to write. */
const shape_of_question = ({ membership, shape, group, order, clock }) =>
	JSON.stringify({
		membership: wire_membership(membership),
		shape,
		group: group ?? "",
		order: order ?? "newest",
		clock: clock ?? "taken",
	})

/** The question as the record must hold it, one string to compare — read
 * as the wire reads it ([`wire_membership`]), or a question the record
 * already says would read as unsaved forever. `q` is deliberately absent:
 * the live tail is transient (`engine.js`'s `question_key` carries it,
 * this does not) — a tail is not a saved thing until naming crystallizes
 * it (`mint_membership`). */
export const asked_shape = (q) =>
	shape_of_question({
		membership: q.membership,
		shape: q.layout,
		group: q.group,
		order: q.order,
		clock: q.clock,
	})

/** The same reading off the record, exactly as `Room`'s `question_of`
 * builds it: a date filter's clock first, the record's own `clock` field
 * second, `taken` last — the one `Clock`'s absent-default is. */
export const saved_shape = (v) =>
	shape_of_question({
		membership: v.membership,
		shape: shape_of(v.layout),
		group: group_of(v.layout),
		order: v.order,
		clock: clock_of(v.membership, v.clock ?? "taken"),
	})

/**
 * What the persistence loop should put on the wire, pure.
 *
 * - `view` — the record as this room holds it, `null` for the `+` scratch
 *   (which persists nothing: naming is the mint, `docs/room.md` §1).
 * - `question` — the live question.
 * - `sent` — what this loop already knows about the write: `{at,
 *   in_flight}`. `at` is the record generation the owed question is
 *   **written from** (a fresh edit is written from the record the room
 *   holds; our own landed write advances it); `in_flight` says a PATCH is
 *   already out. `null` means a fresh question with no base yet.
 *
 * → `{skip, waiting, stale, at, patch}`. `skip` is "send nothing":
 * `waiting` is the write in the air (keep the pending question), `stale`
 * is *the record has moved past the version the question was written
 * from* — a write now would replace a newer question, so it is refused
 * and the question stays pending until the person's next edit re-bases it
 * on the record re-read after the `409`. A patch always carries `at` —
 * the version it is written from — beside the question itself.
 */
export const write_plan = ({ view, question, sent = null } = {}) => {
	if (!view) return { skip: true, waiting: false, stale: false, at: null, patch: null }
	const at = view.edits ?? 0
	if (sent?.in_flight) return { skip: true, waiting: true, stale: false, at, patch: null }
	// The record moved under the question: the version the person holds is
	// behind it, and no write of this question may replace what is newer.
	if (sent?.at != null && at > sent.at)
		return { skip: true, waiting: false, stale: true, at, patch: null }
	if (asked_shape(question) === saved_shape(view))
		return { skip: true, waiting: false, stale: false, at, patch: null }
	return {
		skip: false,
		waiting: false,
		stale: false,
		at,
		patch: {
			at,
			membership: question.membership,
			layout: layout_wire(question.layout, question.group, view.layout?.name),
			order: question.order ?? "newest",
			clock: question.clock ?? "taken",
		},
	}
}

/**
 * A PATCH's answer is the whole record at its new generation — adopt it
 * only when it is **newer** than the record on hand. `edits` is the one
 * door every write bumps (`DB::persist_view`), so the comparison is the
 * record's own rule, not a second clock; an answer that is not newer (a
 * body that crossed a later one) leaves the record — and therefore the
 * room's "saved" — alone. A failed re-read (`null`) changes nothing.
 */
export const landed = (view, answer) =>
	answer && (answer.edits ?? 0) > (view?.edits ?? 0) ? answer : view

/**
 * The record a fresh `views` listing offers this room, or the record on
 * hand — how a second tab's edit, or another window's fence, reaches this
 * one **before** a write is refused.
 *
 * A view write broadcasts `views` (`views_patch`, `views_fence`), and the
 * listing that follows carries the moved record. The record's own version
 * decides, exactly as a PATCH answer's does (`landed`: `edits` is the one
 * door every write bumps), so a listing that crossed this room's own write
 * can never rewind it; a listing that doesn't name the view, or a body
 * that isn't a list, changes nothing.
 *
 * `owed` is whether this room holds a question the record doesn't: an edit
 * not yet written, a write in the air, or a question left pending by a
 * `409`. The listing is then **not** adopted — the person's question stays
 * exactly as it is, and the "narrowed — not saved" line stands until their
 * next edit writes it from the record a refusal re-read. The caller hands
 * the same question the head calls `dirty`.
 */
export const listed_record = (view, list, owed) => {
	if (!view || owed) return view
	const fresh = (Array.isArray(list) ? list : []).find((v) => v?.id === view.id)
	return fresh ? landed(view, fresh) : view
}

/** Whether a refusal was the record moving under the question — `409`,
 * `VIEW_MOVED`. The loop re-reads and says the door's sentence when it
 * was, and **never re-sends**: the plan goes `stale` and the question
 * stays pending until the person's next edit re-bases it. */
export const moved = (err) => refusal_status(err) === 409

/** The word a refused save owes: the act, then the door's own sentence
 * (`refusal_line`) — never bare "error", which says nothing. */
export const save_line = (err) => refusal_line("Couldn't save this view", err)
/**
 * The membership a `+` scratch mints with: the question's membership, plus
 * the typed tail crystallized into `text` filters — the same condition
 * Enter writes (`Rail.svelte`'s `type_words`), so what the head counted
 * while the person typed is what the view holds after naming. A word the
 * question already asks is one condition, never two (the box's own dedupe:
 * lower-cased `word_of`, the case it was written in kept).
 */
export const mint_membership = (question) => {
	const membership = question?.membership ?? empty_membership()
	const held = new Set(
		filters_of(membership)
			.filter(({ filter }) => is_word_filter(filter))
			.map(({ filter }) => word_of(filter).toLowerCase()),
	)
	let m = membership
	for (const word of String(question?.q ?? "")
		.split(/[,\s]+/)
		.filter(Boolean)) {
		if (held.has(word.toLowerCase())) continue
		held.add(word.toLowerCase())
		m = toggle_filter(m, make_filter("text", word))
	}
	return m
}
