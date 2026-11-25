/**
 * **The card's cells** (`@stores/card`): the fold that answers what a lock
 * screen and the phone's media notification draw — `NowPlaying | null` — from
 * `@stores/bar::bar$` while a screen stands and from the hand's own element when
 * none does (`docs/vidni.md` §7.2, §7.3; `docs/ui/rilti.md` §12.1).
 *
 * No store, no DOM, no socket: each cell hands `card_of` a bar as `bar$` builds
 * it and a sound as `@stores/sound` holds it, and reads the answer. The names
 * say what the cell pins, because the whole point of the fold is that a card and
 * the bar cannot say two things about one room.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	BED_PAUSED,
	CARD_HYSTERESIS_S,
	card_acts,
	card_face,
	card_memory,
	card_of,
	card_own,
	card_said,
	faint_of,
} from "./card.js"

/** The empty sound — `@stores/sound::EMPTY`'s shape, and nothing held. */
const silent = {
	id: "",
	src: "",
	kind: "",
	title: "",
	playing: false,
	position: 0,
	duration: 0,
	volume: 1,
	muted: false,
	error: null,
	ended: false,
}

/** A hand's own sound: what `play()` writes. */
const held = {
	...silent,
	id: "note",
	src: "/kurji/kurji/note?type=audio/mpeg",
	kind: "audio",
	title: "a voice note",
	artist: "anna",
	album: "the room",
	artwork: "/kurji/kurji/note?type=image/webp&max=500_2",
	playing: true,
	position: 12,
	duration: 60,
}

/** A bar with a screen standing — `bar$`'s `remote: true` branch, flat fields
 *  (the shape today; `loud`/`faint`/`holds` are `#271`'s fold and are added by
 *  the cells that pin it). */
const screen = (patch = {}) => ({
	remote: true,
	pose: "bar",
	device: "tabula",
	name: "Kitchen",
	id: "",
	title: "",
	artist: "",
	cover: "",
	playing: false,
	position: 0,
	duration: 0,
	place: "",
	present: null,
	film: false,
	kind: "",
	still: "",
	blank: false,
	transport: false,
	session: "",
	index: 0,
	of: 0,
	...patch,
})

/** A hand with no screen — `bar$`'s `remote: false` branch keeps the same
 *  fields, and the card reads `sound$` rather than the bar's copies. */
const hand = (patch = {}) => ({ ...screen(), remote: false, pose: "own", device: "", name: "", ...patch })

// ── every state the room can be in ────────────────────────────────────
test("a bed only: the song's name, its artist, and the bed's clock", () => {
	const card = card_of(
		screen({
			id: "sour",
			title: "Sour Candy",
			artist: "Lady Gaga",
			cover: "/kurji/kurji/sour?type=image/webp&max=500_2",
			playing: true,
			position: 47,
			duration: 158,
			transport: true,
			session: "album:mira-night-ferry",
			index: 1,
			of: 6,
		}),
		silent,
	)
	assert.deepEqual(card, {
		key: "sour",
		title: "Sour Candy",
		artist: "Lady Gaga",
		album: "",
		artwork: "/kurji/kurji/sour?type=image/webp&max=500_2",
		playing: true,
		position: 47,
		duration: 158,
		can_prev: true,
		can_next: true,
	})
})

test("detached: the hand's own sound is the card, album and artist and all", () => {
	const card = card_of(hand(), held)
	assert.deepEqual(card, {
		key: "note",
		title: "a voice note",
		artist: "anna",
		album: "the room",
		artwork: "/kurji/kurji/note?type=image/webp&max=500_2",
		playing: true,
		position: 12,
		duration: 60,
		can_prev: true,
		// **a palm has no next** — a lone record is not a list
		can_next: false,
	})
	// the hand's own sound is the element's, clock included: a paused body keeps
	// its place and its card, which is how one tap resumes it
	const paused = card_of(hand(), { ...held, playing: false, position: 30 })
	assert.equal(paused.playing, false)
	assert.equal(paused.position, 30)
})

