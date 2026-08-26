import test from "node:test";
import assert from "node:assert";

import { by_day, by_hand, fold, sig_of, span_pretty, weight_of } from "./fold.js";

const r = (time, key, user, ip = "192.0.2.1", extra = {}) => ({
	time,
	key,
	user,
	ip,
	...extra,
});

test("a run is consecutive records sharing key, user and ip", () => {
	const runs = fold([
		r(300, "chunk_view", "bob"),
		r(280, "chunk_view", "bob"),
		r(200, "chunk_view", "bob"),
		r(150, "chunk_put", "bob"),
	]);
	assert.equal(runs.length, 2);
	assert.equal(runs[0].rows.length, 3, "the three views are one line");
	assert.equal(runs[0].to, 300, "newest is the run's when");
	assert.equal(runs[0].from, 200, "…and it spans back to the oldest");
	assert.equal(runs[1].rows.length, 1);
});

test("a different actor, ip or key breaks the run", () => {
	assert.equal(
		fold([r(3, "chunk_view", "bob"), r(2, "chunk_view", "amy")]).length,
		2,
		"two people is two facts",
	);
	assert.equal(
		fold([
			r(3, "chunk_view", "bob", "192.0.2.1"),
			r(2, "chunk_view", "bob", "2001:db8::1"),
		]).length,
		2,
		"one person from two places is two facts",
	);
	assert.equal(
		fold([r(3, "chunk_view", "bob"), r(2, "chunk_put", "bob")]).length,
		2,
	);
});

test("anything in between splits the run — it's a stretch, not a group-by", () => {
	// The rule is *consecutive*, deliberately: a group-by would say "bob
	// viewed 4 times" and lose the shape of the ledger, which is what it is
	// being read for. One other record between them is two visits.
	const runs = fold([
		r(1000, "chunk_view", "bob"),
		r(990, "chunk_view", "bob"),
		r(500, "chunk_put", "amy"),
		r(10, "chunk_view", "bob"),
		r(5, "chunk_view", "bob"),
	]);
	assert.deepEqual(
		runs.map((run) => run.rows.length),
		[2, 1, 2],
	);
});

test("a quiet stretch stays one run, and the span is what discloses it", () => {
	// No gap threshold, because a threshold is a number to tune and a rule
	// nobody asked for. The line says "over 6 hr" and the reader decides.
	const [run] = fold([
		r(30_000, "chunk_view", "bob"),
		r(29_990, "chunk_view", "bob"),
		r(8_000, "chunk_view", "bob"),
	]);
	assert.equal(run.rows.length, 3);
	assert.equal(span_pretty(run.to - run.from), "6 hr");
});

test("an anonymous run is still a run", () => {
	// No user column at all: absent is a value here, not a wildcard.
	const runs = fold([r(3, "auth_login_error"), r(2, "auth_login_error")]);
	assert.equal(runs.length, 1);
	assert.equal(runs[0].rows.length, 2);
	assert.equal(
		fold([r(3, "auth_login_error"), r(2, "auth_login_error", "bob")]).length,
		2,
		"a named attempt is not the same fact as an unnamed one",
	);
});

test("the raw rows survive the fold, in order", () => {
	const rows = [
		r(3, "media_get", "bob", "192.0.2.1", { id: "babab-dabab", bytes: 12 }),
		r(2, "media_get", "bob", "192.0.2.1", { id: "kabab-dabab", bytes: 34 }),
	];
	const [run] = fold(rows);
	assert.deepEqual(run.rows, rows, "what unfolds is what came back");
	assert.equal(run.id, sig_of(rows[0]), "keyed by its newest record");
});

test("identity is the whole record, so two fetches of one row dedupe", () => {
	const row = r(3, "media_get", "bob", "192.0.2.1", { bytes: 12 });
	assert.equal(sig_of(row), sig_of({ ...row }));
	assert.notEqual(sig_of(row), sig_of({ ...row, bytes: 13 }));
});

test("a hand is consecutive runs by one person from one place", () => {
	const hands = by_hand(
		fold([
			r(500, "vreji_query", "bob"),
			r(490, "auth_user_get", "bob"),
			r(480, "auth_login", "bob"),
			r(470, "auth_user_get"),
			r(460, "auth_logout", "bob"),
			r(450, "auth_login", "bob", "2001:db8::1"),
		]),
	);
	assert.deepEqual(
		hands.map((h) => [h.user, h.ip, h.runs.length]),
		[
			["bob", "192.0.2.1", 3],
			[undefined, "192.0.2.1", 1],
			["bob", "192.0.2.1", 1],
			["bob", "2001:db8::1", 1],
		],
		"an anonymous visit in between is its own hand — a stretch, not a group-by",
	);
});

test("an empty ledger folds to nothing", () => {
	assert.deepEqual(fold([]), []);
});

test("the spine is days: consecutive runs under one heading", () => {
	const day_of = (t) => (t >= 100 ? "today" : "yesterday");
	const groups = by_day(
		fold([
			r(300, "chunk_view", "bob"),
			r(200, "chunk_put", "bob"),
			r(50, "chunk_view", "amy"),
		]),
		day_of,
	);
	assert.deepEqual(
		groups.map((g) => [g.day, g.runs.length]),
		[
			["today", 2],
			["yesterday", 1],
		],
	);
});

test("weight: churn fades, errors come forward, changes stand", () => {
	assert.equal(weight_of("auth_user_get"), "quiet");
	assert.equal(weight_of("vreji_query"), "quiet");
	assert.equal(weight_of("chunk_view"), "quiet");
	assert.equal(weight_of("auth_login_error"), "loud");
	assert.equal(weight_of("chunk_del"), "norm");
	assert.equal(weight_of("auth_login"), "norm", "an arrival is an event");
	assert.equal(weight_of("media_post"), "norm");
});

test("a span reads in the unit a person would say it in", () => {
	assert.equal(span_pretty(0), "1 sec", "instant is still a moment");
	assert.equal(span_pretty(45), "45 sec");
	assert.equal(span_pretty(180), "3 min");
	assert.equal(span_pretty(7200), "2 hr");
	assert.equal(span_pretty(2 * 86400), "2 days");
});
