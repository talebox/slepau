/**
 * **The room's one row, held** (`docs/vidni.md` §7.1, §7.2) — the store that
 * reads a screen's `stage/{device}` row, writes the acts a hand's press is, and
 * turns the row into what the stage draws and what a hand's strip says. The pure
 * rules are `apps/talebox/cue.js` (the row's shape and the translator),
 * `apps/talebox/session.js` (a list, and the arithmetic of a clock read off a
 * sample) and `apps/talebox/stage.js` (the two channels); this file is the
 * socket, the one sound and the box's kind answer.
 *
 * **One row, and it is state.** `stage/{device}` is `{at, by, name?, idle, bed,
 * show, pose?, error?}` — four **groups** a write may name, each applied by its
 * own `at`, so an older act loses for that group alone and a field an act does
 * not name is a field it cannot clobber. **A write is an act**: a hand's press
 * is translated (`cue.js::act_of`) into the diff of the groups it changes and
 * sent as a value, so `Shell.svelte`, `Cast.svelte`, `Vidni*.svelte`, rilti's
 * bar and the pixel walk keep saying a verb while the wire speaks state.
 *
 * **Who owns what.** A hand owns **identity and intent**: this list, that
 * record, playing, paused, and the idle a screen falls back to. The device owns
 * **the clock and the error**: `bed.position`/`duration`/`playing` and
 * `show.position`/`duration`/`playing` are the elements' own readings, written
 * by the page that has them, and a film's clock therefore survives a reload and
 * can be paused from a hand. `pose` is the device's too, in a row of its own
 * ([`CHUNK.pose`]).
 *
 * **The wire carries samples for liveness; the page carries the clock** (§7.1):
 * a row says where the element was at its own `at`, and a bar between rows is
 * `session.js::bar_at`'s arithmetic on this page's own tick. A change is still
 * written at once — the beat only keeps a screen provably up.
 *
 * **Nothing is obeyed twice, because nothing is obeyed.** The device draws the
 * row it has not drawn yet (`cue.js::owed`: `bed`/`show` by their clocks,
 * `idle`/`name` by value), so a redelivered row is a no-op, a stale group loses
 * alone, and there is no `refused` anywhere on the wire — a device that cannot
 * draw what it is told leaves it unapplied and says why in `error` (§7.6).
 *
 * **Two channels** (§7.3): a bed (the shell's one sound, §3) and a show over it
 * — a note, an image, a video. The record's own kind decides which
 * (`stage.js::channel_of`), a note or a picture leaves the music playing, and a
 * **video** owns the room: `stage.js::exclusive_of` pauses the bed while one is
 * up and the bed keeps its own frozen position, so "the music comes back where
 * it was" needs no flag to remember it by.
 *
 * **A bed names a list, not a catalogue** (§7.2): `{kind, source}` is an
 * album's shelf key or a playlist's `playlist:<id>`, and the items behind it —
 * which record an index is, what it is called — come from the **list's owner**
 * ([`items_of`], cached per page). The row itself carries a record id when
 * whoever wrote it knew one, which is how a cast screen starts playing without
 * asking anybody.
 */
import { get, readable, writable } from "svelte/store"
import { db } from "../../apps/chunk/store.js"
import { CHUNK } from "./resources/chunk.ts"
import { device$, pose$, turn as turn_pose } from "./pose.js"
import { kind_of, PICTURE_STAGE_Q, VIDEO_STAGE_Q } from "../utils/media.js"
import { fetchE, fetchJson } from "../utils/network.ts"
import { media_url } from "../utils/origin.js"
import {
	GROUPS,
	NOTE,
	STAGE_BEAT_MS,
	act_of,
	age_of,
	bed_of,
	cast_door_of,
	claim_up,
	contested,
	fresh_rows,
	holder_of,
	home_key_of,
	home_of,
	listed,
	obey_pose,
	owed,
	pending_of,
	pose_word_of,
	pressed_row,
	row_of,
	rows_with,
	shown_of,
	stale,
	witness_of,
} from "../../apps/talebox/cue.js"
import { bar_at, item_of, next_of, place_of, prev_of, queue_of, session_of } from "../../apps/talebox/session.js"
import {
	after_of,
	channel_of,
	ERROR_MS,
	exclusive_of,
	hold_of,
	IMAGE_KINDS,
	left_of,
} from "../../apps/talebox/stage.js"
import {
	forward,
	pause as sound_pause,
	play as sound_play,
	resume as sound_resume,
	seek as sound_seek,
	sound,
	stop as sound_stop,
	toggle as sound_toggle,
} from "./sound.js"
import { bar$, attach$, remote$ } from "./bar.js"
import { attached$, finished, route_music, take } from "./queue.js"
import { door$ } from "../../apps/talebox/cast.js"
import { route_sound } from "./sound.js"
import { load_shelf } from "../../apps/rilti/shelf.js"
import { lists_of } from "../../apps/rilti/playlists.js"
import { parse_album } from "../../apps/kurji/albums.js"

/** **The box's list of the screens that are up** — every `stage/{device}` row
 *  it sent (`Chunk::Stages`), with the screen's `device` folded in beside it.
 *  Freshness is judged above (`fresh_rows`), because the wire only pings this
 *  resource when the answer *changes*. */
const rows$ = db.subscribeTo(CHUNK.stages, { init_with: [] })

/** **How often the picker re-judges its list on this page's clock**, ms. The box
 *  pings `stage` only when the picker's answer *changes* (`db/cue.rs::StageWrite`),
 *  so a screen that merely went quiet sends nothing: the row ages out here,
 *  against `cue.js::up`'s `STAGE_FRESH_MS`, on a tick rather than a frame. */
const FRESH_TICK_MS = 5_000

/** **The last act this page wrote at each screen** — `{at, by, verb, groups,
 *  title, patch}`. Not a list of requests (there is no request to answer any
 *  more): it is the one fact "sending…" is derived from, by comparing its `at`
 *  with the clock of the group it named (`cue.js::pending_of`) — and the one
 *  fact a press's own **projection** is drawn from before the box answers
 *  (`cue.js::pressed_row`), so the act's group values ride beside its clocks. */
const acts = {}
/** **The row the box answered each press with** — the write's reply is the one
 *  standing row (`slepau/chunk/src/socket.rs`), and the presser never hears its
 *  own `stage` ping, so this is the freshest reading of that screen the page
 *  will get. `cue.js::rows_with` folds it over the roster until the roster has
 *  caught up. */
const answered = {}
/** A counter a press bumps so every `screens$` reader repaints its own row now
 *  (`answered` above); the value is never read. */
const stamped$ = writable(0)

/** **The screens that are up** — the hand's picker, off the box's `stage` rows
 *  (`Chunk::Stages`) with the ones whose `at` is outside `STAGE_FRESH_MS`
 *  dropped on *this* page's clock (`cue.js::fresh_rows`). Nothing else filters:
 *  "up" is the box's window, and the page keeps the same window so a picker
 *  left open still loses a screen that stopped echoing — the wire no longer
 *  sends a ping to age it out. Each row carries the screen's `device` beside
 *  its state.
 *
 *  **A hand is never offered itself** (`cue.js::cast_door_of`): the row of the
 *  device this page *is* is the palm's own sound, and offering it as a screen
 *  made a press claim itself, attach, pause the palm and sit in `landing` for
 *  45 s.
 *
 *  **A press is drawn at the speed of the press** (§7.1): each row carries the
 *  hand's own in-flight act (`cue.js::pressed_row`) and the box's answer to its
 *  last write (`cue.js::rows_with`), so the presser's row — which never hears
 *  its own ping (`common/src/socket.rs`) — is right in milliseconds. */
export const screens$ = readable([], (set) => {
	let rows = []
	const push = () => {
		const mine = get(device$)
		const list = rows_with(rows, answered)
			.map((row) => pressed_row(row, acts[String(row?.device ?? "")]))
			.filter((row) => row?.device && String(row.device) !== mine)
		set(fresh_rows(list, Date.now()))
	}
	const stop = rows$.subscribe((next) => {
		// **when this page heard each row**: the box serves its own `age_ms`
		// (`db/cue.rs::Stage::json_at`), and the page carries that age forward on its
		// own tick (`cue.js::age_of`) — the reader's clock is never subtracted from a
		// writer's, so a screen whose clock is wrong is still a screen that is up
		const heard = Date.now()
		rows = (Array.isArray(next) ? next : []).map((row) =>
			row && typeof row === "object" ? { ...row, heard_at: heard } : row,
		)
		push()
	})
	// **the press paints its own row now**: the box answers the write, and the
	// answer is folded over the roster without waiting for a ping that will never
	// come (`answered`)
	const stop_stamp = stamped$.subscribe(push)
	// **a hand is never offered itself** — and this page only knows its own name
	// once the boot settled it, so the list is re-judged when it does
	const stop_device = device$.subscribe(push)
	const beat = setInterval(push, FRESH_TICK_MS)
	return () => {
		clearInterval(beat)
		stop()
		stop_stamp()
		stop_device()
	}
})

/** Ask the box again for the screens that are up — a picker opening is exactly
 *  the moment a stale list would offer a screen that went away. */
export const refresh_screens = () => db.maybe_request_update(CHUNK.stages)

/** **Is there a cast door anywhere?** — the one word a press that cannot act
 *  must not wear (`cue.js::cast_door_of`), kept in `@stores/talebox/cast.js`
 *  so a record page can read it without this store's socket. Recomputed on the
 *  two facts that decide it: the screens that are up, and this hand's
 *  attachment. */
const tell_door = (rows) =>
	door$.set(cast_door_of(rows, { attached: String(get(attached$) ?? ""), me: get(device$) }))
screens$.subscribe(tell_door)
attached$.subscribe(() => tell_door(get(screens$)))

/** **The two channels the stage draws** (`docs/vidni.md` §7.3), as
 *  `cue.js::shown_of` and `stage.js` resolved them: `{bed, show}` — the bed is
 *  `{mode: "sound", item}` (the music and its cover) and `null` when nothing is
 *  playing, and the show is `{mode: "note" | "image" | "video" | "unknown",
 *  item, record, kind, at, until}` or `null`. `Vidni.svelte` draws them as two
 *  channels (`vidni.js::next_layers` reads `show` — the vocabulary is the
 *  row's: `show`, not `present`). */
export const showing$ = writable({ bed: null, show: null })

/** **The show video's own clock** — `{playing, position, duration}` of the one
 *  element the show channel draws a film in. On the wire it is `show`'s own
 *  clock (`show.position`/`duration`/`playing`, written by this page and read
 *  back off the row), so a film paused from a hand stays paused, at its second,
 *  across a reload. It is *not* the bed's clock: while a film owns the screen the
 *  bed's element is paused and keeps its own frozen position. */
export const present$ = writable({ playing: false, position: 0, duration: 0 })

/** The hand's view of a screen it cast to: `{device, stage, mine, taken,
 *  held_by, pending}` — `stage` is the state row (the name every surface draws:
 *  it was also spelled `row`, and a second name for one fact is a second thing
 *  that can be stale), `taken` is "another hand wrote an act after mine" (§7.4),
 *  and `pending` is the act on its way, derived from the row's own clocks
 *  (`cue.js::pending_of`). `corrections` and `drift` are `null`: §7.2 has no
 *  mirror any more, so there is no second clock to reconcile — and a surface
 *  that still draws the field reads `null` rather than a number that would lie. */
export const claimed$ = writable(null)

/**
 * **The record a hand nominated on that record's own surface** (`docs/vidni.md`
 * §7.12) — `{record, kind, title, at}` or `null`, and the whole of what a
 * *Present on…* means.
 *
 * **Why a store of its own, beside the queue and `attached$`.** A picture, a
 * note or a document is not the shell's one element (§3: that element is the
 * music, and a picture in it would stop the bed). So the act cannot be "hold
 * it, then send the held record": it is a *nomination* — this record, this
 * kind — that the picker reads, and the row is written from it when a screen is
 * pressed. `queue$`/`attached$` are the two other half-facts a hand holds
 * about what it might cast; this is the third, and it is the same kind of
 * fact.
 *
 * **Page-session, like both of those** (§7.2): nothing about it replicates, it
 * is not a wire field, and a reload loses it — a reloaded hand opens the
 * record's surface and presses again. **Cleared** by the press that uses it (a
 * nomination is an act, not a mode), by a different nomination (there is one),
 * and by the record's surface leaving (`Present.svelte`'s teardown drops only
 * its own). A screen dismissing the show does not clear it: it is already spent
 * by then.
 */
export const nomination$ = writable(null)

/** Nominate one record (or one real) for the picker. A record with no id and no
 *  session nominates nothing: an album published as a reel is a session, and
 *  the corner act nominates it when there is no screen to send it to yet. */
export function nominate({ record = "", kind = "", title = "", session = null } = {}) {
	if (!record && !session) return null
	const nom = {
		record: String(record),
		kind: String(kind ?? ""),
		title: String(title ?? ""),
		session: session ?? null,
		at: Date.now(),
	}
	nomination$.set(nom)
	return nom
}

