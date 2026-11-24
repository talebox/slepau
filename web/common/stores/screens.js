/**
 * **The screen's two rows, held** (`docs/vidni.md` §7.1) — the store that
 * reads a screen's `stage` echo, writes a hand's `cue` intent, and turns both
 * into what the stage draws and what a hand's strip says. The pure rules are
 * `apps/talebox/cue.js`; this file is the socket, the one sound and the box's
 * kind answer.
 *
 * **Two rows, one writer each.** The box holds `stage/{device}` — the screen's
 * echo `{at, session?, index, position, duration, playing}` — and
 * `cue/{device}` — a hand's intent `{at, from, verb, record?, kind?}`. They are
 * two maps on the box (`db/cue.rs::Cues`) and two subscriptions here: this
 * store never folds one onto the other, which is the bug §7.1 removes (a
 * fifteen-second `here` heartbeat used to overwrite the hand's "play X", so the
 * row stopped saying what was playing).
 *
 * **The screen echoes; the hand reads.** While the screen plays it writes its
 * stage every `STAGE_BEAT_MS` — the old `here`, now a row of its own — with the
 * element's *real* `position`, `duration` and `playing`, so a hand's clock is
 * the screen's clock and not a second guess. **The wire carries samples for
 * liveness; the page carries the clock**: the echo's `position` is the
 * element's reading at the row's own `at`, and a bar between echoes is
 * `session.js::bar_at`'s arithmetic, repainted on this page's own tick. So the
 * beat no longer has to be fast enough to look like a clock, only fast enough
 * to keep a screen in the picker (`STAGE_FRESH_MS`), and every actual change is
 * still written at once. A hand's `claim()` watches both rows: the cue for "who
 * has the screen", the stage for the live strip.
 *
 * **A screen plays through the shell's one sound** (§3): an audio is
 * `@stores/sound`'s element with the cover blurred behind it — the **bed** —
 * and a note is text, while a video is its own one element, full-bleed, wearing
 * its poster until frame one. **Nothing an element draws is fed bytes it cannot
 * draw** (§4): the cue's `kind` is only a hint, and the drawer is chosen from
 * the record's fetched answer through the one check (`utils/media.js::kind_of`).
 *
 * **Two channels since slice C** (§7.3): the record's own kind decides which —
 * music is the **bed** and everything else is a **presentation** over it. A
 * note or an image keeps the bed playing (the music does not stop because
 * somebody said something), a video pauses it and is resumed when it ends, and
 * the two rules that end a presentation live in `apps/talebox/stage.js`.
 */
import { get, readable, writable } from "svelte/store"
import { db } from "../../apps/chunk/store.js"
import { CHUNK } from "./resources/chunk.ts"
import { device$, pose$, turn as turn_pose } from "./pose.js"
import { kind_of, PICTURE_STAGE_Q, VIDEO_STAGE_Q } from "../utils/media.js"
import { fetchE } from "../utils/network.ts"
import { media_url } from "../utils/origin.js"
import {
	NOTE,
	STAGE_BEAT_MS,
	cast as make_cue,
	contested,
	fresh_rows,
	holder_of,
	home_of,
	obey_pose,
	obeyed,
	pending_of,
	request_of,
	row_of,
	shown_of,
	stale,
	stage_of,
	stage_row,
	want_of,
} from "../../apps/talebox/cue.js"
import {
	accept,
	bar_at,
	correction_of,
	drift_of,
	expect_of,
	expected_at,
	item_of,
	next_of,
	place_of,
	prev_of,
	queue_of,
	session_of,
} from "../../apps/talebox/session.js"
import {
	after_of,
	channel_of,
	clears_presentation,
	ERROR_MS,
	hold_of,
	IMAGE_KINDS,
	left_of,
	present_row,
} from "../../apps/talebox/stage.js"
import {
	forward,
	pause as sound_pause,
	play as sound_play,
	resume as sound_resume,
	seek as sound_seek,
	sound,
	stop as sound_stop,
} from "./sound.js"
import { remote$ } from "./bar.js"
import { attached$, route_music, take } from "./queue.js"

/** **The box's last answer to the picker's read** — every `stage` row it sent
 *  (`Chunk::Stages`), with the screen's `device` beside its echo. Freshness is
 *  judged above (`fresh_rows`), because the wire only pings this resource when
 *  the answer *changes*. */
const rows$ = db.subscribeTo(CHUNK.stages, { init_with: [] })

/** **How often the picker re-judges its list on this page's clock**, ms. The box
 *  pings `stage` only when the picker's answer *changes* (`db/cue.rs::StageWrite`),
 *  so a screen that merely went quiet sends nothing: the row ages out here,
 *  against `cue.js::up`'s `STAGE_FRESH_MS`, on a tick rather than a frame. */
const FRESH_TICK_MS = 5_000

/** **The screens that are up** — the hand's picker, off the box's `stage` rows
 *  (`Chunk::Stages`) with the ones whose `at` is outside `STAGE_FRESH_MS`
 *  dropped on *this* page's clock (`cue.js::fresh_rows`). Nothing else filters:
 *  "up" is the box's window, and the page keeps the same window so a picker
 *  left open still loses a screen that stopped echoing — the wire no longer
 *  sends a ping to age it out. Each row carries the screen's `device` beside
 *  its echo. */
export const screens$ = readable([], (set) => {
	let rows = []
	const push = () => set(fresh_rows(rows, Date.now()))
	const stop = rows$.subscribe((next) => {
		rows = Array.isArray(next) ? next : []
		push()
	})
	const beat = setInterval(push, FRESH_TICK_MS)
	return () => {
		clearInterval(beat)
		stop()
	}
})

/** Ask the box again for the screens that are up — a picker opening is exactly
 *  the moment a stale list would offer a screen that went away. */
export const refresh_screens = () => db.maybe_request_update(CHUNK.stages)

/** **The two channels the stage draws** (`docs/vidni.md` §7.3), as
 *  `cue.js::shown_of` and `stage.js` resolved them: `{bed, present}` — the bed
 *  is `{mode: "sound", item, session, index}` (the music and its cover) and
 *  `null` when nothing is playing, and the presentation is
 *  `{mode: "note" | "image" | "video" | "unknown", item, record, kind, at,
 *  until}` or `null`. `Vidni.svelte` draws them as two channels; the echo says
 *  the presentation as a field of its own (`stage.js::present_row`). */
export const showing$ = writable({ bed: null, present: null })

/** **The presentation video's own clock** — `{playing, position, duration}` of
 *  the one element the presentation channel draws a video in. It is *not* the
 *  bed's clock: while a video owns the screen the bed is paused, and a hand's
 *  strip reads the bed (`sound`), which is why this is a second store and not a
 *  second `sound`. */
export const present$ = writable({ playing: false, position: 0, duration: 0 })

/** The hand's view of a screen it cast to: `{device, row, stage, mine, taken}`
 *  — `row` is the cue (the hand's own line, and who holds it), `stage` is the
 *  screen's live echo, and `taken` is "another hand wrote an act after mine"
 *  (§7.4) — the sentence the first hand is owed, in the place it asked. */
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
 * kind — that the picker reads, and the cue is written from it when a screen
 * is pressed. `queue$`/`attached$` are the two other half-facts a hand holds
 * about what it might cast; this is the third, and it is the same kind of
 * fact.
 *
 * **Page-session, like both of those** (§7.2): nothing about it replicates, it
 * is not a wire field, and a reload loses it — a reloaded hand opens the
 * record's surface and presses again. **Cleared** by the press that uses it (a
 * nomination is an act, not a mode), by a different nomination (there is one),
 * and by the record's surface leaving (`Present.svelte`'s teardown drops only
 * its own). A screen dismissing the presentation does not clear it: it is
 * already spent by then.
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

/** The hand's acts, as opposed to a screen's own `refused` (a screen answering
 *  is not a hand taking the screen). C's two presentation verbs are acts too: a
 *  second hand presenting or dismissing takes the screen just as a `skip` does
 *  (§7.4) — and so are **D's** `pin` and `release`, which are a hand saying what
 *  the screen does when nobody is casting. */
const ACTS = ["load", "play", "pause", "skip", "stop", "seek", "present", "dismiss", "pin", "release"]

/**
 * **The hand is following a screen's session** (`docs/vidni.md` §7.2, §7.7 B)
 *  — the screen's echo as the hand's bar draws it: the name, the item's title
 *  and artist, the session's place, and the screen's own clock. `null` when the
 *  watched screen echoes no session, **or when the hand is detached**: a
 *  detached bar is the hand's own sound, and the screen is read through the
 *  quiet chip instead (§7.2's three states).
 *
 *  It lives in `@stores/bar` (with the one bar derivation the pills and the ear
 *  read) so a common component can draw the bar without importing chunk's
 *  socket store; this file owns writing it.
 */
export { remote$ }

/** The hand's expectation per screen, ms (`session.js::expect_of`), and when it
 *  last wrote a correction. */
