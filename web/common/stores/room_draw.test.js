/**
 * **The row a page draws** (`docs/vidni.md` §7.1, §7.2) — the three readings a
 * hand's page holds beside one row, pinned over the fake box: the act still on
 * the glass, the box's answer to this page's own write, and the roster's row.
 *
 * They are one function now (`cue.js::drawn_row`), and they were three spellings
 * before (`pressed_row`, `rows_with`, and the `answered` map's own comparison in
 * `@stores/screens`). What no unit cell could prove is the *order*: a projection
 * only exists between a press and its answer, and the answer's rank only exists
 * between the answer and the roster's catch-up. Both are arrival orders, and
 * arrival order is the fake box's whole job (`./room.js`), so this cell walks
 * the wire frame by frame (`box.step`) instead of draining it.
 *
 * **One room, one script** (`./room.js`: a page's stores outlive a room, and the
 * roster is a page's). The three readings are three moments of one press and the
 * screen's own act after it, which is the order they happen in.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { STAGE_BEAT_MS, channel_of, row_at } from "../../apps/talebox/cue.js"
import { HAND, SCREEN, room } from "./room.js"
import { device$ } from "./pose.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 120 },
	{ id: "tavi_ken", title: "Tavi", artist: "Ana", duration: 90 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
	tavi_ken: { kind: "audio", name: "Tavi" },
}

const SESSION = {
	kind: "playlist",
	key: "playlist:ruben/p1",
	title: "Kitchen list",
	items: ITEMS,
	index: 0,
}

/** The picker's row for the screen — what a hand's page draws (`screens$`).
 *  `screens$` never offers a page itself, and this room's one page is the
 *  *screen* until it says otherwise, so the reading names the page as the hand
 *  for the length of one synchronous read: the same fact `room.as_hand` writes,
 *  without turning the device half off (no frame of the wire this cell reads is
 *  the device's, and a pose flip would queue one for every read). */
const drawn_of = (r) => {
	const was = get(device$)
	device$.set(HAND)
	try {
		return get(r.hand.screens$).find((row) => String(row?.device) === SCREEN)
	} finally {
		device$.set(was)
	}
}

/** **The second a picker draws for a row** — `cue.js::screen_at`, the one
 *  arithmetic (`channel_of` + `row_at`) behind the one gate (`transport_of`),
 *  never the row's raw `position`: a row is
 *  a *sample*, and the second a person sees is that sample on this page's clock. */
const second_of = (row) =>
	row ? Math.round(row_at(channel_of(row), row, Date.now()) * 1000) / 1000 : NaN

test("a press is drawn, the answer outranks the roster, and a newer row outranks the answer", async (t) => {
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list(SESSION)
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	const before = drawn_of(r)
	assert.equal(before.bed.index, 0, "the roster's row is the one the press is made against")

	// ── the act: a press is on the glass before the box answers ──────────────
	// the hand's own act is projected over the row it read (`drawn_row`'s `drawn`
	// half), so the glass moves at the speed of the press, not of the television
	await r.hand_press(() => r.hand.bar_skip())
	const drawn = drawn_of(r)
	assert.equal(drawn.bed.index, 1, "the act is drawn at the speed of the press")
	assert.equal(drawn.bed.playing, true)
	assert.equal(drawn.by, HAND, "the glass shows the presser's word until the row has heard it")
	assert.equal(drawn.bed.at, before.bed.at, "a drawing never invents the box's stamp")
	assert.equal(r.box.row(SCREEN).bed.index, 0, "…and the box has not been asked yet")

	// ── the answer: deliver exactly the write, and it outranks the roster ─────
	r.box.step()
	const answer = r.box.row(SCREEN)
	assert.equal(answer.bed.index, 1)
	const answered = drawn_of(r)
	assert.equal(answered.bed.index, 1)
	assert.equal(answered.bed.at, answer.bed.at, "the answer is drawn over the older roster row")
	// …and the claim's own row is the same fold at one row: it has not heard the
	// `stage/{device}` answer yet, and it already draws the presser's answer
	assert.equal(r.claimed().stage.bed.index, 1)
	assert.equal(r.claimed().stage.bed.at, answer.bed.at)

	// ── the act has landed: its own stamp makes the projection a no-op ───────
	// the rest of the room arrives (`stamps` came with the answer), and the row
	// the box answered is the row drawn — nothing steps twice
	await r.flush()
	assert.equal(drawn_of(r).bed.index, 1, "the row the box answered is the row drawn")
	assert.equal(r.box.row(SCREEN).bed.index, 1)
	assert.equal(r.claimed().stage.bed.index, 1)

	// ── the newer row: the roster catches up, and the stale answer loses ─────
	// **the screen moves on by itself**: its own `skip` is a newer act, and it
	// chose a place, so the box re-lists the roster — the row that reaches this
	// page now is newer than the answer, and the answer must not be drawn back.
	// The wait is on *what the room holds* (the index), not on an author: the
	// device's beat re-lists the roster too (its clock is a fact a picker draws),
	// so a row with the device's `by` arrives before the skip lands.
	r.screen.skip()
	for (let frame = 0; frame < 16 && drawn_of(r)?.bed.index !== 2; frame++) r.box.step()
	const latest = drawn_of(r)
	assert.equal(latest.bed.index, 2, "the roster caught up and carries the device's own act")
	assert.equal(latest.by, SCREEN, "…and it is the device's row, not the presser's projection")
	assert.ok(latest.bed.at > answer.bed.at, "…and it outranks the answer it was pressed past")

	// **let the room finish drawing before it closes**: the screen's own act is
	// still a fetch and a start away, and a promise left in the air would echo
	// into a wire the teardown has already taken away
	await r.flush()
})

