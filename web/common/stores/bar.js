/**
 * **What this device's bar shows** (`docs/vidni.md` §7.2, §7.7) — one
 * derivation, so the pill in the launcher, home's strip and the ear at the
 * bottom edge cannot say different songs.
 *
 * **Attached (a screen's echo stands): the echo.** The session's item, its
 * place and the screen's own clock — `position`/`duration`/`playing` — exactly
 * as `@stores/screens` reads them off `stage/{device}`. **Detached: the hand's
 * own element**, `@stores/sound`, as it has always been.
 *
 * **Two questions live here, and they are not one** (§7.2): *what is this hand
 * on* is the bar (`bar$`), and *is a screen playing this record* is the
 * roster's ([`playing_on`], which a record's own face asks). The bar cannot
 * answer the second: its echo (`strip_of_bar`) is `null` unless this hand is
 * attached to that exact screen, and a page standing beside a playing screen is
 * not.
 *
 * The bug this exists for (the owner, 2026-11-21: *"the older song is shown for
 * anything that only shows the store values"*): while a hand is attached, its
 * own element holds the last song it played locally — `begin_at` sends a
 * `load` and touches nothing in the palm (`@stores/queue`'s doc) — so every
 * surface that read `$sound` directly kept naming the **older** song while the
 * room was playing another. rilti's bar was right because it already read the
 * echo. One derivation, three call sites, no fourth copy.
 *
 * **The top channel is the bar's truth** (§7.3, the surface audit 2026-11-27):
 * while a **film** owns the screen (`stage.js::exclusive_of`), its own
 * `show.position`/`playing`/`duration` are the bar's transport and clock, not
 * the bed's — the bed is paused under a film, and a phone that clocked the
 * music while a film played named the wrong thing and could not pause it. A
 * **still** (a note, a picture) keeps the bed's transport and clock: the music
 * is still playing under it, and the still has no clock of its own.
 *
 * **A record's kind says which door has its face** (`apps/talebox/stage.js`):
 * audio, video and the pictures are kurji's, and a presentation of one of them
 * is named by its own `/{id}` and `/{id}/facts`; a **note** is chunk's record
 * ([`chunk_owned`], `cue.js::NOTE`), drawn on the screen by its own words and
 * never by this bar — kurji's record doors can only refuse a note's id. So a
 * note over the bed leaves the bar on the bed, whose record does have a face and
 * whose clock the bar wears anyway (§7.3). The owner's report (2026-11-22): a
 * chunk page asked `/kurji/kurji/tadok_lifap/peaks` and `/facts` every echo —
 * the note's id, at a door that never had it.
 *
 * **This module imports `@stores/sound`, `@stores/queue` and pure tables** —
 * `stage.js`, `cue.js`, `session.js` and rilti's `browse.js` (one lookup of an
 * album by the key its shelf gave it), none of which holds a store and none a
 * socket, so a login page still does not pull chunk's socket in (`@stores/queue`
 * and its graph hold no socket either; that is the rule this module keeps). It
 * also reads `@stores/lists`, which owns the *read* of a bed's list — a cache
 * and a promise, no socket until an owner is asked (`album_items` is the app's
 * own shelf seam, `playlist_items` a `fetch`, `note_of` the only wire call and
 * only for a reel) — because **the bar is the one fold that names a bed**
 * (§7.2): a list's item is resolved here, once per `(kind, source)`, and the
 * roster's own question ([`playing_on`]) reads the same copy. `remote$`
 * lives here rather than in
 * `@stores/screens` so a common component (the serration) can read the bar
 * without pulling that store; `@stores/screens` sets it and re-exports it, so
 * every existing import is unchanged. `attached$` is the other store this file
 * may not spell for itself (§7.2: *one truth for which screen*), so it is read
 * from the store that owns the hand's music rather than copied here — see the
 * two stores below.
 */
import { derived, writable } from "svelte/store"
import { BED_KINDS, chunk_owned, exclusive_of, word_of } from "../../apps/talebox/stage.js"
import { channels_of, channel_of, contested, listed, list_said_of, named_of, room_pose, screen_at, strip_of_bar } from "../../apps/talebox/cue.js"
import { item_of, place_of, session_key } from "../../apps/talebox/session.js"
import { album_of } from "../../apps/rilti/browse.js"
import { sound } from "./sound.js"
import { attached$, finished, track_of } from "./queue.js"
import { items_of, watch_lists } from "./lists.js"
import { as_named } from "./facts.js"
import { poster_url } from "../utils/media.js"

/** **The attached screen's echo, as a bar draws it** — `null` when no cast
 *  stands. Written by `@stores/screens::claim`; re-exported from there as
 *  `remote$` (the name the rest of the tree knows). */
export const remote$ = writable(null)