/** Drop the nomination — all of it, or only `record`'s (a surface leaving must
 *  not take a newer surface's nomination with it). */
export function drop_nomination(record = "") {
	const nom = get(nomination$)
	if (!nom) return
	if (record && nom.record !== String(record)) return
	nomination$.set(null)
}

/**
 * **The hand is following a screen's row** (`docs/vidni.md` §7.2, §7.7 B) — the
 * screen's state as the hand's bar draws it: the name, the item's title and
 * artist, the list's place, and the screen's own clock. `null` when the watched
 * screen has no bed, **or when the hand is detached**: a detached bar is the
 * hand's own sound, and the screen is read through the quiet chip instead
 * (§7.2's three states).
 *
 * It lives in `@stores/bar` (with the one bar derivation the pills and the ear
 * read) so a common component can draw the bar without importing chunk's
 * socket store; this file owns writing it.
 */
export { remote$ }

/** Each live `claim`'s repaint by device, so an act shows its `pending` on the
 *  next frame rather than after the write's round trip. */
const publishers = {}
/** **How often a claimed bar repaints between rows**, ms — the page's own
 *  clock, never a wire cadence. One second is the strip's resolution (its words
 *  are `m:ss`), and the arithmetic (`session.js::bar_at`) is a multiplication,
 *  so a frame-per-second repaint costs nothing it did not already cost. */
const CLOCK_TICK_MS = 1_000

/** My own last write per screen, the **box's** stamp of it — what "another hand
 *  took it" is later *than*. */
const mine_at = {}
/** When this page last saw itself on the row, in **this page's** clock — the hold's
 *  own age, so authority is not a box stamp subtracted from a page clock. */
const mine_seen = {}
/** Screens another hand has taken from this one, sticky. */
const taken = {}
/** **Who last spoke at each screen that was not the screen** (§7.4) — the
 *  author of the last hand-written act and its `at`, kept here because the row's
 *  `by` is the *device's* on every clock beat: a hold must outlive the echo that
 *  follows it. Page memory, never a wire field. */
const spoke = {}

/**
 * **Who holds each screen a picker lists** (`docs/vidni.md` §7.4) — the author
 * of the last act that was a hand's, while that hold is live ([`AUTHORITY_MS`]),
 * and `""` when nobody is holding it. A hand choosing a screen needs to know
 * whether it is taking a free screen or taking one from somebody.
 */
export const holders$ = writable({})
const holder_subs = new Map()
const holder_seen = {}

/**
 * **The hand's in-flight act at a screen**, or `null` — one narrow reader for
 * the map `@stores/screens` keeps private (`acts`), because a surface that draws
 * a row may need to know what its own press is still owed ("sending…" is
 * `cue.js::pending_of`'s, and the projection `cue.js::pressed_row` is this
 * module's). The act's group values ride beside its clocks for exactly that
 * projection; nothing else about this page's presses is a surface's business.
 */
export const flight_of = (device) => acts[String(device ?? "")] ?? null

/**
 * **Watch the rows of the screens a picker is showing** — the list's own
 * subscription, kept in step with the rows on screen: a device that drops out is
 * released (and its entry dropped), a new one is asked, and the same device twice
 * costs nothing. An empty list — a closed picker — releases everything.
 */
export function watch_holders(devices = []) {
	const want = new Set((devices ?? []).filter(Boolean).map(String))
	for (const [device, stop] of holder_subs)
		if (!want.has(device)) {
			stop()
			holder_subs.delete(device)
			delete holder_seen[device]
			holders$.update((all) => {
				const next = { ...all }
				delete next[device]
				return next
			})
		}
	for (const device of want) {
		if (holder_subs.has(device)) continue
		const sub = db.subscribeTo(CHUNK.stage(device), { init_with: undefined })
		const stop = sub.subscribe((raw) => {
			const row = row_of(raw)
			if (!row) return
			const held = holder_of(row, device)
			if (held.from) holder_seen[device] = { from: held.from, at: held.at }
			const seen = holder_seen[device]
			const from = seen && contested(seen) ? seen.from : ""
			holders$.update((all) => (all[device] === from ? all : { ...all, [device]: from }))
		})
		holder_subs.set(device, stop)
	}
	if (!want.size) holders$.set({})
}

/** This device's name, or `""` before the boot settled it. */
export const me = () => get(device$)

/** **Write a hand's press** — translated, stamped with this device and the
 *  clock the press happened at, and remembered so the strip can say it is on
 *  its way.
 *
 *  **`opts.row` is the state the press was made in, when the caller has it and
 *  this page does not.** A card's list of screens offers a transport for a screen
 *  no hand is attached to (`Cast.svelte`'s rows), and a `claim` is what usually
 *  fills `rows_of[device]`. Without it a `pause` would name second zero —
 *  `act_of`'s `pause` extrapolates the row's own sample — and a film's toggle
 *  would find no `show` to flip at all.
 *
 *  **A press never resurrects a dead row** (§7.1): a screen whose last word is
 *  outside `STAGE_FRESH_MS` is one that went quiet, and a write at it would put
 *  a row back on the box for a device nobody is in front of (the claim would
 *  then argue about a television that is off). The press is refused quietly — a
 *  press that cannot act does not exist — and a screen with no reading at all
 *  is `landing`, not dead: its act goes out.
 *
 *  **The press is remembered twice** (§7.1, §7.2): `acts` for the projection
 *  (`pressed_row`) and the beat's deadline (`pending_of`), and the box's own
 *  answer in `answered` — the reply is the standing row, and the roster will not
 *  tell this presser anything until it catches up.
 */
function press(device, verb, opts = {}) {
	const reading = opts.row ?? heard_of[device] ?? null
	if (reading && !claim_up(reading)) return Promise.resolve(null)
	const row = opts.row ?? pressed_row(rows_of[device] ?? null, flight_of(device)) ?? null
	const act = act_of(verb, { ...opts, at: Date.now(), by: me(), row })
	if (!act) return Promise.resolve(null)
	// **a pose ask is its own row** (`cue.js::act_of` says `word`, the wire's
	// `Pose` field): it is not a stage act, and it never joins the pending groups
	let flight = null
	if (!("word" in act)) {
		const groups = GROUPS.filter((group) => group in act)
		const patch = {}
		for (const group of groups) patch[group] = act[group]
		flight = {
			at: act.at,
			by: act.by,
			verb: String(verb ?? ""),
			groups,
			title: String(opts.title ?? ""),
			patch,
			// **the box's stamp of this act, once it answers** (`cue.js::witness_of`):
			// the one fact that turns the projection and "sending…" off when the row
			// has caught up. `null` while the write is on the wire.
			stamps: null,
		}
		acts[device] = flight
		publishers[device]?.()
		stamped$.update((n) => n + 1)
	}
	const resource = "word" in act ? CHUNK.pose(device) : CHUNK.stage(device)
	return new Promise((resolve, reject) =>
		db.send(
			{ resource, value: JSON.stringify(act) },
			(v) => {
				const next = row_of(v)
				// **the box's answer outranks the roster** (`cue.js::rows_with`): the
				// reply carries no `device`, so this is where one is spliced in, and a
				// stale answer (the row on the box is older than one this page has
				// drawn) never walks a row backwards
				if (next && !("word" in act)) {
					const before = answered[device]
					if (!before || next.at >= before.at) answered[device] = { ...next, device }
					// **the act's own landing stamp**: this answer is the box's row when it
					// accepted the act, so each group's witness here is the stamp that says
					// "mine is drawn from here on". A second press may have replaced the
					// flight already — its answer is its own.
					if (flight && acts[device] === flight) {
						flight.stamps = {}
						for (const group of flight.groups) flight.stamps[group] = witness_of(next, group)
					}
					publishers[device]?.()
					stamped$.update((n) => n + 1)
				}
				resolve(next)
			},
			(why) => reject(new Error(String(why))),
		),
	)
}

/** The row each claimed screen last published, so a press can be translated
 *  against the state it was made in (`skip` names the *next* index) — projected
 *  with the hand's own in-flight act, so two presses in one round trip step
 *  twice (`cue.js::pressed_row`). */
const rows_of = {}
/** **The row the box last said**, unprojected — the only one a write may be
 *  refused by (`cue.js::claim_up`): a row this page projected is fresh by its
 *  own act, and a dead screen would look alive to its own press. */
const heard_of = {}

/**
 * **A hand casts** (`docs/vidni.md` §2, §7.1, §7.2): translate the press and
 * write the act, hand back the row that now stands. `verb` is a word the
 * surfaces say (`cue.js::act_of`'s table) and nothing on the wire knows it.
 *
 * **A music act is an attachment** (§7.2): the hand's bar becomes the screen's
 * and its own element goes quiet — there is no second player to mirror. A
 * `stop` is the screen going home, so the hand lets go with it.
 */
export function cast(device, verb, opts = {}) {
	const want = {
		record: String(opts.record ?? ""),
		kind: String(opts.kind ?? ""),
		session: opts.session ?? null,
		position: opts.position ?? null,
		name: String(opts.name ?? ""),
		present: String(opts.present ?? ""),
		pose: String(opts.pose ?? ""),
		home: opts.home ?? null,
		title: String(opts.title ?? opts.session?.title ?? ""),
		// **the press's own place, when it has one** (§7.3): a `skip` that names an
		// index is a step *to* it, which is the only "back" the wire has
		index: opts.index ?? null,
		// the row the surface read, for a screen this hand is not attached to
		row: opts.row ?? null,
	}
	// **the state the press was made in**: `skip` steps the index the hand read,
	// and the row it read is the claim's own (the store keeps the last one it
	// published, never a session of its own)
	const pressed = press(device, verb, want)
	if (verb === "load" || (verb === "play" && want.record)) {
		if (device) attach(device)
	} else if (verb === "stop") {
		// the screen going home is this hand letting go of it
		detach()
	}
	return pressed.catch((why) => {
		// a write the box would not take is not in flight — the panel says why
		delete acts[device]
		publishers[device]?.()
		stamped$.update((n) => n + 1)
		throw why
	})
}

/** **The attachment's own reference to a reading** — one open claim while the
 *  hand is on a screen, so the bar's echo is not a surface's to lose. */
let holding = null

/**
 * **Attach the hand's bar to a screen** (§7.2) — one press: the bar becomes the
 * screen's and the hand's own element goes quiet. Its own music is not lost,
 * only paused; detaching hands the bar back to it.
 *
 * **The attachment takes the reading** ([`claim`]'s lifetime rule): one open
 * reading per screen, held here for as long as the hand is on it, so a surface
 * that unmounts (crossing islands inside one document) cannot take the bar's
 * echo with it. Surface claims stack on top of this one and release theirs
 * freely; the last `detach` is what closes it.
 */
export function attach(device) {
	if (!device) return
	const key = String(device)
	if (holding?.device !== key) {
		holding?.release()
		holding = { device: key, release: claim(key) }
	}
	// **attaching is a fresh hold** (§7.4): a takeover sentence or a hold from
	// before this hand took the screen is not news about it now (the three maps
	// are page memory and used to outlive their authority for a day)
	delete taken[key]
	delete spoke[key]
	delete mine_at[key]
	delete mine_seen[key]
	const row = (get(screens$) ?? []).find((one) => String(one?.device) === key)
	attach$.set({
		attached: key,
		// **the screen's name, not its device id** (§7.13): a landing bar prints
		// the same word the room's strip will
		name: String(row?.name || key),
		quiet: false,
		taken_at: 0,
		held_by: "",
		held_at: 0,
	})
	attached$.set(device)
	sound_pause()
}

/**
 * **Detach** (§7.2) — one press, and only ever explicit: the hand's bar is its
 * own sound again, and the screen keeps playing what it was. Nothing is
 * written to the wire: attachment is the hand's own state, and the screen is
 * read through the quiet chip instead.
 *
 * **The takeover sentence outlives the attachment** (a screen another hand took
 * is what made this hand let go, and a bar that silently fell back to the
 * palm's queue said nothing about it): `taken_at` stays until a new attach or
 * its authority expires (`@stores/bar` folds it with `cue.js::contested`).
 *
 * **The reading's own facts are not cleared here** — `attach$` is `@stores/bar`'s
 * store, and it clears them on `attached$`'s own edge (the subscription below),
 * the one write this function makes. Saying it in two places is how the two
 * spellings drifted in the first place.
 */
export function detach() {
	holding?.release()
	holding = null
	attached$.set(null)
}

