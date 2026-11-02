/**
 * kurji's zoom, at the far end of a real hand — the pixels lane's first walk
 * of a **gesture**.
 *
 * The other kurji flow (`shoot.mjs`'s `kurji-refused`) proves what a door says
 * when it is dark; this one proves what a picture does when a hand is on it.
 * `web/apps/kurji/zoom.js` is pure arithmetic over a `{scale, x, y}` view and
 * `Details.svelte` is the surface that turns a point, a wheel, two fingers, a
 * double tap and a key into one call each (`zoom.js`'s own prose). What can
 * go wrong between the two is exactly what a unit test cannot see: a
 * `pointercancel` the engine sends because `touch-action` wasn't `none`, a
 * wheel the page scrolls under the zoom, a gesture that never ends, a rung of
 * the picture that lands after the maths was measured. So every road is
 * driven with the platform's own events — `Input.dispatchMouseEvent` with
 * `modifiers`, `Input.dispatchTouchEvent` with two points, real key presses —
 * and judged on what a person can see.
 *
 * **What is asserted, and what the red proof is.** One function, `grew`,
 * judges every zooming checkpoint: the picture is zoomed at all, the flat
 * ceiling (`zoom.js::MAX_SCALE`) was never broken, the view landed where the
 * gesture asked it to (or on the ceiling, where the geometry capped it), and
 * the *painted* picture's own box — the contain-fit `viewer.js::off_picture`
 * reads, the width and height a person sees — grew by exactly what the
 * transform's scale says. The `fit` step runs that same function against the
 * un-zoomed page, where it must **throw**: this flow's red proof, and the
 * reason its green lines mean anything. A run where it does not throw fails
 * by name, because every checkpoint after it would be vacuous.
 *
 * **The picture, why it is this shape, and what the stage really paints.**
 * The picture is uploaded big (3200×2000) and *landscape* — and the reason is
 * the one thing this walk had to measure rather than assume: `naturalWidth`
 * is not the file's pixel count. The stage's `<img>` carries a `srcset` over
 * the pre-warmed rungs with `sizes` the stage's own width (`Media.svelte`,
 * `utils/media.js::srcset_for` — the 125/500/1000/2000 ladder), and for a
 * candidate with a `w` descriptor Blink reports the **density-corrected**
 * intrinsic size — `intrinsic × sizes / descriptor` — which, when the
 * descriptor is the artifact's true width, is exactly `sizes`: the *stage's*
 * own width. And the door's own answers vary (see below), so that apparent
 * width moves: measured on this proof picture, the desk's stage read
 * 3187×1992 (the original under the rung's descriptor, fit width-limited) and
 * 2023×1264 (a legacy artifact, fit also width-limited) on two runs. A
 * *portrait* picture is the other case: the fit is height-limited instead,
 * and a 2000×4000 proof picture before this one read 1782×3564 / 1103×2206
 * at the two sizes. **Every one of those numbers moves `fit_scale`, and so
 * the painted box and every `pan_view` comparison** — which is why this flow
 * reads the stage's natural size at every step and re-derives the fit from
 * it, never assuming it from the upload.
 *
 * **What the ceiling is *not*.** The old rule was an absolute picture scale,
 * with a ceiling computed from the natural pixels and the stage's box; that
 * function no longer exists. A view's `scale` is now a multiple of
 * `fit_scale(box, natural)`, clamped to `[1, MAX_SCALE]` (`zoom.js`), so the
 * ceiling is a flat `MAX_SCALE` (×8) in view-scale units: no stage box and no
 * rung's natural size moves it, and nothing here computes one off the page.
 *
 * **And the rung's bytes are not the upload's.** A rung is derived on demand
 * (`INITIAL_VERSIONS` queues the ladder at arrival): until it lands the door
 * answers the *original* bytes as a stand-in (`x-upgrade-eta`, and
 * `Media.svelte` pins the URL to those pixels while it waits), and the very
 * same bytes under the very same descriptor are then density-corrected to a
 * quite different number — measured, 1782×3564 at the desk and 1103×2206 on
 * the phone for one 2000×4000 upload, against 1260×788 and 390×244 once the
 * rungs are there. So the flow asks the ladder first and waits out a build
 * the door admits to (`rungs`), and then reads the stage's own natural size at
 * every step and re-derives the fit from *that* — no number here is assumed
 * from the upload, because the door's answers vary run to run and so does the
 * fit they make.
 *
 * The flow holds no state between sizes beyond the uploaded record's id: the
 * phone is a second walk over the same picture, not a second upload.
 */
import { MAX_SCALE, fit_scale, pan_view } from "../../apps/kurji/zoom.js"
import { sample_png, upload } from "./seed.mjs"

