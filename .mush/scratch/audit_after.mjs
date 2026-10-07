/**
 * AUDIT HARNESS — the streaming road, driven through the real modules.
 *
 * Feeds the real `lib/reveal.js` and `lib/markdown.js` a state sequence built
 * from a real answer's bytes (the last message of
 * `.tmp/dev/tavla/conversations/rubend/tovur_linot.md`, the turn the owner
 * watched on 2026-10-07) and asserts the invariants the code claims:
 *
 *   A. at every frame, the drawn text is a prefix of the last state received;
 *   B. while states extend one another, the drawn text never rewinds;
 *   C. the final frame equals the last state exactly;
 *   D. for every prefix, the incremental lex (blocks reused from the previous
 *      prefix) is byte-identical to a whole lex of that prefix — same keys,
 *      same raws, same html (this is the "stale block" check);
 *   E. the blocks a prefix lexes to, concatenated with the `space` tokens,
 *      reconstruct the prefix exactly (no character lost in the lex);
 *   F. the same, when the reveal is fed what `AssistantMessage.svelte` feeds it
 *      — the code text while a fence is open, the whole part text otherwise.
 *
 * And, for the box's own side, it contrasts the *pending* fold
 * (`slepau/tavla/src/turns.rs::PendingState::push_text`, transcribed) against
 * the *saved* fold (`conversation/view.rs::fold_span`, transcribed): a
 * whitespace-only delta is dropped from the pending and kept by the save.
 *
 * Run: node web/apps/tavla/audit_stream.mjs
 */
import { readFileSync } from "node:fs"

import { create_reveal } from "../../web/apps/tavla/lib/reveal.js"
import { lex_blocks, render_md_blocks, tail_code } from "../../web/apps/tavla/lib/markdown.js"

const CONV = "/home/rubend/p/talebox/.tmp/dev/tavla/conversations/rubend/tovur_linot.md"

function real_answer() {
	const lines = readFileSync(CONV, "utf8").split("\n")
	const line = lines[45]
	const text = line.slice(line.indexOf("]: ") + 3).replace(/\\n/g, "\n")
	if (text.length < 3000) throw new Error("the answer did not come through")
	return text
}

const TEXT = real_answer()
const say = (...a) => console.log(...a)
let failures = 0
const fail = (title, ...a) => {
	failures++
	say(`\n✗ ${title}`)
	for (const x of a) say("   ", x)
}

// **The transcription is only worth anything if it is the code** (the
// harness's own weakness: a fold transcribed by hand drifts). Read the
// guard out of the real `push_text` and check it is the fixed line.
const GUARD =
	"if !has_words(text) && !matches!(self.msg.parts.last(), Some(Part::Text { .. })) {"
{
	const src = readFileSync("slepau/tavla/src/turns.rs", "utf8")
	if (!src.includes(GUARD))
		throw new Error(`turns.rs::push_text no longer carries the fixed guard:\n  ${GUARD}`)
	say(`✓ turns.rs::push_text carries the fixed guard`)
}

// ── A/B/C: the reveal over a realistic delta stream ────────────────────
// The box pings ~4/s (PING_EVERY = 250 ms, turns.rs:59). A state carries the
// whole part text so far; model deltas arrive in 1–4 character chunks.
function deltas(text, seed = 1) {
	const out = []
	let r = seed
	for (let i = 0; i < text.length; ) {
		r = (r * 1103515245 + 12345) & 0x7fffffff
		const n = 1 + (r % 4)
		i = Math.min(text.length, i + n)
		out.push(text.slice(0, i))
	}
	return out
}

