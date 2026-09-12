/**
 * The verdict's copy — one owner for the line vreji's Safe band and the home
 * island's safety strip both render (`docs/ui/vreji.md`, "Safe — the verdict
 * and its history"; `Verdict.svelte`, `Safety.svelte`).
 *
 * The screen judges nothing: `state`, `headline`, `reasons` and the
 * per-check states are `safety::read`'s, computed once on the server
 * (`slepau/vreji/src/safety.rs`). What is decided here is how that payload
 * becomes a line: which dot a state wears, what the line says when the log
 * can't answer, and whether the disk row has a number to show at all. Pure
 * and dependency-free, like `fold.js`, so `node --test` can hold it.
 */

/** The dot a state wears. `""` is the bare `.dot` — green, the resting
 * colour of every line in the room. Anything unknown hollows instead of
 * claiming a tone the payload didn't earn. */
export const dot_of = (state) =>
	({ green: "", amber: "warn", red: "bad" }[state] ?? "hollow");

/**
 * The unknown line, word for word. A missing payload is not a state of the
 * family's data — it's a state of our knowledge — so the dot is hollow and
 * the words claim nothing.
 *
 * The store lands here whenever `/vreji/safety` fails on its own
 * (`store.js`: `actions.safety().catch(() => null)`): a refused
 * `status:read` and a dead log both answer nothing, and the room says so
 * rather than inventing a verdict. The home island's strip lands here too
 * (`Safety.svelte`'s `down`, Home's `UNREACHABLE`) — the same state of our
 * knowledge, the same sentence.
 */
export const UNKNOWN = {
	dot: "hollow",
	headline: "Can't tell whether your data is safe.",
	detail: "The log isn't answering.",
};

/**
 * The head line: the server's headline and its state's dot, plus the seal
 * the "backed up … ago" tail renders (`null` → "never backed up") and the
 * reasons the drawer lists.
 *
 * A missing payload is `UNKNOWN`, never a verdict invented here.
 */
export function line_of(safety) {
	if (!safety) return { ...UNKNOWN, seal: null, reasons: [] };
	return {
		dot: dot_of(safety.state),
		headline: safety.headline,
		seal: safety.seal ?? null,
		reasons: safety.reasons ?? [],
	};
}

/**
 * The disk row's numbers, or `null` when `df` had no answer — an absent row
 * beats an invented one.
 *
 * `backups` is `null` when the pool folder isn't there yet: `pool_bytes` is
 * `null` for a folder that doesn't exist and `0` for an empty one that does
 * (`safety.rs`'s `Disk`), and "0 B" is only true of the second. The row
 * shows the filesystem's free/total either way.
 */
export function disk_row(disk) {
	if (!disk) return null;
	return {
		free: disk.free_bytes,
		total: disk.total_bytes,
		backups: disk.pool_bytes ?? null,
	};
}

/**
 * The checklist from the server's `checks`: each check's state by id, the
 * ones folded behind "the numbers" (everything but seal and scrub, which
 * the dot-lines above already say), and whether that fold may claim they
 * all pass. An empty fold claims nothing.
 */
export function checklist_of(safety) {
	const checks = safety?.checks ?? [];
	const states = Object.fromEntries(checks.map((c) => [c.id, c.state]));
	const rest = checks.filter((c) => c.id !== "seal" && c.id !== "scrub");
	return {
		states,
		rest,
		rest_pass: rest.length > 0 && rest.every((c) => c.state === "green"),
	};
}
