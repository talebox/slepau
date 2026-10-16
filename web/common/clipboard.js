/**
 * **What the clipboard carries, and what a paste should do with it.**
 *
 * Two clipboard readers existed in this tree and both read `files` alone:
 * `apps/chunk/pages/Edit.svelte::paste` and
 * `apps/tavla/Composer.svelte::on_paste`. A screenshot, or a picture copied
 * off a page, arrives as a `File` and both doors worked. **A file-manager copy
 * did not**: that clipboard carries `text/uri-list` (or plain absolute paths),
 * so `clipboardData.files` is empty and both handlers returned in silence.
 * kurji had no reader at all. This is the one rule those doors ask instead,
 * and the one place a screen can look to know what a paste *is*.
 *
 * ## The three things a clipboard can hold
 *
 * - **files** — real `File`s: what a picture off a page, or a screenshot,
 *   gives;
 * - **paths** — a `text/uri-list` of `file://` URLs, or plain text whose every
 *   line is a path: what a file manager gives. **Only the shell can read one**
 *   (a browser page has no such power — `stores/bridge.ts`'s `read_path` is
 *   `undefined` there), so the answer depends on who is asking
 *   (`can_read_paths`);
 * - **text** — the words themselves.
 *
 * ## The four things a screen can do about it (`decide`'s answer)
 *
 * - **`attach`** — files, or paths a shell will read: they go to the shared
 *   upload door (`stores/media.ts`'s `post_many`, one batch), and what the
 *   screen does with the records is the screen's (`comps/insert.js` for a
 *   note's body, a chip for a chat, an ingest for the library);
 * - **`insert`** — the words are **over the guard**: they are a file, not a
 *   message, so the screen makes one and attaches it. The words are *not* also
 *   typed into the body — the record is the thing now, and whoever reads the
 *   note or asks the model can ask it for its contents. A **failed** attach
 *   owes them back (`apps/tavla/lib/attach.js::give_back`);
 * - **`words`** — they fit the screen's guard: they land as typed text. A
 *   screen that answers `words` must not `preventDefault` — the browser's own
 *   paste is the paste — and uploads nothing. **The person can make this the
 *   answer whatever the words measure**, with the household chord
 *   ([`as_contents_key`], `as_contents` in `decide`): a guard is a measure of
 *   what a paste is, and the person is the one who knows;
 * - **`say`** — the rule can only refuse (a path paste with no shell to read
 *   it). The screen **says so once** (`NOTICE`), which is the honest half of a
 *   silent nothing.
 *
 * Nothing under it is silence: an empty clipboard is `null` (there is nothing
 * to say anything about).
 *
 * ## The numbers
 *
 * [`GUARD`] is the household's base — the owner's own numbers, quoted there —
 * and every island's budget is `refine()`d from it, defining only what it
 * needs turned (the owner, 2026-10-06: *shared numbers for all guards only
 * defining what each slepau refines based on what the slepau needs*). chunk's
 * note is the base itself (`comps/insert.js::INSERT_BUDGET`, which renders
 * *this* decision for a note's body); tavla's chat is tighter, because it is a
 * chat (`apps/tavla/lib/attach.js::CHAT_BUDGET`).
 *
 * The **paste** guard measures what a paste *has*: its lines and its bytes. A
 * table's **width** is a renderer's measure (`comps/insert.js`), where a table
 * is the thing being inlined — an eight-column paste is words until something
 * decides to draw it as one.
 *
 * ## What it refuses to guess
 *
 * The `text/uri-list` leg takes **`file:` entries only**: a URI list of `http`
 * URLs is a link, and links are words (tavla pastes them as words today, and
 * still will). The plain-text leg takes a **list**: every non-empty line
 * path-shaped, and either two or more lines or a single `file://` URL — one
 * bare line beginning with `/` is a line *about* a path as often as it is a
 * path (`/usr/bin/env is the tool`), so the one-line plain case is refused and
 * lands as words. Firefox hands a file copy over as `application/x-moz-file`
 * with neither flavour; that paste stays words there, and the browser half
 * (`NOTICE` in the shell) is not reached, so it is a silence — named in
 * `clipboard.test.js`, not hidden.
 *
 * Pure: no DOM, no store, no network. `read_clipboard` takes the `DataTransfer`
 * *shape* (`files`, `types`, `getData`), so every leg is held by a cell.
 */