function check_reveal(name, states, times, feed_of = (s) => s) {
	const r = create_reveal()
	let last = 0
	let last_state = ""
	let prev_fed = ""
	for (let i = 0; i < states.length; i++) {
		const fed = feed_of(states[i])
		// A feed that does not extend the last one is a snap (a new part, a
		// replaced state) — a rewind there is the reveal's own rule, not a bug.
		const extends_prev = i > 0 && fed.startsWith(prev_fed)
		if (!extends_prev) last = 0
		r.feed(fed, times[i])
		last_state = fed
		prev_fed = fed
		const until = times[i + 1] ?? times[i] + 2000
		for (let now = times[i]; now <= until; now += 16) {
			const shown = r.shown(now)
			if (!fed.startsWith(shown))
				fail(`${name}: drawn is not a prefix of the fed state`, `at ${now}`, JSON.stringify(shown.slice(-40)))
			if (shown.length < last) fail(`${name}: drew back`, `${last} -> ${shown.length} at ${now}`)
			last = shown.length
		}
	}
	// C: the last frame is exactly the last state.
	const end = r.shown(times.at(-1) + 5000)
	if (end !== last_state) fail(`${name}: the last frame is not the last state`, `${end.length} vs ${last_state.length}`)
	else say(`✓ ${name}: ${states.length} states, prefix+monotone, final frame exact (${end.length} chars)`)
}

// Steady 250 ms cadence.
{
	const states = deltas(TEXT)
	check_reveal("reveal, 250 ms cadence", states, states.map((_, i) => i * 250))
}
// Jittered cadence (RTT noise), plus the box's fast first ping.
{
	const states = deltas(TEXT, 7)
	const times = []
	let t = 0
	let r = 3
	for (let i = 0; i < states.length; i++) {
		r = (r * 48271) % 2147483647
		t += 180 + (r % 180)
		times.push(t)
	}
	check_reveal("reveal, jittered cadence", states, times)
}
// Two states in one tick (burst): same `now` twice.
{
	const states = deltas(TEXT, 11)
	check_reveal("reveal, paired states (2 per tick)", states, states.map((_, i) => Math.floor(i / 2) * 250))
}
// A long silence (a tool running), then growth resumes.
{
	const states = deltas(TEXT, 13)
	check_reveal("reveal, a silence then growth", states, states.map((_, i) => (i < 5 ? i * 250 : 10250 + (i - 5) * 250)))
}
// States arriving faster than the cadence floor: the sweep may never finish
// before the next state — the reveal must still catch up on the last.
{
	const states = deltas(TEXT, 19)
	check_reveal("reveal, states every 20 ms (below the floor)", states, states.map((_, i) => i * 20))
}

// ── F: what AssistantMessage.svelte actually feeds the reveal ──────────
// `reveal.feed(fence ? fence.text : live.text, now)` (AssistantMessage.svelte).
{
	const states = deltas(TEXT, 17)
	check_reveal("reveal, AssistantMessage's own feed (fence → code)", states, states.map((_, i) => i * 250), (s) => {
		const f = tail_code(s)
		return f ? f.text : s
	})
}

// ── D/E: the incremental lex vs a whole lex, on every prefix ───────────
{
	const full = TEXT
	let steps = 0
	let diverged = 0
	for (const step of [1, 3, 5]) {
		let prev = null
		for (let at = 0; at <= full.length; at += step) {
			const text = full.slice(0, at)
			const inc = lex_blocks(text, prev)
			const whole = lex_blocks(text)
			steps++
			const same =
				JSON.stringify(inc.tokens.map((t) => [t.type, t.raw])) ===
					JSON.stringify(whole.tokens.map((t) => [t.type, t.raw])) &&
				JSON.stringify(inc.blocks.map((b) => [b.key, b.raw, b.html])) ===
					JSON.stringify(whole.blocks.map((b) => [b.key, b.raw, b.html]))
			if (!same) {
				diverged++
				if (diverged <= 3)
					fail(
						`incremental lex ≠ whole lex (step ${step}, at ${at})`,
						`prefix tail: ${JSON.stringify(text.slice(-60))}`,
						`inc : ${JSON.stringify(inc.blocks.map((b) => b.key + ":" + b.raw.slice(0, 30)))}`,
						`whole: ${JSON.stringify(whole.blocks.map((b) => b.key + ":" + b.raw.slice(0, 30)))}`
					)
			}
			// E: raws reconstruct the text; every non-space token has a block.
			let off = 0
			for (const t of inc.tokens) {
				const b = inc.blocks.find((x) => x.key === off)
				if (t.type !== "space" && (!b || b.raw !== t.raw))
					fail(`block missing/mismatched at ${off} (step ${step}, at ${at})`)
				off += t.raw.length
			}
			if (off !== text.length) fail(`raws do not add up (step ${step}, at ${at}): ${off} vs ${text.length}`)
			prev = inc
		}
	}
	if (!diverged) say(`✓ incremental lex == whole lex on the real answer: ${steps} prefixes, steps 1/3/5`)
}

