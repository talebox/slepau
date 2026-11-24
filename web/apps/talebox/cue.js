/**
 * **The room's one row** — `stage/{device}` (`docs/vidni.md` §7.1) — as pure
 * rules: its shape, the act a hand's press is, and the two clocks it carries.
 * No browser, no box, no socket: `web/apps/talebox/cue.test.js` holds every cell
 * here, and `@stores/screens` is the store that writes and reads it.
 *
 * **A row is state, and a write is an act.** The row is
 *
 *     {at, by, name?, idle, bed, show, pose?, error?}
 *
 * — the act's own clock (`at`, ms) and author (`by`), the four **groups** a
 * write may name (`idle`, `bed`, `show`, `name`), and the two facts the device
 * owns alone (`pose` in its own row, `error` on this one). A hand does not send
 * a verb: [`act_of`] **translates** a press into the diff of the groups it
 * changes ("`skip`" is `{bed: {index: i + 1, position: 0, playing: true}}`), and
 * the box applies each named group by its own `at` — an older act loses **for
 * that group only**, so a stale `bed` can lose while its `show` lands, and a
 * field an act does not name is a field it cannot clobber.
 *
 * **`bed` names a list, or one record.** `{kind, source}` is an album's shelf
 * key or a playlist's `playlist:<id>`; `record` is a single record. The items
 * and the words (a title, an artist, a cover, an order) are the **list owner's**
 * — kurji's album, rilti's playlist — resolved by the surface that draws them,
 * never stored on the row (§7.2's session used to carry them, and a row that
 * carries a catalogue is a row that can disagree with it).
 *
 * **`show` carries a film's clock.** `position`/`duration`/`playing` are the
 * presentation video's own, written by the device: a film can be paused from a
 * hand and survives a reload. `bed` and `show` are the two groups with a clock
 * inside them, which is the whole of what "sending…" is derived from
 * ([`pending_of`]).
 *
 * **`idle` is what the screen shows at rest** (the gear, a list, a record) and
 * `pose` is §7.10's word for what this device should be — the device's own to
 * write, in a row of its own ([`POSE`]).
 */
import { PICTURE_STAGE_Q, POSTER_Q, duration_pretty, poster_at } from "../../common/utils/media.js"
import { BED_KINDS, bed_under, exclusive_of, present_row, word_of } from "./stage.js"
import { KINDS as SESSION_KINDS, expected_at } from "./session.js"

/**
 * A chunk note's family word. A note is the one record that is not kurji's, so
 * its believed kind is chunk's own name for it — the only `kind` that
 * `utils/media.js::kind_of` does not answer, because a note is not media.
 */
export const NOTE = "note"

/** **The three pose words** (§1, §7.10) — a pose row carries one of these and
 *  nothing else. The table itself is Rust's (`core::vidni`), never spelled a
 *  second time here; this is only the wire's closed vocabulary. */
export const POSE_WORDS = ["auto", "screen", "hand"]

/** The pose row's own address — `pose/{device}` (`docs/vidni.md` §1, §7.10).
 *  Spelled here because it is the one resource the browser writes that the
 *  generated table (`@stores/resources/chunk.ts`) does not carry yet: the box's
 *  half owns the table, and this is the name it will publish. */

/**
 * **The groups a write may name** — the closed vocabulary of an act, and the
 * whole of the merge's unit: each is applied by its own `at`, so a row is four
 * independent last-writer-wins facts and never one.
 */
export const GROUPS = ["bed", "show", "idle", "name"]

/** How long a screen's row makes it a screen that is up, ms — the box's own
 *  window (`db/cue.rs::STAGE_FRESH_MS`). Three wire beats ([`STAGE_BEAT_MS`])
 *  fit it, so one lost beat is not a screen gone. The picker judges the same
 *  window on its own clock ([`fresh_rows`]): the wire no longer pings the
 *  roster to age a row out, so a row that merely went quiet is the page's to
 *  drop. */
export const STAGE_FRESH_MS = 45_000

/** **How long a hand holds a screen it spoke to**, ms (`docs/vidni.md` §7.4):
 *  thirty minutes with no act and any hand may take the screen *without a
 *  fight* — the difference is not who wins (a later `at` always does) but
 *  whether the hand that lost is told. The box's own number, spelled once here
 *  (`db/cue.rs::AUTHORITY_MS`). */
export const AUTHORITY_MS = 30 * 60_000

/** **How often a screen echoes its clock**, ms (`db/cue.rs::STAGE_BEAT_MS`) —
 *  one beat for a playing screen and an idle one alike, because the echo is no
 *  longer the clock a hand reads. **The wire carries samples for liveness; the
 *  page carries the clock**: the row says where the element was at its own
 *  `at`, and a bar between rows is `session.js::bar_at`'s arithmetic, repainted
 *  on the page's own tick (`@stores/screens::claim`). Every *change* is still
 *  written at once, so this cadence is only what makes a screen that is up
 *  provably up. */
