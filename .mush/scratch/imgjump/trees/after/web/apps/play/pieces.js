/**
 * The pieces room's fixtures — today, the run card's faces.
 *
 * A piece is brought here whole: the room stages what the piece **reads**,
 * never a version of it. For the card that is two things (`Ingest.svelte`'s
 * own header): a row in the notification stack, keyed by the run's id, and
 * the box's clock on `$snap$`. The rows below are wire-shaped —
 * `ingest.test.js`'s own `ROW()` (`docs/ingest_status.md` §5), lifted so the
 * room and the suite describe one shape — and every face is canonicalised
 * through the card's own `run_row`, so a face is a row the runs door could
 * really have sent.
 *
 * The faces are the card's whole conversation: the four verdicts, the two
 * shapes a done run's receipt can take, and the two directions the lanes
 * diverge in — the reason the bar is two lanes and not one. Every live row's
 * `seen` is a subtraction of the staged clock, because the quiet line — and
 * nothing else in the card — must never read `Date.now()`.
 */
import { run_row } from "../kurji/ingest.js"

/** The box's clock the room stages, on `$snap$.now` (`snapshot.js`'s
 * `fold_now`), unix seconds. The suite's own "now" — `ingest.test.js`'s
 * `1_790_120_360` — so the room and the tests agree to the second. */
export const BOX_NOW = 1_790_120_360

/** The one run every face shows. One id on purpose: a click **replaces**
 * the same stack entry in place, which is the mechanism the card's header
 * explains (`notifications.ts` keys by the run's id). */
export const RUN = "ingest_1a2b3c_x9y8z7"

const MB = 2 ** 20
const GB = 2 ** 30

/** One run row off the runs door — `ingest.test.js`'s `ROW()`, lifted. */
const ROW = (over = {}) => ({
	run: RUN,
	files: 3412,
	crossing: 1204,
	bytes: 138412032000,
	first: 1758092401,
	last: 1758095998,
	...over,
})

const face = (key, label, over) => ({ key, label, row: run_row(ROW(over)) })

/** The faces, a live run first. A live row carries `seen` — the box's clock
 * at its last door call — since the quiet line is a subtraction of two box
 * stamps and nothing else; a decided row wears no age. */
export const faces = () => [
	face("live", "live — both lanes filling", {
		verdict: "live",
		files: 2130,
		bytes: 74 * GB,
		plan_files: 5000,
		plan_bytes: 200 * GB,
		seen: BOX_NOW - 20,
	}),
	face("quiet", "live — gone quiet", {
		verdict: "live",
		files: 2130,
		bytes: 74 * GB,
		plan_files: 5000,
		plan_bytes: 200 * GB,
		seen: BOX_NOW - 240,
	}),
	face("sent", "sent — no receipt filed", {
		verdict: "sent",
		files: 12,
		bytes: 39 * MB,
		plan_files: 12,
		plan_bytes: 39 * MB,
	}),
	face("stopped", "stopped", {
		verdict: "stopped",
		files: 1240,
		bytes: 61 * GB,
		plan_files: 5000,
		plan_bytes: 200 * GB,
	}),
	face("done", "done — with a receipt", {
		verdict: "done",
		plan_files: 3412,
		plan_bytes: 138412032000,
		receipt: {
			host: "anna-laptop",
			path: "hosts/anna-laptop/.receipts/1a2b3c.txt",
			hash: "ab".repeat(32),
			size: 111,
		},
	}),
	face("done_plain", "done — without one", {
		verdict: "done",
		plan_files: 3412,
		plan_bytes: 138412032000,
	}),
	face("many", "racing — many small files", {
		verdict: "live",
		files: 1240,
		bytes: 184 * MB,
		plan_files: 5000,
		plan_bytes: 2.1 * GB,
		seen: BOX_NOW - 20,
	}),
	face("one", "racing — one big video", {
		verdict: "live",
		files: 0,
		bytes: 1.6 * GB,
		plan_files: 1,
		plan_bytes: 2.1 * GB,
		seen: BOX_NOW - 20,
	}),
]
