/**
 * Message-part helpers for the log.
 *
 * `parts` come render-ready off the box — the transcript view composes
 * them, saved and pending alike (docs/tavla_sync.md), preserving arrival
 * order (thinking → text → tools → text …):
 *   { kind: "text" | "reasoning", text }
 *   { kind: "tools", tools: [{id,name,arguments,result,done,stopped?,progress?}] }
 */

export function all_tools(msg) {
	return (msg.parts || []).flatMap((p) => (p.kind === "tools" ? p.tools : []))
}

export function has_running_tool(msg) {
	return all_tools(msg).some((t) => !t.done && !t.stopped)
}
