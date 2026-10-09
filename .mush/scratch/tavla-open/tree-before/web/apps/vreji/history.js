/**
 * The drawer's machine half, as rules `node --test` can hold
 * (`history.test.js`).
 *
 * `store.js` is a gather — `window`, svelte stores and the shell's aliases sit
 * at its module scope — so no rule inside it can be reached by a test. The
 * same reason `fold.js` and `loop.js` exist; these are the two rules of the
 * second drawer column, and one of them had gone quiet: the seals vanished
 * off the caretaker's screen (see `record_of`).
 *
 * **The marks table is curated.** It names the box's own machinery, and a key
 * absent from it earns no line *on purpose*: `node_disk`'s hourly sample and
 * every human key (`chunk_view`, `auth_login_error`) come back from the same
 * question and are not marks.
 */

/** Services that come up within this window came up together. */
const BOOT_TOGETHER = 120;

/** What a count-mark says. `<service>_boot` is named from its key. */
export const MARKS = {
	pool_seal: "sealed a backup",
	pool_scrub: "scrubbed clean",
	pool_gc: "cleaned up old backups",
	release_update: "the box updated itself",
	release_rollback: "the box rolled an update back",
	// chunk writes this once a note has forked into five conflict copies
	// (`slepau/chunk/src/unhealable.rs`): an edit that keeps forking is work
	// somebody is losing, so it is a mark — the record exists to reach a
	// person, and the raw series is not a person's screen.
	chunk_unhealable: "a note won't heal",
	// `pool_shortfall:<dataset>` is absent deliberately: one key carries both
	// the start of the state and its end (`common/src/init/backup.rs::
	// shortfall_turn`), and a mark is written from a *count* — one text would
	// have to lie about one of the two rows. The state is the checks' line
	// instead, read off each row's own arithmetic (`slepau/vreji/src/safety.rs
	// ::read`), where the amber belongs.
};

/** Marks a caretaker must see in red — lost work, never merely a change. */
export const RED = new Set(["release_rollback", "chunk_unhealable"]);

/**
 * The record a key names.
 *
 * A per-dataset record rides its dataset as the key's own suffix —
 * `pool_seal:<dataset>`, `pool_shortfall:<dataset>`
 * (`common/src/init/backup.rs::dataset_key`) — because a node record's five
 * columns are all `u64` and a dataset is not a number. The table above is
 * keyed by the *record*, so the suffix comes off before the lookup: without
 * this, every seal written since the split loses its mark and the drawer
 * quietly keeps only the scrubs — a screen silently losing the seals, which
 * is the whole of the bug this file was born from.
 */
export const record_of = (key) => key.split(":")[0];

/**
 * The line a key earns on the drawer, or `null` when it is not a mark.
 *
 * The dataset is deliberately **not** named: the row answers *what happened*,
 * and it is two spans — text and time (`Verdict.svelte`) — so a lane would
 * have to ride inside the sentence; and the box's lanes seal minutes apart, so
 * naming each would split one line ("sealed a backup" ×40) into three. Which
 * lane sealed is the ledger's to say, where the chip carries the key whole.
 */
export function mark_of(key) {
	const record = record_of(key);
	const text = MARKS[record];
	return text ? { record, text, red: RED.has(record) } : null;
}

/** The bucket times a count-series actually saw something. */
const times_of = (resp, group = "all") => {
	const g = resp?.groups?.[group];
	if (!g) return [];
	return g.buckets.flatMap((v, i) =>
		v > 0 ? [resp.from + i * resp.period] : [],
	);
};

/**
 * One line per thing the machine did, newest first — with the ledger's
 * folding discipline. Four services rebooting in the same minute is one
 * event ("the box restarted"), and forty seals in a month is one line
 * with ×40: repeats collapse into `{text, time, n}`, keeping the newest
 * time. Red marks never fold into quiet ones (their texts differ).
 */
export function shape_marks(counts, corrupt) {
	const damaged = new Set(times_of(corrupt));
	const boots = [];
	const out = [];
	for (const key of Object.keys(counts?.groups ?? {})) {
		const boot = key.endsWith("_boot") ? key.slice(0, -"_boot".length) : null;
		if (boot) {
			for (const time of times_of(counts, key)) boots.push({ time, boot });
			continue;
		}
		const mark = mark_of(key);
		if (!mark) continue;
		for (const time of times_of(counts, key)) {
			const hurt = mark.record === "pool_scrub" && damaged.has(time);
			out.push({
				time,
				text: hurt ? "a scrub found damage" : mark.text,
				red: hurt || mark.red,
			});
		}
	}
	// The box restarting restarts every service; say it once.
	boots.sort((a, b) => b.time - a.time);
	for (let i = 0; i < boots.length; ) {
		let j = i + 1;
		while (j < boots.length && boots[j - 1].time - boots[j].time <= BOOT_TOGETHER)
			j++;
		const services = new Set(boots.slice(i, j).map((b) => b.boot));
		out.push({
			time: boots[i].time,
			text:
				services.size > 1 ? "the box restarted" : `${boots[i].boot} restarted`,
			red: false,
		});
		i = j;
	}
	out.sort((a, b) => b.time - a.time);
	const folded = [];
	for (const m of out) {
		const last = folded[folded.length - 1];
		if (last && last.text === m.text) last.n += 1;
		else folded.push({ ...m, n: 1 });
	}
	return folded;
}

/**
 * Growth: sealed bytes over 90 days, drawn cumulative.
 *
 * Sentence first, spark second — the shape the whole drawer speaks in. The
 * sentence's total is the pool itself (off the verdict), never the curve's
 * sum: ninety days of new bytes is not the tale's size.
 *
 * **Bytes in the pool and no seal row behind them is said, not hidden.** That
 * is the shape this piece had when the reader still asked for `pool_seal`
 * after the writer had moved to `pool_seal:<dataset>`: the query answered
 * nothing, the piece vanished, and a vanished piece reads exactly like
 * "nothing to show" (`stalled`). A pool with no bytes at all says nothing
 * here: "never sealed" is the seal check's line, one column over, and a box
 * that never sealed shows no empty frames.
 */
export function shape_growth(seals, pool) {
	const sealed = seals?.groups?.all?.buckets ?? [];
	if (!sealed.some((v) => v > 0))
		return pool ? { delta: 0, pool, buckets: [], stalled: pool } : null;
	const cumulative = [];
	sealed.reduce((a, b, i) => (cumulative[i] = a + b), 0);
	return {
		delta: sealed.slice(-30).reduce((a, b) => a + b, 0),
		pool,
		buckets: cumulative,
		stalled: null,
	};
}
