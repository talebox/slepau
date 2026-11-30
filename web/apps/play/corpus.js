/**
 * corpus.js — a fake corpus shaped like the one Talebox actually holds.
 *
 * The view builder is a filter strip over a live grid, and a filter strip is
 * only as good as the data it was tuned against. So this file is not a demo
 * fixture: it is a scale model of what kurji keeps and what lanli says about
 * it, read out of the source (`slepau/kurji/src/db/`, `slepau/lanli/src/`,
 * `dacru/src/`) so the room can be judged against the sparsity, the
 * vocabulary and the path shapes the real system actually produces.
 *
 * ── What the real system holds ──────────────────────────────────────────
 *
 * **kurji keeps the records.** One `Media` per unique content
 * (`slepau/kurji/src/db/mod.rs:42`): `id` (a proquint over a u64 — FOUR
 * five-letter words, `lusab_babad_kitib_zunuz`), `name`, `shared`, `counted`,
 * `meta` (`{hash, b3, size, type, probe}`), `versions`, `created`, `taken`,
 * `arrival`. **There is no path on a record.** Paths live in a separate
 * inode tree (`db/tree.rs`): `hosts/<machine>/<ingest root>/<relative path>`,
 * one entry per name the bytes wear, joined back to a record by full blake3.
 * A record can sit at many addresses, or at none at all.
 *
 * **Three clocks, and they are not interchangeable** (`db/taken.rs`):
 *
 * - `taken` — when it was *captured*. A ladder: a person's word (`told`),
 *   then capture metadata (`exif`), then a date burnt into the filename
 *   (`name`), then nothing. **Never mtime, never ingest time** — "a
 *   fabricated date is worse than none". `null` is an honest answer and it
 *   is the common case: a downloaded PDF has no EXIF date, and audio is
 *   explicitly *un*dated by the boot backfill (a track's tag is its
 *   encoding, not a taking).
 * - `created` — when *this box* first wrote the record. Seconds. Always
 *   present. This is arrival, not authorship.
 * - `mtime` — what the source machine reported, **nanoseconds**, on the
 *   *tree entry*, not the record. A web drop, a phone upload, a tavla
 *   attachment has no tree entry and therefore no mtime at all
 *   (`slepau/kurji/src/derive/sweep.rs` — "a fact with no mtime is
 *   honestly 0").
 *
 * lanli resolves those into the one date it will admit to
 * (`rules::date_of`): EXIF > name > mtime, `Facts.source` naming the rung,
 * `created` standing in where there is no mtime. That resolved clock is
 * what `best_t` answers.
 *
 * **lanli writes placards, not shelves** (`docs/kurji.md`). Its meaning
 * lands in four honestly different places, and conflating them is the thing
 * this corpus exists to prevent:
 *
 * 1. **Rule labels** — `camera`, `whatsapp`, `screenshot`, `download`, from
 *    a `const` table of four pure functions over the leaf name and its
 *    ancestor dirs (`rules.rs:291`). Free, deterministic, per record, never
 *    inherited — and (see the report) **not in the vocabulary door**.
 * 2. **A group's placard** — the big model sees one *group* (a folder, a
 *    drop) and calls `describe_group` once: `{what, shelf: keep|tuck|system,
 *    label, event, when_guess, confidence, reason, parts, worth_a_look}`
 *    (`judge.rs:99`). Files are never judged one by one; they wear their
 *    pile's word.
 * 3. **The look** — a small multimodal model captions one picture:
 *    `{caption, tags, people, text, when, kind}` (`look.rs:120`). `people`
 *    is a **count of visible faces**, never names.
 * 4. **Told** — what a person said, the one thing nobody can re-derive:
 *    `{b3s | group, text, date?, label?, person?, event?, hand?, by, when}`
 *    (`told.rs:43`). **Person names exist only here** — no model ever
 *    guesses a face (`docs/faces.md`) — and a told may name a whole *group*,
 *    so one sentence covers 27 scans without touching them one by one.
 *
 * **Inheritance is real and it chains** (`pass.rs:642`, `render_labels`):
 * groups are walked parents-first; a group with no judgment of its own takes
 * its parent's *effective* label, so a silent folder passes its
 * grandparent's word all the way down. Events never inherit — an occasion is
 * not a child directory's to claim. And a `system` place **covers its whole
 * subtree**: nothing beneath it is labelled at all.
 *
 * **The vocabulary door** (`resolve.rs:186`, `GET /vocabulary`) answers one
 * row per name, scoped to the asker, from the label/event index and `told`
 * alone — never a model call: `[{filter: {type, value}, count}]` with
 * `type` ∈ `label | person | event`. Those three are the entire meaning
 * vocabulary a builder can offer.
 *
 * ── Where this fake is honest ───────────────────────────────────────────
 *
 * - Real field names, real units (seconds for `taken`/`created`,
 *   nanoseconds for `mtime`), real nullability, real proquints (four words,
 *   `_`-separated, off the real bit layout: cons4 vow2 cons4 vow2 cons4).
 * - The four rule labels are computed by the real rules, from the real names
 *   and the real ancestor dirs — not sprinkled on.
 * - The date ladder runs in the real order and audio is never EXIF-dated.
 * - `vocab` contains **only** what `GET /vocabulary` would answer: judged
 *   labels, `tucked`, and told label/person/event. The rule labels are kept
 *   apart in `rule_labels`/`roles`, because `DB::rebuild_index` never files
 *   `Facts.labels` under a `label/…` key — see the report.
 * - Paths are `hosts/<host>/<ingest root>/<rel>`, root components included,
 *   with one machine ingested from two roots.
 * - dacru's skip ladder (`dacru/src/rules.rs`) means `node_modules`,
 *   `target` beside a Cargo.toml, `.cache` and friends **never arrive** —
 *   so they are absent here, deliberately.
 * - A record can never predate its own ingest: every `mtime` sits before the
 *   run that carried it, and a watch cycle picks up what the first run
 *   missed (`client::batch::run_id`, `ingest_<base36 secs>_<6>`).
 * - Drops carry no tree path and no mtime; a folder drop carries `X-Path`
 *   and becomes a `drop/<batch>/<path>` group instead.
 * - Most records carry no placard, most have no caption, most have no told,
 *   and the vocabulary has a long tail nobody would demo with.
 *
 * ── Where it lies (read the report before trusting a number) ────────────
 *
 * - Distributions are hand-tuned plausibility, not measured from a real box.
 * - `versions` (the conversion cache), `claims`, the fence, and the full
 *   20-field `Probe` are abridged or absent.
 * - Chain groups use the real `chain/<owner>/<first created>` key but are
 *   built by construction, not derived from `GROUP_GAP_SECS` (60 s) and
 *   `SINGLE_GAP_SECS` (6 h).
 * - Dedup is not modelled: no record here is held at two addresses, though
 *   that is exactly what `by_hash` exists for.
 * - `machine.os` is ours, not the system's — nothing in Talebox records an
 *   OS. It only shapes paths and screenshot names.
 * - `mtime` in nanoseconds exceeds `Number.MAX_SAFE_INTEGER`. So does the
 *   real one on the wire; treat it as millisecond-precise, no better.
 *
 * ── Renames and shape changes from the room's old contract ──────────────
 *
 *   id            two words  →  FOUR words   (`MediaId = Proquint<u64>`)
 *   place         →  place stays "the containing folder path, or null" —
 *                    and a new `group` carries lanli's provenance group,
 *                    which is never null (`drop/<batch>[/<path>]`,
 *                    `chain/<owner>/<ts>`, or the folder's own path)
 *   changed       →  mtime    (nanoseconds, nullable — `Entry.mtime`)
 *   arrived       →  created  (seconds — `Media.created`)
 *   people        →  people stays (told names only) + `people_seen`, which
 *                    is lanli's own `Facts.people`: a count, not names
 *   kind          →  kind + facet + probe_kind — three real vocabularies
 *                    (KINDS / KIND_FACETS / PROBE_KINDS)
 *   own           →  [{word, kind, source}]
 *   inherited     →  [{word, kind, source, from, up}]
 *   roles         →  roles === rule_labels — lanli's four deterministic
 *                    rules. "Role" is this room's word; both keys return
 *                    the same array
 *   shelves       →  shelves: the real three, keep | tuck | system
 *   places[].kids →  kids: ids of the group's DIRECT members
 *                    (`Group.members`); `total_files` is here and beneath
 *
 * Pure ESM: its one import is the room's kind table
 * (`web/apps/kurji/lens.js`), so a play slab wears the same hues and glyphs
 * as the drawer's chips; otherwise nothing but `Math` and `Date` for
 * calendar work. Deterministic: same seed, same corpus, every call.
 */

// ── the dice ────────────────────────────────────────────────────────────

/** mulberry32 — small, fast, and the same numbers on every engine. */
function mulberry32(seed) {
	let a = seed >>> 0
	return function () {
		a = (a + 0x6d2b79f5) >>> 0
		let t = a
		t = Math.imul(t ^ (t >>> 15), t | 1)
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296
	}
}

const SEED = 0x7a1eb0c5

// ── proquint (common/src/proquint.rs, proquint-rs) ──────────────────────

const CONSONANTS = "bdfghjklmnprstvz"
const VOWELS = "aiou"

/**
 * One 16-bit word: cons4 vow2 cons4 vow2 cons4, high bits first. Memoized
 * because a 30k corpus spells 360k of them and the strings are tiny.
 */
const Q16 = new Array(65536)
function quint16(n) {
	n &= 0xffff
	let s = Q16[n]
	if (s === undefined) {
		s =
			CONSONANTS[(n >> 12) & 15] +
			VOWELS[(n >> 10) & 3] +
			CONSONANTS[(n >> 6) & 15] +
			VOWELS[(n >> 4) & 3] +
			CONSONANTS[n & 15]
		Q16[n] = s
	}
	return s
}

/** A `Proquint<u64>` — four words, `_`-separated. Every id in the house. */
const quint64 = (a, b, c, d) =>
	quint16(a) + "_" + quint16(b) + "_" + quint16(c) + "_" + quint16(d)

const HEX = "0123456789abcdef"
/** `00`…`ff`, so a 64-char blake3 costs 32 lookups instead of 64 draws. */
const HEX2 = []
for (let i = 0; i < 256; i++) HEX2.push(HEX[i >> 4] + HEX[i & 15])

// ── the kinds, all three vocabularies ───────────────────────────────────

/**
 * lanli's `Facts.kind` (`slepau/lanli/src/db.rs:53`, filled by
 * `rules::kind_of`: probe > mime > extension). The widest of the three, and
 * the only one that admits an ingested home directory really does contain
 * source code and archives.
 */
export const KINDS = [
	"image",
	"video",
	"audio",
	"document",
	"text",
	"archive",
	"code",
	"other",
]

/**
 * kurji's `KindFacet` (`db/view.rs:69`) — the five buckets `Filter::Kind`
 * can actually ask for, and the words a fence refusal uses ("That's a PDF
 * and this view is photos"). Mind the gap: text, archive and code all
 * collapse into `other` the moment a view filters on kind.
 */
export const KIND_FACETS = ["image", "video", "audio", "document", "other"]

/**
 * kurji's `SourceKind` (`db/probe.rs:19`) — what the probe decided, which
 * decides which extractor runs. `null` on a record the probe hasn't reached.
 */
export const PROBE_KINDS = [
	"raster",
	"raw",
	"vector",
	"video",
	"audio",
	"document",
	"unknown",
]

/** The eight kinds' hues, chromas and glyphs are the room's own
 * (`web/apps/kurji/lens.js`) — one home, so a play slab, a drawer chip and
 * a grid tile cannot wear different colours for the same kind. */
