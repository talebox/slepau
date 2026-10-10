import { test } from "node:test"
import assert from "node:assert/strict"
import {
	ANCHOR_HUE,
	ANCHOR_KEYS,
	MAX_COLOUR_WORDS,
	MIXED_CSS,
	anchor_css,
	ask_colours,
	folder_tone,
	name_hue,
	person_css,
	person_hues,
	word_colours,
	word_css,
} from "./anchors.js"
import { Bucket, lanli, paced, wait_ms_of } from "./lanli.js"

// The basis is ten phrases in the binary (`slepau/lanli/src/near.rs`),
// embedded by the model that rides along — the same floats on every box,
// forever. The legend here is the other half of that promise: the same
// key wears the same hue wherever it is drawn.
test("the ten anchors are lanli's own, each with a hue for good", () => {
	assert.equal(ANCHOR_KEYS.length, 10)
	assert.deepEqual(ANCHOR_KEYS, [
		"finances",
		"document",
		"code",
		"music",
		"backups",
		"whatsapp",
		"screenshots",
		"trips",
		"camera",
		"family",
	])
	assert.equal(new Set(Object.values(ANCHOR_HUE)).size, 10, "no two share a hue")
})

test("hue is the anchor and chroma is how dominant", () => {
	assert.equal(anchor_css("music", 1, 55), "hsl(128 70% 55%)")
	assert.equal(anchor_css("music", 0, 55), "hsl(128 8% 55%)", "a mixed thing goes grey")
	assert.equal(anchor_css("music", 0.5, 55), "hsl(128 39% 55%)")
})

// Blending two anchor hues lands on a third anchor's hue, so a key this
// build can't read draws nothing rather than borrowing someone else's.
test("an anchor this build doesn't know has no colour of its own", () => {
	assert.equal(anchor_css("hologram", 1), undefined)
	assert.equal(anchor_css(undefined, 1), undefined)
	assert.equal(MIXED_CSS, "hsl(0 0% 55%)")
})

test("a name's hue is stable, and the same everywhere", () => {
	assert.equal(name_hue("rosa"), name_hue("rosa"))
	assert.notEqual(name_hue("rosa"), name_hue("mum"))
	assert.ok(name_hue("") >= 0 && name_hue("") < 360)
	assert.ok(Number.isInteger(name_hue("a-very-long-name-with-unicode-ñ")))
})

// ── the household's wheel (`docs/room.md` §4: person hues) ───────────────

test("person hues are evenly spaced over the sorted list", () => {
	const hues = person_hues(["rosa", "mum", "tom"])
	assert.deepEqual(
		[...hues.entries()],
		[
			["mum", 0],
			["rosa", 120],
			["tom", 240],
		],
	)
})

test("the same names in any order are the same hues", () => {
	const a = person_hues(["tom", "rosa", "mum"])
	const b = person_hues(["mum", "tom", "rosa", "rosa"])
	assert.deepEqual([...a.entries()].sort(), [...b.entries()].sort())
})

test("an empty household is an empty table, never a division by zero", () => {
	assert.equal(person_hues([]).size, 0)
	assert.equal(person_hues().size, 0)
})

test("a person's colour reads off the wheel, at the dot's and the ring's own weights", () => {
	assert.equal(person_css(120), "hsl(120 60% 55%)")
	assert.equal(person_css(120, 75, 60), "hsl(120 75% 60%)")
})

// ── a folder's own colour (item 14) ──────────────────────────────────────
// A box is often several real folders — three machines' `Downloads` are
// one box — so its frame reads all of them at once.

test("a folder wears its dominant anchor, at the chroma of how dominant", () => {
	const said = new Map([["hosts/pc/Music", { anchor: "music", purity: 0.8 }]])
	assert.equal(folder_tone(["hosts/pc/Music"], said), anchor_css("music", 0.8))
})

// Blending two anchor hues lands on a third anchor's hue and lies, so a
// box whose folders disagree goes grey — and grey is real information
// about a junk drawer.
test("folders that disagree go grey rather than blend", () => {
	const said = new Map([
		["a", { anchor: "music", purity: 0.9 }],
		["b", { anchor: "code", purity: 0.9 }],
	])
	assert.equal(folder_tone(["a", "b"], said), MIXED_CSS)
})

test("folders that agree average how sure they are", () => {
	const said = new Map([
		["a", { anchor: "camera", purity: 1 }],
		["b", { anchor: "camera", purity: 0 }],
	])
	assert.equal(folder_tone(["a", "b"], said), anchor_css("camera", 0.5))
})

