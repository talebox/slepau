/**
 * **The screen's two rows** (`docs/vidni.md` §7.1) — `stage/{device}`, the
 * screen's own echo, and `cue/{device}`, a hand's intent — as pure rules, so
 * the wire's shapes, the order and the clock are testable with no browser and
 * no box in the room.
 *
 * The rows are `{at, name?, home, session?, index, position, duration,
 * playing, present?, error?}` on the screen's side and `{at, from, verb, …}`
 * on the hand's, on chunk's memory-only resource table; this module is the only
 * place the browser spells either, `web/apps/talebox/cue.test.js` holds the
 * cells, and `@stores/screens` is the store that holds the sockets. The Rust
 * half is `slepau/chunk/src/db/cue.rs`.
 *
 * Three rules, and no fourth:
 *
 * - **One writer each.** Only the screen writes a stage row, only a hand writes
 *   a cue row; the two are folded in two separate maps (`fold` and
 *   `fold_stage`), so no heartbeat can overwrite an intent — the bug §7.1
 *   removes.
 * - **The cue's verb is a closed word**: the built acts (`play`, `pause`,
 *   `skip`, `stop`) and a screen's `refused`. Later wins by `(at, from)` — no
 *   queue and no merge. The stage's law is newest-`at`-wins, one writer
 *   needing no tie-break.
 * - **The sender's cue `kind` is a hint, never the truth** (§4). The screen
 *   draws the record's *fetched* answer, and a hint that disagrees draws
 *   nothing: that is the kind gate, and it is [`shown_of`]'s whole job.
 */
import { PICTURE_STAGE_Q, POSTER_Q, poster_at } from "../../common/utils/media.js"
import { bed_under, present_row, word_of } from "./stage.js"

/** The closed verb list as slices A–D and §7.10 obey it — the built acts, **B's**
 *  `load` (a session), `seek` (a position) and `name` (a hand naming a screen,
 *  §7.4), **C's** `present` and `dismiss` (a note, an image or a video over the
 *  bed), **§7.10's** `pose` (a hand asking the device to become a hand again),
 *  **D's** `pin` (a hand says what the screen's home is, §7.5) and `release` (it
 *  puts the screen back on that home), and a screen's answer. `here` is the stage
 *  row now; the same words are what `db/cue.rs::VERBS` refuses. */
export const VERBS = [
	"load",
	"play",
	"pause",
	"skip",
	"stop",
	"seek",
	"present",
	"dismiss",
	"name",
	"refused",
	"pose",
	"pin",
	"release",
]

/** **The three pose words** (§1, §7.10) — a `pose` cue carries one of these and
 *  nothing else. The table itself is Rust's (`core::vidni`), never spelled a
 *  second time here; this is only the wire's closed vocabulary. */
export const POSE_WORDS = ["auto", "screen", "hand"]

/**
 * A chunk note's family word. A note is the one record that is not kurji's, so
 * its believed kind is chunk's own name for it — the only cue `kind` that
 * `utils/media.js::kind_of` does not answer, because a note is not media.
 */
export const NOTE = "note"

/** How long a screen's echo makes it a screen that is up, ms — the box's own
 *  window (`db/cue.rs::STAGE_FRESH_MS`). Three wire beats ([`STAGE_BEAT_MS`])
 *  fit it, so one lost beat is not a screen gone. The picker judges the same
 *  window on its own clock ([`fresh_rows`]): the wire no longer pings the
 *  roster to age a row out, so a row that merely went quiet is the page's to
 *  drop. */
export const STAGE_FRESH_MS = 45_000

/** **How long a hand holds a screen it spoke to**, ms (`docs/vidni.md` §7.4):
 *  thirty minutes with no intent and any hand may take the screen *without a
 *  fight* — the difference is not who wins (a later `at` always does) but whether
 *  the hand that lost is told. The box's own number, spelled once here
 *  (`db/cue.rs::AUTHORITY_MS`). */
export const AUTHORITY_MS = 30 * 60_000

