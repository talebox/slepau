/**
 * **The wire's patch shape** — the act a hand's press is ([`act_of`]), the groups
 * a write may name ([`GROUPS`]), and the two group shapes an act patches
 * ([`bed_of`], [`show_of`]). One of the four subjects `@talebox/cue` is made
 * of; the barrel every surface imports is `web/apps/talebox/cue.js`, and the
 * row's own doc is there too (`docs/vidni.md` §7.1, §7.2).
 *
 * **A row is state, and a write is an act.** A hand does not send a verb:
 * [`act_of`] **translates** a press into the diff of the groups it changes
 * ("`skip`" is `{bed: {index: i + 1, position: 0, playing: true}}`), and the box
 * applies each named group and **stamps it with its own clock** — the one order
 * any room has. **`null` is a field's absence** (`source: null` turns a list into
 * a lone record, `show: null` takes the show down, `idle: "gear"` un-pins), which
 * is why every clearing act here says `null` rather than `""`.
 *
 * [`patched`] is the box's own merge rule (`db/cue.rs::BedPatch::onto`) in the
 * page's hand — a field the act names is set, one it names `null` is cleared,
 * one it leaves alone keeps what it had — and it is a **drawing**, never a wire
 * value: `cue.js::drawn_row` is the only caller, and the act it folds is the
 * one the hand already sent.
 */
import { exclusive_of } from "./stage.js"
import { expected_at } from "./session.js"
import { listed, home_of } from "./cue_read.js"
import { POSE_WORDS } from "./cue_said.js"

/**
 * **The groups a write may name** — the closed vocabulary of an act, and the
 * whole of the merge's unit: each is stamped with its own `at` on the box's
 * clock, so a row is four independent last-writer-wins facts and never one.
 */
export const GROUPS = ["bed", "show", "idle", "name"]

/** A finite, non-negative number, or `0` — the one floor every clock on the row
 *  gets, so a strip can never draw `NaN:NaN`. */
export const num = (v) => (Number.isFinite(Number(v)) && Number(v) >= 0 ? Number(v) : 0)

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
 * This is the seam the surfaces keep: `Shell.svelte`, `ScreensPanel.svelte`,
 * `Vidni*.svelte`, rilti's bar and the pixel walk still say a verb, and a verb is
 * a diff of state and nothing else.
 *
 * `row` is what the press was made against (the row the hand last read), which
 * the verbs that step or pause need: a `skip` names the next index, and a `pause`
 * the second it paused at. `of` is the list's length when the presser knows it
 * (the bar resolves the list it is on): a `skip` at the last item asks for
 * nothing — a list is not a ring (§7.9) — so the act is `null` rather than an
 * index no item has. `null` is "this press asks for nothing this build can say"
 * — a `skip` with no list to step, a `seek` with no position — and the caller
 * writes no row at all.
 */