// A folder the box said nothing about gets no colour at all, never a
// guessed one: the frame stays the room's own.
test("a folder nobody placed has no colour of its own", () => {
	assert.equal(folder_tone(["a"], new Map()), undefined)
	assert.equal(folder_tone([], new Map([["a", { anchor: "music", purity: 1 }]])), undefined)
	assert.equal(folder_tone(["a"], undefined), undefined)
	assert.equal(
		folder_tone(["a"], new Map([["a", { purity: 1 }]])),
		undefined,
		"no anchor, no hue",
	)
})

// ── a word on the basis (item 10's second half) ──────────────────────────

test("a placed word is its anchor's hue; an unplaced one is nothing at all", () => {
	assert.equal(word_css({ anchor: "family", purity: 0.998 }), anchor_css("family", 0.998))
	assert.equal(word_css(undefined), undefined)
	assert.equal(word_css({ anchor: "hologram", purity: 1 }), MIXED_CSS, "a key we can't read")
})

// ── the words ask rides the island's one bucket (`lanli.js`) ─────────────

/** The shape `fetchE` rejects with: the sentence, plus status and headers */
const refusal = (status, headers = {}) =>
	Object.assign(new String(`${status} slow down`), { status, headers: new Headers(headers) })

test("a held bucket means the strip's words never ask", async () => {
	const bucket = new Bucket(() => 0)
	bucket.hold(3000)
	const wire = []
	const door = paced(bucket, (body) => {
		wire.push(body)
		return Promise.resolve({ words: [] })
	})
	const tints = await word_colours(["held-kettle"], door)
	assert.equal(wire.length, 0, "the ask never left")
	assert.equal(tints.size, 0, "and no word was placed")
})

test("the shipped /kurji/colours door rides the island's one bucket", async () => {
	// The singleton bucket, held: the default door must refuse here rather
	// than reach for the network. Unpaced it would try `@utils/network`,
	// which plain `node --test` cannot resolve — a plain Error, not a 429.
	// The singleton's clock is the wall's, so the exact remaining ms drifts:
	// the refusal's shape is the claim, not the count.
	lanli.hold(60000)
	try {
		const err = await ask_colours({ words: ["shipped"] }).then(
			() => null,
			(e) => e
		)
		assert.equal(err?.status, 429)
		assert.equal(String(err).includes("librarian holding off"), true)
		assert.ok(wait_ms_of(err) > 0 && wait_ms_of(err) <= 60000)
	} finally {
		// One bucket for the island; leave it open for the next test
		lanli.until = 0
	}
})

test("a refusal holds every colour ask — the later slice never leaves", async () => {
	let t = 0
	const bucket = new Bucket(() => t)
	const wire = []
	const door = paced(bucket, (body) => {
		wire.push(body.words.length)
		if (wire.length === 1) return Promise.reject(refusal(429, { "retry-after": "2" }))
		return Promise.resolve({ words: [] })
	})
	const words = Array.from({ length: MAX_COLOUR_WORDS + 2 }, (_, i) => `held-slice-${i}`)
	const first = await word_colours(words, door)
	assert.deepEqual(wire, [MAX_COLOUR_WORDS], "one ask left; the slice after it was held on the spot")
	assert.equal(bucket.wait_ms(), 2000, "the server's own number")
	assert.equal(first.size, 0, "a refused ask remembers nothing")
	// The wait is out: both slices are asked, and both are remembered
	t += 2000
	await word_colours(words, door)
	assert.deepEqual(wire, [MAX_COLOUR_WORDS, MAX_COLOUR_WORDS, 2])
})

test("a refused word is not remembered; a placed word is asked once", async () => {
	let t = 0
	const bucket = new Bucket(() => t)
	let calls = 0
	const door = paced(bucket, (body) => {
		calls++
		if (calls === 1) return Promise.reject(refusal(429, { "retry-after": "2" }))
		return Promise.resolve({ words: body.words.map((w) => [w, "music", 1]) })
	})
	const word = "tone-once-refused"
	assert.equal((await word_colours([word], door)).size, 0, "a refusal is not an answer")
	t += 2000
	const placed = await word_colours([word], door)
	assert.equal(placed.get(word)?.anchor, "music")
	// Hues never move: the same word is asked once, not again
	await word_colours([word], door)
	assert.equal(calls, 2, "asked once, placed for the page")
})
