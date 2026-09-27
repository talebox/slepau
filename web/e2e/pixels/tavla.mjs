/**
 * Pixels: the **tavla walks** — the chat island's flows, for `shoot.mjs`.
 *
 * The kurji flows live in `shoot.mjs` beside this file; tavla's live here
 * because a chat needs more than a walk — it needs a *corpus* (a second
 * person, a room with history, a dot in the drawer) and a box to talk to
 * (`model.mjs`). The three pieces are one story and they are read together.
 *
 * ── What the seed lands, and how ───────────────────────────────────────
 *
 * Everything through a real door, like `seed.mjs`'s kurji corpus: `bob` joins
 * the household through an **invite** an admin mints and he redeems
 * (`slepau/auth`, the front desk's own road — no database is written by hand),
 * and the room's first lines go through `POST /tavla/conversations/{id}/messages`,
 * **the plain message door** (`docs/tavla.md` §2) — the one that saves and
 * pings and touches no model. That is what gives the pictures their ground:
 *
 * - a room of three — alice, bob, and the box — with alice and bob having
 *   spoken twice each, so a **name row per run** has a run boundary in the
 *   middle of it (alice between two of bob's lines is exactly the case that
 *   tells "once per run" from "once per message");
 * - an **unread dot** alice never cleared: bob's word is the newest in the
 *   room and alice's `Seen` watermark was never written, which is the honest
 *   derivation of `unread` (docs/tavla.md §5) and not a flag this file flips;
 * - a second chat, the box's own — born through the OpenAI door, because a
 *   one-to-one is (`post_message` has nothing to add a line to when the body
 *   names no room) — so the drawer is a list and not a row.
 *
 * Ids are minted fresh every seed: a room a box already holds is not a room
 * this seed may birth again, and the walks are run against a kept stack
 * (`--base`) as often as a fresh one.
 *
 * ── The flows ──────────────────────────────────────────────────────────
 *
 * `tavla-chat` — the assistant's own chat, from nothing: the empty state, a
 * typed line, the pending turn (dots, an open reasoning disclosure, Stop) and
 * **a drop the box refuses mid-turn** (409 "Still answering", said in the
 * message's own line), the answer, the disclosure folded and unfolded by a
 * click, the long markdown answer top and bottom, a tool round, **the line a
 * message carries** (closed, and open onto its words: Copy / Retry / Edit /
 * Delete), a short bubble's own line open at its foot, a file riding a message,
 * and the header's two menus.
 *
 * `tavla-room` — a room with people: the drawer's rows and dot (and the row's
 * rename/delete under the hand), the one compose button and the panel it opens
 * (the doors, then `New group`'s ticks), the log with several speakers and one
 * name per run, somebody else's own line on the left (open: their words are not
 * yours to drop), the picker over the room, the box taken out and put back (the
 * effort mark's disappearance and return), and a mention's turn.
 *
 * `tavla-drawer` — the drawer's own question, "start a conversation with anyone
 * in the box, or continue one": the one compose button, the panel's doors (the
 * box's row first, the roster, `New group` last), a person tapped into their
 * one-to-one, `New group` into the ticks and Start, and the rows' second line
 * (`Summary.last`: preview under the name, the time at the row's outer edge,
 * the box's own threads wearing its mark).
 *
 * `tavla-narrow` — 390px (and any width, really): the ☰ drawer and its
 * takeover, search's hits, Enter's touch behaviour (a newline, not a send),
 * the composer grown to several lines, a send, and a file chip.
 *
 * `tavla-trouble` — the error surfaces: an upstream that refuses (`boom`), a
 * box that answers with nothing (`silent`), and then the tavla service
 * killed out from under the page — the refused island and a send the dead
 * box's own 502 refuses (the queue's sentence needs the door itself down).
 *
 * `tavla-media` — the band (`MediaBand.svelte`), the shape a message's files
 * took when they stopped being chips: one picture *is* the message, words
 * under it are its caption, three pictures are **one** collage, a gif is the
 * record's own animated bytes (`?raw=true` — the derived rasters are frame
 * zero), a video is a poster with a play mark and no `<video>` in the log, a
 * pdf is a card and a wav is a strip with a length. Its corpus is real files
 * — ffmpeg's, and a one-page pdf written here — landed through kurji's
 * upload door into a room of its own (`media_seed`), because a band is about
 * bytes a browser decodes and a file that arrives as a name is not a picture.
 * The walk ends in kurji's lightbox over the chat: a tap opens it, `→` walks
 * the *message's* album (the three-picture message's, not the box's whole
 * library), and `Esc` closes it.
 *
 * **Every walk starts from a known state** (`fresh_chat`: the compose mark,
 * then the box's row in the panel), and
 * every wait is relative to what was on screen before the act: a kept stack
 * remembers chats across runs (the browser's own cache does too), and a
 * predicate like "there are two answers now" is a picture of the last run.
 *
 * Sizes: the flows are size-agnostic — they open the drawer when the sidebar
 * is not standing, and they send with Enter on a desk and with the Send
 * button on a touch screen (`lib/env.js`) — except `tavla-narrow`, which is
 * the phone walk by name: run it with `--sizes 390x844`.
 */
import { spawnSync } from "node:child_process"
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { quint } from "../../apps/tavla/lib/ids.js"
import { login, sample_png, upload } from "./seed.mjs"

/** The island's route in the shell (`island_prefix`, @utils/base). */
export const TAVLA = "/app/tavla"

/** The flows this module drives; `shoot.mjs` dispatches on the name. */
export const TAVLA_FLOWS = [
	"tavla-chat",
	"tavla-room",
	"tavla-narrow",
	"tavla-trouble",
	"tavla-drawer",
	"tavla-media",
]

/**
 * The elements a tavla checkpoint's numbers are about, by the selectors the
 * app itself uses. Everything present is measured; absent ones are skipped —
 * so one list serves every checkpoint, and *missing* is a number too (the
 * effort mark is the one this list is asked about by its absence).
 */
export const TAVLA_NAMED = [
	// the drawer
	".sidebar",
	".sidebar .conv-search",
	".sidebar .compose-btn",
	".sidebar .conv-list",
	".sidebar .conv-item",
	".sidebar .conv-item.active",
	".sidebar .conv-item .conv-title",
	// The row's second line (`Summary.last`) and its stamp: the drawer answers
	// "what was last said, and when" before anything is opened.
	".sidebar .conv-item .conv-preview",
	".sidebar .conv-item .conv-at",
	".sidebar .conv-item .conv-dot",
	".sidebar .conv-item .conv-acts",
	// The search's own answers: the hit's second line, the struck magnifier an
	// empty result stands as, and the pulse a list that has not answered (or
	// cannot be reached) wears (`docs/ui/plan.md` §The chat's own silence).
	// *Absent* is a number too, which is what these are here to say.
	".sidebar .conv-item .conv-snippet",
	".sidebar .conv-mark",
	".sidebar .conv-wait",
	".sidebar .conv-wait.off",
	// the *other* rows' own line: hidden there, and on a touch screen it has to be
	// unhittable, or the ✕ under a finger reaching for the row is a delete nobody
	// saw. A selector that only matches a row you are *not* in, so the number
	// exists exactly where the rule matters.
	".sidebar .conv-item:not(.active) .conv-acts",
	// the header
	".chat-area header",
	".chat-area header h1",
	".chips",
	".chips .faces",
	".chips .add",
	".effort-btn",
	".effort-mark",
	".effort-word",
	".menu-btn",
	".menu-item",
	// the log
	".log",
	".empty",
	".answer-shapes",
	".msg",
	".msg.user",
	".msg.user.mine",
	".msg.user.other",
	".msg.assistant",
	".msg .bubble",
	".msg.user .bubble",
	".msg.assistant .bubble.md",
	".msg .who",
	".msg .msg-line",
	// The line's own controls: the stamp every message carries, the acts it
	// opens (words, not glyphs), and what it says when something is refused.
	// The sizes here are the model's promise — ~28px for a desk pointer, 44
	// for a thumb (`index.scss`, `.msg .msg-line`).
	".msg .msg-line .stamp",
	".msg .msg-line.open .act",
	".msg .msg-line .said",
	".msg .state",
	".bubble.pending",
	".bubble.error",
	".stopped-note",
	".reasoning",
	".reasoning summary",
	".reasoning pre",
	".tool",
	".tool summary",
	".files",
	".file",
	".file .file-name",
	// the composer
	"footer",
	"footer .files",
	"footer textarea",
	"footer .composer-row",
	"footer .attach",
	"footer .stop-btn",
	"footer .stop-mark",
	"footer .composer-row button:not(.attach):not(.stop-btn)",
	// The send verb, drawn: the `<svg class="send-mark">` inside the button,
	// box and all — a button with no mark and no word is a verb nobody can read.
	"footer .send-mark",
	// the panel: one list, two modes — the doors (the box, the roster, `New
	// group`) and the ticks (the members, one confirm). The head says which.
	".picker",
	".picker .head h2",
	".picker .hint",
	".picker .door",
	".picker .door.box",
	".picker .door.group",
	".picker .person",
	".picker .person.chosen",
	".picker .confirm",
	// the band (`MediaBand.svelte`): the media a message is, the tiles an album
	// is made of (the one picture, the collage's cells, a video's play mark,
	// the `+N` that didn't fit), and the two rows that are not pictures — the
	// audio's strip and the card. `.more` is absent where nothing was hidden,
	// which is a number too: the harness skips a selector that isn't there.
	".media",
	".media .tile",
	".media .tile.one",
	".media .collage",
	".media .card",
	".media .audio",
	".media .play",
	".media .more",
	// kurji's lightbox over the chat (`../kurji/Details.svelte`, dialed by
	// `MediaBand`): the stage the picture is on, and the glass bar over it. The
	// bar is named from the lightbox's own root (`>`), because the inspector's
	// action row shares the class and comes first in DOM order.
	".lightbox",
	".lightbox .stage",
	".lightbox > .bar",
	".lightbox > .bar .close",
	".lightbox .inspector",
	// the states only a phone shows
	".sidebar-backdrop",
	".drop-veil",
]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

