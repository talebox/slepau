/**
 * The new chat's greeting, pinned (`lib/greeting.js`; `docs/ui/plan.md` §The
 * chat's own silence, and the owner's one amendment to it — an empty chat in
 * the box's own thread opens on her mark and a greeting).
 *
 * A cell can hold the rule's shape, not the words' worth: that the same person
 * at the same hour always reads the same line (a re-render must not reshuffle
 * it), that a different person or a different hour can read another, that
 * every bucket has several ways to say it, that a person with no name still
 * reads a whole greeting, and that the pool's own register cannot drift back —
 * no `!`, no emoji, no "help", nothing to answer, nothing long. The room case
 * is decided in the module's header and pinned here too: no greeting.
 *
 * The clock is an argument (`now`), the way `lib/time.js::stamp(secs, now)` is
 * for `time.test.js` — no clock of this cell's own is read.
 */

import { test } from "node:test"
import assert from "node:assert/strict"

import { BUCKETS, POOL, bucket_of, greeting } from "./lib/greeting.js"

/** One hour inside each bucket, and a `Date` at that hour. */
const HOURS = { late: 3, early: 7, morning: 10, afternoon: 14, evening: 20 }
const at = (hour) => new Date(2026, 8, 16, hour, 30)

/** A spread of people: the named, the nameless, the accented and the short. */
const NAMES = ["Dario", "anna", "john", "Léa", "sam", "nadia", "k", "Zoë", "", "m"]

test("the hour falls into the day's own buckets", () => {
	for (const hour of [23, 0, 4]) assert.equal(bucket_of(hour), "late")
	for (const hour of [5, 8]) assert.equal(bucket_of(hour), "early")
	for (const hour of [9, 11]) assert.equal(bucket_of(hour), "morning")
	for (const hour of [12, 17]) assert.equal(bucket_of(hour), "afternoon")
	for (const hour of [18, 22]) assert.equal(bucket_of(hour), "evening")
	assert.deepEqual([...BUCKETS].sort(), ["afternoon", "early", "evening", "late", "morning"])
})

test("the same person at the same hour reads the same greeting", () => {
	for (const bucket of BUCKETS) {
		const now = at(HOURS[bucket])
		for (const me of NAMES) {
			const words = greeting({ me, box: "lyra", others: 0, now })
			// a re-render, a reload, a second date in the same hour: no shuffle
			assert.equal(greeting({ me, box: "lyra", others: 0, now: new Date(now) }), words)
			assert.equal(greeting({ me, box: "lyra", others: 0, now: at(HOURS[bucket]) }), words)
			assert.equal(
				greeting({ me, box: "lyra", others: 0, now: new Date(2027, 11, 31, HOURS[bucket], 5) }),
				words,
				"the same bucket on another day reads the same"
			)
			assert.equal(greeting({ me: ` ${me} `, box: "lyra", others: 0, now }), words, "stray space is not another person")
		}
	}
})

test("a different person, or a different hour, can read it differently", () => {
	for (const bucket of BUCKETS) {
		const now = at(HOURS[bucket])
		const said = new Set(NAMES.map((me) => greeting({ me, box: "lyra", others: 0, now })))
		assert.ok(said.size > 1, `${bucket} greets every person alike`)
	}
	const hours = BUCKETS.map((bucket) =>
		greeting({ me: "Dario", box: "lyra", others: 0, now: at(HOURS[bucket]) })
	)
	assert.ok(new Set(hours).size > 1, "every hour greets Dario alike")
})

test("every bucket has several ways to say it, all of them whole", () => {
	for (const bucket of BUCKETS) {
		const now = at(HOURS[bucket])
		const said = new Set(NAMES.map((me) => greeting({ me, box: "lyra", others: 0, now })))
		assert.ok(said.size >= 3, `${bucket} offers only ${said.size} line(s)`)
		for (const words of said) {
			assert.ok(words.trim().length > 0, `${bucket} said nothing`)
			assert.ok(!words.includes("\n"), `${bucket} ran to two lines: ${words}`)
		}
	}
})

test("the pool's own register, pinned so it cannot drift back", () => {
	const EMOJI = /\p{Extended_Pictographic}|\p{Emoji_Presentation}/u
	for (const bucket of BUCKETS) {
		const pool = POOL[bucket]
		assert.ok(pool.length >= 4, `${bucket} has only ${pool.length} line(s)`)
		assert.ok(pool.some((line) => line.includes("{me}")), `${bucket} never says a name`)
		assert.ok(pool.some((line) => !line.includes("{me}")), `${bucket} has nothing for the nameless`)
		for (const line of pool) {
			assert.ok(line.trim().length > 0 && !line.includes("\n"), `one short line: ${line}`)
			assert.ok(line.length <= 44, `a greeting, not prose: ${line}`)
			assert.ok(!/[!！]/.test(line), `no bang: ${line}`)
			assert.ok(!EMOJI.test(line), `no emoji: ${line}`)
			assert.ok(!/\bhelp\b/i.test(line), `no help: ${line}`)
			assert.ok(!line.includes("?"), `nothing to answer: ${line}`)
		}
	}
	const voiced = BUCKETS.flatMap((bucket) => POOL[bucket]).filter((line) => line.includes("{box}"))
	assert.ok(voiced.length >= 1 && voiced.length <= 2, `${voiced.length} box-voiced lines: the box is the voice, sparingly`)
})

test("a person with no name still reads a greeting", () => {
	for (const bucket of BUCKETS) {
		const now = at(HOURS[bucket])
		const said = new Set(["lyra", ""].map((box) => greeting({ me: "", box, others: 0, now })))
		for (const words of said) {
			assert.equal(typeof words, "string")
			assert.ok(words.trim().length > 0, `${bucket} left the nameless person ungreeted`)
			assert.ok(!words.includes("{me}") && !words.includes("{box}"), `an empty slot on screen: ${words}`)
		}
	}
})

test("where a name appears it is the person's own", () => {
	for (const bucket of BUCKETS) {
		const now = at(HOURS[bucket])
		for (const me of ["Dario", "Léa", "Zoë"]) {
			const words = greeting({ me, box: "lyra", others: 0, now })
			assert.ok(!words.includes("{me}") && !words.includes("{box}"), `an unfilled slot: ${words}`)
			if (words.toLowerCase().includes(me.toLowerCase())) {
				assert.ok(words.includes(me), `${words} spells ${me} as someone else`)
			}
			for (const other of ["anna", "john", "nadia"]) {
				assert.ok(!words.toLowerCase().includes(other), `${words} greets ${other}, who was not handed in`)
			}
		}
	}
})

test("a room gets no greeting — that sentence is the room's own", () => {
	for (const bucket of BUCKETS) {
		const now = at(HOURS[bucket])
		assert.equal(
			greeting({ me: "Dario", box: "lyra", others: 1, now }),
			null,
			"a chat with another person in it is not you and me"
		)
		assert.equal(greeting({ me: "Dario", box: "lyra", others: 3, now }), null, "and neither is a room of three")
		assert.ok(greeting({ me: "Dario", box: "lyra", others: 0, now }), "the box's own thread does speak")
	}
})
