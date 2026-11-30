/**
 * The lens — **a strip is a lens before it's a filter**: hovering paints
 * its dimension onto the grid, tapping commits (`docs/room.md` §4). Pure,
 * DOM-free, testable.
 *
 * A lens may only paint what the box actually said, and everything it
 * says is in the snapshot now (`snapshot.js`): the facts rows carry the
 * kind (the box's own eight-word answer, so no client-side sniffing
 * ladder survives here), the clocks and the arrival; `snap.marks` carries
 * the librarian's own scores; `snap.colours` the fixed-basis placements.
 * What the snapshot can't answer — a `/members` set still in flight, the
 * tree before `facts/places` lands — paints a dim or nothing at all,
 * never a guess.
 *
 * The grammar is the rail's own (`docs/room.md` §4, item 6): `date`,
 * `blank`, `kind`, `arrival`, `counted`, `meaning`, `strength`,
 * `{token, filter}`, `person`/`{person, name}`, `shelf`/`{shelf, name}`,
 * `{word, kind, word}` — one lens per strip, so the legend stops
 * repeating itself. The kind and shelf tables below have **one home here**:
 * `rail.js` re-exports them for the drawer's chips and `play/corpus.js`
 * imports them for the play room's slabs, so a kind's colour and glyph
 * cannot mean two things on one screen.
 */
import { MIXED_CSS, anchor_css, person_css } from "./anchors.js"
import { conf_of } from "./engine.js"
import { is_moment } from "./librarian.js"
import { places_state } from "./snapshot.js"
import { kind_of, poster_q } from "../../common/utils/media.js"

/** The eight kinds' hues and chromas — one table, read by the grid's tiles,
 * the drawer's chips (`rail.js` re-exports it) and the play room's slabs
 * (`play/corpus.js` imports it); `docs/room.md` §4's colour table. */
export const KIND_HUE = {
	image: 205,
	video: 282,
	audio: 152,
	document: 34,
	text: 58,
	archive: 18,
	code: 320,
	other: 220,
}
export const KIND_SAT = {
	image: 72,
	video: 62,
	audio: 58,
	document: 78,
	text: 52,
	archive: 48,
	code: 55,
	other: 8,
}
export const KIND_GLYPH = {
	image: "🖼️",
	video: "🎬",
	audio: "🎵",
	document: "📄",
	text: "📝",
	archive: "📦",
	code: "⌨️",
	other: "❔",
}

/** What a tile says when the kind table has nothing honest to say: the
 * extension — the name a person calls the file by — lowercased, or `""`.
 * The `other` glyph stays on the *chips*, where the word rides beside
 * it; on the grid three thousand `❔` tiles read as three thousand
 * errors, while `log`, `lock` and a quiet hue read as your machine's
 * own files. */
export const ext_word = (name) => /\.([a-z0-9]{1,8})$/i.exec(name ?? "")?.[1]?.toLowerCase() ?? ""

/** What the room calls a record with no name of its own.
 *
 * A record gets its name from whatever filed it — the drop's filename,
 * the tree leg a machine sent. Between the two there is a real gap: a
 * folder's bytes cross first and its paths land at the end of the run,
 * so mid-ingest a record honestly has no name yet. The room says that
 * instead of drawing a blank slot, and never — ever — prints the word
 * `undefined` at a person. */
export const NAMELESS = "not named yet"

/** A record's name for a label: what it's called, or the honest stand-in. */
export const fact_label = (fact) => fact?.name || NAMELESS

/** The hover line: what it's called, what it weighs, and — only when the
 * room can't spell it — the head of its hash, which is the one handle a
 * nameless record still answers to. */
export const fact_title = (fact, pretty_size) => {
	if (!fact) return ""
	const lines = [fact_label(fact)]
	const size = fact.size ? pretty_size?.(fact.size) : ""
	if (size) lines.push(size)
	if (!fact.name && fact.b3) lines.push(fact.b3.slice(0, 8))
	return lines.join("\n")
}

/** The shelf's traffic light: keep, tuck, system. */
export const SHELF_HUE = { keep: 150, tuck: 45, system: 0 }

/** How loud the wash is: over the browse flow's big photos a whisper is
 * enough; over the build field's dense thumbnails it has to carry
 * (`docs/room.md` §6 pins the two). */
export const TINT_BROWSE = 0.4
export const TINT_BUILD = 0.85

/** One kind's colour — a kind this build doesn't know reads as other,
 * never as a hole in the wash. */
export const kind_css = (k) =>
	`hsl(${KIND_HUE[k] ?? KIND_HUE.other} ${KIND_SAT[k] ?? KIND_SAT.other}% 55%)`

