/**
 * The live proof for `/play/audio`: every rule the room's own `speech.js`
 * builds, against the operator's real stage on `tarak:4040`. Imports the
 * room's module (not a copy), so the numbers below are the page's numbers.
 *
 *   node .mush/scratch/live.mjs
 *
 * It creates exactly one voice, named `play-test`, and tombstones it — no
 * other write touches the bank. Rerun-safe: if a `play-test*` id already
 * exists it is reused, never re-created.
 */
import * as S from "../../web/apps/play/speech.js"

const BASE = S.DEFAULT_BASE
const say = (...a) => console.log(...a)

async function body(url, opts) {
	const res = await fetch(url, opts)
	const buf = new Uint8Array(await res.arrayBuffer())
	return { status: res.status, ct: res.headers.get("content-type") || "", buf }
}
const json = (buf) => {
	try {
		return JSON.parse(new TextDecoder().decode(buf))
	} catch {
		return null
	}
}
const speech = (fields) =>
	body(S.speech_url(BASE), {
		method: "POST",
		headers: { "Content-Type": "application/json" },
		body: JSON.stringify(S.body_of(fields)),
	})

/** One streamed speech request: the deltas' total and the terminal frame. */
async function stream_speech(fields) {
	const res = await fetch(S.speech_url(BASE), {
		method: "POST",
		headers: { "Content-Type": "application/json" },
		body: JSON.stringify(S.body_of(fields)),
	})
	if (!res.ok) {
		const buf = new Uint8Array(await res.arrayBuffer())
		return { status: res.status, refusal: S.refusal_of(res.status, json(buf)) }
	}
	const reader = res.body.getReader()
	const dec = new TextDecoder()
	let tail = ""
	let bytes = 0
	let deltas = 0
	let done = null
	for (;;) {
		const { value, done: fin } = await reader.read()
		if (fin) break
		tail += dec.decode(value, { stream: true })
		const parsed = S.sse_parse(tail)
		tail = parsed.rest
		for (const ev of parsed.events) {
			const f = S.sse_frame(ev)
			if (f.type === "speech.audio.delta") {
				bytes += f.pcm.byteLength
				deltas++
			} else if (f.type === "speech.audio.done") done = f
			else if (f.type === "speech.audio.error") done = f
		}
	}
	return { status: res.status, bytes, deltas, done }
}

say("== the module's own numbers ==")
say("sample_rate", S.SAMPLE_RATE, "frame", S.FRAME_SAMPLES, "samples /", S.FRAME_BYTES, "bytes")
say("splice", S.SPLICE_SAMPLES, "samples =", S.SPLICE_BYTES, "bytes =", S.SPLICE_SECONDS, "s =", S.SPLICE_FRAMES, "frames")
say("aliases:", S.ALIAS_NAMES.map((a) => `${a}->${S.ALIASES[a]}`).join(" "))

say("\n== 1. the roster ==")
const roster = json((await body(S.roster_url(BASE))).buf)
const got = S.roster_of(roster)
const kinds = {}
for (const r of got.rows) kinds[r.kind] = (kinds[r.kind] || 0) + 1
say("from", got.from, "count", got.rows.length, "kinds", JSON.stringify(kinds))
const builtin = got.rows.find((r) => r.kind === "builtin")
say("a built-in row:", JSON.stringify({ id: builtin.id, name: builtin.name, kind: builtin.kind, source: builtin.source, frames: builtin.frames, duration_s: builtin.duration_s, peak_dbfs: builtin.peak_dbfs, rms_dbfs: builtin.rms_dbfs, created_at: builtin.created_at, deletable: builtin.deletable }))

say("\n== 2. speak with a built-in roster id:", builtin.id, "==")
{
	const r = await speech({ input: "Hello from the play page.", voice: builtin.id, response_format: "wav", chunk: true })
	const secs = S.seconds_of(Math.max(0, r.buf.byteLength - 44))
	say("status", r.status, r.ct, "bytes", r.buf.byteLength, "->", secs.toFixed(2), "s,", Math.round(S.frames_of(r.buf.byteLength - 44)), "frames")
}

say("\n== 3. speak with the alias nova ==")
say("speaker_of('nova') =", S.speaker_of("nova"))
{
	const r = await speech({ input: "Hello from the play page.", voice: "nova", response_format: "pcm" })
	say("status", r.status, r.ct, "bytes", r.buf.byteLength, "->", S.seconds_of(r.buf.byteLength).toFixed(2), "s")
}

say("\n== 4. a flac body ==")
{
	const r = await speech({ input: "Hello from the play page.", voice: "S0", response_format: "flac" })
	const magic = String.fromCharCode(...r.buf.subarray(0, 4))
	say("status", r.status, r.ct, "bytes", r.buf.byteLength, "magic", JSON.stringify(magic), magic === "fLaC" ? "(fLaC)" : "(NOT fLaC)")
}

