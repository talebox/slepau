/**
 * Pixels: **the listening, end to end** — the Artists drill, the album's ▶, the
 * skip, the album played out, what's next and a playlist — for `shoot.mjs`.
 *
 *   node web/e2e/pixels/shoot.mjs --flow rilti-albums
 *
 * `docs/rilti.md` §"What done means for the owner's own library" says the
 * first end-to-end pass is judged on one real import and on the pixel lane.
 * This is the pixel half of that judgement, on a **seeded** corpus: nothing
 * here touches the owner's dev node, and the corpus is generated rather than
 * committed (a lane whose corpus is code can be read, a binary blob cannot).
 *
 * **The corpus is two albums of tagged FLACs**, landed through kurji's own
 * upload door with a `Content-Disposition` filename (`seed.mjs`'s `upload`,
 * the door a browser's drop takes). The tags are the *file's own* metadata —
 * kurji's probe (`slepau/kurji/src/db/probe.rs`, ffprobe) reads `title`,
 * `artist` and `album` off the container — so the shelf groups what the file
 * says, never what this file says about it. `ffmpeg` (at `/usr/bin/ffmpeg`)
 * writes each one: a two-second tone, mono, 8 kHz, ~13 kB (15 with the
 * sleeve), filenames in the owner's shape (`01. …flac`).
 *
 * **One album carries a picture and the other carries none.** ffmpeg draws the
 * sleeve too — a night sky, one lantern and three rules of type, 512×512, two
 * kB — and the nine files of “Night Ferry” each wear it as the container's
 * attached-picture stream (`-disposition:v attached_pic`, the disposition
 * `probe.rs` reads as `has_cover`); “Paper Sun”'s five carry none. A corpus
 * with art on every album would leave the bare sleeve unproven, and that sleeve is
 * a path a library really has — it is the one the `cover` checkpoint's red
 * proof runs against. Art is the same picture in all nine files, which is
 * what an album's own art is.
 *
 * **Two albums by one artist, nine tracks and five.** One album proves
 * nothing about grouping and nothing about order; one *artist* proves the
 * grouping key is the pair — the red proof this walk was built with is
 * `group by artist only`, which folds the two into one album of fourteen and
 * fails the first checkpoint by name.
 *
 * **The screen is a drill** (`docs/rilti.md` §5, the owner's *"grouping by
 * artist THEN … all their albums, then … all its songs"*): Artists › one
 * artist's albums › one album's tracks. So every assertion about an album
 * card now arrives through a tap on the artist's card, and the walk proves the
 * three levels as well — the root's one artist, the album's sleeve opening its
 * track list, the album's ▶ playing it through, and a row's tap starting it
 * there. One artist is what this corpus has; the fold itself (two tags, their
 * albums, their order) is `apps/rilti/browse.test.js`'s, held without a DOM. The
 * middle tab is **Artists** now, not Albums; the strip reads Play / Artists /
 * Playlists.
 *
 * The shelf's own order is `(artist, album)` and its tracks are the
 * filename's (`slepau/rilti/src/shelf.rs`), so the walk computes both from
 * the seed and asserts the screen and `/rilti/shelf` agree with it.
 *
 * ── The checkpoints, per size (`--sizes 1600x1000,390x844`) ─────────────
 *
 *   artists   the drill's root: `data-level="artists"`, the strip reads
 *             Play / Artists / Playlists, `header h1` is “Artists” with no way
 *             back, and the one card is the seed's own artist tag — “Mira
 *             Vane”, `.by` “2 albums”, no ▶ and no foot. The root is not the
 *             album shelf: one card here, two a level down (the checkpoint
 *             taps in and counts both). One artist is what the seeded corpus
 *             has — the fold itself is `browse.test.js`'s
 *   albums    a tap on the artist's card: exactly two album cards, in the
 *             shelf's `(artist, album)` order, each with its own track count,
 *             its artist, a ▶ on the sleeve and a ＋ playlist in the foot;
 *             `h1` is the artist's name and the back chip says “Artists”; the
 *             shelf door's tracks for each album are the seeded ids of `01.` …
 *             in filename order, each carrying the length kurji probed (≈ 2 s),
 *             and no two are one album
 *   notch     the machine's own numbers (`--serration-h`, `--gear-notch-w/h`
 *             off `:root`, the island's `data-gear-corner`) read as a rect, and
 *             the heading, the lede **and the drill's new back chip** held out
 *             of it by their boxes at both sizes — with the house's red proof:
 *             a box standing in the corner must fail the same clearance test
 *             (docs/ui/chrome.md)
 *   tracks    a tap on “Night Ferry”'s sleeve opens its track list:
 *             `data-level="tracks"`, `h1` “Night Ferry”, the back chip “Mira
 *             Vane”, nine rows in filename order with `span.no` 1…9 and a
 *             `m:ss` on every row computed from the box's own probe
 *             (`audio_rows`), never a hardcoded `0:02`; and the back chip
 *             really goes up — one tap to the artist's albums, another to the
 *             artists' root
 *   cover     the art-bearing album's tile is a real landed picture — the
 *             app's `cover_src` of the album's own `cover` record, asked at
 *             the gallery's poster rung, decoded square — while the art-less
 *             album's tile is the bare sleeve and no picture at all; the same
 *             assertion run on the blank tile must throw (the red proof, so
 *             a green run shows the line that would have failed). The now
 *             bar's own cover, its two numbers (the track's clock, the
 *             album's place), `.acts`, `.what strong` and the played fraction the
 *             strip's wave draws (`.progress [data-played]`) are read while a
 *             track plays, and the strip's box is held to the island's bottom edge
 *   background the album keeps playing and stays in sync off its own island:
 *             its ▶ starts it, a crossing to chunk and back finds the bar on
 *             the track the shell's element is really holding (never a fresh
 *             queue at track 1), its clock `m:ss / m:ss` running and its place
 *             `2 of 9` a different number; a second crossing lets a two-second
 *             track play out with chunk on screen — the queue moves on by
 *             itself, and the history holds that track's `done` fact, posted
 *             with no rilti island mounted. The bar after the round trip is
 *             shot (`background-<size>.png`); the clock, the place and the
 *             element's seconds are in the numbers
 *   play      the ▶ on the album's sleeve starts the album through: the shell's
 *             one element (`[data-sound]`, `web/common/stores/sound`) is
 *             unpaused on the album's first record, the bar says 1 of 9, and
 *             the tile itself wears the meter (`.cover .mark`) and `li.on` —
 *             the screen's own word for which record is on
 *   tap       a tap on row 3 of the track list starts the album *there*: the
 *             bar says `3 of 9` and holds the third record, row 3 is `li.on`
 *             with the meter where its number was, rows 1–2 are not, and the
 *             departure of the track the tap left is a fact in
 *             `GET /rilti/history`, read back with this walk's session after
 *             the step (as `skip` reads its own)
 *   playing   the album's ▶ again (a fresh queue on track 1): the element is
 *             unpaused with a moving `currentTime`, the store's `playing` is
 *             true in the app's own bar (`data-playing`), and the queue is on
 *             track 1 of 9 — and, because this bar is the room's only player,
 *             its own layout is held: the album · artist line ends before
 *             `1 / 9` (and a long line cuts with its own ellipsis, a red
 *             proof), and **nothing of the shell's floats over it** — the
 *             cast disc that used to stand in the bottom-right corner is gone
 *             (`docs/vidni.md` §7.13: a page owns its press; the card lives in
 *             the machine's corner). `HIT` records who paints at the two points
 *             a phone/desk shot raised a pale disc over.
 *   skip      ⏭ lands track 2 **and** the first track's play fact says
 *             `ended: "skip"`, read back from `GET /rilti/history` with this
 *             walk's own session (the same author the app wrote it as); the
 *             album is restarted at track 1 first, because these tracks are two
 *             seconds and the claim is about the *first* track
 *   through   stepped to the last track and let to end: the queue is done
 *             (the bar is gone, the element paused), and the history holds
 *             one fact per track in filename order with the last `done` —
 *             read back from `GET /rilti/history` with this walk's own session,
 *             sliced from the album's first track's own `skip` fact (the anchor
 *             `skip` leaves) so a restart's `stop`, or an earlier size's
 *             listening, cannot be mistaken for this one's
 *   next      the Play screen's rail: every pick carries the ranker's own
 *             sentence — each one exactly the sentence the box answered the
 *             page's own ask with (read off the browser's request log) — and a
 *             tap on the pick queues that album
 *   playlist  ＋ playlist on the album (one drill in) renders its nine tracks
 *             in filename order; a ↓ reorder is the new order in
 *             `GET /rilti/playlists` *and* in the DOM after a real
 *             `location.reload()`; a tap on the name plays the reordered list
 *   stream    **a record played on its own**, with no queue behind it — the
 *             owner's report (*"make it actually work when streaming and not
 *             just show an empty cover image and just the name of what's being
 *             streamed"*). The sound is started where such a sound really
 *             starts, kurji's own audio stage (`@comps/Player`'s strip, the
 *             shell's one element), on a page session that has loaded no
 *             queue at all; the walk then crosses to rilti *without* a reload,
 *             so the element and its record outlive the island. The bar must
 *             wear **that record's own sleeve** (its id at the gallery's
 *             poster rung, decoded, 200 `image/*`), name it, carry its clock,
 *             toggle the element with its play/pause, and claim **no place**
 *             in an album (`0` of `0`, no album key, no `2 of 9`) with ⏮/⏭
 *             dead — and its ✕ must really stop the sound and take the bar
 *             down. The red proof is the queue-only `cover`: put it back and
 *             this checkpoint fails by name ("the sleeve has no src")
 *   cast      **a record played on a screen**, not on this device (run it alone:
 *             `--only cast`). The hand loads the album its record is from (Artists ›
 *             the artist's card › the album's ▶ — the page's own tags, which the
 *             bar names a screen's record with), crosses to kurji, opens that
 *             record in the viewer, starts it on the shell's one element, and
 *             casts it from **the record's own Cast press** through the picker
 *             card to a real screen page; then crosses to rilti without a
 *             reload. The screen's echo names the record (`bed.record`), and
 *             the bar must wear that record's own sleeve, name it by its **tag**
 *             (`@stores/bar::on_bar_of` + `named_in`, the hand's queue looked up
 *             by id — never the box's stored file name), carry the record's
 *             **album · artist** as its faint line, and claim no place — with the
 *             clock the echo's, and the red proof named "the sleeve has no src".
 *             The shell player's **ring** pose is asserted here too (the record
 *             playing in the viewer's dial: `data-played` advances between the
 *             clock's ticks). The corner door's pill is *not* this unit's road:
 *             it attaches, and nothing else (see `drive_cast`'s header).
 *   panel     **the bar's open panel** (run it alone: `--only panel`) — the
 *             player the bar grows into (`Bar.svelte`'s `{#if open && own &&
 *             queue_item}` body), the redesign's biggest new surface and the
 *             one the walk never opened. The album's ▶ starts this hand's own
 *             queue, the bar's head is pressed, and the unit proves the panel
 *             is up (its face, *What's on*, *After this*, the record that is
 *             on); that the face is **the designed box in the pose that size
 *             wears** (`docs/ui/rilti.md` §11.1: the strip 250×104 on the hand,
 *             the dial 319×319 at the desk, both from the record's own peaks);
 *             that both clocks are the designed size and `--text-main` or
 *             brighter (§11.4); that **nine records fit whole at the hand and
 *             the ninth is not cut**, and that the desk's queue is two columns
 *             of 435 beside the dial (§11.3); that a real press 60% of the way
 *             — across the strip, round the dial's band — moves the head, the
 *             clock and the **played ink** (“data-played”, the fraction the
 *             drawing is painted at) to 60% of the track; that an empty tail
 *             says *Then it ends — the album runs out.*; that **`＋ Play next`**
 *             puts a row in the tail (and the ✕ takes it back — the one new
 *             press); that `Home` + `ArrowRight` step the head by their own five
 *             seconds (clamped to the track's end); and — the rebuild's own
 *             claim — that **the ink advances between the clock's ticks** (two
 *             `data-played` reads 300 ms apart differ while `data-position` does
 *             not) and **stands still while paused**. Shoots the panel at rest
 *             and mid-seek in both schemes — the dark pass is
 *             `Emulation.setEmulatedMedia`'s `prefers-color-scheme: dark`,
 *             restored to the harness's reduced-motion set before the unit ends.
 *   picture   **a picture over a playing bed** (run it alone: `--only picture`) —
 *             the state `docs/ui/rilti.md` §12 was designed from, with no frame
 *             of it: two channels on one bar, and the owner's question is
 *             whether they read as one thing. The hand plays the album (the
 *             `panel` unit's road), a PNG drawn by ffmpeg lands through kurji's
 *             own upload door, and its record is cast **from the record's own
 *             Cast** through the picker card to a real screen — the `cast`
 *             unit's road, exactly. The card's row 2 then gives the screen the
 *             hand's queue as its bed (a person's press, and the reason the bed
 *             outlives this corpus' two-second tones). **The bar must name the
 *             song while the picture is one line and one act** (§12.15, B1–B7):
 *             the loud line, the clock and the place are the bed's, the sleeve
 *             is the picture's poster, the faint line is `a picture over the
 *             music`, the row's last press is the `✕` that takes it down, and
 *             the file name is nowhere. The unit's evidence is **the numbers
 *             §12.15 measured** — the bar's height (115.6 / 76.3), `.at`'s and
 *             `.what`'s widths (80.7/204.8 and 90.1/782.5), the faint line's
 *             slack (48.5 / 607.1) and the five acts — never the design's
 *             arithmetic. It shoots the bar in both schemes and with its head
 *             pressed (the panel is `own`-only, so what a press does there is
 *             the frame's own answer).
 *
 * **`--only <unit>`** runs one unit from a cold page (repeatable; a substring of
 * the unit's name). Today the selectable units are `cast`, `panel` and
 * `picture`; an unknown word is an error, never a silent full walk.
 *
 * **`--flow rilti-library` is the same drill over the box's own library** —
 * ten albums, each under the artist tag the shelf folded it into, with the
 * artist cards' counts from the shelf's own answer. That flow needs a box
 * already holding the owner's files, so it is updated to this IA and **unrun**
 * here: the shape it has is the shape `rilti-albums` proves, and a second pass
 * on the owner's box is owed.
 *
 * Every checkpoint also shoots `doc scrollWidth vs clientWidth` (no
 * horizontal overflow at either size). Failures are collected and thrown at
 * the end of the size's walk, so a red run still has its pictures and its
 * `measurements.json` (`measurements.evidence`, one entry per checkpoint per
 * size: the numbers a picture cannot carry).
 *
 * **What a seeded stack cannot show**, said once: real FLAC probe metadata
 * from a 24-bit hi-res library (the codec family and its duration are real
 * here, the bit depth and sample rate are a generated tone's), 46 files and
 * two albums at that scale (14 is the same shape, not the same size), and
 * cover art as a library really has it. One generated sleeve on one album is
 * enough to prove the picture end to end — the record's id, the app's
 * `cover_src`, a decoded square picture in the tile and in the bar — and its
 * absence on the other album proves the bare sleeve; what is not here is a *real*
 * sleeve (a JPEG at its own aspect, a different picture per track, an album
 * whose first file is the one without art) and a picture on every album.
 */
import { spawnSync } from "node:child_process"
import { mkdirSync, readFileSync, rmSync } from "node:fs"
import { join } from "node:path"
import { brotliDecompressSync } from "node:zlib"
import { open_page, wait_for } from "./cdp.mjs"
import { be_virtual } from "./pair.mjs"
import { json_at, upload } from "./seed.mjs"

/** The flows this module drives; `shoot.mjs` dispatches on the name. */
export const RILTI_FLOWS = ["rilti-albums", "rilti-library"]

/** The app's own route: the shell island's prefix (`island_prefix("rilti")`). */
const APP = "/app/rilti"

/** **Where a record is played on its own** — kurji's room, whose audio stage is
 *  the family player (`@comps/Player`'s strip) over the shell's one element.
 *  A sound started here has no queue behind it, which is the state the `stream`
 *  checkpoint is about. */
const KURJI = "/app/kurji"

/** The one program this walk generates its corpus with. Named, not searched
 *  for: a lane that silently found no ffmpeg would seed no tags, and the
 *  shelf would then prove `Unknown artist` twice. */
const FFMPEG = "/usr/bin/ffmpeg"

/**
 * The elements the checkpoints' numbers are about, by the app's own classes
 * (`web/apps/rilti/Index.svelte`). One list serves every checkpoint; an
 * absent selector is skipped, so the play-rail's `.why` is simply not
 * measured on the Albums tab and vice versa.
 */
export const RILTI_NAMED = [
	".rilti",
	".rilti header h1",
	".rilti header p",
	// the drill's way up: a new element in the corner band, held off the gear
	".rilti header .back",
	".rilti header .back svg",
	".rilti .tabs",
	".rilti .tabs .lens.active",
	// the shelf: a card's own sleeve, cover, name, artist, count (albums) and
	// why (Play); the artist's card has a `.by` count and no foot, the album's
	// has a foot and a ▶ on the sleeve
	".rilti .shelf",
	".rilti .shelf li",
	".rilti .shelf .sleeve",
	".rilti .shelf li .cover",
	".rilti .shelf li .cover img",
	".rilti .shelf li .cover .blank",
	".rilti .shelf li .cover .mark",
	".rilti .shelf li .play",
	".rilti .shelf li .pick",
	".rilti .shelf li .name",
	".rilti .shelf li .by",
	".rilti .shelf li .foot",
	".rilti .shelf li .count",
	".rilti .shelf li .why",
	".rilti .shelf li .keep",
	// the drill's track list: one row, its number (or meter), title and length
	".rilti .songs",
	".rilti .songs li",
	".rilti .songs li .song",
	".rilti .songs li .no",
	".rilti .songs li .no svg",
	".rilti .songs li .title",
	".rilti .songs li .time",
	// the now bar: what is on, the two numbers it says, and the three transports
	".now",
	".now .what strong",
	".now .at",
	".now .at .clock",
	".now .at .place",
	".now .acts",
	// …and the bar's own cover and hairline, which only a playing bar has
	// (`cover` reads them there; on every other checkpoint they are absent)
	".now .cover",
	".now .cover img",
	".now .cover .blank",
	".now .progress",
	// **the played ink is the wave's dash** (2026-12-03): the `<i>` hairline this
	// list used to name went with the bar's rewrite, so the hook is the strip's own
	// `data-played` on its scrub region — the same read the viewer's dial has.
	".now .progress [data-scrub][data-played]",
	// the playlists: one list, its head, and every track row
	".rilti .lists",
	".rilti .lists > li",
	".rilti .lists .head .name",
	".rilti .lists .tracks li",
	".rilti .lists .tracks li .title",
	".rilti .lists .tracks li .moves",
]

/**
 * The corpus: one artist, two albums, fourteen tracks.
 *
 * `Night Ferry` sorts before `Paper Sun`, so the shelf's own `(artist, album)`
 * order is the order written here — and the twenty-two-and-five counts are
 * different on purpose: two albums of the same size could be one album drawn
 * twice and the picture would still look right.
 */
export const ARTIST = "Mira Vane"

/** What the screen calls an artist tag that is blank — `browse.js`'s own name
 *  for the bucket. The walk needs the word for an artist row the tags did not
 *  name (the library's own corpus can have one); it is never a second fold. */
const artist_name = (artist) => artist || "Unknown artist"
export const ALBUMS = [
	{
		album: "Night Ferry",
		// The one album whose files wear the sleeve (`cover_of`). The picture and
		// the bare sleeve are two paths a library has, so the corpus carries one of
		// each and neither claim can be vacuous.
		art: true,
		tracks: [
			"Windward",
			"Slack Tide",
			"Bell Buoy",
			"Charthouse",
			"Salt Marsh",
			"Two Lanterns",
			"Harbour Light",
			"Grey Fathom",
			"Landfall",
		],
	},
	{
		album: "Paper Sun",
		tracks: ["Tin Roof", "Long Shadow", "Dry Well", "First Rain", "Dust"],
	},
]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** A wait whose failure says what the page was saying — a flow that did not
 *  reach its state is otherwise a bare "false" and a stack of frames. */
// ── the corpus: real FLACs, tagged by ffmpeg ────────────────────────────

/** The filename a track wears — the owner's shape (`01. Windward.flac`), the
 *  name kurji stamps on the record and the string the shelf orders by. */
const filename_of = (index, title) => `${String(index + 1).padStart(2, "0")}. ${title}.flac`

/**
 * **The one sleeve**, drawn by ffmpeg at seed time: 512×512, about two kB, a
 * night sky over a horizon, one lantern and three rules of type — a record
 * sleeve, which still reads at the size a card draws it (§12.17: a card's
 * sleeve is its `2.9em` leading slot). Deterministic on
 * purpose (no random, no committed binary — a corpus that is code can be read,
 * `shoot.mjs`'s header), so the picture this run asserts is the picture the
 * next run draws.
 *
 * It is written into the seed's own scratch dir beside the FLACs and landed
 * only *as* their picture: kurji keys a record by the hash of a file's content,
 * so a cover.png uploaded on its own would be a fifteenth record — an album
 * card of its own — rather than an album's art.
 */
function cover_of({ dir }) {
	const out = join(dir, "cover.png")
	const r = spawnSync(
		FFMPEG,
		[
			"-hide_banner",
			"-loglevel",
			"error",
			"-y",
			"-f",
			"lavfi",
			"-i",
			"color=c=0x0e1a24:s=512x512:d=1",
			"-vf",
			[
				"drawbox=x=0:y=0:w=512:h=300:color=0x24455a@1:t=fill",
				"drawbox=x=0:y=300:w=512:h=6:color=0xd9c9a3@1:t=fill",
				"drawbox=x=64:y=64:w=64:h=64:color=0xe8d7ae@1:t=fill",
				"drawbox=x=64:y=352:w=320:h=14:color=0xd9c9a3@1:t=fill",
				"drawbox=x=64:y=388:w=224:h=10:color=0x93a9b8@1:t=fill",
				"drawbox=x=64:y=412:w=288:h=10:color=0x93a9b8@1:t=fill",
				"drawbox=x=64:y=436:w=160:h=10:color=0x93a9b8@1:t=fill",
			].join(","),
			"-frames:v",
			"1",
			out,
		],
		{ encoding: "utf8" }
	)
	if (r.status !== 0)
		throw new Error(
			`ffmpeg drew no sleeve (status ${r.status}): ${(r.stderr ?? "").trim().slice(0, 300)}`
		)
	return out
}

/**
 * One tagged FLAC: two seconds of a quiet tone, 8 kHz mono, so a walk can let
 * the album play *out* without waiting minutes. The tags are the point — the
 * container carries `artist`, `album` and `title`, which is all kurji's probe
 * reads (`probe.rs`'s `track(name)`).
 *
 * `cover` is the sleeve, for the album that wears one, and it rides as a
 * second *stream* marked `attached_pic`: `probe.rs` calls a file
 * `has_cover: true` on exactly `codec_type == "video"` with a non-zero
 * `disposition.attached_pic`, which is the flac muxer's one
 * `METADATA_BLOCK_PICTURE` on the way out. Without the flag the picture is a
 * video stream like any other and the probe would read it as the file's own
 * picture track rather than its art.
 *
 * A dashed-over sine per track (a different frequency each) keeps every file's
 * bytes its own: kurji keys a record by the hash of its content
 * (`ends::media_post`, `id_for_hash`), and fourteen copies of one blob would
 * land as one record and draw one card. The sleeve is the same picture in
 * every file of its album, which is the realistic shape.
 */
function flac_of({ dir, index, title, album, freq, cover }) {
	const name = filename_of(index, title)
	const out = join(dir, name)
	const args = [
		"-hide_banner",
		"-loglevel",
		"error",
		"-y",
		"-f",
		"lavfi",
		"-i",
		`sine=frequency=${freq}:duration=2:sample_rate=8000`,
	]
	if (cover)
		args.push(
			"-i",
			cover,
			"-map",
			"0:a",
			"-map",
			"1:v",
			"-c:v",
			"copy",
			"-disposition:v",
			"attached_pic"
		)
	args.push(
		"-ac",
		"1",
		"-c:a",
		"flac",
		"-compression_level",
		"12",
		"-metadata",
		`artist=${ARTIST}`,
		"-metadata",
		`album=${album}`,
		"-metadata",
		`title=${title}`,
		out
	)
	const r = spawnSync(FFMPEG, args, { encoding: "utf8" })
	if (r.status !== 0)
		throw new Error(
			`ffmpeg wrote no FLAC for ${name} (status ${r.status}): ${(r.stderr ?? "").trim().slice(0, 300)}`
		)
	return { name, bytes: readFileSync(out) }
}

// ── the box's own listing door, from Node ───────────────────────────────

/**
 * **The one listing door, asked the way the app asks it.**
 *
 * The Albums tab reads the audio rows off kurji's socket (`web/apps/rilti/
 * shelf.js`: `views/{id}/paged`, `kind: "audio"`), and a walk that asserted
 * the shelf from rows it invented would prove nothing about the box. So this
 * is a socket client — Node 22's own `WebSocket`, the lane's cookie in the
 * upgrade, no dependency added — speaking the same two asks and parsing the
 * same JSON answers the app's `SocketDB` does (`{id, type, value}`, `value` a
 * JSON string).
 */
function socket(base, token, timeout = 15000) {
	const url = new URL(base)
	const where = `${url.protocol === "https:" ? "wss" : "ws"}://${url.host}/kurji/stream`
	const ws = new WebSocket(where, { headers: { cookie: `auth=${token}` } })
	ws.binaryType = "arraybuffer"
	const waiters = []
	let next_id = 1
	ws.onmessage = (ev) => {
		let text
		try {
			text =
				typeof ev.data === "string"
					? ev.data
					: brotliDecompressSync(Buffer.from(ev.data)).toString("utf8")
		} catch {
			return
		}
		let m
		try {
			m = JSON.parse(text)
		} catch {
			return
		}
		for (const w of [...waiters]) {
			if (!w.pred(m)) continue
			waiters.splice(waiters.indexOf(w), 1)
			clearTimeout(w.timer)
			w.resolve(m)
		}
	}
	const opened = new Promise((resolve, reject) => {
		ws.onopen = () => resolve()
		ws.onerror = () => reject(new Error(`kurji's socket refused the ask (${where})`))
	})
	return {
		async ask(resource, value) {
			await opened
			const id = next_id++
			const got = new Promise((resolve, reject) => {
				const timer = setTimeout(
					() => reject(new Error(`no answer for '${resource}' in ${timeout}ms`)),
					timeout
				)
				waiters.push({ pred: (m) => m.id === id, resolve, timer })
			})
			ws.send(JSON.stringify({ id, resource, ...(value === undefined ? {} : { value }) }))
			const r = await got
			if (r.type === "Err") throw new Error(`'${resource}': ${r.value}`)
			return typeof r.value === "string" ? JSON.parse(r.value) : r.value
		},
		close() {
			try {
				ws.close()
			} catch {
				/* already gone */
			}
		},
	}
}

/**
 * Every audio row the box lists, paged by cursor — `shelf.js`'s `rows_of`,
 * with `complete: false` still the honesty line it is on screen.
 */
export async function audio_rows(base, token) {
	const s = socket(base, token)
	try {
		const views = await s.ask("views")
		const home = (Array.isArray(views) ? views : []).find((v) => v.root)
		if (!home) throw new Error("the box answered no home view")
		const rows = []
		let cursor
		for (;;) {
			const query = { kind: "audio", limit: 100, ...(cursor ? { cursor } : {}) }
			const page = await s.ask(`views/${home.id}/paged`, JSON.stringify(query))
			if (page?.complete === false)
				throw new Error(`the listing stopped early: ${page.reason ?? "no reason given"}`)
			const data = Array.isArray(page?.data) ? page.data : []
			rows.push(...data)
			if (data.length < (page?.query?.limit ?? 100)) break
			cursor = { after: data[data.length - 1].id }
		}
		return rows
	} finally {
		s.close()
	}
}

/**
 * Land the two albums through kurji's real upload door, wait for the box's
 * own probe to read each file's tags **and its picture** (the sleeve on one
 * album, none on the other), and answer what the seed saw — the numbers
 * `shoot.mjs` keeps as `measurements.corpus`.
 *
 * Refuses the dev lane (`:8000`) by port: the owner's node holds his own
 * plays, playlists and history, and this walk writes four kinds of fact. A
 * seeded corpus is a corpus on a box this lane raised.
 */
export async function rilti_seed({ base, token, dir, log = console.log }) {
	const port = new URL(base).port
	if (port === "8000")
		throw new Error(
			`refusing to seed ${base}: :8000 is the owner's dev node, and this walk writes tracks, ` +
				`plays and playlists. Raise the lane's own stack (no --base) instead.`
		)
	rmSync(dir, { recursive: true, force: true })
	mkdirSync(dir, { recursive: true })

	const started = Date.now()
	// **The one sleeve**, drawn before the files that wear it: every file of the
	// art-bearing album carries this same picture, as an album's files do.
	const cover = cover_of({ dir })
	const landed = []
	let n = 0
	for (const album of ALBUMS) {
		for (const [index, title] of album.tracks.entries()) {
			const { name, bytes } = flac_of({
				dir,
				index,
				title,
				album: album.album,
				freq: 240 + 20 * n++,
				cover: album.art ? cover : null,
			})
			const media = await upload(base, token, name, bytes)
			landed.push({
				album: album.album,
				index,
				name,
				title,
				id: media.id,
				bytes: bytes.length,
				art: !!album.art,
			})
		}
	}
	const total = landed.reduce((s, l) => s + l.bytes, 0)
	log(
		`[rilti] ${landed.length} tagged FLACs (${Math.round(total / 1024)} kB, ffmpeg) landed ` +
			`through kurji's upload door — the sleeve on “${ALBUMS[0].album}”'s ` +
			`${ALBUMS[0].tracks.length} files only`
	)

	// **The tags are the file's, and the box is the one that read them.** The
	// shelf groups `meta.probe`; a record that landed but was not probed yet has
	// no album to join, so this waits for fourteen probes rather than for a
	// sleep long enough to feel safe. A tag that disagrees with what ffmpeg was
	// told is a failure here, not a confusing picture later — and so is the
	// picture: `has_cover` must be true for exactly the album's files that were
	// written with the sleeve, because the tiles' pictures and the bare sleeves are
	// read off this one fact.
	const ids = new Set(landed.map((l) => l.id))
	const want = new Map(landed.map((l) => [l.id, l]))
	const until = Date.now() + 120_000
	let probed = []
	for (;;) {
		const rows = (await audio_rows(base, token)).filter((r) => ids.has(r.id))
		probed = rows.filter((r) => {
			const p = r.meta?.probe
			const w = want.get(r.id)
			return (
				w &&
				p?.artist === ARTIST &&
				p?.album === w.album &&
				p?.title === w.title &&
				(p?.has_cover === true) === w.art
			)
		})
		if (probed.length === landed.length) break
		if (Date.now() > until) {
			const got = []
			for (const r of rows) got.push(`${r.name} → ${JSON.stringify(r.meta?.probe ?? null)}`)
			throw new Error(
				`the box probed ${probed.length} of ${landed.length} seeded FLACs in 120 s; ` +
					`it read: ${got.slice(0, 4).join("; ")}`
			)
		}
		await sleep(500)
	}
	log(
		`[rilti] the probe read every tag (${probed.length} records: artist “${ARTIST}”, ` +
			`albums ${ALBUMS.map((a) => `“${a.album}”×${a.tracks.length}`).join(", ")}, ` +
			`art on ${ALBUMS.filter((a) => a.art).map((a) => `“${a.album}”`).join(", ")}) in ` +
			`${Date.now() - started} ms`
	)

	// **What the box reported, record by record.** The walk's cover expectation
	// is the shelf's own rule — an album's `cover` is its first track *by
	// filename* that carries a picture (`slepau/rilti/src/shelf.rs`) — so the
	// seed answers `has_cover` per track and the walk computes the id, rather
	// than this file guessing an order the door owns.
	const carried = new Map(probed.map((r) => [r.id, r.meta?.probe?.has_cover === true]))

	// **Warm the one poster the walk asserts, before the browser opens.** kurji
	// pre-warms an audio record's `type=image/webp&max=500_2` at ingest
	// (`db/mod.rs`'s `INITIAL_VERSIONS`, the `"audio"` line) and answers "come
	// back" while a grid rung builds (`ends.rs` — a grid asks in the hundreds on
	// six connections). A tile's `<img loading="lazy">` on a spelled-out url has
	// no upgrade latch of its own (`Media.svelte` carries one for the gallery;
	// the shelf has none), so an ask that lands on a build is a picture that
	// never arrives. So the seed asks, with the lane's own cookie, and waits the
	// build out here instead of in front of the walk.
	const sleeve = landed.find((l) => l.art)?.id ?? null
	const warm = []
	if (sleeve) {
		const poster = `${base}/kurji/kurji/${sleeve}?type=image/webp&max=500_2`
		for (let tries = 0; tries < 12; tries++) {
			const r = await fetch(poster, { headers: { cookie: `auth=${token}` } })
			const type = (r.headers.get("content-type") ?? "").split(";")[0]
			const eta = Number(r.headers.get("x-upgrade-eta") ?? 0)
			await r.arrayBuffer().catch(() => {})
			warm.push(`${r.status} ${type}${eta ? ` (eta ${eta}s)` : ""}`)
			if (type.startsWith("image/")) break
			await sleep(eta > 0 ? Math.min(eta, 5) * 1000 : 1000)
		}
		log(`[rilti] the album's poster: ${warm.join(" → ")}`)
	}

	return {
		artist: ARTIST,
		bytes: total,
		probed: probed.length,
		waited_ms: Date.now() - started,
		cover_bytes: readFileSync(cover).length,
		cover_warm: warm,
		albums: ALBUMS.map((a) => ({
			title: a.album,
			art: !!a.art,
			tracks: a.tracks.map((title, index) => {
				const l = landed.find((x) => x.album === a.album && x.index === index)
				return { index, name: l.name, title, id: l.id, has_cover: carried.get(l.id) === true }
			}),
		})),
	}
}

/**
 * **The box's own library, read before the browser opens** — the `rilti-library`
 * flow's ground, and its whole point: nothing is seeded and nothing is
 * generated. Kurji's one listing door answers the audio rows already in the
 * box, `POST /rilti/shelf` groups them, and the walk holds the screen to that
 * answer. The only corpus this flow needs is the one the owner imported.
 *
 * The covers are pre-warmed here for the same reason the seeded seed warms its
 * sleeve: a tile's lazy `<img>` on a spelled-out url has no upgrade latch, and
 * a grid build would be a picture that never arrives. Ten albums is ten asks.
 */
export async function rilti_library({ base, token, log = console.log }) {
	const rows = await audio_rows(base, token)
	const shelf = await json_at(base, token, "/rilti/shelf", { method: "POST", body: rows })
	const tagged = rows.filter((r) => r.meta?.probe?.album != null)
	log(
		`[rilti] the box's own library: ${rows.length} audio rows, ${tagged.length} with an ` +
			`album tag, folded into ${shelf.length} albums`
	)
	const covers = []
	for (const album of shelf) {
		if (!album.cover) {
			covers.push({ album: album.title, cover: null, status: 0, type: "", bytes: 0 })
			continue
		}
		const url = `${base}/kurji/kurji/${album.cover}?type=image/webp&max=500_2`
		let last = { album: album.title, cover: album.cover, status: 0, type: "", bytes: 0 }
		for (let tries = 0; tries < 12; tries++) {
			const r = await fetch(url, { headers: { cookie: `auth=${token}` } })
			const type = (r.headers.get("content-type") ?? "").split(";")[0]
			const eta = Number(r.headers.get("x-upgrade-eta") ?? 0)
			const bytes = (await r.arrayBuffer().catch(() => new ArrayBuffer(0))).byteLength
			last = { album: album.title, cover: album.cover, status: r.status, type, bytes }
			if (type.startsWith("image/")) break
			await sleep(eta > 0 ? Math.min(eta, 5) * 1000 : 1000)
		}
		covers.push(last)
		log(`[rilti] “${album.title}”'s sleeve: ${last.status} ${last.type} ${last.bytes} B`)
	}
	return { rows, shelf, covers }
}

// ── the app's own shapes, as expressions ────────────────────────────────

/** One tab, by the word it wears. **The word, not the button's whole text**
 *  (`docs/ui/rilti.md` §12.16): the rilti places row draws the count inside the
 *  press, so a lens's `textContent` is “Artists8” and a text match would find no
 *  place at all. */
const lens = (name) =>
	`[...document.querySelectorAll(".rilti .tabs .lens")].find((t) => ((t.querySelector(".word")?.textContent) || "").trim() === ${JSON.stringify(name)})`