export const STAGE_BEAT_MS = 15_000

/** **How old an act may be and still be drawn**, ms (`docs/vidni.md` §7.6) —
 *  the box's own number, spelled once here (`db/cue.rs::CUE_STALE_MS`). Two
 *  minutes: a screen that wakes goes to its **idle** rather than starting a
 *  ten-minute-old video to an empty room, and a cast a rebooting screen (or a
 *  dropped socket) missed this minute is still the room's. */
export const CUE_STALE_MS = 2 * 60_000

/** **The closed set of words a row's `error` may carry** (`docs/vidni.md`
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

/** **What a hand's strip says about an `error`** (`docs/vidni.md` §7.6): one
 *  sentence, a refusal's name and not a stack — and `""` for a screen with
 *  nothing wrong, which is every screen most of the time. */
export const error_said_of = (error) => {
	const word = String(error ?? "")
	if (!word) return ""
	return `won't play: ${ERROR_WORDS[word] ?? "the screen could not play it"}`
}

/** A finite, non-negative number, or `0` — the one floor every clock on the row
 *  gets, so a strip can never draw `NaN:NaN`. */
const num = (v) => (Number.isFinite(Number(v)) && Number(v) >= 0 ? Number(v) : 0)

/**
 * **A bed group, as the box and a device read it** — `{kind, source}` for a list
 * (`kind` is `"album"` or `"playlist"`, `source` the list owner's key), or a
 * lone `record`. A bed with neither is the room with nothing on it.
 */
export function bed_of(value) {
	const row = value && typeof value === "object" ? value : {}
	return {
		kind: String(row.kind ?? ""),
		source: String(row.source ?? ""),
		record: String(row.record ?? ""),
		index: num(row.index),
		position: num(row.position),
		duration: num(row.duration),
		playing: !!row.playing,
		at: num(row.at),
	}
}

/** **Is this bed a list** (an album, a playlist) rather than one record? */
export const listed = (bed) => !!bed?.kind && !!bed?.source

/**
 * **A show group, as a device reads it** — `null` when nothing is up, else the
 * record it draws, its kind, the **list** a slideshow walks (`{kind: "reel",
 * source}`), where in it, and the clock a *film* keeps. `until` is a reel's own
 * hold, and `0` for everything only a hand ends.
 */
export function show_of(value) {
	if (!value || typeof value !== "object") return null
	const list = value.list && typeof value.list === "object" ? value.list : null
	const show = {
		record: String(value.record ?? ""),
		kind: String(value.kind ?? ""),
		list: list ? { kind: String(list.kind ?? ""), source: String(list.source ?? "") } : null,
		index: num(value.index),
		position: num(value.position),
		duration: num(value.duration),
		playing: !!value.playing,
		at: num(value.at),
		until: num(value.until),
	}
	return show.record || show.list ? show : null
}

/**
 * **A screen's idle** (`docs/vidni.md` §7.5) — `"gear"`, a list `{kind, source}`,
 * or one record `{record, kind}`: what it shows when nobody is casting. A value
 * that is none of them is **the gear**: an idle this build cannot read is no
 * pin, and a hand that drew it as one would offer a release to nowhere.
 *
 * It also accepts the shape a *surface* pins with — a resolved session
 * (`{session: {kind, key, …}}`, `Cast.svelte`'s reel) — because the press knows
 * a list by its items and the row names it by its owner's key.
 */
export function home_of(value) {
	if (value == null || typeof value === "string") return "gear"
	if (typeof value !== "object") return "gear"
	if (value.session && typeof value.session === "object") {
		const session = value.session
		if (!session.key) return "gear"
		return { kind: String(session.kind ?? ""), source: String(session.key) }
	}
	if (value.kind && value.source) return { kind: String(value.kind), source: String(value.source) }
	const record = String(value.record ?? "")
	if (!record) return "gear"
	return { record, kind: String(value.kind ?? "") }
}

/** **The words a hand reads for an idle** (§7.5): `home: the gear`, or
 *  `home: an album`. The row carries no title any more — the words belong to
 *  the list's owner (§7.2) — so this says the kind, and the surface that draws
 *  a name asks that owner. */
export function home_said_of(home) {
	const value = home_of(home)
	if (value === "gear") return "home: the gear"
	if (value.source)
		return `home: ${value.kind === "album" ? "an album" : value.kind ? `a ${value.kind}` : "a list"}`
	return `home: ${value.record}`
}

/** An idle's **identity**, without its words: `gear`, `record:<id>`,
 *  `list:<kind>:<source>` — what "the same idle" means when two rows are
 *  compared. */
