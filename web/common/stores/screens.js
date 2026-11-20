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
 * stage every `STAGE_BEAT_MS`, and every `IDLE_BEAT_MS` when it is idle — the
 * old `here`, now a row of its own — with the element's *real* `position`,
 * `duration` and `playing`, so a hand's clock is the screen's clock and not a
 * second guess. A hand's `claim()` watches both rows: the cue for "who has the
 * screen", the stage for the live strip.
 *
 * **A screen plays through the shell's one sound** (§3): an audio is
 * `@stores/sound`'s element with the cover blurred behind it, a video is the
 * same element full-bleed wearing the record's poster, and a note is text —
 * never a second element. **Nothing an element draws is fed bytes it cannot
 * draw** (§4): the cue's `kind` is only a hint, and the drawer is chosen from
 * the record's fetched answer through the one check (`utils/media.js::kind_of`).
 */
import { get, writable } from "svelte/store"
import { db } from "../../apps/chunk/store.js"
import { CHUNK } from "./resources/chunk.ts"
import { device$, pose$ } from "./pose.js"
import { kind_of, VIDEO_STAGE_Q } from "../utils/media.js"
import { fetchE } from "../utils/network.ts"
import {
	IDLE_BEAT_MS,
	NOTE,
	STAGE_BEAT_MS,
	cast as make_cue,
	request_of,
	row_of,
	shown_of,
	stage_of,
	stage_row,
} from "../../apps/talebox/cue.js"
import {
	accept,
	correction_of,
	drift_of,
	expect_of,
	expected_at,
	item_of,
	next_of,
	place_of,
	queue_of,
} from "../../apps/talebox/session.js"
import {
	forward,
	pause as sound_pause,
	play as sound_play,
	resume as sound_resume,
	seek as sound_seek,
	sound,
	stop as sound_stop,
} from "./sound.js"
import { mirror, step as queue_step, stop as queue_stop } from "./queue.js"

/** **The screens that are up** — the hand's picker, straight off the box
 *  (`Chunk::Stages`: the fresh `stage/{device}` rows, whose freshness window is
 *  `db/cue.rs::STAGE_FRESH_MS`). Nothing here filters: "up" is the box's
 *  answer, judged on the one clock that receives the rows. Each row carries the
 *  screen's `device` beside its echo. */
export const screens$ = db.subscribeTo(CHUNK.stages, { init_with: [] })

/** Ask the box again for the screens that are up — a picker opening is exactly
 *  the moment a stale list would offer a screen that went away. */
export const refresh_screens = () => db.maybe_request_update(CHUNK.stages)

/** What the screen is drawing, as `cue.js::shown_of` resolved it:
 *  `{mode: "idle" | "sound" | "video" | "note" | "unknown", item}`. `idle` is
 *  the gear; everything else is one layer of `Vidni.svelte`'s stage. */
export const showing$ = writable({ mode: "idle", item: null })

/** The hand's view of a screen it cast to: `{device, row, stage, mine, taken}`
 *  — `row` is the cue (the hand's own line, and who holds it), `stage` is the
 *  screen's live echo, and `taken` is "another hand wrote an act after mine"
 *  (§7.4) — the sentence the first hand is owed, in the place it asked. */
export const claimed$ = writable(null)

/** The hand's acts, as opposed to a screen's own `refused` (a screen answering
 *  is not a hand taking the screen). */
const ACTS = ["load", "play", "pause", "skip", "stop", "seek"]

/** **The hand is following a screen's session** (`docs/vidni.md` §7.2, §7.7 B)
 *  — the screen's echo as the hand's bar draws it: the name, the item's title
 *  and artist, the session's place, and the screen's own clock. `null` when the
 *  watched screen echoes no session. `@stores/queue`'s bar reads this instead of
 *  its own element while a cast stands. */
export const remote$ = writable(null)

/** **"Also play here"** — the hand's explicit second toggle (§7.2). Off by
 *  default and never implicit: casting pauses the hand's own element, and only
 *  this mirrors the session into it. */
export const here$ = writable(false)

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

/** My own last word per screen, ms — what "another hand took it" is later
 *  *than*. */
const mine_at = {}
/** Screens another hand has taken from this one, sticky. */
const taken = {}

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
 * judged (and corrected, if it drifts). While "also play here" is on the same
 * action also moves the hand's own element — never on its own.
 */
