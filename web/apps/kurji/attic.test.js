import test from "node:test"
import assert from "node:assert"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"
import { rust_const } from "../../common/utils/rust_source.js"
// The thumb grid's ask bounds and its wait are the one derive policy's
// (`common/utils/derives.js`), not a second copy in this suite.
import { DERIVE_BUDGET_MS, DERIVE_PROBES, retry_wait_ms } from "../../common/utils/derives.js"
import {
	PAGE,
	ATTIC_PATH,
	segments_of,
	doors_of,
	attic_path,
	crumbs_of,
	crumbs_shown,
	walk_of,
	tail_shown,
	dir_title,
	row_label,
	next_query,
	apply_page,
	preview_kind,
	preview_miss_note,
	PREVIEW_REFUSED,
	row_emoji,
	pretty_mtime,
	THUMB_SMALL,
	THUMB_MAX,
	THUMB_GONE,
	thumb_href,
	thumb_max,
	thumb_missed,
	thumb_need,
	thumb_probe,
	wants_thumb,
	WALK_GONE,
	walk_failure,
} from "./attic.js"

test("a splat walks into folder names, and back into an encoded path", () => {
	assert.deepEqual(segments_of(""), [])
	assert.deepEqual(segments_of(undefined), [])
	assert.deepEqual(segments_of("hosts/anna-laptop/home"), [
		"hosts",
		"anna-laptop",
		"home",
	])
	// Stray slashes (a trailing one, a doubled one) never become folders
	assert.deepEqual(segments_of("/hosts//home/"), ["hosts", "home"])

	assert.equal(attic_path([]), "/attic")
	assert.equal(attic_path(["hosts", "anna-laptop"]), "/attic/hosts/anna-laptop")
	// Names are the filesystem's: spaces, #, ? and % must survive the URL.
	// The router decodes per segment on the way in, so this must round-trip.
	const rough = ["my files", "50% off?.txt", "#1"]
	const path = attic_path(rough)
	assert.deepEqual(
		path
			.split("/")
			.slice(2) // "", "attic"
			.map(decodeURIComponent),
		rough
	)
	// …and a name with a slash-in-disguise can't escape its segment
	assert.ok(!attic_path(["a/b"]).includes("a/b"))
	// Every link this file builds walks through the one constant
	assert.ok(attic_path([]).startsWith(ATTIC_PATH))
})

test("the attic's home is the hosts room — plumbing never shown as a place", () => {
	// An empty walk opens hosts/: the home lists machines, not one folder
	assert.deepEqual(doors_of([]), ["hosts"])
	// A real walk opens exactly what the URL says
	assert.deepEqual(doors_of(["hosts", "anna-laptop"]), [
		"hosts",
		"anna-laptop",
	])
})

test("crumbs start at the attic and walk down, each with its own path", () => {
	assert.deepEqual(crumbs_of([]), [{ name: "Attic", path: "/attic" }])
	// hosts/ is plumbing: never a crumb — Attic itself lands on the machines
	assert.deepEqual(crumbs_of(["hosts", "anna-laptop"]), [
		{ name: "Attic", path: "/attic" },
		{ name: "anna-laptop", path: "/attic/hosts/anna-laptop" },
	])
})

test("a deep crumb line folds its middle; a short one shows whole", () => {
	const short = crumbs_of(["hosts", "anna-laptop"])
	assert.deepEqual(crumbs_shown(short), short)

	const deep = crumbs_of([
		"hosts",
		"anna-laptop",
		"home",
		"anna",
		"stuff",
		"Documents",
		"pics",
	])
	const shown = crumbs_shown(deep)
	assert.equal(shown.length, 4)
	assert.equal(shown[0].name, "Attic")
	assert.ok(shown[1].gap, "the middle is one fold, not five crumbs")
	assert.deepEqual(
		shown.slice(2).map((c) => c.name),
		["Documents", "pics"],
		"the last two rooms always show"
	)
	// The fold's neighbors keep their real paths — links still walk
	assert.equal(shown[3].path, deep[deep.length - 1].path)
})

test("a dir row's link walks its folded corridor whole", () => {
	const entry = {
		name: "home",
		kind: "dir",
		tail: [
			{ name: "anna", id: "x" },
			{ name: "Documents", id: "y" },
		],
	}
	assert.deepEqual(walk_of(["hosts", "anna-laptop"], entry), [
		"hosts",
		"anna-laptop",
		"home",
		"anna",
		"Documents",
	])
	// A room with no corridor walks one step, tail or no tail field at all
	assert.deepEqual(walk_of(["hosts"], { name: "pc", kind: "dir" }), [
		"hosts",
		"pc",
	])
})

