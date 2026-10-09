/**
 * The verdict screen's copy, held (docs/ui/vreji.md, "Safe — the verdict and
 * its history"; promises.toml promise 15, "safety is one screen").
 *
 * The payloads below are the shapes `slepau/vreji/src/safety.rs` serializes,
 * field for field, from the fixtures in its own tests — the record columns
 * each one writes are named beside it. `NOW` is that suite's `NOW`. Nothing
 * here reads a clock, a network or a browser: what is pinned is the mapping
 * from the payload to what the room says.
 */
import test from "node:test";
import assert from "node:assert/strict";

import { UNKNOWN, checklist_of, disk_row, dot_of, line_of } from "./verdict.js";

const NOW = 1_000_000;

// ── the payloads (`safety.rs::tests`) ────────────────────────────────────

/** `pool_seal:<dataset>` at NOW-30: [seq, chunks, new, bytes, took] */
const seal = (at = NOW - 30) => ({
	dataset: "auth",
	at,
	age_secs: NOW - at,
	seq: 12,
	chunks: 900,
	new_chunks: 3,
	bytes: 40_000,
	took_secs: 1,
});

/** `pool_scrub` at NOW-3600: [checked, bytes, corrupt, took] */
const scrub = (at = NOW - 3600, corrupt = 0) => ({
	at,
	age_secs: NOW - at,
	checked: 900,
	bytes: 5_000_000,
	corrupt,
	took_secs: 4,
});

/** `pool_gc` at NOW-3600: [kept, dropped, marked, swept, freed] */
const gc = {
	at: NOW - 3600,
	age_secs: 3600,
	heads_kept: 8,
	heads_dropped: 2,
	marked: 900,
	swept: 11,
	bytes_freed: 90_000,
};

/** `pool_shortfall:<dataset>` at NOW-30: [seq, wanted, have, copies, households] */
const shortfall = {
	dataset: "auth",
	at: NOW - 30,
	age_secs: 30,
	seq: 12,
	wanted: 2,
	have: 1,
	copies: 1,
	households: 1,
};

/** `fed_k_health` at NOW-60: [checked, short, worst copies, wanted, households] */
const k_health = (over = {}) => ({
	at: NOW - 60,
	age_secs: 60,
	checked: 900,
	short: 0,
	worst_copies: 2,
	wanted: 2,
	households: 2,
	heal: null,
	...over,
});

/** A pool of one: no beacons, so the three federation columns are silent. */
const quiet = {
	conflicts: { copies: 0, last_at: null },
	k_health: null,
	replicas: [],
	builds: null,
};

/** `green_is_sealed_recently_scrubbed_clean_and_satisfied` */
const green = () => ({
	state: "green",
	headline: "Your family's data is safe.",
	reasons: [],
	checks: [
		{ id: "seal", state: "green" },
		{ id: "scrub", state: "green" },
		{ id: "spread", state: "green" },
	],
	seal: seal(),
	scrub: scrub(),
	gc,
	shortfall: null,
	disk: null,
	...quiet,
});

/** `amber_is_one_household_and_says_so` */
const one_household = () => ({
	...green(),
	state: "amber",
	headline: "One household.",
	reasons: [
		"One household. Your backups are sealed and verified, but the only copy lives in this one home; the policy asks for 2 across separate households. That is fire safety, not data safety — until a second household joins, keep a sealed export somewhere else.",
	],
	checks: [
		{ id: "seal", state: "green" },
		{ id: "scrub", state: "green" },
		{ id: "spread", state: "amber" },
	],
	shortfall,
});

/** `a_node_with_no_records_is_amber_not_green` — and its "Worth a look." */
const no_records = () => ({
	state: "amber",
	headline: "Worth a look.",
	reasons: [
		"Nothing has been verified yet — the first scrub runs a day after this box starts.",
		"Nothing has been sealed yet. Either this box has no pool, or it hasn't finished its first backup.",
	],
	checks: [
		{ id: "seal", state: "amber" },
		{ id: "scrub", state: "amber" },
	],
	seal: null,
	scrub: null,
	gc: null,
	shortfall: null,
	disk: null,
	...quiet,
});

/** `red_is_a_corrupt_blob_with_an_honest_remedy` */
const damaged = () => ({
	...one_household(),
	state: "red",
	headline: "Something in the pool is damaged.",
	reasons: [
		"1 of 900 sealed files failed checksum verification. Restore those from a sealed export — healing needs a second household, and there is none to heal from.",
		"One household. Your backups are sealed and verified, but the only copy lives in this one home; the policy asks for 2 across separate households. That is fire safety, not data safety — until a second household joins, keep a sealed export somewhere else.",
	],
	checks: [
		{ id: "seal", state: "green" },
		{ id: "scrub", state: "red" },
		{ id: "spread", state: "amber" },
	],
	scrub: scrub(NOW - 60, 1),
});

/** `two_households_on_copies_two_stays_amber` */
const no_spare = () => ({
	...green(),
	state: "amber",
	headline: "Nowhere to heal.",
	reasons: [
		"Every sealed file has its 2 copies, one per household — but 2 households is all there is. A fire in one leaves a single copy and nowhere to heal it back to. A third household, or a third copy, is what turns this green.",
	],
	checks: [
		{ id: "seal", state: "green" },
		{ id: "scrub", state: "green" },
		{ id: "spread", state: "green" },
		{ id: "copies", state: "amber" },
	],
	k_health: k_health(),
});

