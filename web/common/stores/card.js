/**
 * **The card** — one sound, as the OS draws it: the browser's lock screen
 * (`navigator.mediaSession`) and the app's Android media notification
 * (`NowPlaying.kt`) are the same words, off this one fold.
 *
 * **The card is the room's, not one element's** (`docs/vidni.md` §7.2, §7.3;
 * `docs/ui/rilti.md` §12.1). `@stores/sound` owns one `<video>` and its clock,
 * and before this fold every surface that asked "what is on" got that element —
 * so a hand attached to a screen published the *palm's* paused song while the
 * screen played another, and a film or a picture the screen was showing was
 * invisible to the notification. The truth about the room is
 * `@stores/bar::bar$` (§7.2: attached, the bar is the screen's; detached, the
 * hand's own element), and this module is that fold, said in the media card's
 * own shape: [`card_of`] answers `NowPlaying | null` from `bar$` while a screen
 * stands and from `sound$` when none does.
 *
 * **The two lines are §12.1's** — *the loud line is the channel the clock and
 * the transport belong to; the faint line is the other channel*:
 *
 *     title    the loud channel's name — the song, a list's item, a film, or
 *              (with nothing under it) the presentation's own phrase; and where
 *              the bar carries no word for the record it names, the record's own
 *              name from `@stores/facts` (the rung `@comps/SoundPill` falls to:
 *              `facts.name || id`), handed in by the publisher that can ask
 *     artist   the faint channel's phrase where one stands — `a picture over
 *              the music`, `the music, paused` — else the item's own artist
 *     album    the item's own album, when nothing stands over it
 *     artwork  the presentation's cover while one stands (the sleeve's own rule,
 *              §12.1), else the record's — a node path, mapped for whichever
 *              fetcher asks (`stores/bridge.ts::now_playing` for the phone,
 *              `@utils/origin::media_url` for a browser's lock screen)
 *     clock    `playing`/`position`/`duration`: the loud channel's, and `0` when
 *              it has no clock at all (a slideshow, a still over a stopped room)
 *
 * **The bars #271 is folding** (`bar.loud`, `bar.faint`, `bar.holds`) are read
 * when they are there and the flat fields are the fallback — `bar$` today
 * carries `title`/`artist`/`position`/`duration`, and the day the two channels
 * land the card reads them with no change here. `holds` is the one fact the
 * flat bar cannot carry under a film (a film's `transport` is its own clock,
 * not the bed's body): the fallback reads `transport`, which is the same answer
 * in every state but a film over nothing.
 *
 * **Pure on purpose** (`docs/testing.md`): no store, no DOM, no socket — the
 * cells in `card.test.js` hand it a bar and a sound and read the answer. The
 * publisher (the element's events, the session's handlers, the phone's card)
 * lives in `@stores/sound`, which may not import `@stores/bar`: bar.js reads
 * `sound` at its own top level, and the cycle would leave one of the two stores
 * unbuilt. The seam is the same one `route_sound` keeps — the fold is handed
 * the bar, and this file never waits on a store.
 */
import { present_said_of, state_said } from "../../apps/talebox/cue_said.js"
import { word_of } from "../../apps/talebox/stage.js"
import { bar_state, next_meant, prev_meant } from "./press.js"

/** **A bed paused under a film, as one word** (§12.4.5) — `cue_said.js::bed_said_of`
 *  when #271 lands its `channels_of`; spelled here until then so the two are
 *  one string and not two sentences. */
export const BED_PAUSED = "the music, paused"

/**
 * **Is the card the hand's own element?** — detached (`pose: own`), attached
 * with no reading yet (`landing`), a screen that went quiet (`quiet`), or a
 * screen holding nothing at all (`blank`). In every one of those the room names
 * no sound, so the element is the truth and the card's verbs are the element's
 * (`sound.js`'s `resume`/`pause`/`back`/`forward`). A screen that holds
 * *something* is the room's, even when this hand's element still holds a paused
 * body under it — the lying card this fold exists to stop.
 */
export const card_own = (bar) => !bar || !bar.remote || !!bar.blank

/**
 * **Does the bed hold a body** — `present_said_of`'s third input (§12.4.6):
 * `over the music` is a lie when nothing is under it. The bar's own `holds`
 * when it carries one (#271); a flat bar can only say it with `transport`,
 * which is the same answer for every state but a film presented over nothing.
 */
const holds_of = (bar) => (bar?.holds != null ? !!bar.holds : !!bar?.transport)

/** **A still with nothing under it** is the only thing up, so it is the loud
 *  line — *shown*, never named (§12.4.6: the phrase carries the whole of it). */
const still_word = (bar) =>
	bar?.present?.record ? `${word_of(bar.present.kind)} on the screen` : ""