/**
 * **A bar cannot outlive the screen it is the bar of** (`docs/vidni.md` §7.2) —
 * the reading closes on `attached$`'s own edge, **whoever wrote it**.
 *
 * The bug this exists for (the owner, 2026-11-28: the room and home said
 * *detached* while rilti's bar still read the screen — pose `landing`
 * (*"waiting for the screen…"*, the screen's name) and its door row *Attach*):
 * `@stores/queue::take` (*take it with me*) is the **second writer** of
 * `attached$`, and the one open reading used to be released only as a side
 * effect of the `stop` it sent the screen (`cast`'s `if (verb === "stop")
 * detach()`) — so a page with no cast installed, or a write the box refused,
 * left the claim open behind a hand that had let go, and the two surfaces drew
 * two different rooms. A local fact must not depend on a wire write: the close
 * hangs on the truth's own edge, so a detach, a takeover in another hand
 * (`open_claim`) and a `take` are one event here. (The facts themselves are
 * `@stores/bar`'s and clear on the same edge there, which is what a page that
 * never loaded this store still needs.)
 *
 * `detach`'s own `attached$.set(null)` is already `null` when this edge brought
 * it here, and its claim is already given back: the guard is what makes this
 * edge the *open reading's* and nothing else's.
 */
attached$.subscribe((on) => {
	if (String(on ?? "") || !holding) return
	detach()
})

/**
 * **Let go and play here** — the one press a hand owes a screen that went quiet
 * under it (§7.1, §7.4).
 *
 * The owner, with a screen switched off while attached: *"what happens when a
 * device goes offline while you're attached to it"*. `attach` paused this
 * hand's own element (the bar was the screen's), and `detach` never resumed it —
 * so the person needed a second press, on a bar that had just changed shape, to
 * hear the music that was theirs all along. A quiet screen is not a screen any
 * more: letting go **and** playing here is one act, and the bar it leaves is the
 * palm's own. A hand with no body of its own plays nothing and only lets go.
 */
export function let_go_here() {
	detach()
	if (get(sound).src) sound_resume()
}

/**
 * **Take it with me** (§7.2) — detaching's useful sibling: the hand adopts the
 * list at the row's position and carries on locally, and the screen goes back to
 * its idle.
 *
 * The position is **the row's own sample extrapolated** (`session.js::bar_at`),
 * not the raw second: a row is up to a beat old, and one two seconds behind
 * would hand the music back two seconds behind itself.
 */
export async function take_with_me() {
	const device = String(get(attached$) ?? "")
	const held = get(claimed$)
	// **the reading must be this screen's** (the claim store is one slot for `N`
	// claims, so a card's other screen is not a fact about the attached one)
	if (!device || String(held?.device ?? "") !== device) return false
	const bed = held?.stage?.bed
	if (!bed || !listed(bed)) return false
	const list = await items_of(bed)
	const queue = list && queue_of({ ...list, index: bed.index })
	if (!queue) return false
	return take(queue, bar_at(null, bed, Date.now()))
}

// **The queue's road to a screen** (§7.2): `@stores/queue` owns the hand's
// music start and this store owns the row, so the queue is handed one cast at
// boot — a `load` of the queue as the list the row names, or the transport act
// (`skip`) that follows. A refused write leaves the hand's own sound alone.
route_music((device, verb, queue) =>
	cast(device, verb, queue ? { session: session_of(queue) } : {}).catch(() => {}),
)

/** **A lone record's play while attached is the screen's too** (§7.2):
 *  `@stores/sound::play` asks this seam first, and a `true` means the palm's own
 *  element is never pointed at the record — the intent is a `play` act at the
 *  device, the same door a list's start takes through `route_music`. The record
 *  keeps its own kind (`sound`, `voice`, `video`): the box draws what it is
 *  told, and `"audio"` — the element's word — is not a record's kind. */
route_sound((item) => {
	const device = get(attached$)
	if (!device || !item?.id) return false
	cast(device, "play", {
		record: String(item.id),
		kind: String(item.kind ?? ""),
		title: String(item.title ?? ""),
	}).catch(() => {})
	return true
})

/**
 * **Watch the screen a hand cast to**: its row is the hand's line ("playing on
 * …"), the witness of a supersede, and the strip's own source.
 *
 * **The bar's clock rides here** (§7.1): `publish` reads the row as a *sample*
 * (`session.js::bar_at`) and `CLOCK_TICK_MS` repaints it between rows — the wire
 * carries liveness, this page carries the clock. And **"sending…" is derived
 * here** too: `cue.js::pending_of` compares this hand's last act with the clocks
 * of the groups it named, so there is no request to clear and nothing to leak.
 *
 * **The reading is one per screen per document and it outlives the surface
 * that asked for it** ([`settle`]): a call is a *reference*, and the release
 * that comes back gives that reference up — the tick and the subscription end
 * with the attachment (`attach`/`detach` hold the one that matters), never with
 * the page that happened to draw the bar.
 */
export function claim(device) {
	if (!device) return () => {}
	const key = String(device)
	let entry = claims.get(key)
	if (!entry) {
		entry = { refs: 0, stop: open_claim(key) }
		claims.set(key, entry)
	}
	entry.refs++
	let released = false
	return () => {
		if (released) return
		released = true
		entry.refs--
		settle(key, entry)
	}
}

/**
 * **One reading per screen per document, and it is the attachment's**
 * (`docs/vidni.md` §7.2) — the bug this exists for (the owner, 2026-11-28:
 * *"it seems rilti's attach and the shell's are disconnected somehow?"*):
 * rilti's bar and the shell's room are two surfaces in **one** document (an
 * island is mounted into the shell's page), and every one of them spelled
 * `claim`/release for itself. So crossing from rilti to the shell's pose
 * released the only claim there was, and the release wiped `remote$` — the
 * hand was still on the screen (`attached$`), the room then read the *echo* to
 * decide whether it was attached, found none, and drew the room detached while
 * rilti's bar fell back to `blank_remote`. Two truths, one press.
 *
 * The rule is §7.2's own: **the attachment is the hand's and outlives every
 * surface that draws it**, so a reading stays open while `attached$` names its
 * device and closes when the hand lets go. A surface's release is then only
 * its own reference given back — nothing to wipe.
 */
const claims = new Map()

/** Close one reading, unless a surface still holds it or the hand is still on
 *  the screen. Idempotent, and safe to call while the map is being walked. */
function settle(device, entry) {
	if (claims.get(device) !== entry || entry.refs > 0) return
	if (String(get(attached$) ?? "") === device) return
	claims.delete(device)
	entry.stop()
}

// **Letting go is what closes a reading** (§7.2): a detach, or a screen another
// hand took (`attached$` set to `null`), settles every screen the hand left.
attached$.subscribe((on) => {
	for (const [device, entry] of claims) if (String(on ?? "") !== device) settle(device, entry)
})

/** Open the reading itself — the row's subscription, its clock, its act's
 *  repaint — and hand back the one way to stop it. */
function open_claim(device) {
	let state = null
	/** Set with the subscription: a repaint that lands after the claim closed
	 *  (a row arriving in the same turn as the detach) must not resurrect it. */
	let stopped = false
	/** **Has the screen gone quiet?** — its row was deleted, or aged past
	 *  `STAGE_FRESH_MS` on this page's clock (`cue.js::claim_up`). A quiet claim
	 *  is not the bar's truth: `remote$` clears, the palm's own sound is the
	 *  bar's again, nothing is "sending…", and the card says [`QUIET_SAID`]. */
	let quiet = false
	/** Did the subscription ever answer? The first `undefined` is "not yet",
	 *  never "deleted" — only a `null` answer or an aged row fails the claim. */
	let heard = false
	const publish = () => {
		if (stopped) return
		// **the row the box holds, then the row this hand draws** (§7.1): the
		// presser never hears its own `stage` ping, so the box's answer to its last
		// write outranks the roster (`cue.js::rows_with`), and the act still in
		// flight is projected over it (`cue.js::pressed_row`) — a press is on the
		// glass at the speed of a press, and the projection is a no-op the moment
		// the echo catches up.
		const seen_row = quiet ? null : (rows_with(state ? [state] : [], answered)[0] ?? null)
		const drawn = pressed_row(seen_row, acts[device])
		heard_of[device] = quiet ? null : seen_row
		rows_of[device] = quiet ? null : drawn
		// **"sending…" is derived from the row the box holds**, never from the
		// projection: a projected group would answer the act at once. An act
		// nobody answered inside a beat is *lost*, said (`cue.js::LOST_SAID`) —
		// deleting it here was what hid a dead screen's press.
		const want = quiet ? null : pending_of(acts[device], seen_row, Date.now())
		if (acts[device] && !want && !quiet) {
			delete acts[device]
			// **the picker's row stops projecting the moment it is answered**
			stamped$.update((n) => n + 1)
		}
		const seen = spoke[device]
		// **a hold expires with authority too** (§7.4) — the map is page memory, and
		// a hand that stopped speaking half an hour ago holds nothing
		if (seen && !contested(seen)) delete spoke[device]
		// **a holder is another hand, never the reader** (§7.4): the row's `by` is
		// whoever last wrote it, so once this hand has pressed anything the row
		// names it — and the card would tell the hand to take the screen from
		// itself. Filtered here, where `held_by` is derived.
		const held_by = seen && contested(seen) && seen.from !== me() ? seen.from : ""
		// **a take and a hold expire with authority** (§7.4): a sentence about a
		// hand that stopped speaking half an hour ago is not news about this screen
		if (taken[device] && !contested(taken[device])) delete taken[device]
		if (mine_at[device] && !contested({ at: mine_seen[device] })) {
			delete mine_at[device]
			delete mine_seen[device]
		}
		claimed$.set({
			device,
			// the row, under the name every surface knows (`Cast.svelte` draws
			// `$claimed$.stage`), as this hand draws it — never the stale echo
			stage: quiet ? null : drawn,
			mine: !quiet && !!drawn && drawn.by === me(),
			taken: !!taken[device],
			quiet,
			held_by,
			// §7.2 has no mirror: no expectation, no drift, no corrections
			corrections: null,
			drift: null,
			expect: null,
			// the list the bed is on, when the row names one
			session: quiet ? "" : drawn?.bed?.source ?? "",
			pending: want,
		})
		// **the attachment's own state, for the bars that cannot import this store**
		// (`@stores/bar::attach$`): the word `room_pose` needs, and the name a
		// landing bar prints instead of a device id
		if (String(get(attached$) ?? "") === device)
			attach$.update((all) => ({
				...all,
				name: String(drawn?.name || seen_row?.name || all.name || device),
				quiet,
				held_by,
				held_at: held_by ? Number(seen?.at) || 0 : 0,
			}))
		// **Attached means the bar is the screen's, even before a row names a
		// bed** (§7.2): a hand that cast to a screen still at its gear must show
		// the screen's nothing — never fall back to its own queue. A quiet
		// screen has no bar to lend: the palm's own sound stands.
		if (quiet || get(attached$) !== device || !drawn) return remote$.set(null)
		const bed = drawn.bed
		const list = listed(bed) ? held_list(device, bed) : null
		const item = list ? item_of(list, bed.index) : null
		// **a bare bed still has a body** (the owner's report, *“Rilti's player
		// still don't show cover for cast music”*): a single record has no list to
		// name it with, and the row's own `record` is the id the bar wears.
		const id = String(item?.id ?? bed.record ?? "")
		// **the top channel's own clock** (§7.3): a film owns the screen and the
		// bar's transport, so its `show` sample is carried beside the record —
		// `@stores/bar` reads it only while `exclusive_of(kind)` says a film is up.
		const show = drawn.show
		const film = !!show && exclusive_of(show.kind)
		remote$.set({
			device,
			name: drawn.name || device,
			// **the list, in the one spelling a bar compares** (`rilti/Bar.svelte`'s
			// `local_session`): `kind:key`, so a hand's own queue and the screen's list
			// are the same word when they are the same album
			session: list ? `${list.kind}:${list.key}` : "",
			index: bed.index,
			title: String(item?.title ?? ""),
			artist: String(item?.artist ?? ""),
			place: list ? place_of({ ...list, index: bed.index }) : "",
			of: list?.items?.length ?? 0,
			position: bar_at(null, bed, Date.now()),
			duration: bed.duration,
			playing: !!bed.playing,
			// **the merge stamp and the sample anchor are two fields now** (`docs/vidni.md`
			// §7.1): `at` is the box's order (never a second to extrapolate), and
			// `sampled_at` is this device's clock beside `position`, the one a surface
			// may reconstruct the clock from (`session.js::expected_at`)
			at: bed.at,
			sampled_at: bed.sampled_at,
			pending: want,
			id,
			kind: String(item?.kind || (bed.record ? "audio" : "")),
			present: show
				? {
						record: show.record,
						kind: show.kind,
						at: show.at,
						sampled_at: show.sampled_at,
						until: show.until,
						// a film's own clock, extrapolated on this page's tick like the bed's
						position: film ? bar_at(null, show, Date.now()) : 0,
						duration: film ? Number(show.duration) || 0 : 0,
						playing: film ? !!show.playing : false,
					}
				: null,
			// **where a released screen lands, and why nothing played** (§7.5,
			// §7.6): the row's own `idle` and `error`, so the card says them off
			// the same derivation the slot draws (§7.13)
			home: drawn.idle,
			error: drawn.error,
		})
	}
	const sub = db.subscribeTo(CHUNK.stage(device), { init_with: undefined })
	const stop = sub.subscribe((raw) => {
		const row = row_of(raw)
		// **A screen that went quiet is not a screen a hand is on** (§7.1): a
		// deleted row (`null`) or one past the freshness window fails the claim —
		// it used to return here and keep counting up a television that was off.
		if (!row) {
			if (raw === null || (heard && !claim_up(state, Date.now()))) {
				quiet = true
				publish()
			}
			return
		}
		heard = true
		if (!claim_up(row, Date.now())) {
			quiet = true
			publish()
			return
		}
		quiet = false
		state = row
		const held = holder_of(row, device)
		if (held.from) spoke[device] = { from: held.from, at: held.at }
		const my = me()
		if (my && row.by === my) {
			mine_at[device] = Math.max(mine_at[device] ?? 0, row.at)
			mine_seen[device] = Date.now()
			delete taken[device]
		} else if (held.from && row.at > (mine_at[device] ?? 0)) {
			// **a lost screen is only news while the hold is live** (§7.4): authority
			// expires `AUTHORITY_MS` after a hand's last act, and a hand that has said
			// nothing since is not owed a fight — it is simply not driving the room
			if (contested({ at: mine_seen[device] }, Date.now())) {
				// **the sentence is the bar's too** (§7.4): it outlives the detach below
				// (`@stores/bar::attach$` keeps the clock, and `contested` expires it)
				taken[device] = { at: Date.now() }
				attach$.update((all) => ({
					...all,
					taken_at: Date.now(),
					name: String(row.name || all.name || device),
				}))
				// the screen is another hand's now: this hand stops pretending it is
				// here, and its own bar is its own again — the subscription below
				// republishes, so `remote$` goes null with it
				detach()
			}
		}
		publish()
	})
	// **Attach/detach is the bar's, and this claim draws it** (§7.2): a press
	// changes which bar the hand has without a row moving, so the row is
	// republished rather than waited for.
	const stop_attached = attached$.subscribe(() => publish())
	// **An act paints its own pending now** (§7.2): the round trip must not be what
	// puts "sending…" on the bar — a slow or sleeping screen is exactly when a
	// person needs to see the act went out.
	publishers[device] = publish
	// **A bar ticks between rows, on this page** (§7.1): the row's `position` is a
	// sample, and a strip that only moved when a row landed would be as stale as
	// the beat is slow. No frame is sent, and the tick is cleared with the claim.
	const tick = setInterval(() => {
		// **the claim's own liveness question**, on the same page tick as the
		// clock: a row that aged out fails it now, not on the next wire ping that
		// never comes because the screen is off.
		if (!quiet && state && !claim_up(state, Date.now())) {
			quiet = true
			publish()
			return
		}
		if (quiet) return
		// the top channel ticks the bar: the bed while it plays, a film while it
		// does (the bed is paused under one, so `bed.playing` alone would freeze it)
		const film = !!state?.show && exclusive_of(state.show.kind) && state.show.playing
		if (state?.bed?.playing || film) publish()
	}, CLOCK_TICK_MS)
	// **Coming back asks for the row again** (`docs/vidni.md` §6): a hidden page
	// can miss a ping; the row is state, so a re-read is the repair — and it
	// draws nothing, because nothing changed.
	const reread = () => {
		if (globalThis.document?.hidden) return
		db.maybe_request_update(CHUNK.stage(device))
	}
	globalThis.document?.addEventListener?.("visibilitychange", reread)
	globalThis.addEventListener?.("focus", reread)
	return () => {
		stopped = true
		clearInterval(tick)
		stop()
		stop_attached()
		globalThis.document?.removeEventListener?.("visibilitychange", reread)
		globalThis.removeEventListener?.("focus", reread)
		if (publishers[device] === publish) delete publishers[device]
		delete rows_of[device]
		delete heard_of[device]
		// **the claim's own memory goes with it**: an act nobody answered is this
		// reading's, and a screen this hand let go of owes it no sentence
		delete acts[device]
		claimed$.set(null)
		remote$.set(null)
	}
}

