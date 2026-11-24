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
 * **Paused is a number, not a clock.** `playing` is the caller's fact
 * (`@stores/sound`'s element, or the row's own state), and a paused sample does
 * not advance: the face costs no frames at all, exactly as it did before.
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
 * the next `was` — carry it, and nothing else, between frames.
 *
 * Pure: no clock of its own, no DOM, no store. `now` is passed in, so every
 * cell below runs on a fixed clock.
 *
 * @param {{position: number, secs: number, playing: boolean, sampled_at: number, rate?: number}} sample
 * @param {number} now the page clock, ms — the same clock `sampled_at` is on
 * @param {{frac: number, at: number, position: number, sampled_at: number, playing: boolean}|null} was
 * @returns {{frac: number, at: number, position: number, sampled_at: number, playing: boolean}}
 */
export function ink_at(sample, now, was = null) {
	const at = at_of(now);
	const secs = finite(sample?.secs) && Number(sample.secs) > 0 ? Number(sample.secs) : 0;
	if (!secs) return { frac: 0, at, position: 0, sampled_at: 0, playing: false };
	const rate = rate_of(sample);
	const playing = !!sample?.playing;
	const position = Math.max(0, Number(sample?.position) || 0);
	// a sample nobody anchored is an intent, not a clock: it does not tick
	const sampled_at = Math.max(0, Number(sample?.sampled_at) || 0);
	const span = (since) => (playing && since > 0 && at > since ? ((at - since) / 1000) * rate : 0);
	const line = (p) => clamp01(p / secs);
	/** where this sample alone puts the head at `now` */
	const sample_at = line(position + span(sampled_at));
	// nothing to carry, or a paused sample: the number *is* the answer
	if (!was || !playing) return { frac: sample_at, at, position, sampled_at, playing };
	// the clock's own line, continued from the last frame at the same rate —
	// only from a *playing* answer: a pause is a hold, not a head start
	const carried = clamp01(
		Number(was.frac) + (was.playing ? span(was.at) : 0) / secs,
	);
	// **is this sample even the same run?** — asked sample to sample, on the
	// samples' own instants, so a beat that lands a touch early or late, or an
	// element whose events trail its clock, is not read as a scrub
	const gap = was.sampled_at > 0 && sampled_at > was.sampled_at ? ((sampled_at - was.sampled_at) / 1000) * rate : 0;
	const expected = (Number(was.position) || 0) + gap;
	if (Math.abs(position - expected) >= INK_SEEK_S) return { frac: sample_at, at, position, sampled_at, playing };
	// …and otherwise it *pulls*: close the gap over `INK_TAU_MS`, forwards only
	const k = 1 - Math.exp(-Math.max(0, at - at_of(was.at)) / INK_TAU_MS);
	const frac = clamp01(Math.max(carried, carried + (sample_at - carried) * k));
	return { frac, at, position, sampled_at, playing };
}
