/**
 * **The room's one row** — `stage/{device}` (`docs/vidni.md` §7.1) — as pure
 * rules: its shape, the act a hand's press is, and the clocks it carries. No
 * browser, no box, no socket: `web/apps/talebox/cue.test.js` holds every cell
 * here, and `@stores/screens` is the store that writes and reads it.
 *
 * **A row is state, and a write is an act.** The row is
 *
 *     {at, by, age_ms, name?, idle, bed, show, pose?, error?}
 *
 * — the **box's own clock** at which the last act landed (`at`), the author who
 * wrote it (`by`), the box's age of that act (`age_ms`), the four **groups** a
 * write may name (`bed`, `show`, `idle`, `name`), and the two facts the device
 * owns alone (`pose` in its own row, `error` on this one). A hand does not send
 * a verb: [`act_of`] **translates** a press into the diff of the groups it
 * changes ("`skip`" is `{bed: {index: i + 1, position: 0, playing: true}}`), and
 * the box applies each named group and **stamps it with its own clock** — the
 * one order any room has (`docs/vidni.md` §7.2). So the writer's `at` is an
 * act's identity, never an order, and two machines' clocks are never compared:
 * a hand's press cannot lose to a faster group's writer, and a screen an hour
 * wrong still reports, beats and appears in every picker.
 *
 * **The three jobs of the old `at` are three fields now** (`docs/vidni.md`
 * §7.1, §7.6):
 *
 * - the **merge stamp** — the row's `at` and each group's `at`, written by the
 *   **box** when it accepts an act;
 * - the **sample anchor** — `bed.sampled_at` / `show.sampled_at`, written by the
 *   **device** beside the seconds it read, and the only clock [`session.js::
 *   bar_at`] extrapolates from (`0` for an intent, which does not tick);
 * - the **freshness age** — `age_ms`, the box's own age at the moment it served
 *   the row, which [`age_of`] carries forward on this page's own tick and
 *   [`up`]/[`stale`]/[`claim_up`] judge. A screen whose clock is off by a minute
 *   reads as fresh as it is.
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
import { BED_KINDS, bed_under, chunk_owned, exclusive_of, present_row, word_of } from "./stage.js"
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
 * whole of the merge's unit: each is stamped with its own `at` on the box's
 * clock, so a row is four independent last-writer-wins facts and never one.
 */
export const GROUPS = ["bed", "show", "idle", "name"]

/** How long a screen's row makes it a screen that is up, ms — the box's own
 *  window (`db/cue.rs::STAGE_FRESH_MS`). Three wire beats ([`STAGE_BEAT_MS`])
 *  fit it, so one lost beat is not a screen gone. **It is an age, not a
 *  difference of clocks** (`docs/vidni.md` §6): the row carries the box's own
 *  `age_ms` and this page ages it on its own tick ([`age_of`]) — a screen whose
 *  clock is a minute off still reads fresh while it beats. */
export const STAGE_FRESH_MS = 45_000

/** **How long a hand holds a screen it spoke to**, ms (`docs/vidni.md` §7.4):
 *  thirty minutes with no act and any hand may take the screen *without a
 *  fight* — the difference is not who wins (a later arrival always does) but
 *  whether the hand that lost is told. The box's own number, spelled once here
 *  (`db/cue.rs::AUTHORITY_MS`). */
export const AUTHORITY_MS = 30 * 60_000

/** **How often a screen echoes its clock**, ms (`db/cue.rs::STAGE_BEAT_MS`) —
 *  one beat for a playing screen and an idle one alike, because the echo is no
 *  longer the clock a hand reads. **The wire carries samples for liveness; the
 *  page carries the clock**: the row says where the element was at
 *  `bed.sampled_at` (the device's own clock), and a bar between rows is
 *  `session.js::bar_at`'s arithmetic, repainted on the page's own tick
 *  (`@stores/screens::claim`). Every *change* is still written at once, so this
 *  cadence is only what makes a screen that is up provably up — and it is the
 *  device's own sample clock that buckets the roster's re-list
 *  (`db/cue.rs::ListedRow`). */
export const STAGE_BEAT_MS = 15_000

/** **One late beat is not silence**, ms — the page's own tick
 *  (`@stores/screens::CLOCK_TICK_MS`), and the grace a screen's row is owed past
 *  its beat before a strip may say it stopped answering ([`age_said_of`]): the
 *  row is written at the beat and read a frame later, and the strip reads it on
 *  its own second. Without it every healthy screen flapped the sentence before
 *  each echo. */
