import { fetchE } from "@utils/network";
import { get, writable } from "svelte/store";

/**
 * vreji's room store — the four endpoints (`docs/ui/vreji.md`: "four, each
 * pulling real weight"), the chip/window state that lives in the URL, and
 * the 30-second heartbeat every band shares.
 *
 * All timestamps are **seconds** since UNIX epoch.
 */

const API = "/vreji";

export const actions = {
	/** The verdict: state, headline, reasons, and the rows the table shows. */
	safety: () => fetchE(`${API}/safety`).then((v) => v.json()),
	/** ip-log counts: `{from, to, period, groups: {name: {count, first_time, last_time, buckets?}}}`. */
	query: (query = {}) =>
		fetchE(`${API}/query`, { query }).then((v) => v.json()),
	/** node-record series: `{from, to, period, groups: {name: {buckets}}}`. */
	series: (query = {}) =>
		fetchE(`${API}/series`, { query }).then((v) => v.json()),
	/** The raw feed, newest first; `before` is an inclusive cursor. */
	records: (query = {}) =>
		fetchE(`${API}/records`, { query }).then((v) => v.json()),
};

/**
 * The windows the strip offers. `span` 0 is "all time"; `period` is the
 * bucket width the window asks for (the server widens it past its cap and
 * says which it used); `noun`/`stretch` are how the panels say it.
 */
export const WINDOWS = {
	"24h": { span: 86400, period: 3600, noun: "today", stretch: "day" },
	"7d": {
		span: 7 * 86400,
		period: 6 * 3600,
		noun: "this week",
		stretch: "week",
	},
	"30d": {
		span: 30 * 86400,
		period: 86400,
		noun: "this month",
		stretch: "month",
	},
	all: { span: 0, period: 86400, noun: "all time", stretch: "time" },
};
const DEFAULT_WINDOW = "7d";

// ---------- the chips and the window, mirrored in the URL ----------

function read_url() {
	const p = new URLSearchParams(location.search);
	const chips = {};
	for (const k of ["key", "user", "ip", "id"]) {
		const v = p.get(k);
		if (v) chips[k] = v;
	}
	const w = p.get("w");
	return { window: WINDOWS[w] ? w : DEFAULT_WINDOW, chips };
}

/** `{window, chips: {key?, user?, ip?, id?}}` — one value per kind. */
export const view$ = writable(read_url());

function set_view(v) {
	const p = new URLSearchParams();
	if (v.window !== DEFAULT_WINDOW) p.set("w", v.window);
	for (const [k, val] of Object.entries(v.chips)) p.set(k, val);
	const q = p.toString();
	history.pushState(
		null,
		"",
		`${location.pathname}${q ? "?" + q : ""}${location.hash}`,
	);
	view$.set(v);
}

export const set_window = (w) => set_view({ ...get(view$), window: w });

/** Every name in every panel adds one; an active chip removes itself. */
export function add_chip(kind, value) {
	const v = get(view$);
	const chips = { ...v.chips };
	if (chips[kind] === value) {
		delete chips[kind];
	} else {
		// one scope at a time: a user chip retires the ip chip, and back
		if (kind === "user") delete chips.ip;
		if (kind === "ip") delete chips.user;
		chips[kind] = value;
	}
	set_view({ ...v, chips });
}

export function drop_chip(kind) {
	const v = get(view$);
	const chips = { ...v.chips };
	delete chips[kind];
	set_view({ ...v, chips });
}

window.addEventListener("popstate", () => view$.set(read_url()));

/** Ticks every 30s while the tab is visible — the bands refetch on it. */
export const refresh$ = writable(0);
setInterval(() => {
	if (document.visibilityState === "visible") refresh$.update((n) => n + 1);
}, 30_000);
document.addEventListener("visibilitychange", () => {
	if (document.visibilityState === "visible") refresh$.update((n) => n + 1);
});

// ---------- little helpers the panels share ----------

export const now_s = () => Math.floor(Date.now() / 1000);

/** The window as endpoint params: `from` (0 = all time) and the bucket width. */
export function window_params(w) {
	const def = WINDOWS[w] ?? WINDOWS[DEFAULT_WINDOW];
	return { from: def.span ? now_s() - def.span : 0, period: def.period };
}

const format_label = (secs, period) => {
	const t = new Date(secs * 1000);
	const p = (n) => String(n).padStart(2, "0");
	if (period < 3600) return `${p(t.getHours())}:${p(t.getMinutes())}`;
	if (period < 86400) return `${p(t.getHours())}:00`;
	if (period < 604800)
		return t.toLocaleDateString(undefined, { weekday: "short" });
	return t.toLocaleDateString(undefined, { month: "short", day: "numeric" });
};

/** Chart labels for a bucket vector that starts at `from`. */
export const bucket_labels = (from, period, count) =>
	Array.from({ length: count }, (_, i) =>
		format_label(from + i * period, period),
	);

/** "Aug 21, 14:03" — a mark's when. */
export const mark_time = (secs) => {
	const t = new Date(secs * 1000);
	return `${t.toLocaleDateString(undefined, {
		month: "short",
		day: "numeric",
	})}, ${t.toLocaleTimeString(undefined, {
		hour: "2-digit",
		minute: "2-digit",
	})}`;
};

/** "Aug 21" — a ceremony's day. */
export const day_pretty = (secs) =>
	new Date(secs * 1000).toLocaleDateString(undefined, {
		month: "short",
		day: "numeric",
	});
