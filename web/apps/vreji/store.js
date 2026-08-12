import { fetchE } from "@utils/network";
import { writable } from "svelte/store";

/**
 * Vreji's api, namespaced the way every other island's is (`/vreji/…`).
 * Behind its own subdomain door these were bare (`/keys`, `/ips`); the shell
 * proved that was always wrong — the front door routes vreji under `/vreji/`,
 * and so does the subdomain's path shape.
 */
const API = "/vreji";

/**
 * All timestamps in vreji's API are in **seconds** since UNIX epoch.
 * (Exception: GET /:key serializes raw records in nanos,
 * a format shared with samn — don't use it for this UI.)
 */

// Entries are [name, [last_time, count, ...]], sort most recent first
const by_last_time_desc = (a, b) => b[1][0] - a[1][0];
const entries_sorted = (v) => Object.entries(v).sort(by_last_time_desc);

export const actions = {
	keys: () => fetchE(`${API}/keys`).then((v) => v.json()),
	/** Unique service prefixes (auth, chunk, media, ...) derived from /keys */
	services: () =>
		actions
			.keys()
			.then((keys) => [...new Set(keys.map((k) => k.split("_")[0]))].sort()),
	ips: () => fetchE(`${API}/ips`).then((v) => v.json()).then(entries_sorted),
	users: () => fetchE(`${API}/by_user`).then((v) => v.json()).then(entries_sorted),
	/** Most recent records matching {ip, user, id, limit} */
	records: (query = {}) =>
		fetchE(`${API}/anything?${new URLSearchParams(query)}`).then((v) => v.json()),
	stats_data: (query = {}) =>
		fetchE(`${API}/stats?${new URLSearchParams(query)}`)
			.then((v) => v.json())
			.then((v) => {
				const period = query.period ?? 3600;
				const limit = query.limit ?? 24;
				const now = Math.floor(Date.now() / 1000);
				return {
					// Backend buckets are newest-first; charts read oldest -> newest
					labels: Array.from({ length: limit }, (_, i) =>
						format_label(now - (limit - 1 - i) * period, period),
					),
					datasets: Object.entries(v).map(([name, values]) => ({
						name,
						values: values.slice().reverse(),
					})),
				};
			}),
};

const format_label = (secs, period) => {
	const t = new Date(secs * 1000);
	const p = (n) => String(n).padStart(2, "0");
	if (period < 3600) return `${p(t.getHours())}:${p(t.getMinutes())}`;
	if (period < 86400) return `${p(t.getHours())}:00`;
	if (period < 604800)
		return t.toLocaleDateString(undefined, { weekday: "short" });
	return t.toLocaleDateString(undefined, { month: "short", day: "numeric" });
};

/** Selectable bucket periods (seconds), shared by all charts. */
export const PERIODS = [
	[60 * 10, "10m"],
	[3600, "1hr"],
	[3600 * 24, "1d"],
	[3600 * 24 * 7, "1w"],
	[2_629_746, "1M"], // average month
];

const saved_period = Number(localStorage.getItem("period"));
export const period = writable(
	PERIODS.some(([v]) => v === saved_period) ? saved_period : 3600,
);
period.subscribe((v) => localStorage.setItem("period", String(v)));

/** Buckets per chart, picked once at load — no refetch storms on resize. */
export const limit = writable(window.innerWidth < 500 ? 12 : 24);

/** Increment to make every chart and list refetch. */
export const refresh = writable(0);