export function home_key_of(home) {
	const value = home_of(home)
	if (value === "gear") return "gear"
	if (value.source) return `list:${value.kind}:${value.source}`
	return `record:${value.record}`
}

/**
 * **The row, as the box and every surface read it** — a JSON string (the
 * socket's `value`) or an object, normalized, or `null` when it is not a row at
 * all. A row with no `at` is not state; `by` may be absent (a row written by a
 * build that did not say who) and is `""` then.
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
	const at = Number(row.at ?? 0)
	if (!at || !Number.isFinite(at)) return null
	return {
		at,
		by: String(row.by ?? ""),
		name: String(row.name ?? ""),
		idle: home_of(row.idle),
		bed: bed_of(row.bed),
		show: show_of(row.show),
		pose: POSE_WORDS.includes(String(row.pose ?? "")) ? String(row.pose) : "",
		error: ERRORS.includes(String(row.error ?? "")) ? String(row.error) : "",
	}
}

/** **A list's own clock** — `bed`'s or `show`'s `at`, in ms; `0` when the group
 *  is not on the row. What a hand's act is compared with ([`pending_of`]). */
export const clock_at = (group) => num(group?.at)

/**
 * **A bed with nothing on it**, as an act names it — **`null` wherever it had a
 * body**: a group is a *patch*, so an empty string or a `0` would be a value
 * the next reader could mistake for a body, and `null` is the wire's word for
 * "this field is gone". What a `stop` cannot do is leave a record behind by
 * forgetting to name it.
 */
export const NO_BED = {
	kind: null,
	source: null,
	record: null,
	index: 0,
	position: 0,
	duration: 0,
	playing: false,
}

/** One step of a list: the press's own place when it named one, else the next
 *  index — floored at zero, because a list has no place before its first item. */
const step_of = (index, next) =>
	index != null && Number.isFinite(Number(index)) ? Math.max(0, Math.trunc(Number(index))) : next

/**
 * **A hand's press, translated** (`docs/vidni.md` §7.1, §7.2) — the verb and its
 * options become the **act**: `{at, by, …only the groups it changes}`, and inside
 * a group only the fields the verb decides. **An act is a diff, never a row**:
 * the box patches each named group, so a `skip` that named the bed's `kind` could
 * only restate it, and one that forgot it would erase it — while the fields an
 * act does not name cannot be clobbered by it at all. **`null` is a field's
 * absence** (`source: null` turns a list into a lone record, `show: null` takes
 * the show down, `idle: "gear"` un-pins), which is why every clearing act here
 * says `null` rather than `""`.
 *
 * This is the seam the surfaces keep: `Shell.svelte`, `Cast.svelte`,
 * `Vidni*.svelte`, rilti's bar and the pixel walk still say a verb, and a verb is
 * a diff of state and nothing else.
 *
 * `row` is what the press was made against (the row the hand last read), which
 * the verbs that step or pause need: a `skip` names the next index, and a `pause`
 * the second it paused at. `null` is "this press asks for nothing this build can
 * say" — a `skip` with no list to step, a `seek` with no position — and the
 * caller writes no row at all.
 */
