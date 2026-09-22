import { fetchE, post_progress, disposition_for } from "../utils/network"
import { batch_upload, bytes_to_pretty } from "../utils/utils"
import notifications from "./notifications"
import { setStatus } from "./status"

/** A drop's id — unique enough for one person's uploads, readable in a log.
 * Exported because the island must know the batch id it is about to mint: the
 * box keeps the same string as the run's `arrival.batch`, and the ingest run
 * card suppresses its own drop so one arrival gets one voice
 * (`apps/kurji/ingest.js`'s `is_own_drop`). */
export const drop_id = () =>
	`drop_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`

/**
 * One thing to upload: a bare `File`, or a file with where it sat —
 * `{file, path}`, `path` the directory relative to the drop root with the
 * dropped folder's own name first (`Photos 2019/june`), `""` when dropped
 * bare (`apps/kurji/drop_paths.js` derives it). The path rides as `X-Path`,
 * percent-encoded UTF-8; a bare file sends none.
 */
type Drop = File | { file: File; path?: string }
const drop_of = (v: Drop) => ("file" in v ? v : { file: v, path: "" })
const path_headers = (path?: string) =>
	path ? { "X-Path": encodeURIComponent(path) } : {}

let notification_id

const media = {
	post: (v) =>
		setStatus(
			fetchE("/kurji/kurji", {
				method: "POST",
				body: v,
				headers: disposition_for(v),
			}).then((v) => v.json()),
			{
				timeout: 40000,
				on_resolve: "Upload success!",
			}
		),
	// One drop is one batch: its id rides every file of it (`X-Batch`), so
	// the librarian knows what came in together without guessing off the
	// clock. A folder drop's files carry where they sat too (`X-Path`).
	post_many: (v_array: Drop[], batch = drop_id()) =>
		setStatus(batch_upload(
			Array.isArray(v_array) ? v_array.map(drop_of) : v_array,
			({ file, path }: any, on_progress: any) =>
				post_progress("/kurji/kurji", file, on_progress, {
					"X-Batch": batch,
					...path_headers(path),
				}),
			({ done, left, failed = 0, progress }: any) => {
				let value = `Uploaded ${done} of ${done + left + failed}.`
				if (progress)
					value += ` Current: ${bytes_to_pretty(progress.loaded)} of ${bytes_to_pretty(progress.total)}.`
				if (failed) value += ` ${failed} failed.`
				notification_id = notifications.add({
					id: notification_id,
					value,
					timeout: 0,
				})
			},
			(results: any[], failed: any[] = []) => {
				notifications.add({
					id: notification_id,
					timeout: 10000,
					value: failed.length
						? `Uploaded ${results.length} item(s), ${failed.length} failed.`
						: `Uploaded ${results.length} items successfully!`,
				})
				notification_id = undefined
			}
		))
}

export default media
