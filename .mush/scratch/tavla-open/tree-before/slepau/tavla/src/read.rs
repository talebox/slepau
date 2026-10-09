//! The default read of one record — the one rule a tool and the prompt share.
//!
//! A record's *bytes* are not what a model should be handed: a note is small
//! and a book is not, and a prompt that inlines whatever was attached pays for
//! every one of them on every turn of the conversation. So there is exactly
//! one answer to "what does this record say, by default?", it lives here, and
//! both callers use it: the resolver, on the model's behalf, when a message
//! carries the record ([`crate::attachments`]), and the model itself, when it
//! asks to read one ([`crate::tools::read_record`]).
//!
//! **A text-bearing record's default read is its head, and — when there is
//! more — an outline of what was left.** The head is the first [`HEAD_LINES`]
//! lines or the first [`HEAD_BYTES`] bytes, **whichever cap is hit first**,
//! cut back to a line end (one enormous line is cut at the byte cap, because
//! no answer is worse than a partial one). The outline is one line of
//! arithmetic: how many lines the head shows, how many bytes of how many, and
//! the line to continue from. It is *the size and the shape plus the opening*
//! — never a guess at headings — and it never exceeds [`OUTLINE_BYTES`], so a
//! default read is bounded by [`HEAD_BYTES`] + 2 + [`OUTLINE_BYTES`] however
//! long the record is. A record that fits is returned whole: a short note
//! reads exactly as it was written.
//!
//! **A record that is not words has no default read of its bytes.** A
//! picture, a video, a song: the model is told what the household already
//! knows about it (its kind, its size, its pages; the caption the librarian
//! wrote, the text it saw in it, the minute it heard) and is never handed a
//! megabyte of pixels. That half is the tool's, reached through the doors
//! that already answer it; this module is the rule for *text*, and only for
//! text.
//!
//! Nothing here does I/O. The caller fetches — [`READ_BYTES`] is the most a
//! *default* read ever needs from the box, and [`MAX_FETCH`] the most an
//! explicit ask ([`crate::tools::read_record`]'s slices) will take — and
//! hands the bytes in.

/// The most lines the default read shows.
pub const HEAD_LINES: usize = 80;

/// The most bytes the default read shows — whichever cap is hit first with
/// [`HEAD_LINES`].
pub const HEAD_BYTES: usize = 8 * 1024;

/// The most the outline line itself can take, so a default read is bounded by
/// [`HEAD_BYTES`] + 2 + this whatever the record. (`proxy.rs`'s
/// `ATTACHMENT_TOKENS` is this bound in tokens, so the wall counts what the
/// prompt actually carries.)
pub const OUTLINE_BYTES: usize = 200;

/// The most text a read fetches from the box: enough of a document's
/// extraction for [`crate::attachments::has_words`] to tell words from a
/// scan, and enough of a long file to build a head and an outline from.
///
/// The outline needs only the record's *size*, which the box says in a
/// `HEAD` — so a default read is the same whatever this is, as long as it is
/// at least [`HEAD_BYTES`], and the resolver and the tool agree byte for byte.
pub const READ_BYTES: usize = 64 * 1024;

/// The most text an explicit ask — `all`, a slice, a page — fetches. A record
/// bigger than this answers what fits, and says so.
pub const MAX_FETCH: usize = 1024 * 1024;

/// poppler's page marker: `pdftotext` writes a form feed after every page of
/// a document. It is what [page_of] reads a page by, and what makes a
/// document's extraction divisible at its own seams.
pub const PAGE_BREAK: char = '\u{c}';

/// The default read of `bytes`: the head, and an outline when there is more.
///
/// `more` is the box's own word that it had more than it gave — a cut fetch,
/// or a body longer than the cap. `total` is the record's own byte length
/// when the caller knows it (the `HEAD`'s `Content-Length`); `None` for a
/// document, whose *words* are not its bytes, and the outline then says
/// "and there is more" rather than inventing a number.
pub fn default_read(bytes: &[u8], more: bool, total: Option<u64>) -> String {
	let text = String::from_utf8_lossy(bytes);
	let head = head(&text);
	// The whole record: nothing was cut by the box, and nothing by the head.
	if !more && head.len() == text.len() {
		return text.into_owned();
	}
	let shown = head.len();
	let lines = head.lines().count();
	let rest = match total {
		Some(total) if total as usize > shown => format!("{shown} of {total} bytes"),
		_ => format!("{shown} bytes, and there is more"),
	};
	let what = if lines == 1 { "line" } else { "lines" };
	format!(
		"{head}\n\n(default read: {lines} {what} — {rest}. Ask for the rest, or from_line={}.)",
		lines + 1,
	)
}