/**
 * **Which kinds are painted as a picture — and so may be zoomed.**
 *
 * `raster`, `vector` and `video` are what the stage's `object-fit: contain`
 * actually draws: one image-shaped thing, with a letterbox around it that is
 * the frame. Those get the zoom, the pan and the "click the black beside it"
 * dismissal.
 *
 * A `video` is the reader's own kind of picture (`zoom.js::MAX_SCALE` is the
 * rule that a video's pixels are worth magnifying too) — but the *reading* of
 * the stage's geometry is still `Details.svelte`'s `natural_of`, which finds an
 * `<img>`, and a video's element arrives through the sound store's adoption
 * instead. So a video stays at fit today: the kind allows the zoom, the
 * element does not yet offer one.
 *
 * `audio`, `document` and `unknown` do not. An audio's stage is a waveform
 * backdrop under *its own transport*, so its first `<img>` is not the picture
 * a hand came to look at — a pinch on the transport must not scale the strip,
 * a drag must not slide it, and a click in the black beside it is not a
 * dismissal. A document's still opens its own reader (the button is the
 * thing), and an unknown's stage is a grid of tiles. No geometry to zoom
 * into, and nothing to pan: the viewer still shows them, its hands just
 * belong to what is drawn (`Details.svelte`).
 *
 * **A camera raw is a picture** (the owner's report, 2026-11-02: *why can't I
 * zoom into these* — a `.CR2` and a `.DNG`). The probe names its own kind
 * (`"raw"`, `db/probe.rs`), which this list did not carry, so every zoom road
 * refused and `Details.svelte::natural_of` answered `[0, 0]`, pinning the view
 * at fit. What the stage paints for one is the record's own derived raster
 * (`lens.js::as_of` falls through to `"image"` for any kind that is not a
 * video, a sound or a document), and those pixels are worth magnifying like
 * any other picture's: `MAX_SCALE` already says past native is allowed.
 */
export const zoomable = (kind) =>
	kind === "raster" || kind === "vector" || kind === "video" || kind === "raw"

/** Old to new, blue to warm, over the **visible** span — never red→green,
 * and never a hue that collides with the anchor legend's own reading. A
 * one-day span sits mid-ramp, like the play room's. */
export const date_css = (ts, span) => {
	if (ts == null || !span) return undefined
	const a =
		span.hi > span.lo ? Math.min(1, Math.max(0, (ts - span.lo) / (span.hi - span.lo))) : 0.5
	return `hsl(${Math.round(220 - a * 195)} 65% 55%)`
}

/** One hue rising out of the grid's own background, so faint reads as
 * "barely" rather than as another category. */
export const str_css = (s) =>
	`hsl(${Math.round(168 - 26 * s)} ${Math.round(10 + 62 * s)}% ${Math.round(26 + 32 * s)}%)`

/** A word's confidence as the word strips' violet, drawn at the strength
 * of the guess. */
export const word_conf_css = (c) =>
	`hsl(265 ${Math.round(18 + 44 * c)}% ${Math.round(30 + 26 * c)}%)`

/** The certainty rings: a literal text hit wears gold, a told/rule word
 * the strips' own violet (`docs/room.md` §4, rings row). */
export const RING_GOLD = "hsl(50 90% 60%)"
export const RING_WORD = "hsl(265 70% 62%)"

/** On the counter — an arrival by hand, or counted in. The attic is
 * everything else it owns. */
export const on_counter = (fact) => fact?.arrival?.how === "drop" || !!fact?.counted

/**
 * **A cell whose picture is its own record's poster** — the counter's wing, and
 * one kind off it: a **recording**. An ingested sound has no attic thumb
 * (`attic::thumb_version` answers `None` for audio, and `Attic.svelte`'s rows
 * never ask one), but its cover-or-waveform *is* the one rung the policy
 * pre-warms for **every** audio row (`db::INITIAL_VERSIONS`'s `audio` line,
 * queued for a page by `prewarm_page`) — so its cell asks the same poster the
 * counter's does, and an imported album shows its sleeves on the wall. Every
 * other kind off the counter keeps `Thumb`'s door (image/video) or its glyph.
 *
 * Without this the box built a picture for every ingested recording and no
 * cell ever asked for it: an imported library was a wall of glyphs (the
 * owner's report, 2026-11-23). One rule, so `Field`, `Room` and `TreeBox`
 * cannot disagree about which wing a sound is in.
 */
export const poster_cell = (fact) => on_counter(fact) || fact?.kind === "audio"

/**
 * A facts row as the record `Media.svelte` wants — every field is the
 * row's own claim, and the object is memoised so a repaint never reads as
 * a new record to Media's gate.
 *
 * Handing Media a bare `{id}` is not the same thing: with no `meta` at
 * all it can only answer "unknown kind", and in grid mode that draws the
 * binary tile — a photo shown as "untitled · FILE".
 */
const P_KIND = { image: "raster", video: "video", audio: "audio", document: "document" }
const SYNTH = new WeakMap()
export const media_of = (fact) => {
	let m = SYNTH.get(fact)
	if (!m)
		SYNTH.set(
			fact,
			(m = {
				id: fact.id,
				name: fact.name,
				meta: {
					size: fact.size,
					probe: {
						kind: P_KIND[fact.kind],
						width: fact.w,
						height: fact.h,
						duration: fact.dur,
					},
				},
			})
		)
	return m
}

