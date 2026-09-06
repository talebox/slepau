/**
 * What the log shows for one conversation: the box's view, then what only
 * this page knows yet.
 *
 * Pure, so it can be tested without a socket. Inputs:
 *   view      — the `conversations/<id>` view's messages (or null before the
 *               first one arrives), each `{ role, content, node, parts? }`
 *   pending   — user messages this page sent that the view may not hold yet:
 *               the first is in flight, the rest are queued behind the turn.
 *               Each `{ role, content, key, node }`: `key` is its local key,
 *               `node` the key the box gave it — null until the POST replied.
 *   live      — the assistant message being streamed here, or null
 *   local     — `{ node: { parts, stopped } }`, what this device saw the
 *               model think, by the answer's node key
 *
 * The in-flight message is dropped once the view carries it, and "carries
 * it" is by node: the box named the message in its reply to the POST, and
 * the view holds a message with that node. Text never decides — asking "hi"
 * twice is two messages. Queued messages follow the live answer, the way
 * they'll be answered.
 */
export function compose({ view, pending = [], live = null, local = {} }) {
	const out = (view || []).map((m) => with_local(m, local))
	const [inflight, ...queued] = pending
	if (inflight?.queued) {
		queued.unshift(inflight)
	} else if (inflight && !carried(out, inflight)) {
		out.push(inflight)
	}
	if (live) out.push(live)
	for (const q of queued) out.push(q)
	return out
}

/** True once the view holds the sent message: the box has named it, and a
 *  message with that node is in the view. */
function carried(view, msg) {
	return !!msg.node && view.some((m) => m.node === msg.node)
}

/** The view's answer, with the thinking this device kept for it. */
function with_local(m, local) {
	if (m.role !== "assistant" || !m.node) return m
	const mine = local[m.node]
	if (!mine) return m
	return { ...m, parts: mine.parts || m.parts, stopped: mine.stopped || undefined }
}

/**
 * True when a running turn's live copy can be let go: the view no longer
 * says the conversation is answering, and its `seq` is past the save that
 * started the turn (`start_seq`, from the POST's reply or the view the turn
 * was picked up from). A copy that doesn't know its turn's seq yet can't
 * settle — an older "not running" must not let it go early.
 *
 * Or the view already holds the answer itself (the node `turn_end` named):
 * another device can start the next turn before this page sees the save
 * that ended the last one, and that view says `running` again.
 */
export function settled(view, live) {
	if (!live || !view) return false
	const past =
		typeof live.start_seq === "number" &&
		typeof view.seq === "number" &&
		view.seq > live.start_seq
	if (!view.running && past) return true
	const node = live.asst?.node
	return !!node && (view.messages || []).some((m) => m.node === node)
}
