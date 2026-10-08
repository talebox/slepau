/**
 * The drawer's machine half, held (`history.js`).
 *
 * The bug these cells exist for: the log's per-dataset records moved their
 * dataset into the key (`pool_seal:<dataset>`,
 * `common/src/init/backup.rs::dataset_key`) and the marks table — the screen
 * — still looked the record up whole, so every seal lost its line and the
 * drawer quietly kept the scrubs and the updates. The caretaker's screen
 * losing the seals without a word is the one thing this file may never let
 * back in.
 */
import test from "node:test";
import assert from "node:assert/strict";

import { mark_of, record_of, shape_growth, shape_marks } from "./history.js";

const DAY = 86400;

/** A count-series as `/vreji/series` answers it: groups of buckets. */
const series = (from, period, groups) => ({ from, period, groups });

test("a seal in the family keeps its mark", () => {
	// `pool_seal:auth` is the key the writer uses; the mark is the record's.
	const counts = series(0, 3600, {
		"pool_seal:auth": { buckets: [0, 1, 1] },
	});
	assert.deepEqual(shape_marks(counts, null), [
		{ time: 7200, text: "sealed a backup", red: false, n: 2 },
	]);
});

test("the mark's line says the deed, not the lane", () => {
	// Decided, not forgotten. A mark row is two spans — text and time
	// (`Verdict.svelte`) — so a dataset would have to ride inside the
	// sentence; and the box's lanes seal minutes apart, so naming each would
	// split one line ("sealed a backup" ×40) into three, for a question a
	// caretaker asks of the copies (`/vreji/safety`'s checks), not of the
	// marks.
	assert.equal(record_of("pool_seal:auth"), "pool_seal");
	assert.equal(mark_of("pool_seal:auth").text, "sealed a backup");
	assert.ok(!mark_of("pool_seal:auth").text.includes("auth"));
});

test("a note that won't heal is a mark, and it is red", () => {
	// `slepau/chunk/src/unhealable.rs` writes one row once a note has forked
	// into five conflict copies: the record exists to reach a person, and a
	// raw series is not a person's screen.
	const mark = mark_of("chunk_unhealable");
	assert.equal(mark.text, "a note won't heal");
	assert.equal(mark.red, true);
	assert.deepEqual(
		shape_marks(series(0, 3600, { chunk_unhealable: { buckets: [1] } }), null),
		[{ time: 0, text: "a note won't heal", red: true, n: 1 }],
	);
});

test("a scrub that found damage is red and says so", () => {
	const counts = series(0, 3600, { pool_scrub: { buckets: [1, 1] } });
	const corrupt = series(0, 3600, { all: { buckets: [0, 4] } });
	assert.deepEqual(shape_marks(counts, corrupt), [
		{ time: 3600, text: "a scrub found damage", red: true, n: 1 },
		{ time: 0, text: "scrubbed clean", red: false, n: 1 },
	]);
});

test("the table is curated: a key with no line in it earns none", () => {
	// Every key in the log comes back from the same question; the box's own
	// machinery is what this table names, so `node_disk`'s hourly sample and
	// a person's `chunk_view` are not marks.
	assert.equal(mark_of("node_disk"), null);
	assert.equal(mark_of("chunk_view"), null);
	assert.deepEqual(
		shape_marks(series(0, 3600, { node_disk: { buckets: [1] } }), null),
		[],
	);
});

test("a shortfall is not a mark: one key says both the start and the end", () => {
	// `pool_shortfall:<dataset>` carries the state's start *and* its end
	// (`common/src/init/backup.rs::shortfall_turn`), and a mark is written
	// from a count — one text would have to lie about one of the two rows.
	// The amber is the checks' line, read off each row's own arithmetic
	// (`slepau/vreji/src/safety.rs::read`).
	assert.equal(mark_of("pool_shortfall:auth"), null);
});

test("a boot is a restart, not a mark, and a box coming up is said once", () => {
	// Four services rebooting in the same minute is one event, inside
	// `BOOT_TOGETHER`.
	const counts = series(0, 60, {
		auth_boot: { buckets: [1, 0, 1] },
		chunk_boot: { buckets: [1, 0, 0] },
	});
	assert.deepEqual(shape_marks(counts, null), [
		{ time: 120, text: "the box restarted", red: false, n: 1 },
	]);
});

test("bytes in the pool with no seal row say so instead of vanishing", () => {
	// The shape the seals went missing in: the family answers nothing, the
	// piece has nothing to draw — and a vanished piece reads exactly like
	// "nothing to show".
	const twelve_gb = 12 * 1024 ** 3;
	const quiet = series(0, DAY, { all: { buckets: [0, 0] } });
	assert.deepEqual(shape_growth(quiet, twelve_gb), {
		delta: 0,
		pool: twelve_gb,
		buckets: [],
		stalled: twelve_gb,
	});
	// A question the log answered with no rows at all is the same state.
	assert.equal(shape_growth({ groups: {} }, twelve_gb).stalled, twelve_gb);
});

test("a pool with no bytes and no seal row says nothing", () => {
	// "Never sealed" is the seal check's line, one column over — a box that
	// never sealed shows no empty frames (`Verdict.svelte`).
	const quiet = series(0, DAY, { all: { buckets: [0] } });
	assert.equal(shape_growth(quiet, null), null);
	assert.equal(shape_growth(quiet, 0), null);
});

test("growth is cumulative, and its delta is the last thirty buckets", () => {
	const buckets = Array.from({ length: 40 }, (_, i) => (i === 39 ? 10 : 0));
	const growth = shape_growth(series(0, DAY, { all: { buckets } }), 5);
	assert.equal(growth.stalled, null);
	assert.equal(growth.delta, 10);
	assert.equal(growth.buckets[0], 0, "the first bucket is its own value");
	assert.equal(growth.buckets[39], 10, "and the last is the whole 90 days");
});