/** **How often a screen echoes its stage**, ms (`db/cue.rs::STAGE_BEAT_MS`) —
 *  one beat for a playing screen and an idle one alike, because the echo is no
 *  longer the clock a hand reads. **The wire carries samples for liveness; the
 *  page carries the clock**: an echo says where the element was at its own `at`,
 *  and a bar between echoes is `session.js::bar_at`'s arithmetic, repainted on
 *  the page's own tick (`@stores/screens::claim`). Every *change* is still
 *  written at once, so this cadence is only what makes a screen that is up
 *  provably up. */
export const STAGE_BEAT_MS = 15_000

/** **How old a cue may be and still be obeyed**, ms (`docs/vidni.md` §7.6) — the
 *  box's own number, spelled once here (`db/cue.rs::CUE_STALE_MS`). Two minutes:
 *  a screen that wakes goes to its **home** rather than starting a ten-minute-old
 *  video to an empty room, and a cast a rebooting screen (or a dropped socket)
 *  missed this minute is still the room's. */
export const CUE_STALE_MS = 2 * 60_000

/** **The closed set of words a stage row's `error` may carry** (`docs/vidni.md`
 *  §7.6) — the box refuses any other (`db/cue.rs::ERRORS`). Both are words the
 *  tree already speaks: `media` is `@stores/sound`'s word for a body the element
 *  refused (a `404`, a codec, a truncated file), and `unknown` is
 *  `utils/media.js::kind_of`'s word for a record the box has not got. `autoplay`
 *  is deliberately not one: the browser's play policy refuses a *gesture*, not a
 *  body, and the screen draws that record honestly (a paused cover, the poster,
 *  the Play a hand needs) — fading it home would take the control away. */
export const ERRORS = ["media", "unknown"]

/** **The words a hand reads for an `error`** — why nothing played, in as few
 *  words as a strip has room for. */
export const ERROR_WORDS = {
	media: "the element refused it",
	unknown: "the box has no such record",
}

/** **Is this cue too old to obey at `now`?** (`docs/vidni.md` §7.6) The one
 *  rule, and its own boundary: two minutes old is stale, a millisecond short of
 *  it is not. A row whose clock is *ahead* of this page's gives a negative
 *  difference, which is never past the window — skew is not age (the same
 *  reading `db/cue.rs::Cue::stale` takes with `saturating_sub`).
 *
 *  `row` is a cue row (or anything carrying `at`); a row with no clock is not a
 *  cue at all (`row_of` refuses it first) and is *not* called stale here, so a
 *  caller cannot turn a malformed row into an obeyed one by accident.
 */
export const stale = (row, now = Date.now()) => {
	const at = Number(row?.at)
	if (!Number.isFinite(at) || at <= 0) return false
	return Number(now) - at >= CUE_STALE_MS
}

/** **What a hand's strip says about an `error`** (`docs/vidni.md` §7.6): one
 *  sentence, a refusal's name and not a stack — and `""` for a screen with
 *  nothing wrong, which is every screen most of the time. */
export const error_said_of = (error) => {
	const word = String(error ?? "")
	if (!word) return ""
	return `won't play: ${ERROR_WORDS[word] ?? "the screen could not play it"}`
}

/**
 * **A cue row, as the box reads it** — a JSON string (the socket's `value`) or
 * an object, normalized, or `null` when it is not a cue at all. The verb is the
 * only closed part: a row that names a word this build does not know is no cue,
 * and a screen that acted on one would be obeying a stranger's new verb.
 *
 * A stage row is **not** a cue and never parses as one: it carries no `verb`.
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
	const cue = {
		verb,
		record: row.record ? String(row.record) : "",
		kind: row.kind ? String(row.kind) : "",
		at,
		from,
	}
	// The redesign's own fields are carried when present and obeyed when their
	// slice lands (§7.7): `session`/`index` are B, `present` is C's — the id a
	// `present`/`dismiss` names — `name`/`home` are D's, and `pose` is §7.10's
	// word the device should become.
	for (const key of ["session", "name", "home", "present", "pose"])
		if (row[key] != null && row[key] !== "") cue[key] = row[key]
	for (const key of ["index", "position"])
		if (Number.isFinite(Number(row[key]))) cue[key] = Number(row[key])
	return cue
}

/** **A stage row, as the box and a hand read it** — the screen's echo,
 *  normalized, or `null` when it is not one. A cue row is **not** a stage row:
 *  it carries no `playing`, and the two shapes never parse as each other. */
