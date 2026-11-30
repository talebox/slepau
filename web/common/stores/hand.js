/**
 * **The hand's hold on the room** (`docs/vidni.md` §7.1, §7.2, §7.4) — the hand
 * half of the screen store: the screens this page can see, the one it is
 * attached to, and the reading of that screen's row.
 *
 * **What lives here is everything a hand is**: the roster (`screens$` off the
 * box's `stage` list), the attachment (`attach`/`detach` over `@stores/queue`'s
 * `attached$`), one open reading per screen (`claims`, `open_claim`, `settle`,
 * `claim`), the acts it writes (`press`, `cast`, the bar's own three presses),
 * and the page memory a hold needs (`acts`, `answered`, `holds`, `spoke`,
 * `taken`, `holders$`). **What is not here**: any device's row, element, or
 * drawing — that is `./screen.js`, the page that owns the body. A hand has no
 * element.
 *
 * **One row, and it is state.** A hand's press is translated (`cue.js::act_of`)
 * into the diff of the groups it changes and written as a value, so
 * `Shell.svelte`, `ScreensPanel.svelte`, `Vidni*.svelte`, rilti's bar and the pixel walk
 * keep saying a verb while the wire speaks state. The box answers with the row
 * that stands, and that answer is the freshest reading of that screen this page
 * will get — the presser's row is drawn from it at once (`cue.js::drawn_row`),
 * and "sending…" is derived from the row's own clocks (`cue.js::pending_of`),
 * never from a request somebody has to remember to clear.
 *
 * **The attachment is the hand's and outlives every surface that draws it**
 * (§7.2): one reading per screen per document, refused by nothing but the hand
 * letting go. Surfaces hold references to it (`claim`), the attachment holds the
 * one that matters, and a release gives back only what it took.
 *
 * **The wire is a door, not a socket** (`./wire.js`) — see `./screen.js`'s own
 * note; the same door serves both halves.
 */
import { get, readable, writable } from "svelte/store"
import { CHUNK } from "./resources/chunk.ts"
import { device$ } from "./pose.js"
import {
	CLOCK_TICK_MS,
	GROUPS,
	act_of,
	active_of,
	cast_door_of,
	channel_of,
	claim_up,
	contested,
	drawn_row,
	drawn_rows,
	fresh_rows,
	holder_of,
	listed,
	outranks,
	pending_of,
	row_at,
	row_of,
	witness_of,
} from "../../apps/talebox/cue.js"
import { bar_at, bar_held, item_of, place_of, queue_of, session_key, session_of } from "../../apps/talebox/session.js"
import { cast_of, exclusive_of } from "../../apps/talebox/stage.js"
import { bar_state, press_act } from "./press.js"
import { attach$, bar$, bed_at, beds$, remote$ } from "./bar.js"
import { attached$, queue$, route_music, take } from "./queue.js"
import { ask_of, door$ } from "../../apps/talebox/cast.js"
import {
	pause as sound_pause,
	resume as sound_resume,
	route_sound,
	seek as sound_seek,
	sound,
	stop as sound_stop,
	toggle as sound_toggle,
} from "./sound.js"
import { forget_list, items_of } from "./lists.js"
import { begin, mark, ON as TRACE } from "./cue_trace.js"
import { me, present_step_here, present_toggle_here } from "./screen.js"
import { maybe_request_update, send, subscribeTo } from "./wire.js"

/** **The box's list of the screens that are up** — every `stage/{device}` row
 *  it sent (`Chunk::Stages`), with the screen's `device` folded in beside it.
 *  Freshness is judged above (`fresh_rows`), because the wire **sends this
 *  resource, carrying the list**, when **the row a picker draws** moved
 *  (`db/cue.rs::StageWrite::listed` — the row without the box's stamps, so a
 *  name, an `idle`, a `show`, a screen appearing, a beat's clock and a seek all
 *  re-list it, and a write that only re-stamped a group does not), and never on
 *  every write.
 *
 *  **Opened by the first reader, not by the import** (`./wire.js`): a module
 *  gets its box from whoever backs the wire, and the app does that in the store
 *  the socket lives in — so importing this file before that store would leave a
 *  roster subscribed to nobody. `boot()` (the façade's) is what first reads it,
 *  and the reading lives exactly as long as the picker's list does (a page's
 *  one; a test's room its own). */

/**
 * **The roster row this page already holds, by device** — the roster's notice
 * carries every row (`docs/vidni.md` §7.1, `slepau/chunk/src/socket.rs`), so the
 * two readings a press opens start from it instead of asking for a row the page
 * has in hand: a claim's row (`open_claim`) and a picker's hold
 * (`watch_holders`). `request_on: "undefined"` is what makes that an ask only
 * when the roster has not named the device — a screen the picker keeps after
 * its row left the list, or a page that has not heard the roster yet.
 */
const roster_rows = new Map()
const held_row = (device) => roster_rows.get(String(device ?? ""))

/** **How often the picker re-judges its list on this page's clock**, ms. The box
 *  sends `stage`, carrying the list, when the row a picker **draws** moved
 *  (`db/cue.rs::StageWrite`)
 *  — a beat's clock included, which is what keeps a live screen inside the
 *  window — so a screen that merely went quiet sends nothing: the row ages out
 *  here, against `cue.js::up`'s `STAGE_FRESH_MS`, on a tick rather than a frame. */
const FRESH_TICK_MS = 5_000

/** **The last act this page wrote at each screen** — `{at, by, verb, groups,
 *  title, patch}`. Not a list of requests (there is no request to answer any
 *  more): it is the one fact "sending…" is derived from, by comparing its `at`
 *  with the clock of the group it named (`cue.js::pending_of`) — and the one
 *  fact a press's own **projection** is drawn from before the box answers
 *  (`cue.js::drawn_row`), so the act's group values ride beside its clocks. */
const acts = {}
/** **The row the box answered each press with** — the write's reply is the one
 *  standing row (`slepau/chunk/src/socket.rs`), and the presser never hears its
 *  own `stage/{device}` notice, so this is the freshest reading of that screen
 *  the page will get. `cue.js::outranks` is the one comparison that folds it over
 *  the row it was pressed at, until that row's own stamp reaches the answer. */
