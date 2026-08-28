/**
 * Assistant message assembly from stream events.
 *
 * Assistant `parts` preserve arrival order (text → tools → text …):
 *   { kind: "text" | "reasoning", text, full, segs }
 *   { kind: "tools", tools: [{id,name,arguments,result,done,preparing?,stopped?}] }
 * `content` still accumulates all text for history/copy.
 */

/** Append text to the last part if it has the same kind, else start a new part. */
function append_text(asst, kind, text, reveal) {
	let p = asst.parts[asst.parts.length - 1]
	if (!p || p.kind !== kind) {
		p = { kind, text: "", full: "", segs: [] }
		asst.parts.push(p)
	}
	p.full += text
	reveal(p)
}

/** Last part if it's a tools group, else a fresh one (keeps arrival order). */
function tools_part(asst) {
	let p = asst.parts[asst.parts.length - 1]
	if (!p || p.kind !== "tools") {
		p = { kind: "tools", tools: [] }
		asst.parts.push(p)
	}
	return p
}

/**
 * Drop "preparing" placeholder chips everywhere — not just the last part.
 * The [Using tools: …] announcement arrives mid-stream, so reasoning/text
 * deltas can interpose a part before tool_start; placeholders left in an
 * earlier tools part would otherwise spin forever.
 */
export function remove_preparing(asst) {
	for (const p of asst.parts) if (p.kind === "tools") p.tools = p.tools.filter((t) => !t.preparing)
	asst.parts = asst.parts.filter((p) => p.kind !== "tools" || p.tools.length)
}

export function all_tools(msg) {
	return (msg.parts || []).flatMap((p) => (p.kind === "tools" ? p.tools : []))
}

export function has_running_tool(msg) {
	return all_tools(msg).some((t) => !t.done && !t.stopped)
}

/**
 * Fold one SSE event into the assistant message.
 * `reveal` (lib/reveal.js) paces the display of appended text.
 */
export function handle_event(asst, { event, data }, reveal) {
	if (data === "[DONE]") return

	if (event === "tool_start") {
		try {
			const { calls } = JSON.parse(data)
			remove_preparing(asst)
			const part = tools_part(asst)
			for (const c of calls) part.tools.push({ ...c, result: null, done: false, _open: true })
		} catch {}
		return
	}

	if (event === "tool_result") {
		try {
			const r = JSON.parse(data)
			const tool = all_tools(asst).find((t) => t.id === r.id && !t.done)
			if (tool) {
				tool.result = r.result
				tool.done = true
				tool._open = false
			}
		} catch {}
		return
	}

	if (event === "tool_progress") {
		try {
			const r = JSON.parse(data)
			const tool = all_tools(asst).find((t) => t.id === r.id && !t.done)
			if (tool) {
				if (!tool.progress) tool.progress = []
				tool.progress.push(r.data)
			}
		} catch {}
		return
	}

	// Default: OpenAI stream chunk
	try {
		const chunk = JSON.parse(data)
		const delta = chunk.choices?.[0]?.delta
		if (!delta) return
		if (delta.content) {
			asst.content += delta.content
			append_text(asst, "text", delta.content, reveal)
		}
		if (delta.reasoning_content) {
			// The "[Using tools: …]" announcement is meant for generic OpenAI
			// clients; we turn it into placeholder chips instead of reasoning text.
			const using = /^\s*\[Using tools: ([^\]]*)\]\s*$/.exec(delta.reasoning_content)
			if (using) {
				const part = tools_part(asst)
				for (const name of using[1].split(",").map((s) => s.trim()).filter(Boolean))
					part.tools.push({ name, arguments: "", result: null, done: false, preparing: true })
			} else {
				append_text(asst, "reasoning", delta.reasoning_content, reveal)
			}
		}
	} catch {}
}