export function act_of(verb, { at = Date.now(), by = "", row = null, record = "", kind = "", session = null, position = null, index = null, name = "", present = "", pose = "", home = null } = {}) {
	const when = Number(at) || Date.now()
	const who = String(by ?? "")
	const act = { at: when, by: who }
	switch (String(verb)) {
		case "load": {
			const items = Array.isArray(session?.items) ? session.items : []
			if (!session?.key || !items.length) return null
			const index = Math.max(0, Math.trunc(Number(session.index)) || 0)
			// **a reel is not a bed** (§7.3): it is a slideshow, drawn on the
			// presentation channel, and a load of one clears the bed it replaced
			if (String(session.kind) === "reel")
				return {
					...act,
					// `until: null` because a reel's hold is the device's own clock
					// (`hold_of`), and the one it replaced is no part of this one;
					// **`record`/`kind: null`** because a show is a list *or* a record,
					// and the one this reel replaced is cleared by name (§7.3)
					show: {
						list: { kind: "reel", source: String(session.key) },
						index,
						record: null,
						kind: null,
						until: null,
					},
					bed: { ...NO_BED },
				}
			return {
				...act,
				bed: {
					kind: String(session.kind || "album"),
					source: String(session.key),
					// a bed names a list **or** a record, so the record goes by name
					record: null,
					index,
					position: 0,
					duration: 0,
					playing: true,
				},
				show: null,
			}
		}
		// **A single record takes the bed's body** (§7.2): a bed names a list or a
		// record, never both, so the list's two fields are cleared by name
		case "play":
			if (!record) return { ...act, bed: { playing: true } }
			return {
				...act,
				bed: {
					kind: null,
					source: null,
					record: String(record),
					index: 0,
					position: 0,
					duration: 0,
					playing: true,
				},
			}
		// **a pause names the second it paused at** (§7.1): the row's sample
		// extrapolated to now, so the screen freezes where the hand saw it — and
		// never a whole second behind, which a `playing: false` alone would be
		case "pause": {
			const bed = row?.bed
			return { ...act, bed: { playing: false, position: expected_at(bed, when) } }
		}
		case "seek":
			return position != null && Number.isFinite(Number(position)) && Number(position) >= 0
				? { ...act, bed: { position: Number(position) } }
				: null
		// **§7.9's answered question**: the list's next item — a slideshow's own
		// when one is up, the bed's otherwise — and `null` at the end (a list is not
		// a ring; only a pinned reel loops, and that is the device's `after_of`).
		// `index` is the press's own place, which is what the room's left arrow
		// means (`prev_of`): a list too, a step back.
		case "skip": {
			const show = row?.show
			if (show?.list) {
				const of = step_of(index, Number(show.index) + 1)
				// **the next item's hold is the device's to arm** (§7.3): a step clears
				// the one it replaced rather than carrying a clock across bodies
				return { ...act, show: { index: of, until: null } }
			}
			const bed = row?.bed
			if (!listed(bed)) return null
			return { ...act, bed: { index: step_of(index, Number(bed.index) + 1), position: 0, playing: true } }
		}
		// **Nothing is left on a screen nobody asked for** (§7.5, §7.6): the bed and
		// the show are emptied and the screen lands on its `idle`
		case "stop":
		case "release":
			return { ...act, bed: { ...NO_BED }, show: null }
		case "present": {
			const what = String(present || record || "")
			if (!what) return null
			// **what is up, and only that**: the record, the kind a hand believed, and
			// no hold — a show's clock (`position`/`playing`) is the device's to write,
			// and the item before this one's `until` is not this one's. **`list: null`**
			// steps back from a reel: a show is a record *or* a list, so the side this
			// act does not name is cleared by name — the box merges patches, and would
			// otherwise refuse a merged show that is both
			return { ...act, show: { record: what, kind: String(kind ?? ""), list: null, until: null } }
		}
		case "dismiss":
			return { ...act, show: null }
		// **a film's own transport is a patch too** (§7.3): a hand has no element
		// to press, so its pause/play and ±10 s are the `show` group's clock —
		// where the film was when the hand pressed, so it never jumps backwards
		// by the age of the sample it read
		case "present_toggle": {
			const show = row?.show
			if (!show || !exclusive_of(show.kind)) return null
			return { ...act, show: { playing: !show.playing, position: expected_at(show, when) } }
		}
		case "present_step": {
			const show = row?.show
			if (!show || !exclusive_of(show.kind) || position == null) return null
			const to = Math.max(0, expected_at(show, when) + Number(position))
			return { ...act, show: { position: to, playing: !!show.playing } }
		}
		case "name":
			return name ? { ...act, name: String(name) } : null
		// **A pin says what the idle is *and* takes the screen with it** (§7.5): the
		// gear is the one press back to no pin
		case "pin":
			return home == null ? null : { ...act, idle: home_of(home), bed: { ...NO_BED }, show: null }
		// **§7.10's way out**: a hand asks the device to become a pose word, and the
		// device writes its own word when it hears it. The row is `Pose` on the
		// wire — `{word, at, by}` (slepau/chunk's `db/cue.rs`) — so the act says
		// `word`, never a pre-migration `pose` field the box would refuse.
		case "pose":
			return POSE_WORDS.includes(String(pose ?? "")) ? { ...act, word: String(pose) } : null
		default:
			return null
	}
}

/**
 * **Is this act too old to draw at `now`?** (`docs/vidni.md` §7.6) The one
 * rule, and its own boundary: two minutes old is stale, a millisecond short of
 * it is not. A row whose clock is *ahead* of this page's gives a negative
 * difference, which is never past the window — skew is not age (the same
 * reading `db/cue.rs::Cue::stale` takes with `saturating_sub`).
 *
 * `row` is a row (or an act); a row with no clock is not state at all
 * (`row_of` refuses it first) and is *not* called stale here, so a caller
 * cannot turn a malformed row into a drawn one by accident.
 */
export const stale = (row, now = Date.now()) => {
	const at = Number(row?.at)
	if (!Number.isFinite(at) || at <= 0) return false
	return Number(now) - at >= CUE_STALE_MS
}