test("a picker wears no press nobody took either: the lost act is not drawn at another screen", async (t) => {
	// **The lost-flight pair, from the picker's side** (`docs/vidni.md` §7.2). The
	// cell above folds one row for the presser; `screens$` folds the *same* act into
	// every other screen's row (`cue.js::drawn_rows` over `acts`), so a picker's row
	// would wear a press the box never took — and its glyph would deny the card's
	// own sentence (*the screen didn't take it*). The roster obeys the claim's one
	// deadline instead: an act past the beat is marked lost and the row drawn is the
	// row the box holds.
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list(SESSION)
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	// **a paused screen**, so the press below wants a state the box does not hold
	await r.hand_press(() => r.hand.cast(SCREEN, "pause"))
	await r.flush()
	assert.equal(drawn_of(r).bed.playing, false, "the picker draws the box's paused bed")
	// ── in flight: the picker draws the press at once ────────────────────────
	await r.hand_press(() => r.hand.bar_toggle())
	assert.equal(drawn_of(r).bed.playing, true, "the press is drawn at another screen too")
	assert.equal(r.box.row(SCREEN).bed.playing, false, "…and the box has not been asked")
	// ── lost: one beat with no answer, and the row goes back to the box's ────
	const real = Date.now
	Date.now = () => real() + STAGE_BEAT_MS + 1
	t.after(() => (Date.now = real))
	// a roster repaint (`screens$::push`) is what marks the flight lost, and a
	// pose flip is one: `drawn_of` reads the row across it
	const lost = drawn_of(r)
	assert.equal(lost.bed.playing, false, "a press nobody took is not drawn at another screen")
	assert.equal(lost.bed.index, 0, "…nor does it move the picker's row")
	assert.equal(lost.bed.at, r.box.row(SCREEN).bed.at, "…and it invents no stamp of its own")
	Date.now = real
})