/// The head of `text`: its first [`HEAD_LINES`] lines or its first
/// [`HEAD_BYTES`] bytes, whichever comes first, cut back to a line end. The
/// whole of a text that fits either cap.
pub fn head(text: &str) -> &str {
	let mut by_lines = text.len();
	let mut seen = 0;
	for (at, byte) in text.char_indices() {
		if byte == '\n' {
			seen += 1;
			if seen == HEAD_LINES {
				by_lines = at + 1;
				break;
			}
		}
	}
	let mut cap = by_lines.min(HEAD_BYTES);
	while cap > 0 && !text.is_char_boundary(cap) {
		cap -= 1;
	}
	match text[..cap].rfind('\n') {
		// Half a line is a sentence the model can't place; end where one did
		Some(last) if cap != text.len() => &text[..=last],
		// …and a single line longer than the cap is cut at the cap, because
		// naming the record is worse than showing most of it
		_ => &text[..cap],
	}
}

/// `count` lines of `text` from line `from` (1-based): the slice a model asks
/// for when the default read wasn't enough. Past the end is whatever is left,
/// which may be nothing.
pub fn slice_lines(text: &str, from: usize, count: usize) -> String {
	text
		.lines()
		.skip(from.saturating_sub(1))
		.take(count)
		.collect::<Vec<_>>()
		.join("\n")
}

/// `count` bytes of `text` from byte `from` (0-based), on character
/// boundaries so a slice is never half of a letter.
pub fn slice_bytes(text: &str, from: usize, count: usize) -> String {
	let mut start = from.min(text.len());
	while start < text.len() && !text.is_char_boundary(start) {
		start += 1;
	}
	let mut end = start.saturating_add(count).min(text.len());
	while end < text.len() && !text.is_char_boundary(end) {
		end += 1;
	}
	text[start..end].to_string()
}

/// Are these bytes words? True for valid UTF-8 — and, because a cut fetch
/// can halve the last character of a real text file, true when dropping up to
/// three trailing bytes makes it valid. A binary body fails both, which is
/// what names a record "not words this box reads".
pub fn reads_as_text(bytes: &[u8]) -> bool {
	if std::str::from_utf8(bytes).is_ok() {
		return true;
	}
	(1..=3).any(|cut| {
		bytes.len() > cut && std::str::from_utf8(&bytes[..bytes.len() - cut]).is_ok()
	})
}

/// Page `page` (1-based) of a document's extracted words — the seam poppler's
/// own form feed marks. `None` past the last page.
pub fn page_of(text: &str, page: usize) -> Option<String> {
	let pages: Vec<&str> = text.split(PAGE_BREAK).collect();
	// A trailing break leaves an empty tail that is no page at all
	let pages = if pages.last().is_some_and(|last| last.is_empty()) {
		&pages[..pages.len() - 1]
	} else {
		&pages[..]
	};
	page
		.checked_sub(1)
		.and_then(|at| pages.get(at))
		.map(|page| page.to_string())
}

#[cfg(test)]
mod tests {
	use super::*;

	/// `n` lines, a letter each, so a line count is readable.
	fn lines(n: usize) -> String { (0..n).map(|i| format!("line {i}\n")).collect() }

	#[test]
	fn a_short_record_is_read_whole() {
		let note = "the lake trip was 2019";
		assert_eq!(
			default_read(note.as_bytes(), false, Some(note.len() as u64)),
			note
		);
		// …and a head of fewer lines than the cap is the whole of it
		let short = lines(3);
		assert_eq!(
			default_read(short.as_bytes(), false, Some(short.len() as u64)),
			short
		);
	}