/**
 * **Is `mine` still a hold at `now`?** (§7.4) — the one rule authority's expiry
 * is made of: a hand that wrote a row less than [`AUTHORITY_MS`] ago still holds
 * the screen; one that has said nothing since does not, and any hand may take
 * the screen without a fight. `mine` is `{at}` (or a whole row), or
 * `null`/absent when this hand never wrote one.
 */
export const contested = (mine, now = Date.now()) =>
	!!mine && Number(mine.at) > 0 && Number(now) - Number(mine.at) < AUTHORITY_MS

/**
 * **Who holds a screen, and whether the hold is live** (§7.4) — the author of
 * the row's last act, when that author is not the screen itself. A row written
 * by the device is the room echoing its own state and holds nothing; a row a
 * hand wrote is a hand driving it. A stale author is nobody's: it still says who
 * spoke last, and `live: false` says the hold has expired, which is the whole
 * difference between taking a screen and taking one from somebody.
 *
 * `device` is the screen the row belongs to (`stage/{device}`), so "the screen
 * itself" is knowable without a second field on the wire.
 */
export function holder_of(row, device = "", now = Date.now()) {
	const state = row_of(row)
	if (!state) return null
	const from = state.by && state.by !== String(device) ? state.by : ""
	return { from, at: state.at, live: !!from && contested(state, now), until: state.at + AUTHORITY_MS }
}

/** Is this row a screen that is up, at `now`? (§7.1, §7.4) — the picker's whole
 *  directory. */
export const up = (row, now, window = STAGE_FRESH_MS) =>
	!!row && Number.isFinite(row.at) && now - row.at <= window

/** **Is a hand's claim still on a screen that is up?** (§7.1, §7.4) — [`up`]
 *  asked by the claim rather than by the picker. A deleted row (`null`) is never
 *  a screen, and a row past `STAGE_FRESH_MS` is one that went quiet: the claim
 *  fails, the hand's bar is its own palm's again, and the card says [`QUIET_SAID`]
 *  instead of counting up a television that is off. */
export const claim_up = (row, now = Date.now()) => up(row, now)

/** **The one sentence a failed claim leaves** (§7.13) — a state, not a
 *  diagnostic: the screen is gone and the hand is owed no machinery. */
export const QUIET_SAID = "The screen went quiet."

/** **The rows of a picker's list that are still screens that are up** — [`up`]
 *  applied to the box's answer, on this page's own clock. The box pings the
 *  `stage` roster only when the answer changes (`db/cue.rs::StageWrite`), so a
 *  row that merely went quiet is the page's to drop: `@stores/screens::
 *  screens$` re-filters with this on a local tick, and never on a wire the
 *  roster no longer sends. */
export const fresh_rows = (rows, now = Date.now()) =>
	(Array.isArray(rows) ? rows : []).filter((row) => up(row, now))

/** **The kinds a screen can be making a sound with, on the bed** — music is the
 *  one bed kind (`stage.js::BED_KINDS`), and a *list* on the bed is a music list
 *  by the row's own vocabulary: `session.js::KINDS`' album and playlist. A reel
 *  is the one kind there that is never a bed (`session.js` says so): a slideshow
 *  is pictures, and it is silent. */
const AUDIBLE_BEDS = [...BED_KINDS, ...SESSION_KINDS.filter((kind) => kind !== "reel")]

/**
 * **Is this screen *active*?** — the owner's word for the screens worth more
 * visibility in a hand than the others (`Home.svelte`'s attach row): one that is
 * **actually playing audio right now**. Read off its `stage` row, in one place,
 * off the kinds this file and `stage.js` already own — never a second list:
 *
 * - its **bed is playing** and the bed is a sound's (`AUDIBLE_BEDS`: a lone
 *   record of an audio kind, or the album/playlist a music list is) — music, a
 *   voice, a song;
 * - or its **show is playing and the show is a film** (`stage.js::exclusive_of`)
 *   — a video carries its own clock *and* its own sound, and the bed is paused
 *   under it (§7.3).
 *
 * **Everything else is passive**: a paused bed (however loud the record is), a
 * still — a note, a picture, a silent slideshow — over a bed that is not
 * playing. A still over a *playing* bed is active, because what is coming out of
 * the screen is the bed.
 */
export function active_of(row) {
	const bed = bed_of(row?.bed)
	// **a lone record is a sound too** (§7.2: a bed names a *list* or a record, never
	// both): `kind` is the list's word, so a bed carrying only `record` has none —
	// judging by kind alone made a screen playing a single song passive, and the
	// hand's attach row vanished the moment the music came from one record (the
	// owner: *"after hand detaches no more attach shown"*, 2026-11-27). A bed whose
	// kind is a still's (`raster`, a note) is not a sound even if a record is named:
	// pictures go on `show`, and a bed that holds one is silent.
	const kind = String(bed.kind ?? "")
	// a bed is a sound's when its kind is one of the bed's own words (`audio` for a
	// record, `album`/`playlist` for a list), or when it names a record and carries
	// no kind at all — which is exactly what `act_of("play")` writes (§7.2: a bed
	// names a list *or* a record). A *still's* kind on a bed is a silent bed: a
	// picture goes on `show`, and one that arrives on the bed makes no sound.
	const silent = kind !== "" && kind !== "audio" && !AUDIBLE_BEDS.includes(kind)
	if (bed.playing && !silent && (bed.record || AUDIBLE_BEDS.includes(kind))) return true
	const show = show_of(row?.show)
	return !!show && show.playing && exclusive_of(show.kind)
}

