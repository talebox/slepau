import { fetchE } from "@utils/network";
import { plural } from "@utils/utils";
import { door_of } from "@stores/registry";
import { get, writable } from "svelte/store";
import { create_loop } from "./loop.js";

/**
 * vreji's room store — `docs/ui/vreji.md`.
 *
 * **One gather.** The room used to be three bands with three fetch loops,
 * three error lines and three "Asking the log…"s, which is why it read as
 * three apps sharing a scrollbar. Here a view change runs *one* orchestrated
 * load and each panel renders its slice: one error surface, one first-paint
 * moment, and one place the request budget can be enforced.
 *
 * **The budget is nine.** A paint asks: the verdict, four Alive questions,
 * three watchman lenses, one ledger page. The verdict's *history* is not in
 * it — it lives behind the drawer, loads when the drawer opens, and only
 * repolls while it's open. Details on demand, literally.
 *
 * **A repaint never blanks.** `room$.data` holds the last good gather while
 * the next one is in flight; `room$.first` is true only until the very first
 * one lands. Loading lines and the atoms threshold key off `first`, never off
 * "a fetch is happening".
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

const DAY = 86400;
/** The ledger's page. Folded runs collapse most of it, so a hundred raw
 * rows still reads short. */
export const LEDGER_PAGE = 100;

/**
 * The windows the control surface offers. `span` 0 is "all time"; `period` is
 * the bucket width the window asks for (the server widens it past its cap and
 * says which it used); `noun`/`stretch` are how the room says it.
 */