export const STAGE_LATE_MS = 1_000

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
		// **the merge stamp**: the box's clock when it accepted the group
		at: num(row.at),
		// **the sample anchor**: the device's clock beside the seconds above; `0`
		// for an intent, which does not tick (`session.js::expected_at`)
		sampled_at: num(row.sampled_at),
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
		// the box's merge stamp, and the device's own anchor beside the film's
		// seconds (absent on an intent: a hand's ±10 s, which does not tick)
		at: num(value.at),
		sampled_at: num(value.sampled_at),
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

/** **Where a screen rests, in three words** (§7.5) — the idle without the card's
 *  `home:` prefix: `the gear`, `an album`, `a list`, or the *kind* of record it is
 *  pinned to (`a picture`, `a sound`). One owner for both lengths: the card says
 *  `home: the gear`, a hand's row says `the gear` (`Screens.svelte`), and neither
 *  is a second spelling of the idle.
 *
 *  **A record's id is not a name** (the house's rule, and the owner's *"do we have
 *  any other info than just an id?"*): a pin of one record used to be drawn as
 *  the record's id, which reads as `home: tadok_lifap`. The kind word is what a
 *  hand can act on before anyone asks the record's owner, so it stands in. */
export function rest_of(home) {
	const value = home_of(home)
	if (value === "gear") return "the gear"
	if (value.source)
		return value.kind === "album" ? "an album" : value.kind ? `a ${value.kind}` : "a list"
	return word_of(value.kind)
}

/** **The words a hand reads for an idle** (§7.5): `home: the gear`, or
 *  [`rest_of`] behind the card's own prefix. */
export function home_said_of(home) {
	return `home: ${rest_of(home)}`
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
 *
 * **`heard_at` is when this page got the row** (default: now), and it is what
 * lets [`age_of`] carry the box's `age_ms` forward between answers without ever
 * comparing its own clock to a writer's. A caller reading a stored value passes
 * the instant it arrived; the socket's subscribers get `now`.
 */
export function row_of(value, heard_at = Date.now()) {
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
		// **the box's own age of the row**, at the instant it answered — the one
		// freshness fact that does not need the reader's clock (`age_of`)
		age_ms: num(row.age_ms),
		heard_at: Number(heard_at) || Date.now(),
		name: String(row.name ?? ""),
		idle: home_of(row.idle),
		bed: bed_of(row.bed),
		show: show_of(row.show),
		pose: POSE_WORDS.includes(String(row.pose ?? "")) ? String(row.pose) : "",
		error: ERRORS.includes(String(row.error ?? "")) ? String(row.error) : "",
	}
}