const expect = {}
const last_seek = {}
/** The session this page last saw cast at each screen — from its own `load` or
 *  from the cue row it watched. */
const sessions = {}
/** How many corrections this page has written per screen — the lane reads it
 *  so "exactly one `seek`" is a number, not a claim. */
const corrected = {}

/** **The request in flight per screen** — the last act this page wrote that its
 *  echo has not answered yet (`cue.js::want_of`/`pending_of`). The bar draws the
 *  *echo* and this beside it as "sending…", so a person who tapped track 7 sees
 *  the screen's track 3, with the request visibly on its way — never the hand's
 *  own queue pretending to be the room (§7.2). It is a request, not state: the
 *  echo is the truth and clears it. */
const requests = {}
/** Each live `claim`'s repaint by device, so a tap shows its request on the
 *  next frame rather than after the write's round trip. */
const publishers = {}
/** **How often a claimed bar repaints between echoes**, ms — the page's own
 *  clock, never a wire cadence. One second is the strip's resolution (its
 *  words are `m:ss`), and the arithmetic (`session.js::bar_at`) is a
 *  multiplication, so a frame-per-second repaint costs nothing it did not
 *  already cost. */
const CLOCK_TICK_MS = 1_000

/** Set (or, with `null`, drop) the request in flight and repaint the bar now. */
function in_flight(device, want) {
	if (!device) return
	if (want) requests[device] = want
	else delete requests[device]
	publishers[device]?.()
}

/** My own last word per screen, ms — what "another hand took it" is later
 *  *than*. */
const mine_at = {}
/** Screens another hand has taken from this one, sticky. */
const taken = {}
/** **The home each screen is on** (§7.5), as this page last read it — off the
 *  cue row's `home` or off the screen's own echo. It rides every later act the
 *  same way the session does: one row is LWW, and a `pause` that left the home
 *  off would erase the pin from the box's row. */
const homes = {}

/**
 * **Who holds each screen a picker lists** (`docs/vidni.md` §7.4) — the `cue`
 * row's author per device, `""` when the hold has expired ([`AUTHORITY_MS`]) or
 * nobody has written one. A hand choosing a screen needs to know whether it is
 * taking a free screen or taking one from somebody, and the box's `stage` list
 * carries no author (§7.1: the screen writes it), so this reads one cue row per
 * screen while the picker is open — a handful, on demand.
 */
export const holders$ = writable({})
const holder_subs = new Map()

/**
 * **Watch the cue rows of the screens a picker is showing** — the list's own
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
			holders$.update((all) => {
				const next = { ...all }
				delete next[device]
				return next
			})
		}
	for (const device of want) {
		if (holder_subs.has(device)) continue
		const sub = db.subscribeTo(CHUNK.cue(device), { init_with: undefined })
		const stop = sub.subscribe((raw) => {
			const holder = holder_of(raw)
			const from = holder?.live ? holder.from : ""
			holders$.update((all) => (all[device] === from ? all : { ...all, [device]: from }))
		})
		holder_subs.set(device, stop)
	}
	if (!want.size) holders$.set({})
}

/** This device's name, or `""` before the boot settled it. */
export const me = () => get(device$)

/** Put one row on a screen's `cue/{device}`. The box answers with the row that
 *  stands (its own LWW fold), which lands on every subscribed row store and
 *  comes back through `claim`. */
function put(device, row, on_row, on_err) {
	if (!device) return on_err?.(new Error("This device has no name to send from yet."))
	db.send(
		{ resource: CHUNK.cue(device), value: JSON.stringify(row) },
		(v) => on_row?.(row_of(v)),
		(why) => on_err?.(new Error(String(why))),
	)
}

/** Put the screen's echo on its own `stage/{device}`. Fire-and-forget: it is a
 *  heartbeat, and the next beat is the retry. */
function put_stage(device, row) {
	if (!device) return
	db.send({ resource: CHUNK.stage(device), value: JSON.stringify(row) })
}

/**
 * **A hand casts** (`docs/vidni.md` §2, §7.1, §7.2): write the cue and hand back
 * the row that now stands. `verb` is one of `cue.js::VERBS`; a `play` carries
 * the record and the kind the hand believed (a hint the screen gates, never an
 * instruction), and a `load` carries the whole session.
 *
 * **Every transport action follows a cast** (§7.2): the hand writes an intent
 * and re-anchors its expectation of where the screen is, so the echo can be
 * judged (and corrected, if it drifts).
 *
 * **A music cast is an attachment** (§7.2): the hand's bar becomes the screen's
 * and its own element goes quiet — there is no second player to mirror. A
 * `stop` is the screen going home, so the hand lets go with it.
 */
export function cast(device, verb, { record = "", kind = "", session = null, position = null, name = "", present = "", pose = "", home = null } = {}) {
	const my = me()
	const extra = {}
	const known = sessions[device]
	if (session) extra.session = session
	if (position != null) extra.position = position
	if (name) extra.name = name
	if (present) extra.present = present
	// §7.10's word the device should become (`pose`)
	if (pose) extra.pose = pose
	// **D's home** (§7.5): a `pin` says what the screen's home is; every later act
	// restates it, for the reason the session is restated below — one row is LWW,
	// and a row that left the home off would un-pin the screen on the box
	if (home != null) extra.home = home
	else if (verb !== "pin" && homes[device] != null) extra.home = homes[device]
	// **A later intent keeps the session on the row** (§7.2): one row is LWW,
	// so a `pause` — or C's `present`/`dismiss` — that left the session off would
	// erase what is playing from the box, and a hand that joins later would see
	// nothing. A single-record `play` is the exception: it ends the session, so
	// no session rides it, and a `stop` forgets one.
	const keeps = ["pause", "skip", "seek", "name", "present", "dismiss"]
	if (known && (keeps.includes(verb) || (verb === "play" && !record))) extra.session = known
	const row = make_cue(verb, { record, kind, from: my, ...extra })
	mine_at[device] = row.at
	// the home in force, from the moment it is asked for — a row the hand writes
	// next restates it before any echo has had time to answer
	if (extra.home != null) homes[device] = extra.home
	// the hand's expectation, anchored by the intent it just wrote
	if (verb === "load" && session) {
		sessions[device] = session
		expect[device] = expect_of({
			session: session.id,
			index: session.index,
			position: 0,
			at: row.at,
			playing: true,
		})
	} else if (verb === "seek") {
		const prev = expect[device]
		if (prev) expect[device] = { ...prev, position: Number(position) || 0, at: row.at }
	} else if (verb === "pause" || verb === "play") {
		const prev = expect[device]
		if (prev) {
			const playing = verb === "play"
			expect[device] = {
				...prev,
				position: expected_at(prev, row.at),
				at: row.at,
				playing,
			}
		}
	} else if (verb === "skip") {
		// the hand's own belief of where the screen is — the session it holds on
		// the item it last saw, not the item it was cast on (§7.2)
		const prev = expect[device]
		const next = next_of(prev ? { ...sessions[device], index: prev.index } : sessions[device])
		if (prev && next) expect[device] = { ...prev, index: next.index, position: 0, at: row.at }
	} else if (verb === "stop" || verb === "release" || verb === "pin") {
		// the screen is going to a home rather than following an item (§7.5):
		// this hand has no place to correct it to, and the next `load` starts
		// the expectation afresh
		delete expect[device]
		delete corrected[device]
		delete sessions[device]
	}
	// **The request, so the bar can say it is in flight** (§7.2): a tap is a
	// *request* until an echo reflects it. A `load` names the session and its
	// item, a `skip` the next one the hand expects, `play`/`pause` the wish. It
	// is recorded before the write and repainted at once, so a slow socket shows
	// "sending…" while the write is out — not only after the round trip.
	const want = want_of(verb, {
		at: row.at,
		from: my,
		session: verb === "load" ? session?.id ?? "" : sessions[device]?.id ?? "",
		index: verb === "load" ? Number(session?.index) || 0 : expect[device]?.index ?? 0,
		position: Number(position) || 0,
		name,
		home: home ?? homes[device] ?? null,
		title:
			verb === "load"
				? String(session?.items?.[Number(session.index) || 0]?.title ?? "")
				: String(sessions[device]?.items?.[expect[device]?.index ?? 0]?.title ?? ""),
	})
	if (want) in_flight(device, want)
	// **Casting moves the sound, and an attached hand is a remote** (§7.2): its
	// own element is paused and the bar becomes the screen's bar. There is no
	// mirror — starting music in the palm while attached is a `load` instead.
	if (verb === "load" || (verb === "play" && record)) {
		if (device) attached$.set(device)
		sound_pause()
	} else if (verb === "stop") {
		// the screen going home is this hand letting go of it
		attached$.set(null)
	}
	return new Promise((resolve, reject) => put(device, row, resolve, reject)).catch((why) => {
		// a write the box refused is not in flight — the panel says why
		if (requests[device]?.at === row.at) in_flight(device, null)
		throw why
	})
}

