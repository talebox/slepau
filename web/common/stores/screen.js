/**
 * **The room's row, performed** (`docs/vidni.md` §7.1, §7.3, §7.7) — the device
 * half of the screen store: the one row this page *is*, the element it plays
 * through, and the drawings a row asks for.
 *
 * **What lives here is everything the page that owns the body owns**: the row it
 * last drew (`row`), the bed's intent (`want`), the three channels (`stage`, with
 * `showing$` and `present$`), the idle, the drawings' identities
 * (`bed_drawn`/`show_drawn`/`idle_drawn`), the lists they walk (`bed_now`), the
 * one film element and its roost, and the beat that says the screen is up. So
 * do the acts a person presses *on the room*: [`press_here`] and the arrows, a
 * film that played out, a reel's next item and a failure's landing are acts
 * like a hand's, written here because the person is standing at the screen —
 * and so are **the plays this page performs** (`docs/rilti.md` §1): a cast list
 * is sung by this element, so the listen is reported from here, one fact per
 * track start, in Rilti's own shape (the section below says why it lives
 * there).
 *
 * **What is not here**: any reading of *another* screen — no claims, no roster,
 * no attachment. A device is one row and its own body; the hand's half
 * (`./hand.js`) is the one that reads somebody else's row. The two meet at
 * three functions (`me`, and the film's transport driven from a hand's press)
 * and at the wire door (`./wire.js`), never through a shared cell.
 *
 * **The wire is a door, not a socket** (`./wire.js`): this file reads a row,
 * writes an act and asks again, and knows nothing else about the box — which is
 * what lets a test run a whole room with a plain object in place of the box.
 *
 * **Nothing is obeyed twice, because nothing is obeyed.** The device draws the
 * row it has not drawn yet (`cue.js::owed`: `bed`/`show` by their clocks,
 * `idle`/`name` by value), so a redelivered row is a no-op, a stale group loses
 * alone, and there is no `refused` anywhere on the wire — a device that cannot
 * draw what it is told leaves it unapplied and says why in `error` (§7.6).
 */
import { get, writable } from "svelte/store"
import { CHUNK } from "./resources/chunk.ts"
import { device$, pose$, turn as turn_pose } from "./pose.js"
import { kind_of, PICTURE_STAGE_Q, VIDEO_STAGE_Q } from "../utils/media.js"
import { fetchJson } from "../utils/network.ts"
import { media_url } from "../utils/origin.js"
import {
	act_of,
	age_of,
	home_key_of,
	home_of,
	listed,
	NOTE,
	obey_pose,
	owed,
	pose_at_of,
	pose_word_of,
	row_of,
	same_body,
	show_body,
	shown_of,
	stale,
	STAGE_BEAT_MS,
	wire_body,
} from "../../apps/talebox/cue.js"
import { item_of, next_of } from "../../apps/talebox/session.js"
import {
	after_of,
	channel_of,
	drawn,
	ERROR_MS,
	exclusive_of,
	hold_of,
	IMAGE_KINDS,
} from "../../apps/talebox/stage.js"
// **Rilti owns the fact, the room owns the element** (`docs/rilti.md` §1): the
// shape and the one rule (a fact per track *start*, sent when the track is
// left) are `apps/rilti/report.js`'s and are reused, never re-spelled — see the
// section below.
import { plays } from "../../apps/rilti/report.js"
import {
	pause as sound_pause,
	play as sound_play,
	resume as sound_resume,
	seek as sound_seek,
	sound,
	stop as sound_stop,
} from "./sound.js"
import { press_act } from "./press.js"
import { finished } from "./queue.js"
import { facts_of } from "./facts.js"
import { items_of, note_of } from "./lists.js"
import { begin, mark, watch as watch_frames, ON as TRACE } from "./cue_trace.js"
import { send, subscribeTo } from "./wire.js"

/** This device's name, or `""` before the boot settled it. */
export const me = () => get(device$)

/** **The stage's three channels** (`docs/vidni.md` §7.3, §7.5), as
 *  `cue.js::shown_of` and the row's idle resolved them:
 *
 *  - `bed` — `{mode: "sound", item}` (the music and its cover), or `null`;
 *  - `show` — `{mode: "note" | "image" | "video" | "unknown", item, record,
 *    kind, at, until}`, or `null` (`Vidni.svelte` draws it as the top layer —
 *    the vocabulary is the row's: `show`, not `present`);
 *  - `idle` — **the floor** (§7.5): the pin's own drawing, `{mode, item, key}`,
 *    or `{mode: "gear"}` where nothing is pinned — or `null` where the pin's
 *    drawing lives on another channel (a list's items are this page's, not the
 *    wire's, §7.9; a sound's element is the room's one sound, §3).
 *
 *  `home` is the row's idle in `cue.js::home_of`'s shape (`"gear"`, a list, or
 *  a record) — the one fact that says whether the floor is empty, which is what
 *  decides whether a bed wears the **fullscreen player** or its **strip**
 *  (`stage.js::drawn`; the owner, 2026-12-06: a pin is wallpaper, and the
 *  player belongs to a screen with nothing pinned).
 *
 *  Two fields on a drawing are **drawings and never wire values**: `pinned` (the
 *  screen's idle drew it on the show channel, §7.5) and `bed` (the **bed's own
 *  body** did — a bed item that is not a sound borrows this channel, and the body
 *  that drew it is the one that takes it away). A **cast** is neither, which is
 *  why a new bed never takes it down. */
export const showing$ = writable({ bed: null, show: null, idle: { mode: "gear" }, home: "gear" })

/** **The show video's own clock** — `{playing, position, duration}` of the one
 *  element the show channel draws a film in. On the wire it is `show`'s own
 *  clock (`show.position`/`duration`/`playing`, written by this page and read
 *  back off the row), so a film paused from a hand stays paused, at its second,
 *  across a reload. It is *not* the bed's clock: while a film owns the screen the
 *  bed's element is paused and keeps its own frozen position. */
export const present$ = writable({ playing: false, position: 0, duration: 0 })