/**
 * **The attach row's one line** — the door home draws under *you* while an
 * **active** screen is up (the owner: *"when there's a screen available
 * shouldn't the player … have a button to attach to it"*, and then *"only IF
 * there's something actually playing on any of those devices"*). The list is the
 * picker's own — `@stores/screens::screens$`, already filtered by [`fresh_rows`]
 * — and the row is a reading of the **active** ones ([`active_of`]) and nothing
 * else:
 *
 * - **no active screen** → `null`: a row about nothing is a row that takes up a
 *   line, and a passive screen keeps the quieter door every screen already has
 *   (the pill's, then the card's, §7.13).
 * - **one** → `Attach to <its name>` (plus that screen's own transport,
 *   [`control_of`]) and `act: "attach"`: the name press, and the bar is that
 *   screen's (§7.2). The name is the row's, then the device's — the house's habit
 *   wherever a screen is named (`Cast.svelte::name_of`, `@stores/bar`). **Not
 *   *what* it plays**: the row carries no title (§7.2 — the words belong to the
 *   list's owner), and a door does not ask a catalogue to name itself.
 * - **more than one** → `<n> screens are playing` and `act: "card"`: *which*
 *   screen, and which of them to pause, is a question a one-line row may not
 *   answer — home does not grow into a list, it opens the one list this house has
 *   (§7.13), where every active row carries its own transport.
 * - **attached** → `null`, deliberately: the pill below already leads with the
 *   screen's name and the place in its session (`@comps/SoundPill`'s `on_wall`,
 *   off `@stores/bar`), so a second line would be one fact said twice.
 *
 * `{say, act, device, control}` or `null` — `device` is `""` whenever the press is
 * the card's, and `control` is `null` when there is nothing audible to pause.
 */
/** **The three words a screen's state is said in** — the card's own
 *  ([`shown_said`], `Cast.svelte`), home's attach row and rilti's bar: a screen
 *  making a sound is `playing`, one held somewhere past its start is `paused`,
 *  and one holding nothing is `nothing playing`. One owner, because a fourth
 *  spelling reads as a fourth state — the bar used to spell these three
 *  itself, off the echo rather than off the row.
 *
 * `held` is where the screen stands, in whichever clock it has: a film's own
 * second, or the bed's. `playing` is the question [`active_of`] asks.
 */
export const state_said = (playing, held = 0) =>
	playing ? "playing" : Number(held) > 0 ? "paused" : "nothing playing"

/**
 * **What a picker's row says a screen is showing** — the card's own three words
 * (`Cast.svelte`), off the same question the attach row asks ([`active_of`]):
 * `playing` is *a sound is coming out of it*, whichever group carries it. The
 * bed's alone used to answer, so a screen playing a film said `nothing playing`
 * or `paused` while its audio was the film's (§7.3: a film's clock and sound are
 * its own `show` group, and the bed is paused under it).
 *
 * A screen that is not making a sound is `paused` when either channel is held
 * somewhere past its start, and `nothing playing` when neither is — a still over
 * a stopped room included: nothing *is* playing, and the words stay the card's
 * three rather than growing a fourth for a picture.
 */
export function shown_said(row) {
	const bed = bed_of(row?.bed)
	const show = show_of(row?.show)
	return state_said(active_of(row), Math.max(Number(show?.position) || 0, bed.position))
}

/**
 * **The one press a screen's row carries without being attached to it** — the
 * owner: *"there should be some form of control over the screens outside of
 * actively attaching, say I want to pause music playing upstairs without
 * attaching"*. Only an **active** screen has one ([`active_of`]: nothing audible
 * is nothing to control), and since active *is* playing, the word is always
 * `Pause` — where the press goes names which clock it is:
 *
 * - `"film"` — a film playing: its own transport is a `show` act
 *   (`@stores/screens::present_toggle`, §7.3), the same one the attached bar's
 *   play/pause sends;
 * - `"bed"` — the music: a `pause` cue at the screen (§7.2).
 *
 * `null` for everything else. The caller sends it at the device and **does not
 * attach** — this is the list you can touch, not the door you go through.
 */