// ── the list behind a bed ────────────────────────────────────────────────
/**
 * **A list, resolved by its owner** (`docs/vidni.md` §7.2) — what an index is
 * and what it is called. The row names a list (`{kind, source}`) and carries no
 * catalogue: an album's items are **rilti's shelf** (the box's own grouping, over
 * kurji's audio rows), a playlist's are **rilti's playlists**, and a reel's are
 * **kurji's album note** (`reel_of`'s `album:<id>`).
 *
 * One answer per list per page: the promise is cached, so a bed that is watched
 * for an hour asks once, and two hands' screens on one page share it.
 */
const lists = new Map()

export function items_of(list) {
	const kind = String(list?.kind ?? "")
	const source = String(list?.source ?? "")
	if (!source) return Promise.resolve(null)
	const key = `${kind}:${source}`
	if (!lists.has(key)) lists.set(key, read_list(kind, source).catch(() => null))
	return lists.get(key)
}

/** The list's own session shape (`session.js`), so `item_of`/`place_of`/`next_of`
 *  read it like any queue. */
async function read_list(kind, source) {
	if (kind === "reel") return reel_items(source)
	if (kind === "playlist") return playlist_items(source)
	return album_items(source)
}

/** **An album, by the shelf's key** — `["Artist", "Album"]` (the shelf's own
 *  spelling, `slepau/rilti/src/shelf.rs`). */
async function album_items(source) {
	const { albums } = await load_shelf()
	const album = (albums ?? []).find((one) => String(one?.key) === source)
	if (!album) return null
	return {
		kind: "album",
		key: source,
		title: String(album.title ?? ""),
		artist: String(album.artist ?? ""),
		items: (album.tracks ?? []).map((track) => ({
			id: String(track.id ?? ""),
			title: String(track.title ?? ""),
			artist: String(album.artist ?? ""),
			duration: Number(track.duration) || 0,
		})),
	}
}

/** **A playlist, by its id** — `playlist:<id>`, the same spelling the queue
 *  carries. Its stored rows are ids, so the words come from the facts door that
 *  draws the record (`@stores/facts`) rather than from here. */
async function playlist_items(source) {
	const id = source.startsWith("playlist:") ? source.slice("playlist:".length) : source
	const answer = await fetchJson("/rilti/playlists", { method: "GET", quiet: true }).then((r) => r.json())
	const list = lists_of(answer).find((one) => String(one?.id) === id)
	if (!list) return null
	return {
		kind: "playlist",
		key: source,
		title: String(list.name ?? ""),
		artist: "",
		items: (list.tracks ?? []).map((track) => ({ id: String(track ?? ""), title: "" })),
	}
}

/** **A reel, by the album note it was made from** — `album:<note id>`
 *  (`apps/kurji/albums.js::reel_of`), whose embeds are the slideshow. An item's
 *  kind is not stored: a reel may hold a picture, a film and a song, and each is
 *  drawn on the channel its own probe decides (§4). */
async function reel_items(source) {
	const id = source.startsWith("album:") ? source.slice("album:".length) : source
	const view = await note_of(id)
	const album = view ? parse_album(String(view.body ?? "")) : null
	if (!album) return null
	return {
		kind: "reel",
		key: source,
		title: String(album.title ?? ""),
		artist: "",
		items: (album.ids ?? []).map((one) => ({ id: String(one), title: "" })),
	}
}

/** The bed's resolved list for a claim, asking once and republishing when it
 *  lands: a strip's words arriving a beat late beats a store that waits. */
const held_lists = {}
function held_list(device, bed) {
	const key = `${bed.kind}:${bed.source}`
	const cache = held_lists[device]
	if (cache?.key === key) return cache.list
	if (cache?.key !== key) {
		held_lists[device] = { key, list: null }
		items_of(bed).then((list) => {
			if (held_lists[device]?.key !== key) return
			held_lists[device].list = list
			publishers[device]?.()
		})
	}
	return null
}

// ── the screen's own half ────────────────────────────────────────────────
/** The last clock written, so a slow beat writes once per window and a change is
 *  never held back by one. */
let last_echo = { key: "", at: 0 }
/** **Why nothing plays** (§7.6): one word of `cue.js::ERRORS` (`media` — the
 *  element refused the bytes; `unknown` — the box has no such record), written
 *  onto the row by its one writer and cleared by the next thing that plays. A
 *  refusal's name, never a stack: it is what a hand's strip draws. */
let stage_error = ""
/** The beat before a refusal's room fades to its idle (§7.6, [`ERROR_MS`]). */
let error_timer = 0
/** The `sound` store's last refusal, by identity — one element's error object is
 *  news once, and a store that churns a position cannot re-report it. */
let last_sound_error = null
/** §7.6's quiet word: a stale row and a refusal are said where a person with a
 *  console open can read them, and nowhere the wire has to carry them. */
const debug = (...said) => console.debug?.("[vidni]", ...said)
/** The drawing being resolved; a later row cancels an earlier fetch's answer. */
let generation = 0
let release = null
/** **The row this page last drew from** — what `cue.js::owed` compares a new one
 *  with, and the only place the device's state lives. */
let row = null
/** **The bed's intent**: what the row asked the element to do, never what the
 *  element is doing. A film's exclusivity is derived from `stage.show` and not
 *  remembered here (`stage.js::exclusive_of`), which is what lets the music come
 *  back where it was when a film ends. */
let want = { playing: false }
/** **The two channels** (§7.3), as the stage draws them: the bed is the music
 *  (and the cover), the show is a note, an image or a film over it. `showing$` is
 *  this object, so `Vidni.svelte` and the row read one thing. */
let stage = { bed: null, show: null }
/** **The screen's idle** (§7.5): the gear, or a pin — `{kind, source}` or
 *  `{record, kind}` (`cue.js::home_of`). It rides the row, so a rebooting screen
 *  comes back on its pin with no `boot_read` of its own. */
let idle = "gear"
/** The last pose word this page obeyed, so a redelivered one is state (§7.2.1). */
let applied_pose = ""
/** **Is this page still reading the row it was born into?** A reload inherits the
 *  state it finds — a film paused at its second, a bed on item 7 — while a cast
 *  that lands *after* this page has drawn something is a new body, and a new body
 *  starts at its own zero (§7.3). One flag, read by [`film_clock`] and
 *  [`start_show`]. */
let booting = true
/** **How many drawings are still starting** — `echo()` is silent while one is
 *  (`bed_start` plays the element from zero, so an echo in that window would
 *  write second zero over the second this page reloaded at; the drawing's own
 *  echo, after its seek, is the one that speaks). A counter, not a boolean: a
 *  cancelled drawing and the one that replaced it overlap. */
let starting = 0
/** The identity of the bed and the show this page has drawn — a change is a new
 *  body (`skip`, a cast, a reel's next item) and reconciles the element; the same
 *  identity is only ever a clock. */
let bed_drawn = ""
let show_drawn = ""
/** The idle this page has drawn, by identity — so "the room is on its idle" is one
 *  drawing and not a redraw per beat. */
let idle_drawn = ""
/** The lists the two channels walk: the bed's (`{list, index}`) and the show's
 *  resolved list (`{kind, key, title, items}`). */
let bed_now = null
let show_list = null
/** One advance at a time, so a track's end is one skip. */
let advancing = false
/** **The reel's own clock** (§7.3): a slideshow advances every `REEL_MS`. Only a
 *  reel has it — a cast of any kind lasts until it is replaced or dismissed, and
 *  a film ends at its own end. The bed's clock never moves. */
let reel_timer = 0
/** **A shown note, kept live** (`docs/vidni.md` §7.12): its `chunks/{id}`
 *  subscription, its debounce, and the record it belongs to — so a note edited
 *  while it is on the wall changes on the wall. */
let note_live = { record: "", stop: null, timer: 0 }
/** **The show's one film element** (§7.3, §4): a film is drawn on its own
 *  channel with the film's own transport, so it is not the bed's element — and it
 *  is still one element, born once and never per cast. */
let picture_el = null
let picture_roost = null

/**
 * **Watch this device's own row when it is a screen**, and beat the screen's own
 * clock. Called once by the shell; returns the release so a destroyed shell
 * leaves nothing behind. A page acting as a hand holds no such subscription: it
 * watches the screen it claims (`claim`), which is a different device's row.
 *
 * **The row is read, never obeyed** (§7.1): the box's first answer is the state
 * this page inherits (a name a hand gave it, the idle it was pinned to, a film
 * paused at its second), and every later row is a change of that state. What has
 * not changed is not drawn (`cue.js::owed`), so a redelivered row is a no-op and
 * a group whose stamp did not move owes nothing.
 */
