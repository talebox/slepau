/**
 * **The stage has three channels** (`docs/vidni.md` §7.3, §7.5, §7.7 C) — the
 * rules that make a screen draw a note *over* the music it is playing, advance a
 * slideshow on its own clock, hand the room to a video, and keep a pinned screen
 * on its pin while a hand casts over it. Pure, so every one of them is a cell
 * with no browser and no box in the room (`stage.test.js`); the store is
 * `@stores/screens`, the pixels are `Vidni.svelte`.
 *
 * The owner's words, and what they became:
 *
 * > a screen should probably keep playing music while the user navigates to a
 * > chunk … and the screen should show the note WHILE playing that music,
 * > though this probably wouldn't be true for a video/movie
 *
 * so a **bed** (music, audio — the session's channel) and a **presentation**
 * (a note, an image, a video) are two things on one screen, and the **idle** is
 * the floor they are drawn over (§7.5 — the owner, 2026-12-06: a pin is
 * wallpaper, and a cast is a widget on it).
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
 * - **a bed action never dismisses a note** ([`bed_under`]): skip
 *   advances the bed and the note stays, and **a new bed does not take what is on
 *   top down either** — a note or a picture stays up over the music that replaced
 *   the one under it (the owner, 2026-11-28: *"make the screen not change the
 *   view to the music when setting a new bed and instead keep showing the cast
 *   (what's on top)"*). Two things do clear it — a `dismiss` (the hand taking it
 *   down) and a `release`/`stop`, which clears the whole room (§7.3: a cast ends
 *   on `home`). The acts are `cue.js::act_of`'s and the ending is
 *   `screen.js::end_show`'s; this table holds no copy of either.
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

/** **Which lifetime a presentation is living.** A reel is asked first: a
 *  pinned reel still advances on the reel's clock (and loops, [`after_of`]),
 *  while a pin of one record never ends. A cast of one record has no clock. */
export const mode_of = ({ reel = false, pin = false } = {}) =>
	reel ? "reel" : pin ? "pin" : "cast"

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
 *  ms (§7.6) — four seconds. It is **not** an echo beat any more: the refusal is
 *  a *change*, written and pinged at once (`screens.js::echo`, `force`), so the
 *  hand's strip reads it before the room moves however slow the sampled beat is
 *  (`cue.js::STAGE_BEAT_MS`, 15 s). What four seconds buys is a person's eyes:
 *  long enough to read the sentence on the strip, and half of a reel's 8 s hold
 *  ([`REEL_MS`]) because a refusal is *news*, not content — the room should not
 *  be held hostage by a card that says nothing plays. */
export const ERROR_MS = 4_000

/** The kinds that are a **bed** (`docs/vidni.md` §7.3's table): music, and only
 *  music. `media.js::kind_of`'s words on the right of the colon are the record's
 *  own probe's answer, never the cue's hint (§4). */
export const BED_KINDS = ["audio"]

/** The picture kinds — `kind_of`'s three, and the ones a reel can show. */
export const IMAGE_KINDS = ["raster", "raw", "vector"]

/** **The kinds that are chunk's, not kurji's**: a note is a chunk record
 *  (`cue.js::NOTE`), so kurji's record doors — `/{id}/facts`, `/{id}/peaks` —
 *  can only answer "no such record" to its id. Every other kind in the tables
 *  above is media, and media lives in kurji. An empty kind is not evidence of
 *  a note, so [`chunk_owned`] calls it kurji's and a caller may ask. */
export const CHUNK_KINDS = ["note"]

/** **Does this kind's home live in chunk rather than kurji?** The predicate a
 *  bar reads before handing a record's id to a kurji door (`@stores/bar`); the
 *  tables above already say which kinds are what, so this adds no fourth
 *  answer — only the door split the tables imply. */
export const chunk_owned = (kind) => CHUNK_KINDS.includes(String(kind))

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

/** **Is the room's transport on the glass?** (§7.3) The bed's (`full`,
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
	// **a reel is a kind too** (§7.3): a screen showing a slideshow has one word
	// for what it is, and it is not "something" — the room's row and the card's
	// sentence both read this table
	reel: "a slideshow",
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
 * **What the stage actually draws**, given the three channels (§7.3, §7.5):
 * whether the cover is behind a presentation at all (§7.3's "no cover behind it"
 * for a video), which transport the room wears — `"video"` (the video's own),
 * `"hairline"` (the bed's, over a floor or under a note), `"full"` (the cover's
 * and the ring's) or `"none"` — and whether a drawing stands over the cover.
 *
 * **The fullscreen player belongs to the empty floor** (the owner, 2026-12-06:
 * *playing music from a hand will always bring the fullscreen audio player if a
 * screen only has an idle value set*). A pin is wallpaper: where the row's idle
 * is anything but the gear, a bed is a **widget** — the hairline strip and the
 * corner's now-playing line — and only a screen with **nothing pinned** wears
 * the ring over its cover. `home` is `cue.js::home_of`'s shape; absent (§7.3's
 * pure callers before there was a floor) is the empty floor.
 */
export function drawn({ bed = null, show = null, idle = null, home = "gear" } = {}) {
	const has_bed = !!bed?.item
	const has_present = !!show?.item
	const floor = !!idle?.item
	// **one predicate for the room's exclusive kind** (`exclusive_of`): a drawn
	// layer carries the record's kind, so a new exclusive kind is a table's edit
	// and not a second literal here. A film is exclusive wherever it is drawn — on
	// the show channel a cast's, on the idle channel a screen pinned to one.
	const video = (has_present && exclusive_of(show.kind)) || (floor && exclusive_of(idle.kind))
	// **is the floor empty?** (§7.5) — the gear (or a caller with no idle channel)
	const bare = home == null || home === "gear"
	return {
		// **no cover behind a video, and none under a floor** (§7.3, §7.5): a pin is
		// wallpaper, and the bed is the strip over it — the cover's two jobs (the
		// ring's ground and the note's scrim) belong to the empty floor
		cover: has_bed && !video && !floor,
		note: has_bed && has_present && !exclusive_of(show.kind) && !floor,
		present: has_present,
		transport: video
			? "video"
			: !has_bed
				? "none"
				: has_present || !bare
					? "hairline"
					: "full",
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
