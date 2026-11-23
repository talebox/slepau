/**
 * **The stage has two channels** (`docs/vidni.md` §7.3, §7.7 C) — the rules
 * that make a screen draw a note *over* the music it is playing, advance a
 * slideshow on its own clock, and hand the room to a video. Pure, so every one
 * of them is a cell with no browser and no box in the room (`stage.test.js`);
 * the store is `@stores/screens`, the pixels are `Vidni.svelte`.
 *
 * The owner's words, and what they became:
 *
 * > a screen should probably keep playing music while the user navigates to a
 * > chunk … and the screen should show the note WHILE playing that music,
 * > though this probably wouldn't be true for a video/movie
 *
 * so a **bed** (music, audio — the session's channel) and a **presentation**
 * (a note, an image, a video) are two things on one screen:
 *
 * - **the record's own kind decides the channel** ([`channel_of`]): audio is
 *   the bed, everything a screen can draw is a presentation. No verb of its
 *   own — `play` and `present` differ in *what they are allowed to replace*,
 *   never in which channel a note lands on.
 * - **a note or an image keeps the bed playing** ([`bed_under`]): the music
 *   does not stop because somebody said something, and a picture's own end (a
 *   *reel's* clock, [`hold_of`]) is not a session change — the bed's clock
 *   never moved.
 * - **a video is exclusive**: it pauses the bed and hides the cover (no cover
 *   behind it), and it owns the screen until it ends or a hand stops it.
 * - **a bed action never dismisses a note** ([`clears_presentation`]): skip
 *   advances the bed and the note stays. Two things do clear it — a `dismiss`
 *   (the hand taking it down) and a **new bed** (`load`, or a `play` of a song:
 *   asking for a song is asking for the song), which is the owner's answer of
 *   2026-11-21.
 * - **the transport under a note is a hairline** ([`drawn`]): the bed's own
 *   controls, thin and quiet at the bottom of the room, still tappable.
 * - **a video's transport is a guest** ([`transport_shown`]): away while it
 *   plays, back on a gesture for [`STRIP_MS`], and always up while it is
 *   paused — a picture with no controls is a room nobody can restart.
 * - **what a cast of one record will do** ([`cast_of`], §7.12): the picker's
 *   sentence and the verb the press becomes, both out of the answers above.
 * - **a pin is drawn by this same table** (§7.5, D): a screen's home is a note, a
 *   picture or a reel, drawn by `channel_of`/`exclusive_of`/`hold_of` like any
 *   cast — and the one difference is that it does not end ([`hold_of`]'s `pin`,
 *   [`after_of`]'s loop).
 *
 * **A lifetime is a mode, never a kind** (the owner, 2026-11-26: *images show
 * for a certain # of secs then disappear; chunks stay indefinitely… But what if
 * I want to pin an image or show a slideshow of images?*). One rule, three
 * modes ([`mode_of`]):
 *
 * - **cast** — one thing, presented because a person pressed: it lasts until
 *   something replaces it or a hand dismisses it. **Nothing expires by itself,
 *   for any kind.** A photograph included; the old 8 s image hold is gone.
 * - **reel** — a slideshow (a session of pictures): it advances on its own
 *   clock, [`REEL_MS`] per item, which is where the 8 s rule lives now. A
 *   video still ends at its own end.
 * - **pin** — a cast that survives a dismiss and the hand walking away (§7.5).
 */

/** **How long a reel holds one item**, ms (§7.3) — the slideshow's own clock,
 *  and the one place the 8 s rule lives since the modes were split: a **cast**
 *  has no clock at all (a photograph lasts until it is replaced or dismissed),
 *  and a **pin** of one record has none either. A pinned *reel* advances on
 *  exactly this clock (§7.5), so a photo frame and a cast show pictures at the
 *  same pace. */
export const REEL_MS = 8_000

/** **The three lifetimes**, as words (§7.3): a cast, a reel, a pin. */
export const MODES = ["cast", "reel", "pin"]

/** **Which lifetime a presentation is living.** A reel is asked first: a
 *  pinned reel still advances on the reel's clock (and loops, [`after_of`]),
 *  while a pin of one record never ends. A cast of one record has no clock. */
export const mode_of = ({ reel = false, pin = false } = {}) =>
	reel ? "reel" : pin ? "pin" : "cast"

