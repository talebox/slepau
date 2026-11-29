/**
 * **Where the ink is — a drawing clock, derived and disposable.**
 *
 * A sound's *fact* is a sample. `@stores/sound`'s element reports `currentTime`
 * (about once a second on the shell's clock), and a screen's row reports
 * `{position, sampled_at}` on its own beat. A face painted straight from a
 * sample therefore steps — the played ink jumps a second at a time, on the
 * phone and on the television, which is the bug the owner reported. This file
 * is the one place that turns a sample into **the fraction of the face that is
 * played**, at whatever instant a frame asks: `@comps/Waveform`'s strip clip and
 * dial arc both read it, and nothing writes it back — the fact stays the
 * sample's, the motion is the drawing's.
 *
 *     ink_at({position, secs, playing, rate, sampled_at}, now, was) → the answer
 *
 * **Two clocks, and only one of them is the sample's.** `sampled_at` and `now`
 * are the *same* page clock (`Date.now()`): the instant this page saw the
 * sample, never a writer's stamp and never a subtraction of two machines'
 * clocks (`docs/vidni.md` §6 — a screen's row becomes a page instant through
 * `apps/talebox/cue.js::seen_at` before it ever reaches here). A sample that
 * crossed a network or a throttled event is therefore *late by zero by
 * construction*: its value is what the element had when this page looked.
 *
 * **The drawing clock never rewinds.** A new sample is not a frame: the
 * element's `currentTime` was read a moment before its event arrived, a beat
 * lands on an interval, and a sample that is a little behind the last frame
 * would jerk the ink *back* — once a second, exactly the step the owner saw.
 * So the clock runs on its own line from its last answer (`frac`, advanced at
 * `rate`), and a sample only *pulls* it: a small disagreement is closed over
 * `INK_TAU_MS`, and the ink is never drawn backwards to meet a sample that is
 * behind (the clock holds until the sound catches up). A disagreement past
 * `INK_SEEK_S` is not a late sample — it is a scrub, or an element that really
 * stopped — and is shown as it is: a person who drags the head expects the ink
 * to go where they put it.
 *
 * **Paused is a hold, not a clock — and never a rewind.** `playing` is the
 * caller's fact (`@stores/sound`'s element, or the row's own state), and a paused
 * sample does not advance: the face costs no frames at all, as before. But the
 * *number* a paused row carries can be older than the line this page has already
 * drawn: a screen's row is a beat, and while it played the ink ran past the beat
 * — so the beat that says *paused* would drop the head a beat behind, and the
 * next one would pull it forward again (the owner, 2026-11-25: *the cursor jumps
 * back then forward again*). **A pause therefore holds the line it drew**: only a
 * number that went *backwards* moves it (a hand dragging the head — a scrub),
 * and a number that stands still or lands ahead leaves the drawing alone.
 *
 * **And the row that says *paused* is two facts of two ages** (`docs/vidni.md`
 * §7.1): a pause is a *word* a hand writes, and the clock the box merges beside it
 * is the screen's **last written sample** — the media played on between that
 * sample and the act landing, so the number arrives *behind* the drawn line by
 * however long the sample was old. Measured (2026-11-25, the bar: 297 frames at
 * 40 ms): the row said `122.07 s` while the page had drawn `127.25 s`, the head
 * fell the whole 5.35 s for one publish, and the screen's own echo brought it back
 * 40 ms later — the same *back then forward again*, from a number that was never a
 * hand on the head. So **a number that is behind on the very sample the word flips
 * on is not a scrub**: it is the sample the word arrived on, and the drawing keeps
 * its line. From the next paused sample on, a backwards number is a hand again —
 * which is what keeps a paused drag following the finger.
 *
 * **And a different record is a new line, never a carried one.** Every rule above
 * is a rule about **one run**: the ink it holds, the line it continues, the beat it
 * refuses to step down to. `secs` is what a face is drawn *against*, so it is also
 * the run's identity, and a fraction of another record's length is not a number
 * this drawing can carry. A queue's next track is the case that found it (the
 * owner, 2026-11-29: *it had moved to a second, different song … and the scrubber
 * kept current position (at least the animation did)*): `@stores/sound::play`
 * writes a new record as one state — `position: 0` **and** `playing: false`, out of
 * `EMPTY` (`stores/sound.js:777`, `:121`) — with whatever length the device already
 * measured for it, so the sample that arrives at the change is a *paused 0:00 of
 * another span*, and **"a pause is a hold" held the old head across it forever**
 * (the seek test asks two samples of one run, so the new run's samples never
 * disagreed with it). A span change whose head is at its **own top** is that
 * sample and is drawn as it is: nothing else can tell a new record's 0:00 from the
 * stale number a pause holds — not how far back it lands (the 2026-11-25 flip was
 * 5.35 s behind), and not `playing` (it is false on both).
 */

/** **How long the clock takes to close a small disagreement**, ms — the gap
 *  between where the last frame drew the ink and where a late sample puts it.
 *  One frame closes about an eighth of it at 60 Hz, so a beat's jitter is gone
 *  in a couple of frames and is never visible as a step. */
export const INK_TAU_MS = 120;

/** **A disagreement this large is a scrub, not a late sample**, in seconds of
 *  media. An event's latency and a beat's jitter are tens of milliseconds; a
 *  press on the strip or the ring is seconds. */
export const INK_SEEK_S = 0.5;

const finite = (n) => Number.isFinite(Number(n));
const clamp01 = (n) => (n < 0 ? 0 : n > 1 ? 1 : n);
/** the speed the media is being played at; `1` when the caller names none */
const rate_of = (sample) => (finite(sample?.rate) && Number(sample.rate) > 0 ? Number(sample.rate) : 1);
const at_of = (n) => (finite(n) ? Number(n) : 0);