export function stage_of(value) {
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
	const at = Number(row.at ?? 0)
	if (!at) return null
	// `playing` is the one field a cue never carries: without it this is not an
	// echo, whatever else it looks like.
	if (typeof row.playing !== "boolean") return null
	const num = (v) => (Number.isFinite(Number(v)) && Number(v) >= 0 ? Number(v) : 0)
	return {
		at,
		name: row.name ? String(row.name) : "",
		// **the home** (§7.5): `"gear"`, or a pin — a hand reads it the same way
		// the screen writes it ([`home_of`])
		home: home_of(row.home),
		// **the bed's own body** — the record the screen is holding and its kind,
		// for a screen on a single record (no session to name it with)
		record: row.record ? String(row.record) : "",
		kind: row.kind ? String(row.kind) : "",
		session: row.session ? String(row.session) : "",
		index: num(row.index),
		position: num(row.position),
		duration: num(row.duration),
		playing: row.playing,
		// **the presentation** (§7.3): `{record, kind, at, until?}` — what is up
		// over the bed, and (for a reel's own clock) when it ends by itself.
		// The bed's `session`/`index` above are untouched by it: a presentation
		// is not a session change.
		present: present_of(row.present),
		error: row.error ? String(row.error) : "",
	}
}

/**
 * **A screen's home** (`docs/vidni.md` §7.5) — `"gear"`, or a pin: one record
 * `{record, kind, title}`, or a session `{session}`. Those are the three shapes
 * the wire carries, and a value that is none of them is **the gear**: a home this
 * build cannot read is no pin, and a hand that drew it as one would offer a
 * release to nowhere.
 */
export function home_of(value) {
	if (value == null || typeof value === "string") return "gear"
	if (typeof value !== "object") return "gear"
	// a pin to a session: §7.2's own session, whose display fields a hand reads
	if (value.session && typeof value.session === "object") {
		const session = value.session
		if (!Array.isArray(session.items) || !session.items.length) return "gear"
		return { session }
	}
	const record = String(value.record ?? "")
	if (!record) return "gear"
	return { record, kind: String(value.kind ?? ""), title: String(value.title ?? "") }
}

/**
 * **The words a hand reads for a home** (§7.5): `home: the gear`, or
 * `home: Shopping list`. The title a hand gave the pin when it made it, and the
 * record's id when it gave none — never a second catalogue read (the reason
 * §7.2 gives a session its display fields: a hand may not re-resolve a record to
 * say what a screen's home is).
 */
export function home_said_of(home) {
	const value = home_of(home)
	if (value === "gear") return "home: the gear"
	const words = value.title || value.record || value.session?.title || ""
	return `home: ${words || "a pin"}`
}

/** A home's **identity**, without its display words: `gear`, `record:<id>`,
 *  `session:<id>` — what "the same home" means when a request is compared with
 *  the echo that answers it ([`reflects`]). */
export function home_key_of(home) {
	const value = home_of(home)
	if (value === "gear") return "gear"
	if (value.session) return `session:${String(value.session.id ?? "")}`
	return `record:${value.record}`
}

/**
 * **Is `mine` still a hold at `now`?** (§7.4) — the one rule authority's expiry
 * is made of: a hand that wrote an intent less than [`AUTHORITY_MS`] ago still
 * holds the screen; one that has said nothing since does not, and any hand may
 * take the screen without a fight. `mine` is `{at}` (or a whole cue row), or
 * `null`/absent when this hand never wrote one.
 */
export const contested = (mine, now = Date.now()) =>
	!!mine && Number(mine.at) > 0 && Number(now) - Number(mine.at) < AUTHORITY_MS