/**
 * Which tile a record draws, from the record and the ask — **pure**, moved
 * out of `Media.svelte` so a shelf can pin it (`views.test.js`'s own idiom,
 * and K4 of `docs/ui/plan.md` §Owed).
 *
 * An ask that wants an image gets an image — except a **binary**: a record
 * we actually hold (`meta`) whose kind nothing can picture, which draws its
 * own text tile instead. A binary is only a claim in `grid`, where a tile
 * is a tile and not the whole stage.
 *
 * The `meta` test is the load-bearing one: a host with nothing but an id (a
 * bare `{id}` handed to `Media`) can only make `kind_of` say "unknown", and
 * treating *that* as a binary turns every photo into "untitled · FILE" —
 * while treating the id-only record as an image is exactly what sent the
 * shelf's strip to the conversion door for a poster it can never serve (a
 * record with no converter: 400, every visit, forever).
 */
export const as_of = (media, q = {}, grid = false) => {
	const wants = q?.type?.startsWith("image") ?? false
	const kind = kind_of(media)
	if (grid && kind === "unknown" && !!media?.meta) return "binary"
	return wants
		? "image"
		: kind === "video"
			? "video"
			: kind === "audio"
				? "audio"
				: kind === "document"
					? "document"
					: "image"
}

/** What one strip cell asks `Media` for: the member's own row, the poster
 * key `utils/media.js`'s `poster_q` answers for that kind (the one place the
 * kind→key rule lives — a new query would rebuild artifacts), and `grid` —
 * the three `as_of` needs to draw a record with no picture as its own tile
 * instead of asking the image door for a poster it cannot serve (K4).
 * `Views.svelte`'s shelf strip renders this and nothing else, so the ask is
 * one function, not three props that can drift apart again. */
/**
 * How far from its own box a cell may still ask the picture door — one screen
 * above and below, so the room asks for pictures the hand is *about* to reach
 * rather than the ones it is on (owner, 2026-11-02: *bring back the optimistic
 * fetch for scrolling*). A browse slice is up to `FLOW_STEP` tiles, and a
 * first screen that paints 25 of them must not ask for 142 (`docs/ui/plan.md`
 * §Owed — on the owner's box, 356 thumb asks in one second), so the band is
 * bounded at three screens' worth and no more. `Near.svelte` reads it as the
 * `rootMargin` of its observer; a cell outside it keeps its own box and asks
 * nothing until the hand brings it near.
 *
 * **The band is optimism, not a promise.** A pane that scrolls (`.main`,
 * `.gridwrap`) clips the observer's expanded root to the pane, so in a
 * scrolling pose the browser may never apply the margin — measured on the `+`
 * scratch's wall: 340 visible, 340 latched, none above or below (mush #63).
 * Kept for the poses a field that is not itself the scroller hands the window
 * (the margin is then the whole band), and because the rule a reader finds
 * here should be the rule the room intends — but it is no longer the only
 * road: `eager_band` below is the one that works in a scrolling pane, because
 * the host knows its own scroll and the observer cannot see past the clip.
 */
export const ASK_MARGIN = "100% 0px"

/**
 * **The ask's lead, in screens**: a cell within this much of the visible box
 * still asks for its picture — the picture the hand is about to reach, fetched
 * before the cell it lands on is on screen (owner, 2026-11-02: *bring back the
 * optimistic fetch for scrolling*). One screen is the number `ASK_MARGIN`
 * always meant, and it is *bounded*: three screens of cells, never the slice
 * (`FLOW_STEP` is 240 tiles).
 */
export const ASK_LEAD = 1

/**
 * **Where the ask's band is, in the scroller's own pixels** — the visible box
 * `[scroll, scroll + view]` widened by `lead` screens each way and cut to the
 * content. Pure, so the rule is held without a DOM (`lens.test.js`).
 *
 * This exists because the observer cannot: a pane that scrolls (`.main`,
 * `.gridwrap`) clips an `IntersectionObserver`'s expanded root to itself, so
 * `ASK_MARGIN` asks for nothing above or below the box (mush #63: 340 visible,
 * 340 latched, 0 beyond — at `100%`, 144px and `0`). The host knows its own
 * scroll (`scrollTop`, `clientHeight`, `scrollHeight`) and the scroller px its
 * cells sit at, so the distance is arithmetic, not observation.
 */
export const eager_band = (scroll = 0, view = 0, content = 0, lead = ASK_LEAD) => {
	const s = Math.max(0, scroll)
	const v = Math.max(0, view)
	const to = s + v + lead * v
	return { from: Math.max(0, s - lead * v), to: content > 0 ? Math.min(content, to) : to }
}

