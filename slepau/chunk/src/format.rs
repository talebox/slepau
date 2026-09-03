use common::utils::{REGEX_ACCESS, REGEX_TITLE};
use lazy_static::lazy_static;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd, html};
use regex::Regex;

/// GitHub-flavoured: CommonMark plus tables and strikethrough, raw html
/// passed through. The mirror of `web/common/utils/formatting.js` (marked,
/// gfm) — both render the same markdown, so they have to agree, and the
/// tests below pin the shapes they agree on.
fn md_to_html(value: &str) -> String {
	let mut options = Options::empty();
	options.insert(Options::ENABLE_STRIKETHROUGH);
	options.insert(Options::ENABLE_TABLES);

	// A ```mermaid fence is left as `<pre class="mermaid">source</pre>` for
	// the browser to draw (`web/common/utils/diagrams.js`); its text still
	// goes through the writer, escaped like any other.
	let mut in_diagram = false;
	let parser = Parser::new_ext(value, options).map(|event| match event {
		Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(ref info)))
			if info.split_whitespace().next() == Some("mermaid") =>
		{
			in_diagram = true;
			Event::Html("<pre class=\"mermaid\">".into())
		},
		Event::End(TagEnd::CodeBlock) if in_diagram => {
			in_diagram = false;
			Event::Html("</pre>\n".into())
		},
		event => event,
	});

	let mut html_output = String::with_capacity(value.len() * 3);
	html::push_html(&mut html_output, parser);
	html_output
}

