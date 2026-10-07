/**
 * The delete toast's own sentence (`store.js`'s `remove_many`), kept pure
 * so `node --test` can hold its denominator without a store, a DOM or the
 * network — the split `common/utils/uploads.js`'s `uploaded_line` gave the
 * upload card's own goodbye.
 *
 * **The total is the batch's own count**, never `done + left + failed`:
 * that sum is derived from the counters, and a second drop joining the
 * running batch (`utils.js`'s `UPLOADS[key]`) runs it past the plan the
 * queue opened with — while a failure is counted in the sum as well as in
 * its own clause. The denominator stands still for the whole batch
 * (`docs/ingest_status.md` §4b's rule, one toast over), and a failed file
 * never lands — so the line honestly stops short rather than rounding up.
 */
export const removed_line = (done, total, failed = 0) => {
	let value = `Removed ${done} of ${total}.`
	if (failed) value += ` ${failed} failed.`
	return value
}