/**
 * **The household's base guard** — the owner's numbers, in one place
 * (2026-10-06): *for words/file dichotomy on csv (40 lines or 6 col or 5kB)
 * either one of those greater then its a file… we need to do something similar
 * for the rest.* The numbers were raised (2026-10-16), because the paste road
 * hit them: *I'm actually pasting something I WANT to be in the contents and
 * its not letting me paste AT ALL, its just uploading it and setting it as a
 * link… increase that threshold substantially.* Five kilobytes is a page of
 * prose — a source file, a transcript or an article is the note's contents,
 * not something to attach.
 *
 * - **`lines` and `columns`**: more than 2000 rows or more than 6 columns is a
 *   file — `2000` and `6` fit, `2001` and `7` do not.
 * - **`bytes`**: more than 200 000 **decimal** bytes (200 kB, not 195 KiB) is a
 *   file — 200 000 fits, 200 001 does not.
 * - A **line** is a `\n`; the last line without one still counts, so `"a"`,
 *   `"a\n"` and `"a\nb"` are one, one and two lines.
 *
 * Any one of the three over, and the thing is a file. An island hands
 * `refine()` only what it needs different, so every budget in this tree can be
 * read against this one — and a number that annoys a person is a number to
 * turn here, not a road to add.
 */
export const GUARD = { lines: 2000, columns: 6, bytes: 200000 };

/**
 * One island's numbers, out of the base: `refine({ lines: 12 })` is the whole
 * guard with a chat's line count. A fresh object, every time — a refinement
 * must not be able to write back into [`GUARD`].
 */
export const refine = (over = {}, base = GUARD) => ({ ...base, ...over });

/** A line is a `\n`; the last line without one still counts, and `""` is
 *  none. `"a"` → 1, `"a\n"` → 1, `"a\nb"` → 2, `"a\nb\n"` → 2. */
export const line_count = (text) => {
	const s = String(text ?? "");
	if (!s) return 0;
	return s.split("\n").length - (s.endsWith("\n") ? 1 : 0);
};

/** A text's own UTF-8 byte length. `String#length` counts UTF-16 units and the
 *  guard's number is bytes, so `"é"` is 2 here, not 1. */
export const byte_count = (text) =>
	new TextEncoder().encode(String(text ?? "")).length;

/** **Does this much fit?** Any field over its budget does not; a missing field
 *  is zero (a fence has no columns). */
export const fits = ({ lines = 0, columns = 0, bytes = 0 }, budget = GUARD) =>
	lines <= budget.lines && columns <= budget.columns && bytes <= budget.bytes;

/** **Does these words fit the screen?** What a paste guard measures. */
export const fits_text = (text, budget = GUARD) =>
	fits({ lines: line_count(text), bytes: byte_count(text) }, budget);

/** One line that is a path: a `file://` URL, a UNC share, an absolute POSIX
 *  path (`/`, but not a bare `/` — that is a slash, not a place), a `~/` home
 *  path, or a Windows drive. */
const PATH_LINE = /^(?:file:\/\/|\/\/[^/]|\/[^/]|~\/|[A-Za-z]:[\\/])/;

/** Every non-empty line of `text`, or `[]` when they are not all paths. See
 *  this file's header for why a single plain line is refused and `file://` is
 *  not. */
const path_list = (text) => {
	const lines = String(text ?? "")
		.split(/\r?\n/)
		.map((line) => line.trim())
		.filter(Boolean);
	if (!lines.length || !lines.every((line) => PATH_LINE.test(line))) return [];
	if (lines.length === 1 && !lines[0].startsWith("file://")) return [];
	return lines;
};