// ── the corpus ──────────────────────────────────────────────────────────
// Ids are proquints (`xxxxx_xxxxx`, two u16 words — `conversation/proquint.rs`
// `is_u32_proquint`), minted with the app's own `quint`, fresh every run.

const mint = () =>
	`${quint(Math.floor(Math.random() * 65536))}_${quint(Math.floor(Math.random() * 65536))}`
const BOB = "bob"
const BOB_PASS = "bob-pass-1"

/** One logged-in call. A refusal is the error, with the door's own words. */
async function call(base, path, { method = "GET", token = null, body } = {}) {
	const r = await fetch(`${base}${path}`, {
		method,
		headers: {
			...(token ? { cookie: `auth=${token}` } : {}),
			...(body !== undefined ? { "content-type": "application/json" } : {}),
		},
		...(body !== undefined ? { body: JSON.stringify(body) } : {}),
	})
	if (!r.ok) throw new Error(`${method} ${path}: ${r.status} ${(await r.text()).slice(0, 300)}`)
	const text = await r.text()
	return text ? JSON.parse(text) : null
}

/**
 * Land the corpus: bob joins by invitation (or is already home on a kept
 * stack), the room's first lines are spoken by both people through the plain
 * door, and the box's own chat is a real turn. Answers with what it landed,
 * for `measurements.json`.
 */
export async function tavla_seed({ base, token, log = console.log, media = false, media_dir } = {}) {
	const room = mint()
	const dm = mint()
	// A one-to-one with bob, so the panel's person row has a thread to *open*
	// (`one_to_one_with`) and not only a draft to start — born through the plain
	// door like the room, `members: [bob]` and the sender put in by the box.
	const bobdm = mint()

	// 1. The admin mints a single-use enrollment link, and bob burns it.
	//    Nothing else creates a member (`slepau/auth/src/db/invite.rs`), and a
	//    second person is the whole point of a room. On a stack already up
	//    (`--base`) bob is here and has a password: a second mint for a name
	//    the house holds is the one refusal this step can meet (`UserTaken`),
	//    and logging in is the same door he came through.
	const roster = await call(base, "/auth/fed", { token })
	const here = (roster?.members ?? []).some((m) => m?.user === BOB)
	let bob
	if (here) {
		bob = await login(base, BOB, BOB_PASS)
	} else {
		const invite = await call(base, "/auth/invites", {
			method: "POST",
			token,
			body: { user: BOB, claims: {}, max_age: 3600, kind: "enroll" },
		})
		const redeem = await fetch(`${base}/auth/invite`, {
			method: "POST",
			headers: { "content-type": "application/json" },
			body: JSON.stringify({ id: invite.id, secret: invite.secret, user: BOB, pass: BOB_PASS }),
		})
		bob = (redeem.headers.getSetCookie?.() ?? [])
			.map((c) => /^auth=([^;]+)/.exec(c))
			.find(Boolean)?.[1]
		if (!bob)
			throw new Error(`bob's invite didn't mint a session: ${redeem.status} ${await redeem.text()}`)
	}
	log(`[tavla] bob ${here ? "was already home" : "joined by invitation"}`)

	// 2. The room is born through alice's own first send, carrying its people
	//    (`born_room` — the one door where membership is part of the birth).
	const spoken = []
	const say = async (id, who, text, extra = {}) => {
		await call(base, `/tavla/conversations/${id}/messages`, {
			method: "POST",
			token: who === BOB ? bob : token,
			body: { text, ...extra },
		})
		spoken.push(`${who}: ${text}`)
	}
	await say(room, "alice", "morning — are we bringing the amp?", {
		members: ["alice", BOB],
		assistant: true,
	})
	await say(room, BOB, "morning! it's already in the van")
	await say(room, "alice", "leave it there, then — we're not setting up until four")

	// 2b. The one-to-one with bob: the panel's person row opens this one rather
	//     than starting a draft, and its second line is a person's words.
	//     **The room above and a one-to-one with bob are the same two people**
	//     — the box rides in `assistant`, not in `members` (`view::Summary`), so
	//     `one_to_one_with` tells the two apart only by which is newer, and its
	//     clock is `Summary.last_seen`: whole Unix seconds. A tick of daylight
	//     between the room's last line and this one is what makes the person's
	//     door open the one-to-one instead of the room.
	await sleep(1100)
	await say(bobdm, "alice", "bob, the pedalboard's in the loft — grab it before four", {
		members: [BOB],
		assistant: true,
	})

	// 3. The second chat is the assistant's own, and **a one-to-one is born
	//    through the OpenAI door**: the plain one has nothing to add a line to
	//    when the body names no room (404, the honest "No such conversation").
	//    So it is a real turn, drained to its end, and its answer lands with it.
	const turn = await fetch(`${base}/tavla/v1/chat/completions`, {
		method: "POST",
		headers: { cookie: `auth=${token}`, "content-type": "application/json" },
		body: JSON.stringify({
			messages: [{ role: "user", content: "what's the weather doing for the ride home?" }],
			conversation: dm,
			stream: true,
		}),
	})
	if (!turn.ok) throw new Error(`the quiet chat's turn: ${turn.status} ${await turn.text()}`)
	await turn.text() // the SSE stream's end *is* the turn's end
	spoken.push("alice (1:1): what's the weather doing for the ride home?")

	log(`[tavla] seeded: room ${room} has 3 lines from two people, ${bobdm} is alice's one-to-one with bob, ${dm} is the box's own chat`)

	// No read-back: the drawer's rows and the dot are the box's *views*, and
	// the only door to a view is the socket (`/tavla/stream`) — there is no
	// `GET /tavla/conversations` to poll. The dot is the fold's own derivation
	// from facts already saved (a message after alice's watermark, by somebody
	// else), and a missing dot in the picture is a finding, not a seed that
	// lied. A beat for the box's own writes to be on disk is all this is.
	await sleep(300)
	const corpus = { bob: !!bob, room, bobdm, dm, lines: spoken }
	if (media) {
		// The band's corpus lands only where a walk opens it: a walk that never
		// shows it pays nothing for ffmpeg, and the other walks' drawer keeps its
		// one room.
		const dir = media_dir
			? join(media_dir, "tavla-media")
			: mkdtempSync(join(tmpdir(), "tavla-media-"))
		corpus.media = await media_seed({ base, token, dir, log })
	}
	return corpus
}

// ── the band's own corpus ────────────────────────────────
// **The band's corpus is real files**, because a band is about bytes a
// browser decodes: a record that arrives as a name is not a picture. ffmpeg
// is a system dependency of this repo (AGENTS.md) and the honest maker here —
// a gif has to move, a video has to have a track, a wav has to have a length
// — and the pdf is written in this file, because a one-page pdf is five
// objects and a table of offsets, and a committed binary could not be read.

/** The media room's first line: the drawer row's words, and what the walk
 *  opens the room by. It shares no word with the rows the other walks click
 *  ("ride home", "bringing the amp", "boom"). */
const MEDIA_TITLE = "the walk's pictures — have a look"

/** The words under the second picture: what a caption is. */
const MEDIA_CAPTION = "this one's my favourite — the light through the trees"

/** The order the messages are said in — one picture, a caption, the album,
 *  then one message per shape that is not a picture — which is also the order
 *  `tavla-media` shoots them in. */
const MEDIA_ORDER = ["picture", "caption", "album", "gif", "video", "card", "audio"]

/** Which message carries which files, by shape — the seed's promise and the
 *  walk's expectations, in one place. */
const MEDIA_BANDS = {
	picture: ["walk-01.png"],
	caption: ["walk-02.png"],
	album: ["walk-03.png", "walk-04.png", "walk-05.png"],
	gif: ["walk-loop.gif"],
	video: ["walk-clip.mp4"],
	card: ["walk-route.pdf"],
	audio: ["walk-theme.wav"],
}

/** name → the ffmpeg arguments that write it. Distinct sources on purpose:
 *  an album of three identical pictures would make a crop look like a bug. */
const MEDIA_ARGS = {
	"walk-01.png": ["-f", "lavfi", "-i", "testsrc=size=480x300", "-frames:v", "1"],
	"walk-02.png": ["-f", "lavfi", "-i", "smptebars=size=480x300", "-frames:v", "1"],
	"walk-03.png": ["-f", "lavfi", "-i", "testsrc2=size=480x300", "-frames:v", "1"],
	"walk-04.png": ["-f", "lavfi", "-i", "rgbtestsrc=size=480x300", "-frames:v", "1"],
	"walk-05.png": ["-f", "lavfi", "-i", "color=c=0x1f6f8b:size=480x300", "-frames:v", "1"],
	// Five frames a second: two frames of this, a beat apart, are not the same
	// picture, which is what lets a still PNG prove the motion at all.
	"walk-loop.gif": ["-f", "lavfi", "-i", "testsrc=size=160x120:rate=5", "-t", "1"],
	"walk-clip.mp4": [
		"-f",
		"lavfi",
		"-i",
		"testsrc=size=320x240:rate=10",
		"-t",
		"1",
		"-pix_fmt",
		"yuv420p",
	],
	"walk-theme.wav": ["-f", "lavfi", "-i", "sine=frequency=440:duration=2"],
}