/**
 * **The reading's own facts** — `{attached, name, quiet, taken_at, held_by,
 * held_at}`: the screen this reading *is of*, its name, whether it went quiet
 * under the hand, and the two clocks that outlive the attachment (§7.4).
 *
 * `@stores/bar` is a common store (a login page may draw the serration), so it
 * cannot import `@stores/screens` (chunk's socket). The facts a bar needs *about
 * the reading* — the screen's name, whether it went quiet, whether another hand
 * is driving it — are published here by `@stores/screens` as they happen, and
 * this file folds them with the echo. `taken_at`/`held_at` are **page-clock
 * instants**, not booleans and never a box stamp: `taken_at` is this page's
 * `Date.now()` at the takeover, and `held_at` is `cue.js::seen_at`'s reading of
 * the hand's row — a takeover and a hold both expire with `AUTHORITY_MS` (§7.4)
 * and the bar says the sentence while the authority is live, with no timer of
 * its own (`cue.js::contested`).
 *
 * **This store is not the truth for *which screen*** (§7.2). `attached$`
 * (`@stores/queue`) is, because the hand's own music and the hand's own
 * attachment both name it, and a bar that read a *reading's* opinion of which
 * screen it is on would be a second vote on a relationship one store owns. The
 * `attached` word is carried here so a fact can be read beside the reading it is
 * about — the derivation below guards every use of it (`mine`), and the clear on
 * the empty edge ([`clear_facts`]) is what keeps the stale pair from existing
 * at all.
 */
export const attach$ = writable({ attached: "", name: "", quiet: false, taken_at: 0, held_by: "", held_at: 0 })

/**
 * **A bar cannot outlive the screen it is the bar of** (`docs/vidni.md` §7.2) —
 * one truth for *which screen*, and the reading's facts are cleared on its own
 * edge, whoever wrote it.
 *
 * The bug this exists for (the owner, 2026-11-28: the room and home said
 * *detached* while rilti's bar still read a screen — pose `landing` (*"waiting
 * for the screen…"*, the screen's name) and its door row *Attach*): `take it
 * with me` is a **second writer** of `attached$` (`@stores/queue::take`), and it
 * wrote `attached$.set(null)` itself. The facts used to be cleared only by
 * `@stores/screens::detach`, which `take` reached only as a *side effect* of the
 * `stop` it sent the screen (`cast`'s `if (verb === "stop") detach()`) — so with
 * no cast installed (a page that never loaded the screens, a test) or a write
 * the box refused, the local let-go left `attach$` naming a screen no
 * `attached$` agreed with, and a bar that outlived its screen. A local fact must
 * not depend on a wire write, so the clear hangs on the store's own edge, here,
 * where the facts live.
 *
 * The clock that outlives a detach is kept, and it is `taken_at`'s alone (§7.4:
 * a takeover sentence stands after the attachment it emptied); `name` is kept as
 * `detach` has always kept it, and lends nothing while `attached$` is empty —
 * the derivation's guard answers the same question for a pair that names
 * *another* screen, which no edge can see.
 *
 * **Only an empty attachment clears them**, and that is not an oversight:
 * `@stores/screens::attach` writes the facts *before* the truth, so a named
 * screen whose facts name another one is the shape of a press still in flight —
 * an eager clear there would wipe the attachment it is making. A bar that
 * outlived its screen is the empty case, and only the empty case.
 */
const clear_facts = () =>
	attach$.update((all) => ({ ...all, attached: "", quiet: false, held_by: "", held_at: 0 }))
attached$.subscribe((on) => {
	if (!String(on ?? "")) clear_facts()
})

/**
 * **The bar's own presses** (`docs/vidni.md` §7.2, §7.3) — the three
 * `@stores/screens` spells (`bar_toggle`, `bar_seek`, and the pair beside them),
 * published here by that store at boot so a **common** surface can hand a
 * transport press to the bar's truth without pulling the room's socket in
 * (`@stores/bar` may not import `@stores/screens`: a login page draws the
 * serration). `null` until the room is loaded — a page that never did (a cell, a
 * door with no screens) moves its own element, as it always did.
 *
 * **Why this is a seam and not a second spelling**: the functions are
 * `@stores/screens`' own, installed once (`screens.js::route_bar`), and a
 * surface calls `bar_acts.toggle()`/`.seek(s)` instead of re-deciding *where a
 * press goes* from `$bar` a second time. The bug it exists for is the owner's
 * (2026-11-29): a viewer's player drew the screen's paused palm and its own
 * element's clock while the room played — *"the hand's player and the room's
 * player are two different states"* — so the face reads the fold **and** its
 * presses follow it.
 */
export let bar_acts = null
/** Install the bar's acts — `@stores/screens`' façade, once, at boot. */
export const route_bar = (acts) => (bar_acts = acts)

/** The bar with nothing on it — a store with no sound and no screen. */
export const empty_bar = () => ({
	remote: false,
	// **the attachment's own pose** (`cue.js::room_pose`): `own`, `bar`, `landing`
	// or `quiet` — what the bar is about, beside which truth it draws
	pose: "own",
	// **another hand took it, or holds it now** (§7.4) — the two sentences that
	// outlive the reading and expire with authority (`cue.js::contested`)
	taken: false,
	held_by: "",
	device: "",
	name: "",
	id: "",
	src: "",
	title: "",
	under: "",
	// who it is by, when the screen's reading carries it (`2 of 6`'s neighbour: a
	// row that says *what* and *where in it* owes the artist beside them)
	artist: "",
	playing: false,
	position: 0,
	duration: 0,
	place: "",
	pending: null,
	refused: null,
	present: null,
	// **the session a bar compares** (`kind:key`) and its place — `0`/`""` when
	// the bar names a lone record, which has no place in a list to claim
	session: "",
	index: 0,
	of: 0,
	// which channel the transport and clock belong to: a film's own, or the bed's
	film: false,
	// what kind of record the bar names, and — when there is nothing to press —
	// the kind's word (`"a picture"`, `stage.js::word_of`)
	kind: "",
	still: "",
	// does the bar name no body at all (an attached screen holding nothing)?
	blank: false,
	// **does this hand have a body of its own to come back to?** (§7.1) — a quiet
	// screen's one press is *let go and play here*, and a palm with no sound has
	// nothing to resume (`@stores/screens::let_go_here`)
	palm: false,
	// is there anything a transport could act on at all (a still's name is not)?
	transport: false,
	// **a bed that names a list this page has not read** (`docs/vidni.md` §7.2):
	// *not yet* — a second word, so it is never said as `blank`'s *nothing* — and
	// the refusal the same bed earns when its owner answers nothing (`gone`). The
	// reference itself is `remote.list`; these are the state words, beside
	// `blank`. A bar whose list is read has both `false`.
	unresolved: false,
	gone: false,
	home: "gear",
	error: "",
})