export const WINDOWS = {
	"24h": { span: DAY, period: 3600, noun: "today", stretch: "day" },
	"7d": { span: 7 * DAY, period: 6 * 3600, noun: "this week", stretch: "week" },
	"30d": { span: 30 * DAY, period: DAY, noun: "this month", stretch: "month" },
	all: { span: 0, period: DAY, noun: "all time", stretch: "time" },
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

const is_clean = (v) =>
	v.window === DEFAULT_WINDOW && !Object.keys(v.chips).length;

/**
 * One history entry per filter session: the first change away from the
 * clean room pushes, every further chip/window tap replaces. One
 * back-press returns to the unfiltered room, a second leaves the island —
 * back never has to walk every chip ever tapped.
 */
let in_session = !is_clean(read_url());

function set_view(v) {
	const p = new URLSearchParams();
	if (v.window !== DEFAULT_WINDOW) p.set("w", v.window);
	for (const [k, val] of Object.entries(v.chips)) p.set(k, val);
	const q = p.toString();
	const url = `${location.pathname}${q ? "?" + q : ""}${location.hash}`;
	if (in_session) history.replaceState(null, "", url);
	else history.pushState(null, "", url);
	in_session = true;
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

window.addEventListener("popstate", () => {
	const v = read_url();
	// Back to the clean room ends the session; the next filter pushes anew.
	in_session = !is_clean(v);
	view$.set(v);
});

/**
 * The room's loop: one tick every 30 s while the tab is visible, and one when
 * the tab comes back. The rule and the release live in `loop.js`, where
 * `node --test` can hold them; the heartbeat itself is module-level and never
 * stops, which costs nothing — after `stop()` it has no subscriber left to
 * wake (see `Index.svelte`'s destroy contract, and the audit's V1: this used
 * to keep asking the log nine questions every 30 s, forever).
 */
const poll = create_loop({
	is_visible: () => document.visibilityState === "visible",
});
const refresh$ = writable(0);
setInterval(() => {
	if (poll.tickable()) refresh$.update((n) => n + 1);
}, 30_000);
document.addEventListener("visibilitychange", () => {
	if (poll.tickable()) refresh$.update((n) => n + 1);
});

// ---------- little helpers the panels share ----------

export const now_s = () => Math.floor(Date.now() / 1000);

/** The window as endpoint params: `from` (0 = all time) and the bucket width. */
function window_params(w) {
	const def = WINDOWS[w] ?? WINDOWS[DEFAULT_WINDOW];
	return { from: def.span ? now_s() - def.span : 0, period: def.period };
}

const format_label = (secs, period) => {
	const t = new Date(secs * 1000);
	const p = (n) => String(n).padStart(2, "0");
	if (period < 3600) return `${p(t.getHours())}:${p(t.getMinutes())}`;
	if (period < DAY) return `${p(t.getHours())}:00`;
	if (period < 7 * DAY)
		return t.toLocaleDateString(undefined, { weekday: "short" });
	return t.toLocaleDateString(undefined, { month: "short", day: "numeric" });
};

/** Chart labels for a bucket vector that starts at `from`. */
const bucket_labels = (from, period, count) =>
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

/** "Aug 21" — a ledger day rule's label. */
export const day_pretty = (secs) =>
	new Date(secs * 1000).toLocaleDateString(undefined, {
		month: "short",
		day: "numeric",
	});



/**
 * The `/records` filters for the current view. The gather takes the first
 * page with them; the ledger walks older pages with the same ones, so what
 * unfolds below the fold is the same question the room is asking.
 */
export const record_params = (view) => ({
	...view.chips,
	from: window_params(view.window).from,
});

const by_count_desc = (a, b) => b[1].count - a[1].count;
/** Group entries without the server's "other" roll-up. */
const real = (groups) =>
	Object.entries(groups ?? {}).filter(([n]) => n !== "other");

// ---------- the gather ----------

/**
 * Human phrasing per error key, [one, many] — "1 failed edit", never
 * "1 failed edits". An unknown key renders as the key.
 */
const PHRASES = {
	auth_login_error: ["failed login", "failed logins"],
	auth_register_error: ["failed signup", "failed signups"],
	auth_invite_peek_error: ["invite recon", "invite recon"],
	auth_invite_redeem_error: [
		"failed invite redemption",
		"failed invite redemptions",
	],
	media_post_error: ["failed upload", "failed uploads"],
	chunk_edit_error: ["failed edit", "failed edits"],
};

/**
 * `{first, stale, err, data}` — the whole room, one shape.
 *
 * `first` is true only until the very first gather lands: it is what the
 * loading line and the atoms threshold key off, so neither can re-perform on
 * a repoll. `stale` says the paint on screen no longer answers the question
 * being asked — set by a chip or window change, never by the heartbeat, which
 * asks the same question again and has nothing to dim.
 */
export const room$ = writable({
	first: true,
	stale: false,
	err: "",
	data: null,
});

let token = 0;
async function load(view, asked_anew) {
	const mine = ++token;
	if (asked_anew) room$.update((r) => ({ ...r, stale: !r.first }));
	try {
		const data = await gather(view);
		if (mine !== token) return;
		room$.set({ first: false, stale: false, err: "", data });
	} catch (err) {
		if (mine !== token) return;
		// The old paint holds: an error is a line, never an empty room.
		room$.update((r) => ({ ...r, stale: false, err }));
	}
}

async function gather(view) {
	const def = WINDOWS[view.window] ?? WINDOWS[DEFAULT_WINDOW];
	// Flat for the lenses that only want counts, bucketed for the canvas.
	const flat = record_params(view);
	const win = { ...flat, period: def.period };

	const [
		safety,
		visits,
		services,
		people,
		visitors,
		fails,
		fail_ips,
		faces,
		records,
	] = await Promise.all([
		// The verdict degrades on its own: an unreachable log is a state of
		// our knowledge, not of the family's data, and it has a line for it.
		actions.safety().catch(() => null),
		// Flat: the sentence only needs the window's totals — the bar chart
		// owns the shape (the story's spark went with it).
		actions.query({ ...flat, group: "none" }),
		actions.query({ ...win, group: "service", top: 8 }),
		actions.query({ ...win, group: "user", top: 8 }),
		actions.query({ ...win, group: "ip", top: 8 }),
		actions.query({ ...flat, key: "%_error", group: "key" }),
		actions.query({ ...flat, key: "%_error", group: "ip", top: 8 }),
		// All-time, no buckets, no top: `first_time` is the fact the new-faces
		// lens reads, and a brand-new face with one record is exactly the
		// group a top=N fold would roll into "other".
		actions.query({ ...view.chips, group: "ip" }),
		actions.records({ ...flat, limit: LEDGER_PAGE }),
	]);

	// Sorted once, read by both the head and the canvas.
	const svc = real(services.groups).sort(by_count_desc);
	const ppl = real(people.groups).sort(by_count_desc);
	const ips = real(visitors.groups).sort(by_count_desc);

	return {
		verdict: safety,
		...shape_story(view, def, visits, svc, ppl, people.groups.other),
		...shape_canvas(services, svc, ppl, ips, {
			services: services.groups.other,
			people: people.groups.other,
			visitors: visitors.groups.other,
		}),
		...shape_watch(view, def, fails, fail_ips, faces),
		records,
	};
}

/** The third head line: the story sentence. The bar chart owns the shape. */
function shape_story(view, def, visits, svc, ppl, more_people) {
	const all = visits.groups.all ?? { count: 0 };

	if (!all.count) {
		return {
			story: null,
			story_zero:
				view.window === "all"
					? "Nobody's been by yet."
					: `Nobody's been by ${def.noun}.`,
		};
	}

	// "9+"-style honesty: an "other" group means the list goes on.
	const count = more_people ? `${ppl.length + 1}+` : `${ppl.length}`;
	const word = !more_people && ppl.length === 1 ? "person" : "people";
	// busy/quiet is a per-day rate over the window the server anchored.
	const days = Math.max((visits.to - visits.from) / DAY, 1);
	const busy = all.count / days >= 20;

	return {
		story: {
			pre:
				view.window === "all"
					? "Your box so far — "
					: `Your box had ${busy ? "a busy" : "a quiet"} ${def.stretch} — `,
			people: `${count} ${word}`,
			visits: plural(all.count, "visit"),
			top_app: svc[0]?.[0],
			top_user: ppl.length > 1 ? ppl[0][0] : null,
		},
		story_zero: null,
	};
}

/**
 * The canvas: the activity paint and the three row lists.
 *
 * A panel earns its frame by adding rows the head didn't already say — a
 * one-person box gets no people panel, because the story sentence already
 * named them. `show` is that judgement, made once, here.
 */
function shape_canvas(services, svc, ppl, ips, other) {
	const groups = Object.entries(services.groups);
	const len = Math.max(0, ...groups.map(([, g]) => g.buckets?.length ?? 0));

	return {
		activity: len
			? {
					labels: bucket_labels(services.from, services.period, len),
					datasets: groups.map(([name, g]) => ({
						name,
						values: g.buckets ?? [],
					})),
			  }
			: null,
		people: { rows: ppl, other: other.people, show: ppl.length > 1 },
		visitors: { rows: ips, other: other.visitors, show: ips.length > 1 },
		services: { rows: svc, other: other.services, show: svc.length > 1 },
	};
}

/**
 * The second head line: the watchman's two derived lenses — failures and
 * new faces. Ceremonies are not a lens anymore: they were already in the
 * ledger as `auth_*` rows, and the watchman saying them again was the same
 * fact twice.
 */
function shape_watch(view, def, fails, fail_ips, faces) {
	// "All time" has no window edge; faces read as "lately".
	const start =
		view.window === "all"
			? now_s() - 30 * DAY
			: window_params(view.window).from;

	const new_faces = real(faces.groups)
		.filter(([, g]) => g.first_time >= start)
		.sort((a, b) => b[1].first_time - a[1].first_time);

	const failures = real(fails.groups)
		.sort(by_count_desc)
		.map(([key, g]) => {
			const [one, many] = PHRASES[key] ?? [key, key];
			return [key, g, g.count === 1 ? one : many];
		});

	return {
		watch: {
			failures,
			failure_ips: real(fail_ips.groups).sort(by_count_desc),
			face_set: new Set(new_faces.map(([n]) => n)),
			new_faces,
			noun: view.window === "all" ? "lately" : def.noun,
			quiet: !failures.length && !new_faces.length,
		},
	};
}

let last_view;

/**
 * Starts the room's one loop: a view change or the heartbeat runs one gather.
 *
 * Called by the room once it is past the gate, not at import — an island's
 * store is imported before anyone has been asked who they are, and a room
 * nobody may enter should not be asking the log anything. `hold` refuses a
 * second hold, so a room that is already on screen can't be doubled.
 */
export function start() {
	poll.hold((keep) => {
		keep(
			view$.subscribe((v) => {
				last_view = v;
				load(v, true);
			}),
		);
		// `refresh$` starts at 0 and only ever counts up, so the tick that isn't
		// one — svelte's replay of the current value on subscribe — is skipped.
		keep(refresh$.subscribe((n) => n && last_view && load(last_view, false)));
		// The history is hours and days wide; it repolls only while it's on screen.
		keep(refresh$.subscribe((n) => n && get(history$).open && load_history()));
	});
}

/**
 * Releases it — `Room` calls this from `onDestroy`, and only `Room` can know
 * the moment the room stops being looked at.
 *
 * After this the log hears from a vreji nobody is looking at exactly never:
 * the loop's subscriptions are gone, so the heartbeat has nobody to wake
 * (docs/ui/audit_apps.md, V1 — it used to be nine requests every 30 s for the
 * rest of the page's life). `start()` holds the loop again on the next
 * mount, because the island can be crossed back to.
 */
export function stop() {
	poll.stop();
	last_view = undefined;
}

// ---------- the drawer's history, on demand ----------

/** What a count-mark says. `<service>_boot` is named from its key. */
const MARKS = {
	pool_seal: "sealed a backup",
	pool_scrub: "scrubbed clean",
	pool_gc: "cleaned up old backups",
	release_update: "the box updated itself",
	release_rollback: "the box rolled an update back",
};
const RED = new Set(["release_rollback"]);

/** `{open, loading, err, data}` — the verdict drawer's second half. */
export const history$ = writable({
	open: false,
	loading: false,
	err: "",
	data: null,
});

export function toggle_history(open) {
	history$.update((h) => ({ ...h, open }));
	if (open) load_history();
}

let history_token = 0;
async function load_history() {
	const mine = ++history_token;
	history$.update((h) => ({ ...h, loading: true }));
	try {
		const data = await gather_history();
		if (mine !== history_token) return;
		history$.update((h) => ({ ...h, loading: false, err: "", data }));
	} catch (err) {
		if (mine !== history_token) return;
		history$.update((h) => ({ ...h, loading: false, err }));
	}
}

/** The bucket times a count-series actually saw something. */
const times_of = (resp, group = "all") => {
	const g = resp?.groups?.[group];
	if (!g) return [];
	return g.buckets.flatMap((v, i) =>
		v > 0 ? [resp.from + i * resp.period] : [],
	);
};

async function gather_history() {
	const now = now_s();
	const pool = get(room$).data?.verdict?.disk?.pool_bytes;
	// Five questions, each a different one. The count-marks used to be six
	// calls; `group=key` makes them one, and names each boot by its service
	// for free. The scrub-corrupt check keeps its own — `agg=max` is not the
	// same question as "did it run".
	const [beacons, seals, disk, counts, corrupt, breakdown] = await Promise.all([
		actions.series({
			key: "fed_beacon",
			group: "col0",
			agg: "count",
			period: 3600,
			from: now - 7 * DAY,
		}),
		actions.series({
			key: "pool_seal",
			agg: "sum",
			col: 3,
			period: DAY,
			from: now - 90 * DAY,
		}),
		actions.series({
			key: "node_disk",
			agg: "last",
			col: 0,
			period: 21600,
			from: now - 30 * DAY,
		}),
		actions.series({
			key: "%",
			group: "key",
			agg: "count",
			period: 3600,
			from: now - 30 * DAY,
		}),
		actions.series({
			key: "pool_scrub",
			agg: "max",
			col: 2,
			period: 3600,
			from: now - 30 * DAY,
		}),
		// What's taking the space — kurji's door, admins only. A refusal or a
		// silence just means the piece doesn't render, like every other piece.
		fetchE(`${door_of("kurji")}/breakdown`)
			.then((v) => v.json())
			.catch(() => null),
	]);

	return {
		lanes: Object.entries(beacons.groups)
			.map(([name, g]) => ({ name, values: g.buckets }))
			.sort((a, b) => a.name.localeCompare(b.name)),
		lane_labels: (beacons.groups[Object.keys(beacons.groups)[0]]?.buckets ?? [])
			.map((_, i) => mark_time(beacons.from + i * beacons.period)),
		growth: shape_growth(seals, pool),
		disk: shape_disk(disk),
		space: shape_space(breakdown, pool),
		marks: shape_marks(counts, corrupt),
	};
}

/** How many people or machines the folded table names before "…and N more". */
export const SPACE_CAP = 4;

/**
 * What's taking the space: kurji's breakdown plus the backup pool, shaped
 * for a sentence and a folded table. `null` when there's nothing to say —
 * the piece renders only when its data exists, like its neighbours.
 */
function shape_space(b, pool) {
	if (!b?.places) return null;
	// The server's field names are the tier's (gallery/stowed); the words a
	// verdict says are the places people know — uploads, and the attic.
	const places = [
		["uploads", b.places.gallery?.size ?? 0, b.places.gallery?.count],
		["attic files", b.places.stowed?.size ?? 0, b.places.stowed?.count],
		["conversions", b.places.conversions?.size ?? 0],
	];
	if (pool != null) places.push(["backups", pool]);
	places.sort((x, y) => y[1] - x[1]);
	const [top_place, top_size] = places[0];
	if (!top_size) return null;
	const machines = (b.machines ?? [])
		.slice()
		.sort((x, y) => (y.size ?? 0) - (x.size ?? 0));
	const people = (b.people ?? [])
		.map((p) => ({
			user: p.user,
			size: (p.gallery_size ?? 0) + (p.stowed_size ?? 0),
		}))
		.sort((x, y) => y.size - x.size);
	return { top_place, top_size, top_machine: machines[0]?.host, places, people, machines };
}

/**
 * Growth: sealed bytes over 90 days, drawn cumulative.
 *
 * Sentence first, spark second — the shape the whole drawer speaks in. The
 * sentence's total is the pool itself (off the verdict), never the curve's
 * sum: ninety days of new bytes is not the tale's size.
 */
function shape_growth(seals, pool) {
	const sealed = seals?.groups?.all?.buckets ?? [];
	if (!sealed.reduce((a, b) => a + b, 0)) return null;
	const cumulative = [];
	sealed.reduce((a, b, i) => (cumulative[i] = a + b), 0);
	return {
		delta: sealed.slice(-30).reduce((a, b) => a + b, 0),
		pool,
		buckets: cumulative,
	};
}

/** Disk: free bytes over 30 days. Nulls are gaps — never painted as zero. */
function shape_disk(disk) {
	const free = disk?.groups?.all?.buckets ?? [];
	const pts = free.map((v, i) => (v == null ? null : [i, v])).filter(Boolean);
	if (!pts.length) return null;
	const [first_i, first_v] = pts[0];
	const [last_i, last_v] = pts[pts.length - 1];
	const months = ((last_i - first_i) * disk.period) / (30 * DAY);
	const per_month = months >= 0.25 ? (last_v - first_v) / months : 0;
	return {
		free: last_v,
		// Under half a gig a month is noise, not a trend worth a sentence.
		per_month: Math.abs(per_month) < 512 * 1024 * 1024 ? 0 : per_month,
		steady: pts.length > 1,
		buckets: free,
	};
}

/** Services that come up within this window came up together. */
const BOOT_TOGETHER = 120;

/**
 * One line per thing the machine did, newest first — with the ledger's
 * folding discipline. Four services rebooting in the same minute is one
 * event ("the box restarted"), and forty seals in a month is one line
 * with ×40: repeats collapse into `{text, time, n}`, keeping the newest
 * time. Red marks never fold into quiet ones (their texts differ).
 */
function shape_marks(counts, corrupt) {
	const damaged = new Set(times_of(corrupt));
	const boots = [];
	const out = [];
	for (const key of Object.keys(counts?.groups ?? {})) {
		const boot = key.endsWith("_boot") ? key.slice(0, -"_boot".length) : null;
		if (boot) {
			for (const time of times_of(counts, key)) boots.push({ time, boot });
			continue;
		}
		const text = MARKS[key];
		if (!text) continue;
		for (const time of times_of(counts, key)) {
			const hurt = key === "pool_scrub" && damaged.has(time);
			out.push({
				time,
				text: hurt ? "a scrub found damage" : text,
				red: hurt || RED.has(key),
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