/**
 * **Who holds a screen, and whether the hold is live** (§7.4) — the hand that
 * wrote the last intent, told apart by `from`, judged at `now`. A stale row is
 * nobody's: it still says who spoke last, and `live: false` says the hold has
 * expired, which is the whole difference between taking a screen and taking one
 * from somebody.
 */
export function holder_of(row, now = Date.now()) {
	const cue = row_of(row)
	// a screen's own answer (`refused`) is not a hand holding the screen: it is
	// the device saying it could not obey, and the sentence for it is another one
	if (!cue || cue.verb === "refused") return null
	return { from: cue.from, at: cue.at, live: contested(cue, now), until: cue.at + AUTHORITY_MS }
}

/** A stage row's `present`, as a hand reads it — `null` when nothing is up, and
 *  `until: 0` for a presentation only a hand ends (a note, a video). */
export function present_of(value) {
	if (!value || typeof value !== "object") return null
	const record = String(value.record ?? "")
	if (!record) return null
	const at = Number(value.at) || 0
	const until = Number(value.until) > 0 ? Number(value.until) : 0
	return { record, kind: String(value.kind ?? ""), at, until }
}

/** **Is there anything on this screen for `Dismiss` to take down?** (§7.3, the
 *  owner's report 2026-11-25: *dismiss button doesn't work*).
 *
 *  A hand's `dismiss` is obeyed by `screens.js::end_presentation`, which answers
 *  `false` at its first line when nothing is up — so a panel that offers the
 *  press over an empty stage offers an act that does nothing and says nothing.
 *  The panel's honesty rule (§7.13) is that the press does not exist then.
 *
 *  And **a pin is not a cast** (§7.5): *to take a screen off its pin a hand pins
 *  the gear*, so a presentation that *is* the screen's home cannot be dismissed
 *  either — that is the second dead press, and it is the one a photo frame would
 *  have offered all day. Hence the two tests: something is up, and it is not
 *  what the echo says the screen goes back to.
 *
 *  A corner, said rather than hidden: a *cast* of exactly the record a screen is
 *  pinned to reads as the pin here, and loses its Dismiss. The echo's `present`
 *  carries no `pinned` field (`db/cue.rs::Present`), so a hand cannot tell the
 *  two apart — and a missing press is the honest half of that guess.
 */
export function dismissable_of(stage) {
	const row = stage_of(stage)
	if (!row?.present) return false
	const home = row.home
	if (home === "gear") return true
	// a pinned *reel*: its items are the home, so the present is the home while
	// the echo's session is that pin's session
	if (home.session) return row.session !== String(home.session.id ?? "")
	return home.record !== row.present.record
}

/** **Later wins, by `(at, from)`** (§7.1) — one hand's cue row against
 *  another's. The device id breaks an equal millisecond, so two hands are
 *  always told apart by the row itself. */
export function later(a, b) {
	if (!a) return true
	if (!b) return false
	if (a.at !== b.at) return a.at > b.at
	return String(a.from) > String(b.from)
}

/** The cue row after `next` is written: `next` when it wins, else the row
 *  held. A stage row is never folded here — its writer is the screen alone. */
export const fold = (held, next) => (later(next, held) ? next : held)

/** The stage row after `next` is written: newest `at` wins, and only the
 *  screen writes it. Kept apart from [`fold`] on purpose — one shared fold is
 *  the one-row bug of §7.1. */
export const fold_stage = (held, next) => (!held || !next ? next ?? held : next.at >= held.at ? next : held)

/** Is this stage row a screen that is up, at `now`? (§7.1, §7.4) — the
 *  picker's whole directory, and a `cue` row is never one. */
export const up = (stage, now, window = STAGE_FRESH_MS) =>
	!!stage && Number.isFinite(stage.at) && now - stage.at <= window