/**
 * **Which of `kids` fall in `band`**, as `[lo, hi)` indices — the host's half
 * of the rule: DOM-shaped (it reads boxes) but free of the browser, because it
 * only ever calls `getBoundingClientRect` on what it is handed (`lens.test.js`
 * passes fakes).
 *
 * `kids` are in layout order and their tops never decrease down the list (the
 * flow lays its rows one after another, the field's grid packs them in order),
 * which is what makes each edge a binary search instead of a walk: **O(log
 * cells)** box reads a frame — the same on a 40-cell flow and a 240-cell one.
 * `base` is the scroller's own origin (`rect.top - scrollTop`), so one read per
 * probe lands a kid in the scroller's px.
 */
export function band_range(kids, band = {}, base = 0) {
	const from = band.from ?? 0
	const to = band.to ?? 0
	let a = 0
	let b = kids.length
	// First kid whose bottom is past the band's top.
	while (a < b) {
		const m = (a + b) >> 1
		if (kids[m].getBoundingClientRect().bottom - base > from) b = m
		else a = m + 1
	}
	const lo = a
	// …and the first one whose top is past the band's bottom.
	b = kids.length
	while (a < b) {
		const m = (a + b) >> 1
		if (kids[m].getBoundingClientRect().top - base < to) a = m + 1
		else b = m
	}
	return [lo, a]
}

export const strip_tile = (fact) => ({
	media: media_of(fact),
	query: poster_q(media_of(fact)),
	grid: true,
})

/**
 * The flat field's render window (`docs/room.md` §6, FEEL-3) — **which rows
 * of the grid exist**, pure so the rule that a field renders what is on
 * screen can be held without a DOM.
 *
 * The grid is measured out of `cols` columns of `row_h` px (the track plus
 * its gap); a question of `len` cells is `rows` rows of them. The window is
 * the rows the viewport covers, `top` … `top + view`, with `grace` px of
 * slack above and below — **one row by default**, so a half-seen row at the
 * seam is never blank; `window_step` is the field's own caller and lays a
 * whole band of screens with it. `start`/`end` are the cells that window
 * holds, and they are cut on row boundaries (`start === first * cols`) on
 * purpose: the cells that render land on the very rows they would have had
 * unwindowed, so a spacer of `first` rows above and `rows - last` rows below
 * carries the rest as tracks and the grid's height and scroll position are an
 * unwindowed field's, exactly. The three parts always add up to `rows`.
 *
 * `ready: false` is the pane before it has been measured: the window is the
 * list's own `head` — the render limit the field always had — never a guess
 * at a viewport nobody has seen. An empty list is no window at all.
 */
export const window_of = ({
	len = 0,
	cols = 1,
	row_h = 1,
	top = 0,
	view = 0,
	ready = false,
	head = 400,
	grace = row_h,
} = {}) => {
	const per = Math.max(1, cols)
	const h = Math.max(1, row_h)
	const rows = len ? Math.max(1, Math.ceil(len / per)) : 0
	if (!len) return { first: 0, last: 0, rows, start: 0, end: 0 }
	if (!ready) {
		const end = Math.min(len, Math.max(0, head))
		return { first: 0, last: Math.ceil(end / per), rows, start: 0, end }
	}
	const first = Math.max(0, Math.min(rows, Math.floor((top - grace) / h)))
	const last = Math.max(first, Math.min(rows, Math.ceil((top + view + grace) / h)))
	return { first, last, rows, start: first * per, end: Math.min(len, last * per) }
}

/** How much of the pane's own height the held band keeps mounted beyond each
 * edge, in screens: half a screen of scrolling drags in rows that are already
 * there, and `Near` has already asked for their pictures. */
export const WINDOW_GRACE = 2

/** How far the band advances when it moves, in screens. Half a screen means
 * the moves come as few and as large as the grace allows: a full screen of
 * scrolling re-lays the window once or twice, never once per row. */
export const WINDOW_STEP = 0.5

/**
 * The flat field's render window, **held** (`docs/room.md` §6, FEEL-3) —
 * `window_of`'s rows, but laid only when the rule says so.
 *
 * The field used to re-slice `window_of` on every scroll event: one row of
 * grace meant a screen of scrolling destroyed and rebuilt ~20 rows one at a
 * time, and every freshly mounted cell was blank until its own picture
 * landed (the owner's three-phase scroll: blank → glyph → picture, the ×
 * over it). A person scrolling down does not want a new grid, they want the
 * one they have to keep going — so the band is *held*:
 *
 * - **lay** — no window yet (or the pane was just measured): the rows the
 *   viewport covers, plus `WINDOW_GRACE` screens of slack on each side.
 * - **hold** — while the viewport stays `WINDOW_GRACE - WINDOW_STEP` screens
 *   inside the band, the window is returned *as it is*: the same object, so
 *   Svelte's keyed each-block leaves every mounted cell alone.
 * - **move** — once the viewport comes within that of an edge, the band is
 *   laid again, centred, so the move is one `WINDOW_STEP` and the grace is
 *   whole again. A half-screen scroll cannot reach it; a full one moves the
 *   slice once or twice.
 *
 * The band is `window_of`'s cut at every step, so the spacers still add up to
 * `rows` exactly: laid and held alike, the grid's height, the scroll position
 * and the row every visible cell lands on are an unwindowed field's. The DOM
 * is bounded by the band — never the list, never more than
 * `2 * WINDOW_GRACE + 1` screens of rows, and never re-sliced row by row.
 *
 * `prev` is the last call's window (or nothing, on the first); `len`/`cols`/
 * `row_h`/`top`/`view`/`ready`/`head` are `window_of`'s own. A list that
 * shrank under the band is cut to it, a band that no longer holds the
 * viewport is laid afresh, and an unmeasured pane still gets the head.
 */
