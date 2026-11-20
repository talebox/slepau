/**
 * **The cue** (`docs/vidni.md` §2, §5.7) — the one row a hand writes and a
 * screen obeys, as pure rules, so the wire's shape, the order and the gate are
 * testable with no browser and no box in the room.
 *
 * The row is `{verb, record?, kind?, at, from}` on chunk's resource table
 * (`screens/{device}`), and this module is the only place the browser spells
 * it: `web/apps/talebox/cue.test.js` holds the cells, and
 * `@stores/screens` is the store that holds the socket.
 *
 * Three rules, and no fourth (the Rust half is `slepau/chunk/src/db/cue.rs`;
 * the verb list is the one thing spelled twice — a closed word is worth a
 * copy in each language, and both are pinned by their own cells):
 *
 * - **The verb is a closed word.** `play` names a record; `pause`, `skip` and
 *   `stop` are the three things a hand may do to a screen; `here` is the
 *   screen saying it is up; `refused` is its answer to a row it cannot obey.
 * - **Later wins**, by `(at, from)` — no queue and no merge. The row read is
 *   the row that holds the pen, so a second hand's write is told apart from
 *   the first's by `from` and by nothing else.
 * - **The sender's `kind` is a hint, never the truth** (§4). The screen draws
 *   the record's *fetched* answer, and a hint that disagrees draws nothing:
 *   that is the kind gate, and it is [`shown_of`]'s whole job.
 */
import { POSTER_Q, poster_at } from "../../common/utils/media.js"

/** The closed verb list (§2) — the same six words `db/cue.rs::VERBS` refuses. */
export const VERBS = ["play", "pause", "skip", "stop", "here", "refused"]

/**
 * A chunk note's family word. A note is the one record that is not kurji's, so
 * its believed kind is chunk's own name for it — the only cue `kind` that
 * `utils/media.js::kind_of` does not answer, because a note is not media.
 */
export const NOTE = "note"

/** How long a screen's `here` is a screen that is up, ms — the box's own
 *  window (`db/cue.rs::HERE_FRESH_MS`); a picker never judges freshness. */
export const HERE_MS = 45_000

/** How long a screen waits between `here`s, ms (`db/cue.rs::HEARTBEAT_MS`):
 *  three fit in the window above, so one lost beat is not a screen gone. */
export const BEAT_MS = 15_000

/**
 * **A row, as the box reads it** — a JSON string (the socket's `value`) or an
 * object, normalized to the five fields, or `null` when it is not a cue at
 * all. The verb is the only closed part: a row that names a word this build
 * does not know is no cue, and a screen that acted on one would be obeying a
 * stranger's new verb.
 */
export function row_of(value) {
	if (value == null) return null
	let row = value
	if (typeof value === "string") {
		try {
			row = JSON.parse(value)
		} catch {
			return null
		}
	}
	if (!row || typeof row !== "object") return null
	const verb = String(row.verb ?? "")
	if (!VERBS.includes(verb)) return null
	const at = Number(row.at ?? 0)
	const from = String(row.from ?? "")
	if (!from || !at) return null
	return {
		verb,
		record: row.record ? String(row.record) : "",
		kind: row.kind ? String(row.kind) : "",
		at,
		from,
	}
}

/** **Later wins, by `(at, from)`** (§2). The device id breaks an equal
 *  millisecond, so two hands are always told apart by the row itself. */
export function later(a, b) {
	if (!a) return true
	if (!b) return false
	if (a.at !== b.at) return a.at > b.at
	return String(a.from) > String(b.from)
}

/** The row after `next` is written: `next` when it wins, else the row held. */
export const fold = (held, next) => (later(next, held) ? next : held)

/** Is this row a screen that is up, at `now`? A `here` whose clock is fresh
 *  (§2, §7.3) — the picker's whole directory. */
export const up = (row, now, window = HERE_MS) =>
	!!row && row.verb === "here" && now - row.at <= window

/** A row, as written — the one place its five fields are laid out. */
export function cast(verb, { record = "", kind = "", from = "", at = Date.now() } = {}) {
	const row = { verb, at, from }
	if (record) row.record = record
	if (kind) row.kind = kind
	return row
}

/**
 * **What a row asks a screen to do** — the verb→act rule, and nothing about
 * what is drawn. `none` is a row a screen does nothing for: its own `here`, a
 * `refused` (an answer, not a request), or a row that is no cue at all.
 */
export function request_of(row) {
	const cue = row_of(row)
	if (!cue) return { action: "none" }
	switch (cue.verb) {
		case "play":
			return cue.record ? { action: "play", record: cue.record, kind: cue.kind } : { action: "none" }
		case "pause":
		case "skip":
		case "stop":
			return { action: cue.verb }
		default:
			return { action: "none" }
	}
}

/**
 * **What a screen shows for a `play`, given the record's fetched answer** —
 * the kind gate (§4), pure.
 *
 * `truth` is what the box said, never what the sender said:
 *
 * - a media record's probe, read through the one function
 *   (`utils/media.js::kind_of`) — `{kind, title, poster}`, where `kind` is
 *   that function's answer and `poster` its own rung;
 * - a note's own view — `{kind: NOTE, title, body}`;
 * - `{kind: "unknown", said}` where the record could not be read at all.
 *
 * The sender's `kind` is compared here and **only** here: a cue that claims
 * `audio` for bytes the probe calls a video draws nothing and says which word
 * was the lie. An `unknown` record draws the id and one sentence and no
 * element — never a guess at a drawer.
 */
export function shown_of(request, truth = {}) {
	const record = String(request?.record ?? "")
	const said_kind = String(request?.kind ?? "")
	const kind = String(truth?.kind ?? "unknown")
	if (said_kind && kind !== "unknown" && said_kind !== kind) {
		return {
			mode: "unknown",
			item: { key: record, id: record, said: `The hand said ${said_kind}; the box says ${kind}, so nothing is drawn.` },
		}
	}
	if (kind === NOTE) {
		return {
			mode: "note",
			item: {
				key: `note:${record}`,
				id: record,
				title: String(truth.title ?? ""),
				body: String(truth.body ?? ""),
			},
		}
	}
	if (kind === "audio" || kind === "video") {
		return {
			// a sound's layer is its cover and its transport; a video's is the
			// shell's one element wearing the record's poster until frame one
			mode: kind === "audio" ? "sound" : "video",
			item: {
				key: record,
				id: record,
				title: String(truth.title ?? ""),
				// the record's own picture rung (`POSTER_Q` for a sound, the
				// video's `ss=1` rung for a video), never a key a caller guessed
				cover: poster_at(record, truth.poster || POSTER_Q),
			},
		}
	}
	// `unknown` and every kind this stage has no drawer for: the record's id
	// and one sentence, and **no element at all** — an element handed bytes it
	// cannot draw is the crash of 2026-11-16 (`docs/vidni.md` §4).
	return {
		mode: "unknown",
		item: {
			key: record,
			id: record,
			said:
				kind === "unknown"
					? String(truth.said ?? "The box can't tell what this record is, so nothing is drawn.")
					: `This screen plays a sound, a note or a video — not a ${kind}.`,
		},
	}
}