export function cast(device, verb, { record = "", kind = "", session = null, position = null, name = "" } = {}) {
	const my = me()
	const extra = {}
	const known = sessions[device]
	if (session) extra.session = session
	if (position != null) extra.position = position
	if (name) extra.name = name
	// **A later intent keeps the session on the row** (§7.2): one row is LWW,
	// so a `pause` or a `name` that left the session off would erase what is
	// playing from the box — and a hand that joins later would see nothing. A
	// single-record `play` is the exception: it ends the session, so no session
	// rides it, and a `stop` forgets one.
	const keeps = ["pause", "skip", "seek", "name"]
	if (known && (keeps.includes(verb) || (verb === "play" && !record))) extra.session = known
	const row = make_cue(verb, { record, kind, from: my, ...extra })
	mine_at[device] = row.at
	const here = get(here$)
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
		const prev = expect[device]
		const next = next_of(sessions[device])
		if (prev && next) expect[device] = { ...prev, index: next.index, position: 0, at: row.at }
	} else if (verb === "stop") {
		delete expect[device]
		delete corrected[device]
		delete sessions[device]
	}
	// **"also play here" is the explicit mirror** (§7.2) — the same record at
	// the same second, and the same listen never reported twice (`queue.js`).
	if (verb === "load") {
		// **Casting moves the sound**: the hand's own element is paused, and the
		// bar becomes the screen's bar. "Also play here" is what turns it back on.
		here$.set(false)
		sound_pause()
	} else if (here) {
		if (verb === "pause") sound_pause()
		else if (verb === "play") sound_resume()
		else if (verb === "skip") queue_step(1)
		else if (verb === "stop") queue_stop()
		else if (verb === "seek" && position != null) sound_seek(position)
	}
	return new Promise((resolve, reject) => put(device, row, resolve, reject))
}

/**
 * **"Also play here"** (§7.2): mirror the session the watched screen is on into
 * the hand's own element, or pause it again. Never implicit — the only road in
 * is the hand's own toggle.
 */
export function play_here(on) {
	here$.set(!!on)
	if (!on) return sound_pause()
	return mirror_watched()
}

/** Put the watched session into the hand's element, on the screen's item and
 *  second. */
async function mirror_watched() {
	const held = get(claimed$)
	const session = held?.session ?? held?.row?.session
	if (!session) return false
	const index = held.stage?.index ?? session.index
	const queue = queue_of({ ...session, index })
	if (!queue) return false
	return mirror(queue, held.stage?.position ?? 0)
}

/**
 * **Watch the screen a hand cast to**: its cue is the hand's line ("playing on
 * …") and the witness of a supersede, and its stage is the live echo the strip
 * draws (`{name, clock, playing}`, and the session's place and title).
 *
 * **The drift correction rides here** (§7.2): every echo is compared with the
 * hand's expectation, and one `seek` is written when the two are past
 * `DRIFT_S` — no faster than `DRIFT_MIN_MS` apart, so a buffering screen cannot
 * cause a storm. The counter is exported for the lane. Returns the release.
 */