export function window_step(
	prev,
	{ len = 0, cols = 1, row_h = 1, top = 0, view = 0, ready = false, head = 400 } = {},
) {
	// The same five fields is the same window: handing `prev` back means
	// "nothing moved" to the caller's own `next !== prev`, so a slice is
	// only ever re-sliced when its rows really changed.
	const same = (win) =>
		win &&
		win.first === prev?.first &&
		win.last === prev?.last &&
		win.rows === prev?.rows &&
		win.start === prev?.start &&
		win.end === prev?.end
	if (!len || !ready) {
		const head_win = window_of({ len, cols, row_h, top, view, ready: false, head })
		return same(head_win) ? prev : head_win
	}
	const per = Math.max(1, cols)
	const h = Math.max(1, row_h)
	const rows = Math.max(1, Math.ceil(len / per))
	const screen = Math.max(0, view)
	if (prev) {
		// The band the last call laid, cut to the list as it is now (a
		// keystroke may have shortened it under a window that was fine then).
		const first = Math.max(0, Math.min(rows, prev.first))
		const last = Math.max(first, Math.min(rows, prev.last))
		const slack = (WINDOW_GRACE - WINDOW_STEP) * screen
		// A side the band is pinned to (the list's own first or last row) has
		// no slack to keep: the scroll has nowhere further to go that way, and
		// asking for slack there would move the window on every event.
		// A band taller than the rule's own — a resize changed the glass under
		// it — is laid again, so the DOM bound is the rule's own, always.
		const held =
			(last - first) * h <= (2 * WINDOW_GRACE + 1) * screen + 2 * h &&
			(first === 0 || top - first * h >= slack) &&
			(last === rows || last * h - (top + screen) >= slack)
		if (held) {
			const start = first * per
			const end = Math.min(len, last * per)
			if (
				first === prev.first &&
				last === prev.last &&
				rows === prev.rows &&
				start === prev.start &&
				end === prev.end
			)
				return prev
			return { first, last, rows, start, end }
		}
	}
	// Lay the band, centred: `WINDOW_GRACE` screens of slack on each side.
	const laid = window_of({
		len,
		cols,
		row_h,
		top,
		view: screen,
		ready: true,
		grace: WINDOW_GRACE * screen,
	})
	return same(laid) ? prev : laid
}

/**
 * The browse flow's growth step, in cells: the room renders another slice of
 * the question when the scroller comes near its bottom (`maybe_grow`), which
 * is what keeps the flow's *feel* — no jumping, the pictures already in hand —
 * while the data is all local. Pure, so the window below and the component
 * share one spelling.
 */
export const FLOW_STEP = 240

/**
 * The browse flow's window state — **which of the rendered cells are in the
 * DOM**, and what stands in for the rest (`docs/room.md` §1's window rule,
 * FEEL-3's `window_of` is the field's own cut).
 *
 * The flow is justified rows, so its layout is not a function of a column
 * count the way the field's is: the only honest measure of a row is the DOM's
 * own. `flow_window` is therefore just the state, and `flow_step` is fed the
 * rows the component measured — one call per scroll, one pure decision.
 *
 * - `lo` — how many of the flow's items above the window were let go.
 * - `head` — how tall they were, in px: the flow wears it as `padding-top`,
 *   so the cells below sit exactly where they would unwindowed.
 * - `blocks` — the row runs let go, oldest first, each `{count, px}` measured
 *   when it was dropped, so scrolling back up mounts them again at their own
 *   height (a row's height is its aspect ratios' — nothing re-flows).
 */
export const flow_window = ({ lo = 0, head = 0, blocks = [] } = {}) => ({
	lo,
	head,
	blocks,
})

/**
 * One scroll's worth of the browse flow's window — **pure**, so the rule that
 * a long view mounts a window instead of the library can be held without a
 * DOM.
 *
 * `rows` are the mounted rows as the component measured them: `{count, top,
 * bottom}` in scroller px, in order, the first row at `head` (the flow's own
 * padding). `top`/`view` are the viewport's own (`scrollTop`/`clientHeight`).
 *
 * Two moves, with room between them so they cannot flap:
 *
 * - **put back** — while the collapsed head still stands more than one screen
 *   above the viewport, mount blocks again, newest first. A cell the person
 *   scrolls back to is a cell again.
 * - **collapse** — whole rows that sit entirely more than two screens above
 *   the viewport are let go into one block. Cutting on row boundaries is what
 *   keeps the scroll: a spacer of exactly the rows' height replaces them, so
 *   every cell below keeps its own y and nothing jumps.
 *
 * A row's cells are never split (the block starts on a row boundary), and the
 * last mounted row is never let go — a scroller with nothing in it is not a
 * window.
 */
