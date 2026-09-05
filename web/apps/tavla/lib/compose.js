/**
 * What the log shows for one conversation: the box's view, then what only
 * this page knows yet.
 *
 * Pure, so it can be tested without a socket. Inputs:
 *   view      — the `conversations/<id>` view's messages (or null before the
 *               first one arrives), each `{ role, content, node, parts? }`
 *   pending   — user messages this page sent that the view may not hold yet:
 *               the first is in flight, the rest are queued behind the turn
 *   live      — the assistant message being streamed here, or null
 *   local     — `{ node: { parts, stopped } }`, what this device saw the
 *               model think, by the answer's node key
 *
 * The in-flight message is dropped once the view carries it (same content,
 * last user message), so it never shows twice. Queued messages follow the
 * live answer, the way they'll be answered.
 */
export function compose({ view, pending = [], live = null, local = {} }) {
	const out = (view || []).map((m) => with_local(m, local))
	const last_user = [...out].reverse().find((m) => m.role === "user")
	const [inflight, ...queued] = pending
	if (inflight && !(last_user && last_user.content === inflight.content && !inflight.queued)) {
		out.push(inflight)
	} else if (inflight?.queued) {
		queued.unshift(inflight)
	}
	if (live) out.push(live)
	for (const q of queued) out.push(q)
	return out
}

/** The view's answer, with the thinking this device kept for it. */
function with_local(m, local) {
	if (m.role !== "assistant" || !m.node) return m
	const mine = local[m.node]
	if (!mine) return m
	return { ...m, parts: mine.parts || m.parts, stopped: mine.stopped || undefined }
}

/** True when a running turn's live copy can be let go: the view has caught
 *  up and no longer says the conversation is answering. */
export function settled(view, live) {
	return !!live && live.ended && !!view && !view.running
}