/** One album card, by its album tag. */
const card_of = (title) =>
	`[...document.querySelectorAll(".rilti .shelf li")].find((li) => (li.querySelector(".name")?.textContent || "").trim() === ${JSON.stringify(title)})`

/** One playlist, by its name — the fold answers newest first, so the first
 *  row with the name is the newest list of that name. */
const list_of = (name) =>
	`[...document.querySelectorAll(".rilti .lists > li")].find((li) => (li.querySelector(".head .name")?.textContent || "").trim() === ${JSON.stringify(name)})`

/** The now bar's transport, by the label it gives a screen reader. */
const act = (label) =>
	`document.querySelector('.now .acts button[aria-label=${JSON.stringify(label)}]')`

/** The record a body's url names (`/kurji/kurji/<id>`, with or without a query)
 *  — the element's own word for what it is holding, and the thing the bar's
 *  `data-track` has to agree with. */
const record_of = (src) => /\/kurji\/kurji\/([^?/]+)/.exec(String(src ?? ""))?.[1] ?? null

/** `m:ss` of a whole number of seconds — the shape a player's clock is in
 *  (`@utils/media::played_pretty`, and `duration_pretty` for a bare length).
 *  Used to hold the words to the hooks. */
const mss = (n) => {
	const t = Math.max(0, Math.round(Number(n) || 0))
	return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, "0")}`
}

/**
 * **A crossing, driven through the shell's own seam** (`apps/talebox/shell.js`:
 * `watch_history` wraps `pushState`, and every URL move under `/app` swaps the
 * island behind the shell's cover). A `page.goto` would reload the world — and
 * take the shell's one `<video>`, and the queue that lives beside it, down with
 * it. A history move is what a person's tap on another gear really is, without
 * driving the machine's whole flight to say it.
 */
const cross_to = (path) => `history.pushState({}, "", ${JSON.stringify(path)})`

/**
 * Everything the bar and the shell's one element say, in one ask: the store's
 * `playing` (the app draws it), the queue's own numbers (the app's hooks) and
 * the element's clock (the store's element, `[data-sound]` — a `<video>` in
 * the roost, `sound.js`'s `roost()`).
 */
const QUEUE = `(() => {
	const now = document.querySelector(".now")
	const el = document.querySelector("[data-sound]")
	return {
		now: !!now,
		playing: now ? now.dataset.playing : null,
		track: now ? now.dataset.track : null,
		index: now ? Number(now.dataset.index) : null,
		tracks: now ? Number(now.dataset.tracks) : null,
		album: now ? now.dataset.album : null,
		title: now ? (now.querySelector(".what strong")?.textContent || "").trim() : null,
		clock: now ? (now.querySelector(".at .clock")?.textContent || "").trim() : null,
		place: now ? (now.querySelector(".at .place")?.textContent || "").trim() : null,
		position: now ? Number(now.dataset.position) : null,
		duration: now ? Number(now.dataset.duration) : null,
		element: el && {
			src: el.currentSrc || el.getAttribute("src") || "",
			paused: el.paused,
			time: el.currentTime,
			duration: el.duration,
			ready: el.readyState,
			error: el.error ? el.error.code : null,
		},
	}
})()`

/** The album cards as drawn: name, artist, the count it says, whether it drew
 *  a picture or the bare sleeve, whether it is the queue's (the meter and
 *  `li.on`), and the album level's own two controls (the sleeve's ▶ and the
 *  foot's ＋ playlist). One expression serves every level: an artist card has
 *  no `.play`, no `.foot` and no `.count`, and `play`/`foot` being false is
 *  exactly how the walk proves the root is not the album shelf. */
const CARDS = `[...document.querySelectorAll(".rilti .shelf li")].map((li) => ({
	name: (li.querySelector(".name")?.textContent || "").trim(),
	by: (li.querySelector(".by")?.textContent || "").trim(),
	count: (li.querySelector(".count")?.textContent || "").trim(),
	why: (li.querySelector(".why")?.textContent || "").trim(),
	picture: !!li.querySelector(".cover img"),
	blank: !!li.querySelector(".cover .blank"),
	mark: !!li.querySelector(".cover .mark"),
	on: li.classList.contains("on"),
	play: !!li.querySelector(".play"),
	play_label: li.querySelector(".play")?.getAttribute("aria-label") ?? null,
	foot: !!li.querySelector(".foot"),
	keep: !!li.querySelector(".keep"),
}))`

/**
 * **Where the drill is standing, and the words of the level it is standing in**:
 * `main[data-level]` (the tab's own name on Play/Playlists, `artists` /
 * `albums` / `tracks` on the drill), the heading block's h1 and lede, the back
 * chip (its word — the level it goes up to — and the box it occupies, which the
 * notch checkpoint holds clear of the gear), and the tab strip in order with
 * the one that is lit. A picture cannot carry a level name; this is that.
 */
const HEAD = `(() => {
	const main = document.querySelector(".rilti")
	const box = (el) => {
		if (!el) return null
		const r = el.getBoundingClientRect()
		return { x: r.x, y: r.y, w: r.width, h: r.height, left: r.left, right: r.right, top: r.top, bottom: r.bottom }
	}
	const text = (el) => (el?.textContent || "").trim().replace(/\\s+/g, " ")
	const back = main?.querySelector("header .back")
	return {
		level: main?.dataset.level ?? null,
		h1: text(main?.querySelector("header h1")),
		lede: text(main?.querySelector("header p")),
		back: back ? { text: text(back), box: box(back) } : null,
		tabs: [...(main?.querySelectorAll(".tabs .lens") ?? [])].map((t) => text(t.querySelector(".word"))),
		active: text(main?.querySelector(".tabs .lens.active .word")),
	}
})()`

/**
 * **The album's track list, as drawn**: the album's own key on the `<ol>`
 * (`data-album`), and one row per track — its record id, whether it is the
 * queue's (`li.on`), its number *or* the meter that stands in its place, its
 * title and its `m:ss`. The time is the shelf's own `duration` read through
 * `duration_pretty`, so an empty string is a track the probe never measured.
 */
const SONGS = `(() => {
	const ol = document.querySelector(".rilti .songs")
	if (!ol) return null
	return {
		album: ol.dataset.album ?? null,
		rows: [...ol.querySelectorAll(":scope > li")].map((li) => ({
			id: li.dataset.id ?? null,
			on: li.classList.contains("on"),
			no: (li.querySelector(".no")?.textContent || "").trim(),
			no_svg: !!li.querySelector(".no svg"),
			title: (li.querySelector(".title")?.textContent || "").trim(),
			time: (li.querySelector(".time")?.textContent || "").trim(),
		})),
	}
})()`

/** A list's track titles, in the order its page draws them (C11: the records
 *  are the page's, in the album page's own `ol.songs` grammar). */
const LIST_TRACKS = () => `(() => {
	return [...document.querySelectorAll(".rilti .songs > li .title")].map((t) => (t.textContent || "").trim())
})()`

/**
 * **One album card's own cover, as drawn**: the box the cover stands in, the
 * box the picture paints, and what the element says about itself — the app's
 * markup (`Index.svelte`: `li > .open > span.cover > img`, or the `span.blank`
 * in its place). Boxes, because boxes are the numbers a picture cannot carry.
 */
const TILE = (title) => `(() => {
	const li = ${card_of(title)}
	const cover = li?.querySelector(".open .cover")
	const im = cover?.querySelector("img")
	const box = (el) => { const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height } }
	return {
		album: ${JSON.stringify(title)},
		card: li ? box(li) : null,
		cover: cover ? box(cover) : null,
		picture: !!im,
		blank: !!cover?.querySelector(".blank"),
		img: im && {
			src: im.getAttribute("src"),
			currentSrc: im.currentSrc,
			complete: im.complete,
			naturalW: im.naturalWidth,
			naturalH: im.naturalHeight,
			box: box(im),
		},
	}
})()`

/**
 * **The now bar while a track plays**: its own cover (the same pair of shapes),
 * its transports by the names they give a screen reader, the two numbers it
 * says (the track's clock and the album's place), and the hairline's own fill.
 * The bar's `data-*` hooks are the queue's numbers and the element's clock, so
 * what it *says* can be held to them.
 */
const NOW = `(() => {
	const now = document.querySelector(".now")
	if (!now) return null
	const cover = now.querySelector(".cover")
	const im = cover?.querySelector("img")
	const progress = now.querySelector(".progress")
	const scrub = progress?.querySelector("[data-scrub][data-played]")
	const played = scrub?.dataset.played != null ? Number(scrub.dataset.played) : null
	const box = (el) => { const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height } }
	const el = document.querySelector("[data-sound]")
	return {
		playing: now.dataset.playing,
		track: now.dataset.track,
		index: Number(now.dataset.index),
		tracks: Number(now.dataset.tracks),
		title: (now.querySelector(".what strong")?.textContent || "").trim(),
		// Two numbers, and they are not the same one (Index.svelte): the
		// track's own clock, the album's place.
		clock: (now.querySelector(".at .clock")?.textContent || "").trim(),
		place: (now.querySelector(".at .place")?.textContent || "").trim(),
		hooks: {
			position: Number(now.dataset.position),
			duration: Number(now.dataset.duration),
			place: now.dataset.place,
		},
		acts: [...now.querySelectorAll(".acts button")].map((b) => b.getAttribute("aria-label")),
		picture: !!im,
		blank: !!cover?.querySelector(".blank"),
		coverBox: cover ? box(cover) : null,
		img: im && {
			currentSrc: im.currentSrc,
			complete: im.complete,
			naturalW: im.naturalWidth,
			naturalH: im.naturalHeight,
			box: box(im),
		},
		progress: progress && {
			box: box(progress),
			scrubs: progress.querySelectorAll("[data-scrub][data-played]").length,
			played,
		},
		// the strip's own box, and the screen it is standing on: a player's place
		// is the bottom edge, and that is a claim about boxes
		bar: box(now),
		viewport: { w: innerWidth, h: innerHeight },
		element: el && { time: el.currentTime, duration: el.duration },
	}
})()`
// ── the assertion, and the red proof that keeps it honest ───────────────

/**
 * **The cover assertion** — the one function the `cover` checkpoint runs on
 * every album's tile, and the one its red proof runs on the tile that has no
 * picture.
 *
 * A tile's picture is honest when it is the *album's*: the app's `cover_src` of
 * the record the shelf named (`/kurji/kurji/<cover id>` at the gallery's poster
 * rung, `POSTER_Q` — `web/common/utils/media.js`), decoded (`complete`, a real
 * `naturalWidth`), **square** (a sleeve is, and squareness is what separates
 * the cover's own aspect from the 500×200 waveform kurji draws for an art-less
 * file), painted into a box with room for it, and served 200 as an image.
 * Anything short of that is not a picture of this album, whatever the `<img>`
 * claims.
 *
 * `want` is `{ cover }` — the record id the shelf's answer gave for the album,
 * `null` for the album whose files carry none. `tile` is `TILE`'s answer with
 * `response` added: the browser's own arrival for that url (`page.responses`'s
 * row — the request log keeps the ask, and a picture's body is the picture).
 */
function cover_landed(tile, want) {
	if (!tile) throw new Error("no tile to read — the album's card is not on screen")
	if (!tile.picture)
		throw new Error(
			`“${tile.album}” draws no picture: its .cover holds ${tile.blank ? "the bare sleeve (the record mark)" : "nothing"}`
		)
	const cover = want?.cover ?? null
	if (!cover) throw new Error(`“${tile.album}” has no cover id to hold its picture to`)
	const im = tile.img
	const url = im.currentSrc ?? ""
	if (!url.includes(`/kurji/kurji/${cover}`))
		throw new Error(
			`“${tile.album}”'s picture is not the album's cover record: “${url}”, the shelf's cover is ${cover}`
		)
	if (!url.includes("type=image/webp") || !url.includes("max=500_2"))
		throw new Error(`“${tile.album}”'s picture is not asked at the poster rung: “${url}”`)
	if (!im.complete)
		throw new Error(`“${tile.album}”'s picture has not landed: complete false (“${url}”)`)
	if (!(im.naturalW > 0 && im.naturalH > 0))
		throw new Error(`“${tile.album}”'s picture decoded to nothing: ${im.naturalW}×${im.naturalH}`)
	if (im.naturalW !== im.naturalH)
		throw new Error(
			`“${tile.album}”'s picture is not a square sleeve: ${im.naturalW}×${im.naturalH}`
		)
	if (!tile.cover || !(tile.cover.w > 0 && tile.cover.h > 0))
		throw new Error(`“${tile.album}”'s .cover has no room: ${JSON.stringify(tile.cover)}`)
	if (!(im.box?.w > 0 && im.box?.h > 0))
		throw new Error(`“${tile.album}”'s picture is painted into nothing: ${JSON.stringify(im.box)}`)
	const landed = tile.response
	if (!landed) throw new Error(`no arrival in the browser's log for “${url}”`)
	if (landed.status !== 200) throw new Error(`the box answered ${landed.status} for “${url}”`)
	const type = landed.contentType ?? landed.mimeType ?? ""
	if (!/^image\//.test(type))
		throw new Error(`the box answered “${type || "no type"}” for “${url}”, not an image`)
	return {
		where: tile.album,
		cover,
		src: url,
		natural: { w: im.naturalW, h: im.naturalH },
		frame: tile.cover,
		painted: im.box,
		aspect: im.box.h > 0 ? im.box.w / im.box.h : null,
		response: { status: landed.status, contentType: type, fromDiskCache: !!landed.fromDiskCache },
	}
}

/** **The red proof.** The same `cover_landed` the art-bearing tile just passed,
 *  run on the album that has no picture — where it must **throw**, or every
 *  cover claim in this file is vacuous. A run where it does not fails here by
 *  name (`zoom.mjs`'s `red_proof` is the same idea over the zoom's assertion). */
function red_proof(tile, want) {
	let threw = null
	try {
		cover_landed(tile, want)
	} catch (e) {
		threw = e
	}
	if (!threw)
		throw new Error(
			"the red proof did not throw: the blank tile passes the cover assertion, " +
				"so every cover claim here is vacuous"
		)
	return threw.message
}

/**
 * **The bar on a record played on its own** — the `stream` checkpoint's read:
 * the item the bar names (`data-track`), the queue's numbers it *does not*
 * have (`data-index`/`data-tracks`/`data-album`/`data-place`), the words it
 * says, its transports (label and whether they are dead), its sleeve and its
 * own box — beside the shell's one element, which is what the transport
 * presses are judged against.
 */
const STREAM = `(() => {
	const now = document.querySelector(".now")
	if (!now) return null
	const cover = now.querySelector(".cover")
	const im = cover?.querySelector("img")
	const progress = now.querySelector(".progress")
	const scrub = progress?.querySelector("[data-scrub][data-played]")
	const played = scrub?.dataset.played != null ? Number(scrub.dataset.played) : null
	const el = document.querySelector("[data-sound]")
	const box = (e) => { const r = e.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height } }
	return {
		track: now.dataset.track,
		index: Number(now.dataset.index),
		tracks: Number(now.dataset.tracks),
		album: now.dataset.album,
		place: now.dataset.place,
		playing: now.dataset.playing,
		position: Number(now.dataset.position),
		duration: Number(now.dataset.duration),
		title: (now.querySelector(".what strong")?.textContent || "").trim(),
		line: (now.querySelector(".what span")?.textContent || "").trim(),
		clock: (now.querySelector(".at .clock")?.textContent || "").trim(),
		place_text: (now.querySelector(".at .place")?.textContent || "").trim(),
		acts: [...now.querySelectorAll(".acts button")].map((b) => ({
			label: b.getAttribute("aria-label"),
			dead: !!b.disabled,
		})),
		picture: !!im,
		blank: !!cover?.querySelector(".blank"),
		cover: cover ? box(cover) : null,
		img: im && {
			src: im.getAttribute("src"),
			currentSrc: im.currentSrc,
			complete: im.complete,
			naturalW: im.naturalWidth,
			naturalH: im.naturalHeight,
			box: box(im),
		},
		progress: progress && {
			box: box(progress),
			played,
		},
		bar: box(now),
		viewport: { w: innerWidth, h: innerHeight },
		element: el && {
			src: el.currentSrc || el.getAttribute("src") || "",
			paused: el.paused,
			time: el.currentTime,
			duration: el.duration,
		},
	}
})()`

/**
 * **The streamed bar's sleeve** — the claim the owner's report is about: a
 * record played on its own wears *its own* picture, asked at the gallery's
 * poster rung (`POSTER_Q`: the file's cover, or the waveform kurji drew for a
 * sound with none), decoded and painted into the bar's sleeve — never the bare
 * disc a queue-only cover leaves beside the name.
 *
 * `want` is `{id, title}`: the record the walk started in kurji's own player.
 * The failure says what the page drew, in the bar's own words — *"the sleeve
 * has no src"* is exactly what a person sees.
 */