export function flow_step(win, { rows = [], top = 0, view = 0 } = {}) {
	let { lo = 0, head = 0, blocks = [] } = win
	const screen = Math.max(1, view)
	// Put back: one screen of grace above the viewport, never past the start.
	// A step that puts a block back does not also collapse (the two together
	// is the flap the hysteresis exists to stop) — the next step, if the hand
	// is still going down, collapses what it needs to.
	while (blocks.length && head > top - screen) {
		const b = blocks[blocks.length - 1]
		blocks = blocks.slice(0, -1)
		lo -= b.count
		head -= b.px
	}
	if (lo !== win.lo) return { lo, head, blocks }
	// Collapse: two screens below the grace, so a restore cannot undo it.
	const line = top - screen * 2
	let k = 0
	let count = 0
	while (k < rows.length - 1 && rows[k].bottom <= line) {
		count += rows[k].count
		k++
	}
	if (k > 0) {
		const px = rows[k].top - rows[0].top
		head += px
		lo += count
		blocks = [...blocks, { count, px }]
	}
	return { lo, head, blocks }
}

/**
 * **Does this kind have bytes of its own to wait for?** — pure, and the other
 * half of `tile_wait`'s honesty. A **picture** waits for its raster: it is a
 * fetch the tile itself makes, and until one lands the tile is a placeholder
 * with a wait on it. The rest are up the moment they are drawn — a binary is a
 * card with nothing behind it, a document's button *is* its state (and its
 * still hides itself), a **video is its player** (the body belongs to the
 * shell's one element and is asked when a hand presses play,
 * `preload="none"`), and a **sound is its transport too**: its face is drawn
 * from the peaks door's numbers (`@stores/peaks`), and a face that has not
 * landed is a flat hairline over a working player, never a wait
 * (`@comps/Waveform`'s own note).
 *
 * This is only the *initial* answer — what a lane may assert before any element
 * has spoken. `Media.svelte`'s `loaded` is the element's word after that, and
 * a refusal is never "loaded" for any kind: `tile_wait` says it whatever the
 * latch claims. A sound's refusal is a *word* over its transport, never a sheet
 * (`Media.svelte`'s `.place.soft`): the body is the shell's, and a hand may
 * press play before it has ever been fetched.
 */
export const waits_for_bytes = (as) => as === "image"

/**
 * How many times the **automatic** road may re-ask, and the rule it is spent
 * by — pure, so the cap is one number with one meaning.
 *
 * Only the automatic road is capped. `Media.svelte`'s `reask` has two callers:
 * a person pressing "Couldn't load — retry", whose ask is not a budget (a
 * record refused twenty times while its build was broken must still open the
 * moment the build lands), and the automatic pair — the timer the door's own
 * `Retry-After` sets and `push_upgrade`'s socket word — which spend from here,
 * because a build that keeps failing must not become a polling loop. Past the
 * cap the tile says the refusal instead of "Building…" forever: the words
 * stay, and the person's own retry still works.
 */
export const AUTO_RETRY_CAP = 20
export const auto_retry = (tries) => (tries ?? 0) < AUTO_RETRY_CAP

/**
 * What a grid tile says while its content isn't up yet — **pure**, so the
 * one rule a slow answer may never cross is pinned in a test: a derive in
 * progress is not a failure.
 *
 * `"none"` — the kind is up (or the tile never asked), nothing to say.
 * `"deriving"` — the door is building it (`building`: its `202` +
 * `Retry-After`, `Media.svelte`'s own path) or the wait has outlasted
 * `SLOW_MS`; the cell wears the member's own tile and this quiet word, and
 * never a spinner or a retry. `"refused"` — the last word was a real
 * failure, and only then may the retry be offered. `"quiet"` — a wait that
 * is still short; a tile under it is just a tile.
 *
 * **A refusal is asked about before the latch, for every kind.** `loaded` is
 * each kind's own word about its bytes, and a word the tile got wrong — an
 * audio "loaded" before a byte arrived, a video whose only bytes are its
 * player's — used to swallow the refusal whole: `error` was set and rendered
 * nowhere, so a person pressed play on a body that had already refused and got
 * silence. The placeholder is the one road those words have, so `error` comes
 * first. What still outranks it is `building`, and the order of those two *is*
 * the policy: a build the door has admitted to outranks an error the client
 * hit meanwhile (a cut request, a fetch that missed) — the read-side wave's
 * own rule, which the shelf learned in K4 of `docs/ui/plan.md` §Owed and the
 * room lives by here.
 */