test("a corridor shows short chains whole and pinches long ones", () => {
	const hops = (names) => names.map((name) => ({ name, id: name }))
	assert.deepEqual(tail_shown([]), [])
	assert.deepEqual(tail_shown(hops(["anna"])), ["anna"])
	assert.deepEqual(tail_shown(hops(["anna", "Documents"])), [
		"anna",
		"Documents",
	])
	// Long hallways say where they end, not every door on the way
	assert.deepEqual(tail_shown(hops(["home", "anna", "Documents", "pics"])), [
		"…",
		"pics",
	])
	// …but the full walk is always one ask away
	assert.equal(
		dir_title({
			name: "home",
			tail: hops(["anna", "Documents", "pics"]),
		}),
		"home/anna/Documents/pics"
	)
	assert.equal(dir_title({ name: "pc" }), "pc")
})

test("machine roots say where the files came from; everything else is its name", () => {
	// Straight under hosts/: a whole machine
	assert.equal(row_label(["hosts"], "anna-laptop"), "from anna-laptop")
	// The top, and anywhere deeper: just the name
	assert.equal(row_label([], "hosts"), "hosts")
	assert.equal(row_label(["hosts", "anna-laptop"], "home"), "home")
	assert.equal(row_label(["tree"], "photos"), "photos")
})

test("paging resumes past the last name shown and folds pages in order", () => {
	assert.deepEqual(next_query([]), { limit: PAGE })
	assert.deepEqual(next_query([{ name: "a" }, { name: "b" }], 10), {
		after: "b",
		limit: 10,
	})
	let shown = { entries: [], more: true }
	shown = apply_page(shown.entries, {
		entries: [{ name: "a" }, { name: "b" }],
		more: true,
	})
	assert.deepEqual(next_query(shown.entries, 2), { after: "b", limit: 2 })
	shown = apply_page(shown.entries, { entries: [{ name: "c" }], more: false })
	assert.deepEqual(
		shown.entries.map((e) => e.name),
		["a", "b", "c"]
	)
	assert.equal(shown.more, false)
	// A server that omits fields never throws a page at the wall
	assert.deepEqual(apply_page(undefined, {}), { entries: [], more: false })
})

test("a file previews as what raw bytes can honestly show", () => {
	assert.equal(preview_kind("IMG_2041.JPG"), "image")
	assert.equal(preview_kind("clip.webm"), "video")
	assert.equal(preview_kind("song.flac"), "audio")
	assert.equal(preview_kind("notes.md"), "text")
	// svg is text on purpose: as an <img> the blob door's octet-stream
	// wouldn't render it, but its source always reads
	assert.equal(preview_kind("logo.svg"), "text")
	// Whatever the browser can't show inline is a download, not a promise
	assert.equal(preview_kind("resume_final_v2.docx"), null)
	assert.equal(preview_kind("scan.pdf"), null)
	assert.equal(preview_kind("backup.tar.gz"), null)
	assert.equal(preview_kind("no_extension"), null)
	assert.equal(preview_kind(undefined), null)
})

test("thumbs ask by content hash, and only for kinds the door will thumb", () => {
	const b3 = "ab".repeat(32)
	assert.equal(thumb_href({ blake3: b3 }), `/kurji/blob/${b3}/thumb`)
	// A dense grid asks for its own size; the rows and the field's cells do
	assert.equal(
		thumb_href({ blake3: b3 }, THUMB_SMALL),
		`/kurji/blob/${b3}/thumb?max=125`
	)

	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "IMG_2041.JPG" }))
	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "clip.MOV" }))
	// The old machines' classics: formats a browser can't show raw still
	// thumb, because the server's converters render them
	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "photo.heic" }))
	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "shot.CR2" }))
	assert.ok(wants_thumb({ kind: "file", blake3: b3, name: "logo.svg" }))

	// No bytes yet, or not a file: no request at all
	assert.ok(!wants_thumb({ kind: "file", name: "IMG.jpg" }))
	assert.ok(!wants_thumb({ kind: "dir", blake3: b3, name: "photos" }))
	assert.ok(!wants_thumb({ kind: "symlink", blake3: b3, name: "a.jpg" }))
	// Kinds the door 204s aren't even asked
	assert.ok(!wants_thumb({ kind: "file", blake3: b3, name: "notes.md" }))
	assert.ok(!wants_thumb({ kind: "file", blake3: b3, name: "song.flac" }))
	assert.ok(!wants_thumb({ kind: "file", blake3: b3, name: "no_extension" }))
	assert.ok(!wants_thumb(undefined))
})