test("a picture over a playing bed: the bed's clock, and the picture in the faint line", () => {
	const bar = screen({
		id: "sour",
		title: "",
		artist: "Lady Gaga",
		playing: true,
		position: 47,
		duration: 158,
		transport: true,
		session: "album:mira-night-ferry",
		index: 1,
		of: 6,
		present: { record: "pic", kind: "raster" },
		// **the bar's sleeve is the presentation's while one stands** (§12.1) —
		// bar.js's own `cover`, `poster_url({id: present, kind})`
		cover: "/kurji/kurji/pic?type=image/webp&max=500_2",
	})
	const card = card_of(bar, silent)
	// **the loud channel is the bed** (§12.1): its clock is the card's, and its
	// tune is what the play/pause acts on
	assert.equal(card.key, "pic", "the presentation's record is what the card is about")
	assert.equal(card.playing, true)
	assert.equal(card.position, 47)
	assert.equal(card.duration, 158)
	// **the faint line is the other channel's phrase**, never the picture's file
	// name — and with a phrase standing, the loud item's provenance steps aside
	assert.equal(card.artist, "a picture over the music")
	assert.equal(card.album, "")
	assert.equal(card.artwork, "/kurji/kurji/pic?type=image/webp&max=500_2", "the picture's own cover")
	// **the bar carries no loud word while a presentation stands** (§7.3: its
	// `title` is the record's, not its file name), so the card wears the record's
	// own name — the id until the publisher's facts ask answers (the cell below)
	assert.equal(card.title, "pic", "the presented record, by the rung the bar's pill uses")
})

test("the two-channel bar (#271) names the loud line and phrases the faint one", () => {
	// the fold `bar.loud`/`bar.faint`/`bar.holds` is read when it is there; the
	// flat fields are today's fallback, so the day it lands this cell needs no
	// change to the adapter
	const card = card_of(
		screen({
			id: "sour",
			playing: true,
			position: 47,
			duration: 158,
			transport: true,
			session: "album:mira-night-ferry",
			present: { record: "pic", kind: "raster" },
			holds: true,
			cover: "/kurji/kurji/pic?type=image/webp&max=500_2",
			loud: { name: "Sour Candy", clock: { position: 47, duration: 158 }, place: "1 of 6", playing: true },
			faint: { said: "a picture over the music", kind: "raster", act: "Take the picture down" },
		}),
		silent,
	)
	assert.equal(card.title, "Sour Candy")
	assert.equal(card.artist, "a picture over the music")
	assert.equal(card.playing, true)
	assert.equal(card.position, 47)
	assert.equal(card.duration, 158)
})

test("a note over a playing bed: the blank sleeve and the note's phrase", () => {
	const card = card_of(
		screen({
			transport: true,
			playing: true,
			position: 5,
			duration: 200,
			present: { record: "scribble", kind: "note" },
			// a note is chunk's record: kurji's poster door can only refuse it, so
			// the bar's sleeve is the blank (`bar.js`'s own `cover`)
			cover: "",
		}),
		silent,
	)
	assert.equal(card.artist, "a note over the music")
	assert.equal(card.artwork, "", "the blank sleeve, never a broken picture")
	assert.equal(card.playing, true)
	assert.equal(card.duration, 200)
})

test("a slideshow: a list's item named, and no clock at all", () => {
	const card = card_of(
		screen({
			id: "slide-2",
			title: "Hall",
			place: "2 of 5",
			cover: "/kurji/kurji/slide-2?type=image/webp&max=500_2",
			transport: false,
			present: null,
			session: "album:reel",
			index: 1,
			of: 5,
		}),
		silent,
	)
	assert.equal(card.title, "Hall", "a list's item is named; a lone record's file name is not")
	assert.equal(card.playing, false)
	assert.equal(card.position, 0)
	assert.equal(card.duration, 0, "a reel's kind has no clock — the card must not invent one")
	assert.equal(card.can_prev, false, "no transport, no dead arrow")
	assert.equal(card.can_next, false)
})

test("a film: the film's clock, and the paused bed as the faint word", () => {
	const card = card_of(
		screen({
			film: true,
			transport: true,
			playing: true,
			position: 13,
			duration: 100,
			present: { record: "aurora", kind: "video" },
			holds: true,
			cover: "/kurji/kurji/aurora?type=image/webp&max=500_2",
			artist: "Lady Gaga",
		}),
		silent,
	)
	assert.equal(card.key, "aurora")
	assert.equal(card.playing, true)
	assert.equal(card.position, 13, "the film's own seconds, not the paused bed's")
	assert.equal(card.duration, 100)
	assert.equal(card.artist, BED_PAUSED, "the bed is one word under a film — and why the sound stopped")
	assert.equal(card.album, "")
	assert.equal(card.can_prev, true)
	assert.equal(card.can_next, true)
	// **a film's arrows are its own ±10 s, bound at its own ends** — the two ends
	// are not presses, so the card draws no dead button there
	assert.deepEqual(card_acts(screen({ film: true, transport: true, position: 0, duration: 100 }), silent), {
		prev: false,
		next: true,
	})
	assert.deepEqual(card_acts(screen({ film: true, transport: true, position: 100, duration: 100 }), silent), {
		prev: true,
		next: false,
	})
})