/**
 * **Attach the hand's bar to a screen** (§7.2) — one press: the bar becomes the
 * screen's and the hand's own element goes quiet. Its own music is not lost,
 * only paused; detaching hands the bar back to it.
 */
export function attach(device) {
	if (!device) return
	attached$.set(device)
	sound_pause()
}

/**
 * **Detach** (§7.2) — one press, and only ever explicit: the hand's bar is its
 * own sound again, and the screen keeps playing what it was. Nothing is
 * written to the wire: attachment is the hand's own state, and the screen is
 * read through the quiet chip instead.
 */
export function detach() {
	attached$.set(null)
}

/**
 * **Take it with me** (§7.2) — detaching's useful sibling: the hand adopts the
 * session at the echo's position and carries on locally, and the screen goes
 * back to its home.
 *
 * The position is the hand's **expectation now**, not the echo's raw second: an
 * echo is up to a beat old, and one two seconds behind would hand the music back
 * two seconds behind itself. The expectation is the echo anchored at its own
 * `at` (`session.js::expected_at`), so the take lands where the screen actually
 * is. `@stores/queue::take` sends the `stop`; D replaces it with
 * `release`/home.
 */
export async function take_with_me() {
	const held = get(claimed$)
	const session = held?.session
	if (!session) return false
	const index = Number(held.stage?.index) || 0
	const queue = queue_of({ ...session, index })
	if (!queue) return false
	const position = held.expect
		? expected_at(held.expect, Date.now())
		: Number(held.stage?.position) || 0
	return take(queue, position)
}

// **The queue's road to a screen** (§7.2): `@stores/queue` owns the hand's
// music start and this store owns the cue, so the queue is handed one cast at
// boot — a `load` of the queue as the wire's session, or the transport intent
// (`skip`) that follows. A refused write leaves the hand's own sound alone; the
// screen's echo says the rest.
route_music((device, verb, queue) =>
	cast(device, verb, queue ? { session: session_of(queue) } : {}).catch(() => {}),
)

/**
 * **Watch the screen a hand cast to**: its cue is the hand's line ("playing on
 * …") and the witness of a supersede, and its stage is the live echo the strip
 * draws (`{name, clock, playing}`, and the session's place and title).
 *
 * **The drift correction rides here** (§7.2): every echo is compared with the
 * hand's expectation, and one `seek` is written when the two are past
 * `DRIFT_S` — no faster than `DRIFT_MIN_MS` apart, so a buffering screen cannot
 * cause a storm. The counter is exported for the lane.
 *
 * **And the bar's clock rides here too** (§7.1): `publish` reads the echo as a
 * *sample* (`session.js::bar_at`) and `CLOCK_TICK_MS` repaints it between
 * echoes — the wire carries liveness, this page carries the clock. Returns the
 * release, which clears the tick with the subscriptions.
 */
export function claim(device) {
	if (!device) return () => {}
	let cue_row = null
	let echo = null
	const publish = () => {
		// **The page's clock, from the echo's sample** (`docs/vidni.md` §7.1): the
		// row says where the element was at its own `at`; the bar between echoes is
		// this page's arithmetic, so the wire's cadence is liveness, not a clock.
		const now = Date.now()
		// **The request in flight, or nothing** (§7.2): an echo that reflects it —
		// or one *newer* than it that does not — has answered it, and the request
		// is dropped here so the bar draws the echo alone. An echo older than the
		// request is not evidence either way and leaves it standing.
		const want = pending_of(requests[device], echo)
		if (requests[device] && !want) delete requests[device]
		// the session this hand knows for this screen: the row's own (a `load`)
		// or the memory of the last one a row carried — and only when the echo
		// still names it (another hand's load is not this hand's to label)
		const known = sessions[device]
		const shown_session = known && echo?.session && known.id === echo.session ? known : null
		claimed$.set({
			device,
			row: cue_row,
			stage: echo,
			mine: cue_row?.from === me(),
			taken: !!taken[device],
			// **who holds the screen** (§7.4): the cue row's author, while its hold
			// is live. A stale hold is nobody's, so a second hand sees nothing to
			// fight — it is offered the screen like any other
			held_by: cue_row && cue_row.from !== me() && holder_of(cue_row)?.live ? cue_row.from : "",
			drift: drift_of(expect[device], echo),
			expect: expect[device] ?? null,
			session: shown_session,
			corrections: corrected[device] ?? 0,
			pending: want,
		})
		// **Attached means the bar is the screen's, even before an echo names a
		// session** (§7.2): a hand that cast to a screen still at its gear must
		// show the screen's nothing — never fall back to its own queue, which is
		// only the request it just sent.
		if (get(attached$) === device) {
			const item = shown_session && echo ? item_of(shown_session, echo.index) : null
			// **A bare bed still has a body** (the owner's report, *“Rilti's player
			// still don't show cover for cast music”*): a single record cast to the
			// screen has no session and so no item — but the echo names the record
			// it is holding, and the hand's bar wears that id exactly as it wears a
			// record streamed on this device. A title is deliberately empty when
			// there is no item: the name is the facts door's (`@stores/facts`), not
			// the screen's name standing in for one.
			const bare = !item && echo?.record ? String(echo.record) : ""
			remote$.set({
				device,
				name: echo?.name || device,
				session: echo?.session ?? "",
				index: echo?.index ?? 0,
				title: String(item?.title ?? ""),
				artist: String(item?.artist ?? ""),
				place: shown_session ? place_of({ ...shown_session, index: echo.index }) : "",
				of: shown_session?.items?.length ?? 0,
				position: bar_at(expect[device], echo, now),
				duration: echo?.duration ?? 0,
				playing: !!echo?.playing,
				// **the sample's own anchor**, so a surface that needs it reconstructs
				// the clock from the same arithmetic (`session.js::expected_at`)
				// instead of re-inventing it — `@comps/Serration`'s `position_at` only
				// smooths between paints now.
				at: echo?.at ?? 0,
				pending: want,
				// **the item's own id (the pill's wave and the facts ask) and what is
				// up over the bed (§7.3) — a presented record is what the bar names.
				// With no item, the echo's own record is the bed's id, and its kind
				// is what its picture rung is asked by.
				id: String(item?.id ?? bare),
				kind: String(item?.kind || echo?.kind || ""),
				present: echo?.present ?? null,
				// **where a released screen lands, and why nothing played** (§7.5,
				// §7.6): the echo's own `home` and `error`, so the card says them off
				// the same derivation the slot draws (§7.13)
				home: echo?.home ?? "gear",
				error: echo?.error ?? "",
			})
		} else remote$.set(null)
	}
	const follow = () => {
		const want = expect[device]
		if (!want || !echo) return
		const at = Date.now()
		const fix = correction_of(want, echo, { last: last_seek[device] ?? 0, now: at })
		if (fix) {
			last_seek[device] = at
			corrected[device] = (corrected[device] ?? 0) + 1
			expect[device] = expect_of({
				session: want.session,
				index: want.index,
				position: fix.position,
				at,
				playing: want.playing,
			})
			if (get(attached$) === device) sound_seek(fix.position)
			// the correction rides the row too: one row is LWW, and a seek that
			// left the session off would erase what the screen is playing
			const known = sessions[device]
			put(
				device,
				make_cue("seek", {
					from: me(),
					position: fix.position,
					at,
					...(known ? { session: known } : {}),
				}),
				null,
				null,
			)
		} else {
			expect[device] = accept(want, echo)
		}
	}
	const cue_sub = db.subscribeTo(CHUNK.cue(device), { init_with: undefined })
	const stop_cue = cue_sub.subscribe((raw) => {
		const row = row_of(raw)
		if (!row) return
		cue_row = row
		if (row.session?.items) sessions[device] = row.session
		if (row.home != null) homes[device] = row.home
		const my = me()
		const mine = !!my && row.from === my
		if (mine) {
			mine_at[device] = Math.max(mine_at[device] ?? 0, row.at)
			taken[device] = false
		} else if (ACTS.includes(row.verb) && row.at > (mine_at[device] ?? 0)) {
			// **a lost screen is only news while the hold is live** (§7.4): authority
			// expires `AUTHORITY_MS` after a hand's last intent, and a hand that has
			// said nothing since is not owed a fight — it is simply not driving the
			// room, and the screen is taken without a word
			taken[device] = contested({ at: mine_at[device] }, Date.now())
			// the screen is another hand's now: this hand stops pretending it is
			// here, and its own bar is its own again — the subscription below
			// republishes, so `remote$` goes null with it
			attached$.set(null)
		}
		publish()
	})
	const stage_sub = db.subscribeTo(CHUNK.stage(device), { init_with: undefined })
	const stop_stage = stage_sub.subscribe((raw) => {
		const row = stage_of(raw)
		if (!row) return
		echo = row
		// the screen's own echo is where its home is written down (§7.5), so a hand
		// that joins a pinned screen restates the pin on its next act
		if (row.home != null) homes[device] = row.home
		follow()
		publish()
	})
	// **Attach/detach is the bar's, and this claim draws it** (§7.2): a press
	// changes which bar the hand has without a row moving, so the echo is
	// republished rather than waited for.
	const stop_attached = attached$.subscribe(() => publish())
	// **A tap paints its request now** (§7.2): the row's round trip must not be
	// what puts "sending…" on the bar — a slow or sleeping screen is exactly
	// when a person needs to see the request went out.
	publishers[device] = publish
	// **A bar ticks between echoes, on this page** (§7.1): the wire's `position`
	// is a sample, and a strip that only moved when a row landed would be as
	// stale as the beat is slow. No frame is sent, and the tick is cleared with
	// the claim.
	const tick = setInterval(() => {
		if (expect[device]?.playing || echo?.playing) publish()
	}, CLOCK_TICK_MS)
	// **Coming back asks for the echo again** (`docs/vidni.md` §6): a hidden
	// page can miss a ping; the row is state, so a re-read is the repair — and
	// it executes nothing. The `cue` row is deliberately *not* re-read here: a
	// redelivered intent is never a second act (`cue.js::obeyed`), and the
	// screen's own socket heals its cue on a reconnect anyway.
	const reread = () => {
		if (globalThis.document?.hidden) return
		db.maybe_request_update(CHUNK.stage(device))
	}
	globalThis.document?.addEventListener?.("visibilitychange", reread)
	globalThis.addEventListener?.("focus", reread)
	return () => {
		clearInterval(tick)
		stop_cue()
		stop_stage()
		stop_attached()
		globalThis.document?.removeEventListener?.("visibilitychange", reread)
		globalThis.removeEventListener?.("focus", reread)
		if (publishers[device] === publish) delete publishers[device]
		claimed$.set(null)
		remote$.set(null)
	}
}

