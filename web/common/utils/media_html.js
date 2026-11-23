/**
 * **A note's media, in the house's ink** — the action that dresses the browser's
 * own media inside a note's `{@html}` body.
 *
 * The formatter's twins (`@utils/formatting` here, `slepau/chunk/src/format.rs`
 * on the server) emit valid native media: a bare `<img>` on an off-ladder
 * `?max=1000x`, an `<audio controls>`, a `<video controls>`. They must — a
 * served page, a reader, a guest with no JS all render that markup, and it is
 * the server's contract, pinned byte for byte. What native markup cannot do is
 * live in this house: a native `<audio>` is the browser's own bar, the one media
 * surface left that is not ours; and a native `<video>` holds its own sound, so
 * the log's window evicting the row, a conversation switch or a walk to another
 * chunk destroys the element and the sound with it — the whole reason
 * `@stores/sound` exists.
 *
 * So the markup stays and the **DOM is dressed**, client-side, where a person is
 * reading. This is the exact sibling of `@utils/resolve::resolve_links`: a sweep
 * over the rendered container, a `Map` of the elements a view was mounted for, a
 * `MutationObserver` for the body's re-render (an edit, a recycled card), and a
 * `$destroy` on the way out. The component to mount is **handed in, never
 * imported** — `node --test` reads this file for its pure decisions and cannot
 * resolve a `.svelte` (the same rule `resolve.js` keeps): `use:media_html={Player}`.
 *
 *   `<audio controls>`  a `Player` in its stead, playing through the shell's one
 *                       element: the house's strip, a `mediaSession` item, and a
 *                       sound that outlives the card. The pill is the handle to
 *                       it (`docs/ui/chrome.md`, "The sound, once") — it follows
 *                       the store, so a note's sound has one, where a native
 *                       element never could.
 *   `<video controls>`  the same with `kind="video"`: the picture stays in the
 *                       note, the chrome is ours, and the poster is the one the
 *                       markup already carries. **The note is its stage**
 *                       (`Player`'s `stage={false}`), so the sound is not the
 *                       view's to cut when the card is recycled or the preview
 *                       re-injected — the owner's report was exactly that
 *                       (*the audio of the videos doesn't keep on playing*).
 *   `<img>`             the ladder's own key, for the box the picture paints in.
 *                       The twins ask `?max=1000x`, an absolute-width key no
 *                       pre-warm builds; the rungs are the *area* rungs
 *                       (`@utils/media`'s `IMAGE_LADDER`, `max=N_2`), so the
 *                       picture is rewritten to one of those — the real ladder,
 *                       chosen for its box, never a second one invented here.
 *
 * Only markup the twins actually emit is touched: an `<audio>`/`<video>`/`<img>`
 * whose body is on kurji's record route. An author's own player, a hotlink, a
 * `blob:` are left exactly as written — and the native element is kept as the
 * twins' own fallback, so a body the element will not decode gives it back
 * rather than drawing a strip that does nothing.
 *
 * What this cannot do: a `srcset`. A bare record has no probe (`dims_of`), so
 * every honest `w` descriptor is out of reach — which is exactly why
 * `srcset_for` answers `undefined` for it. One rung chosen for the box is the
 * honest ask. A note's picture also has no full page to open into: the shell has
 * no chunk reader route, so the picture is drawn, not made a door.
 */
import { IMAGE_LADDER, poster_need } from "./media.js"
import { record_id } from "./record.js"
// A note's picture is an `<img>` in the end, and an `<img>`'s body is fetched
// by the element itself — so the rung it asks for is spelled through the media
// origin (`media_url` says why at length). The *decisions* below keep their
// door paths: `off_rung`, `ladder_src` and `dress_of` are string arithmetic on
// what the twins wrote, and the origin goes on at the one attribute write.
import { media_url } from "./origin.js"

/** …and it is re-exported, because this action's callers and their cells have
 *  always asked this file for it. */
export { record_id }

