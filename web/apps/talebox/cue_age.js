/**
 * **The clocks and their windows** — how old a row is ([`age_of`]), whether it
 * is still a screen that is up ([`up`], [`fresh_rows`]), whether a hand still
 * holds it ([`contested`], [`claim_up`]), and whether an act is still owed
 * ([`pending_of`]). One of the four subjects `@talebox/cue` is made of; the
 * barrel is `web/apps/talebox/cue.js`.
 *
 * **An age, never a difference of clocks** (`docs/vidni.md` §6): the box serves
 * its own `age_ms` and this page carries it forward on its own tick, so a screen
 * whose clock is a minute wrong still reads exactly as fresh as it is.
 *
 * **The numbers below are the box's own, and they are copies.** A browser cannot
 * call into `slepau/chunk` and the box cannot import `web/`, so the copy is real;
 * what may not happen is one of them drifting in silence. Each `pub const …:
 * u64` in `slepau/chunk/src/db/cue.rs` is parsed out of the Rust source and
 * compared here by `web/common/stores/cue_numbers.test.js`, which fails naming
 * both files.
 */
import { witness_of } from "./cue_read.js"
import { bar_at } from "./session.js"

/** How long a screen's row makes it a screen that is up, ms — the box's own
 *  window (`db/cue.rs::STAGE_FRESH_MS`). Three wire beats ([`STAGE_BEAT_MS`])
 *  fit it, so one lost beat is not a screen gone. **It is an age, not a
 *  difference of clocks** (`docs/vidni.md` §6): the row carries the box's own
 *  `age_ms` and this page ages it on its own tick ([`age_of`]) — a screen whose
 *  clock is a minute off still reads fresh while it beats. */
export const STAGE_FRESH_MS = 45_000

/** **How long a hand holds a screen it spoke to**, ms (`docs/vidni.md` §7.4):
 *  thirty minutes with no act and any hand may take the screen *without a
 *  fight* — the difference is not who wins (a later arrival always does) but
 *  whether the hand that lost is told. The box's own number, spelled once here
 *  (`db/cue.rs::AUTHORITY_MS`). */
export const AUTHORITY_MS = 30 * 60_000

/** **How often a screen echoes its clock**, ms (`db/cue.rs::STAGE_BEAT_MS`) —
 *  one beat for a playing screen and an idle one alike, because the echo is no
 *  longer the clock a hand reads. **The wire carries samples for liveness; the
 *  page carries the clock**: the row says where the element was at
 *  `bed.sampled_at` (the device's own clock), and a bar between rows is
 *  `session.js::bar_at`'s arithmetic, repainted on the page's own tick
 *  (`@stores/screens::claim`). Every *change* is still written at once, so this
 *  cadence is only what makes a screen that is up provably up — and it is the
 *  device's own sample clock that buckets the roster's re-list
 *  (`db/cue.rs::ListedRow`). */
export const STAGE_BEAT_MS = 15_000

/** **The page's own tick**, ms — one second: the resolution of a strip's
 *  `m:ss`, and the interval `@stores/screens` repaints a claimed bar on
 *  (`hand.js::claim`). It is the page's clock and never a wire cadence: the
 *  wire carries samples for liveness (`STAGE_BEAT_MS`), and this page carries
 *  the seconds between them.
 *
 *  **One name, because it is one clock**: [`STAGE_LATE_MS`] is this tick's
 *  grace, and the claimed bar's repaint is the same interval — two literals
 *  would let a grown tick make every healthy screen flap *the screen isn't
 *  answering* before an echo, or make a strip move at a different rate from the
 *  clock it draws. */
export const CLOCK_TICK_MS = 1_000

/** **One late beat is not silence**, ms — [`CLOCK_TICK_MS`]'s grace, the time a
 *  screen's row is owed past its beat before a strip may say it stopped
 *  answering ([`age_said_of`]): the row is written at the beat and read a frame
 *  later, and the strip reads it on its own second. Without it every healthy
 *  screen flapped the sentence before each echo. */
export const STAGE_LATE_MS = CLOCK_TICK_MS

/** **How old an act may be and still be drawn**, ms (`docs/vidni.md` §7.6) —
 *  the box's own number, spelled once here (`db/cue.rs::CUE_STALE_MS`). Two
 *  minutes: a screen that wakes goes to its **idle** rather than starting a
 *  ten-minute-old video to an empty room, and a cast a rebooting screen (or a
 *  dropped socket) missed this minute is still the room's. */
