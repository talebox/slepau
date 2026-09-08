/**
 * Where a dropped file sat — the pure half of a folder drop
 * (docs/lanli.md, Groups: a folder drop carries each file's directory
 * relative to the drop root, and media files the folder as a group).
 * `walk_entry`/`drops_from_data_transfer` below only touch the
 * `FileSystemEntry`/`DataTransfer` *shape* (`.isFile`, `.file(cb)`,
 * `.createReader().readEntries(cb)`, `.items`/`.files`) — plain duck
 * typing, so `node --test` can hold them with a mock entry and no DOM.
 * Both drop targets share this: the library-wide drop (`Index.svelte`)
 * and a view's own (`ViewPage.svelte`) — dropping a folder into either is
 * an ordinary thing to do, and losing its structure silently would be a
 * quiet lie (`docs/kurji.md`).
 */

/**
 * A file's directory relative to the drop root, including the dropped
 * folder's own name as the first segment — `Photos 2019/june` for
 * `/Photos 2019/june/x.jpg`. Takes an entry's `fullPath` (leading slash)
 * or a picker's `webkitRelativePath` (none); a file dropped bare is `""`.
 * Tidied: `/`-separated, no empty, `.` or `..` segments, nothing on the
 * ends. Media sanitizes again on its side; this keeps the wire honest.
 * @param {string} [full_path]
 * @returns {string}
 */
export const drop_dir = (full_path) =>
	String(full_path ?? "")
		.split("/")
		.slice(0, -1)
		.filter((s) => s && s !== "." && s !== "..")
		.join("/")

/**
 * A picker's files as drops — what `post_many` takes. With
 * `webkitdirectory` on the input each file knows its `webkitRelativePath`
 * (`Photos 2019/june/x.jpg`); a plain picker's files have none and drop bare.
 * @param {Iterable<File>} files
 * @returns {{file: File, path: string}[]}
 */
export const picked = (files) =>
	[...files].map((file) => ({ file, path: drop_dir(file.webkitRelativePath) }))

/**
 * Every file under a `FileSystemEntry`, with where it sat (`drop_dir`).
 * `readEntries` hands back a batch at a time — done when a batch comes back
 * empty, per the API's own contract. `entry` is a real one from
 * `webkitGetAsEntry()`, or a test double with the same shape.
 * @param {{isFile?: boolean, isDirectory?: boolean, fullPath?: string, file?: Function, createReader?: Function}} entry
 * @returns {Promise<{file: File, path: string}[]>}
 */
export const walk_entry = async (entry) => {
	if (entry.isFile) {
		const file = await new Promise((res, rej) => entry.file(res, rej))
		return [{ file, path: drop_dir(entry.fullPath) }]
	}
	if (!entry.isDirectory) return []
	const reader = entry.createReader()
	const out = []
	for (;;) {
		const batch = await new Promise((res, rej) => reader.readEntries(res, rej))
		if (!batch.length) break
		for (const child of batch) out.push(...(await walk_entry(child)))
	}
	return out
}

/**
 * A drop event's `dataTransfer` as drops, walking any folder entries so
 * their structure survives (`walk_entry`) — the one door both the
 * library-wide drop and a view's own drop through. Falls back to bare
 * files when the browser has no `DataTransferItemList` (Safari, old
 * builds): those can only ever drop flat.
 * @param {{items?: Iterable<any>, files?: Iterable<File>}} data_transfer
 * @returns {Promise<{file: File, path: string}[]>}
 */
export const drops_from_data_transfer = async (data_transfer) => {
	if (data_transfer?.items) {
		const taken = [...data_transfer.items]
			.filter((v) => v.kind === "file")
			.map((v) => ({ entry: v.webkitGetAsEntry?.() ?? null, file: v.getAsFile() }))
		const gathered = await Promise.all(
			taken.map(({ entry, file }) => (entry ? walk_entry(entry) : file ? [{ file, path: "" }] : [])),
		)
		return gathered.flat()
	}
	return [...(data_transfer?.files ?? [])].map((file) => ({ file, path: "" }))
}

/**
 * The `X-Path` header for a drop's path — percent-encoded UTF-8, absent
 * for a bare drop. Mirrors `common/stores/media.ts`'s own copy (what
 * `post_many` sends); a view's drop uploads one file at a time through
 * `post_progress` directly, so it needs the same header without pulling in
 * the whole batch-upload pipeline.
 * @param {string} [path]
 * @returns {Record<string, string>}
 */
export const path_headers = (path) => (path ? { "X-Path": encodeURIComponent(path) } : {})
