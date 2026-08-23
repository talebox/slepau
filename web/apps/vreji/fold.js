/**
 * The ledger's fold — `docs/ui/vreji.md`, "The feed is a ledger, not a packet
 * dump".
 *
 * Raw records read noisy: forty `chunk_view`s by one person is one fact. Runs
 * of consecutive records sharing (key, user, ip) collapse to one line with ×N
 * and the span; tapping unfolds the run.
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

/** "3 min" — how long a folded run took. */
export function span_pretty(secs) {
	if (secs < 60) return `${Math.max(1, Math.round(secs))} sec`;
	if (secs < 3600) return `${Math.round(secs / 60)} min`;
	if (secs < DAY) return `${Math.round(secs / 3600)} hr`;
	return `${Math.round(secs / DAY)} days`;
}