/** **The loud channel's name** — the bar's own `loud.name` when the two-channel
 *  fold is there, else `bar.title`; a still over nothing is its phrase; and a
 *  bar that carries **no word for the record it names** (`bar.title` is `""`
 *  while a presentation stands, §7.3) leaves the record's own name, which is the
 *  rung today's `@comps/SoundPill` falls to — `@stores/facts`'s answer, or the
 *  id until the door speaks (`as_named(facts.name, id) || id`). `name_of` is the
 *  publisher's, because this file may not ask a store. */
function loud_name_of(bar, name_of) {
	if (bar.loud) return String(bar.loud.name ?? "")
	if (!bar.transport && bar.present?.record) return still_word(bar)
	const said = String(bar.title ?? "")
	if (said) return said
	const record = String(bar.present?.record || bar.id || "")
	return record ? String(name_of(record) ?? "") || record : ""
}

/** **The faint channel's phrase, or `""`** — the other channel, never its name
 *  (§12.1): the presentation's sentence, or the bed's one word under a film. */
export function faint_of(bar) {
	if (bar.faint && typeof bar.faint.said === "string") return String(bar.faint.said)
	// a still over nothing: there is no other channel — the bed's line says so
	if (!bar.transport && bar.present?.record) return state_said(false, 0)
	if (bar.film) return holds_of(bar) ? BED_PAUSED : state_said(false, 0)
	if (bar.present?.record) {
		if (holds_of(bar)) return present_said_of(bar.present)
		return still_word(bar)
	}
	return ""
}

/**
 * **What the card can press, as the bar draws it** (`docs/vidni.md` §7.13's
 * table, `docs/ui/rilti.md` §12.1) — so a media notification draws no dead
 * button:
 *
 * - **detached** — its own sound's start (a record's ⏮ is `0:00`) and **no
 *   next**: a palm's own sound has no next item;
 * - **a film** — its own ±10 s, bound at its own ends (`bar_prev`/`bar_skip`);
 * - **a session** — an item either way; the first item's "before" is its own
 *   `0:00` (a list is not a ring), and a list's last item's ⏭ asks for nothing;
 * - **a lone record on the screen** — its start, no next;
 * - **a still over a stopped room, a screen holding nothing** — nothing (§7.3);
 *
 * **The room's two arrows are `press.js`'s decision, not a table kept here**
 * (#270): `prev_meant`/`next_meant` over `bar_state(bar)` is the same fold the
 * bar's glyphs and the room's own arrows ask, so the card can neither draw a
 * press the bar does not have nor name one the room refuses. The hand's own
 * element is the one branch left, because its arrows are the element's facts (a
 * record restarts) **and its queue's** (a palm playing a list's track has an
 * item either way — `own`, handed in by the publisher that can ask it,
 * `@stores/queue`'s answer while no screen stands).
 */
export function card_acts(bar, sound, own = null) {
	if (card_own(bar)) return { prev: !!(sound?.src && !sound.ended && !sound.error), next: !!own?.next }
	const state = bar_state(bar)
	return { prev: prev_meant(state), next: next_meant(state) }
}

/** The clock the card carries, from the bar's two-channel fold or the flat bar —
 *  **and only while the bar has a transport** (§7.3): `bar$` zeroes both halves for
 *  a still and `channels_of`'s loud clock is `nothing` there, so a flat bar's own
 *  fields are the fallback and its `transport` is the gate, asked once here. */
function clock_of(bar) {
	const loud = bar.loud ?? null
	const clock = loud?.clock ?? null
	const clocked = !!bar.transport
	return {
		playing: clocked && (loud ? !!loud.playing : !!bar.playing),
		position: clocked ? Math.max(0, Number(clock?.position ?? bar.position) || 0) : 0,
		duration: clocked ? Math.max(0, Number(clock?.duration ?? bar.duration) || 0) : 0,
	}
}

/** **The hand's own element, as the card draws it** — the detached sound, and
 *  the element is the truth: its item's words, its clock, its `ended`/`error`.
 *  Nothing held is nothing to draw; a body that played out or would not load is
 *  not a sound any more (`sound.js`'s own rule, kept here so the card comes
 *  down with it). `own` is the palm's queue (`@stores/queue`'s answer, handed in
 *  by the publisher): a lone sound has no next item, a queue's track has. */
function own_card(sound, name_of, own = null) {
	if (!sound?.src) return null
	if (sound.ended || sound.error) return null
	return {
		key: String(sound.id || sound.src),
		// the same rungs a screen's bar has: the caller's word, the record's own
		// name, and the id until the door speaks
		title: String(sound.title || name_of(String(sound.id || "")) || sound.id || ""),
		artist: String(sound.artist || ""),
		album: String(sound.album || ""),
		artwork: String(sound.artwork || ""),
		playing: !!sound.playing,
		position: Math.max(0, Number(sound.position) || 0),
		duration: Math.max(0, Number(sound.duration) || 0),
		...acts_of(card_acts({ remote: false }, sound, own)),
	}
}