/**
 * **The ink's answer for one frame** — the fraction to draw, and the state the
 * next frame needs.
 *
 * `sample` is `{position, secs, playing, sampled_at, rate?}`: where the fact
 * was (`position`, seconds), what the face is drawn against (`secs`, the
 * payload's own length), whether it is going, the page instant this page saw
 * that value (`sampled_at`), and the playback rate when it is not 1. `was` is
 * the previous answer, or `null` for the first frame. The returned record is
 * the next `was` — carry it, and nothing else, between frames. (`secs` rides in
 * it because the carry is only valid inside **one** span: a different length is a
 * different run — see the note above.)
 *
 * Pure: no clock of its own, no DOM, no store. `now` is passed in, so every
 * cell below runs on a fixed clock.
 *
 * @param {{position: number, secs: number, playing: boolean, sampled_at: number, rate?: number}} sample
 * @param {number} now the page clock, ms — the same clock `sampled_at` is on
 * @param {{frac: number, at: number, position: number, sampled_at: number, playing: boolean, secs: number}|null} was
 * @returns {{frac: number, at: number, position: number, sampled_at: number, playing: boolean, secs: number}}
 */
export function ink_at(sample, now, was = null) {
	const at = at_of(now);
	const secs = finite(sample?.secs) && Number(sample.secs) > 0 ? Number(sample.secs) : 0;
	if (!secs) return { frac: 0, at, position: 0, sampled_at: 0, playing: false, secs: 0 };
	const rate = rate_of(sample);
	const playing = !!sample?.playing;
	const position = Math.max(0, Number(sample?.position) || 0);
	// a sample nobody anchored is an intent, not a clock: it does not tick
	const sampled_at = Math.max(0, Number(sample?.sampled_at) || 0);
	const span = (since) => (playing && since > 0 && at > since ? ((at - since) / 1000) * rate : 0);
	const line = (p) => clamp01(p / secs);
	/** where this sample alone puts the head at `now` */
	const sample_at = line(position + span(sampled_at));
	// nothing to carry: the sample's own line *is* the answer
	if (!was) return { frac: sample_at, at, position, sampled_at, playing, secs };
	// **a different span whose head is at its own top is a new line** — see the note at
	// the top of the file. `secs` is the record the face is drawn against, so `was.frac`
	// of another one is not a number that can be carried; and a sample at the *top* of
	// a span the ink was never drawn in is a track's 0:00, which `@stores/sound::play`
	// publishes — paused — for the frame before the element says *play*. Asked before
	// the pause rule below, because that is the rule it used to die in. Only a head at
	// the top, because a length *refined* for the **same** record mid-playback
	// (`apps/rilti/Bar.svelte:564`: the payload's `secs` replacing the element's
	// `duration`) is a span change too, and its sample is a beat *behind* the drawn
	// head — cutting there is the back-then-forward the pause rule exists to stop.
	if (secs !== was.secs && position < INK_SEEK_S)
		return { frac: sample_at, at, position, sampled_at, playing, secs };
	// the clock's own line, continued from the last frame at the same rate —
	// only from a *playing* answer: a pause is a hold, not a head start
	const carried = clamp01(
		Number(was.frac) + (was.playing ? span(was.at) : 0) / secs,
	);
	// **a pause is a hold, never a rewind** — and there are no frames while paused,
	// so it is decided here, at once, not worked out over `INK_TAU_MS`. A screen's
	// row is a beat: while it played, this page's ink ran past the beat's number,
	// so the beat that says *paused* is behind the drawing — and drawing it would
	// drop the head a beat back and then pull it forward again on the next one
	// (the owner, 2026-11-25: *the cursor jumps back then forward again*).
	if (!playing) {
		const was_at = Number(was.position) || 0;
		// **a number that went *backwards* is a hand on the head** — a scrub shows
		// itself — **but not on the sample the word flipped on**: that row is a pause
		// *word* the box merged onto the screen's last clock sample, which is behind
		// the drawing by however old it was (measured: 5.35 s), and drawing it is the
		// back-then-forward the owner saw. The flip is the one sample where the word is
		// fresh and the number is not; from the next one on, a hand is a hand again.
		if (!was.playing && position < was_at)
			return { frac: sample_at, at, position, sampled_at, playing, secs };
		// …a number that stands still, or lands ahead, leaves the line where it was
		// drawn: the drawing is never carried back to a beat that is older than it
		return { frac: clamp01(Math.max(carried, sample_at)), at, position, sampled_at, playing, secs };
	}
	// **is this sample even the same run?** — asked sample to sample, on the
	// samples' own instants, so a beat that lands a touch early or late, or an
	// element whose events trail its clock, is not read as a scrub
	// the media only moved in the gap if it was *playing* through it: a beat after a
	// pause is not a run that ought to have advanced, and reading it as one would
	// turn the resume into a scrub back to where the sound stopped
	const gap = was.playing && was.sampled_at > 0 && sampled_at > was.sampled_at ? ((sampled_at - was.sampled_at) / 1000) * rate : 0;
	const expected = (Number(was.position) || 0) + gap;
	if (Math.abs(position - expected) >= INK_SEEK_S)
		return { frac: sample_at, at, position, sampled_at, playing, secs };
	// …and otherwise it *pulls*: close the gap over `INK_TAU_MS`, forwards only
	const k = 1 - Math.exp(-Math.max(0, at - at_of(was.at)) / INK_TAU_MS);
	const frac = clamp01(Math.max(carried, carried + (sample_at - carried) * k));
	return { frac, at, position, sampled_at, playing, secs };
}