/**
 * The smallest pdf that is *a* pdf: a catalog, a one-page tree, the page, its
 * content stream and a font — with the cross-reference table pointing at each
 * object's own offset. The tree is the point: a card's facts count pages off
 * the record's own answer (`x-doc-pages`, from the box's prober), so a pdf
 * with no `/Pages` would be a card that cannot say what it is.
 */
function one_page_pdf(line) {
	const content = `BT /F1 18 Tf 24 48 Td (${line}) Tj ET`
	const objects = [
		"<< /Type /Catalog /Pages 2 0 R >>",
		"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
		"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 288 144] " +
			"/Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
		`<< /Length ${Buffer.byteLength(content)} >>\nstream\n${content}\nendstream`,
		"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
	]
	let out = "%PDF-1.4\n"
	const offsets = objects.map((body, i) => {
		const at = out.length
		out += `${i + 1} 0 obj\n${body}\nendobj\n`
		return at
	})
	const xref = out.length
	out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`
	for (const at of offsets) out += `${String(at).padStart(10, "0")} 00000 n \n`
	out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`
	return Buffer.from(out, "latin1")
}

/** The corpus's bytes on disk, in `dir`: ffmpeg writes what it can, the pdf is
 *  written here, and both answer the paths — scratch the run may keep, never
 *  fixtures the tree carries. */
function media_files(dir) {
	mkdirSync(dir, { recursive: true })
	const files = []
	for (const [name, args] of Object.entries(MEDIA_ARGS)) {
		const path = join(dir, name)
		const r = spawnSync("ffmpeg", ["-y", "-loglevel", "error", ...args, path], {
			encoding: "utf8",
		})
		if (r.status !== 0)
			throw new Error(`ffmpeg ${name} (${r.status}): ${(r.stderr ?? "").trim().slice(0, 300)}`)
		files.push({ name, path })
	}
	const path = join(dir, "walk-route.pdf")
	writeFileSync(path, one_page_pdf("the walk's route, on one page"))
	files.push({ name: "walk-route.pdf", path })
	return files
}

/**
 * Land the band's corpus and say it: every file through kurji's upload door
 * (`seed.mjs`'s own — the door a browser's drop and a person's picker both
 * speak) and every message through tavla's plain one, the two doors
 * `tavla_seed` already uses and nothing else.
 *
 * The room is minted fresh every seed and *born* by its first line
 * (`born_room`), so a kept stack gains another media room rather than a room
 * this seed says the same things into twice. It answers what landed, for
 * `measurements.json` — the flow reads the room to open and the walk to
 * expect off this, never off a copy of the names.
 */
async function media_seed({ base, token, dir, log = console.log }) {
	const files = media_files(dir)
	const records = []
	for (const file of files) {
		const landed = await upload(base, token, file.name, readFileSync(file.path))
		records.push({ name: file.name, id: landed.id })
	}
	const id_of = (name) => records.find((r) => r.name === name)?.id

	const room = mint()
	const plan = [
		{ text: MEDIA_TITLE, members: ["alice", BOB], assistant: true, files: [] },
		...MEDIA_ORDER.map((shape) => ({
			text: shape === "caption" ? MEDIA_CAPTION : "",
			files: MEDIA_BANDS[shape],
		})),
	]
	const said = []
	for (const message of plan) {
		await call(base, `/tavla/conversations/${room}/messages`, {
			method: "POST",
			token,
			body: {
				text: message.text,
				attachments: message.files.map((name) => ({ id: id_of(name), name })),
				...(message.members ? { members: message.members } : {}),
				...(message.assistant ? { assistant: message.assistant } : {}),
			},
		})
		said.push(message.text || `[${message.files.join(", ")}]`)
	}
	log(
		`[tavla] the band's corpus: ${records.length} records through /kurji/kurji, ` +
			`${said.length} lines in room ${room} (“${MEDIA_TITLE}”)`
	)
	await sleep(300)
	return {
		room,
		title: MEDIA_TITLE,
		caption: MEDIA_CAPTION,
		order: MEDIA_ORDER,
		dir,
		records,
		bands: MEDIA_BANDS,
		lines: said,
	}
}

// ── the page's own verbs ────────────────────────────────────────────────

/** Type into the composer: the value and the event a keystroke would send. */
async function type(page, text) {
	await page.eval(`(() => {
		const el = document.querySelector("footer textarea")
		el.focus()
		el.value = ${JSON.stringify(text)}
		el.dispatchEvent(new Event("input", { bubbles: true }))
		return true
	})()`)
}

/** Type into the drawer's search. */
async function search(page, text) {
	await page.eval(`(() => {
		const el = document.querySelector(".sidebar .conv-search")
		el.focus()
		el.value = ${JSON.stringify(text)}
		el.dispatchEvent(new Event("input", { bubbles: true }))
		return true
	})()`)
}

/** Enter on the composer — the desk's send gesture (`on_keydown`). On a
 *  touch screen it is a newline instead (`lib/env.js`: a touch keyboard has
 *  no Shift+Enter), which `tavla-narrow` shoots as its own checkpoint. */
async function enter(page) {
	await page.eval(`(() => {
		const el = document.querySelector("footer textarea")
		el.focus()
		el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }))
		return true
	})()`)
}

/** The Send button — the way a finger sends, whatever the keyboard does. */
async function send(page) {
	await page.click("footer .composer-row button:not(.attach):not(.stop-btn)")
}

/** How this device sends: Enter where a keyboard sends, the button where the
 *  app has decided Enter is a newline. */
const submit = (page, size) => (size.touch ? send(page) : enter(page))

/** How many of a selector stand there right now — the baseline a wait is
 *  relative to, so a walk is not fooled by the last run's messages. */
const count = (page, selector) =>
	page.eval(`document.querySelectorAll(${JSON.stringify(selector)}).length`)

/** Scroll the log to one end: a long answer has two ends worth a picture. */
async function scroll_log(page, to) {
	await page.eval(`(() => {
		const el = document.querySelector(".log")
		if (!el) return false
		el.scrollTop = ${to === "top" ? "0" : "el.scrollHeight"}
		return true
	})()`)
	await page.settle()
}

/** Bring the last match of a selector to the top of the log (the long
 *  answer's own beginning, not the conversation's). */
async function reveal_last(page, selector) {
	await page.eval(`(() => {
		const els = document.querySelectorAll(${JSON.stringify(selector)})
		els[els.length - 1]?.scrollIntoView({ block: "start" })
		return true
	})()`)
	await page.settle()
}