export const CUE_STALE_MS = 2 * 60_000

/**
 * **How old a row is, ms** (`docs/vidni.md` §6) — **an age, never a difference
 * of clocks**. The box answered with its own `age_ms` (how old the row was when
 * it served it), and this page adds the time it has held the row since
 * (`heard_at`). A screen whose clock is off by a minute still reads exactly as
 * fresh as it is, because its clock was never in this arithmetic.
 *
 * A row this page made itself carries no box age and is as old as the moment it
 * was made — `row_of` stamps `heard_at`, and a drawing that moves a clock is as
 * old as the act it draws (`drawn_row`), so the bar anchors the drawn second at
 * the press and not at the sample it was drawn over.
 */
export const age_of = (row, now = Date.now()) => {
	const age = Number(row?.age_ms)
	const served = Number.isFinite(age) && age >= 0 ? age : 0
	const held = Number(now) - Number(row?.heard_at ?? now)
	return served + (Number.isFinite(held) && held > 0 ? held : 0)
}

/**
 * **Is this act too old to draw at `now`?** (`docs/vidni.md` §7.6) The one
 * rule, and its own boundary: two minutes old is stale, a millisecond short of
 * it is not. It is judged on [`age_of`] — the box's own age carried forward on
 * this page's tick — so a clock one end ahead or behind is not age at all.
 *
 * `row` is a row (or an act); a row with no clock is not state at all
 * (`row_of` refuses it first) and is *not* called stale here, so a caller
 * cannot turn a malformed row into a drawn one by accident. A hand-built row
 * with no `age_ms` is fresh as of the moment it was read.
 */
export const stale = (row, now = Date.now()) => {
	const at = Number(row?.at)
	if (!Number.isFinite(at) || at <= 0) return false
	return age_of(row, now) >= CUE_STALE_MS
}

/**
 * **When this page's clock read the row's stamp**, ms — an instant on *this
 * page's* clock, and the one way a hold's age may be written down (`§7.4`).
 *
 * **It is not a subtraction of two machines' clocks**: the age comes from the
 * box's own `age_ms`, carried forward on this page's tick ([`age_of`]), and
 * only then is the page's clock allowed to say *when* that stamp was: the
 * instant this page read the box's `at`. A row stamped ten minutes before this
 * page's clock thinks it is (a fast box, a slow page) is as old as the box says
 * — never ten minutes plus a skew — and a row stamped in the reader's future is
 * not a hold that has lasted negative time.
 *
 * This is what a hold's memory keeps (`@stores/screens::spoke`, `holders$`,
 * `attach$.held_at`), so authority's expiry and the box's stamp never meet.
 */
export const seen_at = (row, now = Date.now()) => Number(now) - age_of(row, now)

/**
 * **A row's clock on this page's clock** (`docs/vidni.md` §6) — the one
 * arithmetic a surface draws a screen's second with, wherever the row is read: a
 * screen's own row in the room (`Screens.svelte`) and a claimed reading's echo
 * (`@stores/screens::claim`) are the same sample and must be the same second.
 *
 * `group` is the row's channel (`bed`/`show`: `{position, duration, playing,
 * sampled_at}`, `session.js`'s shape) and `row` is the row it came on, so the
 * sample's anchor is **an age turned into a page instant** ([`seen_at`]) — never
 * the device's `sampled_at` against this page's clock, which is two machines'
 * clocks subtracted (the mix the one-clock pass removed). A row this page never
 * had (a press's answer, before the roster names that screen) keeps the sample's
 * own anchor: it has no page instant at all.
 *
 * **A drawn row is read the same way** (`cue_read.js::drawn_row`): a projection
 * that moves a clock is re-aged at the act's own `at`, so the second a press
 * starts is anchored at the press, and a pause freezes where the bar stood.
 */
export function row_at(group, row, now = Date.now()) {
	const read = Number(row?.heard_at) > 0 ? seen_at(row, now) : 0
	return bar_at(read ? { ...group, sampled_at: read } : group, null, now)
}