/** **What one clipboard actually holds** — `{files, paths, text}`, all three
 *  legs read whatever the paste gave (`text/uri-list` first, plain text
 *  second). `data` is a `DataTransfer` or anything with its shape. */
export function read_clipboard(data) {
	const files = [...(data?.files ?? [])];
	const text = String(data?.getData?.("text/plain") ?? "");
	const listed = String(data?.getData?.("text/uri-list") ?? "")
		.split(/\r?\n/)
		.map((line) => line.trim())
		// RFC 2483: a `#` line is a comment, and anything but a file is a link
		.filter((line) => line.startsWith("file:"));
	return { files, paths: listed.length ? listed : path_list(text), text };
}

/** The file **over-the-guard words** become. The name is deliberately plain:
 *  it is the link's own text in a note (`comps/insert.js::insert_body`), and
 *  in a chat it is the chip's. */
export const PASTED = { name: "pasted.txt", type: "text/plain" };

/** What a screen says when the rule can only refuse — one place, so every
 *  island says the same true thing (`say`'s own sentence). */
export const NOTICE = {
	paths_no_shell:
		"A browser page can't read a file path from the clipboard — drop the files, or paste in the Talebox app.",
	words_no_home:
		"Those are words: this screen takes files. Drop them, or paste them in a note or a chat.",
};

/** **Ctrl (or ⌘) + Shift + V** — the person's own *as contents, please*. The
 *  guard is a measure of what a paste *is*, and a measure is sometimes wrong;
 *  this chord overrides it, and it is the chord a browser already uses for a
 *  plain-text paste, so nothing is taken from anyone. **A `paste` event
 *  carries no modifiers** — a `ClipboardEvent` is not a `KeyboardEvent` — so a
 *  screen watches the keys a beat earlier and hands [`decide`] the answer as
 *  `as_contents`: `keydown` is the press that matters, and any `keyup` clears
 *  it (the paste fires between them). */
export const as_contents_key = (ev) =>
	ev?.type === "keydown" &&
	!!(ev.ctrlKey || ev.metaKey) &&
	!!ev.shiftKey &&
	String(ev.key ?? "").toLowerCase() === "v";

/**
 * **What this paste is, for this screen.** `clip` is
 * [`read_clipboard`]'s answer, `budget` this island's refinement,
 * `can_read_paths` whether a shell's read-a-path door is here at all
 * (`stores/bridge.ts`'s `read_path`), and `as_contents` the person's own
 * override ([`as_contents_key`]). `null` when there is nothing to do —
 * and then the screen must do nothing, not say something.
 */
export function decide({
	clip,
	budget = GUARD,
	can_read_paths = false,
	as_contents = false,
} = {}) {
	if (!clip) return null;
	const text = String(clip.text ?? "");
	// The person said so: **the words are contents**, whatever they measure. A
	// clipboard with nothing to type — a screenshot, a file whose text the page
	// cannot see — has no such answer and falls through to the legs below.
	if (as_contents && text.trim()) return { action: "words", text };
	if (clip.files?.length) return { action: "attach", files: clip.files, paths: [] };
	if (clip.paths?.length)
		return can_read_paths
			? { action: "attach", files: [], paths: clip.paths }
			: { action: "say", why: "paths_no_shell", paths: clip.paths };
	if (!text.trim()) return null;
	return fits_text(text, budget)
		? { action: "words", text }
		: { action: "insert", text, file: { ...PASTED } };
}

/**
 * **Read a pasted path list through the shell's door.** `read` is
 * `stores/bridge.ts`'s `read_path`; one path at a time, in the order pasted,
 * and a refusal is the door's own sentence, kept — `said` is what the screen
 * tells the person, and it is never empty when something was refused
 * (`decide`'s `attach` with paths is a promise, and this is the half that
 * keeps it).
 */
export async function read_pasted(paths, read) {
	const files = [];
	const refused = [];
	for (const path of paths ?? []) {
		try {
			files.push(await read(path));
		} catch (err) {
			refused.push(String(err?.message ?? err));
		}
	}
	return { files, refused, said: refused.join(" ") };
}