const answered = {}
/** A counter a press bumps so every `screens$` reader repaints its own row now
 *  (`answered` above); the value is never read. */
const stamped$ = writable(0)
/** **The second each screen's channel last published, and the box's own sample it
 *  was drawn from** — the hand's one hold ([`hold`]), kept per device and per
 *  **channel**, because a film's clock and the bed under it are two samples
 *  (`cue.js::channel_of`) and a hold must never cross from one to the other.
 *  Page memory, like `acts`/`answered`: it dies with the document. */
const holds = {}

/**
 * **A published second, and the word beside it, only stand while the box's own
 * sample does** — one hold for both folds that publish a bar: the picker's row
 * (`screens$`) and the bar a claim publishes (`open_claim::publish`), over the
 * one arithmetic (`session.js::bar_held`, `docs/ui/rilti.md` §12.19). It was two
 * copies of the same rule in two memories, with the release spelled twice — and
 * the roster's copy exists only because a *detached* screen's row was the fourth
 * fold of that shape and had none (§12.19's frames): a second copy of a rule is
 * a second way to lose it.
 *
 * **The second.** A play/pause is a **word** (`cue_acts.js`: `{bed: {playing:
 * false}}`, `{show: {playing: false}}`), and the box merges it onto the screen's
 * **last clock sample** (`db/cue.rs::BedPatch::onto`/`ShowPatch::onto` move
 * `playing` and leave `position`/`sampled_at`), so the box's answer says *paused
 * at a second that is already 2.6 s old* while the press's own projection drew
 * the right one. `key` is **the box's own sample** of the channel, read off the
 * row this page **heard** — never off the answer alone: the answer is that same
 * merge onto the box's newest sample, which may be a beat this page has not heard
 * yet, and a key read off it walked a claimed bar back `137.889 → 135.296` for
 * one publish. A heard sample — a device's echo, another page's seek — is a new
 * key and is drawn as it is; a merge leaves the heard key alone and is held. The
 * line still remembers the sample the *answer* named, so the echo that later
 * carries that same sample is not a second new key.
 *
 * **The word.** The line holds `playing` too, because the race is the same one: a
 * press projects `playing:false`, the answer merges it onto a stale sample, and
 * an element echo already in flight can land after the answer and publish
 * `playing:true` again for one frame — the owner's *"it happens whenever it
 * decides to, with anything that can play/pause"*. **A row a hand wrote is a
 * word; a device's row is a sample's word** (`holder_of`'s own comparison, §7.4):
 * while a hand's word stands, a sample may not flip it; another hand's press —
 * and this hand's own answer, which is its press said back — is the truth and is
 * held in its turn. A device's own transport press is written with the device's
 * id and is indistinguishable from an echo there; the bar is the hand's word, and
 * the device's clock is still drawn beside it.
 *
 * **One memory, folded by two readings** (§7.1): the claim's own row and the
 * picker's roster are two copies of one device, and the older one folded second
 * takes the line with it — measured on the picker, the roster's row of the
 * screen (the beat it wrote before the press) drew `2.008 s` over a claim's
 * `102 s`, and the claim's own answer then read `101.9` off the line it left.
 * A row older than the last one the line was folded from is therefore answered
 * with what stands, never written.
 *
 * **A hand's own act that names a second is a new measurement of that clock**
 * (`cue_acts.js::act_of`'s `seek`, a `start`, a `skip`'s fresh body, a film's
 * ±10 s), so the hold lets go of that channel and the row goes where the press
 * put it, behind or ahead. An act nobody took is not drawn either (§7.2): a lost
 * flight, or a write `cast` refuses, lets the line go. That release is read here,
 * off `acts` — the act is what the hold is *about*, and a caller made to pass it
 * is a caller that can forget to.
 *
 * Answers the second the row **draws** on this page's clock (`cue_age.js::row_at`,
 * `docs/vidni.md` §6), the one that **stands** (the same number, unless a merge
 * tried to carry the row back inside one sample), and the word that stands with
 * it.
 */
function hold(device, slot, raw, row, now) {
	const line = (holds[device] ??= { bed: null, show: null })
	const flight = acts[device]
	const patch = flight?.patch?.[slot]
	const named = !!patch && typeof patch === "object"
	// **a hand's own act that names a second is a new measurement of that clock**
	if (named && "position" in patch) line[slot] = null
	// **the row this page heard, and the row it draws** (`drawn_row`: the answer
	// outranks it): the answer's sample may be a beat this page has not heard, so
	// the second is compared under the heard one and the line remembers the drawn
	// one — the echo of that same beat is then no new sample
	const heard = row_of(raw)
	const seen = drawn_row(raw ?? null, answered[device] ?? null, null)
	const sample = Number(seen?.[slot]?.sampled_at) || Number(seen?.[slot]?.position) || 0
	const key = heard ? Number(heard[slot]?.sampled_at) || Number(heard[slot]?.position) || 0 : sample
	const drawn = row_at(row?.[slot], row, now)
	const line_ = line[slot]
	// **the word, on the same line as the second**: a hand's word stands until a
	// hand says another; a sample's word may not move it. `owed` is the press still
	// on its way — its projection is what `drawn_row` folded into `row`, so the
	// drawn word is the hand's. The answer is this hand's own word said back (a hand
	// row, and the line's author), so it neither flips nor releases it.
	const drawn_word = !!row?.[slot]?.playing
	const from = String(row?.by ?? "")
	const author = String(line_?.by ?? "")
	const person = !!from && from !== String(device) && from !== author
	const owed = named && "playing" in patch && !flight.lost && !flight.stamps
	let hand = !!line_?.hand
	let by = author
	let playing = drawn_word
	if (flight?.lost) {
		// **an act nobody took is said, never drawn** (§7.2): the box's word stands
		line[slot] = null
		hand = false
		by = ""
	} else if (owed || person) {
		hand = true
		by = from
	} else if (hand) {
		playing = !!line_.playing
	}
	// **a row older than the line is not news** (§7.1): the picker's roster and the
	// claim's own row are two readings of one device, and the older one folded
	// second — the roster's copy of the screen arriving after the press had drawn —
	// walked the second back and took the line with it. The answer is what stands.
	const at_row = heard ? Number(heard.at) || 0 : 0
	if (!flight?.lost && line_ && at_row < line_.row_at) return { drawn, held: Number(line_.at) || 0, playing: !!line_.playing }
	// **a word press on its way outranks a sample that lands before its answer**
	// (§7.2): the element's echo of the state *before* the press used to reach this
	// page a round trip late, behind the answer; a notice carries its row now, so
	// the echo can land first — and its second is one the person's press already
	// drew past. The press's drawing stands until the box answers its word; the
	// answer's own sample is then the key a later echo is compared with
	// (`bar_held`). A republish of the same row is the projection itself, not a
	// sample landing after it (`at_row` did not move), so only a newer row holds.
	// The line moves onto the sample that landed, so the answer's own row (that
	// same sample) is not read as a second measurement when it follows.
	if (owed && line_ && at_row > line_.row_at) {
		line[slot] = { ...line_, key, sample: sample || key, row_at: at_row }
		return { drawn: Number(line_.at) || drawn, held: Number(line_.at) || 0, playing }
	}
	// **the sample the line stands on is either one it drew from** — the heard one
	// it stands on, or the drawn one the box's answer named: the echo that later
	// carries the answer's own beat is not a new measurement
	const stood = !!line_ && (sample === line_.sample || key === line_.key)
	const held = bar_held(stood ? { key, at: line_.at } : line_, key, drawn)
	line[slot] = { key, sample: sample || key, at: held, playing, hand, by, row_at: at_row }
	return { drawn, held, playing }
}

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
 *  hand's own in-flight act and the box's answer to its last write (`cue.js::
 *  drawn_rows` folds both), so the presser's row — which never hears its own
 *  notice (`common/src/socket.rs` skips a value its own socket sent) — is right
 *  in milliseconds. */