test("a detached screen's row holds its second: a pause is a word, and the box answers with an older sample", async (t) => {
	// **The roster's own §12.19** (`docs/ui/rilti.md` §12.19, `session.js::bar_held`).
	// The attached bar has held its second since the bar's own bug (`@stores/hand`'s
	// `hold`); a **detached screen's row** in the shell's room is the
	// *fourth* fold of the same shape and had no hold. A pause is a **word**
	// (`apps/talebox/cue_acts.js`: `{bed: {playing: false}}`), and the box merges it
	// onto the screen's **last clock sample** (`slepau/chunk/src/db/cue.rs::BedPatch::
	// onto` moves `playing` and leaves `position`/`sampled_at`), so the box's answer
	// to the write says *paused at a second that is already 2.6 s old* — and the
	// row's played cursor walked back to it, then forward again when the screen's own
	// echo said where it really was.
	//
	// **A page of its own** (`./room.js`'s note: a page's stores outlive a room, and
	// the roster is bound to the box that first read it — this process has already
	// drawn two rooms' rows): a hand that has heard nothing, whose roster is *this*
	// room, and whose `acts`/`answered` are this cell's own. `?fresh` is a second
	// module instance, and what this cell is about is that module's `screens$`
	const page = await import("./hand.js?fresh")
	// **The screen is not this room's device**: the room's device half watches its
	// own row, so a row it does not hold is the box's own rule — which is the bug: a
	// *detached* screen's row in this page's roster. Its clock samples are written
	// through the box's merge (`r.box.write`, as `room_listing.test.js` writes a
	// device's beats): the element is a stub here, and whose clock a sample is
	// anchored on is not this cell's subject
	const DEVICE = "sala_tv"
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	// **This page's clock is the cell's** (`./room.js`): a row's age is the box's own
	// `age_ms` plus the time this page has held it, and the fake box's clock steps one
	// millisecond per accepted act — so it cannot make a sample 2.6 s old by itself.
	// Freezing `Date.now` and moving it is still one clock: the sample arrives at one
	// instant of it and the row is read at another (`cue.js::seen_at`)
	const real = Date.now
	let now = real()
	Date.now = () => now
	t.after(() => (Date.now = real))
	// **every second the row publishes, in arrival order** — the picker's own
	// subscription, so an entry is what `screens$` said and never this cell's guess.
	// It also keeps the roster reading while the frames are delivered: a page asks
	// the box again only while somebody listens (`./wire.js`)
	const seen = []
	const stop = page.screens$.subscribe((list) => {
		const row = list.find((one) => String(one?.device) === DEVICE)
		if (row) seen.push(second_of(row))
	})
	t.after(stop)
	/** the row as it stands, drawn at this instant — what `Screens.svelte` would
	 *  paint on its next frame, between two publishes */
	const at_now = () => second_of(get(page.screens$).find((one) => String(one?.device) === DEVICE))
	// ── the screen's last clock sample: 132.616 s, a playing bed ─────────────
	r.box.write(DEVICE, {
		at: 1_000,
		by: DEVICE,
		bed: { kind: "audio", record: "kama_tulip", position: 132.616, duration: 190, playing: true, sampled_at: now },
	})
	await r.flush()
	assert.equal(at_now(), 132.616, "the row draws the sample it holds")
	// ── 2.657 s of nothing said: the page draws 135.273 off that sample ──────
	now += 2657
	assert.equal(at_now(), 135.273, "…and a second its sample is old for")

	// ── the press: the pause is on the glass before the box answers ──────────
	await r.hand_press(() => page.cast(DEVICE, "pause"))
	assert.equal(seen.at(-1), 135.273, "the press is drawn at the second the row was showing")
	// ── the answer, one frame: the box merged the word onto its last sample ──
	r.box.step()
	assert.equal(r.box.row(DEVICE).bed.position, 132.616, "the box says 132.616 s: a pause is a word, merged onto the sample")
	assert.equal(seen.at(-1), 135.273, "…and the row does not walk back to it")
	// ── the screen's own echo: a real sample, and the row may follow it ──────
	// the element had played 23 ms more by the time the pause reached it, so its
	// sample names 135.296 s — a *new* sample (`sampled_at`), not the merged one
	r.box.write(DEVICE, {
		at: 2_000,
		by: DEVICE,
		bed: { position: 135.296, duration: 190, playing: false, sampled_at: now },
	})
	for (let frame = 0; frame < 40 && r.box.pending(); frame++) {
		r.box.step()
		await r.settle()
	}
	// **never 132.616 once the press is drawn**: that is the sample the row started
	// on, and the box's answer to the pause must not put it back on the glass
	assert.ok(!seen.slice(seen.indexOf(135.273)).includes(132.616), "the answer's 132.616 s is never published again")
	assert.deepEqual([...new Set(seen)], [132.616, 135.273, 135.296], "the row stood at the press's second until the echo moved the sample")

	// ── play again: a playing clock climbs, and the hold lets it climb ───────
	await r.hand_press(() => page.cast(DEVICE, "play"))
	await r.flush()
	assert.equal(at_now(), 135.296, "the play is drawn at the second the paused row stood")
	// **2.593 s of playing, in the row's own terms**: the sample still names 135.296 s
	// and it is this page's clock that moved
	now += 2593
	assert.equal(at_now(), 137.889, "a playing row's second climbs off its sample")
	// ── the second pause, over the same older sample ─────────────────────────
	await r.hand_press(() => page.cast(DEVICE, "pause"))
	assert.equal(seen.at(-1), 137.889, "the second pause is drawn where the row stood")
	// **the answer's frame** — one notice set now (`socket.rs` carries the roster,
	// and it reaches its writer), so the hold is re-drawn here rather than on a
	// read the ping would have caused
	const before_answer = seen.length
	r.box.step()
	assert.equal(r.box.row(DEVICE).bed.position, 135.296, "the box merged this word onto the sample it still held")
	assert.equal(seen.at(-1), 137.889, "…and the row does not walk back to 135.296")
	assert.ok(!seen.slice(before_answer).includes(135.296), "the answer's merged sample is never drawn")
	r.box.write(DEVICE, {
		at: 3_000,
		by: DEVICE,
		bed: { position: 137.746, duration: 190, playing: false, sampled_at: now },
	})
	for (let frame = 0; frame < 40 && r.box.pending(); frame++) {
		r.box.step()
		await r.settle()
	}
	assert.deepEqual([...new Set(seen.slice(before_answer))], [137.889, 137.746], "…it stands until the echo, at the second the screen was really at")

	// ── a hand's own seek is a new measurement: the hold lets go ─────────────
	// a real `bar_seek` folds through `@stores/bar` (`hand.js::bar_act`), which names
	// the *attached* screen's bar — this page is not attached to `sala_tv`, so the
	// press is the `cast` that fold ends in. The hold's release reads the same
	// flight either way (`hand.js::hold` lets a channel go when this page's own act
	// names a second, so no seek map of its own is kept)
	await r.hand_press(() => page.cast(DEVICE, "seek", { position: 12 }))
	assert.equal(seen.at(-1), 12, "a seek names its second, and the row goes where the press put it")
	await r.flush()
	assert.equal(r.box.row(DEVICE).bed.position, 12, "…and the box took the intent")
	Date.now = real
	await r.flush()
})