/** `can_prev`/`can_next`, the wire's own spelling. */
const acts_of = ({ prev, next }) => ({ can_prev: !!prev, can_next: !!next })

/**
 * **The screen's card, as the bar folds it** — the loud channel's name and
 * clock, the faint channel's phrase, the presentation's cover while one stands
 * (§12.1's rule for the bar's sleeve), and the two capabilities.
 */
function room_card(bar, name_of) {
	const clock = clock_of(bar)
	const faint = faint_of(bar)
	const name = loud_name_of(bar, name_of)
	return {
		// **the identity is the record** — the film's, the bed's item's, the
		// presentation's when it is the only thing up; a session's key for a
		// slideshow, whose current picture has a name and no clock. The phone
		// resets its session on a new key and updates in place on the same one
		// (`NowPlaying.kt::follow`), so this is what makes a track's card a track.
		key: String(bar.present?.record || bar.id || bar.session || bar.device || "screen"),
		title: name,
		// **one phrase, or the loud item's own provenance** (§12.1's faint line):
		// the pair is replaced by the other channel's phrase while one stands
		artist: faint || String(bar.artist ?? ""),
		album: faint ? "" : String(bar.album ?? ""),
		artwork: String(bar.cover ?? ""),
		// a still, a slideshow or a screen holding nothing has no clock at all —
		// `clock_of` is where that gate is asked, for the card's one clock
		...clock,
		...acts_of(card_acts(bar, null)),
	}
}

/**
 * **The card, or `null`.** `null` is a real answer and it is taken: a card
 * about silence is worse than no card (`NowPlaying.kt`'s `clear`), and a hand
 * attached to a screen holding nothing with no sound of its own has nothing to
 * draw. A *held* body of the hand's own is drawn even under such a screen — the
 * palm is then the only sound there is.
 */
export function card_of(bar, sound, name_of = () => "", own = null) {
	if (card_own(bar)) return own_card(sound, name_of, own)
	return room_card(bar, name_of)
}

/** The fields that are not the clock: anything here changing is a new card. */
export const card_face = (card) =>
	!card
		? ""
		: [
				card.key,
				card.title,
				card.artist,
				card.album,
				card.artwork,
				card.playing,
				card.duration,
				card.can_prev,
				card.can_next,
			].join("\u0000")

/** **Seconds of disagreement before the card re-anchors** (§7.3). The room's
 *  clock is the echo's — a beat of seconds, not a hertz — and the OS
 *  interpolates a playing card by itself (`setPositionState`, the Android
 *  `PlaybackState`), so a publish per beat would be a per-second re-anchor (a
 *  shade whose clock jumps backwards every second). One second is the smallest
 *  gap that cannot be the echo's own staleness: the row is extrapolated to this
 *  page's clock (`cue.js::row_at`), the network adds a few hundred ms, and a
 *  device whose clock runs at a slightly different rate drifts far slower. A
 *  *seek* is 10 s or more, a pause stops the clock rather than shifting it, and
 *  an item change is a new face — all of them say themselves; anything under a
 *  second is the same second, said twice. */
export const CARD_HYSTERESIS_S = 1

/** A card's memory: what was last said, and the anchor the OS is counting from.
 *  `own` is the hand's own element — the one card that keeps the old one-second
 *  heartbeat (`@stores/sound`'s element ticks four times a second, and a paused
 *  sound publishes nothing on its own). */
export const card_memory = (card, now = Date.now(), own = false) => ({
	card,
	face: card_face(card),
	anchor: card
		? { position: Number(card.position) || 0, at: Number(now) || 0, playing: !!card.playing }
		: null,
	own: !!own,
})

/**
 * **Must the card be said again now?** — the clock's one rule:
 *
 * - a **new or cleared** card, or any non-clock field changed (the face), is a
 *   new card: say it;
 * - otherwise the running anchor is compared with the room's own second: **say
 *   it only when they disagree by more than [`CARD_HYSTERESIS_S`]**. A tick of
 *   the same second is not news — the OS is already counting it;
 * - the hand's own element keeps the one-second heartbeat it always had: the
 *   element ticks at four times a second and its scrubber is the record's own
 *   clock, so a card that is its sound is refreshed about once a second.
 */
export function card_said(card, mem, now = Date.now()) {
	if (!card) return !!mem?.card
	if (!mem?.card || mem.face !== card_face(card)) return true
	const anchor = mem.anchor
	if (!anchor) return true
	const expected = anchor.position + (anchor.playing ? (Number(now) - anchor.at) / 1000 : 0)
	if (Math.abs((Number(card.position) || 0) - expected) > CARD_HYSTERESIS_S) return true
	return !!mem.own && Number(now) - anchor.at >= 1000
}