/** The shell's own route for the kurji island (`island_prefix`, @utils/base),
 *  the same string `shoot.mjs` names. */
const ROOM = "/app/kurji"

/** The proof picture's name, and the pixels it is made of. */
const PICTURE = "zoom-proof.png"
const PNG = [3200, 2000]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const r1 = (n) => Math.round(n * 10) / 10
const r3 = (n) => Math.round(n * 1000) / 1000

/**
 * **What the screen is showing**, read off the page: the view the component
 * wrote into the `.zoom` transform, the `<img>`'s own rect, and the *painted*
 * picture box.
 *
 * `Details.svelte` drops the style attribute at fit, so `none` is
 * `{scale: 1, x: 0, y: 0}` and is never handed to `DOMMatrix` (it throws on
 * `none`, which would take the whole walk out on its first frame). Anything
 * else is `matrix(s, 0, 0, s, x, y)` — the transform is `translate` then
 * `scale` about the middle, so `a` is the scale and `e`/`f` the pan.
 *
 * The `<img>` is `width/height: 100%` inside the transformed layer, so its
 * rect *is* the stage scaled by the transform; the picture inside it is
 * `object-fit: contain`, i.e. `min(rect/natural)` — the same read
 * `viewer.js::off_picture` makes. That `k` is fit×scale, so `natural × k` is
 * the painted picture: the number a person can see.
 */
const PROBE = `(() => {
	const r3 = (n) => Math.round(n * 1000) / 1000
	const stage = document.querySelector(".stage-media")
	const img = stage?.querySelector("img")
	const zoom = stage?.querySelector(".zoom")
	if (!stage || !img || !zoom) return { there: false }
	const natural = [img.naturalWidth, img.naturalHeight]
	if (!natural[0] || !natural[1]) return { there: false }
	const t = getComputedStyle(zoom).transform
	let view = { scale: 1, x: 0, y: 0 }
	if (t && t !== "none") {
		const m = new DOMMatrixReadOnly(t)
		view = { scale: r3(m.a), x: r3(m.e), y: r3(m.f) }
	}
	const box = stage.getBoundingClientRect()
	const r = img.getBoundingClientRect()
	const k = Math.min(r.width / natural[0], r.height / natural[1])
	const w = natural[0] * k
	const h = natural[1] * k
	return {
		there: true,
		matrix: t,
		view,
		natural,
		src: img.currentSrc.replace(location.origin, ""),
		box: { x: r3(box.x), y: r3(box.y), w: r3(box.width), h: r3(box.height) },
		img: { x: r3(r.x), y: r3(r.y), w: r3(r.width), h: r3(r.height) },
		painted: {
			x: r3(r.x + (r.width - w) / 2),
			y: r3(r.y + (r.height - h) / 2),
			w: r3(w),
			h: r3(h),
		},
		scroll: {
			page: window.scrollY,
			lightbox: document.querySelector(".lightbox")?.scrollTop ?? null,
		},
		viewport: visualViewport
			? { w: r3(visualViewport.width), h: r3(visualViewport.height), scale: r3(visualViewport.scale) }
			: null,
		focus: document.activeElement?.tagName ?? null,
		name: document.querySelector(".lightbox .inspector .name")?.value ?? null,
	}
})()`

/** The stage's picture is up: decoded (a real `naturalWidth`) inside the
 *  transformed layer. The layer is present at fit too — it is the *style*
 *  that is dropped, not the element. */
const STAGE = `(() => {
	const im = document.querySelector(".stage-media img")
	return !!im && im.naturalWidth > 0 && !!document.querySelector(".stage-media .zoom")
})()`

/** The proof record's own cell in the library's flow (`Room.svelte`). The
 *  lightbox opens on a click — `GET /app/kurji/v/<id>` renders the room *on*
 *  that view and never the lightbox — and the cell's `title` is
 *  `fact_title`'s "name\nsize" (`lens.js`). */
const CELL = `[...document.querySelectorAll(".main .flow .element")].find(
	(el) => (el.title || "").includes(${JSON.stringify(PICTURE.replace(/\.png$/, ""))})
)`

/** A checkpoint's wait, with the page's own words on a timeout — the shape
 *  `shoot.mjs`'s lanes use, copied so this file needs nothing from the
 *  harness but its `page` and its `shoot`. */
async function wait_for(page, expression, what) {
	try {
		await page.waitFor(expression, what)
	} catch (e) {
		const seen = await page.eval(`document.body.innerText.slice(0, 600)`).catch(() => "(no body)")
		throw new Error(`${e.message}\n--- what the page said:\n${seen}`)
	}
}