export const screens$ = readable([], (set) => {
	let rows = []
	// a fresh start is a fresh page's roster: a room that is gone must not seed
	// the next one's readings (`held_row`)
	roster_rows.clear()
	const push = () => {
		const mine = get(device$)
		// **a hand with no name yet has no room to offer** (the same guard
		// `@stores/screen_door::marks_of` keeps, and `cue.js::cast_door_of`'s too):
		// every filter below is *not me*, and an empty name filters nothing — the
		// picker would stand this page's own device up as a screen whose press
		// claims itself, attaches, pauses the palm and sits in `landing` for 45 s.
		// An empty list is the one that waits: `device$`'s own subscription calls
		// this again the moment the boot settles the name.
		if (!mine) return set([])
		// **a lost act is said, never drawn** (§7.2) — the roster's rows obey the
		// same deadline the claim does (`pending_of`'s one beat): a picker's row
		// would otherwise wear a press nobody took, and its glyph and the card's
		// sentence (*the screen didn't take it*) would be two states
		const now = Date.now()
		const heard = new Map(rows.map((row) => [String(row?.device ?? ""), row]))
		for (const [device, act] of Object.entries(acts))
			if (pending_of(act, heard.get(device) ?? null, now)?.lost) act.lost = true
		const list = drawn_rows(rows, answered, acts)
			.filter((row) => row?.device && String(row.device) !== mine)
			// **a second that went backwards is held** ([`hold`]): the box's answer to a
			// pause merges the word onto its last sample, so the row is published at the
			// second that stood until the screen's own echo moves the sample
			.map((row) => {
				const device = String(row.device)
				// **whichever channel the row draws** (`cue.js::channel_of`), held on its own:
				// a film's `show` is a sample like the bed's, never the same one
				const slot = exclusive_of(row?.show?.kind) ? "show" : "bed"
				const channel = channel_of(row)
				const { drawn: at, held, playing } = hold(device, slot, heard.get(device) ?? null, row, now)
				if (held === at && playing === !!channel.playing) return row
				// **the held second is re-anchored on this page**, exactly as `drawn_row`
				// re-anchors a clock it moved: the row is as old as this publish, and its
				// group is the second that stood rather than the older one the merge left
				if (held !== at) {
					const group = { ...channel, position: held, sampled_at: now, playing }
					return { ...row, [slot]: group, heard_at: now, age_ms: 0 }
				}
				// **a held word alone** changes no clock: the row keeps its own sample
				// and its own age, and only the glyph's word is the line that stood
				return { ...row, [slot]: { ...row[slot], playing } }
			})
		set(fresh_rows(list, Date.now()))
	}
	const stop = subscribeTo(CHUNK.stages, { init_with: [] }).subscribe((next) => {
		// **when this page heard each row**: the box serves its own `age_ms`
		// (`db/cue.rs::Stage::json_at`), and the page carries that age forward on its
		// own tick (`cue.js::age_of`) — the reader's clock is never subtracted from a
		// writer's, so a screen whose clock is wrong is still a screen that is up
		const heard = Date.now()
		rows = (Array.isArray(next) ? next : []).map((row) =>
			row && typeof row === "object" ? { ...row, heard_at: heard } : row,
		)
		roster_rows.clear()
		for (const row of rows) if (row?.device) roster_rows.set(String(row.device), row)
		push()
	})
	// **the press paints its own row now**: the box answers the write, and the
	// answer is folded over the roster at the speed of the press (`answered`) —
	// the row the presser holds, which its own `stage/{device}` notice skips.
	const stop_stamp = stamped$.subscribe(push)
	// **a bed's list landed, or was forgotten** — `@stores/bar`'s cache is the one
	// resolution (`bed_at`), and a roster that did not repaint when it landed would
	// leave a record's own face asking (`playing_on`) until the next wire beat:
	// a screen cast an album is followed the moment its item is read
	const stop_beds = beds$.subscribe(push)
	// **a hand is never offered itself** — and this page only knows its own name
	// once the boot settled it, so the list is re-judged when it does
	const stop_device = device$.subscribe(push)
	const beat = setInterval(push, FRESH_TICK_MS)
	return () => {
		clearInterval(beat)
		stop()
		stop_stamp()
		stop_beds()
		stop_device()
	}
})