pub fn value_transform(value: &str) -> String {
	lazy_static! {
		static ref REPLACEMENTS: [(Regex, &'static str); 9] = [
			(REGEX_TITLE.clone(), "# $1\n"),
			(Regex::new(r"\[ \]").unwrap(), "&#x2610;"),
			(Regex::new(r"\[[xX]\]").unwrap(), "&#x2612;"),
			(Regex::new(r"\[check\]").unwrap(), "&#x2713;"),
			(REGEX_ACCESS.clone(), ""),
			(
				Regex::new(concat!(r"\(media/(", env!("REGEX_PROQUINT"), r")\)")).unwrap(),
				"(/media/media/$1)"
			),
			// Media keys here are *the media service's ladder values and defaults*,
			// verbatim. Bounds are quantized up (`480x` → `500x`), so off-ladder numbers
			// only ever made the `w` descriptors lie about the artifact the browser
			// would get; and a codec/bitrate that isn't the stored default is a second
			// full transcode of every embedded video. Keep this in step with
			// `web/common/utils/formatting.js` and media's `default_version`.
			(
				Regex::new(concat!(r"\(image/(", env!("REGEX_PROQUINT"), r")\)")).unwrap(),
				r#"<img
	style="display: block"
	src="/media/media/$1?max=1000x"
	srcset="
		/media/media/$1?max=500x   500w,
		/media/media/$1?max=1000x 1000w,
		/media/media/$1?max=2000x 2000w
	"
	sizes="(min-width:800px) 800px, 100vw"
/>"#
			),
			(
				Regex::new(concat!(r"\(video/(", env!("REGEX_PROQUINT"), r")\)")).unwrap(),
				// The poster is the pre-warmed one (`ss=1`: frame 0 of real video is
				// routinely black), and the single source is the pre-warmed default
				// version. A webm alternative used to come first, which meant a vp9
				// encode of every video for browsers that all play h264 anyway.
				"\
	<video controls poster=\"/media/media/$1?type=image/webp&max=1000_2&ss=1\"> \
	<source src=\"/media/media/$1?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k\" type=\"video/mp4\" /> \
	Your browser doesn't support HTML video. Click to download \
	<a href=\"/media/media/$1?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k\">$1</a> instead. \
	</video>"
			),
			(
				Regex::new(concat!(r"\(chunks?/(", env!("REGEX_PROQUINT"), r")\)")).unwrap(),
				"(/page/$1)"
			),
		];
	}

	let mut value = value.to_string();
	for (regex, rep) in REPLACEMENTS.as_ref() {
		value = regex.replace_all(&value, *rep).to_string();
	}

	value
}
pub fn value_to_html(value: &str) -> String { md_to_html(&value_transform(value)) }

#[cfg(test)]
mod test {
	use super::*;

	/// The tidier's title replacement (`# $1\n`): unchanged on the shapes
	/// that always parsed, and the hyphen amnesty only ever *adds* parses.
	/// Pinned beside the regex change so a tune that moves capture 1 shows
	/// up here, not in rendered notes.
	#[test]
	fn the_tidier_keeps_titles_and_drops_arrows() {
		// Unchanged cases
		assert_eq!(value_transform("# Notes\n"), "# Notes\n");
		assert_eq!(value_transform("# Notes\nbody"), "# Notes\nbody");
		// An arrow tidies down to the title
		assert_eq!(value_transform("# Trip -> losab_barub\n"), "# Trip\n");
		// New-good: a dashed title now parses, and tidies to itself
		assert_eq!(value_transform("# E-mail drafts\n"), "# E-mail drafts\n");
		assert_eq!(
			value_transform("# 2024-08 log -> losab_barub\n"),
			"# 2024-08 log\n"
		);
		// Still-refused shapes pass through untouched
		assert_eq!(value_transform("# Foo -\n"), "# Foo -\n");
		assert_eq!(value_transform("# A->B notes\n"), "# A->B notes\n");
	}

	/// Embedded media must ask for keys the media service *pre-warms*, or every
	/// note with a picture in it queues conversions nobody asked for. Pinned here
	/// because the same substitution exists twice — `web/common/utils/formatting.js`
	/// renders the editor preview — and the two silently drifting is invisible
	/// until a server is busy transcoding.
	#[test]
	fn embedded_media_uses_canonical_keys() {
		let html = value_transform("(image/babab_babab_babab_babab)");
		// Ladder values only: bounds quantize up, so `480x` would serve a 500px
		// artifact while telling the browser it's 480 wide
		for size in ["max=500x   500w", "max=1000x 1000w", "max=2000x 2000w"] {
			assert!(html.contains(size), "{html}");
		}
		assert!(!html.contains("max=x"), "an unbounded entry isn't a width");

		let html = value_transform("(video/babab_babab_babab_babab)");
		// The pre-warmed poster, transform and all
		assert!(html.contains("?type=image/webp&max=1000_2&ss=1"), "{html}");
		// The stored default version, spelled as a codec *family*
		assert!(
			html.contains("?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k"),
			"{html}"
		);
		// One source: every browser with `<video>` plays h264, and a webm
		// alternative is a second full transcode per video
		assert_eq!(html.matches("<source").count(), 1, "{html}");

		// Plain media links are untouched paths, not versions
		assert_eq!(
			value_transform("(media/babab_babab_babab_babab)"),
			"(/media/media/babab_babab_babab_babab)"
		);
	}

	/// The shapes `formatting.js` (marked, gfm) renders too — a table is a
	/// table on both sides of the wire, and a mermaid fence is the block the
	/// browser draws, not a code block. Pinned by `formatting.test.js` over
	/// there with the same inputs.
	#[test]
	fn tables_and_diagrams_agree_with_the_web() {
		let html = value_to_html("| Name | Age |\n| --- | ---: |\n| Ann | 3 |\n");
		for tag in [
			"<table>",
			"<thead>",
			"<th>Name</th>",
			"<tbody>",
			"<td>Ann</td>",
		] {
			assert!(html.contains(tag), "{html}");
		}
		assert!(!html.contains("<p>| Name"), "{html}");

		assert_eq!(
			value_to_html("```mermaid\ngraph TD; A-->B\n```\n"),
			"<pre class=\"mermaid\">graph TD; A--&gt;B\n</pre>\n"
		);
		// The info string's first word is the language, like every other fence
		assert!(
			value_to_html("```mermaid extra\nA\n```\n").starts_with("<pre class=\"mermaid\">")
		);
		// Any other fence is still a code block, and raw html still passes
		assert!(
			value_to_html("```js\nlet a\n```\n")
				.contains("<pre><code class=\"language-js\">let a\n</code></pre>")
		);
		assert!(value_to_html("a <b>bold</b> line\n").contains("<b>bold</b>"));
	}
}
