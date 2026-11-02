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

/**
 * The file outline's own two paths, in the same 24×24 box: the sheet with its
 * folded corner. The family glyph below sits inside it.
 *
 * Here beside the glyphs rather than in one drawer's markup, because two
 * surfaces draw this file now — the library's tile (`Media.svelte`) and a
 * chat's card for the same record (`tavla`'s band).
 */
export const OUTLINE = [
	"M14 3v4a1 1 0 0 0 1 1h4",
	"M17 21H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h7l5 5v11a2 2 0 0 1-2 2z",
]

/** Glyph paths live inside the 24×24 file outline (body ≈ x 7–17, y 10–18). */
export const FAMILIES = {
	/* **A sound is a ▷ in a file**, the same bare transport the pill draws
	   (`@comps/SoundPill.svelte`): the wave is the picture a sound gets when the
	   box has one, and this is the mark for when it has none. Without this entry
	   a recording landed in `file` with every other unknown binary — a muted sheet
	   with nothing in it (owner's eye, 2026-11-02: *do we not have a proper icon
	   for audio?*). */
	audio: { hue: 265, glyph: ["M10.2 11.6l4.2 2.6-4.2 2.6z"] },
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
	wav: "audio", mp3: "audio", flac: "audio", ogg: "audio", oga: "audio",
	opus: "audio", m4a: "audio", m4b: "audio", aac: "audio", aif: "audio",
	aiff: "audio", wma: "audio", mid: "audio", midi: "audio", amr: "audio",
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
	const ext = ext_of(name)
	if (ext && EXT[ext]) return EXT[ext]
	const t = (type ?? "").toLowerCase()
	if (t.startsWith("audio/")) return "audio"
	if (t.startsWith("font/")) return "font"
	if (t.startsWith("text/")) return "text"
	const subtype = t.split("/").pop() ?? ""
	for (const [re, family] of SUBTYPE) if (re.test(subtype)) return family
	return "file"
}

const ext_of = (name) => /\.([a-z0-9]{1,8})$/i.exec(name ?? "")?.[1]?.toLowerCase()

// Vendor subtypes spell a whole ancestry
// (`vnd.openxmlformats-officedocument.wordprocessingml.document`); a human
// says "docx".
const VND = [
	[/wordprocessingml/, "docx"],
	[/spreadsheetml/, "xlsx"],
	[/presentationml/, "pptx"],
	[/opendocument\.text/, "odt"],
	[/opendocument\.spreadsheet/, "ods"],
	[/opendocument\.presentation/, "odp"],
]

/**
 * The tile's chip: a short word for what the file *is*. The extension first —
 * it's what the user calls the file — then a cleaned mime subtype, and
 * `"file"` for anything that would still read like a spec.
 */
export function label_of(type = "", name = "") {
	const ext = ext_of(name)
	if (ext && /[a-z]/.test(ext)) return ext
	const t = (type ?? "").toLowerCase().split("/").pop()?.split(/[+;]/)[0] ?? ""
	for (const [re, label] of VND) if (re.test(t)) return label
	const short = t.replace(/^x-/, "").replace(/^vnd\./, "")
	return !short || short === "octet-stream" || short.length > 10 || short.includes(".")
		? "file"
		: short
}
