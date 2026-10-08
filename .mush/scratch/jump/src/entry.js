/**
 * The harness page: seed the fake store with the fabricated transcript, mount
 * the REAL `Log.svelte` (with its real row components) inside a container sized
 * like the chat's log column, and from the first frame after mount record the
 * timeline of every element whose drawn height or position changes.
 *
 * The bytes come over CDP: the page asks `/kurji/<id>` and
 * `/tavla/charts/<f>.svg` exactly as the app does; the Node side answers them
 * (`harness.mjs`) — delayed, or failed once.
 */
import "@styles/water.css"
import "../index.scss"
import Log from "../Log.svelte"
import * as S from "../store.js"
import { kinds } from "../lib/kinds.js"
import { MESSAGES, PEOPLE, ROOM, SIZES_SEED, KINDS_SEED, WORK_OPEN } from "./fixture.js"

const q = new URLSearchParams(location.search)
const warm = q.get("warm") === "1"
const known = q.get("known") === "1"

// The learned sizes cache (`lib/sizes.js`): a cold device reserves nothing; a
// device that has seen the pictures many times reserves their box.
try {
	if (warm) localStorage.setItem("tavla:sizes", JSON.stringify({ v: 1, sizes: SIZES_SEED }))
	else localStorage.removeItem("tavla:sizes")
} catch {}

// The session's kind cache (`lib/kinds.js`): the app keeps it across the opens
// of one page — the recording's own state from its second open on.
if (known) kinds.kinds$.set(KINDS_SEED)

document.body.innerHTML = '<main class="tavla"><div class="chat-area" id="pane"></div></main>'

// ── the seeded world ────────────────────────────────────────────────
S.people$.set(PEOPLE)
S.me$.set("rubend")
S.assistant_name.set("Lyra")
S.in_room.set(true)
S.room.set(ROOM)
S.current_id.set("hotom_zodan")
S.transcript.set(JSON.stringify({ id: "hotom_zodan" }))
S.error.set(null)
S.busy.set(false)
S.anchor.set(null)
S.landed.set(null)
S.edges.set({ before: null, has_before: false, has_after: false })
S.drawn.set(MESSAGES)

// The page's own webfonts (parcel bundles them) settle before the log is drawn:
// the harness measures the log's drawing, not a font swap. (`water.css`'s faces
// are local files; the real app pays the same load, but not in this window.)
try {
	await document.fonts.ready
} catch {}

const log = new Log({
	target: document.getElementById("pane"),
	props: {
		menu_key: null,
		work_keys: new Set(WORK_OPEN),
		on_work: () => {},
		long_steps: new Map(),
		hers: false,
		on_more: () => {},
		on_expand: null,
		selecting: null,
		editing_key: null,
		on_acts: () => {},
		on_pick: () => {},
		on_edit_end: () => {},
	},
})
window.__log = log
window.__t0 = performance.now()

// ── the timeline ────────────────────────────────────────────────────
// Every element of interest: the log and its rows, the band and its tiles,
// her markdown pictures, an inlined chart, the ledger's call pictures, and the
// fold's clamped body.
const SEL = [
	".log",
	".log .day-label",
	"article.msg",
	"article.msg .head",
	"article.msg .plate",
	".band",
	".band-wrap",
	".reply-bar",
	".media",
	".media .collage",
	".media .tile",
	".media .tile img",
	".media .card",
	".media .card-facts",
	".media .audio",
	".media .audio .strip",
	".media .audio .strip-time",
	".media .audio audio",
	".md",
	".md img",
	"svg.chart",
	".work",
	".ledger",
	".ledger .pictures img",
	".clamp",
	".clamp-body",
	".clamp-more",
]

const ids = new Map()
const descs = [null]
let next_id = 1

function describe(el) {
	const src = el.getAttribute && (el.getAttribute("src") || "")
	const cls = (el.getAttribute && el.getAttribute("class")) || ""
	return {
		tag: el.tagName.toLowerCase(),
		cls,
		node: (el.getAttribute && el.getAttribute("data-node")) || "",
		src: src ? src.replace(/^.*\/(?=[^/]*$)/, "") : "",
	}
}

function id_of(el) {
	let i = ids.get(el)
	if (i === undefined) {
		i = next_id++
		ids.set(el, i)
		descs[i] = describe(el)
	}
	return i
}

window.__frames = []
let last_key = null

function snap() {
	const t = performance.now()
	const logel = document.querySelector(".log")
	const st = logel ? logel.scrollTop : 0
	const sh = logel ? logel.scrollHeight : 0
	const ch = logel ? logel.clientHeight : 0
	const logtop = logel ? logel.getBoundingClientRect().top : 0
	const rows = []
	for (const el of document.querySelectorAll(SEL.join(","))) {
		const r = el.getBoundingClientRect()
		// The element's place in the log's *content* (scroll-invariant): it moves
		// only when a box above it grows, never when the view scrolls.
		const ctop = Math.round((r.top - logtop + st) * 10) / 10
		let extra = 0
		if (el.classList.contains("clamp")) {
			const v = parseFloat(getComputedStyle(el).getPropertyValue("--clamp-h"))
			extra = Number.isFinite(v) ? v : 0
		}
		rows.push([
			id_of(el),
			Math.round(r.height * 10) / 10,
			Math.round(r.top * 10) / 10,
			ctop,
			extra,
		])
	}
	const key =
		st + "|" + sh + "|" + ch + "|" + rows.map((r) => r.join(":")).join(",")
	if (key !== last_key) {
		last_key = key
		window.__frames.push({
			t: Math.round(t * 10) / 10,
			st: Math.round(st * 10) / 10,
			sh,
			ch,
			rows,
		})
	}
}

const RUN_MS = 4200

function loop() {
	snap()
	if (performance.now() - window.__t0 < RUN_MS) requestAnimationFrame(loop)
	else {
		window.__descs = descs.slice(1)
		window.__tend = performance.now()
		window.__done = true
	}
}

snap()
requestAnimationFrame(loop)