// ── the screen's own half ────────────────────────────────────────────────
/** The last echo written, so a slow beat writes once per window and a change
 *  is never held back by one. */
let last_echo = { key: "", at: 0 }
/** The last cue this screen **obeyed**, by `(at, from)` — see [`act`]. */
let obeyed_at = { at: 0, from: "" }
/** A row's `at` already refused, so one bad cue is answered once. */
let refused_at = 0
/** **Why nothing plays** (§7.6): one word of `cue.js::ERRORS` (`media` — the
 *  element refused the bytes; `unknown` — the box has no such record), written
 *  onto the echo by its one writer and cleared by the next thing that plays. A
 *  refusal's name, never a stack: it is what a hand's strip draws. */
let stage_error = ""
/** The beat before a refusal's room fades home (§7.6, [`ERROR_MS`]). */
let error_timer = 0
/** The `sound` store's last refusal, by identity — one element's error object is
 *  news once, and a store that churns a position cannot re-report it. */
let last_sound_error = null
/** §7.6's quiet word: a stale cue and a refusal are said where a person with a
 *  console open can read them, and nowhere the wire has to carry them. */
const debug = (...said) => console.debug?.("[vidni]", ...said)
/** The play being resolved; a later row cancels an earlier fetch's answer. */
let generation = 0
let release = null
/** **The session this screen is playing** (§7.2): the whole wire session a
 *  `load` adopted, and which of its items is on — the bed's place, and a reel's
 *  too (§7.3). `null` when the screen is on a single record (A's act). */
let playing_session = null
/** **The two channels** (§7.3), as the stage draws them: the bed is the music
 *  (and the cover), the presentation is a note, an image or a video over it.
 *  `showing$` is this object, so `Vidni.svelte` and the echo read one thing. */
let stage = { bed: null, present: null }
/** The name a hand gave this screen (§7.4) — copied onto the stage row by its
 *  one writer. Empty until a hand names it, and re-read from this screen's own
 *  last echo at boot ([`boot_read`]): a name a hand gave outlives the page it was
 *  given on. The strip then says the device id. */
let screen_name = ""
/** **The screen's home** (§7.5): the gear, or a pin — `{record, kind, title}` or
 *  `{session}`, as `cue.js::home_of` reads it. A hand's `pin` sets it, it rides
 *  the cue row the way the session does, and this screen's own echo carries it,
 *  which is how it survives a reload. */
let home = "gear"
/** Has a cue (or a pin) told this page what the home is? The boot read of our own
 *  last echo must not undo what a hand has just said. */
let home_known = false
/** **Is the home what the screen is drawing?** — the flag §7.5's one difference
 *  hangs on: a pinned picture has no hold and a pinned reel loops, while a
 *  cast is held by nothing (its picture included) and its reel stops at its
 *  end. A cast sets it false; [`draw_home`] sets it true. */
let on_home = false
/** The clock of this page's **first** echo: a row older than it, found on our own
 *  `stage` resource, is a page before this one (§7.4's boot read). */
let booted_at = 0
/** One advance at a time, so a track's end is one skip. */
let advancing = false
/** Was the bed playing when a video took the screen? It is resumed at the
 *  video's end only when the video is what paused it (§7.3). */
let bed_was_playing = false
/** **The reel's own clock** (§7.3): the presentation ends by itself and the
 *  next item of the slideshow takes its place. It is only ever armed for a
 *  **reel** — a cast has no clock at all, for any kind (a photograph included),
 *  and a pin has none either. The bed's clock never moved. */
let reel_timer = 0
/** **A presented note, kept live** (`docs/vidni.md` §7.12): its `chunks/{id}`
 *  subscription, its debounce, and the record it belongs to — so a note edited
 *  while it is on the wall changes on the wall. */
let note_live = { record: "", stop: null, timer: 0 }
/** **The presentation video's one element** (§7.3, §4): a video is drawn on its
 *  own channel with the video's own transport, so it is not the bed's element —
 *  and it is still one element, born once and never per cast. */
let picture_el = null
let picture_roost = null

/**
 * **Watch this device's own cue** — the one subscription a screen and a hand
 * both hold (a hand still listens, because *it* is the device that refuses a
 * row it cannot obey, §2) — and beat the screen's own stage. Called once by the
 * shell; returns the release so a destroyed shell leaves nothing behind.
 *
 * **A change is echoed at once** (§7.2): the sound's `playing` flip is the one
 * thing an intent (a pause, a resume) changes without a new layer, and a hand's
 * strip must not wait up to fifteen idle seconds to read it.
 */
export function watch() {
	if (release) return release
	const device = me()
	if (!device) return () => {}
	const sub = db.subscribeTo(CHUNK.cue(device), { init_with: undefined })
	const stop = sub.subscribe((raw) => act(raw))
	let was_playing = null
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
		if (was_playing === null) {
			was_playing = s.playing
			return
		}
		if (s.playing !== was_playing) {
			was_playing = s.playing
			echo(stage, true)
		}
		advance_at_the_end(s)
	})
	// the screen says it is up at once — a picker opened a second later must
	// already offer it, not two seconds later
	//
	// **and it reads what it was first** (§7.4, §7.5): the name a hand gave it and
	// the home it was pinned to live on its own last `stage` row, and this page has
	// just forgotten both. The read is subscribed *before* the first echo and the
	// two ride one socket in order, so the box answers with the row it held and
	// this page's own row — newer — cannot be mistaken for the page before it
	// ([`booted_at`]). The echo cannot wait for the answer: a screen that has not
	// said it is up yet is a screen a picker does not offer, so the read **re-says**
	// the row the moment it settles.
	boot_read(device, () => {
		// **a pinned screen comes back on its pin** (§7.5): with nothing cast and no
		// cue obeyed yet, the home is what this page has — a fridge that rebooted
		// shows its list, not a gear
		if (!obeyed_at.at && home_of(home) !== "gear") draw_home()
		else echo(stage, true)
	})
	echo(stage, true)
	// **One beat** — a playing screen and an idle one echo alike, every
	// `STAGE_BEAT_MS` (15 s): the row is a *sample*, and a hand's bar carries its
	// own clock between samples (`bar_at`), so the beat's one job is to keep a
	// screen provably up (`STAGE_FRESH_MS`). **The tick is a clock, never the
	// sync** (§6): every change writes its own row at once, so a throttled tick
	// costs a hand a stale *sample*, never a stale item — and the event below
	// repairs even that.
	const beat = setInterval(() => echo(stage), STAGE_BEAT_MS)
	// **Coming back says where the screen really is** (`docs/vidni.md` §6): a
	// hidden page's tick is throttled and its element may have been paused by
	// the OS, so the row a hand last read can be minutes old. Writing the echo
	// again on the visible edge is a *refresh* — it obeys nothing (`act` guards
	// execution) and it cannot replay a command: it only tells hands the truth
	// that already stands.
	const refresh = () => {
		if (globalThis.document?.hidden) return
		if (get(pose$) !== "screen") return
		echo(stage, true)
	}
	globalThis.document?.addEventListener?.("visibilitychange", refresh)
	globalThis.addEventListener?.("focus", refresh)
	release = () => {
		stop()
		stop_sound()
		clearInterval(beat)
		globalThis.document?.removeEventListener?.("visibilitychange", refresh)
		globalThis.removeEventListener?.("focus", refresh)
		clearTimeout(reel_timer)
		reel_timer = 0
		stop_note()
		clearTimeout(error_timer)
		error_timer = 0
		release = null
	}
	return release
}

