import { Marked } from "marked"
import { REGEX_AUDIO, REGEX_CHUNK, REGEX_IMAGE, REGEX_MEDIA, REGEX_VIDEO } from "./regex.js";

const escape_html = (s) =>
	s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c])

// GitHub-flavoured markdown: CommonMark plus tables and strikethrough. Its
// own instance, so tavla's `marked` (chat text, sanitized) and this one (a
// note, trusted as written) never share settings. Raw HTML passes through
// untouched — the same policy the CommonMark renderer before it had, and what
// the media embeds in `bodyTransform` rely on. Mirrored by
// `chunk/src/format.rs` (pulldown-cmark, tables on); both render the same
// markdown, so they have to agree. The media substitutions (`bodyTransform`
// against `tidy`) do, byte for byte; the *text* they render does not, because
// `marked` escapes `'` (`doesn&#39;t`) where pulldown-cmark escapes only `&<>`
// (`doesn't`) — the same display, not the same bytes.
const md = new Marked({
	gfm: true,
	renderer: {
		// A ```mermaid fence is left as `<pre class="mermaid">source</pre>` for
		// `diagrams.js` to draw once the HTML is in the DOM; every other fence
		// is the default `<pre><code class="language-…">`.
		code({ text, lang, escaped }) {
			if ((lang || "").split(/\s/)[0] !== "mermaid") return false
			const source = text.replace(/\n$/, "") + "\n"
			return `<pre class="mermaid">${escaped ? source : escape_html(source)}</pre>\n`
		},
	},
})

export function mdToHtml(value) {
	if (!value) return null;
	return md.parse(value)
}
export function bodyTransform(value) {
	// **A body, so there is no line 1 and no block in it** (`docs/notes.md`).
	// The tidier used to rewrite the heading and strip `share:` lines, back
	// when the whole value was what got rendered; under v2 the caller renders
	// the field the view carries (`body`), so a `# ` line deeper in a note is
	// an ordinary markdown heading and a `share:`-shaped line is prose. The
	// Rust twin dropped the same two substitutions (`chunk/src/format.rs`).
	value = value.replace(/\[ \]/g, '&#x2610;');
	value = value.replace(/\[x\]/g, '&#x2612;');
	value = value.replace(/\[check\]/g, '&#x2713;');

	// Media keys here are *kurji's ladder values and defaults*,
	// verbatim. Bounds are quantized up (`480x` → `500x`), so off-ladder numbers
	// only ever made the `w` descriptors lie about the artifact the browser would
	// get; and a codec/bitrate that isn't the stored default is a second full
	// transcode of every embedded video. Mirrored in `chunk/src/format.rs` — both
	// render the same markdown, so they have to agree, down to the `/kurji/kurji/`
	// prefix these emit: the embed syntax `(media/<id>)` is note content and never
	// moves, but the url it expands to is a route, and it moved with the rename.
	// A template literal's own indentation is the output, so these lines carry
	// exactly the bytes `chunk/src/format.rs`'s raw string does — one tab, not
	// the two the surrounding code indents with. A raw string keeps what it is
	// written with (no `\`-continuation to strip), so the Rust tab is the
	// markup and this side has to match it.
	value = value.replace(REGEX_IMAGE, (m, id) =>
		`<img
	style="display: block"
	src="/kurji/kurji/${id}?max=1000x"
	srcset="
		/kurji/kurji/${id}?max=500x   500w,
		/kurji/kurji/${id}?max=1000x 1000w,
		/kurji/kurji/${id}?max=2000x 2000w
	"
	sizes="(min-width:800px) 800px, 100vw"
/>`
	)
	// Poster and source are the pre-warmed keys (`ss=1`: frame 0 of real video is
	// routinely black). A webm alternative used to come first, which meant a vp9
	// encode of every video for browsers that all play h264 anyway. The
	// continuations start at column 0, exactly as the audio branch's do, so the
	// lines carry no tab of their own: `chunk/src/format.rs`'s `\`-continuation
	// strips the *Rust* source indentation, and byte-identical markup on the
	// wire is what "the twins agree" means. Pinned by this file's "a video embed
	// becomes a player" against format.rs's `embedded_media_uses_canonical_keys`.
	value = value.replace(REGEX_VIDEO, (m, id) =>
		`\
<video controls poster="/kurji/kurji/${id}?type=image/webp&max=1000_2&ss=1"> \
<source src="/kurji/kurji/${id}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k" type="video/mp4" /> \
Your browser doesn't support HTML video. Click to download \
<a href="/kurji/kurji/${id}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k">${id}</a> instead. \
</video>`
	)
	// The audio twin: the **bare URL**. For a container a browser decodes (wav,
	// flac, ogg/opus, m4a/mp4-aac, mp3) that is the record's own default — the
	// original itself, so the bytes are the ones the person uploaded and there
	// is no build to be cold. Naming a version key here was the bug: a
	// *definite* key is never answered with another file's bytes, but until its
	// own artifact lands it holds the connection (or answers `202 + Retry-After`,
	// a dead end for a media element), and a note's `<audio>` has no upgrade
	// latch to swap a stand-in in. For a container no browser decodes the default
	// *is* the aac/mp4 version, which `INITIAL_VERSIONS` pre-warms at upload — so
	// this URL is never cold either way. Mirrored in `chunk/src/format.rs`.
	value = value.replace(REGEX_AUDIO, (m, id) =>
		`\
<audio controls> \
<source src="/kurji/kurji/${id}" /> \
Your browser doesn't support HTML audio. Click to download \
<a href="/kurji/kurji/${id}">${id}</a> instead. \
</audio>`
	)

	value = value.replace(REGEX_MEDIA, (m, id) => `(/kurji/kurji/${id})`);
	return value;
}

/**
 * **A note's body, as HTML.** The title and the tail block are fields, not
 * prose, and neither is in a body: a card, a page and the editor's preview
 * all render this and none of them ever holds the block (`docs/notes.md`,
 * "Views carry the fields"). The mirror of `format::value_to_html`, which
 * takes a whole value and extracts — this side is handed the body.
 */
export function bodyToHtml(body) {
	let value = bodyTransform(body ?? "")

	value = value.replace(REGEX_CHUNK, (m, id) => `(/chunk/page/${id})`);
	return mdToHtml(value);
}