export function claim(device) {
	if (!device) return () => {}
	let cue_row = null
	let echo = null
	const publish = () => {
		if (!cue_row && !echo) return
		// the session the hand knows for this screen: the row's own (a `load`)
		// or the memory of the last one a row carried — a later `pause` keeps
		// it on the row, but a name from an older build would not
		const known = sessions[device]
		const shown_session = known && echo?.session && known.id === echo.session ? known : null
		claimed$.set({
			device,
			row: cue_row,
			stage: echo,
			mine: cue_row?.from === me(),
			taken: !!taken[device],
			drift: drift_of(expect[device], echo),
			expect: expect[device] ?? null,
			session: shown_session,
			corrections: corrected[device] ?? 0,
		})
		if (echo && echo.session) {
			const item = shown_session ? item_of(shown_session, echo.index) : null
			remote$.set({
				device,
				name: echo.name || device,
				session: echo.session,
				index: echo.index,
				title: String(item?.title ?? ""),
				artist: String(item?.artist ?? ""),
				place: shown_session ? place_of({ ...shown_session, index: echo.index }) : "",
				of: shown_session?.items?.length ?? 0,
				position: echo.position,
				duration: echo.duration,
				playing: echo.playing,
				at: echo.at,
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
			if (get(here$)) sound_seek(fix.position)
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
		const my = me()
		const mine = !!my && row.from === my
		if (mine) {
			mine_at[device] = Math.max(mine_at[device] ?? 0, row.at)
			taken[device] = false
		} else if (ACTS.includes(row.verb) && row.at > (mine_at[device] ?? 0)) {
			taken[device] = true
			// the screen is another hand's now: this hand stops pretending it is here
			if (get(here$)) {
				here$.set(false)
				sound_pause()
			}
		}
		publish()
	})
	const stage_sub = db.subscribeTo(CHUNK.stage(device), { init_with: undefined })
	const stop_stage = stage_sub.subscribe((raw) => {
		const row = stage_of(raw)
		if (!row) return
		echo = row
		follow()
		publish()
	})
	return () => {
		stop_cue()
		stop_stage()
		claimed$.set(null)
		remote$.set(null)
	}
}

// ── the screen's own half ────────────────────────────────────────────────
/** The last echo written, so a slow beat writes once per window and a change
 *  is never held back by one. */
let last_echo = { key: "", at: 0 }
/** A row's `at` already refused, so one bad cue is answered once. */
let refused_at = 0
/** The play being resolved; a later row cancels an earlier fetch's answer. */
let generation = 0
let release = null
/** **The session this screen is playing** (§7.2): the whole wire session a
 *  `load` adopted, and which of its items is on. `null` when the screen is on a
 *  single record (A's act, unchanged). */
let playing_session = null
/** The name a hand gave this screen (§7.4) — copied onto the stage row by its
 *  one writer. Empty until a hand names it; the strip then says the device id. */
let screen_name = ""
/** One advance at a time, so a track's end is one skip. */
let advancing = false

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
		if (was_playing === null) {
			was_playing = s.playing
			return
		}
		if (s.playing !== was_playing) {
			was_playing = s.playing
			echo(get(showing$), true)
		}
		advance_at_the_end(s)
	})
	// the screen says it is up at once — a picker opened a second later must
	// already offer it, not two seconds later
	echo(get(showing$), true)
	// One tick, two cadences: a playing screen echoes every 2 s (its position
	// moves, so the row is never the same twice), an idle one every 15 s.
	const beat = setInterval(() => echo(get(showing$)), STAGE_BEAT_MS)
	release = () => {
		stop()
		stop_sound()
		clearInterval(beat)
		release = null
	}
	return release
}

/** One cue row, obeyed. A screen plays it; a hand answers `refused`. */
async function act(raw) {
	const row = row_of(raw)
	if (!row) return
	const request = request_of(row)
	if (request.action === "none") return
	if (get(pose$) !== "screen") return refuse(row)
	switch (request.action) {
		case "pause":
			sound_pause()
			return
		case "resume":
			await sound_resume()
			return
		case "skip":
			// §7.9's answered question: a session's next item; a screen with no
			// session keeps the phone's own `session_wire` step (±10 s)
			return skip()
		case "stop":
			sound_stop()
			playing_session = null
			show({ mode: "idle", item: null })
			return
		case "seek":
			sound_seek(request.position)
			echo(get(showing$), true)
			return
		case "name":
			// §7.4's first half: a hand names the screen, and the row's one
			// writer (the screen) carries the name in its echo
			screen_name = request.name
			echo(get(showing$), true)
			return
		case "load":
			return adopt(request.session)
		default:
			break
	}
	// a single record: A's act, unchanged — and it ends any session the screen
	// was playing (a record is not one of an album's items)
	playing_session = null
	await play_record(request.record, request.kind)
}

/** **A `load` is adopted whole** (§7.2): the session replaces whatever stood,
 *  and the screen plays the item the hand pointed at. */
async function adopt(session) {
	const index = Math.max(0, Math.trunc(Number(session?.index)) || 0)
	if (!item_of(session, index)) return
	await play_item(session, index)
}

/** One item of a session, by the record's fetched answer — the same kind gate
 *  and the same one element as A's single-record `play`. The session is put on
 *  the stage *before* the drawer changes, so the echo that rides the change
 *  already names the item it is on. */
async function play_item(session, index) {
	const item = item_of(session, index)
	if (!item) return false
	const prev = playing_session
	playing_session = { session, index }
	const ok = await play_record(item.id, "")
	if (!ok) {
		playing_session = prev
		return false
	}
	// `play_record` already showed the state; this re-echoes it with the
	// element's clock as it stands (the first frame of a new body)
	echo(get(showing$), true)
	return true
}

/** The built single-record act: fetch the record's kind, then hand the one
 *  element what the probe said it is. `true` when a drawer was chosen. */
async function play_record(record, kind) {
	const mine = ++generation
	const truth = await truth_of(record, kind)
	if (mine !== generation) return false
	const state = shown_of({ record, kind }, truth)
	if (state.mode === "sound" || state.mode === "video") {
		await sound_play({
			src: `/kurji/kurji/${state.item.id}`,
			id: state.item.id,
			kind: state.mode === "video" ? "video" : "audio",
			title: state.item.title,
			poster: truth.poster,
			artwork: state.mode === "sound" ? state.item.cover : "",
			preload: "auto",
		})
	}
	show(state)
	return true
}

