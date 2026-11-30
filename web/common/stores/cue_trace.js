/**
 * **How long a cue takes** (`docs/vidni.md` §8) — one console line per stage a
 * press passes through, on the page's own clock, and **nothing at all unless it
 * is asked for**.
 *
 * **The switch is the page's, and it is off by default**: `?cue_trace=1` on the
 * URL, or `localStorage.cue_trace = "1"` for a page nobody can add a query to
 * (a television that boots straight into the app). `?cue_trace=0` /
 * `localStorage.cue_trace = "0"` wins over the other, so a device can be talked
 * out of it again. Off, every word below is a no-op function: no listener, no
 * timer, no clock read, no formatting — a press pays one call.
 *
 * **A chain is one press**: `begin` starts it (the hand's press, or the act
 * arriving at a screen), every later line says how long after it happened, and
 * the chain lapses [`WINDOW`] after it started — so a page left alone prints
 * nothing, and the screen's own 15 s beat cannot fill a console. One `#n` names
 * a chain.
 *
 * **The two ends have no clock in common, and this trace never pretends they
 * do.** The box's stamps are `db/cue.rs`'s — `row.at` and each group's `at` are
 * the box's own millisecond clock at the merge, `age_ms` is how old the box says
 * the row was when it served it (`cue_age.js::age_of` carries that age on the
 * page's tick). So a line prints the box's stamps beside the page's own `+ms`,
 * and the same `bed.at` on the hand's `act acked` line and the screen's
 * `heard screen` line is the **same act** — that number is the only thing the
 * two consoles can be lined up by.
 *
 * **What the split means, read off one line each**:
 *
 * - `act acked … rtt=…` — the hand's own round trip: press → the box's merge and
 *   answer → back. The box's work is inside it (there is no second stamp to
 *   subtract).
 * - `heard screen … age=…` — the box stamped the act `age` ms before the screen's
 *   own read of it was served: the ping's delivery plus the screen's re-ask,
 *   i.e. the *other* machine's leg, on the box's clock.
 * - `first frame … +…ms` — everything after the row landed at the screen: the
 *   facts ask, the media request and the decode. This one is the screen's own.
 */
const WINDOW = 60_000
const SWITCH = "cue_trace"

/** Is the trace asked for? Read once, at import — a switch mid-page would have
 *  to rebuild the no-ops, and a page that wants the trace reloads anyway. */
const asked = () => {
	try {
		const query = new URLSearchParams(globalThis.location?.search ?? "")
		const said = query.get(SWITCH)
		if (said != null) return !["0", "off", "false", ""].includes(said.toLowerCase())
		return globalThis.localStorage?.getItem(SWITCH) === "1"
	} catch {
		// a page with no location and no storage (a test, a locked-down webview)
		return false
	}
}

/** **Is the trace on** — the one flag a call site reads when the arguments cost
 *  something (`age_of`, a `JSON` walk). Its cheap lines do not need it. */
export const ON = asked()

const clock = () => globalThis.performance?.now?.() ?? Date.now()
const round = (n) => Math.round(Number(n) * 10) / 10

/** The chain's own clock: the instant its first line was printed, and its number. */
let at = 0
let chain = 0
/** The last thing each pair measures from — one press at a time, one chain. */
let sent = 0
let facts = 0
let media = 0

const live = (now) => at > 0 && now - at <= WINDOW

/** The path of an element's URL — a record's id is in it, and a console on a
 *  television is narrow. */
const path_of = (url) => {
	const said = String(url ?? "")
	if (!said) return ""
	try {
		return new URL(said, globalThis.location?.href ?? "http://box").pathname
	} catch {
		return said
	}
}

const say = (event, bits) => {
	const now = clock()
	const said = bits.filter((one) => one !== undefined && one !== null && one !== "").join(" ")
	console.log(
		`[cue #${chain} +${round(now - at).toFixed(1).padStart(7)}ms] ${String(event).padEnd(13)} ${said}`.trimEnd(),
	)
}

const begun = {
	begin(event, ...bits) {
		const now = clock()
		// **a press that arrives while a chain is live joins it**: a cast is two
		// acts (the palm's body handed over, then the record) and they are one
		// chain, or the second `begin` would hide the first act's answer
		if (!live(now)) {
			at = now
			chain++
			say(event, [`t0=${round(now)}`, ...bits])
			return
		}
		say(event, bits)
	},
	mark(event, ...bits) {
		if (!live(clock())) return
		if (event === "act sent") sent = clock()
		if (event === "facts ask") facts = clock()
		if (event === "media ask") media = clock()
		if (event === "act acked" && sent) bits = [...bits, `rtt=${round(clock() - sent)}ms`]
		if (event === "facts got" && facts) bits = [...bits, `ask=${round(clock() - facts)}ms`]
		say(event, bits)
	},
	done(event, ...bits) {
		if (!live(clock())) return
		if (event === "first frame" && media) bits = [...bits, `ask=${round(clock() - media)}ms`]
		say(event, bits)
		at = 0
	},
	/** **A media element's first frame** — `loadeddata` is the first frame of the
	 *  body the element was pointed at (`playing` is a frame later, and a resume
	 *  is not a first frame at all). Wired once per element, and only when on. */
	watch(el) {
		el?.addEventListener?.("loadeddata", () => {
			if (!live(clock())) return
			// **a first frame is the end of the chain** — the picture is up
			begun.done("first frame", el.tagName?.toLowerCase() ?? "media", path_of(el.currentSrc || el.src))
		})
	},
}

const off = {
	begin() {},
	mark() {},
	done() {},
	watch() {},
}

/** A chain's first line; a later one joins the live chain. */
export const begin = (ON ? begun : off).begin
/** A line in the chain, or nothing when no chain is live. */
export const mark = (ON ? begun : off).mark
/** A line, and the chain is over. */
export const done = (ON ? begun : off).done
/** Point the trace at a media element's first frame (no-op when off). */
export const watch = (ON ? begun : off).watch

/** **A picture's first frame** — an `<img>` loads where it is drawn
 *  (`VidniStage.svelte`'s cover and its picture), so the one place that sees it
 *  is the document, in the capture phase (`load` does not bubble). Attached once,
 *  and only when on. */
if (ON && globalThis.document?.addEventListener) {
	globalThis.document.addEventListener(
		"load",
		(e) => {
			const el = e.target
			if (el?.tagName !== "IMG" || !live(clock())) return
			begun.done("first frame", "img", path_of(el.currentSrc || el.src))
		},
		true,
	)
}