/** Move the hand onto the last match of a selector, for a `:hover` picture. */
async function hover_last(page, selector) {
	const at = await page.eval(`(() => {
		const els = document.querySelectorAll(${JSON.stringify(selector)})
		const el = els[els.length - 1]
		if (!el) return null
		el.scrollIntoView({ block: "center", inline: "center" })
		const r = el.getBoundingClientRect()
		return { x: r.x + r.width / 2, y: r.y + r.height / 2 }
	})()`)
	if (!at) throw new Error(`no element for ${selector}`)
	await page.cmd("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x, y: at.y })
	await page.settle(250)
}

/** …and where to move it away to. */
const unhover = (page) => page.cmd("Input.dispatchMouseEvent", { type: "mouseMoved", x: 3, y: 3 })

/** Click a row by the words it wears (a sidebar row, a picker row, a button). */
async function click_text(page, selector, text) {
	const hit = await page.eval(`(() => {
		const el = [...document.querySelectorAll(${JSON.stringify(selector)})].find(
			(e) => (e.textContent || "").trim().includes(${JSON.stringify(text)})
		)
		if (!el) return false
		el.click()
		return true
	})()`)
	if (!hit) throw new Error(`no ${selector} says ${JSON.stringify(text)}`)
}

/** Click the last match — the picker's box row is always the last one. */
async function click_last(page, selector) {
	const hit = await page.eval(`(() => {
		const els = document.querySelectorAll(${JSON.stringify(selector)})
		const el = els[els.length - 1]
		if (!el) return false
		el.click()
		return true
	})()`)
	if (!hit) throw new Error(`no ${selector}`)
}

/** The island is up: the composer stands (the drawer may be a closed phone
 *  takeover — that is `drawer`'s business, not this wait's). */
const alive = `!!document.querySelector("footer textarea")`

/** A wait whose failure says what the page was saying — and what it threw. */
async function wait_for(page, expression, what, timeout = 30000) {
	try {
		return await page.waitFor(expression, what, timeout)
	} catch (e) {
		const seen = await page.eval(`document.body.innerText.slice(0, 700)`).catch(() => "(no body)")
		const errs = await page
			.eval(`(window.__errors || []).slice(0, 5).join("\\n  ")`)
			.catch(() => "")
		throw new Error(
			`${e.message}\n--- what the page said:\n${seen}` +
				(errs ? `\n--- the page's own errors:\n  ${errs}` : "")
		)
	}
}

/** The drawer stands only when it is open — on a phone it has to be asked. */
async function drawer(page) {
	if (await page.eval(`!!document.querySelector(".sidebar")`)) return
	// **Let the header settle first.** The `☰` *moves*: `.notch-clear` slides it
	// in over 100ms whenever the drawer goes (`index.scss`'s `transition:
	// margin-left`), so a click aimed in the same tick as the close lands where
	// the button *was* — the corner stamp's berth, which swallows it, and the
	// drawer never opens (the room flow's `drawer-other`, 390: a 30s wait for an
	// event nobody got). A thumb takes longer than this.
	await page.settle()
	await page.click(".chat-area header .ghost.icon")
	await wait_for(page, `!!document.querySelector(".sidebar")`, "the drawer to open")
	await page.settle()
}

/** Close the drawer a phone opened. */
async function shut_drawer(page) {
	if (!(await page.eval(`!!document.querySelector(".sidebar-backdrop")`))) return
	await page.click(".sidebar .conv-act.close")
	await wait_for(page, `!document.querySelector(".sidebar-backdrop")`, "the drawer to close")
	await page.settle()
}

/** A known start: the drawer's one compose button, and the box's row in the
 *  panel it opens — the assistant's own chat, with nothing in it. This browser
 *  remembers the last chat it had open, and a kept stack remembers every chat
 *  it ever had — a walk that begins wherever the last one ended is not a walk. */
async function fresh_chat(page, size) {
	await drawer(page)
	// The compose mark (`✎`, its words the title): the panel it opens is
	// `docs/ui/plan.md` §The chat's own silence's one deliberate exception.
	await page.click(".sidebar .compose-btn")
	await wait_for(page, `!!document.querySelector(".picker .door.box")`, "the panel's box row")
	await page.click(".picker .door.box")
	await wait_for(page, `!document.querySelector(".picker")`, "the panel to close")
	if (size.phone) await shut_drawer(page)
	await page.settle()
}

// ── 1. the assistant's own chat ─────────────────────────────────────────

async function drive_chat(page, size, shoot, { base, files }) {
	await page.goto(base + TAVLA)
	await wait_for(page, alive, "the island")
	await fresh_chat(page, size)
	await shoot("empty", size)

	// A line typed, then sent. `slow` is the stub's word for a turn that
	// holds before it speaks — which is what makes the pending states
	// reachable by a camera at all (model.mjs) — and the word is in the prompt
	// on purpose: `\bslow\b` does not match "slowly", and a turn that meant to
	// hold but never did is a checkpoint that catches air.
	const users = await count(page, ".msg.user")
	await type(page, "Walk me through the bridge, and take it slow.")
	await shoot("typed", size)
	await submit(page, size)
	await wait_for(page, `document.querySelectorAll(".msg.user").length > ${users}`, "the message on the wire")
	await wait_for(
		page,
		`!!document.querySelector(".bubble.pending") || !!document.querySelector(".reasoning")`,
		"the turn to be out"
	)
	await page.settle()
	await shoot("pending", size)

	// **A drop under a running turn is the box's refusal to give** (`ends.rs`:
	// 409, "Still answering…"), and the message's own line says so where the
	// act was — never a disabled button swallowing it. The ask is the message
	// being dropped; the turn is still running (the answer's own dots are up),
	// so the box is holding the conversation. (The stub holds `slow` ~7 s,
	// which is this window — and the one below, where the line opens on the
	// pending answer.)
	await click_last(page, ".msg.user .msg-line .stamp")
	await page.settle(150)
	await click_text(page, ".msg .msg-line.open .act", "Delete")
	await wait_for(page, `!!document.querySelector(".msg .msg-line .said")`, "the box's refusal")
	await page.settle(200)
	await shoot("drop-refused", size)
	// The refusal has done its job; put the line away so the rest of the walk
	// is the walk it was.
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// **The same line across the settle.** The pending answer wears its own
	// line from its first frame, and this walk holds it open through the
	// pending→saved swap — the box rekeys the node, the whole `<article>` is
	// rebuilt, and nothing about the line may move: it is `App.svelte`'s
	// state, by the message's place in the log, not the message's own. The two
	// shots are the same line: `acts-pending` (the words haven't arrived, so
	// Copy isn't one of the acts yet — the stamp and the rest are) and
	// `acts-settled` (the saved answer, still open). `thinking` and `answer`
	// in this walk carry the open line on purpose, which is why they are shot
	// here rather than before it.
	await click_last(page, ".msg.assistant .msg-line .stamp")
	// …and the shutter waits for both halves of that claim: the line open *and*
	// the answer still the box's (`.bubble.pending`, the dots). A camera that
	// fired a frame later would put this name over a picture of another state,
	// which is exactly what this wait is here to prevent.
	await wait_for(
		page,
		`!!document.querySelector(".msg.assistant .msg-line.open") && !!document.querySelector(".bubble.pending")`,
		"the answer's line open, while the answer is still pending"
	)
	await page.settle(200)
	await shoot("acts-pending", size)

	await wait_for(page, `!!document.querySelector(".reasoning")`, "the reasoning to land")
	await page.settle()
	await shoot("thinking", size)

	await wait_for(
		page,
		`!!document.querySelector(".msg.assistant .bubble.md") && !document.querySelector(".bubble.pending")`,
		"the answer"
	)
	await page.settle(500)
	await shoot("answer", size)

	// …and the line is still open, on the node the box saved: no flicker, no
	// re-open, nothing a person's hand would have to do twice.
	await shoot("acts-settled", size)
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// The disclosure **after the turn**: the settle folds it — `answer` above
	// reads `open: false`, which is the whole reason a manual fold through the
	// turn cannot be shown here (the pending node is re-keyed to the saved one,
	// so the `<article>` is rebuilt and `touched`/`reasoning_open` are born
	// again; `AssistantMessage.svelte` says it where it happens). So the first
	// click is the one that *opens* it, and the second folds it back. The names
	// are the state each picture is of; a name that says the opposite is a walk
	// that lies about its own evidence.
	await page.click(".reasoning summary")
	await page.settle()
	await shoot("reasoning-open", size)
	await page.click(".reasoning summary")
	await page.settle()
	await shoot("reasoning-folded", size)

	// ── **A message's own line** (`MsgLine.svelte`) ─────────────────────
	// What replaced the hover strip: one line at every message's foot, inside
	// the message, **drawn without any hand over it** — this is the picture
	// the old model could not take (`meta-static` was a phone row between two
	// messages; on a desk the actions were invisible until hovered).
	await shoot("line", size)
	// …and open onto its words, at the answer's own foot.
	await click_last(page, ".msg.assistant .msg-line .stamp")
	await page.settle(200)
	await shoot("acts", size)
	// One click anywhere else puts it away.
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// The long answer: two ends of it.
	const answers = await count(page, ".msg.assistant")
	await type(page, "Write the long version for the record.")
	await submit(page, size)
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant").length > ${answers}`,
		"the long answer to start"
	)
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant .bubble.md").length > ${answers} && !document.querySelector(".bubble.pending")`,
		"the long answer to settle"
	)
	await page.settle(600)
	await scroll_log(page, "bottom")
	await shoot("long-bottom", size)
	await reveal_last(page, ".msg.assistant")
	await shoot("long-top", size)
	await scroll_log(page, "bottom")

	// A tool round: the tool's own card, then the answer that follows it.
	await type(page, "What time is it? Use the tool.")
	await submit(page, size)
	await wait_for(page, `!!document.querySelector(".tool")`, "the tool's card")
	await page.settle()
	await shoot("tool-running", size)
	await wait_for(
		page,
		`!!document.querySelector(".tool.done") && !document.querySelector(".bubble.pending")`,
		"the tool round to settle"
	)
	await page.settle(400)
	await shoot("tool-done", size)

	// A short one: **the bubble the acts stand under**. The strip this
	// replaced was wider than the bubble and forced it wide (`hover-short`,
	// `min-width: 9.75rem`); the line is the message's own, so the bubble
	// keeps its width and the words stand under it.
	const short_users = await count(page, ".msg.user")
	const short_answers = await count(page, ".msg.assistant")
	await type(page, "thanks!")
	await submit(page, size)
	// **The answer's own count, not only the absence of dots.** A wait that
	// reads `!pending` alone passes in the beat between the saved line and the
	// turn's first frame — the dots are not up yet — and the shutter then puts a
	// running turn under a settled name. The saved answer keeps the count; the
	// dots say whether it has landed.
	await wait_for(
		page,
		`document.querySelectorAll(".msg.user").length > ${short_users} &&
		 document.querySelectorAll(".msg.assistant").length > ${short_answers} &&
		 !document.querySelector(".bubble.pending")`,
		"the short exchange"
	)
	await page.settle(400)
	await shoot("short", size)
	await click_last(page, ".msg.user .msg-line .stamp")
	await page.settle(200)
	await shoot("acts-short", size)
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// A file rides a message: the chip in the composer, then on the bubble.
	await page.set_files("footer input[type=file]", [files.notes])
	await wait_for(
		page,
		`!!document.querySelector("footer .files .file") && !document.querySelector("footer .files .spinner")`,
		"the upload to land"
	)
	await page.settle()
	await shoot("attached", size)
	const file_answers = await count(page, ".msg.assistant")
	await submit(page, size)
	await wait_for(page, `!!document.querySelector(".msg.user .files .file")`, "the files on the message")
	// The file's own answer, by the same two halves as above: the answer's node
	// exists, and the dots are gone.
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant").length > ${file_answers} &&
		 !document.querySelector(".bubble.pending")`,
		"the file's answer"
	)
	await page.settle(400)
	await shoot("file-sent", size)

	// The header's two menus: what leaves the page, and the effort ladder.
	await page.click(".menu-btn")
	await page.settle()
	await shoot("export-menu", size)
	// A click anywhere else puts a menu away (App's `on_window_click`).
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	await page.click(".effort-btn")
	await page.settle()
	await shoot("effort-menu", size)
	// A rung *other* than the one in force: `thinking_changed` is what draws
	// the notice, and picking the level it already is (the default is `high`)
	// is honestly no change at all.
	await page.click(".effort-menu .menu-item.effort-pick:nth-child(3)")
	await wait_for(page, `!!document.querySelector(".thinking-notice")`, "the effort notice")
	await page.settle()
	await shoot("effort-set", size)
}

// ── 2. a room with people ───────────────────────────────────────────────

async function drive_room(page, size, shoot, { base }) {
	await page.goto(base + TAVLA)
	await wait_for(page, alive, "the island")
	await drawer(page)
	await wait_for(page, `!!document.querySelector(".sidebar .conv-item")`, "the drawer's rows")
	await page.settle()
	await shoot("sidebar", size)

	// The row's own controls, which a desk reveals under the hand.
	if (!size.touch) {
		await hover_last(page, ".sidebar .conv-item")
		await shoot("sidebar-acts", size)
		await unhover(page)
	}

	// The drawer's one button — a pencil now, its words the title — opens the
	// panel in its **doors** mode: the box's row first, the roster,
	// `New group` last. `New group` turns the same list into the ticks: the
	// head changes with it, which is what says a tap that opens from a tap
	// that ticks (`Picker.svelte`).
	await page.click(".sidebar .compose-btn")
	await wait_for(page, `!!document.querySelector(".picker .door.box")`, "the panel's doors")
	await page.settle()
	await shoot("compose", size)

	await page.click(".picker .door.group")
	await wait_for(page, `!!document.querySelector(".picker .confirm")`, "the ticks")
	await page.settle()
	await shoot("picker-new", size)
	await page.click(".picker .close")
	await wait_for(page, `!document.querySelector(".picker")`, "the picker to close")
	await page.settle()
	// **The ✕ is "never mind the room", not "leave my chat"** (App's
	// `close_picker`): the chat the panel was started from is the one standing
	// again, not the empty one that path made on its way here. The header's own
	// line is where that shows.
	await shoot("picker-closed", size)

	// **A row you are not in.** Its own line (✎ ✕) is hidden there, and hidden
	// has to mean *unreachable*: on a touch screen the ✕ under a finger reaching
	// for the row is a delete nobody saw (`pointer-events`, the same rule the
	// message's corner keeps). The numbers carry it —
	// `.sidebar .conv-item:not(.active) .conv-acts` is a line nobody can see and
	// nobody may hit — and this is the checkpoint where the row you are in is not
	// the first one.
	await click_text(page, ".sidebar .conv-item", "ride home")
	await wait_for(
		page,
		`document.querySelector(".chat-area header h1")?.textContent.includes("ride home")`,
		"the other chat to be open"
	)
	await drawer(page)
	await page.settle(400)
	await shoot("drawer-other", size)

	// **A draft belongs to the chat it was typed in** (App's `drop_draft`): half
	// a line typed here does not ride into the room — the composer stands blank
	// in the room's own pictures, which is where it would have shown up.
	await type(page, "half a thought about the amp")

	// Open the seeded room from its row, by the words of its first line.
	await click_text(page, ".sidebar .conv-item", "bringing the amp")
	await wait_for(page, `document.body.innerText.includes("bringing the amp")`, "the room's log")
	await wait_for(
		page,
		`document.querySelector("footer textarea").value === ""`,
		"the draft to be left behind"
	)
	await page.settle(400)
	await scroll_log(page, "top")
	await shoot("log-top", size)
	await scroll_log(page, "bottom")
	await shoot("log-bottom", size)

	// Somebody else's line: on the left, where their bubble is — open, it
	// offers Copy and nothing else: their words are not yours to drop
	// (`lib/acts.js`).
	await click_last(page, ".msg.user.other .msg-line .stamp")
	await page.settle(200)
	await shoot("acts-other", size)
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)

	// The picker over the room: who is in it, the box among them.
	await page.click(".chips .add")
	await wait_for(page, `!!document.querySelector(".picker")`, "the picker")
	await page.settle()
	await shoot("picker", size)
	// The box's own name, as the roster's last row says it — never assumed.
	const assistant = await page.eval(
		`document.querySelector(".picker .person:last-of-type .name")?.textContent?.trim() ?? ""`
	)
	if (!assistant) throw new Error("the picker's box row has no name")

	// The box out: the effort mark goes with it (a room it is not in has no
	// thinking to set), the hint goes, the faces lose one.
	await click_last(page, ".picker .person")
	await page.click(".picker .confirm")
	await wait_for(
		page,
		`!document.querySelector(".picker") && !document.querySelector(".effort-btn")`,
		"the box to leave the room"
	)
	await page.settle(600)
	await shoot("no-box", size)

	// …and back in, so the room is whole for the turn.
	await page.click(".chips .add")
	await wait_for(page, `!!document.querySelector(".picker")`, "the picker again")
	await click_last(page, ".picker .person")
	await page.click(".picker .confirm")
	await wait_for(
		page,
		`!document.querySelector(".picker") && !!document.querySelector(".effort-btn")`,
		"the box back in the room"
	)
	await page.settle(600)
	await shoot("box-back", size)

	// A mention: in a room the box speaks only when named, and the composer
	// does not wait for it (`composer_wait` is the one-to-one's).
	await type(page, `@${assistant} — take it slow, and summarise the morning for ${BOB}.`)
	await submit(page, size)
	await wait_for(
		page,
		`!!document.querySelector(".bubble.pending") || !!document.querySelector(".reasoning")`,
		"the mention's turn"
	)
	await page.settle()
	await shoot("mention-pending", size)

	// **A line arriving while the box still answers** — the bug the owner hit
	// live: the box's view used to cut at the running turn's anchor, so a plain
	// message saved above it was in neither list and was invisible on every
	// device (`web/e2e/tavla_sync.test.js` pins the box's half). A room's plain
	// send is saved at once, mid-turn, and both waits are the checkpoint: the
	// line is in the log, and the composer's Stop — `$answering` — says the box
	// has not finished with the turn. A beat is spent between the send and the
	// shot, so the message has to *stay*: the old view cut it away the moment
	// the box's own write landed.
	const mid_turn = await count(page, ".msg.user")
	await type(page, "and the amp is in the van")
	await submit(page, size)
	await wait_for(
		page,
		`document.querySelectorAll(".msg.user").length > ${mid_turn}`,
		"the plain line, saved while the box answers"
	)
	await wait_for(
		page,
		`!!document.querySelector("footer .stop-btn") &&
		 document.querySelectorAll(".msg.user").length > ${mid_turn}`,
		"the plain line still in the log, the box still answering"
	)
	await shoot("plain-mid-turn", size)

	await wait_for(
		page,
		`!document.querySelector(".bubble.pending") && !document.querySelector(".reasoning summary .spinner")`,
		"the mention's answer"
	)
	await page.settle(500)
	await scroll_log(page, "bottom")
	await shoot("mention-answer", size)
	// The box's own answer, in a room: its line offers what a room allows
	// (copy, no retry — forking a room is everybody's history, `docs/tavla.md`
	// §2), and its stamp carries the name the box answers to.
	await click_last(page, ".msg.assistant .msg-line .stamp")
	await page.settle(200)
	await shoot("acts-mention", size)
	await page.eval(`(() => { document.body.click(); return true })()`)
	await page.settle(200)
}

// ── 3. the phone ────────────────────────────────────────────────────────

async function drive_narrow(page, size, shoot, { base, files }) {
	await page.goto(base + TAVLA)
	await wait_for(page, alive, "the island")
	await fresh_chat(page, size)
	await shoot("chat", size)

	// ☰ opens the drawer — a takeover over the chat, the gear stepping aside.
	await drawer(page)
	await shoot("drawer", size)

	// Search: the answers replace the list while a query is in it. A query
	// with no answer is a struck magnifier, not a sentence
	// (`docs/ui/plan.md` §The chat's own silence); the words are its title.
	await search(page, "amp")
	await wait_for(page, `!!document.querySelector(".sidebar .conv-item .conv-snippet")`, "the search's hits")
	await page.settle()
	await shoot("search", size)
	await search(page, "zzz-no-such-chat")
	await wait_for(page, `!!document.querySelector(".sidebar .conv-mark")`, "the empty result's mark")
	await page.settle()
	await shoot("search-none", size)
	await page.eval(`(() => {
		const el = document.querySelector(".sidebar .conv-search")
		el.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))
		return true
	})()`)
	await page.settle()
	await shoot("drawer-list", size)
	await shut_drawer(page)

	// The chat is whole again, at 390 with a thumb.
	await shoot("closed", size)

	// The composer grows over several lines, and **Enter is a newline on a
	// touch screen** (`lib/env.js`) — the checkpoint is both: Enter left the
	// words in the field, and Send sent them.
	await type(page, "one line about the amp\nand a second about the van\nand a third about the four o'clock")
	await page.settle()
	await shoot("composer-grown", size)
	await enter(page)
	await page.settle()
	if ((await count(page, ".msg.user")) === 0) await shoot("enter-newline", size)
	const sent_answers = await count(page, ".msg.assistant")
	await send(page)
	await wait_for(page, `!!document.querySelector(".msg.user .bubble")`, "the send")
	// The answer, not the beat before its dots: the assistant's own node has to
	// exist *and* the turn's dots be gone (`drive_chat`'s short exchange has the
	// long version of why).
	await wait_for(
		page,
		`document.querySelectorAll(".msg.assistant").length > ${sent_answers} &&
		 !document.querySelector(".bubble.pending")`,
		"the answer"
	)
	await page.settle(400)
	await shoot("sent", size)

	// A file in the composer at 390.
	await page.set_files("footer input[type=file]", [files.notes])
	await wait_for(
		page,
		`!!document.querySelector("footer .files .file") && !document.querySelector("footer .files .spinner")`,
		"the upload to land"
	)
	await page.settle()
	await shoot("attached", size)

	// The drawer over a chat with history: the rows, and the room's dot.
	await drawer(page)
	await shoot("drawer-after", size)
}

// ── 4. the drawer's own question ────────────────────────────────────────

/**
 * "Start a conversation with anyone in the box, or continue one": the drawer
 * as one list and one button. The one compose button, the panel's doors (the
 * box's row first, the roster, `New group` last), a person tapped into their
 * one-to-one, `New group` into the ticks and Start — and the rows the list
 * stands on: `Summary.last` as the second line, and the box's mark on its own
 * threads.
 */
async function drive_drawer(page, size, shoot, { base }) {
	await page.goto(base + TAVLA)
	await wait_for(page, alive, "the island")
	await drawer(page)
	await wait_for(
		page,
		`!!document.querySelector(".sidebar .conv-item .conv-preview")`,
		"the rows' second line"
	)
	await page.settle()
	// The list itself: every row answers "what was last said, and when", and a
	// chat with the box wears its own mark at the leading edge.
	await shoot("rows", size)

	// The one button — a pencil, its words in the title (`docs/ui/plan.md` §The
	// chat's own silence) — and the doors it opens: the box first (a fresh
	// thread with it, which is what the old `+ New chat` did), then the roster,
	// then the one row that makes a new list.
	await page.click(".sidebar .compose-btn")
	await wait_for(page, `!!document.querySelector(".picker .door.box")`, "the panel's doors")
	await page.settle()
	await shoot("compose", size)

	// A person's row is a door: bob has the seeded one-to-one, so this *opens*
	// it rather than starting a draft (`one_to_one_with`) — and the log's own
	// words are what says which thread this is.
	await page.click(".picker .door:not(.box):not(.group)")
	await wait_for(page, `!document.querySelector(".picker")`, "the panel to close")
	// The *log*, not the body: the drawer's row for this thread carries the
	// same words in its preview, so a body-wide search would pass with the room
	// still on screen (which is how the first run of this walk shot the room
	// under a `person-open` name).
	await wait_for(
		page,
		`!!document.querySelector(".log")?.innerText.includes("the pedalboard")`,
		"bob's one-to-one"
	)
	await page.settle(400)
	await shoot("person-open", size)

	// `New group`: the same list, ticking — the head changes with it, which is
	// what says a tap that ticks from a tap that opens.
	await drawer(page)
	await page.click(".sidebar .compose-btn")
	await wait_for(page, `!!document.querySelector(".picker .door.group")`, "the panel again")
	await page.click(".picker .door.group")
	await wait_for(page, `!!document.querySelector(".picker .confirm")`, "the ticks")
	// bob in and the box left where it is: a room with people, the box a member
	// that answers when named (`docs/tavla.md` §1).
	await page.click(".picker .person")
	await page.settle()
	await shoot("group", size)
	await page.click(".picker .confirm")
	await wait_for(page, `!document.querySelector(".picker")`, "the room to start")
	await shut_drawer(page)
	await page.settle(400)
	await shoot("group-open", size)
}

// ── 5. the trouble ──────────────────────────────────────────────────────

/** The box is killed in the first size's walk; a second size has no live box
 *  left to refuse (the kill is the lane's, not the page's), so it starts at
 *  the offline checkpoints and says so. */
let box_dead = false

async function drive_trouble(page, size, shoot, { base, kill }) {
	if (box_dead) {
		// The box is gone, and on the one-binary stack it served the web dist
		// too: a navigation is nginx's own 502 page, not the island. So the
		// walk that follows continues on the page already standing — only the
		// offline checkpoints remain anyway.
		await page.settle()
	} else {
		await page.goto(base + TAVLA)
		await wait_for(page, alive, "the island")
		await fresh_chat(page, size)
	}

	if (!box_dead) {
		// An upstream that refuses. **A refused turn is not a red bubble**: the
		// box saves the sentence as the answer itself
		// (`proxy.rs::run_stream_loop`'s `StreamOutcome::Error` →
		// `finish_with_partial`), so the checkpoint reads the transcript's own
		// words — whatever they are, which is part of what is being judged.
		await type(page, "boom")
		await submit(page, size)
		await wait_for(
			page,
			`!!document.querySelector(".bubble.error") || (!document.querySelector(".bubble.pending") && /Upstream error|Couldn't reach the model|Lost the connection|didn't answer/.test(document.body.innerText))`,
			"the refusal"
		)
		await page.settle(400)
		await shoot("refused", size)

		// A model that answers with nothing is a different sentence, and it is
		// the same shape (the answer the box saved).
		await fresh_chat(page, size)
		await type(page, "silent")
		await submit(page, size)
		await wait_for(
			page,
			`!!document.querySelector(".bubble.error") || /didn't answer/.test(document.body.innerText)`,
			"the empty answer's sentence"
		)
		await page.settle(400)
		await shoot("no-answer", size)

		// The box itself, gone: the island's socket and every door answer through
		// nginx as a proxy 502.
		console.log("[tavla] killing the stack's talebox — the island's box is gone now")
		kill("talebox")
		box_dead = true
		await sleep(1200)
	} else {
		console.log("[tavla] the box is already dead this run — the offline checkpoints only")
	}

	// The page is already loaded and it stays: on the one-binary stack the
	// talebox process serves the web dist too, so a reload would be nginx's own
	// 502 page and not the island's words. What a person sees is the island
	// they were using, over what it last held — the device's own cache is the
	// floor under a box that cannot be reached (`docs/tavla_sync.md`) — and the
	// words of the send that follows are the queue's, not an error's.
	await click_text(page, ".sidebar .conv-item", "boom")
	await wait_for(page, `!!document.querySelector(".msg")`, "the last-known transcript")
	await page.settle(1500)
	await shoot("offline", size)

	// A send into a dead box. Its sentence is the message band's, and through
	// nginx the death is a *status*: the POST comes back 502, so `sync.js`
	// reads it as a refusal — the words return to the composer and the message
	// shows "Couldn't reach the box just now." The queue's own "Waiting to
	// send." (`docs/tavla.md` §9 P8) wants a door that does not answer at all
	// — a *transport* failure (`stack pause-door`), not a killed box behind
	// nginx. The wait takes either sentence; the picture says which one this
	// kill can reach.
	await type(page, "anyone there?")
	await submit(page, size)
	await wait_for(
		page,
		`!!document.querySelector(".state") || !!document.querySelector(".bubble.error")`,
		"the send's own sentence"
	)
	await page.settle(1000)
	await shoot("offline-send", size)
}