// ── the plays this device performs ──────────────────────────────────────
/**
 * **A listen the device performs is a fact** (`docs/rilti.md` §1) — the room's
 * other half reports too: a list **cast to a screen** is sung by *this* page's
 * element, and a family that listens on the television teaches the ranker
 * exactly as much as the one holding the phone.
 *
 * **The shape is Rilti's, and it stays in Rilti** (`apps/rilti/report.js`, the
 * module `@stores/queue` already reports through): one fact per track *start*,
 * sent when the track is *left* — `{id, at, heard_ms, ended}`, `ended` being
 * the one word only a departure knows. A second shape here would be a second
 * history, and the rank reads one (`slepau/rilti/src/rank.rs`); `report.js` is
 * pure (no element, no store, no socket), so importing it across this line is
 * the tree's own layering (`@stores/screens` already imported
 * `apps/talebox/session.js`). What that module does not own is *where* a fact
 * goes, and that is this page's: `POST /rilti/played`, the door §1 built.
 */
const to_box = (fact) =>
	fetchJson("/rilti/played", { body: fact, quiet: true, keepalive: true })
/** Where a fact leaves by. A test puts its own door in front of the box's
 *  (`route_played`, the shape `./wire.js::back_with` has one level down), so a
 *  cell reads what this half reports with no network at all. */
let fact_door = to_box
export const route_played = (send) => {
	fact_door = send ?? to_box
}

/**
 * **One fact at a time, in the order the plays were heard** — best effort by
 * design, and the queue's own chain for the queue's own reason: the spine mints
 * a fact's counter at *commit*, so two posts in flight can fold in either
 * order, and the ranker reads the session's run off that order. The device's
 * **starts** are sequential (one element, one body), but its *departures* are
 * not ordered by construction — a skip lands a second after the start it cuts
 * short — so a second post can be in the air before the first is answered. The
 * chain is what makes one page's facts fold as they were heard; a refusal is
 * swallowed, so a fact the box will not take never stops the music nor the
 * facts after it. One chain per reporter (the queue keeps its own): the two
 * halves never play at once, so the weave *between* them is not a fact anyone
 * reads.
 */
let reporting = Promise.resolve()
const post_fact = (fact) => {
	reporting = reporting.then(() => fact_door(fact)).catch(() => {})
}
/** **The device's one reporter** — `report.js`'s rules, this page's door: a
 *  track start is one fact (a re-render is not a second listen, and a body this
 *  page did not start is the other half's), and a departure with no start
 *  behind it reports nothing — so a settle that runs twice (the bed's empty
 *  row, then the room landing on its idle) is still one fact. */
const device_plays = plays(post_fact)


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
/** **The three channels** (§7.3, §7.5), as the stage draws them: the bed is the
 *  music (and the cover), the show is a note, an image or a film over it, and
 *  the **idle** is the floor — the pin's own drawing, or the gear where nothing
 *  is pinned. `showing$` is this object, so `Vidni.svelte` and the row read one
 *  thing. */