/** The mark an element wears once this action has looked at it — the sibling of
 *  `resolve.js`'s `data-resolve`: a re-render injects fresh nodes, so a marked
 *  element is never dressed twice.
 *
 * **It is read as an attribute, never as a value** (`hasAttribute`): the mark's
 * value is the empty string, and `dataset[MARK]` on that is falsy — which once
 * made every sweep re-dress every element, and every dress mount another view
 * and insert another box, which is another mutation for the observer, which
 * swept again. A browser froze on the second element and the page filled with
 * audio transports (owner, 2026-10-26). */
const MARK = "dressed"
/** …and the box a mounted view lives in, which the sweep never crosses: a
 *  `Player` is DOM inside this container, and whatever it draws is its own. */
const VIEW = "data-media-view"

/**
 * The absolute-width bound an off-ladder ask names (`?max=1000x`), or `null`.
 * Only a `Nx` is one of the twins' pictures: the ladder's keys are *area*
 * bounds (`max=N_2`), so `1000_2` — or a bare record URL, already the display
 * default — is not this action's business.
 */
export function off_rung(src) {
	const query = String(src ?? "").split("?")[1] ?? ""
	const max = new URLSearchParams(query).get("max") ?? ""
	const m = /^(\d+)x$/.exec(max)
	return m ? Number(m[1]) : null
}

/**
 * The smallest pre-warmed rung *at least* the box's need — `poster_need`'s
 * inverse, and the display-bound half of `rung_at_most`: a cell snaps *down*
 * (it is a fixed square asked to paint one rung), while a picture in a note is
 * laid out by the page, so rounding up costs pixels it really paints and
 * nothing else.
 */
export const rung_up = (w, h, dpr) =>
	IMAGE_LADDER.find((rung) => rung >= poster_need(w, h, dpr)) ??
	IMAGE_LADDER[IMAGE_LADDER.length - 1]

/**
 * The picture's `src` on the ladder, for the `w`×`h` box it paints in — or
 * `null` when the src is not an off-ladder ask on kurji's route.
 *
 * An unmeasured box (`0×0`: a preview pane that is closed, a picture whose bytes
 * have not arrived) keeps the ask's own *size* on the ladder — `?max=1000x`
 * becomes `?max=1000_2` — because those are the same nominal size, and only the
 * second one is pre-warmed for every picture.
 */
export function ladder_src(src, w = 0, h = 0, dpr = 2) {
	const bound = off_rung(src)
	if (bound == null || !record_id(src)) return null
	const rung =
		w > 0 && h > 0
			? rung_up(w, h, dpr)
			: IMAGE_LADDER.find((r) => r >= bound) ?? IMAGE_LADDER[IMAGE_LADDER.length - 1]
	return `${String(src).split("?")[0]}?type=image/webp&max=${rung}_2`
}

/**
 * What this action draws for an element, or `null` for the markup it leaves
 * alone: `"audio"`/`"video"` for a sound on kurji's record route (the tag the
 * twins emit), `"picture"` for one of their pictures. The tag alone is not
 * enough — the src is what says the markup is the formatter's own.
 */
export function dress_of(tag, src) {
	const t = String(tag ?? "").toLowerCase()
	if (!record_id(src)) return null
	if (t === "audio" || t === "video") return t
	if (t === "img") return "picture"
	return null
}

/** The body a sound element would play: its `<source>` first (the twins put the
 *  mp4 there), then the element's own `src`. */
export const sound_src = (own, source) =>
	[source, own].map((s) => String(s ?? "").trim()).find(Boolean) ?? null

/** What a note's sound is called. The twins carry no filename — their fallback
 *  anchor's words *are* the record's id — and an id is a better name than the
 *  bare URL the browser would announce. **It is only the `name` prop's trigger
 *  and the element's accessible word here**: `@comps/SoundPill` filters an id
 *  out of the name it shows and the name it saves as (`@stores/facts`,
 *  `as_named`) — handing an id on unread is what made a note's sound save
 *  `ganud_navuv_nohok_fosug` over the name it was uploaded under. */
export const sound_name = (words, href, src) =>
	String(words ?? "").trim() || record_id(href) || record_id(src) || ""

/**
 * The box a picture paints in — or its body's width before it has one: an
 * `<img>` whose bytes have not arrived is 0×0, and the card it stands in is the
 * honest guess at what it will ask for. A square is the guess for the height,
 * because the aspect is the one thing a bare record cannot say.
 */
