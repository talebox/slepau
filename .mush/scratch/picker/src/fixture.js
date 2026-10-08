/**
 * **The fabricated library the picker harness plays** — one manifest of 61
 * records with the shapes the box's own probe carries (`slepau/kurji/src/db/
 * probe.rs`'s `Probe`), in the box's own vocabulary:
 *
 *     kind: raster | raw | vector | video | audio | document   (or no probe)
 *
 * **There is no `text`, `code` or `archive` kind** — `SourceKind` has seven
 * variants and the rest is `Unknown` — so a `.srt`, a `.rs`, a `.zip` or a
 * `.docx` is what it really is: **a record with no probe at all**, which
 * `@utils/media::kind_of` falls back to `unknown` for, and `lens.js::as_of`
 * then draws as the family's *binary card* — the client's own mark, name and
 * chip, with no poster door asked and no wait to show. (An earlier draft of
 * this fixture gave them `kind: "text"`, which is not a kind the box has; that
 * mistake made the harness read as a bug in `Media.svelte`.)
 *
 * Pure data: Node imports `MANIFEST` for the bytes it serves over CDP, the
 * page imports `RECORDS` for the fake store's listing door. The names carry
 * the search set on purpose (see `LAKE_WORDS`).
 */

/** Four of the five quint groups come from here; `id_of` walks it by index. */
const SYL = [
	"ranat", "dozir", "nisum", "kudan", "nonin", "gavam", "noduj", "dusul",
	"bapir", "nulog", "bujod", "dilol", "kotif", "gitug", "voham", "jagof",
	"sohup", "dogim", "falut", "kinar", "kilop", "nudav", "fohit", "zipan",
	"kohuf", "dukag", "vodit", "rukos", "hofos", "zalat", "jafot", "tutij",
	"vojot", "lumud", "fidak", "rojok", "kukob", "kason", "pabuz", "roboz",
	"vopom", "hohim", "nubup", "pakol", "numuf", "riham", "nakaz", "lolum",
	"vafug", "tuzos", "nadob", "jidob", "luhub", "norup", "takig", "vuliv",
	"numad", "gonit", "dupip", "zutuz",
]
const id_of = (i) => {
	// four base-60 digits, shuffled, so the ids read like proquint and stay
	// one-to-one with the index (a keyed listing cannot hold two of the same).
	const g = [i % 60, Math.floor(i / 60) % 60, Math.floor(i / 3600) % 60, Math.floor(i / 216000) % 60]
	return [g[2], g[0], g[3], g[1]].map((k) => SYL[k]).join("_")
}

/** `[name, mime, probe.kind, width, height, duration, pages, has_cover]` — the
 *  kind is the box's own word, and an empty one means **no probe at all** (the
 *  record nobody could measure: a text file, a zip, an unknown extension).
 *  Newest first, which is the order the listing door answers in. */
