/**
 * Pixels: the box the tavla flows talk to — a deterministic,
 * OpenAI-shaped upstream, in-process and dependency-free.
 *
 * The tavla island is a chat: every state worth a picture (a pending turn,
 * a letter-revealed stream, a tool round, a long markdown answer, Stop's
 * partial save, an upstream that refuses) is a state *a model* puts it in.
 * [[slepau/tavla]] dials the box's **thinking row** at
 * `{url}/v1/chat/completions` (`proxy.rs`'s `dial_url`,
 * `process_upstream_stream`), so the lane can be its own upstream: this file
 * speaks that one door, and the script a turn gets is chosen by the words the
 * person typed. The row is a catalogue entry the box's own settings carry
 * (`common::models::ask`), written after the stack is up — `shoot.mjs`'s
 * `set_thinking_model`.
 *
 * **Deterministic on purpose.** A real model at `tarak:8079` answers with a
 * different paragraph every run, so "before" and "after" pictures stop being
 * comparable — the one thing a layout pass is for. Here every sentence is
 * this file's, every checkpoint is reachable by typing its word, and no run
 * waits on a GPU:
 *
 *   word       the script
 *   slow       holds ~7 s, then streams reasoning + answer (catch `pending`,
 *              and offer a drop under the running turn to catch the 409)
 *   stop       streams an answer for ~40 s (the Stop button's turn)
 *   long       a many-block markdown answer (headings, list, quote, code)
 *   tool       get_current_time as a tool round, then a second reasoning
 *              round and the answer — two rounds, one disclosure
 *   silent     a 200 with `[DONE]` and no content ("The model didn't answer.")
 *   boom       a 502 ("the upstream refused", the error surface)
 *   anything   a short reasoned answer
 *
 * The word is matched in the last `user` message (the prompt prefixes the
 * speaker, `docs/tavla.md` §0 — `anna: …` — so the word has to be in the
 * person's own text, not the prefix).
 *
 * Run by hand the same way the shoot does, against a stack:
 *
 *   node web/e2e/pixels/model.mjs --port 4517
 *   # then make it the box's thinking row under Models on that box: a
 *   # catalogue row named `stub` at http://127.0.0.1:4517, bound to Thinking
 *
 * `start_model()` is the in-process form `shoot.mjs` uses; the CLI is the
 * by-hand one, for poking a stack you raised yourself.
 */
import { createServer } from "node:http"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** One SSE frame. `choices: []` is legal and is how a final usage frame
 *  lands (`proxy.rs` reads only `choices[0].delta`, so an empty list is
 *  forwarded and read for nothing — which is exactly right). */
const sse = (value) => `data: ${JSON.stringify(value)}\n\n`
const delta = (d) => sse({ choices: [{ delta: d }] })

/** Split prose into frames small enough to look like a stream, big enough
 *  that a run does not spend its life in `setTimeout`. */
function frames(text, per = 6) {
	const words = String(text).split(/(?<=\s)/)
	const out = []
	for (let i = 0; i < words.length; i += per) out.push(words.slice(i, i + per).join(""))
	return out.filter(Boolean)
}

// ── the scripts ─────────────────────────────────────────────────────────

const SHORT_REASONING =
	"They're asking about the footbridge. I walked it last week — the iron one past the bakery. " +
	"Keep it to where it is and the one thing that surprises people: the lift."

const SHORT_ANSWER =
	"It's the iron footbridge two blocks past the bakery, the one with the white railings. " +
	"It lifts on the hour, so cross before ten to — after that you're waiting on the far bank " +
	"watching the boats go through."