export const tile_wait = ({ loaded, building, slow, error } = {}) => {
	if (building) return "deriving"
	if (error) return "refused"
	if (loaded) return "none"
	if (slow) return "deriving"
	return "quiet"
}

/**
 * One clock's reading for a facts row, in seconds — or `undefined`, the
 * honest "I don't know when this is from". `mtime` is the tree's word and
 * lives on the `facts/places` row, so it reads nothing until that walk
 * lands (`places` null) rather than quietly falling back to another
 * clock.
 */
export const clock_ts = (fact, clock = "taken", places = null) => {
	if (!fact) return undefined
	if (clock === "created") return fact.created > 0 ? fact.created : undefined
	if (clock === "mtime") return places?.get(fact.id)?.mtime ?? undefined
	const t = fact.taken
	return t != null && t.ts >= 0 ? t.ts : undefined
}

/** The tree's word, and only the **whole** of it: a walk that stopped
 * short is not a smaller clock — a partial `places` map would date some
 * records and call the rest "no date", which is a different claim
 * (`docs/room.md` §2). Callers hand `clock_ts` this, never `snap.places`
 * raw. */
export const tree_of = (snap) =>
	places_state(snap) === "landed" ? (snap?.places ?? null) : null

/** The rendered slice's own span on one clock — the ramp is relative to
 * what appears, not to the corpus, so a narrowed question re-reads its
 * own years. `undefined` only when nothing rendered is dated at all. */
export function span_of(snap, ids = [], clock = "taken") {
	let lo
	let hi
	for (const id of ids) {
		const t = clock_ts(snap?.facts?.get(id), clock, tree_of(snap))
		if (t == null) continue
		if (lo == null || t < lo) lo = t
		if (hi == null || t > hi) hi = t
	}
	return lo != null ? { lo, hi } : undefined
}

/** `Mmm 'YY` for an instant **on the clock `zone` says** — the device's own
 *  when nobody hands one in (`taken_label`'s convention, librarian.js). */
export function month_year(ts, zone) {
	const parts = new Intl.DateTimeFormat("en-US", { month: "short", year: "numeric", timeZone: zone }).formatToParts(new Date(ts * 1000))
	const at = (t) => parts.find((p) => p.type === t)?.value ?? ""
	return `${at("month")} '${at("year").slice(2)}`
}

/**
 * The date caption's word: `Mmm 'YY`, or the honest "no date". **The kind
 * decides the clock**, the very rule `librarian.js::taken_label` reads by: a
 * `taken` that is not an `is_moment` — a camera's `DateTimeOriginal`, a name's
 * date, a day somebody picked, every recorded wall clock the box stores as if
 * UTC — reads in **"UTC"**; an `is_moment` is a real instant on the maker's
 * own clock, so it reads on `zone` (a duck drawn at 9pm on the 3rd is the
 * 3rd). A caller holding only an instant another clock dates (a file's
 * `mtime`) passes no `taken` — that is a real instant too, and reads on
 * `zone`. `zone` is the device's unless a test hands one in.
 */
export const fmt_when = (ts, taken, zone) =>
	ts == null ? "no date" : month_year(ts, taken && !is_moment(taken) ? "UTC" : zone)

/** Who the librarian was *told* is in this one — a dot is a claim a
 * person made, never a model's guess. Sorted, so "the first name" is the
 * same name every repaint. */
export function people_of(snap, id) {
	const out = []
	for (const e of (snap?.marks ?? new Map()).values()) {
		if (e.kind !== "person") continue
		if (e.marks.get(id)?.told) out.push(e.word)
	}
	return out.sort((a, b) => a.localeCompare(b))
}

/** A record's best shelf mark — `keep` when the librarian said nothing,
 * which is the server's own complement rule. */
export function best_shelf(snap, id) {
	let best = null
	let top = -1
	for (const name of Object.keys(SHELF_HUE)) {
		const s = snap?.marks?.get(`shelf:${name}`)?.marks.get(id)?.s
		if (s != null && s > top) {
			top = s
			best = name
		}
	}
	return best ?? "keep"
}

/**
 * One cell's paint. `ctx` carries what the lens needs and the component
 * already has: `{span, clock, tint, strength, hues, zone}` — the rendered
 * slice's span, the question's clock, the wash alpha, the sweep's
 * strength map, `person_hues`' table, and the zone the caption reads a
 * moment in (the device's unless a test hands one in).
 *
 * Answers `{css?, a?, dim?, ring?, dot?, cap?}`: `css`+`a` the wash,
 * `dim` (0..1) for "not this one", `ring` the certainty ring, `dot` the
 * person dot, `cap` the date caption. All absent means **no paint at
 * all**, which is what a lens with nothing honest to say must draw.
 */
