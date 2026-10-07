/**
 * **What a dropped file becomes in the note.**
 *
 * The owner's ask (2026-10-06): *a user should be able to drop anything in
 * and have it be inserted into the note the best way possible*. This is that
 * "best way", one pure rule, no DOM and no store, so `insert.test.js` pins
 * every kind without a browser. `Edit.svelte`'s media door
 * (`add_media_from_selected`) used to answer a picture, a video and — for
 * everything else — the bare id, which is a proquint that resolves to
 * nothing: a pdf, an svg, a csv and an mp3 all landed as `buvov_fujos`. The
 * vocabulary was already in the grammar (`common/utils/formatting.js`'s
 * `REGEX_MEDIA` expands `(media/<id>)`, `slepau/chunk/src/format.rs` is its
 * Rust twin) and unused.
 *
 * The mapping:
 *
 * - a **picture** (`raster`, `raw`, and `vector` — an svg is a picture, never
 *   inlined markup: scriptable bytes in a body now shared with readers) →
 *   `(image/<id>)`;
 * - a **video** → `(video/<id>)`;
 * - an **audio** → `(audio/<id>)` (the player; its renderer is the sibling
 *   lane's — the grammar is agreed here, the drawing is not);
 * - a **mermaid** file (`.mmd`/`.mermaid`) → a ` ```mermaid ` fence;
 * - a **csv/tsv** → a **GFM pipe table** while it fits;
 * - **other words** (code, md, json, …) → a **fenced block** whose language
 *   is the file's own extension, while it fits;
 * - **anything else** (pdf, docx, zip, an unknown name) → `[name](media/<id>)`,
 *   the named link;
 * - **and the fallback for anything over budget is that same named link.**
 *
 * One budget, the owner's numbers, applied to every kind that is inlined —
 * a table's row count and width, a fence's lines and the file's bytes — so a
 * small note never swallows a spreadsheet. It lives in [`INSERT_BUDGET`].
 *
 * ## What it trusts, and what it won't
 *
 * The **kind** comes from the box (`meta.probe.kind`, the probed
 * `SourceKind` — `slepau/kurji/src/db/probe.rs`), read through
 * `common/utils/media.js`'s `kind_of`, which falls back to the mime the way
 * the box's own `SourceKind::from_mime` does when no probe rides the record.
 * A mime is no word on its own — kurji's own docs warn it can be *lying* (an
 * svg uploaded as `text/plain`, `SourceKind::mime_family`) — so the file's
 * **extension is the tie-break** wherever the kind is silent or wrong:
 * `.svg` is a picture, `.csv`/`.tsv` a table, `.mmd`/`.mermaid` a diagram,
 * whatever the mime says. CSV/TSV and mermaid are kinds no `SourceKind`
 * carries at all, so their name is the only honest signal.
 *
 * The **text** is the caller's: only a file whose bytes the caller could read
 * as words carries `text`, and only a text-ish kind uses it. Absent or empty
 * text is not an error to swallow — it is the named link, the same place a
 * file the box couldn't read lands.
 *
 * @param {{id?: string, name?: string,
 *   meta?: {type?: string, size?: number, probe?: {kind?: string}}}} item
 *   the upload as `actions.media.post_many` answers it
 *   (`common/stores/media.ts`) — one file is a batch of one, the same road.
 * @param {{name?: string, bytes?: number, text?: string}} [file]
 *   the file's own name and byte length, and — for a text-ish file — its
 *   decoded text; each defaults to what the record carries.
 * @returns {string} the body text to insert, or `""` for a record with no id.
 */

import { kind_of } from "../../../common/utils/media.js";

/**
 * **The size rule**, one place, the owner's own numbers (2026-10-06): *for
 * words/file dichotomy on csv (40 lines or 6 col or 5kB) either one of those
 * greater then its a file… we need to do something similar for the rest.*
 * So it is one budget, this one, for every kind inlined — a table's row count
 * and its width, a fence's lines and the file's bytes.
 *
 * - **`lines` and `columns`**: more than 40 rows or more than 6 columns is a
 *   file — `40` and `6` fit, `41` and `7` do not.
 * - **`bytes`**: more than 5000 **decimal** bytes (5 kB, not 5 KiB) is a
 *   file — 5000 fits, 5001 does not.
 * - A **line** is a `\n`; the last line without one still counts, so `"a"`,
 *   `"a\n"` and `"a\nb"` are one, one and two lines.
 *
 * Any one of the three over, and the file is the named link. `Edit.svelte`'s
 * door also reads `bytes` as its cap on what it will decode: a file over it
 * can only end as the link, so its words are never read.
 */
