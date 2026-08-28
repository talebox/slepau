/**
 * Parses an SSE byte stream into { event, data } objects.
 */
export async function* sse_events(body) {
	const reader = body.getReader()
	const decoder = new TextDecoder()
	let buffer = ""

	try {
		while (true) {
			const { done, value } = await reader.read()
			if (done) break
			buffer += decoder.decode(value, { stream: true })

			let idx
			while ((idx = buffer.indexOf("\n\n")) !== -1) {
				const raw = buffer.slice(0, idx)
				buffer = buffer.slice(idx + 2)

				let event = "message"
				const data_lines = []
				for (const line of raw.split("\n")) {
					if (line.startsWith("event:")) event = line.slice(6).trim()
					else if (line.startsWith("data:")) data_lines.push(line.slice(5).trimStart())
				}
				if (data_lines.length) yield { event, data: data_lines.join("\n") }
			}
		}
	} finally {
		reader.releaseLock()
	}
}