function stream_sleeve(bar, want) {
	const where = want.where || `“${want.title}”, played on its own`
	if (!bar) throw new Error(`no bar at all — ${where} draws nothing at the island's bottom`)
	if (!bar.picture)
		throw new Error(
			`the sleeve has no src: ${where} draws ` +
				`${bar.blank ? "the bare sleeve (the record mark)" : "nothing"} in .now .cover, ` +
				`and the bar names “${bar.title}” (data-track “${bar.track}”)`
		)
	const url = bar.img?.currentSrc || bar.img?.src || ""
	if (!url.includes(`/kurji/kurji/${want.id}`))
		throw new Error(`the sleeve is not the streamed record's: “${url}”, the record is ${want.id}`)
	if (!url.includes("type=image/webp") || !url.includes("max=500_2"))
		throw new Error(`the sleeve is not asked at the poster rung: “${url}”`)
	if (!bar.img.complete || !(bar.img.naturalW > 0 && bar.img.naturalH > 0))
		throw new Error(
			`the sleeve decoded to nothing: ${bar.img.naturalW}×${bar.img.naturalH} (“${url}”)`
		)
	if (!(bar.cover?.w > 0 && bar.cover?.h > 0))
		throw new Error(`the bar's .cover has no room: ${JSON.stringify(bar.cover)}`)
	if (!(bar.img.box?.w > 0 && bar.img.box?.h > 0))
		throw new Error(`the sleeve is painted into nothing: ${JSON.stringify(bar.img.box)}`)
	const landed = bar.response
	if (!landed) throw new Error(`no arrival in the browser's log for “${url}”`)
	if (landed.status !== 200) throw new Error(`the box answered ${landed.status} for “${url}”`)
	const type = landed.contentType ?? landed.mimeType ?? ""
	if (!/^image\//.test(type))
		throw new Error(`the box answered “${type || "no type"}” for “${url}”, not an image`)
	return {
		where,
		record: want.id,
		src: url,
		natural: { w: bar.img.naturalW, h: bar.img.naturalH },
		frame: bar.cover,
		painted: bar.img.box,
		response: { status: landed.status, contentType: type, fromDiskCache: !!landed.fromDiskCache },
	}
}

// ── the notch discipline, as a rule to hold the screen to ───────────────

/**
 * **What the machine's parked pose covers, and the boxes that must not enter
 * it.** The shell writes three custom properties on the document element
 * (`Machine.svelte`'s `notch()`): the serration's height along the whole top
 * edge, and the corner the gear owns by decree as `--gear-notch-w/h` — how far
 * it stands off its own border (`docs/ui/chrome.md`, "Overlap: the notch
 * discipline"). The corner is the island's (`body[data-gear-corner]`), so the
 * same three numbers mean the left edge or the right.
 *
 * Read as boxes, never as arithmetic on the app's part: the claim this walk
 * makes is the one a person makes with a thumb over the corner — the heading
 * and the line under it start past it.
 */
const NOTCH = `(() => {
	const root = getComputedStyle(document.documentElement)
	const px = (n) => Number.parseFloat(n) || 0
	const box = (el) => {
		if (!el) return null
		const r = el.getBoundingClientRect()
		return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, w: r.width, h: r.height }
	}
	return {
		corner: {
			w: px(root.getPropertyValue("--gear-notch-w")),
			h: px(root.getPropertyValue("--gear-notch-h")),
			serration: px(root.getPropertyValue("--serration-h")),
			right: document.body.dataset.gearCorner === "right",
			viewport_w: innerWidth,
		},
		h1: box(document.querySelector(".rilti header h1")),
		p: box(document.querySelector(".rilti header p")),
		// **the drill's new element in this band**: the chip above the heading.
		// It sits inside the notch-clear block, and this is the walk holding it
		// to the same corner rule the h1 and the lede are held to.
		back: document.querySelector(".rilti header .back")
			? box(document.querySelector(".rilti header .back"))
			: null,
		tabs: box(document.querySelector(".rilti .tabs")),
	}
})()`

/** The rect the corner owns: from the top edge down `--gear-notch-h`, and in
 *  from whichever side the gear sits, `--gear-notch-w` wide. */
const corner_rect = (corner) => {
	const left = corner.right ? corner.viewport_w - corner.w : 0
	return { left, right: left + corner.w, top: 0, bottom: corner.h }
}

const overlaps = (a, b) =>
	a.left < b.right - 0.5 &&
	a.right > b.left + 0.5 &&
	a.top < b.bottom - 0.5 &&
	a.bottom > b.top + 0.5

/** The one assertion a box is held to: it keeps out of the reserved corner. */
const clears_corner = (corner, box) => !!box && !overlaps(box, corner_rect(corner))

/** **The red proof.** The same `clears_corner` the headings run, against a box
 *  standing in the gear's own corner — where it must fail. A run where it does
 *  not is a run whose every notch line is vacuous, and it fails by name. */
function notch_red_proof(corner) {
	const r = corner_rect(corner)
	if (!(r.right - r.left > 2 && r.bottom > 2))
		throw new Error(
			`the machine declared no corner to lay out around (${JSON.stringify(corner)}), ` +
				`so nothing here can be judged`
		)
	const inside = { left: r.left + 1, right: r.left + 2, top: 1, bottom: 2 }
	if (clears_corner(corner, inside))
		throw new Error(
			"the red proof did not throw: a box standing in the gear's own corner passes the " +
				"clearance test, so every notch claim here is vacuous"
		)
	return `a box at (${inside.left}, 1)–(${inside.right}, 2) is inside the corner ${JSON.stringify(r)}`
}

// ── the walk ────────────────────────────────────────────────────────────

/**
 * **A card's words, inside the card's own box** — the real library's album
 * titles are longer than the seed's (“A Star Is Born Soundtrack”, “Dawn Of
 * Chromatica”), so the shelf's ellipsis is a real path here and a card that
 * spilled its column would be a real fault. The `.name`/`.by`/`.count` are
 * `white-space: nowrap` with `text-overflow: ellipsis` (`Index.svelte`), so an
 * ellipsized line is `scrollWidth > clientWidth` — recorded, not failed: it is
 * the design. What is a failure is a card outside the shelf it lives in.
 */
const CARD_CLIP = `[...document.querySelectorAll(".rilti .shelf li")].map((li) => {
	const box = (el) => { const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height } }
	const words = (sel) => {
		const el = li.querySelector(sel)
		return el ? { text: (el.textContent || "").trim(), w: el.clientWidth, sw: el.scrollWidth, ellipsized: el.scrollWidth > el.clientWidth + 1 } : null
	}
	return {
		name: words(".name"),
		by: words(".by"),
		count: words(".count"),
		card: box(li),
		cover: box(li.querySelector(".cover")),
		shelf: box(li.parentElement),
	}
})`

/**
 * **What is painted at one point of the bar's own corner** — the question a
 * picture raised and only the DOM can answer.
 *
 * `elementsFromPoint` names the topmost boxes in the hand's own order, but a
 * decorative box with `pointer-events: none` is not in that list at all, so the
 * sweep below also lists every element whose own box covers the point: the two
 * together mean a shape cannot hide behind its own CSS. Each row is the tag,
 * id, class and box, the paint computed on it (background, radius, shadow,
 * opacity, position, z, pointer-events) and its `data-*`; the chain is there so
 * a culprit is named by the component that draws it, not by its colour.
 */
const HIT = (x, y) => `(() => {
	const box = (r) => ({ x: +r.x.toFixed(1), y: +r.y.toFixed(1), w: +r.width.toFixed(1), h: +r.height.toFixed(1) })
	const said = (el) => {
		const cs = getComputedStyle(el)
		const data = {}
		for (const a of el.attributes) if (a.name.startsWith("data-")) data[a.name] = a.value
		return {
			tag: el.tagName.toLowerCase(),
			id: el.id || null,
			class: el.getAttribute("class") || null,
			box: box(el.getBoundingClientRect()),
			background: cs.background,
			background_color: cs.backgroundColor,
			radius: cs.borderRadius,
			shadow: cs.boxShadow === "none" ? null : cs.boxShadow,
			opacity: cs.opacity,
			position: cs.position,
			z: cs.zIndex,
			pointer: cs.pointerEvents,
			data,
		}
	}
	const chain = (el) => {
		const up = []
		for (let e = el; e; e = e.parentElement) {
			up.push(e.tagName.toLowerCase() + (e.id ? "#" + e.id : "") +
				(e.getAttribute("class") ? "." + e.getAttribute("class").trim().split(/\\s+/).join(".") : ""))
			if (e.id === "island" || e === document.body) break
		}
		return up
	}
	const hits = document.elementsFromPoint(${x}, ${y})
	const covers = []
	for (const el of document.querySelectorAll("body *")) {
		const r = el.getBoundingClientRect()
		if (!(r.width > 0 && r.height > 0) || r.x > ${x} || r.x + r.width < ${x} || r.y > ${y} || r.y + r.height < ${y}) continue
		const cs = getComputedStyle(el)
		if (cs.visibility === "hidden" || cs.display === "none" || cs.opacity === "0") continue
		covers.push(said(el))
	}
	return { at: [${x}, ${y}], hits: hits.map(said), chains: hits.map(chain), covers }
})()`

/**
 * **The bar's words against the queue's place** — the phone bar's own crowding,
 * measured instead of eyeballed.
 *
 * `.what` is the elastic column (the title, the album · artist line) and `.at`
 * is `1 / 5`, a fixed word to its right. A narrow player has one honest way to
 * keep both: the column gives way, its own ellipsis says so, and the number is
 * never painted over. A line that runs *under* the number is clip, not
 * truncation — so this reads each line's `clientWidth` against its
 * `scrollWidth` (an ellipsized line is wider than its box), the computed
 * `text-overflow` that makes the cut a word, and the boxes' own edges for the
 * gap.
 */
const BAR_FIT = `(() => {
	const now = document.querySelector(".now")
	if (!now) return null
	const box = (el) => { const r = el.getBoundingClientRect(); return { x: +r.x.toFixed(1), y: +r.y.toFixed(1), w: +r.width.toFixed(1), h: +r.height.toFixed(1), right: +(r.x + r.width).toFixed(1) } }
	const line = (el) => el && {
		text: (el.textContent || "").trim(),
		box: box(el),
		clientW: el.clientWidth,
		scrollW: el.scrollWidth,
		ellipsized: el.scrollWidth > el.clientWidth + 1,
		overflow: getComputedStyle(el).overflowX,
		textOverflow: getComputedStyle(el).textOverflow,
	}
	const what = now.querySelector(".what")
	const at = now.querySelector(".at")
	const atBox = at ? box(at) : null
	const sub = line(what?.querySelector("span"))
	// **Nothing of the shell's floats over this bar any more** (docs/vidni.md
	// §7.13): the cast disc that used to stand fixed in the bottom-right is
	// deleted, and the cast card lives in the machine's own corner. The walk reads
	// the old selector so this checkpoint can say *the disc is gone* rather than
	// quietly stop looking.
	const cast = document.querySelector(".cast .act")
	return {
		what: what ? box(what) : null,
		strong: line(what?.querySelector("strong")),
		sub,
		at: { text: (at?.textContent || "").trim(), box: atBox },
		acts: [...now.querySelectorAll(".acts button")].map(box),
		cast: cast ? { box: box(cast) } : null,
		gap: atBox && sub ? +(atBox.x - sub.box.right).toFixed(1) : null,
	}
})()`

/**
 * **The bar's one layout claim, as one test both walks run**: each of the
 * column's two lines ends at or before the number's own left edge (so there is
 * a gap and it is the number's, not the text's), and a line that is cut says so
 * with its own ellipsis rather than painting on under the number.
 */
function bar_fit_holds(fit) {
	if (!fit?.sub?.box || !fit?.strong?.box || !fit?.at?.box) return false
	if (!(fit.gap > 0)) return false
	if (!(fit.sub.box.right <= fit.at.box.x && fit.strong.box.right <= fit.at.box.x)) return false
	for (const l of [fit.strong, fit.sub])
		if (l.ellipsized && !(l.textOverflow === "ellipsis" && l.overflow !== "visible")) return false
	return true
}

/**
 * **The hand's act is gone, and the bar has its corner back** (`docs/vidni.md`
 * §7.13). A hand with a sound held used to draw the cast disc fixed 1.2rem from
 * the bottom-right, over the bar's own right end — the merged library run's
 * pale blob, and the owner's *"can't possibly have this screencast button on
 * the bottom right all the time"*. The disc is deleted (a page owns its press;
 * the card lives in the machine's corner), so the claim is now the absence: no
 * `.cast .act` stands over the bar at all.
 *
 * A pose with no act (a screen) is honestly vacuous here too.
 */
function cast_holds(fit) {
	return !fit?.cast
}

/**
 * **The bar's own layout, asked once for both walks** — the `playing`
 * checkpoint's assertions, the red proof that keeps them honest, and the
 * numbers they keep as evidence. `size` is the checkpoint's (the incident's two
 * points are the phone's and the desk's); `add` is the walk's own collector.
 *
 * The red proof is the seed's problem: its album line is short enough to fit,
 * so the ellipsis path would be vacuous there. A line longer than either column
 * is written into the bar, measured, and put back — the column must cut it with
 * its own ellipsis and still keep the number out. The assertion's teeth are
 * then checked on a copy of that measurement with the number moved onto the
 * line (the notch red proof's move: a box where it must fail).
 */
async function bar_holds(page, size, add) {
	const fit = await page.eval(BAR_FIT)
	add(
		"playing: the bar's words give way before the queue's place",
		bar_fit_holds(fit),
		`the album line is ${JSON.stringify(fit?.sub)} and the number ${JSON.stringify(fit?.at)}`
	)
	add(
		"playing: nothing of the shell's floats over the bar",
		cast_holds(fit),
		`the deleted cast disc ${fit?.cast ? `is still there at ${JSON.stringify(fit.cast.box)}` : "is gone"}; ` +
			`the bar's boxes are ${JSON.stringify([fit?.strong?.box, fit?.sub?.box, fit?.at?.box, ...(fit?.acts ?? [])])}`
	)
	// **Where the incident's blob was** — two points, the phone's and the desk's,
	// asked of the DOM rather than of the picture: who paints there, and with
	// what. Evidence, not asserted: the bar's own ground is the bar's; what must
	// not be there is a second cast control of the shell's.
	const [hit_x, hit_y] = size.width <= 600 ? [340, 790] : [1540, 960]
	const hit = await page.eval(HIT(hit_x, hit_y))
	console.log(
		`[pixels]   probe (${size.name}) at (${hit_x}, ${hit_y}): ` +
			`${JSON.stringify(hit.hits.map((h) => `${h.tag}${h.id ? "#" + h.id : ""}.${h.class ?? ""} ${h.box.w}x${h.box.h}`))}`
	)
	const LONG = Array(4).fill("A Star Is Born Soundtrack · Lady Gaga").join(" · ")
	const words = await page.eval(
		`(() => { const s = document.querySelector(".now .what span"); const was = s.textContent; s.textContent = ${JSON.stringify(LONG)}; return was })()`
	)
	const long_fit = await page.eval(BAR_FIT)
	await page.eval(
		`(() => { document.querySelector(".now .what span").textContent = ${JSON.stringify(words)} })()`
	)
	const red = { ...long_fit, at: { ...long_fit.at, box: { ...long_fit.at.box, x: long_fit.sub.box.x + 40 } } }
	console.log(
		`[pixels]   red proof (${size.name}): “${LONG}” on the bar — the column cuts it ` +
			`(${long_fit?.sub?.clientW}px of ${long_fit?.sub?.scrollW}px, ${JSON.stringify(long_fit?.sub?.textOverflow)}), ` +
			`the number stays at ${JSON.stringify(long_fit?.at?.box)}; with the number moved onto the line ` +
			`(${red.at.box.x}) the same test ${bar_fit_holds(red) ? "PASSES (vacuous!)" : "fails, as it must"}`
	)
	add(
		"playing: the bar cuts a library-length line with its own ellipsis, clear of the number",
		!!long_fit?.sub?.ellipsized && bar_fit_holds(long_fit),
		`the library-length line is ${JSON.stringify(long_fit?.sub)} and the number ${JSON.stringify(long_fit?.at)}`
	)
	add(
		"playing: the red proof, the number moved onto the line, fails the gap test",
		!bar_fit_holds(red),
		`the line ends at ${long_fit?.sub?.box?.right}, the moved number starts at ${red.at.box.x}`
	)
	return { fit, hit, red_proof: { long_fit, red } }
}

/**
 * Drive `rilti-library` for one size: **the owner's real files, and no seed**.
 *
 * The ground is `ctx.corpus` (`rilti_library`): the box's own audio rows and
 * the shelf `POST /rilti/shelf` folded for them. The walk recomputes the
 * grouping from the rows itself — `(artist, album)` pairs, tracks by filename,
 * cover = the first track by filename with a picture — so the door is held to
 * the shelf's own rule by a second implementation, never by its own answer.
 * With the red proof's scratch patch (`grouped by artist only`) the door's
 * count moves and this fails by name.
 *
 * **The screen is the drill now** (`docs/rilti.md` §5, the owner's *"grouping
 * by artist THEN … all their albums, then … all its songs"*): the root lists
 * the library's artist tags, and the ten albums are ten cards *under their
 * artists* — an artist's card count comes from the shelf's own answer, never
 * from this file's arithmetic. Each level is walked into and shot; every
 * assertion the flat-`Albums` walk made about the shelf is still made about the
 * cards, only one drill deeper.
 *
 * **Updated, not run.** This flow needs a box already holding the owner's
 * library; the lane that wrote this walk may not copy his data, and it will not
 * point itself at his dev lane. So the flow is updated to the same drill the
 * seeded walk (`rilti-albums`) proves, and it is **unproven here** — a second
 * pass on the owner's box is owed. Where a choice was speculative it is the
 * shape `rilti-albums` has already been held to.
 *
 * The albums are the real ones (the copy the dev lane imported holds ten:
 * eight by Lady Gaga, two with Tony Bennett, over 44 tagged files), the pictures
 * are the files' own attached art, and the play is a real FLAC streamed out of
 * kurji. A four-minute track cannot be heard out in a pixel lane, so the
 * history's departure is proved on `skip` and `stop`; `done` is named as the
 * one ending this walk does not reach, rather than faked by a seeded two-second
 * tone (which is what `rilti-albums` is for).
 */
async function drive_library(flow, page, size, shoot, ctx = {}) {
	const { base, token, corpus } = ctx
	const evidence = ctx.evidence ?? (() => {})
	if (!base || !token) throw new Error("rilti-library needs the stack's base and a session token")
	const rows = Array.isArray(corpus?.rows) ? corpus.rows : []
	const shelf = Array.isArray(corpus?.shelf) ? corpus.shelf : []
	if (!rows.length || !shelf.length)
		throw new Error(
			"rilti-library needs the box's own audio rows and shelf — shoot.mjs reads " +
				"them before the browser opens"
		)

	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}
	const keep = (checkpoint, numbers) => evidence(`${checkpoint}-${size.name}`, numbers)
	const no_overflow = (checkpoint, m) =>
		add(
			`${checkpoint}: no_overflow`,
			m.doc.overflowX <= 1,
			`documentElement scrollWidth ${m.doc.scrollW} vs clientWidth ${m.doc.clientW} ` +
				`(overflow ${m.doc.overflowX})`
		)

	// The browser's own arrival for a picture's url — one page serves every
	// size and every checkpoint, so the last row for a url is the one to read.
	const arrival = (url) => (page.responses ?? []).filter((r) => r.url === url).pop() ?? null

	// ── the shelf's own rule, run a second time ──
	const tagged = rows.filter((r) => r.meta?.probe?.album != null)
	const groups = new Map()
	for (const r of tagged) {
		const p = r.meta.probe
		const artist = p.artist ?? ""
		const key = `${artist}\u0000${p.album}`
		if (!groups.has(key)) groups.set(key, { artist, title: p.album, rows: [] })
		groups.get(key).rows.push(r)
	}
	const by_name = (a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0)
	const expected = [...groups.values()]
		.map((g) => {
			g.rows.sort(by_name)
			return {
				artist: g.artist,
				title: g.title,
				cover: g.rows.find((r) => r.meta.probe.has_cover)?.id ?? null,
				tracks: g.rows.map((r) => ({
					id: r.id,
					title: r.meta.probe.title ?? r.name,
					name: r.name,
				})),
			}
		})
		.sort((a, b) =>
			a.artist === b.artist
				? a.title < b.title
					? -1
					: a.title > b.title
						? 1
						: 0
				: a.artist < b.artist
					? -1
					: 1
		)

	/** The artists the same fold draws, in the order `browse.js` draws them:
	 *  one entry per `artist` tag, its albums in album-title order. The root's
	 *  card count is this list's length, never the album count. */
	const artists_expected = []
	{
		const by = new Map()
		for (const album of expected) {
			if (!by.has(album.artist)) by.set(album.artist, [])
			by.get(album.artist).push(album)
		}
		for (const [artist, albums] of by)
			artists_expected.push({
				artist,
				name: artist_name(artist),
				albums,
			})
	}

	// ── the door, on the box's own rows ───────────────────────────────
	try {
		add(
			"albums: the door groups the library by its (artist, album) tags",
			shelf.length === expected.length,
			`POST /rilti/shelf answered ${shelf.length} albums, the rows' own tags make ` +
				`${expected.length}: ${JSON.stringify(shelf.map((a) => `${a.artist} / ${a.title}`))}`
		)
		const door_order = shelf.map((a) => `${a.artist}\u0000${a.title}`)
		add(
			"albums: the door's order is the shelf's (artist, album)",
			JSON.stringify(door_order) ===
				JSON.stringify(expected.map((a) => `${a.artist}\u0000${a.title}`)),
			`the door answered ${JSON.stringify(shelf.map((a) => a.title))}, ` +
				`the (artist, album) order is ${JSON.stringify(expected.map((a) => a.title))}`
		)
		const door_by = new Map(shelf.map((a) => [`${a.artist}\u0000${a.title}`, a]))
		const door_total = shelf.reduce((n, a) => n + a.tracks.length, 0)
		add(
			"albums: every tagged row is on exactly one album",
			door_total === tagged.length,
			`the shelf holds ${door_total} tracks, the rows hold ${tagged.length} tagged ` +
				`(and ${rows.length - tagged.length} untagged rows are left off)`
		)
		for (const album of expected) {
			const got = door_by.get(`${album.artist}\u0000${album.title}`)
			if (!got) {
				add("albums: the door's album", false, `no album “${album.title}” in the answer`)
				continue
			}
			add(
				`albums: “${album.title}”'s tracks are in filename order`,
				JSON.stringify(got.tracks.map((t) => t.id)) ===
					JSON.stringify(album.tracks.map((t) => t.id)),
				`the door's tracks are ${JSON.stringify(got.tracks.map((t) => t.title))}, ` +
					`the filenames say ${JSON.stringify(album.tracks.map((t) => t.name))}`
			)
			add(
				`albums: “${album.title}” carries its own tags and cover`,
				got.artist === album.artist &&
					got.tracks.length === album.tracks.length &&
					got.cover === album.cover,
				`artist ${JSON.stringify(got.artist)}, ${got.tracks.length} tracks, cover ` +
					`${JSON.stringify(got.cover)} (the first file by name with a picture is ` +
					`${JSON.stringify(album.cover)})`
			)
		}
		const answered = Array.isArray(corpus.covers) ? corpus.covers : []
		add(
			"albums: the box serves every album's sleeve as a picture",
			answered.length === shelf.length &&
				answered.every((c) => c.status === 200 && /^image\//.test(c.type)),
			`the answers were ${JSON.stringify(answered.map((c) => `${c.album}: ${c.status} ${c.type}`))}`
		)
	} catch (e) {
		add("albums: the door", false, e.message.split("\n")[0])
	}

	// ── the Artists tab, as drawn: the root, then each artist's albums ─
	//
	// **The drill is walked, one artist at a time**, because the root is not
	// the shelf any more: it is the tags' own names, and the album cards are a
	// tap below. Each level is measured where it is drawn, and every card's
	// claim is the shelf's (this file's second fold), never the screen's.
	await page.set_viewport(size)
	await page.goto(`${base}${APP}`)
	await wait_for(page, `!!document.querySelector(".rilti .tabs .lens")`, "the listening's own screen")
	await page.settle()

	const level_is = (want) =>
		wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === ${JSON.stringify(want)}`,
			`the ${want} level`
		)
	const at_artists = async () => {
		await page.click_expr(lens("Artists"))
		await level_is("artists")
	}
	const into_albums = async (artist) => {
		await at_artists()
		await wait_for(page, `!!${card_of(artist)}`, `the artist card “${artist}”`)
		await page.click_expr(`${card_of(artist)}.querySelector(".open")`)
		await level_is("albums")
	}
	const top = () =>
		page.eval(`(() => { const s = document.querySelector(".rilti .scroll"); if (s) s.scrollTop = 0 })()`)
	/** **Take the hand off the glass** before a picture: a CDP click leaves the
	 *  pointer where it pressed, so the level the click opened would draw a
	 *  `:hover` row or sleeve the hand is not on. */
	const rest = () =>
		page.cmd("Input.dispatchMouseEvent", {
			type: "mouseMoved",
			x: size.width - 3,
			y: Math.round(size.height / 2),
		})

	let root_head = null
	let root_cards = []
	let drilled = null
	try {
		await at_artists()
		await wait_for(page, `document.querySelectorAll(".rilti .shelf li").length >= 1`, "an artist card")
		await page.settle()
		root_head = await page.eval(HEAD)
		root_cards = await page.eval(CARDS)
		add(
			"albums: one card per artist at the root",
			root_cards.length === artists_expected.length,
			`the root draws ${root_cards.length} artists: ${JSON.stringify(root_cards.map((c) => c.name))}; ` +
				`the rows' own tags make ${artists_expected.length}: ` +
				`${JSON.stringify(artists_expected.map((a) => a.name))}`
		)
		add(
			"albums: the artist cards are in tag order",
			JSON.stringify(root_cards.map((c) => c.name)) ===
				JSON.stringify(artists_expected.map((a) => a.name)),
			`the root draws ${JSON.stringify(root_cards.map((c) => c.name))}`
		)
		add(
			"albums: each artist says how many albums",
			JSON.stringify(root_cards.map((c) => c.by)) ===
				JSON.stringify(
					artists_expected.map((a) => `${a.albums.length} album${a.albums.length === 1 ? "" : "s"}`)
				),
			`the root's “by” lines are ${JSON.stringify(root_cards.map((c) => c.by))}, the fold's ` +
				JSON.stringify(artists_expected.map((a) => `${a.albums.length} albums`))
		)
		add(
			"albums: an artist card is not an album card",
			root_cards.every((c) => !c.play && !c.foot),
			`the root's cards carry ▶ ${JSON.stringify(root_cards.map((c) => c.play))} and ` +
				`foot ${JSON.stringify(root_cards.map((c) => c.foot))}`
		)

		const collected = []
		const clips = []
		for (const entry of artists_expected) {
			await into_albums(entry.name)
			await page.settle()
			const cards = await page.eval(CARDS)
			const names = cards.map((c) => c.name)
			const want = entry.albums.map((a) => a.title)
			add(
				`albums: “${entry.name}”'s albums are all of them`,
				cards.length === entry.albums.length,
				`“${entry.name}” draws ${cards.length} cards: ${JSON.stringify(names)}; ` +
					`the tags make ${entry.albums.length}: ${JSON.stringify(want)}`
			)
			add(
				`albums: “${entry.name}”'s cards are in album order`,
				JSON.stringify(names) === JSON.stringify(want),
				`the cards are ${JSON.stringify(names)}, the album order is ${JSON.stringify(want)}`
			)
			add(
				`albums: “${entry.name}”'s cards name their artist`,
				cards.every((c) => c.by === artist_name(entry.artist)),
				`the cards say ${JSON.stringify(cards.map((c) => c.by))}`
			)
			add(
				`albums: “${entry.name}”'s cards say their track counts`,
				JSON.stringify(cards.map((c) => c.count)) ===
					JSON.stringify(
						entry.albums.map((a) => `${a.tracks.length} track${a.tracks.length === 1 ? "" : "s"}`)
					),
				`the counts are ${JSON.stringify(cards.map((c) => c.count))}`
			)
			add(
				`albums: “${entry.name}”'s cards carry a ▶ and a ＋ playlist`,
				cards.every((c) => c.play && c.keep),
				`the cards' ▶ are ${JSON.stringify(cards.map((c) => c.play))} and their ＋ ` +
					`${JSON.stringify(cards.map((c) => c.keep))}`
			)
			collected.push(...cards)
			clips.push(...(await page.eval(CARD_CLIP)))
			if (!drilled) drilled = entry.name
		}

		add(
			"albums: one card per album",
			collected.length === shelf.length,
			`the drill draws ${collected.length} album cards: ${JSON.stringify(collected.map((c) => c.name))}; ` +
				`the shelf holds ${shelf.length}`
		)
		add(
			"albums: each card names its artist",
			collected.length === shelf.length &&
				collected.every((c, i) => c.by === (shelf[i].artist || "Unknown artist")),
			`the cards say ${JSON.stringify(collected.map((c) => c.by))}, the shelf's artists are ` +
				JSON.stringify(shelf.map((a) => a.artist || "Unknown artist"))
		)
		add(
			"albums: each card says its track count",
			collected.length === shelf.length &&
				JSON.stringify(collected.map((c) => c.count)) ===
					JSON.stringify(
						shelf.map((a) => `${a.tracks.length} track${a.tracks.length === 1 ? "" : "s"}`)
					),
			`the counts are ${JSON.stringify(collected.map((c) => c.count))}`
		)
		add(
			"albums: the cards are in the shelf's order",
			JSON.stringify(collected.map((c) => c.name)) ===
				JSON.stringify(shelf.map((a) => a.title)),
			`the cards are ${JSON.stringify(collected.map((c) => c.name))}, the door's order is ` +
				`${JSON.stringify(shelf.map((a) => a.title))}`
		)
		add(
			"albums: every album draws its own picture, none the bare sleeve",
			collected.every((c) => c.picture && !c.blank),
			`the cards draw ${JSON.stringify(
				collected.map(
					(c) => `${c.name}: ${c.picture ? "a picture" : c.blank ? "the bare sleeve" : "nothing"}`
				)
			)}`
		)
		add(
			"albums: no card spills its shelf column",
			clips.every(
				(c) =>
					!!c.card &&
					c.card.x >= c.shelf.x - 1 &&
					c.card.x + c.card.w <= c.shelf.x + c.shelf.w + 1 &&
					c.cover.w > 0 &&
					c.cover.h > 0 &&
					c.card.w <= c.shelf.w + 1
			),
			`the card boxes are ${JSON.stringify(clips.map((c) => c.card))} in the shelves ` +
				`${JSON.stringify(clips.map((c) => c.shelf))}`
		)
		add(
			"albums: the sleeves are square",
			clips.every((c) => Math.abs(c.cover.w - c.cover.h) <= 1),
			`the sleeve boxes are ${JSON.stringify(clips.map((c) => `${c.cover.w}x${c.cover.h}`))}`
		)
		// Long real titles may ellipsize: the design's own cut, recorded so the
		// report can say which of the owner's titles it happens to.
		const ellipsized = clips
			.filter((c) => c.name?.ellipsized || c.by?.ellipsized || c.count?.ellipsized)
			.map((c) => ({ name: c.name?.text, by: c.by?.text, count: c.count?.text }))
		if (ellipsized.length)
			console.log(
				`[pixels]   ${size.name}: ${ellipsized.length} card line(s) ellipsize ` +
					`(${JSON.stringify(ellipsized)}); the card keeps its box (measured)`
			)

		// **The picture is the drill, one artist in**: the first artist's own
		// shelf, at the top.
		await into_albums(drilled)
		await top()
		await rest()
		await page.settle(200)
		const m = await shoot("albums", size)
		no_overflow("albums", m)
		keep("albums", {
			root: { head: root_head, cards: root_cards },
			drawn_in: drilled,
			head: m.named[".rilti header h1"]?.text,
			active_lens: m.named[".rilti .tabs .lens.active"]?.text,
			back: m.named[".rilti header .back"]?.text,
			cards: collected,
			order: collected.map((c) => c.name),
			expected_order: shelf.map((a) => a.title),
			artists: artists_expected.map((a) => ({ artist: a.artist, albums: a.albums.map((x) => x.title) })),
			door: shelf.map((a) => ({
				key: a.key,
				artist: a.artist,
				title: a.title,
				cover: a.cover,
				tracks: a.tracks.map((t) => t.title),
				durations: a.tracks.map((t) => t.duration ?? null),
			})),
			rows: { all: rows.length, tagged: tagged.length, untagged: rows.length - tagged.length },
			covers: corpus.covers,
			clip: clips,
			ellipsized,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("albums", false, e.message.split("\n")[0])
	}

	// ── the shell's notch, over a drilled level (the back chip is new) ─
	try {
		// A drilled level is where the header carries the way up; the albums
		// checkpoint leaves the page standing on the first artist's shelf.
		const clearance = await page.eval(NOTCH)
		const red = notch_red_proof(clearance.corner)
		console.log(
			`[pixels]   red proof (${size.name}): a box in the gear's corner fails the clearance ` +
				`test, as it must — “${red}”`
		)
		add(
			"notch: the drill's back chip is on screen to be held clear",
			!!clearance.back,
			`the header's .back is ${JSON.stringify(clearance.back)} and the level is ` +
				`“${(await page.eval(HEAD)).level}”`
		)
		for (const [what, box] of [
			[".rilti header h1", clearance.h1],
			[".rilti header p", clearance.p],
			[".rilti header .back", clearance.back],
		]) {
			add(
				`notch: ${what} clears the gear's corner`,
				clears_corner(clearance.corner, box),
				`${JSON.stringify(box)} against the corner ${JSON.stringify(corner_rect(clearance.corner))}`
			)
			add(
				`notch: ${what} starts below the serration`,
				!!box && box.top >= clearance.corner.serration - 0.5,
				`top ${box?.top} against --serration-h ${clearance.corner.serration}`
			)
		}
		const m = await shoot("notch", size)
		no_overflow("notch", m)
		keep("notch", {
			corner: clearance.corner,
			corner_rect: corner_rect(clearance.corner),
			h1: clearance.h1,
			p: clearance.p,
			back: clearance.back,
			tabs: clearance.tabs,
			red_proof: red,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("notch", false, e.message.split("\n")[0])
	}

	// ── the real sleeves, painted (one artist's shelf at a time) ─────
	try {
		const landed = []
		for (const album of shelf) {
			if (!album.cover) {
				add(`cover: “${album.title}”`, false, "the shelf named no cover record")
				continue
			}
			await into_albums(artist_name(album.artist))
			await page.eval(`(() => { const li = ${card_of(album.title)}; li && li.scrollIntoView({ block: "center" }) })()`)
			await wait_for(
				page,
				`(() => { const im = ${card_of(album.title)}?.querySelector(".open .cover img"); return !!im && im.complete && im.naturalWidth > 0 })()`,
				`“${album.title}”'s sleeve`,
				30000
			)
			const tile = await page.eval(TILE(album.title))
			if (tile?.img?.currentSrc) tile.response = arrival(tile.img.currentSrc)
			try {
				landed.push(cover_landed(tile, { cover: album.cover }))
			} catch (e) {
				add(`cover: “${album.title}”'s sleeve is the album's own landed picture`, false, e.message)
			}
		}
		add(
			"cover: every album's sleeve is a real landed picture",
			landed.length === shelf.length,
			`${landed.length} of ${shelf.length} sleeves landed: ` +
				`${JSON.stringify(landed.map((l) => `${l.where}: ${l.src}`))}`
		)
		// Back to the top of the first album's artist's shelf for the picture.
		await into_albums(artist_name(shelf[0].artist))
		await page.eval(`(() => { const li = ${card_of(shelf[0].title)}; li && li.scrollIntoView({ block: "start" }) })()`)
		await rest()
		await page.settle(200)
		const m = await shoot("cover", size)
		no_overflow("cover", m)
		keep("cover", {
			landed: landed.map((l) => ({
				where: l.where,
				cover: l.cover,
				src: l.src,
				natural: l.natural,
				aspect: l.aspect,
				response: l.response,
			})),
			poster_answers: corpus.covers,
			shots: { tile_img: m.named[".rilti .shelf li .cover img"] },
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("cover", false, e.message.split("\n")[0])
	}

	// ── the play, the skip, and the history ──────────────────────────
	const history = () => json_at(base, token, "/rilti/history").then((h) => h?.plays ?? [])
	let baseline = 0
	const wait_facts = async (what, pred, timeout = 20000) => {
		const until = Date.now() + timeout
		let plays = []
		for (;;) {
			plays = (await history()).slice(baseline)
			if (pred(plays)) return plays
			if (Date.now() > until)
				throw new Error(`waited ${timeout}ms for ${what}; the history holds ${JSON.stringify(plays)}`)
			await sleep(250)
		}
	}

	const album = shelf[0]
	const first = album.tracks[0]
	const second = album.tracks[1]
	try {
		await into_albums(artist_name(album.artist))
		await wait_for(page, `!!${card_of(album.title)}`, `the “${album.title}” card`)
		baseline = (await history()).length
		await page.click_expr(`${card_of(album.title)}.querySelector(".play")`)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(first.id)}`,
			"the bar on the album's first track"
		)
		await wait_for(page, `document.querySelector(".now")?.dataset.playing === "true"`, "the album to play", 15000)
		await wait_for(
			page,
			`(() => { const el = document.querySelector("[data-sound]"); return !!el && !el.paused })()`,
			"the shell's element to play",
			15000
		)
		const started = await page.eval(QUEUE)
		await sleep(1200)
		const moving = await page.eval(QUEUE)
		add(
			"playing: the store says playing",
			moving.playing === "true",
			`the bar's data-playing is “${moving.playing}” (the store's own $sound.playing)`
		)
		add(
			"playing: the element is unpaused and the clock moves",
			!!moving.element &&
				moving.element.paused === false &&
				moving.element.time > started.element.time &&
				moving.element.time > 0,
			`[data-sound] paused ${moving.element?.paused}, currentTime ` +
				`${started.element?.time} → ${moving.element?.time} of ${moving.element?.duration} ` +
				`(src ${moving.element?.src})`
		)
		add(
			"playing: the element holds this record",
			!!moving.element && moving.element.src.includes(`/kurji/kurji/${first.id}`),
			`the element's src is “${moving.element?.src}”, the track's id is ${first.id}`
		)
		add(
			"playing: the bar names the track and the queue's place",
			moving.index === 1 && moving.tracks === album.tracks.length && moving.title === first.title,
			`the bar says “${moving.title}”, ${moving.index} / ${moving.tracks} ` +
				`(“${moving.clock}”, place “${moving.place}”)`
		)
		add("playing: no refusal", moving.element?.error == null, `the element carries error ${moving.element?.error}`)
		const now_facts = await page.eval(NOW)
		const named = await page.eval(`(() => {
			const n = document.querySelector(".now")
			return {
				album: n?.dataset.album ?? null,
				sub: (n?.querySelector(".what > span")?.textContent || "").trim(),
			}
		})()`)
		add(
			"playing: the bar names the album and its artist",
			named.album === album.key &&
				named.sub.includes(album.title) &&
				(album.artist ? named.sub.includes(album.artist) : true),
			`data-album ${JSON.stringify(named.album)}, the line under the title “${named.sub}”; ` +
				`the door's key is ${JSON.stringify(album.key)}`
		)
		let bar_landed = null
		try {
			bar_landed = cover_landed(
				{
					album: "the now bar",
					cover: now_facts?.coverBox,
					picture: !!now_facts?.picture,
					blank: !!now_facts?.blank,
					img: now_facts?.img,
					response: now_facts?.img?.currentSrc ? arrival(now_facts.img.currentSrc) : null,
				},
				{ cover: album.cover }
			)
		} catch (e) {
			add("playing: the bar's own cover is the album's picture", false, e.message)
		}
		const m = await shoot("playing", size)
		no_overflow("playing", m)
		const { fit, hit, red_proof } = await bar_holds(page, size, add)
		keep("playing", {
			bar: {
				title: moving.title,
				clock: moving.clock,
				place: moving.place,
				position: moving.position,
				duration: moving.duration,
				index: moving.index,
				tracks: moving.tracks,
				album: named.album,
				sub: named.sub,
				acts: now_facts?.acts,
				cover: bar_landed,
				box: now_facts?.bar,
				progress: now_facts?.progress,
				fit,
			},
			div: { where: album.title, artist: album.artist, key: album.key, cover: album.cover },
			element: moving.element,
			started: started.element,
			hit,
			red_proof,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("playing", false, e.message.split("\n")[0])
	}

	try {
		await page.click_expr(act("Next track"))
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(second.id)}`,
			"the bar on the album's second track"
		)
		const facts = await wait_facts("the first track's skip fact", (p) => p.some((x) => x.id === first.id))
		const fact = facts.filter((x) => x.id === first.id).at(-1)
		add("skip: the first track's fact says skip", fact?.ended === "skip", `the fact for “${first.title}” is ${JSON.stringify(fact)}`)
		add("skip: the skip carries where the hand left it", (fact?.heard_ms ?? 0) > 0, `heard_ms ${fact?.heard_ms}`)
		const q = await page.eval(QUEUE)
		add(
			"skip: the queue landed the next track",
			q.index === 2 && q.title === second.title,
			`the bar says “${q.title}”, ${q.index} / ${q.tracks}`
		)
		await wait_for(page, `document.querySelector(".now")?.dataset.playing === "true"`, "the second track to play", 15000)
		const after = await page.eval(QUEUE)
		add(
			"skip: still playing",
			after.playing === "true" && after.element?.paused === false,
			`data-playing “${after.playing}”, [data-sound] paused ${after.element?.paused}`
		)
		const m = await shoot("skip", size)
		no_overflow("skip", m)
		keep("skip", {
			bar: { title: after.title, index: after.index, tracks: after.tracks },
			playing: after.playing,
			element: after.element,
			played: { id: first.id, title: first.title, name: first.name },
			fact,
			history: facts.length,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("skip", false, e.message.split("\n")[0])
	}

	try {
		// **A handful of tracks, each left by the hand.** The real tracks are
		// minutes long, so the walk steps rather than listens: two more presses
		// land tracks 3 and 4, then Stop leaves the fourth — a `stop` fact, the
		// departure this corpus *can* prove. `done` needs a track heard to its
		// end, and no file in the owner's library is short enough to wait out in
		// a lane; that is said, not faked.
		const heard = [first, second]
		for (const want of [2, 3]) {
			if (!album.tracks[want]) break
			const at = await page.eval(`Number(document.querySelector(".now")?.dataset.index ?? 0)`)
			await page.click_expr(act("Next track"))
			await wait_for(
				page,
				`Number(document.querySelector(".now")?.dataset.index ?? 0) > ${at}`,
				`the queue past ${at}`,
				10000
			)
			await sleep(300)
			heard.push(album.tracks[want])
		}
		await page.click_expr(act("Stop the album"))
		await wait_for(page, `!document.querySelector(".now")`, "the stop")
		const ids = heard.map((t) => t.id)
		const facts = await wait_facts("one fact per track heard", (p) => ids.every((id) => p.some((x) => x.id === id)))
		const from = facts.findIndex((x) => x.id === ids[0])
		const mine = facts.slice(from < 0 ? 0 : from).filter((x) => ids.includes(x.id))
		add(
			"history: one fact per track heard",
			mine.length === ids.length && new Set(mine.map((x) => x.id)).size === ids.length,
			`${mine.length} facts for ${ids.length} tracks: ${JSON.stringify(mine.map((x) => x.id))}`
		)
		add(
			"history: the facts are in the order the queue played",
			JSON.stringify(mine.map((x) => x.id)) === JSON.stringify(ids),
			`the log reads ${JSON.stringify(mine.map((x) => x.title))}, the queue played ` +
				`${JSON.stringify(heard.map((t) => t.title))}`
		)
		add(
			"history: each departure has its ending and its milliseconds",
			mine.every((x) => ["done", "skip", "stop"].includes(x.ended) && x.heard_ms >= 0),
			`the facts are ${JSON.stringify(mine.map((x) => ({ id: x.id, ended: x.ended, heard_ms: x.heard_ms })))}`
		)
		add(
			"history: the skips and the stop are both in the log",
			mine.some((x) => x.ended === "skip") && mine.some((x) => x.ended === "stop"),
			`the endings are ${JSON.stringify(mine.map((x) => x.ended))}`
		)
		const done = mine.filter((x) => x.ended === "done")
		console.log(
			`[pixels]   ${size.name}: ${mine.length} facts (${mine.map((x) => x.ended).join(", ")}); ` +
				`“done” is NOT proved here — every file is 2–5 minutes (shortest ` +
				`${Math.round(Math.min(...tagged.map((r) => r.meta.probe.duration ?? 1e9)))} s), ` +
				`so the lane steps and stops instead of waiting a track out`
		)
		const m = await shoot("history", size)
		no_overflow("history", m)
		keep("history", {
			facts: mine.map((x) => ({ id: x.id, ended: x.ended, heard_ms: x.heard_ms, at: x.at })),
			heard: heard.map((t) => ({ id: t.id, title: t.title, name: t.name })),
			endings: mine.map((x) => x.ended),
			done_proved: done.length > 0,
			done_unproven_because:
				`the shortest tagged file is ${Math.round(Math.min(...tagged.map((r) => r.meta.probe.duration ?? 1e9)))} s; ` +
				`the lane does not sleep for minutes`,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("history", false, e.message.split("\n")[0])
	}

	if (bad.length) throw new Error(`rilti-library, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}

/**
 * **The bar on a record *cast* to a screen** — the `cast` unit (`--only cast`).
 *
 * The owner, 2026-11-27: *“Rilti's player still don't show cover for cast
 * music.”* The `stream` checkpoint proves a record the element holds **on this
 * device**; this one proves the other half — a single record **played on a
 * screen** from a hand. The screen's echo names the record it is holding
 * (`stage`'s `bed.record`), so the hand's bar can wear that record exactly as it
 * wears one streamed locally: its own id at the gallery's poster rung, its own
 * name, and no place in an album it is not on.
 *
 * **The road, and what a person presses.** The hand first loads the album its
 * record is from — Artists › the artist's card › the album's ▶ — because
 * tonight's bar names a room's record from **the hand's own queue, by id**
 * (`@stores/bar::on_bar_of` → `named_in`), and a cold page with no queue would
 * fall back to the box's stored file name. It then crosses to kurji (no
 * reload, so the queue stands), opens the record in the viewer and starts it
 * on the shell's one element, and **the record presses for itself**: kurji's
 * inspector carries the page's own `Cast` press (`[data-cast-page]`, §7.12's
 * answer to the old floating disc), which opens the picker card
 * (`apps/talebox/Cast.svelte`, `.cast.picker`) with this record nominated; the
 * card's screen row is the cast and the attachment in one press (`pick` →
 * `hold.take` + `send_named`). The screen's own transport then holds the bed at
 * its head (the corpus' tones are two seconds), so the record is still the
 * screen's while the hand crosses to rilti **without a reload** — the
 * attachment survives the island swap, and the bar reads the echo's paused
 * clock.
 *
 * **The corner door is not this road, and that is a finding.** The redesign's
 * *attach* door — `@comps/ScreenDoor`'s one circular `.screen-mark`, and rilti's
 * own bar `.attach` — claims a screen and pauses the palm (§7.2: *attaching
 * joins, casting asks*); it neither opens the picker card nor sends a record,
 * and the corner mark is drawn only on rilti's page, which holds no record's own
 * press. So the presses driven here are the three a hand really has: the album's
 * ▶, the record's `Cast`, and the picker's screen row.
 *
 * **What the words changed to** (`@stores/bar::on_bar_of` + `named_in`, two
 * commits tonight): the screen's echo carries the record and its kind, never
 * its tags, so the bar says the page's own **tag** for that id and the record's
 * **album · artist** as its faint line — never the box's file name
 * (`01. …flac`: the fallback for a record the page cannot name) and never the
 * screen's name. The expectations below are derived from the seed's own tags
 * (`ALBUMS`, the file's `title` tag), held against what the page says.
 *
 * **The red proof is the echo's `record`.** Without it `publish` has no id, the
 * bar's `cover` is `null`, and the sleeve assertion fails by its own name —
 * *“the sleeve has no src”*. The proof below runs that assertion on a bar whose
 * sleeve is blank, so a green line shows the sentence that would have failed.
 */
async function drive_cast(page, size, shoot, ctx = {}) {
	const { base, token, corpus, browser } = ctx
	if (!base || !token) throw new Error("rilti-albums needs the stack's base and the lane's token")
	if (!browser) throw new Error("the cast unit needs the browser (a screen is a second page)")
	const night = corpus?.albums?.[0]
	if (!night || !Array.isArray(night.tracks) || !night.tracks.length)
		throw new Error("the cast unit needs its seeded corpus — shoot.mjs seeds it")
	const evidence = ctx.evidence ?? (() => {})
	const bad = []
	const add = (what, ok, said) => {
		if (ok) return
		bad.push(`${what} — ${said}`)
		console.log(`[pixels] FAIL ${what} — ${said}`)
	}
	const keep = (checkpoint, numbers) => evidence(`${checkpoint}-${size.name}`, numbers)
	const no_overflow = (checkpoint, m) =>
		add(
			`${checkpoint}: no_overflow`,
			m.doc.overflowX <= 1,
			`documentElement scrollWidth ${m.doc.scrollW} vs clientWidth ${m.doc.clientW} ` +
				`(overflow ${m.doc.overflowX})`
		)

	/** The screen this unit casts to: a device id of its own per size, so the
	 *  two sizes' rows never stand for each other in the box's `stage` list. */
	const SCREEN = `nunup-cast-${size.width}`
	/** A track whose *file* carries the sleeve (not the album's own cover
	 *  record), so the picture in the bar can only be this record's. */
	const track = night.tracks.find((t, i) => i > 0 && t.has_cover) ?? night.tracks[0]

	const foreground = (p) => p.cmd("Page.bringToFront")

	/** Wait for the hand's own socket to carry a stage row for `SCREEN` that
	 *  satisfies `pred` — the box's push, read where the hand read it. Returns the
	 *  last row seen (naming the record or not) on a timeout, so the assertion
	 *  says what the row actually was. */
	const echo_where = async (pred, timeout = 20000) => {
		const until = Date.now() + timeout
		let row = null
		for (;;) {
			row = page.ws_view(`stage/${SCREEN}`) ?? row
			if (row && pred(row)) return row
			if (Date.now() > until) return row
			await sleep(200)
		}
	}
	/** The screen's own bed, drawing `record`'s cover: the screen really plays
	 *  what the hand cast, not only that a row was written. */
	const bed_draws = (id) => `(() => {
		const cs = [...document.querySelectorAll('.vidni .layer .cover')]
		const c = cs[cs.length - 1]
		return !!c && c.currentSrc.includes(${JSON.stringify(id)}) && c.naturalWidth > 0
	})()`

	try {
		await page.set_viewport(size)

		// ── the screen, up and echoing, before a hand casts to it ──
		const screen = await open_page(browser)
		await screen.set_viewport({ width: 1200, height: 800, touch: true })
		await be_virtual(screen, { device: SCREEN, screen: true })
		await screen.goto(`${base}/app`)
		await wait_for(screen, `!!document.querySelector(".vidni svg.gear")`, "the screen pose's gear", 45000)
		await foreground(page)

		// ── the hand, and the album whose record it will cast ──
		// **A hand of its own, named before the bundle boots** (§1's spelling):
		// the name a cue is addressed to and the pose word, so this page is never
		// inherited as the screen of the size before it.
		const HAND = `hahad-cast-${size.width}`
		await page.cmd("Page.addScriptToEvaluateOnNewDocument", {
			source: `try {
				localStorage.setItem("talebox:pose", "hand");
				localStorage.setItem("talebox:device", ${JSON.stringify(HAND)});
			} catch (e) {}`,
		})
		// **The bar's words are the hand's queue, looked up by id**
		// (`@stores/bar::on_bar_of` → `named_in`): a screen's echo carries the
		// record and its kind, never its tags, so the bar names it with the page's
		// own title and the record's `album · artist` — from what this hand has
		// *loaded*, never from the box's stored file name (`01. …flac`, the bug
		// tonight's fold removed). A cold page with no queue would make the bar fall
		// back to that name, which is exactly the stale expectation this unit used
		// to pin. So the hand loads the album its record is from, the way a person
		// does — Artists › the artist's card › the album's ▶ — and the crossing
		// below keeps it (`history.pushState` swaps the island, not the page).
		await page.goto(`${base}${APP}`)
		await wait_for(page, `!!document.querySelector(".rilti .tabs .lens")`, "the listening's own screen")
		await page.settle()
		await page.click_expr(lens("Artists"))
		await wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === "artists"`,
			"the Artists level"
		)
		await wait_for(page, `!!${card_of(ARTIST)}`, `the “${ARTIST}” card`)
		await page.click_expr(`${card_of(ARTIST)}.querySelector(".open")`)
		await wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === "albums"`,
			"the artist's albums"
		)
		await wait_for(page, `!!${card_of(night.title)}`, `the “${night.title}” card`)
		await page.click_expr(`${card_of(night.title)}.querySelector(".play")`)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the album to play on the hand",
			15000
		)
		const queued = await page.eval(QUEUE)
		add(
			"cast: the hand holds the album its record is from",
			queued.track === night.tracks[0].id && queued.tracks === night.tracks.length,
			`the hand's queue is on ${queued.track} of ${queued.tracks} tracks ` +
				`(the album's first is ${night.tracks[0].id}, it has ${night.tracks.length})`
		)

		// ── the record, opened in kurji and started on the shell's one element ──
		await page.eval(cross_to(KURJI))
		await wait_for(page, `!!document.querySelector(".main .flow")`, "kurji's library")
		await page.settle()
		const cell = `(() => [...document.querySelectorAll(".main .flow [title]")].find((c) => (c.getAttribute("title") || "").includes(${JSON.stringify(track.name)})) ?? null)()`
		if (!(await page.eval(`!!(${cell})`))) {
			await page.click_expr(
				`[...document.querySelectorAll(".tabs .lens")].find((t) => (t.textContent || "").trim() === "added")`
			)
			await wait_for(page, `!!document.querySelector(".main .flow")`, "the added view", 15000)
			await page.settle(400)
		}
		await page.click_expr(cell)
		const transport = `document.querySelector(".lightbox .stage-media .audio [data-play=player] button.go")`
		await wait_for(page, `!!(${transport})`, "the record's own player")
		await page.settle(200)
		await page.click_expr(transport)
		await wait_for(
			page,
			`(() => { const el = document.querySelector("[data-sound]"); return !!el && !el.paused && (el.currentSrc || el.getAttribute("src") || "").includes(${JSON.stringify(track.id)}) })()`,
			"the record streaming in the shell's one element",
			20000
		)

		// ── the ring: the same face on the viewer's dial, moving between ticks ──
		// **The shell's player in kurji's viewer is the dial pose** (`Media.svelte`'s
		// `face="ring"`, the only stage) — the same `Waveform` with its scrub region
		// on the `g.grip` instead of the strip's `<svg>`, which is why one selector
		// reads both poses. The brief's question — does the composited ink move
		// *between* the clock's ticks — is the same on either face, and this page
		// already has a record playing, so the ring's own proof costs no second
		// setup. Its fact is `aria-valuenow` (`Math.round(position)`, `Waveform`'s
		// `role="slider"` hook), and the lane's `prefers-reduced-motion: reduce` is
		// on: the advance must survive it, as the strip's does in `drive_panel`.
		const RING = `(() => {
			const scrub = document.querySelector(".lightbox .stage-media .audio [data-scrub][data-played]")
			const dial = scrub?.closest("svg")
			return {
				ring: !!dial && dial.classList.contains("dial"),
				played: scrub?.dataset.played ?? null,
				fact: dial ? Number(dial.getAttribute("aria-valuenow")) : null,
			}
		})()`
		let ring_ink = null
		for (let tries = 1; tries <= 3 && !ring_ink; tries++) {
			// Rewind the dial to 12 o'clock with its own keyboard hand (the ring is a
			// `role="slider"` and Home is its own five-second key too), so every try
			// starts from a full tone rather than from wherever the last one ended.
			const dial_at = await page.eval(`(() => {
				const d = document.querySelector(".lightbox .stage-media .audio svg.dial")
				if (!d) return false
				d.focus()
				return true
			})()`)
			if (!dial_at) break
			await page.key("Home", { code: "Home", keyCode: 36 })
			if ((await page.eval(`document.querySelector("[data-sound]")?.paused`)) !== false)
				await page.click_expr(
					`document.querySelector(".lightbox .stage-media .audio [data-play=player] button.go")`
				)
			await wait_for(
				page,
				`document.querySelector("[data-sound]")?.paused === false`,
				"the viewer's dial to play the record",
				10000
			)
			const at_start = await page.eval(RING)
			// **The tick**: the dial's `aria-valuenow` is the rounded second, so it
			// changes at the half-second; read the pair just after it changes and both
			// readings sit inside one second (300 ms of headroom on a 2 s tone).
			const until = Date.now() + 2500
			let now = at_start
			while (now.fact === at_start.fact && Date.now() < until) {
				await sleep(25)
				now = await page.eval(RING)
			}
			const first = await page.eval(RING)
			await sleep(300)
			const second = await page.eval(RING)
			if (first.ring && second.fact === first.fact && Number(second.played) > Number(first.played))
				ring_ink = { tries, first, second }
		}
		add(
			"cast: the ring's ink advances between the clock's ticks",
			!!ring_ink &&
				ring_ink.first.ring &&
				Number(ring_ink.second.played) > Number(ring_ink.first.played) &&
				ring_ink.second.fact === ring_ink.first.fact,
			`two reads 300 ms apart on the viewer's dial: data-played ` +
				`${ring_ink?.first.played} → ${ring_ink?.second.played} (want the second greater), ` +
				`aria-valuenow ${ring_ink?.first.fact} → ${ring_ink?.second.fact} (want unchanged; the ring ` +
				`was ${ring_ink?.first.ring}); ${ring_ink?.tries ?? "no"} window(s) inside one tick`
		)
		if (ring_ink)
			console.log(
				`[pixels]   cast: ring data-played ${ring_ink.first.played} → ${ring_ink.second.played} ` +
					`over 300 ms, aria-valuenow ${ring_ink.first.fact} both reads (${ring_ink.tries} window(s))`
			)

		// ── the cast: the record's own press, then the picker's row ──
		// **The road the page really has today** (`docs/vidni.md` §7.12/§7.13).
		// The old floating disc is gone: a page that *is* a record presses for
		// itself, and kurji's inspector carries that press (`[data-cast-page]`,
		// bound to the record it is showing). Its press opens the picker card
		// (`Cast.svelte`) with the record **nominated** — §7.12's answer that only
		// a person naming the thing they want is a cast — and the card's screen row
		// is `pick`: the claim, the attach and the send in one press
		// (`hold.take` → `send_named`).
		//
		// **What is *not* on the page, said as a finding** (see the header): rilti's
		// corner door (`ScreenDoor`'s one circular `.screen-mark`) and the bar's
		// `.attach` are the *attach* door — one press joins a screen and pauses the
		// palm, and neither opens this card nor sends a record — and the corner mark
		// stands down while the bar is up (the bar's own button is the door there).
		// So the record's own press is the door a hand at a record has, and it is
		// the one driven here.
		const bound = await page.eval(`(() => {
			const b = document.querySelector("[data-cast-page]")
			if (!b) return { found: false, said: (document.querySelector(".lightbox")?.innerText || "").slice(0, 300) }
			return {
				found: true,
				disabled: !!b.disabled,
				record: b.getAttribute("data-cast-record") || "",
				kind: b.getAttribute("data-cast-kind") || "",
				act: b.getAttribute("data-cast-act") || "",
				title: b.getAttribute("title") || "",
			}
		})()`)
		add(
			"cast: the record's own press binds the record on show",
			bound.found && bound.record === track.id && bound.kind === "audio" && bound.act === "play",
			`the page's Cast press is ${bound.found ? JSON.stringify(bound) : `absent — the viewer says “${bound.said}”`}; ` +
				`the record on show is ${track.id} (${track.title})`
		)
		if (!bound.found || bound.disabled)
			throw new Error(
				`the record's own Cast press is ${bound.found ? "disabled" : "absent"} — ` +
					`${bound.found ? `the press is ${JSON.stringify(bound)}` : `the viewer says “${bound.said}”`}`
			)
		await page.eval(`document.querySelector("[data-cast-page]").click()`)
		await wait_for(page, `!!document.querySelector("[data-cast-card]")`, "the picker card", 15000)
		const nominated = await page.eval(
			`(document.querySelector("[data-cast-nomination]")?.textContent || "").trim()`
		)
		// **The card names what the press bound** (`data-cast-nomination`): a
		// nomination is the person's answer to *what*, and the picker then only
		// asks *where*. The words are the record's stored name (`ask_cast` binds
		// `media.name` — the box's word, and the card's own line, not a title).
		add(
			"cast: the picker names the record the page's press bound",
			!!nominated && nominated.includes(track.name),
			`the card's nomination reads “${nominated}”; the record's stored name is “${track.name}”`
		)
		const row = `[data-cast-screen=${JSON.stringify(SCREEN)}] .screen`
		await wait_for(page, `!!document.querySelector(${JSON.stringify(row)})`, `the picker's row for ${SCREEN}`)
		await page.eval(`document.querySelector(${JSON.stringify(row)}).click()`)
		await sleep(300)
		// **The cue as the page wrote it** — the intent the screen obeys; a red run
		// prints it, so a cast that never left the hand is told from one the screen
		// would not draw.
		// **What the hand's own card says about the cast** — a write is a ping and an
		// ask (`docs/vidni.md` §7.1): the box pings the roster and the screen asks for
		// its cue, so `cue/<device>` is never a pushed frame on either page. The
		// card's strip is where a live act is said (`data-cast-pending`), and the
		// screen's own echo is logged below once the bed lands.
		console.log(
			`[pixels]   cast: hand says “${await page.eval(`(document.querySelector("[data-cast-status]")?.textContent || "").trim()`)}”, ` +
				`the card's pending “${await page.eval(`(document.querySelector("[data-cast-strip]")?.getAttribute("data-cast-pending") || "")`)}”`
		)
		// **The screen draws while it is in front** (a background tab's frames are
		// throttled); the hand comes back before the crossing and the shot.
		await foreground(screen)
		// **Held at its head.** The corpus' tracks are two-second tones, and this
		// checkpoint is about the *bar*, not about hearing one out: the screen's own
		// transport (a control a person at the screen has) pauses the bed while it is
		// still a record, so the bed — and the record the echo names — stays for the
		// crossings below. A lone record that runs out is **cleared** by the screen
		// (§7.3: *"anything with a clock that runs out is cleared"*), so the catch
		// is polled tightly (25 ms) rather than waited for once, and a tone that ran
		// out under a slow frame is re-cast from the card's own `Cast` press — the
		// same press a person would repeat.
		const hold_at_head = async () => {
			const until = Date.now() + 20000
			for (;;) {
				const now = await screen.eval(`(() => {
					const el = document.querySelector("[data-sound]")
					const b = document.querySelector(".vidni .transport .go")
					return {
						up: !!el && !el.paused,
						time: el ? +Number(el.currentTime).toFixed(2) : -1,
						go: !!b,
						label: b?.getAttribute("aria-label") ?? "",
					}
				})()`)
				// both halves: the element is making a sound, and the screen's own
				// transport is drawn and offering `Pause` (the row reached it)
				if (now.up && now.go && now.label === "Pause") {
					await screen.eval(`document.querySelector(".vidni .transport .go").click()`)
					return now
				}
				if (Date.now() > until) return null
				await sleep(25)
			}
		}
		let held = null
		for (let tries = 1; tries <= 3 && !held; tries++) {
			held = await hold_at_head()
			// **What the room did with it** — the echo, read where the hand read it.
			const row = await echo_where((r) => r.bed?.record === track.id && r.bed?.playing === false, 4000)
			if (row?.bed?.record === track.id && row.bed.playing === false) {
				held = { ...held, row, tries }
				break
			}
			// the tone ran out before the pause landed (the room cleared itself): the
			// card's row 2 still offers `Cast` for what the hand holds — press it
			// again, exactly as a person would, and catch the new tone.
			const again = await page.eval(
				`(() => { const b = document.querySelector("[data-cast-play]"); if (!b) return false; b.click(); return true })()`
			)
			held = null
			console.log(
				`[pixels]   cast: the screen's tone ran out before the hold (window ${tries}); ` +
					`re-pressed the card's Cast ${again ? "yes" : "no"}`
			)
			if (!again) break
			await sleep(250)
		}

		// **The cast really happened**: the screen draws the record, and the echo
		// the hand reads names it — the one fact no hand can reconstruct.
		try {
			await wait_for(screen, bed_draws(track.id), "the screen playing the cast record", 25000)
		} catch (e) {
			const seen = await screen
				.eval(`({
					island: document.body.dataset.island,
					words: document.body.innerText.slice(0, 300),
					layers: [...document.querySelectorAll(".vidni .layer")].map((l) => ({
						channel: l.dataset.vidniChannel || "",
						mode: l.dataset.vidniMode || "",
						cover: l.querySelector(".cover")?.currentSrc || "",
					})),
				})`)
				.catch((why) => ({ eval: String(why) }))
			throw new Error(
				`${e.message}; echo ${JSON.stringify(page.ws_view(`stage/${SCREEN}`))}; ` +
					`screen ${JSON.stringify(seen)}`
			)
		}
		const echo = await echo_where((row) => row.bed?.record === track.id && row.bed?.playing === false)
		const layers = await screen
			.eval(`[...document.querySelectorAll(".vidni .layer")].map((l) => ({
				channel: l.dataset.vidniChannel || "",
				mode: l.dataset.vidniMode || "",
				cover: l.querySelector(".cover")?.currentSrc || "",
			}))`)
			.catch((why) => String(why))
		const errors = await screen.eval("window.__errors").catch((why) => String(why))
		const hidden = await screen.eval("document.hidden").catch(() => "?")
		console.log(
			`[pixels]   cast: on screen ${JSON.stringify(layers)}, errors ${JSON.stringify(errors)}, ` +
				`hidden ${hidden}; echo ${JSON.stringify(echo)}`
		)
		add(
			"cast: the screen's echo names the record it is holding",
			// **§7.1's row is the groups** (`{bed, show, idle, name}`): the bed names
			// a lone record with `record`, and a *list* with `kind`+`source` — so a
			// bed with a record and no `source` is this free record, not a session.
			!!echo &&
				echo.bed?.record === track.id &&
				!echo.bed?.source &&
				!echo.show &&
				echo.bed?.playing === false &&
				Number(echo.bed?.duration) > 0,
			`the echo's bed is ${JSON.stringify(echo?.bed ?? null)} (the cast record is ${track.id}, ` +
				`${track.name}); the row's show is ${JSON.stringify(echo?.show ?? null)}, its idle ` +
				`“${echo?.idle}”`
		)

		// **The card's strip is the same echo, drawn** (`data-cast-strip` /
		// `data-cast-name` / `data-cast-index`): the pick re-opened the card for its
		// one-time name question (a fresh screen has no name yet), and while the
		// hand is attached that card is the room's own words — the screen's name,
		// the bed paused under its transport, and **no session** (a free record,
		// not a list). It is closed afterwards by its own ✕, a real press: the
		// card is the choice, and the bar it leaves behind is the confirmation.
		await wait_for(page, `!!document.querySelector("[data-cast-strip]")`, "the card's strip", 15000).catch(
			() => {}
		)
		const card_strip = await page.eval(`(() => {
			const s = document.querySelector("[data-cast-strip]")
			if (!s) return null
			const text = (sel) => (s.querySelector(sel)?.textContent || "").trim()
			const card = document.querySelector("[data-cast-card]")
			return {
				name: text("[data-cast-name]"),
				clock: text("[data-cast-clock]"),
				what: text("[data-cast-what]"),
				index: s.getAttribute("data-cast-index") ?? "",
				session: s.getAttribute("data-cast-session") ?? "",
				device: card?.getAttribute("data-cast-device") ?? "",
				attached: card?.getAttribute("data-cast-attached") ?? "",
			}
		})()`)
		// The card's word for a paused screen is `cue.js::state_said`'s: `paused`
		// when a body is held past its start, *nothing playing* at `0:00` — a
		// cast paused at its head is still a cast, so the expectation is the
		// echo's own second, not a word this walk chooses.
		const card_said =
			Number(echo?.bed?.position) > 0 ? "paused" : "nothing playing"
		add(
			"cast: the card's strip names the screen and the free record on it",
			!!card_strip &&
				card_strip.attached === "true" &&
				card_strip.device === SCREEN &&
				card_strip.name === SCREEN &&
				card_strip.session === "" &&
				card_strip.what === card_said,
			`the card's strip is ${card_strip ? JSON.stringify(card_strip) : "absent (the card is not up)"}; ` +
				`the screen is ${SCREEN}, the echo's second is ${echo?.bed?.position}`
		)
		await page.eval(
			`(() => { const b = document.querySelector("[data-cast-close]"); if (b) b.click(); return !!b })()`
		)

		// ── the crossing: rilti, no reload, the hand still attached ──
		await foreground(page)
		await page.eval(cross_to(APP))
		await wait_for(
			page,
			`document.body.dataset.island === "rilti" && !!document.querySelector(".now")`,
			"rilti's bar on the cast record",
			20000
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(track.id)}`,
			"the cast record's own id in the bar",
			15000
		).catch(() => {})
		// The sleeve is a fetch, not a click: the poster rung may be a cold derive
		// behind a `202` (`@utils/media::POSTER_Q`), so it gets a moment — and a
		// bar that never draws one still reaches the assertion below, where the
		// failure is named in the bar's own words (the red proof).
		await wait_for(
			page,
			`(() => { const im = document.querySelector(".now .cover img"); return !!im && im.complete && im.naturalWidth > 0 })()`,
			"the cast record's own sleeve in the bar",
			30000
		).catch(() => {})

		const arrival_of = (url) => (page.responses ?? []).filter((r) => r.url === url).pop() ?? null
		const read = async () => {
			const facts = await page.eval(STREAM)
			if (facts?.img?.currentSrc) facts.response = arrival_of(facts.img.currentSrc)
			return facts
		}
		const bar = await read()
		const where = `“${track.name}”, cast to ${SCREEN}`
		/** An assertion that throws, collected here: a pass answers what it read.
		 *  `stream_sleeve` is the stream checkpoint's own sleeve rule — the owner's
		 *  report is the same picture in the same bar. */
		const claim = (what, fn) => {
			try {
				return fn()
			} catch (e) {
				add(what, false, e.message)
				return null
			}
		}
		const sleeve = claim(`cast: ${where}'s own sleeve is in the bar`, () =>
			stream_sleeve(bar, { id: track.id, title: track.name, where })
		)
		const m = await shoot("cast", size)
		no_overflow("cast", m)

		// **The name is the hand's own queue, looked up by id** — tonight's fold
		// (`@stores/bar::on_bar_of` + `named_in`): a screen's echo carries the record
		// and its kind and never its tags, so the bar says the page's tag for that
		// id (`ALBUMS`' “Slack Tide”, written into the file's `title` tag by
		// `rilti_seed` and carried by the shelf's queue), and the box's stored name
		// is the fallback **only** for a record this page cannot name. That
		// fallback is the file name (`02. …flac`) — the very word the owner's
		// screenshot had the bar say while the screen played another record.
		const facts = await json_at(base, token, `/kurji/kurji/${track.id}/facts`).catch(() => null)
		add(
			"cast: the bar names the record by its tag, not the box's file name",
			bar?.title === track.title &&
				bar?.title !== facts?.name &&
				bar?.title !== track.id &&
				bar?.title !== SCREEN,
			`the bar's title is “${bar?.title}”; the hand's queue holds ${track.id} as ` +
				`“${track.title}” (the file's own title tag), the facts door's stored name is ` +
				`“${facts?.name}” (the file name), the screen ${SCREEN}`
		)
		// **No queue, no claim**: the place is empty and the numbers are `0` — a
		// screen on one record has no album's place — while the faint line is the
		// record's own **album · artist** (`on_bar.local`, off the hand's queue by
		// id): never the screen's name (the old expectation), and never a session's
		// own name (`Burnout · The Pretty Reckless`, not `Favorites · rubend`).
		add(
			"cast: the bar claims no album's place, and its faint line is album · artist",
			bar?.track === track.id &&
				bar?.place_text === "" &&
				bar?.place === "" &&
				bar?.index === 0 &&
				bar?.tracks === 0 &&
				bar?.album === "" &&
				bar?.line === `${night.title} · ${ARTIST}`,
			`the bar says “${bar?.title}” (data-track “${bar?.track}”), place “${bar?.place_text}” ` +
				`(data-place “${bar?.place}”), queue hooks ${bar?.index} of ${bar?.tracks} of ` +
				`“${bar?.album}”, and its faint line “${bar?.line}” — the record's own ` +
				`“${night.title} · ${ARTIST}” from the hand's queue (the screen is ${SCREEN})`
		)
		// **The clock is the echo's**, not the paused hand element's: the screen's
		// row is the one the bar reads, and the paused cast keeps the record on it.
		add(
			"cast: the clock is the screen's echo, not the hand's paused element",
			/^\d+:\d{2} \/ \d+:\d{2}$/.test(bar?.clock ?? "") &&
				bar?.duration === Math.round(Number(echo?.bed?.duration)) &&
				bar?.duration > 0 &&
				Math.abs((bar?.position ?? -99) - Number(echo?.bed?.position)) <= 3 &&
				bar?.playing === String(echo?.bed?.playing),
			`the bar's clock reads “${bar?.clock}” (hooks ${bar?.position}s of ${bar?.duration}s, ` +
				`playing “${bar?.playing}”), the echo's bed ${echo?.bed?.position}s of ` +
				`${echo?.bed?.duration}s (playing ${echo?.bed?.playing}), the hand's own element is ` +
				`paused ${bar?.element?.paused}`
		)

		// **The red proof**: drop the echo's record and the bar has no id — so no
		// sleeve — and the assertion above fails by name. The blank bar below is
		// that state, run through the same rule.
		let red = null
		try {
			stream_sleeve({ ...bar, track: "", picture: false, img: null, blank: true }, {
				id: track.id,
				title: track.name,
				where,
			})
		} catch (e) {
			red = e.message
		}
		add(
			"cast: red proof — without the echo's record the sleeve has no src",
			(red ?? "").includes("the sleeve has no src"),
			`the blank bar's sleeve assertion said “${red}”`
		)

		keep("cast", {
			screen: SCREEN,
			record: { id: track.id, name: track.name, title: track.title },
			press: bound,
			nominated,
			hold: held && {
				tries: held.tries ?? 1,
				paused_at: held.time,
				echo: { position: held.row?.bed?.position, playing: held.row?.bed?.playing },
			},
			ring: ring_ink && {
				tries: ring_ink.tries,
				delta_ms: 300,
				played: [ring_ink.first.played, ring_ink.second.played],
				fact: [ring_ink.first.fact, ring_ink.second.fact],
				pose: "ring",
			},
			card: card_strip,
			echo: echo && {
				row: echo,
				record: echo.bed?.record ?? "",
				session: echo.bed?.source ?? "",
				index: echo.bed?.index,
				position: echo.bed?.position,
				duration: echo.bed?.duration,
				playing: echo.bed?.playing,
				at: echo.bed?.at,
			},
			sleeve,
			name: { title: bar?.title, tag: track.title, facts: facts?.name ?? null, screen: SCREEN },
			bar: {
				clock: bar?.clock,
				line: bar?.line,
				place: bar?.place,
				index: bar?.index,
				tracks: bar?.tracks,
				album: bar?.album,
				box: bar?.bar,
				viewport: bar?.viewport,
			},
			red_proof: red,
			shots: { bar: m.named[".now"], cover: m.named[".now .cover"] },
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("cast", false, e.message.split("\n")[0])
	}

	if (bad.length) throw new Error(`rilti-albums cast, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}

/** **The panel as drawn**, in one ask: the body's box and its two section
 *  lines, the wave's box / columns / played ink / head, every queue row and the
 *  empty tail's sentence, the door when one stands, and the bar's own hooks
 *  (`data-position`/`data-duration`) beside the element's clock — the numbers a
 *  picture cannot carry.
 *
 *  **Two of those numbers are the rebuild's** (`Waveform.svelte`, tonight): the
 *  played fraction is published as `data-played` on the scrub region, six decimals
 *  of the fraction the ink is *drawn* at — on the strip the `<svg>` itself *is*
 *  the scrub region, on the dial it is the ring's grip `<g>`, so the read is the
 *  same `[data-scrub][data-played]` in both poses and the old clip `<rect>` whose
 *  width this walk used to divide is gone. The *paint* is the same law in both
 *  poses since §12.19 — **one dash on a mask**, the strip's across the band and
 *  the dial's round the rim — read as `1 − dashoffset / dasharray`. The head is one
 *  fixed mark, and where it stands is read off the one number a frame writes: the
 *  dial's a `rotate(...)`, the strip's its own `x1` (a paint, which no engine
 *  rounds to a pixel — the reason it is not a transform).
 *
 *  **The slider's own numbers** (`aria-valuenow`/`aria-valuemax`) are read too —
 *  they are the ring's legal contract — but they are **whole seconds**: on this
 *  corpus' two-second tones that is a half-track granularity, so they are their own
 *  fact, never the drawn fraction. */
const PANEL = `(() => {
	const now = document.querySelector(".now")
	const body = now?.querySelector(".body")
	if (!body) return { open: false }
	const box = (el) => {
		if (!el) return null
		const r = el.getBoundingClientRect()
		return { x: +r.x.toFixed(1), y: +r.y.toFixed(1), w: +r.width.toFixed(1), h: +r.height.toFixed(1) }
	}
	const text = (el) => (el?.textContent || "").trim().replace(/\\s+/g, " ")
	const css = (el) => {
		if (!el) return null
		const s = getComputedStyle(el)
		return { size: +Number.parseFloat(s.fontSize).toFixed(2), weight: s.fontWeight, color: s.color }
	}
	const wave = body.querySelector(".wave")
	const floor = wave?.querySelector(".floor")
	const svg = floor?.querySelector("svg")
	const quiet = svg?.querySelector("path.quiet")
	const nums = (quiet?.getAttribute("d") || "").match(/-?[0-9.]+/g) || []
	const ys = nums.filter((_, i) => i % 2 === 1).map(Number)
	// **which pose the panel wears** ('docs/ui/rilti.md' §11.1): the strip's svg is
	// '.bar', the dial's '.dial' — the component's own names.
	const dial = !!svg?.classList.contains("dial")
	// **the played fraction, both poses**: the component's published hook rides the
	// scrub region in both ('<svg>' on the strip, '<g>' on the ring) — the exact
	// number the drawing is painted at, which the rounded 'aria' pair is not.
	const scrub = wave?.querySelector("[data-scrub][data-played]")
	const played = scrub?.dataset.played != null ? Number(scrub.dataset.played) : null
	// …and the paint itself: **both poses paint their played stretch as one dash on
	// a mask** — the strip's across the band ('line.window'), the dial's round the
	// rim ('circle.swept') — so the drawn fraction is '1 − dashoffset / dasharray'
	// in either ('docs/ui/rilti.md' §12.19). A clip would be the wrong read: its
	// edge is rounded to whole device pixels and it cannot say what fraction it cut.
	const stencil = svg?.querySelector("mask .window, mask .swept")
	const dash_len = Number(stencil?.getAttribute("stroke-dasharray"))
	const dash_off = Number(stencil?.getAttribute("stroke-dashoffset"))
	const ink_fraction = dash_len > 0 ? +(1 - dash_off / dash_len).toFixed(3) : null
	const vb = (svg?.getAttribute("viewBox") || "").split(/\\s+/).map(Number)
	const head = svg?.querySelector("line.head")
	// **where the head is drawn**, off the one number a frame writes: the strip's
	// line is moved by its own 'x1' (drawing units, over the viewBox's width), the
	// dial's is turned by 'rotate(f · 360deg)'. Reading either is reading the same
	// fraction. The strip's 'x1' is tried second on purpose: the dial's head keeps a
	// fixed x1="0" beside its rotation, so the rotation is the word when it is there.
	const head_style = head?.getAttribute("style") || ""
	const head_x = Number(head?.getAttribute("x1"))
	const turn_at = head_style.indexOf("rotate(")
	const head_fraction =
		turn_at >= 0
			? +(Number.parseFloat(head_style.slice(turn_at + 7)) / 360).toFixed(3)
			: vb.length === 4 && vb[2] > 0 && Number.isFinite(head_x)
				? +(head_x / vb[2]).toFixed(3)
				: null
	const el = document.querySelector("[data-sound]")
	const head_btn = now.querySelector("button.what")
	const queue = body.querySelector("ol.queue")
	return {
		open: true,
		bar: {
			playing: now.dataset.playing,
			track: now.dataset.track,
			index: Number(now.dataset.index),
			tracks: Number(now.dataset.tracks),
			album: now.dataset.album,
			position: Number(now.dataset.position),
			duration: Number(now.dataset.duration),
			place: now.dataset.place,
		},
		element: el && {
			paused: el.paused,
			time: +Number(el.currentTime).toFixed(2),
			duration: +Number(el.duration).toFixed(2),
			src: el.currentSrc || el.getAttribute("src") || "",
		},
		head_btn: head_btn && {
			label: head_btn.getAttribute("aria-label"),
			expanded: head_btn.getAttribute("aria-expanded"),
			box: box(head_btn),
		},
		body: box(body),
		strip: box(now.querySelector(".strip")),
		list: box(body.querySelector(".list")),
		wave: {
			box: box(wave),
			floor: box(floor),
			svg: box(svg),
			dial,
			view: vb.length === 4 ? { w: vb[2], h: vb[3] } : null,
			ends: [...(wave?.querySelectorAll(".end") || [])].map(text),
			end_css: [...(wave?.querySelectorAll(".end") || [])].map(css),
			risen: !!quiet?.classList.contains("risen"),
			points: ys.length,
			y: ys.length
				? {
						min: +Math.min(...ys).toFixed(2),
						max: +Math.max(...ys).toFixed(2),
						distinct: new Set(ys.map((y) => y.toFixed(2))).size,
					}
				: null,
			played,
			// the played window's own transform, as the fraction it draws
			ink: ink_fraction,
			head: head
				? {
						// the one number a frame writes: 'x1' in the drawing's own units on
						// the strip, 'rotate(f · 360deg)' on the dial, read back as the
						// fraction it stands at
						mark: head_style || "x1=" + head.getAttribute("x1"),
						fraction: head_fraction,
						y1: +Number(head.getAttribute("y1")).toFixed(2),
						y2: +Number(head.getAttribute("y2")).toFixed(2),
					}
				: null,
			aria: svg
				? {
						label: svg.getAttribute("aria-label"),
						max: svg.getAttribute("aria-valuemax"),
						now: svg.getAttribute("aria-valuenow"),
					}
				: null,
		},
		sections: [...body.querySelectorAll("h2.section")].map(text),
		queue: [...body.querySelectorAll("ol.queue > li")].map((li) => ({
			on: li.classList.contains("on"),
			past: li.classList.contains("past"),
			no: text(li.querySelector(".no")),
			mark: !!li.querySelector(".no svg"),
			title: text(li.querySelector(".title")),
			time: text(li.querySelector(".time")),
			box: box(li),
			// **the one new press** (§11.2): '＋ Play next', a sibling of the row's own
			// play button — its box and its own name
			next: li.querySelector(".next")
				? { ...box(li.querySelector(".next")), label: li.querySelector(".next").getAttribute("aria-label") }
				: null,
		})),
		// **the panel's own ink references** (§11.4): one live element per token in
		// this state — a row's title is '--text-main', the head's name '--text-bright',
		// a section line '--text-muted'. The clocks are asserted against these.
		ink: {
			main: css(body.querySelector("ol.queue > li:not(.on) .title")),
			bright: css(now.querySelector(".what strong")),
			muted: css(body.querySelector("h2.section")),
		},
		nothing: text(body.querySelector("p.nothing")) || null,
		tail: [...body.querySelectorAll("ul.tail > li")].map((li) => ({
			title: text(li.querySelector(".title")),
			over: text(li.querySelector(".over")),
			drop: !!li.querySelector(".drop"),
		})),
		foot: body.querySelector(".foot .toward")
			? { text: text(body.querySelector(".foot .toward")), box: box(body.querySelector(".foot .toward")) }
			: null,
		focused: document.activeElement === svg,
		// **the queue's own box numbers** (§11.3): the scroller's content against its
		// box — the fact the old frame failed on ('421 in 395') — and the list's own
		// height, so a reader can see the ninth row's box end inside it
		scroll: (() => {
			const list = body.querySelector(".list")
			const queue = body.querySelector("ol.queue")
			if (!list) return null
			return {
				scrollH: list.scrollHeight,
				clientH: list.clientHeight,
				contentH: queue ? +queue.getBoundingClientRect().height.toFixed(2) : null,
			}
		})(),
		viewport: { w: innerWidth, h: innerHeight },
		doc: { scrollW: document.documentElement.scrollWidth, clientW: document.documentElement.clientWidth },
	}
})()`

/**
 * **The bar's open panel** — the `panel` unit (`--only panel`).
 *
 * The owner's gap: the Rilti redesign's biggest new surface is the player the
 * bar grows into (`Bar.svelte`'s `{#if open && own && queue_item}` body), and
 * the pixel walk had never opened it — `grep "panel\|aria-expanded"` found
 * nothing here. This unit plays the album from the app itself (the card's ▶,
 * the road `play` takes), pauses it on the bar's own ❚❚ — the corpus' tones
 * are two seconds, and this unit is about the panel, not about hearing the
 * album out — then presses the bar's head and reads the panel it opens.
 *
 * Five things are asserted, each one a fact a picture cannot carry:
 *
 *   1. **the panel is up**: `.now .body` exists, its head says *Close the
 *      player*, both section lines say *What's on* and *After this*, and the
 *      one `li.on` in the queue is the record the bar's `data-track` names;
 *   2. **the wave is a face, not a hairline**: the strip's path wears the
 *      component's `risen` class (its own word that `peaks_of` answered) and
 *      its many columns stand off the floor the empty payload would draw;
 *   3. **the seek moves the head**: a real press 60% across the wave's own box
 *      puts `data-position` and the element's `currentTime` at 60% of the
 *      track, and the **played ink** (`data-played`, the fraction the drawing
 *      is painted at) with the head's own transform at 0.6 of the strip — at
 *      both sizes;
 *   4. **the empty tail says so**: nothing is ever queued behind the album, so
 *      *After this* draws *Then it ends — the album runs out.* and no rows;
 *   5. **the keyboard is a hand**: `Home` puts the head at 0:00 and
 *      `ArrowRight` steps it (5 s, clamped to this corpus' two-second track's
 *      end), moving the element too, not only the hook;
 *   6. **the drawing runs between the clock's ticks**: with the sound playing,
 *      two reads of `data-played` 300 ms apart differ while the rounded second
 *      (`data-position`) does not — the rebuild's whole reason (`@utils/ink`);
 *      and with the sound paused the same pair is bit-identical. Both read under
 *      the harness's `prefers-reduced-motion: reduce`, because the advance is
 *      the sound's data, not an entrance, and must survive it. The **ring**
 *      pose is asserted in `drive_cast` (the shell's player there is the dial).
 *
 * It shoots the panel at rest and mid-seek, and once more in dark
 * (`prefers-color-scheme: dark`, replacing the harness's reduced-motion set for
 * the one frame and restoring it after) — the redesign had never been looked at
 * in the owner's own scheme.
 */
async function drive_panel(page, size, shoot, ctx = {}) {
	const { base, token, corpus } = ctx
	if (!base || !token) throw new Error("rilti-albums needs the stack's base and the lane's token")
	const night = corpus?.albums?.[0]
	if (!night || !Array.isArray(night.tracks) || !night.tracks.length)
		throw new Error("the panel unit needs its seeded corpus — shoot.mjs seeds it")
	const evidence = ctx.evidence ?? (() => {})
	const bad = []
	const add = (what, ok, said) => {
		if (ok) return
		bad.push(`${what} — ${said}`)
		console.log(`[pixels] FAIL ${what} — ${said}`)
	}
	const keep = (checkpoint, numbers) => evidence(`${checkpoint}-${size.name}`, numbers)
	const no_overflow = (checkpoint, m) =>
		add(
			`${checkpoint}: no_overflow`,
			m.doc.overflowX <= 1,
			`documentElement scrollWidth ${m.doc.scrollW} vs clientWidth ${m.doc.clientW} ` +
				`(overflow ${m.doc.overflowX})`
		)

	/** The drill to the album's own card, the two taps `play` takes. */
	const into_artist = async (name = ARTIST) => {
		await page.click_expr(lens("Artists"))
		await wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === "artists"`,
			"the Artists level"
		)
		await wait_for(page, `!!${card_of(name)}`, `the “${name}” card`)
		await page.click_expr(`${card_of(name)}.querySelector(".open")`)
		await wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === "albums"`,
			"the artist's albums"
		)
	}
	/** **Take the hand off the glass** before a picture (the walk's own rule): a
	 *  CDP press leaves the pointer where it pressed, and a hover is a state. */
	const rest = () =>
		page.cmd("Input.dispatchMouseEvent", {
			type: "mouseMoved",
			x: size.width - 3,
			y: Math.round(size.height / 2),
		})

	let dark = false
	try {
		await page.set_viewport(size)
		await page.goto(`${base}${APP}`)
		await wait_for(page, `!!document.querySelector(".rilti .tabs .lens")`, "the listening's own screen")
		await page.settle()

		// ── the album, on this hand's own element ──
		await into_artist()
		await wait_for(page, `!!${card_of(night.title)}`, `the “${night.title}” card`)
		await page.click_expr(`${card_of(night.title)}.querySelector(".play")`)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the album to play",
			15000
		)
		// **The corpus' tones are two seconds**, and the panel cannot be read
		// while the queue moves under it: the bar's own ❚❚ pauses the album on
		// its first record (a real press). Every number below is then still until
		// this unit moves it — a seek, a key — so "the press moved the head" is
		// a difference this unit made, never the clock's own ticking.
		await page.click_expr(act("Pause"))
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "false"`,
			"the bar's pause",
			10000
		)
		const paused = await page.eval(QUEUE)
		const track = night.tracks.find((t) => t.id === paused.track)
		if (!track) throw new Error(`the bar holds ${paused.track}, not a track of “${night.title}”`)

		// ── the head, pressed: the panel ──
		await page.click_expr(`document.querySelector(".now button.what")`)
		await wait_for(page, `!!document.querySelector(".now .body")`, "the bar's panel", 10000)
		// The face is a fetch: `peaks_of` answers one ask per record, and the strip
		// draws the hairline until it lands (`@utils/peaks`' own fallback). Waited
		// for, never assumed — the assertion below is about the face. **Both poses**:
		// the strip's own word is `risen`; the dial has no such class (it is drawn
		// from the ring's points), so its word is the rim leaving the floor radius
		// (`FLOOR` 0.06 puts an empty payload at 64 + 26 × 0.06 ≈ 65.6, a real one out
		// toward 90).
		await wait_for(
			page,
			`(() => {
				const svg = document.querySelector(".now .body .wave .floor svg")
				if (!svg) return false
				const quiet = svg.querySelector("path.quiet")
				if (!quiet) return false
				if (!svg.classList.contains("dial")) return quiet.classList.contains("risen")
				const nums = (quiet.getAttribute("d") || "").match(/-?[0-9.]+/g) || []
				let far = 0
				for (let i = 0; i + 1 < nums.length; i += 2)
					far = Math.max(far, Math.hypot(Number(nums[i]), Number(nums[i + 1])))
				return far > 70
			})()`,
			"the wave's peaks to answer",
			20000
		).catch(() => {})
		await page.settle(320)
		await rest()
		await page.settle(160)
		const open = await page.eval(PANEL)
		if (!open.open) throw new Error("the bar's panel did not open (`.now .body` is absent)")

		// ── 1. the panel is up, and it is the queue's own record ──
		add(
			"panel: the head opens the player, and both section lines say their words",
			open.head_btn?.expanded === "true" &&
				open.head_btn?.label === "Close the player" &&
				JSON.stringify(open.sections) === JSON.stringify(["What's on", "After this"]),
			`the head's aria-expanded “${open.head_btn?.expanded}”, its label “${open.head_btn?.label}”; ` +
				`the section lines read ${JSON.stringify(open.sections)}`
		)
		add(
			"panel: the record that is on is the one the bar names",
			open.queue.length === night.tracks.length &&
				open.queue.filter((r) => r.on).length === 1 &&
				open.queue.find((r) => r.on)?.title === track.title &&
				open.queue.find((r) => r.on)?.mark === true,
			`the queue draws ${open.queue.length} rows (the album's ${night.tracks.length}); the one on is ` +
				`“${open.queue.find((r) => r.on)?.title}” with the mark ${open.queue.find((r) => r.on)?.mark}; ` +
				`the bar's data-track is ${paused.track}, “${track.title}”`
		)

		// ── 2. the face, and the box the design gives it ──
		// **§11.1's one decision**: the strip on the hand (250×104 of drawing, the box
		// the peaks are stretched into, and a thumb seeking across a rectangle), the
		// dial at the desk (319×319, the column that was the dead third, its hollow
		// holding the two clocks and no transport). The strip's own discriminator that
		// `peaks_of` answered is its `risen` class; on the dial the real fact is the
		// hollow — its two `.end` clocks inside the ring — with the rim's points.
		const H = open.wave.view?.h ?? 0
		const face_ok = open.wave.dial
			? open.wave.points >= 100 && open.wave.ends.length === 2
			: open.wave.risen && open.wave.points >= 100 && !!open.wave.y && H - open.wave.y.min > H * 0.05
		add(
			"panel: the wave is a face from the record's own peaks, not the hairline",
			face_ok,
			`the ${open.wave.dial ? "dial" : "strip"} draws ${open.wave.points} points, its two ends ` +
				`${JSON.stringify(open.wave.ends)}; the strip's y ${JSON.stringify(open.wave.y)} of the ` +
				`${H}-unit box (the flat hairline a face with no payload falls back to sits at ` +
				`y ${+(H * 0.94).toFixed(1)}); its path wears the risen class ${open.wave.risen}, ` +
				`and the face's box is ${JSON.stringify(open.wave.svg)}`
		)
		add(
			"panel: the face's box is the designed one",
			open.wave.dial
				? Math.abs(open.wave.floor.w - 319) <= 1 &&
					Math.abs(open.wave.floor.h - 319) <= 1 &&
					open.wave.floor.x > open.body.x + open.body.w / 2
				: Math.abs(open.wave.floor.w - 250) <= 1.5 && Math.abs(open.wave.floor.h - 104) <= 1.5,
			`the ${open.wave.dial ? "dial" : "strip"}'s box is ${JSON.stringify(open.wave.floor)} ` +
				`(designed ${open.wave.dial ? "319×319, in the column that was the dead third" : "250×104"})`
		)
		// **§11.4's rule**: a number a person seeks by is `--text-main` or brighter,
		// never the muted ink (4.24:1) the old `.end` wore. The panel has one live
		// reference for each token in this state — a row's title is `--text-main`, the
		// head's name `--text-bright`, a section line `--text-muted` — so the check is
		// the relation the table states, and it moves with the palette.
		const ends = open.wave.end_css
		const ink_ref = open.ink
		const clocks_ok = open.wave.dial
			? ends.length === 2 &&
				Math.abs(ends[0].size - 21.85) <= 0.3 &&
				ends[0].weight === "600" &&
				ends[0].color === ink_ref.bright.color &&
				Math.abs(ends[1].size - 18.05) <= 0.3 &&
				ends[1].weight === "400" &&
				ends[1].color === ink_ref.main.color
			: ends.length === 2 &&
				ends.every((e) => Math.abs(e.size - 16.15) <= 0.3) &&
				ends[0].weight === "600" &&
				ends[1].weight === "400" &&
				ends.every((e) => e.color === ink_ref.main.color) &&
				ends.every((e) => e.color !== ink_ref.muted.color)
		add(
			"panel: both clocks are 16.15 px or bigger and --text-main or brighter",
			clocks_ok,
			`the clocks are ${JSON.stringify(ends)} (designed ${open.wave.dial ? "21.85 px 600 / 18.05 px" : "16.15 px each"}); ` +
				`--text-main is ${ink_ref.main.color}, --text-bright ${ink_ref.bright.color}, ` +
				`a caption's --text-muted ${ink_ref.muted.color}`
		)

		// ── 2b. the queue: nine whole records on the hand, two columns at the desk ──
		const q = open.queue
		const last_row = q[q.length - 1]?.box
		// the house's floor is `2.6rem` — 44.2 px at a 390 hand, 49.4 at a 1600 desk
		const rows_tall = q.every((r) => r.box && r.box.h >= 44 && r.box.h <= 50)
		if (open.wave.dial) {
			// §11.3: `columns: 2` on the same list — 1–5 down the left, 6–9 down the
			// right, each column 435 px, the two tops level (column-major reads in queue
			// order).
			const left = q[0]?.box
			const right = q[5]?.box
			add(
				"panel: the desk's queue is two columns of 435",
				rows_tall &&
					!!left &&
					!!right &&
					Math.abs(left.w - 435) <= 4 &&
					Math.abs(right.w - 435) <= 4 &&
					right.x > left.x + 400 &&
					Math.abs(right.y - left.y) <= 1,
				`row 1 ${JSON.stringify(left)}, row 6 ${JSON.stringify(right)} — want two 435-wide ` +
					`columns, column-major and level; the rows are ${q.map((r) => r.box?.h).join(", ")} tall`
			)
		} else {
			// **the number this slice is about**: nine records whole in the box, and the
			// ninth's own box inside the scroller's — `queue scrollHeight 421 vs
			// clientHeight 395` was the frame that failed, and its row 9 was cut by the
			// box's edge.
			const pitch = q.length > 1 ? q[1].box.y - q[0].box.y : 0
			add(
				"panel: nine records fit whole, and the ninth is not cut",
				q.length === 9 &&
					rows_tall &&
					Math.abs(pitch - 46) <= 1 &&
					!!open.scroll &&
					open.scroll.scrollH <= open.scroll.clientH + 1 &&
					!!open.list &&
					!!last_row &&
					last_row.y + last_row.h <= open.list.y + open.list.h + 0.5,
				`the queue's content is ${open.scroll?.scrollH} in a ${open.scroll?.clientH} box ` +
					`(${open.scroll?.contentH} px of rows; was 421 in 395); row 9 ends at ` +
					`${last_row ? +(last_row.y + last_row.h).toFixed(1) : "?"}, the ` +
					`list at ${open.list ? +(open.list.y + open.list.h).toFixed(1) : "?"}; the rows are ` +
					`${q.map((r) => r.box?.h).join(", ")} tall at a ${+pitch.toFixed(1)} px pitch`
			)
		}
		add(
			"panel: every row carries its own ＋ Play next",
			q.every((r) => r.next && r.next.w >= 44 && r.next.h >= 44 && r.next.w <= 50 && r.next.label === "Play next"),
			`the ＋ presses are ${JSON.stringify(q.map((r) => (r.next ? [r.next.w, r.next.h, r.next.label] : null)))}`
		)

		await rest()
		const m = await shoot("panel", size)
		no_overflow("panel", m)

		// ── 3. the seek, as the pose's own gesture ──
		// The strip: a press 60% across its own box, mid-height (its `pointerdown`
		// reads `clientX`). The dial: a press on the band's middle, 60% of the way
		// round from 12 o'clock (`turn_at`'s own arithmetic) — `r = 0.786 · w/2`, which
		// is `(R + IN) / 2 = 77` of the 196-unit viewBox, the band's own centre.
		const box = open.wave.svg
		const want = 0.6 * (open.bar.duration || 0)
		const tol = Math.max(0.5, 0.3 * (open.bar.duration || 0))
		const press = open.wave.dial
			? (() => {
					const r = 0.786 * (box.w / 2)
					return {
						x: box.x + box.w / 2 + Math.sin(0.6 * 2 * Math.PI) * r,
						y: box.y + box.h / 2 - Math.cos(0.6 * 2 * Math.PI) * r,
					}
				})()
			: { x: box.x + box.w * 0.6, y: box.y + box.h / 2 }
		await page.click_at(press.x, press.y)
		await wait_for(
			page,
			`(() => {
				const n = document.querySelector(".now")
				if (!n) return false
				return Math.abs(Number(n.dataset.position) - ${want}) <= ${tol}
			})()`,
			"the panel's seek to 60%",
			5000
		).catch(() => {})
		const seeked = await page.eval(PANEL)
		add(
			"panel: a press at 60% moves the head to 60%",
			Math.abs(seeked.bar.position - want) <= tol &&
				Math.abs((seeked.wave.played ?? -1) - 0.6) <= 0.05 &&
				Math.abs((seeked.wave.ink ?? -1) - 0.6) <= 0.05 &&
				Math.abs((seeked.wave.head?.fraction ?? -1) - 0.6) <= 0.05 &&
				Math.abs((seeked.element?.time ?? -99) - want) <= tol &&
				seeked.element?.paused === true,
			`the press landed at ${JSON.stringify({ x: +press.x.toFixed(1), y: +press.y.toFixed(1) })} ` +
				`of the wave's box ${JSON.stringify(box)}; the bar's clock is ${seeked.bar.position}s of ` +
				`${seeked.bar.duration}s (want ${want}s ± ${tol}), the played ink is ` +
				`${seeked.wave.played} of the ${open.wave.dial ? "dial" : "strip"} (data-played, want 0.6) ` +
				`and the face's own paint draws ${seeked.wave.ink}, the head stands at ` +
				`${seeked.wave.head?.fraction} of it (its ${seeked.wave.head?.mark ?? "(none)"}), the ` +
				`element is at ${seeked.element?.time}s (paused ${seeked.element?.paused})`
		)
		// **the slider's own numbers** (§11.5's edit, honestly): `aria-valuenow`/
		// `max` are the ring's legal contract at both poses, but the component rounds
		// them to whole seconds — on this corpus' two-second tones that is a
		// half-track granularity, so the fact asserted is that they name this track's
		// length and the second the head is in (not the drawn fraction above, which is
		// exact).
		add(
			"panel: the seek surface is a slider naming the track's own seconds",
			seeked.wave.aria?.label === "seek" &&
				+seeked.wave.aria.max === Math.round(seeked.bar.duration) &&
				Math.abs(+seeked.wave.aria.now - want) <= 0.5,
			`the slider says aria-valuenow ${seeked.wave.aria?.now} of ${seeked.wave.aria?.max} ` +
				`("${seeked.wave.aria?.label}"); the bar's clock is ${seeked.bar.position}s of ` +
				`${seeked.bar.duration}s — whole seconds by the component's own spelling, so ± 0.5 s`
		)
		await rest()
		// The bar's top hairline draws the same position a second time and it
		// transitions (`Bar.svelte`'s 0.25s width): let it land before the frame,
		// or the picture says one fraction while the wave says another.
		await page.settle(300)
		const m2 = await shoot("panel-seek", size)
		no_overflow("panel-seek", m2)

		// ── 4. the empty tail's own sentence ──
		add(
			"panel: an empty tail says the album runs out",
			open.nothing === "Then it ends — the album runs out." && open.tail.length === 0,
			`*After this* draws ${open.tail.length} row(s), and the sentence reads “${open.nothing}”`
		)

		// ── 4b. the one new press: ＋ Play next writes *After this*, ✕ is the undo ──
		// **§11.2's reason**: the panel is the only place the tail is visible, so the
		// tail must be writable from it — otherwise *After this* is a section written by
		// a menu two places away. The press is the row's own `＋`, a sibling of the play
		// button; at the desk it is drawn on the row's hover, so the pointer is taken
		// there first, the way a mouse reaches it.
		const first_next = open.queue[0]?.next
		if (first_next) {
			await page.cmd("Input.dispatchMouseEvent", {
				type: "mouseMoved",
				x: first_next.x + first_next.w / 2,
				y: first_next.y + first_next.h / 2,
			})
			await page.settle(200)
		}
		await page.click_at(first_next.x + first_next.w / 2, first_next.y + first_next.h / 2)
		await wait_for(
			page,
			`!!document.querySelector(".now .body ul.tail > li")`,
			"the row's ＋ Play next to land in the tail",
			5000
		).catch(() => {})
		const queued_up = await page.eval(PANEL)
		const first_row = open.queue[0]
		add(
			"panel: ＋ Play next puts the record in After this",
			queued_up.tail.length === 1 &&
				queued_up.tail[0].title === first_row?.title &&
				queued_up.tail[0].over === night.title &&
				/\+ 1$/.test(queued_up.bar.place),
			`*After this* draws ${queued_up.tail.length} row(s): ${JSON.stringify(queued_up.tail)} — ` +
				`pressed on “${first_row?.title}” of “${night.title}”; the bar's place reads ` +
				`“${queued_up.bar.place}” (want “1 of ${night.tracks.length} + 1”)`
		)
		await page.click_expr(`document.querySelector(".now .body ul.tail > li .drop")`)
		await wait_for(
			page,
			`!!document.querySelector(".now .body p.nothing")`,
			"the tail row's ✕ to drop it",
			5000
		).catch(() => {})
		const dropped = await page.eval(PANEL)
		add(
			"panel: the tail's ✕ is the undo of the same press",
			dropped.tail.length === 0 &&
				dropped.nothing === "Then it ends — the album runs out." &&
				!/\+ 1$/.test(dropped.bar.place),
			`after the ✕ *After this* draws ${dropped.tail.length} row(s), says “${dropped.nothing}”, ` +
				`and the bar's place reads “${dropped.bar.place}”`
		)

		// ── the owner's own scheme: the same panel in dark ──
		// The harness emulates `prefers-reduced-motion` only, and a later
		// `setEmulatedMedia` replaces the whole set — so the dark call carries the
		// harness's own feature back in, and the restore is that set again (not the
		// browser's default).
		const emulate = (scheme) =>
			page.cmd("Emulation.setEmulatedMedia", {
				features: [
					{ name: "prefers-reduced-motion", value: "reduce" },
					...(scheme ? [{ name: "prefers-color-scheme", value: scheme }] : []),
				],
			})
		dark = true
		await emulate("dark")
		await page.settle(320)
		const dark_open = await page.eval(PANEL)
		const colors = await page.eval(`(() => {
			const cs = (sel) => {
				const el = document.querySelector(sel)
				if (!el) return null
				const s = getComputedStyle(el)
				return { color: s.color, background: s.backgroundColor, stroke: s.stroke, opacity: s.opacity }
			}
			return {
				body: cs(".now .body"),
				now: cs(".now"),
				section: cs(".now .body h2.section"),
				end: cs(".now .body .wave .end"),
				title: cs(".now .body .queue .title"),
				quiet: cs(".now .body .wave svg path.quiet"),
			}
		})()`)
		await rest()
		const m3 = await shoot("panel-dark", size)
		no_overflow("panel-dark", m3)
		await emulate(null)
		dark = false
		await page.settle(200)

		// ── 5. the keyboard is a hand too ──
		const focused = await page.eval(
			`(() => { const svg = document.querySelector(".now .body .wave .floor svg"); if (!svg) return false; svg.focus(); return document.activeElement === svg })()`
		)
		add("panel: the wave takes the keyboard", focused === true, `focus() landed on the wave: ${focused}`)
		await page.key("Home", { code: "Home", keyCode: 36 })
		await wait_for(
			page,
			`Number(document.querySelector(".now")?.dataset.position) === 0`,
			"Home to put the head at 0:00",
			5000
		).catch(() => {})
		const home = await page.eval(PANEL)
		const step = Math.min(5, home.bar.duration)
		await page.key("ArrowRight", { code: "ArrowRight", keyCode: 39 })
		await wait_for(
			page,
			`(() => {
				const n = document.querySelector(".now")
				if (!n) return false
				const p = Number(n.dataset.position)
				return p > 0 && Math.abs(p - ${step}) <= 1
			})()`,
			"ArrowRight to step the head",
			5000
		).catch(() => {})
		const stepped = await page.eval(PANEL)
		add(
			"panel: Home then ArrowRight steps the head (5 s, clamped to the track's end)",
			home.bar.position === 0 &&
				stepped.bar.position > home.bar.position &&
				Math.abs(stepped.bar.position - step) <= 1 &&
				Math.abs((stepped.element?.time ?? -99) - step) <= 1 &&
				Math.abs((stepped.wave.played ?? -1) - 1) <= 0.05 &&
				Math.abs((stepped.wave.ink ?? -1) - 1) <= 0.05 &&
				Math.abs((stepped.wave.head?.fraction ?? -1) - 1) <= 0.05,
			`Home put the bar at ${home.bar.position}s of ${home.bar.duration}s; ArrowRight left it at ` +
				`${stepped.bar.position}s (want ${step}s: this corpus' two-second track clamps the 5 s step ` +
				`to its end), the element at ${stepped.element?.time}s, the played ink ` +
				`${stepped.wave.played} of the strip (want 1) and the head at ${stepped.wave.head?.fraction}`
		)

		// ── 6. the drawing clock: the ink runs between the clock's ticks ──
		//
		// **The whole reason the face was rebuilt** (`@utils/ink`). `position` is a
		// sample — the shell's one element reports it a handful of times a second —
		// and a face painted straight from it steps a second at a time, which is the
		// owner's bug. Tonight's face advances the *drawing* from the sample's own
		// instant, at the frame rate, and never writes the fact back. Only a reading
		// taken twice can prove it, so this is the lane's own cell: two reads of
		// `data-played` 300 ms apart must **differ while `data-position` — the floored
		// second the bar says — does not**. The window is placed honestly, not found
		// by luck: the corpus' tones are 2 s and run through two seconds, so the
		// pair starts just after a tick (a change of `data-position`) and the next
		// tick is a whole second off — 300 ms of headroom on a 2 s track. A window
		// that happens to straddle a tick is re-taken from 0:00, and the evidence
		// says how many tries it took.
		//
		// **Under `prefers-reduced-motion: reduce`**, which the harness sets on every
		// page for stable layout (`cdp.mjs`): the advance is the sound's *data*, not
		// an entrance, and `Waveform` says so explicitly — the reduce switch takes
		// the rise and the fades, never the played ink. So both cells below run in the
		// lane's default media and are the proof that the ink moves there.
		//
		// (The **ring** pose is the same face on its dial — the shell's player in
		// kurji's viewer. It is the `cast` unit's ground, because that unit already
		// starts a record there; the ring's own smoothness is asserted in
		// `drive_cast`, on the same `[data-scrub][data-played]` selector.)
		const INK = `(() => {
			const now = document.querySelector(".now")
			const scrub = now?.querySelector(".body [data-scrub][data-played]")
			return {
				played: scrub?.dataset.played ?? null,
				position: now ? Number(now.dataset.position) : null,
				playing: now?.dataset.playing ?? null,
			}
		})()`
		/** The bar's ▶ and ❚❚ — the real presses this cell starts and holds the
		 *  sound with, never a store write. */
		const press_transport = async (label) => {
			if ((await page.eval(`document.querySelector(".now")?.dataset.playing`)) !== label)
				await page.click_expr(act(label === "true" ? "Play" : "Pause"))
			await wait_for(
				page,
				`document.querySelector(".now")?.dataset.playing === ${JSON.stringify(label)}`,
				`the bar to ${label === "true" ? "play" : "pause"} the track`,
				10000
			)
		}
		/** **Read the ink across a tick**: rewind to 0:00, start the track, wait for
		 *  the rounded second to change once (a tick of the fact), then read twice
		 *  ~300 ms apart. Returns both readings and how many windows it took. */
		const ink_across_a_tick = async () => {
			for (let tries = 1; tries <= 3; tries++) {
				await page.eval(
					`(() => { document.querySelector(".now .body .wave svg")?.focus(); return true })()`
				)
				await page.key("Home", { code: "Home", keyCode: 36 })
				await wait_for(
					page,
					`Number(document.querySelector(".now")?.dataset.position) === 0`,
					"Home to put the head back at 0:00",
					5000
				)
				await press_transport("true")
				// **The tick**: `data-position` is `Math.floor($sound.position)`, so it
				// changes at the whole second — and the pair must sit inside the second
				// it changes into.
				const at_start = await page.eval(INK)
				const until = Date.now() + 2500
				let ticked = at_start
				while (ticked.position === at_start.position && Date.now() < until) {
					await sleep(25)
					ticked = await page.eval(INK)
				}
				const first = await page.eval(INK)
				await sleep(300)
				const second = await page.eval(INK)
				if (second.position === first.position && Number(second.played) > Number(first.played))
					return { tries, first, second }
			}
			return null
		}
		const ink_playing = await ink_across_a_tick()
		add(
			"panel: the ink advances between the clock's ticks",
			!!ink_playing &&
				ink_playing.first.playing === "true" &&
				ink_playing.second.playing === "true",
			`two reads 300 ms apart while the bar is playing: data-played ` +
				`${ink_playing?.first.played} → ${ink_playing?.second.played} (want the second ` +
				`greater), data-position ${ink_playing?.first.position} → ${ink_playing?.second.position} ` +
				`(want unchanged); ${ink_playing?.tries ?? "no"} window(s) inside one tick`
		)
		if (ink_playing)
			console.log(
				`[pixels]   panel: data-played ${ink_playing.first.played} → ${ink_playing.second.played} ` +
					`over 300 ms, data-position ${ink_playing.first.position} both reads ` +
					`(${ink_playing.tries} window(s) on a 2 s track)`
			)

		// **A paused face is a number, not a clock**: the same two reads must be
		// bit-identical, or a paused bar would be an animation that never stops.
		await press_transport("false")
		// The pause writes its own sample (the element's second at the pause), and a
		// last `timeupdate` may land with it: one settle so the pair reads the face
		// at rest, not the pause in flight.
		await page.settle(400)
		const still1 = await page.eval(INK)
		await sleep(300)
		const still2 = await page.eval(INK)
		add(
			"panel: a paused wave draws still ink",
			still1.playing === "false" &&
				still1.played === still2.played &&
				still1.position === still2.position &&
				Number(still1.played) > 0 &&
				Number(still1.played) < 1,
			`two reads 300 ms apart while paused: data-played ${still1.played} → ${still2.played} ` +
				`(want identical), data-position ${still1.position} → ${still2.position}; the ink is ` +
				`mid-strip (${still1.played} of it)`
		)
		console.log(
			`[pixels]   panel: paused data-played ${still1.played} = ${still2.played} over 300 ms ` +
				`(data-position ${still1.position})`
		)

		keep("panel", {
			album: { title: night.title, key: paused.album },
			record: { id: paused.track, title: track.title, index: paused.index, tracks: paused.tracks },
			panel: {
				open: open.open,
				sections: open.sections,
				box: open.body,
				strip: open.strip,
				face: open.wave,
				queue: open.queue.map((r) => ({
					on: r.on,
					past: r.past,
					no: r.no,
					mark: r.mark,
					title: r.title,
					time: r.time,
					box: r.box,
					next: r.next,
				})),
				nothing: open.nothing,
				tail: open.tail,
				foot: open.foot,
				head: open.head_btn,
				list: open.list,
				scroll: open.scroll,
				ink: open.ink,
				after: {
					queued: queued_up.tail,
					place: queued_up.bar.place,
					dropped: dropped.tail,
					place_after_drop: dropped.bar.place,
				},
				viewport: open.viewport,
			},
			seek: {
				at: 0.6,
				want,
				tol,
				got: {
					position: seeked.bar.position,
					duration: seeked.bar.duration,
					played: seeked.wave.played,
					ink: seeked.wave.ink,
					head: seeked.wave.head,
					element: seeked.element,
				},
			},
			keys: {
				home: home.bar.position,
				stepped: stepped.bar.position,
				step,
				played: stepped.wave.played,
				ink: stepped.wave.ink,
				element: stepped.element,
			},
			// **The smoothness cells** (`@utils/ink`'s drawing clock): the pair of
			// `data-played` readings across an unchanged `data-position`, and the pair
			// a paused face must repeat exactly. Read under the lane's own
			// `prefers-reduced-motion: reduce`.
			ink: {
				playing: ink_playing && {
					tries: ink_playing.tries,
					delta_ms: 300,
					played: [ink_playing.first.played, ink_playing.second.played],
					position: [ink_playing.first.position, ink_playing.second.position],
				},
				paused: {
					delta_ms: 300,
					played: [still1.played, still2.played],
					position: [still1.position, still2.position],
				},
				media: "prefers-reduced-motion: reduce",
			},
			dark: { colors, sections: dark_open.sections, ends: dark_open.wave?.ends, wave: dark_open.wave },
			shots: {
				panel: m.named[".now"],
				at: m.named[".now .at"],
				title: m.named[".now .what strong"],
				seek: m2.named[".now"],
				dark: m3.named[".now"],
			},
			overflowX: { panel: m.doc.overflowX, seek: m2.doc.overflowX, dark: m3.doc.overflowX },
		})
	} catch (e) {
		add("panel", false, e.message.split("\n")[0])
	} finally {
		// …and the harness's own scheme is back whatever happened above
		// (`shoot.mjs`'s reduced-motion call is the set a later checkpoint
		// inherits).
		if (dark) {
			await page
				.cmd("Emulation.setEmulatedMedia", {
					features: [{ name: "prefers-reduced-motion", value: "reduce" }],
				})
				.catch(() => {})
		}
	}

	if (bad.length) throw new Error(`rilti-albums panel, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}

/**
 * **A small picture, drawn by ffmpeg and landed through kurji's own door** —
 * the `picture` unit's one new record, and the only ground it adds.
 *
 * ffmpeg draws it for the reason the corpus is written rather than committed
 * (`shoot.mjs`'s header: a corpus that is code can be read, a binary blob
 * cannot), and `seed.mjs`'s `upload` lands it for the reason the FLACs do: the
 * door a browser's drop takes (`POST /kurji/kurji` with a
 * `Content-Disposition` name), never a row written behind the app's back. A
 * few hundred pixels of solid field with a mark — a *picture*, not a sleeve, so
 * the bar's own sleeve box can wear the record itself.
 *
 * Drawn and landed **once per run**, not once per size: kurji keys a record by
 * the hash of its content, so a second identical upload is the same record
 * anyway, and both sizes must photograph that one. It is written into the
 * lane's own scratch (`.tmp/pixels/rilti-picture`, beside `.flacs` and
 * `.uploads`), never `.tmp/dev`.
 */
const PICTURE_DIR = join(process.cwd(), ".tmp/pixels/rilti-picture")
const PICTURE_NAME = "a-picture-over-the-music.png"
let picture_landed = null
async function picture_record({ base, token }) {
	if (picture_landed) return picture_landed
	mkdirSync(PICTURE_DIR, { recursive: true })
	const out = join(PICTURE_DIR, PICTURE_NAME)
	const r = spawnSync(
		FFMPEG,
		[
			"-hide_banner",
			"-loglevel",
			"error",
			"-y",
			"-f",
			"lavfi",
			"-i",
			"color=c=0x14202e:s=480x300:d=1",
			"-vf",
			[
				"drawbox=x=96:y=56:w=288:h=120:color=0xe8d7ae@1:t=fill",
				"drawbox=x=96:y=208:w=176:h=14:color=0x93a9b8@1:t=fill",
				"drawbox=x=96:y=238:w=240:h=14:color=0x93a9b8@1:t=fill",
			].join(","),
			"-frames:v",
			"1",
			out,
		],
		{ encoding: "utf8" }
	)
	if (r.status !== 0)
		throw new Error(
			`ffmpeg drew no picture (status ${r.status}): ${(r.stderr ?? "").trim().slice(0, 300)}`
		)
	const bytes = readFileSync(out)
	const media = await upload(base, token, PICTURE_NAME, bytes)
	// **The rungs are built before a screen or the bar asks for them.** kurji
	// answers `202` for a rung it is still building, and neither the screen's
	// full-bleed image nor the bar's sleeve has a retry — so the lane waits the
	// build out here rather than shooting a picture that never arrives. The
	// screen asks `max=2000_2` (`PICTURE_STAGE_Q`), the bar's sleeve `max=500_2`
	// (`POSTER_Q`); both are a raster's pre-warmed rungs, so this is quick.
	const warmed = []
	for (const q of ["type=image/webp&max=500_2", "type=image/webp&max=2000_2"]) {
		const url = `${base}/kurji/kurji/${media.id}?${q}`
		for (let tries = 0; ; tries++) {
			const got = await fetch(url, { headers: { cookie: `auth=${token}` } })
			const type = (got.headers.get("content-type") ?? "").split(";")[0]
			await got.arrayBuffer().catch(() => {})
			if (got.ok && type.startsWith("image/")) {
				warmed.push(`${q.split("&")[1]} ${got.status} ${type}`)
				break
			}
			if (tries > 60 || (got.status !== 202 && !got.ok))
				throw new Error(`warming ${url}: ${got.status} ${type || "no type"}`)
			await sleep(Number(got.headers.get("x-upgrade-eta") ?? 0) > 0 ? 1000 : 500)
		}
	}
	// **The bar's word for a record its page's queue cannot name is the box's
	// own** (`@stores/facts`): read the facts door here, so the unit asserts what
	// a person sees rather than what this file called the file.
	const facts = await json_at(base, token, `/kurji/kurji/${media.id}/facts`).catch(() => null)
	picture_landed = {
		id: media.id,
		name: facts?.name || PICTURE_NAME,
		kind: facts?.kind ?? "",
		file: out,
		bytes: bytes.length,
		warmed,
	}
	return picture_landed
}

/**
 * **The bar in the picture-over-music state, as boxes, words and presses** —
 * the numbers `docs/ui/rilti.md` §12.15 measured on this very state (`.at`
 * 80.7/90.1, `.what` 204.8/782.5, the bar 115.6/76.3), the faint line's own
 * cut (`scrollWidth` against `clientWidth`, the ellipsis `BAR_FIT` already
 * guards), **the phrase's width in that line's own font** (a `Range` across its
 * characters, so "does `a picture over the music` fit whole" is the phrase's
 * question and not whatever else today's bar appends to it), the bar's whole
 * text (so a file name that came back is caught by a word), every act's name
 * and title, and the hooks that say which record the bar thinks it is.
 */
const PICTURE = `(() => {
	const now = document.querySelector(".now")
	if (!now) return null
	const box = (el) => {
		if (!el) return null
		const r = el.getBoundingClientRect()
		return { x: +r.x.toFixed(1), y: +r.y.toFixed(1), w: +r.width.toFixed(1), h: +r.height.toFixed(1), right: +(r.x + r.width).toFixed(1) }
	}
	const text = (el) => (el?.textContent || "").trim().replace(/\\s+/g, " ")
	const what = now.querySelector(".what")
	const at = now.querySelector(".at")
	const sub = what?.querySelector("span")
	const im = now.querySelector(".cover img")
	const PHRASE = "a picture over the music"
	// **the phrase's own width**, in the faint line's font: the line's text is
	// a text node under a nested span (Bar.svelte's '{album_line}'), so a tree
	// walk finds it rather than guessing the markup.
	let phrase = null
	if (sub) {
		const walker = document.createTreeWalker(sub, NodeFilter.SHOW_TEXT)
		for (let n = walker.nextNode(); n; n = walker.nextNode()) {
			const at_char = (n.textContent || "").indexOf(PHRASE)
			if (at_char < 0) continue
			const range = document.createRange()
			range.setStart(n, at_char)
			range.setEnd(n, at_char + PHRASE.length)
			phrase = { text: PHRASE, w: +range.getBoundingClientRect().width.toFixed(1), at: at_char }
			break
		}
	}
	return {
		hooks: {
			track: now.dataset.track || "",
			place: now.dataset.place || "",
			index: Number(now.dataset.index),
			tracks: Number(now.dataset.tracks),
			album: now.dataset.album || "",
			playing: now.dataset.playing || "",
			position: Number(now.dataset.position),
			duration: Number(now.dataset.duration),
		},
		bar: { box: box(now), height: +now.getBoundingClientRect().height.toFixed(1), viewport: { w: innerWidth, h: innerHeight } },
		strip: box(now.querySelector(".strip")),
		what: box(what),
		at: { ...box(at), text: text(at), clock: text(at?.querySelector(".clock")), place_text: text(at?.querySelector(".place")) },
		strong: (() => {
			const el = what?.querySelector("strong")
			return el && {
				...box(el),
				text: text(el),
				clientW: el.clientWidth,
				scrollW: el.scrollWidth,
				cut: el.scrollWidth > el.clientWidth + 1,
				font: +Number.parseFloat(getComputedStyle(el).fontSize).toFixed(2),
				weight: getComputedStyle(el).fontWeight,
			}
		})(),
		sub: sub && {
			...box(sub),
			text: text(sub),
			clientW: sub.clientWidth,
			scrollW: sub.scrollWidth,
			cut: sub.scrollWidth > sub.clientWidth + 1,
			overflow: getComputedStyle(sub).overflowX,
			textOverflow: getComputedStyle(sub).textOverflow,
			font: +Number.parseFloat(getComputedStyle(sub).fontSize).toFixed(2),
		},
		phrase,
		acts: [...now.querySelectorAll(".acts button")].map((b) => ({
			label: b.getAttribute("aria-label"),
			title: b.getAttribute("title"),
			box: box(b),
			dead: !!b.disabled,
		})),
		cover: {
			box: box(now.querySelector(".cover")),
			blank: !!now.querySelector(".cover .blank"),
			img: im && {
				currentSrc: im.currentSrc,
				complete: im.complete,
				naturalW: im.naturalWidth,
				naturalH: im.naturalHeight,
				box: box(im),
			},
		},
		head: (() => {
			const b = now.querySelector("button.what")
			return { pressable: !!b, expanded: b?.getAttribute("aria-expanded") ?? null, box: box(b) }
		})(),
		words: text(now),
		body: !!now.querySelector(".body"),
		doc: {
			scrollW: document.documentElement.scrollWidth,
			clientW: document.documentElement.clientWidth,
			overflowX: document.documentElement.scrollWidth - document.documentElement.clientWidth,
		},
	}
})()`

/**
 * **A picture over a playing bed** — the `picture` unit (`--only picture`).
 *
 * The owner asked for a design pass on showing **both** channels in the bar
 * (`docs/ui/rilti.md` §12: the bed and the presentation), and §12 was written
 * from code and arithmetic — its own header says *"no lane was run for this
 * section"*. So nobody had seen the state it designs: a picture cast over a
 * playing bed. The `cast` unit casts a *record* to a screen (`--only cast`);
 * this unit casts a picture and keeps the music playing under it, then reads
 * the bar that says both.
 *
 * **The road, and what a person presses.** The hand first plays the album the
 * way the panel unit does — Artists › the artist's card › the album's ▶, then
 * the bar's own ❚❚ (the corpus' tones are two seconds, and the bed this unit
 * needs is the whole album, not one tone). A PNG is drawn by ffmpeg and landed
 * through kurji's own upload door, exactly as the seed's FLACs are. The hand
 * crosses to kurji (no reload, so the queue stands), opens **that record** in
 * the viewer and presses **its own Cast** — the `cast` unit's road, which is
 * the authority here: the page's `[data-cast-page]` opens the picker card
 * (`Cast.svelte`) with the record nominated, and the card's screen row is the
 * pick. The pick attaches and sends the picture; the card re-opens for the one
 * question a pick cannot answer (a screen has no name yet, §7.4), and its row 2
 * — *Cast: it plays the hand's queue on the screen* — is the second press: the
 * album becomes the screen's bed (`load`, one act naming the bed and nothing
 * else, so the picture stays up, §7.3). The hand crosses to rilti without a
 * reload; the bar it reads is the screen's.
 *
 * **What it asserts, and what it refuses to.** Only what a person would see and
 * a hand would press: the page's Cast bound this picture, the card named it,
 * the screen's echo is playing the bed with the picture up, the bar's **loud**
 * line, clock and place are the **song's** (`data-track` is the transport's
 * record — the bed's, read off the screen's own echo and the seeded album — not
 * the picture's), its **faint** line is exactly `a picture over the music`, its
 * sleeve is the picture's poster (not the album's cover), its acts are the
 * door, three transports and **one `✕`** at the row's end titled `Take the
 * picture down`, and the file name is **nowhere** in the bar. **The numbers
 * §12.15 measured are recorded beside the measured ones** in `keep`, never
 * asserted: a measurement that fails when it disagrees with the build's report
 * is not a measurement.
 *
 * **What it refuses to fake.** The panel's body is `own`-only (`Bar.svelte`'s
 * `{#if open && own && queue_item}`), and this bar is a screen's: the head here
 * is a `span`, not a button. The unit presses where the button would be, keeps
 * whether a body opened, and shoots the frame — a finding about §12.7, not a
 * rewritten state.
 */
async function drive_picture(page, size, shoot, ctx = {}) {
	const { base, token, corpus, browser } = ctx
	if (!base || !token) throw new Error("rilti-albums needs the stack's base and the lane's token")
	if (!browser) throw new Error("the picture unit needs the browser (a screen is a second page)")
	const night = corpus?.albums?.[0]
	if (!night || !Array.isArray(night.tracks) || !night.tracks.length)
		throw new Error("the picture unit needs its seeded corpus — shoot.mjs seeds it")
	const evidence = ctx.evidence ?? (() => {})
	const bad = []
	const add = (what, ok, said) => {
		if (ok) return
		bad.push(`${what} — ${said}`)
		console.log(`[pixels] FAIL ${what} — ${said}`)
	}
	const keep = (checkpoint, numbers) => evidence(`${checkpoint}-${size.name}`, numbers)
	const no_overflow = (checkpoint, m) =>
		add(
			`${checkpoint}: no_overflow`,
			m.doc.overflowX <= 1,
			`documentElement scrollWidth ${m.doc.scrollW} vs clientWidth ${m.doc.clientW} ` +
				`(overflow ${m.doc.overflowX})`
		)

	/** The screen this unit casts to: a device id of its own per size, so the
	 *  two sizes' rows never stand for each other in the box's `stage` list. */
	const SCREEN = `nunup-picture-${size.width}`

	/** The drill to the album's own card — the two taps `play` and `panel` take. */
	const into_artist = async (name = ARTIST) => {
		await page.click_expr(lens("Artists"))
		await wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === "artists"`,
			"the Artists level"
		)
		await wait_for(page, `!!${card_of(name)}`, `the “${name}” card`)
		await page.click_expr(`${card_of(name)}.querySelector(".open")`)
		await wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === "albums"`,
			"the artist's albums"
		)
	}

	/** **Take the hand off the glass** before a picture (the walk's own rule): a
	 *  CDP press leaves the pointer where it pressed, and a hover is a state. */
	const rest = () =>
		page.cmd("Input.dispatchMouseEvent", {
			type: "mouseMoved",
			x: size.width - 3,
			y: Math.round(size.height / 2),
		})

	/** What the record page's own Cast bound — the record, its kind and its
	 *  verb (`cast_of`'s), read before the press so a press that never left is
	 *  told from a screen that would not draw. */
	const BOUND = `(() => {
		const b = document.querySelector("[data-cast-page]")
		if (!b) return { found: false, said: (document.querySelector(".lightbox")?.innerText || "").slice(0, 300) }
		return {
			found: true,
			disabled: !!b.disabled,
			record: b.getAttribute("data-cast-record") || "",
			kind: b.getAttribute("data-cast-kind") || "",
			act: b.getAttribute("data-cast-act") || "",
			title: b.getAttribute("data-cast-title") || "",
			said: b.getAttribute("data-cast-said") || "",
		}
	})()`

	let dark = false
	try {
		const picture = await picture_record({ base, token })
		await page.set_viewport(size)

		// ── the hand, named before the bundle boots ──
		// **A hand of its own, named before the bundle boots** (§1's spelling, the
		// cast unit's own): the name a cue is addressed to and the pose word, so
		// this page is never inherited as the screen of the size before it.
		const HAND = `hahad-picture-${size.width}`
		await page.cmd("Page.addScriptToEvaluateOnNewDocument", {
			source: `try {
				localStorage.setItem("talebox:pose", "hand");
				localStorage.setItem("talebox:device", ${JSON.stringify(HAND)});
			} catch (e) {}`,
		})
		await page.goto(`${base}${APP}`)
		await wait_for(page, `!!document.querySelector(".rilti .tabs .lens")`, "the listening's own screen")
		await page.settle()

		// ── the bed, on this hand's own element: the album's ▶ ──
		await into_artist()
		await wait_for(page, `!!${card_of(night.title)}`, `the “${night.title}” card`)
		await page.click_expr(`${card_of(night.title)}.querySelector(".play")`)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the album to play on the hand",
			15000
		)
		// **The corpus' tones are two seconds**, and this unit's bed must outlast
		// its presses: the bar's own ❚❚ pauses the hand on its first record, so the
		// queue it hands the screen is the whole album (the panel unit's road, and
		// the difference between a bed of eighteen seconds and one of two).
		await page.click_expr(act("Pause"))
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "false"`,
			"the bar's pause",
			10000
		)
		const paused = await page.eval(QUEUE)
		// **The bed's first record is the hand's own place**: the card's row 2 sends
		// `session_of($queue$)`, which carries `index` — so the record the hand
		// paused on is the record the screen starts on, and the corpus names it
		// (`night.tracks[index]`, the shelf's own order).
		const started = night.tracks[paused.index - 1]
		add(
			"picture: the hand holds the album its bed will be",
			!!paused.track && paused.tracks === night.tracks.length && started?.id === paused.track,
			`the hand's queue is on ${paused.track} (item ${paused.index}) of ${paused.tracks} tracks ` +
				`(“${night.title}” has ${night.tracks.length}; the corpus' item is ${started?.id ?? "(none)"})`
		)

		// ── the screen, up and echoing, before the hand casts to it ──
		const screen = await open_page(browser)
		await screen.set_viewport({ width: 1200, height: 800, touch: true })
		await be_virtual(screen, { device: SCREEN, screen: true })
		await screen.goto(`${base}/app`)
		await wait_for(screen, `!!document.querySelector(".vidni svg.gear")`, "the screen pose's gear", 45000)
		await page.cmd("Page.bringToFront")

		// ── the picture, in kurji's viewer, through its own Cast ──
		await page.eval(cross_to(KURJI))
		await wait_for(page, `!!document.querySelector(".main .flow")`, "kurji's library")
		await page.settle()
		const cell = `(() => [...document.querySelectorAll(".main .flow [title]")].find((c) => (c.getAttribute("title") || "").includes(${JSON.stringify(picture.name)})) ?? null)()`
		if (!(await page.eval(`!!(${cell})`))) {
			// a fresh record is at the top of *added*, the view a person opens when
			// the flow has not caught up with their drop
			await page.click_expr(
				`[...document.querySelectorAll(".tabs .lens")].find((t) => (t.textContent || "").trim() === "added")`
			)
			await wait_for(page, `!!document.querySelector(".main .flow")`, "the added view", 15000)
			await page.settle(400)
			await wait_for(page, `!!(${cell})`, `the “${picture.name}” cell`, 10000)
		}
		await page.click_expr(cell)
		await wait_for(page, `!!document.querySelector("[data-cast-page]")`, "the picture's own Cast press", 20000)
		// **a press that cannot act does not exist** (`cast_door_of`): the button
		// is live only while a screen is up, so this waits for the door the screen
		// just opened before reading what the page bound.
		await wait_for(
			page,
			`(() => { const b = document.querySelector("[data-cast-page]"); return !!b && !b.disabled })()`,
			"a screen for the Cast press to go to",
			20000
		)
		await page.settle(200)
		const bound = await page.eval(BOUND)
		add(
			"picture: the record's own press binds the picture on show",
			bound.found && bound.record === picture.id && bound.act === "present" && !bound.disabled,
			`the page's Cast press is ${bound.found ? JSON.stringify(bound) : `absent — the viewer says “${bound.said}”`}; ` +
				`the record on show is ${picture.id} (“${picture.name}”)`
		)
		await page.eval(`document.querySelector("[data-cast-page]").click()`)
		await wait_for(page, `!!document.querySelector("[data-cast-card]")`, "the picker card", 15000)
		const nominated = await page.eval(
			`(document.querySelector("[data-cast-nomination]")?.textContent || "").trim()`
		)
		add(
			"picture: the card names the record the page's press bound",
			!!nominated && nominated.includes(picture.name),
			`the card's nomination reads “${nominated}”; the record's stored name is “${picture.name}”`
		)
		const row = `[data-cast-screen=${JSON.stringify(SCREEN)}] .screen`
		await wait_for(page, `!!document.querySelector(${JSON.stringify(row)})`, `the picker's row for ${SCREEN}`)
		await page.eval(`document.querySelector(${JSON.stringify(row)}).click()`)
		// **The pick attaches and sends the picture; a screen with no name yet
		// re-opens the card** (§7.4), and its row 2 is then the hand's own queue —
		// the one press that makes the album the screen's bed. It is a `load` of
		// the session (a bed act names no `show`, §7.3), so the picture stays up.
		await wait_for(page, `!!document.querySelector("[data-cast-play]")`, "the card's Cast for this hand's album", 15000)
		await wait_for(
			page,
			`(() => { const b = document.querySelector("[data-cast-play]"); return !!b && !b.disabled })()`,
			"the card's Cast to be live",
			10000
		)
		const cast_said = await page.eval(
			`document.querySelector("[data-cast-play]")?.getAttribute("title") || ""`
		)
		await page.eval(`document.querySelector("[data-cast-play]").click()`)

		// ── the screen adopts the bed while it is in front ──
		// **A background tab's frames are throttled** (the cast unit's own rule): the
		// screen gets the front for the moment it takes its cue and starts the bed.
		await screen.cmd("Page.bringToFront")
		const screen_seen = await wait_for(
			screen,
			`(() => {
				const el = document.querySelector("[data-sound]")
				const im = document.querySelector('.vidni .layer[data-vidni-channel="present"] img.image')
				const seen = {
					up: !!el && !el.paused,
					src: el?.currentSrc || el?.getAttribute("src") || "",
					show: !!im && im.currentSrc.includes(${JSON.stringify(picture.id)}) && im.naturalWidth > 0,
				}
				return seen.up && seen.show ? seen : null
			})()`,
			"the screen playing the bed with the picture over it",
			30000
		)

		// ── the crossing: rilti, no reload, the bar is the screen's ──
		await page.cmd("Page.bringToFront")
		// the card's own ✕ — a real press, and the bar it leaves is the confirmation
		await page.eval(
			`(() => { const b = document.querySelector("[data-cast-close]"); if (b) b.click(); return !!b })()`
		)
		await page.eval(cross_to(APP))
		await wait_for(
			page,
			`document.body.dataset.island === "rilti" && !!document.querySelector(".now")`,
			"rilti's bar over the screen",
			20000
		)
		await wait_for(
			page,
			`(document.querySelector(".now")?.dataset.track || "").length > 0`,
			"the transport's record in the bar",
			20000
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the bed to be playing under the picture",
			20000
		)
		// the song's title is the bed's list (a second ask, `held_list` → the
		// shelf) and its sleeve the picture's poster ask — both are waited for,
		// and both are asserted below by what they drew
		await wait_for(
			page,
			`(document.querySelector(".now .what strong")?.textContent || "").trim().length > 0`,
			"the song's title in the bar",
			20000
		).catch(() => {})
		await wait_for(
			page,
			`(() => { const im = document.querySelector(".now .cover img"); return !!im && im.complete && im.naturalWidth > 0 })()`,
			"the picture's poster in the bar",
			30000
		).catch(() => {})
		// **the bed's list is a second ask** (`held_list` → the shelf): the place
		// is the bed's, and `.at`'s width is the design's question — wait for it to
		// land, so the measurement is the settled bar and not the frame before its
		// words. If it never resolves, the read says so instead of the unit lying.
		const list_from = Date.now()
		const place_landed = await wait_for(
			page,
			`(document.querySelector(".now")?.dataset.place || "").length > 0`,
			"the bed's place to land in the bar",
			8000
		)
			.then(() => true)
			.catch(() => false)
		const list_waited_ms = Date.now() - list_from

		await rest()
		await page.settle(200)
		const read = await page.eval(PICTURE)
		if (!read) throw new Error("rilti's bar is not on screen in the picture's state")
		const bar = await page.eval(STREAM)
		if (bar?.img?.currentSrc)
			bar.response = (page.responses ?? []).filter((r) => r.url === bar.img.currentSrc).pop() ?? null
		const echo = page.ws_view(`stage/${SCREEN}`)
		// **The bed's own item** — the screen's echo names which item of the album
		// it is on (`bed.index`; a list bed carries `kind` + `source`, never a
		// `record`, so the id cannot come off the wire directly), and the seeded
		// corpus names that item's record and title. The bar's `data-track` is the
		// **transport's** record, so it is this one — B1's change, and the value the
		// old fold read as the picture's id.
		const bed_at = Number(echo?.bed?.index)
		const bed_track = Number.isFinite(bed_at) ? night.tracks[bed_at] : null
		/** An assertion that throws, collected here: a pass answers what it read. */
		const claim = (what, fn) => {
			try {
				return fn()
			} catch (e) {
				add(what, false, e.message)
				return null
			}
		}
		// **The sleeve, as the bar really draws it.** B2 as built: while a
		// presentation stands, `.now .cover` is *the presentation's* — the
		// picture's own poster at the gallery's rung (`POSTER_Q`, `max=500_2`),
		// decoded and painted — and never the bed's album art, whichever session
		// the screen is on (§12.15's `after` column).
		const sleeve = claim("picture: the bar's sleeve is the picture's poster", () => {
			if (!bar) throw new Error("no bar at all — nothing draws at the island's bottom")
			if (!bar.picture)
				throw new Error(
					`the sleeve has no src: the bar draws ${bar.blank ? "the bare sleeve (the record mark)" : "nothing"} in .now .cover, and names “${bar.title}”`
				)
			const url = bar.img?.currentSrc || bar.img?.src || ""
			if (!url.includes("/kurji/kurji/")) throw new Error(`the sleeve is not a kurji record: “${url}”`)
			if (!url.includes("type=image/webp") || !url.includes("max=500_2"))
				throw new Error(`the sleeve is not asked at the poster rung: “${url}”`)
			if (!bar.img.complete || !(bar.img.naturalW > 0 && bar.img.naturalH > 0))
				throw new Error(
					`the sleeve decoded to nothing: ${bar.img.naturalW}×${bar.img.naturalH} (“${url}”)`
				)
			if (!(bar.cover?.w > 0 && bar.cover?.h > 0))
				throw new Error(`the bar's .cover has no room: ${JSON.stringify(bar.cover)}`)
			if (!(bar.img.box?.w > 0 && bar.img.box?.h > 0))
				throw new Error(`the sleeve is painted into nothing: ${JSON.stringify(bar.img.box)}`)
			const landed = bar.response
			if (!landed) throw new Error(`no arrival in the browser's log for “${url}”`)
			if (landed.status !== 200) throw new Error(`the box answered ${landed.status} for “${url}”`)
			const type = landed.contentType ?? landed.mimeType ?? ""
			if (!/^image\//.test(type))
				throw new Error(`the box answered “${type || "no type"}” for “${url}”, not an image`)
			const record = record_of(url)
			if (record !== picture.id)
				throw new Error(`the sleeve is ${record || "(no record)"}, not the picture's poster (${picture.id}): “${url}”`)
			return {
				record,
				is_picture: true,
				src: url,
				natural: { w: bar.img.naturalW, h: bar.img.naturalH },
				frame: bar.cover,
				painted: bar.img.box,
				response: { status: landed.status, contentType: type },
			}
		})
		console.log(
			`[pixels]   picture: the bar's sleeve is ${sleeve?.record ?? "(none)"} — ` +
				`${sleeve?.is_picture ? "the picture's own poster" : `NOT the picture's (${picture.id})`}`
		)
		add(
			"picture: the screen is showing the picture",
			echo?.show?.record === picture.id,
			`the screen's echo says its show is ${JSON.stringify(echo?.show ?? null)} (the picture is ${picture.id})`
		)
		add(
			"picture: the bed starts on the record the hand paused on",
			!!bed_track && bed_at === paused.index - 1 && bed_track.id === paused.track,
			`the echo's bed is item ${bed_at} (${bed_track?.id ?? "(none)"}); the hand paused on ` +
				`item ${paused.index - 1} (${paused.track}) of “${night.title}”`
		)
		// **The two cells the old fold got red** (§12.11's table): `data-track` is
		// the *transport's* record — the song's, never the picture's — and the loud
		// line is that song's title, never the still's file name (Q10: shown, not
		// named). Both values come from the screen's own echo resolved against the
		// seeded album, not from the bar they judge.
		add(
			"picture: the bar's data-track is the bed's record, not the picture's",
			!!bed_track && read.hooks.track === bed_track.id && read.hooks.track !== picture.id,
			`data-track is “${read.hooks.track}”; the bed's record is ${bed_track?.id ?? "(none)"} ` +
				`(“${bed_track?.title ?? "?"}”, item ${bed_at} of “${night.title}”), ` +
				`the picture is ${picture.id}`
		)
		add(
			"picture: the bar's loud line is the song's title, not the file name",
			!!bed_track && read.strong.text === bed_track.title && read.strong.text !== picture.name,
			`the bar's loud line is “${read.strong.text}”; the song's title is “${bed_track?.title ?? "?"}”, ` +
				`the picture's file name is “${picture.name}”`
		)
		add(
			"picture: the bed is playing under the picture",
			read.hooks.playing === "true" &&
				echo?.bed?.playing === true &&
				(!!echo.bed.record || !!echo.bed.source) &&
				read.hooks.duration > 0 &&
				/^\d+:\d{2} \/ \d+:\d{2}$/.test(read.at.clock ?? ""),
			`the bar says playing “${read.hooks.playing}”, its clock “${read.at.clock}” ` +
				`(${read.hooks.position}s of ${read.hooks.duration}s); the screen's echo bed is ` +
				`${JSON.stringify(echo?.bed ?? null)}`
		)
		add(
			"picture: the bed is the album it was cast from, and its place is drawn",
			read.hooks.tracks === night.tracks.length &&
				read.hooks.index >= 1 &&
				read.hooks.index <= night.tracks.length &&
				read.at.place_text === `${read.hooks.index} of ${read.hooks.tracks}` &&
				read.hooks.place === read.at.place_text,
			`the bar's place is “${read.at.place_text}” (data-place “${read.hooks.place}”, hooks ` +
				`${read.hooks.index} of ${read.hooks.tracks}; “${night.title}” has ${night.tracks.length}); ` +
				`data-album is “${read.hooks.album}”`
		)
		add(
			"picture: the faint line is exactly the picture's own phrase",
			read.sub?.text === "a picture over the music",
			`the faint line reads “${read.sub?.text ?? "(no line)"}” — want exactly “a picture over the music”`
		)
		add(
			"picture: the file name is nowhere in the bar",
			!read.words.includes(picture.name) && !read.words.includes(PICTURE_NAME),
			`the bar's words are “${read.words}”; they must hold neither “${picture.name}” nor “${PICTURE_NAME}”`
		)
		add(
			"picture: the acts are the door, three transports and one ✕",
			read.acts.length === 5 &&
				String(read.acts[0]?.label ?? "").startsWith("Detach from ") &&
				read.acts[1]?.label === "Previous track" &&
				read.acts[2]?.label === "Pause" &&
				read.acts[3]?.label === "Next track" &&
				read.acts[4]?.label === "Take the picture down" &&
				read.acts[4]?.title === "Take the picture down",
			`the acts are ${read.acts.length} [${read.acts.map((a) => `${a.label ?? "(no name)"}|${a.title ?? "(no title)"}`).join(" · ")}]; ` +
				`want five, the last the ✕ titled “Take the picture down”`
		)
		add(
			"picture: the two columns are drawn and the bar has its height",
			read.what?.w > 0 && read.at?.w > 0 && read.bar.height > 0,
			`the bar is ${read.bar.height} px tall; .what is ${JSON.stringify(read.what)}; ` +
				`.at is ${JSON.stringify({ w: read.at?.w, h: read.at?.h, text: read.at?.text })}`
		)

		await rest()
		const m = await shoot("picture", size)
		no_overflow("picture", m)

		// ── the owner's own scheme: the same bar in dark ──
		// The harness emulates `prefers-reduced-motion` only, and a later
		// `setEmulatedMedia` replaces the whole set — so the dark call carries the
		// harness's own feature back in, and the restore is that set again (the
		// panel unit's spelling).
		const emulate = (scheme) =>
			page.cmd("Emulation.setEmulatedMedia", {
				features: [
					{ name: "prefers-reduced-motion", value: "reduce" },
					...(scheme ? [{ name: "prefers-color-scheme", value: scheme }] : []),
				],
			})
		dark = true
		await emulate("dark")
		await page.settle(320)
		const dark_read = await page.eval(PICTURE)
		await rest()
		const m2 = await shoot("picture-dark", size)
		no_overflow("picture-dark", m2)
		await emulate(null)
		dark = false
		await page.settle(200)

		// ── the head, pressed: what the panel does in this state ──
		// **§12.7 says the panel is the bed's and `own` only.** This bar is the
		// screen's, so the head is a `span` and the press opens nothing; the frame
		// is what a person's thumb would find, and the evidence says so rather
		// than dressing the state up as one the panel can be read in.
		const head = await page.eval(`(() => {
			const b = document.querySelector(".now button.what")
			if (!b) return { pressable: false }
			b.click()
			return { pressable: true, expanded: b.getAttribute("aria-expanded") }
		})()`)
		await page.settle(320)
		const body = await page.eval(`!!document.querySelector(".now .body")`)
		await rest()
		const m3 = await shoot("picture-panel", size)
		no_overflow("picture-panel", m3)

		console.log(
			`[pixels]   picture: the bar is ${read.bar.height} px tall; .what ${read.what?.w} px ` +
				`(§12.15 measured ${size.width === 390 ? 204.8 : 782.5}), .at ${read.at?.w} px ` +
				`(measured ${size.width === 390 ? 80.7 : 90.1}); the loud line “${read.strong?.text}” ` +
				`(the song's, ${read.strong?.scrollW}/${read.strong?.clientW}${read.strong?.cut ? ", cut" : ", whole"}); ` +
				`the faint line “${read.sub?.text}” ` +
				`(${read.sub?.scrollW}/${read.sub?.clientW}${read.sub?.cut ? ", cut" : ", whole"}); ` +
				`the phrase ${read.phrase?.w ?? "?"} px ` +
				`(${read.phrase && read.sub ? `${+(read.sub.clientW - read.phrase.w).toFixed(1)} px slack, ` : ""}` +
				`${read.phrase && read.sub && read.phrase.w <= read.sub.clientW ? "fits" : "does not fit"} ` +
				`the line's ${read.sub?.clientW} px); acts ${read.acts.length} ` +
				`[${read.acts.map((a) => a.label).join(" · ")}]; data-track “${read.hooks.track}” ` +
				`(the bed's, not the picture's ${picture.id}), data-place “${read.hooks.place}”; ` +
				`the head is ${head.pressable ? "a button" : "a span"} and the panel body is ${body ? "up" : "absent"}`
		)

		keep("picture", {
			picture: {
				id: picture.id,
				name: picture.name,
				kind: picture.kind,
				file: picture.file,
				bytes: picture.bytes,
				warmed: picture.warmed,
			},
			screen: { device: SCREEN, seen: screen_seen },
			press: { bound, nominated, cast: cast_said },
			bed: {
				echo: echo?.bed ?? null,
				show: echo?.show ?? null,
				item: bed_track && { index: bed_at, id: bed_track.id, title: bed_track.title },
				hand: { index: paused.index - 1, id: paused.track, title: paused.title },
				place_landed,
				list_waited_ms,
			},
			// **The numbers §12.15 measured on this state** — recorded, never
			// asserted: `.at` 80.7 at the hand and 90.1 at the desk, `.what` 204.8
			// and 782.5 — with the faint line's cut and the phrase's own width, the
			// bar's height and the hooks that say which record it is.
			fit: {
				at: read.at,
				what: read.what,
				strong: read.strong,
				sub: read.sub,
				phrase: read.phrase,
				phrase_fits_line: !!(read.phrase && read.sub && read.phrase.w <= read.sub.clientW),
				slack: read.phrase && read.sub ? +(read.sub.clientW - read.phrase.w).toFixed(1) : null,
				design: size.width === 390 ? { at: 80.7, what: 204.8 } : { at: 90.1, what: 782.5 },
				bar_h: read.bar.height,
				bar_box: read.bar.box,
				strip: read.strip,
				viewport: read.bar.viewport,
				doc: read.doc,
			},
			hooks: read.hooks,
			words: read.words,
			acts: read.acts,
			cover: read.cover,
			// **whose picture the bar's sleeve is**: the presentation's (B2, as
			// built) — the record the URL names is the picture's own poster.
			sleeve,
			panel: { head, body },
			dark: dark_read && {
				hooks: dark_read.hooks,
				at: dark_read.at,
				what: dark_read.what,
				sub: dark_read.sub,
				phrase: dark_read.phrase,
				bar_h: dark_read.bar.height,
			},
			shots: { picture: m.named[".now"], dark: m2.named[".now"], panel: m3.named[".now"] },
			overflowX: { picture: m.doc.overflowX, dark: m2.doc.overflowX, panel: m3.doc.overflowX },
		})
	} catch (e) {
		add("picture", false, e.message.split("\n")[0])
	} finally {
		// …and the harness's own scheme is back whatever happened above
		if (dark)
			await page
				.cmd("Emulation.setEmulatedMedia", {
					features: [{ name: "prefers-reduced-motion", value: "reduce" }],
				})
				.catch(() => {})
	}

	if (bad.length) throw new Error(`rilti-albums picture, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}

/**
 * Drive `rilti-albums` for one size. `ctx` is `shoot.mjs`'s own: the stack's
 * base, the lane's login token (the history and the playlist fold are read with
 * the same session the app writes them as), the seeded corpus, and the sink
 * the checkpoint's numbers go to.
 *
 * **The screen is a drill now** (`docs/rilti.md` §5): Artists › one artist's
 * albums › one album's tracks. The walk walks it: the root's one artist card,
 * the artist's two album cards, the album's nine numbered rows — then the
 * album's ▶ and a row's tap, which are the two ways a sound starts. Every
 * original checkpoint keeps its name and its assertions; they simply arrive by
 * a tap on the artist's card first.
 *
 * Every assertion's failure is collected, never thrown on the spot: the walk
 * keeps shooting, and the size's line throws at the end with every reason.
 */
export async function drive_rilti(flow, page, size, shoot, ctx = {}) {
	if (flow === "rilti-library") return drive_library(flow, page, size, shoot, ctx)
	if (flow !== "rilti-albums") throw new Error(`no listening walk named ${flow}`)
	// **One unit, from a cold page** (`--only cast`, `--only panel`, repeatable):
	// the vidni walk's own `--only` semantics — a unit whose name holds one of the
	// words, run in this file's order, each from a cold page through its own
	// setup. A word this walk has no unit for is a thrown error, never a silent
	// full walk — a lane that walked everything because it mistyped would hide
	// the unit it meant to run.
	const only = ctx.only ?? []
	if (only.length) {
		const units = [
			{ name: "cast", run: () => drive_cast(page, size, shoot, ctx) },
			{ name: "panel", run: () => drive_panel(page, size, shoot, ctx) },
			{ name: "picture", run: () => drive_picture(page, size, shoot, ctx) },
		]
		const runs = units.filter((unit) => only.some((want) => unit.name.includes(want)))
		if (!runs.length) {
			throw new Error(
				`rilti-albums has no checkpoint for --only ${only.map((s) => `“${s}”`).join(", ")}; ` +
					`its selectable units are ${units.map((u) => `“${u.name}”`).join(", ")}`
			)
		}
		for (const unit of runs) await unit.run()
		return
	}
	const { base, token, corpus } = ctx
	const evidence = ctx.evidence ?? (() => {})
	if (!base || !token) throw new Error("rilti-albums needs the stack's base and the lane's token")
	const night = corpus?.albums?.[0]
	const paper = corpus?.albums?.[1]
	if (!night || !paper || !Array.isArray(night.tracks) || !Array.isArray(paper.tracks))
		throw new Error("rilti-albums needs its seeded corpus — shoot.mjs seeds it")

	const bad = []
	const add = (what, ok, said) => {
		if (!ok) bad.push(`${what} — ${said}`)
	}
	/** One checkpoint's numbers, under the name and size they belong to: a
	 *  size's walk is its own, and the second size's numbers never overwrite
	 *  the first's. */
	const keep = (checkpoint, numbers) => evidence(`${checkpoint}-${size.name}`, numbers)
	/** Overflow is the lane's plainest fact, shot at every checkpoint. */
	const no_overflow = (checkpoint, m) =>
		add(
			`${checkpoint}: no_overflow`,
			m.doc.overflowX <= 1,
			`documentElement scrollWidth ${m.doc.scrollW} vs clientWidth ${m.doc.clientW} ` +
				`(overflow ${m.doc.overflowX})`
		)

	// The seeded albums' own order: the shelf's `(artist, album)` key sorts
	// albums by artist and then by title (`shelf.rs`'s `BTreeMap`), so the walk
	// computes the order it expects rather than reading it off the screen. One
	// artist, so the title is the whole of it — and the sort is spelled with
	// both legs anyway, because the shelf's key is the pair.
	const seeded = [night, paper]
	const order_key = (album) => `${ARTIST}\u0000${album.title}`
	const in_shelf_order = [...seeded].sort((a, b) =>
		order_key(a) < order_key(b) ? -1 : order_key(a) > order_key(b) ? 1 : 0
	)
	const titles = in_shelf_order.map((a) => a.title)

	let rows_cache = null
	const seeded_rows = async () => {
		if (rows_cache) return rows_cache
		const ids = new Set(seeded.flatMap((a) => a.tracks.map((t) => t.id)))
		rows_cache = (await audio_rows(base, token)).filter((r) => ids.has(r.id))
		return rows_cache
	}

	/** **What the box's own probe measured**, id → seconds — the number the
	 *  track list's `m:ss` is made of. Read off kurji's listing door, never
	 *  hardcoded: the seed writes two-second tones, but the walk holds the
	 *  screen to the probe it actually got. */
	const probe_of = async () => {
		const rows = await seeded_rows()
		return new Map(rows.map((r) => [r.id, r.meta?.probe?.duration ?? null]))
	}
	/** The row's length as the app says it: `m:ss`, or nothing when the probe
	 *  carried none (`@utils/media::duration_pretty`'s own refusal). */
	const time_of = (d) => (typeof d === "number" && d > 0 ? mss(d) : "")

	/** **The cover the shelf should name for an album**: its first track *by
	 *  filename* that the box reported as carrying a picture
	 *  (`slepau/rilti/src/shelf.rs` — the fold's own rule), or `null` when no
	 *  file of it has one. The corpus' tracks are already in filename order, and
	 *  `has_cover` is what the box's probe said, not what the seed meant. */
	const cover_id_of = (album) => album.tracks.find((t) => t.has_cover)?.id ?? null

	// ── the history, as the box folds it for this walk's own session ──
	//
	// **The whole log, and this size's slice of it.** The box's history is every
	// play this session ever made — the other size's walk is in it, and so is
	// the last stop of the size before (a fact still in flight when this size's
	// page loaded can land after anything this walk has read). So the read is
	// anchored twice: `baseline` is where the fold stood before this size's
	// walk, and each assertion starts at its own first fact (the album's track
	// 1), never at a count. The anchor moves forward exactly once per
	// checkpoint that writes facts — past the `cover` and `background` stops,
	// past the `tap` checkpoint's own listening, and finally onto `skip`'s own
	// first fact, so `through` counts the album's nine and nothing this file
	// wrote before them.
	const history = () => json_at(base, token, "/rilti/history").then((h) => h?.plays ?? [])
	let baseline = 0
	const since = () => history().then((plays) => plays.slice(baseline))
	const wait_history = async (what, pred, timeout = 15000) => {
		const until = Date.now() + timeout
		let plays = []
		for (;;) {
			plays = await since()
			if (pred(plays)) return plays
			if (Date.now() > until) {
				throw new Error(
					`waited ${timeout}ms for ${what}; the history holds ${JSON.stringify(plays)}`
				)
			}
			await sleep(250)
		}
	}
	const wait_lists = async (what, pred, timeout = 15000) => {
		const until = Date.now() + timeout
		let lists = []
		for (;;) {
			lists = (await json_at(base, token, "/rilti/playlists"))?.playlists ?? []
			if (pred(lists)) return lists
			if (Date.now() > until)
				throw new Error(`waited ${timeout}ms for ${what}; the fold holds ${JSON.stringify(lists)}`)
			await sleep(250)
		}
	}

	// The app, from its own route, with the lane's cookie already set.
	await page.set_viewport(size)
	await page.goto(`${base}${APP}`)
	await wait_for(page, `!!document.querySelector(".rilti .tabs .lens")`, "the listening's own screen")
	await page.settle()

	// **The lane's session is the box's.** Every fact this walk asserts is read
	// back with this cookie, so a stack rebuilt under the run (two lanes share
	// one stack scratch, `shoot.mjs`'s header) would otherwise fail as six
	// mysteries. One door, one sentence.
	let standing = null
	const session = await history().then(
		(plays) => {
			standing = plays.length
			return null
		},
		(e) => e.message
	)
	if (session)
		throw new Error(
			`the lane's own session is not this box's (${session}) — the stack this run ` +
				`raised was probably rebuilt under it; re-run.`
		)
	baseline = standing

	// ── the drill, walked from wherever the island is standing ────────
	const level_is = (want, what = `the ${want} level`) =>
		wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === ${JSON.stringify(want)}`,
			what
		)
	/** The Artists lens is a tap on its *root* (`to_tab` clears the drill), so
	 *  this is the way in from any tab or level. */
	const at_artists = async () => {
		await page.click_expr(lens("Artists"))
		await level_is("artists")
	}
	/** Artists → one artist's albums: the root, then the artist's own card. */
	const into_artist = async (name = ARTIST) => {
		await at_artists()
		await wait_for(page, `!!${card_of(name)}`, `the “${name}” card`)
		await page.click_expr(`${card_of(name)}.querySelector(".open")`)
		await level_is("albums")
	}
	/** …and the album's sleeve opens its track list. */
	const into_album = async (title) => {
		await page.click_expr(`${card_of(title)}.querySelector(".open")`)
		await level_is("tracks", `“${title}”'s track list`)
	}
	/** The album's ▶: the quick play, from its first track. */
	const quick_play = async (title) => {
		await page.click_expr(`${card_of(title)}.querySelector(".play")`)
	}
	const top = () =>
		page.eval(`(() => { const s = document.querySelector(".rilti .scroll"); if (s) s.scrollTop = 0 })()`)
	/** **Take the hand off the glass** before a picture: a CDP click leaves the
	 *  pointer where it pressed, so the level the click opened would draw a
	 *  `:hover` row or sleeve the hand is not on. The empty ground right of the
	 *  column is no control's, so the picture's state is the state's. */
	const rest = () =>
		page.cmd("Input.dispatchMouseEvent", {
			type: "mouseMoved",
			x: size.width - 3,
			y: Math.round(size.height / 2),
		})
	const row_of = (i) => `document.querySelectorAll(".rilti .songs > li")[${i}]`

	// ── artists ───────────────────────────────────────────────────────
	//
	// **The root lists the tags, not the albums.** The seeded library has one
	// artist (the fold itself — two tags, their albums, their order — is
	// `browse.test.js`'s and `albums`' own claim), so the honest screen claim is
	// the seed's own tag and its count; and the root must not be the shelf.
	try {
		await at_artists()
		await wait_for(page, `document.querySelectorAll(".rilti .shelf li").length >= 1`, "an artist card")
		await page.settle()
		const head = await page.eval(HEAD)
		const cards = await page.eval(CARDS)
		add(
			"artists: the root is the Artists level",
			head.level === "artists",
			`main[data-level] is “${head.level}”`
		)
		add(
			"artists: the tab strip is Play / Artists / Playlists",
			JSON.stringify(head.tabs) === JSON.stringify(["Play", "Artists", "Playlists"]) &&
				head.active === "Artists",
			`the strip reads ${JSON.stringify(head.tabs)} with “${head.active}” lit`
		)
		add(
			"artists: the heading is “Artists”, with no way back",
			head.h1 === "Artists" && head.back === null,
			`h1 “${head.h1}”, .back ${JSON.stringify(head.back)}`
		)
		add(
			"artists: one card, the seed's own artist tag",
			cards.length === 1 && cards[0].name === ARTIST && cards[0].by === "2 albums",
			`the root draws ${cards.length} card(s): ${JSON.stringify(cards.map((c) => `${c.name} / ${c.by}`))}`
		)
		add(
			"artists: an artist card is not an album card",
			cards.every((c) => !c.play && !c.foot),
			`the card carries ▶ ${JSON.stringify(cards.map((c) => c.play))} and foot ` +
				`${JSON.stringify(cards.map((c) => c.foot))}`
		)
		await top()
		await rest()
		await page.settle(200)
		const m = await shoot("artists", size)
		no_overflow("artists", m)
		// **The root is not the album shelf**: one card here, two a level down.
		await page.click_expr(`${card_of(ARTIST)}.querySelector(".open")`)
		await level_is("albums")
		await wait_for(page, `document.querySelectorAll(".rilti .shelf li").length >= 1`, "an album card")
		const below = await page.eval(CARDS)
		add(
			"artists: the root is not the shelf — one card here, two below",
			cards.length === 1 && below.length === 2,
			`the root draws ${cards.length}, the artist's own level draws ${below.length}: ` +
				`${JSON.stringify(below.map((c) => c.name))}`
		)
		await page.click_expr(`document.querySelector(".rilti header .back")`)
		await level_is("artists", "the root, one level up")
		keep("artists", {
			head,
			cards,
			cards_below: below.map((c) => c.name),
			shots: {
				h1: m.named[".rilti header h1"],
				lede: m.named[".rilti header p"],
				card: m.named[".rilti .shelf li"],
				name: m.named[".rilti .shelf li .name"],
				by: m.named[".rilti .shelf li .by"],
			},
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("artists", false, e.message.split("\n")[0])
	}

	// ── albums ────────────────────────────────────────────────────────
	//
	// **The artist's own shelf**, in album-title order, as the flat shelf of
	// slice 1: each card's sleeve opens the tracks, its ▶ plays the album
	// through, and its foot says the count and offers a playlist. A tap on the
	// artist's card is the whole difference from the old walk.
	let door = null
	let night_key = null
	try {
		await into_artist()
		await wait_for(page, `document.querySelectorAll(".rilti .shelf li").length >= 1`, "an album card")
		await page.settle()
		const head = await page.eval(HEAD)
		const cards = await page.eval(CARDS)
		const names = cards.map((c) => c.name)
		add(
			"albums: two albums",
			cards.length === 2,
			`the shelf draws ${cards.length} cards: ${JSON.stringify(names)}`
		)
		add(
			"albums: the shelf's order",
			JSON.stringify(names) === JSON.stringify(titles),
			`the cards are ${JSON.stringify(names)}, the shelf's (artist, album) order is ${JSON.stringify(titles)}`
		)
		add(
			"albums: one artist, two album tags",
			cards.every((c) => c.by === ARTIST),
			`the cards say ${JSON.stringify(cards.map((c) => c.by))}, the seed's artist is “${ARTIST}”`
		)
		add(
			"albums: each track count",
			JSON.stringify(cards.map((c) => c.count)) ===
				JSON.stringify(in_shelf_order.map((a) => `${a.tracks.length} tracks`)),
			`the counts are ${JSON.stringify(cards.map((c) => c.count))}, the seed's are ` +
				`${JSON.stringify(in_shelf_order.map((a) => `${a.tracks.length} tracks`))}`
		)
		add(
			"albums: the level, the heading and the way up",
			head.level === "albums" && head.h1 === ARTIST && head.back?.text === "Artists",
			`data-level “${head.level}”, h1 “${head.h1}”, .back “${head.back?.text}”`
		)
		add(
			"albums: every card carries a ▶ and a ＋ playlist",
			cards.every((c) => c.play && c.keep && c.play_label === `Play “${c.name}”`),
			`the cards' ▶ are ${JSON.stringify(cards.map((c) => c.play_label))}, their ＋ ` +
				`${JSON.stringify(cards.map((c) => c.keep))}`
		)
		// **Two covers, one of each.** The corpus carries art on one album only
		// (`ALBUMS[0]`), so the honest claim is stronger than "every card is
		// blank": “Night Ferry” — whose nine files each wear the sleeve — draws a
		// picture and no bare sleeve, and “Paper Sun” — whose five carry none — draws it
		// and no picture. `cards` is in shelf order, which `titles` says.
		const card_named = (title) => cards[titles.indexOf(title)]
		const draws = (c) => (c?.picture ? "a picture" : c?.blank ? "the bare sleeve" : "nothing")
		add(
			"albums: a cover is honest",
			!!card_named(night.title)?.picture &&
				!card_named(night.title)?.blank &&
				!!card_named(paper.title)?.blank &&
				!card_named(paper.title)?.picture,
			`the cards draw ${JSON.stringify(cards.map((c) => `${c.name}: ${draws(c)}`))}; ` +
				`“${night.title}”'s ${night.tracks.length} files carry the sleeve and ` +
				`“${paper.title}”'s ${paper.tracks.length} carry none`
		)

		// **The track list, as the box groups it.** The albums level draws
		// counts, not rows; the order the walk asserts is the shelf's own answer
		// for the same rows the app read off kurji's socket — and the door's
		// answer now carries each track's measured length too.
		door = await json_at(base, token, "/rilti/shelf", {
			method: "POST",
			body: await seeded_rows(),
		})
		const by_title = new Map((door ?? []).map((a) => [a.title, a]))
		night_key = by_title.get(night.title)?.key ?? null
		add(
			"albums: the door groups two albums",
			door.length === 2,
			`POST /rilti/shelf answered ${door.length} albums: ${JSON.stringify((door ?? []).map((a) => a.key))}`
		)
		add(
			"albums: the door's order is the shelf's",
			JSON.stringify((door ?? []).map((a) => a.title)) === JSON.stringify(titles),
			`the door answered ${JSON.stringify((door ?? []).map((a) => a.title))}, ` +
				`the (artist, album) order is ${JSON.stringify(titles)}`
		)
		for (const album of in_shelf_order) {
			const got = by_title.get(album.title)
			if (!got) {
				add("albums: the door's album", false, `no album “${album.title}” in the shelf's answer`)
				continue
			}
			add(
				`albums: “${album.title}” filename order`,
				JSON.stringify(got.tracks.map((t) => t.id)) === JSON.stringify(album.tracks.map((t) => t.id)),
				`the door's tracks are ${JSON.stringify(got.tracks.map((t) => t.title))}, ` +
					`the filenames say ${JSON.stringify(album.tracks.map((t) => t.title))}`
			)
			// **Why this claim changed.** It used to end `got.cover === null`,
			// and truthfully: no seeded file carried art, so the shelf had no record
			// to name. The corpus now carries a picture on one album, so the claim
			// is the shelf's own rule instead of an absence — the art-less album
			// answers `null`, and the art-bearing one answers the record id of its
			// **first file by filename** that the box reported as carrying art
			// (`shelf.rs`; the expectation is computed the same way, off what the
			// probe said, not off this file's intention).
			add(
				`albums: “${album.title}” carries its own tags`,
				got.artist === ARTIST &&
					got.tracks.length === album.tracks.length &&
					got.cover === cover_id_of(album),
				`artist “${got.artist}”, ${got.tracks.length} tracks, cover ${JSON.stringify(got.cover)} ` +
					`(the first of its files with a picture is ${JSON.stringify(cover_id_of(album))})`
			)
			// **The new field on the door's answer**: every seeded file is a
			// two-second tone, and kurji's probe measured it, so every track must
			// answer a number near 2 — a row that answers no length is the walk's
			// `tracks` checkpoint claiming `0:02` out of thin air.
			add(
				`albums: “${album.title}” carries every track's measured length`,
				got.tracks.every((t) => typeof t.duration === "number" && Math.abs(t.duration - 2) <= 0.5),
				`the door's lengths are ${JSON.stringify(
					got.tracks.map((t) => `${t.title}: ${t.duration ?? "none"}`)
				)}`
			)
		}

		await top()
		await rest()
		await page.settle(200)
		const m = await shoot("albums", size)
		no_overflow("albums", m)
		keep("albums", {
			head,
			tab: m.named[".rilti header h1"]?.text,
			back: head.back?.text,
			active_lens: m.named[".rilti .tabs .lens.active"]?.text,
			cards,
			order: names,
			expected_order: titles,
			door: (door ?? []).map((a) => ({
				key: a.key,
				artist: a.artist,
				title: a.title,
				cover: a.cover,
				tracks: a.tracks.map((t) => t.title),
				durations: a.tracks.map((t) => (typeof t.duration === "number" ? t.duration : null)),
				ids: a.tracks.map((t) => t.id),
			})),
			night_key,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("albums", false, e.message.split("\n")[0])
	}

	// ── notch ─────────────────────────────────────────────────────────
	//
	// **The shell's corner is the island's to lay out around.** The machine says
	// what its parked pose covers; the heading owes it an indent and no number of
	// its own (`docs/ui/chrome.md`; `apps/auth/Index.svelte` pays it the same way
	// for every page below it). This is that rule read back off the screen at both
	// sizes — and it is the rule the screen this walk was built for broke:
	// “Albums” stood at x 17 under a gear that reaches roughly 40, and the lede's
	// first line ran through its teeth. The drill put a **new element** in the
	// corner band — the back chip above the heading — so it is held to the same
	// rule here, at both sizes, and the red proof still keeps the rule honest.
	try {
		const clearance = await page.eval(NOTCH)
		const red = notch_red_proof(clearance.corner)
		console.log(
			`[pixels]   red proof (${size.name}): a box in the gear's corner fails the clearance ` +
				`test, as it must — “${red}”`
		)
		add(
			"notch: the drill's back chip is on screen to be held clear",
			!!clearance.back,
			`the header's .back is ${JSON.stringify(clearance.back)}`
		)
		for (const [what, box] of [
			[".rilti header h1", clearance.h1],
			[".rilti header p", clearance.p],
			[".rilti header .back", clearance.back],
		]) {
			add(
				`notch: ${what} clears the gear's corner`,
				clears_corner(clearance.corner, box),
				`${JSON.stringify(box)} against the corner ${JSON.stringify(corner_rect(clearance.corner))}`
			)
			add(
				`notch: ${what} starts below the serration`,
				!!box && box.top >= clearance.corner.serration - 0.5,
				`top ${box?.top} against --serration-h ${clearance.corner.serration}`
			)
		}
		const m = await shoot("notch", size)
		no_overflow("notch", m)
		keep("notch", {
			corner: clearance.corner,
			corner_rect: corner_rect(clearance.corner),
			h1: clearance.h1,
			p: clearance.p,
			back: clearance.back,
			tabs: clearance.tabs,
			red_proof: red,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("notch", false, e.message.split("\n")[0])
	}

	// ── tracks ────────────────────────────────────────────────────────
	//
	// **The album, opened**: numbered rows in the shelf's filename order, each
	// with the length kurji measured, and a back chip that names the level it
	// goes up to. The time is the box's own probe (`audio_rows`), never the
	// seed's intention — a `0:02` written here would prove nothing about the
	// `duration` the shelf now carries.
	try {
		await into_album(night.title)
		await page.settle()
		const head = await page.eval(HEAD)
		const songs = await page.eval(SONGS)
		const rows = songs?.rows ?? []
		const probe = await probe_of()
		const want_times = night.tracks.map((t) => time_of(probe.get(t.id)))
		add(
			"tracks: the level, the heading and the way up",
			head.level === "tracks" && head.h1 === night.title && head.back?.text === ARTIST,
			`data-level “${head.level}”, h1 “${head.h1}”, .back “${head.back?.text}”`
		)
		add(
			"tracks: the list names the album's own key",
			!!songs && songs.album === night_key,
			`ol[data-album] is ${JSON.stringify(songs?.album)}, the door's key for ` +
				`“${night.title}” is ${JSON.stringify(night_key)}`
		)
		add(
			"tracks: nine rows in the album's own order",
			rows.length === night.tracks.length &&
				JSON.stringify(rows.map((r) => r.title)) === JSON.stringify(night.tracks.map((t) => t.title)),
			`the rows are ${JSON.stringify(rows.map((r) => r.title))}, the filenames say ` +
				`${JSON.stringify(night.tracks.map((t) => t.title))}`
		)
		add(
			"tracks: the rows are the seed's records in filename order",
			JSON.stringify(rows.map((r) => r.id)) === JSON.stringify(night.tracks.map((t) => t.id)),
			`the rows' data-id are ${JSON.stringify(rows.map((r) => r.id))}`
		)
		add(
			"tracks: no row is on before the album starts",
			rows.every((r) => !r.on),
			`the rows on are ${JSON.stringify(rows.map((r, i) => (r.on ? i + 1 : null)).filter(Boolean))}`
		)
		add(
			"tracks: every row is numbered from one",
			rows.every((r, i) => r.no === String(i + 1) && !r.no_svg),
			`the numbers are ${JSON.stringify(rows.map((r) => r.no))}`
		)
		add(
			"tracks: every row says the length kurji measured",
			rows.length === want_times.length &&
				JSON.stringify(rows.map((r) => r.time)) === JSON.stringify(want_times) &&
				want_times.every((s) => /^\d+:\d{2}$/.test(s)),
			`the rows say ${JSON.stringify(rows.map((r) => r.time))}, the probe says ` +
				`${JSON.stringify(night.tracks.map((t) => `${t.title}: ${probe.get(t.id)} → ${time_of(probe.get(t.id))}`))}`
		)
		await top()
		await rest()
		await page.settle(200)
		const m = await shoot("tracks", size)
		no_overflow("tracks", m)
		// **The back chip really goes up**: one tap to the artist's albums, one
		// more to the artists' root — the drill's way out is the chip, and the
		// head has to land where the chip promised.
		await page.click_expr(`document.querySelector(".rilti header .back")`)
		await level_is("albums", "the artist's albums, one tap up")
		const mid = await page.eval(HEAD)
		await page.click_expr(`document.querySelector(".rilti header .back")`)
		await level_is("artists", "the artists' root, two taps up")
		const root = await page.eval(HEAD)
		add(
			"tracks: the back chip goes up one level at a time",
			mid.level === "albums" &&
				mid.h1 === ARTIST &&
				mid.back?.text === "Artists" &&
				root.level === "artists" &&
				root.h1 === "Artists" &&
				root.back === null,
			`one tap: “${mid.h1}” (${mid.level}, back “${mid.back?.text}”); two: ` +
				`“${root.h1}” (${root.level}, back ${JSON.stringify(root.back)})`
		)
		keep("tracks", {
			head,
			album: songs?.album,
			night_key,
			rows,
			want_times,
			probe: night.tracks.map((t) => ({ id: t.id, title: t.title, duration: probe.get(t.id) })),
			back_walk: { mid: { level: mid.level, h1: mid.h1, back: mid.back?.text }, root: { level: root.level, h1: root.h1, back: root.back } },
			shots: {
				first: m.named[".rilti .songs li"],
				number: m.named[".rilti .songs li .no"],
				title: m.named[".rilti .songs li .title"],
				time: m.named[".rilti .songs li .time"],
			},
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("tracks", false, e.message.split("\n")[0])
	}

	// ── cover ─────────────────────────────────────────────────────────
	//
	// **One album's picture, end to end, and the other album's blank.** The
	// album's `cover` is a kurji record id the shelf's fold answered; the app
	// asks kurji for that record at the gallery's poster rung (`cover_src` is
	// `media_url("/kurji/kurji/" + id + "?" + POSTER_Q)`); kurji renders it from
	// the file's own attached art (`task/convert.rs`'s `audio_poster` →
	// `cover_art`, the bound a ceiling and never an upscale); and what lands is
	// a decoded picture in the tile. `cover_landed` is that whole road as one
	// assertion — which is what lets the red proof run it where there is nothing
	// to find, and fail by name if it passes anyway.
	try {
		await into_artist()
		await wait_for(page, `!!${card_of(night.title)}`, `the “${night.title}” card`)
		const want_cover = cover_id_of(night)
		if (!want_cover)
			throw new Error(
				`the box probed none of “${night.title}”'s ${night.tracks.length} files with a picture — ` +
					`the seed's art is not on this album, so there is no picture to prove`
			)
		// **The box is serving the poster, said once, with the lane's cookie.**
		// The seed warmed it before the browser opened (`measurements.corpus
		// .cover_warm` is how that went); this ask is the walk's own read of the
		// same artifact, so a build still running is named here rather than waited
		// out by an `<img>` that will not ask twice.
		const poster = `${base}/kurji/kurji/${want_cover}?type=image/webp&max=500_2`
		const answer = await fetch(poster, { headers: { cookie: `auth=${token}` } }).then(
			async (r) => {
				const type = (r.headers.get("content-type") ?? "").split(";")[0]
				await r.arrayBuffer().catch(() => {})
				return { status: r.status, type }
			},
			(e) => ({ status: 0, type: "", said: e.message })
		)
		add(
			"cover: the box serves the album's poster",
			answer.status === 200 && answer.type.startsWith("image/"),
			`the box answered ${answer.status} “${answer.type || answer.said || "no type"}” for “${poster}”`
		)
		// **The picture is a decode away, not a click away**, and an `<img>` that
		// got a build's answer is broken for good (the refusal is `no-store`, so
		// nothing cached stands in the way — the element does). Leaving the tab
		// and coming back renders a new one, which asks again.
		const picture_up = `(() => { const im = ${card_of(night.title)}?.querySelector(".open .cover img"); return !!im && im.complete && im.naturalWidth > 0 })()`
		await wait_for(page, picture_up, `the “${night.title}” tile's picture`, 20000).catch(
			async () => {
				await page.click_expr(lens("Play"))
				await page.settle(200)
				await into_artist()
				await wait_for(page, picture_up, `the “${night.title}” tile's picture, re-rendered`, 30000)
			}
		)
		// **The arrival, not the ask.** `page.responses` is where the browser logs
		// a picture's status and content type (a picture's body *is* the picture,
		// so `request_log` keeps no words for one). One page serves both sizes, so
		// on the second the last row for this url may be the first size's visit —
		// the same url and the same bytes either way, and `fromDiskCache` says so.
		const arrival = (url) => (page.responses ?? []).filter((r) => r.url === url).pop() ?? null
		const tile_of = async (title) => {
			const facts = await page.eval(TILE(title))
			if (facts?.img?.currentSrc) facts.response = arrival(facts.img.currentSrc)
			return facts
		}
		/** An assertion that throws, run where the walk collects: a pass answers
		 *  what it read (the numbers go to `keep`), a failure is one more reason. */
		const claim = (what, fn) => {
			try {
				return fn()
			} catch (e) {
				add(what, false, e.message)
				return null
			}
		}
		const night_tile = await tile_of(night.title)
		const paper_tile = await tile_of(paper.title)
		const night_landed = claim(`cover: “${night.title}”'s tile is a real landed picture`, () =>
			cover_landed(night_tile, { cover: want_cover })
		)
		add(
			`cover: “${paper.title}”'s tile is the bare sleeve, and no picture`,
			!!paper_tile?.blank && !paper_tile?.picture,
			`its .cover holds ${paper_tile?.picture ? "a picture" : paper_tile?.blank ? "the bare sleeve" : "nothing"}`
		)

		// **The red proof.** The same assertion the art-bearing tile has just
		// passed, run on the album that has no picture — where it must throw. A
		// run where it does not is a run whose every cover claim is vacuous, and
		// it fails here by name (`zoom.mjs`'s `red_proof`, same idea).
		const red = red_proof(paper_tile, { cover: cover_id_of(paper) })
		console.log(
			`[pixels]   red proof (${size.name}): the blank tile fails the cover assertion, as it must — “${red}”`
		)

		// **The bar, while a track plays**: its own cover (the same picture, the
		// same road), the place it says, the transports and the hairline.
		await quick_play(night.title)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(night.tracks[0].id)}`,
			"the bar on the album's first track"
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the album to play",
			10000
		)
		await wait_for(
			page,
			`(() => { const im = document.querySelector(".now .cover img"); return !!im && im.complete && im.naturalWidth > 0 })()`,
			"the bar's own picture",
			60000
		)
		// **The length is a separate landing from the play** (`loadedmetadata`, a
		// task or two after the `play` event): the bar's clock is `elapsed /
		// duration`, so a read before it is a clock with no `/` in it, and this
		// checkpoint is about the two numbers being there.
		await wait_for(
			page,
			`Number(document.querySelector(".now")?.dataset.duration ?? 0) > 0`,
			"the track's length in the bar",
			15000
		)
		const bar = await page.eval(NOW)
		const bar_landed = claim("cover: the bar's own cover is the album's picture too", () =>
			cover_landed(
				{
					album: "the now bar",
					cover: bar?.coverBox,
					picture: !!bar?.picture,
					blank: !!bar?.blank,
					img: bar?.img,
					response: bar?.img?.currentSrc ? arrival(bar.img.currentSrc) : null,
				},
				{ cover: want_cover }
			)
		)
		// **What the bar says, held to its own hooks.** The track's clock and the
		// album's place ride on the bar's `data-*` (`Index.svelte`), so the words
		// and the numbers are the app agreeing with itself — never with this
		// file's copy of the corpus. The title is read against the track the
		// bar's *own* index names, because these two seconds are short: a read a
		// beat after the tap may already be on track 2, and that is the album
		// playing, not a fault.
		const clock = /^(\d+):(\d{2}) \/ (\d+):(\d{2})$/.exec(bar?.clock ?? "")
		const place = /^(\d+) of (\d+)$/.exec(bar?.place ?? "")
		add(
			"cover: the bar names the queue's track and place",
			bar?.title === night.tracks[(bar?.index ?? 0) - 1]?.title &&
				!!place &&
				Number(place[1]) === bar?.index &&
				Number(place[2]) === bar?.tracks &&
				bar?.hooks?.place === bar?.place,
			`the bar says “${bar?.title}” at “${bar?.place}”; its hooks say ${bar?.index} of ` +
				`${bar?.tracks} (data-place “${bar?.hooks?.place}”), and the album's track ` +
				`${bar?.index} is “${night.tracks[(bar?.index ?? 0) - 1]?.title}”`
		)
		// **The track's own clock, not the album's number**: `m:ss / m:ss` from the
		// element's position and duration, and the two numbers are different ones
		// (`2 of 9` is never a clock, and the clock is never a place).
		add(
			"cover: the bar carries the track's own clock",
			!!clock &&
				bar?.clock !== bar?.place &&
				Math.abs((bar?.hooks?.position ?? -99) - (bar?.element?.time ?? 0)) <= 1.5 &&
				Math.abs((bar?.hooks?.duration ?? -99) - (bar?.element?.duration ?? 0)) <= 1.5,
			`the clock reads “${bar?.clock}” (hooks ${bar?.hooks?.position}s of ` +
				`${bar?.hooks?.duration}s), the element is at ${bar?.element?.time}s of ` +
				`${bar?.element?.duration}s, and the place is “${bar?.place}”`
		)
		add(
			"cover: the bar carries its transports",
			Array.isArray(bar?.acts) && bar.acts.filter(Boolean).length >= 3,
			`the bar's buttons are ${JSON.stringify(bar?.acts)}`
		)
		// **The played ink is the wave's own dash** (2026-12-03: the `<i>` hairline
		// this used to measure went with the bar's rewrite, and there is no box to
		// divide any more). The strip publishes the fraction it draws at
		// (`data-played`, six decimals) on its scrub region — *this track's* fraction
		// (`sound.position / sound.duration`), so the only honest zero is the start
		// of a track. One scrub region, drawn inside the band it fills.
		const played = bar?.progress?.played
		add(
			"cover: the played ink is a fraction of its own band",
			!!bar?.progress &&
				bar.progress.scrubs === 1 &&
				Number.isFinite(played) &&
				played >= 0 &&
				played <= 1 &&
				(played > 0 || bar?.hooks?.position === 0),
			`${JSON.stringify(bar?.progress)} — the wave draws ` +
				`${played == null ? "nothing" : `${Math.round(played * 1000) / 10}%`} at ` +
				`${bar?.hooks?.position}s of ${bar?.hooks?.duration}s`
		)
		// **The strip is the island's bottom edge, not a float in the column.** It
		// used to sit wherever its content happened to end — under the shelf, with
		// the page's empty ground below it — because it was `position: sticky` in a
		// document that did not scroll. A player at the bottom is furniture: its
		// box ends where the screen does, and it spans it.
		add(
			"cover: the strip is the island's bottom",
			!!bar?.bar &&
				Math.abs(bar.bar.y + bar.bar.h - bar.viewport.h) <= 1 &&
				Math.abs(bar.bar.x) <= 1 &&
				Math.abs(bar.bar.x + bar.bar.w - bar.viewport.w) <= 1,
			`the bar's box is ${JSON.stringify(bar?.bar)} on a ${JSON.stringify(bar?.viewport)} screen`
		)
		const m = await shoot("cover", size)
		no_overflow("cover", m)
		keep("cover", {
			cover: want_cover,
			poster,
			poster_answer: answer,
			from: night.tracks.filter((t) => t.has_cover).map((t) => ({ id: t.id, name: t.name })),
			art_album: night.title,
			blank_album: paper.title,
			tiles: {
				art: { card: night_tile?.card, landed: night_landed },
				blank: { card: paper_tile?.card, cover: paper_tile?.cover, picture: paper_tile?.picture },
			},
			bar: {
				title: bar?.title,
				clock: bar?.clock,
				place: bar?.place,
				index: bar?.index,
				tracks: bar?.tracks,
				acts: bar?.acts,
				cover: bar_landed,
				progress: bar?.progress,
				fraction: frac,
				box: bar?.bar,
				viewport: bar?.viewport,
				hooks: bar?.hooks,
				element: bar?.element,
			},
			red_proof: red,
			// The shots the harness took for the bar's own parts, so a picture of
			// the checkpoint can be read against the box each element really had.
			shots: {
				tile_img: m.named[".rilti .shelf li .cover img"],
				bar_cover: m.named[".now .cover"],
				bar_progress: m.named[".now .progress"],
				bar_fill: m.named[".now .progress [data-scrub][data-played]"],
			},
			overflowX: m.doc.overflowX,
		})

		// **Leave the bar quiet, and the history with it.** `through` counts one
		// fact per track from the album's first, so this play — the walk's, not
		// the album's — must not sit in front of the size's real listening.
		// Stopping writes exactly one `stop` fact (the app reports a departure,
		// `report.js`), so the wait is for that fact to land and *then* for the
		// fold's new length: the anchor moves past the walk's own fact only, and
		// never past a listen it is judging.
		await page.click_expr(act("Stop the album"))
		await wait_for(page, `!document.querySelector(".now")`, "the stop")
		// The fact names whichever track the bar stood on — these two seconds are
		// short — so the wait is for *a* departure of this walk's own, and the
		// first `stop` in this size's slice is it (nothing else here stops).
		await wait_history("the cover checkpoint's own stop fact", (p) =>
			p.some((x) => x.ended === "stop")
		)
		baseline = (await history()).length
	} catch (e) {
		add("cover", false, e.message.split("\n")[0])
	}

	// ── background ────────────────────────────────────────────────────
	//
	// **Leaving the island is not leaving the sound** (`@stores/sound`'s header)
	// **and it is not leaving the queue either** (`@stores/queue`: the queue is
	// the shell's now, and so is the subscription that advances it). The owner's
	// report: *"album doesn't continue playing in the background (once the song
	// playing stops that's it) and going back into rilti doesn't stay in sync
	// when playing in background"*. So this checkpoint walks exactly that: play
	// the album from its tile's ▶, cross to another pose, come back — the bar on
	// the track that is playing and its clock running — then cross away again and
	// let a two-second track play out with chunk on screen, and find the queue
	// one track on and the departure in the history as `done`.
	try {
		await into_artist()
		await quick_play(night.title)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the album to play before the crossing",
			15000
		)
		const left = await page.eval(QUEUE)

		// ── out: another pose, the same sound ──
		await page.eval(cross_to("/app/chunk"))
		await wait_for(page, `document.body.dataset.island === "chunk"`, "the chunk pose")
		await page.settle(300)
		// The element is the shell's, so it is still in the document and still
		// unpaused with rilti gone (`[data-sound]` lives in the roost, not in an
		// island's tree).
		const away = await page.eval(
			`(() => { const el = document.querySelector("[data-sound]"); return el && { paused: el.paused, src: el.currentSrc || el.getAttribute("src") || "" } })()`
		)
		add(
			"background: the sound keeps playing with another island on screen",
			!!away && away.paused === false && night.tracks.some((t) => t.id === record_of(away.src)),
			`[data-sound] paused ${away?.paused} on “${away?.src}”; the album's ids are ` +
				`${JSON.stringify(night.tracks.map((t) => t.id))}`
		)

		// ── back: the bar reads the queue that is playing ──
		await page.eval(cross_to(APP))
		await wait_for(
			page,
			`document.body.dataset.island === "rilti" && !!document.querySelector(".now")`,
			"rilti's bar after the round trip",
			20000
		)
		await wait_for(
			page,
			`Number(document.querySelector(".now")?.dataset.duration ?? 0) > 0`,
			"the playing track's length after the round trip",
			15000
		)
		const back = await page.eval(QUEUE)
		const on_air = record_of(back.element?.src)
		// **Same track, or the one after** if a two-second song ended during the
		// crossing — and *never* a fresh queue starting again at track 1, which
		// is what a re-mounted island used to draw.
		const kept = back.index === left.index
		add(
			"background: the bar comes back in sync with the sound",
			back.playing === "true" &&
				back.element?.paused === false &&
				on_air === back.track &&
				back.title === night.tracks[back.index - 1]?.title &&
				(kept ? back.track === left.track : back.index > left.index),
			`the bar says “${back.title}” (${back.index} of ${back.tracks}, track ${back.track}) ` +
				`while the element holds ${on_air}; it left on track ${left.index} (${left.track}) ` +
				`and the round trip ${kept ? "changed nothing" : `moved on to ${back.index}`}`
		)

		// **The clock is the track's, and it runs.** Two reads a beat apart on the
		// same track: the position moved, the words are `m:ss / m:ss` (never a
		// dash), and they are the element's own seconds.
		let tick = null
		const began = Date.now()
		while (!tick && Date.now() - began < 15000) {
			const a = await page.eval(QUEUE)
			await sleep(1000)
			const b = await page.eval(QUEUE)
			// the same track, and the bar's own whole-second number really moved
			if (a.track && a.track === b.track && a.element && b.element && b.position > a.position)
				tick = { a, b }
		}
		const CLOCK = /^(\d+):(\d{2}) \/ (\d+):(\d{2})$/
		add(
			"background: the bar's clock is the track's, and it runs",
			!!tick &&
				CLOCK.test(tick.a.clock ?? "") &&
				CLOCK.test(tick.b.clock ?? "") &&
				!String(tick.a.clock).includes("—") &&
				tick.b.position > tick.a.position &&
				Math.abs(tick.a.position - tick.a.element.time) <= 1.5 &&
				Math.abs(tick.b.position - tick.b.element.time) <= 1.5 &&
				tick.a.clock === `${mss(tick.a.position)} / ${mss(tick.a.duration)}` &&
				tick.a.duration > 0,
			`the clock reads “${tick?.a?.clock}” then “${tick?.b?.clock}” with the hooks at ` +
				`${tick?.a?.position}s → ${tick?.b?.position}s of ` +
				`${tick?.a?.duration}s; the element was at ${tick?.a?.element?.time}s → ` +
				`${tick?.b?.element?.time}s`
		)
		// **Two different numbers.** The place is the album's (`2 of 9`), the clock
		// is the song's, and neither is the other: they are different strings, the
		// place names the album's length, and the clock names the track's.
		const PLACE = /^(\d+) of (\d+)$/
		const place = PLACE.exec(tick?.a?.place ?? "")
		add(
			"background: the place and the clock are two different numbers",
			!!place &&
				Number(place[1]) === tick?.a?.index &&
				Number(place[2]) === tick?.a?.tracks &&
				tick?.a?.place !== tick?.a?.clock &&
				mss(tick?.a?.duration) !== mss(Number(place?.[2])),
			`the bar says “${tick?.a?.clock}” (the track) and “${tick?.a?.place}” (the album) ` +
				`— ${tick?.a?.index} of ${tick?.a?.tracks} tracks left in the queue`
		)

		// ── out again: a track plays out over another island ──
		// The queue is the store's, so this is the whole point: nothing on the
		// rilti island is running, and the two-second track still hands the next
		// one to the shell's element — and the fact it leaves behind is `done`,
		// posted by the store (`report.js`), the same word a track heard out in
		// rilti writes.
		const heard = (await page.eval(QUEUE)).track
		await page.eval(cross_to("/app/chunk"))
		await wait_for(page, `document.body.dataset.island === "chunk"`, "the chunk pose again")
		const SOUND_SRC = `(() => { const el = document.querySelector("[data-sound]"); return el && (el.currentSrc || el.getAttribute("src") || "") })()`
		let moved_to = heard
		for (const until = Date.now() + 15000; moved_to === heard && Date.now() < until; ) {
			moved_to = record_of(await page.eval(SOUND_SRC)) ?? heard
			if (moved_to === heard) await sleep(150)
		}
		add(
			"background: the album advances with another island on screen",
			moved_to !== heard && night.tracks.some((t) => t.id === moved_to),
			`the element moved from ${heard} to ${moved_to} while chunk was on screen`
		)
		const plays = await wait_history(
			"the track heard out in chunk",
			(p) => p.some((x) => x.id === heard)
		)
		const fact = plays.filter((x) => x.id === heard).at(-1)
		add(
			"background: a track heard out in the other island is a done fact",
			fact?.ended === "done" && (fact?.heard_ms ?? 0) > 0,
			`the fact for ${heard} is ${JSON.stringify(fact)} — posted with no rilti island ` +
				"mounted (the queue's store wrote it)"
		)

		// ── back once more: where the sound is, the bar is ──
		await page.eval(cross_to(APP))
		await wait_for(
			page,
			`document.body.dataset.island === "rilti" && !!document.querySelector(".now")`,
			"rilti's bar after the second round trip",
			20000
		)
		const round = await page.eval(QUEUE)
		add(
			"background: coming back finds the queue where the sound is",
			round.playing === "true" &&
				record_of(round.element?.src) === round.track &&
				round.track !== heard,
			`the bar says track ${round.track} (${round.index} of ${round.tracks}) and the ` +
				`element holds ${record_of(round.element?.src)}; it was on ${heard} when we left`
		)
		// **A mounted island reads the shelf again.** The bar is the shell's and is
		// already on the right track, but the column under it is still “Reading the
		// library…” for a frame or two after a crossing. A picture of the bar is not
		// a picture of a loading line, so the read the island asked for lands first —
		// no assertion here, only a cleaner shot.
		await wait_for(
			page,
			`(() => { const s = document.querySelector(".rilti .said"); return !s || !/Reading the library/.test(s.textContent) })()`,
			"the shelf read after the round trip",
			20000
		)
		const m = await shoot("background", size)
		no_overflow("background", m)
		keep("background", {
			left: { track: left.track, index: left.index, clock: left.clock, place: left.place },
			away,
			back: {
				track: back.track,
				index: back.index,
				title: back.title,
				clock: back.clock,
				place: back.place,
				position: back.position,
				duration: back.duration,
				element: back.element,
			},
			tick: tick && { from: tick.a, to: tick.b },
			clock_format: CLOCK.source,
			place_format: PLACE.source,
			heard,
			moved_to,
			fact,
			round: { track: round.track, index: round.index, playing: round.playing },
			shots: {
				bar: m.named[".now"],
				clock: m.named[".now .at"],
				progress: m.named[".now .progress [data-scrub][data-played]"],
			},
			overflowX: m.doc.overflowX,
		})

		// **Leave the bar quiet, and the history with it**: the same anchor the
		// `cover` checkpoint sets, past this checkpoint's own listening.
		await page.click_expr(act("Stop the album"))
		await wait_for(page, `!document.querySelector(".now")`, "the stop")
		await wait_history("the background checkpoint's own stop fact", (p) =>
			p.some((x) => x.ended === "stop")
		)
		baseline = (await history()).length
	} catch (e) {
		add("background", false, e.message.split("\n")[0])
	}

	// ── play ──────────────────────────────────────────────────────────
	//
	// **The ▶ on the sleeve plays the album through**, from its first track —
	// the owner's *quickly put it AS the playlist and play it*. The claims a
	// picture cannot carry: the queue's place (`1 of 9`), the element holding
	// the album's first record, and the tile itself wearing the meter and
	// `li.on`, so "this is the record that is on" is something the screen says.
	const first = night.tracks[0]
	const second = night.tracks[1]
	const third = night.tracks[2]
	const last = night.tracks[night.tracks.length - 1]
	try {
		await into_artist()
		await quick_play(night.title)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(first.id)}`,
			"the queue on track 1"
		)
		await wait_for(
			page,
			`(() => { const el = document.querySelector("[data-sound]"); return !!el && !el.paused })()`,
			"the shell's element to play",
			10000
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the album to play",
			10000
		)
		const q = await page.eval(QUEUE)
		add(
			"play: the ▶ starts the album from its first track",
			q.index === 1 &&
				q.tracks === night.tracks.length &&
				q.track === first.id &&
				q.place === "1 of 9",
			`the bar says “${q.title}”, ${q.index} / ${q.tracks}, place “${q.place}”, ` +
				`data-track ${q.track} (the seed's first is ${first.id})`
		)
		add(
			"play: the element plays the album's first record",
			q.element?.paused === false && record_of(q.element?.src) === first.id,
			`[data-sound] paused ${q.element?.paused} on “${q.element?.src}”`
		)
		const cards = await page.eval(CARDS)
		const tile = cards.find((c) => c.name === night.title)
		add(
			"play: the tile that is on wears the meter and is lit",
			!!tile?.mark && !!tile?.on,
			`“${night.title}”'s card has mark ${tile?.mark} and li.on ${tile?.on}; the cards ` +
				`are ${JSON.stringify(cards.map((c) => `${c.name}: ${c.on ? "on" : "off"}`))}`
		)
		await top()
		await rest()
		const m = await shoot("play", size)
		no_overflow("play", m)
		keep("play", {
			head: await page.eval(HEAD),
			bar: {
				title: q.title,
				index: q.index,
				tracks: q.tracks,
				track: q.track,
				place: q.place,
				album: q.album,
				playing: q.playing,
			},
			element: q.element,
			tile: tile && { name: tile.name, mark: tile.mark, on: tile.on },
			cards: cards.map((c) => ({ name: c.name, on: c.on, mark: c.mark })),
			shots: { sleeve: m.named[".rilti .shelf li .cover"], mark: m.named[".rilti .shelf li .cover img"] },
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("play", false, e.message.split("\n")[0])
	}

	// ── tap ───────────────────────────────────────────────────────────
	//
	// **A track row starts the album there** (`@stores/queue`'s `begin_at`): the
	// whole album is the queue and the tap chooses where it stands, so the bar
	// says `3 of 9` and the rest follows. The row that is on wears the meter
	// where its number was, rows 1–2 do not, and the track the tap *left* is a
	// departure fact in the box's history — read back after the step, exactly as
	// `skip` reads its own.
	try {
		// The tracks are two seconds long: restart the album so the row tap
		// leaves a known track, then give the restart's own departure fact time
		// to land before the anchor is taken.
		await quick_play(night.title)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(first.id)}`,
			"the album restarted on track 1",
			10000
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the restarted album to play",
			10000
		)
		await sleep(400)
		const before = await page.eval(QUEUE)
		const mark = (await history()).length
		await into_album(night.title)
		await wait_for(
			page,
			`document.querySelectorAll(".rilti .songs > li").length === ${night.tracks.length}`,
			"the album's track list"
		)
		await page.click_expr(`${row_of(2)}.querySelector(".song")`)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(third.id)}`,
			"the bar on the album's third track"
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the third track to play",
			10000
		)
		const q = await page.eval(QUEUE)
		const songs = await page.eval(SONGS)
		const rows = songs?.rows ?? []
		add(
			"tap: the row tap starts the album at that track",
			q.index === 3 && q.tracks === night.tracks.length && q.place === "3 of 9",
			`the bar says “${q.title}”, ${q.index} / ${q.tracks} (place “${q.place}”)`
		)
		add(
			"tap: the bar names the row's record",
			q.track === third.id && record_of(q.element?.src) === third.id && q.element?.paused === false,
			`data-track ${q.track} (the seed's third is ${third.id}), the element holds ` +
				`${record_of(q.element?.src)} (paused ${q.element?.paused})`
		)
		add(
			"tap: the row that is on wears the meter, and rows 1–2 do not",
			rows.length === night.tracks.length &&
				rows[2]?.on === true &&
				rows[2]?.no_svg === true &&
				rows[0]?.on === false &&
				rows[1]?.on === false,
			`the rows' marks are ${JSON.stringify(
				rows.map((r, i) => `${i + 1}:${r.on ? "on" : "off"}${r.no_svg ? "+meter" : `=${r.no}`}`)
			)}`
		)
		// **The fact, not the picture**: the departure of the track the row tap
		// left, posted by the queue's reporter and folded back for this walk's own
		// session. The anchor (`mark`) is past the restart's own `stop`, so the
		// fact found here is the row tap's.
		const plays = await wait_history(
			"the row tap's departure fact",
			(p) =>
				p
					.slice(Math.max(0, mark - baseline))
					.some((x) => x.id === before.track && ["stop", "skip"].includes(x.ended))
		)
		const fact = plays
			.slice(Math.max(0, mark - baseline))
			.filter((x) => x.id === before.track)
			.at(-1)
		add(
			"tap: the row tap leaves a fact for the track it left",
			before.track === first.id &&
				before.index === 1 &&
				fact?.id === first.id &&
				["stop", "skip"].includes(fact?.ended) &&
				(fact?.heard_ms ?? 0) > 0,
			`the row tap left “${before.title}” (index ${before.index}); the box folded ` +
				`${JSON.stringify(fact)} after the step`
		)
		await top()
		await rest()
		await page.settle(150)
		const m = await shoot("tap", size)
		no_overflow("tap", m)
		keep("tap", {
			head: await page.eval(HEAD),
			before: { track: before.track, title: before.title, index: before.index, position: before.position },
			bar: {
				title: q.title,
				index: q.index,
				tracks: q.tracks,
				track: q.track,
				place: q.place,
				album: q.album,
				playing: q.playing,
			},
			element: q.element,
			rows: rows.map((r) => ({ no: r.no, no_svg: r.no_svg, title: r.title, time: r.time, on: r.on })),
			fact,
			shots: {
				on_row: m.named[".rilti .songs li"],
				meter: m.named[".rilti .songs li .no"],
				time: m.named[".rilti .songs li .time"],
			},
			overflowX: m.doc.overflowX,
		})
		// Leave the bar quiet, and anchor past this checkpoint's own facts.
		await page.click_expr(act("Stop the album"))
		await wait_for(page, `!document.querySelector(".now")`, "the stop")
		await sleep(400)
		baseline = (await history()).length
	} catch (e) {
		add("tap", false, e.message.split("\n")[0])
	}

	// ── playing ───────────────────────────────────────────────────────
	try {
		await into_artist()
		await quick_play(night.title)
		await wait_for(page, `!!document.querySelector(".now")`, "the now bar")
		await wait_for(
			page,
			`document.querySelector(".now").dataset.track === ${JSON.stringify(first.id)}`,
			"the queue on track 1"
		)
		// The press is the gesture; the sound is the proof: the store's own
		// `play()` resolves in a tick and the metadata lands with it, so this is
		// a wait for a clock that moves, not for an event (`audio.mjs`'s
		// `transport_works` asks the same of the family player).
		await wait_for(
			page,
			`(() => { const el = document.querySelector("[data-sound]"); return !!el && !el.paused })()`,
			"the shell's element to play",
			10000
		)
		const started = await page.eval(QUEUE)
		await sleep(900)
		const moving = await page.eval(QUEUE)
		add(
			"playing: the store says playing",
			moving.playing === "true",
			`the bar's data-playing is “${moving.playing}” (the store's own $sound.playing)`
		)
		add(
			"playing: the element is unpaused and the clock moves",
			!!moving.element &&
				moving.element.paused === false &&
				moving.element.time > started.element.time &&
				moving.element.time > 0,
			`[data-sound] paused ${moving.element?.paused}, currentTime ${started.element?.time} → ` +
				`${moving.element?.time} of ${moving.element?.duration} (src ${moving.element?.src})`
		)
		add(
			"playing: the element holds this record",
			!!moving.element && moving.element.src.includes(`/kurji/kurji/${first.id}`),
			`the element's src is “${moving.element?.src}”, the track's id is ${first.id}`
		)
		add(
			"playing: the queue names track 1",
			moving.index === 1 && moving.tracks === night.tracks.length && moving.title === first.title,
			`the bar says “${moving.title}”, ${moving.index} / ${moving.tracks} ` +
				`(“${moving.clock}”, place “${moving.place}”)`
		)
		add(
			"playing: no refusal",
			moving.element?.error == null,
			`the element carries error ${moving.element?.error}`
		)
		const m = await shoot("playing", size)
		no_overflow("playing", m)
		const { fit, hit, red_proof } = await bar_holds(page, size, add)
		keep("playing", {
			bar: { title: moving.title, index: moving.index, tracks: moving.tracks, album: moving.album, fit },
			playing: moving.playing,
			element: moving.element,
			clock: { from: started.element?.time, to: moving.element?.time },
			hit,
			red_proof,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("playing", false, e.message.split("\n")[0])
	}

	// ── skip ──────────────────────────────────────────────────────────
	try {
		// **From the album's first track, freshly**: these tracks are two
		// seconds long and this checkpoint's claim is about the *first* track's
		// skip fact, so the walk restarts the album rather than racing the track
		// it left `playing` on. The restart's own departure is a `stop`; the wait
		// below asks for the *last* fact to be the first track's `skip`, which is
		// what the press just wrote.
		await quick_play(night.title)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(first.id)}`,
			"the album restarted on its first track",
			10000
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the first track to play",
			10000
		)
		await page.click_expr(act("Next track"))
		await wait_for(
			page,
			`document.querySelector(".now").dataset.track === ${JSON.stringify(second.id)}`,
			"the queue on track 2"
		)
		// **The fact, not the picture.** The app reports the departure
		// (`report.js`) with the position the hand left it at; the box folds it
		// back for the session that wrote it, which is this walk's own cookie.
		const plays = await wait_history(
			"the first track's skip fact",
			(p) => p.at(-1)?.id === first.id && p.at(-1)?.ended === "skip"
		)
		const fact = plays.filter((x) => x.id === first.id).at(-1)
		add(
			"skip: the first track was skipped",
			fact?.ended === "skip",
			`the fact for ${first.title} says ${JSON.stringify(fact)}`
		)
		add(
			"skip: the bar says where the hand left it",
			(fact?.heard_ms ?? 0) > 0,
			`heard_ms ${fact?.heard_ms} (a skip carries the position on the bar)`
		)
		const q = await page.eval(QUEUE)
		add(
			"skip: the queue landed track 2",
			q.index === 2 && q.title === second.title,
			`the bar says “${q.title}”, ${q.index} / ${q.tracks}`
		)
		// The store's `playing` is the element's own `play` event, one task after
		// the queue moved — so the wait is the bar's hook (the next track really
		// started), and a track that never starts is the picture's own red line
		// rather than a missing shot.
		const resumed = await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the second track to play",
			10000
		).then(
			() => true,
			() => false
		)
		const after = await page.eval(QUEUE)
		add(
			"skip: still playing",
			resumed && after.playing === "true" && after.element?.paused === false,
			`data-playing “${after.playing}”, [data-sound] paused ${after.element?.paused}`
		)
		const m = await shoot("skip", size)
		no_overflow("skip", m)
		keep("skip", {
			bar: { title: after.title, index: after.index, tracks: after.tracks },
			playing: after.playing,
			element: after.element,
			played: { id: first.id, title: first.title },
			fact,
			history: plays.length,
			overflowX: m.doc.overflowX,
		})
		// **`through` counts from this very fact**: the slice it reads starts at
		// the album's first track's `skip`, so the restart's own `stop` — a fact
		// this file wrote, not a listen it is judging — can never stand in front
		// of the nine.
		baseline = baseline + plays.lastIndexOf(fact)
	} catch (e) {
		add("skip", false, e.message.split("\n")[0])
	}

	// ── through ───────────────────────────────────────────────────────
	try {
		// Step to the last track, then let **it** end: the album's own end is
		// `step(1)` with no next (`Index.svelte`), which reports `done` and stops.
		// Each press is waited on by the bar's own index, so a track that played
		// out under the hand (two seconds is short) cannot make the walk skip two.
		for (let guard = 0; guard < night.tracks.length + 2; guard++) {
			const at = await page.eval(
				`Number(document.querySelector(".now")?.dataset.index ?? 0)`
			)
			if (at >= night.tracks.length) break
			await page.click_expr(act("Next track"))
			await wait_for(
				page,
				`Number(document.querySelector(".now")?.dataset.index ?? 0) > ${at}`,
				`the queue past ${at}`,
				8000
			)
			// A hand's pace, not a metronome's: a beat of real playback before
			// the next press, so each skip's `heard_ms` is a position on the bar
			// rather than a race with `play()`.
			await sleep(250)
		}
		const at_last = await page.eval(QUEUE)
		add(
			"through: the last track is on",
			at_last.index === night.tracks.length && at_last.title === last.title,
			`the bar says “${at_last.title}”, ${at_last.index} / ${at_last.tracks}`
		)
		await wait_for(page, `!document.querySelector(".now")`, "the album's own end", 20000)
		const done = await page.eval(QUEUE)
		add("through: the queue is done", done.now === false, "the bar is still on screen")
		add(
			"through: the element stopped",
			done.element?.paused !== false,
			`[data-sound] paused ${done.element?.paused}`
		)

		// One fact per track, in filename order, the last `done`. The slice is
		// anchored on the album's own first track's `skip` (the anchor `skip`
		// left), so nothing this walk wrote before the album's real listening is
		// in it.
		const night_ids = night.tracks.map((t) => t.id)
		const plays = await wait_history(
			"one fact per track",
			(p) => night_ids.every((id) => p.some((x) => x.id === id))
		)
		const from = plays.findIndex((x) => x.id === night_ids[0])
		const mine = plays.slice(from < 0 ? 0 : from).filter((x) => night_ids.includes(x.id))
		add(
			"through: one fact per track",
			mine.length === night_ids.length,
			`${mine.length} facts for ${night_ids.length} tracks: ${JSON.stringify(mine.map((x) => x.id))}`
		)
		add(
			"through: the facts are in filename order",
			JSON.stringify(mine.map((x) => x.id)) === JSON.stringify(night_ids),
			`the log reads ${JSON.stringify(mine.map((x) => x.id))}, ` +
				`the filenames say ${JSON.stringify(night_ids)}`
		)
		add(
			"through: the last track ran out",
			mine.at(-1)?.ended === "done",
			`the last fact is ${JSON.stringify(mine.at(-1))}`
		)
		add(
			"through: a skip is in the log",
			mine.some((x) => x.ended === "skip"),
			`the endings are ${JSON.stringify(mine.map((x) => x.ended))}`
		)
		const m = await shoot("through", size)
		no_overflow("through", m)
		keep("through", {
			queue_done: done.now === false,
			element: done.element,
			facts: mine,
			order: mine.map((x) => x.id),
			expected_order: night_ids,
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("through", false, e.message.split("\n")[0])
	}

	// ── next ──────────────────────────────────────────────────────────
	//
	// **The ranker can answer with nothing** (`suggest.js::quiet_of`,
	// `docs/ui/rilti.md` §5.2): once a size has played the corpus through, every
	// candidate is braked, so the Play tab draws no rail and says *Nothing
	// stands out right now — no record has earned the next play.* Both states
	// are the page's own answer; the walk waits for either and asserts whichever
	// the ranker gave it — a quiet rank is not a bug the picture should fail on,
	// and a tap on a pick that does not exist is not a claim this walk can make.
	const QUIET_SAID = "Nothing stands out right now — no record has earned the next play."
	try {
		await page.click_expr(lens("Play"))
		await wait_for(
			page,
			`(document.querySelector(".rilti header h1")?.textContent || "").trim() === "Play"`,
			"the Play tab"
		)
		await wait_for(
			page,
			`document.querySelectorAll(".rilti .shelf li").length > 0 || ` +
				`(document.querySelector(".rilti .rail-col .said")?.textContent || "").trim() === ` +
				JSON.stringify(QUIET_SAID),
			"the rank's rail or its quiet line"
		)
		await page.settle()
		const rail = await page.eval(CARDS)
		const quiet = await page.eval(
			`(document.querySelector(".rilti .rail-col .said")?.textContent || "").trim()`
		)

		// **The ranker's own words, as the box answered them.** The page's own
		// request and its answer are both in the browser's request log, so this
		// is not a re-ask at a second (or a history) that may have moved: the
		// rail must draw exactly the sentences the box handed *it*.
		const sent = await page.request_log({ match: (r) => r.url.includes("/rilti/suggest") })
		const answered = sent.filter((r) => !!r.body)
		const last_sent = answered.at(-1)
		let asked = []
		try {
			asked = JSON.parse(last_sent?.body ?? "null")?.picks ?? []
		} catch {
			asked = []
		}

		if (!rail.length) {
			// **Nothing stood out** — the sentence is the tab's whole answer: no
			// rows to read a reason off, no pick to tap. The tap is skipped on
			// purpose and the reason is kept with the numbers.
			add(
				"next: the ranker had nothing to offer, and the tab says so",
				quiet === QUIET_SAID,
				`the Play tab draws ${rail.length} picks; its line reads “${quiet}” ` +
					`(the quiet answer's sentence is “${QUIET_SAID}”)`
			)
			const m = await shoot("next", size)
			no_overflow("next", m)
			keep("next", {
				rail: [],
				quiet,
				door: asked.map((p) => ({ title: p.title, why: p.why, score: p.score })),
				page_body: last_sent?.post ?? null,
				tapped: null,
				why: "no pick to tap — every candidate was braked, so the lead press is skipped",
				overflowX: m.doc.overflowX,
			})
		} else {
			add(
				"next: the rail is drawn",
				rail.length > 0,
				`the Play tab draws ${rail.length} picks`
			)
			add(
				"next: every pick carries a sentence",
				rail.length > 0 && rail.every((p) => p.why.length > 2 && /^[a-z]/.test(p.why)),
				`the reasons are ${JSON.stringify(rail.map((p) => p.why))}`
			)
			add(
				"next: the sentence is the ranker's own",
				rail.length > 0 &&
					JSON.stringify(rail.map((p) => `${p.name}: ${p.why}`)) ===
						JSON.stringify(asked.slice(0, rail.length).map((p) => `${p.title}: ${p.why}`)),
				`the rail says ${JSON.stringify(rail.map((p) => `${p.name}: ${p.why}`))}; ` +
					`the box answered ${JSON.stringify(asked.map((p) => `${p.title}: ${p.why}`))} ` +
					`to the page's own ask (${last_sent ? "read off the request log" : "no answer logged"})`
			)
			// **A tap queues it**: the pick's own album, on its first track.
			const pick = rail[0]
			const pick_album = seeded.find((a) => a.title === pick?.name)
			if (!pick_album) throw new Error(`the rail's first pick “${pick?.name}” is not a seeded album`)
			await page.click_expr(`${card_of(pick.name)}.querySelector(".open")`)
			await wait_for(
				page,
				`document.querySelector(".now")?.dataset.track === ${JSON.stringify(pick_album.tracks[0].id)}`,
				`a tap on “${pick.name}” to queue its first track`
			)
			// The store's `playing` follows the element's own `play` event, and that
			// event lands a task after `el.paused` flips — so the wait is for the
			// bar's own hook, which is the state this assertion is about (and, a
			// breath later, the element it came from).
			await wait_for(
				page,
				`document.querySelector(".now")?.dataset.playing === "true"`,
				"the tapped pick to play",
				10000
			)
			const q = await page.eval(QUEUE)
			add(
				"next: the tap queued the pick",
				q.index === 1 &&
					q.tracks === pick_album.tracks.length &&
					q.playing === "true" &&
					q.element?.paused === false,
				`the bar says “${q.title}”, ${q.index} / ${q.tracks}, data-playing “${q.playing}”, ` +
					`[data-sound] paused ${q.element?.paused}`
			)
			const m = await shoot("next", size)
			no_overflow("next", m)
			keep("next", {
				rail: rail.map((p) => ({ title: p.name, why: p.why })),
				door: asked.map((p) => ({ title: p.title, why: p.why, score: p.score })),
				page_body: last_sent?.post ?? null,
				tapped: { album: pick.name, track: q.title, index: q.index, tracks: q.tracks },
				overflowX: m.doc.overflowX,
			})
			// Leave the bar quiet for the playlist's own tap.
			await page.click_expr(act("Stop the album"))
			await wait_for(page, `!document.querySelector(".now")`, "the stop")
		}
	} catch (e) {
		add("next", false, e.message.split("\n")[0])
	}

	// ── playlist ──────────────────────────────────────────────────────
	try {
		// A clean slate, made through the app: a list this walk made on an
		// earlier size (or an earlier kept run) is deleted through its row's
		// ⋯ → *Delete list…* → the confirm's *Delete* (C11: a family list is not
		// thrown away by one press beside its play press, `docs/ui/rilti.md`
		// §5.1) — so each size's list is made from the album and its tracks are
		// the album's, in the album's order.
		let lists = (await json_at(base, token, "/rilti/playlists"))?.playlists ?? []
		for (const list of lists.filter((l) => l.name === night.title)) {
			await page.click_expr(lens("Playlists"))
			const row = await page.eval(`!!${list_of(night.title)}`)
			if (!row) continue
			await page.click_expr(`${list_of(night.title)}.querySelector(".head .more")`)
			await wait_for(page, `!!document.querySelector(".surface .drop")`, "the row's menu")
			await page.click_expr(`document.querySelector(".surface .drop")`)
			await wait_for(page, `!!document.querySelector(".modal")`, "the delete's confirm")
			await page.click_expr(
				`[...document.querySelectorAll(".modal button")].find((b) => (b.textContent || "").trim() === "Delete")`
			)
			lists = await wait_lists(
				`the “${night.title}” list to be gone`,
				(ls) => !ls.some((l) => l.id === list.id)
			)
		}

		await into_artist()
		await wait_for(page, `!!${card_of(night.title)}`, `the “${night.title}” card`)
		await page.click_expr(`${card_of(night.title)}.querySelector(".keep")`)
		await wait_for(
			page,
			`(document.querySelector(".rilti header h1")?.textContent || "").trim() === "Playlists"`,
			"the Playlists tab"
		)
		await wait_for(page, `!!${list_of(night.title)}`, `the “${night.title}” list`)
		const made = await wait_lists(
			`the “${night.title}” list to land`,
			(ls) => ls.some((l) => l.name === night.title)
		)
		const list = made.find((l) => l.name === night.title)
		const want_ids = night.tracks.map((t) => t.id)
		add(
			"playlist: made from the album",
			JSON.stringify(list?.tracks) === JSON.stringify(want_ids),
			`the fold holds ${JSON.stringify(list?.tracks?.map((id) => night.tracks.find((t) => t.id === id)?.title ?? id))}`
		)
		// A wait must not throw on the instant it asks about: the row is the app's
		// to draw after its own read lands, so the expression tolerates its absence
		// (`?.`) and the wait is what decides. A `TypeError` here would fail the
		// checkpoint on a frame, with none of the page's own words in the report.
		// **A list's records are its page's** (C11): the row's sleeve opens it,
		// and the page draws the records in the album page's own `ol.songs`.
		await page.click_expr(`${list_of(night.title)}.querySelector(".head .sleeve")`)
		await wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === "list"`,
			"the list's page"
		)
		await wait_for(
			page,
			`JSON.stringify(${LIST_TRACKS()}) === ` +
				JSON.stringify(JSON.stringify(night.tracks.map((t) => t.title))),
			"the list's nine tracks in filename order"
		)
		const drawn = await page.eval(LIST_TRACKS())
		add(
			"playlist: the page draws its tracks in filename order",
			JSON.stringify(drawn) === JSON.stringify(night.tracks.map((t) => t.title)),
			`the page draws ${JSON.stringify(drawn)}`
		)

		// A reorder, by the first row's ⋯ → *Move down* (C11: the arrows are not
		// standing in the rows; the menu is the phone's only path, so the walk
		// takes it at both sizes).
		const moved = [want_ids[1], want_ids[0], ...want_ids.slice(2)]
		await page.click_expr(`document.querySelector(".rilti .songs .more")`)
		await wait_for(
			page,
			`!!document.querySelector('.surface .row[aria-label="Move down"]')`,
			"the row's menu"
		)
		await page.click_expr(`document.querySelector('.surface .row[aria-label="Move down"]')`)
		const reordered = await wait_lists(
			"the reorder to land",
			(ls) => JSON.stringify(ls.find((l) => l.id === list.id)?.tracks) === JSON.stringify(moved)
		)

		// **A reload, and the same order twice**: the DOM after a real
		// `location.reload()` and the fold's own answer.
		const loaded = page.conn.once("Page.loadEventFired", page.sessionId, 30000)
		await page.cmd("Page.reload", {})
		await loaded
		await wait_for(page, `!!document.querySelector(".rilti .tabs .lens")`, "the app after the reload")
		await page.click_expr(lens("Playlists"))
		await wait_for(page, `!!${list_of(night.title)}`, "the list after the reload")
		await page.click_expr(`${list_of(night.title)}.querySelector(".head .sleeve")`)
		await wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === "list"`,
			"the list's page after the reload"
		)
		await page.settle()
		const after = await page.eval(LIST_TRACKS())
		const want_titles = moved.map((id) => night.tracks.find((t) => t.id === id).title)
		add(
			"playlist: the reorder survives a reload",
			JSON.stringify(after) === JSON.stringify(want_titles),
			`after the reload the tab draws ${JSON.stringify(after)}, the reorder is ${JSON.stringify(want_titles)}`
		)
		const again = (await json_at(base, token, "/rilti/playlists"))?.playlists ?? []
		add(
			"playlist: the fold answers the same order after the reload",
			JSON.stringify(again.find((l) => l.id === list.id)?.tracks) === JSON.stringify(moved),
			`GET /rilti/playlists answers ${JSON.stringify(again.find((l) => l.id === list.id)?.tracks)}`
		)

		// A tap on the name plays it, in the order the hand left it — the tab's
		// row again, one level up through the page's own back chip (C11).
		await page.click_expr(`document.querySelector(".rilti header .back")`)
		await wait_for(
			page,
			`(document.querySelector(".rilti")?.dataset.level || "") === "playlists"`,
			"the Playlists tab, one level up"
		)
		await wait_for(page, `!!${list_of(night.title)}`, "the list's row again")
		await page.click_expr(`${list_of(night.title)}.querySelector(".head .open")`)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(moved[0])}`,
			"the playlist's first track on the bar"
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the playlist to play",
			10000
		)
		const q = await page.eval(QUEUE)
		add(
			"playlist: tapping it plays it",
			q.index === 1 &&
				q.tracks === night.tracks.length &&
				q.playing === "true" &&
				q.element?.paused === false,
			`the bar says “${q.title}”, ${q.index} / ${q.tracks}, data-playing “${q.playing}”, ` +
				`[data-sound] paused ${q.element?.paused}`
		)
		// **The queue knows a *list* is on, not an album**: its key is the
		// playlist's (`playlist:<id>`, `playlists.js`'s `album_of`) all the way
		// through the shell's store, which is what marks the row as playing.
		add(
			"playlist: the bar says it is the list that is on",
			q.album === `playlist:${list.id}`,
			`the bar's data-album is ${JSON.stringify(q.album)}, the list's key is ` +
				`${JSON.stringify(`playlist:${list.id}`)}`
		)
		const m = await shoot("playlist", size)
		no_overflow("playlist", m)
		keep("playlist", {
			id: list.id,
			made: list.tracks.map((id) => night.tracks.find((t) => t.id === id)?.title ?? id),
			drawn,
			moved: moved.map((id) => night.tracks.find((t) => t.id === id)?.title ?? id),
			fold_after_reorder: reordered.find((l) => l.id === list.id)?.tracks ?? null,
			after_reload: after,
			fold_after_reload: again.find((l) => l.id === list.id)?.tracks ?? null,
			playing: { title: q.title, index: q.index, tracks: q.tracks, album: q.album },
			// What the page's own doors answered, in order — the app's plays, the
			// rail's asks and the fold, read off the browser's request log: a
			// refusal anywhere in the walk is visible here even where a picture
			// looks right.
			doors: (await page.request_log({ match: (r) => r.url.includes("/rilti/") })).map(
				(r) => `${r.method} ${new URL(r.url).pathname} → ${r.status}`
			),
			overflowX: m.doc.overflowX,
		})
		await page.click_expr(act("Stop the album"))
		await page.settle(200)
	} catch (e) {
		add("playlist", false, e.message.split("\n")[0])
	}

	// ── stream ────────────────────────────────────────────────────
	//
	// **A record played on its own, with no queue behind it** — the owner's
	// report: *"sure lets keep rilti's player… but make it actually work when
	// streaming and not just show an empty cover image and just the name of
	// what's being streamed."* The sound is started where such a sound really
	// starts — kurji's own audio stage, the family player over the shell's one
	// element — on a page session where `@stores/queue` has loaded **nothing**,
	// and the walk then crosses to rilti with a history move: the element and
	// its record outlive the island (`@stores/sound`'s header), which is exactly
	// the state a bar that reads only the queue cannot draw.
	try {
		// A track whose *file* carries the sleeve, and not the album's own cover
		// record — so the picture in the bar can only be this record's.
		const track = night.tracks.find((t, i) => i > 0 && t.has_cover) ?? night.tracks[0]
		const cell = `(() => [...document.querySelectorAll(".main .flow [title]")].find((c) => (c.getAttribute("title") || "").includes(${JSON.stringify(track.name)})) ?? null)()`
		await page.set_viewport(size)
		await page.goto(`${base}${KURJI}`)
		await wait_for(page, `!!document.querySelector(".main .flow")`, "kurji's library")
		await page.settle()
		if (!(await page.eval(`!!(${cell})`))) {
			// The newest record is not in the home view's window: `added` orders by
			// the record's own clock, so a body that just landed is its first row
			// (`audio.mjs`'s road).
			await page.click_expr(
				`[...document.querySelectorAll(".tabs .lens")].find((t) => (t.textContent || "").trim() === "added")`
			)
			await wait_for(page, `!!document.querySelector(".main .flow")`, "the added view", 15000)
			await page.settle(400)
		}
		await page.click_expr(cell)
		const transport = `document.querySelector(".lightbox .stage-media .audio [data-play=player] button.go")`
		await wait_for(page, `!!(${transport})`, "the record's own player")
		await page.settle(200)
		await page.click_expr(transport)
		await wait_for(
			page,
			`(() => { const el = document.querySelector("[data-sound]"); return !!el && !el.paused && (el.currentSrc || el.getAttribute("src") || "").includes(${JSON.stringify(track.id)}) })()`,
			"the record streaming in the shell's one element",
			20000
		)
		// **Held at its head.** These are two-second tones and the claim is about
		// the bar of a stream that is *still on*, so the element is paused — its own
		// `pause` event, which the store follows (`@stores/sound`) — before the
		// crossing. That also leaves the bar's play button something to prove.
		await page.eval(
			`(() => { const el = document.querySelector("[data-sound]"); el.currentTime = 0; el.pause() })()`
		)
		await page.settle(150)

		// ── the crossing: rilti, no queue, the record still held ──
		await page.eval(cross_to(APP))
		await wait_for(
			page,
			`document.body.dataset.island === "rilti" && !!document.querySelector(".now")`,
			"rilti's bar on the streamed record",
			20000
		)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.track === ${JSON.stringify(track.id)}`,
			"the bar on the streamed record's own id",
			15000
		)
		// The sleeve is a fetch, not a click: the poster rung may be a cold derive
		// behind a `202` (`@utils/media::POSTER_Q`), so it is given a moment — and a
		// page that never draws one still reaches the assertion below, which is
		// where the failure is named in the bar's own words (the red proof).
		await wait_for(
			page,
			`(() => { const im = document.querySelector(".now .cover img"); return !!im && im.complete && im.naturalWidth > 0 })()`,
			"the streamed record's own sleeve in the bar",
			60000
		).catch(() => {})
		const arrival_of = (url) => (page.responses ?? []).filter((r) => r.url === url).pop() ?? null
		const read = async () => {
			const facts = await page.eval(STREAM)
			if (facts?.img?.currentSrc) facts.response = arrival_of(facts.img.currentSrc)
			return facts
		}
		/** An assertion that throws, collected here: a pass answers what it read
		 *  (the numbers go to `keep`), a failure is one more reason. */
		const claim = (what, fn) => {
			try {
				return fn()
			} catch (e) {
				add(what, false, e.message)
				return null
			}
		}
		const bar = await read()
		const sleeve = claim(`stream: “${track.title}”'s own sleeve is in the bar`, () =>
			stream_sleeve(bar, { id: track.id, title: track.title })
		)
		await rest()
		await page.settle(200)
		const m = await shoot("stream", size)
		no_overflow("stream", m)

		// **The bar's words, held to the state it is in**: the record's own name,
		// the record's own tags under it, its clock — and no queue's place, because
		// there is no queue (`0` of `0`, no album key, no `2 of 9`).
		add(
			"stream: the bar names the record and claims no album's place",
			bar?.title === track.title &&
				bar?.track === track.id &&
				bar?.place_text === "" &&
				bar?.place === "" &&
				bar?.index === 0 &&
				bar?.tracks === 0 &&
				bar?.album === "",
			`the bar says “${bar?.title}” (data-track “${bar?.track}”), place “${bar?.place_text}” ` +
				`(data-place “${bar?.place}”), and its queue hooks say ${bar?.index} of ` +
				`${bar?.tracks} of “${bar?.album}”`
		)
		add(
			"stream: the line under the name is the record's own album and artist",
			bar?.line === `${night.title} · ${ARTIST}`,
			`the bar's second line is “${bar?.line}”, the record's tags “${night.title} · ${ARTIST}”`
		)
		add(
			"stream: the clock is the record's own",
			/^\d+:\d{2} \/ \d+:\d{2}$/.test(bar?.clock ?? "") &&
				bar?.duration === Math.round(bar?.element?.duration ?? -1) &&
				bar?.duration > 0 &&
				Math.abs((bar?.position ?? -99) - (bar?.element?.time ?? 0)) <= 1.5,
			`the clock reads “${bar?.clock}” (hooks ${bar?.position}s of ${bar?.duration}s), ` +
				`the element is at ${bar?.element?.time}s of ${bar?.element?.duration}s`
		)
		add(
			"stream: ⏮/⏭ are dead, and the ✕ says what it stops",
			bar?.acts.length === 4 &&
				bar.acts[0].dead &&
				bar.acts[2].dead &&
				bar.acts[3].label === "Stop the sound",
			`the bar's transports are ${JSON.stringify(bar?.acts)}`
		)

		// **Play and pause really press the element** — `@stores/sound`'s one
		// toggle, with no queue anywhere in it. The clock is read either side of a
		// beat: the element's own seconds and the bar's hook, which is the number
		// the words are made of.
		const main_button = `document.querySelector(".now .acts button.main")`
		await page.click_expr(main_button)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "true"`,
			"the bar's play to start the sound",
			10000
		)
		const on_0 = await read()
		await sleep(900)
		const on_1 = await read()
		add(
			"stream: play starts the element and the clock moves",
			on_0?.element?.paused === false &&
				on_1?.element?.paused === false &&
				on_1?.element?.time > on_0?.element?.time + 0.3 &&
				on_1?.position > on_0?.position &&
				Math.abs((on_1?.position ?? -99) - (on_1?.element?.time ?? 0)) <= 1.5,
			`the element went ${on_0?.element?.time?.toFixed(2)}s → ${on_1?.element?.time?.toFixed(2)}s ` +
				`and the bar's hook ${on_0?.position}s → ${on_1?.position}s (paused ` +
				`${on_0?.element?.paused} → ${on_1?.element?.paused}, bar “${on_0?.playing}” → ` +
				`“${on_1?.playing}”)`
		)
		await page.click_expr(main_button)
		await wait_for(
			page,
			`document.querySelector(".now")?.dataset.playing === "false"`,
			"the bar's pause to stop the sound",
			10000
		)
		const off = await read()
		add(
			"stream: pause stops the element",
			off?.element?.paused === true && off?.playing === "false",
			`the element is paused ${off?.element?.paused} and the bar says “${off?.playing}”`
		)

		// **The ✕ stops the sound, not an album that is not there** — and the bar
		// goes with the item (`@stores/sound::stop`), rather than staying on as a
		// record nobody is holding.
		await page.click_expr(act("Stop the sound"))
		await wait_for(page, `!document.querySelector(".now")`, "the stop to take the bar down", 10000)
		// **The element lets go of the body too** (`@stores/sound::stop`): the `src`
		// attribute goes and `load()` is the element's own resource selection, so
		// `networkState` is `NETWORK_EMPTY` — while `currentSrc` can keep the last
		// URL's spelling, which is why the claim is the two words the element really
		// says about itself.
		await wait_for(
			page,
			`(() => { const el = document.querySelector("[data-sound]"); return !!el && !el.getAttribute("src") && el.paused && el.networkState === 0 })()`,
			"the shell's one element to let go of the record",
			5000
		).catch(() => {})
		const gone = await page.eval(
			`(() => { const el = document.querySelector("[data-sound]"); return {
				there: !!el,
				src: el ? el.getAttribute("src") || "" : "",
				paused: el ? el.paused : null,
				network: el ? el.networkState : null,
				currentSrc: el ? el.currentSrc || "" : "",
			} })()`
		)
		add(
			"stream: ✕ stops the sound and takes the bar down",
			!!gone?.there && gone.src === "" && gone.paused === true && gone.network === 0,
			`the element ${gone?.there ? "is still there" : "is gone"} with src “${gone?.src}”, ` +
				`paused ${gone?.paused}, networkState ${gone?.network} (its last currentSrc ` +
				`“${gone?.currentSrc}”)`
		)
		keep("stream", {
			record: { id: track.id, name: track.name, title: track.title },
			queue: { loaded: false },
			sleeve,
			bar: {
				title: bar?.title,
				line: bar?.line,
				clock: bar?.clock,
				place: bar?.place,
				index: bar?.index,
				tracks: bar?.tracks,
				album: bar?.album,
				acts: bar?.acts,
				box: bar?.bar,
				viewport: bar?.viewport,
				element: bar?.element,
			},
			toggle: {
				before: { paused: bar?.element?.paused, playing: bar?.playing, hook: bar?.position },
				on: { at: on_0?.element?.time, hook: on_0?.position },
				running: { at: on_1?.element?.time, hook: on_1?.position },
				off: { paused: off?.element?.paused, playing: off?.playing, hook: off?.position },
				stopped: gone,
			},
			shots: { bar: m.named[".now"], cover: m.named[".now .cover"] },
			overflowX: m.doc.overflowX,
		})
	} catch (e) {
		add("stream", false, e.message.split("\n")[0])
	}

	if (bad.length) throw new Error(`rilti-albums, ${size.name}:\n  - ${bad.join("\n  - ")}`)
}