/** Ask the box again for the screens that are up — a picker opening is exactly
 *  the moment a stale list would offer a screen that went away. */
export const refresh_screens = () => maybe_request_update(CHUNK.stages)

/** **Is there a cast door anywhere?** — the one word a press that cannot act
 *  must not wear (`cue.js::cast_door_of`), kept in `@stores/talebox/cast.js`
 *  so a record page can read it without this store's socket. Recomputed on the
 *  one fact that decides it: the screens that are up. **The hand's attachment
 *  is not one** — attached is not *cannot act*, a press on another record says
 *  *put this on that screen instead* — so this store is re-derived by every
 *  roster push (and the freshness tick) and never poked by a press. */
const tell_door = (rows) => door$.set(cast_door_of(rows, { me: get(device$) }))

/**
 * **Open the hand's room** — the two facts every page that draws a bar or a
 * picker needs live whatever surface is mounted: **the cast door** (is there a
 * screen at all, §7.12) and the roster behind it. Called once by the façade
 * (`./screens.js`), which is also the module that backs `./wire.js` and
 * `./lists.js` with the app's own stores; the release it hands back is for a
 * test's room, which opens and closes one.
 */
export function boot() {
	const stops = [screens$.subscribe(tell_door)]
	return () => {
		for (const stop of stops.splice(0)) stop()
	}
}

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

/** Nominate one record (or one real) for the picker. The ask is `ask_of`'s one
 *  body (`@stores/talebox/cast.js`) — the same five fields `ask_cast` writes to
 *  `ask$`, so the card and the picker cannot speak different asks — and a
 *  record with no id and no session nominates nothing: an album published as a
 *  reel is a session, and the corner act nominates it when there is no screen
 *  to send it to yet. */