/** **The rows of a picker's list that are still screens that are up** —
 *  [`up`] applied to the box's answer, on this page's own clock. The box pings
 *  the `stage` roster only when the answer changes (`db/cue.rs::StageWrite`),
 *  so a row that merely went quiet is the page's to drop: `@stores/screens::
 *  screens$` re-filters with this on a local tick, and never on a wire the
 *  roster no longer sends. */
export const fresh_rows = (rows, now = Date.now()) =>
	(Array.isArray(rows) ? rows : []).filter((row) => up(row, now))

/**
 * **An intent is obeyed at most once** (`docs/vidni.md` §7.2). A screen holds
 * the `(at, from)` of the last cue it *executed*; a redelivered row — a
 * resubscribed read, a focus/visibility re-read, a reconnecting socket, a
 * duplicate ping — is an update to state, never a second act. The row is the
 * same words either way, and `later` is already the wire's own ordering; this
 * is that ordering asked about *execution* rather than about which row stands.
 *
 * `seen` is `{at, from}` (or a whole cue row); `{at: 0}` obeys the first row.
 */
export const obeyed = (seen, row) => !later(row, seen)

/**
 * **What a hand's act asks the echo to say** — the display half of a request,
 * so a bar can tell "the screen has not heard me yet" from "the screen is on
 * it" without reading the wire (`pending_of`). One shape per verb:
 *
 *   load   `{session, index}`   — that session, on that item
 *   skip   `{session, index}`   — the same session, on the next item
 *   play   `{playing: true}`    / pause `{playing: false}`
 *   seek   `{position}`         — within a beat of that second
 *   stop   `{session: ""}`      — no session, not playing
 *   name   `{name}`
 *   pin    `{home}`             — the echo's own `home` is that home
 *
 * Anything else (`present`, `dismiss`, `release`, a screen's `refused`) asks the
 * *stage* channel, not the bar, and has no pending state here: what a `release`
 * asks for is the home, and the echo's `home` line is its answer, not a bar.
 */
export function want_of(
	verb,
	{ at = 0, from = "", session = "", index = 0, position = 0, name = "", home = null, title = "" } = {}
) {
	switch (verb) {
		case "load":
		case "skip":
			return {
				verb,
				at,
				from,
				session: String(session ?? ""),
				index: Number(index) || 0,
				// the item's own words, so a bar can say *what* is on its way
				title: String(title ?? ""),
			}
		case "play":
		case "pause":
			return { verb, at, from, playing: verb === "play" }
		case "seek":
			return { verb, at, from, position: Number(position) || 0 }
		case "stop":
			return { verb, at, from, session: "" }
		case "name":
			return { verb, at, from, name: String(name ?? "") }
		// **D's `pin`** (§7.5) — the bar can say it is in flight like any other
		// act, and the echo that confirms it is the one whose `home` is this home
		case "pin":
			return { verb, at, from, home: home_of(home) }
		default:
			return null
	}
}

/** Does this echo say what the request asked? **By content, not by arrival** —
 *  a redelivered old row is the one thing a focus re-read can hand back, and
 *  it must never confirm a request it predates. */
export function reflects(want, echo) {
	const row = stage_of(echo)
	if (!want) return true
	if (!row) return false
	switch (want.verb) {
		case "load":
			return row.session === want.session && row.index === want.index
		case "skip":
			// a session this hand has not seen named (a fresh claim) confirms on
			// the index alone; one it has must be the same session
			return (!want.session || row.session === want.session) && row.index === want.index
		case "play":
			return row.playing === true
		case "pause":
			return row.playing === false
		case "seek":
			return Math.abs(row.position - want.position) <= 2
		case "stop":
			return !row.session && !row.playing
		case "name":
			return !want.name || row.name === want.name
		case "pin":
			return home_key_of(row.home) === home_key_of(want.home)
		default:
			return true
	}
}

/**
 * **A request still in flight**, or `null` once the echo has answered it.
 *
 * Two ways it ends: the echo **reflects** the request (`reflects`), or the echo
 * is **newer than the request and does not** — a later row that ignores what
 * was asked is the screen's (or another hand's) answer, and the bar must not
 * keep a lost request pending forever. An echo **older** than the request that
 * does not reflect it is the one a focus re-read can hand back: it is dropped
 * as evidence, and the request stays in flight. That is the whole of "drop an
 * echo older than the cue it does not reflect".
 */