export function watch() {
	if (release) return release
	const device = me()
	if (!device) return () => {}
	// **Only the claimed screen reads its own row** (§7.1, §7.4): a hand page
	// watches the screen it claims (`claim`), never `stage/{own device}`. A
	// browser that was a screen inside the freshness window still has that row,
	// and drawing it would play that room's bed on the hand's own element — two
	// sounds, one page. The pose is this page's own fact and is settled at boot.
	let stop_row = () => {}
	let row_open = false
	const open_row = () => {
		const wants = get(pose$) === "screen"
		if (wants === row_open) return
		row_open = wants
		stop_row()
		stop_row = () => {}
		if (!wants) return
		const sub = db.subscribeTo(CHUNK.stage(device), { init_with: undefined })
		stop_row = sub.subscribe((raw) => heard(raw))
	}
	const stop_pose_watch = pose$.subscribe(open_row)
	// **the pose is its own row** (`CHUNK.pose`, §7.10): a hand asks, and the
	// device writes its own word when it hears it
	const pose_sub = db.subscribeTo(CHUNK.pose(device), { init_with: undefined })
	const stop_pose = pose_sub.subscribe((raw) => heard_pose(raw))
	let was_playing = null
	/** the element's own second, and the body it belongs to — a jump in one body
	 *  is a seek, a change of body is a new sound (§7.1) */
	let was_at = 0
	let was_src = ""
	const stop_sound = sound.subscribe((s) => {
		if (get(pose$) !== "screen") return
		// **the bytes will not play** (§7.6): the one element's own refusal, in the
		// word `@stores/sound` already speaks for it (`media` — a `404` body, a
		// codec, a truncated file). One error object is news once, so the store's
		// own churn cannot re-report a room that is already going home.
		if (s.error !== last_sound_error) {
			last_sound_error = s.error
			if (s.error?.code === "media" && stage_error !== "media") failed_element(s.error)
		}
		// **a seek is a sample too** (§7.1): `play`/`pause` moved `playing` and
		// echoed; a seek moves only the second, and the row then waited for the
		// beat — up to 15 s of a hand reading a clock the room had left (the
		// owner: *"seek events aren't setting state"*, 2026-11-27). The element's
		// own tick is a quarter of a second, so a jump of more than a stride in
		// the *same* body is somebody putting the sound somewhere.
		const at = Number(s.position) || 0
		const jumped = s.src === was_src && Math.abs(at - was_at) > 1.5
		was_at = at
		was_src = s.src
		if (was_playing === null) {
			was_playing = s.playing
			return
		}
		if (s.playing !== was_playing) {
			was_playing = s.playing
			echo()
		} else if (jumped) echo()
		advance_at_the_end(s)
	})
	// **One beat** — a playing screen and an idle one echo alike, every
	// `STAGE_BEAT_MS` (15 s): the row is a *sample*, and a hand's bar carries its
	// own clock between samples (`bar_at`), so the beat's one job is to keep a
	// screen provably up (`STAGE_FRESH_MS`). **The tick is a clock, never the
	// sync** (§6): every change writes its own act at once, so a throttled tick
	// costs a hand a stale *sample*, never a stale item.
	const beat = setInterval(() => echo(true), STAGE_BEAT_MS)
	// **Coming back says where the screen really is** (`docs/vidni.md` §6): a
	// hidden page's tick is throttled and its element may have been paused by
	// the OS, so the row a hand last read can be minutes old. Writing the clock
	// again on the visible edge is a *refresh* — it draws nothing and it cannot
	// replay an act: it only tells hands the truth that already stands.
	const refresh = () => {
		if (globalThis.document?.hidden) return
		if (get(pose$) !== "screen") return
		echo()
	}
	globalThis.document?.addEventListener?.("visibilitychange", refresh)
	globalThis.addEventListener?.("focus", refresh)
	// **A reload is not a gesture** (§7.6): a browser that nobody has touched
	// since the reload refuses to start the sound, while the row's intent is still
	// `playing` and the room is frozen on a play glyph it will not obey (the
	// owner: *"hitting play then reloading and nothing"*, 2026-11-27). The room
	// does not ask for a second press on the transport: the first touch of
	// anything — a remote's key, a finger on the glass — starts the sound the row
	// already asked for. It only ever acts on *that* refusal, never on a `404` or
	// a codec's (those are `error`, and no gesture fixes a missing body).
	const resume_on_gesture = () => {
		const s = get(sound)
		if (!want.playing || s.playing || s.error?.code !== "autoplay") return
		sound_resume()
	}
	globalThis.addEventListener?.("pointerdown", resume_on_gesture, { passive: true })
	globalThis.addEventListener?.("keydown", resume_on_gesture)
	release = () => {
		stop_row()
		stop_pose_watch()
		stop_pose()
		stop_sound()
		clearInterval(beat)
		globalThis.document?.removeEventListener?.("visibilitychange", refresh)
		globalThis.removeEventListener?.("focus", refresh)
		globalThis.removeEventListener?.("pointerdown", resume_on_gesture)
		globalThis.removeEventListener?.("keydown", resume_on_gesture)
		clearTimeout(reel_timer)
		reel_timer = 0
		stop_note()
		clearTimeout(error_timer)
		error_timer = 0
		release = null
	}
	return release
}

/** **A row heard** (`docs/vidni.md` §7.1): the device's one reader. The groups
 *  that moved are drawn and the ones that did not are left alone — which is the
 *  whole of "an act is obeyed at most once", now that an act is state. */
function heard(raw) {
	// **`undefined` is "not yet", never "no row"** (§7.1): the subscription hands
	// `undefined` until the box's first answer arrives, and a page that treated
	// that as an empty room announced itself with `{position: 0, playing: false}`
	// — writing second zero over the row it had not read yet, so a screen
	// reloaded mid-song came back at the start, paused, no matter what it had
	// saved (the owner's report and its socket log, 2026-11-27). A device cannot
	// report a clock for a row it has not heard.
	if (raw === undefined) return
	const next = row_of(raw)
	if (!next) {
		// **no row at all**: this page is the room's first word, and saying so is
		// the one act it owes — a screen that never wrote one is a screen a picker
		// does not offer
		if (!row) echo()
		return
	}
	const prev = row
	row = next
	const owes = owed(prev, next)
	// **one mark for the row's drawings** (§7.1): `draw_show` and `draw_bed` both
	// really await (a list's items, a record's facts), so a mark each would have
	// the second abort the first in the same tick — a picture cast over a playing
	// bed was started, abandoned, and then remembered as drawn, which is why it
	// could never be pressed again. The mark belongs to the row.
	const gen = ++generation
	if (next.error !== stage_error) stage_error = next.error
	if (owes.idle) idle = next.idle
	if (!prev && stale(next) && !empty(next)) {
		// **a row older than two minutes is not content** (§7.6): a screen that
		// wakes goes to its idle rather than starting a ten-minute-old film
		debug(`a row ${age_of(next)} ms old — not drawn (§7.6)`)
		draw_idle(gen)
		return
	}
	// **the show is a hand's, the idle is the room's**: a row with anything cast
	// empties neither, so what the show draws is what the row says
	if (owes.show) draw_show(next.show, gen)
	if (owes.bed) draw_bed(next.bed, gen)
	// **the room on its idle** (§7.5): nothing cast and nothing up, and either the
	// cast just came off or the idle itself moved
	if (empty(next)) {
		if (idle_drawn !== home_key_of(next.idle)) draw_idle(gen)
	} else idle_drawn = ""
	// the row this page was born into has been read: from here a new body is a
	// cast, and a cast starts at its own zero
	booting = false
}

/** **A pose row heard** (§7.10): the hand only asks, and the pose never stops
 *  being this device's truth — so the one act here is this device's own turn,
 *  and a row this page already obeyed is state (§7.2.1). **The row is
 *  `pose/{device}`'s own shape** — `{word, at, by}` — so the word is read off
 *  `word` (`cue.js::pose_word_of`), never the stage row's `pose` field. */
function heard_pose(raw) {
	const word = pose_word_of(raw)
	if (!word || word === applied_pose) return
	applied_pose = word
	if (get(pose$) !== "screen") return
	// **A pose is applied at a load** (§1): the app settles the answer in
	// `device.json`, the browser keeps the word in `localStorage`, and both shells
	// mount their half at boot — so the device's way back into the hand's shell is
	// the load itself.
	obey_pose(raw, turn_pose).then((word) => {
		if (word && typeof location !== "undefined" && location.reload) location.reload()
	})
}

/** **Nothing cast, nothing up** — the room is on its idle (§7.5). */
const empty = (state) => !state?.bed?.record && !listed(state?.bed) && !state?.show

/** The identity of a bed: the list it walks, or the one record it holds. */
const bed_key = (bed) => (listed(bed) ? `${bed.kind}:${bed.source}#${bed.index}` : bed?.record ? `record:${bed.record}` : "")

/** The identity of a show: a cast record, or a list and the item it is on. */
const show_key = (show) => (!show ? "" : show.list ? `list:${show.list.kind}:${show.list.source}#${show.index}` : `record:${show.record}`)

/** **The last `playing` this page wrote**, so the beat can tell a clock tick from
 *  a change of the element's own state (`echo`). `null` = never written. */
let wrote_playing = null
/** The same for a **film's** element — one word per element, so a beat cannot
 *  restate a hand's toggle a moment after it landed (`echo`). */
let wrote_film_playing = null

/**
 * **The screen's echo** (`docs/vidni.md` §7.1, §7.3, §7.7): the clocks this page
 * owns, as one patch on its own `stage/{device}`.
 *
 * **A device writes only what it owns** — and this is the store's whole rule,
 * because the box records the author of a group but cannot police it, so the
 * client *is* the rule:
 *
 *   the device  `bed.position`/`duration`/`sampled_at`, `bed.playing` **when the
 *               element's own state changed**, a film's `show.position`/
 *               `sampled_at`/`playing` likewise, its own `pose` and its own
 *               `error`;
 *   a hand      `bed.kind`, `bed.source`, `bed.record`, `bed.index`, `show`
 *               (what is up), `idle`, `name`.
 *
 * So **the 15 s beat touches nothing but the clock fields**: if a beat ever wrote
 * `show` or `idle`, a hand's cast would be overwritten one beat later, and a
 * screen playing a dead list is exactly the bug this rule exists for. And
 * **`playing` is the element's own truth, said only when it changes**: a beat
 * that restated the intent it read off the row would land after a hand's pause
 * — the box's order is arrival now — and start the song again (the one-clock
 * pass, `docs/vidni.md` §7.1: the device owns the clock, the hand owns intent).
 *
 * **The sample anchor is this page's own clock** (`sampled_at`): it is the only
 * clock a hand may extrapolate from (`session.js::bar_at`), and the box's merge
 * stamp beside it (`bed.at`) is never used for seconds. The one other way this
 * page writes a hand's field is as a **presser**: the room's own arrows, a film
 * that played out, a reel's next item and a failure's landing are acts like a
 * hand's ([`press_here`], [`advance_reel`], [`beat_idle`]) — a person pressing
 * the television is a hand pressing it.
 *
 * A **film's clock is this same patch**: `show.position`/`playing` are the
 * element's own readings, so a film paused from a hand stays paused at its
 * second, and survives a reload. The idle still rides the row untouched by this
 * page: it is a hand's word, and a device that restated it would be the
 * restatement hack §7.1 removes.
 */
function echo(beat = false) {
	if (starting) return
	const device = me()
	if (!device || get(pose$) !== "screen") return
	// **before a row exists this page still has a clock to state**: an empty bed,
	// not playing — the one act that makes a screen a screen in the picker, and
	// nothing a hand could have said
	const bed = row?.bed ?? bed_of(null)
	const on_bed = !!(bed.record || listed(bed))
	const show = stage.show
	const film = show?.mode === "video"
	// the bed's own clock: the element's, **frozen while a film owns the room**
	// (§7.3) — a film pauses the music and the music keeps its own position
	const at = Date.now()
	const clock = get(sound)
	// the element's own play state — the one thing the beat may say about
	// `playing`, and only when it has changed since this page last said it
	const element_playing = on_bed && !!clock.playing
	// a film's own play state reads the same way (its element is `present$`'s)
	const film_now = film ? get(present$) : null
	const film_playing = film ? !!film_now.playing : null
	const acted = {
		at,
		by: device,
		bed: {
			position: film || !on_bed ? bed.position : clock.position,
			duration: film || !on_bed ? bed.duration : clock.duration,
			sampled_at: at,
		},
		error: stage_error,
	}
	if (wrote_playing !== element_playing) {
		acted.bed.playing = element_playing
		wrote_playing = element_playing
	}
	if (film) {
		acted.show = {
			position: film_now.position,
			duration: film_now.duration,
			sampled_at: at,
		}
		// **a film's `playing` is the element's own state, said only when it
		// changed** — the bed's rule above, for the same reason: a beat that
		// restated it would land after a hand's toggle (arrival is the order) and
		// undo it
		if (wrote_film_playing !== film_playing) {
			acted.show.playing = film_playing
			wrote_film_playing = film_playing
		}
	}
	const key = [
		bed.record,
		bed.source,
		bed.index,
		Math.round(acted.bed.position),
		Math.round(acted.bed.duration),
		element_playing,
		show?.record ?? "",
		show?.index ?? "",
		Math.round(acted.show?.position ?? 0),
		film_playing ?? "",
		stage_error,
	].join("|")
	// **The throttle swallows a second road to the same words, never the beat**
	// (`beat` above): a screen whose key does not move — a paused one, a still, a
	// note — used to write only every *other* beat, because `last_echo.at` is
	// stamped a few ms after the interval fires and the next beat then lands just
	// inside the window. Thirty seconds between words is a screen a hand calls
	// dead (`cue.js::age_said_of`): *“the screen isn't answering?”* while it sat
	// there playing (the owner, 2026-11-28). The beat is the screen saying it is
	// there, so it is never the write this skips.
	if (!beat && key === last_echo.key && at - last_echo.at < STAGE_BEAT_MS) return
	last_echo = { key, at }
	db.send({ resource: CHUNK.stage(device), value: JSON.stringify(acted) })
}

