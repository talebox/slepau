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
	forward,
	pause as sound_pause,
	play as sound_play,
	sound,
	stop as sound_stop,
} from "./sound.js"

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
const ACTS = ["play", "pause", "skip", "stop"]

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
 * **A hand casts** (`docs/vidni.md` §2, §7.1): write the cue and hand back the
 * row that now stands. `verb` is one of `cue.js::VERBS`; a `play` carries the
 * record and the kind the hand believed, and the believed kind is a hint the
 * screen gates, never an instruction.
 */
export function cast(device, verb, { record = "", kind = "" } = {}) {
	const my = me()
	const row = make_cue(verb, { record, kind, from: my })
	mine_at[device] = row.at
	return new Promise((resolve, reject) => put(device, row, resolve, reject))
}

/**
 * **Watch the screen a hand cast to**: its cue is the hand's line ("playing on
 * …") and the witness of a supersede, and its stage is the live echo the strip
 * draws (`{name, clock, playing}`). Returns the release.
 */
export function claim(device) {
	if (!device) return () => {}
	let cue_row = null
	let echo = null
	const show = () => {
		if (!cue_row && !echo) return
		claimed$.set({ device, row: cue_row, stage: echo, mine: cue_row?.from === me(), taken: !!taken[device] })
	}
	const cue_sub = db.subscribeTo(CHUNK.cue(device), { init_with: undefined })
	const stop_cue = cue_sub.subscribe((raw) => {
		const row = row_of(raw)
		if (!row) return
		cue_row = row
		const my = me()
		const mine = !!my && row.from === my
		if (mine) {
			mine_at[device] = Math.max(mine_at[device] ?? 0, row.at)
			taken[device] = false
		} else if (ACTS.includes(row.verb) && row.at > (mine_at[device] ?? 0)) {
			taken[device] = true
		}
		show()
	})
	const stage_sub = db.subscribeTo(CHUNK.stage(device), { init_with: undefined })
	const stop_stage = stage_sub.subscribe((raw) => {
		const row = stage_of(raw)
		if (!row) return
		echo = row
		show()
	})
	return () => {
		stop_cue()
		stop_stage()
		claimed$.set(null)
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

/**
 * **Watch this device's own cue** — the one subscription a screen and a hand
 * both hold (a hand still listens, because *it* is the device that refuses a
 * row it cannot obey, §2) — and beat the screen's own stage. Called once by the
 * shell; returns the release so a destroyed shell leaves nothing behind.
 */
export function watch() {
	if (release) return release
	const device = me()
	if (!device) return () => {}
	const sub = db.subscribeTo(CHUNK.cue(device), { init_with: undefined })
	const stop = sub.subscribe((raw) => act(raw))
	// the screen says it is up at once — a picker opened a second later must
	// already offer it, not two seconds later
	echo(get(showing$), true)
	// One tick, two cadences: a playing screen echoes every 2 s (its position
	// moves, so the row is never the same twice), an idle one every 15 s.
	const beat = setInterval(() => echo(get(showing$)), STAGE_BEAT_MS)
	release = () => {
		stop()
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
		case "skip":
			// one step, the phone's own `session_wire` value (`docs/vidni.md` §7.1)
			forward(10)
			return
		case "stop":
			sound_stop()
			show({ mode: "idle", item: null })
			return
		default:
			break
	}
	// a play: the record's fetched answer decides the drawer (§4)
	const mine = ++generation
	const truth = await truth_of(request.record, request.kind)
	if (mine !== generation) return
	const state = shown_of(request, truth)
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
}

/** Set the stage's state and echo it — a change is a new row at once, never a
 *  beat later. */
function show(state) {
	showing$.set(state)
	echo(state, true)
}

/**
 * **The screen's echo** (`docs/vidni.md` §7.1, §7.7): `stage/{device}`, written
 * by the screen and nobody else — `{at, home, session?, index, position,
 * duration, playing}`, the element's *real* clock. `force` is a change (a new
 * record, a pause, a stop), which is written immediately; the beat is the
 * cadence below.
 *
 * **Drift correction is B's** (§7.2): a hand that reads this echo and is more
 * than ~1.5 s out corrects with one `seek`; the seam is that clock, and nothing
 * here writes a position back.
 */
function echo(state, force = false) {
	const device = me()
	if (!device || get(pose$) !== "screen") return
	// the element's own clock: `position`/`duration`/`playing`, not a guess
	const clock = get(sound)
	const row = stage_row({
		at: Date.now(),
		// slice A: the gear, and no session to name (B loads one)
		home: "gear",
		position: clock.position,
		duration: clock.duration,
		playing: clock.playing,
	})
	const key = `${state?.mode ?? "idle"}|${state?.item?.id ?? ""}|${Math.round(row.position)}|${row.playing}`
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
