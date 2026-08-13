/**
 * What a binary's text tile draws: a family, its hue, and a small glyph
 * inside the shared file outline.
 *
 * Media can't picture these files, so the tile pictures the *family* instead —
 * one hue and one mark per family, OKLCH so the chroma (0.14, deliberately
 * light) reads the same across hues. Anything unrecognized stays the plain
 * muted file.
 *
 * Dependency- and DOM-free so it's testable under plain `node --test`.
 */

/** Glyph paths live inside the 24×24 file outline (body ≈ x 7–17, y 10–18). */
export const FAMILIES = {
	archive: { hue: 85, glyph: ["M12 10.2v1.4", "M12 13.1v1.4", "M12 16v1.4"] },
	code: { hue: 250, glyph: ["M9.8 11.8 7.8 14l2 2.2", "M14.2 11.8l2 2.2-2 2.2"] },
	text: { hue: 145, glyph: ["M8 11.5h8", "M8 14h8", "M8 16.5h5"] },
	font: { hue: 305, glyph: ["M9.4 17.2l2.6-6.4 2.6 6.4", "M10.4 14.9h3.2"] },
	program: { hue: 25, glyph: ["M8.5 11.8l2.4 2.4-2.4 2.4", "M12.8 16.6h3.2"] },
	file: { hue: undefined, glyph: [] },
}

// Extensions first: the files that land here often wear
// `application/octet-stream`, where only the name still knows.
const EXT = {
	zip: "archive", gz: "archive", tgz: "archive", tar: "archive",
	bz2: "archive", "7z": "archive", rar: "archive", xz: "archive", zst: "archive",
	js: "code", ts: "code", json: "code", xml: "code", html: "code", css: "code",
	py: "code", rs: "code", sh: "code", nu: "code", yaml: "code", yml: "code",
	toml: "code", svelte: "code",
	txt: "text", md: "text", csv: "text", rtf: "text", log: "text",
	doc: "text", docx: "text", odt: "text",
	ttf: "font", otf: "font", woff: "font", woff2: "font",
	exe: "program", msi: "program", apk: "program", appimage: "program",
	wasm: "program", deb: "program", rpm: "program", iso: "program",
}

const SUBTYPE = [
	[/zip|tar|compress|rar|7z|gzip|zstd|xz-?$/, "archive"],
	[/json|xml|javascript|ecmascript|html|css|yaml|toml|x-sh$/, "code"],
	[/msdownload|executable|sharedlib|wasm|iso9660/, "program"],
]

/** Which family a mime + name lands in — a `FAMILIES` key, `"file"` if none. */
export function family_of(type = "", name = "") {
	const ext = /\.([a-z0-9]+)$/i.exec(name ?? "")?.[1]?.toLowerCase()
	if (ext && EXT[ext]) return EXT[ext]
	const t = (type ?? "").toLowerCase()
	if (t.startsWith("font/")) return "font"
	if (t.startsWith("text/")) return "text"
	const subtype = t.split("/").pop() ?? ""
	for (const [re, family] of SUBTYPE) if (re.test(subtype)) return family
	return "file"
}