/** `k_health_is_red_when_a_file_is_down_to_one_copy` */
const last_copy = () => ({
	...no_spare(),
	state: "red",
	headline: "A file is down to its last copy.",
	reasons: [
		"A sealed file is down to a single copy, in a federation with 2 households to spread across (5 of 900 files below the 2 copies asked for). Healing hasn't caught up: check that every household is switched on and reachable, and keep a sealed export until it does.",
	],
	checks: [
		{ id: "seal", state: "green" },
		{ id: "scrub", state: "green" },
		{ id: "spread", state: "green" },
		{ id: "copies", state: "red" },
	],
	k_health: k_health({ short: 5, worst_copies: 1 }),
});

// ── the line ─────────────────────────────────────────────────────────────

test("a log that can't answer is unknown, never amber", () => {
	// The wire half is asserted in `safety.rs`: a refused `status:read`
	// (`a_capless_user_is_refused`) never produces a payload, and the store
	// degrades the failed fetch to `null`. What the room shows for it is
	// this line — hollow, claiming nothing.
	for (const nothing of [null, undefined]) {
		const line = line_of(nothing);
		assert.equal(line.dot, "hollow");
		assert.equal(line.headline, UNKNOWN.headline);
		assert.equal(line.headline, "Can't tell whether your data is safe.");
		assert.equal(line.detail, "The log isn't answering.");
		assert.equal(line.seal, null, "not 'never backed up' — nothing asked");
		assert.deepEqual(line.reasons, []);
	}
	assert.notEqual(line_of(null).dot, "warn", "unknown is not amber");
	assert.notEqual(line_of(null).dot, "bad");
});

test("each state wears its dot and the server's headline, word for word", () => {
	const shown = (s) => {
		const { dot, headline } = line_of(s);
		return { dot, headline };
	};
	assert.deepEqual(shown(green()), {
		dot: "",
		headline: "Your family's data is safe.",
	});
	assert.deepEqual(shown(one_household()), { dot: "warn", headline: "One household." });
	assert.deepEqual(shown(no_spare()), { dot: "warn", headline: "Nowhere to heal." });
	assert.deepEqual(shown(no_records()), { dot: "warn", headline: "Worth a look." });
	assert.deepEqual(shown(damaged()), {
		dot: "bad",
		headline: "Something in the pool is damaged.",
	});
	assert.deepEqual(shown(last_copy()), {
		dot: "bad",
		headline: "A file is down to its last copy.",
	});
});

test("a red shows what's wrong and what to do", () => {
	const line = line_of(damaged());
	assert.equal(
		line.reasons[0],
		"1 of 900 sealed files failed checksum verification. Restore those from a sealed export — healing needs a second household, and there is none to heal from."
	);
	assert.match(line.reasons[1], /keep a sealed export somewhere else\.$/);
	assert.deepEqual(line_of(green()).reasons, [], "a green has nothing to say");
});

test("the one-household amber says its sentence, and what to do about it", () => {
	const line = line_of(one_household());
	assert.equal(line.headline, "One household.");
	assert.deepEqual(line.reasons, [
		"One household. Your backups are sealed and verified, but the only copy lives in this one home; the policy asks for 2 across separate households. That is fire safety, not data safety — until a second household joins, keep a sealed export somewhere else.",
	]);
});

test("the seal rides the line; never sealed is said, not blank", () => {
	assert.equal(line_of(green()).seal.at, NOW - 30, "backed up … ago");
	assert.equal(line_of(no_records()).seal, null, "never backed up");
});

// ── the disk row ─────────────────────────────────────────────────────────

test("the disk row keeps df's numbers and never invents a pool", () => {
	assert.equal(disk_row(null), null, "no df, no row — not a zero");
	// `the_disk_row_survives_a_pool_that_hasnt_been_written_yet`: the folder
	// doesn't exist, so `pool_bytes` is `None` — there is no backup number
	// to show, and the row must not say "0 B".
	const folder_missing = disk_row({
		path: "/tmp/vreji-safety-no-such-pool/deeper",
		pool_bytes: null,
		free_bytes: 38_000_000_000,
		total_bytes: 500_000_000_000,
	});
	assert.deepEqual(folder_missing, {
		free: 38_000_000_000,
		total: 500_000_000_000,
		backups: null,
	});
	assert.notEqual(folder_missing.backups, 0);
	// An empty folder that *is* there is a real 0 B, and may say so.
	assert.equal(
		disk_row({
			path: "/srv/pool",
			pool_bytes: 0,
			free_bytes: 1,
			total_bytes: 2,
		}).backups,
		0
	);
});

// ── the checklist ────────────────────────────────────────────────────────

test("the checklist carries each check's own state, only where there's evidence", () => {
	const green_checks = checklist_of(green());
	assert.deepEqual(
		green_checks.rest.map((c) => c.id),
		["spread"]
	);
	assert.equal(green_checks.rest_pass, true, "the fold may say '1 more check passes'");
	assert.equal(green_checks.states.copies, undefined, "no federation, no copies row");

	const none = checklist_of(no_records());
	assert.deepEqual(none.states, { seal: "amber", scrub: "amber" });
	assert.deepEqual(none.rest, []);
	assert.equal(none.rest_pass, false, "an empty fold never claims a pass");

	assert.deepEqual(checklist_of(damaged()).states, {
		seal: "green",
		scrub: "red",
		spread: "amber",
	});
	assert.equal(checklist_of(one_household()).rest_pass, false);
	assert.deepEqual(checklist_of(last_copy()).states, {
		seal: "green",
		scrub: "green",
		spread: "green",
		copies: "red",
	});
	assert.equal(checklist_of(null).rest_pass, false);
});

test("dots: green rests, amber warns, red is bad, and nothing else invents a tone", () => {
	assert.equal(dot_of("green"), "");
	assert.equal(dot_of("amber"), "warn");
	assert.equal(dot_of("red"), "bad");
	assert.equal(dot_of(undefined), "hollow");
	assert.equal(dot_of("chartreuse"), "hollow");
});
