/**
 * The ledger's fold — `docs/ui/vreji.md`, "The feed is a ledger, not a packet
 * dump".
 *
 * Raw records read noisy: forty `chunk_view`s by one person is one fact. Runs
 * of consecutive records sharing (key, user, ip) collapse to one line with ×N
 * and the span; tapping unfolds the run.
 *
 * Runs then group under *hands* (`by_hand`): consecutive runs by one person
 * from one place. Fourteen rows that each restate `rubend  127.0.0.1` are a
 * wall with no shape — and stating them as columns that are usually blank is
 * a table of holes — so who and where become a heading, and the rows under it
 * keep only when, what and how much.
 *
 * **Folding is presentation only.** A run carries its raw rows, unchanged, and
 * the `before=` cursor never sees this — the ledger pages by the *records*,
 * and the fold is only how they're shown. Pure, and its own module, so the one
 * piece of the ledger with a rule in it can be tested without a browser.
 */

const DAY = 86400;

/** Two fetches of one record are two objects; identity is the record. */
export const sig_of = (r) =>
	[r.key, r.time, r.ip, r.user, r.id, r.bytes, r.subject].join("|");

/**
 * Newest-first records into newest-first runs.
 *
 * Consecutive only — a run is a stretch of the ledger, not a group-by. Two
 * separate visits by the same person stay two lines, which is the fact: one
 * person came twice.
 *
 * @returns `[{id, key, user, ip, from, to, rows}]`, `to` the newest record in
 * the run and `from` the oldest.
 */
export function fold(rows) {
	const out = [];
	for (const r of rows) {
		const run = out[out.length - 1];
		if (run && run.key === r.key && run.user === r.user && run.ip === r.ip) {
			run.rows.push(r);
			// Rows arrive newest first, so this walks the run's start backwards.
			run.from = r.time;
		} else {
			out.push({
				id: sig_of(r),
				key: r.key,
				user: r.user,
				ip: r.ip,
				to: r.time,
				from: r.time,
				rows: [r],
			});
		}
	}
	return out;
}

/**
 * Newest-first runs into hands: `[{user, ip, runs}]`.
 *
 * A hand is consecutive runs sharing (user, ip) — a visit, more or less.
 * The ledger prints it as a heading over its rows. Consecutive only, like
 * the fold: two separate visits by one person stay two hands.
 */
export function by_hand(runs) {
	const out = [];
	for (const run of runs) {
		const g = out[out.length - 1];
		if (g && g.user === run.user && g.ip === run.ip) g.runs.push(run);
		else out.push({ user: run.user, ip: run.ip, runs: [run] });
	}
	return out;
}

/**
 * Newest-first runs into day groups: `[{day, runs}]`.
 *
 * The ledger's spine. A column of "1 m / 8 m / 15 m ago" is soup — every
 * stamp shaped the same, none anchoring anything — so the ledger reads like
 * a statement instead: a day heading, clock times under it. `day_of` is
 * injected (a timezone is the component's business, not this module's).
 */
export function by_day(runs, day_of) {
	const out = [];
	for (const run of runs) {
		const day = day_of(run.to);
		const g = out[out.length - 1];
		if (g && g.day === day) g.runs.push(run);
		else out.push({ day, runs: [run] });
	}
	return out;
}

/**
 * How much a run weighs on the page.
 *
 * Most of an honest log is read churn — gets, views, the room logging its
 * own reads — and none of it is what anyone opens a ledger for. It fades
 * back ("quiet"), errors come forward ("loud"), and everything that
 * changed something — writes, arrivals, ceremonies — stands in front
 * ("norm"). Presentation only: nothing is hidden, dimmed is still there.
 */
export const weight_of = (key) =>
	/_error$/.test(key)
		? "loud"
		: /(_get|_view|_query|_list)$/.test(key)
		? "quiet"
		: "norm";

/** "3 min" — how long a folded run took. */
export function span_pretty(secs) {
	if (secs < 60) return `${Math.max(1, Math.round(secs))} sec`;
	if (secs < 3600) return `${Math.round(secs / 60)} min`;
	if (secs < DAY) return `${Math.round(secs / 3600)} hr`;
	return `${Math.round(secs / DAY)} days`;
}
