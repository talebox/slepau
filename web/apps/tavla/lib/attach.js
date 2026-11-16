/**
 * The composer's file tray: what has been picked, pasted or dropped, and
 * where each upload stands.
 *
 * A chat POST never carries bytes — a message carries a *reference* to a
 * media record (`slepau/tavla/src/types.rs`), so a file that hasn't landed in
 * kurji is not sendable. That is what the states are for, and why the composer
 * waits while one is still going up.
 *
 * **A paste arrives here three ways**, all of them the household rule's
 * (`common/clipboard.js`'s `decide`, asked with this chat's own guard): a
 * pasted file, a pasted path list the shell read (`stores/bridge.ts`'s
 * `read_path`), and a pasted **text too long for a chat** — the words are
 * handed here as one record of their own (`pasted_file`), because a chat is
 * not a note with a page-sized textarea. A paste that fits the guard never
 * comes here at all: it is the message.
 *
 * `upload(drops, on_file)` is the one injected door: store.js passes the shared
 * batch door (`@stores/media`'s `post_many`), so **one add is one batch** —
 * the whole pick crosses under one id, with one card and one plan. The tray
 * hands it the drops and the door reports each one back by identity
 * (`on_file(drop, record)` as it lands, `on_file(drop, null, error)` as it
 * fails): `post_many` answers in completion order and a failed file leaves no
 * result, so a position and a name are both guesses — only the drop the door
 * was handed names the chip.
 *
 * **A picked record is a chip with nothing to wait for.** The other door into
 * the tray is a *library record* the media picker chose — already in kurji,
 * because that is what a record is — so it never touches `upload`: [`hold`]
 * lands it `ready` on arrival and the send carries its id, the same tray and
 * the same `take` ([`record_chip`]).
 */
import { get, writable } from "svelte/store"

import { PASTED, decide, refine } from "../../../common/clipboard.js"
import { duration_pretty } from "../../../common/utils/media.js"
import { FAMILIES, family_of, label_of } from "../../kurji/file_icons.js"
import { media_url, record_id } from "./media.js"

/**
 * **The chat's own guard**, refined from the household base
 * (`common/clipboard.js`'s `GUARD`, the note's two thousand lines and two
 * hundred kilobytes).
 * A chat is not a note: a message is a few lines of talk, and anything longer
 * is a file that the model can ask for by name. `lines` twelve is a paragraph
 * or two before the bubble has swallowed the conversation; `bytes` a thousand
 * is the same paragraph spelled in UTF-8. Tavla's own POST cap (`BODY_MAX`,
 * `slepau/tavla/src/serve.rs`, 2 MiB) is not this number: it is what the box
 * will *accept*, and this is what a message should *be*.
 */
export const CHAT_BUDGET = refine({ lines: 12, bytes: 1000 })

/** **What a paste into the composer is** — the household rule, asked with the
 *  chat's guard and whether a shell is here to read a path (a browser page has
 *  no `read_path` at all). */
export const pasted = (clip, { can_read_paths = false } = {}) =>
	decide({ clip, budget: CHAT_BUDGET, can_read_paths })

/** The file a long pasted text becomes: the words, as a record — the chip is
 *  the message then, and the words are not also typed into the bubble. */
export const pasted_file = (words) =>
	new File([words], PASTED.name, { type: PASTED.type })

/**
 * **The box's own record names are not words.** A picture a tool drew is
 * `tavla_<uuid>_1.png` (`slepau/tavla/src/tools/gen_image.rs`), and a
 * recording the box named is no better: as a chip label that is a wall of
 * characters in a pill, and the row crops off the one part that still says
 * what the file is — its extension. A uuid, bare or prefixed, is no more a
 * person's word.
 */
const GENERATED = [
	/^tavla_/i,
	/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-/i,
	/^[0-9a-f]{16,}(\.\w+)?$/i,
]