export function pending_of(want, echo) {
	if (!want) return null
	const row = stage_of(echo)
	if (!row) return want
	if (reflects(want, row)) return null
	return Number(row.at) >= Number(want.at) ? null : want
}

/** A cue row, as written — the one place its fields are laid out. */
export function cast(verb, { record = "", kind = "", present = "", from = "", at = Date.now(), ...rest } = {}) {
	const row = { verb, at, from }
	if (record) row.record = record
	if (kind) row.kind = kind
	// **C's target** (§7.3): the record a `present` shows, or the one a `dismiss`
	// takes down (absent means "whatever is up").
	if (present) row.present = present
	// slice B's and D's fields, when a caller already has them (declared on the
	// wire, and obeyed when their slice lands)
	for (const [key, value] of Object.entries(rest))
		if (value != null && value !== "") row[key] = value
	return row
}

/** **A stage row, as written** — the screen's echo, in one place. Only the
 *  fields slice A carries: the element's real `position`/`duration`/`playing`.
 *  `session` and `index` are present so B fills them without a wire change — and
 *  `record`/`kind` are the **bed's own body**: a screen on a single record (A's
 *  act) has no session to name it with, and the record it is holding is the one
 *  fact no hand can reconstruct (the owner's report, *“Rilti's player still
 *  don't show cover for cast music”*). */
export function stage_row({
	at = Date.now(),
	name = "",
	home = "gear",
	record = "",
	kind = "",
	session = "",
	index = 0,
	position = 0,
	duration = 0,
	playing = false,
	present = null,
	error = "",
} = {}) {
	const row = { at, home: home_of(home), index, position, duration, playing }
	if (name) row.name = name
	// **the bed's record** — its own id and kind, so a bare cast has a body on the
	// row, not only a clock (a session names its items; a single record does not)
	if (record) row.record = String(record)
	if (kind) row.kind = String(kind)
	if (session) row.session = session
	// **what is up over the bed** (§7.3) — `{record, kind, at, until?}`, and
	// its absence is a screen with nothing over its bed
	const up = present_row(present)
	if (up) row.present = up
	// **a record that will not play** (§7.6) — a word from `ERRORS`, and its
	// absence is a screen with nothing wrong
	if (error && ERRORS.includes(String(error))) row.error = String(error)
	return row
}

/** One clock, `m:ss` — and **never a dash**: a strip that said `—:—` would be
 *  a screen telling a hand nothing (`docs/vidni.md` §7.7's proof). Not a
 *  Number, or less than nothing, is `0:00`. */
export function clock(seconds) {
	const s = Math.max(0, Math.floor(Number.isFinite(Number(seconds)) ? Number(seconds) : 0))
	const m = Math.floor(s / 60)
	const rest = s % 60
	return `${m}:${String(rest).padStart(2, "0")}`
}

/** The echo's clock as a hand's strip draws it: `m:ss / m:ss`. */
export const clock_of = (position, duration) => `${clock(position)} / ${clock(duration)}`

/**
 * **What a hand's strip says about a screen** (`docs/vidni.md` §7.7): the name
 * if a hand gave one, else the device id; the echo's clock; whether it is
 * playing; and — with the cue the hand is watching (`cue.session`) — the item's
 * own **title** and the session's **place** (`2 of 9`), so a strip that has a
 * session says what is on, not only how far in it is. The display fields are
 * on the wire (the session's `items`), so this is a fold of two rows and never
 * a catalogue read.
 *
 * `cue` is the hand's own row, or the session it holds for the screen it is
 * watching (`@stores/screens` keeps it across the later intents a row would
 * otherwise erase) — `{session}` is all this needs. A stage row whose `session`
 * disagrees with it is another session, and no title is drawn from a session
 * that is not the one on screen.
 *
 * **And what is up over the bed** (§7.3, §7.12): the echo's own `present`, as
 * the record (`over`) and one phrase — `a picture over the music`, `a video on
 * the screen` — so a hand reads what the room is showing off the row the
 * *screen* wrote, never off the intent it sent.
 */