export function act_of(verb, { at = Date.now(), by = "", row = null, record = "", kind = "", session = null, position = null, index = null, of = 0, name = "", present = "", pose = "", home = null } = {}) {
	const when = Number(at) || Date.now()
	const who = String(by ?? "")
	const act = { at: when, by: who }
	switch (String(verb)) {
		case "load": {
			const items = Array.isArray(session?.items) ? session.items : []
			if (!session?.key || !items.length) return null
			const index = Math.max(0, Math.trunc(Number(session.index)) || 0)
			// **a `load` names its second when the caller has one**
			// (`hand.js::cast`'s `held_second`: a list a palm played back to a screen,
			// and the panel's `Cast` of the hand's own queue): the device
			// starts the list's item and seeks to the row's own second (`screen.js:935`),
			// the same road a screen that reloaded mid-song takes. A cast of a list the
			// hand does not hold names none, so that list starts at its item's first second.
			const from = Number(position)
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
			// **a new bed is not a new screen** (the owner, 2026-11-28: *"make the
			// screen not change the view to the music when setting a new bed and
			// instead keep showing the cast (what's on top)"*): the act names the
			// `bed` group and **no `show`** — a patch cannot touch a group it does not
			// name, so a picture (or a note) stays up and plays under the new bed. A
			// film is exclusive by its own rule (`stage.js::exclusive_of`), and the
			// acts that do take a show down say `show: null` (`dismiss`, `stop`,
			// `release`, `pin`) — the two spellings are two different words
			return {
				...act,
				bed: {
					kind: String(session.kind || "album"),
					source: String(session.key),
					// a bed names a list **or** a record, so the record goes by name
					record: null,
					index,
					position: Number.isFinite(from) && from > 0 ? from : 0,
					duration: 0,
					playing: true,
				},
			}
		}
		// **A single record takes the bed's body** (§7.2): a bed names a list or a
		// record, never both, so the list's two fields are cleared by name. **The
		// `show` group is not named here either** — a song asked for under a picture
		// leaves the picture up, with the song playing beneath it (`load` says why)
		case "play":
			// **a play is the intent alone, and the drawing starts at the bar's own
			// second**: the device resumes from where its element was paused, so the
			// hand draws *that* second and climbs from the press (`patched`) — a start
			// extrapolated from the paused row's age read `0:28` over a paused `0:23`
			// (the owner's recording, 2026-11-30)
			//
			// **A `position` is this verb's when the caller names one** (§7.2's
			// `hand.js::cast` → `held_second`): a body that was playing on the palm moves to
			// the screen at its own second, and that has to be **one** act — a `play` and then
			// a `seek` raced the device's load: it seeks when a *patch* names a second
			// (`screen.js:801`, `:885`), and a seek that arrives while the element is
			// still loading is a second nobody applies, so the song started at 0 and
			// stayed there (the owner, 2026-12-03: *"screen isn't playing from same time
			// as the hand when a song moves over"*). A record asked for without one is
			// still its own first second.
			const from = Number(position)
			if (!record) return { ...act, bed: { playing: true } }
			return {
				...act,
				bed: {
					kind: null,
					source: null,
					record: String(record),
					index: 0,
					position: Number.isFinite(from) && from > 0 ? from : 0,
					duration: 0,
					playing: true,
				},
			}
		// **a pause is the intent alone** (`docs/vidni.md` §7.1, the one-clock pass):
		// the device's element is the clock, so it pauses where it is and its next
		// sample says where that was. A hand *used* to write the second it had
		// extrapolated on its own clock, and a device three seconds slower sought
		// there — the song jumped by the skew. The hand's own bar freezes where it
		// saw the song (`drawn_row`), and nothing about that drawing is sent.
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
			const count = Math.max(0, Math.trunc(Number(of)) || 0)
			if (show?.list) {
				const to = step_of(index, Number(show.index) + 1)
				// **a list is not a ring** (§7.9): a step past its last item asks for
				// nothing, and an index nobody holds is a room that blanks
				if (count > 0 && to >= count) return null
				// **the next item's hold is the device's to arm** (§7.3): a step clears
				// the one it replaced rather than carrying a clock across bodies
				return { ...act, show: { index: to, until: null } }
			}
			const bed = row?.bed
			if (!listed(bed)) return null
			const to = step_of(index, Number(bed.index) + 1)
			// **the last item's skip asks for nothing** (§7.9): `skip` is the next
			// item, and a list is not a ring — the room's own arrow asks the same
			// question of its own list (`stage.js::after_of`), and this is the hand's
			// half of that one answer
			if (count > 0 && to >= count) return null
			// **the new body's length is zero, not the one it left**: a patch leaves
			// the fields it does not name, and a `skip` that named `position: 0` alone
			// carried the previous item's `duration` onto the new item's row
			return { ...act, bed: { index: to, position: 0, duration: 0, playing: true } }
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
			// otherwise refuse a merged show that is both.
			//
			// **A body is a new clock** (the owner's report: a new film drew the last
			// film's seconds until its first sample): a `show` patch leaves every field
			// it does not name standing, so the seconds and their anchor are named
			// `0` here — the same rule a `skip` keeps for the bed (`duration: 0`), and
			// `sampled_at: 0` is the wire's own "an intent, not a sample". The device's
			// first sample of the new film is what puts a real second on the row.
			return {
				...act,
				show: { record: what, kind: String(kind ?? ""), list: null, until: null, position: 0, duration: 0, sampled_at: 0 },
			}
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
			// (`drawn_row`), and that drawing never reaches the wire.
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
		// **§7.10's one writer**: the device says its own word —
		// `@stores/pose::turn` → `say` translates this page's `pose/{device}` write. **No
		// hand's *cast* has this verb**: a hand's own settings row does change its own
		// device's pose (`apps/auth/Account.svelte:684-718`, `apps/talebox/Vidni.svelte:306`),
		// through `turn`, and the act's author is then the device itself — a row signed
		// by any other author is refused (the box refuses a pose whose author is not
		// the device it is addressed to). The row is `Pose` on the wire — `{word, at,
		// by}` (slepau/chunk's `db/cue.rs`) — so the act says `word`, never a
		// pre-migration `pose` field the box would refuse.
		case "pose":
			return POSE_WORDS.includes(String(pose ?? "")) ? { ...act, word: String(pose) } : null
		default:
			return null
	}
}

/** **One group of an act, folded onto the group it patches** — the box's own
 *  rule (`db/cue.rs::BedPatch::onto`): a field the act names is set, a field it
 *  names as `null` is cleared, and a field it leaves alone keeps what it had.
 *
 *  **The group a clocked act draws is the group at the act's own instant**
 *  (`docs/vidni.md` §7.1): a second the act names is where the body will be
 *  when it lands (a `seek`'s target), and an act that names only the word
 *  (`playing`) says the second the bar read at the press — [`expected_at`] over
 *  the row's age turned into a page instant (`anchor`, `cue_age.js::seen_at`),
 *  **never** the device's `sampled_at` against this page's clock, which is two
 *  machines' clocks subtracted. The drawing's anchor is the act's `at` (a
 *  *page* instant), so the read that follows (`cue_age.js::row_at`) ticks the
 *  drawn second from the press: a play on a paused row starts at the second a
 *  person can see and climbs, a pause freezes where it stood, and neither jumps
 *  when the box's echo lands on the same number.
 *
 *  **An anchor the act names is the act's** (`sampled_at: 0` is the wire's own
 *  "an intent, not a sample", `present`'s new body): a drawing does not tick a
 *  second the writer said has no measurement behind it. None of this is sent:
 *  the act carries only what `cue.js::act_of` wrote.
 *
 *  The group's `at` is **not** touched: it is the box's merge stamp, and a
 *  drawing must not invent one — `drawn_row` decides "already drawn" from the
 *  box's own stamp of the act (`last.stamps`), never from a clock this page
 *  made up. */
export function patched(before, patch, at, anchor = 0) {
	const next = { ...(before && typeof before === "object" ? before : {}) }
	for (const [field, value] of Object.entries(patch ?? {})) {
		if (value === null) delete next[field]
		else next[field] = value
	}
	if (!patch || !("position" in patch || "playing" in patch)) return next
	if (!("position" in patch)) next.position = expected_at(anchor ? { ...before, sampled_at: anchor } : before, at)
	if (!("sampled_at" in patch)) next.sampled_at = at
	return next
}
