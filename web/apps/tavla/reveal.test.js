import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync, readdirSync } from "node:fs"

import { create_reveal } from "./lib/reveal.js"

/** Feed `states` ([time, text]…) and sample every `step` ms in between,
 *  handing each sample to `check(shown, received, now)`. */
function play(reveal, states, check, step = 16) {
	for (let i = 0; i < states.length; i++) {
		const [at, text] = states[i]
		reveal.feed(text, at)
		const until = states[i + 1]?.[0] ?? at + 2000
		for (let now = at; now < until; now += step) check(reveal.shown(now), text, now)
	}
}

const lorem = "The quick brown fox jumps over the lazy dog, again and again, "
const grow = (n) => lorem.repeat(8).slice(0, n)

// ── The invariant: never a character the box hasn't sent ──────────────
test("the first state a message is seen in shows whole — it's the state, not a transition", () => {
	const r = create_reveal()
	r.feed("hello there", 1000)
	assert.equal(r.shown(1000), "hello there")
	assert.ok(r.settled(1000))
})

test("a grown state reveals its tail, and what shows is always a prefix of what was received", () => {
	const r = create_reveal()
	const states = [
		[0, grow(20)],
		[250, grow(70)],
		[500, grow(90)],
		[750, grow(180)],
	]
	let prev_len = 0
	let mid_sweep = 0
	play(r, states, (shown, received, now) => {
		assert.ok(received.startsWith(shown), `at ${now}: "${shown}" is not a prefix of the received text`)
		assert.ok(shown.length <= received.length)
		// No rewind: the reveal only ever moves forward.
		assert.ok(shown.length >= prev_len, `at ${now}: went back from ${prev_len} to ${shown.length}`)
		prev_len = shown.length
		if (shown.length < received.length) mid_sweep++
	})
	// It did animate — most samples were mid-sweep, not snaps.
	assert.ok(mid_sweep > 20, `only ${mid_sweep} samples were mid-sweep`)
})

test("the sweep finishes just before the next state is due, and waits there", () => {
	const r = create_reveal()
	r.feed(grow(10), 0)
	r.feed(grow(60), 250)
	r.feed(grow(110), 500)
	// Steady 250 ms cadence: mid-way through the interval the tail is
	// still coming…
	const half = r.shown(625)
	assert.ok(half.length > 60 && half.length < 110, `mid-sweep length ${half.length}`)
	// …and it has all landed a beat before 750, when the next state is due.
	assert.equal(r.shown(740), grow(110))
	assert.ok(r.settled(740))
	// A late state: nothing more to show, nothing overshoots.
	assert.equal(r.shown(2000), grow(110))
})

// ── The cadence is measured, not assumed ──────────────────────────────
test("a faster box makes a faster reveal — the cadence is measured from the states", () => {
	const r = create_reveal()
	let t = 0
	for (let n = 10; n <= 60; n += 10, t += 100) r.feed(grow(n), t)
	// Ticks every 100 ms: the last sweep (from t=500) is over by 595.
	assert.ok(Math.abs(r.cadence() - 100) < 1, `cadence ${r.cadence()}`)
	assert.equal(r.shown(595), grow(60))
	// And a slower one keeps revealing past that point.
	const slow = create_reveal()
	t = 0
	for (let n = 10; n <= 60; n += 10, t += 500) slow.feed(grow(n), t)
	assert.ok(Math.abs(slow.cadence() - 500) < 1, `cadence ${slow.cadence()}`)
	assert.ok(slow.shown(2500 + 200).length < 60)
	assert.equal(slow.shown(2500 + 460), grow(60))
})

test("a silence is not a cadence: after a long gap the reveal still doesn't crawl", () => {
	const r = create_reveal({ ceil: 1000 })
	r.feed(grow(10), 0)
	r.feed(grow(20), 250)
	// A tool ran for ten seconds; the text then grows again.
	r.feed(grow(40), 10250)
	assert.ok(r.cadence() <= 1000, `cadence ${r.cadence()}`)
	assert.equal(r.shown(10250 + 1000), grow(40))
})