// ── the assertion, and the red proof that keeps it honest ───────────────

/** The stage box as `zoom.js` reads one — a `getBoundingClientRect` shape. */
const box_of = (p) => ({ x: p.box.x, y: p.box.y, width: p.box.w, height: p.box.h })

/** How much the picture may still grow from where it stands: the flat ceiling
 *  over the view's own scale, `MAX_SCALE / view.scale`. There is no stage box
 *  and no natural size in it — the ceiling is ×8 of the fit whatever the rung
 *  or the box turn out to be. */
const reach = (p) => MAX_SCALE / p.view.scale

/** `r3`: the component writes `translate(...) scale(...)` rounded to three
 *  decimals, so a computed scale may sit a thousandth either side of the exact
 *  view it was asked for. Every compare below carries this, and no more. */
const EPS = 0.002

/** The floor below which a step proves nothing. The ceiling is flat, so a step
 *  from fit always has the whole ×8 of room and this guard never bites there;
 *  it bites on a step taken from a view already near the ceiling, whose room
 *  is a hairline no gesture can be judged against. That would be a fact about
 *  where the walk stood, not about the hand, so the run refuses it as a pass. */
const VISIBLE = 1.05

/**
 * **The zoomed-checkpoint assertion** — the one function every zooming step
 * runs, and the one the red proof runs against the un-zoomed page.
 *
 * `asked` is what the gesture asked the view to become (a wheel's own factor,
 * a pinch's distance ratio, `MAX_SCALE`): the ceiling may cap it and nothing
 * else may. So a step that asks for ×1.231 and lands on ×1.231 passes, a step
 * that asks for ×1.231 and lands on ×1.1 fails (a gesture that was swallowed
 * or cancelled), and a step that asks for ×9 with only ×8 of room must land
 * on ×8 exactly.
 *
 * The last clause is the one a person can check: the painted picture's box —
 * not the matrix, the *picture* — must grow by exactly the transform's ratio.
 */
function grew(before, after, asked) {
	if (!after.there) throw new Error("the lightbox has no stage picture to measure")
	const want = Math.min(asked, reach(before))
	if (!(after.view.scale > 1))
		throw new Error(`the picture is not zoomed: scale ${after.view.scale}`)
	if (want < VISIBLE)
		throw new Error(
			`this step would prove nothing: the view is already at the ceiling, only ×${r3(want)} of room left ` +
				`at scale ${before.view.scale} (asked ×${r3(asked)}, ceiling ×${r3(MAX_SCALE)})`
		)
	if (!(after.view.scale <= MAX_SCALE + EPS))
		throw new Error(
			`the zoom went past the ceiling: scale ${after.view.scale} > ${r3(MAX_SCALE)} (zoom.js::MAX_SCALE)`
		)
	if (!(after.view.scale >= before.view.scale * want - EPS))
		throw new Error(
			`the gesture did not land where it asked: scale ${before.view.scale} → ${after.view.scale}, ` +
				`wanted ×${r3(want)} (asked ×${r3(asked)}, room ×${r3(reach(before))})`
		)
	const k = after.view.scale / before.view.scale
	const dw = after.painted.w - before.painted.w * k
	const dh = after.painted.h - before.painted.h * k
	if (Math.abs(dw) > 0.5 || Math.abs(dh) > 0.5)
		throw new Error(
			`the painted picture did not grow with the transform: ` +
				`${r1(before.painted.w)}×${r1(before.painted.h)} → ${r1(after.painted.w)}×${r1(after.painted.h)} ` +
				`where the scale says ×${r3(k)}`
		)
	return k
}

/** Fit is `scale 1, x 0, y 0` — the state the component drops the transform
 *  for. A view that came back to it must be *exactly* there: the pan resets
 *  with the scale (`zoom.js`'s `band` holds a fit picture centred). */
function at_fit(p, what) {
	if (Math.abs(p.view.scale - 1) > EPS || Math.abs(p.view.x) > EPS || Math.abs(p.view.y) > EPS)
		throw new Error(
			`${what}: the view is not fit — scale ${p.view.scale} at (${p.view.x}, ${p.view.y})`
		)
}

/** **A road driven past the ceiling must land on it, not near it.** The
 *  ceiling is the one number a maxed road can be held to exactly, and it is
 *  the same ×8 of fit for every picture and every stage (`zoom.js`). */
function at_ceiling(p, what) {
	if (Math.abs(p.view.scale - MAX_SCALE) > EPS)
		throw new Error(
			`${what}: the view is not on the ceiling — scale ${p.view.scale}, ceiling ${r3(MAX_SCALE)}`
		)
}