const generated = (name) => GENERATED.some((re) => re.test(`${name ?? ""}`.trim()))

/** A chip's label, at most this many characters: a name longer than this is
 *  clipped **around its extension** (`the lake trip of that after…png`),
 *  because the extension is the part that still says what the file is. */
const LABEL_MAX = 26

const clipped = (name) => {
	if (name.length <= LABEL_MAX) return name
	const ext = /\.([a-z0-9]{1,8})$/i.exec(name)
	const tail = ext ? `.${ext[1]}` : ""
	return name.slice(0, LABEL_MAX - tail.length - 1).trimEnd() + "…" + tail
}

/** The kinds a chat has a person's word for, where kurji's tile has room for
 *  `label_of`'s extension instead. Sound is the one kind whose *length* is the
 *  fact worth a glance — a voice note is `0:12` before it is a byte count. */
const KIND = [
	[/^audio\//, "Voice note"],
	[/^video\//, "Video"],
	[/^application\/(x-)?pdf$/, "PDF"],
]

/**
 * **What a tile whispers** — the tray's one word about a file, from what the
 * record *is* and never from parsing its name.
 *
 * The picture outranks the name (`FileChips.svelte`): a tile is the media — a
 * thumbnail, a poster, a waveform, a family's glyph — and this is the small,
 * ellipsised line over its foot, not the tile's reason to exist. The owner's
 * report of the old chip (2026-11-03) is the rule now: *the names are taking up
 * MORE space than the media itself, the media isn't speaking*. So the label
 * still has to be honest (a box-named record says its kind, a person's name
 * says its own), but it is read second, and the raw name is the whole tile's
 * `title`.
 *
 * A tile is a glance, not a datasheet. The name is the whisper only when a
 * person's hand wrote it (clipped around the extension, above); a name the box
 * minted says nothing a reader can use, so the tile whispers the kind and the
 * one honest fact instead:
 *
 *   - a picture is its thumbnail, so its whisper is only the size (`1.2 MB`) —
 *     never a word beside a picture — or `Picture` before a record answers,
 *     because a tile is never empty (the ✕ would stand alone);
 *   - `Voice note · 0:12` (the duration when the record has one, else its
 *     size), `Video · 1:04`, `PDF · 1.2 MB`;
 *   - anything else is the size and the extension: `1.2 MB · .zip`.
 *
 * The raw name is not lost — it is the tile's `title` (`FileChips.svelte`).
 *
 * `bytes` is the caller's formatter (`@utils/utils`'s `bytes_to_pretty`),
 * handed in so this file stays importable by `node --test` — the shape of a
 * size is that module's business and is not restated here, exactly as the
 * message band's `card_of` hands it over (`lib/media_band.js`).
 */
export function chip_label(file, bytes = String) {
	const name = `${file?.name ?? ""}`.trim()
	if (name && !generated(name)) return clipped(name)
	const type = `${file?.type ?? ""}`.toLowerCase()
	const size = file?.size > 0 ? bytes(file.size) : undefined
	if (type.startsWith("image/") || file?.image) return size ?? "Picture"
	const length = duration_pretty(file?.duration)
	const kind = KIND.find(([re]) => re.test(type))?.[1]
	if (kind) return [kind, length ?? size].filter(Boolean).join(" · ")
	const word = label_of(type, name)
	const ext = word && word !== "file" ? `.${word}` : ""
	return [size, ext].filter(Boolean).join(" · ") || "file"
}

// ── what a tile draws (`FileChips.svelte`) ──
//
// The tray's tiles are the media, so a tile's face is a rule and not a template
// branch: sound is its waveform, a picture its thumbnail, a video its `ss=1`
// poster, and anything else its family's glyph and hue
// (`apps/kurji/file_icons.js`). The rule is here — pure, and beside the chip's
// whisper — because it is the same question the whisper asks ("what *is* this
// file?") answered with a picture instead of a word.

/** The extensions a **name** can still answer when the record said nothing.
 *  The edit box's files are a message's view (`{id, name, url}`, no mime —
 *  `slepau/tavla/src/types.rs`), so the only word about a picture there is the
 *  uploader's own name. `file_icons.js` has no image/video families (a picture
 *  is its bytes, never a glyph), so the two kinds it cannot spell are spelled
 *  here — the one place that needs them. */
const PICTURE_EXT = /\.(png|jpe?g|gif|webp|avif|heic|heif|bmp|tiff?|svg)$/i
const MOVIE_EXT = /\.(mp4|m4v|mov|webm|mkv|avi|ogv)$/i

/**
 * **What a tray tile shows**: `"image"`, `"video"`, `"audio"` or `"doc"`.
 *
 * The record's own answer first (`type`, which a landing patches on from
 * `meta.type`), the picked file's `image` hint beside it, and — only where both
 * are silent — the uploader's extension. A held library record
 * (`record_chip`) and a landed one always carry the type; the edit box's files
 * carry none, which is why the fallback exists at all.
 */
export function tray_face(file) {
	const type = `${file?.type ?? ""}`.toLowerCase()
	const name = `${file?.name ?? ""}`
	if (type.startsWith("image/") || file?.image || PICTURE_EXT.test(name)) return "image"
	if (type.startsWith("video/") || MOVIE_EXT.test(name)) return "video"
	if (type.startsWith("audio/") || family_of(type, name) === "audio") return "audio"
	return "doc"
}

/** **A document's tile**: its family, the hue and glyph that family draws
 *  (`family_of`/`FAMILIES`, the same pair kurji's library tiles and the chat's
 *  cards wear), so a zip is never a generic square. `hue` undefined is the
 *  plain family (`file`), which the tile draws muted. */
export const doc_face = (file) => {
	const family = family_of(`${file?.type ?? ""}`, `${file?.name ?? ""}`)
	const face = FAMILIES[family] ?? FAMILIES.file
	return { family, hue: face.hue, glyph: face.glyph }
}

/**
 * **Move one attachment to `at`** — the order a drag or an arrow key asked for.
 *
 * `at` is the position in the list **with the moved file taken out** (0..n-1),
 * which is exactly what a drop position is: the strip computes where the tile
 * lands among the *other* tiles (`drop_slot`), so no caller has to reason about
 * whether the hole it opened is before or after the thing it is moving. The
 * list is the attachment order — the order the files go out in — so this is
 * the tray's own order, never a drawing's. Ids and keys ride with their chip;
 * nothing is re-made, and a key that is not in the list changes nothing.
 */
export function move_to(files, key, at) {
	const list = [...(files || [])]
	const from = list.findIndex((f) => f?.key === key)
	if (from < 0) return list
	const [moved] = list.splice(from, 1)
	const to = Number.isFinite(at) ? Math.max(0, Math.min(list.length, Math.trunc(at))) : from
	list.splice(to, 0, moved)
	return list
}

/**
 * **Where a dragged tile would land**, as a position among the *stationary*
 * boxes — the argument [`move_to`] takes.
 *
 * `boxes` are the other tiles' boxes in reading order (`{x, y, w, h}`, viewport
 * px), and `x`/`y` are the pointer. The scan is a strip's: a pointer left of a
 * tile's middle lands before it, and a pointer past every box lands at the
 * end. The row test that a wrapped grid also needed (`y < b.y` lands before the
 * row) survives on purpose and is now only *slack* — the tray is one row, and a
 * hand that drifts off it vertically still gets the answer it was reaching for
 * instead of nothing. It is monotone — moving right or down never moves the
 * answer left or up — which is what keeps a drag from shivering between two
 * slots under one finger.
 *
 * **`boxes` is read at the moment of the question, never at the press**
 * (`FileChips.svelte::boxes`). A one-row tray scrolls under the hand — by its
 * own edge ([`autoscroll_dx`]), by a sweep's momentum, or because the browser
 * moved it — and a snapshot taken at `pointerdown` would place the gap where the
 * row *was* (up to twenty tiles away by the end of a long drag, which is the
 * whole of what the one-row scroller broke about the drag).
 */
export function drop_slot(boxes, x, y) {
	const list = boxes || []
	for (let i = 0; i < list.length; i++) {
		const b = list[i]
		if (y < b.y) return i
		if (y <= b.y + b.h && x < b.x + b.w / 2) return i
	}
	return list.length
}

/**
 * **How the tray moves, and the still version of it.** One place the durations
 * live, so a cell can pin them and `FileChips.svelte` can hand them to Svelte's
 * transitions: a tile flies in, a taken-off tile flies out, and a hand's lift is
 * a shadow and a scale. Under `prefers-reduced-motion: reduce` every duration is
 * **0** — that audience gets the still version, never a slower one
 * (`common/utils/expand.js` makes the same call for the viewer's expansion).
 */
export const tray_motion = (reduced) => ({
	enter: reduced ? 0 : 180,
	exit: reduced ? 0 : 140,
	lift: !reduced,
})

/** **A tray or view file's record**: the picture's own url first (a chip's
 *  `url` is the record's route), then the chip's `id`. `null` for a file that
 *  has not landed — there is nothing to open, walk to, or ask about. */
export const record_of = (file) => record_id(file?.url) ?? file?.id ?? null

/**
 * **The tray's walk — the stage's own list.** Every record the tray holds, in
 * tray order, **whatever kind it is**: a picture, a video, a sound, a
 * document, a file. A sound is a stop in the same walk as a picture — the
 * stage draws it as its ring, with the transport in the hollow (`Media`'s
 * `face="ring"`) — and a document is its first page with the reader behind a
 * button. That is not a new surface: the stage already had a face for every
 * kind, and the tray was the only place that pretended otherwise (the owner,
 * 2026-11-04: *when attaching images and audio together if I click on images
 * the viewer comes up but doesn't let me scroll through the rest of the audio
 * attachments*).
 *
 * A chip still going up has no record and is no stop; a record the tray does
 * not hold opens alone; and a record attached twice walks once (the stage
 * walks by id, so a duplicate would be a stop that is already on screen).
 */
export function tray_walk(files, file) {
	const ids = []
	for (const f of files || []) {
		const id = record_of(f)
		if (id && !ids.includes(id)) ids.push(id)
	}
	const id = record_of(file)
	if (!id) return []
	return ids.includes(id) ? ids : [id]
}

/**
 * **The one-row scroller's own numbers**, in CSS px — the drag and the scroll
 * sharing a strip.
 */

/**
 * **How long a finger must hold a tile still before it is picked up.** A
 * one-row tray has one axis, and both of the things a thumb does on it are
 * sideways: sweep to scroll twenty-one attachments, or carry one tile to
 * another place. Nothing in a pointer's first 8 px tells those apart, so the
 * strip takes the sweep (`FileChips.svelte::on_drag` pans the row itself, 1:1
 * under the finger) and **the hold is what says "this one, not the row"** —
 * the gesture every phone's own photo strip uses for the same reason. It is
 * long enough not to fire on a tap (a tap on glass is 60–120 ms), short enough
 * not to feel like a wait.
 */
export const TRAY_HOLD = 300

/** **How near the row's edge the hand starts moving it**, in CSS px: inside this
 *  band the strip scrolls itself, so a tile can be carried to a place that is
 *  not on screen — which is the only way the twenty-first attachment is
 *  reachable by a drag that began at the first. */
export const TRAY_EDGE = 64

/** **How fast the row runs at the very edge**: CSS px per frame at 60 fps (about
 *  1200 px/s), ramped down to nothing at `TRAY_EDGE` so the row *yields* to the
 *  hand rather than jumping — see [`autoscroll_dx`]. */
export const TRAY_SCROLL = 20

/** **The most a released sweep can hand the row**, in px/frame: a flick's speed
 *  as the finger measured it, clamped so a fast one cannot throw the strip past
 *  the place a person was aiming at. */
export const TRAY_FLING_MAX = 42

/** **When a fling has stopped**: below half a pixel a frame there is nothing left
 *  to see, and a frame loop that runs for a fraction of a pixel is a loop that
 *  never ends. */
export const TRAY_FLING_MIN = 0.5

/** **What a frame of a fling keeps**: an exponential decay, the same shape the
 *  log's own ease uses (`lib/autoscroll.js`), so a throw reads as one gesture
 *  rather than as a coast on rails. */
export const TRAY_FLING_DECAY = 0.92

/**
 * **The row yielding at its edge** — how many px the strip scrolls this frame,
 * signed for `scrollLeft` (positive runs toward the end). `x` is the hand, `left`
 * and `right` the row's own edges, all in viewport px.
 *
 * Nothing in the middle of the row, and inside the band the speed ramps with the
 * **square** of how deep the hand is: a px inside the band is a crawl, half way
 * in is a quarter of `max`, and at (or past) the edge is all of it. That ramp is
 * the whole difference between a row that yields and a row that lurches, and it
 * makes the last stretch of a long strip — the part a hand cannot see — a place
 * the hand still controls.
 *
 * Total: no row (`left`/`right` missing) answers 0, and a hand outside the row
 * entirely is past one edge and gets that edge's full speed.
 */
export function autoscroll_dx({ x, left, right, edge = TRAY_EDGE, max = TRAY_SCROLL } = {}) {
	if (!Number.isFinite(x) || !Number.isFinite(left) || !Number.isFinite(right)) return 0
	// how far *inside* each band the hand is; 0 when it is outside it
	const from_left = Math.max(0, edge - (x - left))
	const from_right = Math.max(0, edge - (right - x))
	if (from_left <= 0 && from_right <= 0) return 0
	// a row narrower than two bands answers both: the deeper one wins, and a tie
	// (the exact middle of a strip too short to scroll) answers the start.
	const deeper = Math.max(from_left, from_right)
	const step = max * Math.min(1, deeper / edge) ** 2
	return from_right > from_left ? step : -step
}

/** **A sweep's hand-off to the row**: the finger's own px/frame, clamped to
 *  [`TRAY_FLING_MAX`] and killed under [`TRAY_FLING_MIN`]. Total — a still finger
 *  hands over nothing. */
export const fling_of = (vx) =>
	Math.abs(Number(vx) || 0) < TRAY_FLING_MIN
		? 0
		: Math.max(-TRAY_FLING_MAX, Math.min(TRAY_FLING_MAX, vx))

/** **One frame of a fling**: the same throw, a little slower. */
export const fling_next = (vx) => {
	const next = (Number(vx) || 0) * TRAY_FLING_DECAY
	return Math.abs(next) < TRAY_FLING_MIN ? 0 : next
}

/**
 * **Where a one-row strip is hiding something** — the two booleans an edge shadow
 * needs. `left` when the row has been carried off its start, `right` when its
 * content runs past the pane: the tray is a strip that scrolls sideways
 * (`index.scss`'s `.files`), and one row of tiles that stops at the pane's edge
 * looks finished (owner, 2026-11-02: *make it clear that there's more
 * attachments by drawing a shadow on either the left and/or right side*).
 *
 * All three numbers are the scroller's own (`scrollLeft`, `clientWidth`,
 * `scrollWidth`), and a `slack` of one px is deliberate: a sub-pixel `scrollLeft`
 * at the start is not a hidden tile, and a shadow that appears on a rounding
 * error is a shadow that lies. Total — a row that has not been measured (no
 * width, no content) hides nothing.
 */
export function more_sides({ scroll = 0, width = 0, span = 0 } = {}, slack = 1) {
	const at = Number(scroll) || 0
	const pane = Number(width) || 0
	const all = Number(span) || 0
	if (!(pane > 0) || !(all > 0)) return { left: false, right: false }
	return { left: at > slack, right: at + pane < all - slack }
}

/** **The breath of room a revealed tile keeps from the row's edge**, in CSS px:
 *  a tile brought flush against the edge reads as cut off. */
export const TRAY_PEEK = 12

/**
 * **The `scrollLeft` that shows a tile** — what a keyboard move is worth when the
 * tile lands past the edge of the strip.
 *
 * `left`/`right` are the tile's, `view_left`/`view_right` the row's, all viewport
 * px; the answer is the row's own scroll, moved the **least it can** and only
 * when the tile is not wholly inside the row's own edge band (`margin`, see
 * [`TRAY_PEEK`]). Already visible answers `scroll_left` unchanged, which is what
 * keeps a keyboard re-order from scrolling a row that did not need it: ←/→ on a
 * visible tile moves the tile and leaves the strip where the person put it.
 * Clamped at 0 — there is no scroll above the start of a strip.
 */
export function reveal_scroll({
	left,
	right,
	view_left,
	view_right,
	scroll_left = 0,
	margin = TRAY_PEEK,
} = {}) {
	if (![left, right, view_left, view_right].every(Number.isFinite)) return scroll_left
	const lo = view_left + margin
	const hi = view_right - margin
	if (left >= lo && right <= hi) return scroll_left
	// a tile wider than the row (never, at a tile's size) is pinned by its start
	if (left < lo) return Math.max(0, scroll_left - (lo - left))
	return scroll_left + (right - hi)
}

/**
 * **The tray's hand-sized numbers**, in CSS px — what a control *owns*, never
 * what it draws. `FileChips.svelte` hands `TRAY_HIT` to the sheet as
 * `--tray-hit`, and the one control a tile wears (the ✕) is that number wide: a
 * 44 px target is the smallest a thumb hits reliably, and the drawn disc inside
 * it stays small enough to leave the picture its room. The old disc was the
 * target and the disc at once (1.15 rem), which is the owner's report of
 * 2026-11-04: *the play and remove buttons are too tiny*. The play disc he named
 * in the same breath is gone entirely (`FileChips`'s header): a tile is one
 * door, and a sound is played in the stage it opens.
 */
export const TRAY_HIT = 44

/**
 * **What makes a press a drag.** A pointer must travel this far (px, straight
 * line) before the tile leaves the flow; less than that is a tap, and a tap on
 * a tile is the door (or the sound's transport). A finger on glass wobbles a
 * few px on its own, so 0 was never an option and 1 was a wrong tap waiting.
 */
export const TRAY_GRAB = 8

/**
 * **A library record, already in kurji, as a tray chip.** The attach path's
 * other kind of arrival: the media picker chose a record, so there are no
 * bytes to send and no `sending` state — the chip is `ready` the moment it is
 * held. Its shape is the tray's own (`create_tray`'s chips), and its name is
 * the record's, never invented: a record the box didn't name falls back to
 * its id, the way the box itself labels it. The facts the chip's label is
 * built from ([`chip_label`]) come off the record the picker handed over.
 */
export const record_chip = (record, key) => ({
	key,
	name: record?.name || record?.id || "file",
	type: record?.meta?.type || "",
	size: record?.meta?.size,
	duration: record?.meta?.probe?.duration,
	image: `${record?.meta?.type ?? ""}`.startsWith("image/"),
	state: "ready",
	id: record.id,
	url: media_url(record.id),
})

/**
 * **The words a failed attach owes back.** A long paste is the person's words;
 * if the door refused the record they must come back to the box rather than
 * leaving a failed chip and a silence (`left_behind`'s rule, one step further:
 * there the words were still on screen, here they were the paste).
 *
 * `chips` is what that add resolved with (`add` answers with the batch's own
 * chips), so this is about the paste's own file and not a neighbour's.
 */
export const give_back = (words, chips = []) =>
	(chips || []).some((f) => f.state === "error") ? words : ""

/**
 * The names of the chips a send left behind: the ones that never landed, so
 * `take` took none of them (`state === "error"`).
 *
 * A failed chip does not hold the words hostage — the message is the person's
 * and goes, without the file — but it is not silently dropped either: the
 * composer says the send went without it, and the chip stays in the tray to
 * be taken back off or tried again.
 */
export const left_behind = (files = []) =>
	files.filter((f) => f.state === "error").map((f) => f.name)

/**
 * **Can this send?** One rule, read by the Send mark, by the handler behind
 * it, and by the store's own sender (`store/turns.js` asks it rather than
 * spelling it again) — with `send` keeping the last word: it takes `take()`'s
 * landed files and answers `null` when the words and the tray are both empty.
 *
 * The words are trimmed (the box stores a markdown line), and a message may
 * be files and no words — then the files are the message. **Only files that
 * landed count**: `take` keeps `state === "ready"` and nothing else, so a tray
 * of only failed files is not a message — it is a tap that would do nothing at
 * all, silently, which is the bug this rule fixes.
 */
export const sendable = ({ text = "", files = [], uploading = false, wait = false } = {}) =>
	(String(text).trim() !== "" || files.some((f) => f.state === "ready")) && !uploading && !wait

export function create_tray(upload) {
	/** The files, oldest first: `{key, name, type, size, duration, image, state,
	 *  id?, url?, error?}` — the facts the chip's label is built from
	 *  (`chip_label`) ride on the chip, so nothing parses a name to draw one. */
	const files$ = writable([])
	let next_key = 1

	const patch = (key, fields) =>
		files$.update((list) => list.map((f) => (f.key === key ? { ...f, ...fields } : f)))

	/** Is this key still in the tray? A removed file has nobody to tell. */
	const held = (key) => get(files$).some((f) => f.key === key)

	/**
	 * Take files into the tray and start **one batch** — one `upload` call for
	 * the whole add, so the door mints one id and one card for it. Resolves
	 * when every file has landed or failed — with **this add's own chips**, so a
	 * caller can ask what happened to what it handed in (`give_back`) — and the
	 * UI does not wait at all.
	 */
	function add(files) {
		const batch = [...(files || [])].filter(Boolean)
		if (!batch.length) return Promise.resolve([])
		const keys = new Map()
		const drops = []
		const chips = []
		for (const file of batch) {
			// The drop is `post_many`'s own shape, and a shaped drop survives
			// `media.ts`'s `drop_of` *unchanged* — so the door hands this very
			// object back (`batch_upload`'s `on_file`) and a chip is landed by the
			// file it came from, never by a position in the completion list (a
			// failure shifts every answer after it).
			const drop = { file }
			const key = next_key++
			keys.set(drop, key)
			drops.push(drop)
			chips.push({
				key,
				name: file.name || "file",
				// The picked file's own guess at what it is, which the record's
				// answer replaces when it lands (`settle`): what a file *is*
				// comes from the box that holds it (`attachments.rs`).
				type: file.type || "",
				size: file.size,
				// A hint for the chip's thumbnail, nothing more.
				image: `${file.type || ""}`.startsWith("image/"),
				state: "sending",
			})
		}
		files$.update((list) => [...list, ...chips])
		/** One file of the batch settled: land it on its record, or leave its
		 *  chip in `error` with the door's own reason. A chip taken off has
		 *  nobody to tell. */
		const settle = (drop, record, error) => {
			const key = keys.get(drop)
			if (key == null || !held(key)) return
			if (error) return patch(key, { state: "error", error: error?.message || String(error) })
			if (!record?.id) return patch(key, { state: "error", error: "no id came back" })
			patch(key, {
				state: "ready",
				id: record.id,
				url: media_url(record.id),
				// The file's own name is what the transcript will carry (the
				// label the message is sent with).
				name: drop.file.name || record.name || "file",
				// …and the record is the one answer for what the file *is*, its
				// size and its length: the chip's label is built from these
				// (`chip_label`), never from the name.
				type: record.meta?.type || drop.file.type || "",
				size: record.meta?.size ?? drop.file.size,
				duration: record.meta?.probe?.duration,
			})
		}
		return upload(drops, settle).then(() =>
			get(files$).filter((f) => [...keys.values()].includes(f.key))
		)
	}

	/** Take the landed files off the tray: a send's own snapshot. */
	function take() {
		const landed = get(files$).filter((f) => f.state === "ready")
		files$.update((list) => list.filter((f) => f.state !== "ready"))
		return landed
	}

	/**
	 * **A library record becomes an attachment.** A record the picker chose is
	 * already in kurji — that is what a record *is* — so nothing goes up and
	 * the upload door is never called: the chip is `ready` on arrival and
	 * `take` sends it with its id. Only a record with an id is an attachment
	 * (an id is the message's whole reference); anything else is dropped.
	 */
	function hold(records) {
		const chips = [...(records || [])]
			.filter((r) => r?.id)
			.map((r) => record_chip(r, next_key++))
		if (chips.length) files$.update((list) => [...list, ...chips])
		return chips
	}

	/** A POST that failed: the files are the user's again (rule 4's undo). */
	function restore(files) {
		if (!files?.length) return
		files$.update((list) => [...files, ...list])
	}

	/**
	 * **A saved draft's chips come back** (`lib/draft.js`): each one is a media
	 * record that already landed, so *nothing is uploaded here* — the message it
	 * rides carries the same reference it would have carried before the chat was
	 * left. They take **fresh keys** (`next_key` is never re-used, so a restored
	 * chip cannot collide with a live one) and are `ready` on arrival. A chip
	 * without a record id is not one that can come back: it is dropped here
	 * rather than drawn as a chip whose send would fail.
	 */
	function adopt(chips) {
		const back = [...(chips || [])]
			.filter((c) => c?.id)
			.map((c) => ({
				key: next_key++,
				name: c.name || c.id,
				type: c.type || "",
				size: c.size,
				duration: c.duration,
				image: !!c.image,
				state: "ready",
				id: c.id,
				url: c.url || media_url(c.id),
			}))
		if (back.length) files$.update((list) => [...list, ...back])
		return back
	}

	/**
	 * Drop one, landing or not. An upload already on its way keeps going:
	 * nothing ends up referencing the record, so it is the collector's
	 * (`claims.rs` — the registry is what keeps bytes alive).
	 */
	function remove(key) {
		files$.update((list) => list.filter((f) => f.key !== key))
	}

	/**
	 * **The order the files go out in, changed by hand.** A drag or an arrow key
	 * on a tile (`FileChips.svelte`) lands here: `at` is the place the tile was
	 * dropped, counted among the *other* files ([`move_to`]). The tray's order
	 * is the attachment order a send carries (`take`), so this is not cosmetic —
	 * it is which picture the message puts first. Nothing is uploaded, nothing
	 * is re-keyed; the list is the same attachments, re-spelled.
	 */
	function move(key, at) {
		files$.update((list) => move_to(list, key, at))
	}

	/**
	 * Drop everything, landing or not — the tray leaving with the chat it was
	 * filled in. An upload already on its way keeps going: nothing ends up
	 * referencing the record, so it is the collector's (`claims.rs`), exactly as
	 * one chip taken off by hand (`remove`).
	 */
	function clear() {
		files$.set([])
	}

	return { files$, add, hold, take, restore, adopt, remove, move, clear }
}