export { KIND_GLYPH, KIND_HUE, KIND_SAT } from "../kurji/lens.js"

/** kind → the facet a `Filter::Kind` would put it in. */
export const facet_of = (kind) =>
	kind === "image" || kind === "video" || kind === "audio" || kind === "document"
		? kind
		: "other"

// ── the clocks ──────────────────────────────────────────────────────────

/** The corpus's today. */
export const NOW = Date.UTC(2026, 8, 8, 11, 20, 0)

/** How far back it reaches — the oldest thing anybody ever scanned. */
export const T0 = Date.UTC(1998, 0, 1)

/** When this box started keeping records. Nothing `created` predates it. */
export const BORN = Date.UTC(2024, 10, 3, 21, 4, 0)

/**
 * The three real clocks, and the one rule about them: they answer different
 * questions, and a view that mixes them lies. Each carries its own getter
 * because the units differ on the wire (seconds, seconds, nanoseconds) and
 * no room should have to remember that.
 */
export const CLOCKS = [
	{
		key: "taken",
		label: "Taken",
		note: "when it was shot — EXIF, a date in the name, or a person's word. Often nothing.",
		get: (it) => (it.taken ? it.taken.ts * 1000 : null),
	},
	{
		key: "created",
		label: "Arrived",
		note: "when this box first wrote the record. Always there, and never a memory.",
		get: (it) => it.created * 1000,
	},
	{
		key: "mtime",
		label: "Touched",
		note: "what the machine said, on the file. Nothing for anything dropped in.",
		get: (it) => (it.mtime ? Math.round(it.mtime / 1e6) : null),
	},
]

/**
 * The clock a listing falls back to — lanli's own resolved date
 * (`Facts.date`/`Facts.source`, `rules::date_of`): EXIF, else a date in the
 * name, else mtime, else the day it arrived. `item.date.source` says which
 * rung answered, so a UI can mark an approximate one honestly.
 */
export const best_t = (it) => it.date.ts * 1000

// ── people (told names only — no model ever guesses a face) ─────────────

const PEOPLE = [
	"Rosa",
	"Tom",
	"Anna",
	"Ruben",
	"Mum",
	"Dad",
	"Sara",
	"Leo",
	"Grandma",
	"Nico",
	"Iris",
	"Ollie",
	"Marta",
	"Pau",
]

export const PERSON_HUE = Object.fromEntries(
	PEOPLE.map((p, i) => [p, Math.round((i * 360) / PEOPLE.length)]),
)

// ── the machines ────────────────────────────────────────────────────────

/**
 * One per `hosts/<machine>` (`db/tree.rs`; `DB::breakdown`'s `MachineUse`).
 * `what`/`shelf`/`rhythm` are the device profile lanli renders for the
 * machine's own group (`GET /devices`, `slepau/lanli/src/profile.rs`);
 * `roots` are the ingest roots dacru sent (`POST /ingest/tree {host, root}`)
 * — one machine can have several, and their components are real path
 * segments in the tree. `os` is ours, not the system's.
 */
export const MACHINES = [
	{
		host: "anna-laptop",
		os: "linux",
		owner: "anna",
		what: "Anna's daily laptop — photos, tax paperwork and a code checkout.",
		shelf: "keep",
		rhythm: "active 2019-2026",
		roots: ["/home/anna", "/mnt/attic"],
	},
	{
		host: "ruben-desktop",
		os: "linux",
		owner: "ruben",
		what: "A desktop that mostly downloads things and holds a music library.",
		shelf: "keep",
		rhythm: "active 2021-2026",
		roots: ["/home/ruben"],
	},
	{
		host: "old-macbook",
		os: "macos",
		owner: "anna",
		what: "A retired MacBook — school work and the 2011-2012 photo library.",
		shelf: "keep",
		rhythm: "active 2009-2014",
		roots: ["/Users/anna"],
	},
	{
		host: "pixel-7",
		os: "android",
		owner: "anna",
		what: "A phone: camera roll, screenshots and everything WhatsApp saved.",
		shelf: "keep",
		rhythm: "active 2022-2026",
		roots: ["/storage/emulated/0"],
	},
]

// ── the tree spec ───────────────────────────────────────────────────────

/**
 * `[relative path, flavor, weight, from year, to year]`. Weight is the share
 * of that root's files sitting **directly** in that folder — files live at
 * their own level, not only in leaves, which is what a real home looks like.
 * Ancestors the spec skips are filled in as folders with no files of their
 * own, exactly like the tree's implicit dirs (`ingest::tree`).
 *
 * Note what is *not* here: `node_modules`, `target`, `.cache`, `.venv`.
 * dacru's skip ladder refuses them at the door with a receipt line each
 * (`dacru/src/rules.rs`), so they never become records at all.
 */
const ROOTS = [
	{
		host: "anna-laptop",
		root: "/home/anna",
		weight: 34,
		dirs: [
			["", "home", 1, 2023, 2026],
			["Desktop", "mixed", 2, 2024, 2026],
			["Downloads", "downloads", 14, 2022, 2026],
			["Downloads/installers", "installers", 3, 2022, 2026],
			["Documents", "docs", 4, 2018, 2026],
			["Documents/taxes", "docs", 2, 2018, 2024],
			["Documents/taxes/2019", "docs", 3, 2019, 2020],
			["Documents/taxes/2019/receipts", "scans", 3, 2019, 2019],
			["Documents/taxes/2019/receipts/paid", "scans", 2, 2019, 2019],
			["Documents/taxes/2020", "docs", 3, 2020, 2021],
			["Documents/taxes/2021", "docs", 3, 2021, 2022],
			["Documents/work", "docs", 3, 2020, 2026],
			["Documents/work/contracts", "docs", 2, 2020, 2026],
			["Documents/work/contracts/signed", "docs", 2, 2020, 2026],
			["Documents/letters", "docs", 2, 2016, 2024],
			["Pictures", "photos", 5, 2016, 2026],
			["Pictures/2019", "photos", 8, 2019, 2019],
			["Pictures/2019/lake", "photos", 9, 2019, 2019],
			["Pictures/2019/lake/prints", "scans", 3, 2019, 2019],
			["Pictures/2019/june", "photos", 6, 2019, 2019],
			["Pictures/2021", "photos", 7, 2021, 2021],
			["Pictures/Camera Roll", "camera", 10, 2019, 2026],
			["Pictures/Screenshots", "screenshots", 6, 2021, 2026],
			["Music", "music", 2, 2012, 2024],
			["Music/flac", "music", 4, 2012, 2024],
			["Music/flac/In Rainbows", "music", 2, 2007, 2013],
			["Music/podcasts", "music", 2, 2023, 2026],
			["Videos", "video", 3, 2018, 2026],
			["Videos/gopro", "video", 2, 2021, 2024],
			["Videos/gopro/iceland 2022", "video", 4, 2022, 2022],
			["projects", "code", 1, 2023, 2026],
			["projects/talebox", "code", 3, 2025, 2026],
			["projects/talebox/web", "code", 4, 2025, 2026],
			["projects/site", "code", 2, 2023, 2025],
			["projects/site/dist", "code", 3, 2024, 2025],
			["old", "mixed", 1, 2012, 2020],
			["old/tmp", "mixed", 3, 2012, 2020],
		],
	},
	{
		host: "anna-laptop",
		root: "/mnt/attic",
		weight: 10,
		dirs: [
			["", "mixed", 1, 2010, 2016],
			["backup-2016", "mixed", 2, 2008, 2016],
			["backup-2016/photos", "photos", 8, 2004, 2014],
			["backup-2016/photos/scans", "scans", 9, 1998, 2004],
			["backup-2016/photos/scans/album 3", "scans", 4, 1998, 2004],
			["backup-2016/docs", "docs", 4, 2006, 2016],
			["dvds", "video", 3, 2005, 2012],
		],
	},
	{
		host: "ruben-desktop",
		root: "/home/ruben",
		weight: 20,
		dirs: [
			["", "home", 1, 2023, 2026],
			["Downloads", "downloads", 12, 2021, 2026],
			["Downloads/installers", "installers", 3, 2021, 2026],
			["Pictures", "photos", 4, 2019, 2026],
			["Pictures/Screenshots", "screenshots", 8, 2021, 2026],
			["Pictures/wallpapers", "photos", 3, 2019, 2026],
			["Documents", "docs", 3, 2020, 2026],
			["Documents/receipts", "scans", 4, 2021, 2026],
			["Music", "music", 5, 2010, 2024],
			["code", "code", 2, 2024, 2026],
			["code/zarci", "code", 3, 2025, 2026],
			["code/zarci/src", "code", 5, 2025, 2026],
			["Videos", "video", 3, 2020, 2026],
		],
	},
	{
		host: "old-macbook",
		root: "/Users/anna",
		weight: 13,
		dirs: [
			["", "home", 1, 2009, 2014],
			["Desktop", "mixed", 3, 2010, 2014],
			["Downloads", "downloads", 6, 2009, 2014],
			["Documents", "docs", 3, 2009, 2014],
			["Documents/school", "docs", 3, 2009, 2013],
			["Documents/school/thesis", "docs", 4, 2012, 2013],
			["Pictures", "photos", 3, 2009, 2014],
			["Pictures/Photos", "photos", 4, 2009, 2014],
			["Pictures/Photos/2011", "photos", 7, 2011, 2011],
			["Pictures/Photos/2012", "photos", 6, 2012, 2012],
			["Movies", "video", 3, 2009, 2014],
		],
	},
	{
		host: "pixel-7",
		root: "/storage/emulated/0",
		weight: 23,
		dirs: [
			["DCIM", "camera", 1, 2022, 2026],
			["DCIM/Camera", "camera", 22, 2022, 2026],
			["Pictures", "photos", 2, 2022, 2026],
			["Pictures/Screenshots", "screenshots", 9, 2022, 2026],
			["Pictures/WhatsApp Images", "whatsapp", 12, 2022, 2026],
			["Download", "downloads", 4, 2022, 2026],
			["Movies", "video", 2, 2022, 2026],
			["WhatsApp/Media/WhatsApp Video", "whatsapp", 5, 2022, 2026],
			["WhatsApp/Media/WhatsApp Documents", "whatsapp", 2, 2022, 2026],
		],
	},
]

// ── extensions, kinds, mimes, sizes ─────────────────────────────────────

/**
 * The extension → kind table, verbatim from `rules::kind_from_name`
 * (`slepau/lanli/src/rules.rs:167`). Anything not in it is `other` — which
 * is exactly what a `.dmg`, an `.appimage`, an `.exe` or a `.deb` gets.
 */
const EXT_KIND = {}
for (const [kind, exts] of [
	[
		"image",
		"jpg jpeg png gif webp heic heif avif tif tiff bmp svg cr2 nef dng arw".split(" "),
	],
	["video", "mp4 mkv mov avi webm m4v mts 3gp wmv flv".split(" ")],
	["audio", "mp3 flac wav ogg m4a opus aac wma aiff".split(" ")],
	["document", "pdf doc docx odt xls xlsx ods ppt pptx odp rtf epub".split(" ")],
	["text", "txt md markdown csv json toml yaml yml log ini".split(" ")],
	["archive", "zip tar gz tgz bz2 xz 7z rar iso dmg".split(" ")],
	[
		"code",
		"rs py js ts jsx tsx c h cpp hpp java go rb php sh nu swift kt cs css html svelte".split(
			" ",
		),
	],
]) {
	for (const e of exts) EXT_KIND[e] = kind
}