const LONG_ANSWER = `## The bridge, properly

There are two ways over the canal and only one of them is the bridge you mean.

### The iron footbridge

It was cast in **1893** for the brewery, which is why the railings carry that
malt-house pattern, and it lifts on the hour for the barges. It is the only
crossing between the lock and the weir.

- the lift is *on the hour*, and takes about nine minutes
- bicycles and prams go up the west ramp, not the stair
- the lamp posts are original; three of the four still light

> If the horn sounds twice, the bridge is already lifting — you are not
> making it, and the far bank is where you will watch from.

The old survey has the span at 41.2 m, but that counts the abutments:

\`\`\`json
{
  "span_m": 38.6,
  "clearance_m": 2.4,
  "lift_minutes": 9,
  "year": 1893
}
\`\`\`

### The weir crossing

Ten minutes downstream, a flat concrete deck with a handrail. It never
lifts, it is ugly, and when the river is high the spray comes over the rail
in a way that ruins a coat. In a hurry, it is the one that works.

| crossing | goes up | minutes from the bakery |
| --- | --- | --- |
| iron footbridge | on the hour | 4 |
| weir deck | never | 14 |

So: before ten to, the iron one. After, the weir — unless the river is up,
in which case you wait with everybody else and complain about the brewery.

That is the whole of it. If you are carrying the bass amp, take the weir:
the west ramp is too narrow for two people and an amp, and the cyclists on
it have no patience left by the third corner. The bakery side entrance is
where the vans unload until eleven, so even the road route has its hour.`

const TOOL_REASONING_1 =
	"They asked the time. I don't hold a clock — get_current_time is the tool for that, " +
	"and the harbour is the one that matters to them."

const TOOL_REASONING_2 =
	"The tool says the harbour clock, so that is the answer. Give the time and the thing " +
	"that goes with it — the tide turn."

const TOOL_ANSWER =
	"It's 16:12 at the harbour. The tide turns at 17:40, so if you want the footbridge " +
	"before the evening boats, you have a little under an hour."

const STOP_ANSWER =
	"Right — the long way round. There are three things worth knowing about the crossing " +
	"and I'll take them in order.\n\n" +
	"The first is the schedule. The bridge lifts on the hour, every hour, and the lift is " +
	"nine minutes from horn to horn. The horn sounds twice: once when the barges are " +
	"under the lock gate and once when they are through it. If you hear it while you are " +
	"still on the bakery side, you have missed it.\n\n" +
	"The second is the ramps. The west ramp is the one for wheels — bicycles, prams, the " +
	"greengrocer's handcart — and it is narrow enough that a person walking down with a " +
	"pram and a person walking up with a bicycle have to negotiate. The east side is " +
	"stairs, sixty-one of them, and they are the faster way on foot if your knees agree.\n\n" +
	"The third is the wind. The span funnels it, and on a bad day the middle of the bridge " +
	"is a different weather from either bank. People lose hats there. The lamp posts are " +
	"original cast iron and three of the four still light, which is more than the weir " +
	"crossing can say, and about all the weir crossing has going for it is that it never " +
	"lifts. It is also ten minutes further downstream, and when the river is high the spray " +
	"comes over the handrail and ruins a coat, which is why nobody chooses it in a hurry " +
	"unless they are carrying something wide."

const REFUSAL = "the model is busy with another household right now"

/** Which script a request gets: the last `user` message's own words. */
export function script_for(body) {
	const msgs = Array.isArray(body?.messages) ? body.messages : []
	const said = msgs.filter((m) => m?.role === "user").at(-1)
	const text = typeof said?.content === "string" ? said.content : ""
	if (msgs.some((m) => m?.role === "tool")) return "tool2"
	if (/\bslow\b/i.test(text)) return "slow"
	if (/\bstop\b/i.test(text)) return "stop"
	if (/\blong\b/i.test(text)) return "long"
	if (/\btool\b/i.test(text)) return "tool"
	if (/\bsilent\b/i.test(text)) return "silent"
	if (/\bboom\b/i.test(text)) return "boom"
	return "short"
}