	#[test]
	fn the_head_is_the_first_of_lines_or_bytes_whichever_comes_first() {
		// Many short lines: the line cap is hit first
		let many = lines(HEAD_LINES + 40);
		let by_lines = head(&many);
		assert_eq!(by_lines.lines().count(), HEAD_LINES);
		assert!(by_lines.len() < HEAD_BYTES, "the line cap came first");
		assert!(by_lines.ends_with('\n'), "cut at a line end");

		// Few long lines: the byte cap is hit first, cut back to a line end
		let long = format!(
			"{}\n{}\n{}\n",
			"x".repeat(HEAD_BYTES / 2),
			"y".repeat(HEAD_BYTES / 2),
			"z".repeat(HEAD_BYTES / 2),
		);
		let by_bytes = head(&long);
		assert!(by_bytes.len() <= HEAD_BYTES, "{}", by_bytes.len());
		assert!(by_bytes.ends_with('\n'), "cut back to a line end");
		assert_eq!(
			by_bytes.len(),
			HEAD_BYTES / 2 + 1,
			"the second line is left"
		);

		// One enormous line: no line end to cut back to, so the byte cap is
		// the cut, and the read is not empty
		let one = "z".repeat(HEAD_BYTES * 3);
		assert_eq!(head(&one).len(), HEAD_BYTES);
	}

	#[test]
	fn the_outline_names_the_size_and_the_shape_and_never_exceeds_its_cap() {
		let book = lines(5_000);
		let read = default_read(book.as_bytes(), false, Some(book.len() as u64));
		let (shown, rest) = read.split_once("\n\n(default read:").expect("an outline");
		let shown = shown.to_string();
		let outline = format!("(default read:{rest}");
		assert_eq!(shown.lines().count(), HEAD_LINES);
		assert!(outline.contains(&format!("{} of {} bytes", shown.len(), book.len())));
		assert!(
			outline.contains(&format!("from_line={}", HEAD_LINES + 1)),
			"{outline}"
		);
		assert!(
			outline.len() <= OUTLINE_BYTES,
			"the outline is bounded: {}",
			outline.len()
		);
		// …and so is the whole read, whatever the record
		assert!(
			read.len() <= HEAD_BYTES + 2 + OUTLINE_BYTES,
			"{}",
			read.len()
		);
	}

	#[test]
	fn an_unknown_total_says_there_is_more_rather_than_a_number() {
		// A document's words: the box had more, and no size for it
		let cut = "a page of words\n".repeat(50);
		let read = default_read(cut.as_bytes(), true, None);
		assert!(read.contains("and there is more"), "{read}");
		assert!(read.contains("from_line="), "{read}");
		// …and the twelve-digit total of a huge record still fits the outline
		let read = default_read(cut.as_bytes(), true, Some(u64::MAX));
		assert!(
			read.len() <= HEAD_BYTES + 2 + OUTLINE_BYTES,
			"{}",
			read.len()
		);
	}

	#[test]
	fn a_slice_past_the_end_is_what_is_left_and_garbage_asks_nothing() {
		let text = "one\ntwo\nthree\n";
		assert_eq!(slice_lines(text, 2, 1), "two");
		assert_eq!(slice_lines(text, 2, 9), "two\nthree");
		assert_eq!(slice_lines(text, 99, 9), "");
		assert_eq!(slice_lines(text, 0, 2), "one\ntwo", "0 is as good as 1");

		assert_eq!(slice_bytes("héllo", 0, 2), "hé");
		assert_eq!(slice_bytes("héllo", 0, 1), "h");
		assert_eq!(
			slice_bytes("héllo", 1, 1),
			"é",
			"a straddled letter slides on"
		);
		assert_eq!(slice_bytes("héllo", 99, 99), "");
	}

	#[test]
	fn words_are_valid_utf8_and_a_halved_last_letter_still_counts() {
		assert!(reads_as_text(b"a note\n"));
		assert!(reads_as_text("héllo wörld".as_bytes()));
		// A cut fetch may halve the final character: still words
		let cut = "aé".as_bytes();
		assert!(reads_as_text(&cut[..2]), "é cut in half");
		// A binary body is not
		assert!(!reads_as_text(&[0x00, 0xff, 0xfe, 0x00, 0xff, 0xfe]));
	}

	#[test]
	fn a_page_is_a_page_and_past_the_last_is_nothing() {
		let doc = "page one\u{c}page two\u{c}page three\u{c}";
		assert_eq!(page_of(doc, 1).as_deref(), Some("page one"));
		assert_eq!(page_of(doc, 3).as_deref(), Some("page three"));
		assert_eq!(page_of(doc, 4), None, "no fourth page");
		assert_eq!(page_of(doc, 0), None, "pages are 1-based");
	}
}