// ── the list behind a bed, read once and kept ────────────────────────────
/** **The three words a bed's list can be in** — `""` when the bed names no list,
 *  `unresolved` while this page has not read it, `gone` when its owner answered
 *  nothing. `resolved` is not a word a surface reads: the item is.
 *
 *  **The one owner of the hand's copy is here** (`docs/vidni.md` §7.2). A bed is
 *  a reference (`{kind, source}`) and its items live at the list's owner; the
 *  bar is the fold that names a bed on every surface (the attached screen's echo
 *  and a record's own face asking [`playing_on`]), so the resolution lives beside
 *  it, **cached per `(kind, source)`** — a roster of ten screens on one album is
 *  one read, and a surface never asks per frame (`bed_at` is a synchronous read
 *  of this cache; only a miss starts a read).
 *
 *  The read itself is `@stores/lists::items_of`'s, the page's one resolution of
 *  a list, and its rules are kept: a **failure is never an answer** (`ask` below
 *  drops a refusal and re-asks after [`LIST_RETRY_MS`] — a page-long `null` is a
 *  bed dead until reload), and a list the page forgets (`watch_lists` — a saved
 *  playlist, a re-cast naming the list, a bed changing shape) is dropped here on
 *  the same event, so the next read is a new question. */
const RESOLVED = "resolved"
const UNRESOLVED = "unresolved"
const GONE = "gone"

/** **How long a list its owner could not answer is trusted as unresolved**, ms —
 *  not a page tick (one request a second at a list that cannot answer) and not
 *  forever (a bed dead until reload). The number `hand.js`'s per-device mirror
 *  kept, moved to the copy every seam shares. */
const LIST_RETRY_MS = 5_000

/** **One entry per list this page asked for** — `kind:source` → `{list, state,
 *  asked, refused}`. Not a store: a surface reads [`bed_at`], and the
 *  [`beds$`] counter is what a fold subscribes to so it re-reads when one lands. */
const beds = new Map()

/** **A bed's list moved** — one bump per resolution, forget or refusal, so the
 *  bar's fold, the roster and the claim repaint when a read lands rather than on
 *  the next wire beat. A counter, not a catalogue: the cache is [`beds`]. */
export const beds$ = writable(0)
let bumps = 0
const bumped = () => beds$.set(++bumps)

const bed_key = (list) => `${String(list?.kind ?? "")}:${String(list?.source ?? "")}`

/** **Ask the owner, once per list** — the in-flight guard and the retry window
 *  are this cache's own; the promise is `items_of`'s and is shared with every
 *  other reader of the same list. */
function ask_bed(list) {
	const kind = String(list?.kind ?? "")
	const source = String(list?.source ?? "")
	if (!source) return
	const key = bed_key(list)
	let entry = beds.get(key)
	if (!entry) beds.set(key, (entry = { list: null, state: UNRESOLVED, asked: 0, refused: 0 }))
	const now = Date.now()
	if (entry.state === UNRESOLVED && entry.asked) return
	if (entry.state === GONE && now - entry.refused < LIST_RETRY_MS) return
	entry.asked = now
	items_of({ kind, source }).then((list) => {
		// **a forgotten list is not this answer's** (`watch_lists` dropped the
		// entry while the read was out): the next `bed_at` starts a new question
		if (beds.get(key) !== entry) return
		entry.asked = 0
		entry.list = list ?? null
		entry.state = list ? RESOLVED : GONE
		entry.refused = list ? 0 : Date.now()
		bumped()
	})
}

/** **What a bed's list is on, as this page knows it** — the *synchronous* read
 *  every surface asks (a drain must never wait on a catalogue):
 *
 *     {state, list, item}   // state is "", "unresolved", "gone" or "resolved"
 *
 *  A miss asks the owner and answers `unresolved`; an owner who answered nothing
 *  is `gone` (and is asked again after [`LIST_RETRY_MS`]); a read list's index is
 *  `item_of`'s, so a bed whose index names no item is `gone` too — the list is
 *  here, the thing it stands on is not. `item` is the record the bed is playing:
 *  its id, title, artist — **never a copy of the catalogue**, just the one item.
 *
 *  `index` is the *bed's* (`bed.index`), never the one this page happened to
 *  draw: a row that moved and a resolution that has not caught up are two
 *  answers, and the row's is the one the screen is on. */
