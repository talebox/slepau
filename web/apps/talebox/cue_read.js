/**
 * **The row and its drawings** — the row's shape ([`row_of`]) and every line a
 * surface draws off it: what a hand's row says, which channel names it, what one
 * press its glyph makes, and which groups a device still owes. One of the four
 * subjects `@talebox/cue` is made of; the barrel is `web/apps/talebox/cue.js`,
 * and the row's own doc is there (`docs/vidni.md` §7.1, §7.2, §7.5, §7.13).
 *
 * **The sentences are not here.** A drawing picks the facts off the row; the
 * words a person reads are `./cue_said.js`'s, the clocks `./cue_age.js`'s and
 * the patch shape `./cue_acts.js`'s — so the card, the room's strip and rilti's
 * bar cannot describe one screen two ways, because there is one place for each
 * half.
 *
 * **A row is read, never obeyed** (`docs/vidni.md` §2): nothing in this file
 * answers a row it was handed — `owed` says what changed, `drawn_row` folds the
 * two readings a page owns beside a row (the box's answer to its own write, and
 * the act still on the glass) into the row a surface draws, and the device's one
 * writer is `@stores/screens`.
 */
import { PICTURE_STAGE_Q, POSTER_Q, played_pretty, poster_at } from "../../common/utils/media.js"
import { press_act } from "../../common/stores/press.js"
import { as_named } from "../../common/stores/facts.js"
import { BED_KINDS, channel_of as kind_channel, chunk_owned, exclusive_of, present_row, word_of } from "./stage.js"
import { KINDS as SESSION_KINDS, expected_at } from "./session.js"
import { GROUPS, num, bed_of, show_of, patched } from "./cue_acts.js"
import { AUTHORITY_MS, contested, fresh_rows, row_at, seen_at } from "./cue_age.js"
import { POSE_WORDS, ERRORS, bed_said_of, error_said_of, home_said_of, LANDING_SAID, list_said_of, over_said_of, present_said_of, QUIET_SAID, ROOM_POSES, state_said } from "./cue_said.js"

/**
 * A chunk note's family word. A note is the one record that is not kurji's, so
 * its believed kind is chunk's own name for it — the only `kind` that
 * `utils/media.js::kind_of` does not answer, because a note is not media.
 */
export const NOTE = "note"

/** **Is this bed a list** (an album, a playlist) rather than one record? */
export const listed = (bed) => !!bed?.kind && !!bed?.source

/**
 * **A screen's idle** (`docs/vidni.md` §7.5) — `"gear"`, a list `{kind, source}`,
 * or one record `{record, kind}`: what it shows when nobody is casting. A value
 * that is none of them is **the gear**: an idle this build cannot read is no
 * pin, and a hand that drew it as one would offer a release to nowhere.
 *
 * It also accepts the shape a *surface* pins with — a resolved session
 * (`{session: {kind, key, …}}`, `ScreensPanel.svelte`'s reel) — because the press knows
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
		error: ERRORS.includes(String(row.error ?? "")) ? String(row.error) : "",
	}
}

/** **A group's merge clock** — `bed`'s or `show`'s `at`, in ms; the row's own
 *  `at` when the group is not on it. **The box's clock**, never a writer's: it
 *  is the order a write landed in (`docs/vidni.md` §7.2), and what a hand's own
 *  act is compared with to know it landed ([`pending_of`]) and what it projects
 *  over ([`drawn_row`]). `0` when the group was never written. */
export const clock_at = (group) => num(group?.at)

/**
 * **A body, in its one spelling** (`docs/vidni.md` §7.1) — the identity a clock
 * sample names: a list is its `kind`, its `source` and its `index`; a lone body
 * is its `record`. **The half a shape does not use is empty**, so an index a
 * merged row left beside a record (or a record left beside a list) cannot make
 * one body read as two.
 *
 * **This is the shape the box compares** (`slepau/chunk/src/db/cue.rs::Body`):
 * the device sends it beside `position`/`duration`/`sampled_at`, and the box
 * leaves the clock aside when it names another body than the one that stands
 * (`docs/vidni.md` §7.1's end-of-track guard). The fake box uses this function
 * rather than a copy of it (`@stores/room`), and `cue.test.js` reads
 * `Body`'s field names out of the Rust so the two spellings cannot drift.
 *
 * **The wire value, never the item's record id**: the item comes from the list's
 * owner and the box has never heard of it (`body_of` is the resolved id, a
 * different fact).
 */
export function wire_body(one) {
	const source = String(one?.source ?? "")
	if (!source) return { kind: "", source: "", index: 0, record: String(one?.record ?? "") }
	return { kind: String(one?.kind ?? ""), source, index: num(one?.index), record: "" }
}

/** **A show's body** — its reel and the item it is on, or the one film — in
 *  [`wire_body`]'s shape (`db/cue.rs::Show::body`). */
export const show_body = (show) =>
	wire_body(
		show?.list
			? { kind: show.list.kind, source: show.list.source, index: show.index }
			: { record: show?.record },
	)

/** **Is this the body that stands?** Both sides spelled one way ([`wire_body`]) —
 *  the client's half of `Body::same`, and the one comparison `moved_on` and the
 *  room's fake both use. */
export const same_body = (one, other) => JSON.stringify(wire_body(one)) === JSON.stringify(wire_body(other))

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
 *
 * **`at` is on the reader's own clock** (§7.4's one-clock rule): the row's
 * `age_ms` carried forward ([`age_of`]) says *how old* the hold is, and
 * [`seen_at`] turns that age into the one page-clock instant a caller may keep
 * (and subtract one page clock from, later). `live` is [`contested`] asked with
 * it, so a box an hour ahead or a page a minute behind cannot expire a hold
 * that never aged. A box stamp is not a clock this file returns.
 */