test("every row has a glyph, and never throws on a sparse entry", () => {	assert.equal(row_emoji({ kind: "dir" }), "📁")
	assert.equal(row_emoji({ kind: "symlink", name: "x" }), "🔗")
	assert.equal(row_emoji({ kind: "file", name: "a.png" }), "🖼️")
	assert.equal(row_emoji({ kind: "file", name: "mystery.bin" }), "📦")
	assert.equal(row_emoji({ kind: "file" }), "📦")
})

test("dates are short, and the year appears once it isn't this one", () => {
	const now = new Date("2026-08-29T12:00:00Z")
	// mtime is nanoseconds since epoch
	const june = Date.UTC(2026, 5, 15, 12) * 1e6
	const old = Date.UTC(2021, 2, 3, 12) * 1e6
	assert.equal(pretty_mtime(june, "en-US", now), "Jun 15")
	assert.equal(pretty_mtime(old, "en-US", now), "Mar 3, 2021")
	// No date is no words, not "Jan 1, 1970"
	assert.equal(pretty_mtime(0), "")
	assert.equal(pretty_mtime(undefined), "")
})

/** A cell's `<img>`, as an event target: the browser resolves `src`
 * absolute, which is what the probe fetches. */
const cell = () => ({
	target: { src: "/kurji/blob/abc/thumb?max=125", style: {} },
})

/** A fetch stand-in: a queue of answers, each `{status, retry, body}`
 * (`202` repeats when the queue runs out), and the hrefs it saw. */
const answering = (answers) => {
	const seen = []
	const fetch_impl = async (href) => {
		const a = answers.shift() ?? { status: 202, retry: "2" }
		seen.push(href)
		return {
			status: a.status,
			ok: a.status >= 200 && a.status < 300,
			headers: {
				get: (h) =>
					h.toLowerCase() === "retry-after" ? (a.retry ?? null) : null,
			},
			blob: async () => a.body ?? {},
		}
	}
	return { fetch_impl, seen }
}

// The defect the door's `202` would otherwise leave: an `<img>` cannot read
// a status, so "building, come back" and "no thumb, ever" arrive as the
// same error event — and baking the first as the second is what froze a
// grid's cells for the page session. These cells pin the probe's decisions.

test("a building thumb is asked again, and paints when the bytes land", async () => {
	const { fetch_impl, seen } = answering([
		{ status: 202, retry: "2" },
		{ status: 202, retry: "2" },
		{ status: 200, body: "the bytes" },
	])
	const waits = []
	const img = cell()
	const said = await thumb_missed(img, {
		fetch: fetch_impl,
		sleep: (ms) => (waits.push(ms), Promise.resolve()),
		make_url: () => "blob:picture",
	})
	assert.equal(said, "ready")
	// The element paints the bytes the probe already fetched: no second ask
	assert.equal(img.target.src, "blob:picture")
	// …and hidden while it waited, so a slow build never flashes the
	// browser's broken-image mark over a cell
	assert.equal(img.target.style.visibility, "")
	// The door's eta, asked again exactly when it said to
	assert.deepEqual(waits, [2000, 2000])
	assert.equal(seen.length, 3)
})

test("only a real 204 is 'no thumb': a 202 is never baked", async () => {
	const { fetch_impl } = answering([{ status: 204 }])
	const img = cell()
	const said = await thumb_missed(img, {
		fetch: fetch_impl,
		sleep: async () => {},
	})
	assert.equal(said, "none")
	// A 204 paints nothing and asks nothing more
	assert.equal(img.target.src, "/kurji/blob/abc/thumb?max=125")
})

test("a build that outlasts the probes waits, it does not go missing", async () => {
	const { fetch_impl, seen } = answering(
		Array.from({ length: 40 }, () => ({ status: 202, retry: "2" }))
	)
	const said = await thumb_missed(cell(), {
		fetch: fetch_impl,
		sleep: async () => {},
		make_url: () => "blob:picture",
	})
	assert.equal(said, "waiting")
	assert.equal(seen.length, DERIVE_PROBES)
})

test("a probe that cannot reach the door is a glyph for now, not a 204", async () => {
	const said = await thumb_missed(cell(), {
		fetch: async () => {
			throw new Error("offline")
		},
		sleep: async () => {},
	})
	assert.equal(said, "failed")
})