function box_of(el, root) {
	const box = el.getBoundingClientRect?.() ?? {}
	const w = Math.round(box.width || 0) || el.clientWidth || root.clientWidth || 0
	const h = Math.round(box.height || 0) || el.clientHeight || w
	return [w, h]
}

/** A picture on the ladder the box actually asks for — and, on every picture
 *  this action touches, the loopback origin (`@utils/origin::media_url`).
 *
 *  The two are not the same question. A rung is ours to rewrite only for the
 *  twins' off-ladder ask (`?max=1000x`); a picture an author or a model wrote as
 *  a bare record (`![duck](/kurji/<id>)`) is already the display default and is
 *  left at its own key. Both are fetched by an **element**, though, so both get
 *  the origin — the scheme door buffers a whole body and hands back no
 *  `content-length`, which is the one thing a picture survives and a sound does
 *  not. */
function dress_picture(el, root) {
	const [w, h] = box_of(el, root)
	const was = el.getAttribute("src")
	const next = ladder_src(was, w, h, globalThis.devicePixelRatio ?? 2)
	if (next) el.setAttribute("src", media_url(next))
	else if (was) el.setAttribute("src", media_url(was))
	if (next) {
		// One rung, not a `srcset`: the twins' candidates are `w` descriptors on
		// keys that are not this ladder, and a bare record cannot offer an honest
		// `w` at all (no probe). `sizes` had nothing left to size.
		el.removeAttribute("srcset")
		el.removeAttribute("sizes")
	}
	// **Every picture this dresses, at the same cost as any other**: a note can
	// be a long body of them, and an image's fetch and decode are work the
	// scroll's own frames pay for. Near the eye only, and off the thread that
	// paints — the two attributes are the whole of it.
	el.setAttribute("loading", "lazy")
	el.setAttribute("decoding", "async")
}

/** A sound's chrome: the house's player in the element's place, the element
 *  itself kept as the twins' own fallback.
 *
 *  Returns `{player, subject}` — the pair of views mounted for one element, so
 *  a teardown takes both (`Subject` publishes the record the strip plays as the
 *  hand's cast subject, §7.12: null unless the caller handed one in). */
function mount_sound(el, src, kind, Player, inert = false, Subject = null) {
	if (!el.parentNode) return null
	const said = el.querySelector("a")
	// **The name the markup carries, and the pill's own ask** — the twins'
	// fallback anchor says the record's id, and `@comps/SoundPill` asks the
	// record itself (`@stores/facts`) for the word it was uploaded under. The id
	// handed on here is what the pill *filters out* (so a save lands as the
	// record's name, or as the door's own `Content-Disposition` when none is
	// known) — it is no longer the label.
	//
	// The probe paths this file still reads (`poster` off the markup, the
	// ladder's asks for pictures) are the next deletion: the facts door answers
	// the poster key and the drawn shape, and a request-census audit decides it.
	const name = sound_name(said?.textContent, said?.getAttribute("href"), src)
	const box = el.parentNode.insertBefore(document.createElement("div"), el)
	box.setAttribute(VIEW, "")
	if (inert) {
		// Not a disabled control: *not a control*. `inert` takes the presses and the
		// focus both, so a keyboard cannot reach a strip standing in a card that
		// only offers the note (the card's own CSS is the older engines' half).
		box.setAttribute("inert", "")
		box.style.pointerEvents = "none"
	}
	// The native element stays: hidden, and `preload="none"` so a note nobody
	// plays fetches nothing — the strip's own `measure` is what asks a length.
	el.preload = "none"
	el.style.display = "none"
	const player = new Player({
		target: box,
		props: {
			src,
			kind,
			title: name,
			label: name,
			name,
			poster: el.getAttribute("poster") ?? "",
			preload: "metadata",
			// **The note is the stage**, not this view: a note's picture is drawn
			// inline, so leaving a card or re-injecting the preview must not take
			// the sound with it — that is the whole point of the house's one
			// element. The pill is the handle to it.
			stage: false,
			// **No handing the body back.** A body the element will not load (on a
			// served page a private embed answers `404`: that page is sandboxed and
			// credential-less) used to come back as the twins' native control — a
			// browser bar appearing under a press, which is the one thing dressing
			// exists to banish. The strip owns the refusal instead (`unavailable`
			// in the clock's place, with the refusal's own words as its title and a
			// download link of its own).
		},
	})
	// **The record the strip plays, as the hand's subject** (§7.12) — the corner
	// act presents what a person is looking at, so a body's sound publishes
	// itself while it is the shell's one element. Never on an inert body (a card
	// that only offers the note), and never for an element with no record behind
	// it (a bare URL or a `blob:` has no id a cue could name).
	const id = Subject && !inert ? record_id(src) : ""
	const subject = id
		? new Subject({
				target: box,
				props: { record: id, kind, title: name },
			})
		: null
	return { player, subject }
}