/**
 * What kurji's magic-byte sniffer records as `meta.type`. **Empty strings
 * are real and common**: `infer` reads magic bytes, and plain text,
 * markdown, source and csv have none — `rules::kind_from_mime` says so out
 * loud, which is why the extension is the honest third leg of `kind_of`.
 */
const EXT_MIME = {
	jpg: "image/jpeg",
	jpeg: "image/jpeg",
	png: "image/png",
	gif: "image/gif",
	webp: "image/webp",
	heic: "image/heic",
	avif: "image/avif",
	tif: "image/tiff",
	tiff: "image/tiff",
	bmp: "image/bmp",
	svg: "image/svg+xml",
	cr2: "image/x-canon-cr2",
	nef: "image/tiff",
	dng: "image/tiff",
	arw: "image/tiff",
	mp4: "video/mp4",
	mkv: "video/x-matroska",
	mov: "video/quicktime",
	avi: "video/x-msvideo",
	webm: "video/webm",
	m4v: "video/x-m4v",
	"3gp": "video/3gpp",
	mp3: "audio/mpeg",
	flac: "audio/x-flac",
	wav: "audio/x-wav",
	ogg: "audio/ogg",
	m4a: "audio/m4a",
	opus: "audio/ogg",
	pdf: "application/pdf",
	docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
	odt: "application/vnd.oasis.opendocument.text",
	xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
	pptx: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
	epub: "application/epub+zip",
	zip: "application/zip",
	"tar.gz": "application/gzip",
	"7z": "application/x-7z-compressed",
	rar: "application/vnd.rar",
	iso: "application/x-iso9660-image",
	dmg: "application/x-apple-diskimage",
	deb: "application/vnd.debian.binary-package",
	exe: "application/vnd.microsoft.portable-executable",
	appimage: "",
	txt: "",
	md: "",
	csv: "",
	json: "",
	toml: "",
	log: "",
	rs: "",
	js: "",
	ts: "",
	svelte: "",
	css: "",
	sh: "",
	nu: "",
}

/** `[min, max]` bytes, sampled log-uniform — a real long tail, not a bell. */
const EXT_SIZE = {
	jpg: [7e5, 9e6],
	jpeg: [7e5, 9e6],
	heic: [1.2e6, 4.4e6],
	png: [3e4, 6e6],
	gif: [2e4, 9e6],
	webp: [3e4, 1.6e6],
	tif: [5e6, 9e7],
	cr2: [1.8e7, 3.2e7],
	dng: [1.5e7, 4e7],
	nef: [1.8e7, 3.6e7],
	arw: [1.8e7, 3.6e7],
	svg: [2e3, 2e5],
	bmp: [1e6, 4e7],
	mp4: [8e6, 3.2e9],
	mov: [1.2e7, 2.4e9],
	mkv: [2e8, 8e9],
	avi: [3e7, 1.2e9],
	webm: [5e6, 3e8],
	m4v: [1e7, 8e8],
	"3gp": [1e6, 4e7],
	mp3: [2.4e6, 1.4e7],
	flac: [1.8e7, 7e7],
	m4a: [2e6, 1.2e7],
	ogg: [2e6, 9e6],
	opus: [8e4, 2e6],
	wav: [5e6, 2e8],
	pdf: [4e4, 3e7],
	docx: [1.5e4, 4e6],
	odt: [1.2e4, 2e6],
	xlsx: [1e4, 3e6],
	pptx: [3e5, 4e7],
	epub: [3e5, 1.2e7],
	txt: [2e2, 2e5],
	md: [3e2, 8e4],
	csv: [5e2, 2e7],
	json: [3e2, 5e6],
	toml: [2e2, 2e4],
	log: [1e3, 5e7],
	zip: [1e5, 2e9],
	"tar.gz": [1e5, 8e8],
	"7z": [1e5, 1.5e9],
	rar: [5e5, 6e8],
	iso: [6e8, 5e9],
	dmg: [5e6, 2e9],
	deb: [5e5, 2e8],
	exe: [1e6, 1.2e8],
	appimage: [4e7, 3e8],
	rs: [3e2, 1.2e5],
	js: [3e2, 1e5],
	ts: [3e2, 1e5],
	svelte: [4e2, 4e4],
	css: [2e2, 6e4],
	sh: [1e2, 2e4],
	nu: [1e2, 3e4],
}

/** Extension pools per folder flavor — `[ext, weight]`, picked by weight. */
const FLAVORS = {
	photos: [
		["jpg", 58],
		["heic", 10],
		["png", 7],
		["cr2", 4],
		["mp4", 12],
		["mov", 4],
		["gif", 3],
		["webp", 2],
	],
	camera: [
		["jpg", 68],
		["dng", 4],
		["mp4", 21],
		["mov", 5],
		["png", 2],
	],
	screenshots: [
		["png", 78],
		["jpg", 13],
		["mp4", 7],
		["webp", 2],
	],
	whatsapp: [
		["jpg", 62],
		["mp4", 20],
		["opus", 8],
		["pdf", 6],
		["webp", 4],
	],
	downloads: [
		["pdf", 20],
		["zip", 12],
		["jpg", 11],
		["png", 8],
		["docx", 6],
		["mp4", 6],
		["csv", 5],
		["txt", 5],
		["deb", 4],
		["tar.gz", 5],
		["mp3", 4],
		["xlsx", 4],
		["epub", 3],
		["exe", 3],
		["iso", 2],
		["appimage", 2],
	],
	installers: [
		["deb", 24],
		["tar.gz", 20],
		["appimage", 14],
		["zip", 12],
		["iso", 8],
		["exe", 8],
		["dmg", 8],
		["7z", 6],
	],
	docs: [
		["pdf", 44],
		["docx", 14],
		["odt", 7],
		["xlsx", 10],
		["txt", 8],
		["md", 7],
		["jpg", 6],
		["pptx", 4],
	],
	scans: [
		["jpg", 62],
		["tif", 14],
		["png", 12],
		["pdf", 12],
	],
	music: [
		["flac", 42],
		["mp3", 34],
		["m4a", 8],
		["ogg", 4],
		["jpg", 8],
		["txt", 4],
	],
	video: [
		["mp4", 58],
		["mov", 18],
		["mkv", 12],
		["avi", 6],
		["webm", 4],
		["m4v", 2],
	],
	code: [
		["rs", 28],
		["js", 14],
		["ts", 11],
		["svelte", 8],
		["toml", 8],
		["md", 8],
		["json", 8],
		["css", 5],
		["sh", 4],
		["nu", 3],
		["png", 3],
	],
	notes: [
		["md", 42],
		["txt", 28],
		["pdf", 11],
		["csv", 8],
		["json", 6],
		["jpg", 5],
	],
	home: [
		["md", 24],
		["txt", 22],
		["pdf", 14],
		["json", 10],
		["jpg", 10],
		["csv", 8],
		["log", 7],
		["zip", 5],
	],
	mixed: [
		["jpg", 22],
		["pdf", 15],
		["png", 12],
		["txt", 9],
		["mp4", 8],
		["zip", 8],
		["md", 7],
		["docx", 6],
		["mp3", 5],
		["log", 4],
		["csv", 4],
	],
	// What a hand drags into a gallery: pictures first, paperwork after.
	drop: [
		["jpg", 46],
		["heic", 8],
		["png", 10],
		["mp4", 12],
		["mov", 4],
		["pdf", 11],
		["docx", 4],
		["tif", 3],
		["mp3", 2],
	],
	// A phone's auto-upload, one file at a time.
	chain: [
		["jpg", 54],
		["heic", 10],
		["png", 12],
		["mp4", 10],
		["pdf", 8],
		["txt", 3],
		["md", 3],
	],
}

const FLAVOR_TOTAL = {}
for (const [k, v] of Object.entries(FLAVORS)) {
	FLAVOR_TOTAL[k] = v.reduce((a, p) => a + p[1], 0)
}

// ── name shapes ─────────────────────────────────────────────────────────

const WORDS_DOC = [
	"Tax return",
	"Lease agreement",
	"Insurance policy",
	"Invoice",
	"Statement",
	"Payslip",
	"Contract",
	"Certificate",
	"Warranty",
	"Meeting notes",
	"Quote",
	"Estimate",
	"Reference letter",
	"Prescription",
	"Booking",
	"Itinerary",
	"Manual",
	"Recipe",
	"Reading list",
	"Budget",
]

/** Downloaded software, named the way each format actually names itself. */
const WORDS_TOOL = {
	deb: ["obsidian_1.6.7_amd64", "code_1.92.2-1723739499_amd64", "syncthing_1.27.9_amd64"],
	appimage: ["balena-etcher-1.19.21-x64", "krita-5.2.3-x86_64", "godot-4.3-stable"],
	iso: [
		"ubuntu-24.04.2-desktop-amd64",
		"debian-12.7.0-amd64-netinst",
		"archlinux-2026.09.01-x86_64",
	],
	dmg: ["Firefox-129.0", "Blender-4.2.1-macos-arm64", "iTerm2-3_5_4"],
	exe: ["python-3.12.5-amd64", "npp.8.6.9.Installer.x64", "rustup-init"],
	"tar.gz": ["node-v22.6.0-linux-x64", "blender-4.2.1-linux-x64", "handbrake-1.8.0-source"],
	zip: ["darktable-4.8.0-win64", "inkscape-1.3.2-portable", "kicad-8.0.4-libs"],
	"7z": ["darktable-4.8.0-win64", "godot-4.3-stable-mono"],
	rar: ["kicad-8.0.4-libs", "inkscape-1.3.2-portable"],
	other: ["rustup-init", "syncthing-linux-amd64-v1.27", "handbrake-1.8.0"],
}
const tool_for = (ext, r) => {
	const pool = WORDS_TOOL[ext] || WORDS_TOOL.other
	return pool[Math.floor(r * pool.length) % pool.length]
}

const WORDS_SUBJECT = [
	"lake",
	"kitchen",
	"garden",
	"beach",
	"picnic",
	"hike",
	"birthday",
	"christmas",
	"snow",
	"harbour",
	"market",
	"bikes",
	"puppy",
	"cake",
	"rooftop",
	"sunset",
	"museum",
	"train",
]

const WORDS_TRACK = [
	"Nude",
	"Weird Fishes",
	"Reckoner",
	"House of Cards",
	"Videotape",
	"Jigsaw Falling Into Place",
	"All I Need",
	"Bodysnatchers",
	"15 Step",
	"Faust Arp",
]

const ARTISTS = [
	"Radiohead",
	"Bonobo",
	"Nils Frahm",
	"Khruangbin",
	"Rosalía",
	"Four Tet",
	"Caribou",
	"Jorja Smith",
]

const CODE_NAMES = [
	"main",
	"lib",
	"serve",
	"ends",
	"socket",
	"store",
	"views",
	"utils",
	"Shell",
	"Strips",
	"Box",
	"Index",
	"router",
	"config",
	"Cargo",
	"readme",
	"schema",
	"theme",
]

// ── what a look sees ────────────────────────────────────────────────────

/**
 * `record_look`'s replies (`look.rs:120`): a caption, up to 8 lowercase
 * tags, a count of visible people, any readable text, and what sort of
 * picture it is. Kept coherent per `look_kind` — a screenshot of a
 * spreadsheet does not have four people in it.
 */