export function bed_at(list, index = list?.index) {
	const source = String(list?.source ?? "")
	if (!source) return { state: "", list: null, item: null }
	const entry = beds.get(bed_key(list))
	if (!entry || entry.state === UNRESOLVED || entry.state === GONE) {
		ask_bed(list)
		return { state: entry?.state ?? UNRESOLVED, list: null, item: null }
	}
	const item = item_of(entry.list, index)
	return item ? { state: RESOLVED, list: entry.list, item } : { state: GONE, list: entry.list, item: null }
}

// **a forgotten list wakes every reader** (`./lists.js::watch_lists`): dropping
// the entry is the whole of it, and the bump asks the fold to read again — which
// is the new question, not a cached answer
watch_lists((key) => {
	if (beds.delete(key)) bumped()
})

/** **The record a row's bed names** — the roster's own lookup, and the reason a
 *  list bed can be followed at all: a lone record's `record`, else the item the
 *  list stands on at the row's index (`docs/vidni.md` §7.2). `""` while the list
 *  is unread — the read is started here, and [`beds$`] repaints the caller when it
 *  lands (`@stores/hand::screens$` re-emits, so a record's own face asks again). */
function record_named(row) {
	const named = named_of(row)
	if (!named) return ""
	if (named.record) return String(named.record)
	if (!listed(named)) return ""
	return String(bed_at(named, named.index)?.item?.id ?? "")
}

/**
 * **Is a screen playing this record, and where is it?** (`docs/vidni.md` §7.2)
 * — the **roster's** fact, and a different question from the bar's: the bar
 * answers *what is this hand on* ([`bar$`], and a hand that is not attached is
 * its own element), while a record's own face — kurji's inspector's dial, a
 * grid tile's strip — asks *is this record playing anywhere in the room, and
 * where*. Reading the second off the bar was the owner's *still not tracking*
 * (2026-11-29): the bar's echo (`strip_of_bar($bar)`) is `null` unless this hand
 * is attached to **that exact screen** (`hand.js`'s claim publish), so a page
 * standing beside a playing screen drew its own paused element.
 *
 * `rows` is the roster (`@stores/hand::screens$`: every screen's `stage` row,
 * already inside the box's freshness window and stamped with this page's
 * `heard_at`). The fold asks each row:
 *
 * - **which record it names** is `named_of` — a film's own `show`, else the
 *   bed's body: a lone record's id, or the **item a list stands on**, read from
 *   the one bed cache ([`bed_at`], per `(kind, source)`, kicked here and
 *   repainted by [`beds$`]);
 * - **a still names a picture, not a clock**, so `screen_at` is the row's own
 *   gate: a photograph over a stopped room follows nothing;
 * - **whose seconds they are** is `channel_of` — a film's own clock, else the
 *   bed's — and `row_at` turns the row's age into an instant on **this page's**
 *   clock (`docs/vidni.md` §6), the one arithmetic `Screens.svelte` draws a
 *   row with. The device's `sampled_at` is never subtracted from `Date.now()`.
 *
 * A **playing** row wins over a paused one of the same record. `null` is "no
 * screen is playing it" (or no id to ask about): the caller's element is the
 * bar's then, as always.
 */
export function playing_on(rows, id, now = Date.now()) {
	const want = String(id ?? "")
	if (!want) return null
	let paused = null
	for (const row of Array.isArray(rows) ? rows : []) {
		if (record_named(row) !== want) continue
		// **a row that is words has no second to follow** (§7.3): `screen_at` is the
		// gate *and* the second, so a photograph over a stopped room is null here
		const at = screen_at(row, now)
		if (at == null) continue
		const channel = channel_of(row)
		const fact = {
			device: String(row?.device ?? ""),
			name: String(row?.name || row?.device || ""),
			position: at,
			duration: Number(channel?.duration) || 0,
			playing: !!channel?.playing,
		}
		if (fact.playing) return fact
		paused ??= fact
	}
	return paused
}

/**
 * **The record the bar is on** (`docs/vidni.md` §7.2, §7.3) — the one
 * fold rilti's bar and its pages share, so the bar's name and a row's mark
 * cannot draw two records. `bar$` is the bar's truth; this is *which record in
 * it*, and whose words say its name:
 *
 * - **while a reading stands, the room's** — the record `@stores/bar` names
 *   (a film's, else the bed's), whether or not this hand's element holds one:
 *   the hand's own queue is never the bar while attached (§7.2). `transport` is
 *   the room's own gate: a still names a picture and there is no row to mark.
 * - **otherwise the hand's element's** — the queue's track only while the
 *   element really holds it (`$sound.id`, never the queue's index: a queue that
 *   stands on a track is not a record playing), and a record streamed on its
 *   own while it has not played out.
 *
 * `local` is that record's own tags when this hand's queue holds the id — the
 * page's names win over the box's, which says a record by its *file name*
 * (`07 Take My Pain Away.flac`) and a playlist's record by no title at all.
 * `null` is a real answer: a record this page cannot name, whose fallback is
 * the box's own word (rilti's bar asks `@stores/facts`). It is a **lookup by
 * id**, never by name: the box and the shelf are two catalogues.
 *
 * A queue whose tracks carry no `album`/`artist` **is** the album it names, so
 * the queue's own two words stand in for a record's missing tags; a playlist's
 * do not — its `title`/`artist` are the list's, which is the owner's report
 * (*"the playlist bar says Favorites · rubend"*).
 *
 * `session` is the reading's own `kind:key` while it stands (`""` otherwise):
 * what a *container's* mark (a list row, an album card) compares with
 * `session.js::session_key`, where a record's row compares `id`.
 */