// ── 5. the band (media in a message) ─────────────────────────────────────

/**
 * The page's own reading of the band. One expression, embedded in every wait,
 * scroll and click this walk makes, so "the album" means one thing throughout:
 * a message is classified by what its band *drew* — a collage, a card, a
 * strip, a play mark, the record's own animated bytes — never by the index
 * the seed happened to land it at.
 */
const BAND = `
	const band_kind = (m) => {
		const media = m.querySelector(".media")
		if (!media) return null
		if (media.querySelector(".collage")) return "album"
		if (media.querySelector(".card")) return "card"
		if (media.querySelector(".audio")) return "audio"
		if (media.querySelector(".play")) return "video"
		if (/raw=true/.test(media.querySelector("img")?.src ?? "")) return "gif"
		return m.querySelector(".bubble") ? "caption" : "picture"
	}
	const band_media = (shape) =>
		[...document.querySelectorAll(".msg.user")].find((m) => band_kind(m) === shape)
			?.querySelector(".media") ?? null
`
const band = (body) => `(() => {${BAND}\n${body}\n})()`
/** The element a shape's band holds — what a click aims at. */
const band_el = (shape, inner) =>
	band(`return band_media(${JSON.stringify(shape)})?.querySelector(${JSON.stringify(inner)})`)