export function cell_paint(snap, id, lens, ctx = {}) {
	const fact = snap?.facts?.get(id)
	if (!lens?.type || !fact) return {}
	const wash = (css) => ({ css, a: ctx.tint ?? TINT_BUILD })
	switch (lens.type) {
		case "date": {
			const ts = clock_ts(fact, ctx.clock ?? "taken", tree_of(snap))
			if (ts == null) return { dim: 1, cap: "no date" }
			const css = date_css(ts, ctx.span)
			// Only a cell reading the *taken* fact can say the date is a wall
			// clock; another clock is a real instant (fmt_when's own rule).
			const cap = fmt_when(ts, (ctx.clock ?? "taken") === "taken" ? fact.taken : null, ctx.zone)
			return css ? { ...wash(css), cap } : { dim: 1, cap }
		}
		case "blank":
			return clock_ts(fact, ctx.clock ?? "taken", tree_of(snap)) == null
				? wash(MIXED_CSS)
				: { dim: 1 }
		case "kind":
			return wash(kind_css(fact.kind))
		case "arrival": {
			const how = fact.arrival?.how
			if (how === "drop") return wash("hsl(150 55% 50%)")
			if (how === "ingest") return wash("hsl(255 55% 58%)")
			return { dim: 1 }
		}
		case "counted":
			return on_counter(fact) ? wash("hsl(150 55% 50%)") : wash("hsl(220 20% 45%)")
		case "meaning": {
			const p = snap.colours?.get(id)
			if (!p) return {}
			return wash(anchor_css(p.anchor, p.purity) ?? MIXED_CSS)
		}
		case "strength": {
			const s = ctx.strength?.get(id)
			return s == null ? { dim: 1 } : wash(str_css(s))
		}
		// The whole point of having scores: a token lens is a gradient,
		// not a yes/no. Vivid is surely this, faint is maybe-this — and a
		// literal or told hit (conf_of answers 1) wears the gold ring.
		case "token": {
			const c = conf_of(snap, id, lens.filter)
			if (c == null) return { dim: 1 }
			if (c >= 0.999) return { ...wash(str_css(1)), ring: RING_GOLD }
			return wash(str_css(c))
		}
		case "person": {
			const hue = (n) => ctx.hues?.get(n) ?? 0
			if (lens.name) {
				if (!people_of(snap, id).includes(lens.name)) return { dim: 1 }
				const h = hue(lens.name)
				return { dot: person_css(h), ring: person_css(h, 75, 60) }
			}
			const names = people_of(snap, id)
			if (!names.length) return { dim: 0.5 }
			return { dot: person_css(hue(names[0])) }
		}
		case "shelf": {
			const s = best_shelf(snap, id)
			if (lens.name)
				return s === lens.name ? { ring: `hsl(${SHELF_HUE[lens.name]} 60% 55%)` } : { dim: 1 }
			return wash(`hsl(${SHELF_HUE[s]} 50% 50%)`)
		}
		// A word lens says whether a person (or a rule) said it, or the
		// box guessed it — the ring is the difference between a told and
		// an inheritance.
		case "word": {
			const m = snap.marks?.get(`${lens.kind}:${lens.word}`)?.marks.get(id)
			if (!m) return { dim: 1 }
			if (m.told || m.s >= 0.999) return { ring: RING_WORD }
			return wash(word_conf_css(m.s))
		}
		default:
			return {}
	}
}

/** The paint, as an inline style — the cell's CSS reads `--lens`/
 * `--lens-a` (the wash), `--dim`, `--ring` and `--dot`. The `cap` never
 * rides the style; the component draws it as text. */
export const cell_style = (snap, id, lens, ctx = {}) => {
	const p = cell_paint(snap, id, lens, ctx)
	let out = ""
	if (p.css) out += `--lens:${p.css};--lens-a:${p.a ?? ctx.tint ?? TINT_BUILD};`
	if (p.dim) out += `--dim:${p.dim};`
	if (p.ring) out += `--ring:${p.ring};`
	if (p.dot) out += `--dot:${p.dot};`
	return out
}

/** The three row heights the browse flow paints its cells at, in px — the
 * `--row-h` values `Room.svelte`'s own `.flow` CSS sets (170 default, 230
 * from 56rem, 270 from 92em). A mirror, like `IMAGE_LADDER` of the service's
 * pre-warms — `lens.test.js` reads the component's CSS back and fails if the
 * two drift. */
export const CELL_ROWS = [170, 230, 270]

/**
 * A flow cell's `sizes`: its aspect ratio × the row height it is really
 * painted at, per breakpoint — a cell is `calc(var(--ar) * var(--row-h))`
 * wide (`.flow`'s own rule), so this is the box the browser is choosing a
 * srcset candidate for.
 *
 * The single `ar × 320px` this replaces over-claimed *every* row — 1.9× the
 * default phone row — so a phone picked a rung up and painted 4× the pixels
 * it had room for (`docs/ui/plan.md` §Owed, K17).
 */
export const cell_sizes = (ar) =>
	[
		`(min-width: 92em) ${Math.round(ar * CELL_ROWS[2])}px`,
		`(min-width: 56rem) ${Math.round(ar * CELL_ROWS[1])}px`,
		`${Math.round(ar * CELL_ROWS[0])}px`,
	].join(", ")