export function holder_of(row, device = "", now = Date.now()) {
	// **the age the page already carries** (`row_of`'s `heard_at`): a row that was
	// read a minute ago is a minute older than its served `age_ms` says, and
	// re-stamping it here would silently walk the hold's clock forward
	const state = row_of(row, row?.heard_at ?? now)
	if (!state) return null
	const from = state.by && state.by !== String(device) ? state.by : ""
	const at = seen_at(state, now)
	return { from, at, live: !!from && contested({ at }, now), until: at + AUTHORITY_MS }
}

/**
 * **Is there a door a cast could go to?** (`docs/vidni.md` §7.12, §7.13) — the
 * words a cast press wears, or `""` when the press would have nowhere to land.
 *
 * The owner, with music playing on this hand: *"why is the cast button still
 * showing for media playing on this hand when there's no screens available"*.
 * A door that cannot act is not a door: with **no other screen up** there is
 * nothing to cast *to*. `me` is this device: a hand is never offered itself —
 * its own row is the palm's sound, not a screen — and `held_by` screens stay
 * offered (a takeover is legal, §7.4).
 *
 * **A screen this hand is already on is still a door.** The owner, having cast
 * a picture from a record's own page: *"the cast button of the inspector grays
 * out forever afterwards making me unable to cast anything else"*. Being
 * attached is not *cannot act*: another record's press means **put this on that
 * screen instead**, which is exactly the act the press performs (`cast.js::
 * ask_cast` → the claim → `cast_of`'s verb). So the attachment is not an input
 * of this fold at all — one less fact to be stale about, and one the store
 * below re-derives on the roster alone.
 *
 * Pure, so the room's own row, the record pages' buttons and the tests read
 * one answer (`@stores/screens` publishes it as `@stores/talebox/cast.js`'s
 * `door$`).
 */