export function strip_of(device, stage, cue = null) {
	const row = stage_of(stage)
	if (!row) return null
	const session =
		cue?.session && Array.isArray(cue.session.items) && (!row.session || cue.session.id === row.session)
			? cue.session
			: null
	const item = session ? session.items[row.index] : null
	const present = row.present
	return {
		name: row.name || String(device || ""),
		clock: clock_of(row.position, row.duration),
		playing: row.playing,
		said: row.playing ? "playing" : "paused",
		session: String(row.session ?? ""),
		index: row.index,
		title: String(item?.title ?? ""),
		artist: String(item?.artist ?? ""),
		// **what the screen's home is** (§7.5): the echo's own `home` — the gear, or
		// the pin a hand set — so a hand reads where a released screen lands
		home: row.home,
		home_said: home_said_of(row.home),
		// `1 of N` when the hand holds the session on screen; `""` otherwise
		place: session && session.items.length ? `${row.index + 1} of ${session.items.length}` : "",
		of: session?.items?.length ?? 0,
		// **what is presented** (§7.3): the echo's `present.record`, and the
		// kind's own word placed by what it did to the bed — a video is on the
		// screen (the bed paused), everything else is over the music
		over: present?.record ?? "",
		over_kind: present?.kind ?? "",
		over_said: present
			? `${word_of(present.kind)} ${bed_under(present.kind) === "paused" ? "on the screen" : "over the music"}`
			: "",
		// **why nothing played** (§7.6): the echo's own `error`, as one sentence a
		// strip draws beside `over_said` — a refusal's name, never a stack
		error: row.error,
		error_said: error_said_of(row.error),
	}
}

/**
 * **The screen's state, as the cast card reads it** (`docs/vidni.md` §7.13) —
 * the same `@stores/bar` facts the sound slot draws (`bar$`): attached, the
 * screen's echo (its name, the session's place, the item, the clock, playing);
 * detached, nothing, because a detached hand's bar is its own element and the
 * card has no bed to describe.
 *
 * It is a fold of `strip_of`, not a second reader: the same words, the same
 * phrase helpers (`word_of`, `bed_under`, `home_said_of`, `error_said_of`,
 * `clock_of`) — only the source is the one derivation rather than the `stage`
 * row again. The drift counter and the request in flight are the claim's
 * (`@stores/screens`), and are not a bar's to say.
 */
export function strip_of_bar(bar) {
	if (!bar?.remote) return null
	const present = present_row(bar.present)
	return {
		name: bar.name || String(bar.device || ""),
		clock: clock_of(bar.position, bar.duration),
		playing: !!bar.playing,
		said: bar.playing ? "playing" : "paused",
		title: String(bar.title ?? ""),
		place: String(bar.place ?? ""),
		home: bar.home ?? "gear",
		home_said: home_said_of(bar.home),
		over: present?.record ?? "",
		over_kind: present?.kind ?? "",
		over_said: present
			? `${word_of(present.kind)} ${bed_under(present.kind) === "paused" ? "on the screen" : "over the music"}`
			: "",
		error: bar.error ?? "",
		error_said: error_said_of(bar.error),
	}
}

/**
 * **What a cue row asks a screen to do** — the verb→act rule, and nothing about
 * what is drawn. `none` is a row a screen does nothing for: a `refused` (an
 * answer, not a request), or a row that is no cue at all.
 *
 * **B's verbs carry their payload** (§7.2): a `load` its session, a `seek` its
 * position, a `name` its name — a row missing one asks for nothing. A `play`
 * with no record is **resume** (the hand's pause/play toggle after a pause); a
 * `play` with a record is the built single-record act, unchanged.
 */