/**
 * **One play/pause on a screen's bar, walked frame by frame** — `./room.js`'s
 * whole job: the press is projected, then the two things the box sends back
 * arrive in the order a socket decides. `channel` is the bed (a song) or a film
 * (a video on the `show` group); `order` is which the box applies first; `stale`
 * is the second the element's echo names — it read it **before** it applied the
 * press, so that row carries the *old* word on a sample that is behind the line
 * the press drew (a walk-back) or ahead of it (a glyph flip).
 *
 * Answers the bar's own publishes — `remote$` is the claim's one line, held by
 * `hand.js::hold` — in arrival order, each `{label, playing, position}`.
 */
async function turned(t, { channel = "bed", order = "answer-then-echo", stale = 102.4 } = {}) {
	const r = room({ facts: { ...FACTS, babab_dafilm: { kind: "video", name: "A film" } } })
	// the page's clock is the cell's, so the two samples are exactly 2 s apart
	const real = Date.now
	let now = real()
	// **one reading per document**: the next walk opens its own room, and this one
	// must let go first — a claim left open would publish the *previous* room's row
	// into its frames (the hand's stores outlive a room, `./room.js`'s note)
	let open = true
	const close = async () => {
		if (!open) return
		open = false
		Date.now = real
		await r.close()
	}
	t.after(close)
	r.element()
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	Date.now = () => now
	const frames = []
	let label = ""
	const stop = r.hand.remote$.subscribe((one) => {
		if (!one) return
		frames.push({
			label,
			playing: channel === "film" ? !!one.present?.playing : !!one.playing,
			position: channel === "film" ? Number(one.present?.position) || 0 : Number(one.position) || 0,
		})
	})
	t.after(stop)
	const sample = (position, playing) =>
		channel === "film"
			? { show: { record: "babab_dafilm", kind: "video", list: null, until: null, position, duration: 190, playing, sampled_at: now } }
			: { bed: { kind: "audio", record: "kama_tulip", position, duration: 190, playing, sampled_at: now } }
	// **the screen is at 100 s and playing it** — the row is the box's state, and
	// the press is made against the bar that draws it
	await r.as_hand(async () => {
		label = "heard"
		r.box.write(SCREEN, { at: now, by: SCREEN, ...sample(100, true) })
		await r.box.flush()
		await r.settle()
		now += 2_000
		// **the element's own echo of the state before the press** — already on the
		// wire when the press goes out, and read before it applied anything
		const echo = sample(stale, true)
		if (order === "echo-then-answer") r.box.write(SCREEN, { at: now, by: SCREEN, ...echo })
		label = "press"
		await r.hand_press(() => r.hand.bar_toggle())
		if (order === "echo-then-answer") {
			label = "echo"
			r.box.step()
			await r.settle()
		}
		label = "answer"
		r.box.step()
		await r.settle()
		if (order === "answer-then-echo") {
			r.box.write(SCREEN, { at: now, by: SCREEN, ...echo })
			label = "echo"
			r.box.step()
			await r.settle()
		}
		label = "reads"
		while (r.box.pending()) {
			r.box.step()
			await r.settle()
		}
		// **the screen's real echo of the press** — where its element really was, and a
		// *new* sample: the element read its clock again after it applied the press
		now += 1_000
		r.box.write(SCREEN, { at: now, by: SCREEN, ...sample(102.5, false) })
		label = "real echo"
		while (r.box.pending()) {
			r.box.step()
			await r.settle()
		}
	})
	stop()
	await close()
	return frames
}