say("\n== 5a. stream a long text, chunk: true ==")
const long = ("The morning sun climbs past the hills while the quick brown fox jumps over the lazy dog. " +
	"Later we walked along the river and talked about nothing much at all. ").repeat(12)
{
	const r = await stream_speech({ input: long, voice: "S0", response_format: "pcm", stream_format: "sse", chunk: true })
	const d = r.done
	say("chars", long.length, "status", r.status, "deltas", r.deltas, "pcm bytes", r.bytes)
	say("done:", JSON.stringify({ type: d?.type, frames: d?.frames, samples: d?.samples, chunks: d?.chunks, chunk_frames: d?.chunk_frames }))
	const splice = S.splice_from_wire(d.frames, d.samples)
	say("splice from the wire: samples - frames*1920 =", splice, "samples =", splice / S.SAMPLE_RATE, "s ; module says", S.splice_samples(d.chunks), "for", d.chunks, "chunks")
	// where each splice sits, in samples and in seconds, from the chunk frames
	let at = 0
	const marks = []
	d.chunk_frames.forEach((f, i) => {
		at += f * S.FRAME_SAMPLES
		if (i < d.chunk_frames.length - 1) {
			marks.push(`${at}..${at + S.SPLICE_SAMPLES} samples (${(at / S.SAMPLE_RATE).toFixed(3)}..${((at + S.SPLICE_SAMPLES) / S.SAMPLE_RATE).toFixed(3)} s)`)
			at += S.SPLICE_SAMPLES
		}
	})
	say("splice offsets:", marks.join("  |  "))
}

say("\n== 5b. the same wall with chunk: false ==")
{
	// The one-turn wall is the text encoder's row padding (2048 rows, ~8100
	// chars); 1908 chars chunks into 4 but 20000 is past what one turn holds.
	const wall = long.repeat(11)
	const r = await speech({ input: wall, voice: "S0", response_format: "wav", chunk: false })
	const ref = S.refusal_of(r.status, json(r.buf))
	say("chars", wall.length, "status", r.status, "code", JSON.stringify(ref.code))
	if (r.status === 200) say("it fit one turn after all:", r.buf.byteLength, "bytes")
	else {
		say("message:", ref.message)
		say("refusal_note:", S.refusal_note(ref.code))
	}
}

say("\n== 6. fetch a voice by id ==")
{
	const r = await body(S.voice_url(BASE, builtin.id))
	const p = json(r.buf)
	say("status", r.status, JSON.stringify({ id: p.id, name: p.name, kind: p.kind, source: p.source, frames: p.frames, duration_s: p.duration_s, peak_dbfs: p.peak_dbfs, rms_dbfs: p.rms_dbfs, seed: p.seed, deleted_at: p.deleted_at, language_code: p.language_code, tone: p.tone }))
}

say("\n== 7. an unknown id ==")
{
	const r = await body(S.voice_url(BASE, "no-such-voice-xyz"))
	const ref = S.refusal_of(r.status, json(r.buf))
	say("status", r.status, "code", JSON.stringify(ref.code))
	say("message starts:", ref.message.slice(0, 120))
	say("refusal_note:", S.refusal_note(ref.code))
}

say("\n== 8. delete a built-in: not a bug ==")
{
	const r = await body(S.voice_url(BASE, builtin.id), { method: "DELETE" })
	const ref = S.refusal_of(r.status, json(r.buf))
	say("status", r.status, "code", JSON.stringify(ref.code))
	say("message:", ref.message)
	say("refusal_note:", S.refusal_note(ref.code))
}

say("\n== 9. create one voice: play-test ==")
{
	// A 24 kHz mono 20-frame reference clip (a tone, 1.6 s), built with the
	// page's own WAV wrapper — the same rule a clone reference carries.
	const samples = 20 * S.FRAME_SAMPLES
	const pcm = new Uint8Array(samples * S.BYTES_PER_SAMPLE)
	const view = new DataView(pcm.buffer)
	for (let i = 0; i < samples; i++) view.setInt16(i * 2, Math.round(7000 * Math.sin((2 * Math.PI * 180 * i) / S.SAMPLE_RATE)), true)
	const wav = S.wrap_wav(pcm)
	say("reference:", wav.byteLength, "bytes,", S.ref_check(wav))
	const ref_audio = S.to_base64(wav)
	const ref_text = "The quick brown fox jumps over the lazy dog."

	const existing = json((await body(S.voice_url(BASE, "play-test"))).buf)
	if (existing && !existing.error) {
		say("a play-test id already exists; reusing it, not creating another:", existing.id, "deleted_at", existing.deleted_at)
	} else {
		const create = S.create_body({
			name: "play-test",
			ref_audio,
			ref_text,
			language_code: "en",
			gender: "female",
			age: "adult",
			accent: "neutral",
			tone: ["warm", "clear"],
			description: "the audio room's live proof voice",
		})
		const r = await body(S.roster_url(BASE), {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify(create),
		})
		const p = json(r.buf)
		say("POST status", r.status, JSON.stringify({ id: p.id, name: p.name, kind: p.kind, source: p.source, frames: p.frames, duration_s: p.duration_s, peak_dbfs: p.peak_dbfs, rms_dbfs: p.rms_dbfs, created_at: p.created_at }))

		say("-- it appears in the list:",
			(json((await body(S.roster_url(BASE))).buf).data || []).some((x) => x.id === p.id))

		const one = json((await body(S.voice_url(BASE, p.id))).buf)
		say("-- GET /{id}:", one.id, "kind", one.kind, "deleted_at", one.deleted_at)

		const del = await body(S.voice_url(BASE, p.id), { method: "DELETE" })
		say("-- DELETE:", del.status, JSON.stringify(json(del.buf)))

		say("-- gone from the list:",
			!(json((await body(S.roster_url(BASE))).buf).data || []).some((x) => x.id === p.id))

		const after = json((await body(S.voice_url(BASE, p.id))).buf)
		say("-- still answered by id:", after.id, "deleted_at", after.deleted_at)

		const sp = await speech({ input: "Hello again.", voice: p.id, response_format: "pcm" })
		const ref = S.refusal_of(sp.status, json(sp.buf))
		say("-- speaking it now:", sp.status, "code", JSON.stringify(ref.code))
		say("refusal_note:", S.refusal_note(ref.code))
		say("TOMBSTONE: a voice named play-test now sits in the bank.")
	}
}