// ── D via the real public entry (render_md_blocks' cache) ──────────────
{
	let bad = 0
	for (let at = 0; at <= TEXT.length; at += 2) {
		const text = TEXT.slice(0, at)
		const blocks = render_md_blocks({ text })
		const whole = lex_blocks(text).blocks
		if (JSON.stringify(blocks.map((b) => [b.key, b.html])) !== JSON.stringify(whole.map((b) => [b.key, b.html]))) {
			bad++
			if (bad <= 3) fail(`render_md_blocks stale at ${at}`, JSON.stringify(text.slice(-40)))
		}
	}
	if (!bad) say(`✓ render_md_blocks: ${Math.ceil(TEXT.length / 2)} growing frames, no stale block`)
}

// ── What the reveal draws, through the blocks, frame by frame ──────────
{
	const r = create_reveal()
	const states = deltas(TEXT, 23)
	let lost = 0
	for (let i = 0; i < states.length; i++) {
		r.feed(states[i], i * 250)
		for (let now = i * 250; now <= (states[i + 1] ? (i + 1) * 250 : i * 250 + 2000); now += 16) {
			const shown = r.shown(now)
			let off = 0
			for (const t of lex_blocks(shown).tokens) off += t.raw.length
			if (off !== shown.length) {
				lost++
				if (lost <= 3) fail(`frame ${now}: blocks do not cover the drawn prefix`, off, shown.length)
			}
			if (!states[i].startsWith(shown)) fail(`frame ${now}: drawn beyond the state`, JSON.stringify(shown.slice(-30)))
		}
	}
	if (!lost) say("✓ every mid-sweep frame's blocks cover the drawn prefix exactly")
}

// ══ THE BOX'S OWN SIDE ════════════════════════════════════════════════
// Faithful transcriptions of the two folds. The pending one is
// `slepau/tavla/src/turns.rs:96-110` (the `if !has_words(text) { return; }`
// at 101 is the whole of it); the saved one is
// `slepau/tavla/src/conversation/view.rs:631-639`, which a save reaches
// through `proxy.rs:2172` (`content_accum.push_str(content)` — every byte).
const has_words = (t) => t.trim().length > 0

function push_text_pending(msg, text) {
	// turns.rs:96-110, verbatim in shape.
	if (!has_words(text)) return
	msg.content += text
	const last = msg.parts.at(-1)
	if (last && last.kind === "text") last.text += text
	else msg.parts.push({ kind: "text", text })
}

function push_text_proposed(msg, text) {
	// What the doc comment at turns.rs:97-100 actually promises: a blank chunk
	// opens no part — but it is still what she said.
	const last = msg.parts.at(-1)
	if (!has_words(text) && !(last && last.kind === "text")) return
	msg.content += text
	if (last && last.kind === "text") last.text += text
	else msg.parts.push({ kind: "text", text })
}

/** A tokenizer-ish stream: every run of newlines arrives as its own delta
 *  (a `Ċ`/`\n` BPE token — the same standalone `"\n\n"` the box's own test
 *  feeds at turns.rs:670 and the frontend comment at AssistantMessage.svelte
 *  names). The author's own observation is the evidence for this shape. */
