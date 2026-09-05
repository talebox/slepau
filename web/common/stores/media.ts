import { fetchE, post_progress, disposition_for } from "../utils/network"
import { batch_upload, bytes_to_pretty } from "../utils/utils"

/** A drop's id — unique enough for one person's uploads, readable in a log. */
const drop_id = () =>
	`drop_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`
import notifications from "./notifications"
import { setStatus } from "./status"

let notification_id

const media = {
	post: (v) =>
		setStatus(
			fetchE("/media/media", {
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
	// clock.
	post_many: (v_array, batch = drop_id()) =>
		setStatus(batch_upload(
			v_array,
			(v: any, on_progress: any) =>
				post_progress("/media/media", v, on_progress, { "X-Batch": batch }),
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