/** Write one script as SSE and end the response. `pace` is per-frame ms. */
async function stream(res, script, { pace = 24 } = {}) {
	const say = async (kind, text, { per = 6, hold = 0 } = {}) => {
		if (hold) await sleep(hold)
		for (const f of frames(text, per)) {
			if (res.writableEnded || res.destroyed) return
			res.write(delta({ [kind]: f }))
			if (pace) await sleep(pace)
		}
	}
	const tool = () =>
		res.write(
			sse({
				choices: [
					{
						delta: {
							tool_calls: [
								{
									index: 0,
									id: "call_clock",
									type: "function",
									function: {
										name: "get_current_time",
										arguments: '{"timezone_name":"Europe/Amsterdam"}',
									},
								},
							],
						},
					},
				],
			})
		)

	switch (script) {
		case "slow":
			// ~7 s of hold: long enough for a camera to catch the pending states,
			// for a walk to offer a drop under the running turn (the box refuses
			// it, 409, and the walk photographs the refusal) *and* for the same
			// walk to open the answer's line while the turn is still the box's —
			// the one picture that says a line open on the pending node is still
			// open on the saved one.
			await say("reasoning_content", SHORT_REASONING, { per: 8, hold: 7000 })
			await say("content", SHORT_ANSWER)
			break
		case "stop":
			await say("reasoning_content", "They want the long way round. Take it in three parts — schedule, ramps, wind.", { hold: 400 })
			await say("content", STOP_ANSWER, { per: 4, pace: 120 })
			break
		case "long":
			await say("reasoning_content", "They want the whole of it. Use the real material — the date, the lift, the weir — and keep the ending practical.", { per: 10, hold: 500 })
			await say("content", LONG_ANSWER, { per: 5, pace: 18 })
			break
		case "tool":
			await say("reasoning_content", TOOL_REASONING_1, { hold: 300 })
			tool()
			break
		case "tool2":
			await say("reasoning_content", TOOL_REASONING_2, { hold: 300 })
			await say("content", TOOL_ANSWER)
			break
		case "silent":
			// A well-formed stream with nothing in it: the honest "the model
			// didn't answer" (proxy.rs, `StreamOutcome::Content` with no words).
			break
		default:
			await say("reasoning_content", SHORT_REASONING, { hold: 350 })
			await say("content", SHORT_ANSWER)
			break
	}
	if (res.writableEnded || res.destroyed) return
	// The upstream's own count of the prompt, on the frame that has no choices.
	res.write(sse({ choices: [], usage: { prompt_tokens: 42, completion_tokens: 60 } }))
	res.write("data: [DONE]\n\n")
	res.end()
}

// ── the server ──────────────────────────────────────────────────────────

/**
 * Start the upstream on `port` (0 = whatever is free) and answer with
 * `{url, requests, close}`. `requests` is the evidence: every body the box
 * sent, so a run's pictures can say what prompt they came from.
 */
export function start_model({ port = 0, log = null, pace = 24 } = {}) {
	const requests = []
	const server = createServer((req, res) => {
		const chunks = []
		req.on("data", (c) => chunks.push(c))
		req.on("end", async () => {
			const raw = Buffer.concat(chunks).toString("utf8")
			if (req.method === "GET" && req.url?.startsWith("/v1/models")) {
				res.writeHead(200, { "content-type": "application/json" })
				res.end(JSON.stringify({ object: "list", data: [{ id: "pixels-stub", object: "model" }] }))
				return
			}
			let body = null
			try {
				body = JSON.parse(raw)
			} catch {}
			const script = script_for(body)
			requests.push({ script, model: body?.model ?? null, body })
			log?.(`[model] ${script}`)
			if (script === "boom") {
				res.writeHead(502, { "content-type": "application/json" })
				res.end(JSON.stringify({ error: { message: REFUSAL, type: "upstream_error" } }))
				return
			}
			res.writeHead(200, {
				"content-type": "text/event-stream",
				"cache-control": "no-cache",
				connection: "keep-alive",
			})
			await stream(res, script, { pace })
		})
	})
	return new Promise((resolve, reject) => {
		server.on("error", reject)
		server.listen(port, "127.0.0.1", () => {
			const at = server.address()
			resolve({
				url: `http://127.0.0.1:${at.port}`,
				requests,
				close: () => new Promise((done) => server.close(done)),
			})
		})
	})
}

// ── by hand ─────────────────────────────────────────────────────────────
// `node web/e2e/pixels/model.mjs --port 4517`

if (import.meta.url === `file://${process.argv[1]}`) {
	const args = {}
	for (let i = 2; i < process.argv.length; i += 2)
		args[process.argv[i].replace(/^--/, "")] = process.argv[i + 1]
	const model = await start_model({
		port: Number(args.port ?? 4517),
		log: console.log,
	})
	console.log(
		`[model] listening at ${model.url} — bind it under Models: ` +
			`models.catalogue [{name: "stub", url: "${model.url}", caps: ["text>text"]}], models.thinking = "stub"`
	)
}