export function request_of(row) {
	const cue = row_of(row)
	if (!cue) return { action: "none" }
	switch (cue.verb) {
		case "load":
			return cue.session && Array.isArray(cue.session.items) && cue.session.items.length
				? { action: "load", session: cue.session }
				: { action: "none" }
		case "play":
			return cue.record
				? { action: "play", record: cue.record, kind: cue.kind }
				: { action: "resume" }
		case "pause":
		case "skip":
		case "stop":
			return { action: cue.verb }
		case "seek":
			return Number.isFinite(cue.position) && cue.position >= 0
				? { action: "seek", position: cue.position }
				: { action: "none" }
		// **C's two verbs** (§7.3): a `present` names the record it shows —
		// its channel is the record's own kind's, never the verb's — and a
		// `dismiss` names nothing and takes down whatever is up.
		case "present":
			return cue.present
				? { action: "present", record: cue.present, kind: cue.kind }
				: { action: "none" }
		case "dismiss":
			return { action: "dismiss", record: cue.present || "" }
		case "name":
			return cue.name ? { action: "name", name: cue.name } : { action: "none" }
		// **D's two verbs** (§7.5): a `pin` carries the home it sets — the gear, a
		// record or a reel — and a `release` carries nothing, because it asks for the
		// home the screen already has. A row that names no home pins nothing.
		case "pin":
			return cue.home == null ? { action: "none" } : { action: "pin", home: home_of(cue.home) }
		case "release":
			return { action: "release" }
		// **§7.10's way out**: a hand asks the device to become a pose word, and
		// **the device writes its own word when it hears it** — the hand only
		// asks. A row that names no pose word asks nothing (the closed
		// vocabulary is `POSE_WORDS`, never a sender's new pose).
		case "pose":
			return POSE_WORDS.includes(cue.pose) ? { action: "pose", pose: cue.pose } : { action: "none" }
		default:
			return { action: "none" }
	}
}

/**
 * **The word a `pose` cue asks this device to become**, or `null` — the verb,
 * the closed vocabulary, and nothing the row only implies. `request_of` already
 * answers it; this is the one sentence both the store and its cell read.
 */
export function pose_word_of(row) {
	const request = request_of(row)
	return request.action === "pose" ? request.pose : null
}

/**
 * **The device writes its own word when it hears a `pose` cue** (`docs/vidni.md`
 * §7.10): the row is a request from a hand, and the pose is a device fact — so
 * the only act here is this device's own turn. Answers the word written, or
 * `""` when the row asks nothing this build may obey.
 *
 * `turn` is `@stores/pose::turn`, passed in rather than imported: the rule has
 * no browser in it, so `cue.test.js` proves "a `pose:hand` cue calls it exactly
 * once" with a counting stand-in, and the store supplies the real one.
 */
export async function obey_pose(row, turn) {
	const word = pose_word_of(row)
	if (!word) return ""
	await turn(word)
	return word
}

/**
 * **What a screen shows for a `play`/`present`, given the record's fetched
 * answer** — the kind gate (§4) and the drawer's own mode, pure. Which channel
 * that mode lands on is `stage.js::channel_of`'s question, not this one.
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
	// **an image is drawn full-bleed from its own picture rung** (§7.3): the
	// planner renders `raw` like a raster (`docs/kurji_planner.md`), and a
	// vector is a picture too — none of them is ever handed to an element that
	// cannot draw it (§4). The rung is `@utils/media`'s `PICTURE_STAGE_Q`: a
	// room is not a 170px cell, so never the gallery's `POSTER_Q`.
	if (["raster", "raw", "vector"].includes(kind)) {
		return {
			mode: "image",
			item: {
				key: `image:${record}`,
				id: record,
				title: String(truth.title ?? ""),
				cover: poster_at(record, truth.poster || PICTURE_STAGE_Q),
			},
		}
	}
	if (kind === "audio" || kind === "video") {
		return {
			// a sound's layer is its cover and its transport; a video's is its
			// own element, full-bleed, wearing the record's poster until frame
			// one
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
					: `This screen plays a sound, a note, a picture or a video — not a ${kind}.`,
		},
	}
}