/** **A `skip` is the session's next item** (§7.9) — `null` at the end is a
 *  screen that stays where it is, never a wrap and never a station. */
function skip() {
	if (!playing_session) return forward(10)
	const next = next_of(playing_session.session)
	if (!next) return echo(get(showing$), true)
	return play_item(next, next.index)
}

/** **A track that plays out moves the screen's session on** — the hand cast an
 *  album, and an album follows itself when nobody is pressing anything. A
 *  session with no next item stays where it stopped (an album is not a ring). */
function advance_at_the_end(s) {
	if (advancing || !playing_session) return
	const item = item_of(playing_session.session, playing_session.index)
	if (!item || s.id !== item.id) return
	if (s.playing || !(s.duration > 0) || s.position < s.duration - 0.25) return
	const next = next_of(playing_session.session)
	if (!next) return
	advancing = true
	play_item(next, next.index).finally(() => (advancing = false))
}


/** Set the stage's state and echo it — a change is a new row at once, never a
 *  beat later. */
function show(state) {
	showing$.set(state)
	echo(state, true)
}

/**
 * **The screen's echo** (`docs/vidni.md` §7.1, §7.7): `stage/{device}`, written
 * by the screen and nobody else — `{at, name?, home, session?, index, position,
 * duration, playing}`, the element's *real* clock and the session it is on.
 * `force` is a change (a new record, a pause, a stop, a name), which is written
 * immediately; the beat is the cadence below.
 *
 * **Where is the screen's, not the hand's** (§7.2): a drifting hand reads this
 * row and writes one `seek`; nothing here writes a position back.
 */
function echo(state, force = false) {
	const device = me()
	if (!device || get(pose$) !== "screen") return
	// the element's own clock: `position`/`duration`/`playing`, not a guess
	const clock = get(sound)
	const row = stage_row({
		at: Date.now(),
		name: screen_name,
		// slice B: the gear is still every screen's home (a pin is D)
		home: "gear",
		session: playing_session?.session?.id ?? "",
		index: playing_session?.index ?? 0,
		position: clock.position,
		duration: clock.duration,
		playing: clock.playing,
	})
	const key = `${state?.mode ?? "idle"}|${state?.item?.id ?? ""}|${row.session}:${row.index}|${Math.round(row.position)}|${row.playing}|${row.name}`
	const gap = clock.playing ? STAGE_BEAT_MS : IDLE_BEAT_MS
	if (!force && key === last_echo.key && row.at - last_echo.at < gap) return
	last_echo = { key, at: row.at }
	put_stage(device, row)
}

/** **A hand refuses** (`docs/vidni.md` §2): the named device is the one that
 *  answers, because the pose replicates to nobody and the box cannot check a
 *  fact it does not hold. One refusal per row. A refusal is the screen's one
 *  word in a hand's row (`from` is this device), never an intent. */
function refuse(row) {
	if (row.at <= refused_at) return
	refused_at = row.at
	const device = me()
	put(device, make_cue("refused", { record: row.record, kind: row.kind, from: device }))
}

/**
 * **What the record is, fetched** — never what the cue said. A note is
 * chunk's own view (`props.title` and `body`; the block is never text); every
 * other record is kurji's facts door, whose probe is read through the one
 * kind check (`kind_of`). A record that cannot be read is `unknown`, and
 * `shown_of` draws it as words.
 */
async function truth_of(record, kind) {
	if (!record) return { kind: "unknown", said: "The cue names no record, so nothing is drawn." }
	if (kind === NOTE) {
		const view = await note_of(record)
		if (!view) return { kind: "unknown", said: "That note isn't here — nothing is drawn." }
		return { kind: NOTE, title: view.props?.title ?? "", body: view.body ?? "" }
	}
	try {
		const facts = await fetchE(`/kurji/kurji/${record}/facts`).then((r) => r.json())
		// the one check: the record's own probe row first, the mime second
		const truth = kind_of({ meta: { type: facts.mime, probe: { kind: facts.kind } } })
		// a video's stage wears its own rung, one up the ladder and `ss=1`
		// (`docs/vidni.md` §3); every other record is its facts-door rung
		return {
			kind: truth,
			title: facts.name ?? "",
			poster: truth === "video" ? VIDEO_STAGE_Q : facts.poster,
		}
	} catch {
		return { kind: "unknown", said: "The box doesn't know that record — nothing is drawn." }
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