const TABLE = [
	["lake_house.jpg", "image/jpeg", "raster", 1600, 1200],
	["the_lake_in_winter.mp4", "video/mp4", "video", 1280, 720, 42.5],
	["akelake_edit.png", "image/png", "raster", 900, 900],
	["lak3_sunset.png", "image/png", "raster", 800, 600],
	["LAKE_map_scan.PNG", "image/png", "raster", 1200, 800],
	["blueprint_draft.svg", "image/svg+xml", "vector", 800, 480],
	["coast_landscape.jpg", "image/jpeg", "raster", 1800, 1200],
	["studio_portrait.jpg", "image/jpeg", "raster", 900, 1350],
	["dot_icon_12.png", "image/png", "raster", 12, 12],
	["long_read_screenshot.png", "image/png", "raster", 900, 4800],
	["still_lake_at_dawn.png", "image/png", "raster", 1440, 1080],
	["market_street.jpg", "image/jpeg", "raster", 1920, 1280],
	["window_light.webp", "image/webp", "raster", 1024, 768],
	["loop_4s.gif", "image/gif", "raster", 480, 320],
	["negative_scan.tiff", "image/tiff", "raster", 2400, 1600],
	["phone_dump.heic", "image/heic", "raw", 4032, 3024],
	["shoot_raw_01.CR2", "image/x-canon-cr2", "raw", 5184, 3456],
	["poster_frame.jpg", "image/jpeg", "raster", 2000, 1125],
	["square_study.png", "image/png", "raster", 1000, 1000],
	["panorama_long.jpg", "image/jpeg", "raster", 6000, 900],
	["tall_menu.png", "image/png", "raster", 700, 5200],
	["the_lake_in_winter.srt", "text/plain", "", 0, 0],
	["sky_timelapse.mov", "video/quicktime", "video", 3840, 2160, 96.2],
	["sketch_reel.mkv", "video/x-matroska", "video", 1280, 720, 8.75],
	["room_recording.webm", "video/webm", "video", 640, 360, 210.4],
	["screen_capture.mp4", "video/mp4", "video", 2560, 1440, 63.1],
	["interview_take3.mp4", "video/mp4", "video", 1920, 1080, 1805.5],
	["podcast_ep12.mp3", "audio/mpeg", "audio", 0, 0, 2740, 0, false],
	["voice_note_0814.ogg", "audio/ogg", "audio", 0, 0, 41, 0, true],
	["field_recording.flac", "audio/flac", "audio", 0, 0, 612, 0, false],
	["hum_loop.wav", "audio/wav", "audio", 0, 0, 12, 0, false],
	["manual_142.pdf", "application/pdf", "document", 620, 877, 0, 142],
	["lease_agreement.pdf", "application/pdf", "document", 620, 877, 0, 7],
	["zine_layout.pdf", "application/pdf", "document", 595, 842, 0, 1],
	["annual_report_2025.pdf", "application/pdf", "document", 620, 877, 0, 88],
	["report_final_v3.docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "", 0, 0],
	["notes_meeting.docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "", 0, 0],
	["archive_dump.zip", "application/zip", "", 0, 0],
	["site_backup.tar.gz", "application/gzip", "", 0, 0],
	["fonts_pack.7z", "application/x-7z-compressed", "", 0, 0],
	["photos_2024.rar", "application/vnd.rar", "", 0, 0],
	["parser.rs", "text/plain", "", 0, 0],
	["build.sh", "text/x-shellscript", "", 0, 0],
	["schema.sql", "text/plain", "", 0, 0],
	["view.rs", "text/plain", "", 0, 0],
	["readme.md", "text/markdown", "", 0, 0],
	["changelog.txt", "text/plain", "", 0, 0],
	["rows.csv", "text/csv", "", 0, 0],
	["session.log", "text/plain", "", 0, 0],
	["data.json", "application/json", "", 0, 0],
	["bookmarks.html", "text/html", "", 0, 0],
	["mystery_file.xyz", "application/octet-stream", "", 0, 0],
	["blob_9f2c.bin", "application/octet-stream", "", 0, 0],
	["a_very_long_filename_that_a_camera_wrote_when_it_was_handed_a_folder_of_originals_and_told_to_keep_everything_together_final_final_02.jpg", "image/jpeg", "raster", 1200, 1600],
	["drawing_tablet.psd", "image/vnd.adobe.photoshop", "raster", 2000, 1500],
	["artwork_final.ai", "application/postscript", "vector", 595, 842],
	["lecture_slides.pdf", "application/pdf", "document", 960, 540, 0, 46],
	["family_photo_scan.jpg", "image/jpeg", "raster", 1024, 1536],
	["sticker_sheet.png", "image/png", "raster", 3000, 2000],
	["whiteboard_notes.heic", "image/heic", "raw", 3024, 4032],
	["garden_clip.mp4", "video/mp4", "video", 1080, 1920, 22.3],
]

export const RECORDS = TABLE.map(([name, type, kind, width, height, duration, pages, has_cover], i) => {
	const meta = { type, size: 4096 * (i + 1) }
	if (kind) {
		const probe = { kind }
		if (width) {
			probe.width = width
			probe.height = height
		}
		if (duration) probe.duration = duration
		if (pages) probe.pages = pages
		if (has_cover !== undefined) probe.has_cover = has_cover
		meta.probe = probe
	}
	// a record with no probe at all is a record the box could not measure:
	// `kind_of` answers `unknown` from the mime, and the client draws the
	// binary card instead of asking the picture door for one.
	return { id: id_of(i), name, meta }
})

/** What the bytes at each id are, for the harness's own kurji: a poster PNG at
 *  the record's own dims, an SVG for a vector, and **nothing at all** for a
 *  record with no probe — which is also the honest answer for a picture whose
 *  bytes are gone (`ends.rs`'s "Version missing after conversion"). */
export const MANIFEST = Object.fromEntries(
	RECORDS.map((r) => {
		const p = r.meta.probe
		const kind = p?.kind
		const picturable = ["raster", "raw", "video", "audio", "document"].includes(kind)
		return [
			r.id,
			{
				kind: kind ?? "unknown",
				name: r.name,
				w: kind === "audio" ? 800 : (p?.width ?? 480),
				h: kind === "audio" ? 200 : (p?.height ?? 320),
				mode: kind === "vector" ? "svg" : picturable ? "png" : "none",
			},
		]
	})
)

/** The person's own saved questions — the home view first, then two more, so
 *  the picker's view row has a choice to make (`MediaPicker.svelte` hides the
 *  row when there is only one). */
export const VIEWS = [
	{ id: "vid", name: "library", root: true },
	{ id: "pho", name: "photos", created: 2 },
	{ id: "res", name: "research", created: 1 },
]

/** What each view's listing holds: the whole library, its pictures only, and a
 *  short shelf of documents — the last markedly shorter than one page, which is
 *  the listing's own end (`picker.js::at_end`). */
export const slice_for = (view_id) => {
	if (view_id === "pho")
		return RECORDS.filter((r) => ["raster", "raw", "vector"].includes(r.meta.probe?.kind))
	if (view_id === "res") return RECORDS.filter((r) => r.meta.probe?.kind === "document").slice(0, 4)
	return RECORDS
}

/** The two ids the shoot makes an example of: one the door answers with a
 *  `202` + `Retry-After` first (`Media.svelte::on_error`'s "not yet"), one
 *  whose **bytes are gone** — a real `404` on a real picture, which is the only
 *  thing on this surface that earns the words "Could not load — retry." Both
 *  are visible on the first screen in both poses. */
export const SEEDS = { retry: RECORDS[6].id, gone: RECORDS[9].id }

/** The words the shoot types, and what the door's cut finds — a lowercased
 *  **substring** over the name, with the *query* folded too
 *  (`socket.rs`: `Sieve { search: … .map(str::to_lowercase) }`), which is why
 *  `akelake_edit.png` is in a `lake` answer, `lak3_sunset.png` is not, and
 *  `Lake` finds the same six as `lake`. */
export const LAKE_WORDS = "lake"