function newline_split_deltas(text) {
	const out = []
	const re = /\n+/g
	let at = 0
	for (let m; (m = re.exec(text)); ) {
		if (m.index > at) out.push(text.slice(at, m.index))
		out.push(m[0])
		at = m.index + m[0].length
	}
	if (at < text.length) out.push(text.slice(at))
	return out
}

function fold(name, push, stream) {
	const msg = { content: "", parts: [] }
	for (const d of stream) {
		push(msg, d)
	}
	// The client draws the *text parts*; the saved view is one text part of the
	// node's whole content.
	const drawn = msg.parts.filter((p) => p.kind === "text").map((p) => p.text).join("")
	return { name, content: msg.content, drawn, parts: msg.parts }
}

/** The saved fold: one node = the whole answer = one text part, byte for byte. */
const saved = TEXT

{
	say("\n── The box's pending fold vs the saved fold ──")
	const stream = newline_split_deltas(TEXT)
	say(`   the answer: ${TEXT.length} chars, ${(TEXT.match(/\n\n/g) || []).length} paragraph breaks, ${stream.length} deltas (a newline run is its own delta)`)
	const cur = fold("pending (HEAD)", push_text_pending, stream)
	const fix = fold("pending (proposed)", push_text_proposed, stream)
	const lost = saved.length - cur.drawn.length
	say(`   pending as shipped: ${cur.drawn.length} chars drawn — ${lost} bytes of the answer never reach the screen`)
	say(`   pending, proposed fix: ${fix.drawn.length} chars drawn — ${saved.length - fix.drawn.length} lost`)
	say(`   saved view: ${saved.length} chars`)
	// The two sides of the symptom: the save has the text, the pending does not.
	if (cur.drawn !== saved) {
		const parts = cur.drawn.split("")
		let i = 0
		while (i < saved.length && saved[i] === cur.drawn[i]) i++
		fail(
			"the pending text is not the saved text",
			`first difference at byte ${i}:`,
			`  saved  : ${JSON.stringify(saved.slice(Math.max(0, i - 40), i + 40))}`,
			`  pending: ${JSON.stringify(cur.drawn.slice(Math.max(0, i - 40), i + 40))}`,
			`the dropped bytes are whitespace: ${JSON.stringify(
				[...saved].filter((c, k) => k >= i && k < i + 20 && c === "\n").length ? "yes" : "check"
			)}`
		)
	}
	if (fix.drawn === saved) say("✓ the proposed fix's drawn text == the saved text, byte for byte")
	else fail("the proposed fix still diverges from the save")

	// What the client draws: the same markdown module, over each text.
	const drawn_blocks = render_md_blocks({ text: cur.drawn })
	// **The fix's own shape**: the drawn text through the app's renderer, against
	// the save's — the number the owner sees (2026-10-07: 24 blocks, not 1).
	const fix_blocks = render_md_blocks({ text: fix.drawn })
	const saved_blocks = render_md_blocks({ text: saved })
	say(`   markdown blocks: pending draws ${drawn_blocks.length}, the fix draws ${fix_blocks.length}, the save ${saved_blocks.length}`)
	say(`   the save's first blocks: ${JSON.stringify(saved_blocks.slice(0, 2).map((b) => b.html.slice(0, 48)))}`)
	say(`   pending's first blocks: ${JSON.stringify(drawn_blocks.slice(0, 2).map((b) => b.html.slice(0, 48)))}`)
	if (fix_blocks.length !== saved_blocks.length)
		fail(
			"the fix's drawn markdown is not the shape of the save",
			`drawn ${fix_blocks.length} blocks vs saved ${saved_blocks.length}`
		)
	else say(`✓ the fix's drawn markdown is the save's shape: ${fix_blocks.length} blocks`)
}

say(`\n${failures ? `FAILURES: ${failures}` : "all invariants held"}`)
process.exit(failures ? 1 : 0)