/**
 * **A screen's name survives its own reload** (`docs/vidni.md` §7.4). The name is
 * a hand's `name` intent, and the `stage` row is written by the screen alone — so
 * a page that reloads has forgotten it and re-echoes nameless, and the picker
 * falls back to the device id: a fridge tablet that reboots is nameless until
 * somebody renames it.
 *
 * The honest answer is that the screen **re-reads its own last `stage` row once,
 * at boot**, and keeps what it finds: the box already holds that row
 * (`db/cue.rs::Cues`), the name on it was a **hand's** (this screen is not naming
 * itself), and its freshness window is `STAGE_FRESH_MS` — far longer than a
 * reboot, which is the case this is for. The same read brings the **home** back
 * (§7.5), for the same reason and one more: a rebooting screen must come back
 * *pinned to its list*, not to a blank gear.
 *
 * Two guards, and they are the whole difficulty. Only a row **older than this
 * page's first echo** counts ([`booted_at`]): anything newer is this page talking
 * to itself, and a page may not adopt its own blank echo as the truth about the
 * page before it — which is also why the first echo waits for this read (`ready`)
 * instead of racing it. And a home a cue has already named this session wins
 * ([`home_known`]): a hand's word is newer than a boot's memory.
 */
function boot_read(device, ready = () => {}) {
	let done = false
	let timer = 0
	let stop = null
	const finish = () => {
		if (done) return
		done = true
		clearTimeout(timer)
		stop?.()
		ready()
	}
	const sub = db.subscribeTo(CHUNK.stage(device), { init_with: undefined })
	stop = sub.subscribe((raw) => {
		if (done) return
		const row = stage_of(raw)
		if (!row) return
		if (booted_at && row.at >= booted_at) return finish()
		if (!screen_name && row.name) screen_name = row.name
		if (!home_known) home = row.home
		finish()
	})
	// a screen with no box at boot waits for nothing: it is a screen nobody has
	// named yet, which is the truth it can tell — and the beat echoes anyway
	timer = setTimeout(finish, 2_000)}

/** One cue row, obeyed. A screen plays it; a hand answers `refused`.
 *
 * **An intent is executed at most once** (`docs/vidni.md` §7.2): the screen
 * remembers the `(at, from)` of the last row it *obeyed*, and a redelivered row
 * — a resubscribed read, a focus/visibility re-read, a reconnecting socket, a
 * duplicate ping — is state, never a second act. Without this, coming back to a
 * window replayed the last `skip` (`cue.js::obeyed`). */
async function act(raw) {
	const row = row_of(raw)
	if (!row) return
	// **A device never owes itself a reply** (2026-11-25: the owner's socket log,
	// 8 351 frames in a minute on `cue/<device>`, writes and pings every ~20 ms).
	// `watch()` subscribes to **this device's own cue row**, and `refuse` writes a
	// hand's `refused` answer *to that same row* (`from: me`) — so a hand that
	// heard one cue it could not obey read its own answer, refused that, and went
	// round at network speed: the box pinged the write, the write was the ping.
	// A row this device wrote is its own act, never a cue addressed to it, and a
	// `refused` row is an answer wherever it comes from — refusing an answer is
	// how the loop began, so neither is obeyed. (A screen's answers ride
	// `stage/{device}`, so this can never hide a real cast for a screen.)
	if (row.from && row.from === me()) return
	if (row.verb === "refused") return
	const request = request_of(row)
	if (request.action === "none") return
	if (obeyed(obeyed_at, row)) return
	// **A cue older than two minutes is not a cue** (§7.6) — and the judge is
	// here, at obey-time, because this is the only moment an act happens and the
	// only end that can tell a redelivered row from a fresh one (§7.2.1). A
	// screen that wakes goes to its **home** rather than starting a ten-minute-old
	// video to an empty room: the row is ignored (nothing is written to it — the
	// cue row is a hand's, and this screen's answer to "too old" is silence, not a
	// `refused`), and a page that has obeyed nothing yet draws the home it is
	// supposed to be on. A page that *has* obeyed something does nothing at all,
	// so an old row can never take down a cast that is running now.
	if (stale(row)) {
		debug(`a cue from ${row.from} is ${Date.now() - row.at} ms old — not obeyed (§7.6)`)
		if (!obeyed_at.at) await to_home()
		return
	}
	// **§7.10's way out, heard from a hand**: a `pose` cue is the device's own
	// word to write — the hand only asks and the pose never stops being this
	// device's truth. Only a screen has a pose to leave, and a hand that hears
	// the same remembered row on its next boot is already there: it says
	// nothing (a refusal is for a row it could not obey, not for one already
	// true). It sits **under** the execute-once guard like every other act: a
	// redelivered pose is state, not a second turn (§7.2.1).
	if (request.action === "pose") {
		if (get(pose$) !== "screen") return
		const word = await obey_pose(row, turn_pose)
		// **A pose is applied at a load** (§1): the app settles the answer in
		// `device.json`, the browser keeps the word in `localStorage`, and both
		// shells mount their half at boot — so the device's way back into the
		// hand's shell is the load itself.
		if (word && typeof location !== "undefined" && location.reload) location.reload()
		return
	}
	if (get(pose$) !== "screen") return refuse(row, true)
	// **the next thing that plays clears the word** (§7.6): an `error` is about the
	// last record a hand asked for, and a fresh ask that plays is a new answer — a
	// `stop`, a `release` or a `pin` leaves it, because the sentence is *why* the
	// room went home and the hand is owed it until it asks again
	if (["play", "present", "load"].includes(request.action)) stage_error = ""
	// marked *before* the await: a redelivery while a `load` is being fetched is
	// the same act, not a second one
	obeyed_at = { at: row.at, from: row.from }
	// **the home rides the row** (§7.5): a `pin` says what it is, and every later
	// act restates it — so the screen adopts what the row says *before* it obeys
	// what the row asks, and a `release` already knows where it is going
	if (row.home != null) {
		home = home_of(row.home)
		home_known = true
	}
	switch (request.action) {
		case "pause":
			sound_pause()
			return
		case "resume":
			await sound_resume()
			return
		case "skip":
			// §7.9's answered question: a session's next item — the bed's, and a
			// reel's presentation too; a screen with no session keeps the phone's
			// own step (±10 s)
			return skip()
		case "stop":
		// **`stop`, `pin` and `release` are one landing** (§7.5, §7.6): whatever was
		// cast comes off the screen and the **home** is drawn — the pin a hand set,
		// or the gear. `stop` is "nothing is left on a screen nobody asked for"; a
		// `pin` is a hand saying what the home is (and taking the screen with it); a
		// `release` is a hand putting the screen back on the home it has
		case "pin":
		case "release":
			return to_home()
		case "seek":
			sound_seek(request.position)
			echo(stage, true)
			return
		case "name":
			// §7.4's first half: a hand names the screen, and the row's one
			// writer (the screen) carries the name in its echo
			screen_name = request.name
			echo(stage, true)
			return
		case "load":
			return adopt(request.session)
		// **C's two verbs** (§7.3): a presentation over the bed, and the hand
		// taking it down
		case "present":
			return present_cue(row, request)
		case "dismiss":
			end_presentation("dismissed")
			return
		default:
			break
	}
	// a single record: A's act, with the record's own kind deciding the channel
	await play_record(request.record, request.kind)
}

/** **C's `present`, obeyed** (§7.3): a note, an image or a video over the bed,
 *  which keeps playing. A hand that names a *bed* record is answered `refused`
 *  rather than starting a second sound — there is one element for music, and
 *  the bed owns it. **The lifetime is a cast's**: what a hand pressed stays
 *  until it is replaced or dismissed, whatever kind it is — a session playing
 *  under it does not lend it a reel's clock (§7.3). */
async function present_cue(row, request) {
	const answer = await present_record(request.record, request.kind)
	if (answer === "bed") refuse(row)
}

/** **A presented note is live** (§7.12): while a note is on the wall, its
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
			const present = stage.present
			if (!present || present.mode !== "note" || present.record !== note_live.record) return
			const item = {
				...present.item,
				title: String(view.props?.title ?? ""),
				body: String(view.body ?? ""),
			}
			stage = { ...stage, present: { ...present, item } }
			publish_stage()
		}, 120)
	})
}

/** Stop watching the presented note — a new presentation, or none. */
function stop_note() {
	clearTimeout(note_live.timer)
	note_live.timer = 0
	note_live.stop?.()
	note_live.stop = null
	note_live.record = ""
}

/** **The presentation video's element**, born on first use and never a second.
 *  `playsInline`, because a phone must not take it into its own player, and
 *  `data-vidni-video`, which is how the pixel lane and the stylesheet find the
 *  one that is drawn. Its events keep [`present$`] — the video's own clock,
 *  which is what the video's transport draws and **not** the bed's. */