export function on_bar_of(bar, queue, sound) {
	const strip = strip_of_bar(bar);
	if (strip) {
		if (!strip.id)
			return {
				id: "",
				// **the loud line's own word** (§12.1): a screen at its gear is the
				// screen's name, a still with no bed under it is its phrase (`a
				// picture on the screen`) — never the home line, which is the faint one
				title: strip.title || (strip.blank ? strip.home_said : strip.name),
				local: null,
				transport: false,
				playing: false,
				// **a list's ring does not wait for its item** (§7.2): the session is
				// the reference's `kind:key`, so a bed whose item is still being read
				// lights the list it names — the two states that reach this branch
				// with no id and no session (a gear, a still over nothing) name no
				// list, so `""` is unchanged for them
				session: strip.session,
			};
		return {
			id: strip.id,
			title: as_named(strip.title, strip.id),
			local: named_in(queue, strip.id),
			transport: !!strip.transport,
			playing: !!strip.playing,
			session: strip.session,
		};
	}
	// **attached with no reading is the screen's nothing** (§7.2): `landing` and
	// `quiet` are rows about a screen, and the palm's paused song is not the bar
	if (bar?.pose !== "own")
		return {
			id: "",
			title: String(bar?.name ?? ""),
			local: null,
			transport: false,
			playing: false,
			session: "",
		};
	const current = queue ? track_of(queue) : undefined;
	if (current && sound?.id && current.id === sound.id)
		return {
			id: String(current.id),
			title: String(current.title ?? ""),
			local: named_in(queue, current.id),
			transport: true,
			playing: !!sound.playing,
			session: "",
		};
	if (sound?.src && !finished(sound)) {
		const id = String(sound.id ?? "");
		return {
			id,
			title: as_named(sound.title, id),
			local: named_in(queue, id),
			transport: true,
			playing: !!sound.playing,
			session: "",
		};
	}
	return null;
}

/** **The record a page's row marks** — every surface that draws "this record is
 *  on" asks this, so a row and the bar cannot name two records. It is
 *  [`on_bar_of`]'s `id` while the bar has a **transport** (`strip.transport` for
 *  a reading, an element for a hand): a still names a picture and no row of any
 *  page can be that, and a screen at its gear names nothing at all. `""` is
 *  "no row is on".
 */
export const mark_of = (bar, queue, sound) => {
	const on = on_bar_of(bar, queue, sound);
	return on?.transport ? on.id : "";
};

/** **The key half of a session** — `session_key`'s second word
 *  (`@apps/talebox/session`): `album:["Mira Vane","Night Ferry"]` gives the
 *  shelf's own key, and `playlist:playlist:anna/favorites` gives
 *  `playlist:anna/favorites`, which is exactly the word a queue's `key` carries
 *  (`@stores/queue`: a playlist's key is `playlist:<id>`). A session's kind is
 *  one of the closed words (`session.js::KINDS`), so the **first** colon is the
 *  separator and never a key's own character. `""` for a session with no key. */
const key_in = (session) => {
	const said = String(session ?? "");
	const at = said.indexOf(":");
	return at < 0 ? "" : said.slice(at + 1);
};

/** **Does a screen stand over this hand?** (`docs/vidni.md` §7.2) — the pose's
 *  own question (`cue.js::room_pose`): `own` is the palm's element and the one
 *  pose with no screen behind it; `bar`, `landing` and `quiet` are all a screen's.
 *  A raw bar carrying only its echo (`remote`) says it too, so a caller that
 *  never met `bar$` cannot fall back to the stale queue either. */
const screen_stands = (bar) => !!bar?.remote || String(bar?.pose ?? "own") !== "own";

/**
 * **The one container a page lights** (`docs/vidni.md` §7.2) — the *ring*,
 * beside [`mark_of`]'s *mark*: a list's row, an album's card, a lead pick and a
 * Lately row all compare this one key, so no surface spells *which list is on*
 * for itself.
 *
 * - **while a screen stands, the reading's own session** — its key half, the
 *   spelling a container already carries. The list the *screen* is on, never the
 *   one this hand queued: the owner's report (2026-12-01, *"the playlist play icon
 *   doesn't feel to update with the screen when attached … as if they were two
 *   different states"*), and it is `on_bar_of`'s `session` because `begin_at`
 *   sends a `load` and deliberately leaves this hand's queue alone — `$queue$` is
 *   stale for the whole of a cast and may never be the ring.
 * - **detached, this hand's own queue's key** — what every page drew before this
 *   fold existed, unchanged.
 *
 * **A screen with nothing to name lights nothing**, and `""` is that answer (a
 * key is never empty, so an empty key lights no card): a picture or a film is
 * not a list (§7.3 — the bed is paused under a film, which is also why its `2 of
 * 9` is suppressed), a screen at its gear names no body, and a lone record has no
 * container at all. **A list's ring does not wait for its item** (§7.2): the
 * session is the reference's `kind:key`, so a bed whose item this page has not
 * read still lights the list it names, and a slideshow with no clock keeps its
 * ring. The gate is a session existing — only a list bed carries one — never a
 * clock.
 */
