import { Parser, HtmlRenderer } from "commonmark"
import { REGEX_ACCESS, REGEX_CHUNK, REGEX_IMAGE, REGEX_MEDIA, REGEX_TITLE, REGEX_VIDEO } from "./utils";

export const parser = new Parser();
export const renderer_html = new HtmlRenderer();

export function mdToHtml(md) {
	if (!md) return null;
	const parsed = parser.parse(md);
	return renderer_html.render(parsed)
}
export function valueTransform(value) {
	value = value.replace(REGEX_TITLE, (m, p1, p2) => `# ${p1} `);
	value = value.replace(/\[ \]/g, '&#x2610;');
	value = value.replace(/\[x\]/g, '&#x2612;');
	value = value.replace(/\[check\]/g, '&#x2713;');
	value = value.replace(REGEX_ACCESS, "");

	// Media keys here are *the media service's ladder values and defaults*,
	// verbatim. Bounds are quantized up (`480x` → `500x`), so off-ladder numbers
	// only ever made the `w` descriptors lie about the artifact the browser would
	// get; and a codec/bitrate that isn't the stored default is a second full
	// transcode of every embedded video. Mirrored in `chunk/src/format.rs` — both
	// render the same markdown, so they have to agree.
	value = value.replace(REGEX_IMAGE, (m, id) =>
		`<img
		style="display: block"
		src="/media/media/${id}?max=1000x"
		srcset="
			/media/media/${id}?max=500x   500w,
			/media/media/${id}?max=1000x 1000w,
			/media/media/${id}?max=2000x 2000w
		"
		sizes="(min-width:800px) 800px, 100vw"
	/>`
	)
	// Poster and source are the pre-warmed keys (`ss=1`: frame 0 of real video is
	// routinely black). A webm alternative used to come first, which meant a vp9
	// encode of every video for browsers that all play h264 anyway.
	value = value.replace(REGEX_VIDEO, (m, id) =>
		`\
<video controls poster="/media/media/${id}?type=image/webp&max=1000_2&ss=1"> \
<source src=\"/media/media/${id}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k\" type=\"video/mp4\" /> \
	Your browser doesn't support HTML video. Click to download \
	<a href=\"/media/media/${id}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k\">${id}</a> instead. \
</video>`
	)



	value = value.replace(REGEX_MEDIA, (m, id) => `(/media/media/${id})`);
	return value;
}

export function chunkValueToHtml(value) {
	value = valueTransform(value)

	value = value.replace(REGEX_CHUNK, (m, id) => `(/chunk/page/${id})`);
	return mdToHtml(value);
}