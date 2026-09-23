/**
 * The delete toast's own sentence (`store.js`'s `remove_many`), kept pure
 * so `node --test` can hold its denominator without a store, a DOM or the
 * network — the split `common/utils/uploads.js`'s `uploaded_line` gave the
 * upload card's own goodbye.
 *
 * **The total is the batch's own count**, never `done + left + failed`:
 * `batch_upload` splices the in-flight file out of its queue before
 * awaiting it, so that sum is short by one exactly while a file is
 * crossing (a three-file delete would read `0 of 2` at the first progress
 * event), and a failure ends up counted in the sum as well as in its own
 * clause. The denominator stands still for the whole batch
 * (`docs/ingest_status.md` §4b's rule, one toast over), and a failed file
 * never lands — so the line honestly stops short rather than rounding up.
 */
export const removed_line = (done, total, failed = 0) => {
	let value = `Removed ${done} of ${total}.`
	if (failed) value += ` ${failed} failed.`
	return value
}