export function cast_door_of(rows, { me = "", now = Date.now() } = {}) {
	// **a hand that does not know its own number has no door** — the same guard,
	// for the same reason, as `@stores/screen_door::marks_of`: `me` is
	// `@stores/pose::device$`, filled by the boot and `""` until it answers, and a
	// filter against `""` drops nothing. This page's own row would then read as
	// *another* screen and the press would claim the body that pressed it (attach,
	// pause the palm, land 45 s later). A door that cannot say which row is its
	// own is not a door; the empty word is the one that waits.
	const who = String(me ?? "")
	if (!who) return ""
	const other = fresh_rows(rows, now).some((row) => row?.device && String(row.device) !== who)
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
 * **The second a row is at, or `null` while the row is words** (§7.3) —
 * [`transport_of`]'s gate over this page's arithmetic (`cue_age.js::row_at` over
 * [`channel_of`]), so every surface that reads a row's second asks here rather
 * than re-spelling the rule (`Screens.svelte`'s rows, `@stores/bar::playing_on`).
 * **`null`, never `0`**: a stopped film at its start has a second that is zero,
 * and *no clock* cannot be told from *the zeroth second* in a number (a drawer
 * reads `?? 0`; the `m:ss` it draws is `@utils/media::played_pretty`'s, [`clock`]).
 */
export function screen_at(row, now = Date.now()) {
	return transport_of(row) ? row_at(channel_of(row), row, now) : null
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
 * **One row's press, of any of the four** (`docs/vidni.md` §7.2, §7.3) — the
 * row → state fold `@stores/press::press_act` wants, beside the room's other row
 * readings: the transport is `transport_of`'s gate, the channel is
 * `channel_of`'s (a film wins, §7.3), the second is `screen_at`'s on this page's
 * clock, and the list a press may step is the one the caller resolved for it
 * (`of` — `items_of`'s answer; `0` is *not read*, and a list this page has not
 * resolved names no next item, which is `press_act`'s own refusal).
 *
 * **A detached row's ends are live where the fold allows them** (the owner,
 * 2026-11-29: *"if we're putting the next/prev buttons and its technically able
 * to do so even while detached don't make them disabled… its clearly on a
 * playlist and the buttons are there already stealing screenspace so let me
 * activate them"*): one spelling for the drawn flags and the press itself, so a
 * row's ←/→ answer exactly what the bar's do at that screen — and never a claim
 * or an attach (a row's press is `Screens.svelte::press`'s `cast`).
 */
export function press_of_row(row, verb, { of = 0 } = {}) {
	const show = show_of(row?.show)
	const chan = channel_of(row)
	const list = listed(chan)
	return press_act(
		{
			at: "screen",
			transport: transport_of(row),
			film: !!show && exclusive_of(show.kind),
			playing: active_of(row),
			position: screen_at(row) ?? 0,
			duration: Number(chan?.duration) || 0,
			list,
			of: list ? Math.max(0, Math.trunc(Number(of) || 0)) : 0,
			index: Number(chan?.index) || 0,
			// a row is a screen's own echo: a pin empties the bed, so the list it
			// names is never the home's (`press.js::bar_state`'s own rule, one state)
			pin: false,
		},
		verb,
	)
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

/** **The one spelling of the two words' join** (`docs/ui/rilti.md` §12.1) — a
 *  line is its facts with this between them, and no surface spells it again. */
export const WORDS_SEP = " · "

/** the parts of a line, in order, without their empties */
const join = (parts) => parts.map((one) => String(one ?? "").trim()).filter(Boolean).join(WORDS_SEP)

/** **The two words a surface draws, as one string** — for the one place that
 *  needs the pair together (a pill's tooltip and its reader's name), so the
 *  join above is still the only spelling of ` · `. */
export const words_line = (words) => join([words?.strong, words?.faint])

/**
 * **What this is called, and the faint line under it** (`docs/ui/rilti.md`
 * §12.1, §12.8; `docs/vidni.md` §7.13) — one door for the two words every
 * surface draws, so a record, a screen and a still cannot be named three ways.
 *
 * **The owner's question was one question:** *why isn't this title logic also
 * the same one used in rilti's player?* The bar, the room's head and its rows,
 * and the sound pill each had a ladder of their own — an order and a join
 * spelled once per surface — and each could answer a different thing about one
 * record. Here is the one ladder, and a surface only hands it facts.
 *
 * **`strong`** — the record's own name first, then the bar's title, then the
 * kind word:
 *
 * 1. **the record's own name** — the hand's own tag for it (the queue `entry`
 *    that holds the record), else the row's resolved word ([`title_of`]'s fold,
 *    which is `""` for a still: a still is shown, never named). A row with
 *    nothing to play and a lone presentation is *shown* by the phrase
 *    `docs/ui/rilti.md` §12.4.6 gives it (`a picture on the screen`), so the
 *    bar and the room's row read one word for one screen.
 * 2. **the bar's title** — `bar$`'s loud word (`bar.loud.name`: a bed's item, a
 *    still's phrase, a gear screen's name, a list's `reading the list…`). A
 *    **film's** own title is never here: `$bar.title` under a film is the
 *    paused bed's word, and the film's name is the facts door's (§12.4.5).
 * 3. **the record's own name from the facts door** (`name`) — the rung a bar
 *    spends only for a record the page cannot name.
 * 4. **the screen's given name** — only where the bar names no record at all
 *    (the landing and the quiet, a screen at its gear).
 * 5. **the kind word** — `stage.js::word_of`'s (`a sound`, `a picture`), the
 *    last word for a record nothing else can name.
 *
 * **`faint`** — the screen's name where the surface leads with it, then the
 * other channel's phrase, then the facts, then the provenance:
 *
 * 1. **the screen's name** (`screen`), where the surface leads its line with
 *    the screen (the room's rows and head) — the bar draws it in its foot
 *    (`Playing on <screen>`) instead;
 * 2. **the other channel's phrase** — `over_said_of(row)` on a row, `bar.faint.said`
 *    on a bar (`a picture over the music`, `the music, paused`), and a still
 *    over a stopped room says the empty bed's `nothing playing` (§12.4.13);
 * 3. **who it is by** (`by`) and **where in the session** (`place`) — the row's
 *    resolved words, or `$bar.artist`/`$bar.place` on a head whose layout keeps
 *    the place on this line;
 * 4. **who else is driving the screen** (`held`, `cue.js::held_said_of`);
 * 5. **the record's own `album · artist` provenance** — only where no phrase and
 *    no `by` stand: while another channel's phrase is up the sleeve keeps the
 *    album, and the bar's own rule says the provenance yields to it.
 *
 * **The pose's sentence is the whole faint line:** `quiet` and `landing` are
 * rows about a screen with no reading, and their one sentence is the line.
 *
 * **A handle is never glass** (`docs/vidni.md` §7.13): every candidate name is
 * read through `facts.js::as_named` against the record's id and the device's
 * id, so a record id or a device id that a caller passes as a "name" falls
 * through to the next rung. The door is where that rule is kept once for both
 * words.
 *
 * **Three disagreements are deliberately left standing**, because each is a
 * choice about a fact and not a spelling:
 *
 * - **`by` against `artist`** — the room's `by` is the list owner's word (an
 *   album's title, a playlist's name, else the item's artist,
 *   `screens_list.js::row_words`), while a bar's `artist` is the record's own
 *   tag (the screen's echo, or the hand's queue entry). They agree on an album
 *   and disagree on a playlist: rilti says the queue entry's `album · artist`
 *   where the room says the list's `by`. Both are supplied and ordered here;
 *   the owner has to say which one the room's line should carry.
 * - **the phrase's place in the line** — the room's rows lead with the news
 *   (`phrase · by · place`, §3's *what is happening, then what is it, then
 *   who*), while `docs/ui/rilti.md` §12.8 draws the bar's `sub` as
 *   `artist · place · the phrase` (the loud channel first, the other last).
 *   This door takes the room's order, because it is the surface with room for
 *   the whole line; a bar that passes its own facts keeps its own words, and
 *   the head's fallback (the beat before the roster names the screen) follows
 *   the rows it is about to become.
 * - **a film's faint line** — the room's rows (and the cast card) say the
 *   presentation's phrase, `a video on the screen` (`cue_said.js::over_said_of`),
 *   while a bar says the *other channel's* one word, `the music, paused`
 *   (`bed_said_of`). §12.1's own rule — *the faint line is the other channel* —
 *   is the bar's, but the room's row has kept the presentation's sentence since
 *   it was written, and the door can only carry the fact each surface hands it.
 *   The owner has to say which one a film's faint line is.
 *
 * Pure, so `words.test.js` holds it: no store state, no DOM, no socket. The
 * facts arrive as arguments — a **bar state** (a `$bar`/`strip_of_bar` shape),
 * a **row**, the queue **entry** or the hand's **sound** that holds the record,
 * the row's resolved **words** (`screens_list.js::row_words`), the facts door's
 * **name**, the **screen**'s given name, the attachment's **pose**, and the
 * caller's own **phrase** (the pill's `said`).
 *
 * `{strong, faint}` — every other surface draws exactly these two strings.
 */
export function words_of({
	bar = null,
	row = null,
	entry = null,
	sound = null,
	name = "",
	title = "",
	kind = "",
	id = "",
	words = null,
	screen = "",
	pose = "",
	by = "",
	place = "",
	held = "",
	phrase = undefined,
} = {}) {
	const said = words ?? {}
	const show = show_of(row?.show)
	const bed = bed_of(row?.bed)
	// **does the bed hold a body** — `present_said_of`'s third input (§12.4.6):
	// `over the music` is a lie when nothing is under it
	const holds = !!bed.record || listed(bed)
	// **the record these words are about** — the caller's id (a pill's `rid`), the
	// bar's transport's, or the one a row names; `""` for a screen at its gear and
	// for a list (the wire carries the reference, never its items). `handle` is
	// what no name may *be*.
	const record = String(id || bar?.id || named_of(row)?.record || "")
	const handle = record || String(row?.device || bar?.device || "")
	const transport = row ? transport_of(row) : bar ? !!bar.transport : true
	const film = row
		? !!(show && exclusive_of(show.kind))
		: !!(bar?.film ?? (bar?.over_kind ? exclusive_of(bar.over_kind) : false))
	const named_kind = film
		? String(bar?.over_kind ?? bar?.present?.kind ?? show?.kind ?? "")
		: String(kind || said.kind || named_of(row)?.kind || bar?.kind || sound?.kind || entry?.kind || "")
	const kind_word = named_kind ? word_of(named_kind) : ""

	// **the record's own name** — the hand's tag for it, else the row's word.
	// A row with nothing to play is *shown*: a lone presentation is its phrase
	// (§12.4.6), a reel's item is named by its list, and a gear row's word is the
	// kind (its sentence slot draws the name and the rest instead).
	const tag = as_named(entry?.title ?? title, record)
	const row_word = row
		? transport
			? as_named(title_of(row, String(said.title ?? "")), handle)
			: show?.list
				? as_named(said.title || title_of(row, ""), handle)
				: show
					? present_said_of(show, { transport: true, holds })
					: as_named(title_of(row, String(said.title ?? "")), handle)
		: ""
	// **the bar's title** — the loud channel's word. Under a film `bar.title` is
	// the paused bed's, so it is skipped and the film's own name is the facts'.
	const bar_title = film ? "" : as_named(bar?.loud?.name ?? bar?.title ?? "", handle)
	const own_name = as_named(name, record)
	const screen_name = as_named(bar?.name, bar?.device ?? "")
	const strong =
		row_word || tag || bar_title || own_name || (record ? "" : screen_name) || kind_word || ""

	// **the pose's one sentence is the whole line** (§7.5, §7.14)
	const told = String(pose || bar?.pose || "own")
	if (told === "quiet") return { strong, faint: QUIET_SAID }
	if (told === "landing") return { strong, faint: LANDING_SAID }

	// **the other channel's phrase** — a row's own (a still over nothing says the
	// empty bed's word, §12.4.13), a bar's `faint.said`, or a caller's `said` (the
	// pill's `said` prop is the same fact from the surface that folded it).
	const other =
		phrase !== undefined
			? String(phrase ?? "")
			: row
				? transport
					? over_said_of(row)
					: show && !show.list
						? state_said(false, 0)
						: ""
				: String(bar?.faint?.said ?? "")
	const by_said = String(by || said.by || "")
	const place_said = String(place || said.place || "")
	// **the record's own provenance** — the hand's element only while it holds
	// *this* record (a palm sound under another screen is another record's tags)
	const own = sound && (String(sound.id ?? "") === record || told === "own") ? sound : null
	const album = String(entry?.album ?? own?.album ?? "")
	const artist = String(entry?.artist || bar?.artist || own?.artist || "")
	const provenance = other || by_said ? "" : join([album, artist])
	const faint = join([
		as_named(screen, handle),
		other,
		by_said,
		place_said,
		String(held ?? ""),
		provenance,
	])
	// **the sleeve is the presentation's first** (the owner, 2026-11-29: *"for the
	// picture its correct for the cover to show the picture"*; `@stores/bar`'s rung,
	// `docs/ui/rilti.md` §12.2): a picture's own image, a film's poster — and only
	// then the record the row names. **A note is chunk's** (`poster_of`'s own gate):
	// its blank is the honest answer rather than the bed's sleeve, which would say
	// the music is what is on the screen when the note is.
	const cover = show?.record
		? poster_of(show.record, show.kind)
		: poster_of(record, named_kind)
	return { strong, faint, cover }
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

/**
 * **A screen's sleeve while it rests** — the poster of the record its `idle` names,
 * or `""`. A row draws what a screen is *showing* first (`words_of`'s `cover`, from
 * the `show` and the bed); a screen holding nothing has no such record, and its
 * `idle` is the only thing it can wear. **A list's idle has no sleeve**: the wire
 * carries the reference, never its items (§7.9), so an album or a reel at rest is
 * words until something asks the list.
 *
 * The owner, 2026-12-03: *"on a screen with an idle picture the screen row draws no
 * artist cover OR idle picture"* — it drew neither, because nothing read the idle.
 */
export function rest_cover_of(idle) {
	const value = home_of(idle)
	if (!value || value === "gear" || !value.record) return ""
	return poster_of(value.record, value.kind)
}

/**
 * **The attach row's one line** — the door home draws under *you* while an
 * **One door, and every screen is one** (the owner, 2026-12-03: *make the
 * casting button always be there if there's any screen (active or inactive) as
 * long as the player is open*). The list is the picker's own —
 * `@stores/screens::screens$`, already filtered by [`fresh_rows`] — and the row
 * is a reading of **all** of them:
 *
 * - **no screen** → `null`: a row about nothing is a row that takes up a line.
 * - **one** → `Cast to <its name>` (plus that screen's own transport,
 *   [`control_of`], when it is making a sound) and `act: "attach"`: the name
 *   press, and the bar is that screen's (§7.2). The name is the row's, then the
 *   device's — the house's habit wherever a screen is named (`@stores/bar`'s
 *   `name`, and this file's own `attach_row`). **Not *what* it plays**: the row
 *   carries no title (§7.2 — the words belong to the list's owner), and a door
 *   does not ask a catalogue to name itself.
 * - **more than one** → `<n> screens` and `act: "card"`: *which* screen is a
 *   question a one-line row may not answer, so the press opens the one picker
 *   this house has (§7.13) instead of guessing or going quiet.
 * - **attached** → the same row, and its press lets go (`act: "detach"`, the
 *   word `Let go`). **One word for one act** (`docs/vidni.md` §7.13): the
 *   destination is `Cast to <name>` when a screen is named, and the question of
 *   more than one is `Cast to a screen` (`cast_door_of`); the row does not spend
 *   its one word on which screen the hand is already on — the strip beside it
 *   says that (`@stores/bar`'s name).
 *
 * **A paused screen is a screen**: it used to be filtered out on the grounds
 * that only something playing is worth a line, and that is exactly the press the
 * owner was looking for — an idle screen is where the *next* play lands.
 *
 * `{say, act, device, control}` or `null` — `device` is `""` whenever the press is
 * the picker's, and `control` is `null` when there is nothing audible to pause.
 */

export function attach_row(rows, attached = "") {
	const all = (Array.isArray(rows) ? rows : []).filter((row) => row?.device)
	const name_of = (row) => String(row.name || row.device)
	// **the row is also where you let go** (the owner: *"once a screen is
	// attached i can't detach from the same place i just attached?"*): while a
	// screen is attached the row stays, named after it, and its one press is the
	// detach — the same place, the same height, no trip through the card's `More…`
	// for the act that undoes the act beside it.
	if (attached) {
		return {
			say: "Let go",
			act: "detach",
			device: String(attached),
			control: null,
		}
	}
	// **every screen is a door, playing or not** (the owner, 2026-12-03): a
	// passive screen is where the next press will play, so it is offered like any
	// other — the `active_of` filter this replaces is why the button went away
	// whenever nothing was audible.
	if (!all.length) return null
	if (all.length === 1)
		return {
			say: `Cast to ${name_of(all[0])}`,
			act: "attach",
			device: String(all[0].device),
			control: control_of(all[0]),
		}
	return { say: `${all.length} screens`, act: "card", device: "", control: null }
}

/**
 * **The box's stamp of one group** — `bed.at`/`show.at` when the group is there,
 * and the row's own `at` when it is not: a `show: null` act has no clock of its
 * own to answer with, and the row's own stamp is what says it landed. **The
 * box's clock, never a writer's** (`docs/vidni.md` §7.2): this is the one place
 * a group's witness is read, so `pending_of` and `drawn_row` cannot drift
 * about which clock they were comparing.
 */
export const witness_of = (row, group) => {
	if (group === "bed") return num(row?.bed?.at) || num(row?.at)
	if (group === "show") return row?.show ? num(row.show.at) || num(row?.at) : num(row?.at)
	return num(row?.at)
}

/**
 * **Is `at` at least as new as `than`?** — the one comparison this page makes
 * between two of the **box's** stamps (`docs/vidni.md` §7.2), and the whole of
 * what "fresher" means on a row: a write's answer outranks the row it was
 * pressed over until that row's own stamp reaches it, and a hand's act is drawn
 * until the row's group has reached the box's stamp of the act. Both sides are
 * the box's clock, so it is one clock comparing with itself — never a page's.
 * Nothing heard is outranked by nothing: an answer with no row under it wins the
 * empty row it lands on.
 */
export const outranks = (at, than) => than == null || Number(at) >= Number(than)

/** **A group's clock fields** — the two a drawing may move, and the only two
 *  [`patched`] reads (`position` is a second, `playing` its word). */
const clocked = (one) => !!one && typeof one === "object" && ("position" in one || "playing" in one)

/**
 * **The row this page draws** (`docs/vidni.md` §7.1, §7.2) — one row, **what
 * this page has heard** back about it, and **what it has drawn** over it,
 * answered as the row a surface should show. The three readings are one function
 * because they are one question asked of one row (`@stores/screens` keeps the
 * two page-owned facts: `answered` and `acts`).
 *
 * - `row` is the row as this page read it — a roster row, or the one row a claim
 *   exists for. A row that is not a row is handed back untouched.
 * - `heard` is the box's own answer to this page's last write (the reply a
 *   `stage/{device}` write is served, `slepau/chunk/src/socket.rs`). It is the
 *   freshest reading of that screen the page will get — the presser never hears
 *   its own `stage/{device}` notice — so a millisecond-old answer is drawn instead
 *   of a fifteen-second-old row, **until the row's own stamp reaches it**
 *   (`outranks`), and a stale answer never walks a newer row backwards.
 * - `drawn` is the hand's own act while it is in flight: `{at, by, groups,
 *   patch, stamps?, …}`, where `patch` is the act's own group values and
 *   `stamps` the box's witness per group, from the answer. Projecting it puts a
 *   press on the glass at the speed of a press and not at the speed of a
 *   television — the owner: *"out of sync for a whole 15 seconds…
 *   unacceptable"*. **My act has landed once the row's group carries the box's
 *   stamp of it** (`witness_of`); until then the projection is what the glass
 *   shows, and the moment the echo (or the answer) catches up it is a
 *   **no-op**, so a drawn row can never be newer than the truth for longer than
 *   one round trip. A group the act does not name is never touched.
 *
 * **A drawing of a clock is as old as the act** (`docs/vidni.md` §7.1): when the
 * act moves a clock, the drawn row is re-aged at the act's own instant
 * (`heard_at: at`, `age_ms: 0`), so `cue_age.js::row_at` anchors the drawn
 * second at the press rather than at the sample it was drawn over — a play on a
 * paused row must not inherit the paused row's age, and a pause must not be
 * carried forward by it. **Every other clock on the row is carried to that same
 * instant** (`expected_at` over the row's page instant), so a bed the act did
 * not name keeps the second it was drawing when the act landed; a paused one is
 * its own number already.
 *
 * **Nothing to draw answers the row itself** — the same object, not a copy: a
 * caller that republishes a row it did not change must not make every reader
 * redraw. And the drawing never invents a stamp — the row's `at` and each
 * group's `at` stay the box's — so only `by` moves with the act, because whose
 * word the glass is showing is the presser's until the row has heard it.
 */
export function drawn_row(row, heard = null, drawn = null) {
	// **what this page has heard outranks the row it read** — until the row's own
	// stamp reaches it; a row this page has never had is outranked by anything
	// (the answer of a press at a screen the roster has not named yet)
	const answer = heard != null && outranks(heard?.at, row?.at ?? 0) ? heard : row
	const state = row_of(answer)
	const patch = drawn?.patch
	// **an act nobody took is said, never drawn** (`docs/vidni.md` §7.2):
	// `pending_of` calls an act lost after one beat of no answer, and a refused
	// write is not in flight at all — a drawing that outlived either would show
	// the *wanted* state under a sentence saying the screen did not take it. The
	// glass goes back to the row the box holds, and the two agree again.
	if (!state || !patch || typeof patch !== "object" || drawn?.lost) return answer
	const groups = Array.isArray(drawn.groups) ? drawn.groups : []
	const stamps = drawn.stamps && typeof drawn.stamps === "object" ? drawn.stamps : null
	const at = Number(drawn.at) || Date.now()
	// **the row's own sample on this page's clock** — the age turned into a page
	// instant (`cue_age.js::seen_at`), the second a clocked drawing starts from;
	// never the device's `sampled_at` against this page's clock
	const anchor = seen_at(answer, at)
	let out = answer
	const moved = []
	for (const group of groups) {
		if (!GROUPS.includes(group) || !(group in patch)) continue
		// the box's own stamp of the act decides when the drawing is a no-op — the
		// same comparison the answer was folded with, one line up
		const stamp = stamps && Number(stamps[group])
		if (stamp && outranks(witness_of(answer, group), stamp)) continue
		if (out === answer) out = { ...answer }
		if (group === "bed") out.bed = patched(answer?.bed, patch.bed, at, anchor)
		else if (group === "show") out.show = patch.show == null ? null : patched(answer?.show, patch.show, at, anchor)
		else out[group] = patch[group]
		// **whose word the glass is showing** while the row has not heard the act:
		// the presser's. The row's `at` is the box's stamp and is left alone — it is
		// the age's clock, not a local drawing's to move.
		out.by = String(drawn.by ?? out.by ?? "")
		if (clocked(patch[group])) moved.push(group)
	}
	if (!moved.length) return out
	// **the drawing is as old as the act it draws**: the row's page instant is the
	// press, so `row_at` reads the drawn clocks from there
	out.heard_at = at
	out.age_ms = 0
	for (const group of ["bed", "show"]) {
		if (moved.includes(group)) continue
		const one = out[group]
		if (!one?.playing) continue
		// a clock the act did not name is carried to the act's instant, so the bed
		// under a picture (or the film over a bed) keeps the second it was drawing
		out[group] = { ...one, position: expected_at(anchor > 0 ? { ...one, sampled_at: anchor } : one, at), sampled_at: at }
	}
	return out
}

/**
 * **The roster this page draws** — [`drawn_row`] over every screen the box
 * lists, plus the write-answers of screens a press reached before the roster
 * named them (`@stores/screens::screens$`, the picker). The answer carries no
 * `device`; the store splices it in, so an answer for a screen the box has not
 * listed yet is still a screen the picker draws. A row with no `device` is no
 * screen at all.
 */
export function drawn_rows(roster, heard = null, drawn = null) {
	const list = Array.isArray(roster) ? roster : []
	const said = heard && typeof heard === "object" ? heard : {}
	const acts = drawn && typeof drawn === "object" ? drawn : {}
	const out = []
	const seen = new Set()
	for (const row of list) {
		const device = String(row?.device ?? "")
		if (!device) continue
		seen.add(device)
		out.push(drawn_row(row, said[device] ?? null, acts[device] ?? null))
	}
	for (const device of Object.keys(said)) {
		if (seen.has(device) || !said[device]) continue
		out.push(drawn_row(null, said[device], acts[device] ?? null))
	}
	return out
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
	// **a bed kind is the cover; an exclusive kind takes the room** (§7.3) — the
	// kind's channel and `exclusive_of` are the two tables, never a second
	// `"video"` here: a new exclusive kind draws full-bleed the day it is added
	if (kind_channel(kind) === "bed" || exclusive_of(kind)) {
		return {
			// a sound's layer is its cover and its transport; a film's is its
			// own element, full-bleed, wearing the record's poster until frame
			// one
			mode: kind_channel(kind) === "bed" ? "sound" : "video",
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
 *
 * **The rule is three facts, and a stage row is only one way to hold them**
 * (`dismissable_facts`): rilti's bar has the echo's own `present`/`home`/bed
 * rather than a whole row (`docs/ui/rilti.md` §12.13, the `✕`), and the two
 * entries may not disagree about one screen.
 */
export function dismissable_facts(show, idle, bed) {
	if (!show) return false
	if (idle === "gear") return true
	// a pinned *reel*: its items are the idle, so the show is the idle while the
	// row's bed is that list
	if (idle?.source) return !listed(bed) || bed.source !== idle.source
	return idle?.record !== show.record
}

export function dismissable_of(row) {
	const state = row_of(row)
	if (!state?.show) return false
	return dismissable_facts(state.show, state.idle, state.bed)
}

/** One clock, `m:ss` — and **never a dash**: a strip that said `—:—` would be
 *  a screen telling a hand nothing (`docs/vidni.md` §7.7's proof). The played
 *  second is `@utils/media::played_pretty`'s, the house's one floor; all this
 *  file adds is the room's word for a number it cannot read — `0:00`, the
 *  owner's `—:—` being for a face that has a dash to say it with. */
export const clock = (seconds) => played_pretty(seconds) ?? "0:00"

/** The row's clock as a hand's strip draws it: `m:ss / m:ss`. */
export const clock_of = (position, duration) => `${clock(position)} / ${clock(duration)}`

/** **A session's own word, split back into a bed** — `kind:key` (`session_key`'s
 *  spelling) is how a bar compares a list; the key half is what a screen's `idle`
 *  carries, so a pinned reel and the bed under it can be told apart
 *  (`dismissable_facts`). `null` when the bar has no session. */
export const bed_of_session = (session) => {
	const said = String(session ?? "")
	const at = said.indexOf(":")
	return at < 0 ? null : { kind: said.slice(0, at), source: said.slice(at + 1) }
}

/** **A kind's word without its article** — `a picture` → `picture`, for the one
 *  press that names what it takes down (`Take the picture down`). */
const noun_of = (kind) => word_of(kind).replace(/^an?\s+/, "")

/**
 * **A bar's two channels** (`docs/ui/rilti.md` §12.1) — the one rule every
 * surface that draws `@stores/bar` reads, and the reason one record can no
 * longer be two facts' worth of answer.
 *
 * > The loud line is the channel the clock and the transport belong to. The
 * > faint line is the other channel.
 *
 * `loud` is `{name, clock, place, playing}` — the transport's channel, named;
 * `faint` is `{said, kind, act}` — the other channel's phrase, its kind (what a
 * sleeve is drawn of: a still's own picture, a note's blank) and the one act a
 * hand may take on it (`"Take the picture down"`), `""` where a dismiss cannot
 * act (`dismissable_facts`).
 *
 * The states, and why each one lands where it does:
 *
 * - **a film** owns the clock, so it is loud; the bed under it is one word
 *   ([`bed_said_of`]) and is never named — a paused channel has no clock;
 * - **a still over a bed that holds a body** is the other channel: the bed is
 *   loud and the still is `a picture over the music`;
 * - **a still over a bed that holds nothing** is the only thing up, so it is
 *   the loud line — and it is *shown*, not named: the phrase carries the whole
 *   of it (`a picture on the screen`) and the bed's channel is empty
 *   (`nothing playing`);
 * - **a bed alone** is loud, and the faint line is `""` — the surface's own
 *   `album · artist` (its provenance) takes that line, or a list with no clock
 *   says what it is (`a slideshow`);
 * - **a bed that names a list this page has not read** (`unresolved`) says *not
 *   yet* on the loud line (`reading the list…`) with nothing faint, and one whose
 *   owner answered nothing (`gone`) says the refusal — `blank` is neither: it is
 *   the screen's true nothing;
 * - **a screen at its gear** is the screen's name and where it rests.
 *
 * `holds` is *does the bed hold a body* — the third input `present_said_of`
 * needs (`docs/ui/rilti.md` §12.4.6): `over the music` is a lie with nothing
 * under it. A raw bar without the field is read off its transport, which is the
 * same answer in every state a caller can hand this fold.
 */
export function channels_of(bar) {
	const present = present_row(bar?.present)
	// **a film owns the clock** (§7.3): `@stores/bar`'s own flag when it carries
	// one, and the same law when a caller hands this fold a raw bar
	const film = bar?.film != null ? !!bar.film : !!present && exclusive_of(present.kind)
	const holds = bar?.holds != null ? !!bar.holds : !!bar?.transport && !film
	const playing = !!bar?.playing
	const clock = { position: Number(bar?.position) || 0, duration: Number(bar?.duration) || 0 }
	// **the one act a hand may take on the presentation** (§12.13 Q9): only where
	// a dismiss can act — a pinned picture wears no dead `✕`
	const act =
		present && dismissable_facts(present, home_of(bar?.home), bed_of_session(bar?.session))
			? `Take the ${noun_of(present.kind)} down`
			: ""
	const nothing = { position: 0, duration: 0 }
	// **the presentation's sentence** — `a picture over the music` while a bed holds
	// a body under it, `a picture on the screen` when nothing is: the same string
	// the card's `.over` and the roster's rows draw, so one screen is not described
	// two ways
	const phrase = present ? present_said_of(present, { transport: true, holds }) : ""
	// **a bed whose list this page has not read** (§7.2) — the bar's second word:
	// *not yet* is said on the name line (there is no title to say), and the place
	// and the presentation's sentence stay honest about what is not known. `gone`
	// is the refusal: the owner answered nothing, and the screen is not *at its
	// gear* — a bed named a list, so `blank` is somebody else's word.
	const unknown = list_said_of(bar)
	if (film)
		return {
			loud: { name: String(bar?.title ?? ""), clock, place: "", playing },
			faint: { said: bed_said_of(holds), kind: "", act },
			over: phrase,
		}
	if (present) {
		// a still with a bed under it is the other channel; with nothing under it
		// it is the only thing up, and only its shot is a name
		if (holds)
			return {
				loud: { name: unknown || String(bar?.title ?? ""), clock, place: unknown ? "" : String(bar?.place ?? ""), playing },
				faint: { said: phrase, kind: String(present.kind), act },
				over: phrase,
			}
		return {
			loud: { name: phrase, clock: nothing, place: "", playing: false },
			faint: { said: state_said(false, 0), kind: String(present.kind), act },
			over: phrase,
		}
	}
	if (bar?.blank && !holds && !present)
		return {
			loud: { name: String(bar?.name ?? ""), clock: nothing, place: "", playing: false },
			faint: { said: home_said_of(bar?.home), kind: "", act: "" },
			over: "",
		}
	if (unknown)
		return {
			loud: { name: unknown, clock, place: "", playing },
			faint: { said: "", kind: "", act: "" },
			over: "",
		}
	// **a bed alone** — a list whose kind has no clock (a reel) says what it is
	// (`a slideshow`), and a clocked bed says nothing (`album · artist` is the
	// surface's own provenance)
	const session = bed_of_session(bar?.session)
	return {
		loud: { name: String(bar?.title ?? ""), clock, place: String(bar?.place ?? ""), playing },
		faint: {
			said: !bar?.transport && session ? word_of(session.kind) : "",
			kind: "",
			act: "",
		},
		over: "",
	}
}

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
	// **the two channels** (§12.1) — the store's own fold when it carries one, and
	// the same law when a caller hands this fold a raw bar
	const { loud, faint, over } = channels_of(bar)
	// **the no-transport kind word** — `@stores/bar`'s own when it carries one, and
	// the same law (§7.3) when a caller hands this fold a raw bar
	const still = String(bar.still ?? "") || (!bar.transport && kind ? word_of(kind) : "")
	return {
		pose: ROOM_POSES.includes(String(bar.pose)) ? String(bar.pose) : "bar",
		name: bar.name || String(bar.device || ""),
		clock: clock_of(loud.clock.position, loud.clock.duration),
		playing: !!loud.playing,
		// **what a screen is doing** — the card's own three words ([`state_said`]).
		// The *kind* a still is is the faint line's now (`faint.said`): a picture
		// over a stopped room is `nothing playing` under `a picture on the
		// screen`, and the card says both rather than repeating its kind. **A blank
		// screen is *nothing playing*** on the bar and on the card alike; the bar
		// used to say *paused* for it.
		said: state_said(!!loud.playing, loud.clock.position),
		title: String(loud.name ?? ""),
		place: String(loud.place ?? ""),
		home: bar.home ?? "gear",
		home_said: home_said_of(bar.home),
		over: present?.record ?? "",
		over_kind: present?.kind ?? "",
		// **the room's own words**, and the fold's own shape beside them: the
		// faint channel's phrase, the kind a sleeve is drawn of, and the one act a
		// hand may take on it (§12.1, §12.13 Q9)
		over_said: String(over ?? ""),
		faint: { said: String(faint.said ?? ""), kind: String(faint.kind ?? ""), act: String(faint.act ?? "") },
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
		position: loud.clock.position,
		duration: loud.clock.duration,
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

/** **A pose row, parsed** — `{word, at, by}` as `pose/{device}` carries it
 *  (`Pose` on the wire), or `null` for anything that is not a row. */
function pose_row(row) {
	let state = row
	if (typeof state === "string") {
		try {
			state = JSON.parse(state)
		} catch {
			return null
		}
	}
	return state && typeof state === "object" ? state : null
}

/**
 * **The word a pose row asks this device to become**, or `null` — the closed
 * vocabulary, and nothing the row only implies. The row is `pose/{device}`'s
 * own shape (`Pose` on the wire): `{word, at, by}`. It is **not** the stage
 * row's `pose` field — reading that here was the split that made every ask
 * look like nothing (`docs/vidni.md` §7.10).
 */
export function pose_word_of(row) {
	const word = String(pose_row(row)?.word ?? "")
	return POSE_WORDS.includes(word) ? word : null
}

/** **When the device wrote it** (§7.10): the row's `at`, on the device's own
 *  clock — the only clock that must be read for "is this news". `0` for a row
 *  that names none. */
export function pose_at_of(row) {
	return Number(pose_row(row)?.at) || 0
}

/**
 * **The device applies its own word when it hears a `pose` row it has not got**
 * (`docs/vidni.md` §1, §7.10): the row is the device's own word, written by a
 * surface of it, and the pose is a device fact — so the only act here is this
 * device's own turn, and a load is how it is applied. Answers the word written,
 * or `""` when the row asks nothing this build may obey.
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