test("a cell that left the document stops asking: the build is queued anyway", async () => {
	let asked = 0
	const gone = cell()
	gone.target.isConnected = false
	const said = await thumb_missed(gone, {
		fetch: async () => (asked++, { status: 202, headers: { get: () => "2" } }),
		sleep: async () => {},
	})
	assert.equal(said, "waiting")
	assert.equal(asked, 0, "not even one probe for an element nobody can see")
})

// ── the ask's size: the cell's own box, on the planner's ladder ──────────

/** One grid cell's box, as `Thumb` measures it: `w`×`h` CSS px at `dpr`.
 * The need is the side of the square with the box's own area (the door's
 * `max` is an area bound: `plan::Max::Area`), the rung is the biggest
 * planner rung at or below it, capped at the door's own `THUMB_MAX`. */
test("a cell asks the rung its box lands on, never the door's 500 default", () => {
	const b3 = "ab".repeat(32)
	// A phone flow cell, retina: √(170²) × 2 = 340 → 250 (half the old 500²)
	assert.equal(thumb_need(170, 170, 2), 340)
	assert.equal(thumb_max(170, 170, 2), 250)
	assert.equal(
		thumb_href({ blake3: b3 }, thumb_max(170, 170, 2)),
		`/kurji/blob/${b3}/thumb?max=250`
	)
	// A desktop row: 270 × 2 = 540 → 500, the gallery's own rung
	assert.equal(thumb_max(270, 270, 2), 500)
	// The largest legal cell (a wide record, ~800×330): held at the cap
	assert.equal(thumb_max(800, 330, 2), THUMB_MAX)
	// The field's own cells: the smallest rung, which is `THUMB_SMALL`
	assert.equal(thumb_max(46, 46, 2), THUMB_SMALL)
	// A non-retina screen asks the smaller rung, never a bigger one
	assert.equal(thumb_max(170, 170, 1), 125)
	assert.equal(thumb_max(270, 270, 1), 250)
	// Ratio is the door's: a 2.5:1 cell is its own area, not its width
	assert.equal(thumb_max(250, 100, 2), 250)
	// Density above 2 is clamped (the rungs cannot tell), and a degenerate
	// box never goes below the smallest rung the door makes
	assert.equal(thumb_max(100, 100, 4), thumb_max(100, 100, 2))
	assert.equal(thumb_max(0, 0, 0), THUMB_SMALL)
})

/** **The cap is the door's own number, read out of the door** —
 *  `attic.rs::THUMB_MAX` is the rung above which `thumb_rung` just snaps the
 *  ask down, with no error. A page copy that drifted would ask a rung the door
 *  only clamps: a cold build spent to be told no. */
test("the thumb cap is the door's own THUMB_MAX, not a page's memory", () => {
	const where = "slepau/kurji/src/attic.rs"
	const rust = readFileSync(new URL(`../../../${where}`, import.meta.url), "utf8")
	assert.equal(THUMB_MAX, rust_const(rust, "THUMB_MAX", where), "the rung past which the door clamps")
})

// ── the probe: 200 / 202 / 204 / 404, each said plainly ─────────────────

/** The door's own answers, one after another (`202` repeats when the queue
 * runs out), and the hrefs the probe fetched. */
const door = (answers) => {
	const seen = []
	const fetch_impl = async (href) => {
		const a = answers.shift() ?? { status: 202, retry: "2" }
		seen.push(href)
		return {
			status: a.status,
			ok: a.status >= 200 && a.status < 300,
			headers: {
				get: (h) => (h.toLowerCase() === "retry-after" ? (a.retry ?? null) : null),
			},
			blob: async () => a.body ?? {},
		}
	}
	return { fetch_impl, seen }
}

test("the door's Retry-After is honoured exactly — the wait is the door's, not a backoff", async () => {
	const { fetch_impl, seen } = door([
		{ status: 202, retry: "2" },
		{ status: 202, retry: "7" },
		{ status: 200, body: "the bytes" },
	])
	const waits = []
	const said = await thumb_probe("/kurji/blob/abc/thumb?max=250", {
		fetch: fetch_impl,
		sleep: (ms) => (waits.push(ms), Promise.resolve()),
	})
	assert.equal(said.said, "ready")
	assert.equal(said.blob, "the bytes")
	// The door's own numbers through the one derive policy (`retry_wait_ms`,
	// the poster ask's too): asserted once in `derives.test.js`, held here.
	assert.deepEqual(waits, [retry_wait_ms("2"), retry_wait_ms("7")])
	assert.equal(seen.length, 3)
})

