/**
 * **The sentences** — every word a hand reads about a screen, and the closed
 * vocabularies they are made of ([`POSE_WORDS`], [`ERRORS`], [`ROOM_POSES`]).
 * One of the four subjects `@talebox/cue` is made of; the barrel is
 * `web/apps/talebox/cue.js`.
 *
 * **One owner per sentence** (`docs/vidni.md` §7.13): the cast card, the room's
 * strip and rilti's bar draw the same fold, so one screen cannot be *held by
 * ruben* in the corner and *another hand took it* on home. The facts are
 * `./cue_read.js`'s and `./cue_acts.js`'s; this file only says them — and
 * `state_said`'s three words are the whole vocabulary a screen's state has,
 * because a fourth spelling reads as a fourth state.
 */
import { bed_under, word_of } from "./stage.js"
import { bed_of, show_of } from "./cue_acts.js"
import { rest_of, holder_of, active_of, transport_of } from "./cue_read.js"
import { STAGE_BEAT_MS, STAGE_LATE_MS, age_of } from "./cue_age.js"

/** **The three pose words** (§1, §7.10) — a pose row carries one of these and
 *  nothing else. The table itself is Rust's (`core::vidni`), never spelled a
 *  second time here; this is only the wire's closed vocabulary. */
export const POSE_WORDS = ["auto", "screen", "hand"]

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

/** **The words a hand reads for an idle** (§7.5): `home: the gear`, or
 *  [`rest_of`] behind the card's own prefix. */
export function home_said_of(home) {
	return `home: ${rest_of(home)}`
}

/** **The one sentence a failed claim leaves** (§7.13) — a state, not a
 *  diagnostic: the screen is gone and the hand is owed no machinery. */
export const QUIET_SAID = "The screen went quiet."

/** **The three words a screen's state is said in** — the card's own
 *  ([`shown_said`], `ScreensPanel.svelte`), home's attach row and rilti's bar: a screen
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
 * (`ScreensPanel.svelte`), off the same question the attach row asks ([`active_of`]):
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
 *
 * **The third input is whether the bed holds a body** (`docs/ui/rilti.md` §12.4.6,
 * §12.5) — not whether the bar has something to press: `over the music` is a lie
 * when nothing is under it, so a presentation with no bed under it is
 * `on the screen` (`a picture on the screen`). The four strings this had before —
 * a picture, a note and a slideshow *over the music*, a film *on the screen* —
 * are unchanged, and so is the `!transport` word a caller asks for when the still
 * is the whole of what is up.
 */
export function present_said_of(present, { transport = true, holds = true } = {}) {
	const kind = String(present?.kind ?? "")
	const record = String(present?.record ?? "")
	if (!record || !kind) return ""
	const word = word_of(kind)
	if (!transport) return word
	return `${word} ${bed_under(kind) === "paused" || !holds ? "on the screen" : "over the music"}`
}

/**
 * **The bed's one word under a film** (§12.4.5) — the paused channel is not
 * named, because a channel with no clock is not a name a hand can check; what a
 * hand needs is *why the sound stopped*, and it is one word long. A film over a
 * screen holding nothing says the card's third word instead (`state_said`).
 */
export const bed_said_of = (holds) => (holds ? "the music, paused" : state_said(false, 0))

/**
 * **Which line an act's sentence belongs to** (`docs/ui/rilti.md` §12.4.9, B7) —
 * the loud line is the transport's channel and the faint line is the
 * presentation's, so a sentence about the screen (a `present` on its way, a
 * `dismiss` nobody took) is said on the faint line and never on the song's, and
 * a transport's sentence is said on the song's line.
 */
export const FAINT_ACTS = ["present", "dismiss"]
export const act_channel = (verb) =>
	FAINT_ACTS.includes(String(verb ?? "")) ? "faint" : "loud"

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

/** **The one word a room's head is in** (`Screens.svelte`) — the hand's
 *  attachment decides, never the surface that happens to be drawing it (§7.2). */
export const ROOM_POSES = ["own", "bar", "landing", "quiet"]

/** **An act on its way** — the one word a strip owes a hand that has just pressed
 *  something at a screen (`cue.js::pending_of`): derived, never remembered (§7.2). */
export const PENDING_SAID = "sending…"
export const pending_said = (pending) =>
	pending ? (pending.lost ? LOST_SAID : PENDING_SAID) : ""

/** **An act nobody answered** — a whole beat with no group clock moved, so the
 *  press is not in flight any more: it is the screen that did not take it. */
export const LOST_SAID = "the screen didn't take it"

/** **A bed whose list this page has not read yet** (`docs/vidni.md` §7.2) — the
 *  bar's second word beside [`state_said`]'s three, and the reason *not yet* is
 *  no longer said as *nothing*: a screen cast a list is **playing a track of an
 *  album**, and the item's words are the list owner's, not the bed's. The two
 *  words are the *name* line's while they stand (there is no title to say yet),
 *  which is exactly what the bar's buttons act on: a bed that names a list.
 *
 *  **`gone` is a refusal, never a blank** — the owner answered nothing (a list
 *  deleted, a shelf this page cannot reach), and a screen holding nothing at all
 *  is [`state_said`]'s third word on a `blank` bar, not this. */
export const LIST_WORDS = {
	unresolved: "reading the list…",
	gone: "the list is gone",
}

/** **What a bar says while its bed's list is not in hand** — the word for the
 *  fold's `unresolved`/`gone`, `""` for every other bar (a gear, a lone record,
 *  a list already read). One owner, so a surface never spells *not yet* itself. */
export const list_said_of = (bar) =>
	bar?.unresolved ? LIST_WORDS.unresolved : bar?.gone ? LIST_WORDS.gone : ""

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