/** **A hand's own act, written by the screen** — the room's own arrows and its
 *  idle are presses like any other, so they take the same road: the act is
 *  written, the box answers with the row, and the row is drawn. */
function press_here(verb, opts = {}) {
	const device = me()
	if (!device) return Promise.resolve(null)
	const act = act_of(verb, { ...opts, at: Date.now(), by: device, row })
	if (!act) return Promise.resolve(null)
	return new Promise((resolve) =>
		db.send(
			{ resource: CHUNK.stage(device), value: JSON.stringify(act) },
			(v) => {
				const next = row_of(v)
				if (next) heard(next)
				resolve(next)
			},
			() => resolve(null),
		),
	)
}

/** **The bed's element follows its intent, unless a film owns the room**
 *  (§7.3): a video pauses it and takes the cover away, and the *intent* is
 *  untouched — so the music comes back where the video left it with no flag to
 *  remember it by. `stage.js::exclusive_of` decides, and nothing else does; the
 *  bug where a second film erased the music's return was a flag like that. */
function sync_element() {
	const on = !!want.playing && !exclusive_of(stage.show?.kind)
	const clock = get(sound)
	if (on && !clock.playing) sound_resume()
	else if (!on && clock.playing) sound_pause()
}

/** **The bed, drawn** — a list or a record, its identity reconciled to the row
 *  and its clock to a hand's act. `gen` is the row's own mark, as in
 *  [`draw_show`]. */
async function draw_bed(bed, gen) {
	const key = bed_key(bed)
	if (!key) {
		bed_drawn = ""
		bed_now = null
		want = { playing: false }
		if (stage.bed) set_bed(null)
		if (get(sound).src) sound_stop()
		sync_element()
		return
	}
	const mine = row?.by === me()
	// **the intent follows the row only when the row is not this page's own echo**
	// (the one-clock pass): a hand's play/pause is the room's intent, and this
	// page's own beat is a *sample* — reading `want` off our own beat would let an
	// autoplay refusal undo the hand's play (the row would come back paused and the
	// gesture that resumes it would find nothing to resume)
	if (key !== bed_drawn || !mine) want = { playing: !!bed.playing }
	if (key !== bed_drawn) {
		bed_drawn = key
		idle_drawn = ""
		const ok = await start_bed(bed, gen)
		// **a cancelled drawing does not claim the channel, and is re-driven when
		// the newer row still wants it** (see [`draw_show`])
		if (gen !== generation) {
			if (bed_drawn === key) bed_drawn = ""
			if (row && bed_key(row.bed) === key) return draw_bed(row.bed, generation)
			return false
		}
		return ok
	}
	// **the same body**: a hand's *intent* is applied to the element, and this
	// page's own echo of its clock is not (§7.2 — the page carries the clock). A
	// second with a **sample anchor** is this page's own history (it has already
	// played past it, so seeking back would jump the song by the sample's age),
	// while a second with **no anchor** is a hand's seek and the element follows it.
	if (!mine && !bed.sampled_at) {
		const clock = get(sound)
		if (Math.abs(Number(clock.position) - Number(bed.position)) > 1.5) sound_seek(bed.position)
		// **applying a seek is itself a sample** (§7.1): the row names a second and
		// no anchor, and the element is now *at* that second — but the row's anchor
		// is only restored by the element's own jump detection (`sound`'s 1.5 s
		// stride), so a **small** seek (a slow scrub, a tap near the playhead, a step
		// back inside the stride) never echoed at all, and the hand's clock then
		// stood still on the last sample until the beat — up to 15 s (the owner,
		// 2026-11-28: *"seeking … doesn't update that seek time … as if it's stuck
		// … the old state"*). One echo here re-anchors the row to where the element
		// really is, so the clock resumes on the hand's own tick.
		echo()
	}
	sync_element()
}

/** Start the body a bed names: the list's item at its index (its owner says
 *  which record that is), or the record the row carries. */
async function start_bed(bed, gen) {
	starting++
	try {
		return await start_bed_inner(bed, gen)
	} finally {
		starting--
	}
}

async function start_bed_inner(bed, gen) {
	// **the next thing that plays clears the word** (§7.6): an `error` is about
	// the last thing a hand asked for, and a body that plays is a new answer — a
	// `stop`, a `release` or a `pin` leaves it, because the sentence is *why* the
	// room went quiet and the hand is owed it until it asks again
	stage_error = ""
	let record = bed.record
	let kind = ""
	if (listed(bed)) {
		const list = await items_of(bed)
		if (gen !== generation) return false
		if (!list) return failed("unknown", { kind: "unknown", said: "That list isn't here — nothing is drawn." }, "", "")
		bed_now = { list, index: bed.index }
		const item = item_of(list, bed.index)
		if (!item) return failed("unknown", { kind: "unknown", said: "That list has no such item." }, "", "")
		record = item.id
		kind = String(item.kind ?? "")
	} else {
		bed_now = null
	}
	if (!record) return true
	const truth = await truth_of(record, kind)
	if (gen !== generation) return false
	if (truth.error) return failed(truth.error, truth, record, kind)
	const ok = await bed_start(truth, record, kind, { clears: true })
	if (!ok) return false
	// **the row's second is where this page starts** (§7.1): a screen that reloaded
	// mid-song carries on where it was, and a hand's `load` names 0
	if (Number(bed.position) > 0.5) sound_seek(bed.position)
	sync_element()
	// **the drawing's own sample, after its seek** — the one echo of this start
	// (`echo()` is silent while `starting` is up): the row keeps the position and
	// play state this page reloaded on instead of the element's second zero.
	echo()
	return true
}

/** **A song is the bed** (§7.3): it replaces what the bed held. A **new bed**
 *  replaces a note or an image with it — asking for a song is asking for the
 *  song — while a **film** owns the screen until it ends or a hand stops it, so a
 *  bed item arriving under one changes the bed and never the screen. */
async function bed_start(truth, record, said_kind, { clears = false } = {}) {
	const state = shown_of({ record, kind: said_kind }, truth)
	if (state.mode !== "sound") {
		// the hint disagreed with the bytes (§4): a sentence, not a sound
		await present_truth(truth, record, said_kind, {})
		return true
	}
	// **a new bed clears a note or an image — never a film** (§7.3): a film owns
	// the screen until it ends
	if (clears && stage.show && stage.show.mode !== "video") end_show("bed")
	idle_drawn = ""
	await sound_play({
		src: `/kurji/kurji/${state.item.id}`,
		id: state.item.id,
		kind: "audio",
		title: state.item.title,
		poster: truth.poster,
		artwork: state.item.cover,
		preload: "auto",
	})
	set_bed({ mode: "sound", item: state.item })
	// **no echo here** (§7.1): the element has just started at zero, and the row's
	// own second is applied by the caller after this returns (`start_bed`) — one
	// sample per start, at the right second, instead of two racing ones
	return true
}

/** **A record drawn on the channel its own kind decides** (§7.3) — the one place
 *  the two channels are chosen, for a hand's act and for the idle alike. */
async function draw_truth(truth, record, said_kind, { reel = false, pin = false, clears = false } = {}) {
	if (channel_of(truth.kind) === "bed") return bed_start(truth, record, said_kind, { clears })
	await present_truth(truth, record, said_kind, { reel, pin })
	return true
}

/** **The show, drawn** — what is up over the bed, from the row. `gen` is the
 *  row's mark (`heard`): a later row cancels this drawing, and the key is the
 *  drawing *in progress* — claimed before the fetch, given back and re-driven
 *  when another row still wants the same body. */
async function draw_show(show, gen) {
	if (!show) {
		show_drawn = ""
		if (stage.show) end_show("row", gen)
		sync_element()
		return true
	}
	const key = show_key(show)
	if (key !== show_drawn) {
		show_drawn = key
		idle_drawn = ""
		const ok = await start_show(show, gen)
		if (gen !== generation) {
			// **the row that cancelled this drawing is the truth now** (§7.1): a
			// drawing another row cancelled must not claim the channel (the key goes
			// back, or the same body would never be pressed again), and it is
			// **re-driven here** when the newer row still names it — the group's own
			// clock has already moved, so no later `owed` will ever ask for this body
			// again. Without the retry a picture pressed over a bed was cancelled by
			// the very echo of its own cast and stayed undrawn for ever.
			if (show_drawn === key) show_drawn = ""
			if (row && show_key(row.show) === key) return draw_show(row.show, generation)
			return false
		}
		return ok
	}
	// **the same body**: a film's clock is the row's (`show.position`), and a
	// hand's pause or seek lands on the element — never this page's echo
	if (show.kind === "video" && row?.by !== me()) await film_clock(show)
	sync_element()
	return true
}

/** Start the thing a show names: a record, or a list's item at its index. */
async function start_show(show, gen) {
	stage_error = ""
	let record = show.record
	let kind = show.kind
	if (show.list) {
		const list = await items_of(show.list)
		if (gen !== generation) return false
		if (!list) return failed("unknown", { kind: "unknown", said: "That slideshow isn't here — nothing is drawn." }, "", "")
		show_list = list
		const item = item_of(list, show.index)
		if (!item) return true
		record = item.id
		kind = String(item.kind ?? "")
	}
	if (!record) return true
	const truth = await truth_of(record, kind)
	if (gen !== generation) return false
	if (truth.error) return failed(truth.error, truth, record, kind)
	await present_truth(truth, record, String(truth.kind ?? kind), {
		reel: !!show.list,
		pin: !!show.pinned,
		// a device's own clock: **the sample anchor is the device's**, so the room's
		// reel hold is armed on this page's clock, never on the box's merge stamp
		at: Number(show.sampled_at) || 0,
	})
	if (truth.kind === "video")
		// **a reload keeps the film's second; a cast starts at zero** (§7.1): the
		// row's clock is the truth only for the row this page was born into
		await film_clock(booting ? show : { ...show, position: 0, playing: true })
	return true
}

/**
 * **Draw a show** (§7.3) — and end the one it replaces. A **film** pauses the
 * bed and takes the cover away (no cover behind it); a note, an image or a
 * sentence leaves the music playing and the cover behind it.
 */
async function present_truth(truth, record, said_kind, { reel = false, pin = false, at = 0, until = 0, list = null, index = null } = {}) {
	const state = shown_of({ record, kind: said_kind }, truth)
	const kind = String(truth.kind ?? "unknown")
	const hold = Number(until) > 0 ? { at: Number(at) || Date.now(), until: Number(until) } : hold_of(kind, Number(at) || Date.now(), { reel, pin })
	return set_show({
		mode: state.mode,
		item: state.item,
		record,
		kind,
		list: list ? { kind: String(list.kind ?? ""), source: String(list.source ?? "") } : null,
		index: Number(index) || 0,
		at: Number(at) || Date.now(),
		until: hold ? hold.until : 0,
		pinned: !!pin,
	})
}

/** Set the show channel and its element, ending the one it replaces. */
async function set_show(next) {
	const was = stage.show
	clearTimeout(reel_timer)
	reel_timer = 0
	stage = { ...stage, show: next }
	publish_stage()
	// a film's own clock, and the element's
	if (next?.mode === "video") {
		const el = picture_element()
		el.poster = next.item.cover || ""
		el.src = media_url(`/kurji/kurji/${next.item.id}`)
		// **the row's second is where a film starts** (§7.1): a screen that reloaded
		// mid-film carries on there, and a hand's `present` names 0
		const at = Number(next.position) || 0
		if (at > 0.5) {
			const seek = () => {
				try {
					el.currentTime = at
				} catch {
					/* not loaded far enough yet */
				}
			}
			if (el.readyState > 0) seek()
			else el.addEventListener("loadedmetadata", seek, { once: true })
		}
		present$.set({ playing: false, position: at, duration: Number(next.duration) || 0 })
		try {
			if (next.playing !== false) await el.play()
		} catch {
			// the browser's play policy: the row still says a film is up, and the
			// transport offers Play (§4's promise is about bytes, not gestures)
		}
	} else {
		if (was?.mode === "video") empty_picture()
		present$.set({ playing: false, position: 0, duration: 0 })
	}
	// **a note on the wall is kept live** (§7.12); any other show has no note to
	// watch
	if (next?.mode === "note") watch_note(next.record)
	else stop_note()
	// **the reel's own clock** (§7.3): a slideshow advances every `REEL_MS`
	if (next?.until) {
		reel_timer = setTimeout(
			() => {
				reel_timer = 0
				advance_reel("held")
			},
			Math.max(0, next.until - Date.now()),
		)
	}
	sync_element()
	echo()
	return true
}