export const lit_key_of = (bar, queue) => {
	// **the palm's queue is the ring only while no screen stands** (§7.2)
	if (!screen_stands(bar)) return String(queue?.key ?? "");
	const on = on_bar_of(bar, queue);
	// **a film is not the bed**: its record is no album's row, and the bed under it
	// is paused (`bar$`'s `place`)
	if (bar?.film) return "";
	// **a list's ring does not wait for its item** (§7.2): a bar with no transport
	// can still name a list — one whose item this page has not read, a slideshow —
	// and the session is then the reference's `kind:key`. The gate is a session
	// existing (only a list bed carries one), never a clock.
	if (!on?.transport && !on?.session) return "";
	return key_in(on.session);
};

/**
 * **Is this artist's card lit** — the one container with no key of its own. The
 * wire publishes a *list's* `kind:key` (`session_key`) and an artist is no list,
 * so the card is resolved **locally**, from the key [`lit_key_of`] gives, on the
 * shelf the page already holds: an album by its key (`browse.js::album_of`) and
 * that album's own `artist` tag — both sides of the comparison are one shelf's,
 * never the box's name beside the shelf's.
 *
 * **A playlist lights no artist** (§7.2): its key is no album's, and a list
 * queue's `artist` is the list's *author*, not a record's. `""` is a real artist
 * row (`browse.js::UNKNOWN`, every tagless album in one bucket), so an album by
 * nobody lights that card and only that one.
 */
export const artist_lit = (bar, queue, albums, artist) => {
	const key = lit_key_of(bar, queue);
	if (!key) return false;
	const album = album_of(albums, key);
	return !!album && String(album.artist ?? "") === String(artist ?? "");
};

/** **The record's own tags, from this hand's queue** — a lookup **by id** (`a
 *  record's id is its identity; the titles are two catalogues' words`). `null`
 *  for a record the queue does not hold. An album's queue carries no per-track
 *  `album`/`artist` (its tracks are the album), so the queue's own two words are
 *  the record's; a playlist's queue carries each record's (`playlists.js::
 *  album_of`), so the list's name and author can never stand in for them.
 */
function named_in(queue, id) {
	const want = String(id ?? "");
	if (!want) return null;
	const track = [...(queue?.tracks ?? []), ...(queue?.after ?? [])].find(
		(one) => String(one?.id ?? "") === want,
	);
	if (!track) return null;
	const album_kind = queue?.kind === "album";
	return {
		title: String(track.title ?? ""),
		artist: String(track.artist ?? (album_kind ? queue.artist : "") ?? ""),
		album: String(track.album ?? (album_kind ? queue.title : "") ?? ""),
	};
}

/**
 * **The bar, derived.** `remote` says which truth it is: the screen's echo
 * (`true`, with its `device` so a transport press knows where to write) or this
 * device's own element (`false`).
 *
 * A **presentation** over the bed (`echo.present`, §7.3) names *that* record
 * when the record is kurji's: the words are its own (`@comps/SoundPill` asks
 * the facts door with the id) and the clock stays the bed's, because the bed is
 * what is playing. A **note** is not kurji's (`stage.js::chunk_owned`), so it
 * names nothing here and the bar keeps the bed.
 *
 * **A bed that names a list** (`echo.list`, §7.2) is where the fold spends its
 * fifth input: [`bed_at`] reads the item at the row's index from the page's one
 * cache, and the fold says the item's record, its words, its place and its
 * length. Three words answer for a bed's body and are not one: `blank` (nothing
 * at all — a gear or an empty bed, no presentation), `unresolved` (a list this
 * page has not read yet) and `gone` (its owner answered nothing — a refusal).
 * The bar derives over [`beds$`] so a read landing repaints it at once.
 */