/** Bring a message's band to the middle of the log — or, where the band is
 *  the log's own tail and the scroll would clamp, to its top, so each
 *  checkpoint's frame is about its own subject. */
async function reveal_band(page, shape, block = "center") {
	const found = await page.eval(
		band(`const el = band_media(${JSON.stringify(shape)})
		if (!el) return false
		el.scrollIntoView({ block: ${JSON.stringify(block)} })
		return true`)
	)
	if (!found) throw new Error(`no message's band is a ${shape}`)
	await page.settle(300)
}

/** Every picture in that band has landed: `complete` with a `naturalWidth`,
 *  the same tell the app's own `landed` uses. A shutter a frame early would
 *  put a picture of a box over the thing the box is for. */
const band_landed = (shape) =>
	band(`const el = band_media(${JSON.stringify(shape)})
	if (!el) return false
	const imgs = [...el.querySelectorAll("img")]
	return imgs.length > 0 && imgs.every((i) => i.complete && i.naturalWidth > 0)`)

/** The lightbox's own landing latch: `Media.svelte` adds `.shown` when the
 *  record's first frame is decoded (`landed(complete, naturalWidth)`). */
const LIGHTBOX_LANDED = `(() => {
	const im = document.querySelector(".lightbox .stage img.shown")
	return !!im && im.complete && im.naturalWidth > 0
})()`

/** The bar's name input, as the walk's own proof: it holds the record's own
 *  name, filled when the stage lands (`Details.svelte`). */
const walk_name = (name) =>
	`document.querySelector(".lightbox .bar .name")?.value === ${JSON.stringify(name)}`

/** The walk's two ends and the name on the bar, as numbers. */
const WALK = `(() => {
	const lb = document.querySelector(".lightbox")
	return lb && {
		name: lb.querySelector(".bar .name")?.value ?? null,
		prev_disabled: lb.querySelector(".walk.prev")?.disabled ?? null,
		next_disabled: lb.querySelector(".walk.next")?.disabled ?? null,
	}
})()`

/** The band's own box on screen, clipped to the viewport — a motion probe's
 *  window onto one tile. */
const band_rect = (shape) =>
	band(`const el = band_media(${JSON.stringify(shape)})
	if (!el) return false
	const r = el.getBoundingClientRect()
	return { x: Math.max(0, r.x), y: Math.max(0, r.y), width: r.width, height: r.height }`)