/** **The red proof.** The same `grew` the zooming steps run, against the fit
 *  probe — where nothing grew, so it must throw. A run where it does not is a
 *  run whose every green line is vacuous, and it fails here by name. */
function red_proof(fit) {
	let threw = null
	try {
		grew(fit, fit, 1.3)
	} catch (e) {
		threw = e
	}
	if (!threw)
		throw new Error(
			"the red proof did not throw: the fit probe passes the zoom assertion, " +
				"so every zooming checkpoint below proves nothing"
		)
	return threw.message
}

// ── the inputs, as the platform sends them ──────────────────────────────

/** A real wheel at a point. `modifiers` is CDP's own bitfield — Alt 1, Ctrl
 *  2, Meta 4, Shift 8 — and Ctrl is the road a Mac's or a Windows precision
 *  touchpad's two-finger pinch arrives on (`zoom.js::wheel_view`). */
async function wheel_at(page, at, { deltaY, ctrl = false }) {
	await page.cmd("Input.dispatchMouseEvent", {
		type: "mouseWheel",
		x: at.x,
		y: at.y,
		deltaX: 0,
		deltaY,
		modifiers: ctrl ? 2 : 0,
	})
}

/**
 * **A real one-pointer drag** — the road a mouse's press-and-move takes, and
 * (touch emulation converts these into the finger's own, so on the phone size
 * it is a thumb's). `mouseMoved` with the left button held is what
 * `setPointerCapture` keeps a grip on: the last frames are driven to a point
 * *outside* the surface, where a drag without a capture would stop being
 * delivered at all — and the difference is arithmetic, not a hope.
 */
async function drag_at(page, at, { dx, dy, steps = 5 }) {
	await page.cmd("Input.dispatchMouseEvent", {
		type: "mousePressed",
		x: at.x,
		y: at.y,
		button: "left",
		buttons: 1,
		clickCount: 1,
	})
	for (let i = 1; i <= steps; i++) {
		await page.cmd("Input.dispatchMouseEvent", {
			type: "mouseMoved",
			x: at.x + (dx * i) / steps,
			y: at.y + (dy * i) / steps,
			button: "left",
			buttons: 1,
		})
		await sleep(15)
	}
	// Released past the surface: the click the engine puts behind the pair lands
	// on the lightbox itself (the press's and the release's nearest common
	// ancestor), where nothing is listening — never on a control
	await page.cmd("Input.dispatchMouseEvent", {
		type: "mouseReleased",
		x: at.x + dx,
		y: at.y + dy,
		button: "left",
		buttons: 1,
		clickCount: 1,
	})
	await sleep(60)
}

