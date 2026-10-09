/**
 * **The work behind an answer** — her thinking, and the calls thinking led to.
 *
 * A turn's parts arrive in the order she thought and acted
 * (`docs/tavla_sync.md`): thinking, a batch of calls, thinking again, then the
 * words. A call is not a second kind of event — it is *her doing something
 * before she answers* — so the transcript folds all of it into **one line at the
 * answer's head** (the owner's ask, 2026-09-28: *tool calls should be shown in
 * the UI inside any thinking … the final shape should be one expandable row with
 * the spinner*): a strip that says, while she works, what she is doing, and
 * opens on a tap into the **ledger** — every thought and every call, in the
 * order they happened.
 *
 * What the strip is allowed to say: the box's own word for what she is doing
 * (`weather` while a call runs, `thinking` before she has said a word),
 * numbers, and the state's mark. The opened ledger names its items
 * (`current time`) — a deliberately opened surface may
 * (`docs/ui/plan.md` §The chat's own silence) — and the raw call and result are
 * one tap further down, where debugging her is the point.
 *
 * Her words are untouched by any of it: the text between two calls is the
 * answer's own prose and stands in the flow, not behind the fold.
 *
 * **And the same parts answer one question that is not the strip's own**: which
 * of a message's pictures are *drawings* (`chart_ids_of`) — the chat inlines a
 * chart's SVG so it follows the page's theme, and the call that drew it is the
 * only witness that can say so.
 */
import { record_id } from "./media.js"

/**
 * **How long a device mark is good for** (`store/views.js`'s `sent` and
 * `landed`): a beat is a gesture, not a state, so a mark older than this must
 * not replay it — a chat opened a second after a send, a log re-rendered after
 * a landing. The length a turn reports comes from the box's own stamps; this
 * window is the animation's own clock, and the only place device time is
 * honest.
 */
export const TICK_MS = 1500

/** Every call of a message, in the order they were made. */
export function tools_of(msg) {
	return (msg.parts || []).flatMap((p) => (p.kind === "tools" ? p.tools || [] : []))
}

/**
 * **The records this message's own calls drew as charts** — the ids `gen_chart`
 * handed kurji, read off the calls' results whatever the ledger is doing (the
 * fold is the drawing's, never the data's).
 *
 * Why the *call* and not the record: kurji cannot be asked what a record is,
 * and for an svg it can only answer `text/plain` — nothing on the box sniffs
 * one (`infer` reads magic bytes and an svg is text). The honest witness to
 * "this picture is a drawing" is the call that drew it, and its result says
 * where the drawing went (`slepau/tavla/src/tools/gen_chart.rs`): a record id
 * when kurji kept it, none when the box fell back to its own route — and that
 * url *is* an svg by its own name (`lib/media.js::chart_svg_url`).
 *
 * Empty for a message that drew none.
 */
export function chart_ids_of(msg) {
	const out = new Set()
	for (const tool of tools_of(msg)) {
		if (tool?.name !== "gen_chart" || !tool.result) continue
		try {
			const id = record_id(JSON.parse(tool.result)?.url)
			if (id) out.add(id)
		} catch {
			// A result still arriving, or one that isn't JSON: no claim to make.
		}
	}
	return out
}

/** The call running right now, or null. `done` and `stopped` both settle one
 *  (`conversation/view.rs::ToolView`). */
export function running_of(msg) {
	return tools_of(msg).find((t) => !t.done && !t.stopped) ?? null
}

/**
 * **What the strip says she is doing** — one word, of the same kind the strip
 * has always carried (`label_of`: the box's own name for a thing, never a
 * sentence the UI wrote).
 *
 * A call running names itself (`weather`, `a chart`). Before that, the word
 * follows what has actually arrived: **`processing`** while the box has sent
 * nothing at all — the stretch between the send and the first token, which a
 * cold prefill can make long, and where a reader has neither her words nor a
 * call to look at — and **`thinking`** once the model's own reasoning is
 * arriving. The distinction is the honest one: `processing` says only that the
 * box is working (thinking `off` is a rung of the ladder, and a turn there
 * never thinks), while `thinking` says the thing a reader can then also open
 * and read.
 *
 * The moment she says anything the word goes: her answer is on screen then, and
 * the strip is the mark on her work again. A settled answer never carries one.
 * (The owner's ask, 2026-10-04: *put something here like thinking so the user
 * has something … while she's thinking*, then over the same row: *maybe it
 * should say `processing` instead of thinking (when we haven't received any
 * reasoning yet from the model no)*.)
 */
export const PROCESSING = "processing"
export const THINKING = "thinking"

