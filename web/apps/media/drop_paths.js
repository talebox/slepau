/**
 * Where a dropped file sat — the pure half of a folder drop
 * (docs/lanli.md, Groups: a folder drop carries each file's directory
 * relative to the drop root, and media files the folder as a group).
 * The walking itself needs the browser's `webkitGetAsEntry` and stays in
 * `Index.svelte`; this is the part `node --test` can hold.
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