export const bar$ = derived([remote$, sound, attach$, attached$, beds$], ([$remote, $sound, $attach, $on]) => {
	// **the attachment's own state** (§7.2, §7.4, §7.14): which screen this hand
	// is on, whether it went quiet, and the two sentences that expire with
	// authority. The pose is `cue.js::room_pose`'s, so the room's head, the card
	// and rilti's bar cannot say four different things about one attachment.
	//
	// **Which screen is `attached$`'s word, never the reading's** (§7.2: one
	// truth, so *take it with me*'s let-go and a detach cannot be two answers);
	// the facts are the bar's only while the reading is *this* screen's, which is
	// what `mine` asks. A pair that names another screen lends no `name` and no
	// `quiet` — a landing bar falls back to the device id, which is what
	// `cue.js::room_pose`'s `landing` names when nothing has landed.
	const attached = String($on ?? "")
	const mine = String($attach?.attached ?? "") === attached
	const quiet = !!attached && mine && !!$attach?.quiet
	// **the two sentences that outlive the attachment** (§7.4) — deliberately not
	// guarded by `mine`: a takeover is what made this hand let go, and the bar owes
	// the sentence about the screen it has just left (`@stores/screens` clears the
	// hold on the next attach; both expire with authority on **this page's**
	// clock, `cue.js::contested`)
	const taken = !!$attach?.taken_at && contested({ at: $attach.taken_at })
	const held_by = $attach?.held_by && contested({ at: $attach.held_at }) ? String($attach.held_by) : ""
	const pose = room_pose(attached, { echo: !quiet && !!$remote, quiet })
	const attachment = { pose, taken, held_by }
	if ($remote) {
		const present = String($remote.present?.record ?? "")
		const present_kind = String($remote.present?.kind ?? "")
		// **Only a kind with a kurji face is the bar's to name.** A note is chunk's
		// record: its id belongs to no `/{id}/facts` or `/{id}/peaks`, and its words
		// are drawn on the screen by `Note.svelte`, so the bar falls back to the bed.
		const presents = !!present && !chunk_owned(present_kind)
		// **the top channel owns the clock while it is exclusive** — a film (§7.3)
		const film = presents && exclusive_of(present_kind)

		// **Three questions, and they are not one question** (§7.3, §7.13). What
		// this fixes, in the owner's words: an idle screen drew `4:54`, a playhead
		// and a transport (*"it says its in the gear and after attaching it still
		// lets me seek? … seeking and hitting play pause doesn't do anything on the
		// screen"*), and a picture over a stopped room drew the same (*"i've only
		// just put a picture on the screen"*).
		//
		//   `loud`       the channel the clock and the transport belong to (§12.1) —
		//                its name, clock, place and playing;
		//   `faint`      the other channel: `{said, kind, act}` — the phrase a
		//                presentation is (never its file name), the kind a sleeve
		//                is drawn of, and the one act a hand may take on it;
		//   `id`         **the transport's record**, never the presentation's — which
		//                is also what a page's row may mark (§12.0's last defect);
		//   `transport`  is there anything a play/pause or a seek could act on: a
		//                film's own clock, or **a bed whose kind carries one**
		//                (§7.3, `clocked` below);
		//   `clock`      whose seconds the bar draws, and **only while `transport`**.
		//                A row's `position`/`duration` are samples a screen stops
		//                writing when it goes quiet, so an empty screen's last second
		//                is not the bar's to inherit.
		// **the list the bed names, read at its owner** (`docs/vidni.md` §7.2): a bed
		// is a reference (`{kind, source}`) and its items live at the list's owner, so
		// this file's one cache ([`bed_at`], per `(kind, source)`) is where a cast
		// album becomes a name — the item's record, its words, and the state beside
		// them. The reference rides the claim's echo; the *read* is the fold's, which
		// is what lets a record's own face follow the same track ([`playing_on`]).
		const bed_list = $remote.list ?? null
		const held = bed_list ? bed_at(bed_list, $remote.index) : null
		const list_state = String(held?.state ?? "")
		// **the item's own words, read off the one cache** — never a copy the claim
		// kept: a list's item is the list owner's (its record, its title, its place),
		// and the fold is where a surface asks.
		const bed_body = bed_list ? String(held?.item?.id ?? "") : String($remote.id ?? "")
		const bed_kind = String($remote.kind ?? "")
		const bed_title = bed_list ? String(held?.item?.title ?? "") : String($remote.title ?? "")
		const bed_artist = bed_list ? String(held?.item?.artist ?? "") : String($remote.artist ?? "")
		const bed_place = bed_list
			? held?.list
				? place_of({ ...held.list, index: $remote.index })
				: ""
			: String($remote.place ?? "")
		const bed_of = bed_list ? (held?.list?.items?.length ?? 0) : Number($remote.of) || 0
		// **does the bed hold a body** — `present_said_of`'s third input (§12.4.6):
		// `over the music` is a lie when nothing is under it. **A list is a body the
		// bed names**, read or not: the screen is playing a track of an album, and
		// calling that *nothing* was the defect this word exists for.
		const holds = !!bed_body || !!bed_list
		// **the clock's question, not the body's** (§12.1): a kind with no clock —
		// a picture, a note, a reel — lends no transport, so a slideshow has no
		// play/pause and a still is never a second thing to press. **A bed with no
		// kind on the echo is music**: the bed group is `BED_KINDS`' one kind
		// (`stage.js`), and an echo that names a body and no kind is the record a
		// screen holds, never a picture (a picture is a `show`).
		const clocked = !bed_kind || BED_KINDS.includes(bed_kind) || exclusive_of(bed_kind)
		// **the transport is a body this bar can name and press**, so a list whose
		// item is still being read lends none (§7.2's own rule in `press.js`: a list
		// this page has not resolved names no item to step to or to pause). It is
		// not *nothing* — that is `blank`'s word, and the bed names a list.
		const transport = film || (!!bed_body && clocked)
		const clock = film ? $remote.present : $remote
		// **the transport's record** (B1): a film's own, else the bed's body — the
		// picture is never the bar's `id`, so `mark_of` marks the song under it
		const id = film ? present : holds ? bed_body : ""
		// **nothing at all**: no presentation and no body in the bed (a screen at its
		// gear) — the bar's row is then the screen's name and its `home`, never a bar.
		// A *bed* that names a body without a clock (a reel) is not blank: it has a
		// list's name and place to draw (§12.4.4). **And a bed that names a list is
		// never blank**, whatever the list's page has read: `unresolved` and `gone`
		// are the two words beside this one (§7.2).
		const blank = !present && !holds
		// **the two words `blank` was doing two jobs with** — *not yet* and the
		// refusal: a bed that names a list this page has not read (`unresolved`) and
		// one whose owner answered nothing (`gone`). A surface says them instead of
		// falling back to the screen's own name and its `home` row.
		const unresolved = list_state === UNRESOLVED
		const gone = list_state === GONE
		// **The bar's own word for what it names** — `""` means `@stores/facts`
		// names it with `id` (a film's own name, a record the screen holds with no
		// title on the echo). **A screen's name is never a track's title**, which is
		// how the idle bar came to read `jokik_tajas · jokik_tajas`. A still with no
		// bed under it names nothing (`loud.name` is its phrase, `channels_of`). **A
		// list's item has no title until it is read**: its line is the state's own
		// word (`reading the list…` / `the list is gone`), which is the thing the
		// buttons act on, said — never the screen's name a second time.
		const word = film || id ? (id ? bed_title : "") : list_said_of({ unresolved, gone })
		const fields = {
			...attachment,
			remote: true,
			device: $remote.device ?? "",
			// **which screen it is** (§7.13): the slot says it while attached, the
			// same fact rilti's bar and home's row draw
			name: $remote.name || $remote.device || "",
			id,
			blank,
			// **the two words beside `blank`** (§7.2): a bed that names a list this
			// page has not read, and one whose owner answered nothing — never *nothing*,
			// which is `blank`'s alone
			unresolved,
			gone,
			// **does this hand have a body of its own paused under the screen?**
			palm: !!$sound.src,
			// **does the bed hold a body** (the faint line's third input)
			holds,
			// **is there anything to press**: a film's clock, or a bed whose kind has one
			transport,
			src: id ? `/kurji/kurji/${id}` : "",
			// **the sleeve is the presentation's while one stands** (§12.2): a
			// picture's own image, a film's poster, and a note's blank (a note is
			// chunk's record — kurji's poster door can only refuse it); else the
			// loud record's, so a bed keeps the art it had
			cover: present
				? chunk_owned(present_kind)
					? ""
					: poster_url({ id: present, kind: present_kind })
				: id
					? poster_url({ id, kind: bed_kind })
					: "",
			title: word,
			under: word,
			artist: bed_artist,
			playing: transport && !!clock.playing,
			position: transport ? Number(clock.position) || 0 : 0,
			duration: transport ? Number(clock.duration) || 0 : 0,
			// **a place is a session's, and a film has none**: the bed is paused under
			// a film, so its `2 of 9` would number an album nobody is hearing (§7.3)
			// — the same rule rilti's bar keeps, one fold. **A slideshow keeps its
			// place without a clock** (§12.4.4): `2 of 5` is the list's fact, not a
			// second's.
			place: film ? "" : bed_place,
			pending: $remote.pending ?? null,
			refused: null,
			present: $remote.present ?? null,
			// **a screen's kind, off the record it names** (`word_of` is the room's
			// one kind table): the no-transport word a bar owes a still
			kind: id ? bed_kind : "",
			// **what kind of thing is up, when there is nothing to press** — a
			// picture or a note over a stopped room is words, not a clock, and the
			// word is `stage.js::word_of`'s (`"a picture"`), never a fourth spelling.
			// A presentation's kind leads when one stands, because it is the thing up.
			still: transport || !(present_kind || bed_kind) ? "" : word_of(present_kind || bed_kind),
			// **the session a bar compares** — `kind:key`, the one spelling both ends
			// know (`@stores/screens` publishes it so), with its place and length. A
			// bed that names a list has the word even before its item is read (the
			// reference is the key): the ring follows the screen, and `press.js` knows
			// it is a list whose `of` nobody has yet.
			session: bed_list
				? session_key(bed_list.kind, bed_list.source)
				: String($remote.session ?? ""),
			index: Number($remote.index) || 0,
			of: bed_of,
			film,
			// **the home and the echo's refusal** (§7.5, §7.6): the card's own
			// lines, read off this one derivation rather than off `stage` again
			home: $remote.home ?? "gear",
			error: $remote.error ?? "",
		}
		// **the two channels, one rule** (§12.1): `loud`/`faint` are
		// `cue.js::channels_of`'s, and every surface that draws `$bar` directly
		// (the room's pill) reads them beside the flat fields above
		return { ...fields, ...channels_of(fields) }
	}
	// **the reading's own facts without a reading** (`landing`, `quiet`) and this
	// hand's element detached — the same two channels, off the same rule
	const palm_fields = {
		...attachment,
		remote: false,
		// **attached with no reading is not the palm's song** (§7.2): `landing`
		// (the first echo has not landed) and `quiet` (the screen went under the
		// hand) are rows about the screen, and the one thing they may never do is
		// fall back to this hand's own element — the bug the pose exists for
		...(attached
			? {
				...empty_bar(),
				...attachment,
				device: attached,
				name: mine ? String($attach?.name || attached) : attached,
				blank: true,
				transport: false,
				palm: !!$sound.src,
			}
			: {
				device: "",
				name: "",
				id: $sound.id || "",
				src: $sound.src || "",
				cover: $sound.id ? poster_url({ id: $sound.id, kind: $sound.kind || "" }) : "",
				title: $sound.title || "",
				under: $sound.title || "",
				artist: "",
				blank: false,
				// **no screen, no bed**: a detached bar's element names no list
				unresolved: false,
				gone: false,
				palm: !!$sound.src,
				// this hand's own element is its transport, always
				transport: true,
				playing: !!$sound.playing,
				position: Number($sound.position) || 0,
				duration: Number($sound.duration) || 0,
				place: "",
				pending: null,
				refused: $sound.error ?? null,
				present: null,
				film: false,
				kind: String($sound.kind ?? ""),
				still: "",
				session: "",
				index: 0,
				of: 0,
				home: "gear",
				error: "",
			}),
	}
	return { ...palm_fields, ...channels_of(palm_fields) }
})