/** Is the model's own thinking arriving? A reasoning part with words in it —
 *  a blank chunk opens no part (`turns.rs::PendingState::push_thinking`) and
 *  the fold that draws the ledger reads the same shape (`ledger_of`). */
export function thinking_of(msg) {
	return (msg.parts || []).some((p) => p.kind === "reasoning" && p.text)
}

export function doing_of(msg) {
	if (!msg?.pending) return ""
	const running = running_of(msg)
	if (running) return label_of(running.name)
	if (String(msg.content || "").trim()) return ""
	return thinking_of(msg) ? THINKING : PROCESSING
}

/** **The ledger**: what she did, in the order she did it — a thought, then the
 *  calls it led to, then the next thought. Empty for an answer that neither
 *  thought nor called anything (thinking off, a plain reply): then there is no
 *  strip at all, and the answer stands alone. */
export function ledger_of(msg) {
	const out = []
	for (const p of msg.parts || []) {
		if (p.kind === "reasoning") {
			if (p.text) out.push({ kind: "thought", text: p.text })
		} else if (p.kind === "tools") {
			for (const tool of p.tools || []) out.push({ kind: "tool", tool })
		}
	}
	return out
}

/** Is there work to fold? A turn in flight always has some — the strip is the
 *  one live mark of an answer that has not landed yet. Scanned, never built:
 *  a folded ledger must cost the render nothing (`Work.svelte`). */
export function has_work(msg) {
	if (msg.pending) return true
	return (msg.parts || []).some(
		(p) =>
			(p.kind === "reasoning" && p.text) ||
			(p.kind === "tools" && (p.tools || []).length > 0),
	)
}

/**
 * The strip's own facts.
 *
 * `took` is the turn's length in seconds, put there by the store from the box's
 * **own two stamps** — the pending's start and the saved answer's (`store/views.js`)
 * — so no device's clock is ever in the number. A device that did not watch the
 * turn has none, and the line honestly says less (it is a fact on top, never a
 * promise).
 */
export function line_of(msg) {
	return {
		count: tools_of(msg).length,
		stopped: !!msg.stopped,
		took: Number(msg.took) > 0 ? Math.round(Number(msg.took)) : 0,
	}
}

/** A call's name in words — what the opened ledger names its items by. An
 *  unknown name (a tool the box grew) falls back to the call's own name with
 *  its underscores opened out, never to nothing. */
const LABELS = {
	get_current_time: "current time",
	system_info: "system info",
	web_search: "web search",
	find_photos: "photos",
	weather: "weather",
	calc: "arithmetic",
	execute: "code",
	gen_image: "an image",
	gen_chart: "a chart",
	tell_librarian: "the librarian",
	about: "the household",
}

export function label_of(name) {
	return LABELS[name] ?? String(name || "").replace(/_/g, " ")
}

/** The one dim fact beside a call's row: the first word its own arguments hold
 *  — a place, a query, a prompt — never the JSON. The whole call is one tap
 *  down, where the JSON belongs. */
const DETAILS = {
	weather: ["location", "place"],
	get_current_time: ["timezone_name", "timezone"],
	web_search: ["query", "q"],
	find_photos: ["query", "q", "tag"],
	calc: ["expression", "expr"],
	gen_image: ["prompt"],
	gen_chart: ["title", "prompt"],
	tell_librarian: ["text", "message", "note"],
	execute: ["code", "command"],
	about: ["who", "person"],
}

export function detail_of(tool) {
	let args = tool?.arguments
	if (typeof args === "string") {
		try {
			args = JSON.parse(args)
		} catch {
			return ""
		}
	}
	if (!args || typeof args !== "object") return ""
	const keys = DETAILS[tool?.name] ?? []
	let value = keys.map((k) => args[k]).find((v) => typeof v === "string" && v.trim())
	if (!value) value = Object.values(args).find((v) => typeof v === "string" && v.trim())
	if (!value) return ""
	const one = value.trim().replace(/\s+/g, " ")
	return one.length > 64 ? one.slice(0, 63) + "…" : one
}

/** **The seconds a turn took, as the strip says them** — `12s`, `1m 20s`,
 *  `1h 4m`. `0` for nothing: a turn with no length to tell says no number
 *  rather than a false one. */
export function spent_text(seconds) {
	const s = Math.max(0, Math.round(Number(seconds) || 0))
	if (!s) return ""
	if (s < 60) return `${s}s`
	const m = Math.floor(s / 60)
	if (m < 60) return s % 60 ? `${m}m ${s % 60}s` : `${m}m`
	const h = Math.floor(m / 60)
	return m % 60 ? `${h}h ${m % 60}m` : `${h}h`
}