test("a 202 says the cell is coming, and the probe says it out loud", async () => {
	const { fetch_impl } = door([{ status: 202, retry: "2" }, { status: 200, body: {} }])
	const states = []
	await thumb_probe("x", {
		fetch: fetch_impl,
		sleep: async () => {},
		on_state: (s) => states.push(s),
	})
	assert.deepEqual(states, ["deriving"], "the wait is visible from the first 202")
})

test("204 is no thumb, 404 is a gone file, a refusal is a refusal", async () => {
	const answer = (status) => door([{ status }])
	assert.equal(
		(await thumb_probe("x", { fetch: answer(204).fetch_impl })).said,
		"none",
		"a real 204 is final: show the glyph"
	)
	assert.equal(
		(await thumb_probe("x", { fetch: answer(404).fetch_impl })).said,
		"gone",
		"a 404 is the file's absence, not a wait"
	)
	assert.equal(
		(await thumb_probe("x", { fetch: answer(410).fetch_impl })).said,
		"failed",
		"anything else is a refusal the room can offer to retry"
	)
	assert.equal(
		(await thumb_probe("x", {
			fetch: async () => {
				throw new Error("offline")
			},
		})).said,
		"failed"
	)
})

test("the probe is bounded in asks and in clock: a queue can never spin it", async () => {
	let clock = 0
	const { fetch_impl, seen } = door(
		Array.from({ length: 500 }, () => ({ status: 202, retry: "1" }))
	)
	const said = await thumb_probe("x", {
		fetch: fetch_impl,
		sleep: (ms) => ((clock += ms), Promise.resolve()),
		now: () => clock,
	})
	assert.equal(said.said, "waiting", "the cell keeps its glyph for now, claiming nothing")
	assert.ok(seen.length <= DERIVE_PROBES, `asks: ${seen.length}`)
	assert.ok(clock <= DERIVE_BUDGET_MS, `clock: ${clock}`)
})

test("a cell that left the document stops asking before the next probe", async () => {
	let asked = 0
	let live = true
	const { fetch_impl } = door([{ status: 202, retry: "2" }, { status: 200, body: {} }])
	const said = await thumb_probe("x", {
		stop: () => !live,
		fetch: async (href) => (asked++, live = false, fetch_impl(href)),
		sleep: async () => {},
	})
	assert.equal(said.said, "waiting")
	assert.equal(asked, 1, "no second ask for an element nobody can see")
})

test("the cell's gone is said in the room's words, never the door's number", () => {
	// The sentence rides the cell's accessible label (and its tooltip); it is
	// never painted — the 404 reads as the cell's own dimmed state.
	assert.equal(THUMB_GONE, "This file is gone — it may have been moved or removed.")
	assert.ok(!THUMB_GONE.includes("404"))
})

test("a preview whose bytes wouldn't load says so, and never the door's number", () => {
	// A picture landed (the probe painted the blob): no words
	assert.equal(preview_miss_note("ready"), null)
	// A real 404 is the room's own gone sentence…
	assert.equal(preview_miss_note("gone"), THUMB_GONE)
	// …and a refusal — including the probe's bounded give-up — is named as
	// itself: nothing about the file is claimed that isn't known
	assert.equal(preview_miss_note("failed"), PREVIEW_REFUSED)
	assert.equal(preview_miss_note("waiting"), PREVIEW_REFUSED)
	assert.equal(preview_miss_note("none"), PREVIEW_REFUSED)
	for (const said of ["gone", "failed", "waiting", "none"])
		assert.ok(!/\b(202|204|403|404|500)\b/.test(preview_miss_note(said)), said)
})

// ── the cell's own component: form, and no box of its own ───────────────

const src_of = (f) => readFileSync(new URL(f, import.meta.url), "utf8")
/** The template only — the scripts (module and instance) and the
 * stylesheet out of the way. */
const markup_of = (s) => {
	const after_scripts = s.slice(s.lastIndexOf("</script>") + "</script>".length)
	return after_scripts.split("<style>")[0]
}

test("the cell's picture renders no box of its own", () => {
	const markup = markup_of(src_of("./Thumb.svelte"))
	const tags = [...markup.matchAll(/<([a-z][a-z0-9-]*)/gi)].map((m) => m[1])
	assert.deepEqual(
		[...new Set(tags)],
		["img"],
		`a cell buys no wrapper, no per-cell <svg>, no text node: ${tags.join(", ")}`
	)
	assert.equal(tags.length, 1, "and at most one of them")
	assert.match(markup, /alt=""/, "the picture's alt is empty by construction")
	assert.ok(!/thumb_href/.test(markup), "the door's URL never reaches an element")
})

