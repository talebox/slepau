//! Numbers and lists, the way a person reads them.
//!
//! Every one of these was a private copy in whichever verb needed it
//! first (D11): two byte formatters, two thousands-separators, a relative
//! clock `status` reached into `watch` for, and eight drifting spellings
//! of "sign in first". They say the same things, so they are one module —
//! and the wording is here so a change to it is a change everywhere,
//! not in seven of eight places.

/// `512B` / `1.5KB` / `2.3GB` — decimal units, because that is what a
/// disk's box and a photo's Finder entry say. Verbatim from `ingest`,
/// which is where every caller's number already came from.
pub fn bytes(b: u64) -> String {
	const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
	let mut v = b as f64;
	let mut u = 0;
	while v >= 1000.0 && u < UNITS.len() - 1 {
		v /= 1000.0;
		u += 1;
	}
	if u == 0 {
		format!("{b}B")
	} else {
		format!("{v:.1}{}", UNITS[u])
	}
}

/// `1,204` — thousands separated, so "14203 files" stops being a number
/// nobody can read at a glance.
pub fn count(n: usize) -> String {
	let s = n.to_string();
	let mut out = String::with_capacity(s.len() + s.len() / 3);
	for (i, c) in s.chars().enumerate() {
		if i > 0 && (s.len() - i).is_multiple_of(3) {
			out.push(',');
		}
		out.push(c);
	}
	out
}

/// `just now` / `2m ago` / `3h ago` / `2d ago` — how long since, in the
/// one unit that matters at that distance.
pub fn ago(secs: u64) -> String {
	match secs {
		0..60 => "just now".into(),
		60..3_600 => format!("{}m ago", secs / 60),
		3_600..86_400 => format!("{}h ago", secs / 3_600),
		_ => format!("{}d ago", secs / 86_400),
	}
}

/// The first `n` of `items`, indented two spaces, then `…and N more` —
/// the shape both the adopt audit and the cutover heads-up already print,
/// with the take count and the tail the caller's business rather than two
/// nearly-identical functions. `tail` follows "more", so a caller that
/// wants `...and 3 more, all in the receipt.` passes
/// `", all in the receipt"`.
///
/// Every line ends in a newline, including the last, so this drops
/// straight into a bigger message.
pub fn top_n<T>(
	items: &[T],
	n: usize,
	line: impl Fn(&T) -> String,
	tail: &str,
) -> String {
	let mut s = String::new();
	for item in items.iter().take(n) {
		s.push_str("  ");
		s.push_str(&line(item));
		s.push('\n');
	}
	if items.len() > n {
		s.push_str(&format!(
			"  ...and {} more{tail}.\n",
			count(items.len() - n)
		));
	}
	s
}

/// The one "you're not signed in" line — `history`'s wording, which is
/// the crate's best: it names the verb *and* the flag the reader needs,
/// so nobody has to go looking for `--family`.
pub fn sign_in_line() -> &'static str {
	"Sign in first: `dacru login <user> --family <key|invite>`."
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Verbatim from `ingest`: the same numbers, the same spelling.
	#[test]
	fn bytes_read_in_the_units_a_disk_is_sold_in() {
		assert_eq!(bytes(0), "0B");
		assert_eq!(bytes(999), "999B");
		assert_eq!(bytes(1_000), "1.0KB");
		assert_eq!(bytes(1_500), "1.5KB");
		assert_eq!(bytes(2_300_000_000), "2.3GB");
		// The ladder stops at TB rather than inventing a unit
		assert_eq!(bytes(5_000_000_000_000_000), "5000.0TB");
	}

	#[test]
	fn counts_separate_their_thousands() {
		assert_eq!(count(0), "0");
		assert_eq!(count(999), "999");
		assert_eq!(count(1_000), "1,000");
		assert_eq!(count(14_203), "14,203");
		assert_eq!(count(1_000_000), "1,000,000");
	}

	/// Verbatim from `watch`, which `status` and `history` already borrow.
	#[test]
	fn ago_reads_like_a_human_said_it() {
		assert_eq!(ago(5), "just now");
		assert_eq!(ago(120), "2m ago");
		assert_eq!(ago(7_200), "2h ago");
		assert_eq!(ago(200_000), "2d ago");
	}

	#[test]
	fn a_long_list_names_a_few_and_counts_the_rest() {
		let all: Vec<usize> = (0..8).collect();
		assert_eq!(
			top_n(&all, 5, |n| format!("file{n}"), ""),
			"  file0\n  file1\n  file2\n  file3\n  file4\n  ...and 3 more.\n"
		);
		// The tail is the caller's, so the receipt line survives the merge
		assert_eq!(
			top_n(&all, 7, |n| format!("f{n}"), ", all in the receipt"),
			"  f0\n  f1\n  f2\n  f3\n  f4\n  f5\n  f6\n  ...and 1 more, all in \
			 the receipt.\n"
		);
		// Nothing to say when everything fits
		assert_eq!(top_n(&all[..2], 5, |n| n.to_string(), ""), "  0\n  1\n");
		assert_eq!(top_n::<usize>(&[], 5, |n| n.to_string(), ""), "");
	}
}