/**
 * **Is `mine` still a hold at `now`?** (§7.4) — the one rule authority's expiry
 * is made of: a hand that wrote a row less than [`AUTHORITY_MS`] ago still holds
 * the screen; one that has said nothing since does not, and any hand may take
 * the screen without a fight. `mine` is `{at}` **on this page's clock** — the
 * instant a hand's row was read ([`seen_at`]), or page memory a press stamped
 * with `Date.now()` — or `null`/absent when this hand never wrote one. A box
 * stamp is never passed here: it is not on this page's clock.
 */
export const contested = (mine, now = Date.now()) =>
	!!mine && Number(mine.at) > 0 && Number(now) - Number(mine.at) < AUTHORITY_MS

/** Is this row a screen that is up, at `now`? (§7.1, §7.4) — the picker's whole
 *  directory, judged on [`age_of`] against [`STAGE_FRESH_MS`] (`docs/vidni.md`
 *  §6): **an age, not a difference of clocks** — the box's own `age_ms` plus the
 *  time this page has held the row. A screen whose clock is behind the reader
 *  used to age out of the room while it was playing; it cannot now. */
export const up = (row, now, window = STAGE_FRESH_MS) =>
	!!row && Number(row.at) > 0 && Number.isFinite(Number(row.at)) && age_of(row, now) <= window

/** **Is a hand's claim still on a screen that is up?** (§7.1, §7.4) — [`up`]
 *  asked by the claim rather than by the picker. A deleted row (`null`) is never
 *  a screen, and a row past `STAGE_FRESH_MS` **of its own age** is one that went
 *  quiet: the claim fails, the hand's bar is its own palm's again, and the card
 *  says [`QUIET_SAID`] instead of counting up a television that is off. */
export const claim_up = (row, now = Date.now()) => up(row, now)

/** **The rows of a picker's list that are still screens that are up** — [`up`]
 *  applied to the box's answer, on this page's own tick. The box sends the
 *  `stage` roster, carrying the list, on every press that chose something and
 *  once per beat
 *  (`db/cue.rs::StageWrite`, `ListedRow`), but a row that merely went quiet
 *  between notices is the page's to drop: `@stores/screens::screens$` re-filters
 *  with this on a local tick, and never waits for a wire the roster may not
 *  send. */
export const fresh_rows = (rows, now = Date.now()) =>
	(Array.isArray(rows) ? rows : []).filter((row) => up(row, now))

/**
 * **An act still in flight, or `null`** — "sending…", derived and never
 * remembered (`docs/vidni.md` §7.2).
 *
 * **The wire has no request to answer**: a hand's act *is* state, and the room's
 * row says when it landed. The box **owns the merge** (`docs/vidni.md` §7.2), so
 * "did mine land" is one clock asking one clock: the write's answer carries the
 * box's stamp of each group the act named (`last.stamps`, via [`witness_of`]),
 * and the row is mine on its way while a group still answers with an older stamp
 * than that. Without the answer yet there is nothing but the send, so the act is
 * owed — which is exactly when "sending…" is true.
 *
 * `last` is `{at, verb, groups, title, stamps?}` — the hand's last press, kept
 * per claimed screen by `@stores/screens`, and not a map of anything. `at` is
 * the **hand's** clock at the press: the deadline is the hand's own hold, and
 * is never compared with a box stamp.
 *
 * **An act has a deadline** (the owner: a dead screen showed *sending…* for up
 * to 45 s). A row that has not answered a group within
 * [`STAGE_BEAT_MS`] — one beat, the screen's own promise that it is up — is
 * **lost**, and the strip says so ([`LOST_SAID`]) rather than pretending the
 * press is still on its way. A slow screen that answers late clears it (the
 * row catches up and the act is answered); a screen that is off keeps the
 * sentence until the hand lets go, which is the honest half of a bar over a
 * dead television. A `row` that is gone is the same question asked earlier: it
 * answers nothing, so the beat's deadline is the only thing left.
 */
export function pending_of(last, row, now = Date.now()) {
	const at = Number(last?.at) || 0
	if (!at) return null
	const groups = Array.isArray(last.groups) ? last.groups : []
	const stamps = last?.stamps && typeof last.stamps === "object" ? last.stamps : null
	const owed_by_the_row =
		!row ||
		groups.some((group) => {
			const stamp = stamps && Number(stamps[group])
			return !stamp || witness_of(row, group) < stamp
		})
	if (!owed_by_the_row) return null
	const lost = Number(now) - at >= STAGE_BEAT_MS
	return { verb: String(last.verb ?? ""), at, title: String(last.title ?? ""), lost }
}