const LOOKS = {
	photo: [
		["A paddle boat floats on a lake at dusk.", ["lake", "boat", "water", "dusk"], 0],
		["Two children blow out candles on a cake.", ["cake", "birthday", "family", "indoor"], 2],
		["A dog sleeps on a sofa in afternoon light.", ["dog", "pet", "sofa", "indoor"], 0],
		["Snow-covered hills under a low grey sky.", ["snow", "hills", "winter", "outdoor"], 0],
		["A crowded market street with fruit stalls.", ["market", "street", "food", "crowd"], 6],
		["A group of adults raising glasses at a long table.", ["group", "dinner", "indoor"], 8],
		["A ferry seen from the harbour wall.", ["harbour", "boat", "sea", "outdoor"], 0],
		["An empty kitchen mid-renovation, tools on the floor.", ["kitchen", "tools"], 0],
		["A baby held by an older woman on a porch.", ["baby", "portrait", "family"], 2],
		["A close-up of a bicycle chain and gears.", ["bike", "closeup", "metal"], 0],
		["A rooftop at sunset with laundry lines.", ["rooftop", "sunset", "outdoor"], 0],
		["Two people hiking a ridge above the treeline.", ["hike", "mountain", "outdoor"], 2],
	],
	screenshot: [
		[
			"A spreadsheet with quarterly totals.",
			["screenshot", "spreadsheet", "chart"],
			0,
			"Q3 total 18.402,55",
		],
		["A chat window with a short exchange of messages.", ["screenshot", "chat"], 0, "see you at 7 :)"],
		["A map with a route drawn between two points.", ["screenshot", "map", "route"], 0, ""],
		[
			"An order confirmation from a web shop.",
			["screenshot", "order", "receipt"],
			0,
			"Order #A-77213 confirmed",
		],
		["A terminal with a wall of log output.", ["screenshot", "terminal"], 0, "error: connection refused"],
	],
	document: [
		["A printed invoice on a wooden table.", ["paper", "invoice", "receipt"], 0, "TOTAL 42,80 EUR"],
		["A page of typed text with a stamp in the corner.", ["paper", "text", "stamp"], 0, ""],
		["A tax form filled in by hand.", ["paper", "form", "tax"], 0, "Modelo 100"],
		["A signed contract, two pages.", ["paper", "contract", "signature"], 0, ""],
	],
	scan: [
		["A scanned print with a white border, colours faded.", ["scan", "print", "faded"], 3, ""],
		["A scanned till receipt, curling at the edges.", ["scan", "receipt", "paper"], 0, "TOTAL 12,40"],
		["A scanned album page, four prints taped down.", ["scan", "album", "print"], 5, ""],
	],
	art: [
		["A pencil sketch of a building facade.", ["art", "sketch", "drawing"], 0, ""],
		["A poster with bold type and one photograph.", ["art", "poster", "type"], 1, ""],
	],
}

/** Sensor and screen shapes, per what took the picture. */
const DIMS = {
	camera: [
		[4032, 3024],
		[3024, 4032],
		[6000, 4000],
		[5472, 3648],
		[4000, 3000],
		[8192, 5464],
	],
	screen: [
		[1920, 1080],
		[2560, 1440],
		[3840, 2160],
		[1170, 2532],
		[1080, 2400],
		[1440, 3120],
	],
	scan: [
		[3890, 5847],
		[2480, 3508],
		[1800, 1200],
		[4200, 2800],
	],
	// What a messenger re-encodes to on the way through
	wa: [
		[1600, 1200],
		[1200, 1600],
		[1280, 960],
		[960, 1280],
	],
	small: [
		[1280, 720],
		[800, 600],
		[2048, 1536],
		[48, 48],
		[512, 512],
		[1024, 768],
	],
	video: [
		[1920, 1080],
		[3840, 2160],
		[1080, 1920],
		[1280, 720],
		[2704, 1520],
	],
}

// ── the placards a judged group can wear ────────────────────────────────

/**
 * `describe_group`'s answers, per flavor — the real tool's shape
 * (`judge.rs:99`). `hint` biases the pick the way the real prompt would be
 * biased: the model sees the folder's own line and its member listing, so a
 * `Documents/taxes/2019` really does come back as tax paperwork.
 *
 * A label only reaches the vocabulary at confidence ≥ 0.6
 * (`LABEL_CONFIDENCE`, `slepau/lanli/src/judge.rs`), which is why the
 * low-confidence rows are here on purpose: they exist, they explain
 * themselves, and they put no word in the builder's inventory.
 */
const PLACARDS = {
	home: [
		{
			what: "A person's home directory — everything they keep on this machine.",
			shelf: "keep",
			conf: 0.4,
			reason: "Too broad to name; the folders below say more.",
		},
	],
	photos: [
		{
			hint: ["lake", "june", "trip"],
			what: "A trip, photographed over a few days.",
			shelf: "keep",
			label: "trips/lake",
			event: "Lake trip",
			conf: 0.79,
			reason: "One place, one stretch of dates.",
		},
		{
			hint: ["wallpaper"],
			what: "Wallpapers pulled off the internet.",
			shelf: "tuck",
			conf: 0.84,
			reason: "Screen-shaped images, no metadata, no faces.",
		},
		{
			what: "Family photos from one summer.",
			shelf: "keep",
			label: "family/summer",
			conf: 0.82,
			reason: "Faces, gardens and a lake, all from the same weeks.",
		},
		{
			what: "A mixed pile of pictures with no obvious theme.",
			shelf: "keep",
			conf: 0.34,
			reason: "Too varied to name.",
		},
		{
			what: "Photos of the kids over several years.",
			shelf: "keep",
			label: "family/kids",
			conf: 0.74,
			reason: "The same two children keep turning up.",
		},
	],
	camera: [
		{
			what: "A phone's camera roll — everyday pictures and short clips.",
			shelf: "keep",
			label: "family/everyday",
			conf: 0.71,
			reason: "Camera names, dates spread across years.",
		},
		{
			what: "Whatever the camera app saved, unsorted.",
			shelf: "keep",
			conf: 0.44,
			reason: "No pattern beyond the camera itself.",
		},
	],
	screenshots: [
		{
			hint: ["screenshot", "screen shot"],
			what: "Screenshots — apps, chats and receipts caught on screen.",
			shelf: "tuck",
			conf: 0.88,
			reason: "Every name starts with Screenshot.",
		},
		{
			what: "Screen captures kept for reference.",
			shelf: "tuck",
			conf: 0.81,
			reason: "Screen sizes, no camera metadata.",
		},
	],
	whatsapp: [
		{
			hint: ["whatsapp"],
			what: "Everything WhatsApp saved to the phone.",
			shelf: "tuck",
			conf: 0.86,
			reason: "The WA naming, wall to wall.",
		},
		{
			what: "Pictures and clips that came in through a messenger.",
			shelf: "tuck",
			conf: 0.7,
			reason: "Re-encoded, small, no camera metadata.",
		},
	],
	downloads: [
		{
			what: "A downloads folder: bills, manuals, installers, the odd photo.",
			shelf: "keep",
			conf: 0.41,
			reason: "Nothing holds this together but the folder.",
		},
		{
			what: "Downloaded paperwork — statements and receipts, mostly.",
			shelf: "keep",
			label: "finances/receipts",
			conf: 0.68,
			reason: "Bank and shop PDFs dominate.",
		},
	],
	installers: [
		{
			hint: ["installer"],
			what: "Installers and disk images — all of it re-downloadable.",
			shelf: "system",
			conf: 0.9,
			reason: "Packages, images and archives of published software.",
		},
	],
	docs: [
		{
			hint: ["tax"],
			what: "Tax paperwork for one year.",
			shelf: "keep",
			label: "finances/taxes",
			conf: 0.87,
			reason: "Returns, receipts and a filing confirmation.",
		},
		{
			hint: ["work", "contract"],
			what: "Work contracts and the letters around them.",
			shelf: "keep",
			label: "work/contracts",
			conf: 0.8,
			reason: "Signed agreements and cover letters.",
		},
		{
			hint: ["school", "thesis"],
			what: "School work, essays and a thesis draft.",
			shelf: "keep",
			label: "school/thesis",
			conf: 0.83,
			reason: "One long document and its sources.",
		},
		{
			hint: ["letter"],
			what: "Letters, sent and received.",
			shelf: "keep",
			label: "keepsakes",
			conf: 0.64,
			reason: "Personal correspondence, no invoices.",
		},
		{
			what: "Household paperwork — insurance, lease, utilities.",
			shelf: "keep",
			label: "home/bills",
			conf: 0.76,
			reason: "Policies and statements for one address.",
		},
		{
			what: "Assorted documents.",
			shelf: "keep",
			conf: 0.38,
			reason: "No shared subject.",
		},
	],
	scans: [
		{
			hint: ["receipt"],
			what: "Scanned receipts kept for a tax year.",
			shelf: "keep",
			label: "finances/receipts",
			conf: 0.78,
			reason: "Till rolls and invoices, one year.",
		},
		{
			what: "Scans of old prints, undated.",
			shelf: "keep",
			when_guess: "1990s",
			conf: 0.47,
			reason: "Print borders and no metadata anywhere.",
		},
	],
	music: [
		{
			hint: ["podcast"],
			what: "Downloaded podcast episodes.",
			shelf: "tuck",
			conf: 0.74,
			reason: "Long single-speaker recordings, numbered.",
		},
		{
			hint: ["rainbows", "album"],
			what: "One album.",
			shelf: "keep",
			label: "music/library",
			conf: 0.72,
			reason: "Ten tracks, one artist, one year.",
		},
		{
			what: "A music library, ripped and tagged.",
			shelf: "keep",
			label: "music/library",
			conf: 0.85,
			reason: "Track numbers, artists and album art.",
		},
	],
	video: [
		{
			hint: ["gopro", "iceland"],
			what: "Home video — clips from a trip.",
			shelf: "keep",
			label: "trips/iceland",
			event: "Iceland",
			conf: 0.77,
			reason: "Action-camera clips, one fortnight.",
		},
		{
			hint: ["dvd"],
			what: "Ripped discs.",
			shelf: "tuck",
			conf: 0.63,
			reason: "Feature-length rips with disc titles.",
		},
		{
			what: "Video files, no shared subject.",
			shelf: "keep",
			conf: 0.36,
			reason: "Different sources and years.",
		},
	],
	code: [
		{
			hint: ["dist", "build"],
			what: "Build output.",
			shelf: "system",
			conf: 0.93,
			reason: "Minified bundles and hashed asset names.",
		},
		{
			what: "A source checkout.",
			shelf: "system",
			conf: 0.91,
			reason: "Source, manifests and a readme.",
		},
	],
	notes: [
		{
			what: "Loose notes and lists.",
			shelf: "keep",
			label: "notes",
			conf: 0.66,
			reason: "Short markdown and text files.",
		},
	],
	mixed: [
		{
			hint: ["tmp", "old"],
			what: "A leftover folder nobody sorted.",
			shelf: "system",
			conf: 0.72,
			reason: "Temp names and a decade of gaps.",
			worth_a_look: "Some of these look like photos of people.",
		},
		{
			hint: ["backup", "attic"],
			what: "An old backup, copied whole.",
			shelf: "keep",
			label: "backups",
			conf: 0.69,
			reason: "Dates cluster at the copy, not the content.",
		},
		{
			what: "Odds and ends off a desktop.",
			shelf: "keep",
			conf: 0.35,
			reason: "Nothing in common but the folder.",
		},
	],
	// A drop is a directory without a path — the model still describes it,
	// and it is a person's own pile, so it is never `system`.
	chain: [
		{
			what: "Files added one at a time over a day.",
			shelf: "keep",
			conf: 0.31,
			reason: "Nothing in common but the clock.",
		},
		{
			what: "A phone's auto-upload for one day.",
			shelf: "keep",
			label: "family/everyday",
			conf: 0.64,
			reason: "One photo every few minutes, all from one camera.",
		},
	],
	drop: [
		{
			what: "Photos somebody added by hand.",
			shelf: "keep",
			label: "family/summer",
			conf: 0.7,
			reason: "One upload, one subject.",
		},
		{
			what: "One occasion, uploaded in one go.",
			shelf: "keep",
			event: "",
			conf: 0.75,
			reason: "The whole pile is one day.",
		},
		{
			what: "A handful of files added by hand.",
			shelf: "keep",
			conf: 0.33,
			reason: "Too few to say more.",
		},
		{
			what: "Scans uploaded together.",
			shelf: "keep",
			when_guess: "1990s",
			conf: 0.42,
			reason: "Print borders, no dates.",
		},
	],
}