/** **A group's merge clock** — `bed`'s or `show`'s `at`, in ms; the row's own
 *  `at` when the group is not on it. **The box's clock**, never a writer's: it
 *  is the order a write landed in (`docs/vidni.md` §7.2), and what a hand's own
 *  act is compared with to know it landed ([`pending_of`]) and what it projects
 *  over ([`pressed_row`]). `0` when the group was never written. */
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
		// **a pause is the intent alone** (`docs/vidni.md` §7.1, the one-clock pass):
		// the device's element is the clock, so it pauses where it is and its next
		// sample says where that was. A hand *used* to write the second it had
		// extrapolated on its own clock, and a device three seconds slower sought
		// there — the song jumped by the skew. The hand's own bar freezes where it
		// saw the song (`pressed_row`), and nothing about that drawing is sent.
		case "pause":
			return { ...act, bed: { playing: false } }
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
		// **A list that played out leaves the bed** (the owner: *"at the end of the
		// playlist just clear it from the bed and if there's nothing showing then
		// go to rotating gear"*): the bed group is **emptied** — every body field
		// named `null` (`NO_BED`, the wire's one spelling of a clear) — and the
		// `show` group is not named at all, so a still or a film that is up stays
		// up over a bed that is simply gone. Nothing is paused at its end, nothing
		// replays, and no `error` is written: a finished list is not a refusal.
		case "clear":
			return { ...act, bed: { ...NO_BED } }
		// **a film's own transport is a patch too** (§7.3): a hand has no element
		// to press, so its pause/play and ±10 s are the `show` group's clock —
		// where the film was when the hand pressed, so it never jumps backwards
		// by the age of the sample it read
		case "present_toggle": {
			const show = row?.show
			if (!show || !exclusive_of(show.kind)) return null
			// **the film's clock is the film element's** (the one-clock pass): a hand
			// says pause/play and the device pauses where its own element is, echoing
			// its own sample — a hand's extrapolated second here would seek a skewed
			// screen by the skew. The hand's own drawing freezes where it saw it
			// (`pressed_row`), and that drawing never reaches the wire.
			return { ...act, show: { playing: !show.playing } }
		}
		case "present_step": {
			const show = row?.show
			if (!show || !exclusive_of(show.kind) || position == null) return null
			// **a step is a seek intent**: a target, not a sample (the show's `at` beside
			// it is the box's stamp, and the device draws it at that second and anchors
			// its own sample on its next echo)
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
 * **How old a row is, ms** (`docs/vidni.md` §6) — **an age, never a difference
 * of clocks**. The box answered with its own `age_ms` (how old the row was when
 * it served it), and this page adds the time it has held the row since
 * (`heard_at`). A screen whose clock is off by a minute still reads exactly as
 * fresh as it is, because its clock was never in this arithmetic.
 *
 * A row this page made itself carries no box age and is as old as the moment it
 * was made — `row_of` stamps `heard_at`, and a projection keeps its source's
 * (`pressed_row`).
 */
export const age_of = (row, now = Date.now()) => {
	const age = Number(row?.age_ms)
	const served = Number.isFinite(age) && age >= 0 ? age : 0
	const held = Number(now) - Number(row?.heard_at ?? now)
	return served + (Number.isFinite(held) && held > 0 ? held : 0)
}

/**
 * **Is this act too old to draw at `now`?** (`docs/vidni.md` §7.6) The one
 * rule, and its own boundary: two minutes old is stale, a millisecond short of
 * it is not. It is judged on [`age_of`] — the box's own age carried forward on
 * this page's tick — so a clock one end ahead or behind is not age at all.
 *
 * `row` is a row (or an act); a row with no clock is not state at all
 * (`row_of` refuses it first) and is *not* called stale here, so a caller
 * cannot turn a malformed row into a drawn one by accident. A hand-built row
 * with no `age_ms` is fresh as of the moment it was read.
 */
export const stale = (row, now = Date.now()) => {
	const at = Number(row?.at)
	if (!Number.isFinite(at) || at <= 0) return false
	return age_of(row, now) >= CUE_STALE_MS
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
 *  directory, judged on [`age_of`] against [`STAGE_FRESH_MS`] (`docs/vidni.md`
 *  §6): **an age, not a difference of clocks** — the box's own `age_ms` plus the
 *  time this page has held the row. A screen whose clock is behind the reader
 *  used to age out of the room while it was playing; it cannot now. */
export const up = (row, now, window = STAGE_FRESH_MS) =>
	!!row && Number.isFinite(Number(row.at)) && age_of(row, now) <= window

/** **Is a hand's claim still on a screen that is up?** (§7.1, §7.4) — [`up`]
 *  asked by the claim rather than by the picker. A deleted row (`null`) is never
 *  a screen, and a row past `STAGE_FRESH_MS` **of its own age** is one that went
 *  quiet: the claim fails, the hand's bar is its own palm's again, and the card
 *  says [`QUIET_SAID`] instead of counting up a television that is off. */
export const claim_up = (row, now = Date.now()) => up(row, now)

/** **The one sentence a failed claim leaves** (§7.13) — a state, not a
 *  diagnostic: the screen is gone and the hand is owed no machinery. */
export const QUIET_SAID = "The screen went quiet."

/** **The rows of a picker's list that are still screens that are up** — [`up`]
 *  applied to the box's answer, on this page's own tick. The box pings the
 *  `stage` roster on every press that chose something and once per beat
 *  (`db/cue.rs::StageWrite`, `ListedRow`), but a row that merely went quiet
 *  between pings is the page's to drop: `@stores/screens::screens$` re-filters
 *  with this on a local tick, and never waits for a wire the roster may not
 *  send. */
export const fresh_rows = (rows, now = Date.now()) =>
	(Array.isArray(rows) ? rows : []).filter((row) => up(row, now))

/**
 * **Is there a door a cast could go to?** (`docs/vidni.md` §7.12, §7.13) — the
 * words a cast press wears, or `""` when the press would have nowhere to land.
 *
 * The owner, with music playing on this hand: *"why is the cast button still
 * showing for media playing on this hand when there's no screens available"*.
 * A door that cannot act is not a door: with **no other screen up** there is
 * nothing to cast *to*, and with a screen already **attached** the hand has
 * answered *where to?* already (the picker would be the card asking again).
 * `me` is this device: a hand is never offered itself — its own row is the
 * palm's sound, not a screen — and `held_by` screens stay offered (a takeover
 * is legal, §7.4).
 *
 * Pure, so the room's own row, the record pages' buttons and the tests read
 * one answer (`@stores/screens` publishes it as `@stores/talebox/cast.js`'s
 * `door$`).
 */
export function cast_door_of(rows, { attached = "", me = "", now = Date.now() } = {}) {
	if (String(attached ?? "")) return ""
	const other = fresh_rows(rows, now).some(
		(row) => row?.device && String(row.device) !== String(me ?? ""),
	)
	return other ? "Cast to a screen" : ""
}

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
 * **Does this screen hold anything at all?** — the question [`active_of`] is not:
 * a bed with a record or a list, or a show with either, **paused or playing**.
 *
 * The owner's list (2026-11-27) draws two kinds of row: *"if active what they're
 * playing … if inactive just their name/id slightly dimmer"*. A screen paused
 * mid-song is the first kind — a hand that paused it is owed a play button, not
 * a name — and only a screen holding nothing at all is the second.
 */
export function holds_of(row) {
	const bed = bed_of(row?.bed)
	const show = show_of(row?.show)
	return !!(bed.record || listed(bed) || show?.record || show?.list)
}

/**
 * **Which channel a row's words come from** — a **film** names itself (its own
 * `show` group carries the clock and the record, and the bed is paused under it,
 * §7.3); a still does not, so the bed keeps playing underneath and keeps the
 * row (`stage.js::exclusive_of` is the one question, as everywhere else).
 */
export function channel_of(row) {
	const show = show_of(row?.show)
	return show && exclusive_of(show.kind) ? show : bed_of(row?.bed)
}

/**
 * **Which channel a row is *named* by** — and it is not the channel a transport
 * acts on ([`channel_of`]). A **film** names itself and carries the clock; the
 * **bed** names itself when it holds a body; and a **still** (a picture, a note,
 * a silent reel) names itself when the bed under it holds nothing — a photograph
 * on a screen *is* what that screen has, even though there is nothing to press.
 *
 * Without this a row showing a picture said nothing at all (the bed was empty, so
 * its words were empty), which is the owner's *"does the screen state not say
 * what kind of media it has?"* (2026-11-27).
 */
export function named_of(row) {
	const show = show_of(row?.show)
	if (show && exclusive_of(show.kind)) return show
	const bed = bed_of(row?.bed)
	if (bed.record || listed(bed)) return bed
	// **a slideshow names its list**, so its row can say *which* picture is up and
	// where in the reel: `show` carries the list under `list`, and a caller that
	// resolves items asks the same two fields a bed has (`kind`/`source`)
	if (show?.list) return { ...show, kind: show.list.kind, source: show.list.source }
	return show ?? bed_of(null)
}

/**
 * **Is there anything a row's one glyph could press?** — the same question
 * `@stores/bar::transport` asks of an attached screen, off a `stage` row: a
 * **film's** own toggle, or a **bed that names a body** (a record, or a list).
 *
 * **A still is words, not a clock** (§7.3): a picture or a note over a stopped
 * room has nothing to play, nothing to pause and nothing to seek — the row keeps
 * its name and loses the glyph, exactly as the attached bar does. Without this
 * the list offered a play button at a screen holding only a photograph, which
 * sent a `play` at an empty bed and did nothing where the person was looking.
 */
export function transport_of(row) {
	const show = show_of(row?.show)
	if (show && exclusive_of(show.kind)) return true
	const bed = bed_of(row?.bed)
	return !!bed.record || listed(bed)
}

/**
 * **The one press a row's glyph makes** — the row's *only* control (the owner:
 * *"nothing but this play pause button is pressable"*), and never a cast: aiming
 * at the rest of the row is the attach.
 *
 * A film toggles its own transport (`@stores/screens::present_toggle`, §7.3 —
 * the bed's `pause` cannot act under it); the music is a `play`/`pause` cue at
 * that screen (§7.2), named against the row it was read off so it lands at the
 * second the row is at rather than at zero (`@stores/screens::press`'s `opts.row`).
 *
 * **`null` when there is nothing to press** ([`transport_of`]) — the caller draws
 * no glyph, because a control that cannot act is not a control.
 */
export function press_of(row) {
	if (!transport_of(row)) return null
	const show = show_of(row?.show)
	if (show && exclusive_of(show.kind)) return { verb: "present_toggle", film: true }
	return { verb: active_of(row) ? "pause" : "play", film: false }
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

/**
 * **What a row's first line says** — the row's one strong word, at both mounts
 * (`Screens.svelte`), and the answer to *what is on this screen*.
 *
 * **A still's kind is the whole of it.** A picture's or a note's own name is the
 * file it was uploaded as (`tavla_f953e2a2-…`) or a note nothing here can read,
 * and the sleeve already says which picture it is — so a row with nothing to play
 * says *what kind of thing* is up, exactly as the attached bar does
 * (`@comps/SoundPill`'s `still-name`). It is the same rule both places, so a
 * hand reads one row shape whether or not it is on the screen.
 *
 * A row **with** something to play names the thing: the item's title, the film's,
 * the record's — the caller's resolved word (`screens_list.js::row_words`), and
 * the kind word while the list's owner is still being asked.
 */
export function title_of(row, title = "") {
	const kind = word_of(named_of(row).kind)
	if (!transport_of(row)) return kind
	return String(title ?? "") || kind
}

/**
 * **What a row's second line says about a presentation** — `a picture over the
 * music`, a film `on the screen` — or `""`.
 *
 * `""` in two honest cases: **a bed alone** (a wave and a clock already say it is
 * a sound, and a word for it is noise), and **a still with nothing under it** (its
 * kind *is* the row's title, [`title_of`]). What is left is the sentence a hand
 * actually needs: a screen wearing a picture while the music plays is not the same
 * screen as one playing the music, and the row used to say nothing about it.
 *
 * The words are `strip_of_bar`'s own (`present_said_of`), so the room's row and
 * the cast card cannot describe one screen two ways.
 */
export const over_said_of = (row) =>
	transport_of(row) ? present_said_of(show_of(row?.show)) : ""

/**
 * **A presentation, as a hand reads it** — `a picture over the music`, a film
 * `on the screen` (it pauses the bed, §7.3), and a bare kind word when the bar has
 * nothing to play and the still is the whole of what is up.
 *
 * `present` is the bar's own `{record, kind}` (`@stores/bar`) or a row's `show`;
 * both carry the two fields the words are made of.
 */
export function present_said_of(present, { transport = true } = {}) {
	const kind = String(present?.kind ?? "")
	const record = String(present?.record ?? "")
	if (!record || !kind) return ""
	const word = word_of(kind)
	if (!transport) return word
	return `${word} ${bed_under(kind) === "paused" ? "on the screen" : "over the music"}`
}

/**
 * **Who else is driving a screen** (§7.4), as a row says it: `held by ruben`, or
 * `""` — the room's own row and nothing else. The author of a row is the screen
 * itself when it is only echoing (`holder_of`), and it is *this* hand when the
 * hand has pressed anything at all, so neither is another hand and neither is
 * worth a word.
 */
export function held_said_of(row, device = "", by = "", now = Date.now()) {
	const held = holder_of(row, device, now)
	if (!held?.from || !held.live || held.from === String(by ?? "")) return ""
	return `held by ${held.from}`
}

/**
 * **A row's sleeve, or `""`** — kurji's own rung per kind (`@utils/media::poster_url`),
 * and **only where a door can answer**. A note is chunk's record and an unread kind
 * is a sentence (`stage.js::chunk_owned`): kurji's `/{id}` can only refuse both, and
 * a broken `<img>` draws the browser's torn glyph where the row expected a picture.
 * The rule is `@stores/bar`'s, said once more for the rows it hands the room.
 */
export const poster_of = (id, kind) =>
	id && !chunk_owned(kind) && String(kind) !== "unknown" ? poster_at(id) : ""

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
 * **The box's stamp of one group** — `bed.at`/`show.at` when the group is there,
 * and the row's own `at` when it is not: a `show: null` act has no clock of its
 * own to answer with, and the row's own stamp is what says it landed. **The
 * box's clock, never a writer's** (`docs/vidni.md` §7.2): this is the one place
 * a group's witness is read, so `pending_of` and `pressed_row` cannot drift
 * about which clock they were comparing.
 */
export const witness_of = (row, group) => {
	if (group === "bed") return num(row?.bed?.at) || num(row?.at)
	if (group === "show") return row?.show ? num(row.show.at) || num(row?.at) : num(row?.at)
	return num(row?.at)
}

/** **One group of an act, folded onto the group it patches** — the box's own
 *  rule (`db/cue.rs::BedPatch::onto`): a field the act names is set, a field it
 *  names as `null` is cleared, and a field it leaves alone keeps what it had.
 *
 *  Two rules of the one-clock pass live here, and both are **drawings**, never
 *  wire values: a second the act names with no sample anchor is an intent and
 *  does not tick (`sampled_at: 0`); and a pause (`playing: false`, no position)
 *  freezes the bar at the second this page extrapolated at the press — the
 *  device will pause where its own element is, so the hand is not left reading
 *  a fifteen-second-old sample until the echo lands. Neither is sent: the act
 *  carries only `{playing: false}` (`cue.js::act_of`).
 *
 *  The group's `at` is **not** touched: it is the box's merge stamp, and a
 *  drawing must not invent one — `pressed_row` decides "already drawn" from the
 *  box's own stamp of the act (`last.stamps`), never from a clock this page
 *  made up. */
function patched(before, patch, at) {
	const next = { ...(before && typeof before === "object" ? before : {}) }
	for (const [field, value] of Object.entries(patch ?? {})) {
		if (value === null) delete next[field]
		else next[field] = value
	}
	if (patch && "position" in patch && !("sampled_at" in patch)) next.sampled_at = 0
	if (patch && patch.playing === false && !("position" in patch)) {
		next.position = expected_at(before, at)
		next.sampled_at = 0
	}
	return next
}

/**
 * **The row a press makes, drawn before the box answers** (`docs/vidni.md`
 * §7.1, §7.2) — the hand's own projection of its act, so a press is on the
 * glass at the speed of a press and not at the speed of a television.
 *
 * The owner: *"out of sync for a whole 15 seconds… unacceptable"*. The box is
 * fast, and since the self-ping pass the presser **does** hear its own row echo
 * (`common/src/socket.rs`: a bare ping is never skipped) — but a drawing that
 * waited for a re-read would still be a round trip behind the finger. So the act
 * the hand already holds (`@stores/screens::acts`) is applied locally and the
 * echo's own no-op rule is the box's: **my act has landed once the row's group
 * carries the box's stamp of it** (`last.stamps`, filled from the write's answer
 * — `witness_of`). Until then the projection is what the glass shows; the moment
 * the echo (or the answer) catches up it is a **no-op**, so a drawn row can
 * never be newer than the truth for longer than one round trip.
 *
 * `last` is the hand's in-flight act: `{at, by, groups, patch, stamps?, …}`,
 * where `patch` is the act's own group values and `stamps` the box's witness per
 * group, from the answer. Before the answer there is no stamp, and the press is
 * exactly what should be drawn. A row that is not a row, or an act with nothing
 * to say, is handed back untouched.
 */
export function pressed_row(row, last) {
	const state = row_of(row)
	const patch = last?.patch
	if (!state || !patch || typeof patch !== "object") return row
	const groups = Array.isArray(last.groups) ? last.groups : []
	const stamps = last?.stamps && typeof last.stamps === "object" ? last.stamps : null
	const at = Number(last?.at) || Date.now()
	let out = row
	for (const group of groups) {
		if (!GROUPS.includes(group) || !(group in patch)) continue
		// the box's own stamp of the act decides when the drawing is a no-op
		const stamp = stamps && Number(stamps[group])
		if (stamp && witness_of(row, group) >= stamp) continue
		if (out === row) out = { ...row }
		if (group === "bed") out.bed = patched(row?.bed, patch.bed, at)
		else if (group === "show") out.show = patch.show == null ? null : patched(row?.show, patch.show, at)
		else out[group] = patch[group]
		// **whose word the glass is showing** while the row has not heard the act:
		// the presser's. The row's `at` is the box's stamp and is left alone — it is
		// the age's clock, not a local drawing's to move.
		out.by = String(last.by ?? out.by ?? "")
	}
	return out
}

/**
 * **The roster with the box's own answers folded in** — a press's answer
 * outranks the roster until the roster has caught up with it.
 *
 * The box *answers* the write with the standing row (`slepau/chunk/src/socket.rs`),
 * and that answer is the freshest reading of the screen this page will get, so
 * `@stores/screens` keeps it per device (`answered`) and draws it over the
 * roster — a millisecond-old row instead of a fifteen-second-old one — until the
 * roster's own `at` reaches the answer's. Both `at`s are the **box's** stamps
 * (`docs/vidni.md` §7.2), so this is one clock comparing with itself. The answer
 * carries no `device`; the caller splices it in.
 */
export function rows_with(roster, answered) {
	const list = Array.isArray(roster) ? roster : []
	const said = answered && typeof answered === "object" ? answered : {}
	const out = []
	const seen = new Set()
	for (const row of list) {
		const device = String(row?.device ?? "")
		if (!device) continue
		seen.add(device)
		const answer = said[device]
		out.push(answer && Number(answer.at) >= Number(row?.at ?? 0) ? answer : row)
	}
	for (const device of Object.keys(said)) {
		if (seen.has(device)) continue
		if (said[device]) out.push(said[device])
	}
	return out
}

/**
 * **An act still in flight, or `null`** — "sending…", derived and never
 * remembered (`docs/vidni.md` §7.2).
 *
 * **The wire has no request to answer**: a hand's act *is* state, and the room's
 * row says when it landed. The box **owns the merge** (`docs/vidni.md` §7.2), so
 * "did mine land" is one clock asking one clock: the write's answer carries the
 * box's stamp of each group the act named (`last.stamps`, via [`witness_of`]),
 * and the row is mine on its way while a group still answers with an older stamp
 * than that. Without the answer yet there is nothing but the send, so the act is
 * owed — which is exactly when "sending…" is true.
 *
 * `last` is `{at, verb, groups, title, stamps?}` — the hand's last press, kept
 * per claimed screen by `@stores/screens`, and not a map of anything. `at` is
 * the **hand's** clock at the press: the deadline is the hand's own hold, and
 * is never compared with a box stamp.
 *
 * **An act has a deadline** (the owner: a dead screen showed *sending…* for up
 * to 45 s). A row that has not answered a group within
 * [`STAGE_BEAT_MS`] — one beat, the screen's own promise that it is up — is
 * **lost**, and the strip says so ([`LOST_SAID`]) rather than pretending the
 * press is still on its way. A slow screen that answers late clears it (the
 * row catches up and the act is answered); a screen that is off keeps the
 * sentence until the hand lets go, which is the honest half of a bar over a
 * dead television. A `row` that is gone is the same question asked earlier: it
 * answers nothing, so the beat's deadline is the only thing left.
 */
export function pending_of(last, row, now = Date.now()) {
	const at = Number(last?.at) || 0
	if (!at) return null
	const groups = Array.isArray(last.groups) ? last.groups : []
	const stamps = last?.stamps && typeof last.stamps === "object" ? last.stamps : null
	const owed_by_the_row =
		!row ||
		groups.some((group) => {
			const stamp = stamps && Number(stamps[group])
			return !stamp || witness_of(row, group) < stamp
		})
	if (!owed_by_the_row) return null
	const lost = Number(now) - at >= STAGE_BEAT_MS
	return { verb: String(last.verb ?? ""), at, title: String(last.title ?? ""), lost }
}

/** **How old a screen's last word is, when it is old enough to say** — the
 *  sentence a strip owes a hand pressing at a screen that has not beaten
 *  ([`STAGE_BEAT_MS`]). A press still goes out at a silent screen (a sleeping
 *  television wakes on one); what it must not do is leave the bar looking
 *  answered. `""` while the row is inside the beat — **plus the page's own
 *  tick**, because the beat is a promise and not a metronome: the row lands a
 *  frame or two after the box accepted it and the strip reads it on its own
 *  second, so judged at exactly one beat every healthy screen flapped this
 *  sentence for a moment before each echo (the owner, 2026-11-28: *"the screen
 *  isn't answering? when the screen is clearly updating its state on the
 *  server"*) — or when there is no row at all (a claim that never heard
 *  anything is `landing`, not a dead screen).
 *
 *  The words are the owner's: *"the screen isn't answering — last word 12 s
 *  ago"*.
 */
export function age_said_of(row, now = Date.now()) {
	const at = Number(row?.at) || 0
	if (!at) return ""
	const age = age_of(row, now)
	if (!Number.isFinite(age) || age <= STAGE_BEAT_MS + STAGE_LATE_MS) return ""
	return `the screen isn't answering — last word ${Math.floor(age / 1000)} s ago`
}

/**
 * **Which groups of `row` this device has not drawn yet** — the device's one
 * reader (`docs/vidni.md` §7.1). `drawn` is the row it last drew from (or `null`
 * at boot), and each group is asked by its own law:
 *
 * - **`bed`/`show` by their clocks**: a group whose `at` is not newer than the
 *   one drawn owes nothing, *even when the row around it is newer* — one
 *   group's stamp moving is news about that group only;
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
 *
 * **One strip for every surface** (`docs/vidni.md` §7.13): rilti's bar draws
 * this fold too, so the two bars cannot disagree about a screen — which pose
 * the hand is in, what kind of thing is up when there is nothing to press
 * (`still`), the session and its place (`session`/`index`/`of`), and the two
 * sentences that outlive the reading (`taken`/`held_by`). `null` means *there
 * is no screen to describe* — a detached hand's bar is its own element.
 */
export function strip_of_bar(bar) {
	if (!bar?.remote) return null
	const present = present_row(bar.present)
	const kind = String(bar.kind ?? "")
	// **the no-transport kind word** — `@stores/bar`'s own when it carries one, and
	// the same law when a caller hands this fold a raw bar: a still is *a picture*
	// or *a note*, never a clock
	const still = String(bar.still ?? "") || (!bar.transport && kind ? word_of(kind) : "")
	return {
		pose: ROOM_POSES.includes(String(bar.pose)) ? String(bar.pose) : "bar",
		name: bar.name || String(bar.device || ""),
		clock: clock_of(bar.position, bar.duration),
		playing: !!bar.playing,
		// **what a screen is doing** — three words, or the kind it is when there is
		// nothing to press: a still over a stopped room is *a picture*, never
		// *paused*, which is the clock of a body nobody has (§7.3)
		said: still || (bar.playing ? "playing" : "paused"),
		title: String(bar.title ?? ""),
		place: String(bar.place ?? ""),
		home: bar.home ?? "gear",
		home_said: home_said_of(bar.home),
		over: present?.record ?? "",
		over_kind: present?.kind ?? "",
		// **the room's own words** (`Screens.svelte` passes the same flag): a still
		// over a stopped room is *a picture*, and a film is *a video on the screen*
		over_said: present_said_of(present, { transport: !!bar.transport }),
		error: bar.error ?? "",
		error_said: error_said_of(bar.error),
		// **the bar's record and its kind** — what a sleeve is drawn of, and what a
		// no-transport row says it is looking at
		id: String(bar.id ?? ""),
		kind,
		still,
		// **the three questions the room's bar asks** (`@stores/bar`'s own): is
		// there a body, is there anything to press, and whose seconds are these —
		// so a surface that draws this fold (rilti's bar) answers them the same way
		device: String(bar.device ?? ""),
		blank: !!bar.blank,
		transport: !!bar.transport,
		film: !!bar.film,
		position: Number(bar.position) || 0,
		duration: Number(bar.duration) || 0,
		artist: String(bar.artist ?? ""),
		// **the session a bar compares** (`kind:key`) and where in it the screen is
		session: String(bar.session ?? ""),
		index: Number(bar.index) || 0,
		of: Number(bar.of ?? 0) || 0,
		// **who else is in the room** (§7.4), off the same authority clock the
		// claim reads (`@stores/bar::pose$`)
		taken: !!bar.taken,
		held_by: String(bar.held_by ?? ""),
	}
}

// ── the room under *you*, as one of four poses ───────────────────────────

/** **The one word a room's head is in** (`Screens.svelte`) — the hand's
 *  attachment decides, never the surface that happens to be drawing it (§7.2). */
export const ROOM_POSES = ["own", "bar", "landing", "quiet"]

/**
 * **What a hand's room is showing at its head** — the screen this hand is on, or
 * its own sound, and the two states of an attachment with no echo to draw.
 *
 * - **`own`** — no screen: the room is a list of doors and this hand's own sound, if
 *   it has one. The hand's own row is drawn here and **nowhere else**: while a
 *   screen is attached the bar is the screen's (§7.2, *one sound is one row*).
 * - **`bar`** — attached, with the screen's reading in hand (`@stores/bar::remote`):
 *   the bar and the strip under it.
 * - **`landing`** — attached, and the screen's first echo has not landed: the row is
 *   the screen's name and the let-go, and **it never falls back to the palm's own
 *   song** — the bug this pose exists for (a press that attached drew the hand's
 *   own last track for as long as the box took to answer).
 * - **`quiet`** — attached, and the screen went quiet under the hand (its row was
 *   deleted or aged out, `cue.js::QUIET_SAID`): the row keeps the screen's name and
 *   the let-go, and says the one sentence it owes.
 *
 * `echo` is "the screen's reading is in hand", which is `@stores/bar`'s `remote`
 * and not a second subscription: an attached hand with no `remote` has nothing to
 * draw a bar *from*, whatever the reason.
 */
export function room_pose(attached = "", { echo = false, quiet = false } = {}) {
	if (!String(attached ?? "")) return "own"
	if (quiet) return "quiet"
	return echo ? "bar" : "landing"
}

/** **An act on its way** — the one word a strip owes a hand that has just pressed
 *  something at a screen (`cue.js::pending_of`): derived, never remembered (§7.2). */
export const PENDING_SAID = "sending…"
export const pending_said = (pending) =>
	pending ? (pending.lost ? LOST_SAID : PENDING_SAID) : ""

/** **An act nobody answered** — a whole beat with no group clock moved, so the
 *  press is not in flight any more: it is the screen that did not take it. */
export const LOST_SAID = "the screen didn't take it"

/** **A screen picked a beat ago, whose first echo has not landed** (`room_pose`'s
 *  `landing`) — the one state the room can draw and the bar cannot: there is no
 *  reading yet, so the row is the screen's name, this sentence, and the let-go. */
export const LANDING_SAID = "waiting for the screen…"

/** **A screen another hand took** (§7.4) — the sentence the card and the room both
 *  owe, and the reason neither spells it itself. */
export const TAKEN_SAID = "Another hand took the screen."

/**
 * **What a hand is owed about the screen it is on** (§7.4, §7.13) — one sentence,
 * and `""` most of the time (a screen answering its own hand says nothing).
 *
 * The order is the room's: a **quiet** screen is not a screen any more, so it is
 * said first; a **takeover** is next (the screen is somebody else's now); and a
 * **holder** last — the hand is still driving, and the row says who else is in the
 * room. The card's `data-cast-status` and the room's strip draw the same fold, so
 * one screen cannot be *held by ruben* in the corner and *another hand took it* on
 * home.
 */
export function claim_said(claim) {
	if (!claim) return ""
	if (claim.quiet) return QUIET_SAID
	if (claim.taken) return TAKEN_SAID
	if (claim.held_by) return `Held by ${claim.held_by} — a press takes it over.`
	return ""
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