test("a cast over a stopped bed: the presentation named, no clock", () => {
	const card = card_of(
		screen({
			transport: false,
			playing: false,
			present: { record: "pic", kind: "raster" },
			cover: "/kurji/kurji/pic?type=image/webp&max=500_2",
		}),
		silent,
	)
	// **the one state where the presentation is loud** (§12.4.6): nothing else
	// is up, so the phrase carries the whole of it — and the bed's channel is the
	// card's own third word, never the picture's file name
	assert.equal(card.title, "a picture on the screen")
	assert.equal(card.artist, "nothing playing")
	assert.equal(card.playing, false)
	assert.equal(card.position, 0)
	assert.equal(card.duration, 0)
	assert.equal(card.can_prev, false)
	assert.equal(card.can_next, false)
	assert.equal(card.artwork, "/kurji/kurji/pic?type=image/webp&max=500_2")
})

test("a screen holding nothing: no card at all — and the palm's own body when it has one", () => {
	// **a card about silence is worse than no card** (`NowPlaying.kt`'s `clear`)
	assert.equal(card_of(screen({ blank: true, pose: "landing" }), silent), null)
	assert.equal(card_of(screen({ blank: true, pose: "quiet" }), silent), null)
	// a screen at its gear, its echo landed: still nothing to draw
	assert.equal(card_of(screen({ blank: true, home: "gear" }), silent), null)

	// …but a *held* body of the hand's own is a sound, and the only one there is:
	// the card is that element's (and its verbs are the element's)
	const card = card_of(screen({ blank: true, pose: "quiet" }), { ...held, playing: false })
	assert.equal(card.key, "note")
	assert.equal(card.playing, false)
	assert.equal(card_own(screen({ blank: true })), true, "the hand's verbs, not a screen's")
})

test("a stale local element under an attach must not win", () => {
	// the owner's bug: attach pauses the palm's element, and every surface that
	// read `$sound` kept naming the hand's old song while the screen played the
	// real one — `playing: false` for it, with a ▶ that would start a second
	// body in the palm
	const stale = { ...held, id: "older", title: "the older song", playing: false, src: "/kurji/kurji/older?audio" }
	const card = card_of(
		screen({
			id: "sour",
			title: "Sour Candy",
			artist: "Lady Gaga",
			playing: true,
			position: 47,
			duration: 158,
			transport: true,
		}),
		stale,
	)
	assert.equal(card.key, "sour", "the screen's record is the card, never the palm's")
	assert.equal(card.title, "Sour Candy")
	assert.equal(card.playing, true, "the screen is playing, whatever the paused element says")
	assert.equal(card_own(screen()), false, "an attached screen holds the card, so the element's verbs are not the card's")
})

test("an ended or refused body is no card — the notification comes down with the sound", () => {
	assert.equal(card_of(hand(), { ...held, ended: true }), null)
	assert.equal(card_of(hand(), { ...held, error: { status: 0, code: "media", message: "no" } }), null)
	assert.equal(card_of(hand(), silent), null, "nothing held, nothing drawn")
})

test("a card's artwork is a node path — the fetchers make it fetchable", () => {
	// the phone has no cookie (`stores/bridge.ts::artwork_url`) and the lock
	// screen's fetcher wants the loopback origin (`@utils/origin::media_url`), so
	// the fold hands on the record's own path and says nothing about an origin
	const card = card_of(screen({ id: "sour", kind: "audio", transport: true }), silent)
	assert.equal(card.artwork, "", "the bar's sleeve, as the bar has it")
	assert.equal(
		card_of(screen({ id: "sour", cover: "/kurji/kurji/sour?max=500_2", transport: true }), silent).artwork,
		"/kurji/kurji/sour?max=500_2",
	)
})

test("the record's own name: the bar's word, else the facts door's, else the id", () => {
	// **`bar.title` is `""` while a presentation stands** (§7.3: the bar names a
	// record, never its file name), so the card climbs the same rungs the bar's
	// own pill climbs (`@comps/SoundPill`: `as_named(facts.name, id) || id`) —
	// the publisher asks `@stores/facts` and hands the answer in, because this
	// file may not ask a store.
	const film = screen({ film: true, transport: true, present: { record: "aurora", kind: "video" } })
	assert.equal(card_of(film, silent).title, "aurora", "the id, until the door speaks")
	const named = (id) => (id === "aurora" ? "Aurora borealis" : "")
	assert.equal(card_of(film, silent, named).title, "Aurora borealis", "the record's own name")
	// a bed whose echo carries no title is the same rung (`bar.id` is the record)
	const bed = screen({ id: "sour", transport: true })
	assert.equal(card_of(bed, silent).title, "sour")
	assert.equal(card_of(bed, silent, (id) => (id === "sour" ? "Sour Candy" : "")).title, "Sour Candy")
	// **a still over nothing keeps its phrase**: there the phrase *is* the loud
	// line (§12.4.6), so no door is asked for a picture's file name
	const still = screen({ transport: false, present: { record: "pic", kind: "raster" } })
	assert.equal(card_of(still, silent).title, "a picture on the screen")
	// …and the hand's own element climbs the same three rungs
	assert.equal(card_of(hand(), { ...held, title: "" }).title, "note", "the record, not silence")
	assert.equal(
		card_of(hand(), { ...held, title: "" }, (id) => (id === "note" ? "a voice note" : "")).title,
		"a voice note",
	)
})