export function control_of(row) {
	if (!active_of(row)) return null
	const show = show_of(row?.show)
	return {
		say: "Pause",
		act: show?.playing && exclusive_of(show.kind) ? "film" : "bed",
	}
}

export function attach_row(rows, attached = "") {
	const all = Array.isArray(rows) ? rows : []
	const name_of = (row) => String(row.name || row.device)
	// **the row is also where you let go** (the owner: *"once a screen is
	// attached i can't detach from the same place i just attached?"*): while a
	// screen is attached the row stays, named after it, and its one press is the
	// detach — the same place, the same height, no trip through the card's `More…`
	// for the act that undoes the act beside it.
	if (attached) {
		const row = all.find((one) => String(one?.device) === String(attached))
		return {
			say: `Detach from ${row ? name_of(row) : attached}`,
			act: "detach",
			device: String(attached),
			control: null,
		}
	}
	const list = all.filter((row) => row?.device && active_of(row))
	if (list.length === 1)
		return {
			say: `Attach to ${name_of(list[0])}`,
			act: "attach",
			device: String(list[0].device),
			control: control_of(list[0]),
		}
	if (list.length > 1)
		return { say: `${list.length} screens are playing`, act: "card", device: "", control: null }
	return null
}

/**
 * **The clock of one group, as a witness** — `bed.at`/`show.at` when the group is
 * there, and the row's own `at` when it is not: a `show: null` act has no clock
 * of its own to answer with, and the row's own clock is what says it landed.
 */
const witness_of = (row, group) => {
	if (group === "bed") return num(row?.bed?.at) || num(row?.at)
	if (group === "show") return row?.show ? num(row.show.at) || num(row?.at) : num(row?.at)
	return num(row?.at)
}

/**
 * **An act still in flight, or `null`** — "sending…", derived and never
 * remembered (`docs/vidni.md` §7.2).
 *
 * The wire has no request to answer: a hand's act *is* state, and the room's row
 * says when it landed. So the question is one comparison — is my last act's `at`
 * newer than the clock of the group it names? A `bed`/`show` act is answered by
 * that group's own `at` (`bed.at`, `show.at`); the two clockless groups by the
 * row's, which any act moves. A group the row still answers with an older clock
 * is mine on its way; when it is not, there is nothing to say.
 *
 * `last` is `{at, verb, groups, title}` — the hand's last press, kept per
 * claimed screen by `@stores/screens`, and not a map of anything.
 */
export function pending_of(last, row) {
	const at = Number(last?.at) || 0
	// **a row that is gone answers nothing**: without it there is no group clock
	// to wait on, and "sending…" would stand for ever (the surface audit,
	// 2026-11-27)
	if (!at || !row) return null
	const groups = Array.isArray(last.groups) ? last.groups : []
	const owed_by_the_row = groups.some((group) => witness_of(row, group) < at)
	return owed_by_the_row ? { verb: String(last.verb ?? ""), at, title: String(last.title ?? "") } : null
}

/**
 * **Which groups of `row` this device has not drawn yet** — the device's one
 * reader (`docs/vidni.md` §7.1). `drawn` is the row it last drew from (or `null`
 * at boot), and each group is asked by its own law:
 *
 * - **`bed`/`show` by their clocks**: a group whose `at` is not newer than the
 *   one drawn owes nothing, *even when the row around it is newer* — which is
 *   exactly the stale group that loses alone while its sibling lands;
 * - **`idle`/`name` by value** (they carry no clock of their own on the wire):
 *   the same value drawn twice owes nothing, which is what makes a redelivered
 *   act a no-op.
 */
export function owed(drawn, row) {
	const next = row_of(row)
	if (!next) return { bed: false, show: false, idle: false, name: false }
	const before = drawn ? row_of(drawn) : null
	return {
		bed: clock_at(next.bed) > clock_at(before?.bed),
		// **a show that came down has no clock to read** (§7.1): its absence is
		// news exactly when the row is newer than the one this page drew
		show: next.show
			? clock_at(next.show) > clock_at(before?.show)
			: !!before?.show && Number(next.at) > 0,
		idle: home_key_of(next.idle) !== home_key_of(before?.idle),
		name: next.name !== (before?.name ?? ""),
	}
}