/** A real finger tap: down, a beat, up. */
async function tap_at(page, at) {
	await page.cmd("Input.dispatchTouchEvent", {
		type: "touchStart",
		touchPoints: [{ x: at.x, y: at.y }],
	})
	await sleep(20)
	await page.cmd("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
}

/**
 * **A real two-finger pinch**, the way a phone sends one: the first finger
 * down, then the second (which is what moves the component's pointer road
 * from one pointer to two), then frames spreading them, then `touchEnd` with
 * no points — which releases every finger the sequence held.
 *
 * `Details.svelte`'s pinch is this frame's distance over the last one's, so
 * the frames compose to the spread's whole ratio; `ratio` is therefore what
 * the gesture *asks* for, exactly as a wheel asks for `2^(deltaY/WHEEL_PX)`.
 * Both points are placed either side of the stage's centre, so the pinch's
 * own anchor (their midpoint) stays put and its pan is zero.
 */
async function pinch_at(page, at, ratio) {
	const from = 20
	const far = from * ratio
	const pts = (d) => [
		{ x: at.x - d, y: at.y },
		{ x: at.x + d, y: at.y },
	]
	await page.cmd("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [pts(from)[0]] })
	await sleep(30)
	await page.cmd("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: pts(from) })
	for (let i = 1; i <= 6; i++) {
		await page.cmd("Input.dispatchTouchEvent", {
			type: "touchMove",
			touchPoints: pts(from + ((far - from) * i) / 6),
		})
		await sleep(20)
	}
	await page.cmd("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
	await sleep(50)
}

// ── the picture ─────────────────────────────────────────────────────────

/** The proof picture's id — landed once per run through kurji's own upload
 *  door (the door that stamps it `on_the_counter`, so the library lists it),
 *  and re-walked by the second size rather than uploaded twice. */
let proof = null
async function proof_id(base, token) {
	if (!proof) proof = (await upload(base, token, PICTURE, sample_png(PNG[0], PNG[1]))).id
	return proof
}

/**
 * **Ask the ladder what it has, before the walk starts.** A rung is derived
 * on demand (`INITIAL_VERSIONS` queues the whole ladder at arrival) and an
 * underived one is answered with the *original* bytes plus `x-upgrade-eta` —
 * which `Media.svelte` then swaps in a beat later, under a walk that is
 * already reading the stage. So the flow asks each rung first, and where the
 * door says a build is in flight it waits that eta out (twice at most).
 *
 * **This is a courtesy, not a gate.** The door may keep handing the original
 * under a rung's own descriptor no matter how long it is asked — measured, a
 * `500_2` ask still answering `image/png` after three minutes — and what the
 * stage then stands on is read off the page at every step regardless:
 * measured, one 3200×2000 upload's desk stage read 3187×1992 with the original
 * served under the rung's descriptor and 2023×1264 with a legacy `1600_2`
 * artifact answering it, and its phone stage read 1974×1234. The derived rung
 * itself — whose bytes match the descriptor, so the density correction makes
 * the apparent width exactly `sizes` — was not served once across these runs.
 * The assertions ride whatever the run actually got, which is the only honest
 * thing a walk about *this screen* can do: each apparent width sets its own
 * `fit_scale` (and so its own painted box), while the ceiling stays ×8 of
 * whichever fit the rung gives — which is why the ladder is still worth
 * asking and why the stage's natural size is read at every step.
 */
let ladder = null
async function rungs(base, token, id) {
	if (ladder) return ladder
	const started = Date.now()
	const seen = []
	for (const side of [125, 500, 1000, 2000]) {
		const url = `${base}/kurji/kurji/${id}?type=image/webp&max=${side}_2`
		let state
		for (let tries = 0; tries < 3; tries++) {
			const r = await fetch(url, { headers: { cookie: `auth=${token}` } })
			const type = r.headers.get("content-type") ?? ""
			const eta = Number(r.headers.get("x-upgrade-eta") ?? 0)
			await r.arrayBuffer().catch(() => {})
			state = { side, type: type.split(";")[0], eta }
			if (!eta) break
			await sleep(eta * 1000)
		}
		seen.push(`${state.side}_2 ${state.type}${state.eta ? ` (eta ${state.eta}s)` : ""}`)
	}
	ladder = { ms: Date.now() - started, seen }
	return ladder
}

/** The library's own cell for the proof record, waited for by name — the flow
 *  holds a window of cells (`lens.js::flow_window`), so "the listing has it"
 *  is not the same as "the DOM has it", and a miss names the titles it did
 *  see. */
async function wait_for_cell(page) {
	const want = PICTURE.replace(/\.png$/, "")
	const expr = `[...document.querySelectorAll(".main .flow .element")].map(
		(el) => (el.title || "").split("\\n")[0]
	)`
	const until = Date.now() + 20000
	let seen = []
	for (;;) {
		seen = await page.eval(expr)
		if (seen.some((t) => t.includes(want))) return seen
		if (Date.now() > until)
			throw new Error(
				`the library never drew a cell for ${PICTURE} — it drew: ${seen.join(", ") || "(nothing)"}`
			)
		await sleep(200)
	}
}

/** The stage's rung may land as a stand-in and be upgraded a beat later
 *  (`Media.svelte`'s wait road, `x-upgrade-eta`): every number this flow
 *  asserts hangs off the natural size, so the walk starts only once that has
 *  stopped moving. */
async function stable(page) {
	let was = null
	for (let i = 0; i < 20; i++) {
		const p = await page.eval(PROBE)
		if (!p.there) throw new Error("the lightbox has no stage picture")
		const now = `${p.natural[0]}x${p.natural[1]}`
		if (was === now) return p
		was = now
		await sleep(200)
	}
	throw new Error("the stage picture's own size never settled")
}

// ── the walk ────────────────────────────────────────────────────────────

/**
 * One size's walk: open the lightbox on the proof picture, prove the
 * assertion is not vacuous, then drive every road the zoom has — a
 * `ctrl+wheel`, a plain wheel and the wheel back out, a two-finger pinch, the
 * keys and the double tap — each with its own `shoot` and its own line of
 * numbers.
 */
export async function drive_zoom(page, size, shoot, ctx) {
	const { base, token, evidence } = ctx
	const id = await proof_id(base, token)
	const asked = await rungs(base, token, id)
	console.log(
		`[pixels] the proof picture's ladder (asked ${asked.ms}ms): ${asked.seen.join(", ")} — ` +
			"the walk reads whatever the stage stands on"
	)

	await page.set_viewport(size)
	await page.goto(base + ROOM)
	await wait_for(
		page,
		`!!document.querySelector(".main .toolbar") && !!document.querySelector(".main .flow")`,
		"the library — records, not the empty state"
	)
	const titles = await wait_for_cell(page)
	await page.click_expr(CELL)
	await wait_for(page, STAGE, "the lightbox's own picture, decoded")
	await page.settle(400)

	const fit = await stable(page)
	at_fit(fit, "the lightbox's first frame")
	const k0 = fit_scale(box_of(fit), fit.natural)
	const stage_at = { x: fit.box.x + fit.box.w / 2, y: fit.box.y + fit.box.h / 2 }
	console.log(
		`[pixels]   kurji-zoom ${size.name}: stage ${r1(fit.box.w)}×${r1(fit.box.h)} at (${fit.box.x}, ${fit.box.y}); ` +
			`picture ${fit.natural[0]}×${fit.natural[1]} (${fit.src}) paints ${r1(fit.natural[0] * k0)}×${r1(fit.natural[1] * k0)} at fit; ` +
			`ceiling ×${MAX_SCALE} of that fit (zoom.js::MAX_SCALE, the same for every stage and rung); focus ${fit.focus}; ` +
			`the library drew ${titles.length} cells, ${PICTURE} among them`
	)
	await evidence(`picture-${size.name}`, {
		id,
		name: PICTURE,
		uploaded: PNG,
		natural: fit.natural,
		rung: fit.src,
		stage: fit.box,
		ceiling: MAX_SCALE,
	})

	const read = () => page.eval(PROBE)
	/** The step's own line: what the gesture was, what the screen said before
	 *  and after, and the factor the paint grew by. Called *before* the
	 *  assertion, so a step that fails still leaves its picture, its numbers
	 *  and its evidence behind. */
	const say = async (name, why, before, after, tail = "") => {
		await shoot(name, size)
		if (after.natural[0] !== fit.natural[0] || after.natural[1] !== fit.natural[1])
			throw new Error(
				`the stage's rung changed under the walk: ${fit.natural[0]}×${fit.natural[1]} at fit, ` +
					`${after.natural[0]}×${after.natural[1]} after ${name} (${after.src}) — ` +
					"the painted size and the fit move with it, so every measurement here is void"
			)
		const k = after.view.scale / before.view.scale
		console.log(
			`[pixels]   ${name}-${size.name}: ${why}\n` +
				`[pixels]     ${said(before)} → ${said(after)} (paint ×${r3(k)}, ceiling ×${MAX_SCALE} of fit)${tail}\n` +
				`[pixels]     rung ${after.natural[0]}×${after.natural[1]} ${after.src}; ` +
				`stage ${r1(after.box.w)}×${r1(after.box.h)} at (${after.box.x}, ${after.box.y}); ` +
				`viewport ${after.viewport ? `${after.viewport.w}×${after.viewport.h}@${after.viewport.scale}` : "–"}`
		)
		await evidence(`${name}-${size.name}`, {
			why,
			before: nums(before),
			after: nums(after),
			paint_grew: r3(k),
			ceiling: MAX_SCALE,
		})
		return after
	}
	/** Act, let the page paint, read it back. */
	const act = async (action, ms = 150) => {
		await action()
		await page.settle(ms)
		return read()
	}
	/** Nothing may have scrolled: the wheel's handler is `preventDefault`ing,
	 *  and the pinch's `touchmove` is too — a page that moved under the
	 *  picture is the bug this class of listener exists to stop. */
	const stayed = (before, after, what) => {
		if (after.scroll.page !== before.scroll.page || after.scroll.lightbox !== before.scroll.lightbox)
			throw new Error(
				`${what} scrolled the page under the zoom: ` +
					`window ${before.scroll.page} → ${after.scroll.page}, lightbox ${before.scroll.lightbox} → ${after.scroll.lightbox}`
			)
	}

	// ── a. the un-zoomed page, and the red proof ────────────────────────
	await shoot("fit", size)
	console.log(`[pixels]   fit-${size.name}: the un-zoomed page — ${said(fit)}`)
	const red = red_proof(fit)
	await evidence(`red-proof-${size.name}`, { threw: red, fit: nums(fit) })
	console.log(`[pixels]   red proof (${size.name}): the fit probe fails the zoom assertion, as it must — “${red}”`)
	let view = fit

	// ── b. ctrl+wheel: the trackpad-pinch road ──────────────────────────
	const ctrl = await act(() => wheel_at(page, stage_at, { deltaY: -120, ctrl: true }))
	await say(
		"ctrl-wheel",
		"a real ctrl+wheel of −120 at the stage's centre",
		view,
		ctrl,
		"; the trackpad road is the finer one (PINCH_PX, not WHEEL_PX)"
	)
	grew(view, ctrl, 2 ** (120 / 200))
	stayed(view, ctrl, "the ctrl+wheel")
	view = ctrl

	// ── c. the wheel back out, then a plain notch from fit ──────────────
	const back = await act(() => wheel_at(page, stage_at, { deltaY: 4000 }))
	await say("wheel-back", "a wheel of +4000 from the ctrl-wheel zoom — the scale and the pan both come home", view, back)
	at_fit(back, "the wheel back out")
	view = back

	const plain = await act(() => wheel_at(page, stage_at, { deltaY: -120 }))
	await say("wheel", "a plain wheel notch of −120 (no modifier) from fit", view, plain)
	grew(view, plain, 2 ** (120 / 400))
	stayed(view, plain, "the plain wheel")
	view = plain

	// ── d. one pointer pans — and keeps its grip past the surface ───────
	// The picture first: a drag of a fit picture has nowhere to go, so this
	// starts from the ceiling, where both directions have room.
	const raised = await act(() => wheel_at(page, stage_at, { deltaY: -4000 }))
	at_ceiling(raised, "the wheel up before the drag")
	view = raised
	// **Where the pointer leaves the surface.** It goes down 40px inside the
	// edge it will cross and is driven 100px past it: the crossing is what a
	// drag *without* `setPointerCapture` cannot survive (its moves stop being
	// delivered at the edge, so the view would stop 60px short), and the
	// direction is the one with room left in the viewport — to the right of the
	// stage, where the inspector's column stands, else below its foot, under
	// which the sheet's peek shows (a phone's stage is the viewport's own width).
	const vp = view.viewport ?? { w: size.width, h: size.height }
	const gap = 40
	const out = 100
	const [dx, dy] = vp.w - (view.box.x + view.box.w) >= out + 10 ? [out, 0] : [0, out]
	const edge = dx ? "the stage's right edge" : "the stage's foot"
	// The start point keeps clear of the walk arrows (`Details.svelte`'s 44px
	// circles, 12px in from either side, at the stage's middle): a press there
	// belongs to the button, not to the picture.
	const from = {
		x: view.box.x + (dx ? view.box.w - gap : view.box.w / 2),
		y: view.box.y + (dx ? view.box.h * 0.25 : view.box.h - gap),
	}
	const dragged = await act(() => drag_at(page, from, { dx, dy }), 200)
	await say(
		"pan",
		`a real one-pointer drag of (${dx}, ${dy}) from ${gap}px inside ${edge}, out past it`,
		view,
		dragged
	)
	if (Math.abs(dragged.view.scale - view.view.scale) > EPS)
		throw new Error(`a drag zoomed the picture: scale ${view.view.scale} → ${dragged.view.scale}`)
	const want = pan_view(view.view, box_of(view), view.natural, dx, dy)
	if (Math.abs(dragged.view.x - want.x) > EPS || Math.abs(dragged.view.y - want.y) > EPS)
		throw new Error(
			`the drag did not land where zoom.js::pan_view says: (${dragged.view.x}, ${dragged.view.y}) ` +
				`where (${want.x}, ${want.y}) was asked`
		)
	if (
		Math.abs(dragged.painted.x - (view.painted.x + (want.x - view.view.x))) > 0.5 ||
		Math.abs(dragged.painted.y - (view.painted.y + (want.y - view.view.y))) > 0.5
	)
		throw new Error(
			`the picture's own box did not follow the pan: ` +
				`${r1(view.painted.x)}, ${r1(view.painted.y)} → ${r1(dragged.painted.x)}, ${r1(dragged.painted.y)}`
		)
	// The grip itself: the pointer was driven `out` past the surface, and the
	// view moved by the whole of it — the clamp's answer is the told half.
	const whole = Math.abs(want.x - (view.view.x + dx)) < EPS && Math.abs(want.y - (view.view.y + dy)) < EPS
	console.log(
		`[pixels]     the pointer left ${edge} and the view followed it to ${
			whole
				? "all of the drag — `setPointerCapture`'s grip, where a lost pointer would have stalled at the edge"
				: "the clamp: this rung left less pan than the drag asked for, so the travel past the surface is not separately proven here"
		}`
	)
	view = dragged

	// ── e. two fingers ──────────────────────────────────────────────────
	// The pinch needs a touch device. The lane's sizes go desk-first
	// (`shoot.mjs`'s DEFAULT_SIZES) and `cdp.mjs`'s desk browser has touch
	// off, so *this* size turns emulation on for the step and says so — a
	// page is one device for its life, and the double tap below is then the
	// same road here as it is on a phone.
	let touch = size.touch
	if (!touch) {
		await page.cmd("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
		touch = true
		console.log(
			`[pixels]   pinch-${size.name}: touch is off at this size (a desk browser) — ` +
				"emulation turned on for the step; it stays on, so the double *tap* below is this size's road too"
		)
	} else {
		console.log(`[pixels]   pinch-${size.name}: touch is already on (this size is a phone)`)
	}
	// The pinch's ratio is the picture's whole growth, which only reads
	// directly from fit — so the fingers start there.
	const reset = await act(() => wheel_at(page, stage_at, { deltaY: 4000 }))
	at_fit(reset, "the wheel back out before the pinch")
	console.log(`[pixels]   pinch-${size.name}: from fit — ${said(reset)}`)
	view = reset

	const pinch = await act(() => pinch_at(page, stage_at, 1.4), 250)
	await say("pinch", "two real fingers 40px apart either side of the stage's centre, spread ×1.4", view, pinch)
	grew(view, pinch, 1.4)
	stayed(view, pinch, "the pinch")
	view = pinch

	// …and again from fit, asked for more than the ceiling allows: a road
	// driven past ×8 of fit must land *on* ×8, not near it. The fingers start
	// 20px either side of the stage's centre and spread to 20 × 9 = 180px
	// either side — 15…375 across the phone's 390, and nowhere near the desk's
	// edges — one spread past the cap, so the clamp is what lands it.
	const again = await act(() => wheel_at(page, stage_at, { deltaY: 4000 }))
	at_fit(again, "the wheel back out before the maxed pinch")
	view = again
	const maxed = await act(() => pinch_at(page, stage_at, 9), 250)
	await say(
		"pinch-ceiling",
		"the same two fingers spread ×9 from fit — past ×8, the ceiling of every view",
		view,
		maxed
	)
	grew(view, maxed, 9)
	at_ceiling(maxed, "a pinch driven past the ceiling")
	view = maxed

	// ── f. the keys, and the double tap ─────────────────────────────────
	// Nothing is clicked or focused first: the handler is the window's
	// (`Details.svelte`'s `<svelte:window on:keydown>`), and this is where a
	// walk that focused a field would be caught — the lightbox's own name
	// input is an INPUT, and `on_key` stands down in one.
	const zeroed = await act(() => page.key("0", { code: "Digit0" }))
	await say("keys-fit", "a real `0` press, with nothing clicked first", view, zeroed, `; focus ${zeroed.focus}`)
	at_fit(zeroed, "the `0` key")
	if (["INPUT", "TEXTAREA"].includes(zeroed.focus))
		throw new Error(`the lightbox opened with ${zeroed.focus} focused — the keyboard walk proved nothing`)
	view = zeroed

	const toggled = await act(() =>
		touch
			? (async () => {
					await tap_at(page, stage_at)
					await sleep(120)
					await tap_at(page, stage_at)
				})()
			: (async () => {
					await page.click_at(stage_at.x, stage_at.y)
					await page.click_at(stage_at.x, stage_at.y)
				})()
	)
	await say(
		"keys-ceiling",
		touch ? "a double tap at the stage's centre" : "a double click at the stage's centre",
		view,
		toggled,
		"; fit ↔ the ceiling, and the ceiling is ×8 of fit at every size"
	)
	grew(view, toggled, reach(view))
	at_ceiling(toggled, "the double tap")
	view = toggled

	const panned = await act(() => page.key("ArrowRight"))
	await say("keys-pan", "an ArrowRight press on a zoomed picture: the arrow pans, it does not walk", view, panned)
	const moved = panned.view.x - view.view.x
	if (Math.abs(moved + 64) > 0.5)
		throw new Error(`ArrowRight panned x by ${moved}, not the 64 ` + `zoom.js::PAN_STEP names`)
	if (Math.abs(panned.painted.x - (view.painted.x - 64)) > 0.5)
		throw new Error(
			`the picture's own box did not follow the pan: left edge ${r1(view.painted.x)} → ${r1(panned.painted.x)}`
		)
}

/** One checkpoint's numbers, as they are kept in `measurements.json` — the
 *  view, the painted picture, and the stage it is painted into. */
const nums = (p) => ({
	scale: p.view.scale,
	x: p.view.x,
	y: p.view.y,
	matrix: p.matrix,
	painted: p.painted,
	stage: p.box,
	natural: p.natural,
	src: p.src,
	scroll: p.scroll,
	viewport: p.viewport,
	focus: p.focus,
})

/** The same numbers, said in one line for the run's log. */
const said = (p) =>
	`scale ${p.view.scale} at (${p.view.x}, ${p.view.y}); ` +
	`painted ${r1(p.painted.w)}×${r1(p.painted.h)} at (${r1(p.painted.x)}, ${r1(p.painted.y)})`