/** Events a person or the judge would name — one occasion each. */
const EVENTS = [
	"Rosa's wedding",
	"Lake trip 2019",
	"Iceland 2022",
	"Mum's 70th",
	"Christmas 2019",
	"Sara's graduation",
	"The move to Carrer Nou",
	"Dad's retirement",
	"Camping at Pinegrove",
	"New Year 2021",
	"Anna's birthday 2018",
	"The kitchen rebuild",
	"Leo's first day of school",
	"Marta & Pau's engagement",
]

/** Labels a person types outright in a drop-in — the told half. */
const TOLD_LABELS = [
	"finances/taxes",
	"finances/receipts",
	"home/bills",
	"home/insurance",
	"work/contracts",
	"work/invoices",
	"school/thesis",
	"trips/lake",
	"trips/iceland",
	"trips/portugal",
	"family/kids",
	"family/pets",
	"health/records",
	"car/service",
	"recipes",
	"garden",
	"music/library",
	"keepsakes",
]

const TOLD_TEXTS = [
	"summer 1999 at the lake",
	"grandma rowing, the good one",
	"this is the flat before the rebuild",
	"the year we got Ollie",
	"keep, do not delete",
	"scanned from dad's album",
	"wrong date on the camera",
	"this is the signed copy",
	"the receipts for the 2019 return",
	"Leo's first bike",
	"taken by Tom, not me",
	"the kitchen the week it was finished",
	"random files :/",
]

// ── small helpers ───────────────────────────────────────────────────────

const pad = (n, w) => String(n).padStart(w, "0")
const b36 = (n) => Math.floor(n).toString(36)

function ymdhms(ms) {
	const d = new Date(ms)
	return [
		d.getUTCFullYear(),
		d.getUTCMonth() + 1,
		d.getUTCDate(),
		d.getUTCHours(),
		d.getUTCMinutes(),
		d.getUTCSeconds(),
	]
}

const MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split(" ")

/** "Sep 4 2026" — the day a card says its files arrived (`groups::day_line`). */
function day_line(secs) {
	if (!secs) return "—"
	const d = new Date(secs * 1000)
	return `${MONTHS[d.getUTCMonth()]} ${d.getUTCDate()} ${d.getUTCFullYear()}`
}

/**
 * Human bytes, mirroring `web/common/utils/utils.js`'s `bytes_to_pretty`:
 * binary units, one decimal under 10, none above.
 */
export function fmt_size(bytes) {
	const units = [
		["GB", 1073741824],
		["MB", 1048576],
		["KB", 1024],
		["B", 1],
	]
	for (const [unit, value] of units) {
		if (Math.abs(bytes) >= value) {
			const v = bytes / value
			return v.toFixed(unit !== "B" && v < 10 ? 1 : 0) + " " + unit
		}
	}
	return "0 B"
}

/** A weighted pick over `[value, weight]` pairs. */
function weighted(pairs, total, r) {
	let x = r * total
	for (const p of pairs) {
		x -= p[1]
		if (x <= 0) return p[0]
	}
	return pairs[pairs.length - 1][0]
}

/** Log-uniform in `[lo, hi]` — how file sizes really spread. */
const log_size = (lo, hi, r) =>
	Math.round(Math.exp(Math.log(lo) + r * (Math.log(hi) - Math.log(lo))))

/**
 * The four label rules, verbatim from `slepau/lanli/src/rules.rs:291`. They
 * read the leaf name and the ancestor dir names, nothing else — which is why
 * a `.zip` in Downloads is a `download` and a `.docx` beside it is not.
 */
const DOWNLOAD_EXTS = new Set(
	"zip tar gz tgz bz2 xz 7z rar iso dmg exe msi deb rpm apk appimage pkg".split(" "),
)

/**
 * What the ancestor half of the rules asks of a folder — computed once per
 * place, because the rules read the same dir list for every file in it.
 */
function dir_flags_of(dirs) {
	const dl = dirs.map((d) => d.toLowerCase())
	return {
		dcim: dl.indexOf("dcim") >= 0,
		camera: dl.indexOf("camera") >= 0,
		whatsapp: dl.some((d) => d.includes("whatsapp")),
		screenshots: dl.indexOf("screenshots") >= 0,
		downloads: dl.indexOf("downloads") >= 0,
	}
}

const WA_NAME = /^(?:IMG|VID|AUD|PTT)-\d{8}-WA\d+/

function rule_labels_of(name, ext, f) {
	const out = []
	if (
		name.startsWith("IMG_") ||
		name.startsWith("DSC") ||
		name.startsWith("PXL_") ||
		f.dcim ||
		f.camera
	)
		out.push("camera")
	if (f.whatsapp || WA_NAME.test(name)) out.push("whatsapp")
	if (f.screenshots || name.startsWith("Screensho") || name.startsWith("Screen Shot"))
		out.push("screenshot")
	if (f.downloads && DOWNLOAD_EXTS.has(ext)) out.push("download")
	return out
}

/**
 * A name, and whether the date in it is one lanli's regexes would actually
 * find (`rules::name_date`: `YYYY-MM-DD` dashed, or a bare `YYYYMMDD` with
 * no digit hugging either side). Faking that would fake a whole rung of the
 * date ladder, so the patterns below are only ever the real ones.
 */
function name_for(flavor, ext, shot_ms, os, r1, r2, i) {
	// A drop or a chain carries whatever the file was called where it came
	// from — a phone's `IMG_1234.jpg`, a downloaded invoice — so it borrows
	// the naming of what it is. That is also how a dropped photo picks up
	// the `camera` rule label without ever having sat in a `DCIM/`.
	if (flavor === "drop" || flavor === "chain")
		flavor =
			EXT_KIND[ext] === "image" || EXT_KIND[ext] === "video" ? "photos" : "docs"
	const [Y, M, D, h, m, s] = ymdhms(shot_ms)
	const ymd = `${Y}${pad(M, 2)}${pad(D, 2)}`
	const dash = `${Y}-${pad(M, 2)}-${pad(D, 2)}`
	const hms = `${pad(h, 2)}${pad(m, 2)}${pad(s, 2)}`
	const pick = (arr) => arr[Math.floor(r2 * arr.length) % arr.length]
	const n4 = pad((i * 37) % 10000, 4)
	const n5 = pad((i * 137) % 100000, 5)
	const vid = EXT_KIND[ext] === "video"

	if (flavor === "whatsapp") {
		const tag = vid ? "VID" : ext === "opus" ? "PTT" : ext === "pdf" ? "DOC" : "IMG"
		if (tag === "DOC") return [`WhatsApp Doc ${dash} ${n4}.${ext}`, true]
		return [`${tag}-${ymd}-WA${n4}.${ext}`, true]
	}
	if (flavor === "screenshots") {
		if (os === "macos")
			return [`Screen Shot ${dash} at ${h % 12 || 12}.${pad(m, 2)}.${pad(s, 2)}.${ext}`, true]
		if (os === "android" || r1 < 0.55)
			return [`Screenshot_${dash}-${pad(h, 2)}-${pad(m, 2)}-${pad(s, 2)}.${ext}`, true]
		return [`Screenshot from ${dash} ${pad(h, 2)}-${pad(m, 2)}-${pad(s, 2)}.${ext}`, true]
	}
	if (flavor === "camera" || (flavor === "photos" && r1 < 0.6)) {
		if (r1 < 0.2) return [`${vid ? "VID" : "IMG"}_${ymd}_${hms}.${ext}`, true]
		if (r1 < 0.36 && os === "android")
			return [`PXL_${ymd}_${hms}${pad(i % 1000, 3)}.${ext}`, true]
		if (r1 < 0.5) return [`${vid ? "MVI" : "IMG"}_${n4}.${ext}`, false]
		if (r1 < 0.56) return [`DSC${n5}.${ext}`, false]
		return [`DSCF${n4}.${ext}`, false]
	}
	if (flavor === "photos") {
		if (r1 < 0.72) return [`${dash} ${pick(WORDS_SUBJECT)}.${ext}`, true]
		if (r1 < 0.86) return [`${pick(WORDS_SUBJECT)} ${pad(i % 100, 2)}.${ext}`, false]
		return [`${pick(WORDS_SUBJECT)}-${pick(WORDS_SUBJECT)}.${ext}`, false]
	}
	if (flavor === "scans") {
		if (r1 < 0.5) return [`scan_${n4}.${ext}`, false]
		if (r1 < 0.8) return [`img${pad(i % 1000, 3)}.${ext}`, false]
		return [`${pick(WORDS_SUBJECT)} ${pad((i % 90) + 1, 2)}.${ext}`, false]
	}
	if (flavor === "installers") return [`${tool_for(ext, r2)}.${ext}`, false]
	if (flavor === "downloads") {
		if (EXT_KIND[ext] === "image" && r1 < 0.5) return [`IMG_${n4}.${ext}`, false]
		if (r1 < 0.18) return [`${pick(WORDS_DOC)} ${dash}.${ext}`, true]
		if (r1 < 0.42)
			return [
				`${pick(WORDS_DOC).toLowerCase().replace(/ /g, "_")}_${Y}-${pad(M, 2)}.${ext}`,
				false,
			]
		if (r1 < 0.55) return [`${tool_for(ext, r2)}.${ext}`, false]
		if (r1 < 0.68) return [`${pick(WORDS_DOC)} (${(i % 3) + 1}).${ext}`, false]
		return [`${pick(WORDS_DOC).toLowerCase().replace(/ /g, "-")}-final.${ext}`, false]
	}
	if (flavor === "docs") {
		if (r1 < 0.24) return [`${pick(WORDS_DOC)} ${Y}.${ext}`, false]
		if (r1 < 0.4) return [`${pick(WORDS_DOC)} ${dash}.${ext}`, true]
		if (r1 < 0.62) return [`${pick(WORDS_DOC)} — ${pick(PEOPLE)}.${ext}`, false]
		if (r1 < 0.8)
			return [`${pick(WORDS_DOC).toLowerCase().replace(/ /g, "_")}_v${(i % 4) + 1}.${ext}`, false]
		return [`${pick(WORDS_DOC)}.${ext}`, false]
	}
	if (flavor === "music") {
		if (EXT_KIND[ext] === "image") return [`cover.${ext}`, false]
		if (ext === "txt") return [`${pick(ARTISTS)} - notes.txt`, false]
		if (r1 < 0.55) return [`${pad((i % 14) + 1, 2)} ${pick(WORDS_TRACK)}.${ext}`, false]
		if (r1 < 0.8) return [`${pick(ARTISTS)} - ${pick(WORDS_TRACK)}.${ext}`, false]
		return [`${pick(ARTISTS)} — ep ${pad((i % 200) + 1, 3)}.${ext}`, false]
	}
	if (flavor === "video") {
		if (r1 < 0.3) return [`VID_${ymd}_${hms}.${ext}`, true]
		if (r1 < 0.55) return [`GX${pad(i % 1000000, 6)}.${ext}`, false]
		if (r1 < 0.78) return [`${pick(WORDS_SUBJECT)} ${Y}.${ext}`, false]
		return [`${pick(WORDS_SUBJECT)}-clip-${pad(i % 100, 2)}.${ext}`, false]
	}
	if (flavor === "code") {
		if (EXT_KIND[ext] === "image") return [`logo-${pad(i % 10, 2)}.${ext}`, false]
		if (ext === "svelte") return [`${pick(CODE_NAMES)}.svelte`, false]
		return [`${pick(CODE_NAMES).toLowerCase()}.${ext}`, false]
	}
	if (flavor === "notes" || flavor === "home") {
		if (r1 < 0.3) return [`notes ${dash}.${ext}`, true]
		if (r1 < 0.5) return [`${pick(WORDS_SUBJECT)}.${ext}`, false]
		if (r1 < 0.7) return [`todo.${ext}`, false]
		return [`.${pick(CODE_NAMES).toLowerCase()}rc.${ext}`, false]
	}
	// mixed
	if (r1 < 0.2) return [`${pick(WORDS_SUBJECT)} ${dash}.${ext}`, true]
	if (r1 < 0.4) return [`IMG_${n4}.${ext}`, false]
	if (r1 < 0.6) return [`${pick(WORDS_DOC)}.${ext}`, false]
	if (r1 < 0.8) return [`tmp-${n5}.${ext}`, false]
	return [`${pick(WORDS_SUBJECT)}_${pad(i % 1000, 3)}.${ext}`, false]
}