// ── the clock: anchor on change, never a per-beat re-anchor ───────────
test("the clock re-anchors only when the room disagrees by more than a second", () => {
	const first = { key: "sour", title: "Sour Candy", playing: true, position: 10, duration: 100 }
	const mem = card_memory(first, 0)
	// **the same second, said twice, is not news**: half a second later the room
	// reports a beat of staleness (10.2 against the anchor's 10.5) — the OS is
	// already counting, so nothing is said and the shade's clock does not stutter
	assert.equal(card_said({ ...first, position: 10.2 }, mem, 500), false)
	assert.equal(card_said({ ...first, position: 10.6 }, mem, 1000), false)
	// **a second of disagreement is a re-anchor** — a seek or a jump the echo owns
	assert.equal(card_said({ ...first, position: 12.5 }, mem, 1000), true)
	assert.equal(CARD_HYSTERESIS_S, 1)
	// a paused card's anchor does not move: five seconds later the room still
	// says where it stopped, and the card says nothing
	const stopped = card_memory({ ...first, playing: false, position: 10 }, 0)
	assert.equal(card_said({ ...first, playing: false, position: 10 }, stopped, 5000), false)
	// …but a pause the echo reports at another second is the room's word, and it
	// wins over the interpolation
	assert.equal(card_said({ ...first, playing: false, position: 12.5 }, mem, 1000), true)
})

test("the face is everything but the clock: a name or a capability is news", () => {
	const first = { key: "sour", title: "Sour Candy", artist: "", album: "", artwork: "", playing: true, position: 10, duration: 100, can_prev: true, can_next: true }
	const mem = card_memory(first, 0)
	assert.equal(card_said({ ...first, position: 10.1 }, mem, 200), false, "a tick of the clock is not a face")
	assert.equal(card_said({ ...first, title: "Sour Candy (live)" }, mem, 200), true)
	assert.equal(card_said({ ...first, duration: 101 }, mem, 200), true, "a length arriving is the scrubber")
	assert.equal(card_said({ ...first, can_next: false }, mem, 200), true, "a capability is a button")
	assert.equal(card_said({ ...first, key: "other" }, mem, 200), true, "a new record is a new card")
	assert.equal(card_said(null, mem, 200), true, "the sound is over: take the card down")
	assert.equal(card_said(null, card_memory(null, 0), 200), false, "…and say it once, not every tick")
})

test("the hand's own element keeps its one-second heartbeat", () => {
	const own = { key: "note", title: "a voice note", playing: true, position: 1, duration: 60 }
	const mem = card_memory(own, 0, true)
	// the element ticks four times a second and its position *is* the truth, so
	// the card is refreshed about once a second (the shape it always had)
	assert.equal(card_said({ ...own, position: 1.25 }, mem, 250), false)
	assert.equal(card_said({ ...own, position: 1.5 }, mem, 500), false)
	assert.equal(card_said({ ...own, position: 2 }, mem, 1500), true)
	// a room's card has no such heartbeat: silence while the anchor agrees
	const room = card_memory({ ...own, playing: false, position: 10 }, 0, false)
	assert.equal(card_said({ ...own, playing: false, position: 10 }, room, 1500), false)
})

// ── the two channels' phrases, one at a time ──────────────────────────
test("the faint line is one phrase, and only where another channel stands", () => {
	assert.equal(faint_of(screen({ transport: true })), "", "a bed alone says its own provenance")
	assert.equal(faint_of(screen({ present: { record: "p", kind: "raster" }, transport: true, holds: true })), "a picture over the music")
	assert.equal(faint_of(screen({ present: { record: "p", kind: "raster" }, transport: false })), "nothing playing")
	assert.equal(faint_of(screen({ film: true, transport: true, holds: true })), BED_PAUSED)
	assert.equal(faint_of(screen({ film: true, transport: true, holds: false })), "nothing playing", "a film over nothing paused nothing")
	assert.equal(card_face(null), "", "no card, no face")
})