/** Take the film's element out of the document's way, and let the bytes go. */
function empty_picture() {
	if (!picture_el) return
	picture_el.pause()
	picture_el.removeAttribute("src")
	picture_el.removeAttribute("poster")
	try {
		picture_el.load()
	} catch {
		/* nothing loaded to unload */
	}
	present$.set({ playing: false, position: 0, duration: 0 })
}

/**
 * **A show ends** (§7.3) — nothing is up, so the channel is emptied and the room
 * lands on its idle (§7.5) if that is where it came from.
 */
function end_show(why = "", gen = generation) {
	const was = stage.show
	if (!was) return false
	stage = { ...stage, show: null }
	publish_stage()
	clearTimeout(reel_timer)
	reel_timer = 0
	stop_note()
	show_list = null
	if (was.mode === "video") empty_picture()
	// **the bed comes back where the film paused it** — the intent never moved,
	// and `exclusive_of` no longer holds the element down
	sync_element()
	echo()
	if (was.pinned && why !== "held") return true
	if (why === "held" && was.reel) return advance_reel()
	// **a cast's own end lands on the home, not on a blank gear** (§7.5): a
	// fridge goes back to its list, and a frame back to its picture — even while
	// a bed plays under it (`heard`'s idle branch only fires on a row with
	// nothing at all, and a pinned screen over music is never that). A home of
	// the gear needs nothing drawn: the cover that was under the note is still
	// the room.
	if (why !== "bed" && why !== "home" && home_of(idle) !== "gear") return draw_idle(gen)
	return true
}

/** **A show moves on** (§7.3) — its own clock, the item's end, or a hand's
 *  `skip`. The last item of a cast's reel is where it stops; a **pinned** reel
 *  goes round again ([`after_of`], §7.5) and is the room's own drawing, so it
 *  moves here and is never written to the row.
 *
 * **A film's own end is this same decision** (the owner's invariant: *anything
 * with a clock that runs out is cleared*): a film that is an item of a list
 * advances, a lone film — or a list's last item — is `dismiss`ed, and a pinned
 * reel loops. One path, so a film cannot be ended by a second spelling. */
function advance_reel() {
	const now = show_now()
	if (!now) return Promise.resolve(false)
	// **the loop is the *show's* own pinned-ness**, never the idle's: a cast reel
	// playing over a pinned-reel home is still a cast, and a cast ends (the owner's
	// invariant: at the end of a list, clear). `on_idle()` answers a different
	// question — whether the screen's *home* is a list this page draws.
	const at = after_of(now, { pin: !!stage.show?.pinned })
	if (at == null) return press_here("dismiss")
	if (stage.show?.pinned) {
		const next = { ...stage.show, index: at, at: Date.now(), until: 0 }
		show_drawn = show_key(next)
		return start_show(next, ++generation).then(() => true)
	}
	return press_here("skip").then((row) => !!row)
}

/** The show as the list it walks, on the item it is on — `null` for a cast of one
 *  record, which has no next item. */
function show_now() {
	const show = stage.show
	if (!show?.list || !show_list) return null
	return { ...show_list, kind: "reel", key: show.list.source, index: show.index }
}

/** Is the bed the idle's own drawing? (§7.5: a pinned reel loops, a cast's does
 *  not) */
const on_idle = () => {
	const pin = home_of(idle)
	return pin !== "gear" && !!pin.source
}

/** **A film's clock, applied to its element** — where the row says it is, and
 *  whether it is playing. */
async function film_clock(show) {
	const el = picture_el ?? picture_element()
	present$.set({
		playing: !!show.playing,
		position: Number(show.position) || 0,
		duration: Number(show.duration) || Number(el.duration) || 0,
	})
	const at = Number(show.position) || 0
	// **a sample is this page's own history; only an intent is a seek** (the
	// one-clock pass): a hand's pause says `playing:false` alone, so the film must
	// pause where it is — seeking to the last sample the row carries would jump it
	// by the sample's age. A hand's ±10 s clears the anchor and is followed.
	if (!show.sampled_at && Number.isFinite(el.duration) && Math.abs(Number(el.currentTime) - at) > 1.5)
		el.currentTime = at
	if (show.playing && el.paused) await el.play?.().catch(() => {})
	else if (!show.playing && !el.paused) el.pause()
}

/** **A shown note is live** (§7.12): while a note is on the wall, its
 *  `chunks/{id}` row is watched, and a write re-reads the body and re-renders
 *  it — debounced, because a save and its props block land as one view and a
 *  long note would otherwise decode its markdown twice. */
function watch_note(record) {
	stop_note()
	if (!record) return
	note_live.record = String(record)
	const sub = db.subscribeTo(CHUNK.note(record), { init_with: undefined })
	note_live.stop = sub.subscribe((view) => {
		if (view === undefined) return
		clearTimeout(note_live.timer)
		note_live.timer = setTimeout(() => {
			note_live.timer = 0
			const show = stage.show
			if (!show || show.mode !== "note" || show.record !== note_live.record) return
			const item = {
				...show.item,
				title: String(view.props?.title ?? ""),
				body: String(view.body ?? ""),
			}
			stage = { ...stage, show: { ...show, item } }
			publish_stage()
		}, 120)
	})
}

/** Stop watching the shown note — a new show, or none. */
function stop_note() {
	clearTimeout(note_live.timer)
	note_live.timer = 0
	note_live.stop?.()
	note_live.stop = null
	note_live.record = ""
}

/** **The show's film element**, born on first use and never a second.
 *  `playsInline`, because a phone must not take it into its own player, and
 *  `data-vidni-video`, which is how the pixel lane and the stylesheet find the
 *  one that is drawn. Its events keep [`present$`] — the film's own clock, which
 *  is what the film's transport draws and **not** the bed's — and the row's
 *  `show` clock, which is what a reload reads. */
function picture_element() {
	if (picture_el) return picture_el
	const el = document.createElement("video")
	el.playsInline = true
	el.setAttribute("playsinline", "")
	el.setAttribute("webkit-playsinline", "")
	el.setAttribute("data-vidni-video", "")
	el.preload = "auto"
	el.className = "present"
	const tick = () =>
		present$.set({
			...get(present$),
			position: el.currentTime,
			duration: Number.isFinite(el.duration) ? el.duration : 0,
		})
	el.addEventListener("play", () => {
		present$.set({ ...get(present$), playing: true })
		echo()
	})
	el.addEventListener("pause", () => {
		present$.set({ ...get(present$), playing: false, position: el.currentTime })
		if (stage.show?.mode === "video") echo()
	})
	el.addEventListener("ended", () => {
		present$.set({ ...get(present$), playing: false, position: el.duration || 0 })
		// **anything with a clock that runs out is cleared** (§7.3, §7.5) — the
		// owner's invariant, and the reason a finished film does not sit there as a
		// paused frame with a ▶ that restarts it. A film that is an item of a list
		// **advances** (a pinned reel loops, `advance_reel`'s own rule); a lone film
		// — or the last item of a list — is **cleared**, and the bed comes back where
		// the film paused it. A still or a note has no clock, so this path never
		// sees one: it stays up until a hand replaces or dismisses it.
		show_drawn = ""
		if (stage.show?.mode !== "video") return
		advance_reel()
	})
	el.addEventListener("timeupdate", () => {
		tick()
		// **the film's clock is the row's** (§7.1): a second of it is written, so a
		// hand reads where the film is and a reloaded screen carries on there
		if (stage.show?.mode === "video") echo()
	})
	// **the film's bytes will not play** (§7.6): the element's own refusal is the
	// row's `media`, and the room fades to its idle after the beat. Only while a
	// film is what is up: an emptied element's `load()` must not read as a refusal
	el.addEventListener("error", () => {
		if (stage.show?.mode !== "video") return
		if (stage_error === "media") return
		failed_element(el.error)
	})
	// The element outlives one show, so it must not be paused by being out of the
	// document between two of them (`@stores/sound`'s roost, for the same reason:
	// a detached element is a paused one).
	picture_roost = document.createElement("div")
	picture_roost.setAttribute("data-vidni-roost", "")
	picture_roost.setAttribute("aria-hidden", "true")
	picture_roost.style.cssText =
		"position:fixed;left:-9999px;top:0;width:1px;height:1px;overflow:hidden;pointer-events:none"
	;(document.body ?? document.documentElement)?.appendChild(picture_roost)
	picture_roost.appendChild(el)
	// **one element, born once** (§4): the next call answers this one — a second
	// element per cast would be the shape the crash of 2026-11-16 came from
	picture_el = el
	return el
}

/** Put the show's film into a view's box (`Vidni.svelte`'s `use:`) and answer
 *  it. Moving a playing element between hosts does not pause it. */
export function adopt_picture(node) {
	const el = picture_element()
	if (node && el.parentNode !== node) node.appendChild(el)
	return el
}

/** Take it back out of a view's box without ending the show: it goes to the
 *  roost, never out of the document. */
export function release_picture(node) {
	if (!picture_el) return
	if (node && picture_el.parentNode === node) picture_roost?.appendChild(picture_el)
}

/** **The film's own transport** (§7.3: "a film's transport is the film's") —
 *  the room's three controls press this while one owns the screen, and the bed's
 *  element is not touched. The act is an element event, so the row follows it
 *  through [`picture_element`]'s listeners.
 *
 * **A hand has no element** — the film is on the television — so the same press,
 * given the screen's `device`, is an act at that screen instead
 * (`cue.js::act_of`'s `present_toggle`/`present_step`: the `show` group's own
 * clock as a patch). The device obeys it through [`film_clock`]. */
export function present_toggle(device = "") {
	if (device) return cast(device, "present_toggle")
	if (!picture_el) return
	if (picture_el.paused) picture_el.play?.().catch(() => {})
	else picture_el.pause()
}

export function present_step(seconds = 10, device = "") {
	if (device) return cast(device, "present_step", { position: Number(seconds) || 0 })
	if (!picture_el) return
	const top = Number.isFinite(picture_el.duration) ? picture_el.duration : 0
	const to = Math.max(0, picture_el.currentTime + (Number(seconds) || 0))
	picture_el.currentTime = top > 0 ? Math.min(to, top) : to
}

/**
 * **A transport press goes where the bar's truth is** (`docs/vidni.md` §7.2,
 * §7.3): the screen's echo takes `play`/`pause` and `seek` as cues while
 * attached, and only a detached hand's pill moves its own element. **The top
 * channel wins** (the surface audit, 2026-11-27): while a **film** owns the
 * screen its own clock is the bar's, so the pill's play/pause and the seek are
 * the film's acts — the bed's `play`/`pause` cannot act under a film, which was
 * the phone and the TV disagreeing. A still keeps the bed's transport: the
 * music is still playing under it.
 *
 * The launcher's corner (`Shell.svelte`) and home's strip (`Home.svelte`) draw
 * the same pill, so the three presses are spelled here — once, beside the acts
 * they name. `@comps/SoundPill` only says a verb.
 */
export const bar_toggle = () => {
	const bar = get(bar$)
	// **a screen holding nothing has no transport to press** (`bar.js::blank`): the
	// act would land on an empty bed and do nothing where the person is looking
	if (bar.blank) return Promise.resolve()
	if (bar.film) return Promise.resolve(present_toggle(bar.device)).catch(() => {})
	return bar.remote
		? cast(bar.device, bar.playing ? "pause" : "play").catch(() => {})
		: sound_toggle()
}

export const bar_seek = (detail) => {
	const bar = get(bar$)
	if (bar.blank) return Promise.resolve()
	if (bar.film) return Promise.resolve(present_step(Number(detail) - bar.position, bar.device)).catch(() => {})
	return bar.remote
		? cast(bar.device, "seek", { position: detail }).catch(() => {})
		: sound_seek(detail, true)
}

/** **Skip is the session's next item, or a film's own +10 s** (§7.3) — a session
 *  exists only while the hand is attached to one, and a **film** has no next item
 *  but does have somewhere to go: its own `present_step`, the mirror of
 *  [`bar_prev`]'s −10 s. Back and forward are then the same pair of glyphs on
 *  every medium the bar can be, which is the owner's rule for the capsule (*the
 *  same bar does the same job for every medium*) rather than a dead arrow on a
 *  film. A detached palm's skip still asks for nothing: its own sound has no
 *  next. */
export const bar_skip = () => {
	const bar = get(bar$)
	if (bar.blank) return Promise.resolve()
	if (bar.film) return Promise.resolve(present_step(10, bar.device)).catch(() => {})
	return bar.remote ? cast(bar.device, "skip").catch(() => {}) : Promise.resolve()
}

/** **Back is the item before, or this one's start** (§7.3) — the mirror of
 *  [`bar_skip`], and the reason the pill's back control is drawn for **every**
 *  medium: a session steps back one item, a **film** steps its own −10 s, and a
 *  detached hand puts its own sound back to the start.
 *
 *  **The first item's "before" is its own `0:00`** — a list is not a ring (§7.3),
 *  the same rule the room's left arrow keeps (`stage.js::left_of`, [`rewind`]) —
 *  and so is a bare record's, which has nothing before it at all.
 *
 *  **A session has no `previous` verb on the wire** (§7.2): the act is a `skip`
 *  that *names* the index it means (`cue.js::act_of`'s `step_of` takes a press's
 *  own place as the target), the same shape the room's own arrow writes. */