// ── the generator ───────────────────────────────────────────────────────

/**
 * Builds the corpus. `target` is the number of records; everything else
 * scales with it. Pure and deterministic — call it twice, get the same
 * arrays. Linear in `target`; 30k records build in tens of milliseconds.
 */
export function make_corpus(target = 8000) {
	const rand = mulberry32(SEED)
	const pick = (arr) => arr[Math.floor(rand() * arr.length) % arr.length]
	const w16 = () => Math.floor(rand() * 65536)

	const seen_ids = new Set()
	function new_id() {
		for (;;) {
			const id = quint64(w16(), w16(), w16(), w16())
			if (!seen_ids.has(id)) {
				seen_ids.add(id)
				return id
			}
		}
	}
	function new_b3() {
		let s = ""
		for (let i = 0; i < 8; i++) {
			const n = Math.floor(rand() * 4294967296)
			s += HEX2[(n >>> 24) & 255] + HEX2[(n >>> 16) & 255] + HEX2[(n >>> 8) & 255] + HEX2[n & 255]
		}
		return s
	}

	// ── places ─────────────────────────────────────────────────────────
	// A "place" here is one of lanli's groups (`slepau/lanli/src/groups.rs`)
	// — the unit of judgment: an ingested directory keyed by its own tree
	// path, a drop keyed `drop/<batch>[/<path>]`, or one owner's loose
	// arrivals chained on the clock as `chain/<owner>/<first created>`. Only
	// the first kind is a real folder; the other two have no tree path at
	// all, which is why `item.place` is null for their members and
	// `item.group` is not.
	const places = []
	const by_path = new Map()

	/**
	 * `keep` leaves an existing place alone — an implicit ancestor must
	 * never overwrite a folder the spec described itself (`Downloads` is a
	 * downloads folder even though `Downloads/installers` walked through it).
	 */
	function ensure_place(path, fields, keep) {
		let p = by_path.get(path)
		if (p) {
			if (fields && !keep) for (const k in fields) if (fields[k] !== undefined) p[k] = fields[k]
			return p
		}
		const cut = path.lastIndexOf("/")
		p = {
			path,
			name: cut < 0 ? path : path.slice(cut + 1),
			parent: null,
			children: [],
			chain: [],
			depth: path.split("/").length,
			machine: null,
			owner: "anna",
			provenance: "dir",
			is_folder: true,
			flavor: "mixed",
			era: [2015, 2026],
			weight: 0,
			count: 0,
			total_files: 0,
			kids: [],
			created: 0,
			ceiling: NOW,
			from_line: "",
			placard: null,
			shelf: null,
			label: null,
			label_from: null,
			event: null,
			judged: null,
			told: [],
			batch: null,
			drop_path: null,
		}
		Object.assign(p, fields)
		places.push(p)
		by_path.set(path, p)
		return p
	}

	// ── ingest runs, first ────────────────────────────────────────────
	// dacru mints one run id per `ingest`, `adopt` or `watch` cycle
	// (`client::batch::run_id`) and stamps every call of it. One big first
	// run per root, then watch cycles — which is why `created` piles up on a
	// handful of nights and dribbles ever after.
	const runs_by_root = new Map()
	for (const spec of ROOTS) {
		const first = BORN + Math.floor(rand() * 40 * 86400e3)
		const ats = [first]
		const n = 18 + Math.floor(rand() * 26)
		for (let i = 0; i < n; i++) ats.push(first + Math.floor(rand() * (NOW - first)))
		ats.push(NOW - 86400e3)
		ats.sort((a, b) => a - b)
		runs_by_root.set(
			spec.host + spec.root,
			ats.map((at) => ({
				at,
				id: `ingest_${b36(Math.round(at / 1000))}_${Math.floor(rand() * 1679616)
					.toString(36)
					.padStart(6, "0")}`,
			})),
		)
	}

	// Ingested dirs: `hosts/<host>/<root components>/<relative path>`. Every
	// component on the way is a real folder in the tree, and `hosts/<host>`
	// itself is a group — the one whose placard is the device profile.
	const root_of_place = new Map()
	for (const spec of ROOTS) {
		const machine = MACHINES.find((m) => m.host === spec.host)
		const key = spec.host + spec.root
		const runs = runs_by_root.get(key)
		const ceiling = runs[runs.length - 1].at
		const root_comps = spec.root.split("/").filter(Boolean)
		const base = ["hosts", spec.host, ...root_comps].join("/")
		let acc = "hosts"
		for (const seg of [spec.host, ...root_comps]) {
			acc = acc + "/" + seg
			ensure_place(acc, {
				machine: spec.host,
				owner: machine.owner,
				flavor: "home",
				era: [2010, 2026],
				ceiling,
			})
			root_of_place.set(acc, key)
		}
		for (const [rel, flavor, weight, y0, y1] of spec.dirs) {
			const segs = rel ? rel.split("/") : []
			let up = base
			for (let i = 0; i < segs.length - 1; i++) {
				up = up + "/" + segs[i]
				ensure_place(
					up,
					{
						machine: spec.host,
						owner: machine.owner,
						flavor,
						era: [y0, y1],
						ceiling,
					},
					true,
				)
				root_of_place.set(up, key)
			}
			const path = rel ? base + "/" + rel : base
			ensure_place(path, {
				machine: spec.host,
				owner: machine.owner,
				flavor,
				era: [y0, y1],
				weight: weight * spec.weight,
				ceiling,
			})
			root_of_place.set(path, key)
		}
	}

	// ── drops ─────────────────────────────────────────────────────────
	// One batch is one drag-and-drop (`X-Batch`); the folder inside it is
	// `X-Path` (`db/mod.rs`'s `Arrival`). A bare drop's files sit at
	// `drop/<batch>`; a folder drop grows `drop/<batch>/<path>` beneath it.
	const DROP_SHARE = 0.09
	const CHAIN_SHARE = 0.03
	const DROP_FOLDERS = [
		"Photos 2019/june",
		"Photos 2019/lake",
		"Rosa and Tom/ceremony",
		"Rosa and Tom/party",
		"scans/album 1",
		"scans/album 2",
		"kitchen rebuild/before",
		"kitchen rebuild/after",
		"iceland/day 1",
		"iceland/day 4",
		"receipts 2023",
		"school/thesis figures",
	]
	const drops = []
	for (let i = 0; i < 34; i++) {
		const at = BORN + Math.floor(rand() * (NOW - BORN))
		const batch = `drop_${b36(at)}_${Math.floor(rand() * 1679616)
			.toString(36)
			.padStart(6, "0")}`
		const owner = rand() < 0.62 ? "anna" : "ruben"
		const folder = rand() < 0.38 ? DROP_FOLDERS[i % DROP_FOLDERS.length] : ""
		const weight = 1 + Math.floor(rand() * 9)
		drops.push({ batch, at, owner, folder, weight })
		const rootp = `drop/${batch}`
		const flavor = folder ? "drop" : "drop"
		ensure_place(rootp, {
			provenance: "drop",
			is_folder: false,
			owner,
			flavor,
			era: [2016, 2026],
			weight: folder ? 0 : weight,
			created: Math.round(at / 1000),
			ceiling: at,
			batch,
		})
		if (folder) {
			let up = rootp
			const segs = folder.split("/")
			for (let i2 = 0; i2 < segs.length; i2++) {
				up = up + "/" + segs[i2]
				ensure_place(up, {
					provenance: "drop",
					is_folder: false,
					owner,
					flavor,
					era: [2016, 2026],
					weight: i2 === segs.length - 1 ? weight : 0,
					created: Math.round(at / 1000),
					ceiling: at,
					batch,
					drop_path: segs.slice(0, i2 + 1).join("/"),
				})
			}
		}
	}

	// ── chains ────────────────────────────────────────────────────────
	// Records that predate the arrival stamp, plus one-file drops: one
	// owner's arrivals within a gap, keyed by the first one's `created`.
	for (let i = 0; i < 22; i++) {
		const at = Math.round((BORN + rand() * (NOW - BORN)) / 1000)
		const owner = rand() < 0.6 ? "anna" : "ruben"
		ensure_place(`chain/${owner}/${at}`, {
			provenance: "chain",
			is_folder: false,
			owner,
			flavor: "chain",
			era: [2014, 2026],
			weight: 1 + Math.floor(rand() * 4),
			created: at,
			ceiling: at * 1000,
		})
	}

	// ── ancestry ──────────────────────────────────────────────────────
	places.sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0))
	for (const p of places) {
		const cut = p.path.lastIndexOf("/")
		const parent = cut < 0 ? null : p.path.slice(0, cut)
		// `hosts` itself is the machines' shelf, not a place (groups.rs:169)
		p.parent = parent && by_path.has(parent) && parent !== "hosts" ? parent : null
		if (p.parent) by_path.get(p.parent).children.push(p.path)
	}
	for (const p of places) {
		const chain = []
		let cur = p
		while (cur) {
			chain.unshift(cur.path)
			cur = cur.parent ? by_path.get(cur.parent) : null
		}
		p.chain = chain
	}

	// ── how many files where ──────────────────────────────────────────
	const dir_places = places.filter((p) => p.provenance === "dir" && p.weight > 0)
	const drop_places = places.filter((p) => p.provenance === "drop" && p.weight > 0)
	const chain_places = places.filter((p) => p.provenance === "chain" && p.weight > 0)

	function spread(list, n) {
		if (!list.length || n <= 0) return
		const total = list.reduce((a, p) => a + p.weight, 0) || 1
		let given = 0
		for (const p of list) {
			p.count = Math.floor((n * p.weight) / total)
			given += p.count
		}
		const order = [...list].sort((a, b) => b.weight - a.weight || (a.path < b.path ? -1 : 1))
		for (let i = 0; given < n; i++, given++) order[i % order.length].count++
	}
	spread(dir_places, Math.round(target * (1 - DROP_SHARE - CHAIN_SHARE)))
	spread(drop_places, Math.round(target * DROP_SHARE))
	spread(chain_places, Math.round(target * CHAIN_SHARE))

	// ── the judgment pass ─────────────────────────────────────────────
	// One `describe_group` per group, budgeted — so most groups have none.
	// Parents before children, exactly like `pass::render_labels`: a child
	// with no judgment of its own inherits its parent's *effective* label,
	// and a `system` place covers everything beneath it.
	//
	// The budget goes to the big, shallow piles first (`look_candidates`'
	// order, and the re-judgment rule): a folder holding a tenth of the
	// corpus is described almost certainly, a small deep one almost never.
	// That is what makes inheritance chain several levels instead of one —
	// `Documents` gets the word and `taxes/2019/receipts` wears it.
	const hint_for = (p) => {
		const pool = PLACARDS[p.flavor] || PLACARDS.mixed
		const lower = p.path.toLowerCase()
		return pool.find((c) => c.hint && c.hint.some((h) => lower.includes(h)))
	}
	const judge_share = (p, hinted) =>
		(p.depth <= 5 ? 0.55 : p.depth === 6 ? 0.28 : 0.12) +
		Math.min(0.35, (p.count / Math.max(1, target)) * 5) +
		// A folder whose own listing shouts what it is (`taxes/`, `dist/`,
		// `Screenshots/`) is exactly the pile attention reaches first.
		(hinted ? 0.15 : 0)
	for (const p of places) {
		const above = p.parent ? by_path.get(p.parent) : null
		const under_system = !!(above && (above.shelf === "system" || above.under_system))
		p.under_system = under_system

		const is_machine = p.depth === 2 && !!p.machine
		if (is_machine) {
			const m = MACHINES.find((x) => x.host === p.machine)
			p.placard = {
				what: m.what,
				shelf: "keep",
				label: "",
				event: "",
				when_guess: "",
				confidence: 0.8,
				reason: "The machine's own folders, taken together.",
				worth_a_look: [],
			}
			p.judged = Math.round((BORN + rand() * (NOW - BORN)) / 1000)
			p.shelf = "keep"
			continue
		}
		const hinted = hint_for(p)
		if (under_system || p.weight === 0 || rand() >= judge_share(p, hinted)) {
			// No word of its own: it takes its parent's, the whole chain
			// deep — unless a `system` ancestor covers it, in which case
			// nothing reaches it at all.
			if (!under_system && above) {
				p.label = above.label
				p.label_from = above.label_from
			}
			p.shelf = under_system ? "system" : above ? above.shelf : null
			continue
		}
		// A hinted card is reserved for the folder its hint names — the
		// general pool is what a folder with nothing to shout about draws.
		const all = PLACARDS[p.flavor] || PLACARDS.mixed
		const general = all.filter((c) => !c.hint)
		const pool = general.length ? general : all
		const card = hinted || pool[Math.floor(rand() * pool.length) % pool.length]
		const evented = card.event !== undefined && rand() < 0.7
		p.placard = {
			what: card.what,
			shelf: card.shelf,
			label: card.label || "",
			event: evented ? pick(EVENTS) : "",
			when_guess: card.when_guess || "",
			confidence: card.conf,
			reason: card.reason,
			worth_a_look: card.worth_a_look ? [{ name: "", why: card.worth_a_look }] : [],
		}
		p.judged = Math.round((BORN + rand() * (NOW - BORN)) / 1000)
		p.shelf = card.shelf
		p.event = p.placard.event || null
		// `render_labels`: tuck shelves under `tucked` whatever the
		// confidence; any other label needs ≥ 0.6 (`LABEL_CONFIDENCE`).
		// **Only a group with no judgment of its own inherits** — a described
		// pile that names no topic drops its parent's word rather than
		// borrowing it, which is why `Downloads/installers` stops being
		// "finances/receipts" the moment somebody describes it.
		if (card.shelf === "tuck") {
			p.label = "tucked"
			p.label_from = p.path
		} else if (card.label && card.conf >= 0.6) {
			p.label = card.label
			p.label_from = p.path
		}
	}

	// A told on a whole group — the 27-scan gate: one word covers the pile,
	// resolved live, so a group that grows later still wears it. A person's
	// name only ever lands on a pile small enough for it to be true.
	const tellable = places.filter((p) => p.count > 0)
	const small = tellable.filter((p) => p.count <= 40)
	for (let i = 0; i < 11 && tellable.length; i++) {
		const roll = rand()
		const from = roll < 0.75 || !small.length ? tellable : small
		const p = from[Math.floor(rand() * from.length)]
		const row = {
			text: TOLD_TEXTS[Math.floor(rand() * TOLD_TEXTS.length)],
			by: p.owner,
			when: Math.round((BORN + rand() * (NOW - BORN)) / 1000),
			group: p.path,
		}
		if (roll < 0.4) row.event = pick(EVENTS)
		else if (roll < 0.75) row.label = TOLD_LABELS[Math.floor(rand() * TOLD_LABELS.length)]
		else row.person = pick(PEOPLE)
		p.told.push(row)
	}

	// ── items ─────────────────────────────────────────────────────────
	const items = []
	const OWNED = { anna: ["anna"], ruben: ["ruben"] }

	for (const p of places) {
		if (!p.count) continue
		// The ancestor names the label rules read, exactly as the tree walk
		// hands them over (`sweep::walk_tree`'s `chain`) — `hosts`, the host
		// and the ingest root's own components included.
		const dirs = p.is_folder ? p.path.split("/") : []
		const flags = dir_flags_of(dirs)
		const flavor = p.flavor
		const pairs = FLAVORS[flavor] || FLAVORS.mixed
		const ftotal = FLAVOR_TOTAL[flavor] || 100
		const machine = p.machine ? MACHINES.find((m) => m.host === p.machine) : null
		const os = machine ? machine.os : "web"
		const runs = p.is_folder ? runs_by_root.get(root_of_place.get(p.path)) : null
		const drop = p.provenance === "drop" ? drops.find((d) => d.batch === p.batch) : null
		// Nothing may be shot after the run that carried it — a file has to
		// exist before it can be ingested.
		const era_hi = Math.min(p.ceiling, Date.UTC(p.era[1], 11, 31, 23, 59, 59))
		const era_lo = Math.min(Date.UTC(p.era[0], 0, 1), era_hi - 86400e3)

		for (let i = 0; i < p.count; i++) {
			const ext = weighted(pairs, ftotal, rand())
			const kind = EXT_KIND[ext] || "other"
			const shot = era_lo + Math.floor(rand() * Math.max(1, era_hi - era_lo))
			const [name, name_dated] = name_for(flavor, ext, shot, os, rand(), rand(), i + p.count)

			// ── the date ladder (`db/taken.rs`) ──
			// EXIF only where a camera or a container would have written it;
			// audio never (the boot backfill explicitly un-dates it).
			let exif = false
			if (kind === "image") {
				exif =
					rand() <
					(flavor === "camera" || flavor === "photos"
						? 0.86
						: flavor === "screenshots"
							? 0.04
							: flavor === "scans"
								? 0.08
								: 0.25)
			} else if (kind === "video") {
				exif = rand() < 0.58
			}
			let taken = null
			if (exif) taken = { ts: Math.round(shot / 1000), confidence: "exif" }
			else if (name_dated) taken = { ts: Math.round(shot / 1000), confidence: "name" }

			// ── mtime: the machine's own, nanoseconds. Nothing dropped in
			// has one — no tree entry, no mtime (`sweep.rs:400`). A copy
			// resets it, which is exactly why lanli distrusts it: an old
			// backup's files all wear the day they were copied.
			let mtime_ms = null
			if (p.is_folder) {
				const copies = flavor === "mixed" || p.path.includes("/mnt/attic") ? 0.55 : 0.14
				mtime_ms =
					rand() < copies ? shot + Math.floor(rand() * Math.max(1, era_hi - shot)) : shot
			}

			// ── arrival and `created` ──
			let arrival = null
			let created
			let counted
			if (p.is_folder) {
				// The first run that could have carried it: everything older
				// than the first ingest lands in it; anything newer waits for
				// the watch cycle that saw it.
				let run = runs[runs.length - 1]
				for (let k = 0; k < runs.length; k++) {
					if (runs[k].at >= mtime_ms) {
						run = runs[k]
						break
					}
				}
				created = Math.round(run.at / 1000)
				arrival = { how: "ingest", batch: run.id, path: "" }
				counted = false
			} else if (p.provenance === "drop") {
				created = Math.round(drop.at / 1000) + Math.floor(rand() * 90)
				arrival = { how: "drop", batch: drop.batch, path: p.drop_path || "" }
				counted = true
			} else {
				created = p.created + Math.floor(rand() * 3600)
				// A chain is either a record from before the stamp (no
				// arrival at all — `Media::arrival` is an `Option`) or a
				// one-file drop that joined its owner's day.
				arrival =
					rand() < 0.55
						? null
						: {
								how: "drop",
								batch: `drop_${b36(created * 1000)}_${Math.floor(rand() * 1679616)
									.toString(36)
									.padStart(6, "0")}`,
								path: "",
							}
				counted = true
			}
			if (!p.created || created < p.created) p.created = created

			// ── size, probe ──
			const size_range = EXT_SIZE[ext] || [1e3, 1e7]
			const size = log_size(size_range[0], size_range[1], rand())
			const probed = rand() > 0.06
			let probe = null
			let probe_kind = null
			let pixels = 0
			if (probed) {
				probe_kind =
					kind === "image"
						? ext === "svg"
							? "vector"
							: ext === "cr2" ||
								  ext === "nef" ||
								  ext === "dng" ||
								  ext === "arw" ||
								  ext === "heic" ||
								  ext === "avif"
								? "raw"
								: "raster"
						: kind === "video"
							? "video"
							: kind === "audio"
								? "audio"
								: kind === "document" && ext === "pdf"
									? "document"
									: "unknown"
				probe = { kind: probe_kind }
				if (kind === "image" && ext !== "svg") {
					const pool =
						flavor === "screenshots"
							? DIMS.screen
							: flavor === "scans"
								? DIMS.scan
								: flavor === "whatsapp"
									? DIMS.wa
									: flavor === "camera" ||
										  flavor === "photos" ||
										  flavor === "drop" ||
										  flavor === "chain"
										? DIMS.camera
										: DIMS.small
					const d = pool[Math.floor(rand() * pool.length)]
					probe.width = d[0]
					probe.height = d[1]
					pixels = d[0] * d[1]
				} else if (kind === "video") {
					const d = DIMS.video[Math.floor(rand() * DIMS.video.length)]
					probe.width = d[0]
					probe.height = d[1]
					probe.duration = Math.round((2 + rand() * rand() * 3600) * 10) / 10
					pixels = d[0] * d[1]
				} else if (kind === "audio") {
					probe.duration = Math.round((30 + rand() * 3000) * 10) / 10
					probe.has_cover = rand() < 0.55
				} else if (probe_kind === "document") {
					probe.pages = 1 + Math.floor(rand() * rand() * 300)
				}
				if (exif) probe.taken = Math.round(shot / 1000)
			}

			// ── meaning ──
			// `own` names this record; `inherited` reaches it through the
			// pile it sits in. lanli never labels a file directly — the four
			// rules and a person's word are the only things that do.
			const rl = rule_labels_of(name, ext, flags)
			const own = []
			for (const w of rl) own.push({ word: w, kind: "label", source: "rule" })
			const inherited = []
			if (p.label) {
				const from = p.label_from || p.path
				const from_place = by_path.get(from)
				inherited.push({
					word: p.label,
					kind: "label",
					source: "judged",
					from,
					up: from_place ? p.chain.length - from_place.chain.length : 0,
				})
			}
			// An event never inherits — only the group that says it covers
			// its own direct members (`pass::render_labels`).
			if (p.event)
				inherited.push({ word: p.event, kind: "event", source: "judged", from: p.path, up: 0 })
			let people = []
			for (const t of p.told) {
				for (const [k, v] of [
					["label", t.label],
					["event", t.event],
					["person", t.person],
				]) {
					if (!v) continue
					inherited.push({ word: v, kind: k, source: "told", from: p.path, up: 0 })
					if (k === "person") people.push(v)
				}
			}

			// ── the look — budgeted, so most things were never seen ──
			let caption = ""
			let tags = []
			let seen_text = ""
			let look_kind = ""
			let people_seen = null
			let when_guess = ""
			const lookable =
				kind === "image" || kind === "video" || kind === "document" || kind === "text"
			if (lookable && rand() < 0.24) {
				look_kind =
					flavor === "screenshots"
						? "screenshot"
						: flavor === "scans"
							? "scan"
							: kind === "document" || kind === "text"
								? "document"
								: rand() < 0.06
									? "art"
									: "photo"
				const pool = LOOKS[look_kind] || LOOKS.photo
				const row = pool[Math.floor(rand() * pool.length)]
				caption = row[0]
				tags = row[1]
				people_seen = row[2]
				seen_text = row[3] || ""
				// A guess, and only ever where there is no real date. It is
				// worn as a mark, never applied (`about.rs`).
				if (!taken && rand() < 0.3) {
					const era = 1990 + Math.floor(rand() * 4) * 10
					when_guess = rand() < 0.6 ? `${era}s` : String(era + Math.floor(rand() * 10))
				}
			}
			if (!when_guess && p.placard && p.placard.when_guess && !taken)
				when_guess = p.placard.when_guess

			// ── told — the rarest and heaviest thing on a record ──
			const told = []
			if (rand() < 0.035) {
				const row = {
					text: TOLD_TEXTS[Math.floor(rand() * TOLD_TEXTS.length)],
					by: p.owner,
					when: created + Math.floor(rand() * 86400 * 200),
				}
				const roll = rand()
				if (roll < 0.34) {
					row.person = pick(PEOPLE)
					people.push(row.person)
					own.push({ word: row.person, kind: "person", source: "told" })
				} else if (roll < 0.62) {
					row.label = TOLD_LABELS[Math.floor(rand() * TOLD_LABELS.length)]
					own.push({ word: row.label, kind: "label", source: "told" })
				} else if (roll < 0.85) {
					row.event = pick(EVENTS)
					own.push({ word: row.event, kind: "event", source: "told" })
				} else {
					// Words alone, with a date the reader pulled out of the
					// sentence — a told date outranks the whole ladder.
					row.date = new Date(shot).toISOString().slice(0, 10)
					taken = { ts: Math.round(shot / 1000), confidence: "told" }
					when_guess = ""
				}
				told.push(row)
			}

			// ── lanli's resolved clock (`rules::date_of`) ──
			let date
			if (taken && (taken.confidence === "exif" || taken.confidence === "told"))
				date = { ts: taken.ts, source: "exif" }
			else if (name_dated) date = { ts: Math.round(shot / 1000), source: "name" }
			else date = { ts: mtime_ms ? Math.round(mtime_ms / 1000) : created, source: "mtime" }

			const words = []
			for (const s of own) if (words.indexOf(s.word) < 0) words.push(s.word)
			for (const s of inherited) if (words.indexOf(s.word) < 0) words.push(s.word)

			const id = new_id()
			const it = {
				id,
				b3: new_b3(),
				hash: quint64(w16(), w16(), w16(), w16()),
				name,
				/** The tree path, or null — a drop has no entry in any tree. */
				path: p.is_folder ? p.path + "/" + name : null,
				/** The containing folder, or null. */
				place: p.is_folder ? p.path : null,
				/** lanli's provenance group — never null. */
				group: p.path,
				machine: p.machine,
				entry: p.is_folder ? quint64(w16(), w16(), w16(), w16()) : null,
				owners: OWNED[p.owner] || OWNED.anna,
				kind,
				facet: facet_of(kind),
				probe_kind,
				mime: EXT_MIME[ext] !== undefined ? EXT_MIME[ext] : "",
				ext,
				size,
				probe,
				pixels,
				taken,
				created,
				/** Nanoseconds, like the wire. Millisecond-precise at best. */
				mtime: mtime_ms === null ? null : mtime_ms * 1e6,
				date,
				arrival,
				counted,
				shared: rand() < 0.012,
				own,
				inherited,
				words,
				people,
				people_seen,
				caption,
				tags,
				seen_text,
				look_kind,
				when_guess,
				told,
				rule_labels: rl,
				rules: rl.slice(),
				hay: "",
			}
			// `Facts.rules` is the provenance of every rule that fired, not
			// only the labelling ones (`rules::judge`), sorted.
			if (kind !== "other") it.rules.push("kind")
			if (date.source === "exif") it.rules.push("exif-date")
			else if (date.source === "name") it.rules.push("name-date")
			it.rules.sort()

			it.hay = (
				name +
				" " +
				(it.path || (arrival && arrival.path) || "") +
				" " +
				(p.machine || "") +
				" " +
				(p.is_folder ? p.name : "") +
				" " +
				id +
				" " +
				kind +
				" " +
				ext +
				" " +
				words.join(" ") +
				" " +
				caption +
				" " +
				tags.join(" ") +
				" " +
				seen_text +
				" " +
				people.join(" ") +
				" " +
				told.map((t) => t.text).join(" ")
			).toLowerCase()

			items.push(it)
			p.kids.push(id)
		}
	}

	// ── place roll-ups ────────────────────────────────────────────────
	const name_of = new Map()
	for (const it of items) name_of.set(it.id, it.name)
	for (const p of places) {
		p.count = p.kids.length
		p.from_line = from_line_of(p)
		// `worth_a_look` names a member, never an abstraction.
		if (p.placard && p.placard.worth_a_look.length && p.kids.length)
			p.placard.worth_a_look[0].name = name_of.get(p.kids[0])
	}
	for (let i = places.length - 1; i >= 0; i--) {
		const p = places[i]
		let total = p.count
		for (const c of p.children) total += by_path.get(c).total_files
		p.total_files = total
	}
	for (const p of places) {
		delete p.under_system
		delete p.weight
		delete p.era
		delete p.ceiling
	}

	// ── machines, with the numbers the breakdown door answers ─────────
	const machines = MACHINES.map((m) => ({ ...m, count: 0, size: 0, places: 0 }))
	const machine_by_host = {}
	for (const m of machines) machine_by_host[m.host] = m
	for (const it of items) {
		const m = it.machine ? machine_by_host[it.machine] : null
		if (m) {
			m.count++
			m.size += it.size
		}
	}
	for (const p of places) if (p.machine) machine_by_host[p.machine].places++

	// ── the vocabulary door's answer ──────────────────────────────────
	// `GET /vocabulary` (`resolve.rs:186`): every label/event the index
	// renders plus every label/person/event a person told, each with a real
	// count. **The four rule labels are deliberately absent** — `Facts.labels`
	// never becomes a `label/…` index key (`pass.rs::render_labels` builds
	// `DB::labels` from judgments and tolds alone, so `rebuild_index` has
	// nothing to file), so nothing a builder offers today can name them.
	// They live in `rule_labels` below instead.
	const tally = { label: new Map(), person: new Map(), event: new Map() }
	for (const it of items) {
		const seen = new Set()
		for (const m of it.own.concat(it.inherited)) {
			if (m.source === "rule") continue
			const key = m.kind + "\u0000" + m.word
			if (seen.has(key)) continue
			seen.add(key)
			const bucket = tally[m.kind]
			if (!bucket) continue
			let row = bucket.get(m.word)
			if (!row) {
				row = { word: m.word, kind: m.kind, n: 0, places: new Set(), machines: new Set() }
				bucket.set(m.word, row)
			}
			row.n++
			if (it.place) row.places.add(it.place)
			else row.places.add(it.group)
			if (it.machine) row.machines.add(it.machine)
		}
	}
	const settle = (map) =>
		[...map.values()]
			.map((r) => ({
				word: r.word,
				kind: r.kind,
				n: r.n,
				places: [...r.places].sort(),
				machines: [...r.machines].sort(),
			}))
			.sort((a, b) => b.n - a.n || (a.word < b.word ? -1 : 1))

	const label_rows = settle(tally.label)
	const person_rows = settle(tally.person)
	const event_rows = settle(tally.event)
	const thin = (rows) => rows.map((r) => ({ word: r.word, n: r.n }))

	const vocab = {
		label: thin(label_rows),
		person: thin(person_rows),
		event: thin(event_rows),
		/** The literal `GET /vocabulary` payload, in the order it sorts. */
		rows: [...label_rows, ...event_rows, ...person_rows]
			.map((r) => ({ filter: { type: r.kind, value: r.word }, count: r.n }))
			.sort((a, b) =>
				a.filter.type < b.filter.type
					? -1
					: a.filter.type > b.filter.type
						? 1
						: a.filter.value < b.filter.value
							? -1
							: 1,
			),
	}

	/** One concept, many addresses — the same word across machines. */
	const meanings = [...label_rows, ...event_rows, ...person_rows].sort(
		(a, b) => b.n - a.n || (a.word < b.word ? -1 : 1),
	)

	// lanli's four deterministic rule labels — what a pile *is*, by rule, on
	// every machine at once. ("Role" is this room's word; the system calls
	// them labels, with `Facts.rules` naming the rule that fired.)
	const rule_tally = new Map()
	for (const it of items) {
		for (const w of it.rule_labels) {
			let row = rule_tally.get(w)
			if (!row) {
				row = { word: w, n: 0, places: new Set(), machines: new Set() }
				rule_tally.set(w, row)
			}
			row.n++
			row.places.add(it.place || it.group)
			if (it.machine) row.machines.add(it.machine)
		}
	}
	const rule_labels = [...rule_tally.values()]
		.map((r) => ({
			word: r.word,
			kind: "rule",
			n: r.n,
			places: [...r.places].sort(),
			machines: [...r.machines].sort(),
		}))
		.sort((a, b) => b.n - a.n)

	// The placard's one shelf field: keep | tuck | system.
	const shelf_tally = new Map()
	for (const p of places) {
		if (!p.shelf || !p.count) continue
		let row = shelf_tally.get(p.shelf)
		if (!row) {
			row = { word: p.shelf, n: 0, places: new Set(), machines: new Set() }
			shelf_tally.set(p.shelf, row)
		}
		row.n += p.count
		row.places.add(p.path)
		if (p.machine) row.machines.add(p.machine)
	}
	const shelves = [...shelf_tally.values()]
		.map((r) => ({
			word: r.word,
			kind: "shelf",
			n: r.n,
			places: [...r.places].sort(),
			machines: [...r.machines].sort(),
		}))
		.sort((a, b) => b.n - a.n)

	items.sort((a, b) => best_t(b) - best_t(a))

	return {
		items,
		places,
		machines,
		vocab,
		meanings,
		rule_labels,
		/** The same array as `rule_labels`, under the room's own key. */
		roles: rule_labels,
		shelves,
	}
}

/**
 * `Group::from_line` — where these came from, for a person
 * (`slepau/lanli/src/groups.rs:86`): "dropped by hand, Sep 4 2026",
 * "anna-laptop · Pictures/2019", "one by one, Sep 4 2026".
 */
function from_line_of(p) {
	const day = day_line(p.created)
	if (p.provenance === "drop")
		return p.drop_path ? `${p.drop_path}/ in a drop, ${day}` : `dropped by hand, ${day}`
	if (p.provenance === "chain") return `one by one, ${day}`
	const rest = p.path.startsWith("hosts/") ? p.path.slice(6) : p.path
	const cut = rest.indexOf("/")
	return cut < 0 ? rest : rest.slice(0, cut) + " · " + rest.slice(cut + 1)
}