export function nominate({ record = "", kind = "", title = "", session = null } = {}) {
	const nom = ask_of({ record, kind, title, session })
	if (!nom) return null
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

// **a bed's list landing, or a refusal, repaints every claim's reading**
// (`@stores/bar::beds$`): the item's words are this publish's, and a read that
// landed is news about the bar — the same one resolution (`bed_at`), fanned out.
beds$.subscribe(() => {
	for (const publish of Object.values(publishers)) publish()
})

/** My own last write per screen, the **box's** stamp of it — what "another hand
 *  took it" is later *than*. */
const mine_at = {}
/** When this page last saw itself on the row, in **this page's** clock — the hold's
 *  own age, so authority is not a box stamp subtracted from a page clock. */
const mine_seen = {}
/** Screens another hand has taken from this one, sticky. */
const taken = {}
/** **Who last spoke at each screen that was not the screen** (§7.4) — the
 *  author of the last hand-written act and **the page-clock instant its row was
 *  read** (`cue.js::seen_at`), kept here because the row's `by` is the
 *  *device's* on every clock beat: a hold must outlive the echo that follows
 *  it. Page memory, never a wire field — and never a box stamp, which is not on
 *  this page's clock. */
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
 * `cue.js::pending_of`'s, and the projection `cue.js::drawn_row` is this
 * module's). The act's group values ride beside its clocks for exactly that
 * projection; nothing else about this page's presses is a surface's business.
 */
export const flight_of = (device) => acts[String(device ?? "")] ?? null

/**
 * **Watch the rows of the screens a picker is showing** — the list's own
 * subscription, kept in step with the rows on screen: a device that drops out is
 * released (and its entry dropped), a new one is subscribed, and the same device
 * twice costs nothing. An empty list — a closed picker — releases everything.
 *
 * **A hold starts from the row the roster already carried** (`held_row`): the
 * picker is drawn from those rows, so reading each `stage/{device}` again would
 * ask for an answer the page is holding (the owner's trace, 2026-11-30). The
 * subscription stays for the row's own notices — a beat, another hand's press —
 * and asks (`request_on: "undefined"`) only for a device the roster has not
 * named, like the screen the picker keeps after its row left the list.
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
		const sub = subscribeTo(CHUNK.stage(device), {
			init_with: held_row(device),
			request_on: "undefined",
		})
		const stop = sub.subscribe((raw) => {
			const row = row_of(raw, raw?.heard_at)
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

/** **Write a hand's press** — translated, stamped with this device and the
 *  clock the press happened at, and remembered so the strip can say it is on
 *  its way.
 *
 *  **`opts.row` is the state the press was made in, when the caller has it and
 *  this page does not.** A card's list of screens offers a transport for a screen
 *  no hand is attached to (`ScreensPanel.svelte`'s rows), and a `claim` is what usually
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
 *  (`drawn_row`) and the beat's deadline (`pending_of`), and the box's own
 *  answer in `answered` — the reply is the standing row, and the tick a claim
 *  draws it from (`stage/{device}`) is the frame its own socket skips.
 */
function press(device, verb, opts = {}) {
	const reading = opts.row ?? heard_of[device] ?? null
	if (reading && !claim_up(reading)) return Promise.resolve(null)
	const row = opts.row ?? drawn_row(rows_of[device] ?? null, null, flight_of(device)) ?? null
	const act = act_of(verb, { ...opts, at: Date.now(), by: me(), row })
	if (!act) return Promise.resolve(null)
	const groups = GROUPS.filter((group) => group in act)
	const patch = {}
	for (const group of groups) patch[group] = act[group]
	const flight = {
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
	// **the one row a hand writes** (§1, §7.10): a stage act at the screen. A pose
	// is the device's own word — `@stores/pose::say` speaks for this page's own
	// device, and the box refuses a pose whose author is not the device it is
	// addressed to (`slepau/chunk/src/socket.rs`), so `pose/{device}` has no other
	// author and this store has no pose verb to write.
	const resource = CHUNK.stage(device)
	// **the act leaves** (`docs/vidni.md` §8): the frame's own clock starts here,
	// and the answer's line (`act acked`) is its round trip. Nothing is printed
	// unless the trace was asked for (`./cue_trace.js`).
	if (TRACE) mark("act sent", resource)
	return new Promise((resolve, reject) =>
		send(
			{ resource, value: JSON.stringify(act) },
			(v) => {
				const next = row_of(v)
				// **what the box made of it** — the box's own stamps on the row it
				// answers with, so this line and the screen's `heard screen` line can
				// be lined up by `bed.at`/`show.at` (the two pages share no clock).
				if (TRACE)
					mark(
						"act acked",
						resource,
						`row.at=${next?.at ?? 0}`,
						next?.bed?.at ? `bed.at=${next.bed.at}` : "",
						next?.show?.at ? `show.at=${next.show.at}` : "",
						`age=${Number(next?.age_ms) || 0}ms`,
					)
				// **the box's answer outranks the roster** (`cue.js::outranks`): the
				// reply carries no `device`, so this is where one is spliced in, and a
				// stale answer (the row on the box is older than one this page has
				// drawn) never walks a row backwards
				if (next) {
					if (outranks(next.at, answered[device]?.at)) answered[device] = { ...next, device }
					// **the act's own landing stamp**: this answer is the box's row when it
					// accepted the act, so each group's witness here is the stamp that says
					// "mine is drawn from here on". A second press may have replaced the
					// flight already — its answer is its own.
					if (acts[device] === flight) {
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
 *  twice (`cue.js::drawn_row`). */
const rows_of = {}
/** The stamp of the row each claim last put on the cue trace, so a re-read of a
 *  row already printed is not a second line (`./cue_trace.js`). */
const traced_at = {}
/** **The row the box last said**, unprojected — the only one a write may be
 *  refused by (`cue.js::claim_up`): a row this page projected is fresh by its
 *  own act, and a dead screen would look alive to its own press. */
const heard_of = {}

/** **The second the palm's element is at**, when the act a press is about to
 *  write names the very body that element holds — the queue's own item for a
 *  `load`, the record itself for a `play`.
 *
 *  **A move keeps its second** (`docs/vidni.md` §7.2): a hand that sends what it
 *  holds — the panel's `Cast`, a page's own cast, `hand_over` — means *carry on
 *  there*, and `cue_acts.js`'s `load`/`play` name the second only when their
 *  caller has one. This is the caller having it, once: a press that brings its
 *  own body (`screen_door::take`'s `carry: false`) writes its act without the
 *  handover beside it, and the screen started the item at `0:00` for it (the
 *  owner, after the #322 handover: *pressing the screen's row hands it back and
 *  the song restarts at 0 instead of the palm's live second*).
 *
 *  A press about **another** body answers `null`, which is the act's own
 *  `position: 0`: a body the hand is not holding starts at its first second.
 *  The second is `sound.position`, the element's own (`sound.js:219`, `:231`),
 *  never an extrapolation — and it is read off the paused element too, because
 *  the pause a door's `attach` makes is the same body at the same second.
 */
function held_second(verb, want, held) {
	const id = String(held?.id ?? "")
	if (!id) return null
	const names =
		verb === "play"
			? String(want?.record ?? "")
			: verb === "load"
				? String(item_of(want?.session)?.id ?? "")
				: ""
	return names && names === id ? held.position : null
}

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
	// **the state the press was made in**, read before anything in this call can
	// move it: a cast that names the body the palm's element holds is a *move* of
	// that body, and a move keeps the second it was at (`held_second`, and a
	// press that brings its own body — `ScreensPanel.svelte:671`'s `Cast`, a
	// page's own cast — used to name no second at all, so the screen started the
	// item at `0:00`)
	const held = get(sound)
	const position = opts.position ?? held_second(verb, opts, held)
	const want = {
		record: String(opts.record ?? ""),
		kind: String(opts.kind ?? ""),
		session: opts.session ?? null,
		position,
		name: String(opts.name ?? ""),
		present: String(opts.present ?? ""),
		home: opts.home ?? null,
		title: String(opts.title ?? opts.session?.title ?? ""),
		// **the press's own place, when it has one** (§7.3): a `skip` that names an
		// index is a step *to* it, which is the only "back" the wire has
		index: opts.index ?? null,
		// **the list's length, when the presser has it** (§7.9): a `skip` at the
		// last item asks for nothing — `act_of` refuses the step past the end rather
		// than naming an item nobody holds
		of: Number(opts.of) || 0,
		// the row the surface read, for a screen this hand is not attached to
		row: opts.row ?? null,
	}
	// **the state the press was made in**: `skip` steps the index the hand read,
	// and the row it read is the claim's own (the store keeps the last one it
	// published, never a session of its own)
	// **a press starts a chain** (`docs/vidni.md` §8): every act this hand writes
	// comes through here — a page's cast, rilti's bar, the palm's body moving to a
	// screen — so this is the one line the rest of the hand's numbers are read from.
	if (TRACE) begin("press", "cast", verb, want.record || want.present || want.session?.key || "", `→ ${device}`)
	const pressed = press(device, verb, want)
	// **a cast to a list asks it again** (`docs/vidni.md` §7.2): the owner's copy
	// may have been edited since this page resolved it, and a press naming the
	// list is the page's own word that it wants the list's current shape. The
	// queue's own `load` comes through here too, so a list started after an edit
	// is the edited one.
	if (want.session?.key) forget_list({ kind: want.session.kind, source: want.session.key })
	// **a cast that names a body makes the screen the hand's** (the owner's fork 1:
	// *"a cast to a screen makes it the screen you're on"*) — `load`, a `play` that
	// names a record, **and `present`**: a picture given to a screen is a cast like
	// any other, and the attachment is what gives it the destination memory a song
	// has (`ScreensPanel::cast_asked`, and `hand_over` beneath it keeps the palm's
	// own body from being silenced by it).
	if (verb === "load" || (verb === "play" && want.record) || verb === "present") {
		if (device) attach(device)
	} else if (verb === "stop") {
		// the screen going home is this hand letting go of it
		detach()
	}
	return pressed.catch((why) => {
		// a write the box would not take is not in flight — the panel says why
		delete acts[device]
		// …and a hold its word never landed is no line either: the box's own row is
		// the truth again, not the word the press projected (`hold`)
		delete holds[String(device ?? "")]
		publishers[device]?.()
		stamped$.update((n) => n + 1)
		throw why
	})
}

/**
 * **The palm's body goes where the hand goes** (`docs/vidni.md` §7.2, §7.5) —
 * the one seam every door's press runs beside `attach`, so a hand carrying a
 * song onto a screen brings it along instead of leaving silence behind.
 *
 * **`attach`'s pause is only half a handover** (§7.2): the bar becomes the
 * screen's and this element goes quiet, which is right for a palm holding
 * nothing and for one holding a *paused* body — that paused body is exactly
 * what `detach` hands back. But a palm that is **playing** is a body on its
 * way somewhere, and pausing it in place stops the song a person pressed to
 * move: the room showed silence neither end had asked for.
 *
 * **The rule, and what it refuses to do**:
 *
 * - nothing playing, or nothing this element can name (`!playing || !id`):
 *   nothing moves, and `attach`'s own pause stands — the body the palm's row
 *   still draws (`Screens.svelte`).
 *   `attach`'s pause, which keeps it here with a row (`Screens.svelte`); the
 *   empty kind is the bed's, the way `screens.js`'s cast fold reads it.
 * - a destination that is **already actively playing** (`cue_read.js::active_of`
 *   — a bed making a sound, or a film of its own): a move is not a takeover, so
 *   the screen keeps what it has and the palm is only paused.
 * - otherwise — a paused screen and an empty one are both fair game, §7.5:
 *   **one act** at that device — the list the palm is playing, or the record it
 *   holds, **with the palm's own second** (`cue_acts.js`'s `load` and `play`,
 *   whose caller is `cast` and whose rule is `hand.js::held_second`).
 *   Two acts — a `play` and then a `seek` — lost the second: a screen only seeks
 *   when a *patch* names one (`screen.js:801`, `:885`), and a seek that lands
 *   while the element is still loading is applied to nothing, so the song
 *   started at 0 (the owner, 2026-12-03). That second is not an argument this
 *   function passes: `cast` reads it off the act's own body (`held_second`), so
 *   the `Cast` press that brings its own body keeps it too (the owner, after the
 *   #322 handover). `sound.position` is the element's own second (`sound.js:219`,
 *   `:231`), never an extrapolation: `row_at`/`bar_at` read a *sample*, and a
 *   hand has no element to sample.
 * - **a list goes back as the list** (`@stores/queue`'s own item): the palm
 *   playing the queue's track is carrying a *session*, and a `play` names a
 *   record — a bed is a list **or** a record (`cue_acts.js:116`), so a lone play
 *   turned the screen's list into one record. The owner, 2026-11-29: after a
 *   take and a press back, the panel drew no `Take it with me` until a `Cast`
 *   reloaded the list — the bed the press exists for was gone. So the move is
 *   the session, in the `load` the panel's `Cast` writes too (the same fold,
 *   `ScreensPanel.svelte:671`); `play` stays the verb for a body that is not the
 *   queue's (a voice note, a clip, one record of the shelf).
 * - and then the palm is **empty, not paused** (`sound.js::stop`, `:884`):
 *   `stop` sets `EMPTY` (`:115-132`), and that is the whole of what "the song
 *   moved" means. A refused write rejects (`cast`), and a move the box would not
 *   take leaves the palm exactly as it was — the body plays on here.
 *
 * **Why a door runs this on the near side of `attach`** (`screen_door.js::
 * take`): `attach` ends in `sound_pause()`, and a pause is a store write
 * (`sound.js:218`) — the state read here is the state the press was made in, and
 * read a pause too late the palm would look like a body that was never playing.
 * Nothing is written before the claim has happened, and `cast` attaches the
 * screen itself (`hand.js:640`) before its answer comes back — so the acts land
 * at a screen the hand is already on.
 */
export function hand_over(device) {
	const key = String(device ?? "")
	if (!key) return Promise.resolve()
	const held = get(sound)
	if (!held.playing || !held.id) return Promise.resolve()
	// **a film is not handed to a bed** (`stage.js::cast_of`): its act is
	// `present`, and a `play` naming it would write a bed whose body the stage
	// reads as silent — a kind the screen cannot clock, and the palm's body gone
	if (cast_of(held.kind || "audio").act !== "play") return Promise.resolve()
	const row = (get(screens$) ?? []).find((one) => String(one?.device) === key) ?? null
	if (active_of(row)) return Promise.resolve()
	// **the palm's body *is* the session's item** (`ScreensPanel.svelte:308`'s
	// `in_queue`): a tail entry (`queue.js:33`) or an index past the wire's
	// `SESSION_ITEMS_MAX` is not the session — that body goes as the record it is
	const session = session_of(get(queue$))
	const act =
		session && String(session.items[session.index]?.id ?? "") === String(held.id)
			? cast(key, "load", { session })
			: cast(key, "play", {
					record: held.id,
					kind: held.kind,
					title: held.title,
				})
	return act
		.then(() => sound_stop())
		// **a refused write is not a move**: the palm keeps its body (`cast` rejects)
		.catch(() => {})
}

/** **The attachment's own reference to a reading** — one open claim while the
 *  hand is on a screen, so the bar's echo is not a surface's to lose. */
let holding = null

/**
 * **Attach the hand's bar to a screen** (§7.2) — one press: the bar becomes the
 * screen's and the hand's own element goes quiet. Its own music is not lost,
 * only paused; detaching hands the bar back to it — **and a body that was
 * playing has already moved there** ([`hand_over`], which every door runs beside
 * this one), so the pause here is the fallback for a palm that is moving
 * nothing.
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
	// **and the bar's own line is fresh too** (`hold`): the word and the second it
	// held were the previous reading's, and the screen may have moved since — as is
	// the answer those were folded over, which is a write this reading made
	delete holds[key]
	delete answered[key]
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
	// **the row's second is on the page's clock too** (`cue.js::row_at`, the same
	// arithmetic the bar's clock is drawn with): adopting a session at a screen
	// whose clock is off does not hand the hand a second the room never played
	return take(queue, row_at(bed, held?.stage))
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
 *  repaint — and hand back the one way to stop it. **It starts from the row the
 *  roster already carries** (`held_row`: the notice's value is the read's
 *  answer), so a press on a screen the picker just drew needs no row read; only
 *  a device the roster has not named asks (`request_on: "undefined"`), which
 *  is where the landing bar (`waiting for the screen…`) is honest. */
function open_claim(device) {
	let state = null
	/** **Whose hand this reading is** — read once, when the reading opens, and
	 *  never again. A browser's device id is constant, so this is the same word
	 *  every row; a page that plays two of them (a test's room) has to pin it, or
	 *  a row delivered while the other half is acting would be read as that
	 *  half's own and a hand's press would look like another hand's takeover. */
	const mine_id = me()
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
	/** **The second this reading publishes is the hand's one hold** ([`hold`]) —
	 *  nothing here keeps a second of its own: a bar's second is a *drawing*, and
	 *  the picker's row draws the same sample through the same memory
	 *  (`docs/vidni.md` §7.1, `docs/ui/rilti.md` §12.19). */
	const publish = () => {
		if (stopped) return
		// **the row the box holds, then the row this hand draws** (§7.1): the
		// presser never hears its own `stage/{device}` notice (`common/src/socket.rs`
		// skips the value its own socket sent), so the box's answer to its last write
		// outranks the roster (`cue.js::outranks`), and the act still in
		// flight is projected over it (`cue.js::drawn_row`) — a press is on the
		// glass at the speed of a press, and the projection is a no-op the moment
		// the echo catches up.
		const seen_row = quiet ? null : drawn_row(state, answered[device], null)
		// **"sending…" is derived from the row the box holds**, never from the
		// projection: a projected group would answer the act at once. An act
		// nobody answered inside a beat is *lost*, said (`cue.js::LOST_SAID`) —
		// deleting it here was what hid a dead screen's press.
		const want = quiet ? null : pending_of(acts[device], seen_row, Date.now())
		// **an act nobody took is said, never drawn** (§7.2): the lost act is marked
		// on the flight so `drawn_row` stops projecting it, and the glass goes back
		// to the row the box holds — the glyph and the sentence cannot say two
		// states then (a press still on its way *is* drawn: the sentence sends it).
		if (acts[device]) acts[device].lost = !!want?.lost
		const drawn = quiet ? null : drawn_row(seen_row, null, acts[device])
		heard_of[device] = quiet ? null : seen_row
		rows_of[device] = quiet ? null : drawn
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
		const held_by = seen && contested(seen) && seen.from !== mine_id ? seen.from : ""
		// **a take and a hold expire with authority** (§7.4): a sentence about a
		// hand that stopped speaking half an hour ago is not news about this screen
		if (taken[device] && !contested(taken[device])) delete taken[device]
		if (mine_at[device] && !contested({ at: mine_seen[device] })) {
			delete mine_at[device]
			delete mine_seen[device]
		}
		claimed$.set({
			device,
			// the row, under the name every surface knows (`ScreensPanel.svelte` draws
			// `$claimed$.stage`), as this hand draws it — never the stale echo
			stage: quiet ? null : drawn,
			mine: !quiet && !!drawn && drawn.by === mine_id,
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
		// **the list behind the bed, read at its owner once and kept** (§7.2): the
		// cache is `@stores/bar`'s ([`bed_at`], one entry per `kind:source`), so this
		// publish and the bar's own fold draw one item, and a roster of screens on
		// one album is one read. `held.state` is the word a bar says while the read
		// is out (`unresolved`) or could not answer (`gone`).
		const held = listed(bed) ? bed_at(bed, bed.index) : null
		const list = held?.list ?? null
		const item = held?.item ?? null
		// **a bare bed still has a body** (the owner's report, *“Rilti's player
		// still don't show cover for cast music”*): a single record has no list to
		// name it with, and the row's own `record` is the id the bar wears.
		const id = String(item?.id ?? bed.record ?? "")
		// **the top channel's own clock** (§7.3): a film owns the screen and the
		// bar's transport, so its `show` sample is carried beside the record —
		// `@stores/bar` reads it only while `exclusive_of(kind)` says a film is up.
		const show = drawn.show
		const film = !!show && exclusive_of(show.kind)
		// **The sample's instant is this page's clock** (`cue.js::row_at`,
		// `docs/vidni.md` §6) — the same arithmetic a room's own row is drawn with
		// (`Screens.svelte`), so the claimed bar and the room's list cannot draw two
		// seconds. **Never `sampled_at` against `Date.now()`**: that is two machines'
		// clocks subtracted, and a screen an hour ahead froze the bar's clock at its
		// sample for the whole of a song. **The row it folds is the drawn one** — the
		// box's freshest answer while the roster is behind, and, while an act is on
		// its way, the projection, which is as old as the press (`drawn_row`): a
		// play on a paused row starts at the second the bar was showing, not at the
		// age of the pause it was drawn over.
		const now = Date.now()
		// **the bar's second is the page's arithmetic, held to the box's own sample**
		// ([`hold`]): the release is that mechanism's, a seek being a new measurement.
		// The word beside it is the same line's: a play/pause projects its word, and
		// an answer or a sample echo may not flip it back (§7.1, §7.2)
		const bed_line = hold(device, "bed", state, drawn, now)
		const show_line = film ? hold(device, "show", state, drawn, now) : null
		remote$.set({
			device,
			name: drawn.name || device,
			// **the list, in the one spelling a bar compares** (`session_key`): `kind:key`,
			// so a hand's own queue and the screen's list are the same word when they
			// are the same album
			session: list ? session_key(list.kind, list.key) : "",
			// **the bed's list, as a reference** (`{kind, source}`) — the wire's own two
			// fields, carried so `@stores/bar` can say *not yet* (and read the item
			// itself) instead of reading a list bed's empty `id` as *nothing at all*
			list: listed(bed) ? { kind: String(bed.kind), source: String(bed.source) } : null,
			index: bed.index,
			title: String(item?.title ?? ""),
			artist: String(item?.artist ?? ""),
			place: list ? place_of({ ...list, index: bed.index }) : "",
			of: list?.items?.length ?? 0,
			position: bed_line.held,
			duration: bed.duration,
			playing: bed_line.playing,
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
						position: show_line ? show_line.held : 0,
						duration: film ? Number(show.duration) || 0 : 0,
						playing: show_line ? show_line.playing : false,
					}
				: null,
			// **where a released screen lands, and why nothing played** (§7.5,
			// §7.6): the row's own `idle` and `error`, so the card says them off
			// the same derivation the slot draws (§7.13)
			home: drawn.idle,
			error: drawn.error,
		})
	}
	const sub = subscribeTo(CHUNK.stage(device), {
		init_with: held_row(device),
		request_on: "undefined",
	})
	const stop = sub.subscribe((raw) => {
		const row = row_of(raw, raw?.heard_at)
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
		// **the row this hand re-read after its own act** (`docs/vidni.md` §8): the
		// reply already carried it, so this line is the *second* reading — a whole
		// round trip the page spends on a row it holds. While a chain is live a
		// line every ~15 s is the screen's beat, not a press.
		if (TRACE && traced_at[device] !== row.at) {
			traced_at[device] = row.at
			mark(
				"heard hand",
				`by=${row.by}`,
				`age=${Number(row.age_ms) || 0}ms`,
				`row.at=${row.at}`,
				row.bed?.at ? `bed.at=${row.bed.at}` : "",
			)
		}
		// **a single-device read names no screen, and `drawn_row` folds a row**
		// (`cue.js::drawn_rows` drops a row with no `device`): the claim's own row is
		// spliced in exactly where a press's answer is (`press`), or the one row
		// this reading exists for would be folded away and the bar would draw
		// `landing` — *waiting for the screen…* — on a screen it is reading fine.
		state = { ...row, device }
		const held = holder_of(row, device)
		if (held.from) spoke[device] = { from: held.from, at: held.at }
		if (mine_id && row.by === mine_id) {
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
		// — and **the row as this page draws it**, so an act on its way is a clock
		// this page carries: a projected start is playing before the box's row says
		// so, and the second it started must climb until the echo lands
		const shown = rows_of[device]
		const film = !!shown?.show && exclusive_of(shown.show.kind) && shown.show.playing
		if (shown?.bed?.playing || film) publish()
	}, CLOCK_TICK_MS)
	// **Coming back asks for the row again** (`docs/vidni.md` §6): a hidden page
	// can miss a ping; the row is state, so a re-read is the repair — and it
	// draws nothing, because nothing changed.
	const reread = () => {
		if (globalThis.document?.hidden) return
		maybe_request_update(CHUNK.stage(device))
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
		delete holds[device]
		delete answered[device]
		// **the claim's own memory goes with it**: an act nobody answered is this
		// reading's, and a screen this hand let go of owes it no sentence
		delete acts[device]
		claimed$.set(null)
		remote$.set(null)
	}
}

/**
 * **The film's transport, pressed from a hand** (§7.3: a film's transport is
 *  the film's) — a hand has no element: the film is on the television, so the
 *  same two presses, given the screen's `device`, are acts at that screen
 *  instead (`cue.js::act_of`'s `present_toggle`/`present_step`: the `show`
 *  group's own clock as a patch), and the device obeys them through
 *  `./screen.js::film_clock`. With no device (a press on the screen itself) the
 *  element is this page's, and the device's own half takes it.
 */
export function present_toggle(device = "") {
	if (device) return cast(device, "present_toggle")
	return present_toggle_here()
}

export function present_step(seconds = 10, device = "") {
	if (device) return cast(device, "present_step", { position: Number(seconds) || 0 })
	return present_step_here(seconds)
}

/**
 * **A transport press goes where the bar's truth is** (`docs/vidni.md` §7.2,
 * §7.3) — the bar's four presses are **one fold** (`./press.js::press_act`),
 * and this is its hand's road: a **cue** at the screen while attached (the
 * device obeys it, `./screen.js::screen_press` is the same fold's other road),
 * or this hand's own element while detached. **The fold decides; this file only
 * spells the decision** — which is why one state cannot answer one way on the
 * phone and another on the television (the owner, 2026-12-02: the bar's ⏮ had
 * no ten-second rule, the room's ← did).
 *
 * **The top channel wins** (the surface audit, 2026-11-27): while a **film**
 * owns the screen its own clock is the bar's, so the pill's play/pause and the
 * seek are the film's acts — the bed's `play`/`pause` cannot act under a film,
 * which was the phone and the TV disagreeing. A still keeps the bed's
 * transport: the music is still playing under it. And a screen with **no
 * transport at all** (`bar.transport`: the gear, a still over a stopped room)
 * has nothing to press — the fold's `null` is the press that is not made.
 *
 * The launcher's corner (`Shell.svelte`) and home's strip (`Home.svelte`) draw
 * the same pill, so the four presses are spelled here — once, beside the acts
 * they name. `@comps/SoundPill` only says a verb.
 */
function bar_act(verb, opts = {}) {
	const bar = get(bar$)
	const act = press_act(bar_state(bar), verb, opts)
	if (!act) return Promise.resolve()
	switch (act.do) {
		case "toggle":
			if (act.channel === "film") return Promise.resolve(present_toggle(bar.device)).catch(() => {})
			if (act.channel === "own") return Promise.resolve(sound_toggle())
			return cast(bar.device, bar.playing ? "pause" : "play").catch(() => {})
		case "seek":
			if (act.channel === "own") return Promise.resolve(sound_seek(act.position, true))
			return cast(bar.device, "seek", { position: act.position }).catch(() => {})
		case "step":
			return Promise.resolve(present_step(act.seconds, bar.device)).catch(() => {})
		case "skip":
			// **the press names the place the fold chose** — a list's next item (a
			// pinned one's first), with the length the bar draws beside it, so an
			// index no item holds is refused for every presser (`cue.js::act_of`, §7.9)
			return cast(bar.device, "skip", { index: act.index, of: bar.of }).catch(() => {})
		case "start":
			return act.channel === "own"
				? Promise.resolve(sound_seek(0))
				: cast(bar.device, "seek", { position: 0 }).catch(() => {})
	}
	return Promise.resolve()
}

export const bar_toggle = () => bar_act("toggle")
export const bar_seek = (detail) => bar_act("seek", { seconds: detail })
export const bar_skip = () => bar_act("skip")
export const bar_prev = () => bar_act("prev")