let stage = { bed: null, show: null, idle: { mode: "gear" } }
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
 *  write second zero over the second this page reloaded at). The counter
 *  silences an echo *inside* the start — the element's own `play`, a seek the
 *  start applies — and never the echo that reports the start's result: that one
 *  is the drawing's own sample, after its seek, and it says so (`echo(false,
 *  true)`). A counter, not a boolean: a cancelled drawing and the one that
 *  replaced it overlap. */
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
	// **When this page loaded** — the seam a pose row is read against (§1): the
	// same device clock the word `boot()` already applied was written on
	// (`@stores/pose::say`), so "older than this load" is one clock's answer.
	const booted_at = Date.now()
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
		const sub = subscribeTo(CHUNK.stage(device), { init_with: undefined })
		stop_row = sub.subscribe((raw) => heard(raw))
	}
	const stop_pose_watch = pose$.subscribe(open_row)
	// **the pose is its own row** (`CHUNK.pose`, §7.10) — this device's own word
	// on the box, kept in step with the word the load applied
	const pose_sub = subscribeTo(CHUNK.pose(device), { init_with: undefined })
	const stop_pose = pose_sub.subscribe((raw) => heard_pose(raw, booted_at))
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
		// **the page that played is the page that leaves last** (`docs/rilti.md`
		// §1): the shell tearing the device half down ends the listen it was
		// performing, and the fact goes out best effort — `keepalive` (the door
		// above) is what lets a closing page's last write through. A tab or a
		// process that is *killed* takes its last fact with it (there is no
		// synchronous road here, and nothing may be invented at one), which §1
		// says out loud.
		left_bed("stop")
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
	// **a cue arriving** (`docs/vidni.md` §8): a row whose author is not this
	// device is a hand's act landing here — the one event the screen's own clock
	// can put a number on. The box's own stamps ride the line (`age` is
	// `age_of`'s: how old the box says the row was when it served it), so this
	// line and the hand's `act acked` can be lined up by `bed.at`/`show.at`.
	// Only a row that moved is a cue: a re-read of a row already drawn is one more
	// round trip, not one more act, and the screen's own beat is authored by this
	// device.
	if (TRACE && next.by !== me() && (!prev || owes.bed || owes.show || owes.idle || owes.name))
		begin(
			"heard screen",
			`by=${next.by}`,
			`age=${age_of(next)}ms`,
			`row.at=${next.at}`,
			next.bed?.at ? `bed.at=${next.bed.at}` : "",
			next.show?.at ? `show.at=${next.show.at}` : "",
		)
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
		// `own`: the row's cast is stale and is not drawn, so a pin whose drawing
		// needs the show/bed channel takes it — the room is its idle here (§7.5)
		draw_idle(gen, { own: true })
		return
	}
	// **the idle is the floor, and it is drawn first** (§7.5, the owner
	// 2026-12-06: *the existence of a pin/idle value should have the same
	// importance as a cast from the client and not be treated as just a rotated
	// gear*). Two edges, and neither is "the room is quiet": the row this page is
	// born into, and a pin that moved. The rule this replaced was
	// `if (empty(next))` — a pin as a fallback for an empty room — and what
	// replaced it is the channel rule: a record pin is the **idle** channel and is
	// painted under every cast (`vidni.js::next_layers`), so a cast cannot take it
	// down. The identity is `home_key_of`'s, so a redelivered row is not a redraw;
	// `idle_drawn` is only given back where a drawing really loses its place
	// (`draw_show`/`draw_bed`), never by a cast arriving over the floor.
	if ((!prev || owes.idle) && idle_drawn !== home_key_of(next.idle)) draw_idle(gen)
	// **the show is a hand's, the idle is the room's**: a row with anything cast
	// empties neither, so what the show draws is what the row says
	if (owes.show) draw_show(next.show, gen)
	if (owes.bed) draw_bed(next.bed, gen)
	// **a pin whose drawing is not the floor comes back when the room empties**
	// (§7.5): a **list** pin's items are this page's, not the wire's (§7.9), and a
	// **sound** pin is the room's one element (§3) — a cast there takes their
	// place, and this edge is what draws them again. A record pin is the floor and
	// never left it.
	if (
		empty(next) &&
		home_of(idle) !== "gear" &&
		!on_floor() &&
		idle_drawn !== home_key_of(next.idle)
	)
		draw_idle(gen)
	// the row this page was born into has been read: from here a new body is a
	// cast, and a cast starts at its own zero
	booting = false
}

/** **A pose row heard** (`docs/vidni.md` §1, §7.10): this device's own word on
 *  the box.
 *
 * **Only the device writes its row**, so what this page hears is never another
 * hand's instruction — it is this device's word, and a word is applied at a
 * load. `boot()` read the same word from `localStorage` (the app: `device.json`),
 * so a row written **before this page loaded** is that state, already applied;
 * obeying it would undo the word the person chose (the owner: *"a reload briefly
 * makes it a screen and then it comes back as a hand"* — the box replayed an old
 * `hand` at every boot and `applied_pose`, empty each load, always lost to it).
 * A row written **after** this load began is this device's word from another
 * surface, and it is applied the one way this device applies a word: `turn`
 * keeps it and the page loads. `applied_pose` is still per-page state, which is
 * enough now that a replay is sorted out by the row's own clock.
 */
function heard_pose(raw, booted_at) {
	const word = pose_word_of(raw)
	if (!word || word === applied_pose) return
	// **the row's `at` is this device's own clock** (§7.10), so this compares one
	// clock with itself — never two machines'
	if (pose_at_of(raw) <= booted_at) return
	applied_pose = word
	if (get(pose$) !== "screen") return
	// **A pose is applied at a load** (§1): the app settles the answer in
	// `device.json`, the browser keeps the word in `localStorage`, and both shells
	// mount their half at boot — so the device's way into the other shell is the
	// load itself.
	obey_pose(raw, turn_pose).then((word) => {
		if (word && typeof location !== "undefined" && location.reload) location.reload()
	})
}

/** **Nothing cast, nothing up** — the room is on its idle (§7.5). */
const empty = (state) => !state?.bed?.record && !listed(state?.bed) && !state?.show

/** **Is the pin's drawing the stage's floor?** (§7.5) — a record pin of a note,
 *  a picture or a film is the **idle** channel and stays under every cast; a
 *  **list** pin's items and a **sound** pin's element are drawn on the show and
 *  bed channels (the wire carries no items, and the room has one sound), so a
 *  cast there takes their place and `idle_drawn` goes back with it. */
const on_floor = () => !!stage.idle?.item

/** **A film owns the screen wherever it is drawn** (§7.3): on the show channel a
 *  cast's, on the idle channel a screen pinned to one. One predicate for the two
 *  places the bed's element and the room's transport ask it. */
const film_up = () => exclusive_of(stage.show?.kind) || exclusive_of(stage.idle?.kind)

/** **The identity of a bed, in the wire's one body spelling** (`wire_body`): a
 *  list and its item, or a lone record. Empty for a bed holding nothing. */
const bed_key = (bed) => (listed(bed) || bed?.record ? JSON.stringify(wire_body(bed)) : "")

/**
 * **The record the row's bed names** (`docs/vidni.md` §7.1) — the *body* a clock
 *  stated now would be a clock of. `""` while this page cannot say: a list it
 *  has not resolved, or a list that is not the one the row names (the row moved
 *  and the drawing of its item has not happened yet).
 *
 *  A list's item is the owner's to name (`./lists.js`), so the answer comes from
 *  `bed_now` — the list this page resolved — at the **row's** index, never at the
 *  index this page happened to draw.
 */
function body_of(bed) {
	if (!bed) return ""
	if (!listed(bed)) return String(bed.record ?? "")
	const now = bed_now
	if (!now?.list) return ""
	if (String(now.list.kind) !== String(bed.kind) || String(now.list.key) !== String(bed.source)) return ""
	return String(item_of(now.list, bed.index)?.id ?? "")
}

/** The identity of a show, in the same body spelling — a cast record, or a reel
 *  and the item it is on. */
const show_key = (show) => (!show ? "" : JSON.stringify(show_body(show)))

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
function echo(beat = false, after_start = false) {
	// **the drawing's own sample is not an echo inside the start** (`starting`):
	// it is the one that reports where the start left the element
	if (starting && !after_start) return
	const device = me()
	if (!device || get(pose$) !== "screen") return
	const at = Date.now()
	// **a page that has not heard a row states its liveness, never a clock**
	// (`docs/vidni.md` §7.1): such a page has no body to be a second of, and a
	// `{position: 0, playing: false}` written from the empty row it never read
	// lands after a hand's `load` — the cast paused, the element stopped, by the
	// screen that was still booting. `bed: {}` names the group and changes none of
	// its fields: it puts the screen in the picker, which is the whole of what a
	// first word may do (a page cannot report a clock for a row it has not heard).
	if (!row) {
		send({ resource: CHUNK.stage(device), value: JSON.stringify({ at, by: device, bed: {} }) })
		return
	}
	// the row's bed, and the body **this clock was read from** (§7.1) — the row
	// names a list and an index, or a lone record, and those are what the box
	// holds: the item's record id is this page's, resolved from the owner's list,
	// and it means nothing to the box
	const bed = row.bed
	const on_bed = !!(bed.record || listed(bed))
	const show = stage.show
	// **a film only where the row names a body for it** (§7.3): the drawing can
	// be a film the row does not hold — a screen's *pin* is drawn on the same
	// channel (`draw_idle`) and a pin is the idle, so the row's `show` is null.
	// A show clock there would be a show with neither a record nor a list, and
	// the box refuses the whole act (`db/cue.rs::Show::validate`): the screen's
	// own liveness and bed sample would go with it.
	const film = exclusive_of(show?.kind) && !!row.show
	// the bed's own clock: the element's, **frozen while a film owns the room**
	// (§7.3) — a film pauses the music and the music keeps its own position
	const clock = get(sound)
	// **is the element on the body the row names?** — a clock sample states no
	// body, so a sample taken of the old one lands on the item the screen just
	// moved to, and the next drawing seeks there (the end-of-track jump). The row's
	// own second **stands** until the element really holds what the row names: an
	// item on the presentation channel (a still over a bed's list), a row whose
	// drawing was cancelled, and a moved list all read as "not mine" here.
	const row_record = body_of(bed)
	const on_body = !on_bed || (!!row_record && String(clock.id ?? "") === row_record)
	// the element's own play state — the one thing the beat may say about
	// `playing`, and only when it has changed since this page last said it. A
	// body that is not the row's says nothing about the row's `playing` either.
	const element_playing = on_bed && on_body && !!clock.playing
	// a film's own play state reads the same way (its element is `present$`'s)
	const film_now = film ? get(present$) : null
	const film_playing = film ? !!film_now.playing : null
	const acted = {
		at,
		by: device,
		bed: {
			// **the body this clock was read from** (§7.1): the box holds a list and
			// an index (or a lone record), never the item's record id — so this is
			// what the row names, and the box leaves the fields beside it aside when
			// it is not the body that stands (a sample composed before a `skip`'s
			// answer and delivered after it)
			body: wire_body(bed),
			// the row's own clock while the film owns the bed, while nothing is on it,
			// and while the element is not on the body the row names — `sampled_at` is
			// this page's own liveness word either way, so the screen stays *up*
			position: film || !on_bed || !on_body ? bed.position : clock.position,
			duration: film || !on_bed || !on_body ? bed.duration : clock.duration,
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
			// **a film's clock names its film too** (§7.1): a second read off the
			// film a hand just replaced or dismissed is not the new picture's. The
			// spelling is the **row's** — a reel and its index, or the lone record —
			// never `stage.show`'s, which for a reel's item is the item's own record
			// and no list at all: the box holds the reference, never the item
			body: wire_body({
				kind: row.show?.list?.kind,
				source: row.show?.list?.source,
				index: row.show?.index,
				record: row.show?.record,
			}),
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
	send({ resource: CHUNK.stage(device), value: JSON.stringify(acted) })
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
		send(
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
	const clock = get(sound)
	// **the element plays the row's body, or nothing** (§7.1): a bed item that is
	// not a sound — a still in a playlist — has no body on the bed's element, so
	// the track the row just left is not resumed under it. Resuming by `want`
	// alone played the previous body under a picture: the row said `playing` about
	// nobody, and the element was made to play a body the row does not name.
	const body = body_of(row?.bed)
	const on_body = !!body && String(clock.id ?? "") === body
	const on = !!want.playing && on_body && !film_up()
	if (on && !clock.playing) sound_resume()
	else if (!on && clock.playing) sound_pause()
}

/** **Did the bed move on inside the list it was already on?** — the ranker's
 *  `skip` (one item left for the next, `docs/rilti.md` §3) against a cast that
 *  replaced the body whole. `bed_now` is the list this page resolved, and it is
 *  still the one the element is playing when `draw_bed` is asked for the next
 *  body.
 *
 *  **The comparison is the wire's own body, index included** (`wire_body`): the
 *  drawn body is `bed_now`'s list at the item this page is on, and the row must
 *  name exactly the next item of it. Comparing only `kind`+`source` (the old
 *  spelling) made a hand's re-cast of the same album at another index read as
 *  `skip` — a fact about walking a list it did not walk.
 */
const moved_on = (bed) =>
	listed(bed) &&
	!!bed_now?.list &&
	same_body(
		{ kind: bed_now.list.kind, source: bed_now.list.key, index: Number(bed_now.index) + 1 },
		bed,
	)

/**
 * **The listen is left** (`docs/rilti.md` §1) — the one fact a departure owes.
 * `why` is the ranker's word for the road that left it; the element's own
 * `ended` overrides it, because **"played out" is the element's answer**
 * (`@stores/queue::finished`, never a clock): a last item that ran out is `done`
 * whichever road then emptied the bed, and the `clear`/`stop`/`release` a second
 * later cannot turn a finished track into a stop.
 */
function left_bed(why = "stop") {
	const clock = get(sound)
	return device_plays.left(clock, finished(clock) ? "done" : why)
}

/** **The bed, drawn** — a list or a record, its identity reconciled to the row
 *  and its clock to a hand's act. `gen` is the row's own mark, as in
 *  [`draw_show`]. */
async function draw_bed(bed, gen) {
	const key = bed_key(bed)
	// **a new body leaves the one before it** (`docs/rilti.md` §1): the fact is
	// owed when the track is *left*, and this is the one place a bed changes
	// bodies — a list's next item, a cast over a playing bed, the bed cleared.
	// The settle comes first, while the element still holds the body being left,
	// so `heard_ms` is that body's second and never the next one's zero. `skip`
	// only when the list walked on; a body replaced or a bed emptied is a `stop`
	// (a hand that opens another album leaves this one, it does not skip it).
	if (key !== bed_drawn) left_bed(moved_on(bed) ? "skip" : "stop")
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
		// **a cast does not blank the floor's identity** (§7.5): a record pin is
		// the idle channel and stays drawn under everything; a **list** pin's
		// items and a **sound** pin's element are drawn on the show/bed channels,
		// and this drawing takes their place (`heard`'s empty edge draws them again)
		if (!on_floor()) idle_drawn = ""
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
		// **a hand's seek is applied at its face value** (the owner, 2026-12-03: *that
		// scrubber/peaks in a strip … not moving in subsecond increments*): this used
		// to insist on a **1.5 s** difference — the sound store's own *echo* stride,
		// borrowed where it does not belong — so a drag of fine steps was swallowed
		// until it crossed 1.5 s and then jumped half a song. A second with an anchor
		// is this page's own history (above); a second **without** one is a person's
		// intent, and the element goes where it was put. `0.05` is under a frame's
		// worth of audio: smaller than that is not a seek, it is the same second.
		if (Math.abs(Number(clock.position) - Number(bed.position)) > 0.05) sound_seek(bed.position)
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

/**
 * **The listen this drawing started** (`docs/rilti.md` §1) — the device's claim
 * on the play it performs, made once, by the half that started it.
 *
 * **The guard is the element's own body** (`docs/vidni.md` §7.2's one element):
 * one document may run both halves, and `@stores/sound` is one element, so a
 * body the element *already held* was started by the other half (the hand's
 * queue) and that half is the one owed the fact — the same listen is never two
 * facts. And **the row must name the body** (`body_of`): a cast's bed is a
 * listen, while the screen's own idle pin is the room's home drawing, not a
 * play anyone asked for. So the device claims a body it put there itself, for
 * the row's own bed, while the row asks to hear it (`want.playing`: a bed a
 * reload found paused is not a listen), and only if the element really started
 * it — a body that refused (`error`, or no `playing`) is not a play, and
 * inventing one would record a listen nobody heard.
 */
function claim_listen(id, before) {
	const clock = get(sound)
	if (!want.playing || !id || String(body_of(row?.bed)) !== String(id)) return
	if (String(clock.id) !== String(id) || String(clock.id) === String(before)) return
	if (!clock.playing || clock.error) return
	device_plays.started({ id })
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
		if (!list) {
			// **a list that will not resolve is not the last one** (`./press.js`): a
			// `2 of 9` kept from the bed before this one would let a `skip` name an
			// index in a list this row does not hold
			bed_now = null
			return failed("unknown", { kind: "unknown", said: "That list isn't here — nothing is drawn." }, "", "")
		}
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
	const ok = await bed_start(truth, record, kind)
	if (!ok) return false
	// **the row's second is where this page starts** (§7.1): a screen that reloaded
	// mid-song carries on where it was, and a hand's `load` names 0
	if (Number(bed.position) > 0.5) sound_seek(bed.position)
	sync_element()
	// **the drawing's own sample, after its seek** — the one echo of this start
	// that speaks (`echo(false, true)`: the counter silences an echo *inside* the
	// start, never this one): the row keeps nothing of the start's own second
	// zero, and the hand is never left reading a row whose `playing` is true and
	// whose anchor is an intent (`sampled_at: 0`, which does not tick).
	echo(false, true)
	return true
}

/** **A song is the bed** (§7.3): it replaces what the bed held, and **nothing
 *  else** — a new bed is not a new screen. A **note or a picture** that is up
 *  stays up with the song playing under it (the owner, 2026-11-28: *"keep
 *  showing the cast (what's on top)"*), and a **film** owns the screen until it
 *  ends or a hand stops it, so a bed item arriving under one changes the bed and
 *  never the screen.
 *
 *  **The one drawing a new bed does take is the bed's own** ([`bed_drawn`]): a bed
 *  body with no element (a still in a playlist) borrows the presentation channel
 *  because nothing else is on it, and it belongs to the body that was there — the
 *  next body leaves it, exactly as the row leaves it (`bed` is `end_show`'s
 *  reason). A **cast** is never the bed's, so it stays; what takes a cast down is
 *  an act that names the show (§7.2: `dismiss`, `stop`/`release`, `pin`).
 *
 *  **`pin`** is the screen's own idle drawing this body (§7.5): a pin of a sound
 *  is the bed's own drawing (the room has one element, §3), and it must not give
 *  its own identity back (`idle_drawn`) the way a cast's body does.
 */
async function bed_start(truth, record, said_kind, { pin = false } = {}) {
	const state = shown_of({ record, kind: said_kind }, truth)
	if (state.mode !== "sound") {
		// **a body with no element is not a new screen** (§4): the hint disagreed
		// with the bytes, so this is a sentence, not a sound — drawn on the
		// presentation channel **only when that channel is free or already the
		// bed's own**. A picture or a note a hand cast is what is on top, and a bed
		// item arriving under it does not get to replace it.
		if (stage.show && !stage.show.bed) return true
		await present_truth(truth, record, said_kind, { bed: true })
		return true
	}
	// **the bed's own drawing leaves with the body it belonged to**
	if (stage.show?.bed) end_show("bed")
	// **a cast does not blank the floor's identity** (§7.5) — and a pin's own body
	// must not blank its own: `draw_idle` claimed it before the fetch
	if (!pin && !on_floor()) idle_drawn = ""
	const before = String(get(sound).id ?? "")
	if (TRACE) mark("media ask", `/kurji/kurji/${state.item.id}`)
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
	// **the device's listen** (`docs/rilti.md` §1) — claimed on the element's own
	// body, once, by the half that started it (see [`claim_listen`])
	claim_listen(state.item.id, before)
	// **no echo here** (§7.1): the element has just started at zero, and the row's
	// own second is applied by the caller after this returns (`start_bed`) — one
	// sample per start, at the right second, instead of two racing ones
	return true
}

/** **A record drawn on the channel its own kind decides** (§7.3) — the one place
 *  the two channels are chosen, for a hand's act and for the idle alike. */
async function draw_truth(truth, record, said_kind, { reel = false, pin = false } = {}) {
	if (channel_of(truth.kind) === "bed") {
		// **the screen's own home takes the element** (`docs/rilti.md` §1): a pin
		// that is a sound replaces whatever the bed was singing, so the listen a
		// cast began is left here — the one drawing that changes the bed's element
		// outside `draw_bed` (a pin of a note or a picture leaves the music playing
		// under it, and is not asked).
		left_bed("stop")
		return bed_start(truth, record, said_kind, { pin })
	}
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
		// **a cast does not blank the floor's identity** (§7.5): a record pin is
		// the idle channel and a cast is a widget over it; a **list** pin's own
		// drawing is on this channel, so a cast here does take its place
		if (!on_floor()) idle_drawn = ""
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
	if (exclusive_of(show.kind) && row?.by !== me()) await film_clock(show)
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
	if (exclusive_of(truth.kind))
		// **a reload keeps the film's second; a cast starts at zero** (§7.1): the
		// row's clock is the truth only for the row this page was born into
		await film_clock(booting ? show : { ...show, position: 0, playing: true })
	return true
}

/**
 * **Draw a drawing** (§7.3, §7.5) — and end the one it replaces. A **film** pauses
 * the bed and takes the cover away (no cover behind it); a note, an image or a
 * sentence leaves the music playing and the cover behind it.
 *
 * **The channel is the pin's own** (§7.5): a pin of one **record** is the floor
 * and goes to the **idle** channel, where it stays under every cast; a pin of a
 * **list** is not — the wire names the list, never its items (§7.9), so this
 * page resolves one and draws it on the show channel as a cast does.
 */
async function present_truth(truth, record, said_kind, { reel = false, pin = false, bed = false, at = 0, until = 0, list = null, index = null } = {}) {
	const state = shown_of({ record, kind: said_kind }, truth)
	const kind = String(truth.kind ?? "unknown")
	const hold = Number(until) > 0 ? { at: Number(at) || Date.now(), until: Number(until) } : hold_of(kind, Number(at) || Date.now(), { reel, pin })
	const next = {
		mode: state.mode,
		item: state.item,
		record,
		kind,
		list: list ? { kind: String(list.kind ?? ""), source: String(list.source ?? "") } : null,
		index: Number(index) || 0,
		at: Number(at) || Date.now(),
		until: hold ? hold.until : 0,
		pinned: !!pin,
		// **drawn by the bed's own body**, never by a hand (`bed_start`): a bed
		// item that is not a sound borrows this channel, and the body that drew it
		// is the one that takes it away. A drawing, never a wire value.
		bed: !!bed,
	}
	return pin && !reel ? set_idle(next) : set_show(next)
}

/** Set the show channel and its element, ending the one it replaces. */
async function set_show(next) {
	return set_channel("show", next)
}

/** Set the idle channel — the floor (§7.5). A film pinned here has the same one
 *  element a cast film uses (`adopt_picture` moves it, never mints a second), so
 *  the drawing of a channel is one function for both. */
async function set_idle(next) {
	return set_channel("idle", next)
}

async function set_channel(which, next) {
	const was = stage[which]
	// **the reel's clock is the show channel's alone** (§7.3): the one drawing
	// with an `until` is a list's item, and a list pin's items are drawn there
	// (§7.9)
	if (which === "show") {
		clearTimeout(reel_timer)
		reel_timer = 0
	}
	// **the floor's identity is `home_key_of`'s** (§7.5): a pin that does not move
	// is not a redraw, so the idle layer's key is the idle's own identity
	// (`home_key_of` — `record:<id>`), never the drawing's item key
	if (which === "idle" && next)
		next = { ...next, key: next.item ? home_key_of({ record: next.record, kind: next.kind }) : "gear" }
	stage = { ...stage, [which]: next }
	publish_stage()
	// a film's own clock, and the element's
	if (exclusive_of(next?.kind)) {
		const el = picture_element()
		el.poster = next.item.cover || ""
		const src = media_url(`/kurji/kurji/${next.item.id}`)
		// **the film's bytes** (`docs/vidni.md` §8): an element pointed at the same
		// body loads nothing, so only a new `src` is an ask
		if (TRACE && el.src !== src) mark("media ask", `/kurji/kurji/${next.item.id}`)
		el.src = src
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
		if (exclusive_of(was?.kind)) empty_picture()
		present$.set({ playing: false, position: 0, duration: 0 })
	}
	// **a note on the wall is kept live** (§7.12), on whichever channel it is: a
	// cast's note wins the one subscription, and a floor's note is taken back
	// when the cast comes down
	watch_notes()
	// **the reel's own clock** (§7.3): a slideshow advances every `REEL_MS`
	if (which === "show" && next?.until) {
		reel_timer = setTimeout(
			() => {
				reel_timer = 0
				advance_reel("held")
			},
			Math.max(0, next.until - Date.now()),
		)
	}
	sync_element()
	// **the drawing's own sample speaks too** (`echo(false, true)`): it is the
	// drawing's result, not an echo inside the start — a note, a picture or a
	// film that landed while a bed was starting still says where it left the
	// page and that the screen is up. **The gear states nothing** (§7.5): an
	// empty floor has no clock, and the beat is what says the screen is up.
	if (next?.item) echo(false, true)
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
	watch_notes()
	show_list = null
	if (exclusive_of(was.kind)) empty_picture()
	// **the bed comes back where the film paused it** — the intent never moved,
	// and `exclusive_of` no longer holds the element down
	sync_element()
	echo()
	if (was.pinned && why !== "held") return true
	if (why === "held" && was.reel) return advance_reel()
	// **a cast's own end lands on the home** (§7.5): a **list** pin is drawn on
	// this channel — its items are this page's, not the wire's (§7.9) — and comes
	// back; a **record** pin is the floor and never left, so there is nothing to
	// draw, and a **film** floor is redrawn because the cast film held its one
	// element while it was up. A home of the gear needs nothing drawn: the cover
	// that was under the note is still the room.
	if (why !== "bed" && why !== "home" && (on_idle() || exclusive_of(stage.idle?.kind)))
		return draw_idle(gen)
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
 *  long note would otherwise decode its markdown twice.
 *
 *  **The drawing just read it** (`truth_of` → `note_of`, the same resource, one
 *  moment before this watch opens): `request_on: "undefined"` is the one ask
 *  this store has for "only if the page holds nothing" — so a cast of a note
 *  costs the view's one read and not two, and a watch that opens with nothing
 *  held (a note drawn before any read answered) still asks. A reconnect still
 *  re-asks it (`on_open` re-requests every `request_on`), and an edit pings it
 *  as it always did — the body is never more stale than the read that drew it. */
function watch_note(record) {
	stop_note()
	if (!record) return
	note_live.record = String(record)
	const sub = subscribeTo(CHUNK.note(record), { init_with: undefined, request_on: "undefined" })
	note_live.stop = sub.subscribe((view) => {
		if (view === undefined) return
		clearTimeout(note_live.timer)
		note_live.timer = setTimeout(() => {
			note_live.timer = 0
			// **the note is on whichever channel drew it** (§7.5): a cast's on the
			// show, a pin's on the idle floor — the same record, one subscription
			const which =
				stage.show?.mode === "note" && stage.show.record === note_live.record
					? "show"
					: stage.idle?.mode === "note" && stage.idle.record === note_live.record
						? "idle"
						: null
			if (!which) return
			const show = stage[which]
			const item = {
				...show.item,
				title: String(view.props?.title ?? ""),
				body: String(view.body ?? ""),
			}
			stage = { ...stage, [which]: { ...show, item } }
			publish_stage()
		}, 120)
	})
}

/** **A note on the wall is kept live** (`docs/vidni.md` §7.12), on whichever
 *  channel it is: the cast's note wins the one subscription (`note_live`), and a
 *  floor's note is taken back when the cast comes down. A cast and a pin can
 *  each be a note (`stage.js`'s kind table has one word for both), and a pin's
 *  note that stopped being watched would freeze on the wall. */
function watch_notes() {
	const note = stage.show?.mode === "note" ? stage.show : stage.idle?.mode === "note" ? stage.idle : null
	if (note) watch_note(note.record)
	else stop_note()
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
	watch_frames(el)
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
		if (exclusive_of(stage.show?.kind)) echo()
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
		if (!film_up()) return
		advance_reel()
	})
	el.addEventListener("timeupdate", () => {
		tick()
		// **the film's clock is the row's** (§7.1): a second of it is written, so a
		// hand reads where the film is and a reloaded screen carries on there
		if (exclusive_of(stage.show?.kind)) echo()
	})
	// **the film's bytes will not play** (§7.6): the element's own refusal is the
	// row's `media`, and the room fades to its idle after the beat. Only while a
	// film is what is up: an emptied element's `load()` must not read as a refusal
	el.addEventListener("error", () => {
		if (!film_up()) return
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

/** **The film's own transport, driven at the room** (§7.3: "a film's transport
 *  is the film's") — the room's three controls press this while one owns the
 *  screen, and the bed's element is not touched. The act is an element event, so
 *  the row follows it through [`picture_element`]'s listeners. The hand's own
 *  press of the same two controls is an act at the screen instead
 *  (`./hand.js::present_toggle`), which is where a device is not.
 */
export function present_toggle_here() {
	if (!picture_el) return
	if (picture_el.paused) picture_el.play?.().catch(() => {})
	else picture_el.pause()
}

export function present_step_here(seconds = 10) {
	if (!picture_el) return
	const top = Number.isFinite(picture_el.duration) ? picture_el.duration : 0
	const to = Math.max(0, picture_el.currentTime + (Number(seconds) || 0))
	picture_el.currentTime = top > 0 ? Math.min(to, top) : to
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
		// **whether the floor is empty**, in the row's own shape (§7.5): the one
		// fact the stage needs to choose a bed's **fullscreen player** from its
		// **strip** — a pin is wallpaper, and the player belongs to the screen
		// with nothing pinned (`stage.js::drawn`)
		home: home_of(idle),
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
 * **The screen's idle is drawn** (`docs/vidni.md` §7.5) — **the floor**: the
 * drawing a screen always has under whatever is cast on it. It is a pin drawn by
 * **the same kind table as a cast** ([`draw_truth`]): a note over the bed, a
 * picture full-bleed, a film in its own element, or a list played item by item.
 * The **gear** is the idle channel's *empty* value, which is the same drawing
 * with nothing in it — and an empty floor really is empty, so that branch clears
 * the channels a pin drew and stops the element.
 *
 * **`own`** is §7.6's stale boot: the row's cast is older than two minutes and is
 * not drawn, so a pin that needs the show/bed channel takes it (the room is its
 * idle). Every other caller draws only where the channel is free — a cast is a
 * cast, and a pin that cannot be drawn is given back so the room's emptying
 * draws it.
 */
async function draw_idle(gen = generation, { own = false } = {}) {
	const key = home_key_of(idle)
	const pin = home_of(idle)
	if (pin === "gear") {
		idle_drawn = key
		// **"nothing pinned" is an empty floor** (§7.5): the gear is the idle
		// channel's own value, so drawing it is drawing the floor — and a floor with
		// nothing in it clears what a pin left on the show and bed channels
		set_idle({ mode: "gear" })
		// **the room going quiet leaves the listen too** (`docs/rilti.md` §1):
		// the same fact `draw_bed`'s empty branch owes, from the road that stops
		// the element directly — and `plays` makes a second settle of one listen
		// report nothing, so the two roads cannot double a fact.
		left_bed("stop")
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
	const give_back = () => {
		if (idle_drawn === key) idle_drawn = ""
	}
	const again = () => {
		give_back()
		if (home_key_of(idle) !== key) return false
		return draw_idle(generation, { own })
	}
	// **a pin that moved leaves the drawing it had** (§7.5): a list pin's item is
	// on the show channel and a sound pin's element on the bed's — nothing a pin
	// drew outlives the pin. A record pin of a note or a picture is the idle
	// channel and is replaced where it stands.
	if (stage.show?.pinned) end_show("home", gen)
	clear_pin_bed()
	if (pin.source) {
		// a pinned **reel** (§7.5): a list like any other, from its first picture
		// — and **not the floor** (§7.9): the wire names the list, never its
		// items, so there is nothing for the stage's idle layer to paint until
		// this page resolves one. A cast on the show channel is the cast's; this
		// pin is drawn again when the room empties (`heard`).
		if (!own && row?.show) {
			give_back()
			return true
		}
		set_idle(null)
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
	if (channel_of(truth.kind) === "bed") {
		// **a pin of a sound is the bed's own drawing** (§3, §7.5): the room has
		// one element, so the pin's music *is* the bed, and the floor is empty —
		// the fullscreen player is that pin's content. A cast bed is the cast's,
		// and the pin is drawn again when the room empties.
		if (!own && (row?.bed?.record || listed(row?.bed))) {
			give_back()
			return true
		}
		set_idle(null)
	}
	const ok = await draw_truth(truth, pin.record, pin.kind, { pin: true })
	if (gen !== generation) return again()
	return ok
}

/** **The pin's own bed leaves with it** (§7.5): a pin of a **sound** is drawn on
 *  the bed channel (the room has one element, §3), so a pin that moves to a
 *  picture, a note or the gear takes the element with it. `row`'s bed names no
 *  body here, so what the bed holds is this page's own idle — a cast bed is the
 *  cast's and is left standing. */
function clear_pin_bed() {
	if (row?.bed?.record || listed(row?.bed)) return
	if (!stage.bed) return
	left_bed("stop")
	set_bed(null)
	want = { playing: false }
	bed_now = null
	bed_drawn = ""
	if (get(sound).src) sound_stop()
}

/** **The room's own left arrow, on the bed** (§7.3): this song's beginning — or,
 *  inside the song's first ten seconds, the item before it. The rule is the
 *  fold's (`./press.js::press_act`, `stage.js::left_of`); this is the name the
 *  timeline, the strip and the docs already have for that act — a list's first
 *  item lands at `0:00` (never a wrap, §7.3), and a screen with no list at all
 *  is a single record whose "previous" is nowhere, so it seeks to 0 too.
 */
export const rewind = () => screen_press("prev")

/** **A `skip` is the list's next item** (§7.9) — the fold's answer, pressed
 *  here: a **reel**'s items move on `advance_reel`'s own clock, a screen with no
 *  list steps +10 s (the only thing left to mean, §7.3), and a list's last item
 *  asks for nothing (§7.9's answered question). The screen's `ArrowRight` is
 *  this act (`Vidni.svelte::remote_key`), which is the same one a hand's
 *  `skip` sends.
 */
export const skip = () => screen_press("skip")

/**
 * **The room's own four presses** (`docs/vidni.md` §7.2, §7.3) — the arrows,
 * the ring and the film's strip. This is the fold's **screen road**
 * (`./press.js::press_act`): the device's own facts in, one decision out, and
 * the act written here or on this page's element — never a cue at itself. A
 * hand's bar is the same fold's other road (`./hand.js`), so one state cannot
 * answer two ways (the owner, 2026-12-02: the bar's ⏮ had no ten-second rule,
 * the room's ← did).
 *
 * **`null` is *this press asks for nothing*** — a still over a stopped room, a
 * list's last item, a film at its own end — and the caller therefore does not
 * take the key or press the button: a control that cannot act is not a control.
 * A truthy answer means the press was made.
 */
export function screen_press(verb, opts = {}) {
	const act = press_act(press_state(), verb, opts)
	if (!act) return null
	switch (act.do) {
		case "toggle":
			if (act.channel === "film") present_toggle_here()
			else bed_toggle()
			break
		case "seek":
			sound_seek(act.position, true)
			break
		case "step":
			present_step_here(act.seconds)
			break
		case "skip":
			// **the fold names the place** (§7.2 has no `previous` verb): a list's next
			// item, or a pinned list's first — `press_here` translates the index like any
			// other act (`cue.js::act_of`'s `step_of`)
			press_here("skip", { index: act.index })
			break
		case "start":
			sound_seek(0)
			break
	}
	return true
}

/**
 * **The state a screen's own press is decided against** — the room's truth, not
 * a hand's reading of it: the transport the stage draws (`stage.js::drawn`, the
 * same word `Vidni.svelte` wears, so a film's clock is the film's), the clock of
 * whichever channel owns it, and the bed's list with the item it stands on.
 * `pin` is the home's own flag (§7.5): a pinned list's last item has a next, a
 * cast's does not.
 */
export function press_state() {
	const face = drawn({ bed: stage.bed, show: stage.show, idle: stage.idle, home: home_of(idle) })
	const film = film_up()
	const bed = row?.bed
	const list = listed(bed)
	const clock = film ? get(present$) : get(sound)
	return {
		at: "screen",
		transport: face.transport !== "none",
		film,
		playing: !!clock.playing,
		position: Number(clock.position) || 0,
		duration: Number(clock.duration) || 0,
		list,
		of: list && bed_now?.list ? (bed_now.list.items?.length ?? 0) : 0,
		index: Number(bed?.index) || 0,
		pin: on_idle(),
	}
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
		// **the body that ran out is not a body to resume** (§7.2): the skip is
		// written first, and until its answer draws the next item the row still
		// names this one — a sync in that window would `play()` an ended element
		// from `0:00` (`sound.js::re_ask`'s wrap), and the departure below would
		// then read as one somebody made. The next row's own `want` starts the item
		// it names.
		want = { playing: false }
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
 * **What the record is** — never what the row said. A note is chunk's own view
 * (`props.title` and `body`; the block is never text); every other record's
 * facts come through `@stores/facts`, this page's one door to kurji's
 * `/{id}/facts` — **one ask per record per page session**, and a refusal kept as
 * the session's answer rather than a question each drawing asks again. Its probe
 * is read through the one kind check (`kind_of`). A record that cannot be read is
 * `unknown`, and `shown_of` draws it as words.
 */
async function truth_of(record, kind) {
	if (!record)
		return {
			kind: "unknown",
			error: "unknown",
			said: "The act names no record, so nothing is drawn.",
		}
	if (kind === NOTE) {
		if (TRACE) mark("facts ask", `note/${record}`)
		const view = await note_of(record)
		if (TRACE) mark("facts got", view ? NOTE : "unknown")
		if (!view)
			return { kind: "unknown", error: "unknown", said: "That note isn't here — nothing is drawn." }
		return { kind: NOTE, title: view.props?.title ?? "", body: view.body ?? "" }
	}
	// **the box has no such record** (§7.6): an HTTP refusal is a record that will
	// not play — `unknown`, the word `kind_of` already has for it — and not the
	// same fact as a record the box knows and this screen cannot draw (a
	// `document`: a sentence, and the music plays on, §4)
	const refused = {
		kind: "unknown",
		error: "unknown",
		said: "The box doesn't know that record — nothing is drawn.",
	}
	try {
		// **the facts come through the store, never a fetch of our own**
		// (`./facts.js:74`, `:76` — the session's answers and the asks in flight):
		// the record a bed or a pin draws again costs no second ask, and a `404` is
		// remembered as this page's word instead of being asked once per drawing
		if (TRACE) mark("facts ask", record)
		const facts = await facts_of(record)
		// **the facts are a round trip of their own, and serial before the bytes**
		// (`docs/vidni.md` §8): this line and the next are what say how much of a
		// cast's latency is the record's description rather than its body
		if (TRACE) mark("facts got", facts?.kind ?? "unknown")
		// **`null` is a refusal and a door we never reached alike**, and the store
		// folds both into it (`./facts.js::facts_of` — it never throws, so this is
		// the branch, and the `catch` below is only a belt)
		if (!facts) return refused
		// the one check: the record's own probe row first, the mime second
		const truth = kind_of({ meta: { type: facts.mime, probe: { kind: facts.kind } } })
		// **a full-bleed thing is asked at the rung of the box it paints in**
		// (`docs/vidni.md` §3): a film's stage wears its own `ss=1` rung, a
		// picture the ladder's 2000 — a room is not a 170px gallery cell, and
		// handing a shown picture the facts door's own `POSTER_Q` is exactly
		// the soft, upscaled 500 the owner reported (2026-11-25). Everything
		// else keeps the facts door's key: a sound's cover is blurred behind the
		// room and its 500 rung is deliberate. That key arrives **composed** — a
		// URL, not the door's bare `type=…&max=…` (`./facts.js`'s `poster_at`),
		// which is what an element's `poster` may be handed.
		const poster =
			exclusive_of(truth)
				? VIDEO_STAGE_Q
				: IMAGE_KINDS.includes(truth)
					? PICTURE_STAGE_Q
					: facts.poster
		return { kind: truth, title: facts.name ?? "", poster }
	} catch {
		return refused
	}
}