test("the placeholder states are the cell's existing paint: pseudo-elements and tone", () => {
	const room = src_of("./Room.svelte")
	// The arriving state is the house's sweep, drawn by the near wrapper's
	// existing box — no node is added for it
	assert.match(room, /\.thumb-coming :global\(\.near\.ask\)::before/)
	assert.match(room, /animation: sweep 1\.6s ease-in-out infinite/)
	// Compositor-only: the sweep moves by transform, never width/height/filter
	assert.match(room, /@keyframes sweep \{\s*to \{\s*transform: translateX\(100%\);\s*\}/)
	assert.match(room, /prefers-reduced-motion: reduce/)
	// Terminal is tone, not motion: the still glyph (204) has no rule at all,
	// the 404 empties the cell, a refusal shades it
	assert.match(room, /\.thumb-gone :global\(\.near\.ask\)::after/)
	assert.match(room, /\.thumb-failed :global\(\.near\.ask\)::after/)
	// …and only a cell the observer opened animates (`Near`'s latch)
	const near = src_of("./Near.svelte")
	assert.match(near, /class:ask=\{near\}/, "the latch is the animation's gate")
	assert.match(near, /role=\{said \? "img" : undefined\}/, "the picture box has a name")
})

test("Room's attic wing asks through Thumb, and no bare <img> can fail on screen", () => {
	const room = src_of("./Room.svelte")
	assert.match(room, /<Thumb \{box\} b3=\{item\.fact\.b3\} on:state=\{on_thumb_state\} \/>/)
	// The cell asks on the observer's word *or* the flow's band (`Near`'s
	// `eager`, `lens.js`'s `eager_band`): the pane clips the observer's margin,
	// so the host's own arithmetic is what carries a screen of lead.
	assert.match(
		room,
		/<Near said=\{picture_said\(item\.fact\)\} eager=\{i >= eager\.lo && i < eager\.hi\} let:box>/
	)
	assert.ok(!room.includes("t-thumb"), "the bare img.t-thumb is gone")
	assert.ok(!/src=\{thumb_href/.test(room), "and so is room-held door URL")
})

test("the field's attic wing asks through the same Thumb, and no bare <img> can fail there", () => {
	const field = src_of("./Field.svelte")
	// The one ask path, the same shape Room uses: Near's own box handed to
	// Thumb — so the door's `202` is a wait the cell already knows how to
	// wear, never an element's error the browser gets to paint
	assert.match(
		field,
		/<Near eager=\{i >= eager\.lo && i < eager\.hi\} let:box>\s*<Thumb \{box\} b3=\{fact\.b3\} \/>\s*<\/Near>/
	)
	assert.ok(!/src=\{thumb_href/.test(field), "the door's URL never reaches an element")
	// The template, not the prose: no bare <img> the browser could paint a
	// torn-image mark into
	assert.ok(!/<img/.test(markup_of(field)), "the field's own template mounts no bare <img>")
	assert.ok(!/thumb_missed/.test(field), "nor the older hide-on-error idiom")
	// The wait is the cell's existing glyph: the field keeps no state set of
	// its own (the settled answer is Thumb's module map), paints no word,
	// and asks for no label
	assert.match(field, /class="glyph"/)
	assert.ok(!/no_thumb|thumb_said|on:state=/.test(field), "the session memory is Thumb's")
	// The ask's rung is what the raw img asked — the cells are 34–46px, so
	// the measured box lands on the ladder's smallest rung, THUMB_SMALL
	assert.equal(thumb_max(46, 46, 2), THUMB_SMALL)
	assert.equal(thumb_max(34, 34, 2), THUMB_SMALL)
})

test("a grid's placeholder is wordless; the field's is the still glyph", () => {
	const media = src_of("./Media.svelte")
	assert.ok(
		!/deriving…/.test(markup_of(media)),
		"a grid cell's wait is the sweep, not a word"
	)
	assert.match(
		media,
		/class:sweep=\{\(g \? wait === "deriving" : wait === "quiet"\) && as !== "audio"\}/
	)
	// A sound's wait is a word over its transport, never a sheet: the waveform
	// may build behind a hand that presses play (`.place.soft`)
	assert.match(media, /class:soft=\{as === "audio"\}/)
	assert.match(media, /\.place\.soft \{\s*background: transparent;\s*pointer-events: none;/)
	assert.match(media, /\.place\.soft \.retry \{\s*pointer-events: auto;\s*\}/)
	// Hundreds of 34–46px cells: no animation at all there
	assert.match(media, /:global\(\.field\) \.place\.grid\.sweep::before \{\s*animation: none;/)
})

test("the preview's own image asks the door instead of wearing the mark", () => {
	const attic = src_of("./Attic.svelte")
	const markup = markup_of(attic)
	// The inline preview's <img> hands its failure to the same probe the rows'
	// thumbs use: it hides the element, reads the status, and paints the
	// bytes when they land — a *named* alt never gets to paint Firefox's
	// torn-image glyph and the file's name over the modal
	assert.match(markup, /on:error=\{\(event\) => preview_miss\(event, preview\)\}/)
	assert.match(attic, /const said = await thumb_missed\(event\);/)
	// …and the room says what happened, instead of an empty box
	assert.match(markup, /\{#if preview_said\}<span class="pv-note">\{preview_said\}<\/span>\{\/if\}/)
})

test("every picture Media mounts hides itself until its own bytes are up", () => {
	const media = src_of("./Media.svelte")
	const markup = markup_of(media)
	// Prose is not markup — these comments name `<img>` too
	const tags = markup.replace(/<!--[\s\S]*?-->/g, "")
	const imgs = [...tags.matchAll(/<img\b[\s\S]*?\/>/g)].map((m) => m[0])
	// A sound has no `<img>` any more: its face is drawn from the peaks door's
	// numbers, so the pictures left are the raster, the document's still and
	// the reader's fallback.
	assert.equal(imgs.length, 3, "raster, still, the reader's fallback")
	for (const img of imgs) {
		const where = img.slice(0, 64).replace(/\s+/g, " ")
		// A content image keeps the file's name — that alt belongs there —
		// and every one answers for its own failure
		assert.match(img, /alt=/, `${where}: keeps the file's name`)
		assert.match(img, /on:error=/, `${where}: a failure is answered for`)
	}
	// The two that paint a picture are the `fade` pattern, and the ask's
	// own latch is what shows them
	assert.equal(imgs.filter((i) => /class="fade"/.test(i)).length, 2)
	assert.equal(imgs.filter((i) => /class:shown/.test(i)).length, 2)
	assert.equal([...tags.matchAll(/class:shown(?!\s*=)/g)].length, 1, "the still's latch")
	assert.match(tags, /class:shown=\{loaded\}/, "the raster's is the tile's")
	// A failed ask is no longer up (the placeholder says the wait, then the
	// refusal): the kinds that fetch bytes of their own lose their latch — a
	// raster's (`lens.js`'s `waits_for_bytes`) — and the hide is instant: a
	// fading-out mark is still a mark
	assert.match(media, /if \(waits_for_bytes\(as\)\) loaded = false;/)
	assert.match(media, /shown = false;/)
	assert.match(
		media,
		/img\.fade:not\(\.shown\) \{\s*opacity: 0;\s*\/\*[\s\S]*?\*\/\s*transition: none;\s*\}/
	)
	// The door is asked about the ask the element *really* made (a srcset
	// candidate, a document's own page): the base URL can answer 200 while
	// the rung the browser picked is still queued. The ask is normalized to the
	// door's own path first — an element's `currentSrc` carries the loopback
	// origin once the body rides it (`@utils/origin::media_url`), and the door
	// is what can answer "building, come back". The normalize is the *page's one
	// pin* now (`@stores/upgrade::key_of`), so the room's sleeve and this stage
	// file under one key; the call site here stays the viewer's own.
	assert.match(
		media,
		/const asked = key_of\(event\?\.target\?\.currentSrc \|\| event\?\.target\?\.src \|\| src\);/
	)
	const UPGRADE = src_of("../../common/stores/upgrade.js")
	assert.match(UPGRADE, /const raw = media_path\(url\);/, "and the origin comes off that ask")
	// …and a broken warm landing stays cold (a broken image is `complete`)
	assert.match(media, /landed\(im\.complete, im\.naturalWidth\) \? yes\(\) : no\(\)/)
})

test("Thumb, Room and the field still compile", () => {
	for (const f of ["./Thumb.svelte", "./Room.svelte", "./Near.svelte", "./Media.svelte", "./Field.svelte"]) {
		const { warnings } = compile(src_of(f), { generate: "dom", filename: f })
		assert.ok(
			!warnings.some((w) => w.code === "unused-export-let"),
			`${f}: ${warnings.map((w) => w.message).join("; ")}`
		)
	}
})

test("a failed walk says why, and only a refusal gets a retry", () => {
	// A path the tree no longer has: the door's bare 404 becomes the room's
	// sentence, with no button — asking again cannot change the answer
	const gone = walk_failure("404 Nothing there.", ["hosts", "anna-laptop", "taxes"])
	assert.equal(gone.line, WALK_GONE)
	assert.equal(gone.retry, false)
	assert.ok(!gone.line.includes("Nothing there."), "the door's words are not the room's")
	// fetchE's own shape (a String carrying `.status`) reads the same
	assert.equal(
		walk_failure(
			Object.assign(new String("404 Nothing there."), { status: 404 }),
			["hosts"]
		).line,
		WALK_GONE
	)

	// A refused read keeps the door's own words — `views.js`'s `load_line`,
	// K1's rule — and the one retry that can prove the folder is still there
	const paced = walk_failure(
		Object.assign(new String("429 Too many asks"), { status: 429 }),
		["hosts"]
	)
	assert.equal(paced.line, "Couldn't load this folder — it's still there. Too many asks")
	assert.equal(paced.retry, true)

	// An empty walk is the attic itself, and says so when its door is down
	const unreachable = walk_failure("Couldn't reach /kurji/tree/root/lookup?name=hosts: offline", [])
	assert.match(unreachable.line, /^Couldn't load the attic — it's still there\./)
	assert.equal(unreachable.retry, true)
})

test("Media's own elements ask over the media origin; a player keeps the door path", () => {
	// **The webview's scheme door is not a body server**: it buffers a whole
	// file, caps a range at 4 MiB and answers no `content-length`, which is why
	// an element's ask goes to the core's loopback origin (`@utils/origin`).
	// Everything *above* the attribute stays a door path — the tile's keys, its
	// srcset rungs and its upgrade list are the record's identity.
	const media = src_of("./Media.svelte")
	const markup = markup_of(media)
	assert.match(markup, /<object data=\{media_url\(src\)\}/, "the reader's document")
	assert.match(markup, /src=\{media_url\(poster\)\}/, "the reader's fallback still")
	assert.match(markup, /src=\{doc_up \?\? media_url\(doc_src\)\}/, "a document's first page")
	assert.match(markup, /srcset=\{doc_up \? undefined : media_srcset\(doc_srcset\)\}/)
	assert.match(markup, /src=\{up \?\? media_url\(src\)\}/, "a picture, unless the upgrade landed")
	assert.match(markup, /srcset=\{up \? undefined : media_srcset\(srcset\)\}/)
	// A player hands its `src` to the shell's one element, and that is where the
	// body is mapped (`@stores/sound`) — the props stay the door path, because
	// the store compares them (`$sound.src` vs this `src`) to know its own item.
	assert.match(markup, /src=\{src\}/)
	// …and the walk's pre-paint is an `<Image>` element too: one spelling, or it
	// fetches the same picture twice (`warm`'s whole reason).
	assert.match(media, /im\.src = media_url\(url_of\(next\.id, next_q\)\)/)
	assert.match(media, /im\.srcset = media_srcset\(ss\)/)
})

test("the attic's pictures and covers ask the origin; a download is not an element", () => {
	const attic = src_of("./Attic.svelte")
	const markup = markup_of(attic)
	assert.match(markup, /src=\{media_url\(thumb_href\(e, THUMB_SMALL\)\)\}/, "a row's look")
	assert.match(markup, /src=\{media_url\(preview\.href\)\}/, "a preview's original bytes")
	// **A save is the core's errand**, not an element's fetch: the scheme door
	// is what a save sheet hands the bytes back to, so the path stays as it is.
	assert.match(
		markup,
		/<a href=\{preview\.href\} download=\{preview\.entry\.name\}>Download<\/a>/
	)
	// The tree's minis and a video's cover are bare `<img>`s of their own.
	assert.match(src_of("./TreeBox.svelte"), /src=\{media_url\(thumb\(fact\)\)\}/)
	assert.match(src_of("./Player.svelte"), /src=\{media_url\(poster\)\}/)
	// The scrub sheet is an off-document `<Image>` — an element, mapped; its
	// retry is a `HEAD` for the door's status, which stays the door path.
	assert.match(src_of("./Scrub.svelte"), /im\.src = media_url\(u\);/)
})