/** **Does this mode end by itself?** Only a reel's clock does: a cast waits for
 *  a hand or a replacement, and a pin waits forever — the whole correction. */
export const lasts_by_itself = (mode) => String(mode) === "reel"

/** **How long a video's transport stays after a gesture**, ms (§7.3) — three
 *  seconds of nothing and it is gone. A film is looked at, and the transport
 *  answering a gesture is the exception, not the room's furniture: three is
 *  one reach from a sofa and long enough for a D-pad to walk from the control
 *  it landed on to the one it wants, and short enough that the picture gets
 *  its middle back while the person is still watching. */
export const STRIP_MS = 3_000

/** **How long `ArrowLeft` still means the previous item**, ms (§7.3) — the one
 *  number the room's timeline has, and the same ten seconds the two skip
 *  buttons beside the dial are worth (`@stores/sound`'s `back`/`forward`). It is
 *  a *song's* unit and not a film's: a television's left arrow goes to the
 *  beginning of the song a person is in, and only inside its first ten seconds
 *  to the one before it (the owner, 2026-11-25 — *"left goes to beginning of song
 *  except in first 10s in which case it goes to the previous song"*). Ten is
 *  short enough that "I want the start" almost always lands on the start, and
 *  long enough that a press in the first bar does not silently keep the song
 *  going.
 */
export const LEFT_MS = 10_000

/** **What `ArrowLeft` means at `position` seconds of the bed** (§7.3, [`LEFT_MS`]):
 *  `"start"` — this song's beginning — or `"prev"`, the item before it. Pinned at
 *  **both ends**, the way this tree pins every boundary: `10.0` is `prev` and
 *  `10.001` is `start`, so "more than ten seconds in" means exactly that. The
 *  act is `@stores/screens::rewind`'s; this is only the rule.
 */
export const left_of = (position, secs = LEFT_MS / 1000) =>
	Number(position) > Number(secs) ? "start" : "prev"

/** **How long a record that will not play holds the room before it fades home**,
 *  ms (§7.6) — four seconds. Not a number off a hat: it is **two echo beats**
 *  (`cue.js::STAGE_BEAT_MS`), so the refusal is written once, read by the hand's
 *  strip, and written again by the next beat while the sentence is still up — a
 *  window one beat wide could be missed by a throttled screen, and a hand would
 *  then see the room go home for a reason it never got to read. Four is half of
 *  a reel's 8 s beat ([`REEL_MS`]) because a refusal is *news*, not content:
 *  the room should not be held hostage by a card that says nothing plays. */
export const ERROR_MS = 4_000

/** The kinds that are a **bed** (`docs/vidni.md` §7.3's table): music, and only
 *  music. `media.js::kind_of`'s words on the right of the colon are the record's
 *  own probe's answer, never the cue's hint (§4). */
export const BED_KINDS = ["audio"]

/** The picture kinds — `kind_of`'s three, and the ones a reel can show. */
export const IMAGE_KINDS = ["raster", "raw", "vector"]

/** The kinds this stage draws a presentation for — the whole `kind_of` table
 *  plus `note`, which is chunk's own word for a record that is not media
 *  (`cue.js::NOTE`). Anything absent here is a presentation too (§4: an
 *  `unknown` draws the id and one sentence, and no element). */
export const PRESENT_KINDS = ["note", "raster", "raw", "vector", "video", "document", "unknown"]

/**
 * **Which channel a record's kind is drawn on** (§7.3): `"bed"` for music,
 * `"present"` for everything else — a note, an image, a video, and a record the
 * screen cannot read (which is a sentence, not a sound).
 */
export const channel_of = (kind) => (BED_KINDS.includes(String(kind)) ? "bed" : "present")

/**
 * **A presentation that owns the whole screen** (§7.3): a video pauses the bed
 * and is drawn with no cover behind it. A bed item arriving while one plays
 * changes the bed and never the screen.
 */
export const exclusive_of = (kind) => String(kind) === "video"

/**
 * **What a presentation does to the bed** — `"paused"` for a video,
 * `"plays"` for a note, an image or a sentence. The owner's line, as a
 * function: the music keeps playing *though this probably wouldn't be true for
 * a video/movie*.
 */
export const bed_under = (kind) => (exclusive_of(kind) ? "paused" : "plays")