export const INSERT_BUDGET = { lines: 40, columns: 6, bytes: 5000 };

/** The probed kinds that are a picture (`SourceKind`'s `Raster`/`Raw`/
 *  `Vector`, lowercased on the wire). */
const PICTURE_KINDS = new Set(["raster", "raw", "vector"]);

/** Names that decide a table or a diagram where no `SourceKind` can. */
const TABLE_EXT = new Set(["csv", "tsv"]);
const TABLE_MIME = new Set(["text/csv", "text/tab-separated-values"]);
const MERMAID_EXT = new Set(["mmd", "mermaid"]);

/** Mimes that are words whatever the extension says. `text/*` is the broad
 *  leg; the `application/*` entries are the code and data formats the OS
 *  does not call `text/` but a fence can hold. */
const TEXT_MIME = /^text\//i;
const APP_TEXT_MIME = new Set([
	"application/json",
	"application/ld+json",
	"application/xml",
	"application/xhtml+xml",
	"application/javascript",
	"application/ecmascript",
	"application/x-javascript",
	"application/x-httpd-php",
	"application/x-sh",
	"application/x-shellscript",
	"application/x-yaml",
	"application/yaml",
	"application/toml",
	"application/sql",
	"application/graphql",
]);

/** Extensions whose words a fence can hold. The language of the block is the
 *  extension itself, so there is no second list to drift. */
const TEXT_EXT = new Set([
	"txt", "text", "log", "md", "markdown", "rst", "org", "tex",
	"js", "mjs", "cjs", "jsx", "ts", "tsx", "mts", "cts",
	"py", "rb", "rs", "go", "c", "h", "cc", "cpp", "cxx", "hpp", "hh",
	"cs", "java", "kt", "kts", "swift", "php", "pl", "pm", "r", "lua",
	"sh", "bash", "zsh", "fish", "sql", "html", "htm", "css", "scss",
	"sass", "less", "vue", "svelte", "astro", "json", "jsonc", "json5",
	"yaml", "yml", "toml", "ini", "cfg", "conf", "env", "properties",
	"xml", "graphql", "gql", "proto", "ex", "exs", "erl", "hrl", "hs",
	"lhs", "ml", "mli", "clj", "cljs", "cljc", "edn", "scala", "sc",
	"dart", "zig", "v", "nim", "jl", "nix", "bat", "ps1", "cmd",
	"dockerfile", "makefile", "mk", "cmake", "gradle",
]);

/** The last dot-segment of a name, lowercased, or `""`. A leading dot is a
 *  dotfile's own name, not an extension (`.gitignore` has none). */
const extension_of = (name) => {
	const base = String(name ?? "").split(/[\\/]/).pop() ?? "";
	const at = base.lastIndexOf(".");
	return at > 0 ? base.slice(at + 1).toLowerCase() : "";
};

/** A line is a `\n`; the last line without one still counts, and `""` is
 *  none. `"a"` → 1, `"a\n"` → 1, `"a\nb"` → 2, `"a\nb\n"` → 2. */
const line_count = (text) => {
	const s = String(text ?? "");
	if (!s) return 0;
	return s.split("\n").length - (s.endsWith("\n") ? 1 : 0);
};

/** **The one predicate**: does this much fit in a note? Any field over its
 *  budget is a file. A fence passes `columns` 0. */
const fits = ({ lines = 0, columns = 0, bytes = 0 }) =>
	lines <= INSERT_BUDGET.lines &&
	columns <= INSERT_BUDGET.columns &&
	bytes <= INSERT_BUDGET.bytes;

/** The link text: the file's own name (never a bare id), with the brackets a
 *  link cannot hold and the newlines a line cannot, folded out. */
const label_of = (name, id) =>
	String(name || id)
		.replace(/[[\]]/g, "")
		.replace(/\s+/g, " ")
		.trim();

/** The named link — the fallback for every kind the rule will not inline. */
const link_of = (name, id) => `[${label_of(name, id)}](media/${id})`;

/** The fence a text needs: three backticks, or one more than the longest run
 *  inside it, so words *about* fences stay inside one. */