/**
 * **Dress the media under `node`** — the whole of it, with no Svelte in the
 * caller: a `{@html}` body in an island (`use:media_html`) and the *served*
 * page's own server-rendered body (`apps/chunk/page.js`) are the same markup
 * wanting the same hand, and only one of the two has a component to `use:`
 * with. Returns its own teardown.
 *
 * The component is handed in, never imported: `node --test` reads this file
 * and cannot resolve a `.svelte`.
 */
/**
 * The component a caller handed in, and whether the body it draws may be
 * touched. `use:media_html={Player}` is the old spelling and still means "dress
 * it, live"; `{ Player, inert: true }` dresses a body a person may only *see* —
 * a note's card in a well, where the card is the door and the strip is its
 * picture.
 *
 * **`Subject` is a second component, handed in the same way** (`docs/vidni.md`
 * §7.12): a sound or a video written into a note's body has no chrome of its
 * own but the strip this action mounts, so a component that publishes the
 * record the strip plays as the hand's subject rides with that strip — and only
 * the surfaces that hand one in get one (the well's card and the served guest
 * page hand in none).
 */
export function dress_spec_of(spec) {
	// the old spelling: a bare component means "dress it, live"
	if (typeof spec === "function") return { Player: spec, inert: false, Subject: null };
	return { Player: spec?.Player, inert: !!spec?.inert, Subject: spec?.Subject ?? null };
}

export function dress_media(node, spec) {
	const { Player, inert, Subject } = dress_spec_of(spec)
	/** the element a player was mounted for → the view that draws it */
	const views = new Map()

	const dress = (el) => {
		if (el.hasAttribute(MARK) || el.closest(`[${VIEW}]`)) return
		const tag = el.tagName.toLowerCase()
		const src =
			tag === "img"
				? el.getAttribute("src")
				: sound_src(el.getAttribute("src"), el.querySelector("source")?.getAttribute("src"))
		const kind = dress_of(tag, src)
		if (!kind) return
		el.setAttribute(MARK, "")
		if (kind === "picture") return dress_picture(el, node)
		const view = mount_sound(el, src, kind, Player, inert, Subject)
		if (view) views.set(el, view)
	}

	const sweep = () => {
		// A re-render took the element: its view goes with it. The sound does
		// not — an audio player's teardown hands the store's one element back to
		// the roost (`@comps/Player.svelte`).
		for (const [el, view] of views) {
			if (el.isConnected) continue
			view.player?.$destroy()
			view.subject?.$destroy()
			views.delete(el)
		}
		for (const el of node.querySelectorAll("audio[controls], video[controls], img[src]")) dress(el)
	}

	sweep()
	const observer = new MutationObserver(sweep)
	observer.observe(node, { childList: true, subtree: true })
	return {
		destroy() {
			observer.disconnect()
			for (const view of views.values()) {
				view.player?.$destroy()
				view.subject?.$destroy()
			}
			views.clear()
		},
	}
}

/**
 * The Svelte action: `use:media_html={Player}`, dressing again after `{@html}`
 * re-renders (the preview re-injects the note on every change, a recycled card
 * comes back as fresh nodes). A thin spelling of [`dress_media`] — the function
 * a page with no component in it calls. `use:media_html={{ Player, inert: true
 * }}` draws the same body with nothing in it to press.
 */
export function media_html(node, spec) {
	return dress_media(node, spec)
}