/**
 * **When a presentation ends by itself** — `{at, until}` in ms, or `null` when
 * only a hand (or the video's own end) takes it down. **Only a reel has a
 * clock** (§7.3's three modes): a cast of any kind — a picture included — lasts
 * until it is replaced or dismissed, and a pin lasts even longer. A reel shows
 * each presented item for [`REEL_MS`], because a reel that waits for a hand is
 * a stopped reel; a film in a reel still ends at its own end, and a track in a
 * reel is advanced by its element, not by this clock.
 */
export function hold_of(kind, at = Date.now(), { reel = false, pin = false } = {}) {
	const k = String(kind)
	// a film is held by nothing: it ends when it ends, in every mode
	if (exclusive_of(k)) return null
	// **a cast has no clock, and a pin's one record has none either** — the
	// photograph that used to disappear after 8 s is the bug this says is gone
	if (mode_of({ reel, pin }) !== "reel") return null
	// a bed record in a reel is a track: the session moves on at its element's end
	if (channel_of(k) === "bed") return null
	const from = Number(at) || Date.now()
	return { at: from, until: from + REEL_MS }
}

/**
 * **What follows an item that ended** (§7.5): the session's next index — or, on a
 * **pin**, the first one again, because a photo frame's whole job is to keep
 * going. A cast's reel does **not** loop (§7.3): its last item is the end of it,
 * and `null` is "nothing follows".
 *
 * The one line that differs, so "a pinned reel may loop" cannot leak into a
 * cast's reel: a caller asks with the flag it means, and `screens.js` asks with
 * the home's own.
 */
export function after_of(session, { pin = false } = {}) {
	const items = Array.isArray(session?.items) ? session.items : []
	if (!items.length) return null
	const at = Math.max(0, Math.trunc(Number(session.index) || 0)) + 1
	if (at < items.length) return at
	return pin ? 0 : null
}

/** Has a presentation's own end arrived? (`until` absent is "a hand's to end") */
export const expired = (present, now = Date.now()) =>
	!!present && Number(present.until) > 0 && Number(now) >= Number(present.until)

/**
 * **Which acts clear a presentation** (§7.3's owner rule, and no fourth rule):
 *
 * - `dismiss` — the hand taking it down;
 * - a **new bed**: a `load` (a session) or a `play` whose record is a bed
 *   record. Asking for a song is asking for the song;
 * - `stop` — nothing is left on a screen nobody asked for (§7.6).
 *
 * **Never a bed action**: `skip` advances the bed and the note stays, and
 * `pause`/`seek`/`name` do not even change what is on. A `play`/`present` of a
 * presentation is the presentation itself, not a clearance.
 */
export function clears_presentation(verb, channel = "") {
	const v = String(verb)
	if (v === "dismiss" || v === "stop") return true
	if (v === "load") return true
	return v === "play" && String(channel) === "bed"
}

/**
 * **Is the room's transport on the glass?** (§7.3) The bed's (`full`,
 *  `hairline`) always is: those are the room's own controls, and the picture
 *  under them is a cover or a note a hand asked to see. A **video's** is away
 *  by default and comes back on a gesture (`touched` — a `performance.now()
 *  the component writes; the timer is the component's too), because three big
 *  discs in the middle of a film is the owner's bug of 2026-11-21.
 *
 *  **A paused video keeps its controls**, and that is the one asymmetry: a
 *  picture with no controls is a room that cannot be started again from a
 *  remote, so `playing` off is `shown` on, whatever the clock says. */
export function transport_shown(
	transport,
	{ playing = false, touched = null, now = 0, hold = STRIP_MS } = {}
) {
	const t = String(transport)
	if (t === "none") return false
	if (t !== "video") return true
	if (!playing) return true
	if (touched == null) return false
	return Number(now) - Number(touched) < hold
}

/**
 * **The word for what a kind is**, on a screen and in a hand's strip
 * (`docs/vidni.md` §7.12): the drawer's own vocabulary, so a hand says "a
 * picture" about the same thing the stage draws full-bleed. A kind this table
 * has no word for is "something" — never a guess at a medium.
 */
export const KIND_WORDS = {
	audio: "a sound",
	note: "a note",
	raster: "a picture",
	raw: "a picture",
	vector: "a picture",
	video: "a video",
	document: "a page",
	unknown: "a sentence",
}
export const word_of = (kind) => KIND_WORDS[String(kind)] ?? "something"

