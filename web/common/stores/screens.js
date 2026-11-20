/**
 * **The cue, held** (`docs/vidni.md` §2, §3, §5.7) — the store that reads a
 * screen's own row, writes a hand's, and turns the row into what the stage
 * draws. The pure rules are `apps/talebox/cue.js`; this file is the socket,
 * the one sound and the box's kind answer.
 *
 * **One row, one owner.** The box holds `screens/{device}`; nothing here keeps
 * a second copy of "what is showing" — `showing$` is the *last row resolved*
 * into a drawer, and any row that arrives replaces it. A hand writes a row and
 * is answered with the row that stands, so the first hand learns it was
 * superseded from the same place it asked (`from` moved).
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
	BEAT_MS,
	NOTE,
	cast as make_cue,
	request_of,
	row_of,
	shown_of,
} from "../../apps/talebox/cue.js"
import {
	forward,
	pause as sound_pause,
	play as sound_play,
	stop as sound_stop,
} from "./sound.js"

/** **The screens that are up** — the hand's picker, straight off the box
 *  (`Chunk::Screens`, whose freshness window is `db/cue.rs::HERE_FRESH_MS`).
 *  Nothing here filters: "up" is the box's answer, judged on the one clock
 *  that receives the rows. */
export const screens$ = db.subscribeTo(CHUNK.screens, { init_with: [] })

/** Ask the box again for the screens that are up — a picker opening is exactly
 *  the moment a stale list would offer a screen that went away. */
export const refresh_screens = () => db.maybe_request_update(CHUNK.screens)

/** What the screen is drawing, as `cue.js::shown_of` resolved it:
 *  `{mode: "idle" | "sound" | "video" | "note" | "unknown", item}`. `idle` is
 *  the gear; everything else is one layer of `Vidni.svelte`'s stage. */
export const showing$ = writable({ mode: "idle", item: null })

/** The hand's view of a screen it cast to: `{device, row, mine, taken}`, where
 *  `taken` is "another hand wrote a hand's act after mine" (§2, §5.7) —
 *  the sentence the first hand is owed, in the place it asked. */
export const claimed$ = writable(null)

/** The hand's acts, as opposed to a screen's own `here`/`refused` (a screen
 *  answering is not a hand taking the screen). */
const ACTS = ["play", "pause", "skip", "stop"]

/** My own last word per screen, ms — what "another hand took it" is later
 *  *than*. */
const mine_at = {}
/** Screens another hand has taken from this one, sticky: a screen's own
 *  `here` heartbeat is a later row and must not un-say the sentence. */
const taken = {}

/** This device's name, or `""` before the boot settled it. */
export const me = () => get(device$)

/** Put one row on a screen's `screens/{device}`. The box answers with the row
 *  that stands (its own LWW fold), which lands on every subscribed row store
 *  and comes back through `on_row`. */
function put(device, row, on_row, on_err) {
	if (!device) return on_err?.(new Error("This device has no name to send from yet."))
	db.send(
		{ resource: CHUNK.screen(device), value: JSON.stringify(row) },
		(v) => on_row?.(row_of(v)),
		(why) => on_err?.(new Error(String(why))),
	)
}

/**
 * **A hand casts** (`docs/vidni.md` §2): write the row and hand back the row
 * that now stands. `verb` is one of `cue.js::VERBS`; a `play` carries the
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
 * **Watch the screen a hand cast to**: its row is the hand's line ("playing on
 * …") and the witness of a supersede — `from` moving off this device, on a
 * hand's act, after this hand's own word. Returns the release.
 */
export function claim(device) {
	if (!device) return () => {}
	const sub = db.subscribeTo(CHUNK.screen(device), { init_with: undefined })
	const stop = sub.subscribe((raw) => {
		const row = row_of(raw)
		if (!row) return
		const my = me()
		const mine = !!my && row.from === my
		if (mine) {
			mine_at[device] = Math.max(mine_at[device] ?? 0, row.at)
			taken[device] = false
		} else if (ACTS.includes(row.verb) && row.at > (mine_at[device] ?? 0)) {
			taken[device] = true
		}
		claimed$.set({ device, row, mine, taken: !!taken[device] })
	})
	return () => {
		stop()
		claimed$.set(null)
	}
}

// ── the screen's own half ────────────────────────────────────────────────
/** The last state a screen announced, so a heartbeat repeats it and a change
 *  says something new. */
let announced = ""
let announced_at = 0
/** A row's `at` already refused, so one bad cue is answered once. */
let refused_at = 0
/** The play being resolved; a later row cancels an earlier fetch's answer. */
let generation = 0
let release = null

/**
 * **Watch this device's own row** — the one subscription a screen and a hand
 * both hold (a hand still listens, because *it* is the device that refuses a
 * row it cannot obey, §2). Called once by the shell; returns the release so a
 * destroyed shell leaves nothing behind.
 */
export function watch() {
	if (release) return release
	const device = me()
	if (!device) return () => {}
	const sub = db.subscribeTo(CHUNK.screen(device), { init_with: undefined })
	const stop = sub.subscribe((raw) => act(raw))
	// the screen says it is up at once — a picker opened a second later must
	// already offer it, not fifteen seconds later
	announce(get(showing$))
	const beat = setInterval(() => announce(get(showing$)), BEAT_MS)
	release = () => {
		stop()
		clearInterval(beat)
		release = null
	}
	return release
}

/** One row, obeyed. A screen plays it; a hand answers `refused`. */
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

/** Set the stage's state and say `here` — the row that makes a screen
 *  pickable and tells every hand what it is showing (§2). */
function show(state) {
	showing$.set(state)
	announce(state)
}

/** **The screen says `here`**: on a change, and on a heartbeat, with the
 *  record it is showing. A heartbeat that says the same words twice is one
 *  row's worth of nothing, so only a fresh beat or a change is written. */
function announce(state) {
	const device = me()
	if (!device || get(pose$) !== "screen") return
	const id = state?.item?.id ?? ""
	const record = state?.mode === "sound" || state?.mode === "video" || state?.mode === "note" ? id : ""
	const kind = state?.mode === "note" ? NOTE : state?.mode === "sound" ? "audio" : state?.mode === "video" ? "video" : ""
	const key = `${record}|${kind}`
	const now = Date.now()
	if (key === announced && now - announced_at < BEAT_MS / 2) return
	announced = key
	announced_at = now
	put(device, make_cue("here", { record, kind, from: device, at: now }))
}

/** **A hand refuses** (`docs/vidni.md` §2): the named device is the one that
 *  answers, because the pose replicates to nobody and the box cannot check a
 *  fact it does not hold. One refusal per row. */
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