const fence_of = (text, lang = "") => {
	let n = 3;
	for (const run of String(text).match(/`{3,}/g) ?? [])
		n = Math.max(n, run.length + 1);
	const ticks = "`".repeat(n);
	const body = String(text).replace(/\r\n?/g, "\n").replace(/\n+$/, "");
	return `${ticks}${lang}\n${body}\n${ticks}`;
};

/** One CSV/TSV record's cells, a `"` at a field's start grouping it (a
 *  `""` inside is a literal quote). `null` for a record whose quote never
 *  closes — a quoted newline, which a GFM cell cannot hold — so the caller
 *  keeps the file its own link rather than guess a table. */
const cells_of = (line, delim) => {
	const out = [];
	let cur = "";
	let quoted = false;
	for (let i = 0; i < line.length; i++) {
		const c = line[i];
		if (quoted) {
			if (c === '"') {
				if (line[i + 1] === '"') {
					cur += '"';
					i++;
				} else quoted = false;
			} else cur += c;
		} else if (c === '"' && cur === "") quoted = true;
		else if (c === delim) {
			out.push(cur);
			cur = "";
		} else cur += c;
	}
	if (quoted) return null;
	out.push(cur);
	return out;
};

/** A csv/tsv as a GFM pipe table, or `null` when it does not fit the budget
 *  (or a record's quote never closes). The first record is the header; every
 *  row is padded to the widest, and a cell's `|` is escaped so it cannot
 *  break its row. */
const table_of = (text, bytes, delim) => {
	if (!text) return null;
	const records = [];
	const rows = String(text)
		.replace(/\r\n?/g, "\n")
		.replace(/\n+$/, "")
		.split("\n");
	for (const line of rows) {
		const cells = cells_of(line, delim);
		if (!cells) return null;
		records.push(cells);
	}
	if (!records.length) return null;
	const columns = records.reduce((n, cells) => Math.max(n, cells.length), 0);
	if (!fits({ lines: records.length, columns, bytes })) return null;
	const row = (cells) =>
		`| ${[...cells, ...Array(columns - cells.length).fill("")]
			.map((cell) => cell.replace(/\|/g, "\\|"))
			.join(" | ")} |`;
	const rule = `| ${Array(columns).fill("---").join(" | ")} |`;
	return [row(records[0]), rule, ...records.slice(1).map(row)].join("\n");
};

/** A fenced block for words, or `null` when they do not fit the budget (or
 *  there are none to fence). */
const fence_for_text = (text, bytes, lang) => {
	if (!text) return null;
	if (!fits({ lines: line_count(text), bytes })) return null;
	return fence_of(text, lang);
};

/** Could these bytes be words a fence can hold? `text/*`, an
 *  `application/*` words format, or one of [`TEXT_EXT`]'s names — the mime
 *  the box stored, the file's own name second. */
const textish = (name, mime) =>
	TEXT_MIME.test(mime) ||
	APP_TEXT_MIME.has(mime) ||
	TEXT_EXT.has(extension_of(name));

/**
 * The body text a freshly-uploaded file becomes. Pure: the caller supplies
 * the file's name, byte length and (when readable) its text; the record
 * supplies its id and the box's own kind. See this file's header for the
 * mapping and [`INSERT_BUDGET`] for the one size rule.
 */
export function insert_body(item, { name, bytes, text } = {}) {
	const id = item?.id;
	if (!id) return "";
	const file_name = String(name ?? item?.name ?? "");
	const size = Number(bytes || item?.meta?.size || 0);
	const mime = String(item?.meta?.type ?? "").toLowerCase();
	const ext = extension_of(file_name);
	const kind = kind_of(item);
	const link = link_of(file_name, id);

	if (kind === "video") return `(video/${id})`;
	if (kind === "audio") return `(audio/${id})`;
	if (PICTURE_KINDS.has(kind) || (kind === "unknown" && ext === "svg"))
		return `(image/${id})`;
	// a named kind the rule will not inline: a document (the probed kinds are
	// pdf alone) and anything else the box knew but the note has no place for
	if (kind !== "unknown") return link;

	// the box could not name it: the file's own name decides, mime second
	if (MERMAID_EXT.has(ext)) return fence_for_text(text, size, "mermaid") ?? link;
	if (TABLE_EXT.has(ext) || (ext === "" && TABLE_MIME.has(mime)))
		return table_of(text, size, ext === "tsv" ? "\t" : ",") ?? link;
	if (textish(file_name, mime)) return fence_for_text(text, size, ext) ?? link;
	return link;
}
