import { fetchE, post_progress } from "../utils/network"
import { batch_upload } from "../utils/utils"
import notifications from "./notifications"
import { setStatus } from "./status"
import { batch_bytes, end_call, file_bytes, upload_row, uploaded_line } from "../utils/uploads"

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

/** One drop's own plan, beside its id — `X-Batch-Files`/`X-Batch-Bytes`,
 * the two headers `dacru` announces a run's plan with and the box reads
 * (`slepau/kurji/src/db/plans.rs`), so a browser drop's run row carries the
 * same denominator a daemon run's does. The file count is what the person
 * **set out to send** — the drop's own count; content-hash dedup can land
 * fewer records, and that asymmetry is honest. Without them, the ingest card
 * that opens after a reload drew two empty lanes for a run that had finished
 * (owner, 2026-09-23). Zero is not a plan — the box drops it — so an
 * unreadable size leaves the card saying "so far" instead of inventing a
 * total. */
const plan_headers = (drops: any) => ({
	"X-Batch-Files": String(Array.isArray(drops) ? drops.length : 1),
	"X-Batch-Bytes": String(batch_bytes(Array.isArray(drops) ? drops : [drops])),
})

const media = {
	// **There is one upload door, and every upload is a batch** — a drop of
	// one file as much as a drop of fifty. The single-file `post` this replaced
	// was the same request with none of the telling: no card, no progress lane,
	// no `X-Batch`, and a status whose only display (`@stores/status`) is
	// retired behind the shell — so a 53 MB video crossed and was converted
	// with the screen saying nothing at all (owner, 2026-10-06: *why can't we
	// make the upload path be the same regardless of # of files? lets get rid
	// of that single upload path completely so no-one can use it in the future
	// or get confused by it*). A batch of one is one card, one lane, one id.
	//
	// One drop is one batch: its id rides every file of it (`X-Batch`), so
	// the librarian knows what came in together without guessing off the
	// clock. A folder drop's files carry where they sat too (`X-Path`).
	//
	// The batch id is also the queue's key and the notification's id: every
	// event replaces the same card in place (`notifications.ts`'s `add`), a
	// drop arriving while this one crosses gets its own card and its own
	// queue instead of landing in this one's, and the card's two lanes are
	// fed from this upload's own progress (`utils/uploads.js`,
	// `comps/Upload.svelte`) — no box round trip, no new endpoint. The count
	// lane's denominator is the batch's announced whole (`batch_upload`'s
	// `total`), never the `done + left + failed` sum. A finished batch
	// answers with the plain sentence the toast always said (`uploaded_line`),
	// 10 s.
	post_many: (
		v_array: Drop[],
		batch = drop_id(),
		on_file?: (file: any, result: any, error?: any) => void,
	) => {
		const drops = Array.isArray(v_array) ? v_array.map(drop_of) : v_array
		// What has really crossed: each file's own size, added as its
		// upload resolves — a failed file never lands and never moves the
		// byte lane (`upload_row`'s `landed`).
		let landed = 0
		return setStatus(batch_upload(
			drops,
			({ file, path }: any, on_progress: any) =>
				post_progress("/kurji/kurji", file, on_progress, {
					"X-Batch": batch,
					...plan_headers(drops),
					...path_headers(path),
				}).then((r: any) => {
					landed += file_bytes(file)
					return r
				}),
			(event: any) =>
				notifications.add({
					id: batch,
					value: upload_row(event, { bytes: batch_bytes(drops), landed }),
					timeout: 0,
					// the stack's own card, by name: a shared store names a view and
					// lane 2 stops loading (`comps/cards.js`)
					card: "upload",
				}),
			(results: any[], failed: any[] = []) => {
				// The drop is over whole: say goodbye at the run's own end door
				// (`uploads.js`'s `end_call`) so the box's row turns to
				// `sent`/`done` now, not after its quiet window. A batch that
				// failed something says nothing — the run is left to the box's
				// quiet window, which is the honest word.
				if (!failed.length) {
					const [path, init] = end_call(batch)
					fetchE(path, init).catch(() => {})
				}
				notifications.add({
					id: batch,
					timeout: 10000,
					value: uploaded_line(results ?? [], failed),
					// back to the plain toast: the wait is over
					card: undefined,
				})
			},
			batch,
			// The caller's own per-file report, straight through (`batch_upload`'s
			// `on_file`): a caller holding a row per file — tavla's tray — patches
			// that row by the file it queued, never by a completion position.
			on_file,
		))
	},
}

export default media