export const bar_prev = () => {
	const bar = get(bar$)
	if (bar.blank) return Promise.resolve()
	if (bar.film) return Promise.resolve(present_step(-10, bar.device)).catch(() => {})
	if (!bar.remote) return Promise.resolve(sound_seek(0))
	const at = Math.trunc(Number(get(remote$)?.index) || 0)
	if (bar.place && at > 0) return cast(bar.device, "skip", { index: at - 1 }).catch(() => {})
	return cast(bar.device, "seek", { position: 0 }).catch(() => {})
}

/**
 * **The room's own play/pause** (§7.3) — the screen's button, pressed on the
 * screen itself.
 *
 * **A press on the room is the room's new intent.** The element is this page's,
 * so pressing it must move `want` (what the row says the bed is asked to do) and
 * tell the wire at once — the sound subscription's `echo()` reads `want`, and a
 * pause that only touched the element was restated as `playing:true` by the very
 * echo it triggered, then undone by the next `sync_element()`: the pause worked
 * "sometimes", depending on whether the beat got there first (the owner's
 * report, 2026-11-27). One press, one intent, one act.
 */
export function bed_toggle() {
	const next = !get(sound).playing
	want = { playing: next }
	const acted = next ? sound_resume() : sound_pause()
	echo()
	return acted
}

/** Set the bed half of the stage and publish it — the cover's layer. */
function set_bed(bed) {
	stage = { ...stage, bed }
	publish_stage()
}

/**
 * **Publish the stage, with the one fact a room's buttons need about it**
 * (`docs/vidni.md` §7.9): is the bed on a **list** — an album or a playlist — or
 * a single record? The room's two skips mean the list's items when it is, and
 * the only two things left when it is not (+10 s, the start), so the strip's own
 * ⏮/⏭ can name the press they will make without asking the box
 * (`Vidni.svelte`'s `songs`). It rides the published object rather than a store
 * of its own: one stage, one publication.
 */
function publish_stage() {
	showing$.set({
		...stage,
		// the list **as the screen stands on it**, never a copy: its fields may
		// live on a prototype, and a spread would drop them. `track` is the one
		// item `bed_now.index` names, so a room can say what is playing.
		session: bed_now?.list ?? null,
		track: bed_now ? item_of(bed_now.list, bed_now.index) : null,
	})
}

/** **The bed's list as it stands** — the resolved list with the item the screen
 *  is on. The hand cast the list it started on and every move since is the
 *  screen's, so `next_of` must be asked about `bed_now.index`. */
function list_now() {
	if (!bed_now?.list) return null
	return { ...bed_now.list, index: bed_now.index }
}

/**
 * **The screen's idle is drawn** (`docs/vidni.md` §7.5) — what a screen does when
 * nobody is casting, and what a released or stopped screen lands on. It is a pin
 * drawn by **the same kind table as a cast** ([`draw_truth`]): a note over the
 * bed, a picture full-bleed, a film in its own element, or a list played item by
 * item. The gear is the absence of an idle, which is the same drawing with
 * nothing in it.
 */
async function draw_idle(gen = generation) {
	const key = home_key_of(idle)
	const pin = home_of(idle)
	if (pin === "gear") {
		idle_drawn = key
		if (stage.show) end_show("home", gen)
		if (stage.bed) set_bed(null)
		want = { playing: false }
		bed_now = null
		bed_drawn = ""
		if (get(sound).src) sound_stop()
		sync_element()
		return true
	}
	// **the idle is claimed before the fetch and given back on abort** (§7.1): a
	// pin another row's drawing interrupted must be drawn again, not taken for
	// drawn — and it **is** drawn again here while the row still wants it
	// (`draw_show`'s abort branch says why)
	idle_drawn = key
	const again = () => {
		if (idle_drawn === key) idle_drawn = ""
		if (home_key_of(idle) !== key) return false
		return draw_idle(generation)
	}
	if (pin.source) {
		// a pinned **reel** (§7.5): a list like any other, from its first picture
		const list = await items_of(pin)
		if (gen !== generation) return again()
		if (!list) return true
		show_list = list
		bed_now = null
		const item = item_of(list, 0)
		if (!item) return true
		const truth = await truth_of(item.id, String(item.kind ?? ""))
		if (gen !== generation) return again()
		await present_truth(truth, item.id, String(truth.kind ?? item.kind ?? ""), {
			reel: true,
			pin: true,
			list: { kind: "reel", source: pin.source },
			index: 0,
		})
		if (gen !== generation) return again()
		return true
	}
	const truth = await truth_of(pin.record, pin.kind)
	if (gen !== generation) return again()
	bed_now = null
	const ok = await draw_truth(truth, pin.record, pin.kind, { pin: true, clears: true })
	if (gen !== generation) return again()
	return ok
}

/** **The room's own left arrow, on the bed** (§7.3): this song's beginning — or,
 *  inside the song's first ten seconds, the item before it. The rule is
 *  `stage.js::left_of` (one comparison, pinned at both ends by its own cell);
 *  this is the act, beside [`skip`]'s.
 *
 *  A list with no predecessor — its first item — lands at `0:00`: there is
 *  nothing before the first song, and its beginning is the one true thing left
 *  (never a wrap: a list is not a ring, §7.3). A screen with no list at all is a
 *  single record, whose "previous" is nowhere, so it seeks to 0 too.
 */
export function rewind() {
	if (left_of(get(sound).position) === "start") return sound_seek(0)
	const now = list_now()
	const before = now ? prev_of(now) : null
	if (!before) return sound_seek(0)
	return press_here("skip", { index: before.index })
}

/**
 * **A `skip` is the list's next item** (§7.9) — and for a **reel** it moves the
 * show too, because the reel *is* the show (§7.3). Under an album's skip a note
 * stays where it is: a bed action never dismisses one.
 *
 * **Exported since the room's own arrows became the timeline** (§7.3): the
 * screen's `ArrowRight` is this act (`Vidni.svelte::timeline_key`), which is the
 * same one a hand's `skip` sends, and a screen with no list steps +10 s — the
 * only thing left to mean.
 */
export function skip() {
	const now = list_now()
	if (!now) return forward(10)
	const at = after_of(now, { pin: on_idle() })
	if (at == null) return echo()
	return press_here("skip")
}

/** **A track that plays out moves the screen's list on** — the hand cast an
 *  album, and an album follows itself when nobody is pressing anything. A list
 *  with no next item stays where it stopped.
 *
 *  **"Played out" is one answer, and it is the element's**: `@stores/queue::finished`
 *  reads `ended`, which `@stores/sound` sets from the element's own event and
 *  clears on `play`/`seek`/`stop`. The screen used to decide it from the clock
 *  (`s.position < s.duration - 0.25`, the old tolerance copied from the queue),
 *  which cannot tell a track that ran out from a body somebody put at its end —
 *  `End` on a paused track's wave advanced the room's list by itself. */
function advance_at_the_end(s) {
	if (advancing || !finished(s)) return
	// **which body finished**: the list's item when the bed is on a list, else the
	// row's own record — a lone sheet has no list to name its body with
	const item = bed_now ? item_of(bed_now.list, bed_now.index) : null
	const mine = item ? s.id === item.id : !!s.id && s.id === String(row?.bed?.record ?? "")
	if (!mine) return
	const next = next_of(list_now())
	if (next) {
		advancing = true
		press_here("skip")
			.catch(() => false)
			.finally(() => (advancing = false))
		return
	}
	// **A list is not a ring** (§7.3): the last item's end is the end of the list,
	// and a lone record's end is the end of the record — **anything with a clock
	// that runs out is cleared** (the owner: *"if something is playing when it
	// finishes playing, its cleared"*). The act is `clear`'s: the bed group is
	// emptied by name and the show is not touched, so a still or a film that is up
	// stays up over a bed that is gone — and the room's own home logic takes an
	// empty screen to its gear (`heard`'s `empty` branch). **Never a pause at the
	// end**: this page's *intent* (`want.playing`) used to survive an `ended`
	// element, and the intent is what `sync_element` obeys — so the finished body
	// played again from `0:00`, and again (the owner, 2026-11-27: *"the screen
	// just reached its last song and it started replaying it"*).
	want = { playing: false }
	// **one clear per end**: the element's `ended` flag is still set until the
	// clear lands and the element is stopped, and a second act would be a second
	// write for one finished body
	advancing = true
	press_here("clear").finally(() => (advancing = false))
}

/** **The room fades to its idle after a beat** (§7.6, [`ERROR_MS`]): the
 *  refusal's own sentence is on the row for exactly that long — long enough for
 *  the hand's strip to have said why (two rows, so even a throttled screen's
 *  first write is read before the room changes) — and then the screen lands on
 *  its idle. The `error` word **stays** on the row: it is why the room is home,
 *  and the next thing that plays is what clears it. */
function beat_idle() {
	clearTimeout(error_timer)
	error_timer = setTimeout(() => {
		error_timer = 0
		press_here("release")
	}, ERROR_MS)
}

/** **A record that will not play** (§7.6), known before anything was drawn: one
 *  word on the row, §4's drawer (the record's id and one sentence, and **no
 *  element**), and the room fades to its idle after the beat. This is the shape
 *  a hand gets for an act at a record the box has not got — the sentence draws
 *  the *why*, and the strip draws the word. */
async function failed(word, truth, record, said_kind) {
	stage_error = word
	debug(`nothing plays ${record}: ${word}`)
	await present_truth(truth, record, said_kind, {})
	beat_idle()
	return true
}

/** **The element refused the bytes** (§7.6): the bed's own one element or the
 *  show's film said it cannot play what it was handed, so the room is nobody's
 *  in a beat — the word is the row's, and the hand's strip says why. */
function failed_element(error) {
	stage_error = "media"
	debug(`the element would not play it: ${error?.message ?? error?.code ?? "no reason given"}`)
	echo()
	beat_idle()
}

/**
 * **What the record is, fetched** — never what the row said. A note is chunk's
 * own view (`props.title` and `body`; the block is never text); every other
 * record is kurji's facts door, whose probe is read through the one kind check
 * (`kind_of`). A record that cannot be read is `unknown`, and `shown_of` draws it
 * as words.
 */
async function truth_of(record, kind) {
	if (!record)
		return {
			kind: "unknown",
			error: "unknown",
			said: "The act names no record, so nothing is drawn.",
		}
	if (kind === NOTE) {
		const view = await note_of(record)
		if (!view)
			return { kind: "unknown", error: "unknown", said: "That note isn't here — nothing is drawn." }
		return { kind: NOTE, title: view.props?.title ?? "", body: view.body ?? "" }
	}
	try {
		const facts = await fetchE(`/kurji/kurji/${record}/facts`).then((r) => r.json())
		// the one check: the record's own probe row first, the mime second
		const truth = kind_of({ meta: { type: facts.mime, probe: { kind: facts.kind } } })
		// **a full-bleed thing is asked at the rung of the box it paints in**
		// (`docs/vidni.md` §3): a film's stage wears its own `ss=1` rung, a
		// picture the ladder's 2000 — a room is not a 170px gallery cell, and
		// handing a shown picture the facts door's own `POSTER_Q` is exactly
		// the soft, upscaled 500 the owner reported (2026-11-25). Everything
		// else keeps the facts door's key: a sound's cover is blurred behind the
		// room and its 500 rung is deliberate.
		const poster =
			truth === "video"
				? VIDEO_STAGE_Q
				: IMAGE_KINDS.includes(truth)
					? PICTURE_STAGE_Q
					: facts.poster
		return { kind: truth, title: facts.name ?? "", poster }
	} catch {
		// **the box has no such record** (§7.6): an HTTP refusal is a record that
		// will not play — `unknown`, the word `kind_of` already has for it — and
		// not the same fact as a record the box knows and this screen cannot draw
		// (a `document`: a sentence, and the music plays on, §4)
		return {
			kind: "unknown",
			error: "unknown",
			said: "The box doesn't know that record — nothing is drawn.",
		}
	}
}

/** One note's own view over chunk's socket (`chunks/{id}`: `props.title` and
 *  `body`, never a text to parse). `null` when the box refuses it, and a
 *  timeout so a reading screen is never stuck on a note that will not come. */
function note_of(id) {
	return new Promise((resolve) => {
		let done = false
		let stop = () => {}
		let timer = 0
		const finish = (view) => {
			if (done) return
			done = true
			clearTimeout(timer)
			stop()
			resolve(view)
		}
		const sub = db.subscribeTo(CHUNK.note(id), { init_with: undefined })
		stop = sub.subscribe((view) => {
			if (view !== undefined) finish(view)
		})
		timer = setTimeout(() => finish(null), 5000)
	})
}