/**
 * **What a screen shows for a record, given the box's own answer** — the kind
 * gate (§4) and the drawer's own mode, pure. Which channel that mode lands on is
 * `stage.js::channel_of`'s question, not this one.
 *
 * `truth` is what the box said, never what the sender said:
 *
 * - a media record's probe, read through the one function
 *   (`utils/media.js::kind_of`) — `{kind, title, poster}`, where `kind` is
 *   that function's answer and `poster` its own rung;
 * - a note's own view — `{kind: NOTE, title, body}`;
 * - `{kind: "unknown", said}` where the record could not be read at all.
 *
 * The sender's `kind` is compared here and **only** here: a row that claims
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
		const title = String(truth.title ?? "")
		const body = String(truth.body ?? "")
		// **a note with no words is not a black rectangle** (the surface audit,
		// 2026-11-27): the stage draws its absence the way `unknown` is drawn —
		// the id and one sentence, and no title/body frame around nothing.
		return {
			mode: "note",
			item: {
				key: `note:${record}`,
				id: record,
				title,
				body,
				said:
					title.trim() || body.trim() ? "" : "Nothing is written on this note.",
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

/**
 * **Is there anything on this screen for `Dismiss` to take down?** (§7.3, the
 * owner's report 2026-11-25: *dismiss button doesn't work*).
 *
 * A hand's `dismiss` is obeyed by the device, which answers `false` at its first
 * line when nothing is up — so a panel that offers the press over an empty stage
 * offers an act that does nothing and says nothing. The panel's honesty rule
 * (§7.13) is that the press does not exist then.
 *
 * And **a pin is not a cast** (§7.5): *to take a screen off its pin a hand pins
 * the gear*, so a presentation that *is* the screen's idle cannot be dismissed
 * either — that is the second dead press, and it is the one a photo frame would
 * have offered all day. Hence the two tests: something is up, and it is not what
 * the row says the screen goes back to.
 *
 * A corner, said rather than hidden: a *cast* of exactly the record a screen is
 * pinned to reads as the pin here, and loses its Dismiss. The row's `show`
 * carries no `pinned` field (`db/cue.rs::Show`), so a hand cannot tell the two
 * apart — and a missing press is the honest half of that guess.
 */
export function dismissable_of(row) {
	const state = row_of(row)
	if (!state?.show) return false
	const idle = state.idle
	if (idle === "gear") return true
	// a pinned *reel*: its items are the idle, so the show is the idle while the
	// row's bed is that list
	if (idle.source) return !listed(state.bed) || state.bed.source !== idle.source
	return idle.record !== state.show.record
}

/** One clock, `m:ss` — and **never a dash**: a strip that said `—:—` would be
 *  a screen telling a hand nothing (`docs/vidni.md` §7.7's proof). The spelling
 *  is `@utils/media::duration_pretty`'s, the house's one clock; the second is
 *  floored here, at the call site, because the owner rounds and a strip that
 *  read a second ahead is a display nobody asked to change (`Player.svelte`'s
 *  note says why). Not a number, less than nothing, or a length nobody knows is
 *  `0:00` — the owner's `—:—` is for a face that has a dash to say it with. */
export const clock = (seconds) => duration_pretty(Math.floor(Number(seconds) || 0)) ?? "0:00"

/** The row's clock as a hand's strip draws it: `m:ss / m:ss`. */
export const clock_of = (position, duration) => `${clock(position)} / ${clock(duration)}`

/**
 * **The screen's state, as the cast card reads it** (`docs/vidni.md` §7.13) —
 * the same `@stores/bar` facts the sound slot draws (`bar$`): attached, the
 * screen's row (its name, the list's place, the item, the clock, playing);
 * detached, nothing, because a detached hand's bar is its own element and the
 * card has no bed to describe.
 *
 * The words come from the list's owner, resolved by the device that draws them
 * (`@stores/screens` puts them on `remote$`), so this is a fold and never a
 * catalogue read of its own.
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
 * **The word a pose row asks this device to become**, or `null` — the closed
 * vocabulary, and nothing the row only implies. The row is `pose/{device}`'s
 * own shape (`Pose` on the wire): `{word, at, by}`. It is **not** the stage
 * row's `pose` field — reading that here was the split that made every ask
 * look like nothing (`docs/vidni.md` §7.10).
 */
export function pose_word_of(row) {
	let state = row
	if (typeof state === "string") {
		try {
			state = JSON.parse(state)
		} catch {
			return null
		}
	}
	if (!state || typeof state !== "object") return null
	const word = String(state.word ?? "")
	return POSE_WORDS.includes(word) ? word : null
}

/**
 * **The device writes its own word when it hears a `pose` row** (`docs/vidni.md`
 * §7.10): the row is a hand's request, and the pose is a device fact — so the
 * only act here is this device's own turn. Answers the word written, or `""`
 * when the row asks nothing this build may obey.
 *
 * `turn` is `@stores/pose::turn`, passed in rather than imported: the rule has
 * no browser in it, so `cue.test.js` proves "a `pose:hand` row calls it exactly
 * once" with a counting stand-in, and the store supplies the real one.
 */
export async function obey_pose(row, turn) {
	const word = pose_word_of(row)
	if (!word) return ""
	await turn(word)
	return word
}