/**
 * **What casting one record of this kind is** (`docs/vidni.md` §7.12) — the
 * picker's one sentence, and the cue verb the press becomes, derived from the
 * same three answers the stage itself obeys ([`channel_of`],
 * [`exclusive_of`], [`hold_of`]) and never retyped:
 *
 * - a **bed** kind is a `play`, not a `present`: music is the bed, and §7.3 has
 *   one channel for it — the new record replaces what the screen is playing;
 * - a **video** takes the screen and pauses the music until it ends;
 * - an **image** or a **note** shows over the music until a hand takes it down
 *   (a cast has no clock, §7.3); inside a **reel** each is held [`REEL_MS`];
 * - anything else (a `document`, an `unknown`) is its name and one sentence,
 *   and the music keeps playing ([`bed_under`]).
 *
 * `reel` is a session's item, where everything a reel presents is held
 * [`REEL_MS`] (§7.3's slideshow).
 */
export function cast_of(kind, { reel = false } = {}) {
	const k = String(kind)
	if (channel_of(k) === "bed") {
		return { act: "play", said: "takes the music's place on the screen" }
	}
	if (exclusive_of(k)) {
		return { act: "present", said: "takes the screen, and the music pauses until it ends" }
	}
	// the reel's own arithmetic, so the sentence cannot drift from the clock
	const held = hold_of(k, 1, { reel })
	if (held) {
		const secs = (Number(held.until) - Number(held.at)) / 1000
		return { act: "present", said: `shows for ${secs} s, then the reel moves on` }
	}
	if (k === "note" || IMAGE_KINDS.includes(k))
		return { act: "present", said: "shows over the music until you take it down" }
	return { act: "present", said: "shows as its name and one sentence, and the music keeps playing" }
}

/**
 * **What a hand's surface is looking at** (`docs/vidni.md` §7.12) — the corner
 * act's subject, resolved from the claims mounted surfaces have published
 * (`@stores/subject`). Pure, so "the newest claim with a record wins" is a cell
 * rather than a component's hope.
 *
 * A claim is `{record, kind, title, session?, at}`: a session is an album
 * published as a **reel** (a slideshow), and a record is anything else. A claim
 * with neither is not a subject; a surface that leaves withdraws its own claim,
 * so the one under it is the subject again.
 */
export function subject_of(claims) {
	let best = null
	for (const claim of claims ?? []) {
		if (!claim) continue
		const record = String(claim.record ?? "")
		const session = claim.session ?? null
		if (!record && !session) continue
		if (!best || Number(claim.at) >= Number(best.at)) best = claim
	}
	if (!best) return null
	return {
		record: String(best.record ?? ""),
		kind: String(best.kind ?? ""),
		title: String(best.title ?? ""),
		session: best.session ?? null,
		at: Number(best.at) || 0,
	}
}

/** **What a press on the corner act becomes**, for the subject it knows: a
 *  `load` when the subject is a reel (a session), else the kind's own verb
 *  ([`cast_of`]). One decision, so the button and the picker cannot disagree. */
export const subject_act = (subject) =>
	(subject?.session ? "load" : cast_of(subject?.kind ?? "").act)

/**
 * **What the stage actually draws**, given the two channels: whether the cover
 * is behind a presentation at all (§7.3's "no cover behind it" for a video) and
 * which transport the room wears — `"video"` (the video's own), `"hairline"`
 * (the bed's, under a note or an image), `"full"` (the cover's) or `"none"`.
 */
export function drawn({ bed = null, present = null } = {}) {
	const has_bed = !!bed?.item
	const has_present = !!present?.item
	const video = has_present && present.mode === "video"
	return {
		cover: has_bed && !video,
		note: has_bed && has_present && present.mode !== "video",
		present: has_present,
		transport: video ? "video" : has_bed ? (has_present ? "hairline" : "full") : "none",
	}
}

/**
 * **The stage echo's `present`** (`docs/vidni.md` §2, §7.3) — what the screen
 * says is up: `{record, kind, at, until?}`. The bed's own `session`/`index` are
 * not here: a presentation is not a session change, which is why this is a
 * field of its own and not a second session.
 */
export function present_row(present) {
	if (!present?.record) return null
	const row = { record: String(present.record), kind: String(present.kind ?? ""), at: Number(present.at) || 0 }
	if (Number(present.until) > 0) row.until = Number(present.until)
	return row
}
