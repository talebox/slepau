use common::{note, utils::REGEX_PROQUINT};
use lazy_static::lazy_static;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd, html};
use regex::Regex;

/// GitHub-flavoured: CommonMark plus tables and strikethrough, raw html
/// passed through. The mirror of `web/common/utils/formatting.js` (marked,
/// gfm) — both render the same markdown, so they have to agree, and the
/// tests below pin the shapes they agree on. The media substitutions agree
/// byte for byte; the *text* they render does not, because `marked` escapes
/// `'` (`doesn&#39;t`) and pulldown-cmark escapes only `&<>` (`doesn't`) —
/// same display, not the same bytes.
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

/// The substitutions every rendering shares: checkboxes become glyphs, media
/// embeds ask for kurji's pre-warmed ladder, chunk links become page paths.
///
/// There used to be two more, and both retired with v2 (`docs/notes.md`): the
/// tidier rewrote line 1 down to its title and stripped `share:` lines, back
/// when the whole value was what got rendered. Now the rendering is the
/// *body* and neither line 1 nor the block is in it, so there is nothing left
/// to tidy away — and a `share:`-shaped line in somebody's prose is prose.
pub fn tidy(text: &str) -> String {
	lazy_static! {
		static ref REPLACEMENTS: [(Regex, &'static str); 8] = [
			(Regex::new(r"\[ \]").unwrap(), "&#x2610;"),
			(Regex::new(r"\[[xX]\]").unwrap(), "&#x2612;"),
			(Regex::new(r"\[check\]").unwrap(), "&#x2713;"),
			(
				Regex::new(&format!(r"\(media/({REGEX_PROQUINT})\)")).unwrap(),
				"(/kurji/kurji/$1)"
			),
			// Media keys here are *kurji's own ladder values and defaults*,
			// verbatim. Bounds are quantized up (`480x` → `500x`), so off-ladder numbers
			// only ever made the `w` descriptors lie about the artifact the browser
			// would get; and a codec/bitrate that isn't the stored default is a second
			// full transcode of every embedded video. Keep this in step with
			// `web/common/utils/formatting.js` and kurji's `default_version`.
			(
				Regex::new(&format!(r"\(image/({REGEX_PROQUINT})\)")).unwrap(),
				r#"<img
	style="display: block"
	src="/kurji/kurji/$1?max=1000x"
	srcset="
		/kurji/kurji/$1?max=500x   500w,
		/kurji/kurji/$1?max=1000x 1000w,
		/kurji/kurji/$1?max=2000x 2000w
	"
	sizes="(min-width:800px) 800px, 100vw"
/>"#
			),
			(
				Regex::new(&format!(r"\(video/({REGEX_PROQUINT})\)")).unwrap(),
				// The poster is the pre-warmed one (`ss=1`: frame 0 of real video is
				// routinely black), and the single source is the pre-warmed default
				// version. A webm alternative used to come first, which meant a vp9
				// encode of every video for browsers that all play h264 anyway. The
				// `\`-continuations strip the source indentation, so these bytes are
				// exactly `formatting.js`'s video template's, tab for tab.
				"\
	<video controls poster=\"/kurji/kurji/$1?type=image/webp&max=1000_2&ss=1\"> \
	<source src=\"/kurji/kurji/$1?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k\" type=\"video/mp4\" /> \
	Your browser doesn't support HTML video. Click to download \
	<a href=\"/kurji/kurji/$1?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k\">$1</a> instead. \
	</video>"
			),
			(
				Regex::new(&format!(r"\(audio/({REGEX_PROQUINT})\)")).unwrap(),
				// The audio player, the video branch's twin: the **bare URL**. For a
				// container a browser decodes (wav, flac, ogg/opus, m4a/mp4-aac, mp3)
				// that is the record's own default (`db::DEFAULT_VERSION`) — the
				// original itself, so no build to be cold. A named version key would
				// be a *definite* one: never answered with another file's bytes, but
				// held (or `202`) until its own artifact lands, and a `<audio>` has no
				// upgrade latch. `formatting.js` carries why the key was wrong.
				"\
	<audio controls> \
	<source src=\"/kurji/kurji/$1\" /> \
	Your browser doesn't support HTML audio. Click to download \
	<a href=\"/kurji/kurji/$1\">$1</a> instead. \
	</audio>"
			),
			(
				Regex::new(&format!(r"\(chunks?/({REGEX_PROQUINT})\)")).unwrap(),
				"(/page/$1)"
			),
		];
	}

	let mut value = text.to_string();
	for (regex, rep) in REPLACEMENTS.as_ref() {
		value = regex.replace_all(&value, *rep).to_string();
	}

	value
}

/// **A note's body, as HTML.** Line 1 is the title and the block is the
/// metadata, and neither is part of what a reader reads: the page takes its
/// title from the field and renders this (`docs/notes.md`, "Views carry the
/// fields"). A value that is no note — a draft — is rendered whole, since it
/// has no regions to leave out.
pub fn value_to_html(value: &str) -> String {
	let body = note::extract(value)
		.map(|note| note.body)
		.unwrap_or_else(|| value.to_string());
	md_to_html(&tidy(&body))
}

#[cfg(test)]
mod test {
	use super::*;

	/// **The HTML is the body, and only the body.** Line 1 and the block are
	/// the two regions a reader already got: the title rides `props.title`
	/// into the `<title>` and the page's own heading, and the block is
	/// metadata — "the line above it is blank" and all — which was never
	/// prose and is not rendered as any.
	#[test]
	fn the_tidier_renders_the_body_and_neither_line_one_nor_the_block() {
		let value = "# Trip\n\nPack socks\n\nid: losab_barub\nparents: \
					 babab_dabab\nshare: nina r\nalbum: v1\n";
		let html = value_to_html(value);
		assert!(html.contains("Pack socks"), "{html}");
		assert!(
			!html.contains("Trip"),
			"line 1 is the title, not the body: {html}"
		);
		for gone in ["id:", "parents:", "share:", "album:", "losab_barub"] {
			assert!(!html.contains(gone), "'{gone}' reached the page: {html}");
		}
	}

	/// A value that is no note has no regions to leave out: a draft is
	/// rendered whole, exactly as it always was.
	#[test]
	fn a_draft_is_still_rendered_whole() {
		assert!(value_to_html("no heading yet").contains("no heading yet"));
	}

	/// **A prop-shaped line in the body is prose.** A trailing `key: value`
	/// run with no blank line above it is the tail of somebody's sentence
	/// (`docs/notes.md`), so it renders; the same run set off by a blank line
	/// is a block, and a block is metadata.
	#[test]
	fn prose_that_looks_like_a_block_still_renders() {
		let html = value_to_html("# Note\n\nsock, then\ndeadline: friday\n");
		assert!(html.contains("deadline: friday"), "{html}");
		let html = value_to_html("# Note\n\ndeadline: friday\n");
		assert!(!html.contains("deadline"), "that one is metadata: {html}");
	}

	/// Embedded media must ask for a URL the media service *pre-warms* or
	/// resolves without a build — the ladder's keys for a picture and a video,
	/// and for audio the record's own default (`db::DEFAULT_VERSION`: the
	/// original for a container a browser decodes) — or every note queues
	/// conversions nobody asked for. Pinned here because the same substitution
	/// exists twice — `web/common/utils/formatting.js` renders the editor
	/// preview — and the two silently drifting is invisible until a server is
	/// busy transcoding.
	#[test]
	fn embedded_media_uses_canonical_keys() {
		let html = tidy("(image/babab_babab_babab_babab)");
		// Ladder values only: bounds quantize up, so `480x` would serve a 500px
		// artifact while telling the browser it's 480 wide
		for size in ["max=500x   500w", "max=1000x 1000w", "max=2000x 2000w"] {
			assert!(html.contains(size), "{html}");
		}
		assert!(!html.contains("max=x"), "an unbounded entry isn't a width");

		let html = tidy("(video/babab_babab_babab_babab)");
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
			tidy("(media/babab_babab_babab_babab)"),
			"(/kurji/kurji/babab_babab_babab_babab)"
		);

		// **The audio player, pinned byte for byte.** `formatting.test.js`
		// asserts this exact string, so the twins are one sentence on both
		// sides of the wire. The URL is the **bare** one — the record's own
		// default, which for a container a browser decodes is the original
		// itself (`DEFAULT_VERSION`), so there is no build to hold for and no
		// key a definite ask could answer with another file's bytes.
		let id = "babab_babab_babab_babab";
		let url = format!("/kurji/kurji/{id}");
		assert_eq!(
			tidy(&format!("(audio/{id})")),
			format!(
				"<audio controls> <source src=\"{url}\" /> \
				Your browser doesn't support HTML audio. Click to download \
				<a href=\"{url}\">{id}</a> instead. </audio>"
			),
			"the audio embed is a player, not a download link"
		);
		// …and it is a mention, not a whole-line rule: the element lands in
		// the middle of somebody's sentence
		let prose = value_to_html(&format!("hear (audio/{id}) now"));
		assert!(prose.contains("hear <audio controls>"), "{prose}");
		assert!(prose.contains("</audio> now"), "{prose}");
		// A shape that is no embed stays prose: five-letter groups are an id,
		// and a short one is nobody's media
		assert_eq!(tidy("(audio/bob)"), "(audio/bob)");

		// **The video player, pinned byte for byte too.** `formatting.test.js`'s
		// "a video embed becomes a player" asserts this exact string; the `\`
		// -continuations here strip the source indentation and the JS template's
		// continuations start at column 0, so the two are the same bytes on the
		// wire.
		let url =
			format!("/kurji/kurji/{id}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k");
		assert_eq!(
			tidy(&format!("(video/{id})")),
			format!(
				"<video controls poster=\"/kurji/kurji/{id}?type=image/webp&max=1000_2&ss=1\"> \
				<source src=\"{url}\" type=\"video/mp4\" /> \
				Your browser doesn't support HTML video. Click to download \
				<a href=\"{url}\">{id}</a> instead. </video>"
			),
			"the video embed is a player, not a download link"
		);
		// …a mention too, and a shape that is no embed stays prose
		let video_prose = value_to_html(&format!("watch (video/{id}) now"));
		assert!(
			video_prose.contains("watch <video controls poster="),
			"{video_prose}"
		);
		assert!(video_prose.contains("</video> now"), "{video_prose}");
		assert_eq!(tidy("(video/bob)"), "(video/bob)");

		// **The image embed's indentation is bytes.** The raw string above keeps
		// the tabs it is written with and `formatting.js`'s template carries the
		// same one, so this pins the block the browser gets — the same one-tab
		// drift the video branch had, on the side with no `\`-continuation.
		assert_eq!(
			tidy(&format!("(image/{id})")),
			format!(
				r#"<img
	style="display: block"
	src="/kurji/kurji/{id}?max=1000x"
	srcset="
		/kurji/kurji/{id}?max=500x   500w,
		/kurji/kurji/{id}?max=1000x 1000w,
		/kurji/kurji/{id}?max=2000x 2000w
	"
	sizes="(min-width:800px) 800px, 100vw"
/>"#
			),
			"the image embed's tab is part of the markup"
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