// ── The snap: the final state, whole, at once ─────────────────────────
test("a snap mid-sweep shows the whole value at once — the saved view replaced the live message", () => {
	const r = create_reveal()
	r.feed(grow(10), 0)
	r.feed(grow(100), 250)
	assert.ok(r.shown(300).length < 100)
	r.snap(grow(100))
	assert.equal(r.shown(300), grow(100))
	assert.ok(r.settled(300))
})

test("a state that doesn't extend the last one shows whole — nothing is revealed that isn't a tail", () => {
	const r = create_reveal()
	r.feed("abc def", 0)
	r.feed("abc def ghi", 250)
	// Replaced (a stop trimmed it, say): no sweep to run from.
	assert.equal(r.feed("xyz", 500), false)
	assert.equal(r.shown(500), "xyz")
})

test("a burst of states re-plans from where the reveal is — no rewind, no skip", () => {
	const r = create_reveal()
	r.feed(grow(10), 0)
	r.feed(grow(60), 250)
	const before = r.shown(300).length
	// The next state comes early, mid-sweep.
	r.feed(grow(100), 300)
	const after = r.shown(300).length
	assert.equal(after, before)
	assert.ok(r.shown(316).length >= after)
	assert.equal(r.shown(300 + 250), grow(100))
})

test("a surrogate pair is never split by the sweep", () => {
	const r = create_reveal()
	const text = "look 😀😀😀😀😀😀😀😀😀😀 at these 🎉🎉🎉🎉🎉🎉🎉🎉 emoji 🚀"
	r.feed("look ", 0)
	r.feed(text, 250)
	for (let now = 250; now < 600; now += 3) {
		const s = r.shown(now)
		const c = s.charCodeAt(s.length - 1)
		assert.ok(!(c >= 0xd800 && c <= 0xdbff), `at ${now}: ends on a lone high surrogate`)
		assert.ok(text.startsWith(s))
	}
	assert.equal(r.shown(600), text)
})

test("the same state twice is not a tick — the cadence and the sweep stand", () => {
	const r = create_reveal()
	r.feed(grow(10), 0)
	r.feed(grow(60), 250)
	const c = r.cadence()
	const len = r.shown(300).length
	// The view refetched with nothing new (a ping for a title, say).
	r.feed(grow(60), 300)
	assert.equal(r.cadence(), c)
	assert.equal(r.shown(300).length, len)
})

// ── The wire's text part is the words, once ───────────────────────────
/** The sweep is driven from the *live part's own* `text` — the last part while
 *  a turn runs (`AssistantMessage.svelte`) — and **no text part anywhere in the
 *  app carries a second copy**: a part used to spell its words again in `full`,
 *  beside a `segs` list nothing read (`view::Part::Text`), and the box now sends
 *  `{"kind":"text","text":"…"}` streaming or settled. */
test("the reveal reads the part's `text`, and no part field `full` or `segs` survives", () => {
	const app = new URL(".", import.meta.url)
	const assistant = readFileSync(new URL("AssistantMessage.svelte", app), "utf8")
	assert.match(
		assistant,
		/\$:\s*live\s*=\s*msg\.pending && parts\.length \? parts\[parts\.length - 1\] : null/,
		"the live part is the last one, message-shaped like the saved view"
	)
	assert.match(assistant, /live\.kind === "text"/, "…and only her words are swept")
	assert.match(
		assistant,
		/reveal\.feed\(fence \? fence\.text : live\.text \|\| ""/,
		"the sweep is fed the part's own text"
	)

	// Nothing in the app — a component, a lib or a cell — names the two dead
	// fields: a part is `{kind, text}` and nothing else. This asks for a *key or
	// an access*, never for the word: the app's prose may still say "full
	// width", and this file's own rule text is written to name no field either.
	const names_a_field = /(^|[^\w.$-])(full|segs)\s*[:,]|\.(full|segs)\b/
	const sources = []
	for (const dir of ["", "lib/", "store/"]) {
		for (const name of readdirSync(new URL(dir, app))) {
			if (/\.(svelte|js)$/.test(name)) sources.push(dir + name)
		}
	}
	assert.ok(sources.length > 50, `the walk found the app: ${sources.length} files`)
	for (const name of sources) {
		assert.doesNotMatch(
			readFileSync(new URL(name, app), "utf8"),
			names_a_field,
			`${name} names a part field the wire no longer has`
		)
	}
})