function picture_element() {
	if (picture_el) return picture_el
	const el = document.createElement("video")
	el.playsInline = true
	el.setAttribute("playsinline", "")
	el.setAttribute("webkit-playsinline", "")
	el.setAttribute("data-vidni-video", "")
	el.preload = "auto"
	el.className = "present"
	el.addEventListener("play", () => present$.set({ ...get(present$), playing: true }))
	el.addEventListener("pause", () =>
		present$.set({ ...get(present$), playing: false, position: el.currentTime }),
	)
	el.addEventListener("ended", () => {
		present$.set({ ...get(present$), playing: false, position: el.duration || 0 })
		// **a video that plays out ends the presentation** (§7.3), and the bed
		// comes back where the video paused it
		end_presentation("ended")
	})
	el.addEventListener("timeupdate", () =>
		present$.set({
			...get(present$),
			position: el.currentTime,
			duration: Number.isFinite(el.duration) ? el.duration : 0,
		}),
	)
	// **the video's bytes will not play** (§7.6): the element's own refusal is the
	// echo's `media`, and the room fades home after the beat. Only while a video is
	// what is up: `end_presentation` empties the element with `removeAttribute` and
	// a `load()` nobody asked for must not read as a refusal
	el.addEventListener("error", () => {
		if (!stage.present || stage.present.mode !== "video") return
		if (stage_error === "media") return
		failed_element(el.error)
	})
	// The element outlives one presentation, so it must not be paused by being
	// out of the document between two of them (`@stores/sound`'s roost, for the
	// same reason: a detached element is a paused one).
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

/** Put the presentation video into a view's box (`Vidni.svelte`'s `use:`) and
 *  answer it. Moving a playing element between hosts does not pause it. */
export function adopt_picture(node) {
	const el = picture_element()
	if (node && el.parentNode !== node) node.appendChild(el)
	return el
}

/** Take it back out of a view's box without ending the presentation: it goes to
 *  the roost, never out of the document. */
export function release_picture(node) {
	if (!picture_el) return
	if (node && picture_el.parentNode === node) picture_roost?.appendChild(picture_el)
}

/** **The presentation video's own transport** (§7.3: "a video's own transport is
 *  the video's") — the room's three controls press this while one owns the
 *  screen, and the bed's element is not touched. */
export function present_toggle() {
	if (!picture_el) return
	if (picture_el.paused) picture_el.play?.().catch(() => {})
	else picture_el.pause()
}

export function present_step(seconds = 10) {
	if (!picture_el) return
	const top = Number.isFinite(picture_el.duration) ? picture_el.duration : 0
	const to = Math.max(0, picture_el.currentTime + (Number(seconds) || 0))
	picture_el.currentTime = top > 0 ? Math.min(to, top) : to
}

/** Set the bed half of the stage and publish it — the cover's layer. */
function set_bed(bed) {
	stage = { ...stage, bed }
	publish_stage()
}

/**
 * **Publish the stage, with the one fact a room's buttons need about it**
 * (`docs/vidni.md` §7.9): is the bed on a **session** — an album, a playlist, a
 * reel — or a single record? The room's two skips mean the session's items when
 * it is, and the only two things left when it is not (+10 s, the start), so the
 * strip's own ⏮/⏭ can name the press they will make without asking the box
 * (`Vidni.svelte`'s `songs`). It rides the published object rather than a store
 * of its own: one stage, one publication. The session object (not a boolean) is
 * what a room reads for the bed's artist and album — `Vidni.svelte`'s `songs`
 * is its truthiness.
 */
function publish_stage() {
	showing$.set({
		...stage,
		// the session **as the screen stands on it**, never a copy: its fields may
		// live on a prototype, and a spread would drop them. `track` is the one
		// item `playing_session.index` names (the wire session's own index is
		// where the cast started), so a room can say what is playing.
		session: playing_session?.session ?? null,
		track: playing_session ? item_of(playing_session.session, playing_session.index) : null,
	})
}

/** **The session as it stands** — the wire session with the item the screen is
 *  on. The hand cast the session it *started* on (§7.2) and every move since is
 *  the screen's, so `next_of` must be asked about `playing_session.index` and
 *  not about the cast row's own. */
function session_now(place = playing_session) {
	if (!place?.session) return null
	return { ...place.session, index: place.index }
}

/** Is this presentation the session item the reel stands on? */
const on_the_reel = (present) =>
	playing_session?.session?.kind === "reel" &&
	String(item_of(playing_session.session, playing_session.index)?.id ?? "") ===
		String(present?.record ?? "")

/**
 * **A presentation ends** (§7.3) — a hand's `dismiss`, a reel's own clock, a
 * video's end, or a new bed replacing it. **Which mode produces which reason**
 * is the whole of §7.3's three lifetimes:
 *
 * - a **cast** ends on `dismissed` (a hand), `bed` (a new bed) or `home` (a
 *   release/stop) — never on a clock;
 * - a **reel** ends an item on `held` (its own `REEL_MS`, then the next item)
 *   and its last item is where it stops; a video's `ended` is its own end;
 * - a **pin** ends on `held`/`ended` and is redrawn or looped, never taken
 *   down by a dismiss (§7.5).
 *
 * A **video gives the bed back**, resumed where the video paused it: the bed's
 * clock did not move while the video owned the room (§7.3). And a **reel plays
 * through by kind** — an item that ended by itself moves the reel on; a hand's
 * `dismiss` does not, because that is the hand taking the screen back.
 */
function end_presentation(why = "") {
	const was = stage.present
	if (!was) return false
	// **a pin is not a cast** (§7.5): a hand's `dismiss` takes down what a hand put
	// up, and the home is nobody's cast — so the list on a fridge stays. To take a
	// screen off its pin a hand pins the gear, which is one press
	if (was.pinned && why === "dismissed") return false
	stage = { ...stage, present: null }
	publish_stage()
	clearTimeout(reel_timer)
	reel_timer = 0
	stop_note()
	if (was.mode === "video") {
		if (picture_el) {
			picture_el.pause()
			// the bytes are let go, so nothing keeps a body the room is not drawing
			picture_el.removeAttribute("src")
			picture_el.removeAttribute("poster")
			try {
				picture_el.load()
			} catch {
				/* nothing loaded to unload */
			}
		}
		present$.set({ playing: false, position: 0, duration: 0 })
		// **the bed comes back where the video paused it** — a video is the one
		// thing that stops the music, and it is resumed only if it was playing
		if (bed_was_playing) {
			bed_was_playing = false
			sound_resume()
		}
	}
	echo(stage, true)
	// **a pin does not end** (§7.5): the item of a pinned reel is followed by the
	// next — its first again at the last — and a pinned record that ended by
	// itself is drawn again, because a frame's whole job is to keep going. That is
	// the one difference from a cast, and it lives here.
	if (was.pinned) {
		if (why !== "held" && why !== "ended") return true
		return advance_item().then((moved) => (moved ? true : draw_home()))
	}
	// a cast's reel plays through by kind: an item that ended is followed by the
	// next, and only the *last* one is an end
	if ((why === "held" || why === "ended") && on_the_reel(was)) {
		advance_item()
		return true
	}
	// **a cast's own end lands on the home, not on a blank gear** (§7.5): a fridge
	// goes back to its list, and a frame back to its picture. A home of the gear
	// needs nothing drawn — the cover that was under the note is still the room —
	// and `home` is `to_home`'s own landing, which draws it itself.
	if (why !== "bed" && why !== "home" && home_of(home) !== "gear") draw_home()
	return true
}

/**
 * **Draw a presentation** (§7.3) — and end the one it replaces. A **video**
 * pauses the bed and takes the cover away (no cover behind it); a note, an
 * image or a sentence leaves the music playing and the cover behind it.
 */
async function set_presentation(next) {
	const was = stage.present
	// a video's end gives the bed back before the next thing is drawn: a note
	// arriving over a video resumes the music the video had paused
	if (was?.mode === "video" && next?.mode !== "video") {
		stage = { ...stage, present: null }
		if (picture_el) {
			picture_el.pause()
			picture_el.removeAttribute("src")
			try {
				picture_el.load()
			} catch {
				/* nothing loaded to unload */
			}
		}
		if (bed_was_playing) {
			bed_was_playing = false
			sound_resume()
		}
	}
	stage = { ...stage, present: next }
	publish_stage()
	present$.set({ playing: false, position: 0, duration: 0 })
	clearTimeout(reel_timer)
	reel_timer = 0
	// **a note on the wall is kept live** (§7.12); any other presentation has no
	// note to watch
	if (next?.mode === "note") watch_note(next.record)
	else stop_note()
	if (next?.mode === "video") {
		// **the video owns the screen** (§7.3): the bed is paused, and its clock
		// stays where the pause left it
		bed_was_playing = !!get(sound).playing
		if (bed_was_playing) sound_pause()
		const el = picture_element()
		el.poster = next.item.cover || ""
		el.src = media_url(`/kurji/kurji/${next.item.id}`)
		try {
			await el.play()
		} catch {
			// the browser's play policy: the echo still says a video is up, and
			// the transport offers Play (§4's promise is about bytes, not gestures)
		}
	} else if (next?.until) {
		// **the reel's own clock** (§7.3): a slideshow advances every `REEL_MS`
		reel_timer = setTimeout(
			() => {
				reel_timer = 0
				end_presentation("held")
			},
			Math.max(0, next.until - Date.now()),
		)
	}
	echo(stage, true)
	return true
}

/** **A presentation's own shape, from the record's fetched answer** — the kind
 *  it was drawn as, when it went up, and when (if ever) it ends by itself. */
async function present_truth(truth, record, said_kind, { reel = false, pin = false } = {}) {
	const state = shown_of({ record, kind: said_kind }, truth)
	const kind = String(truth.kind ?? "unknown")
	const at = Date.now()
	const hold = hold_of(kind, at, { reel, pin })
	await set_presentation({
		mode: state.mode,
		item: state.item,
		record,
		kind,
		at,
		until: hold ? hold.until : 0,
		// **the home's own drawing** (§7.5): a hand's dismiss cannot take it down,
		// and its end belongs to the pin (a loop) rather than to the stage
		pinned: !!pin,
	})
	return true
}

/** **The room fades home after a beat** (§7.6, [`ERROR_MS`]): the refusal's own
 *  sentence is on the stage for exactly that long — long enough for the hand's
 *  strip to have said why (two echo beats, so even a throttled screen's first
 *  write is read before the room changes) — and then the screen lands on its
 *  home. The `error` word **stays** on the echo: it is why the room is home, and
 *  the next thing that plays is what clears it. */
function beat_home() {
	clearTimeout(error_timer)
	error_timer = setTimeout(() => {
		error_timer = 0
		to_home()
	}, ERROR_MS)
}

/** **A record that will not play** (§7.6), known before anything was drawn: one
 *  word on the echo, §4's drawer (the record's id and one sentence, and **no
 *  element**), and the room fades home after the beat. This is the shape a hand
 *  gets for a cast at a record the box has not got — the sentence draws the
 *  *why*, and the strip draws the word. */
async function failed(word, truth, record, said_kind) {
	stage_error = word
	debug(`nothing plays ${record}: ${word}`)
	await present_truth(truth, record, said_kind, {})
	beat_home()
	return true
}

/** **The element refused the bytes** (§7.6): the bed's own one element or the
 *  presentation video's said it cannot play what it was handed, so the room is
 *  nobody's in a beat — the word is the echo's, and the hand's strip says why. */
function failed_element(error) {
	stage_error = "media"
	debug(`the element would not play it: ${error?.message ?? error?.code ?? "no reason given"}`)
	echo(stage, true)
	beat_home()
}

/**
 * **A song is the bed** (§7.3): it replaces what the bed held. A **new bed**
 * replaces a note or an image with it — asking for a song is asking for the
 * song — while an *advance* of the same bed (`skip`) leaves the note standing,
 * and a **video** owns the screen until it ends or a hand stops it, so a bed
 * item arriving under one changes the bed and never the screen.
 */
async function bed_start(truth, record, said_kind, { session = false, clears = false } = {}) {
	const state = shown_of({ record, kind: said_kind }, truth)
	if (state.mode !== "sound") {
		// the hand's hint disagreed with the bytes (§4): a sentence, not a sound
		await present_truth(truth, record, said_kind)
		return true
	}
	// a single record is not one of an album's items (§7.2)
	if (!session) playing_session = null
	// **a new bed clears a note or an image — never a video** (§7.3): asking for a
	// song is asking for the song, and a video owns the screen until it ends
	if (clears && stage.present && stage.present.mode !== "video") end_presentation("bed")
	await sound_play({
		src: `/kurji/kurji/${state.item.id}`,
		id: state.item.id,
		kind: "audio",
		title: state.item.title,
		poster: truth.poster,
		artwork: state.item.cover,
		preload: "auto",
	})
	// **a video owns the screen** (§7.3): the bed it hid is not started until the
	// video ends, so the room hears one thing at a time
	if (stage.present?.mode === "video") sound_pause()
	set_bed({ mode: "sound", item: state.item })
	// **The row is written when the bed is** (`docs/vidni.md` §7.1): the sound's
	// own `playing` flip echoes the stage *before* the bed is set (`sound_play`
	// above), so a single record — A's act, and a pin's one record — would have
	// an echo that never names the record it is holding. A session item gets a
	// second write from [`play_item`] (its drawer's change), which is the same
	// row; a bare cast has only this one, and it is the fact a hand's bar needs.
	echo(stage, true)
	return true
}

/** **A record drawn on the channel its own kind decides** (§7.3) — the one place
 *  the two channels are chosen, for a hand's cue and for a session item alike,
 *  and for the screen's own home (§7.5, `pin`). */
async function draw_truth(truth, record, said_kind, { session = false, reel = false, pin = false, clears = false } = {}) {
	if (channel_of(truth.kind) === "bed") return bed_start(truth, record, said_kind, { session, clears })
	await present_truth(truth, record, said_kind, { reel, pin })
	return true
}

/** **A `load` is adopted whole** (§7.2): the session replaces whatever stood,
 *  the screen plays the item the hand pointed at, and a presentation goes with
 *  the old bed — a new bed is what a presentation never survives (§7.3). */
async function adopt(session) {
	const index = Math.max(0, Math.trunc(Number(session?.index)) || 0)
	if (!item_of(session, index)) return
	// a cast: what is on the screen from here is the hand's, not the home's
	on_home = false
	// **a later `load` replaces the session whole** (§7.2), so the bed it replaces
	// goes with it: a reel that opens on a picture is not the song before it — and
	// the picture is the whole room until the reel reaches a track
	end_presentation("bed")
	sound_stop()
	playing_session = null
	set_bed(null)
	await play_item(session, index, { clears: true })
}

/** One item of a session, drawn by its own kind's channel (§7.3). The session is
 *  put on the stage *before* the drawer changes, so the echo that rides the
 *  change already names the item it is on. */
async function play_item(session, index, { clears = false, pin = false } = {}) {
	const item = item_of(session, index)
	if (!item) return false
	const prev = playing_session
	playing_session = { session, index }
	const mine = ++generation
	const truth = await truth_of(item.id, item.kind ?? "")
	if (mine !== generation) {
		playing_session = prev
		return false
	}
	// **a session's item that will not play** (§7.6): `pin` is the screen's own
	// home — its broken pin is a sentence and not a fade home, because home is
	// where the fade would go
	if (truth.error && !pin) return failed(truth.error, truth, item.id, item.kind ?? "")
	const ok = await draw_truth(truth, item.id, item.kind ?? "", {
		session: true,
		reel: session.kind === "reel",
		pin,
		clears,
	})
	if (!ok) {
		playing_session = prev
		return false
	}
	// the element's clock as it stands (the first frame of a new body)
	echo(stage, true)
	return true
}

/** The built single-record act — a hand's `play`. A record's kind decides the
 *  channel: a song is the bed, a note or a picture or a video is a presentation
 *  over it (and leaves the music playing, §7.3). */
async function play_record(record, said_kind) {
	const mine = ++generation
	const truth = await truth_of(record, said_kind)
	if (mine !== generation) return false
	// a cast: what is on the screen from here is the hand's, not the home's
	on_home = false
	// **a record that will not play** (§7.6): the refusal's name on the echo, the
	// sentence on the stage, and the room home after the beat
	if (truth.error) return failed(truth.error, truth, record, said_kind)
	return draw_truth(truth, record, said_kind, {
		session: false,
		clears: clears_presentation("play", channel_of(truth.kind)),
	})
}

/** **C's `present`** (§7.3): show a record over the bed, which keeps playing.
 *  The channel is the record's own kind's — a **bed record is not presentable**
 *  (there is one sound, and the bed owns it), and `"bed"` is that answer. */
async function present_record(record, said_kind) {
	const mine = ++generation
	const truth = await truth_of(record, said_kind)
	if (mine !== generation) return "stale"
	// **a record that will not play** (§7.6) — the same landing as a bed's, and
	// `"present"` because the hand asked for one: the sentence is up and the room
	// fades home a beat later
	if (truth.error) {
		on_home = false
		await failed(truth.error, truth, record, said_kind)
		return "present"
	}
	if (channel_of(truth.kind) === "bed") return "bed"
	// a cast over the home: the pin's bed keeps playing under it and comes back
	// when the presentation is released (§7.5). **A hand's press is a cast**: its
	// lifetime is "until replaced or dismissed", never the session's reel clock.
	on_home = false
	await present_truth(truth, record, said_kind, { reel: false })
	return "present"
}

/**
 * **The screen's home is drawn** (`docs/vidni.md` §7.5) — what a screen does when
 * nobody is casting, and what a released or stopped screen lands on. It is a pin
 * drawn by **the same kind table as a cast** ([`draw_truth`]): a note over the
 * bed, a picture full-bleed, a video in its own element, or a reel played item by
 * item. The gear is the absence of a home, which is the same drawing with
 * nothing in it.
 *
 * `on_home` is the whole of §7.5's one difference, and it is read at the two
 * places a cast's shape differs: [`hold_of`]'s `pin` (a frame's picture has no
 * end) and [`after_of`]'s (a frame's reel loops).
 */
async function draw_home() {
	const pin = home_of(home)
	on_home = true
	if (pin === "gear") {
		if (stage.present) end_presentation("home")
		sound_stop()
		playing_session = null
		set_bed(null)
		show({ bed: null, present: null })
		return true
	}
	const mine = ++generation
	if (pin.session) {
		// a pinned **reel** (§7.5): a session like any other, from its first picture
		sound_stop()
		playing_session = null
		set_bed(null)
		await play_item({ ...pin.session, index: 0 }, 0, { clears: true, pin: true })
		return true
	}
	const truth = await truth_of(pin.record, pin.kind)
	if (mine !== generation) return false
	playing_session = null
	return draw_truth(truth, pin.record, pin.kind, { session: false, pin: true, clears: true })
}

/**
 * **A cast comes off and the home is what is left** (§7.5, §7.6): `stop`, `pin`
 * and `release` all land here. A screen already showing its own home is not
 * changed — a release on a pin is not a restart of the slideshow, and a pin that
 * only says what the home already was is not a flicker.
 */
async function to_home() {
	if (on_home) {
		echo(stage, true)
		return true
	}
	end_presentation("home")
	sound_stop()
	playing_session = null
	set_bed(null)
	return draw_home()
}

/** **The session's next item**, drawn on its own channel — what a `skip`, a
 *  reel's own end and a track that played out all do. `null` at the end: an
 *  album is not a ring and neither is a cast reel (§7.3) — a **pinned** reel is
 *  the one thing that goes round again ([`after_of`], §7.5). */
function advance_item() {
	const now = session_now()
	if (!now) return Promise.resolve(false)
	const at = after_of(now, { pin: on_home })
	if (at == null) return Promise.resolve(false)
	return play_item(playing_session.session, at, {
		clears: playing_session.session.kind === "reel",
		pin: on_home,
	})
}

/** **A `skip` is the session's next item** (§7.9) — and for a **reel** it moves
 *  the presentation too, because the session *is* the reel (§7.3). Under an
 *  album's skip a note stays where it is: a bed action never dismisses one.
 *
 *  **Exported since the room's own arrows became the timeline** (§7.3): the
 *  screen's `ArrowRight` is this act (`Vidni.svelte::timeline_key`), which is
 *  the same one a hand's `skip` sends, and a screen with no session steps +10 s
 *  — the only thing left to mean.
 */
export function skip() {
	const now = session_now()
	if (!now) return forward(10)
	const at = after_of(now, { pin: on_home })
	if (at == null) return echo(stage, true)
	return play_item(playing_session.session, at, {
		clears: playing_session.session.kind === "reel",
		pin: on_home,
	})
}

/** **The room's own left arrow, on the bed** (§7.3): this song's beginning — or,
 *  inside the song's first ten seconds, the item before it. The rule is
 *  `stage.js::left_of` (one comparison, pinned at both ends by its own cell);
 *  this is the act, beside [`skip`]'s.
 *
 *  A session with no predecessor — its first item — lands at `0:00`: there is
 *  nothing before the first song, and its beginning is the one true thing left
 *  (never a wrap: a list is not a ring, §7.3). A screen with no session at all
 *  is a single record, whose "previous" is nowhere, so it seeks to 0 too.
 */
export function rewind() {
	if (left_of(get(sound).position) === "start") return sound_seek(0)
	const now = session_now()
	const before = now ? prev_of(now) : null
	if (!before) return sound_seek(0)
	return play_item(playing_session.session, before.index, {
		clears: playing_session.session.kind === "reel",
		pin: on_home,
	})
}

/** **A track that plays out moves the screen's session on** — the hand cast an
 *  album, and an album follows itself when nobody is pressing anything. A
 *  session with no next item stays where it stopped. */
function advance_at_the_end(s) {
	if (advancing || !playing_session) return
	const item = item_of(playing_session.session, playing_session.index)
	if (!item || s.id !== item.id) return
	if (s.playing || !(s.duration > 0) || s.position < s.duration - 0.25) return
	const next = next_of(session_now())
	if (!next) return
	advancing = true
	play_item(playing_session.session, next.index, {
		clears: playing_session.session.kind === "reel",
	}).finally(() => (advancing = false))
}

/** Set the stage's channels and echo them — a change is a new row at once,
 *  never a beat later. */
function show(next) {
	stage = { bed: next?.bed ?? null, present: next?.present ?? null }
	publish_stage()
	echo(stage, true)
}

/**
 * **The screen's echo** (`docs/vidni.md` §7.1, §7.3, §7.7): `stage/{device}`,
 * written by the screen and nobody else — `{at, name?, home, record?, kind?,
 * session?, index, position, duration, playing, present?}`, the bed's *real*
 * clock, the record the bed is holding, the session it is on, and what is up
 * over it. `force` is a change (a new record, a presentation arriving or
 * leaving, a pause, a name), which is written immediately; the beat is the
 * cadence below.
 *
 * **Where is the screen's, not the hand's** (§7.2): a drifting hand reads this
 * row and writes one `seek`; nothing here writes a position back. And a
 * presentation is a **field**, never a session (§7.3): the bed's `session`,
 * `index` and clock are untouched by a note being up.
 */
function echo(state, force = false) {
	const device = me()
	if (!device || get(pose$) !== "screen") return
	// the bed's own clock: `position`/`duration`/`playing`, not a guess — which
	// is why a video owning the room reads as a *pause* to a hand (§7.3)
	const clock = get(sound)
	const row = stage_row({
		at: Date.now(),
		name: screen_name,
		// **where a released screen lands** (§7.5): the pin a hand set, or the gear
		home,
		// **the record the bed is holding** (`docs/vidni.md` §7.1): a session names
		// its items, a single record (A's act) has no session to name it with —
		// and the id is the one fact no hand can reconstruct, the owner's report
		// (*“Rilti's player still don't show cover for cast music”*). A bed is
		// music and only music (`stage.js::channel_of`), so its kind is `audio`.
		record: state?.bed?.item?.id ?? "",
		kind: state?.bed?.mode === "sound" ? "audio" : "",
		session: playing_session?.session?.id ?? "",
		index: playing_session?.index ?? 0,
		position: clock.position,
		duration: clock.duration,
		playing: clock.playing,
		present: state?.present ? present_row(state.present) : null,
		// **why nothing plays** (§7.6): a word from the echo's closed set, and it
		// stays on the row after the room fades home — it is *why* the room is home
		error: stage_error,
	})
	const key = `${state?.bed?.mode ?? "idle"}|${state?.bed?.item?.id ?? ""}|${row.session}:${row.index}|${Math.round(row.position)}|${row.playing}|${row.name}|${row.present?.record ?? ""}|${row.present?.kind ?? ""}|${row.home === "gear" ? "gear" : row.home.record ?? row.home.session?.id ?? ""}|${stage_error}`
	const gap = STAGE_BEAT_MS
	if (!force && key === last_echo.key && row.at - last_echo.at < gap) return
	// the first echo this page writes: a row **older** than it, found on our own
	// `stage` resource, is a page before this one (§7.4's boot read)
	if (!booted_at) booted_at = row.at
	last_echo = { key, at: row.at }
	put_stage(device, row)
}

/** **A hand refuses** (`docs/vidni.md` §2): the named device is the one that
 *  answers, because the pose replicates to nobody and the box cannot check a
 *  fact it does not hold. One refusal per row. A refusal is the screen's one
 *  word in a hand's row (`from` is this device), never an intent — and a
 *  presentation it will not show says *which* one it was (`present`, §7.3). */
function refuse(row, hand = false) {
	if (row.at <= refused_at) return
	refused_at = row.at
	const device = me()
	put(
		device,
		make_cue("refused", {
			record: row.record,
			kind: row.kind,
			// **a *presentation* refusal names the record it would not show** (§7.3)
			// — and a hand's refusal never does: a hand refuses every cue it is sent
			// because it is a hand, which is a different sentence (§2)
			present: hand ? "" : row.present,
			from: device,
		}),
	)
}

/**
 * **What the record is, fetched** — never what the cue said. A note is
 * chunk's own view (`props.title` and `body`; the block is never text); every
 * other record is kurji's facts door, whose probe is read through the one
 * kind check (`kind_of`). A record that cannot be read is `unknown`, and
 * `shown_of` draws it as words.
 */
async function truth_of(record, kind) {
	if (!record)
		return {
			kind: "unknown",
			error: "unknown",
			said: "The cue names no record, so nothing is drawn.",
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
		// (`docs/vidni.md` §3): a video's stage wears its own `ss=1` rung, a
		// picture the ladder's 2000 — a room is not a 170px gallery cell, and
		// handing a presented picture the facts door's own `POSTER_Q` is exactly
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