/**
 * What a click would actually reach, and the chain that put it there.
 *
 * The lane's one question when a control is on screen and does not answer:
 * `elementFromPoint` at the control's own centre, then every ancestor up to
 * the root, each with the numbers that decide a hit — the stacking order
 * (`z`), whether the element takes the hand (`pe`), and the four properties
 * that quietly make a `fixed` box mean "fixed to *this* box" rather than to
 * the viewport (`transform`, `filter`, `contain`, `will-change`). The head of
 * the chain is the element a person's click lands on.
 *
 * It answers three points at once: the lightbox's ✕, a point on the black
 * backdrop — `reachable` says whether one is the frame's *own* black by the
 * click's own reading (`Details.svelte`): the stage itself, or the letterbox
 * a `contain`-fitted picture leaves inside its own full-bleed box — and a
 * point on the inspector's facts.
 */
const HIT = `(() => {
	const chain = (x, y) => {
		const up = []
		for (let n = document.elementFromPoint(x, y); n; n = n.parentElement) {
			const cs = getComputedStyle(n)
			up.push({
				el:
					n.tagName.toLowerCase() +
					(n.id ? "#" + n.id : "") +
					([...n.classList].length ? "." + [...n.classList].join(".") : ""),
				z: cs.zIndex,
				pe: cs.pointerEvents,
				pos: cs.position,
				transform: cs.transform === "none" ? null : cs.transform,
				filter: cs.filter === "none" ? null : cs.filter,
				contain: cs.contain === "none" ? null : cs.contain,
				willChange: cs.willChange === "auto" ? null : cs.willChange,
				backdrop: cs.backdropFilter && cs.backdropFilter !== "none" ? cs.backdropFilter : null,
			})
		}
		return { at: { x: Math.round(x), y: Math.round(y) }, hit: up[0] ?? null, up }
	}
	const centre = (el) => {
		const r = el.getBoundingClientRect()
		return chain(r.x + r.width / 2, r.y + r.height / 2)
	}
	const lb = document.querySelector(".lightbox")
	if (!lb) return null
	const close = lb.querySelector(":scope > .bar .close")
	const words = lb.querySelector(".inspector .lines dt")
	const stage = lb.querySelector(".stage")
	// The frame's black, as a click reads it: the stage's own box, or the
	// letterbox a contain-fitted picture leaves inside its box (the same
	// geometry as off_picture in web/apps/kurji/viewer.js, kept here so the
	// probe measures the page rather than the module it is testing).
	const frame_black = (el, x, y) => {
		if (el === stage) return true
		if (!(el instanceof HTMLImageElement)) return false
		const nw = el.naturalWidth
		const nh = el.naturalHeight
		if (!nw || !nh) return true
		const b = el.getBoundingClientRect()
		const fit = Math.min(b.width / nw, b.height / nh)
		const w = nw * fit
		const h = nh * fit
		const left = b.x + (b.width - w) / 2
		const top = b.y + (b.height - h) / 2
		return x < left || x > left + w || y < top || y > top + h
	}
	let backdrop = null
	if (stage) {
		const r = stage.getBoundingClientRect()
		// The picture's own two boxes (the element's, and where it is
		// painted): the middle of every band one leaves is the frame's own
		// black by construction — and the grid after them catches a free
		// point wherever the shape is unusual.
		// (the same geometry as off_picture in web/apps/kurji/viewer.js)
		const cand = []
		const im = stage.querySelector("img")
		if (im && im.naturalWidth && im.naturalHeight) {
			const b = im.getBoundingClientRect()
			const fit = Math.min(b.width / im.naturalWidth, b.height / im.naturalHeight)
			const w = im.naturalWidth * fit
			const h = im.naturalHeight * fit
			const left = b.x + (b.width - w) / 2
			const top = b.y + (b.height - h) / 2
			cand.push(
				[r.x + r.width / 2, (r.y + top) / 2],
				[r.x + r.width / 2, (top + h + r.y + r.height) / 2],
				[(r.x + left) / 2, r.y + r.height / 2],
				[(left + w + r.x + r.width) / 2, r.y + r.height / 2]
			)
		}
		for (let iy = 1; iy <= 6; iy++)
			for (let ix = 1; ix <= 10; ix++) cand.push([r.x + (r.width * ix) / 11, r.y + (r.height * iy) / 7])
		for (const [x, y] of cand)
			if (!backdrop && frame_black(document.elementFromPoint(x, y), x, y)) backdrop = chain(x, y)
		backdrop = backdrop
			? { ...backdrop, reachable: true }
			: { ...chain(r.x + r.width / 2, r.y + r.height / 2), reachable: false }
	}
	return { close: close && centre(close), backdrop, words: words && centre(words) }
})()`

/** One line per probed point: what a click reaches, and the numbers on the
 *  way up that could have decided it — the z and the hand on every rung, and
 *  the four properties that make a `fixed` box mean "fixed to *this* box". */
const hit_line = (name, h) =>
	!h
		? `${name} → (no point)`
		: `${name} → ${h.hit?.el ?? "(nothing)"}${
				h.reachable === false ? " (not the frame's own black)" : ""
			} via [${h.up
				.slice(0, 8)
				.map(
					(n) =>
						`${n.el} ${n.pos}${n.z !== "auto" ? ` z${n.z}` : ""}${
							n.pe === "none" ? " pe:none" : ""
						}${n.transform ? ` transform:${n.transform}` : ""}${n.filter ? ` filter:${n.filter}` : ""}${
							n.contain ? ` contain:${n.contain}` : ""
						}${n.willChange ? ` will-change:${n.willChange}` : ""}`
				)
				.join(" < ")}]`