/** The frames from the press on: the bar's word and its drawn second, in order. */
const pressed_on = (frames) => {
	const at = frames.findIndex((one) => one.label === "press")
	assert.ok(at >= 0, "the press is a frame of its own")
	return frames.slice(at)
}

/** **A press's word stands until a hand says another, and its second never walks
 *  back under the press's own answer** — the owner's second report, *"no its not
 *  just casting a film… it happens whenever it decides to, with anything that can
 *  play/pause"*.
 *
 *  A play/pause is a **word** (`cue_acts.js`: `{bed: {playing:false}}`,
 *  `{show: {playing:false}}`) and the box merges it onto the screen's **last clock
 *  sample** (`slepau/chunk/src/db/cue.rs::BedPatch::onto`/`ShowPatch::onto` move
 *  `playing` and leave `position`/`sampled_at`): the answer says *paused at a
 *  second the bar has already drawn past*, and the element's own echo is still in
 *  flight behind it with the word it had **before** the press. Which of the two
 *  lands first is the socket's, so this cell walks both orders:
 *
 *  - the **echo first** (applied before the press): the answer merges onto its
 *    older sample, and the bar must stand at the second the press drew — the
 *    already-measured `137.889 → 135.296` walk-back;
 *  - the **answer first**: the echo lands after it on a *newer* row saying
 *    `playing:true`, and the bar must not flip — the glyph the owner saw.
 *
 *  Both are one line in `hand.js::hold`: the word and the second are held by the
 *  box's own sample, a device's row may not move a hand's word, and a press's own
 *  answer is not a new measurement. The frames are the proof.
 */
test("a bed's play/pause is held: the answer and the element's echo may not flip the glyph or carry the second back", async (t) => {
	// ── the echo first: the answer merges onto the older sample ──────────────
	const behind = pressed_on(await turned(t, { channel: "bed", order: "echo-then-answer", stale: 101.9 }))
	assert.deepEqual(behind.map((one) => one.playing), behind.map(() => false), "the pause's word stands on every frame")
	for (let frame = 1; frame < behind.length; frame++)
		assert.ok(
			behind[frame].position >= behind[frame - 1].position,
			`frame ${frame}: ${behind[frame].position} s walked back from ${behind[frame - 1].position} s`,
		)
	assert.deepEqual(behind.map((one) => one.position), [102, 102, 102, 102, 102.5], "the press's second stands until the real echo climbs")

	// ── the answer first: the echo lands after it, still saying playing ──────
	const ahead = pressed_on(await turned(t, { channel: "bed", order: "answer-then-echo", stale: 102.4 }))
	assert.deepEqual(ahead.map((one) => one.playing), ahead.map(() => false), "the echo's old word never flips the pause")
	assert.deepEqual(ahead.map((one) => one.position), [102, 102, 102, 102.4, 102.5], "the word is held, the clock still takes a newer sample")
})

/** The same walk for a **film** — its word and its second live on the `show`
 *  group (§7.3), and `present_toggle` is the same word with the same merge
 *  (`ShowPatch::onto`). The bed under it is empty; the bar's clock and glyph are
 *  the film's. */
test("a film's play/pause is held: the answer and the element's echo may not flip the glyph or carry the second back", async (t) => {
	const behind = pressed_on(await turned(t, { channel: "film", order: "echo-then-answer", stale: 101.9 }))
	assert.deepEqual(behind.map((one) => one.playing), behind.map(() => false), "the pause's word stands on every frame")
	assert.deepEqual(behind.map((one) => one.position), [102, 102, 102, 102, 102.5], "the press's second stands until the real echo climbs")

	const ahead = pressed_on(await turned(t, { channel: "film", order: "answer-then-echo", stale: 102.4 }))
	assert.deepEqual(ahead.map((one) => one.playing), ahead.map(() => false), "the echo's old word never flips the pause")
	assert.deepEqual(ahead.map((one) => one.position), [102, 102, 102, 102.4, 102.5], "the word is held, the clock still takes a newer sample")
})
