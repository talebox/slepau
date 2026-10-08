/**
 * A real utterance, offline of the browser: the module's own arithmetic
 * against the stage's own bytes. Scratch proof for the `/play/audio` room —
 * it imports `speech.js` itself, so what it measures is what the page sends.
 */
import {
	FRAME_BYTES,
	body_of,
	frames_of,
	ref_check,
	seconds_of,
	speech_url,
	sse_frame,
	sse_parse,
	wrap_wav,
} from "../../web/apps/play/speech.js"

const BASE = "http://tarak:4040"
const SAY = "The play page dials the Breeze stage directly, one field at a time."
const post = (body) =>
	fetch(speech_url(BASE), {
		method: "POST",
		headers: { "Content-Type": "application/json" },
		body: JSON.stringify(body),
	})

// (a) one wav body.
{
	const body = body_of({ input: SAY, voice: "S0", response_format: "wav" })
	console.log("wav request:", JSON.stringify(body))
	const res = await post(body)
	const bytes = new Uint8Array(await res.arrayBuffer())
	const header = ref_check(bytes)
	const audio = bytes.byteLength - 44
	console.log(
		`wav: ${res.status} ${res.headers.get("content-type")} · ${bytes.byteLength} bytes` +
			` · ${audio} audio bytes · ${frames_of(audio)} frames` +
			` · ${seconds_of(audio).toFixed(3)} s · header ${JSON.stringify(header)}`
	)
}

// (b) the sse stream, parsed by the module's own frame parser.
{
	const body = body_of({ input: SAY, voice: "S0", response_format: "pcm", stream_format: "sse" })
	console.log("sse request:", JSON.stringify(body))
	const res = await post(body)
	const reader = res.body.getReader()
	const decoder = new TextDecoder()
	let buffer = ""
	const pieces = []
	let done = null
	let last = 0
	for (;;) {
		const { value, done: ended } = await reader.read()
		if (ended) break
		buffer += decoder.decode(value, { stream: true })
		const parsed = sse_parse(buffer)
		buffer = parsed.rest
		for (const ev of parsed.events) {
			const frame = sse_frame(ev)
			if (frame.type === "speech.audio.delta") {
				pieces.push(frame.pcm)
				last = frame.pcm.byteLength
			} else if (frame.type === "speech.audio.done") done = frame
			else console.log("frame:", frame.type)
		}
	}
	const total = pieces.reduce((n, p) => n + p.byteLength, 0)
	const pcm = new Uint8Array(total)
	let off = 0
	for (const p of pieces) {
		pcm.set(p, off)
		off += p.byteLength
	}
	const wav = wrap_wav(pcm)
	console.log(
		`sse: ${res.status} ${res.headers.get("content-type")} · deltas ${pieces.length}` +
			` (last ${last} bytes) · ${total} bytes · ${frames_of(total)} frames` +
			` · ${seconds_of(total).toFixed(3)} s`
	)
	console.log(
		`done frame: ${JSON.stringify(done)} · samples/frame ${done?.samples ? done.samples / done.frames : "?"}` +
			` · assembled wav ${wav.byteLength} bytes, ${JSON.stringify(ref_check(wav))}`
	)
	console.log(
		`frame bytes: 1 frame = ${FRAME_BYTES} bytes, ${seconds_of(FRAME_BYTES).toFixed(3)} s`
	)
}