async function drive_media(page, size, shoot, { base, corpus }) {
	// This size's own responses: what the *browser* landed from is read back
	// below, and the other size's gif is not this size's answer.
	if (page.responses) page.responses.length = 0
	await page.goto(base + TAVLA)
	await wait_for(page, alive, "the island")
	await drawer(page)
	await wait_for(page, `!!document.querySelector(".sidebar .conv-item")`, "the drawer's rows")
	// **The app remembers the last chat it had open**, and this browser profile
	// outlives the stack: a restored id this box no longer holds settles into a
	// fresh chat, and that settle can land *after* the row's own click — the
	// picture of it is an empty "New chat" with the room's row standing right
	// there. So the walk opens the room by its words and says so again if the
	// heading didn't take: the wait is on what opened, not on the click.
	for (let tries = 0; ; tries++) {
		await drawer(page)
		await click_text(page, ".sidebar .conv-item", corpus.media.title)
		if (size.phone) await shut_drawer(page)
		const open = await page
			.waitFor(
				`document.querySelector(".chat-area header h1")?.textContent?.includes(${JSON.stringify(corpus.media.title)})`,
				"the room open",
				8000
			)
			.catch(() => false)
		if (open) break
		if (tries >= 2)
			throw new Error(`the media room (${corpus.media.title}) never opened — last: an empty chat`)
		await page.settle(800)
	}

	// The kind door (`lib/kinds.js`) is one `HEAD` per record, and the band's
	// shapes are read off it: before it answers, a video is a card and a gif is
	// a still. So the walk starts when the room's *shapes* stand, not when its
	// boxes do.
	await wait_for(
		page,
		band(`return ${JSON.stringify(corpus.media.order)}.every((shape) => !!band_media(shape))`),
		"every shape of the band to stand"
	)
	await page.settle()

	/** One shape's checkpoint: scrolled to, its pictures landed, the shutter. */
	const shot_band = async (shape, checkpoint = shape) => {
		await reveal_band(page, shape)
		await wait_for(page, band_landed(shape), `the ${shape}'s pictures to land`)
		await page.settle(300)
		await shoot(checkpoint, size)
	}

	// One picture *is* the message: no filename under it, no chip beside it.
	await shot_band("picture")

	// The same picture with words: the caption stands under the media, inside
	// one message's band — not a bubble of its own.
	await shot_band("caption")

	// Three pictures are **one block**: the shot's numbers carry the collage's
	// box, its three tile boxes (one wide on top, two split under it) and the
	// `stacked` count — a tile as wide as the band under the one before it,
	// which is the shape an album must not take.
	await shot_band("album")

	// ── the gif ────────────────────────────────────────────────────────
	// **A still PNG cannot show motion**, so the shot is half the evidence and
	// the numbers are the rest: the `<img>` asks for the record's own bytes
	// (`?raw=true` — kurji's derived rasters are frame zero), the response the
	// *browser* landed from says `image/gif`, and the image has landed. Whether
	// it moves is then asked of the pixels: two frames of the same box a beat
	// apart, with a still picture's pair as the control — a still that differs
	// would mean the method, not the gif, is what changed. Both pairs are the
	// tile's *own box*: the page's stamps ("13 s ago") keep ticking, and a
	// full-window pair would watch them instead of the picture.
	await reveal_band(page, "gif")
	await wait_for(page, band_landed("gif"), "the gif's frame")
	await page.settle(400)
	const gif_box = await page.eval(band_rect("gif"))
	const gif_a = await page.screenshot(gif_box)
	await sleep(300)
	const gif_b = await page.screenshot(gif_box)
	await reveal_band(page, "picture")
	await page.settle(200)
	const still_box = await page.eval(band_rect("picture"))
	const still_a = await page.screenshot(still_box)
	await sleep(300)
	const still_b = await page.screenshot(still_box)
	await shot_band("gif")
	const frame = await page.eval(
		band(`const im = band_media("gif")?.querySelector("img")
		return im && { src: im.getAttribute("src"), currentSrc: im.currentSrc, naturalW: im.naturalWidth, complete: im.complete }`)
	)
	const landed = (page.responses ?? []).filter((r) => r.url === frame?.currentSrc).pop() ?? null
	corpus.media.gif = {
		...frame,
		response: landed && {
			status: landed.status,
			mimeType: landed.mimeType,
			contentType: landed.contentType,
			fromDiskCache: landed.fromDiskCache,
		},
		moved: !gif_a.equals(gif_b),
		still_moved: !still_a.equals(still_b),
		clip: gif_box,
		still_clip: still_box,
	}
	console.log(
		`[tavla] the gif: ${frame?.currentSrc} landed ${frame?.naturalW}px wide, ` +
			`the browser's response ${landed?.contentType ?? "?"}; frames differ ` +
			`${!gif_a.equals(gif_b)} (the still picture's pair differs ${!still_a.equals(still_b)})`
	)

	// ── the video ──────────────────────────────────────────────────────
	// A video is its poster and a play mark: the tap is what plays it, in
	// kurji's viewer — so the log holds no `<video>` at all, which the shot's
	// own numbers say.
	await shot_band("video")

	// ── the card ───────────────────────────────────────────────────────
	// The facts are the record's own answer (a `HEAD` of `?raw=true`): a card
	// at rest says nothing, and a shot before the door answered would be a
	// picture of an empty line.
	await reveal_band(page, "card", "end")
	await wait_for(
		page,
		`/\\S/.test(document.querySelector(".media .card .card-facts")?.textContent ?? "")`,
		"the card's facts"
	)
	await page.settle(300)
	await shoot("card", size)

	// ── the audio ──────────────────────────────────────────────────────
	// `.strip-time` is drawn off the element's own metadata — the length the
	// bytes really have, not a number the view was handed — so the wait is for
	// the length itself.
	await reveal_band(page, "audio")
	await wait_for(page, `!!document.querySelector(".media .audio .strip-time")`, "the strip's length")
	await page.settle(300)
	await shoot("audio", size)

	// ── the deep screen ────────────────────────────────────────────────
	// A tap dials kurji's lightbox in (`stage.js`) and the lightbox is a view
	// over the box's own socket: the record has to come back over it and its
	// first frame has to paint before there is a picture to take. The waits are
	// generous for exactly that — a round trip and a cold derive are not what a
	// person sees, and a short leash here would only report the harness.
	await reveal_band(page, "picture")
	await page.click_expr(band_el("picture", ".tile.one"))
	await wait_for(page, `!!document.querySelector(".lightbox")`, "kurji's lightbox over the chat", 60000)
	await wait_for(page, LIGHTBOX_LANDED, "the stage's picture to land", 60000)
	await page.settle(400)
	await shoot("viewer", size)

	// ── the close: three real probes ───────────────────────────────────
	// A lightbox that is up and will not go is not a picture problem: the ✕ is
	// where a hand goes first, and whether the click *reaches* it is a hit test,
	// not a guess. So `HIT` reads the three points, each is clicked with a real
	// mouse — the ✕, the black backdrop, and Escape as the contrast — and the
	// lightbox leaving the DOM is the verdict. All three land on the record
	// before any of them is judged, and the walk below needs the lightbox gone
	// and back, so a failure is thrown at the end: a lane that cannot close the
	// lightbox has nothing true to say about the album behind it.
	const probes = {}
	const reopen = async () => {
		await page.click_expr(band_el("picture", ".tile.one"))
		await wait_for(page, `!!document.querySelector(".lightbox")`, "the lightbox again", 60000)
		await wait_for(page, LIGHTBOX_LANDED, "the stage's picture to land", 60000)
		await page.settle(300)
	}
	/** One real input, judged by the lightbox leaving the DOM; when it does not,
	 *  whether the element sat still or a fresh one took its place (a close that
	 *  reopened) is the difference a verdict needs. */
	const closes = async (act, what) => {
		await page.eval(`(window.__lb = document.querySelector(".lightbox"), true)`)
		await act()
		const gone = await page
			.waitFor(`!document.querySelector(".lightbox")`, what, 10000)
			.then(
				() => true,
				() => false
			)
		if (gone) return { closed: true }
		return {
			closed: false,
			same: await page.eval(`document.querySelector(".lightbox") === window.__lb`),
		}
	}
	const hit = await page.eval(HIT)
	for (const [name, h] of Object.entries(hit ?? {}))
		console.log(`[tavla] ${hit_line(name, h)}`)

	// 1. the ✕ — the bar's own button, clicked at its own centre
	probes.close = {
		hit: hit?.close ?? null,
		...(await closes(() => page.click(".lightbox > .bar .close"), "the ✕ to close it")),
	}
	await page.settle(300)
	await shoot("viewer-close", size)

	// 2. the black backdrop — a point the frame's own reading calls its black
	await reopen()
	const again = await page.eval(HIT)
	probes.backdrop = { hit: again?.backdrop ?? null }
	if (again?.backdrop?.reachable)
		Object.assign(
			probes.backdrop,
			await closes(
				() => page.click_at(again.backdrop.at.x, again.backdrop.at.y),
				"the backdrop to close it"
			)
		)
	await page.settle(300)
	await shoot("viewer-backdrop-close", size)

	// 3. Escape — the same close by key, for contrast
	await reopen()
	probes.escape = await closes(() => page.key("Escape", { keyCode: 27 }), "Escape to close it")
	corpus.media.probes = probes
	const verdicts = ["close", "backdrop", "escape"].map(
		(k) => `${k} ${probes[k].closed ? "closed" : `DID NOT CLOSE (${probes[k].same === false ? "a fresh lightbox" : "same element"})`}`
	)
	console.log(
		`[tavla] the three probes: ${verdicts.join(", ")} — ` +
			`the backdrop point is ${probes.backdrop.hit?.reachable ? "the frame's own black" : "NOT the frame's own black"}`
	)
	if (probes.close.closed !== true || probes.backdrop.closed !== true || probes.escape.closed !== true)
		throw new Error(`the lightbox did not close: ${verdicts.join(", ")}`)

	// ── the walk ───────────────────────────────────────────────────────
	// The lightbox walks **this message's album** when the surface that opened
	// it handed it one (`list`), and the album is the three-picture message:
	// three items, so the first `→` has somewhere to go and the third stops.
	// The record's own name rides the bar, so the walk is read, not assumed —
	// and the box's whole library (nine records) could never end in three.
	const album = corpus.media.bands.album
	await page.click_expr(band_el("album", ".collage .tile.top"))
	await wait_for(page, `!!document.querySelector(".lightbox")`, "the album's lightbox", 60000)
	await wait_for(page, walk_name(album[0]), `the album's first picture (${album[0]})`, 60000)
	await wait_for(page, LIGHTBOX_LANDED, "the stage's picture to land", 60000)
	await page.settle(400)
	// The list's own beginning: no ← to take, and — had the box's library been
	// the list — a great many.
	const first = await page.eval(WALK)
	await page.key("ArrowRight", { keyCode: 39 })
	await wait_for(page, walk_name(album[1]), `the walk to the album's second picture (${album[1]})`, 60000)
	await page.settle(400)
	await shoot("viewer-walk", size)
	// …and its end: one more → lands the third picture, where the step is
	// refused. Three items — this message's — is the whole list.
	await page.key("ArrowRight", { keyCode: 39 })
	await wait_for(
		page,
		`${walk_name(album[2])} && document.querySelector(".lightbox .walk.next")?.disabled === true`,
		`the album's last picture (${album[2]})`,
		60000
	)
	corpus.media.walk = { list: album, first, last: await page.eval(WALK) }
	console.log(
		`[tavla] the album's walk: ${album.join(" → ")}; ` +
			`first ←${first.prev_disabled ? "disabled" : "on"} →${first.next_disabled ? "disabled" : "on"}, ` +
			`last →${corpus.media.walk.last.next_disabled ? "disabled" : "on"}`
	)
	await page.key("Escape", { keyCode: 27 })
	await wait_for(page, `!document.querySelector(".lightbox")`, "the lightbox to close again")
}

// ── the files the walks carry ───────────────────────────────────────────

/**
 * Write the two small files a walk attaches (a text file and a picture), and
 * answer their paths. Written where the pictures go, so the evidence and its
 * input sit together. Both are tiny: one paragraph of markdown, and a 96×64
 * wash from `seed.mjs`'s own encoder.
 */
export function write_uploads(dir) {
	const at = join(dir, "tavla-files")
	mkdirSync(at, { recursive: true })
	const notes = join(at, "amp-settings.md")
	writeFileSync(
		notes,
		"# amp settings\n\nclean channel: bass 5, mid 6, treble 6. the room is small.\n"
	)
	const photo = join(at, "pedalboard.png")
	writeFileSync(photo, sample_png())
	return { notes, photo, dir: at }
}

// ── the dispatch ────────────────────────────────────────────────────────

/** Drive one tavla flow, one size. `ctx` is shoot.mjs's own: the base url,
 *  the file paths, and the lane's `kill`. */
export async function drive_tavla(flow, page, size, shoot, ctx) {
	// The one thing every walk owes the harness first: this size's viewport
	// (and, on a phone, the touch the island's own `@media` branches read).
	await page.set_viewport(size)
	switch (flow) {
		case "tavla-chat":
			return drive_chat(page, size, shoot, ctx)
		case "tavla-room":
			return drive_room(page, size, shoot, ctx)
		case "tavla-narrow":
			return drive_narrow(page, size, shoot, ctx)
		case "tavla-drawer":
			return drive_drawer(page, size, shoot, ctx)
		case "tavla-trouble":
			return drive_trouble(page, size, shoot, ctx)
		case "tavla-media":
			return drive_media(page, size, shoot, ctx)
		default:
			throw new Error(`no tavla walk named ${flow}`)
	}
}
